export type Gpu = { name: string; driver: string; source: string; usage: number | null; mem_usage: number | null; temp: number | null; power: number | null; clock: number | null; mem_clock: number | null; vram_used: number | null; vram_total: number | null; shared_used: number | null; fan: number | null };
export type Game = { pid: number; cpu: number | null; ram: number | null; gpu: number | null; vram: number | null; shared: number | null };
export type Frames = { fps: number; frametime: number; avg: number; low1: number | null; low01: number | null; latency: number | null; stutters: number; count: number; graph: number[] };
export type Sample = { t: number; cpu: number | null; cores: number[]; cpu_mhz: number | null; ram_total: number; ram_used: number; committed: number | null; disk_read: number | null; disk_write: number | null; disk_busy: number | null; gpu: Gpu | null; game: Game | null; frames: Frames | null };
export type Live = { sample: Sample | null; recording: number | null; manual?: number | null; frames_status: string; presentmon?: string; shortcut_errors?: string[]; edit: boolean };
export type Summary = { samples: number; metrics: Record<string, { avg: number; max: number }>; fps: { avg: number; low1: number | null; low01: number | null; stutters: number; frametime: number; frames: number } | null };
export type PerfSession = { id: number; build_id: number | null; build_name: string; profile_name: string; mods: string[]; kind: "game" | "benchmark"; start: number; end: number | null; env: Record<string, unknown>; summary: Summary | null };

export type Overlay = {
  preset: string; metrics: string[]; x: number; y: number; w: number; h: number; opacity: number; font: string; size: number;
  color: string; graph: "line" | "bars" | "none"; shortcuts: { toggle: string; edit: string; record: string };
  layouts: Record<string, Omit<Overlay, "layouts" | "shortcuts">>;
};

const gb = (v: number | null | undefined) => (v == null ? null : `${(v / 2 ** 30).toFixed(1)} Go`);
const n = (v: number | null | undefined, unit: string, digits = 0) => (v == null ? null : `${v.toFixed(digits)} ${unit}`.trim());
const rate = (v: number | null) => (v == null ? null : `${(v / 2 ** 20).toFixed(1)} Mo/s`);

/** Toutes les mesures affichables. `null` = non disponible sur ce matériel ou à cet instant. */
export const METRICS: { id: string; label: string; short: string; group: string; value: (s: Sample) => string | null }[] = [
  { id: "fps", label: "Images par seconde", short: "FPS", group: "Images", value: (s) => n(s.frames?.fps, "") },
  { id: "avg", label: "FPS moyen (60 s)", short: "MOY", group: "Images", value: (s) => n(s.frames?.avg, "") },
  { id: "low1", label: "1 % bas (60 s)", short: "1 %", group: "Images", value: (s) => n(s.frames?.low1, "") },
  { id: "low01", label: "0,1 % bas (60 s)", short: "0,1 %", group: "Images", value: (s) => n(s.frames?.low01, "") },
  { id: "frametime", label: "Temps d'image", short: "IMG", group: "Images", value: (s) => n(s.frames?.frametime, "ms", 1) },
  { id: "latency", label: "Latence d'affichage", short: "LAT", group: "Images", value: (s) => n(s.frames?.latency, "ms", 1) },
  { id: "stutters", label: "Saccades (60 s)", short: "SACC", group: "Images", value: (s) => (s.frames ? String(s.frames.stutters) : null) },
  { id: "cpu", label: "Processeur", short: "CPU", group: "Processeur", value: (s) => n(s.cpu, "%") },
  { id: "cores", label: "Charge par fil", short: "FILS", group: "Processeur", value: (s) => (s.cores.length ? `max ${Math.max(...s.cores).toFixed(0)} %` : null) },
  { id: "cpu_mhz", label: "Fréquence processeur", short: "CPU MHz", group: "Processeur", value: (s) => n(s.cpu_mhz, "MHz") },
  { id: "cpu_temp", label: "Température processeur", short: "CPU °C", group: "Processeur", value: () => null },
  { id: "cpu_power", label: "Puissance processeur", short: "CPU W", group: "Processeur", value: () => null },
  { id: "game_cpu", label: "Processeur utilisé par le jeu", short: "JEU CPU", group: "Processeur", value: (s) => n(s.game?.cpu, "%") },
  { id: "gpu", label: "Carte graphique", short: "GPU", group: "Carte graphique", value: (s) => n(s.gpu?.usage, "%") },
  { id: "gpu_temp", label: "Température GPU", short: "GPU °C", group: "Carte graphique", value: (s) => n(s.gpu?.temp, "°C") },
  { id: "gpu_hotspot", label: "Point chaud GPU", short: "HOTSPOT", group: "Carte graphique", value: () => null },
  { id: "gpu_clock", label: "Fréquence GPU", short: "GPU MHz", group: "Carte graphique", value: (s) => n(s.gpu?.clock, "MHz") },
  { id: "mem_clock", label: "Fréquence mémoire vidéo", short: "MEM MHz", group: "Carte graphique", value: (s) => n(s.gpu?.mem_clock, "MHz") },
  { id: "mem_usage", label: "Contrôleur mémoire GPU", short: "MEM", group: "Carte graphique", value: (s) => n(s.gpu?.mem_usage, "%") },
  { id: "vram", label: "Mémoire vidéo utilisée", short: "VRAM", group: "Carte graphique", value: (s) => gb(s.gpu?.vram_used) },
  { id: "vram_free", label: "Mémoire vidéo libre", short: "VRAM LIBRE", group: "Carte graphique", value: (s) => (s.gpu?.vram_total != null && s.gpu.vram_used != null ? gb(s.gpu.vram_total - s.gpu.vram_used) : null) },
  { id: "power", label: "Puissance GPU", short: "GPU W", group: "Carte graphique", value: (s) => n(s.gpu?.power, "W") },
  { id: "fan", label: "Ventilateur GPU", short: "VENT", group: "Carte graphique", value: (s) => n(s.gpu?.fan, "%") },
  { id: "game_gpu", label: "GPU utilisé par le jeu", short: "JEU GPU", group: "Carte graphique", value: (s) => n(s.game?.gpu, "%") },
  { id: "game_vram", label: "Mémoire vidéo du jeu", short: "JEU VRAM", group: "Carte graphique", value: (s) => gb(s.game?.vram) },
  { id: "ram", label: "Mémoire utilisée", short: "RAM", group: "Mémoire et disque", value: (s) => gb(s.ram_used) },
  { id: "ram_free", label: "Mémoire libre", short: "RAM LIBRE", group: "Mémoire et disque", value: (s) => gb(s.ram_total - s.ram_used) },
  { id: "ram_total", label: "Mémoire totale", short: "RAM TOT", group: "Mémoire et disque", value: (s) => gb(s.ram_total) },
  { id: "committed", label: "Mémoire engagée", short: "ENGAGÉE", group: "Mémoire et disque", value: (s) => gb(s.committed) },
  { id: "game_ram", label: "Mémoire du jeu", short: "JEU RAM", group: "Mémoire et disque", value: (s) => gb(s.game?.ram) },
  { id: "shared", label: "Mémoire GPU partagée (jeu)", short: "PARTAGÉE", group: "Mémoire et disque", value: (s) => gb(s.game?.shared) },
  { id: "disk_read", label: "Lecture disque", short: "LECT", group: "Mémoire et disque", value: (s) => rate(s.disk_read) },
  { id: "disk_write", label: "Écriture disque", short: "ÉCR", group: "Mémoire et disque", value: (s) => rate(s.disk_write) },
  { id: "disk_busy", label: "Activité disque", short: "DISQUE", group: "Mémoire et disque", value: (s) => n(s.disk_busy, "%") },
];

export const PRESETS: Record<string, { label: string; metrics: string[]; w: number; h: number; graph: Overlay["graph"] }> = {
  minimal: { label: "Minimal", metrics: ["fps", "frametime"], w: 200, h: 80, graph: "none" },
  gaming: { label: "Jeu", metrics: ["fps", "low1", "frametime", "cpu", "gpu", "gpu_temp", "vram", "ram"], w: 260, h: 310, graph: "line" },
  advanced: { label: "Avancé", metrics: ["fps", "avg", "low1", "low01", "frametime", "stutters", "cpu", "cpu_mhz", "cores", "gpu", "gpu_temp", "gpu_clock", "power", "fan", "vram", "ram", "game_ram", "disk_busy"], w: 300, h: 620, graph: "line" },
  benchmark: { label: "Benchmark", metrics: ["fps", "avg", "low1", "low01", "frametime", "stutters", "gpu", "cpu"], w: 280, h: 340, graph: "bars" },
};

export const DEFAULT_OVERLAY: Overlay = {
  preset: "gaming", metrics: PRESETS.gaming.metrics, x: 24, y: 24, w: PRESETS.gaming.w, h: PRESETS.gaming.h, opacity: 85, font: "Cascadia Mono", size: 13,
  color: "#e879a5", graph: "line", shortcuts: { toggle: "Ctrl+Shift+O", edit: "Ctrl+Shift+E", record: "Ctrl+Shift+R" }, layouts: {},
};
