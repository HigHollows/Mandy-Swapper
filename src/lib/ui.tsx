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

type BtnProps = ButtonHTMLAttributes<HTMLButtonElement> & { variant?: "primary" | "ghost" | "plain" | "danger"; size?: "md" | "lg"; icon?: ReactNode };
export function Btn({ variant = "ghost", size = "md", icon, children, className = "", ...rest }: BtnProps) {
  const style = {
    primary: "bg-accent text-[#1c0f16] font-semibold hover:bg-[color-mix(in_srgb,var(--accent),white_12%)]",
    ghost: "bg-raised border border-line text-ink hover:border-dim/50 hover:bg-[color-mix(in_srgb,var(--raised),white_4%)]",
    plain: "text-dim hover:text-ink hover:bg-raised",
    danger: "bg-raised border border-danger/40 text-danger hover:border-danger/70",
  }[variant];
  return (
    <button type="button" {...rest} className={`inline-flex shrink-0 items-center justify-center gap-2 whitespace-nowrap rounded-lg transition-colors disabled:pointer-events-none disabled:opacity-40 ${size === "lg" ? "h-11 px-6 text-[15px]" : "h-9 px-3.5 text-[13px]"} ${style} ${className}`}>
      {icon}{children}
    </button>
  );
}
export const IconBtn = ({ label, ...p }: BtnProps & { label: string }) => <Btn variant="plain" {...p} title={label} aria-label={label} className="w-9 !px-0" />;

export const Card = ({ children, className = "" }: { children: ReactNode; className?: string }) => (
  <section className={`rounded-xl border border-line bg-panel p-5 ${className}`}>{children}</section>
);
export const Title = ({ children, actions }: { children: ReactNode; actions?: ReactNode }) => (
  <header className="mb-6 flex min-h-9 flex-wrap items-center justify-between gap-3">
    <h1 className="font-display text-[22px] font-semibold tracking-tight">{children}</h1>
    <div className="flex flex-wrap items-center gap-2">{actions}</div>
  </header>
);
export const H2 = ({ children }: { children: ReactNode }) => <h2 className="mb-3 font-display text-[15px] font-semibold">{children}</h2>;
export const Empty = ({ children }: { children: ReactNode }) => <div className="rounded-xl border border-dashed border-line px-8 py-12 text-center text-dim">{children}</div>;
export const Note = ({ children, className = "" }: { children: ReactNode; className?: string }) => (
  <p className={`rounded-lg border border-line border-l-2 border-l-warn bg-panel px-3 py-2 text-[13px] ${className}`}>{children}</p>
);
export const Badge = ({ children, tone = "dim" }: { children: ReactNode; tone?: "ok" | "warn" | "error" | "dim" | "accent" }) => (
  <span className="inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap rounded-md border border-line bg-raised px-2 py-0.5 align-middle text-[11px] font-normal text-dim">
    <span className={`h-1.5 w-1.5 rounded-full ${{ ok: "bg-ok", warn: "bg-warn", error: "bg-danger", dim: "bg-dim/60", accent: "bg-accent" }[tone]}`} />{children}
  </span>
);
export const Meter = ({ value, className = "" }: { value: number; className?: string }) => (
  <div className={`h-1 overflow-hidden rounded-full bg-raised ${className}`}><div className="h-full rounded-full bg-accent2" style={{ width: `${Math.max(0, Math.min(100, value))}%` }} /></div>
);
export const Stat = ({ label, value, onClick }: { label: string; value: ReactNode; onClick?: () => void }) => (
  <button type="button" disabled={!onClick} onClick={onClick} className="min-w-0 bg-panel px-4 py-3 text-left transition-colors enabled:hover:bg-raised">
    <div className="truncate font-display text-lg font-semibold tabular-nums">{value}</div>
    <div className="truncate text-xs text-dim">{label}</div>
  </button>
);
export const Field = ({ label, children, hint }: { label: string; children: ReactNode; hint?: string }) => (
  <label className="block">
    <span className="mb-1.5 block text-xs text-dim">{label}</span>
    {children}
    {hint && <span className="mt-1 block text-xs text-dim">{hint}</span>}
  </label>
);
export const Select = <T extends string | number>({ value, onChange, options, className = "" }: { value: T; onChange: (v: T) => void; options: [T, string][]; className?: string }) => (
  <select className={`input !w-auto text-[13px] ${className}`} value={value} onChange={(e) => onChange((typeof value === "number" ? Number(e.target.value) : e.target.value) as T)}>
    {options.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
  </select>
);

export function Modal({ title, onClose, children, footer, wide, xl }: { title: string; onClose: () => void; children: ReactNode; footer?: ReactNode; wide?: boolean; xl?: boolean }) {
  useEffect(() => {
    const k = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [onClose]);
  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-[#08080b]/75 p-6" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div role="dialog" aria-label={title} className={`rise flex max-h-full w-full flex-col rounded-xl border border-line bg-panel shadow-2xl ${xl ? "h-full max-w-7xl" : wide ? "max-w-4xl" : "max-w-xl"}`}>
        <div className="flex items-center justify-between border-b border-line px-5 py-3">
          <h2 className="truncate font-display text-base font-semibold">{title}</h2>
          <IconBtn label={t("Fermer")} icon={<X size={18} />} onClick={onClose} />
        </div>
        <div className="min-h-0 flex-1 overflow-auto p-5">{children}</div>
        {footer && <div className="flex justify-end gap-2 border-t border-line px-5 py-3">{footer}</div>}
      </div>
    </div>
  );
}

export function ReportView({ report }: { report: Report }) {
  return (
    <div className="space-y-3">
      {report.warnings.map((w) => <p key={w} className="rounded-lg border border-line border-l-2 border-l-warn bg-raised px-3 py-2">{w}</p>)}
      {report.changes.length === 0 && <p className="text-dim">{t("Aucun fichier à modifier.")}</p>}
      <ul className="selectable space-y-1 text-xs">
        {report.changes.slice(0, 500).map((c, i) => (
          <li key={i} className="flex gap-2 border-b border-line/50 py-1">
            <span className="w-24 shrink-0 text-accent">{t(c.action)}</span>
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

/** Image choisie par l'utilisateur, icône du programme (.exe) à taille fixe, ou monogramme discret. */
export function Art({ path, seed, className = "" }: { path: string; seed: string; className?: string }) {
  const src = useImage(path);
  const icon = /\.exe$/i.test(path);
  if (src && !icon) return <img src={src} alt="" className={`object-cover ${className}`} />;
  return (
    <span className={`flex items-center justify-center overflow-hidden bg-raised ${className}`} aria-hidden>
      {src ? <img src={src} alt="" className="h-1/2 max-h-16 w-auto" /> : <span className="font-display text-2xl font-semibold text-dim/70">{seed.trim().charAt(0).toUpperCase()}</span>}
    </span>
  );
}
export const ImagePick = ({ value, onChange }: { value: string; onChange: (v: string) => void }) => (
  <div className="flex gap-2">
    <Btn icon={<ImagePlus size={15} />} onClick={async () => { const p = await pickFile(IMAGES); if (p) onChange(p); }}>{t("Choisir une image")}</Btn>
    {value && <Btn variant="plain" onClick={() => onChange("")}>{t("Retirer")}</Btn>}
  </div>
);
