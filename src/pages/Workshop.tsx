import { json } from "@codemirror/lang-json";
import { javascript } from "@codemirror/lang-javascript";
import { xml } from "@codemirror/lang-xml";
import { StreamLanguage } from "@codemirror/language";
import { lua } from "@codemirror/legacy-modes/mode/lua";
import { properties } from "@codemirror/legacy-modes/mode/properties";
import { toml } from "@codemirror/legacy-modes/mode/toml";
import { yaml } from "@codemirror/legacy-modes/mode/yaml";
import { vscodeDark } from "@uiw/codemirror-theme-vscode";
import CodeMirror from "@uiw/react-codemirror";
import { FileArchive, FilePlus2, FolderInput, FolderOpen, Package, Plus, Save } from "lucide-react";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { call, pickFile, pickFolder, pickSave } from "../lib/api";
import { bytes, dateTime } from "../lib/format";
import { t } from "../lib/i18n";
import { Badge, Btn, Card, Empty, Field, H2, Modal, Note, Select, Title, useApp } from "../lib/ui";

type Manifest = { name: string; version: string; author: string; description: string; url: string; requires: string[]; incompatible: string[] };
type Detail = {
  id: string; path: string; manifest: Manifest;
  files: { path: string; size: number }[];
  versions: { id: string; version: string; label: string; created: number; files: number }[];
  history: { ts: number; message: string }[];
  git: { available: boolean; repo: boolean; changes: string[]; log: string[] };
};
type Doc = { path: string; text: string | null; saved: string; size: number; sha256: string };
type Line = { tag: "+" | "-" | " "; text: string };

const dev = <T,>(action: string, args: Record<string, unknown> = {}) => call<T>("dev", { request: { action, ...args } });
const TABS = ["Fichiers", "Informations", "Versions", "Git", "Historique"] as const;
// Le texte non enregistré survit à un changement de page (pas à la fermeture de Mandy).
const drafts = new Map<string, Doc>();
let lastProject = "";

const LANGUAGES: Record<string, () => ReturnType<typeof json> | ReturnType<typeof StreamLanguage.define>> = {
  json: () => json(), js: () => javascript(), ts: () => javascript({ typescript: true }), xml: () => xml(), meta: () => xml(),
  lua: () => StreamLanguage.define(lua), luau: () => StreamLanguage.define(lua), ini: () => StreamLanguage.define(properties),
  cfg: () => StreamLanguage.define(properties), toml: () => StreamLanguage.define(toml), yaml: () => StreamLanguage.define(yaml), yml: () => StreamLanguage.define(yaml),
};
const language = (path: string) => { const l = LANGUAGES[path.split(".").pop()!.toLowerCase()]; return l ? [l()] : []; };

/** Demande un texte court (nom de projet, chemin de fichier, libellé). */
function Ask({ title, label, initial = "", action, extra, onClose, onOk }: { title: string; label: string; initial?: string; action: string; extra?: ReactNode; onClose: () => void; onOk: (v: string) => void }) {
  const [value, setValue] = useState(initial);
  const ok = () => value.trim() && onOk(value.trim());
  return (
    <Modal title={title} onClose={onClose} footer={<><Btn onClick={onClose}>{t("Annuler")}</Btn><Btn variant="primary" disabled={!value.trim()} onClick={ok}>{action}</Btn></>}>
      <Field label={label}><input autoFocus className="input" value={value} onChange={(e) => setValue(e.target.value)} onKeyDown={(e) => e.key === "Enter" && ok()} /></Field>
      {extra}
    </Modal>
  );
}

export default function Workshop() {
  const { run, toast } = useApp();
  const [projects, setProjects] = useState<{ id: string; name: string; version: string }[] | null>(null);
  const [root, setRoot] = useState("");
  const [detail, setDetail] = useState<Detail | null>(null);
  const [tab, setTab] = useState<(typeof TABS)[number]>("Fichiers");
  const [creating, setCreating] = useState(false);
  const [script, setScript] = useState(true);

  const open = useCallback(async (id: string) => {
    lastProject = id;
    setDetail(id ? (await run(() => dev<Detail>("project", { project: id }))) ?? null : null);
  }, [run]);
  const load = useCallback(async (select?: string) => {
    const r = await run(() => dev<{ root: string; projects: { id: string; name: string; version: string }[] }>("list"));
    if (!r) return setProjects([]);
    setProjects(r.projects); setRoot(r.root);
    await open(r.projects.find((p) => p.id === (select ?? lastProject))?.id ?? r.projects[0]?.id ?? "");
  }, [run, open]);
  useEffect(() => { void load(); }, [load]);

  const importFrom = async (source: string | null) => {
    if (!source) return;
    const id = await run(() => dev<string>("import", { source }), t("Projet importé"));
    if (id) await load(id);
  };
  const pack = async () => {
    const m = detail!.manifest;
    const dest = await pickSave(`${detail!.id}-${m.version}.zip`, "zip");
    if (!dest) return;
    const n = await run(() => dev<number>("package", { project: detail!.id, dest }));
    if (n !== undefined) { toast(`${t("Paquet créé")} : ${n} ${t("fichier(s)")}`); await open(detail!.id); }
  };

  return (
    <div>
      <Title actions={<>
        {detail && projects && <Select value={detail.id} onChange={(id) => void open(id)} options={projects.map((p) => [p.id, `${p.name} ${p.version}`])} />}
        <Btn icon={<Plus size={15} />} onClick={() => setCreating(true)}>{t("Nouveau projet")}</Btn>
        <Btn icon={<FolderInput size={15} />} onClick={async () => importFrom(await pickFolder())}>{t("Importer un dossier")}</Btn>
        <Btn icon={<FileArchive size={15} />} onClick={async () => importFrom(await pickFile(["zip", "7z", "rar"]))}>{t("Importer une archive")}</Btn>
      </>}>{t("Atelier")}</Title>

      {projects && !detail && <Empty>
        <p>{t("Créez un projet ou importez un mod : Mandy travaille sur une copie, rien n'est exécuté et vos jeux ne sont pas touchés.")}</p>
        {root && <p className="selectable mt-2 break-all text-xs">{root}</p>}
      </Empty>}

      {detail && <>
        <div className="mb-4 flex flex-wrap items-center justify-between gap-3 border-b border-line">
          <div className="flex gap-1">{TABS.map((x) => <button key={x} onClick={() => setTab(x)} className={`-mb-px border-b-2 px-3 py-2 text-[13px] transition-colors ${tab === x ? "border-accent text-ink" : "border-transparent text-dim hover:text-ink"}`}>{t(x)}</button>)}</div>
          <div className="mb-2 flex gap-2">
            <Btn variant="plain" icon={<FolderOpen size={15} />} onClick={() => run(() => call("open_folder", { path: detail.path }))}>{t("Ouvrir le dossier")}</Btn>
            <Btn variant="primary" icon={<Package size={15} />} onClick={pack}>{t("Créer le paquet")}</Btn>
          </div>
        </div>
        {tab === "Fichiers" ? <Files key={detail.id} detail={detail} reload={() => open(detail.id)} />
          : tab === "Informations" ? <Info key={detail.id} detail={detail} reload={() => load(detail.id)} />
            : tab === "Versions" ? <Versions key={detail.id} detail={detail} reload={() => open(detail.id)} />
              : tab === "Git" ? <Git key={detail.id} detail={detail} reload={() => open(detail.id)} />
                : <Card><ul>{detail.history.map((h, i) => <li key={i} className="flex justify-between gap-3 border-b border-line/50 py-1 text-xs"><span className="selectable break-all">{h.message}</span><span className="shrink-0 text-dim">{dateTime(h.ts)}</span></li>)}</ul></Card>}
      </>}

      {creating && <Ask title={t("Nouveau projet")} label={t("Nom du mod")} action={t("Créer")} onClose={() => setCreating(false)}
        extra={<label className="mt-3 flex items-center gap-2"><input type="checkbox" checked={script} onChange={(e) => setScript(e.target.checked)} />{t("Ajouter un script Luau vide")}</label>}
        onOk={async (name) => { setCreating(false); const id = await run(() => dev<string>("create", { name, author: "", script }), t("Projet créé")); if (id) await load(id); }} />}
    </div>
  );
}

function Files({ detail, reload }: { detail: Detail; reload: () => Promise<void> }) {
  const { run, confirm } = useApp();
  const project = detail.id;
  const [doc, setDocState] = useState<Doc | null>(() => [...drafts.entries()].find(([k]) => k.startsWith(`${project}|`))?.[1] ?? null);
  const [ask, setAsk] = useState<"new" | "rename" | null>(null);
  const [diff, setDiff] = useState<{ title: string; lines: Line[] } | null>(null);
  const [against, setAgainst] = useState("");
  const key = (path: string) => `${project}|${path}`;
  const dirty = (path: string) => drafts.has(key(path));
  const setDoc = (d: Doc | null) => {
    setDocState(d);
    if (d && d.text !== null && d.text !== d.saved) drafts.set(key(d.path), d);
    else if (d) drafts.delete(key(d.path));
  };

  const openFile = async (path: string) => {
    const draft = drafts.get(key(path));
    if (draft) return setDocState(draft);
    const r = await run(() => dev<{ text: string | null; size: number; sha256: string }>("read", { project, path }));
    if (!r) return;
    const text = r.text?.replace(/\r\n/g, "\n") ?? null;
    setAgainst("");
    setDocState({ path, ...r, text, saved: text ?? "" });
  };
  const save = async () => {
    if (!doc || doc.text === null || doc.text === doc.saved) return;
    const sha = await run(() => dev<string>("write", { project, path: doc.path, content: doc.text, expected: doc.sha256 }), t("Enregistré"));
    if (!sha) return;
    drafts.delete(key(doc.path));
    setDocState({ ...doc, saved: doc.text, sha256: sha });
    await reload();
  };
  const compare = async (value: string) => {
    setAgainst(value);
    if (!doc || !value) return;
    const [kind, ref] = [value.slice(0, 1), value.slice(2)];
    const lines = await run(() => dev<Line[]>("diff", { project, path: doc.path, version: kind === "v" ? ref : null, other: kind === "f" ? ref : null }));
    setAgainst("");
    if (lines) setDiff({ title: `${doc.path} — ${kind === "v" ? t("depuis la version") : ref}`, lines });
  };

  return (
    <div className="flex items-start gap-4">
      <Card className="w-64 shrink-0 !p-2">
        <Btn variant="plain" className="w-full" icon={<FilePlus2 size={15} />} onClick={() => setAsk("new")}>{t("Nouveau fichier")}</Btn>
        <ul className="mt-1 max-h-[60vh] overflow-auto">
          {detail.files.map((f, i) => {
            const parts = f.path.split("/");
            const folder = parts.slice(0, -1).join("/");
            return (
              <li key={f.path}>
                {folder && detail.files[i - 1]?.path.split("/").slice(0, -1).join("/") !== folder && <div className="truncate px-2 pb-0.5 pt-2 text-[11px] text-dim">{folder}/</div>}
                <button title={`${f.path} · ${bytes(f.size)}`} onClick={() => openFile(f.path)}
                  className={`flex w-full items-center gap-2 rounded-md py-1 pr-2 text-left text-[13px] ${folder ? "pl-5" : "pl-2"} ${doc?.path === f.path ? "bg-raised text-ink" : "text-dim hover:text-ink"}`}>
                  <span className="truncate">{parts[parts.length - 1]}</span>
                  {dirty(f.path) && <span className="ml-auto h-1.5 w-1.5 shrink-0 rounded-full bg-accent" />}
                </button>
              </li>
            );
          })}
        </ul>
      </Card>
      <Card className="min-w-0 flex-1 !p-3">
        {!doc ? <p className="py-16 text-center text-dim">{t("Choisissez un fichier.")}</p> : <>
          <div className="mb-2 flex flex-wrap items-center gap-2">
            <span className="selectable mr-auto break-all text-[13px]">{doc.path}</span>
            {doc.text !== null && doc.text !== doc.saved && <Badge tone="accent">{t("Non enregistré")}</Badge>}
            {doc.text !== null && <Select value={against} onChange={compare} options={[["", t("Comparer avec…")],
              ...detail.versions.map((v): [string, string] => [`v:${v.id}`, `${t("Version")} ${v.version} ${v.label} · ${dateTime(v.created)}`]),
              ...detail.files.filter((f) => f.path !== doc.path).map((f): [string, string] => [`f:${f.path}`, f.path])]} />}
            {dirty(doc.path) && <Btn variant="plain" onClick={async () => {
              if (!(await confirm(t("Abandonner les modifications non enregistrées ?"), doc.path))) return;
              drafts.delete(key(doc.path));
              await openFile(doc.path);
            }}>{t("Annuler les modifications")}</Btn>}
            <Btn variant="plain" onClick={() => setAsk("rename")}>{t("Renommer")}</Btn>
            <Btn variant="plain" onClick={async () => {
              if (!(await confirm(t("Mettre ce fichier à la corbeille du projet ?"), doc.path))) return;
              if ((await run(() => dev("delete", { project, path: doc.path }))) !== undefined) { drafts.delete(key(doc.path)); setDocState(null); await reload(); }
            }}>{t("Supprimer")}</Btn>
            {doc.text !== null && <Btn variant="primary" icon={<Save size={15} />} disabled={doc.text === doc.saved} onClick={save}>{t("Enregistrer")}</Btn>}
          </div>
          {doc.text === null
            ? <Note>{t("Fichier binaire ou trop volumineux : lecture seule.")} {bytes(doc.size)} · SHA-256 <span className="selectable break-all">{doc.sha256}</span></Note>
            : <div className="selectable overflow-hidden rounded-lg border border-line text-[13px]" onKeyDown={(e) => { if (e.ctrlKey && e.key.toLowerCase() === "s") { e.preventDefault(); void save(); } }}>
              <CodeMirror key={doc.path} value={doc.text} height="60vh" theme={vscodeDark} extensions={language(doc.path)} onChange={(text) => setDoc({ ...doc, text })} />
            </div>}
        </>}
      </Card>

      {ask && <Ask title={ask === "new" ? t("Nouveau fichier") : t("Renommer")} label={t("Chemin dans le projet (ex. scripts/menu.luau)")} initial={ask === "rename" ? doc?.path : ""} action={t("Confirmer")} onClose={() => setAsk(null)}
        onOk={async (path) => {
          setAsk(null);
          const ok = ask === "new" ? await run(() => dev("new_file", { project, path })) : await run(() => dev("rename", { project, from: doc!.path, to: path }));
          if (ok === undefined) return;
          if (ask === "rename") { const d = drafts.get(key(doc!.path)); drafts.delete(key(doc!.path)); if (d) drafts.set(key(path), { ...d, path }); }
          await reload();
          await openFile(path);
        }} />}
      {diff && <Modal title={diff.title} xl onClose={() => setDiff(null)}>
        {diff.lines.every((l) => l.tag === " ") ? <p className="text-dim">{t("Aucune différence.")}</p> :
          <pre className="selectable text-xs leading-5">{diff.lines.map((l, i) => <div key={i} className={`whitespace-pre-wrap px-2 ${l.tag === "+" ? "bg-ok/15 text-ok" : l.tag === "-" ? "bg-danger/15 text-danger" : "text-dim"}`}>{l.tag} {l.text}</div>)}</pre>}
      </Modal>}
    </div>
  );
}

function Info({ detail, reload }: { detail: Detail; reload: () => Promise<void> }) {
  const { run } = useApp();
  const [m, setM] = useState(detail.manifest);
  const [requires, setRequires] = useState(detail.manifest.requires.join(", "));
  const [incompatible, setIncompatible] = useState(detail.manifest.incompatible.join(", "));
  const list = (s: string) => s.split(",").map((x) => x.trim()).filter(Boolean);
  const input = (label: string, k: "name" | "version" | "author" | "url" | "description") => (
    <Field label={label}><input className="input" value={m[k]} onChange={(e) => setM({ ...m, [k]: e.target.value })} /></Field>
  );
  return (
    <Card className="max-w-2xl space-y-3">
      <H2>mandy-mod.json</H2>
      {input(t("Nom du mod"), "name")}{input(t("Version"), "version")}{input(t("Auteur"), "author")}{input(t("Description"), "description")}{input(t("Page du mod"), "url")}
      <Field label={t("Dépendances")} hint={t("Noms séparés par des virgules.")}><input className="input" value={requires} onChange={(e) => setRequires(e.target.value)} /></Field>
      <Field label={t("Incompatibilités")} hint={t("Noms séparés par des virgules.")}><input className="input" value={incompatible} onChange={(e) => setIncompatible(e.target.value)} /></Field>
      <div className="text-right"><Btn variant="primary" onClick={async () => {
        const manifest = { ...m, requires: list(requires), incompatible: list(incompatible) };
        if ((await run(() => dev("manifest", { project: detail.id, manifest }), t("Enregistré"))) !== undefined) await reload();
      }}>{t("Enregistrer")}</Btn></div>
    </Card>
  );
}

function Versions({ detail, reload }: { detail: Detail; reload: () => Promise<void> }) {
  const { run, confirm } = useApp();
  const [label, setLabel] = useState("");
  return (
    <div className="space-y-3">
      <div className="flex gap-2">
        <input className="input max-w-sm" placeholder={t("Libellé (facultatif)")} value={label} onChange={(e) => setLabel(e.target.value)} />
        <Btn variant="primary" onClick={async () => { if (await run(() => dev("version", { project: detail.id, label }), t("Version enregistrée"))) { setLabel(""); await reload(); } }}>{t("Enregistrer une version")}</Btn>
      </div>
      {!detail.versions.length && <Empty>{t("Une version est une copie complète du projet, à comparer ou restaurer plus tard.")}</Empty>}
      {detail.versions.map((v) => (
        <Card key={v.id} className="flex items-center justify-between gap-3 !py-3">
          <div><b>{v.version}</b> <span className="text-dim">{v.label}</span><div className="text-xs text-dim">{dateTime(v.created)} · {v.files} {t("fichier(s)")}</div></div>
          <Btn onClick={async () => {
            if (!(await confirm(t("Restaurer cette version ?"), t("L'état actuel est d'abord enregistré comme nouvelle version.")))) return;
            if ((await run(() => dev("restore", { project: detail.id, version: v.id }), t("Version restaurée"))) !== undefined) {
              for (const k of drafts.keys()) if (k.startsWith(`${detail.id}|`)) drafts.delete(k);
              await reload();
            }
          }}>{t("Restaurer")}</Btn>
        </Card>
      ))}
    </div>
  );
}

function Git({ detail, reload }: { detail: Detail; reload: () => Promise<void> }) {
  const { run } = useApp();
  const [message, setMessage] = useState("");
  const { git } = detail;
  if (!git.available) return <Note>{t("Git n'est pas installé sur ce PC.")}</Note>;
  if (!git.repo) return <Empty><p className="mb-3">{t("Ce projet n'a pas de dépôt Git.")}</p><Btn variant="primary" onClick={async () => { if ((await run(() => dev("git_init", { project: detail.id }))) !== undefined) await reload(); }}>{t("Créer un dépôt Git")}</Btn></Empty>;
  return (
    <div className="space-y-3">
      <Card>
        <H2>{git.changes.length} {t("fichier(s) modifié(s)")}</H2>
        <pre className="selectable mb-3 max-h-48 overflow-auto text-xs text-dim">{git.changes.join("\n") || "—"}</pre>
        <div className="flex gap-2"><input className="input" placeholder={t("Message du commit")} value={message} onChange={(e) => setMessage(e.target.value)} />
          <Btn variant="primary" disabled={!message.trim() || !git.changes.length} onClick={async () => { if ((await run(() => dev("git_commit", { project: detail.id, message }), t("Commit créé"))) !== undefined) { setMessage(""); await reload(); } }}>{t("Valider")}</Btn></div>
        <p className="mt-2 text-xs text-dim">{t("Local uniquement : Mandy n'envoie rien sur internet.")}</p>
      </Card>
      <Card><H2>{t("Derniers commits")}</H2><pre className="selectable text-xs text-dim">{git.log.join("\n") || "—"}</pre></Card>
    </div>
  );
}
