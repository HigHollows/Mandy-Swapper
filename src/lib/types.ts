export type Build = {
  id: number; name: string; port: string; runtime_dir: string; game_dir: string; launch_exe: string; engine_exe: string;
  args: string[]; work_dir: string; env: Record<string, string>; config_paths: string[]; save_paths: string[]; mods_dir: string;
  image: string; version: string; confidence: number; active_profile_id: number | null; game_version: string; profile_name: string;
  playtime: number; last_played: number | null; mods_total: number; mods_enabled: number; status: "ready" | "missing" | "no_game";
};
export type ModFile = { id: number; root: string; rel: string; hash: string; size: number; parked?: string | null };
export type Mod = {
  id: number; build_id: number; name: string; description: string; author: string; version: string; category: string; image: string;
  source: string; url: string; installed_at: number; size: number; enabled: boolean; managed: boolean; core: boolean;
  requires: string[]; incompatible: string[]; files: ModFile[];
};
export type Conflict = { build_id: number; kind: string; detail: string; mods: string[]; solution: string };
export type Profile = { id: number; build_id: number; name: string; args: string[]; notes: string; image: string; created: number; mods: Record<string, boolean> };
export type Save = { id: number; build_id: number; build_name: string; name: string; file: string; size: number; reason: string; created: number };
export type Snapshot = { id: number; build_id: number; build_name: string; name: string; reason: string; created: number; profile_name: string; include_game: boolean; files: number; size: number; stored: number };
export type Session = { id: number; build_id: number | null; build_name: string; profile_name: string; start: number; end: number | null; duration: number; mode: string; status: string };
export type Download = { id: number; url: string; file_name: string; path: string; total: number | null; received: number; status: string; sha256: string; scan: string; error: string; created: number };
export type Source = { id: number; name: string; url: string; logo: string; description: string; kind: string; enabled: boolean; compat: string; access: string };
export type AppState = {
  builds: Build[]; running: number[]; preparing?: number[]; mods: Mod[]; conflicts: Conflict[]; profiles: Profile[]; saves: Save[]; snapshots: Snapshot[];
  sessions: Session[]; downloads: Download[]; sources: Source[]; categories: string[]; history: { ts: number; kind: string; message: string }[];
  settings: Record<string, string>; notices: string[]; data_dir: string;
};
export type Change = { action: string; path: string; note: string };
export type Report = { dry_run: boolean; changes: Change[]; warnings: string[] };
export type GameData = { path: string; name: string; version: string; confidence: number; evidence: string[] };
export type Runtime = { path: string; name: string; engine_exe: string; launch_exe: string; version: string; game_dir: string; data_dir: string; mods_dir: string; confidence: number; evidence: string[] };
export type ScanResult = { games: GameData[]; runtimes: Runtime[]; archives: string[]; errors: string[]; dirs: number; files: number; cancelled: boolean };
export type Check = { label: string; status: "ok" | "warn" | "error" | "unknown"; detail: string };
export type FileRef = { path: string; size: number; mtime: number };
