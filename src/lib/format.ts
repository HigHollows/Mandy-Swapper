import { locale } from "./i18n";

export const duration = (s: number) => {
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60);
  return h ? `${h} h ${String(m).padStart(2, "0")}` : `${m} min`;
};
export const bytes = (n: number) => {
  const u = locale() === "fr" ? ["o", "Ko", "Mo", "Go", "To"] : ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (n >= 1024 && i < u.length - 1) { n /= 1024; i++; }
  return `${n.toLocaleString(locale(), { maximumFractionDigits: i ? 1 : 0 })} ${u[i]}`;
};
export const date = (ts: number | null | undefined) => (ts ? new Date(ts * 1000).toLocaleDateString(locale(), { day: "2-digit", month: "short", year: "numeric" }) : "—");
export const time = (ts: number | null | undefined) => (ts ? new Date(ts * 1000).toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit" }) : "—");
export const dateTime = (ts: number | null | undefined) => (ts ? `${date(ts)} · ${time(ts)}` : "—");
