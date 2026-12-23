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
  backend.invoke = async <T,>(cmd: string, args?: unknown) => (cmd === "state" ? structuredClone(state) : cmd === "read_image" ? (args as { path: string }).path : cmd === "diagnose" ? [{ label: "Exemple", status: "ok", detail: "démo" }] : cmd === "temp_files" ? [] : cmd === "mod_history" ? [[now - 600, "Mod activé : Exemple visuel"]] : /^mods?_(set_enabled|uninstall)$/.test(cmd) ? { changes: [{ action: "désactiver", path: "D:/Demo/plugins/exemple.asi", note: "démo" }], warnings: [] } : cmd === "gfx_get" ? { settings_path: "D:/Demo/settings.ini", config_path: "D:/Demo/launcher-config.json", launch: { console: "series-x", resolution: "1920x1080", vsync: false, prepareMode: "balanced" }, settings: [["frame_rate","60"],["upscaler","dlss"],["upscaler_mode","native"],["ray_reconstruction","on"],["frame_generation","4x"],["frame_generator","dlss"],["reflex","on"],["motion_blur","off"],["texture_quality","high"],["water_quality","high"]].map(([key, value]) => ({ key, value })) } : undefined) as T;
  backend.listen = async () => () => {};
}
