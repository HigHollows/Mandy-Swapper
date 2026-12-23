import { ImagePlus, Info, Play, Plus, Radar, SlidersHorizontal, Square } from "lucide-react";
import { useState } from "react";
import { call, IMAGES, pickFile } from "../lib/api";
import { bytes, date, duration, dateTime } from "../lib/format";
import { t } from "../lib/i18n";
import { Art, Badge, Btn, Card, Empty, H2, IconBtn, Select, Stat, useApp } from "../lib/ui";
import Onboarding from "./Onboarding";
import Graphics from "./Graphics";

export const STATUS = { ready: ["ok", "Prête"], missing: ["error", "Exécutable manquant"], no_game: ["warn", "Données du jeu absentes"] } as const;

export default function Library() {
  const { state, openBuild, play, run, confirm, go } = useApp();
  const [picked, setPicked] = useState<number>(Number(localStorage.getItem("build")) || 0);
  const [scan, setScan] = useState(false);
  const [gfx, setGfx] = useState<number | null>(null);
  const { builds, sessions } = state;
  const build = builds.find((b) => b.id === picked) ?? builds.find((b) => b.id === sessions[0]?.build_id) ?? builds[0];
  const select = (id: number) => { setPicked(id); localStorage.setItem("build", String(id)); };
  const total = sessions.reduce((a, s) => a + s.duration, 0);
  const running = build && state.running.includes(build.id);
  const profiles = state.profiles.filter((p) => p.build_id === build?.id);
  const occupied = state.saves.reduce((a, s) => a + s.size, 0) + state.mods.reduce((a, m) => a + m.size, 0);

  const stop = async () => {
    if (await confirm(t("Fermer le jeu ?"), t("La progression non sauvegardée sera perdue."), t("Fermer le jeu"))) await run(() => call("close_game", { buildId: build.id }));
  };
  const info: [string, string | number, string?][] = [
    [t("Builds"), builds.length], [t("Mods actifs"), state.mods.filter((m) => m.enabled && !m.core).length, "mods"],
    [t("Profils"), state.profiles.length, "profiles"], [t("Sauvegardes"), state.saves.length, "saves"],
    [t("Mods + sauvegardes"), bytes(occupied), "tools"], [t("Téléchargements"), state.downloads.filter((d) => d.status === "running").length, "downloads"],
  ];

  const banner = state.settings.banner_image ?? "";
  const facts: [string, string][] = build ? [
    [t("Temps total"), duration(total)], [t("Dernière session"), dateTime(sessions[0]?.start)], [t("Profil actif"), build.profile_name || t("aucun")],
  ] : [];
  const chooseBanner = async () => { const path = await pickFile(IMAGES); if (path) await run(() => call("set_setting", { key: "banner_image", value: path })); };

  return (
    <div className="space-y-7">
      <section className="relative aspect-[2/1] max-h-[36rem] min-h-[22rem] w-full overflow-hidden rounded-2xl border border-line bg-panel">
        {banner ? <Art path={banner} seed="VI" className="absolute inset-0 h-full w-full object-[center_12%]" /> : (
          <div className="absolute inset-x-0 top-0 flex h-1/2 flex-col items-center justify-center gap-3 text-dim">
            <p>{t("Choisissez l'image de GTA VI à afficher ici.")}</p>
            <Btn icon={<ImagePlus size={15} />} onClick={chooseBanner}>{t("Choisir une image")}</Btn>
          </div>
        )}
        <div className="absolute inset-0 bg-gradient-to-t from-[#101015] via-[#101015]/55 via-30% to-transparent to-65%" />
        <div className="relative flex h-full flex-col justify-end gap-4 p-7 text-white">
          <div>
            <div className="mb-1.5 flex gap-2">{build ? <Badge tone={STATUS[build.status][0]}>{t(STATUS[build.status][1])}</Badge> : null}{running && <Badge tone="accent">{t("En jeu")}</Badge>}</div>
            <h1 className="font-display text-3xl font-semibold tracking-tight [text-shadow:0_2px_16px_rgb(0_0_0/60%)]">Grand Theft Auto VI</h1>
          </div>
          {build ? (
            <div className="flex flex-wrap items-end justify-between gap-4">
              <dl className="flex gap-8">{facts.map(([k, v]) => <div key={k}><dt className="text-[11px] uppercase tracking-wider text-white/55">{k}</dt><dd className="text-[15px]">{v}</dd></div>)}</dl>
              <div className="flex flex-wrap items-center gap-2">
                <Select value={build.id} onChange={select} options={builds.map((b) => [b.id, `${b.name} ${b.version}`])} className="!h-11" />
                {profiles.length > 0 && <Select value={build.active_profile_id ?? 0} onChange={(id) => id && play(build.id, id)} options={[[0, t("Jouer avec un profil…")], ...profiles.map((p) => [p.id, p.name] as [number, string])]} className="!h-11" />}
                <Btn size="lg" icon={<SlidersHorizontal size={16} />} onClick={() => setGfx(build.id)}>{t("Graphismes")}</Btn>
                <Btn size="lg" icon={<Info size={16} />} onClick={() => openBuild(build.id)}>{t("Détails")}</Btn>
                {running
                  ? <Btn variant="danger" size="lg" className="min-w-40" icon={<Square size={15} />} onClick={stop}>{t("Fermer le jeu")}</Btn>
                  : <Btn variant="primary" size="lg" className="min-w-40" icon={<Play size={16} fill="currentColor" />} disabled={build.status !== "ready"} onClick={() => play(build.id)}>{t("Jouer")}</Btn>}
              </div>
            </div>
          ) : (
            <div><Btn variant="primary" size="lg" icon={<Radar size={17} />} onClick={() => setScan(true)}>{t("Analyser mon installation")}</Btn></div>
          )}
        </div>
      </section>

      <div className="grid grid-cols-3 gap-px overflow-hidden rounded-xl border border-line bg-line lg:grid-cols-6">
        {info.map(([label, value, to]) => <Stat key={label} label={label} value={value} onClick={to ? () => go(to) : undefined} />)}
      </div>

      <div>
        <div className="mb-3 flex items-center justify-between">
          <h2 className="font-display text-[15px] font-semibold">{t("Mes installations")}</h2>
          <div className="flex gap-2">
            <Btn icon={<Radar size={15} />} onClick={() => setScan(true)}>{t("Scanner")}</Btn>
            <Btn icon={<Plus size={15} />} onClick={() => openBuild("new")}>{t("Ajouter")}</Btn>
          </div>
        </div>
        {builds.length === 0 && <Empty>{t("Aucune installation. Lancez un scan ou ajoutez-en une manuellement.")}</Empty>}
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-3">
          {builds.map((b) => (
            <article key={b.id} className={`overflow-hidden rounded-xl border bg-panel transition-colors ${b.id === build?.id ? "border-accent/50" : "border-line hover:border-dim/40"}`}>
              <button className="block w-full border-b border-line" onClick={() => select(b.id)} aria-label={`${t("Sélectionner")} ${b.name}`}><Art path={b.image || b.launch_exe} seed={b.name} className="h-32 w-full" /></button>
              <div className="space-y-3 p-4">
                <div className="flex items-center justify-between gap-2"><h3 className="truncate font-display text-base font-semibold">{b.name} <span className="text-[13px] font-normal text-dim">{b.version}</span></h3><Badge tone={STATUS[b.status][0]}>{t(STATUS[b.status][1])}</Badge></div>
                <dl className="grid grid-cols-2 gap-2 text-[13px]"><div><dt className="text-xs text-dim">{t("Temps de jeu")}</dt><dd>{duration(b.playtime)}</dd></div><div><dt className="text-xs text-dim">{t("Dernière fois")}</dt><dd>{date(b.last_played)}</dd></div></dl>
                <div className="flex gap-2">
                  <Btn variant={b.id === build?.id ? "primary" : "ghost"} className="flex-1" icon={<Play size={13} fill="currentColor" />} disabled={b.status !== "ready" || state.running.includes(b.id)} onClick={() => play(b.id)}>{state.running.includes(b.id) ? t("En jeu") : t("Jouer")}</Btn>
                  <IconBtn label={t("Graphismes et shaders")} icon={<SlidersHorizontal size={15} />} onClick={() => setGfx(b.id)} />
                  <Btn className="flex-1" onClick={() => openBuild(b.id)}>{t("Détails")}</Btn>
                </div>
              </div>
            </article>
          ))}
        </div>
      </div>

      <Card>
        <H2>{t("Activité récente")}</H2>
        {state.history.length === 0 && <p className="text-dim">{t("Rien pour l'instant.")}</p>}
        <ul>{state.history.slice(0, 8).map((h, i) => <li key={i} className="flex justify-between gap-3 border-t border-line py-2 text-[13px] first:border-0"><span className="truncate">{h.message}</span><span className="shrink-0 text-xs text-dim">{dateTime(h.ts)}</span></li>)}</ul>
      </Card>
      {gfx !== null && <Graphics buildId={gfx} onClose={() => setGfx(null)} />}
      {scan && <Onboarding onClose={() => setScan(false)} />}
    </div>
  );
}
