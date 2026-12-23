import { useEffect, useState } from "react";
import { backend, call } from "../lib/api";
import { DEFAULT_OVERLAY, METRICS, type Live, type Overlay as Config } from "../lib/perf";

export function FrameGraph({ times, style, color, height }: { times: number[]; style: Config["graph"]; color: string; height: number }) {
  if (style === "none" || times.length < 2) return null;
  const top = Math.max(33.4, ...times);
  return (
    <svg viewBox={`0 0 ${times.length} ${height}`} preserveAspectRatio="none" width="100%" height={height} aria-label="Graphique des temps d'image">
      {style === "bars"
        ? times.map((ms, i) => <rect key={i} x={i} y={height - (ms / top) * height} width={0.8} height={(ms / top) * height} fill={color} />)
        : <polyline fill="none" stroke={color} strokeWidth={1.5} vectorEffect="non-scaling-stroke" points={times.map((ms, i) => `${i},${height - (ms / top) * height}`).join(" ")} />}
    </svg>
  );
}

/** Fenêtre transparente affichée par-dessus le jeu. */
export default function Overlay() {
  const [cfg, setCfg] = useState<Config>(DEFAULT_OVERLAY);
  const [live, setLive] = useState<Live | null>(null);
  useEffect(() => {
    document.documentElement.style.background = document.body.style.background = "transparent";
    const load = () => call<Partial<Config>>("overlay_config").then((c) => setCfg({ ...DEFAULT_OVERLAY, ...c })).catch(() => {});
    load();
    const stops = [backend.listen("perf", (p) => setLive(p as Live)), backend.listen("overlay-config", load)];
    return () => { stops.forEach((s) => s.then((f) => f())); };
  }, []);

  const s = live?.sample;
  // Seules les mesures disponibles sont affichées : pas de ligne vide ni de valeur inventée.
  const rows = s ? METRICS.filter((m) => cfg.metrics.includes(m.id)).map((m) => [m, m.value(s)] as const).filter(([, v]) => v !== null) : [];
  return (
    <div data-tauri-drag-region className="h-screen w-screen select-none overflow-hidden rounded-lg p-2.5 text-white"
      style={{ background: `rgba(14,14,19,${cfg.opacity / 100})`, fontFamily: `${cfg.font}, Consolas, monospace`, fontSize: cfg.size, border: live?.edit ? `2px dashed ${cfg.color}` : "1px solid rgba(255,255,255,.08)" }}>
      <div className="pointer-events-none">
        {live?.recording != null && <div className="mb-1 text-[0.8em]" style={{ color: cfg.color }}>● ENREGISTREMENT</div>}
        {rows.map(([m, v]) => (
          <div key={m.id} className="flex justify-between gap-3 leading-snug">
            <span style={{ color: cfg.color }}>{m.short}</span>
            <span className={m.id === "fps" ? "text-[1.6em] font-bold leading-none" : ""}>{v}</span>
          </div>
        ))}
        {s?.frames && <div className="mt-1.5"><FrameGraph times={s.frames.graph} style={cfg.graph} color={cfg.color} height={40} /></div>}
        {!s && <div className="opacity-70">Mesures en attente…</div>}
        {s && !s.frames && <div className="mt-1 text-[0.8em] opacity-60">{live?.frames_status || "FPS indisponibles"}</div>}
        {live?.edit && <div className="mt-2 text-[0.8em] opacity-80">Déplacez et redimensionnez, puis {cfg.shortcuts.edit} pour valider.</div>}
      </div>
    </div>
  );
}
