import { FileText, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { call, pickSave } from "../lib/api";
import { bytes, dateTime, duration } from "../lib/format";
import { t } from "../lib/i18n";
import type { AppState, FileRef } from "../lib/types";
import { Badge, Btn, Card, Empty, H2, Note, Select, Title, useApp } from "../lib/ui";

type Level = "error" | "warn" | "info";
type Line = { level: Level; text: string };
type Analysis = { groups: { level: Level; sample: string; count: number }[]; mods: { name: string; enabled: boolean; count: number }[]; lines: number };
type Crash = { time: number; kind: "crash" | "hang"; app: string; module: string; code: string; offset: string; meaning: string };
type ActivityData = { processes: { pid: number; name: string; cpu: number; memory: number; seconds: number }[]; files: { mtime: number; size: number; path: string }[]; total: number };

const debug = <T,>(action: string, args: Record<string, unknown>) => call<T>("debug", { request: { action, ...args } });
const TABS = ["Journaux", "Recherche", "Plantages", "Activité", "Dépendances", "Sessions"] as const;
const color: Record<Level, string> = { error: "text-danger", warn: "text-warn", info: "text-dim" };
const MAX_LINES = 3000;

export default function Debug() {
  const { state, run } = useApp();
  const [buildId, setBuild] = useState(state.builds.find((b) => state.running.includes(b.id))?.id ?? state.builds[0]?.id ?? 0);
  const [tab, setTab] = useState<(typeof TABS)[number]>("Journaux");
  const build = state.builds.find((b) => b.id === buildId);
  if (!build) return <div><Title>{t("Débogage")}</Title><Empty>{t("Ajoutez d'abord une installation.")}</Empty></div>;
  const short = (path: string) => (path.toLowerCase().startsWith(build.runtime_dir.toLowerCase()) ? path.slice(build.runtime_dir.length + 1) : path.split(/[\\/]/).slice(-2).join("/"));
  return (
    <div>
      <Title actions={<>
        <Select value={buildId} onChange={setBuild} options={state.builds.map((b) => [b.id, b.name])} />
        <Btn icon={<FileText size={15} />} onClick={async () => {
          const dest = await pickSave(`diagnostic-${build.name}.md`, "md");
          if (dest) await run(() => debug("report", { build_id: buildId, dest }), t("Rapport exporté"));
        }}>{t("Rapport de diagnostic")}</Btn>
      </>}>{t("Débogage")}</Title>
      <div className="mb-5 flex gap-1 border-b border-line">{TABS.map((x) => <button key={x} onClick={() => setTab(x)} className={`-mb-px border-b-2 px-3 py-2 text-[13px] transition-colors ${tab === x ? "border-accent text-ink" : "border-transparent text-dim hover:text-ink"}`}>{t(x)}</button>)}</div>
      {tab === "Journaux" ? <Logs key={buildId} buildId={buildId} short={short} />
        : tab === "Recherche" ? <Search key={buildId} buildId={buildId} short={short} />
          : tab === "Plantages" ? <Crashes key={buildId} buildId={buildId} />
            : tab === "Activité" ? <Activity key={buildId} buildId={buildId} sessions={state.sessions} short={short} />
              : tab === "Dépendances" ? <Dependencies buildId={buildId} />
                : <Sessions key={buildId} buildId={buildId} sessions={state.sessions} short={short} />}
    </div>
  );
}

type Short = (path: string) => string;

function Lines({ lines, follow }: { lines: Line[]; follow?: boolean }) {
  const box = useRef<HTMLPreElement>(null);
  useEffect(() => { if (follow && box.current) box.current.scrollTop = box.current.scrollHeight; }, [lines, follow]);
  return (
    <pre ref={box} className="selectable h-[55vh] overflow-auto rounded-lg border border-line bg-bg p-2 text-[11px] leading-4">
      {lines.map((l, i) => <div key={i} className={`whitespace-pre-wrap break-all ${color[l.level]}`}>{l.text}</div>)}
    </pre>
  );
}

function Logs({ buildId, short }: { buildId: number; short: Short }) {
  const { run } = useApp();
  const [files, setFiles] = useState<FileRef[] | null>(null);
  const [path, setPath] = useState("");
  const [lines, setLines] = useState<Line[]>([]);
  const [live, setLive] = useState(true);
  const [level, setLevel] = useState<"all" | "warn" | "error">("all");
  const [filter, setFilter] = useState("");
  const [analysis, setAnalysis] = useState<Analysis | null>(null);
  const [error, setError] = useState("");
  const offset = useRef(0);

  const list = useCallback(async () => {
    const r = await run(() => debug<FileRef[]>("logs", { build_id: buildId }));
    setFiles(r ?? []);
    if (r?.length) setPath((p) => p || r[0].path);
  }, [run, buildId]);
  useEffect(() => { void list(); }, [list]);

  useEffect(() => {
    if (!path) return;
    offset.current = 0; setLines([]); setAnalysis(null); setError("");
  }, [path]);
  // Lecture continue : un seul appel à la fois.
  useEffect(() => {
    if (!path) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const read = async () => {
      try {
        const r = await debug<{ offset: number; reset: boolean; lines: Line[] }>("tail", { build_id: buildId, path, offset: offset.current });
        if (stopped) return;
        offset.current = r.offset;
        if (r.reset) setLines(r.lines.slice(-MAX_LINES));
        else if (r.lines.length) setLines((v) => [...v, ...r.lines].slice(-MAX_LINES));
        setError("");
      } catch (e) { if (!stopped) setError(String(e)); }
      if (!stopped && live) timer = setTimeout(read, 1000);
    };
    void read();
    return () => { stopped = true; clearTimeout(timer); };
  }, [buildId, path, live]);

  const shown = lines.filter((l) => (level === "all" || l.level === "error" || (level === "warn" && l.level === "warn")) && l.text.toLowerCase().includes(filter.toLowerCase()));
  if (files && !files.length) return <Empty>{t("Aucun journal.")}</Empty>;
  return (
    <div className="flex items-start gap-4">
      <Card className="w-60 shrink-0 !p-2">
        <Btn variant="plain" className="w-full" icon={<RefreshCw size={14} />} onClick={list}>{t("Actualiser")}</Btn>
        <ul className="mt-1 max-h-[60vh] overflow-auto">{files?.map((f) => (
          <li key={f.path}><button title={f.path} onClick={() => setPath(f.path)} className={`w-full rounded-md px-2 py-1 text-left ${path === f.path ? "bg-raised text-ink" : "text-dim hover:text-ink"}`}>
            <div className="truncate text-[12px]">{short(f.path)}</div><div className="text-[11px] text-dim">{dateTime(f.mtime)} · {bytes(f.size)}</div>
          </button></li>
        ))}</ul>
      </Card>
      <Card className="min-w-0 flex-1 !p-3">
        <div className="mb-2 flex flex-wrap items-center gap-2">
          <label className="flex items-center gap-2 text-[13px]"><input type="checkbox" checked={live} onChange={(e) => setLive(e.target.checked)} />{t("En direct")}</label>
          <Select value={level} onChange={setLevel} options={[["all", t("Toutes les lignes")], ["warn", t("Alertes et erreurs")], ["error", t("Erreurs")]]} />
          <input className="input !w-44" placeholder={t("Filtrer")} value={filter} onChange={(e) => setFilter(e.target.value)} />
          <Btn className="ml-auto" variant={analysis ? "ghost" : "primary"} disabled={!path} onClick={async () => setAnalysis(analysis ? null : (await run(() => debug<Analysis>("analyze", { build_id: buildId, path }))) ?? null)}>{analysis ? t("Revenir aux lignes") : t("Analyser")}</Btn>
        </div>
        {error && <Note className="mb-2">{error}</Note>}
        {!analysis ? <Lines lines={shown} follow={live} /> : (
          <div className="max-h-[55vh] overflow-auto">
            {analysis.mods.length > 0 && <div className="mb-3">
              <H2>{t("Mods mentionnés dans les erreurs")}</H2>
              <div className="flex flex-wrap gap-2">{analysis.mods.map((m) => <Badge key={m.name} tone={m.enabled ? "warn" : "dim"}>{m.name} · {m.count}</Badge>)}</div>
              <p className="mt-1 text-xs text-dim">{t("Une mention n'établit pas que le mod est en cause.")}</p>
            </div>}
            <H2>{analysis.groups.length} {t("message(s) distinct(s)")}</H2>
            {!analysis.groups.length && <p className="text-dim">{t("Aucune erreur ni alerte dans la partie analysée.")}</p>}
            <ul className="selectable text-[11px]">{analysis.groups.map((g, i) => <li key={i} className="flex gap-2 border-b border-line/50 py-1"><span className="w-10 shrink-0 text-right text-dim">{g.count}×</span><span className={`break-all ${color[g.level]}`}>{g.sample}</span></li>)}</ul>
          </div>
        )}
      </Card>
    </div>
  );
}

function Search({ buildId, short }: { buildId: number; short: Short }) {
  const { run } = useApp();
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<(Line & { path: string })[] | null>(null);
  const go = async () => query.trim().length > 1 && setHits((await run(() => debug<(Line & { path: string })[]>("search", { build_id: buildId, query }))) ?? null);
  return (
    <div className="space-y-3">
      <div className="flex gap-2"><input autoFocus className="input max-w-md" placeholder={t("Chercher dans tous les journaux")} value={query} onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === "Enter" && go()} />
        <Btn variant="primary" disabled={query.trim().length < 2} onClick={go}>{t("Rechercher")}</Btn></div>
      {hits && <Card><H2>{hits.length} {t("résultat(s)")}</H2>
        <ul className="selectable text-[11px]">{hits.map((h, i) => <li key={i} className="border-b border-line/50 py-1"><div className="text-dim">{short(h.path)}</div><div className={`break-all ${color[h.level]}`}>{h.text}</div></li>)}</ul></Card>}
    </div>
  );
}

const CrashList = ({ crashes }: { crashes: Crash[] }) => (
  <ul className="selectable">{crashes.map((c, i) => (
    <li key={i} className="border-b border-line/50 py-2">
      <div className="flex flex-wrap items-center gap-2"><Badge tone="error">{c.kind === "crash" ? t("Plantage") : t("Ne répondait plus")}</Badge><span>{c.app}</span><span className="ml-auto text-xs text-dim">{dateTime(c.time)}</span></div>
      {c.kind === "crash" && <div className="mt-1 text-xs text-dim">{t("Module")} : {c.module} · {t("Code")} : {c.code} · {t("Décalage")} : {c.offset}{c.meaning && <div>{t(c.meaning)}</div>}</div>}
    </li>
  ))}</ul>
);

function useCrashes(buildId: number) {
  const { run } = useApp();
  const [crashes, setCrashes] = useState<Crash[] | null>(null);
  useEffect(() => { void run(() => debug<Crash[]>("crashes", { build_id: buildId })).then((r) => setCrashes(r ?? [])); }, [run, buildId]);
  return crashes;
}

function Crashes({ buildId }: { buildId: number }) {
  const crashes = useCrashes(buildId);
  return (
    <div className="space-y-3">
      <p className="text-dim">{t("Lu dans le journal « Application » de Windows, qui ne garde qu'un historique limité.")}</p>
      {crashes && !crashes.length ? <Empty>{t("Windows n'a signalé aucun plantage de ce jeu.")}</Empty> : crashes && <Card><CrashList crashes={crashes} /></Card>}
    </div>
  );
}

function Activity({ buildId, sessions, short }: { buildId: number; sessions: AppState["sessions"]; short: Short }) {
  const last = sessions.filter((s) => s.build_id === buildId).sort((a, b) => b.start - a.start)[0];
  const [window_, setWindow] = useState(10);
  const [data, setData] = useState<ActivityData | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const read = async () => {
      const since = window_ === 0 && last ? last.start : Math.floor(Date.now() / 1000) - (window_ || 10) * 60;
      try { const r = await debug<ActivityData>("activity", { build_id: buildId, since }); if (!stopped) { setData(r); setError(""); } }
      catch (e) { if (!stopped) setError(String(e)); }
      if (!stopped) timer = setTimeout(read, 4000);
    };
    void read();
    return () => { stopped = true; clearTimeout(timer); };
  }, [buildId, window_, last?.start]);
  return (
    <div className="space-y-3">
      {error && <Note>{error}</Note>}
      <Card><H2>{t("Processus")}</H2>
        {!data?.processes.length ? <p className="text-dim">{t("Aucun processus de cette build n'est lancé.")}</p> :
          <table className="table text-[13px]"><thead><tr><th>{t("Programme")}</th><th>PID</th><th>CPU</th><th>{t("Mémoire")}</th><th>{t("Durée")}</th></tr></thead>
            <tbody>{data.processes.map((p) => <tr key={p.pid}><td>{p.name}</td><td>{p.pid}</td><td>{p.cpu.toFixed(0)} %</td><td>{bytes(p.memory)}</td><td>{duration(p.seconds)}</td></tr>)}</tbody></table>}
      </Card>
      <Card>
        <div className="mb-3 flex items-center justify-between gap-3"><h2 className="font-display text-[15px] font-semibold">{data?.total ?? 0} {t("fichier(s) modifié(s)")}</h2>
          <Select value={window_} onChange={setWindow} options={[[10, t("10 dernières minutes")], [60, t("Dernière heure")], ...(last ? [[0, t("Depuis la dernière partie")] as [number, string]] : [])]} /></div>
        <ul className="selectable max-h-80 overflow-auto text-xs">{data?.files.map((f) => <li key={f.path} className="flex justify-between gap-3 border-b border-line/50 py-1"><span className="break-all">{short(f.path)}</span><span className="shrink-0 text-dim">{dateTime(f.mtime)} · {bytes(f.size)}</span></li>)}</ul>
        <p className="mt-2 text-xs text-dim">{t("Mandy voit les fichiers modifiés, pas les lectures ni le programme qui les a écrits.")}</p>
      </Card>
    </div>
  );
}

function Dependencies({ buildId }: { buildId: number }) {
  const { state, go } = useApp();
  const list = state.conflicts.filter((c) => c.build_id === buildId);
  const kinds: Record<string, string> = { same_path: "Même fichier", missing_dependency: "Dépendance absente", incompatible: "Mods incompatibles", missing_file: "Fichier absent", modified_file: "Fichier modifié" };
  if (!list.length) return <Empty>{t("Aucun conflit ni dépendance manquante détecté d'après les informations des mods.")}</Empty>;
  return (
    <Card>
      <ul className="selectable">{list.map((c, i) => <li key={i} className="border-b border-line/50 py-2">
        <div className="flex flex-wrap items-center gap-2"><Badge tone="warn">{t(kinds[c.kind] ?? c.kind)}</Badge><span>{c.mods.join(", ")}</span></div>
        <div className="mt-1 break-all text-xs text-dim">{c.detail} — {c.solution}</div></li>)}</ul>
      <div className="mt-3 text-right"><Btn onClick={() => go("mods")}>{t("Ouvrir les mods")}</Btn></div>
    </Card>
  );
}

function Sessions({ buildId, sessions, short }: { buildId: number; sessions: AppState["sessions"]; short: Short }) {
  const { run } = useApp();
  const list = sessions.filter((s) => s.build_id === buildId).sort((a, b) => b.start - a.start);
  const [id, setId] = useState(list[0]?.id ?? 0);
  const [files, setFiles] = useState<FileRef[]>([]);
  const crashes = useCrashes(buildId);
  useEffect(() => { void run(() => debug<FileRef[]>("logs", { build_id: buildId })).then((r) => setFiles(r ?? [])); }, [run, buildId]);
  const s = list.find((x) => x.id === id);
  if (!s) return <Empty>{t("Aucune partie enregistrée pour cette build.")}</Empty>;
  const end = (s.end ?? Math.floor(Date.now() / 1000)) + 120;
  const written = files.filter((f) => f.mtime >= s.start && f.mtime <= end);
  const during = (crashes ?? []).filter((c) => c.time >= s.start && c.time <= end);
  return (
    <div className="space-y-3">
      <Select value={id} onChange={setId} options={list.map((x) => [x.id, `${dateTime(x.start)} · ${duration(x.duration)}${x.profile_name ? ` · ${x.profile_name}` : ""}`])} />
      <Card><H2>{t("Journaux écrits pendant cette partie")}</H2>
        {!written.length ? <p className="text-dim">{t("Aucun : un journal réécrit depuis ne garde pas la trace d'une ancienne partie.")}</p> :
          <ul className="selectable text-xs">{written.map((f) => <li key={f.path} className="flex justify-between gap-3 py-1"><span className="break-all">{short(f.path)}</span><span className="shrink-0 text-dim">{dateTime(f.mtime)}</span></li>)}</ul>}
      </Card>
      <Card><H2>{t("Plantages pendant cette partie")}</H2>{during.length ? <CrashList crashes={during} /> : <p className="text-dim">{t("Aucun signalé par Windows.")}</p>}</Card>
    </div>
  );
}
