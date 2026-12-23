import { createContext, useContext, useEffect, useState, type ButtonHTMLAttributes, type ReactNode } from "react";
import { ImagePlus, X } from "lucide-react";
import { call, IMAGES, pickFile } from "./api";
import { t } from "./i18n";
import type { AppState, Report } from "./types";

export type Ctx = {
  state: AppState;
  refresh: () => Promise<void>;
  /** Exécute une action, affiche l'erreur ou le succès, puis recharge l'état. */
  run: <T>(action: () => Promise<T>, success?: string) => Promise<T | undefined>;
  toast: (message: string, kind?: "ok" | "error") => void;
  confirm: (title: string, body: ReactNode, action?: string) => Promise<boolean>;
  /** Aperçu (simulation) puis application sur confirmation. */
  preview: (title: string, cmd: string, args: Record<string, unknown>, success: string) => Promise<boolean>;
  go: (page: string) => void;
  openBuild: (id: number | "new") => void;
  play: (buildId: number, profileId?: number) => Promise<void>;
};
export const AppCtx = createContext<Ctx>(null!);
export const useApp = () => useContext(AppCtx);

type BtnProps = ButtonHTMLAttributes<HTMLButtonElement> & { variant?: "primary" | "ghost" | "plain" | "danger"; icon?: ReactNode };
export function Btn({ variant = "ghost", icon, children, className = "", ...rest }: BtnProps) {
  const style = {
    primary: "bg-gradient-to-r from-accent to-accent2 text-[#120d1a] font-semibold hover:brightness-110",
    ghost: "bg-raised border border-line hover:border-accent/60",
    plain: "text-dim hover:text-ink hover:bg-raised",
    danger: "border border-red-400/40 text-red-300 hover:bg-red-500/10",
  }[variant];
  return (
    <button type="button" {...rest} className={`inline-flex items-center justify-center gap-2 rounded-lg px-3 py-1.5 transition disabled:opacity-40 disabled:pointer-events-none ${style} ${className}`}>
      {icon}{children}
    </button>
  );
}
export const IconBtn = ({ label, ...p }: BtnProps & { label: string }) => <Btn variant="plain" {...p} title={label} aria-label={label} className="!px-2" />;

export const Card = ({ children, className = "" }: { children: ReactNode; className?: string }) => (
  <section className={`rounded-2xl border border-line bg-panel p-4 ${className}`}>{children}</section>
);
export const Title = ({ children, actions }: { children: ReactNode; actions?: ReactNode }) => (
  <header className="mb-4 flex flex-wrap items-center justify-between gap-3">
    <h1 className="font-display text-2xl font-semibold tracking-wide">{children}</h1>
    <div className="flex flex-wrap items-center gap-2">{actions}</div>
  </header>
);
export const H2 = ({ children }: { children: ReactNode }) => <h2 className="mb-3 font-display text-base font-semibold">{children}</h2>;
export const Empty = ({ children }: { children: ReactNode }) => <div className="rounded-2xl border border-dashed border-line p-8 text-center text-dim">{children}</div>;
export const Badge = ({ children, tone = "dim" }: { children: ReactNode; tone?: "ok" | "warn" | "error" | "dim" | "accent" }) => (
  <span className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-xs ${{
    ok: "border-emerald-400/30 text-emerald-300", warn: "border-amber-400/30 text-amber-300", error: "border-red-400/40 text-red-300",
    dim: "border-line text-dim", accent: "border-accent/40 text-accent",
  }[tone]}`}>{children}</span>
);
export const Field = ({ label, children, hint }: { label: string; children: ReactNode; hint?: string }) => (
  <label className="block">
    <span className="mb-1 block text-xs text-dim">{label}</span>
    {children}
    {hint && <span className="mt-1 block text-xs text-dim">{hint}</span>}
  </label>
);
export const Select = <T extends string | number>({ value, onChange, options, className = "" }: { value: T; onChange: (v: T) => void; options: [T, string][]; className?: string }) => (
  <select className={`input !w-auto ${className}`} value={value} onChange={(e) => onChange((typeof value === "number" ? Number(e.target.value) : e.target.value) as T)}>
    {options.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
  </select>
);

export function Modal({ title, onClose, children, footer, wide }: { title: string; onClose: () => void; children: ReactNode; footer?: ReactNode; wide?: boolean }) {
  useEffect(() => {
    const k = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [onClose]);
  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-black/65 p-6" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div role="dialog" aria-label={title} className={`rise flex max-h-full w-full flex-col rounded-2xl border border-line bg-panel shadow-2xl ${wide ? "max-w-4xl" : "max-w-xl"}`}>
        <div className="flex items-center justify-between border-b border-line px-5 py-3">
          <h2 className="font-display text-lg font-semibold">{title}</h2>
          <IconBtn label={t("Fermer")} icon={<X size={18} />} onClick={onClose} />
        </div>
        <div className="overflow-auto p-5">{children}</div>
        {footer && <div className="flex justify-end gap-2 border-t border-line px-5 py-3">{footer}</div>}
      </div>
    </div>
  );
}

export function ReportView({ report }: { report: Report }) {
  return (
    <div className="space-y-3">
      {report.warnings.map((w) => <p key={w} className="rounded-lg border border-amber-400/30 bg-amber-400/5 p-2 text-amber-200">{w}</p>)}
      {report.changes.length === 0 && <p className="text-dim">{t("Aucun fichier à modifier.")}</p>}
      <ul className="selectable space-y-1 text-xs">
        {report.changes.slice(0, 500).map((c, i) => (
          <li key={i} className="flex gap-2 border-b border-line/50 py-1">
            <span className="w-24 shrink-0 font-semibold text-accent">{t(c.action)}</span>
            <span className="break-all">{c.path}{c.note && <span className="text-dim"> — {c.note}</span>}</span>
          </li>
        ))}
      </ul>
      {report.changes.length > 500 && <p className="text-dim">+ {report.changes.length - 500}</p>}
    </div>
  );
}

const cache = new Map<string, string>();
export function useImage(path: string) {
  const [src, setSrc] = useState(cache.get(path) ?? "");
  useEffect(() => {
    setSrc(cache.get(path) ?? "");
    if (path && !cache.has(path)) call<string>("read_image", { path }).then((d) => { cache.set(path, d); setSrc(d); }).catch(() => {});
  }, [path]);
  return src;
}

/** Image choisie par l'utilisateur ou icône du programme (.exe), sinon motif généré à partir du nom. */
export function Art({ path, seed, className = "" }: { path: string; seed: string; className?: string }) {
  const src = useImage(path);
  if (src) return <img src={src} alt="" className={`${/\.exe$/i.test(path) ? "bg-raised object-contain p-4" : "object-cover"} ${className}`} />;
  const h = [...seed].reduce((a, c) => (a * 31 + c.charCodeAt(0)) % 360, 17);
  return (
    <svg className={className} viewBox="0 0 400 200" preserveAspectRatio="xMidYMid slice" aria-hidden>
      <defs><linearGradient id={`g${h}`} x1="0" y1="0" x2="0" y2="1"><stop offset="0" stopColor={`hsl(${h} 45% 20%)`} /><stop offset="1" stopColor={`hsl(${(h + 60) % 360} 70% 48%)`} /></linearGradient></defs>
      <rect width="400" height="200" fill={`url(#g${h})`} />
      <circle cx="285" cy="118" r="54" fill={`hsl(${(h + 70) % 360} 90% 72%)`} opacity=".85" />
      {[0, 1, 2, 3].map((i) => <rect key={i} x="225" y={126 + i * 13} width="120" height={2 + i * 1.6} fill={`hsl(${(h + 20) % 360} 50% 30%)`} />)}
      <path d="M0 200V150h30v-24h22v36h26v-52h30v40h20v-20h34v46h28v-30h24v30h40v-14h30v20h52v-34h24v14h40v38z" fill="#0d0b14" opacity=".82" />
    </svg>
  );
}
export const ImagePick = ({ value, onChange }: { value: string; onChange: (v: string) => void }) => (
  <div className="flex gap-2">
    <Btn icon={<ImagePlus size={15} />} onClick={async () => { const p = await pickFile(IMAGES); if (p) onChange(p); }}>{t("Choisir une image")}</Btn>
    {value && <Btn variant="plain" onClick={() => onChange("")}>{t("Retirer")}</Btn>}
  </div>
);
