//! Outils : stockage, journaux, configurations, nettoyage, rapports.
use super::builds::{self, Build};
use crate::fsx;
use crate::{bail, db, Ctx, Result};
use rusqlite::Connection;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize)]
pub struct FileRef {
    pub path: String,
    pub size: u64,
    pub mtime: i64,
}

fn refs(dir: &Path, keep: impl Fn(&str) -> bool) -> Vec<FileRef> {
    fsx::list_files(dir).into_iter().filter(|e| keep(&e.rel.to_lowercase()))
        .map(|e| FileRef { path: dir.join(&e.rel).display().to_string(), size: e.size, mtime: e.mtime }).collect()
}

/// Dossiers appartenant à une build (jeu exclu).
fn owned(b: &Build) -> Vec<PathBuf> {
    let mut v = vec![PathBuf::from(&b.runtime_dir)];
    v.extend(b.save_paths.iter().map(PathBuf::from));
    // Le dossier parent des données d'un lanceur contient ses journaux et réglages.
    v.extend(b.save_paths.iter().filter(|p| p.to_lowercase().ends_with("data")).filter_map(|p| Path::new(p).parent().map(Into::into)));
    v.retain(|p| p.is_dir());
    v
}

pub fn largest_files(dir: &Path, n: usize) -> Vec<FileRef> {
    let mut v = refs(dir, |_| true);
    v.sort_by(|a, b| b.size.cmp(&a.size));
    v.truncate(n);
    v
}

pub fn logs(conn: &Connection, build_id: i64) -> Result<Vec<FileRef>> {
    let b = builds::get(conn, build_id)?;
    let mut v: Vec<FileRef> = owned(&b).iter().flat_map(|d| refs(d, |r| r.ends_with(".log") && !r.contains("webview"))).collect();
    v.sort_by(|a, b| b.mtime.cmp(&a.mtime));
    v.dedup_by(|a, b| a.path == b.path);
    Ok(v)
}

pub(crate) fn ensure_owned(conn: &Connection, build_id: i64, path: &Path) -> Result<Build> {
    let b = builds::get(conn, build_id)?;
    let declared = b.config_paths.iter().any(|c| super::process::same_path(c, &path.to_string_lossy()));
    if !declared && !owned(&b).iter().any(|d| fsx::is_within(path, d)) {
        bail!("Fichier hors des dossiers de cette build.");
    }
    Ok(b)
}

#[derive(Debug, Serialize)]
pub struct LogView {
    pub problems: Vec<String>,
    pub tail: Vec<String>,
}

/// Dernier mégaoctet d'un journal, avec les lignes signalant un problème.
pub fn read_log(conn: &Connection, build_id: i64, path: &Path) -> Result<LogView> {
    use std::io::{Read, Seek, SeekFrom};
    ensure_owned(conn, build_id, path)?;
    let mut f = fs::File::open(path)?;
    let len = f.metadata()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(1 << 20)))?;
    let mut bytes = vec![];
    f.take(1 << 20).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let problems = lines.iter().filter(|l| {
        let l = l.to_lowercase();
        ["error", "fatal", "panic", "exception", "crash", "failed"].iter().any(|k| l.contains(k))
    }).rev().take(200).map(|s| s.to_string()).collect();
    Ok(LogView { problems, tail: lines.iter().rev().take(300).rev().map(|s| s.to_string()).collect() })
}

const CONFIG_EXT: &[&str] = &["ini", "json", "toml", "cfg", "meta", "xml", "txt"];

pub fn read_config(conn: &Connection, build_id: i64, path: &Path) -> Result<String> {
    ensure_owned(conn, build_id, path)?;
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !CONFIG_EXT.contains(&ext.as_str()) || fs::metadata(path)?.len() > 1 << 20 {
        bail!("Ce fichier n'est pas un fichier de configuration éditable.");
    }
    Ok(fs::read_to_string(path)?)
}

/// Écrit après avoir conservé la version précédente.
pub fn write_config(ctx: &Ctx, conn: &Connection, build_id: i64, path: &Path, content: &str) -> Result<String> {
    read_config(conn, build_id, path)?;
    let b = builds::get(conn, build_id)?;
    builds::ensure_stopped(&b)?;
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
        serde_json::from_str::<serde_json::Value>(content.trim_start_matches('\u{feff}'))?;
    }
    let bk = ctx.data_dir.join("config-backups").join(format!("{}-{}", db::now(), path.file_name().unwrap_or_default().to_string_lossy()));
    fs::create_dir_all(bk.parent().unwrap())?;
    fs::copy(path, &bk)?;
    fs::write(path, content)?;
    db::log(conn, "config_changed", &format!("Configuration modifiée : {}", path.display()), Some(build_id))?;
    Ok(bk.display().to_string())
}

/// Uniquement des fichiers reconnus comme jetables : vidages mémoire, journaux de crash, téléchargements partiels.
pub fn temp_files(ctx: &Ctx, conn: &Connection) -> Result<Vec<FileRef>> {
    let mut v = vec![];
    for b in builds::list(conn)? {
        for d in b.save_paths.iter().map(Path::new).filter(|p| p.is_dir()) {
            v.extend(refs(d, |r| r.split('/').any(|p| p == "temp") && (r.ends_with(".dmp") || r.ends_with(".crash.log") || r.ends_with(".tmp"))));
        }
    }
    let active: Vec<String> = super::downloads::list(conn)?.into_iter().filter(|d| d.status != "cancelled").map(|d| format!("{}.part", d.path).to_lowercase()).collect();
    v.extend(refs(&ctx.dir(conn, "downloads_dir", "downloads")?, |r| r.ends_with(".part")).into_iter().filter(|f| !active.contains(&f.path.to_lowercase())));
    for sub in ["staging", "restore-staging"] {
        v.extend(refs(&ctx.data_dir.join(sub), |_| true));
    }
    v.sort_by(|a, b| a.path.cmp(&b.path));
    v.dedup_by(|a, b| a.path == b.path);
    Ok(v)
}

/// Supprime seulement des chemins présents dans la liste recalculée à l'instant.
pub fn clean(ctx: &Ctx, conn: &Connection, selected: &[String]) -> Result<(usize, u64)> {
    let allowed = temp_files(ctx, conn)?;
    let (mut n, mut bytes) = (0, 0);
    for f in allowed.iter().filter(|f| selected.contains(&f.path)) {
        if fs::remove_file(&f.path).is_ok() {
            n += 1;
            bytes += f.size;
        }
    }
    db::log(conn, "cleanup", &format!("{n} fichier(s) temporaire(s) supprimé(s)"), None)?;
    Ok((n, bytes))
}

#[derive(Debug, Serialize)]
pub struct HistoryItem {
    pub ts: i64,
    pub kind: String,
    pub message: String,
}

pub fn history(conn: &Connection, limit: i64) -> Result<Vec<HistoryItem>> {
    let mut q = conn.prepare("SELECT ts,kind,message FROM history ORDER BY id DESC LIMIT ?1")?;
    let v = q.query_map([limit], |r| Ok(HistoryItem { ts: r.get(0)?, kind: r.get(1)?, message: r.get(2)? }))?.collect::<std::result::Result<_, _>>()?;
    Ok(v)
}

pub fn report(ctx: &Ctx, conn: &Connection) -> Result<String> {
    let mut s = format!("# Rapport Mandy Swapper — {}\n", chrono::Local::now().format("%d/%m/%Y %H:%M"));
    for b in builds::list(conn)? {
        s += &format!("\n## {} {}\n- Dossier : {}\n- Jeu : {}\n- Temps de jeu : {} h {} min\n- Mods actifs : {}/{}\n\n",
            b.name, b.version, b.runtime_dir, b.game_dir, b.playtime / 3600, b.playtime % 3600 / 60, b.mods_enabled, b.mods_total);
        for c in super::diagnostics::run(ctx, conn, b.id)? {
            s += &format!("- [{}] {} : {}\n", c.status, c.label, c.detail);
        }
    }
    s += "\n## Historique récent\n";
    for h in history(conn, 100)? {
        s += &format!("- {} — {}\n", chrono::DateTime::from_timestamp(h.ts, 0).map(|d| d.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string()).unwrap_or_default(), h.message);
    }
    Ok(s)
}
