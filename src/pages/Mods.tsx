import { ChevronDown, Download, FolderOpen, FolderPlus, Info, LayoutList, MoreHorizontal, PackagePlus, Pencil, RefreshCw, Rows3, Search, Trash2, Upload, X } from "lucide-react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { call, pickFile, pickFolder, pickSave } from "../lib/api";
import { bytes, date } from "../lib/format";
import { t } from "../lib/i18n";
import type { Mod } from "../lib/types";
import { Btn, Empty, Field, IconBtn, Modal, Note, Select, Stat, useApp } from "../lib/ui";
import ModDrawer, { modFolder } from "./ModDrawer";
import { ModThumb } from "./ModThumb";

type PlanFile = { source: string; root: string; dest: string };
type Plan = { files: PlanFile[]; recognized: boolean; warnings: string[] };
const ROOTS: [string, string][] = [["", "Ignorer"], ["runtime", "Dossier de la build"], ["mods", "Dossier mods"], ["game", "Dossier du jeu (partagé)"]];
type Status = "all" | "on" | "off" | "detected" | "managed";
type Sort = "name" | "date" | "size" | "category";
const STATUS: [Status, string, (m: Mod) => boolean][] = [
  ["all", "Tous", () => true], ["on", "Activés", (m) => m.enabled], ["off", "Désactivés", (m) => !m.enabled],
  ["detected", "Détectés", (m) => !m.managed], ["managed", "Installés par Mandy", (m) => m.managed],
];
const SORTS: Record<Sort, (a: Mod, b: Mod) => number> = {
  name: (a, b) => a.name.localeCompare(b.name), date: (a, b) => b.installed_at - a.installed_at,
  size: (a, b) => b.size - a.size, category: (a, b) => a.category.localeCompare(b.category) || a.name.localeCompare(b.name),
};

export default function Mods() {
  const { state, run, preview, toast } = useApp();
  const [buildId, setBuild] = useState(Number(localStorage.getItem("build")) || (state.builds[0]?.id ?? 0));
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState("");
  const [status, setStatus] = useState<Status>("all");
  const [sort, setSort] = useState<Sort>("name");
  const [compact, setCompact] = useState(localStorage.getItem("mods-compact") === "1");
  const [grouped, setGrouped] = useState(localStorage.getItem("mods-grouped") === "1");
  const [picked, setPicked] = useState<number[]>([]);
  const [open, setOpen] = useState<{ id: number; edit: boolean } | null>(null);
  const [menu, setMenu] = useState<number | null>(null);
  const [install, setInstall] = useState<string | null>(null);
  const [drag, setDrag] = useState(false);
  const [showIssues, setIssues] = useState(false);

  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    const stop = getCurrentWebview().onDragDropEvent((e) => {
      setDrag(e.payload.type === "enter" || e.payload.type === "over");
      if (e.payload.type === "drop" && e.payload.paths[0]) setInstall(e.payload.paths[0]);
    });
    return () => { stop.then((f) => f()); };
  }, []);
  useEffect(() => {
    if (menu === null) return;
    const close = () => setMenu(null);
    window.addEventListener("click", close);
    return () => window.removeEventListener("click", close);
  }, [menu]);
  const closeDrawer = useCallback(() => setOpen(null), []);

  if (!state.builds.length) return <Empty>{t("Ajoutez d'abord une installation.")}</Empty>;
  const build = state.builds.find((b) => b.id === buildId) ?? state.builds[0];
  const all = state.mods.filter((m) => m.build_id === build.id);
  const match = STATUS.find((s) => s[0] === status)![2];
  const list = all.filter((m) => match(m) && (!category || m.category === category) && m.name.toLowerCase().includes(query.trim().toLowerCase())).sort(SORTS[sort]);
  const issues = state.conflicts.filter((c) => c.build_id === build.id);
  const selected = all.filter((m) => picked.includes(m.id));
  const removable = selected.filter((m) => !m.core);
  const shownMod = all.find((m) => m.id === open?.id);
  const groups: [string, Mod[]][] = grouped ? [...new Set(list.map((m) => m.category))].sort().map((c) => [c, list.filter((m) => m.category === c)]) : [["", list]];
  const allShown = list.length > 0 && list.every((m) => picked.includes(m.id));

  const toggle = (m: Mod) => preview(`${t(m.enabled ? "Désactiver" : "Activer")} « ${m.name} »`, "mod_set_enabled", { id: m.id, enabled: !m.enabled }, t("Fait"));
  const uninstall = async (m: Mod) => { if (await preview(`${t("Désinstaller")} « ${m.name} »`, "mod_uninstall", { id: m.id }, t("Mod désinstallé"))) { setOpen(null); setPicked((p) => p.filter((x) => x !== m.id)); } };
  const bulk = async (enabled: boolean) => { if (await preview(`${t(enabled ? "Activer" : "Désactiver")} — ${selected.length} ${t("mod(s)")}`, "mods_set_enabled", { ids: selected.map((m) => m.id), enabled }, t("Fait"))) setPicked([]); };
  const bulkRemove = async () => { if (await preview(`${t("Désinstaller")} — ${removable.length} ${t("mod(s)")}`, "mods_uninstall", { ids: removable.map((m) => m.id) }, t("Fait"))) setPicked([]); };
  const scan = async () => { const n = await run(() => call<number>("mod_discover", { buildId: build.id })); if (n !== undefined) toast(`${n} ${t("nouveau(x) mod(s) détecté(s)")}`); };
  const exportList = async () => { const path = await pickSave(`mods-${build.name}.json`, "json"); if (path) await run(() => call("mod_list_export", { buildId: build.id, path }), t("Liste exportée")); };
  const importList = async () => { const path = await pickFile(["json"]); if (path) await preview(t("Importer une liste de mods"), "mod_list_import", { buildId: build.id, path }, t("Liste appliquée")); };
  const save = (key: string, v: boolean, set: (v: boolean) => void) => { set(v); localStorage.setItem(key, v ? "1" : "0"); };
  const pick = (id: number) => setPicked((p) => (p.includes(id) ? p.filter((x) => x !== id) : [...p, id]));

  const action = (icon: ReactNode, label: string, run: () => void, disabled = false, danger = false) => (
    <button type="button" role="menuitem" disabled={disabled} onClick={run} className={`flex w-full items-center gap-2 px-3 py-2 text-left text-[13px] hover:bg-line disabled:pointer-events-none disabled:opacity-35 ${danger ? "text-danger" : ""}`}>{icon}{t(label)}</button>
  );

  const row = (m: Mod) => {
    const sel = picked.includes(m.id);
    const flagged = issues.some((c) => c.mods.includes(m.name));
    return (
      <li key={m.id} onClick={() => setOpen({ id: m.id, edit: false })}
        className={`group relative flex cursor-pointer items-center gap-4 rounded-xl border px-3 transition-colors ${compact ? "py-1.5" : "py-3"} ${sel ? "border-accent2/60 bg-raised" : "border-line bg-panel hover:border-dim/40 hover:bg-[color-mix(in_srgb,var(--panel),white_2%)]"}`}>
        <input type="checkbox" checked={sel} aria-label={`${t("Sélectionner")} ${m.name}`} onClick={(e) => e.stopPropagation()} onChange={() => pick(m.id)} />
        {!compact && <ModThumb mod={m} className={`h-14 w-14 ${m.enabled ? "" : "opacity-50"}`} />}
        <div className="min-w-0 flex-1">
          <div className="flex items-baseline gap-2">
            <button type="button" className={`truncate text-left font-semibold ${m.enabled ? "" : "text-dim"}`} onClick={(e) => { e.stopPropagation(); setOpen({ id: m.id, edit: false }); }}>{m.name}</button>
            {m.version && <span className="shrink-0 text-xs text-dim">{m.version}</span>}
            {flagged && <span className="shrink-0 text-xs text-warn">{t("à vérifier")}</span>}
          </div>
          {!compact && <>
            <div className="truncate text-xs text-dim">{t(m.category)} · {t(m.core ? "Livré avec le port" : m.managed ? "Installé par Mandy" : "Détecté")}</div>
            <div className="truncate font-mono text-[11px] text-dim/70" title={m.files.map((f) => f.rel).join("\n")}>{m.files[0]?.rel}{m.files.length > 1 && `  +${m.files.length - 1}`}</div>
          </>}
        </div>
        {compact && <span className="hidden w-36 shrink-0 truncate text-xs text-dim md:block">{t(m.category)}</span>}
        <dl className="hidden shrink-0 grid-cols-3 gap-4 text-right text-xs lg:grid">
          <div className="w-16"><dt className="sr-only">{t("Fichiers")}</dt><dd>{m.files.length} <span className="text-dim">{t("fich.")}</span></dd></div>
          <div className="w-20"><dt className="sr-only">{t("Taille")}</dt><dd>{bytes(m.size)}</dd></div>
          <div className="w-24 text-dim"><dt className="sr-only">{t("Ajouté le")}</dt><dd>{date(m.installed_at)}</dd></div>
        </dl>
        <div className="flex w-28 shrink-0 items-center justify-end gap-2" onClick={(e) => e.stopPropagation()}>
          <span className="text-xs text-dim">{t(m.enabled ? "Activé" : "Désactivé")}</span>
          <button type="button" role="switch" aria-checked={m.enabled} aria-label={`${t(m.enabled ? "Désactiver" : "Activer")} ${m.name}`} onClick={() => toggle(m)}
            className={`h-5 w-9 shrink-0 rounded-full p-0.5 transition-colors ${m.enabled ? "bg-accent" : "bg-line"}`}>
            <span className={`block h-4 w-4 rounded-full transition-transform ${m.enabled ? "translate-x-4 bg-[#1c0f16]" : "bg-dim"}`} />
          </button>
        </div>
        <div className="relative shrink-0" onClick={(e) => e.stopPropagation()}>
          <IconBtn label={`${t("Actions")} ${m.name}`} icon={<MoreHorizontal size={16} />} onClick={(e) => { e.stopPropagation(); setMenu(menu === m.id ? null : m.id); }} />
          {menu === m.id && (
            <div role="menu" className="rise absolute right-0 top-10 z-20 w-52 overflow-hidden rounded-lg border border-line bg-raised py-1 shadow-xl" onClick={() => setMenu(null)}>
              {action(<Info size={14} />, "Détails", () => setOpen({ id: m.id, edit: false }))}
              {action(<Pencil size={14} />, "Modifier", () => setOpen({ id: m.id, edit: true }))}
              {action(<FolderOpen size={14} />, "Ouvrir le dossier", () => void run(() => call("open_folder", { path: modFolder(m) })), !m.files.length)}
              {action(<Trash2 size={14} />, "Désinstaller", () => void uninstall(m), m.core, true)}
            </div>
          )}
        </div>
      </li>
    );
  };

  return (
    <div>
      <header className="mb-5 flex flex-wrap items-end justify-between gap-4">
        <div>
          <h1 className="font-display text-[22px] font-semibold tracking-tight">{t("Gestionnaire de mods")}</h1>
          <label className="mt-1 flex items-center gap-2 text-xs text-dim">{t("Build")}
            <Select value={build.id} onChange={(v) => { setBuild(v); setPicked([]); setOpen(null); localStorage.setItem("build", String(v)); }} options={state.builds.map((b) => [b.id, `${b.name} ${b.version}`])} className="!h-8" /></label>
        </div>
        <div className="flex flex-wrap gap-2">
          <Btn icon={<RefreshCw size={14} />} onClick={scan}>{t("Détecter")}</Btn>
          <Btn icon={<FolderPlus size={14} />} onClick={async () => { const d = await pickFolder(); if (d) setInstall(d); }}>{t("Installer un dossier")}</Btn>
          <Btn variant="primary" icon={<PackagePlus size={15} />} onClick={async () => { const f = await pickFile(["zip", "rar", "7z", "asi", "luau"]); if (f) setInstall(f); }}>{t("Importer un mod")}</Btn>
        </div>
      </header>

      <div className="mb-4 grid grid-cols-4 gap-px overflow-hidden rounded-xl border border-line bg-line">
        <Stat label={t("Mods")} value={all.length} onClick={() => setStatus("all")} />
        <Stat label={t("Activés")} value={all.filter((m) => m.enabled).length} onClick={() => setStatus("on")} />
        <Stat label={t("Désactivés")} value={all.filter((m) => !m.enabled).length} onClick={() => setStatus("off")} />
        <Stat label={t("Points à vérifier")} value={issues.length} onClick={issues.length ? () => setIssues(!showIssues) : undefined} />
      </div>
      {showIssues && issues.length > 0 && (
        <ul className="mb-4 max-h-52 space-y-2 overflow-auto rounded-xl border border-line bg-panel p-4 text-xs">{issues.map((c, i) => <li key={i} className="border-l-2 border-warn pl-2"><b>{c.mods.join(" / ")}</b> <span className="selectable break-all">{c.detail}</span><div className="text-dim">{c.solution}</div></li>)}</ul>
      )}
      {drag && <div className="mb-3 rounded-xl border border-dashed border-accent/70 p-8 text-center">{t("Déposez l'archive pour la prévisualiser")}</div>}

      <div className="mb-2 flex flex-wrap items-center gap-2">
        <div className="relative min-w-52 flex-1">
          <Search size={14} className="absolute left-3 top-1/2 -translate-y-1/2 text-dim" />
          <input className="input !pl-9" placeholder={t("Rechercher un mod…")} aria-label={t("Rechercher un mod…")} value={query} onChange={(e) => setQuery(e.target.value)} />
        </div>
        <Select value={category} onChange={setCategory} options={[["", t("Toutes les catégories")], ...[...new Set([...state.categories, ...all.map((m) => m.category)])].map((c) => [c, t(c)] as [string, string])]} />
        <Select value={sort} onChange={setSort} options={[["name", t("Trier : nom")], ["date", t("Trier : date")], ["size", t("Trier : taille")], ["category", t("Trier : catégorie")]]} />
        <Btn variant={grouped ? "ghost" : "plain"} aria-pressed={grouped} icon={<ChevronDown size={14} />} onClick={() => save("mods-grouped", !grouped, setGrouped)}>{t("Grouper")}</Btn>
        <IconBtn label={t(compact ? "Affichage détaillé" : "Affichage compact")} icon={compact ? <LayoutList size={16} /> : <Rows3 size={16} />} onClick={() => save("mods-compact", !compact, setCompact)} />
        <IconBtn label={t("Exporter la liste des mods")} icon={<Download size={16} />} onClick={exportList} />
        <IconBtn label={t("Importer une liste de mods")} icon={<Upload size={16} />} onClick={importList} />
      </div>
      <div className="mb-3 flex flex-wrap gap-1 border-b border-line">
        {STATUS.map(([id, name, f]) => <button key={id} type="button" aria-pressed={status === id} onClick={() => setStatus(id)} className={`-mb-px border-b-2 px-3 py-2 text-[13px] transition-colors ${status === id ? "border-accent text-ink" : "border-transparent text-dim hover:text-ink"}`}>{t(name)} <span className="text-dim">{all.filter(f).length}</span></button>)}
      </div>

      <div className={`mb-2 flex min-h-11 flex-wrap items-center gap-2 rounded-lg px-3 ${selected.length ? "border border-accent2/50 bg-raised" : ""}`}>
        <label className="flex items-center gap-4 text-xs text-dim">
          <input type="checkbox" checked={allShown} disabled={!list.length} onChange={() => setPicked(allShown ? [] : list.map((m) => m.id))} />
          {selected.length ? `${selected.length} ${t("sélectionné(s)")}` : `${list.length} ${t("affiché(s)")}`}
        </label>
        {selected.length > 0 && <div className="ml-auto flex flex-wrap gap-2 py-1">
          <Btn onClick={() => bulk(true)}>{t("Activer")}</Btn>
          <Btn onClick={() => bulk(false)}>{t("Désactiver")}</Btn>
          <Btn variant="danger" disabled={!removable.length} onClick={bulkRemove}>{t("Désinstaller")} ({removable.length})</Btn>
          <IconBtn label={t("Tout désélectionner")} icon={<X size={15} />} onClick={() => setPicked([])} />
        </div>}
      </div>

      {list.length === 0 && <Empty>{t(all.length ? "Aucun mod ne correspond à ces filtres." : "Aucun mod. Glissez une archive ZIP, RAR ou 7Z dans la fenêtre.")}</Empty>}
      {groups.map(([name, mods]) => (
        <section key={name} className="mb-4">
          {name && <h2 className="mb-2 text-[11px] font-medium uppercase tracking-wider text-dim">{t(name)} · {mods.length}</h2>}
          <ul className={compact ? "space-y-1" : "space-y-2"}>{mods.map(row)}</ul>
        </section>
      ))}

      {shownMod && <ModDrawer key={`${shownMod.id}-${open!.edit}`} mod={shownMod} editing={open!.edit} onClose={closeDrawer} onToggle={() => toggle(shownMod)} onUninstall={() => uninstall(shownMod)} />}
      {install && <Installer source={install} buildId={build.id} onClose={() => setInstall(null)} />}
    </div>
  );
}

function Installer({ source, buildId, onClose }: { source: string; buildId: number; onClose: () => void }) {
  const { state, preview, toast } = useApp();
  const fileName = source.split(/[\\/]/).pop()!.replace(/\.(zip|rar|7z)$/i, "");
  const [plan, setPlan] = useState<Plan | null>(null);
  const [meta, setMeta] = useState({ name: fileName, author: "", version: "", category: "Divers", url: "", description: "", requires: "", incompatible: "" });
  const [build, setBuild] = useState(buildId);
  const [allowGame, setAllowGame] = useState(false);
  useEffect(() => { call<Plan>("mod_preview", { source }).then(setPlan).catch((e) => { toast(String(e), "error"); onClose(); }); }, [source]); // eslint-disable-line
  const edit = (i: number, patch: Partial<PlanFile>) => setPlan((p) => p && { ...p, files: p.files.map((f, n) => (n === i ? { ...f, ...patch } : f)) });
  const list = (s: string) => s.split(",").map((x) => x.trim()).filter(Boolean);
  const install = async () => {
    const request = { build_id: build, source, files: plan!.files, allow_game: allowGame, meta: { ...meta, requires: list(meta.requires), incompatible: list(meta.incompatible) } };
    if (await preview(`${t("Installer")} « ${meta.name} »`, "mod_install", { request }, t("Mod installé"))) onClose();
  };
  const field = (label: string, key: keyof typeof meta) => <Field label={t(label)}><input className="input" value={meta[key]} onChange={(e) => setMeta({ ...meta, [key]: e.target.value })} /></Field>;
  return (
    <Modal title={t("Installation guidée")} onClose={onClose} wide footer={<><Btn onClick={onClose}>{t("Annuler")}</Btn><Btn variant="primary" disabled={!plan?.files.some((f) => f.root)} onClick={install}>{t("Voir les changements")}</Btn></>}>
      <p className="selectable mb-3 break-all text-xs text-dim">{source}</p>
      {!plan ? <p>{t("Analyse…")}</p> : (
        <div className="space-y-3">
          {plan.warnings.map((w) => <Note key={w}>{w}</Note>)}
          <div className="grid grid-cols-3 gap-2">
            {field("Nom", "name")}{field("Auteur", "author")}{field("Version", "version")}
            <Field label={t("Catégorie")}><Select value={meta.category} onChange={(category) => setMeta({ ...meta, category })} options={state.categories.map((c) => [c, t(c)])} className="!w-full" /></Field>
            <Field label={t("Build cible")}><Select value={build} onChange={setBuild} options={state.builds.map((b) => [b.id, b.name])} className="!w-full" /></Field>
            {field("URL d'origine", "url")}{field("Description", "description")}{field("Dépendances (noms, virgules)", "requires")}{field("Incompatibles (noms, virgules)", "incompatible")}
          </div>
          <table className="table text-xs">
            <thead><tr><th>{t("Fichier de l'archive")}</th><th>{t("Destination")}</th><th>{t("Chemin")}</th></tr></thead>
            <tbody>{plan.files.slice(0, 300).map((f, i) => (
              <tr key={f.source}><td className="selectable max-w-64 break-all">{f.source}</td>
                <td><Select value={f.root} onChange={(root) => edit(i, { root, dest: f.dest || f.source })} options={ROOTS.map(([v, l]) => [v, t(l)])} className="!h-8" /></td>
                <td><input className="input !h-8" value={f.dest} disabled={!f.root} onChange={(e) => edit(i, { dest: e.target.value })} /></td></tr>
            ))}</tbody>
          </table>
          {plan.files.length > 300 && <p className="text-dim">+ {plan.files.length - 300} {t("fichiers (destination proposée conservée)")}</p>}
          {plan.files.some((f) => f.root === "game") && <label className="flex items-center gap-2 text-warn"><input type="checkbox" checked={allowGame} onChange={(e) => setAllowGame(e.target.checked)} />{t("J'autorise l'écriture dans le dossier du jeu, partagé par toutes les builds.")}</label>}
        </div>
      )}
    </Modal>
  );
}
