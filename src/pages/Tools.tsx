import { File, Folder } from "lucide-react";
import { useState } from "react";
import { call, pickFolder, pickSave } from "../lib/api";
import { bytes, dateTime } from "../lib/format";
import { t } from "../lib/i18n";
import type { FileRef } from "../lib/types";
import { Btn, Card, Empty, H2, Meter, Select, Title, useApp } from "../lib/ui";

const TABS = ["Stockage", "Comparateur", "Journaux", "Configurations", "Nettoyage", "Historique"] as const;
type Entry = { name: string; size: number; is_dir: boolean };
type Cmp = { only_a: number; only_b: number; same: number; different: number; date_only: number; diffs: { rel: string; kind: string; size_a: number | null; size_b: number | null; mtime_a: number | null; mtime_b: number | null }[] };

export default function Tools() {
  const { state, run } = useApp();
  const [tab, setTab] = useState<(typeof TABS)[number]>("Stockage");
  const [buildId, setBuild] = useState(state.builds[0]?.id ?? 0);
  const build = state.builds.find((b) => b.id === buildId);
  return (
    <div>
      <Title actions={<>
        {build && <Select value={buildId} onChange={setBuild} options={state.builds.map((x) => [x.id, x.name])} />}
        <Btn onClick={async () => { const path = await pickSave("rapport-mandy.md", "md"); if (path) await run(() => call("export_report", { path }), t("Rapport exporté")); }}>{t("Exporter un rapport")}</Btn>
      </>}>{t("Outils")}</Title>
      <div className="mb-5 flex gap-1 border-b border-line">{TABS.map((x) => <button key={x} onClick={() => setTab(x)} className={`-mb-px border-b-2 px-3 py-2 text-[13px] transition-colors ${tab === x ? "border-accent text-ink" : "border-transparent text-dim hover:text-ink"}`}>{t(x)}</button>)}</div>
      {tab === "Comparateur" ? <Compare /> : tab === "Nettoyage" ? <Cleanup /> : tab === "Historique" ? (
        <Card><ul>{state.history.map((h, i) => <li key={i} className="flex justify-between gap-3 border-b border-line/50 py-1"><span className="selectable break-all">{h.message}</span><span className="shrink-0 text-xs text-dim">{dateTime(h.ts)}</span></li>)}</ul></Card>
      ) : !build ? <Empty>{t("Ajoutez d'abord une installation.")}</Empty>
        : tab === "Stockage" ? <Storage key={buildId} dirs={[build.runtime_dir, build.game_dir, ...build.save_paths].filter(Boolean)} />
          : tab === "Journaux" ? <Logs key={buildId} buildId={buildId} /> : <Configs key={buildId} buildId={buildId} files={build.config_paths} />}
    </div>
  );
}

function Storage({ dirs }: { dirs: string[] }) {
  const { run } = useApp();
  const [dir, setDir] = useState(dirs[0]);
  const [data, setData] = useState<{ top: Entry[]; big: FileRef[] } | null>(null);
  const analyse = async (d: string) => {
    setDir(d); setData(null);
    const r = await run(async () => ({ top: await call<Entry[]>("top_entries", { dir: d }), big: await call<FileRef[]>("largest_files", { dir: d }) }));
    if (r) setData(r);
  };
  const total = data?.top.reduce((a, e) => a + e.size, 0) ?? 0;
  return (
    <div className="space-y-3">
      <div className="flex flex-wrap gap-2">{dirs.map((d) => <Btn key={d} className="max-w-full !shrink overflow-hidden" title={d} variant={d === dir ? "ghost" : "plain"} onClick={() => analyse(d)}>{d}</Btn>)}
        <Btn onClick={() => run(() => call("open_folder", { path: dir }))}>{t("Ouvrir dans l'Explorateur")}</Btn>
        <Btn variant="primary" onClick={() => analyse(dir)}>{t("Analyser")}</Btn></div>
      {data && <>
        <Card><H2>{t("Répartition")} — {bytes(total)}</H2>{data.top.slice(0, 30).map((e) => <div key={e.name} className="mb-1.5"><div className="flex justify-between text-xs"><span className="flex items-center gap-1.5">{e.is_dir ? <Folder size={12} className="text-dim" /> : <File size={12} className="text-dim" />}{e.name}</span><span className="text-dim">{bytes(e.size)}</span></div><Meter className="mt-1" value={total ? (e.size / total) * 100 : 0} /></div>)}</Card>
        <Card><H2>{t("Fichiers les plus volumineux")}</H2><ul className="selectable text-xs">{data.big.map((f) => <li key={f.path} className="flex justify-between gap-3 border-b border-line/50 py-1"><span className="break-all">{f.path}</span><span className="shrink-0">{bytes(f.size)}</span></li>)}</ul></Card>
      </>}
    </div>
  );
}

function Compare() {
  const { state, run } = useApp();
  const [a, setA] = useState(state.builds[0]?.runtime_dir ?? "");
  const [b, setB] = useState(state.builds[1]?.runtime_dir ?? "");
  const [hashes, setHashes] = useState(true);
  const [res, setRes] = useState<Cmp | null>(null);
  const [busy, setBusy] = useState(false);
  const picker = (label: string, v: string, set: (s: string) => void) => (
    <div className="flex items-center gap-2"><b className="w-4">{label}</b><input className="input" value={v} onChange={(e) => set(e.target.value)} />
      <Btn onClick={async () => { const d = await pickFolder(); if (d) set(d); }}>{t("Parcourir")}</Btn></div>
  );
  const names: Record<string, string> = { only_a: "A uniquement", only_b: "B uniquement", content: "Contenu différent", date: "Date différente" };
  return (
    <div className="space-y-3">
      {picker("A", a, setA)}{picker("B", b, setB)}
      <div className="flex items-center gap-3"><label className="flex gap-2"><input type="checkbox" checked={hashes} onChange={(e) => setHashes(e.target.checked)} />{t("Comparer les empreintes (≤ 256 Mo)")}</label>
        <Btn variant="primary" disabled={busy || !a || !b} onClick={async () => { setBusy(true); setRes((await run(() => call<Cmp>("compare_builds", { a, b, hashes }))) ?? null); setBusy(false); }}>{busy ? t("Comparaison…") : t("Comparer")}</Btn></div>
      {res && <Card>
        <p className="mb-2">{res.only_a} {t("dans A seulement")} · {res.only_b} {t("dans B seulement")} · {res.different} {t("différents")} · {res.date_only} {t("date seule")} · {res.same} {t("identiques")}</p>
        <p className="mb-2 text-xs text-dim">{t("Une différence n'est pas forcément un problème.")}</p>
        <table className="selectable w-full text-xs"><tbody>{res.diffs.slice(0, 600).map((d) => <tr key={d.rel} className="border-t border-line/50"><td className="w-32 py-1 text-accent">{t(names[d.kind])}</td><td className="break-all">{d.rel}</td><td className="whitespace-nowrap text-right text-dim">{d.size_a != null ? bytes(d.size_a) : "—"} / {d.size_b != null ? bytes(d.size_b) : "—"}</td><td className="whitespace-nowrap pl-2 text-right text-dim">{dateTime(d.mtime_a)} / {dateTime(d.mtime_b)}</td></tr>)}</tbody></table>
      </Card>}
    </div>
  );
}

function Logs({ buildId }: { buildId: number }) {
  const { run } = useApp();
  const [files, setFiles] = useState<FileRef[] | null>(null);
  const [view, setView] = useState<{ path: string; problems: string[]; tail: string[] } | null>(null);
  return (
    <div className="space-y-3">
      <Btn variant="primary" onClick={async () => setFiles((await run(() => call<FileRef[]>("logs", { buildId }))) ?? null)}>{t("Rechercher les journaux")}</Btn>
      {files && <Card><ul>{files.slice(0, 40).map((f) => <li key={f.path}><button className="flex w-full justify-between gap-3 rounded px-2 py-1 text-left text-xs hover:bg-raised" onClick={async () => { const v = await run(() => call<{ problems: string[]; tail: string[] }>("read_log", { buildId, path: f.path })); if (v) setView({ path: f.path, ...v }); }}><span className="break-all">{f.path}</span><span className="shrink-0 text-dim">{bytes(f.size)} · {dateTime(f.mtime)}</span></button></li>)}</ul>{!files.length && <p className="text-dim">{t("Aucun journal.")}</p>}</Card>}
      {view && <Card><H2>{view.problems.length} {t("ligne(s) signalant un problème")}</H2>
        <pre className="max-h-64 overflow-auto whitespace-pre-wrap text-[11px] text-warn">{view.problems.join("\n") || "—"}</pre>
        <H2>{t("Fin du journal")}</H2><pre className="max-h-80 overflow-auto whitespace-pre-wrap text-[11px] text-dim">{view.tail.join("\n")}</pre></Card>}
    </div>
  );
}

function Configs({ buildId, files }: { buildId: number; files: string[] }) {
  const { run, confirm } = useApp();
  const [open, setOpen] = useState<{ path: string; content: string } | null>(null);
  return (
    <div className="space-y-3">
      {!files.length && <Empty>{t("Aucun fichier de configuration déclaré dans la fiche de la build.")}</Empty>}
      <div className="flex flex-wrap gap-2">{files.map((path) => <Btn key={path} onClick={async () => { const content = await run(() => call<string>("read_config", { buildId, path })); if (content !== undefined) setOpen({ path, content }); }}>{path.split(/[\\/]/).pop()}</Btn>)}</div>
      {open && <Card><p className="selectable mb-2 break-all text-xs text-dim">{open.path}</p>
        <textarea spellCheck={false} className="input h-96 font-mono text-xs" value={open.content} onChange={(e) => setOpen({ ...open, content: e.target.value })} />
        <div className="mt-2 text-right"><Btn variant="primary" onClick={async () => { if (await confirm(t("Écrire ce fichier ?"), t("La version actuelle est conservée dans les données de l'application."))) await run(() => call("write_config", { buildId, ...open }), t("Enregistré")); }}>{t("Enregistrer")}</Btn></div></Card>}
    </div>
  );
}

function Cleanup() {
  const { run, confirm, toast } = useApp();
  const [files, setFiles] = useState<FileRef[] | null>(null);
  const [sel, setSel] = useState<Set<string>>(new Set());
  const load = async () => { const f = await run(() => call<FileRef[]>("temp_files")); if (f) { setFiles(f); setSel(new Set()); } };
  const size = files?.filter((f) => sel.has(f.path)).reduce((a, f) => a + f.size, 0) ?? 0;
  return (
    <div className="space-y-3">
      <p className="text-dim">{t("Seuls les vidages mémoire, journaux de crash et fichiers de transit sont proposés. Aucun fichier du jeu.")}</p>
      <div className="flex gap-2"><Btn variant="primary" onClick={load}>{t("Rechercher")}</Btn>
        {files && files.length > 0 && <><Btn onClick={() => setSel(new Set(files.map((f) => f.path)))}>{t("Tout cocher")}</Btn>
          <Btn variant="danger" disabled={!sel.size} onClick={async () => { if (await confirm(t("Supprimer définitivement ?"), `${sel.size} ${t("fichier(s)")} — ${bytes(size)}`, t("Supprimer"))) { const r = await run(() => call<[number, number]>("clean", { selected: [...sel] })); if (r) toast(`${r[0]} ${t("fichier(s) supprimé(s)")} · ${bytes(r[1])}`); await load(); } }}>{t("Supprimer la sélection")} ({bytes(size)})</Btn></>}</div>
      {files && <Card>{!files.length && <p className="text-dim">{t("Rien à nettoyer.")}</p>}<ul className="text-xs">{files.map((f) => <li key={f.path}><label className="flex gap-2 py-1"><input type="checkbox" checked={sel.has(f.path)} onChange={() => setSel((s) => { const n = new Set(s); n.has(f.path) ? n.delete(f.path) : n.add(f.path); return n; })} /><span className="flex-1 break-all">{f.path}</span><span>{bytes(f.size)}</span></label></li>)}</ul></Card>}
    </div>
  );
}
