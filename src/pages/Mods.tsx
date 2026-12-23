import { PackagePlus, RefreshCw, Trash2, Pencil } from "lucide-react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect, useState } from "react";
import { call, pickFile, pickFolder } from "../lib/api";
import { bytes, date } from "../lib/format";
import { t } from "../lib/i18n";
import type { Mod } from "../lib/types";
import { Art, Badge, Btn, Card, Empty, Field, IconBtn, ImagePick, Modal, Select, Title, useApp } from "../lib/ui";

type PlanFile = { source: string; root: string; dest: string };
type Plan = { files: PlanFile[]; recognized: boolean; warnings: string[] };
const ROOTS: [string, string][] = [["", "Ignorer"], ["runtime", "Dossier de la build"], ["mods", "Dossier mods"], ["game", "Dossier du jeu (partagé)"]];

export default function Mods() {
  const { state, run, preview, toast } = useApp();
  const [buildId, setBuild] = useState(state.builds[0]?.id ?? 0);
  const [filter, setFilter] = useState("");
  const [category, setCategory] = useState("");
  const [install, setInstall] = useState<string | null>(null);
  const [edit, setEdit] = useState<Mod | null>(null);
  const [drag, setDrag] = useState(false);

  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    const stop = getCurrentWebview().onDragDropEvent((e) => {
      setDrag(e.payload.type === "enter" || e.payload.type === "over");
      if (e.payload.type === "drop" && e.payload.paths[0]) setInstall(e.payload.paths[0]);
    });
    return () => { stop.then((f) => f()); };
  }, []);

  if (!state.builds.length) return <Empty>{t("Ajoutez d'abord une installation.")}</Empty>;
  const mods = state.mods.filter((m) => m.build_id === buildId && (!category || m.category === category) && m.name.toLowerCase().includes(filter.toLowerCase()));
  const conflicts = state.conflicts.filter((c) => c.build_id === buildId);

  return (
    <div>
      <Title actions={<>
        <Select value={buildId} onChange={setBuild} options={state.builds.map((b) => [b.id, b.name])} />
        <Btn icon={<RefreshCw size={14} />} onClick={async () => { const n = await run(() => call<number>("mod_discover", { buildId })); if (n !== undefined) toast(`${n} ${t("nouveau(x) mod(s) détecté(s)")}`); }}>{t("Détecter")}</Btn>
        <Btn onClick={async () => { const d = await pickFolder(); if (d) setInstall(d); }}>{t("Installer un dossier")}</Btn>
        <Btn variant="primary" icon={<PackagePlus size={15} />} onClick={async () => { const f = await pickFile(["zip", "rar", "7z", "asi", "luau"]); if (f) setInstall(f); }}>{t("Importer un mod")}</Btn>
      </>}>Mods</Title>

      {drag && <div className="mb-3 rounded-2xl border-2 border-dashed border-accent p-8 text-center">{t("Déposez l'archive pour la prévisualiser")}</div>}
      {conflicts.length > 0 && (
        <Card className="mb-4 !border-amber-400/40">
          <b className="text-amber-300">{conflicts.length} {t("point(s) à vérifier")}</b>
          <ul className="mt-2 max-h-40 space-y-1 overflow-auto text-xs">{conflicts.map((c, i) => <li key={i} className="break-all"><b>{c.mods.join(" / ")}</b> — {c.detail}<span className="text-dim"> · {c.solution}</span></li>)}</ul>
        </Card>
      )}
      <div className="mb-3 flex gap-2">
        <input className="input" placeholder={t("Filtrer…")} value={filter} onChange={(e) => setFilter(e.target.value)} />
        <Select value={category} onChange={setCategory} options={[["", t("Toutes les catégories")], ...state.categories.map((c) => [c, t(c)] as [string, string])]} />
      </div>
      {mods.length === 0 && <Empty>{t("Aucun mod. Glissez une archive ZIP, RAR ou 7Z dans la fenêtre.")}</Empty>}
      <ul className="space-y-2">
        {mods.map((m) => (
          <li key={m.id} className="flex items-center gap-3 rounded-xl border border-line bg-panel p-2.5">
            <Art path={m.image} seed={m.name} className="h-12 w-20 shrink-0 rounded-lg" />
            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-center gap-2"><b className="truncate">{m.name}</b>{m.version && <span className="text-dim">{m.version}</span>}<Badge>{t(m.category)}</Badge>{!m.managed && <Badge tone="accent">{t("détecté")}</Badge>}</div>
              <div className="truncate text-xs text-dim">{m.author && `${m.author} · `}{m.files.length} {t("fichier(s)")} · {bytes(m.size)} · {date(m.installed_at)} · {m.files[0]?.rel}</div>
            </div>
            <label className="flex cursor-pointer items-center gap-2 text-xs">
              <input type="checkbox" className="h-4 w-4 accent-[var(--accent)]" checked={m.enabled} onChange={() => preview(`${m.enabled ? t("Désactiver") : t("Activer")} « ${m.name} »`, "mod_set_enabled", { id: m.id, enabled: !m.enabled }, t("Fait"))} />
              {m.enabled ? t("Activé") : t("Désactivé")}
            </label>
            <IconBtn label={t("Détails")} icon={<Pencil size={15} />} onClick={() => setEdit(m)} />
            <IconBtn label={t("Désinstaller")} icon={<Trash2 size={15} />} disabled={m.core} onClick={() => preview(`${t("Désinstaller")} « ${m.name} »`, "mod_uninstall", { id: m.id }, t("Mod désinstallé"))} />
          </li>
        ))}
      </ul>
      {install && <Installer source={install} buildId={buildId} onClose={() => setInstall(null)} />}
      {edit && <Details mod={edit} onClose={() => setEdit(null)} />}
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
          {plan.warnings.map((w) => <p key={w} className="rounded-lg border border-amber-400/30 p-2 text-amber-200">{w}</p>)}
          <div className="grid grid-cols-3 gap-2">
            {field("Nom", "name")}{field("Auteur", "author")}{field("Version", "version")}
            <Field label={t("Catégorie")}><Select value={meta.category} onChange={(category) => setMeta({ ...meta, category })} options={state.categories.map((c) => [c, t(c)])} className="!w-full" /></Field>
            <Field label={t("Build cible")}><Select value={build} onChange={setBuild} options={state.builds.map((b) => [b.id, b.name])} className="!w-full" /></Field>
            {field("URL d'origine", "url")}{field("Description", "description")}{field("Dépendances (noms, virgules)", "requires")}{field("Incompatibles (noms, virgules)", "incompatible")}
          </div>
          <table className="w-full text-xs">
            <thead className="text-left text-dim"><tr><th className="py-1">{t("Fichier de l'archive")}</th><th>{t("Destination")}</th><th>{t("Chemin")}</th></tr></thead>
            <tbody>{plan.files.slice(0, 300).map((f, i) => (
              <tr key={f.source} className="border-t border-line/60"><td className="selectable max-w-64 break-all py-1 pr-2">{f.source}</td>
                <td><Select value={f.root} onChange={(root) => edit(i, { root, dest: f.dest || f.source })} options={ROOTS.map(([v, l]) => [v, t(l)])} className="!py-1" /></td>
                <td><input className="input !py-1" value={f.dest} disabled={!f.root} onChange={(e) => edit(i, { dest: e.target.value })} /></td></tr>
            ))}</tbody>
          </table>
          {plan.files.length > 300 && <p className="text-dim">+ {plan.files.length - 300} {t("fichiers (destination proposée conservée)")}</p>}
          {plan.files.some((f) => f.root === "game") && <label className="flex gap-2 text-amber-200"><input type="checkbox" checked={allowGame} onChange={(e) => setAllowGame(e.target.checked)} />{t("J'autorise l'écriture dans le dossier du jeu, partagé par toutes les builds.")}</label>}
        </div>
      )}
    </Modal>
  );
}

function Details({ mod, onClose }: { mod: Mod; onClose: () => void }) {
  const { state, run } = useApp();
  const [m, setM] = useState(mod);
  const [newCategory, setNew] = useState("");
  const field = (label: string, key: "name" | "author" | "version" | "url" | "description" | "source") => <Field label={t(label)}><input className="input" value={m[key]} onChange={(e) => setM({ ...m, [key]: e.target.value })} /></Field>;
  return (
    <Modal title={mod.name} onClose={onClose} wide footer={<Btn variant="primary" onClick={async () => { await run(() => call("mod_update", { item: m }), t("Enregistré")); onClose(); }}>{t("Enregistrer")}</Btn>}>
      <div className="grid grid-cols-2 gap-3">
        {field("Nom", "name")}{field("Auteur", "author")}{field("Version", "version")}{field("URL d'origine", "url")}{field("Description", "description")}{field("Source", "source")}
        <Field label={t("Catégorie")}><Select value={m.category} onChange={(category) => setM({ ...m, category })} options={state.categories.map((c) => [c, t(c)])} className="!w-full" /></Field>
        <Field label={t("Nouvelle catégorie")}><div className="flex gap-2"><input className="input" value={newCategory} onChange={(e) => setNew(e.target.value)} />
          <Btn onClick={async () => { await run(() => call("category_set", { name: newCategory, remove: false })); setM({ ...m, category: newCategory }); setNew(""); }}>{t("Ajouter")}</Btn>
          <Btn variant="plain" onClick={() => run(() => call("category_set", { name: m.category, remove: true }))}>{t("Supprimer la catégorie")}</Btn></div></Field>
        <Field label={t("Dépendances (noms, virgules)")}><input className="input" value={m.requires.join(", ")} onChange={(e) => setM({ ...m, requires: e.target.value.split(",").map((x) => x.trimStart()) })} /></Field>
        <Field label={t("Incompatibles (noms, virgules)")}><input className="input" value={m.incompatible.join(", ")} onChange={(e) => setM({ ...m, incompatible: e.target.value.split(",").map((x) => x.trimStart()) })} /></Field>
        <Field label={t("Image")}><ImagePick value={m.image} onChange={(image) => setM({ ...m, image })} /></Field>
      </div>
      <h3 className="mb-1 mt-4">{t("Fichiers suivis")}</h3>
      <ul className="selectable max-h-48 overflow-auto text-xs text-dim">{m.files.map((f) => <li key={f.id} className="break-all">{f.root}\{f.rel}</li>)}</ul>
    </Modal>
  );
}
