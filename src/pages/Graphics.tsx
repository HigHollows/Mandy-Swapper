import { useEffect, useState, type ReactNode } from "react";
import { call, on } from "../lib/api";
import { t } from "../lib/i18n";
import { Btn, Empty, H2, Modal, Note, Select, useApp } from "../lib/ui";

type Gfx = { settings_path: string | null; settings: { key: string; value: string }[]; config_path: string; launch: Record<string, string | boolean> };

const LABELS: Record<string, string> = {
  resolution: "Résolution", prepareMode: "Préparation au lancement", vsync: "Synchronisation verticale", allowTearing: "Autoriser le tearing",
  asyncCompute: "Calcul asynchrone", ultrawide: "Ultrawide", skipIntro: "Passer les vidéos d'intro", lazyPipelines: "Compilation différée des pipelines",
  frame_rate: "Limite d'images par seconde", upscaler: "Mise à l'échelle", upscaler_mode: "Mode de mise à l'échelle", frame_generation: "Génération d'images",
  frame_generator: "Type de génération d'images", motion_blur: "Flou de mouvement", depth_of_field: "Profondeur de champ", vignette: "Vignettage",
  aim_vignette: "Vignettage en visée", dark_edges: "Bords assombris", ray_reconstruction: "Reconstruction de rayons", reflex: "Reflex", hdr: "HDR",
  texture_quality: "Textures", lighting_quality: "Éclairage", reflection_quality: "Reflets", water_quality: "Eau", particle_quality: "Particules",
};
const CHOICES: Record<string, string[]> = {
  upscaler: ["dlss", "fsr", "xess", "off"], upscaler_mode: ["native", "ultra quality", "quality", "balanced", "performance", "ultra performance"],
  frame_generation: ["off", "2x", "3x", "4x"], frame_generator: ["dlss", "fsr", "xess"], prepareMode: ["full", "balanced", "fast"],
};
const LEVELS = ["low", "medium", "high", "ultra"];
const label = (k: string) => (LABELS[k] ? t(LABELS[k]) : k.replace(/_/g, " "));

function Control({ name, value, onChange }: { name: string; value: string | boolean; onChange: (v: string | boolean) => void }) {
  if (typeof value === "boolean") return <input type="checkbox" checked={value} aria-label={label(name)} onChange={(e) => onChange(e.target.checked)} />;
  if (value === "on" || value === "off") {
    if (!CHOICES[name]) return <input type="checkbox" checked={value === "on"} aria-label={label(name)} onChange={(e) => onChange(e.target.checked ? "on" : "off")} />;
  }
  const list = CHOICES[name] ?? (LEVELS.includes(value) ? LEVELS : null);
  if (list) return <Select value={value} onChange={onChange} options={[...new Set([...list, value])].map((v) => [v, v])} className="!h-8 w-40" />;
  return <input className="input !h-8 !w-40" value={value} aria-label={label(name)} onChange={(e) => onChange(e.target.value)} />;
}

const Row = ({ name, children }: { name: string; children: ReactNode }) => (
  <div className="flex min-h-11 items-center justify-between gap-3 border-t border-line text-[13px]"><span className="min-w-0 truncate" title={name}>{label(name)}</span>{children}</div>
);

export default function Graphics({ buildId, onClose }: { buildId: number; onClose: () => void }) {
  const { state, run, toast, confirm } = useApp();
  const build = state.builds.find((b) => b.id === buildId)!;
  const [gfx, setGfx] = useState<Gfx | null>(null);
  const [error, setError] = useState("");
  const [settings, setSettings] = useState<Record<string, string>>({});
  const [launch, setLaunch] = useState<Gfx["launch"]>({});
  const [mode, setMode] = useState("balanced");
  const [line, setLine] = useState("");
  const busy = state.preparing?.includes(buildId) ?? false;

  const load = () => call<Gfx>("gfx_get", { buildId }).then((g) => { setGfx(g); setSettings({}); setLaunch({}); }).catch((e) => setError(String(e)));
  useEffect(() => { void load(); }, [buildId]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    const stop = on<{ build_id: number; line: string }>("prepare", (p) => p.build_id === buildId && setLine(p.line));
    return () => { stop.then((f) => f()); };
  }, [buildId]);

  const changed = Object.keys(settings).length + Object.keys(launch).length;
  const save = async () => {
    if ((await run(async () => { await call("gfx_save", { buildId, settings, launch }); return true; }, t("Enregistré"))) !== undefined) await load();
  };
  const prepare = async () => {
    type L = { needs_confirm: boolean; exe: string; hash: string };
    setLine(t("Démarrage…"));
    let r = await run(() => call<L>("shaders_prepare", { buildId, mode, confirmHash: null }));
    if (r?.needs_confirm) {
      const ok = await confirm(t("Premier lancement de cet exécutable"), <div className="selectable space-y-2 break-all text-xs"><p>{r.exe}</p><p className="text-dim">SHA-256 : {r.hash}</p></div>, t("Lancer"));
      if (!ok) return setLine("");
      const confirmHash = r.hash;
      r = await run(() => call<L>("shaders_prepare", { buildId, mode, confirmHash }));
    }
    if (!r) setLine("");
    else toast(t("Préparation des shaders lancée."));
  };

  return (
    <Modal title={`${t("Graphismes")} — ${build.name}`} onClose={onClose} wide footer={<>
      <Btn onClick={onClose}>{t("Fermer")}</Btn>
      <Btn variant="primary" disabled={!changed || busy} onClick={save}>{t("Enregistrer")} {changed ? `(${changed})` : ""}</Btn>
    </>}>
      {error ? <Empty>{error}</Empty> : !gfx ? <p>{t("Analyse…")}</p> : (
        <div className="space-y-6">
          <section className="rounded-lg border border-line bg-bg p-4">
            <H2>{t("Précharger les shaders")}</H2>
            <p className="mb-3 text-xs text-dim">{t("Utilise la commande prepare-shaders du port, avant de jouer. Cela peut durer plusieurs minutes. Enregistrez d'abord vos réglages.")}</p>
            <div className="flex flex-wrap items-center gap-2">
              <Select value={mode} onChange={setMode} options={[["fast", t("Rapide")], ["balanced", t("Équilibré")], ["full", t("Complet")]]} />
              {busy ? <Btn variant="danger" onClick={() => run(() => call("shaders_cancel", { buildId }))}>{t("Arrêter")}</Btn>
                : <Btn disabled={!!changed} onClick={prepare}>{t("Précharger maintenant")}</Btn>}
              {busy && <span className="text-xs text-accent">{t("En cours…")}</span>}
            </div>
            {line && <p className="selectable mt-2 truncate font-mono text-[11px] text-dim" title={line}>{line}</p>}
          </section>
          <Note>{t("Fermez le jeu et son lanceur avant d'enregistrer : ils réécrivent ces fichiers. La version précédente est conservée.")}</Note>
          <section>
            <H2>{t("Options du lanceur")}</H2>
            <div className="grid grid-cols-2 gap-x-6">
              {Object.entries(gfx.launch).map(([k, v]) => <Row key={k} name={k}><Control name={k} value={launch[k] ?? v} onChange={(n) => setLaunch((c) => { const next = { ...c, [k]: n }; if (n === v) delete next[k]; return next; })} /></Row>)}
            </div>
          </section>
          <section>
            <H2>{t("Réglages graphiques")}</H2>
            {!gfx.settings_path && <p className="text-dim">{t("Aucun settings.ini : lancez le jeu une première fois.")}</p>}
            <div className="grid grid-cols-2 gap-x-6">
              {gfx.settings.map(({ key, value }) => <Row key={key} name={key}><Control name={key} value={settings[key] ?? value} onChange={(n) => setSettings((c) => { const next = { ...c, [key]: String(n) }; if (n === value) delete next[key]; return next; })} /></Row>)}
            </div>
            <p className="selectable mt-3 break-all text-[11px] text-dim">{gfx.settings_path}<br />{gfx.config_path}</p>
          </section>
        </div>
      )}
    </Modal>
  );
}
