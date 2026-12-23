import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { useEffect, useState, type ReactNode } from "react";
import { call, pickFile, pickFolder, pickSave } from "../lib/api";
import { t } from "../lib/i18n";
import Updates from "../lib/Updates";
import { Btn, Card, H2, ImagePick, Select, Title, useApp } from "../lib/ui";

const Row = ({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) => (
  <div className="flex items-center justify-between gap-4 border-t border-line py-2.5 first:border-0"><div><div>{label}</div>{hint && <div className="selectable break-all text-xs text-dim">{hint}</div>}</div><div className="flex shrink-0 items-center gap-2">{children}</div></div>
);

export default function Settings() {
  const { state, run, toast } = useApp();
  const s = state.settings;
  const [auto, setAuto] = useState(false);
  useEffect(() => { isEnabled().then(setAuto).catch(() => {}); }, []);
  const set = (key: string, value: string) => run(() => call("set_setting", { key, value }));
  const folder = (label: string, key: string, fallback: string) => (
    <Row label={t(label)} hint={s[key] || `${state.data_dir}\\${fallback}`}>
      <Btn onClick={async () => { const d = await pickFolder(); if (d) await set(key, d); }}>{t("Changer")}</Btn>
      {s[key] && <Btn variant="plain" onClick={() => set(key, "")}>{t("Par défaut")}</Btn>}
    </Row>
  );
  const toggle = (label: string, key: string, def: boolean, hint?: string) => {
    const on = s[key] === undefined ? def : s[key] === "1";
    return <Row label={t(label)} hint={hint && t(hint)}><input type="checkbox" className="h-4 w-4" checked={on} onChange={() => set(key, on ? "0" : "1")} aria-label={t(label)} /></Row>;
  };
  const roots: string[] = JSON.parse(s.scan_roots || "[]");
  return (
    <div className="space-y-4">
      <Title>{t("Paramètres")}</Title>
      <Card><H2>{t("Apparence et langue")}</H2>
        <Row label={t("Thème")}><Select value={s.theme || "mandy"} onChange={(v) => set("theme", v)} options={[["mandy", "Mandy"], ["lagune", "Lagune"], ["graphite", "Graphite"]]} /></Row>
        <Row label={t("Langue")}><Select value={s.language || "fr"} onChange={(v) => set("language", v)} options={[["fr", "Français"], ["en", "English"]]} /></Row>
        <Row label={t("Bannière GTA VI")} hint={s.banner_image}><ImagePick value={s.banner_image ?? ""} onChange={(v) => set("banner_image", v)} /></Row>
        {toggle("Notifications de réussite", "notifications", true)}
      </Card>
      <Card><H2>{t("Dossiers")}</H2>
        <Row label={t("Dossiers surveillés (scan)")} hint={roots.join(" · ") || "—"}><Btn onClick={async () => { const d = await pickFolder(); if (d && !roots.includes(d)) await set("scan_roots", JSON.stringify([...roots, d])); }}>{t("Ajouter")}</Btn><Btn variant="plain" onClick={() => set("scan_roots", "[]")}>{t("Vider")}</Btn></Row>
        {folder("Téléchargements", "downloads_dir", "downloads")}
        {folder("Sauvegardes", "saves_dir", "saves")}
        {folder("Snapshots", "snapshots_dir", "snapshots")}
      </Card>
      <Card><H2>{t("Sécurité et automatisation")}</H2>
        {toggle("Mode simulation (Dry Run)", "dry_run", false, "Les aperçus s'affichent mais rien n'est appliqué aux mods, profils, restaurations et clonages.")}
        {toggle("Sauvegarder avant mods et profils", "backup_before_mod", true)}
        <Row label={t("Sauvegarde automatique")}><Select value={s.auto_save_hours || "0"} onChange={(v) => set("auto_save_hours", v)} options={[["0", t("Désactivée")], ["6", t("Toutes les 6 h")], ["24", t("Chaque jour")], ["168", t("Chaque semaine")]]} /></Row>
        <Row label={t("Démarrer avec Windows")} hint={t("Nécessaire pour compter les parties lancées hors de l'application.")}>
          <input type="checkbox" className="h-4 w-4" checked={auto} onChange={async () => { try { await (auto ? disable() : enable()); setAuto(!auto); } catch (e) { toast(String(e), "error"); } }} aria-label={t("Démarrer avec Windows")} />
        </Row>
      </Card>
      <Card><H2>{t("Mises à jour")}</H2>
        <Updates />
        {toggle("Vérifier au démarrage", "update_check", true, "Interroge les releases GitHub de Mandy Swapper. Rien n'est installé sans votre accord.")}
      </Card>
      <Card><H2>{t("Données")}</H2>
        <Row label={t("Base de données")} hint={`${state.data_dir}\\mandy.db`}>
          <Btn onClick={async () => { const path = await pickSave("mandy-sauvegarde.db", "db"); if (path) await run(() => call("backup_database", { path }), t("Base sauvegardée")); }}>{t("Sauvegarder la base")}</Btn>
          <Btn onClick={() => run(() => call("open_folder", { path: state.data_dir }))}>{t("Ouvrir")}</Btn>
        </Row>
        <Row label={t("Configuration")}>
          <Btn onClick={async () => { const path = await pickSave("mandy-config.json", "json"); if (path) await run(() => call("export_config", { path }), t("Configuration exportée")); }}>{t("Exporter")}</Btn>
          <Btn onClick={async () => { const path = await pickFile(["json"]); if (!path) return; const notes = await run(() => call<string[]>("import_config", { path })); notes?.forEach((n) => toast(n)); }}>{t("Importer")}</Btn>
        </Row>
      </Card>
    </div>
  );
}
