import { FolderOpen } from "lucide-react";
import { useState } from "react";
import { call, pickFile, pickFolder } from "../lib/api";
import { bytes, date, duration } from "../lib/format";
import { t } from "../lib/i18n";
import type { Build } from "../lib/types";
import { Btn, Field, IconBtn, ImagePick, Modal, useApp } from "../lib/ui";

const EMPTY: Build = {
  id: 0, name: "", port: "", runtime_dir: "", game_dir: "", launch_exe: "", engine_exe: "", args: [], work_dir: "", env: {}, config_paths: [], save_paths: [],
  mods_dir: "", image: "", version: "", confidence: 0, active_profile_id: null, game_version: "", profile_name: "", playtime: 0, last_played: null, mods_total: 0, mods_enabled: 0, status: "ready",
};
const lines = (s: string) => s.split("\n").map((x) => x.trim()).filter(Boolean);

export default function BuildSheet({ id, onClose }: { id: number | "new"; onClose: () => void }) {
  const { state, run, confirm, preview, play } = useApp();
  const [cloning, setCloning] = useState<{ dest: string; items: { name: string; size: number; on: boolean }[] } | null>(null);
  const original = state.builds.find((b) => b.id === id) ?? EMPTY;
  const [b, setB] = useState<Build>(original);
  const [args, setArgs] = useState(original.args.join("\n"));
  const [env, setEnv] = useState(Object.entries(original.env).map(([k, v]) => `${k}=${v}`).join("\n"));
  const [configs, setConfigs] = useState(original.config_paths.join("\n"));
  const [saves, setSaves] = useState(original.save_paths.join("\n"));
  const [size, setSize] = useState("");
  const set = (patch: Partial<Build>) => setB((v) => ({ ...v, ...patch }));

  const path = (label: string, key: "runtime_dir" | "game_dir" | "launch_exe" | "engine_exe" | "work_dir" | "mods_dir", exe = false, hint?: string) => (
    <Field label={label} hint={hint}>
      <div className="flex gap-1">
        <input className="input" value={b[key]} onChange={(e) => set({ [key]: e.target.value })} />
        <IconBtn label={t("Parcourir")} icon={<FolderOpen size={15} />} onClick={async () => { const p = exe ? await pickFile(["exe"]) : await pickFolder(); if (p) set({ [key]: p }); }} />
      </div>
    </Field>
  );

  const save = async () => {
    const envMap = Object.fromEntries(lines(env).map((l) => [l.split("=")[0], l.split("=").slice(1).join("=")]));
    const build = { ...b, args: lines(args), env: envMap, config_paths: lines(configs), save_paths: lines(saves) };
    if ((await run(() => call<number>("save_build", { build }), t("Build enregistrée"))) !== undefined) onClose();
  };
  const remove = async () => {
    if (await confirm(t("Retirer la référence ?"), t("Les fichiers restent sur le disque. Les profils, mods suivis et snapshots de cette build sont oubliés ; l'historique des sessions est conservé."), t("Retirer"))) {
      await run(() => call("remove_build", { id: b.id }));
      onClose();
    }
  };
  const clone = async () => {
    const dest = await pickFolder(t("Dossier de destination vide"));
    if (!dest) return;
    const entries = await run(() => call<{ name: string; size: number }[]>("top_entries", { dir: b.runtime_dir }));
    if (!entries) return;
    setCloning({ dest, items: entries.map((e) => ({ ...e, on: true })) });
  };
  const applyClone = async () => {
    const items = cloning!.items.filter((i) => i.on).map((i) => i.name);
    if (await preview(t("Cloner la build"), "clone_build", { id: b.id, dest: cloning!.dest, items, name: `${b.name} (copie)` }, t("Build clonée"))) onClose();
  };

  return (
    <Modal title={b.id ? original.name : t("Ajouter une installation")} onClose={onClose} wide footer={<>
      {b.id > 0 && <><Btn variant="danger" className="mr-auto" onClick={remove}>{t("Retirer la référence")}</Btn><Btn onClick={clone}>{t("Cloner…")}</Btn><Btn disabled={original.status !== "ready"} onClick={() => play(b.id)}>{t("Jouer")}</Btn><Btn onClick={() => run(() => call("open_folder", { path: b.runtime_dir }))}>{t("Ouvrir le dossier")}</Btn></>}
      <Btn variant="primary" onClick={save}>{t("Enregistrer")}</Btn>
    </>}>
      {b.id > 0 && (
        <dl className="mb-4 grid grid-cols-4 gap-3 rounded-xl border border-line p-3 text-xs">
          {([["Temps de jeu", duration(b.playtime)], ["Dernière utilisation", date(b.last_played)], ["Mods actifs", `${b.mods_enabled}/${b.mods_total}`], ["Profil", b.profile_name || "—"],
            ["Port", b.port || "—"], ["Version du port", b.version || "—"], ["Version du jeu (nom du dossier)", b.game_version || "—"]] as const).map(([k, v]) => <div key={k}><dt className="text-dim">{t(k)}</dt><dd>{v}</dd></div>)}
          <div><dt className="text-dim">{t("Taille du port")}</dt><dd>{size || <button className="text-accent underline" onClick={async () => { const e = await call<{ size: number }[]>("top_entries", { dir: b.runtime_dir }); setSize(bytes(e.reduce((a, x) => a + x.size, 0))); }}>{t("Calculer")}</button>}</dd></div>
        </dl>
      )}
      {cloning && (
        <Modal title={t("Éléments à copier")} onClose={() => setCloning(null)} footer={<Btn variant="primary" onClick={applyClone}>{t("Voir les changements")}</Btn>}>
          <p className="mb-2 text-xs text-dim">{bytes(cloning.items.filter((i) => i.on).reduce((a, i) => a + i.size, 0))} → {cloning.dest}</p>
          {cloning.items.map((item, n) => (
            <label key={item.name} className="flex gap-2 py-0.5"><input type="checkbox" checked={item.on} onChange={(e) => setCloning({ ...cloning, items: cloning.items.map((x, i) => (i === n ? { ...x, on: e.target.checked } : x)) })} />
              <span className="flex-1">{item.name}</span><span className="text-dim">{bytes(item.size)}</span></label>
          ))}
        </Modal>
      )}
      <div className="grid grid-cols-2 gap-3">
        <Field label={t("Nom")}><input className="input" value={b.name} onChange={(e) => set({ name: e.target.value })} /></Field>
        <Field label={t("Type de portage")}><input className="input" value={b.port} onChange={(e) => set({ port: e.target.value })} /></Field>
        {path(t("Dossier de la build"), "runtime_dir")}
        {path(t("Dossier du jeu"), "game_dir")}
        {path(t("Programme à lancer"), "launch_exe", true)}
        {path(t("Moteur suivi (temps de jeu)"), "engine_exe", true, t("Le processus qui tourne pendant la partie."))}
        {path(t("Dossier de travail"), "work_dir")}
        {path(t("Dossier « mods »"), "mods_dir")}
        <Field label={t("Arguments (un par ligne)")}><textarea className="input" rows={3} value={args} onChange={(e) => setArgs(e.target.value)} /></Field>
        <Field label={t("Variables d'environnement (NOM=valeur)")}><textarea className="input" rows={3} value={env} onChange={(e) => setEnv(e.target.value)} /></Field>
        <Field label={t("Fichiers de configuration (un par ligne)")}><textarea className="input text-xs" rows={4} value={configs} onChange={(e) => setConfigs(e.target.value)} /></Field>
        <Field label={t("Emplacements de sauvegarde (un par ligne)")}><textarea className="input text-xs" rows={4} value={saves} onChange={(e) => setSaves(e.target.value)} /></Field>
        <Field label={t("Image")}><ImagePick value={b.image} onChange={(image) => set({ image })} /></Field>
      </div>
    </Modal>
  );
}
