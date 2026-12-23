import { Check, FolderPlus, X } from "lucide-react";
import { useEffect, useState } from "react";
import { call, on, pickFolder } from "../lib/api";
import { t } from "../lib/i18n";
import type { Runtime, ScanResult } from "../lib/types";
import { Badge, Btn, IconBtn, Modal, useApp } from "../lib/ui";

type Progress = { dirs: number; files: number; current: string; found: number };

export default function Onboarding({ onClose }: { onClose: () => void }) {
  const { state, run, toast, refresh } = useApp();
  const [step, setStep] = useState(0);
  const [roots, setRoots] = useState<string[]>(() => JSON.parse(state.settings.scan_roots || "[]"));
  const [progress, setProgress] = useState<Progress>({ dirs: 0, files: 0, current: "", found: 0 });
  const [elapsed, setElapsed] = useState(0);
  const [result, setResult] = useState<ScanResult | null>(null);
  const [keep, setKeep] = useState<(Runtime & { on: boolean })[]>([]);

  useEffect(() => {
    if (step !== 2) return;
    const start = Date.now();
    const timer = setInterval(() => setElapsed(Math.round((Date.now() - start) / 1000)), 500);
    return () => clearInterval(timer);
  }, [step]);

  const scan = async () => {
    setStep(2);
    const stop = await on<Progress>("scan-progress", setProgress);
    try {
      await call("set_setting", { key: "scan_roots", value: JSON.stringify(roots) });
      const r = await call<ScanResult>("scan", { roots });
      setResult(r);
      setKeep(r.runtimes.map((x) => ({ ...x, on: x.confidence >= 60 && !state.builds.some((b) => b.runtime_dir.toLowerCase() === x.path.toLowerCase()) })));
      setStep(3);
    } catch (e) { toast(String(e), "error"); setStep(1); }
    finally { stop(); }
  };

  const finish = async () => {
    const runtimes = keep.filter((k) => k.on).map(({ on: _, ...r }) => r);
    const messages = await run(() => call<string[]>("import_scan", { runtimes }));
    messages?.forEach((m) => toast(m));
    await done();
  };
  const done = async () => { await call("set_setting", { key: "onboarded", value: "1" }); await refresh(); onClose(); };
  const edit = (i: number, patch: Partial<Runtime & { on: boolean }>) => setKeep((v) => v.map((x, n) => (n === i ? { ...x, ...patch } : x)));

  const footer = [
    <><Btn onClick={done}>{t("Passer")}</Btn><Btn variant="primary" onClick={() => setStep(1)}>{t("Commencer")}</Btn></>,
    <><Btn onClick={() => setStep(0)}>{t("Retour")}</Btn><Btn variant="primary" disabled={!roots.length} onClick={scan}>{t("Lancer le scan en lecture seule")}</Btn></>,
    <Btn variant="danger" onClick={() => call("scan_cancel")}>{t("Annuler le scan")}</Btn>,
    <><Btn onClick={() => setStep(1)}>{t("Retour")}</Btn><Btn variant="primary" onClick={finish}>{t("Créer la bibliothèque")} ({keep.filter((k) => k.on).length})</Btn></>,
  ][step];

  return (
    <Modal title={[t("Bienvenue dans Mandy Swapper"), t("Dossiers à analyser"), t("Analyse en cours"), t("Résultats : validez les associations")][step]} onClose={onClose} footer={footer} wide>
      {step === 0 && (
        <div className="space-y-3 text-dim">
          <p className="text-ink">{t("Mandy Swapper part de vos installations existantes.")}</p>
          <p>{t("Le scan ne modifie, ne déplace et ne supprime aucun fichier. Vous validez ensuite ce qui entre dans la bibliothèque.")}</p>
        </div>
      )}
      {step === 1 && (
        <div className="space-y-2">
          {roots.map((r) => <div key={r} className="flex items-center justify-between rounded-lg border border-line px-3 py-2"><span className="selectable break-all">{r}</span><IconBtn label={t("Retirer")} icon={<X size={14} />} onClick={() => setRoots(roots.filter((x) => x !== r))} /></div>)}
          <Btn icon={<FolderPlus size={15} />} onClick={async () => { const d = await pickFolder(); if (d && !roots.includes(d)) setRoots([...roots, d]); }}>{t("Ajouter un dossier")}</Btn>
          <p className="text-xs text-dim">{t("Les dossiers déjà désignés par les lanceurs de vos ports sont examinés automatiquement.")}</p>
        </div>
      )}
      {step === 2 && (
        <div className="space-y-3">
          <div className="h-1.5 overflow-hidden rounded bg-raised"><div className="h-full w-1/3 animate-pulse rounded bg-accent2" /></div>
          <p>{progress.dirs} {t("dossiers")} · {progress.files} {t("fichiers")} · {elapsed} s · {progress.found} {t("trouvé(s)")}</p>
          <p className="truncate text-xs text-dim">{progress.current}</p>
        </div>
      )}
      {step === 3 && result && (
        <div className="space-y-4">
          <p className="text-dim">{result.dirs} {t("dossiers")} · {result.files} {t("fichiers")} {result.cancelled && `· ${t("scan annulé, résultats partiels")}`}</p>
          {result.games.map((g) => <div key={g.path} className="rounded-xl border border-line p-3"><div className="flex justify-between"><b>{g.name}</b><Badge tone="ok">{g.confidence} %</Badge></div><p className="selectable break-all text-xs text-dim">{g.path}</p><p className="text-xs text-dim">{g.evidence.join(" · ")}</p></div>)}
          {keep.length === 0 && <p>{t("Aucune build reconnue. Vous pourrez en ajouter une manuellement.")}</p>}
          {keep.map((r, i) => {
            const known = state.builds.some((b) => b.runtime_dir.toLowerCase() === r.path.toLowerCase());
            return (
              <div key={r.path} className={`space-y-2 rounded-lg border bg-bg p-4 ${r.on ? "border-accent/50" : "border-line"}`}>
                <div className="flex items-center gap-3">
                  <input type="checkbox" checked={r.on} disabled={known} onChange={(e) => edit(i, { on: e.target.checked })} aria-label={r.name} />
                  <input className="input !w-48" value={r.name} onChange={(e) => edit(i, { name: e.target.value })} />
                  <span className="text-dim">{r.version}</span>
                  <span className="ml-auto">{known ? <Badge><Check size={11} />{t("déjà ajoutée")}</Badge> : <Badge tone={r.confidence >= 80 ? "ok" : "warn"}>{t("confiance")} {r.confidence} %</Badge>}</span>
                </div>
                <p className="selectable break-all text-xs text-dim">{t("Moteur suivi")} : {r.engine_exe}<br />{t("Jeu")} : {r.game_dir || t("non associé")}<br />{t("Sauvegardes")} : {r.data_dir || t("à définir")}<br />{t("Indices")} : {r.evidence.join(" · ")}</p>
              </div>
            );
          })}
          {result.archives.length > 0 && <details><summary>{result.archives.length} {t("archive(s) liée(s) repérée(s)")}</summary><ul className="selectable text-xs text-dim">{result.archives.map((a) => <li key={a} className="break-all">{a}</li>)}</ul></details>}
          {result.errors.length > 0 && <details><summary className="text-warn">{result.errors.length} {t("dossier(s) inaccessible(s)")}</summary><ul className="text-xs text-dim">{result.errors.map((a) => <li key={a}>{a}</li>)}</ul></details>}
        </div>
      )}
    </Modal>
  );
}
