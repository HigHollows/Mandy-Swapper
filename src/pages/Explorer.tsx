import { vscodeDark } from "@uiw/codemirror-theme-vscode";
import CodeMirror from "@uiw/react-codemirror";
import { ArrowUp, File, Folder, Link2 } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { call } from "../lib/api";
import { language } from "../lib/editor";
import { bytes, dateTime } from "../lib/format";
import { t } from "../lib/i18n";
import { Badge, Btn, Card, Empty, H2, Meter, Note, Select, Title, useApp, useImage } from "../lib/ui";

type Root = { key: string; path: string };
type Entry = { name: string; dir: boolean; link: boolean; size: number; mtime: number };
type Info = { path: string; size: number; mtime: number; created: number | null; readonly: boolean; kind: string; pe: { machine: string; built: number; dll: boolean } | null; text: string | null; truncated: boolean; image: boolean; editable: boolean };
type Target = { build_id: number; root: string; rel: string };
type Stamp = { rel: string; size: number; mtime: number; sha?: string | null };
type Check = { created: number; missing: string[]; changed: string[]; added: string[]; same: number; hashed: Stamp[] };
type Comparison = { size_a: number; size_b: number; sha_a: string; sha_b: string; first: number | null; differing: number; lines: { tag: "+" | "-" | " "; text: string }[] | null };

const explore = <T,>(action: string, args: Record<string, unknown>) => call<T>("explore", { request: { action, ...args } });
const TABS = ["Fichiers", "Catalogue", "Recherche", "Intégrité", "Comparer"] as const;
const join = (dir: string, name: string) => (dir ? `${dir}/${name}` : name);
const parent = (rel: string) => rel.split("/").slice(0, -1).join("/");
const rootName = (key: string) => (key === "runtime" ? t("Portage") : key === "game" ? t("Données du jeu") : `${t("Sauvegardes")} ${Number(key.slice(4)) + 1}`);

export default function Explorer() {
  const { state, run } = useApp();
  const [buildId, setBuild] = useState(state.builds[0]?.id ?? 0);
  const [roots, setRoots] = useState<Root[]>([]);
  const [root, setRoot] = useState("runtime");
  const [dir, setDir] = useState("");
  const [file, setFile] = useState("");
  const [tab, setTab] = useState<(typeof TABS)[number]>("Fichiers");
  const [pair, setPair] = useState<(Target | null)[]>([null, null]);

  useEffect(() => {
    void run(() => explore<Root[]>("roots", { build_id: buildId })).then((r) => {
      setRoots(r ?? []);
      setRoot((k) => r?.find((x) => x.key === k)?.key ?? r?.[0]?.key ?? "runtime");
    });
  }, [run, buildId]);
  const choose = (build: number, key: string) => { setBuild(build); setRoot(key); setDir(""); setFile(""); };
  const open = (rel: string) => { setDir(parent(rel)); setFile(rel); setTab("Fichiers"); };
  const at = (rel: string): Target => ({ build_id: buildId, root, rel });

  if (!state.builds.length) return <div><Title>{t("Données")}</Title><Empty>{t("Ajoutez d'abord une installation.")}</Empty></div>;
  const current = roots.find((r) => r.key === root);
  const where = `${buildId}|${root}`;
  return (
    <div>
      <Title actions={<>
        <Select value={buildId} onChange={(id) => choose(id, root)} options={state.builds.map((b) => [b.id, b.name])} />
        {current && <Select value={root} onChange={(k) => choose(buildId, k)} options={roots.map((r) => [r.key, rootName(r.key)])} />}
      </>}>{t("Données")}</Title>
      <div className="mb-3 flex gap-1 border-b border-line">{TABS.map((x) => <button key={x} onClick={() => setTab(x)} className={`-mb-px border-b-2 px-3 py-2 text-[13px] transition-colors ${tab === x ? "border-accent text-ink" : "border-transparent text-dim hover:text-ink"}`}>{t(x)}</button>)}</div>
      {!current ? <Empty>{t("Aucun dossier accessible pour cette build.")}</Empty> : <>
        <p className="selectable mb-4 break-all text-xs text-dim">{current.path}{dir && ` · ${dir}`}</p>
        {tab === "Fichiers" ? <Files key={where} at={at} dir={dir} setDir={setDir} file={file} setFile={setFile} pick={(i) => setPair((p) => p.map((x, n) => (n === i ? at(file) : x)))} />
          : tab === "Catalogue" ? <Catalog key={where} at={at} open={open} />
            : tab === "Recherche" ? <Search key={where} at={at} open={open} />
              : tab === "Intégrité" ? <Integrity key={`${where}|${dir}`} at={at(dir)} />
                : <Compare pair={pair} />}
      </>}
    </div>
  );
}

type At = (rel: string) => Target;

function Files({ at, dir, setDir, file, setFile, pick }: { at: At; dir: string; setDir: (d: string) => void; file: string; setFile: (f: string) => void; pick: (side: number) => void }) {
  const { run } = useApp();
  const [entries, setEntries] = useState<Entry[]>([]);
  const [shown, setShown] = useState(500);
  useEffect(() => {
    setShown(500);
    void run(() => explore<Entry[]>("list", { at: at(dir) })).then((r) => setEntries(r ?? []));
  }, [dir]); // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <div className="flex items-start gap-4">
      <Card className="w-72 shrink-0 !p-2">
        {dir && <Btn variant="plain" className="w-full" icon={<ArrowUp size={14} />} onClick={() => setDir(parent(dir))}>{t("Dossier parent")}</Btn>}
        <ul className="max-h-[62vh] overflow-auto">
          {entries.slice(0, shown).map((e) => {
            const rel = join(dir, e.name);
            const Icon = e.link ? Link2 : e.dir ? Folder : File;
            return (
              <li key={e.name}>
                <button disabled={e.link} title={e.link ? t("Lien ou jonction : non suivi.") : e.name} onClick={() => (e.dir ? setDir(rel) : setFile(rel))}
                  className={`flex w-full items-center gap-2 rounded-md px-2 py-1 text-left text-[13px] disabled:opacity-40 ${file === rel ? "bg-raised text-ink" : "text-dim hover:text-ink"}`}>
                  <Icon size={13} className="shrink-0" /><span className="truncate">{e.name}</span>{!e.dir && <span className="ml-auto shrink-0 text-[11px]">{bytes(e.size)}</span>}
                </button>
              </li>
            );
          })}
        </ul>
        {entries.length > shown && <Btn variant="plain" className="w-full" onClick={() => setShown(shown + 500)}>+ {entries.length - shown}</Btn>}
      </Card>
      {file ? <Details key={file} at={at(file)} pick={pick} /> : <Card className="min-w-0 flex-1"><p className="py-16 text-center text-dim">{t("Choisissez un fichier.")}</p></Card>}
    </div>
  );
}

function Details({ at, pick }: { at: Target; pick: (side: number) => void }) {
  const { run, toast } = useApp();
  const [info, setInfo] = useState<Info | null>(null);
  const [view, setView] = useState<"Informations" | "Hexadécimal" | "Modifier">("Informations");
  const [sha, setSha] = useState("");
  const [expected, setExpected] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => { void run(() => explore<Info>("info", { at })).then((r) => setInfo(r ?? null)); }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const image = useImage(info?.image ? info.path : "");
  if (!info) return <Card className="min-w-0 flex-1"><p className="py-16 text-center text-dim">…</p></Card>;
  const row = (label: string, value: string) => <div className="flex gap-3 border-b border-line/50 py-1"><span className="w-28 shrink-0 text-dim">{label}</span><span className="selectable min-w-0 break-all">{value}</span></div>;
  return (
    <Card className="min-w-0 flex-1 !p-3">
      <div className="mb-3 flex flex-wrap items-center gap-2">
        {(["Informations", "Hexadécimal", ...(info.editable ? ["Modifier" as const] : [])] as const).map((x) => <Btn key={x} variant={view === x ? "ghost" : "plain"} onClick={() => setView(x)}>{t(x)}</Btn>)}
        <span className="ml-auto flex gap-1">
          <Btn variant="plain" onClick={() => { pick(0); toast(t("Fichier A choisi")); }}>{t("Comparer : A")}</Btn>
          <Btn variant="plain" onClick={() => { pick(1); toast(t("Fichier B choisi")); }}>B</Btn>
        </span>
      </div>
      {view === "Hexadécimal" ? <Hex at={at} size={info.size} /> : view === "Modifier" ? <Editor at={at} path={info.path} /> : <div className="text-[13px]">
        {row(t("Chemin"), info.path)}
        {row(t("Type"), t(info.kind))}
        {row(t("Taille"), `${bytes(info.size)} (${info.size.toLocaleString()} o)`)}
        {row(t("Modifié"), dateTime(info.mtime))}
        {row(t("Créé"), dateTime(info.created))}
        {info.readonly && row(t("Attribut"), t("Lecture seule"))}
        {info.pe && row(t("En-tête"), `${info.pe.dll ? "DLL" : t("Programme")} ${info.pe.machine} · ${t("compilé le")} ${dateTime(info.pe.built)}`)}
        <div className="mt-3 flex flex-wrap items-center gap-2">
          <Btn disabled={busy} onClick={async () => { setBusy(true); setSha((await run(() => explore<string>("hash", { at }))) ?? ""); setBusy(false); }}>{busy ? t("Calcul…") : t("Calculer l'empreinte SHA-256")}</Btn>
          {sha && <span className="selectable break-all font-mono text-xs">{sha}</span>}
        </div>
        {sha && <div className="mt-2 flex items-center gap-2">
          <input className="input max-w-md font-mono text-xs" placeholder={t("Empreinte attendue")} value={expected} onChange={(e) => setExpected(e.target.value)} />
          {expected.trim() && <Badge tone={expected.trim().toLowerCase() === sha ? "ok" : "error"}>{expected.trim().toLowerCase() === sha ? t("Identique") : t("Différente")}</Badge>}
        </div>}
        {image && <img src={image} alt="" className="mt-3 max-h-64 rounded-lg border border-line" />}
        {info.text !== null && <pre className="selectable mt-3 max-h-72 overflow-auto whitespace-pre-wrap rounded-lg border border-line bg-bg p-2 text-[11px] text-dim">{info.text}{info.truncated && "\n…"}</pre>}
      </div>}
    </Card>
  );
}

function Hex({ at, size }: { at: Target; size: number }) {
  const { run, toast } = useApp();
  const [offset, setOffset] = useState(0);
  const [data, setData] = useState<number[]>([]);
  const [goto, setGoto] = useState("");
  const [needle, setNeedle] = useState("");
  const [asHex, setAsHex] = useState(false);
  const [found, setFound] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const read = useCallback(async (from: number) => {
    const start = Math.max(0, Math.min(from, Math.max(0, size - 1)));
    const page = start - (start % 16);
    const r = await run(() => explore<{ bytes: number[] }>("hex", { at, offset: page }));
    if (r) { setOffset(page); setData(r.bytes); }
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { void read(0); }, [read]);
  const search = async () => {
    setBusy(true);
    const r = await run(() => explore<number | null>("find", { at, offset: found === null ? offset : found + 1, needle, hex: asHex }));
    setBusy(false);
    if (r === null) toast(t("Aucune autre occurrence."), "error");
    else if (r !== undefined) { setFound(r); await read(r); }
  };
  const rows = Array.from({ length: Math.ceil(data.length / 16) }, (_, i) => data.slice(i * 16, i * 16 + 16));
  return (
    <div>
      <div className="mb-2 flex flex-wrap items-center gap-2">
        <Btn disabled={offset === 0} onClick={() => read(offset - 4096)}>←</Btn>
        <Btn disabled={offset + data.length >= size} onClick={() => read(offset + 4096)}>→</Btn>
        <input className="input !w-32 font-mono text-xs" placeholder="0x0" value={goto} onChange={(e) => setGoto(e.target.value)} onKeyDown={(e) => { const n = Number(goto); if (e.key === "Enter" && Number.isFinite(n)) void read(n); }} />
        <input className="input !w-44" placeholder={t("Chercher")} value={needle} onChange={(e) => { setNeedle(e.target.value); setFound(null); }} onKeyDown={(e) => e.key === "Enter" && needle && search()} />
        <label className="flex items-center gap-1.5 text-xs"><input type="checkbox" checked={asHex} onChange={(e) => { setAsHex(e.target.checked); setFound(null); }} />{t("Octets")}</label>
        <Btn disabled={!needle || busy} onClick={search}>{busy ? t("Recherche…") : t("Suivant")}</Btn>
      </div>
      <pre className="selectable max-h-[55vh] overflow-auto rounded-lg border border-line bg-bg p-2 font-mono text-[11px] leading-4">
        {rows.map((r, i) => (
          <div key={i} className={found !== null && found >= offset + i * 16 && found < offset + i * 16 + 16 ? "bg-raised" : ""}>
            <span className="text-dim">{(offset + i * 16).toString(16).padStart(10, "0")}  </span>
            {r.map((b) => b.toString(16).padStart(2, "0")).join(" ").padEnd(47)}
            <span className="text-dim">  {r.map((b) => (b >= 32 && b < 127 ? String.fromCharCode(b) : ".")).join("")}</span>
          </div>
        ))}
      </pre>
      <p className="mt-1 text-xs text-dim">{t("Lecture seule.")}</p>
    </div>
  );
}

function Editor({ at, path }: { at: Target; path: string }) {
  const { run, confirm } = useApp();
  const [text, setText] = useState<string | null>(null);
  useEffect(() => { void run(() => call<string>("read_config", { buildId: at.build_id, path })).then((c) => setText(c ?? null)); }, []); // eslint-disable-line react-hooks/exhaustive-deps
  if (text === null) return <p className="text-dim">…</p>;
  return (
    <div>
      <div className="selectable overflow-hidden rounded-lg border border-line text-[13px]"><CodeMirror value={text} height="50vh" theme={vscodeDark} extensions={language(path)} onChange={setText} /></div>
      <div className="mt-2 text-right"><Btn variant="primary" onClick={async () => {
        if (await confirm(t("Écrire ce fichier ?"), t("La version actuelle est conservée dans les données de l'application."))) await run(() => call("write_config", { buildId: at.build_id, path, content: text }), t("Enregistré"));
      }}>{t("Enregistrer")}</Btn></div>
    </div>
  );
}

function Catalog({ at, open }: { at: At; open: (rel: string) => void }) {
  const { run } = useApp();
  const [data, setData] = useState<{ count: number; bytes: number; kinds: { ext: string; count: number; bytes: number; kind: string }[] } | null>(null);
  const [files, setFiles] = useState<{ ext: string; list: { rel: string; size: number }[] } | null>(null);
  useEffect(() => { void run(() => explore<NonNullable<typeof data>>("catalog", { at: at("") })).then((r) => setData(r ?? null)); }, []); // eslint-disable-line react-hooks/exhaustive-deps
  if (!data) return <p className="text-dim">{t("Analyse…")}</p>;
  return (
    <div className="space-y-3">
      <Card><H2>{data.count} {t("fichier(s)")} · {bytes(data.bytes)}</H2>
        <table className="table text-[13px]"><thead><tr><th>{t("Extension")}</th><th>{t("Fichiers")}</th><th>{t("Taille")}</th><th>{t("Signature observée")}</th></tr></thead>
          <tbody>{data.kinds.map((k) => <tr key={k.ext} className="cursor-pointer hover:bg-raised" onClick={async () => { const list = await run(() => explore<{ rel: string; size: number }[]>("files", { at: at(""), ext: k.ext })); if (list) setFiles({ ext: k.ext, list }); }}>
            <td>{k.ext ? `.${k.ext}` : t("(aucune)")}</td><td>{k.count}</td><td>{bytes(k.bytes)}</td><td className="text-dim">{t(k.kind)}</td></tr>)}</tbody></table>
        <p className="mt-2 text-xs text-dim">{t("La signature vient du début d'un seul fichier de chaque extension. Les formats propriétaires ne sont pas décodés.")}</p>
      </Card>
      {files && <Card><H2>{files.ext ? `.${files.ext}` : t("(aucune)")}</H2>
        <ul className="max-h-80 overflow-auto text-xs">{files.list.map((f) => <li key={f.rel}><button className="flex w-full justify-between gap-3 rounded px-2 py-1 text-left hover:bg-raised" onClick={() => open(f.rel)}><span className="break-all">{f.rel}</span><span className="shrink-0 text-dim">{bytes(f.size)}</span></button></li>)}</ul></Card>}
    </div>
  );
}

function Search({ at, open }: { at: At; open: (rel: string) => void }) {
  const { run } = useApp();
  const [query, setQuery] = useState("");
  const [content, setContent] = useState(false);
  const [hits, setHits] = useState<{ rel: string; size: number; line?: number; text?: string }[] | null>(null);
  const [busy, setBusy] = useState(false);
  const go = async () => {
    if (query.trim().length < 2) return;
    setBusy(true);
    setHits((await run(() => explore<NonNullable<typeof hits>>("search", { at: at(""), query, content }))) ?? null);
    setBusy(false);
  };
  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center gap-3">
        <input autoFocus className="input max-w-md" placeholder={t("Nom ou texte à chercher")} value={query} onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === "Enter" && go()} />
        <label className="flex items-center gap-2 text-[13px]"><input type="checkbox" checked={content} onChange={(e) => setContent(e.target.checked)} />{t("Dans le contenu des fichiers texte")}</label>
        <Btn variant="primary" disabled={busy || query.trim().length < 2} onClick={go}>{busy ? t("Recherche…") : t("Rechercher")}</Btn>
      </div>
      {hits && <Card><H2>{hits.length} {t("résultat(s)")}</H2>
        <ul className="text-xs">{hits.map((h) => <li key={h.rel}><button className="w-full rounded border-b border-line/50 px-2 py-1 text-left hover:bg-raised" onClick={() => open(h.rel)}>
          <div className="flex justify-between gap-3"><span className="break-all">{h.rel}{h.line ? ` : ${h.line}` : ""}</span><span className="shrink-0 text-dim">{bytes(h.size)}</span></div>
          {h.text && <div className="break-all text-dim">{h.text}</div>}</button></li>)}</ul></Card>}
    </div>
  );
}

function Integrity({ at }: { at: Target }) {
  const { run, confirm, toast } = useApp();
  const [progress, setProgress] = useState<{ done: number; total: number; name: string } | null>(null);
  const [result, setResult] = useState<(Check & { altered: string[]; verified: number }) | null>(null);
  const cancelled = useRef(false);
  useEffect(() => () => { cancelled.current = true; }, []);

  /** Calcule les empreintes une à une, pour afficher l'avancement et pouvoir arrêter. */
  const hashAll = async (files: Stamp[], each: (f: Stamp, sha: string) => void) => {
    cancelled.current = false;
    const total = files.reduce((a, f) => a + f.size, 0);
    let done = 0;
    for (const f of files) {
      if (cancelled.current) return false;
      setProgress({ done, total, name: f.rel });
      each(f, await explore<string>("hash", { at: { ...at, rel: join(at.rel, f.rel) } }));
      done += f.size;
    }
    return true;
  };

  const save = async (full: boolean) => {
    const files = await run(() => explore<Stamp[]>("walk", { at }));
    if (!files) return;
    const size = files.reduce((a, f) => a + f.size, 0);
    if (full && !(await confirm(t("Lire tous les fichiers ?"), `${files.length} ${t("fichier(s)")} · ${bytes(size)}. ${t("Cela peut prendre plusieurs minutes.")}`, t("Continuer")))) return;
    await run(async () => {
      try {
        if (full && !(await hashAll(files, (f, sha) => { f.sha = sha; }))) return;
        await explore("baseline_save", { at, files });
        toast(t("Référence enregistrée"));
        setResult(null);
      } finally { setProgress(null); }
    });
  };
  const verify = async () => {
    const check = await run(() => explore<Check | null>("check", { at }));
    if (check === undefined) return;
    if (!check) return toast(t("Aucune référence : enregistrez-en une d'abord."), "error");
    const altered: string[] = [];
    let verified = 0;
    await run(async () => {
      try {
        if (await hashAll(check.hashed, (f, sha) => { verified++; if (sha !== f.sha) altered.push(f.rel); })) setResult({ ...check, altered, verified });
      } finally { setProgress(null); }
    });
  };
  const list = (title: string, items: string[]) => items.length > 0 && (
    <div className="mt-3"><H2>{title} ({items.length})</H2><ul className="selectable max-h-48 overflow-auto text-xs">{items.slice(0, 500).map((x) => <li key={x} className="break-all">{x}</li>)}</ul></div>
  );
  return (
    <div className="space-y-3">
      <p className="text-dim">{t("Une référence note l'état du dossier affiché ; une vérification montre ce qui a changé depuis. Elle ne dit pas si les fichiers d'origine étaient sains.")}</p>
      <div className="flex flex-wrap gap-2">
        <Btn disabled={!!progress} onClick={() => save(false)}>{t("Référence rapide (taille et date)")}</Btn>
        <Btn disabled={!!progress} onClick={() => save(true)}>{t("Référence complète (SHA-256)")}</Btn>
        <Btn variant="primary" disabled={!!progress} onClick={verify}>{t("Vérifier")}</Btn>
      </div>
      {progress && <Card>
        <div className="mb-2 flex items-center justify-between gap-3 text-xs"><span className="break-all">{progress.name}</span><Btn onClick={() => { cancelled.current = true; }}>{t("Arrêter")}</Btn></div>
        <Meter value={progress.total ? (progress.done / progress.total) * 100 : 0} />
        <p className="mt-1 text-xs text-dim">{bytes(progress.done)} / {bytes(progress.total)} · {t("l'arrêt prend effet après le fichier en cours")}</p>
      </Card>}
      {result && <Card>
        <p>{t("Référence du")} {dateTime(result.created)} · {result.same} {t("inchangé(s) en taille et date")} · {result.verified ? `${result.verified} ${t("empreinte(s) revérifiée(s)")}` : t("aucune empreinte dans cette référence")}</p>
        {!result.missing.length && !result.added.length && !result.changed.length && !result.altered.length && <Note className="mt-2">{t("Aucune différence détectée.")}</Note>}
        {list(t("Contenu différent"), result.altered)}{list(t("Taille ou date différente"), result.changed)}{list(t("Disparus"), result.missing)}{list(t("Nouveaux"), result.added)}
      </Card>}
    </div>
  );
}

function Compare({ pair }: { pair: (Target | null)[] }) {
  const { run } = useApp();
  const [result, setResult] = useState<Comparison | null>(null);
  const [busy, setBusy] = useState(false);
  const [a, b] = pair;
  const label = (x: Target | null) => (x ? `${rootName(x.root)} · ${x.rel}` : t("à choisir dans l'onglet Fichiers"));
  return (
    <div className="space-y-3">
      <p className="selectable break-all"><b>A</b> — {label(a)}</p>
      <p className="selectable break-all"><b>B</b> — {label(b)}</p>
      <Btn variant="primary" disabled={!a || !b || busy} onClick={async () => { setBusy(true); setResult((await run(() => explore<Comparison>("compare", { a, b }))) ?? null); setBusy(false); }}>{busy ? t("Comparaison…") : t("Comparer")}</Btn>
      {result && <Card className="text-[13px]">
        <Badge tone={result.sha_a === result.sha_b ? "ok" : "warn"}>{result.sha_a === result.sha_b ? t("Fichiers identiques") : t("Fichiers différents")}</Badge>
        <p className="selectable mt-2 break-all font-mono text-xs">A {bytes(result.size_a)} · {result.sha_a}<br />B {bytes(result.size_b)} · {result.sha_b}</p>
        {result.first !== null && <p className="mt-2">{t("Première différence à l'octet")} 0x{result.first.toString(16)} · {result.differing.toLocaleString()} {t("octet(s) différent(s) sur la longueur commune")}</p>}
        {result.lines && result.sha_a !== result.sha_b && <pre className="selectable mt-3 max-h-96 overflow-auto text-xs leading-5">{result.lines.map((l, i) => <div key={i} className={`whitespace-pre-wrap px-2 ${l.tag === "+" ? "bg-ok/15 text-ok" : l.tag === "-" ? "bg-danger/15 text-danger" : "text-dim"}`}>{l.tag} {l.text}</div>)}</pre>}
      </Card>}
    </div>
  );
}
