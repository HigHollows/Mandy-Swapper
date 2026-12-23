import { ExternalLink, Pause, Pencil, Play, Plus, Trash2, X } from "lucide-react";
import { useEffect, useState } from "react";
import { call, on } from "../lib/api";
import { bytes, dateTime, duration } from "../lib/format";
import { t } from "../lib/i18n";
import type { Source } from "../lib/types";
import { Badge, Btn, Card, Field, H2, IconBtn, Modal, Title, useApp } from "../lib/ui";

type Live = { id: number; received: number; total: number | null; speed: number };
const LABEL: Record<string, string> = { queued: "En attente", running: "En cours", paused: "En pause", scanning: "Analyse antivirus", done: "Terminé", error: "Erreur", cancelled: "Annulé" };

export default function Downloads() {
  const { state, run, confirm } = useApp();
  const [url, setUrl] = useState("");
  const [sha, setSha] = useState("");
  const [live, setLive] = useState<Record<number, Live>>({});
  const [source, setSource] = useState<Source | null>(null);
  useEffect(() => { const s = on<Live>("download-progress", (p) => setLive((v) => ({ ...v, [p.id]: p }))); return () => { s.then((f) => f()); }; }, []);
  const add = async () => { if ((await run(() => call<number>("download_add", { url, expected: sha }))) !== undefined) { setUrl(""); setSha(""); } };
  const open = (u: string) => run(() => call("open_url", { url: u }));

  return (
    <div className="space-y-4">
      <Title>{t("Téléchargements")}</Title>
      <Card>
        <div className="flex flex-wrap gap-2">
          <input className="input !w-auto flex-[3]" placeholder={t("Lien direct https:// vers un fichier de mod")} value={url} onChange={(e) => setUrl(e.target.value)} />
          <input className="input !w-auto flex-[2]" placeholder={t("SHA-256 attendu (facultatif)")} value={sha} onChange={(e) => setSha(e.target.value)} />
          <Btn variant="primary" disabled={!url.startsWith("https://")} onClick={add}>{t("Télécharger")}</Btn>
        </div>
        <p className="mt-2 text-xs text-dim">{t("Les fichiers arrivent dans un dossier isolé, sont analysés par Microsoft Defender et ne sont jamais exécutés. Installez-les ensuite depuis l'onglet Mods.")}</p>
        <ul className="mt-2">{state.downloads.map((d) => {
          const p = d.status === "running" ? live[d.id] : undefined;
          const received = p?.received ?? d.received, total = p?.total ?? d.total;
          return (
            <li key={d.id} className="border-t border-line py-2">
              <div className="flex items-center gap-2">
                <div className="min-w-0 flex-1"><div className="truncate">{d.file_name} <Badge tone={d.status === "done" ? "ok" : d.status === "error" ? "error" : "dim"}>{t(LABEL[d.status] ?? d.status)}</Badge>{d.scan && <Badge tone={d.scan.startsWith("aucune") ? "ok" : "warn"}>{d.scan}</Badge>}</div>
                  <div className="text-xs text-dim">{bytes(received)}{total ? ` / ${bytes(total)}` : ""}{p && ` · ${bytes(p.speed)}/s`}{p?.speed && total ? ` · ${duration(Math.ceil((total - received) / p.speed))}` : ""} · {dateTime(d.created)}</div>
                  {d.error && <div className="text-xs text-red-300">{d.error}</div>}
                  {d.sha256 && <div className="selectable truncate text-[11px] text-dim">SHA-256 {d.sha256}</div>}</div>
                {d.status === "running" && <IconBtn label={t("Pause")} icon={<Pause size={15} />} onClick={() => run(() => call("download_control", { id: d.id, cancel: false }))} />}
                {(d.status === "paused" || d.status === "error") && <IconBtn label={t("Reprendre")} icon={<Play size={15} />} onClick={() => run(() => call("download_resume", { id: d.id }))} />}
                {["running", "paused", "error"].includes(d.status) && <IconBtn label={t("Annuler")} icon={<X size={15} />} onClick={() => run(() => call("download_control", { id: d.id, cancel: true }))} />}
                {d.status === "done" && <Btn onClick={() => run(() => call("open_folder", { path: d.path }))}>{t("Ouvrir le dossier")}</Btn>}
                {["done", "cancelled", "error"].includes(d.status) && <IconBtn label={t("Retirer de l'historique")} icon={<Trash2 size={14} />} onClick={async () => {
                  const del = d.status === "done" && (await confirm(t("Supprimer aussi le fichier ?"), `${d.path} — ${t("« Annuler » conserve le fichier et retire seulement la ligne.")}`, t("Supprimer le fichier")));
                  await run(() => call("download_remove", { id: d.id, deleteFile: del }));
                }} />}
              </div>
              {total ? <div className="mt-1 h-1 rounded bg-raised"><div className="h-full rounded bg-accent" style={{ width: `${Math.min(100, (received / total) * 100)}%` }} /></div> : null}
            </li>
          );
        })}</ul>
      </Card>
      <Card>
        <div className="mb-2 flex justify-between"><H2>{t("Sources de mods")}</H2><Btn icon={<Plus size={14} />} onClick={() => setSource({ id: 0, name: "", url: "https://", logo: "", description: "", kind: "site", enabled: true, compat: "non vérifiée", access: "navigateur" })}>{t("Ajouter")}</Btn></div>
        <p className="mb-2 text-xs text-amber-200">{t("Aucune source ne garantit la compatibilité GTA VI. Un mod GTA V n'est pas un mod GTA VI.")}</p>
        <div className="grid grid-cols-1 gap-3 md:grid-cols-2">{state.sources.map((s) => (
          <div key={s.id} className={`rounded-xl border border-line p-3 ${s.enabled ? "" : "opacity-50"}`}>
            <div className="flex items-center gap-2"><span className="flex h-8 w-8 items-center justify-center rounded-lg bg-raised font-display text-accent">{s.logo || s.name[0]}</span><b className="flex-1">{s.name}</b><Badge tone="warn">{s.compat}</Badge></div>
            <p className="my-2 text-xs text-dim">{s.description}</p>
            <div className="flex gap-1"><Btn disabled={!s.enabled} icon={<ExternalLink size={13} />} onClick={() => open(s.url)}>{t("Ouvrir la page")}</Btn>
              <IconBtn label={t("Modifier")} icon={<Pencil size={14} />} onClick={() => setSource(s)} />
              <IconBtn label={t("Supprimer")} icon={<Trash2 size={14} />} onClick={async () => { if (await confirm(t("Supprimer cette source ?"), s.name)) await run(() => call("source_remove", { id: s.id })); }} /></div>
          </div>
        ))}</div>
      </Card>
      {source && (
        <Modal title={source.name || t("Nouvelle source")} onClose={() => setSource(null)} footer={<Btn variant="primary" onClick={async () => { await run(() => call("source_save", { s: source })); setSource(null); }}>{t("Enregistrer")}</Btn>}>
          <div className="space-y-2">
            {([["Nom", "name"], ["URL", "url"], ["Logo (1 ou 2 caractères)", "logo"], ["Description", "description"], ["Type", "kind"], ["Compatibilité connue", "compat"], ["Méthode d'accès", "access"]] as const).map(([l, k]) => (
              <Field key={k} label={t(l)}><input className="input" value={source[k]} onChange={(e) => setSource({ ...source, [k]: e.target.value })} /></Field>
            ))}
            <label className="flex gap-2"><input type="checkbox" checked={source.enabled} onChange={(e) => setSource({ ...source, enabled: e.target.checked })} />{t("Activée")}</label>
          </div>
        </Modal>
      )}
    </div>
  );
}
