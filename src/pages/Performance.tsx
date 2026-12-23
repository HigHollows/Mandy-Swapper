import { Circle, Download, Eye, Move, Square, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { Brush, CartesianGrid, Legend, Line, LineChart, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";
import { call, pickFile, pickSave } from "../lib/api";
import { dateTime, duration } from "../lib/format";
import { t } from "../lib/i18n";
import { DEFAULT_OVERLAY, METRICS, PRESETS, type Live, type Overlay as Config, type PerfSession } from "../lib/perf";
import { Btn, Card, Empty, Field, H2, IconBtn, Note, Select, Stat, Title, useApp } from "../lib/ui";
import { FrameGraph } from "./Overlay";

type Point = Record<string, number | null>;
const CHARTS: [string, string, number][] = [
  ["fps", "FPS", 1], ["frametime_ms", "Temps d'image (ms)", 1], ["cpu_pct", "Processeur (%)", 1], ["gpu_pct", "Carte graphique (%)", 1], ["gpu_temp_c", "Température GPU (°C)", 1],
  ["gpu_power_w", "Puissance GPU (W)", 1], ["vram_bytes", "Mémoire vidéo (Go)", 2 ** 30], ["ram_bytes", "Mémoire (Go)", 2 ** 30],
];
const SOURCES: [string, string, string][] = [
  ["FPS, temps d'image, latence", "PresentMon (ETW), choisi par vous", "Demande les droits administrateur ou le groupe « Utilisateurs du journal de performances »."],
  ["Charge et fréquence processeur", "Windows", "La fréquence est une valeur globale estimée par Windows."],
  ["Température et puissance processeur", "Aucune", "Windows n'offre pas d'interface documentée sans pilote : non affichées."],
  ["GPU NVIDIA : charge, température, fréquences, mémoire, puissance, ventilateur", "NVML", "Le point chaud n'est pas exposé par NVML."],
  ["GPU d'une autre marque", "Compteurs Windows", "Charge seulement. ADLX (AMD) n'est pas intégré."],
  ["GPU et mémoire vidéo du jeu", "Compteurs Windows", "Comme le Gestionnaire des tâches."],
  ["Mémoire, disque", "Windows", "Les températures de disque et de carte mère ne sont pas lues."],
];
const show = (v: number | null | undefined, digits = 0) => (v == null ? "—" : v.toFixed(digits));

function useLive() {
  const [live, setLive] = useState<Live | null>(null);
  useEffect(() => {
    const tick = () => call<Live>("perf_live").then(setLive).catch(() => {});
    tick();
    const id = setInterval(tick, 1000);
    return () => clearInterval(id);
  }, []);
  return live;
}

function Now({ live }: { live: Live | null }) {
  const s = live?.sample;
  if (!s) return <Empty>{t("Démarrage des mesures…")}</Empty>;
  return (
    <>
      {live!.frames_status && <Note>{t(live!.frames_status)}</Note>}
      {s.frames && <Card className="mb-4"><H2>{t("Temps d'image")}</H2><FrameGraph times={s.frames.graph} style="line" color="var(--accent)" height={80} /></Card>}
      <div className="grid gap-4 xl:grid-cols-2">
        {["Images", "Processeur", "Carte graphique", "Mémoire et disque"].map((group) => (
          <Card key={group}>
            <H2>{t(group)}{group === "Carte graphique" && s.gpu && <span className="ml-2 text-xs font-normal text-dim">{s.gpu.name} · {s.gpu.source}</span>}</H2>
            {METRICS.filter((m) => m.group === group).map((m) => {
              const v = m.value(s);
              return <div key={m.id} className="flex justify-between gap-4 border-b border-line/60 py-1 text-[13px] last:border-0"><span className="text-dim">{t(m.label)}</span>{v === null ? <span className="italic text-dim/60">{t("Indisponible")}</span> : <span className="tabular-nums">{v}</span>}</div>;
            })}
            {group === "Processeur" && <div className="mt-3 flex h-12 items-end gap-0.5" aria-label={t("Charge par fil")}>{s.cores.map((c, i) => <div key={i} title={`${t("Fil")} ${i} : ${c.toFixed(0)} %`} className="flex-1 rounded-sm bg-accent2/70" style={{ height: `${Math.max(3, c)}%` }} />)}</div>}
          </Card>
        ))}
      </div>
    </>
  );
}

function Sessions() {
  const { state, run, confirm } = useApp();
  const [list, setList] = useState<PerfSession[]>([]);
  const [selected, setSelected] = useState(0);
  const [other, setOther] = useState(0);
  const [data, setData] = useState<{ a: Point[]; b: Point[] }>({ a: [], b: [] });
  const load = useCallback(() => call<PerfSession[]>("perf_sessions").then((l) => setList(l ?? [])).catch(() => {}), []);
  useEffect(() => { load(); }, [load, state]);
  const current = list.find((s) => s.id === selected) ?? list[0];
  const compare = list.find((s) => s.id === other && s.id !== current?.id);
  useEffect(() => {
    if (!current) return;
    Promise.all([current.id, compare?.id].map((id) => (id ? call<Point[]>("perf_points", { id }) : Promise.resolve([])))).then(([a, b]) => setData({ a: a ?? [], b: b ?? [] }));
  }, [current?.id, compare?.id, current?.end]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!current) return <Empty>{t("Aucune session enregistrée. Lancez un jeu ou démarrez une mesure.")}</Empty>;
  const name = (s: PerfSession) => `${dateTime(s.start)} · ${s.build_name}${s.profile_name ? ` · ${s.profile_name}` : ""}${s.kind === "benchmark" ? " · benchmark" : ""}`;
  const sm = current.summary;
  const exportAs = async (format: string) => { const path = await pickSave(`mesures-${current.id}.${format}`, format); if (path) await run(() => call("perf_export", { id: current.id, format, path }), t("Exporté")); };
  const remove = async () => { if (await confirm(t("Supprimer la session"), t("Les mesures de cette session seront définitivement effacées."))) { await run(() => call("perf_remove", { id: current.id })); load(); } };
  const merged = (key: string, unit: number) => {
    const by = new Map<number, Record<string, number>>();
    const add = (points: Point[], as: string) => points.forEach((p) => { if (p[key] != null) { const x = Math.round(p.t!); by.set(x, { ...by.get(x), t: x, [as]: p[key]! / unit }); } });
    add(data.a, "a"); if (compare) add(data.b, "b");
    return [...by.values()].sort((x, y) => x.t - y.t);
  };
  const rows: [string, (s: PerfSession) => number | null | undefined, number][] = [
    ["FPS moyen", (s) => s.summary?.fps?.avg, 1], ["1 % bas", (s) => s.summary?.fps?.low1, 1], ["0,1 % bas", (s) => s.summary?.fps?.low01, 1], ["Saccades", (s) => s.summary?.fps?.stutters, 0],
    ["Temps d'image moyen (ms)", (s) => s.summary?.fps?.frametime, 2], ["Processeur moyen (%)", (s) => s.summary?.metrics.cpu_pct?.avg, 0], ["GPU moyen (%)", (s) => s.summary?.metrics.gpu_pct?.avg, 0],
    ["Température GPU max (°C)", (s) => s.summary?.metrics.gpu_temp_c?.max, 0], ["Puissance GPU moyenne (W)", (s) => s.summary?.metrics.gpu_power_w?.avg, 0],
  ];
  const env = current.env as { cpu?: string; gpu?: string; driver?: string; windows?: string; graphics?: { launch?: Record<string, unknown>; settings?: Record<string, string> } | null };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center gap-2">
        <Select value={current.id} onChange={setSelected} options={list.map((s) => [s.id, name(s)])} />
        <Select value={compare?.id ?? 0} onChange={setOther} options={[[0, t("Comparer avec…")], ...list.filter((s) => s.id !== current.id).map((s) => [s.id, name(s)] as [number, string])]} />
        <div className="ml-auto flex gap-2">
          {["csv", "json", "html"].map((f) => <Btn key={f} icon={<Download size={13} />} onClick={() => exportAs(f)} disabled={!current.end}>{f.toUpperCase()}</Btn>)}
          <IconBtn label={t("Supprimer la session")} icon={<Trash2 size={15} />} onClick={remove} />
        </div>
      </div>
      {!current.end && <Note>{t("Session en cours : le résumé sera calculé à la fin.")}</Note>}
      {sm && <div className="grid grid-cols-2 gap-px overflow-hidden rounded-xl border border-line bg-line md:grid-cols-5">
        <Stat label={t("Durée")} value={duration((current.end ?? current.start) - current.start)} />
        <Stat label={t("FPS moyen")} value={show(sm.fps?.avg, 1)} />
        <Stat label={t("1 % bas")} value={show(sm.fps?.low1, 1)} />
        <Stat label={t("0,1 % bas")} value={show(sm.fps?.low01, 1)} />
        <Stat label={t("Saccades")} value={show(sm.fps?.stutters)} />
      </div>}
      {compare && <Card>
        <H2>{t("Comparaison")}</H2>
        <table className="table"><thead><tr><th></th><th>A</th><th>B</th><th>{t("Écart")}</th></tr></thead><tbody>
          {rows.map(([label, f, d]) => { const a = f(current), b = f(compare); return <tr key={label}><td>{t(label)}</td><td>{show(a, d)}</td><td>{show(b, d)}</td><td>{a != null && b != null && b !== 0 ? `${a >= b ? "+" : ""}${(((a - b) / b) * 100).toFixed(1)} %` : "—"}</td></tr>; })}
          <tr><td>{t("Profil")}</td><td>{current.profile_name || "—"}</td><td>{compare.profile_name || "—"}</td><td /></tr>
          <tr><td>{t("Mods actifs")}</td><td>{current.mods.length}</td><td>{compare.mods.length}</td><td /></tr>
        </tbody></table>
      </Card>}
      <div className="grid gap-4 xl:grid-cols-2">
        {CHARTS.map(([key, label, unit]) => { const rows = merged(key, unit); return rows.length < 2 ? null : (
          <Card key={key}><H2>{t(label)}</H2>
            <ResponsiveContainer width="100%" height={200}>
              <LineChart data={rows} syncId="perf">
                <CartesianGrid stroke="var(--line)" vertical={false} />
                <XAxis dataKey="t" type="number" domain={["dataMin", "dataMax"]} unit=" s" stroke="var(--dim)" fontSize={11} />
                <YAxis width={44} stroke="var(--dim)" fontSize={11} />
                <Tooltip contentStyle={{ background: "var(--raised)", border: "1px solid var(--line)" }} formatter={(v) => Number(v).toFixed(1)} />
                {compare && <Legend />}
                <Line name="A" dataKey="a" stroke="var(--accent)" dot={false} isAnimationActive={false} connectNulls />
                {compare && <Line name="B" dataKey="b" stroke="var(--accent2)" dot={false} isAnimationActive={false} connectNulls />}
                <Brush dataKey="t" height={18} stroke="var(--dim)" fill="var(--panel)" />
              </LineChart>
            </ResponsiveContainer>
          </Card>
        ); })}
      </div>
      <Card>
        <H2>{t("Environnement")}</H2>
        <p className="selectable text-[13px]">{[env.cpu, env.gpu, env.driver && `${t("pilote")} ${env.driver}`, env.windows].filter(Boolean).join(" · ")}</p>
        {env.graphics && <p className="selectable mt-1 break-words text-xs text-dim">{Object.entries({ ...env.graphics.launch, ...env.graphics.settings }).map(([k, v]) => `${k}=${v}`).join("  ")}</p>}
        <p className="selectable mt-2 text-xs text-dim">{t("Mods actifs")} : {current.mods.join(", ") || "—"}</p>
      </Card>
    </div>
  );
}

function Bench({ live }: { live: Live | null }) {
  const { state, run } = useApp();
  const [build, setBuild] = useState(state.builds[0]?.id ?? 0);
  const [seconds, setSeconds] = useState(120);
  if (!state.builds.length) return <Empty>{t("Ajoutez d'abord une installation.")}</Empty>;
  const b = state.builds.find((x) => x.id === build) ?? state.builds[0];
  const running = live?.manual != null;
  return (
    <Card className="max-w-2xl space-y-4">
      <p className="text-[13px] text-dim">{t("Lancez le jeu, placez-vous à l'endroit à mesurer, puis démarrez. Pour comparer, refaites le même parcours avec la même durée.")}</p>
      <Field label={t("Build")}><Select value={b.id} onChange={setBuild} options={state.builds.map((x) => [x.id, `${x.name} ${x.version}`])} className="!w-full" /></Field>
      <p className="text-[13px]">{t("Profil actif")} : {b.profile_name || t("aucun")} <span className="text-dim">({t("changez-le dans Profils")})</span></p>
      <Field label={t("Durée d'enregistrement")}><Select value={seconds} onChange={setSeconds} options={[[60, "1 min"], [120, "2 min"], [300, "5 min"], [600, "10 min"], [0, t("Jusqu'à l'arrêt")]]} /></Field>
      {running
        ? <Btn variant="danger" icon={<Square size={14} />} onClick={() => run(() => call("perf_stop"), t("Mesure arrêtée"))}>{t("Arrêter la mesure")}</Btn>
        : <Btn variant="primary" icon={<Circle size={14} />} onClick={() => run(() => call("perf_record", { buildId: b.id, seconds }), t("Mesure démarrée"))}>{t("Démarrer la mesure")}</Btn>}
      {live?.frames_status && <Note>{t(live.frames_status)}</Note>}
    </Card>
  );
}

function OverlaySettings({ live }: { live: Live | null }) {
  const { state, run, confirm } = useApp();
  const [cfg, setCfg] = useState<Config>(DEFAULT_OVERLAY);
  const [layout, setLayout] = useState("");
  const reload = () => call<Partial<Config>>("overlay_config").then((c) => setCfg({ ...DEFAULT_OVERLAY, ...c })).catch(() => {});
  useEffect(() => { reload(); }, [live?.edit]); // eslint-disable-line react-hooks/exhaustive-deps
  const save = async (next: Config) => {
    setCfg(next);
    await run(async () => { await call("set_setting", { key: "overlay", value: JSON.stringify(next) }); await call("overlay_apply"); });
  };
  const set = (patch: Partial<Config>) => save({ ...cfg, ...patch });
  const corner = (right: boolean, bottom: boolean) => set({ x: right ? Math.max(0, Math.round(screen.width * devicePixelRatio) - cfg.w - 24) : 24, y: bottom ? Math.max(0, Math.round(screen.height * devicePixelRatio) - cfg.h - 72) : 24 });
  const number = (label: string, key: "x" | "y" | "w" | "h", min: number) => <Field label={t(label)}><input className="input" type="number" min={min} defaultValue={cfg[key]} key={cfg[key]} onBlur={(e) => Number(e.target.value) !== cfg[key] && set({ [key]: Math.max(min, Number(e.target.value)) })} /></Field>;
  const choosePresentMon = async () => {
    const path = await pickFile(["exe"]);
    if (path && await confirm(t("Autoriser PresentMon"), `${t("Mandy lancera ce programme pendant vos parties pour mesurer les images :")} ${path}`)) await run(() => call("perf_presentmon", { path }), t("Enregistré"));
  };

  return (
    <div className="grid gap-4 xl:grid-cols-2">
      <Card className="space-y-3">
        <div className="flex flex-wrap gap-2">
          <Btn variant="primary" icon={<Eye size={14} />} onClick={() => run(() => call("overlay_toggle"))}>{t("Afficher / masquer")}</Btn>
          <Btn icon={<Move size={14} />} onClick={() => run(() => call("overlay_edit", { on: !live?.edit }))}>{t(live?.edit ? "Valider la position" : "Déplacer / redimensionner")}</Btn>
        </div>
        <Note>{t("Utilisez le jeu en plein écran sans bordure. En plein écran exclusif, Windows peut masquer l'overlay : passez en sans bordure ou placez l'overlay sur un second écran. Aucun des deux modes n'a encore été essayé avec le jeu.")}</Note>
        <Field label={t("Préréglage")}><Select value={cfg.preset} onChange={(p) => { const x = PRESETS[p]; if (x) set({ preset: p, metrics: x.metrics, w: x.w, h: x.h, graph: x.graph }); }} options={[...Object.entries(PRESETS).map(([k, v]) => [k, t(v.label)] as [string, string]), ["custom", t("Personnalisé")]]} /></Field>
        <div className="flex flex-wrap gap-2">{([["↖", false, false], ["↗", true, false], ["↙", false, true], ["↘", true, true]] as const).map(([l, r, b]) => <Btn key={l} aria-label={`${t("Placer")} ${l}`} onClick={() => corner(r, b)}>{l}</Btn>)}</div>
        <div className="grid grid-cols-4 gap-2">{number("X", "x", -10000)}{number("Y", "y", -10000)}{number("Largeur", "w", 160)}{number("Hauteur", "h", 60)}</div>
        <Field label={`${t("Opacité")} ${cfg.opacity} %`}><input type="range" min={20} max={100} value={cfg.opacity} onChange={(e) => set({ opacity: Number(e.target.value) })} className="w-full" /></Field>
        <div className="grid grid-cols-2 gap-2">
          <Field label={t("Police")}><Select value={cfg.font} onChange={(font) => set({ font })} options={["Cascadia Mono", "Consolas", "Segoe UI", "Bahnschrift"].map((f) => [f, f])} className="!w-full" /></Field>
          <Field label={t("Taille du texte")}><Select value={cfg.size} onChange={(size) => set({ size })} options={[11, 12, 13, 14, 16, 18].map((s) => [s, `${s} px`])} className="!w-full" /></Field>
          <Field label={t("Couleur")}><input type="color" value={cfg.color} onChange={(e) => set({ color: e.target.value })} /></Field>
          <Field label={t("Graphique")}><Select value={cfg.graph} onChange={(graph) => set({ graph })} options={[["line", t("Courbe")], ["bars", t("Barres")], ["none", t("Aucun")]]} className="!w-full" /></Field>
          <Field label={t("Fréquence de mesure")}><Select value={state.settings.perf_interval ?? "1000"} onChange={(v) => run(() => call("set_setting", { key: "perf_interval", value: v }), t("Enregistré"))} options={[["250", "250 ms"], ["500", "500 ms"], ["1000", "1 s"], ["2000", "2 s"]]} className="!w-full" /></Field>
        </div>
        <Field label={t("Dispositions enregistrées")}>
          <div className="flex gap-2">
            <input className="input" placeholder={t("Nom de la disposition")} value={layout} onChange={(e) => setLayout(e.target.value)} />
            <Btn disabled={!layout.trim()} onClick={() => { const { layouts, shortcuts: _, ...rest } = cfg; set({ layouts: { ...layouts, [layout.trim()]: rest } }); setLayout(""); }}>{t("Enregistrer")}</Btn>
          </div>
        </Field>
        {Object.entries(cfg.layouts).map(([name, l]) => <div key={name} className="flex items-center gap-2 text-[13px]"><span className="flex-1">{name}</span><Btn onClick={() => set(l)}>{t("Appliquer")}</Btn><IconBtn label={`${t("Supprimer")} ${name}`} icon={<Trash2 size={14} />} onClick={() => { const layouts = { ...cfg.layouts }; delete layouts[name]; set({ layouts }); }} /></div>)}
        <H2>{t("Raccourcis clavier")}</H2>
        {([["toggle", "Afficher / masquer"], ["edit", "Déplacer / redimensionner"], ["record", "Démarrer ou arrêter une mesure"]] as const).map(([k, l]) => (
          <Field key={k} label={t(l)}><input className="input" defaultValue={cfg.shortcuts[k]} key={cfg.shortcuts[k]} onBlur={(e) => e.target.value !== cfg.shortcuts[k] && set({ shortcuts: { ...cfg.shortcuts, [k]: e.target.value } })} /></Field>
        ))}
        {!!live?.shortcut_errors?.length && <Note>{t("Raccourcis refusés (déjà pris ou mal écrits)")} : {live.shortcut_errors.join(", ")}</Note>}
      </Card>
      <div className="space-y-4">
        <Card className="space-y-3">
          <H2>{t("Images par seconde (PresentMon)")}</H2>
          <p className="text-[13px] text-dim">{t("Outil libre d'Intel. Téléchargez PresentMon-x64.exe depuis sa page officielle, puis choisissez-le ici.")}</p>
          <p className="selectable break-all text-xs">{live?.presentmon || t("Non configuré")}</p>
          <div className="flex flex-wrap gap-2">
            <Btn onClick={() => run(() => call("open_url", { url: "https://github.com/GameTechDev/PresentMon/releases" }))}>{t("Page officielle")}</Btn>
            <Btn variant="primary" onClick={choosePresentMon}>{t("Choisir le fichier")}</Btn>
          </div>
          <label className="flex items-center gap-2 text-[13px]"><input type="checkbox" checked={state.settings.perf_record !== "0"} onChange={(e) => run(() => call("set_setting", { key: "perf_record", value: e.target.checked ? "1" : "0" }))} />{t("Enregistrer automatiquement chaque partie")}</label>
        </Card>
        <Card>
          <H2>{t("Mesures affichées")}</H2>
          <div className="grid grid-cols-2 gap-x-4">
            {METRICS.filter((m) => !["cpu_temp", "cpu_power", "gpu_hotspot"].includes(m.id)).map((m) => <label key={m.id} className="flex items-center gap-2 py-0.5 text-[13px]"><input type="checkbox" checked={cfg.metrics.includes(m.id)} onChange={() => set({ preset: "custom", metrics: cfg.metrics.includes(m.id) ? cfg.metrics.filter((x) => x !== m.id) : [...cfg.metrics, m.id] })} />{t(m.label)}</label>)}
          </div>
        </Card>
      </div>
    </div>
  );
}

export default function Performance() {
  const [tab, setTab] = useState("live");
  const live = useLive();
  return (
    <div>
      <Title>{t("Performances")}</Title>
      <div className="mb-4 flex flex-wrap gap-1 border-b border-line">
        {[["live", "En direct"], ["sessions", "Sessions"], ["bench", "Benchmark"], ["overlay", "Overlay"], ["sources", "Sources des mesures"]].map(([id, label]) => <button key={id} type="button" aria-pressed={tab === id} onClick={() => setTab(id)} className={`-mb-px border-b-2 px-3 py-2 text-[13px] ${tab === id ? "border-accent text-ink" : "border-transparent text-dim hover:text-ink"}`}>{t(label)}</button>)}
      </div>
      {tab === "live" && <Now live={live} />}
      {tab === "sessions" && <Sessions />}
      {tab === "bench" && <Bench live={live} />}
      {tab === "overlay" && <OverlaySettings live={live} />}
      {tab === "sources" && <Card><table className="table"><thead><tr><th>{t("Mesure")}</th><th>{t("Source")}</th><th>{t("Limites")}</th></tr></thead><tbody>{SOURCES.map((r) => <tr key={r[0]}>{r.map((c, i) => <td key={i}>{t(c)}</td>)}</tr>)}</tbody></table></Card>}
    </div>
  );
}
