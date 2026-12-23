import { useState } from "react";
import { Bar, BarChart, CartesianGrid, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";
import { date, duration, time } from "../lib/format";
import { locale, t } from "../lib/i18n";
import type { Session } from "../lib/types";
import { Card, Empty, H2, Select, Title, useApp } from "../lib/ui";

type Grain = "day" | "week" | "month";

/** Début (heure locale) de la période contenant la date. */
function bucket(d: Date, grain: Grain) {
  const s = new Date(d.getFullYear(), d.getMonth(), d.getDate());
  if (grain === "week") s.setDate(s.getDate() - ((s.getDay() + 6) % 7));
  if (grain === "month") s.setDate(1);
  return s;
}

function series(sessions: Session[], grain: Grain, count: number) {
  const sum = new Map<number, number>();
  for (const s of sessions) { const k = bucket(new Date(s.start * 1000), grain).getTime(); sum.set(k, (sum.get(k) ?? 0) + s.duration); }
  const cursor = bucket(new Date(), grain);
  const out = [];
  for (let i = 0; i < count; i++) {
    out.unshift({
      label: cursor.toLocaleDateString(locale(), grain === "month" ? { month: "short", year: "2-digit" } : { day: "2-digit", month: "2-digit" }),
      hours: +((sum.get(cursor.getTime()) ?? 0) / 3600).toFixed(2), seconds: sum.get(cursor.getTime()) ?? 0,
    });
    if (grain === "month") cursor.setMonth(cursor.getMonth() - 1);
    else cursor.setDate(cursor.getDate() - (grain === "week" ? 7 : 1));
  }
  return out;
}

function group(sessions: Session[], key: (s: Session) => string) {
  const m = new Map<string, number>();
  sessions.forEach((s) => m.set(key(s), (m.get(key(s)) ?? 0) + s.duration));
  return [...m].sort((a, b) => b[1] - a[1]);
}

function Ranking({ title, rows }: { title: string; rows: [string, number][] }) {
  const max = rows[0]?.[1] || 1;
  return (
    <Card><H2>{title}</H2>
      {rows.map(([name, s]) => (
        <div key={name} className="mb-2" title={`${name} : ${duration(s)}`}>
          <div className="flex justify-between text-xs"><span>{name}</span><span className="text-dim">{duration(s)}</span></div>
          <div className="mt-1 h-2 rounded-r bg-raised"><div className="h-full rounded-r bg-accent" style={{ width: `${(s / max) * 100}%` }} /></div>
        </div>
      ))}
    </Card>
  );
}

export default function Stats() {
  const { state } = useApp();
  const [build, setBuild] = useState("");
  const [days, setDays] = useState(0);
  const [grain, setGrain] = useState<Grain>("day");
  const since = days ? Date.now() / 1000 - days * 86400 : 0;
  const list = state.sessions.filter((s) => (!build || s.build_name === build) && s.start >= since);
  const total = list.reduce((a, s) => a + s.duration, 0);
  const names = [...new Set(state.sessions.map((s) => s.build_name))];
  const today = series(list, "day", 1)[0].seconds, week = series(list, "week", 1)[0].seconds, month = series(list, "month", 1)[0].seconds;
  const data = series(list, grain, grain === "day" ? 30 : 12);
  const tiles: [string, string | number][] = [
    ["Temps total", duration(total)], ["Sessions", list.length], ["Moyenne", duration(list.length ? total / list.length : 0)],
    ["Record", duration(Math.max(0, ...list.map((s) => s.duration)))], ["Aujourd'hui", duration(today)], ["Cette semaine", duration(week)],
    ["Ce mois", duration(month)], ["Premier suivi", list.length ? date(list[list.length - 1].start) : "—"],
  ];

  return (
    <div className="space-y-4">
      <Title actions={<>
        <Select value={build} onChange={setBuild} options={[["", t("Toutes les builds")], ...names.map((n) => [n, n] as [string, string])]} />
        <Select value={days} onChange={setDays} options={[[0, t("Depuis toujours")], [7, t("7 jours")], [30, t("30 jours")], [365, t("1 an")]]} />
      </>}>{t("Statistiques")}</Title>
      {state.sessions.length === 0 && <Empty>{t("Aucune session enregistrée. Lancez le jeu : le temps est compté dès que le moteur tourne, même lancé hors de Mandy Swapper (application ouverte).")}</Empty>}
      <div className="grid grid-cols-4 gap-3">{tiles.map(([k, v]) => <div key={k} className="rounded-xl border border-line bg-panel p-3"><div className="font-display text-xl">{v}</div><div className="text-xs text-dim">{t(k)}</div></div>)}</div>
      <Card>
        <div className="flex justify-between"><H2>{t("Heures jouées")}</H2><Select value={grain} onChange={setGrain} options={[["day", t("Par jour")], ["week", t("Par semaine")], ["month", t("Par mois")]]} className="!py-1" /></div>
        <div className="h-60">
          <ResponsiveContainer width="100%" height="100%">
            <BarChart data={data} barCategoryGap={2}>
              <CartesianGrid vertical={false} stroke="var(--line)" />
              <XAxis dataKey="label" tick={{ fill: "var(--dim)", fontSize: 11 }} axisLine={{ stroke: "var(--line)" }} tickLine={false} minTickGap={12} />
              <YAxis tick={{ fill: "var(--dim)", fontSize: 11 }} axisLine={false} tickLine={false} width={34} unit=" h" />
              <Tooltip cursor={{ fill: "var(--raised)" }} contentStyle={{ background: "var(--raised)", border: "1px solid var(--line)", borderRadius: 8 }} labelStyle={{ color: "var(--dim)" }} itemStyle={{ color: "var(--ink)" }} formatter={(_, __, p) => [duration((p.payload as { seconds: number }).seconds), t("Temps")]} />
              <Bar dataKey="hours" fill="var(--accent)" radius={[4, 4, 0, 0]} isAnimationActive={false} />
            </BarChart>
          </ResponsiveContainer>
        </div>
      </Card>
      <div className="grid grid-cols-2 gap-4">
        <Ranking title={t("Temps par build")} rows={group(list, (s) => s.build_name)} />
        <Ranking title={t("Temps par profil")} rows={group(list, (s) => s.profile_name || t("Sans profil"))} />
      </div>
      <Card>
        <H2>{t("Historique des sessions")}</H2>
        <table className="w-full text-sm">
          <thead className="text-left text-xs text-dim"><tr>{["Date", "Début", "Fin", "Durée", "Build", "Profil", "Lancement"].map((h) => <th key={h} className="py-1">{t(h)}</th>)}</tr></thead>
          <tbody>{list.slice(0, 200).map((s) => (
            <tr key={s.id} className="border-t border-line/60"><td className="py-1.5">{date(s.start)}</td><td>{time(s.start)}</td><td>{s.end ? time(s.end) : t("en cours")}</td><td>{duration(s.duration)}</td><td>{s.build_name}</td><td>{s.profile_name || "—"}</td>
              <td>{s.mode === "launcher" ? "Mandy Swapper" : t("externe")}{s.status === "recovered" && <span className="text-amber-300"> · {t("récupérée")}</span>}</td></tr>
          ))}</tbody>
        </table>
      </Card>
    </div>
  );
}
