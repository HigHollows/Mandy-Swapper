import { FolderOpen, Pencil, Trash2, X } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { call } from "../lib/api";
import { bytes, date, dateTime } from "../lib/format";
import { t } from "../lib/i18n";
import type { Mod } from "../lib/types";
import { Btn, Field, IconBtn, ImagePick, Select, useApp } from "../lib/ui";
import { ModThumb, useLogo } from "./ModThumb";

/** Dossier qui contient réellement le premier fichier du mod (rangé ou en place). */
export const modFolder = (m: Mod) => { const f = m.files[0]; return f ? (f.parked ?? `${f.root}/${f.rel}`) : ""; };

const Section = ({ title, children }: { title: string; children: ReactNode }) => (
  <section className="border-t border-line px-5 py-4"><h3 className="mb-2 text-[11px] font-medium uppercase tracking-wider text-dim">{title}</h3>{children}</section>
);
const Info = ({ k, v }: { k: string; v?: string }) => (
  <div className="flex justify-between gap-4 py-1 text-[13px]"><span className="text-dim">{k}</span>{v ? <span className="selectable min-w-0 break-words text-right">{v}</span> : <span className="italic text-dim/70">{t("Non renseigné")}</span>}</div>
);

export default function ModDrawer({ mod, editing, onClose, onToggle, onUninstall }: { mod: Mod; editing: boolean; onClose: () => void; onToggle: () => void; onUninstall: () => void }) {
  const { state, run } = useApp();
  const [edit, setEdit] = useState<Mod | null>(editing ? mod : null);
  const [history, setHistory] = useState<[number, string][]>([]);
  const [newCategory, setNew] = useState("");
  const logo = useLogo(mod);
  useEffect(() => { call<[number, string][]>("mod_history", { id: mod.id }).then((h) => setHistory(h ?? [])).catch(() => {}); }, [mod.id, mod.enabled]);
  useEffect(() => {
    const k = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [onClose]);

  const build = state.builds.find((b) => b.id === mod.build_id);
  const peers = state.mods.filter((m) => m.build_id === mod.build_id);
  const conflicts = state.conflicts.filter((c) => c.build_id === mod.build_id && c.mods.includes(mod.name));
  const relation = (name: string) => peers.find((m) => m.name.toLowerCase() === name.toLowerCase());
  const save = async () => {
    await run(() => call("mod_update", { item: { ...edit!, requires: edit!.requires.map((s) => s.trim()).filter(Boolean), incompatible: edit!.incompatible.map((s) => s.trim()).filter(Boolean) } }), t("Enregistré"));
    setEdit(null);
  };
  const field = (label: string, key: "name" | "author" | "version" | "url" | "description") => (
    <Field label={t(label)}><input className="input" value={edit![key]} onChange={(e) => setEdit({ ...edit!, [key]: e.target.value })} /></Field>
  );

  return (
    <div className="fixed inset-0 z-30 flex justify-end bg-[#08080b]/55" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <aside role="dialog" aria-label={mod.name} className="rise flex h-full w-full max-w-[30rem] flex-col border-l border-line bg-panel shadow-2xl">
        <header className="flex items-start gap-3 p-5">
          <ModThumb mod={mod} className="h-16 w-16" />
          <div className="min-w-0 flex-1">
            <h2 className="break-words font-display text-lg font-semibold leading-tight">{mod.name}</h2>
            <p className="mt-0.5 text-[13px] text-dim">{t(mod.category)} · {t(mod.enabled ? "Activé" : "Désactivé")}</p>
            {logo && !mod.image && <p className="mt-0.5 text-[11px] text-dim">{t("Logo")} — {logo.from}</p>}
          </div>
          <IconBtn label={t("Fermer")} icon={<X size={18} />} onClick={onClose} />
        </header>

        <div className="min-h-0 flex-1 overflow-auto">
          {edit ? (
            <div className="space-y-3 border-t border-line p-5">
              {field("Nom", "name")}{field("Description", "description")}{field("Auteur", "author")}{field("Version", "version")}{field("URL d'origine", "url")}
              <Field label={t("Catégorie")}><Select value={edit.category} onChange={(category) => setEdit({ ...edit, category })} options={state.categories.map((c) => [c, t(c)])} className="!w-full" /></Field>
              <Field label={t("Nouvelle catégorie")}><div className="flex gap-2"><input className="input" value={newCategory} onChange={(e) => setNew(e.target.value)} />
                <Btn onClick={async () => { await run(() => call("category_set", { name: newCategory, remove: false })); setEdit({ ...edit, category: newCategory.trim() }); setNew(""); }} disabled={!newCategory.trim()}>{t("Ajouter")}</Btn></div></Field>
              <Btn variant="plain" onClick={async () => { await run(() => call("category_set", { name: edit.category, remove: true })); setEdit({ ...edit, category: "Divers" }); }} disabled={["Divers", "Composant du port"].includes(edit.category)}>{t("Supprimer la catégorie")}</Btn>
              <Field label={t("Dépendances (noms, virgules)")}><input className="input" value={edit.requires.join(",")} onChange={(e) => setEdit({ ...edit, requires: e.target.value.split(",") })} /></Field>
              <Field label={t("Incompatibles (noms, virgules)")}><input className="input" value={edit.incompatible.join(",")} onChange={(e) => setEdit({ ...edit, incompatible: e.target.value.split(",") })} /></Field>
              <Field label={t("Image")}><ImagePick value={edit.image} onChange={(image) => setEdit({ ...edit, image })} /></Field>
            </div>
          ) : (
            <>
              <Section title={t("Description")}><p className={`selectable text-[13px] ${mod.description ? "" : "italic text-dim/70"}`}>{mod.description || t("Non renseigné")}</p></Section>
              <Section title={t("Informations")}>
                <Info k={t("Auteur")} v={mod.author} /><Info k={t("Version")} v={mod.version} /><Info k={t("Build associée")} v={build && `${build.name} ${build.version}`} />
                <Info k={t("Origine")} v={t(mod.core ? "Livré avec le port" : mod.managed ? "Installé par Mandy" : "Détecté sur le disque")} />
                <Info k={t("Ajouté le")} v={date(mod.installed_at)} /><Info k={t("Taille")} v={bytes(mod.size)} />
                <Info k={t("Adresse d'origine")} v={mod.url} />
                {mod.url.startsWith("https://") && <Btn className="mt-1" onClick={() => run(() => call("open_url", { url: mod.url }))}>{t("Ouvrir la page")}</Btn>}
              </Section>
              <Section title={t("Compatibilité")}>
                <p className="text-[13px]">{t("Non vérifiée : aucune source fiable n'indique la compatibilité de ce mod.")}</p>
              </Section>
              <Section title={t("Dépendances")}>
                {!mod.requires.length && !mod.incompatible.length && <p className="text-[13px] italic text-dim/70">{t("Aucune déclarée")}</p>}
                {mod.requires.map((n) => { const d = relation(n); return <Info key={n} k={n} v={t(!d ? "Absente" : d.enabled ? "Présente et active" : "Présente, désactivée")} />; })}
                {mod.incompatible.map((n) => <Info key={n} k={`${t("Incompatible avec")} ${n}`} v={t(relation(n)?.enabled ? "Actif en même temps" : "Pas actif")} />)}
              </Section>
              <Section title={`${t("Conflits")} (${conflicts.length})`}>
                {!conflicts.length && <p className="text-[13px] text-dim">{t("Aucun conflit détecté.")}</p>}
                <ul className="space-y-2">{conflicts.map((c, i) => <li key={i} className="border-l-2 border-warn pl-2 text-xs"><div className="selectable break-all">{c.detail}</div><div className="text-dim">{c.solution}</div></li>)}</ul>
              </Section>
              <Section title={`${t("Fichiers installés")} (${mod.files.length})`}>
                <ul className="selectable max-h-44 space-y-0.5 overflow-auto font-mono text-[11px]">{mod.files.map((f) => <li key={f.id} className="break-all" title={`${f.root}\\${f.rel}`}>{f.rel} <span className="text-dim">{bytes(f.size)}</span></li>)}</ul>
                <p className="selectable mt-2 break-all text-[11px] text-dim">{mod.files[0]?.root}</p>
              </Section>
              <Section title={t("Historique")}>
                {!history.length && <p className="text-[13px] italic text-dim/70">{t("Aucune action enregistrée")}</p>}
                <ul className="space-y-1 text-xs">{history.map(([ts, m], i) => <li key={i} className="flex justify-between gap-3"><span>{m}</span><span className="shrink-0 text-dim">{dateTime(ts)}</span></li>)}</ul>
              </Section>
            </>
          )}
        </div>

        <footer className="flex flex-wrap gap-2 border-t border-line p-4">
          {edit ? <><Btn onClick={() => setEdit(null)}>{t("Annuler")}</Btn><Btn variant="primary" className="ml-auto" disabled={!edit.name.trim()} onClick={save}>{t("Enregistrer")}</Btn></> : <>
            <Btn variant="primary" onClick={onToggle}>{t(mod.enabled ? "Désactiver" : "Activer")}</Btn>
            <Btn icon={<Pencil size={14} />} onClick={() => setEdit(mod)}>{t("Modifier")}</Btn>
            <Btn icon={<FolderOpen size={14} />} disabled={!mod.files.length} onClick={() => run(() => call("open_folder", { path: modFolder(mod) }))}>{t("Dossier")}</Btn>
            <Btn variant="danger" className="ml-auto" icon={<Trash2 size={14} />} disabled={mod.core} onClick={onUninstall}>{t("Désinstaller")}</Btn>
          </>}
        </footer>
      </aside>
    </div>
  );
}
