//! SQLite : ouverture, migrations versionnées (user_version), paramètres et historique.
use crate::Result;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

const MIGRATIONS: &[&str] = &[r#"
CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE installs(id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE COLLATE NOCASE, name TEXT NOT NULL, version TEXT);
CREATE TABLE builds(
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, port TEXT NOT NULL DEFAULT '',
  runtime_dir TEXT NOT NULL UNIQUE COLLATE NOCASE, install_id INTEGER REFERENCES installs(id) ON DELETE SET NULL,
  launch_exe TEXT NOT NULL, engine_exe TEXT NOT NULL, args TEXT NOT NULL DEFAULT '[]', work_dir TEXT NOT NULL DEFAULT '',
  env TEXT NOT NULL DEFAULT '{}', config_paths TEXT NOT NULL DEFAULT '[]', save_paths TEXT NOT NULL DEFAULT '[]',
  mods_dir TEXT NOT NULL DEFAULT '', image TEXT NOT NULL DEFAULT '', version TEXT NOT NULL DEFAULT '',
  confidence INTEGER NOT NULL DEFAULT 0, trusted_hash TEXT, active_profile_id INTEGER);
CREATE TABLE categories(name TEXT PRIMARY KEY);
INSERT INTO categories VALUES ('Graphismes'),('Textures'),('Gameplay'),('Scripts'),('Sons'),('Véhicules'),('Personnages'),('Interface'),('Optimisation'),('Divers'),('Composant du port');
CREATE TABLE mods(
  id INTEGER PRIMARY KEY, build_id INTEGER NOT NULL REFERENCES builds(id) ON DELETE CASCADE, name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '', author TEXT NOT NULL DEFAULT '', version TEXT NOT NULL DEFAULT '',
  category TEXT NOT NULL DEFAULT 'Divers', image TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT '', url TEXT NOT NULL DEFAULT '',
  installed_at INTEGER NOT NULL, size INTEGER NOT NULL DEFAULT 0, enabled INTEGER NOT NULL DEFAULT 1,
  managed INTEGER NOT NULL DEFAULT 1, core INTEGER NOT NULL DEFAULT 0,
  requires TEXT NOT NULL DEFAULT '[]', incompatible TEXT NOT NULL DEFAULT '[]');
CREATE TABLE mod_files(
  id INTEGER PRIMARY KEY, mod_id INTEGER NOT NULL REFERENCES mods(id) ON DELETE CASCADE, root TEXT NOT NULL, rel TEXT NOT NULL,
  hash TEXT NOT NULL, size INTEGER NOT NULL, backup TEXT, parked TEXT, UNIQUE(mod_id, root, rel));
CREATE INDEX idx_mod_files_path ON mod_files(root COLLATE NOCASE, rel COLLATE NOCASE);
CREATE TABLE profiles(
  id INTEGER PRIMARY KEY, build_id INTEGER NOT NULL REFERENCES builds(id) ON DELETE CASCADE, name TEXT NOT NULL,
  args TEXT NOT NULL DEFAULT '[]', notes TEXT NOT NULL DEFAULT '', image TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL,
  UNIQUE(build_id, name));
CREATE TABLE profile_mods(
  profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE, mod_id INTEGER NOT NULL REFERENCES mods(id) ON DELETE CASCADE,
  enabled INTEGER NOT NULL, PRIMARY KEY(profile_id, mod_id));
CREATE TABLE saves(
  id INTEGER PRIMARY KEY, build_id INTEGER NOT NULL REFERENCES builds(id) ON DELETE CASCADE, profile_id INTEGER REFERENCES profiles(id) ON DELETE SET NULL,
  name TEXT NOT NULL, file TEXT NOT NULL, size INTEGER NOT NULL, sha256 TEXT NOT NULL, reason TEXT NOT NULL, created INTEGER NOT NULL);
CREATE TABLE snapshots(
  id INTEGER PRIMARY KEY, build_id INTEGER NOT NULL REFERENCES builds(id) ON DELETE CASCADE, name TEXT NOT NULL, reason TEXT NOT NULL,
  created INTEGER NOT NULL, profile_name TEXT NOT NULL DEFAULT '', mods TEXT NOT NULL DEFAULT '[]', include_game INTEGER NOT NULL DEFAULT 0);
CREATE TABLE snapshot_files(
  snapshot_id INTEGER NOT NULL REFERENCES snapshots(id) ON DELETE CASCADE, root TEXT NOT NULL, rel TEXT NOT NULL,
  size INTEGER NOT NULL, mtime INTEGER NOT NULL, hash TEXT, stored INTEGER NOT NULL, PRIMARY KEY(snapshot_id, root, rel));
CREATE TABLE sessions(
  id INTEGER PRIMARY KEY, build_id INTEGER REFERENCES builds(id) ON DELETE SET NULL, build_name TEXT NOT NULL,
  profile_name TEXT NOT NULL DEFAULT '', start INTEGER NOT NULL, end INTEGER, heartbeat INTEGER NOT NULL,
  mode TEXT NOT NULL, pid INTEGER NOT NULL, proc_start INTEGER NOT NULL, status TEXT NOT NULL DEFAULT 'open');
CREATE UNIQUE INDEX idx_one_open_session ON sessions(build_id) WHERE end IS NULL;
CREATE INDEX idx_sessions_start ON sessions(start);
CREATE TABLE downloads(
  id INTEGER PRIMARY KEY, url TEXT NOT NULL, file_name TEXT NOT NULL, path TEXT NOT NULL, total INTEGER, received INTEGER NOT NULL DEFAULT 0,
  status TEXT NOT NULL, expected TEXT NOT NULL DEFAULT '', sha256 TEXT NOT NULL DEFAULT '', scan TEXT NOT NULL DEFAULT '',
  error TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL);
CREATE TABLE sources(
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, url TEXT NOT NULL, logo TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL DEFAULT 'site', enabled INTEGER NOT NULL DEFAULT 1, compat TEXT NOT NULL DEFAULT 'non vérifiée', access TEXT NOT NULL DEFAULT 'navigateur');
INSERT INTO sources(name,url,description,compat) VALUES
 ('Nexus Mods','https://www.nexusmods.com/','Catalogue généraliste de mods PC.','non vérifiée'),
 ('Mod DB','https://www.moddb.com/','Base de mods et de jeux.','non vérifiée'),
 ('GTA5-Mods','https://www.gta5-mods.com/','Mods GTA V : aucun n''est compatible GTA VI sans preuve.','GTA V uniquement'),
 ('GitHub','https://github.com/','Projets et versions publiés par leurs auteurs.','non vérifiée');
CREATE TABLE history(id INTEGER PRIMARY KEY, ts INTEGER NOT NULL, kind TEXT NOT NULL, message TEXT NOT NULL, build_id INTEGER);
CREATE INDEX idx_history_ts ON history(ts);
CREATE TABLE file_cache(path TEXT PRIMARY KEY, size INTEGER NOT NULL, mtime INTEGER NOT NULL, hash TEXT NOT NULL);
"#, r#"
CREATE TABLE perf_sessions(
  id INTEGER PRIMARY KEY, build_id INTEGER REFERENCES builds(id) ON DELETE SET NULL, build_name TEXT NOT NULL,
  profile_name TEXT NOT NULL DEFAULT '', mods TEXT NOT NULL DEFAULT '[]', kind TEXT NOT NULL, start INTEGER NOT NULL, end INTEGER,
  env TEXT NOT NULL DEFAULT '{}', summary TEXT NOT NULL DEFAULT 'null');
CREATE TABLE perf_samples(
  session_id INTEGER NOT NULL REFERENCES perf_sessions(id) ON DELETE CASCADE, t INTEGER NOT NULL, data TEXT NOT NULL, frames BLOB NOT NULL);
CREATE INDEX idx_perf_samples ON perf_samples(session_id, t);
"#];

pub fn open(path: &Path) -> Result<Connection> {
    let mut conn = Connection::open(path)?;
    conn.busy_timeout(std::time::Duration::from_secs(15))?;
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA synchronous=NORMAL;")?;
    let version: usize = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(version) {
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        // Un autre fil a pu migrer entre la lecture et le verrou.
        let v: usize = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if v == i {
            tx.execute_batch(sql)?;
            tx.execute_batch(&format!("PRAGMA user_version={}", i + 1))?;
        }
        tx.commit()?;
    }
    Ok(conn)
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

pub fn setting(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0)).optional()?)
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute("INSERT INTO settings VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key, value])?;
    Ok(())
}

pub fn log(conn: &Connection, kind: &str, message: &str, build_id: Option<i64>) -> Result<()> {
    conn.execute("INSERT INTO history(ts,kind,message,build_id) VALUES(?1,?2,?3,?4)", params![now(), kind, message, build_id])?;
    Ok(())
}

/// Copie cohérente de la base (API de sauvegarde SQLite).
pub fn backup(conn: &Connection, to: &Path) -> Result<()> {
    conn.backup(rusqlite::DatabaseName::Main, to, None)?;
    Ok(())
}

/// Vérifie la base au démarrage ; une base illisible est mise de côté et la dernière copie saine reprise.
pub fn recover_if_corrupt(db_path: &Path) -> Result<Option<String>> {
    let bak = db_path.with_extension("db.bak");
    let healthy = |p: &Path| -> bool {
        open(p).ok().and_then(|c| c.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0)).ok()).as_deref() == Some("ok")
    };
    if !db_path.exists() {
        return Ok(None);
    }
    if healthy(db_path) {
        backup(&open(db_path)?, &bak)?;
        return Ok(None);
    }
    let aside = db_path.with_extension(format!("corrupt-{}", now()));
    std::fs::rename(db_path, &aside)?;
    for side in ["db-wal", "db-shm"] {
        let _ = std::fs::remove_file(db_path.with_extension(side));
    }
    if bak.exists() {
        std::fs::copy(&bak, db_path)?;
    }
    Ok(Some(format!("Base illisible mise de côté : {}", aside.display())))
}
