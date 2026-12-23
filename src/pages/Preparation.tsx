import { CheckCircle2, CircleHelp, Play, ShieldCheck, TriangleAlert, XCircle } from "lucide-react";
import { useState } from "react";
import { call } from "../lib/api";
import { t } from "../lib/i18n";
import type { Check } from "../lib/types";
import { Btn, Card, Empty, Select, Title, useApp } from "../lib/ui";

const ICON = { ok: [CheckCircle2, "text-emerald-400", "OK"], warn: [TriangleAlert, "text-amber-300", "Avertissement"], error: [XCircle, "text-red-400", "Erreur"], unknown: [CircleHelp, "text-dim", "Non vérifié"] } as const;

export default function Preparation() {
  const { state, run, play } = useApp();
  const [id, setId] = useState(state.builds[0]?.id ?? 0);
  const [checks, setChecks] = useState<Check[] | null>(null);
  const [busy, setBusy] = useState(false);
  if (!state.builds.length) return <Empty>{t("Ajoutez d'abord une installation.")}</Empty>;
  const analyse = async () => { setBusy(true); setChecks((await run(() => call<Check[]>("diagnose", { buildId: id }))) ?? null); setBusy(false); };
  const count = (s: string) => checks?.filter((c) => c.status === s).length ?? 0;
  return (
    <div>
      <Title actions={<>
        <Select value={id} onChange={(v) => { setId(v); setChecks(null); }} options={state.builds.map((b) => [b.id, b.name])} />
        <Btn variant="primary" icon={<ShieldCheck size={15} />} disabled={busy} onClick={analyse}>{busy ? t("Analyse…") : t("Analyser mon installation")}</Btn>
      </>}>{t("Préparation")}</Title>
      {!checks ? <Empty>{t("Lancez l'analyse avant de jouer : exécutables, données du jeu, version, mods, sauvegardes, espace disque.")}</Empty> : (
        <Card>
          <div className="mb-3 flex items-center justify-between">
            <p>{count("ok")} OK · {count("warn")} {t("avertissement(s)")} · {count("error")} {t("erreur(s)")} · {count("unknown")} {t("non vérifié(s)")}</p>
            <Btn icon={<Play size={14} />} disabled={count("error") > 0} onClick={() => play(id)}>{t("Lancer")}</Btn>
          </div>
          <ul>{checks.map((c, i) => { const [Icon, color, label] = ICON[c.status]; return (
            <li key={i} className="flex gap-3 border-t border-line py-2.5"><Icon size={18} className={`mt-0.5 shrink-0 ${color}`} aria-label={t(label)} />
              <div className="min-w-0"><div>{c.label} <span className={`text-xs ${color}`}>{t(label)}</span></div><div className="selectable break-all text-xs text-dim">{c.detail}</div></div></li>
          ); })}</ul>
        </Card>
      )}
    </div>
  );
}
