// Données FICTIVES pour développer l'interface dans un navigateur. Absent de l'application compilée.
import { backend } from "./api";

export async function install() {
  const now = Math.floor(Date.now() / 1000);
  const build = (id: number, name: string, playtime: number) => ({
    id, name, port: name, runtime_dir: `D:\\Demo\\${name}`, game_dir: "D:\\Demo\\Jeu", launch_exe: "demo.exe", engine_exe: "demo.exe", args: [], work_dir: "", env: {},
    config_paths: [], save_paths: [], mods_dir: "", image: "", version: "1.0-démo", confidence: 100, active_profile_id: id === 1 ? 1 : null, game_version: "1.0",
    profile_name: id === 1 ? "Graphics" : "", playtime, last_played: now - id * 86400, mods_total: 3, mods_enabled: 2, status: "ready",
  });
  const mod = (id: number, name: string, category: string, enabled: boolean) => ({
    id, build_id: 1, name, description: "", author: "Démo", version: "1.0", category, image: "", source: "", url: "", installed_at: now - 9000, size: 4_200_000,
    enabled, managed: id > 1, core: false, requires: [], incompatible: [], files: [{ id, root: "D:\\Demo", rel: `plugins/${name}.asi`, hash: "", size: 1 }],
  });
  const state = {
    builds: [build(1, "Build démo A", 86400), build(2, "Build démo B", 21000)], running: [],
    mods: [mod(1, "Exemple visuel", "Graphismes", true), mod(2, "Exemple gameplay", "Gameplay", true), mod(3, "Exemple son", "Sons", false)],
    conflicts: [], profiles: [{ id: 1, build_id: 1, name: "Graphics", args: [], notes: "démo", image: "", created: now, mods: { 1: true } }], saves: [], snapshots: [],
    sessions: Array.from({ length: 24 }, (_, i) => ({ id: i, build_id: (i % 3 ? 1 : 2), build_name: i % 3 ? "Build démo A" : "Build démo B", profile_name: i % 2 ? "Graphics" : "", start: now - i * 100_000, end: now - i * 100_000 + 3600, duration: 1800 + ((i * 977) % 7200), mode: i % 4 ? "launcher" : "external", status: "closed" })),
    downloads: [], sources: [{ id: 1, name: "Source démo", url: "https://example.com", logo: "", description: "Exemple", kind: "site", enabled: true, compat: "non vérifiée", access: "navigateur" }],
    categories: ["Divers", "Gameplay", "Graphismes", "Sons"], history: [{ ts: now - 500, kind: "x", message: "Événement de démonstration" }],
    settings: { onboarded: "1", banner_image: localStorage.getItem("demoBanner") ?? "" }, notices: ["DONNÉES DE DÉMONSTRATION — aucune donnée réelle"], data_dir: "D:\\Demo",
  };
  backend.invoke = async <T,>(cmd: string, args?: unknown) => (cmd === "state" ? structuredClone(state) : cmd === "read_image" ? (args as { path: string }).path : cmd === "diagnose" ? [{ label: "Exemple", status: "ok", detail: "démo" }] : cmd === "temp_files" ? [] : cmd === "explore" ? demoExplore(now, (args as { request: { action: string } }).request.action) : cmd === "debug" ? demoDebug(now, (args as { request: { action: string } }).request.action) : cmd === "dev" ? demoDev(now, (args as { request: { action: string } }).request.action) : cmd === "perf_live" ? demoLive() : cmd === "perf_sessions" ? demoSessions(now) : cmd === "perf_points" ? Array.from({ length: 60 }, (_, i) => ({ t: i, fps: 60 + 8 * Math.sin(i / 5), frametime_ms: 16, cpu_pct: 40 + (i % 9), gpu_pct: 90 + (i % 5), gpu_temp_c: 60 + i / 10, gpu_power_w: 180, vram_bytes: 7e9, ram_bytes: 9e9 })) : cmd === "overlay_config" ? {} : cmd === "mod_history" ? [[now - 600, "Mod activé : Exemple visuel"]] : /^mods?_(set_enabled|uninstall)$/.test(cmd) ? { changes: [{ action: "désactiver", path: "D:/Demo/plugins/exemple.asi", note: "démo" }], warnings: [] } : cmd === "gfx_get" ? { settings_path: "D:/Demo/settings.ini", config_path: "D:/Demo/launcher-config.json", launch: { console: "series-x", resolution: "1920x1080", vsync: false, prepareMode: "balanced" }, settings: [["frame_rate","60"],["upscaler","dlss"],["upscaler_mode","native"],["ray_reconstruction","on"],["frame_generation","4x"],["frame_generator","dlss"],["reflex","on"],["motion_blur","off"],["texture_quality","high"],["water_quality","high"]].map(([key, value]) => ({ key, value })) } : undefined) as T;
  backend.listen = async () => () => {};
}

/** Explorateur FICTIF. */
function demoExplore(now: number, action: string) {
  if (action === "roots") return [{ key: "runtime", path: "D:\\Demo\\Build démo A" }, { key: "game", path: "D:\\Demo\\Jeu" }];
  if (action === "list") return [{ name: "plugins", dir: true, link: false, size: 0, mtime: now }, { name: "demo.ini", dir: false, link: false, size: 420, mtime: now - 60 }, { name: "demo.exe", dir: false, link: false, size: 2e6, mtime: now - 600 }];
  if (action === "info") return { path: "D:\\Demo\\Build démo A\\demo.ini", size: 420, mtime: now - 60, created: now - 9000, readonly: false, kind: "Texte", pe: null, text: "[demo]\nactif=1\n", truncated: false, image: false, editable: false };
  if (action === "hex") return { bytes: Array.from({ length: 200 }, (_, i) => (i * 7) % 256) };
  if (action === "catalog") return { count: 3, bytes: 2e6, kinds: [{ ext: "exe", count: 1, bytes: 2e6, kind: "Exécutable ou DLL Windows" }, { ext: "ini", count: 2, bytes: 840, kind: "Texte" }] };
  if (action === "check") return { created: now - 86400, missing: [], changed: ["demo.ini"], added: ["plugins/nouveau.asi"], same: 1, hashed: [] };
  return action === "walk" ? [] : null;
}

/** Débogage FICTIF. */
function demoDebug(now: number, action: string) {
  const path = "D:\\Demo\\Build démo A\\demo.log";
  if (action === "logs") return [{ path, size: 2048, mtime: now - 60 }];
  if (action === "tail") return { offset: 100, reset: true, lines: [{ level: "info", text: "[INFO] démarrage de démonstration" }, { level: "warn", text: "[WARN] texture de démonstration absente" }, { level: "error", text: "[ERROR] exemple.asi : chargement impossible" }] };
  if (action === "analyze") return { lines: 3, mods: [{ name: "Exemple visuel", enabled: true, count: 1 }], groups: [{ level: "error", sample: "[ERROR] exemple.asi : chargement impossible", count: 4 }, { level: "warn", sample: "[WARN] texture de démonstration absente", count: 2 }] };
  if (action === "search") return [{ path, level: "error", text: "[ERROR] exemple.asi : chargement impossible" }];
  if (action === "crashes") return [{ time: now - 3600, kind: "crash", app: "demo.exe", module: "exemple.asi", code: "c0000005", offset: "0x1a2b", meaning: "Violation d'accès mémoire." }];
  if (action === "activity") return { processes: [{ pid: 1234, name: "demo.exe", cpu: 12, memory: 6e9, seconds: 640 }], total: 1, files: [{ mtime: now - 30, size: 2048, path }] };
  return null;
}

/** Projet d'atelier FICTIF. */
function demoDev(now: number, action: string) {
  const project = { id: "Demo", name: "Mod de démonstration", version: "0.2.0" };
  if (action === "list") return { root: "D:\\Demo\\Projets", projects: [project] };
  if (action === "read") return { text: "-- Script de démonstration\nlocal actif = true\n\nlocal function saluer(nom)\n  print(\"Bonjour \" .. nom)\nend\n", size: 120, sha256: "demo" };
  if (action === "diff") return [{ tag: " ", text: "-- Script de démonstration" }, { tag: "-", text: "local actif = false" }, { tag: "+", text: "local actif = true" }];
  return {
    id: "Demo", path: "D:\\Demo\\Projets\\Demo", manifest: { name: project.name, version: project.version, author: "Démo", description: "", url: "", requires: [], incompatible: [] },
    files: [{ path: "mandy-mod.json", size: 240 }, { path: "README.md", size: 30 }, { path: "scripts/demo.luau", size: 120 }],
    versions: [{ id: "1", version: "0.1.0", label: "première", created: now - 86400, files: 3 }], history: [{ ts: now - 60, message: "Modifié : scripts/demo.luau" }],
    git: { available: true, repo: true, changes: [" M scripts/demo.luau"], log: ["a1b2c3d Première version"] },
  };
}

/** Mesures SYNTHÉTIQUES, réservées à la prévisualisation de l'interface. */
function demoLive() {
  return { recording: null, manual: null, edit: false, frames_status: "", presentmon: "", shortcut_errors: [], sample: { t: Date.now(), cpu: 42, cores: Array.from({ length: 16 }, (_, i) => (i * 17) % 90), cpu_mhz: 4200, ram_total: 16 * 2 ** 30, ram_used: 9 * 2 ** 30, committed: 17 * 2 ** 30, disk_read: 2e6, disk_write: 1e5, disk_busy: 3,
    gpu: { name: "GPU de démonstration", driver: "0", source: "synthétique", usage: 93, mem_usage: 40, temp: 64, power: 190, clock: 2600, mem_clock: 14000, vram_used: 7 * 2 ** 30, vram_total: 12 * 2 ** 30, shared_used: null, fan: 45 }, game: null,
    frames: { fps: 61, frametime: 16.4, avg: 60, low1: 48, low01: null, latency: null, stutters: 2, count: 3600, graph: Array.from({ length: 120 }, (_, i) => 16 + (i % 23 === 0 ? 20 : (i % 5) / 2)) } } };
}
function demoSessions(now: number) {
  const one = (id: number, fps: number, profile: string) => ({ id, build_id: 1, build_name: "Build démo A", profile_name: profile, mods: ["Exemple visuel"], kind: "game", start: now - id * 9000, end: now - id * 9000 + 60, env: { cpu: "CPU de démonstration", gpu: "GPU de démonstration" },
    summary: { samples: 60, metrics: { cpu_pct: { avg: 44, max: 70 }, gpu_pct: { avg: 92, max: 99 }, gpu_temp_c: { avg: 62, max: 66 }, gpu_power_w: { avg: 180, max: 200 } }, fps: { avg: fps, low1: fps - 14, low01: null, stutters: 3, frametime: 1000 / fps, frames: 3600 } } });
  return [one(1, 61, "Graphics"), one(2, 54, "")];
}
