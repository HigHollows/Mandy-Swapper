import { Info, Play, Plus, Radar, Square } from "lucide-react";
import { useState } from "react";
import { call } from "../lib/api";
import { bytes, date, duration, dateTime } from "../lib/format";
import { t } from "../lib/i18n";
import { Art, Badge, Btn, Card, Empty, H2, Select, useApp } from "../lib/ui";
import Onboarding from "./Onboarding";

export const STATUS = { ready: ["ok", "Prête"], missing: ["error", "Exécutable manquant"], no_game: ["warn", "Données du jeu absentes"] } as const;

export default function Library() {
  const { state, openBuild, play, run, confirm, go } = useApp();
  const [picked, setPicked] = useState<number>(Number(localStorage.getItem("build")) || 0);
  const [scan, setScan] = useState(false);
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

  return (
    <div className="space-y-5">
      <div className="relative h-72 overflow-hidden rounded-3xl border border-line">
        <Art path={state.settings.banner_image ?? ""} seed="Leonida" className="absolute inset-0 h-full w-full" />
        <div className="absolute inset-0 bg-gradient-to-r from-[#0b0911]/95 via-[#0b0911]/60 to-transparent" />
        <div className="relative flex h-full flex-col justify-end p-7 text-white">
          <div className="mb-1 flex gap-2">{build ? <Badge tone={STATUS[build.status][0]}>{t(STATUS[build.status][1])}</Badge> : null}{running && <Badge tone="accent">{t("En jeu")}</Badge>}</div>
          <h1 className="font-display text-4xl font-bold tracking-wide">Grand Theft Auto VI</h1>
          {build ? (
            <>
              <div className="mt-2 flex flex-wrap gap-x-6 gap-y-1 text-sm text-white/75">
                <span>{t("Profil")} : <b className="text-white">{build.profile_name || t("aucun")}</b></span>
                <span>{t("Temps total")} : <b className="text-white">{duration(total)}</b></span>
                <span>{t("Dernière session")} : <b className="text-white">{dateTime(sessions[0]?.start)}</b></span>
              </div>
              <div className="mt-4 flex flex-wrap items-center gap-2">
                {running
                  ? <Btn variant="danger" className="!px-8 !py-3 text-base" icon={<Square size={16} />} onClick={stop}>{t("Fermer le jeu")}</Btn>
                  : <Btn variant="primary" className="!px-10 !py-3 text-base" icon={<Play size={18} fill="currentColor" />} disabled={build.status !== "ready"} onClick={() => play(build.id)}>{t("JOUER")}</Btn>}
                <Btn className="!py-3" icon={<Info size={16} />} onClick={() => openBuild(build.id)}>{t("DÉTAILS")}</Btn>
                <Select value={build.id} onChange={select} options={builds.map((b) => [b.id, `${b.name} ${b.version}`])} className="!py-3" />
                {profiles.length > 0 && <Select value={build.active_profile_id ?? 0} onChange={(id) => id && play(build.id, id)} options={[[0, t("Jouer avec un profil…")], ...profiles.map((p) => [p.id, p.name] as [number, string])]} className="!py-3" />}
              </div>
            </>
          ) : (
            <div className="mt-4"><Btn variant="primary" className="!px-6 !py-3" icon={<Radar size={18} />} onClick={() => setScan(true)}>{t("Analyser mon installation")}</Btn></div>
          )}
        </div>
      </div>

      <div className="grid grid-cols-3 gap-3 lg:grid-cols-6">
        {info.map(([label, value, to]) => (
          <button key={label} onClick={() => to && go(to)} className="rounded-xl border border-line bg-panel p-3 text-left hover:border-accent/50">
            <div className="font-display text-2xl">{value}</div><div className="text-xs text-dim">{label}</div>
          </button>
        ))}
      </div>

      <div>
        <div className="mb-3 flex items-center justify-between">
          <H2>{t("Mes installations")}</H2>
          <div className="flex gap-2">
            <Btn icon={<Radar size={15} />} onClick={() => setScan(true)}>{t("Scanner")}</Btn>
            <Btn icon={<Plus size={15} />} onClick={() => openBuild("new")}>{t("Ajouter")}</Btn>
          </div>
        </div>
        {builds.length === 0 && <Empty>{t("Aucune installation. Lancez un scan ou ajoutez-en une manuellement.")}</Empty>}
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-3">
          {builds.map((b) => (
            <article key={b.id} className={`group overflow-hidden rounded-2xl border bg-panel transition hover:-translate-y-0.5 ${b.id === build?.id ? "border-accent/70" : "border-line"}`}>
              <button className="block w-full" onClick={() => select(b.id)} aria-label={`${t("Sélectionner")} ${b.name}`}><Art path={b.image || b.launch_exe} seed={b.name} className="h-32 w-full" /></button>
              <div className="space-y-2 p-4">
                <div className="flex items-center justify-between gap-2"><h3 className="truncate font-display text-lg">{b.name} <span className="text-sm text-dim">{b.version}</span></h3><Badge tone={STATUS[b.status][0]}>{t(STATUS[b.status][1])}</Badge></div>
                <dl className="grid grid-cols-3 text-xs"><div><dt className="text-dim">{t("Temps de jeu")}</dt><dd>{duration(b.playtime)}</dd></div><div><dt className="text-dim">{t("Dernière fois")}</dt><dd>{date(b.last_played)}</dd></div><div><dt className="text-dim">{t("Profil")}</dt><dd className="truncate">{b.profile_name || "—"}</dd></div></dl>
                <div className="flex gap-2">
                  <Btn variant="primary" className="flex-1" icon={<Play size={14} fill="currentColor" />} disabled={b.status !== "ready" || state.running.includes(b.id)} onClick={() => play(b.id)}>{state.running.includes(b.id) ? t("En jeu") : t("Jouer")}</Btn>
                  <Btn onClick={() => openBuild(b.id)}>{t("Fiche")}</Btn>
                </div>
              </div>
            </article>
          ))}
        </div>
      </div>

      <Card>
        <H2>{t("Activité récente")}</H2>
        {state.history.length === 0 && <p className="text-dim">{t("Rien pour l'instant.")}</p>}
        <ul>{state.history.slice(0, 8).map((h, i) => <li key={i} className="flex justify-between gap-3 border-b border-line/50 py-1.5 last:border-0"><span className="truncate">{h.message}</span><span className="shrink-0 text-xs text-dim">{dateTime(h.ts)}</span></li>)}</ul>
      </Card>
      {scan && <Onboarding onClose={() => setScan(false)} />}
    </div>
  );
}
