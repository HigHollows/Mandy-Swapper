import { ChevronLeft, ChevronRight, RotateCcw } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { call, on } from "../lib/api";
import { t } from "../lib/i18n";
import { Btn, Empty, Modal, useApp } from "../lib/ui";

type Value = string | boolean;
type Gfx = { settings_path: string | null; settings: { key: string; value: string }[]; config_path: string; launch: Record<string, Value> };
/** Un réglage, qu'il vienne de settings.ini ou du lanceur. */
type Item = { id: string; key: string; ini: boolean; saved: Value; value: Value };

const LABELS: Record<string, string> = {
  console: "Profil console", resolution: "Résolution", prepareMode: "Préparation au lancement", vsync: "Synchronisation verticale", allowTearing: "Autoriser le tearing",
  asyncCompute: "Calcul asynchrone", ultrawide: "Ultrawide", skipIntro: "Passer les vidéos d'intro", lazyPipelines: "Compilation différée des pipelines",
  frame_rate: "Limite d'images par seconde", upscaler: "Mise à l'échelle", upscaler_mode: "Mode de mise à l'échelle", frame_generation: "Génération d'images",
  frame_generator: "Générateur d'images", motion_blur: "Flou de mouvement", depth_of_field: "Profondeur de champ", vignette: "Vignettage",
  aim_vignette: "Vignettage en visée", dark_edges: "Bords assombris", ray_reconstruction: "Ray Reconstruction", reflex: "Reflex", hdr: "HDR",
  texture_quality: "Qualité des textures", lighting_quality: "Éclairage", reflection_quality: "Reflets", water_quality: "Eau", particle_quality: "Particules",
  mirror_quality: "Miroirs", local_shadow_quality: "Ombres locales", directional_shadow_quality: "Ombres du soleil", global_illumination_quality: "Illumination globale",
  volumetrics_quality: "Effets volumétriques", tessellation: "Tessellation",
};
const GROUPS: [string, string[]][] = [
  ["Affichage", ["resolution", "frame_rate", "vsync", "allowTearing", "ultrawide", "hdr"]],
  ["Qualité d'image", ["upscaler", "upscaler_mode", "ray_reconstruction"]],
  ["Génération d'images", ["frame_generation", "frame_generator"]],
  ["Latence d'entrée", ["reflex"]],
  ["Effets", ["motion_blur", "depth_of_field", "vignette", "aim_vignette", "dark_edges"]],
  ["Lancement", ["prepareMode", "asyncCompute", "skipIntro", "lazyPipelines"]],
];
const CHOICES: Record<string, string[]> = {
  upscaler: ["off", "dlss", "fsr", "xess"], upscaler_mode: ["native", "ultra quality", "quality", "balanced", "performance", "ultra performance"],
  frame_generation: ["off", "2x", "3x", "4x"], frame_generator: ["dlss", "fsr", "xess"], prepareMode: ["fast", "balanced", "full"],
  resolution: ["1280x720", "1920x1080", "2560x1440", "3840x2160"], frame_rate: ["30", "60", "90", "120", "144"],
};
const LEVELS = ["low", "medium", "high", "ultra"];
const WORDS: Record<string, string> = {
  off: "Désactivé", on: "Activé", dlss: "DLSS", fsr: "FSR", xess: "XeSS", native: "Natif / DLAA", "ultra quality": "Ultra qualité", quality: "Qualité",
  balanced: "Équilibré", performance: "Performances", "ultra performance": "Ultra performances", "2x": "2×", "3x": "3×", "4x": "4×",
  low: "Basse", medium: "Moyenne", high: "Élevée", ultra: "Ultra", fast: "Rapide", full: "Complet", "series-s": "Series S", "series-x": "Series X",
};
/** Préréglages de Mandy : mode de mise à l'échelle et niveau des réglages « *_quality » présents. */
const PRESETS = [
  { id: "fps", name: "FPS max.", mode: "performance", level: "low", text: "Le plus d'images possible. Image moins nette." },
  { id: "perf", name: "Performances", mode: "balanced", level: "medium", text: "Fluidité d'abord, avec une image correcte." },
  { id: "balanced", name: "Équilibré", mode: "quality", level: "high", text: "Bon compromis entre netteté et fluidité." },
  { id: "quality", name: "Qualité", mode: "native", level: "ultra", text: "La meilleure image. Demande une carte puissante." },
];

const label = (k: string) => (LABELS[k] ? t(LABELS[k]) : k.replace(/_/g, " ").replace(/^./, (c) => c.toUpperCase()));
const word = (v: Value) => (typeof v === "boolean" ? t(v ? "Activé" : "Désactivé") : WORDS[v] ? t(WORDS[v]) : v);

function Switch({ on: checked, name, onChange }: { on: boolean; name: string; onChange: (v: boolean) => void }) {
  return (
    <button type="button" role="switch" aria-checked={checked} aria-label={name} onClick={() => onChange(!checked)}
      className={`h-7 w-12 shrink-0 rounded-full p-1 transition-colors ${checked ? "bg-accent" : "bg-line"}`}>
      <span className={`block h-5 w-5 rounded-full transition-transform ${checked ? "translate-x-5 bg-[#1c0f16]" : "bg-dim"}`} />
    </button>
  );
}

function Stepper({ value, list, name, onChange }: { value: string; list: string[]; name: string; onChange: (v: string) => void }) {
  const all = list.includes(value) ? list : [...list, value];
  const i = all.indexOf(value);
  const arrow = (to: number, side: ReactNode, aria: string) => (
    <button type="button" aria-label={`${name} : ${aria}`} disabled={to < 0 || to >= all.length} onClick={() => onChange(all[to])}
      className="flex h-full w-10 items-center justify-center rounded-md text-dim transition-colors hover:bg-line hover:text-ink disabled:pointer-events-none disabled:opacity-25">{side}</button>
  );
  return (
    <div className="flex h-12 w-64 shrink-0 items-center rounded-lg bg-raised px-1 py-1">
      {arrow(i - 1, <ChevronLeft size={16} />, t("précédent"))}
      <div className="min-w-0 flex-1 text-center">
        <div className="truncate text-[13px] font-semibold">{word(value)}</div>
        <div className="mt-1 flex justify-center gap-1">{all.map((v) => <span key={v} className={`h-0.5 w-3 rounded ${v === value ? "bg-accent" : "bg-line"}`} />)}</div>
      </div>
      {arrow(i + 1, <ChevronRight size={16} />, t("suivant"))}
    </div>
  );
}

function Control({ item, onChange }: { item: Item; onChange: (v: Value) => void }) {
  const { key, value } = item;
  const name = label(key);
  if (typeof value === "boolean") return <Switch on={value} name={name} onChange={onChange} />;
  if (CHOICES[key]) return <Stepper value={value} list={CHOICES[key]} name={name} onChange={onChange} />;
  if (value === "on" || value === "off") return <Switch on={value === "on"} name={name} onChange={(v) => onChange(v ? "on" : "off")} />;
  if (LEVELS.includes(value)) return <Stepper value={value} list={LEVELS} name={name} onChange={onChange} />;
  return <input className="input !w-64 text-center" value={value} aria-label={name} onChange={(e) => onChange(e.target.value)} />;
}

const Panel = ({ title, children }: { title: string; children: ReactNode }) => (
  <section className="rounded-xl border border-line bg-bg p-4"><h3 className="mb-2 font-display text-[15px] font-semibold">{title}</h3>{children}</section>
);

export default function Graphics({ buildId, onClose }: { buildId: number; onClose: () => void }) {
  const { state, run, toast, confirm } = useApp();
  const build = state.builds.find((b) => b.id === buildId)!;
  const [gfx, setGfx] = useState<Gfx | null>(null);
  const [error, setError] = useState("");
  const [edits, setEdits] = useState<Record<string, Value>>({});
  const [show, setShow] = useState(false);
  const [mode, setMode] = useState("balanced");
  const [line, setLine] = useState("");
  const busy = state.preparing?.includes(buildId) ?? false;

  const load = () => call<Gfx>("gfx_get", { buildId }).then((g) => { setGfx(g); setEdits({}); }).catch((e) => setError(String(e)));
  useEffect(() => { void load(); }, [buildId]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    const stop = on<{ build_id: number; line: string }>("prepare", (p) => p.build_id === buildId && setLine(p.line));
    return () => { stop.then((f) => f()); };
  }, [buildId]);

  const item = (id: string, key: string, ini: boolean, saved: Value): Item => ({ id, key, ini, saved, value: edits[id] ?? saved });
  const items = gfx ? [
    ...Object.entries(gfx.launch).map(([k, v]) => item(`launch:${k}`, k, false, v)),
    ...gfx.settings.map((s) => item(`ini:${s.key}`, s.key, true, s.value)),
  ] : [];
  const changed = items.filter((i) => i.value !== i.saved);
  const put = (i: Item, v: Value) => setEdits((e) => { const next = { ...e, [i.id]: v }; if (v === i.saved) delete next[i.id]; return next; });

  const target = (i: Item, p: (typeof PRESETS)[number]) => (!i.ini ? null : i.key === "upscaler_mode" ? p.mode : i.key.endsWith("_quality") && LEVELS.includes(String(i.saved)) ? p.level : null);
  const active = PRESETS.find((p) => items.some((i) => target(i, p)) && items.every((i) => (target(i, p) ?? i.value) === i.value));
  const apply = (p: (typeof PRESETS)[number]) => items.forEach((i) => { const v = target(i, p); if (v) put(i, v); });
  const [hover, setHover] = useState<string | null>(null);
  const shown = PRESETS.find((p) => p.id === hover) ?? active;

  const grouped = new Set(["console", ...GROUPS.flatMap((g) => g[1])]);
  const sections = [
    ...GROUPS.slice(0, 5).map(([title, keys]) => [title, keys.flatMap((k) => items.filter((i) => i.key === k))] as const),
    ["Détails", items.filter((i) => !grouped.has(i.key))] as const,
    [GROUPS[5][0], GROUPS[5][1].flatMap((k) => items.filter((i) => i.key === k))] as const,
  ].filter(([, list]) => list.length);
  const consoleItem = items.find((i) => i.key === "console");

  const save = async () => {
    const settings = Object.fromEntries(changed.filter((i) => i.ini).map((i) => [i.key, String(i.value)]));
    const launch = Object.fromEntries(changed.filter((i) => !i.ini).map((i) => [i.key, i.value]));
    if ((await run(async () => { await call("gfx_save", { buildId, settings, launch }); return true; }, t("Enregistré"))) !== undefined) await load();
  };
  const prepare = async () => {
    type L = { needs_confirm: boolean; exe: string; hash: string };
    setLine(t("Démarrage…"));
    let r = await run(() => call<L>("shaders_prepare", { buildId, mode, confirmHash: null }));
    if (r?.needs_confirm) {
      const ok = await confirm(t("Premier lancement de cet exécutable"), <div className="selectable space-y-2 break-all text-xs"><p>{r.exe}</p><p className="text-dim">SHA-256 : {r.hash}</p></div>, t("Lancer"));
      if (!ok) return setLine("");
      const confirmHash = r.hash;
      r = await run(() => call<L>("shaders_prepare", { buildId, mode, confirmHash }));
    }
    if (!r) setLine("");
    else toast(t("Préparation des shaders lancée."));
  };

  const tab = (id: string, name: string, selected: boolean, onClick?: () => void) => (
    <button key={id} type="button" aria-pressed={selected} onClick={onClick} onMouseEnter={() => setHover(id)} onMouseLeave={() => setHover(null)}
      className={`h-14 flex-1 -skew-x-12 rounded-lg px-4 text-left transition-colors ${selected ? "bg-ink text-bg" : "bg-raised hover:bg-line"}`}>
      <span className="block skew-x-12 truncate font-display text-[17px] font-bold italic">{t(name)}</span>
    </button>
  );

  return (
    <Modal title={`${t("Graphismes")} — ${build.name}`} onClose={onClose} xl footer={<>
      <span className="mr-auto self-center text-xs text-dim">{t("Fermez le jeu et son lanceur avant d'enregistrer. La version précédente est conservée.")}</span>
      <Btn onClick={onClose}>{t("Fermer")}</Btn>
      <Btn variant="primary" disabled={!changed.length || busy} onClick={save}>{t("Enregistrer")}{changed.length ? ` (${changed.length})` : ""}</Btn>
    </>}>
      {error ? <Empty>{error}</Empty> : !gfx ? <p>{t("Analyse…")}</p> : (
        <div className="space-y-6">
          <div className="flex gap-2 px-2">
            {PRESETS.map((p) => tab(p.id, p.name, active?.id === p.id, () => apply(p)))}
            {tab("custom", "Personnalisé", !active)}
          </div>
          <div className="grid grid-cols-[minmax(0,1fr)_18rem] items-start gap-8">
            <div>
              {consoleItem && (
                <div className="mb-2 flex min-h-14 items-center justify-between gap-4">
                  <span className="font-semibold">{label("console")}{consoleItem.value !== consoleItem.saved && <span className="text-accent"> •</span>}</span>
                  <div className="flex gap-1.5">{[...new Set(["series-s", "series-x", String(consoleItem.value)])].map((v) => (
                    <button key={v} type="button" aria-pressed={consoleItem.value === v} onClick={() => put(consoleItem, v)}
                      className={`h-10 -skew-x-12 rounded-md px-5 transition-colors ${consoleItem.value === v ? "bg-ink text-bg" : "bg-raised hover:bg-line"}`}>
                      <span className="block skew-x-12 text-[13px] font-semibold">{word(v)}</span>
                    </button>
                  ))}</div>
                </div>
              )}
              {!gfx.settings_path && <p className="py-3 text-dim">{t("Aucun settings.ini : lancez le jeu une première fois.")}</p>}
              {sections.map(([title, list]) => (
                <section key={title} className="mt-5">
                  <h3 className="mb-1 font-display text-base font-bold">{t(title)}</h3>
                  {list.map((i) => (
                    <div key={i.id} className="flex min-h-15 items-center justify-between gap-4 border-b border-line/50">
                      <span className="min-w-0 truncate font-medium" title={i.key}>{label(i.key)}{i.value !== i.saved && <span className="text-accent"> •</span>}</span>
                      <Control item={i} onChange={(v) => put(i, v)} />
                    </div>
                  ))}
                </section>
              ))}
              <p className="selectable mt-4 break-all text-[11px] text-dim">{gfx.settings_path}<br />{gfx.config_path}</p>
            </div>

            <aside className="sticky top-0 space-y-3">
              <Panel title={t(shown?.name ?? "Personnalisé")}>
                <p className="text-[13px] text-dim">{t(shown?.text ?? "Vos propres réglages.")}</p>
                {shown && (
                  <dl className="mt-3 space-y-1 text-[13px]">
                    {items.filter((i) => target(i, shown)).slice(0, 8).map((i) => <div key={i.id} className="flex justify-between gap-2"><dt className="truncate text-dim">{label(i.key)}</dt><dd className="shrink-0 font-semibold">{word(target(i, shown)!)}</dd></div>)}
                  </dl>
                )}
              </Panel>
              <Btn className="w-full !justify-start" disabled={!changed.length} onClick={() => setShow(!show)}>{t("Voir les modifications")} ({changed.length})</Btn>
              {show && changed.length > 0 && (
                <ul className="max-h-52 space-y-1 overflow-auto rounded-xl border border-line bg-bg p-3 text-xs">
                  {changed.map((i) => <li key={i.id} className="flex justify-between gap-2"><span className="truncate text-dim">{label(i.key)}</span><span className="shrink-0">{word(i.saved)} → <b>{word(i.value)}</b></span></li>)}
                </ul>
              )}
              <Btn variant="plain" className="w-full !justify-start" icon={<RotateCcw size={14} />} disabled={!changed.length} onClick={() => setEdits({})}>{t("Annuler les modifications")}</Btn>

              <Panel title={t("Précharger les shaders")}>
                <p className="mb-3 text-xs text-dim">{t("À faire avant de jouer. Cela peut durer plusieurs minutes.")}</p>
                <Stepper value={mode} list={CHOICES.prepareMode} name={t("Précharger les shaders")} onChange={setMode} />
                <div className="mt-2">
                  {busy ? <Btn variant="danger" className="w-full" onClick={() => run(() => call("shaders_cancel", { buildId }))}>{t("Arrêter")}</Btn>
                    : <Btn variant="primary" className="w-full" disabled={!!changed.length} onClick={prepare}>{t("Précharger maintenant")}</Btn>}
                </div>
                {!!changed.length && !busy && <p className="mt-2 text-xs text-dim">{t("Enregistrez d'abord vos réglages.")}</p>}
                {busy && <p className="mt-2 text-xs text-accent">{t("En cours…")}</p>}
                {line && <p className="selectable mt-2 truncate font-mono text-[11px] text-dim" title={line}>{line}</p>}
              </Panel>
            </aside>
          </div>
        </div>
      )}
    </Modal>
  );
}
