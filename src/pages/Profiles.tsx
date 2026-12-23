import { Copy, Download, Pencil, Plus, Trash2, Upload } from "lucide-react";
import { useState } from "react";
import { call, pickFile, pickSave } from "../lib/api";
import { t } from "../lib/i18n";
import type { Profile } from "../lib/types";
import { Art, Badge, Btn, Empty, Field, IconBtn, ImagePick, Modal, Select, Title, useApp } from "../lib/ui";

export default function Profiles() {
  const { state, run, preview, confirm, toast, play } = useApp();
  const [buildId, setBuild] = useState(state.builds[0]?.id ?? 0);
  const [edit, setEdit] = useState<Profile | null>(null);
  const [cmp, setCmp] = useState<[number, number]>([0, 0]);
  if (!state.builds.length) return <Empty>{t("Ajoutez d'abord une installation.")}</Empty>;
  const build = state.builds.find((b) => b.id === buildId)!;
  const mods = state.mods.filter((m) => m.build_id === buildId && !m.core);
  const profiles = state.profiles.filter((p) => p.build_id === buildId);
  const blank = (name: string, on: (id: number) => boolean): Profile => ({ id: 0, build_id: buildId, name, args: [], notes: "", image: "", created: 0, mods: Object.fromEntries(mods.map((m) => [m.id, on(m.id)])) });
  const [a, b] = cmp.map((id) => profiles.find((p) => p.id === id));

  return (
    <div>
      <Title actions={<>
        <Select value={buildId} onChange={setBuild} options={state.builds.map((x) => [x.id, x.name])} />
        <Btn icon={<Upload size={14} />} onClick={async () => { const path = await pickFile(["json"]); if (!path) return; const notes = await run(() => call<string[]>("profile_import", { buildId, path }), t("Profil importé")); notes?.forEach((n) => toast(n, "error")); }}>{t("Importer")}</Btn>
        <Btn onClick={() => setEdit(blank("Vanilla", () => false))}>Vanilla</Btn>
        <Btn variant="primary" icon={<Plus size={15} />} onClick={() => setEdit(blank(t("Nouveau profil"), (id) => !!mods.find((m) => m.id === id)?.enabled))}>{t("Depuis l'état actuel")}</Btn>
      </>}>{t("Profils")}</Title>
      {profiles.length === 0 && <Empty>{t("Aucun profil. Un profil fige la liste des mods actifs d'une build (Vanilla, Graphics, Ultimate…).")}</Empty>}
      <div className="grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-3">
        {profiles.map((p) => (
          <article key={p.id} className={`overflow-hidden rounded-2xl border bg-panel ${build.active_profile_id === p.id ? "border-accent/70" : "border-line"}`}>
            <Art path={p.image} seed={p.name} className="h-24 w-full" />
            <div className="space-y-2 p-3">
              <div className="flex justify-between"><b>{p.name}</b>{build.active_profile_id === p.id && <Badge tone="accent">{t("actif")}</Badge>}</div>
              <p className="text-xs text-dim">{Object.values(p.mods).filter(Boolean).length} {t("mod(s) activé(s)")} {p.notes && `· ${p.notes}`}</p>
              <div className="flex flex-wrap gap-1">
                <Btn variant="primary" onClick={() => preview(`${t("Activer le profil")} « ${p.name} »`, "profile_activate", { id: p.id }, t("Profil activé"))}>{t("Activer")}</Btn>
                <Btn onClick={() => play(buildId, p.id)}>{t("Jouer")}</Btn>
                <IconBtn label={t("Modifier")} icon={<Pencil size={14} />} onClick={() => setEdit(p)} />
                <IconBtn label={t("Dupliquer")} icon={<Copy size={14} />} onClick={() => setEdit({ ...p, id: 0, name: `${p.name} (2)` })} />
                <IconBtn label={t("Exporter")} icon={<Download size={14} />} onClick={async () => { const path = await pickSave(`${p.name}.json`, "json"); if (path) await run(() => call("profile_export", { id: p.id, path }), t("Profil exporté")); }} />
                <IconBtn label={t("Supprimer")} icon={<Trash2 size={14} />} onClick={async () => { if (await confirm(t("Supprimer le profil ?"), p.name)) await run(() => call("profile_remove", { id: p.id })); }} />
              </div>
            </div>
          </article>
        ))}
      </div>
      {profiles.length > 1 && (
        <div className="mt-5 rounded-2xl border border-line bg-panel p-4">
          <div className="mb-2 flex items-center gap-2"><b>{t("Comparer")}</b>
            {[0, 1].map((i) => <Select key={i} value={cmp[i]} onChange={(v) => setCmp(i ? [cmp[0], v] : [v, cmp[1]])} options={[[0, "—"], ...profiles.map((p) => [p.id, p.name] as [number, string])]} />)}</div>
          {a && b && <ul className="text-sm">{mods.filter((m) => !!a.mods[m.id] !== !!b.mods[m.id]).map((m) => <li key={m.id}>{m.name} — {a.mods[m.id] ? a.name : b.name} {t("uniquement")}</li>)}
            {mods.every((m) => !!a.mods[m.id] === !!b.mods[m.id]) && <li className="text-dim">{t("Mêmes mods.")}</li>}</ul>}
        </div>
      )}
      {edit && <Editor profile={edit} onClose={() => setEdit(null)} />}
    </div>
  );
}

function Editor({ profile, onClose }: { profile: Profile; onClose: () => void }) {
  const { state, run } = useApp();
  const [p, setP] = useState(profile);
  const [args, setArgs] = useState(profile.args.join("\n"));
  const mods = state.mods.filter((m) => m.build_id === p.build_id && !m.core);
  const save = async () => {
    if ((await run(() => call<number>("profile_save", { profile: { ...p, args: args.split("\n").map((s) => s.trim()).filter(Boolean) } }), t("Profil enregistré"))) !== undefined) onClose();
  };
  return (
    <Modal title={p.id ? p.name : t("Nouveau profil")} onClose={onClose} wide footer={<Btn variant="primary" onClick={save}>{t("Enregistrer")}</Btn>}>
      <div className="grid grid-cols-2 gap-3">
        <Field label={t("Nom")}><input className="input" value={p.name} onChange={(e) => setP({ ...p, name: e.target.value })} /></Field>
        <Field label={t("Notes")}><input className="input" value={p.notes} onChange={(e) => setP({ ...p, notes: e.target.value })} /></Field>
        <Field label={t("Arguments (un par ligne)")}><textarea className="input" rows={2} value={args} onChange={(e) => setArgs(e.target.value)} /></Field>
        <Field label={t("Image")}><ImagePick value={p.image} onChange={(image) => setP({ ...p, image })} /></Field>
      </div>
      <div className="mt-3 grid grid-cols-2 gap-x-4">
        {mods.map((m) => <label key={m.id} className="flex items-center gap-2 py-1"><input type="checkbox" checked={!!p.mods[m.id]} onChange={(e) => setP({ ...p, mods: { ...p.mods, [m.id]: e.target.checked } })} />{m.name}</label>)}
      </div>
    </Modal>
  );
}
