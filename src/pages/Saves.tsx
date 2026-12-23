import { Download, History, Pencil, Plus, Trash2, Upload } from "lucide-react";
import { useState } from "react";
import { call, pickFile, pickSave } from "../lib/api";
import { bytes, dateTime } from "../lib/format";
import { t } from "../lib/i18n";
import type { Snapshot } from "../lib/types";
import { Badge, Btn, Card, Empty, H2, IconBtn, Modal, Select, Title, useApp } from "../lib/ui";

export default function Saves() {
  const { state, run, preview, confirm } = useApp();
  const [buildId, setBuild] = useState(state.builds[0]?.id ?? 0);
  const [name, setName] = useState("");
  const [includeGame, setGame] = useState(false);
  const [busy, setBusy] = useState(false);
  const [rename, setRename] = useState<{ id: number; name: string } | null>(null);
  const [deltas, setDeltas] = useState<{ snap: Snapshot; list: { rel: string; kind: string; restorable: boolean }[] } | null>(null);
  if (!state.builds.length) return <Empty>{t("Ajoutez d'abord une installation.")}</Empty>;
  const saves = state.saves.filter((s) => s.build_id === buildId);
  const snaps = state.snapshots.filter((s) => s.build_id === buildId);
  const busyRun = async (f: () => Promise<unknown>, ok: string) => { setBusy(true); await run(f, ok); setBusy(false); setName(""); };

  const restoreSnapshot = async (id: number) => {
    const removeAdded = await confirm(t("Fichiers ajoutés depuis le snapshot"), t("Les retirer aussi (vers la corbeille de l'application) ? « Annuler » les laisse en place."), t("Les retirer"));
    await preview(t("Restaurer le snapshot"), "snapshot_restore", { id, removeAdded }, t("Snapshot restauré"));
  };

  return (
    <div className="space-y-4">
      <Title actions={<>
        <Select value={buildId} onChange={setBuild} options={state.builds.map((x) => [x.id, x.name])} />
        <input className="input !w-56" placeholder={t("Nom (facultatif)")} value={name} onChange={(e) => setName(e.target.value)} />
      </>}>{t("Sauvegardes")}</Title>
      <Card>
        <div className="mb-3 flex items-center justify-between"><H2>{t("Sauvegardes de jeu")}</H2><div className="flex gap-2">
          <Btn icon={<Upload size={14} />} onClick={async () => { const path = await pickFile(["zip"]); if (path) await run(() => call("save_import", { buildId, path }), t("Sauvegarde importée")); }}>{t("Importer")}</Btn>
          <Btn variant="primary" icon={<Plus size={15} />} disabled={busy} onClick={() => busyRun(() => call("save_create", { buildId, name }), t("Sauvegarde créée"))}>{t("Sauvegarder maintenant")}</Btn>
        </div></div>
        {saves.length === 0 && <p className="text-dim">{t("Aucune sauvegarde pour cette build.")}</p>}
        <ul>{saves.map((s) => (
          <li key={s.id} className="flex items-center gap-3 border-t border-line py-2">
            <div className="min-w-0 flex-1"><div className="truncate">{s.name} <Badge>{t(s.reason)}</Badge></div><div className="text-xs text-dim">{dateTime(s.created)} · {bytes(s.size)}</div></div>
            <Btn icon={<History size={14} />} onClick={() => preview(`${t("Restaurer")} « ${s.name} »`, "save_restore", { id: s.id }, t("Sauvegarde restaurée"))}>{t("Restaurer")}</Btn>
            <IconBtn label={t("Renommer")} icon={<Pencil size={14} />} onClick={() => setRename({ id: s.id, name: s.name })} />
            <IconBtn label={t("Exporter")} icon={<Download size={14} />} onClick={async () => { const path = await pickSave(`sauvegarde-${s.id}.zip`, "zip"); if (path) await run(() => call("save_export", { id: s.id, path }), t("Exportée")); }} />
            <IconBtn label={t("Supprimer")} icon={<Trash2 size={14} />} onClick={async () => { if (await confirm(t("Supprimer définitivement cette sauvegarde ?"), `${s.name} — ${s.file}`, t("Supprimer"))) await run(() => call("save_remove", { id: s.id })); }} />
          </li>
        ))}</ul>
      </Card>
      <Card>
        <div className="mb-2 flex items-center justify-between"><H2>{t("Snapshots (centre de restauration)")}</H2><div className="flex items-center gap-3">
          <label className="flex gap-2 text-xs"><input type="checkbox" checked={includeGame} onChange={(e) => setGame(e.target.checked)} />{t("Suivre aussi le dossier du jeu")}</label>
          <Btn variant="primary" disabled={busy} onClick={() => busyRun(() => call("snapshot_create", { buildId, name, includeGame }), t("Snapshot créé"))}>{busy ? t("Capture…") : t("Créer un snapshot")}</Btn>
        </div></div>
        <p className="mb-2 text-xs text-dim">{t("Contenu conservé et dédupliqué jusqu'à 64 Mo par fichier. Les archives volumineuses du jeu sont seulement surveillées (taille et date), jamais dupliquées.")}</p>
        {snaps.length === 0 && <p className="text-dim">{t("Aucun snapshot.")}</p>}
        <ul>{snaps.map((s) => (
          <li key={s.id} className="flex items-center gap-3 border-t border-line py-2">
            <div className="min-w-0 flex-1"><div className="truncate">{s.name} <Badge>{t(s.reason)}</Badge>{s.include_game && <Badge tone="accent">{t("jeu inclus")}</Badge>}</div>
              <div className="text-xs text-dim">{dateTime(s.created)} · {s.files} {t("fichiers")} · {s.stored} {t("restaurables")} · {bytes(s.size)} {t("décrits")}</div></div>
            <Btn onClick={async () => { const list = await run(() => call<{ rel: string; kind: string; restorable: boolean }[]>("snapshot_compare", { id: s.id })); if (list) setDeltas({ snap: s, list }); }}>{t("Comparer")}</Btn>
            <Btn icon={<History size={14} />} onClick={() => restoreSnapshot(s.id)}>{t("Restaurer")}</Btn>
            <IconBtn label={t("Supprimer")} icon={<Trash2 size={14} />} onClick={async () => { if (await confirm(t("Supprimer ce snapshot ?"), s.name, t("Supprimer"))) await run(() => call("snapshot_remove", { id: s.id })); }} />
          </li>
        ))}</ul>
      </Card>
      {rename && <Modal title={t("Renommer")} onClose={() => setRename(null)} footer={<Btn variant="primary" onClick={async () => { await run(() => call("save_rename", rename)); setRename(null); }}>{t("Enregistrer")}</Btn>}>
        <input autoFocus className="input" value={rename.name} onChange={(e) => setRename({ ...rename, name: e.target.value })} /></Modal>}
      {deltas && <Modal title={deltas.snap.name} onClose={() => setDeltas(null)} wide>
        {deltas.list.length === 0 ? <p>{t("Aucune différence.")}</p> : <ul className="selectable text-xs">{deltas.list.slice(0, 800).map((d) => <li key={d.kind + d.rel} className="flex gap-3 border-b border-line/50 py-1"><b className="w-20 text-accent">{t(d.kind)}</b><span className="break-all">{d.rel}{!d.restorable && <span className="text-amber-300"> — {t("non restaurable")}</span>}</span></li>)}</ul>}
      </Modal>}
    </div>
  );
}
