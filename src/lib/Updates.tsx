import { useEffect, useState } from "react";
import { call, on } from "./api";
import { bytes } from "./format";
import { t } from "./i18n";
import { Btn, useApp } from "./ui";

type Info = { current: string; version: string | null; notes: string };

export default function Updates() {
  const { run, confirm } = useApp();
  const [info, setInfo] = useState<Info | null>(null);
  const [busy, setBusy] = useState(false);
  const [received, setReceived] = useState(0);
  useEffect(() => { const s = on<{ received: number }>("update-progress", (p) => setReceived(p.received)); return () => { s.then((f) => f()); }; }, []);

  const check = async () => { setBusy(true); setInfo((await run(() => call<Info>("check_update"))) ?? null); setBusy(false); };
  const install = async () => {
    if (!info?.version) return;
    const ok = await confirm(`${t("Installer la version")} ${info.version}`, <p className="selectable whitespace-pre-wrap">{info.notes || t("L'application va se fermer pendant l'installation.")}</p>, t("Installer et redémarrer"));
    if (!ok) return;
    setBusy(true);
    await run(() => call("install_update", { version: info.version }));
    setBusy(false);
  };

  return (
    <div className="flex items-center justify-between gap-4 pb-2">
      <div>
        {!info ? t("Vérifiez si une nouvelle version est publiée.") : info.version ? `${t("Version disponible")} : ${info.version} (${t("installée")} : ${info.current})` : `${t("Vous êtes à jour")} (${info.current}).`}
        {busy && received > 0 && <div className="text-xs text-dim">{bytes(received)}</div>}
      </div>
      <div className="flex gap-2">
        <Btn disabled={busy} onClick={check}>{t("Rechercher")}</Btn>
        {info?.version && <Btn variant="primary" disabled={busy} onClick={install}>{t("Installer")}</Btn>}
      </div>
    </div>
  );
}
