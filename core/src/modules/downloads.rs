//! Téléchargements HTTPS dans un dossier isolé : reprise, empreinte, analyse Defender. Rien n'est exécuté.
use crate::{bail, db, fsx, Context, Ctx, Result};
use rusqlite::{params, Connection};
use serde::Serialize;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};

pub const RUN: u8 = 0;
pub const PAUSE: u8 = 1;
pub const CANCEL: u8 = 2;

#[derive(Debug, Serialize)]
pub struct Download {
    pub id: i64,
    pub url: String,
    pub file_name: String,
    pub path: String,
    pub total: Option<i64>,
    pub received: i64,
    pub status: String,
    pub expected: String,
    pub sha256: String,
    pub scan: String,
    pub error: String,
    pub created: i64,
}

pub fn list(conn: &Connection) -> Result<Vec<Download>> {
    let mut q = conn.prepare("SELECT id,url,file_name,path,total,received,status,expected,sha256,scan,error,created FROM downloads ORDER BY id DESC")?;
    let v = q
        .query_map([], |r| {
            Ok(Download { id: r.get(0)?, url: r.get(1)?, file_name: r.get(2)?, path: r.get(3)?, total: r.get(4)?, received: r.get(5)?,
                status: r.get(6)?, expected: r.get(7)?, sha256: r.get(8)?, scan: r.get(9)?, error: r.get(10)?, created: r.get(11)? })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(v)
}

fn get(conn: &Connection, id: i64) -> Result<Download> {
    list(conn)?.into_iter().find(|d| d.id == id).context("Téléchargement introuvable")
}

pub fn file_name_from_url(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let last = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let clean: String = last.chars().filter(|c| c.is_alphanumeric() || "._- ()[]".contains(*c)).take(150).collect();
    fsx::safe_rel(&clean).ok().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| "telechargement.bin".into())
}

pub fn add(ctx: &Ctx, conn: &Connection, url: &str, expected: &str) -> Result<i64> {
    if !url.starts_with("https://") {
        bail!("Seules les adresses https:// sont acceptées.");
    }
    let expected = expected.trim().to_lowercase();
    if !expected.is_empty() && (expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit())) {
        bail!("L'empreinte attendue doit être un SHA-256 (64 caractères).");
    }
    let dir = ctx.dir(conn, "downloads_dir", "downloads")?;
    let name = file_name_from_url(url);
    let taken: Vec<String> = list(conn)?.into_iter().map(|d| d.path.to_lowercase()).collect();
    let path = (0..)
        .map(|n| dir.join(if n == 0 { name.clone() } else { format!("{n}-{name}") }))
        .find(|p| !p.exists() && !taken.contains(&p.display().to_string().to_lowercase()))
        .unwrap();
    conn.execute("INSERT INTO downloads(url,file_name,path,status,expected,created) VALUES(?1,?2,?3,'queued',?4,?5)",
        params![url, path.file_name().unwrap().to_string_lossy(), path.display().to_string(), expected, db::now()])?;
    Ok(conn.last_insert_rowid())
}

fn part_path(d: &Download) -> PathBuf {
    PathBuf::from(format!("{}.part", d.path))
}

/// Analyse par Microsoft Defender, sans action automatique sur le fichier.
pub fn defender_scan(path: &Path) -> String {
    let exe = Path::new(&std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into())).join("Windows Defender").join("MpCmdRun.exe");
    if !exe.is_file() {
        return "non analysé (Defender indisponible)".into();
    }
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["-Scan", "-ScanType", "3", "-DisableRemediation", "-File"]).arg(path);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    match cmd.output().map(|o| o.status.code()) {
        Ok(Some(0)) => "aucune menace détectée".into(),
        Ok(Some(2)) => "MENACE DÉTECTÉE".into(),
        _ => "non analysé (erreur Defender)".into(),
    }
}

/// Exécute le téléchargement dans le fil courant jusqu'à la fin, la pause, l'annulation ou l'erreur.
pub fn run(conn: &Connection, id: i64, control: &AtomicU8, mut progress: impl FnMut(i64, Option<i64>, u64)) -> Result<()> {
    let d = get(conn, id)?;
    let result = transfer(conn, &d, control, &mut progress);
    if let Err(e) = &result {
        conn.execute("UPDATE downloads SET status='error', error=?2 WHERE id=?1", params![id, e.to_string()])?;
    }
    result
}

fn transfer(conn: &Connection, d: &Download, control: &AtomicU8, progress: &mut dyn FnMut(i64, Option<i64>, u64)) -> Result<()> {
    let part = part_path(d);
    let have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    let agent = ureq::AgentBuilder::new().https_only(true).timeout_connect(std::time::Duration::from_secs(20)).timeout_read(std::time::Duration::from_secs(60)).build();
    let mut req = agent.get(&d.url).set("User-Agent", "MandySwapper/0.1");
    if have > 0 {
        req = req.set("Range", &format!("bytes={have}-"));
    }
    conn.execute("UPDATE downloads SET status='running', error='' WHERE id=?1", [d.id])?;
    let resp = req.call().context("Connexion impossible")?;
    if resp.content_type() == "text/html" {
        bail!("Ce lien mène à une page web et non à un fichier : ouvrez la page dans votre navigateur.");
    }
    let resumed = resp.status() == 206;
    let start = if resumed { have } else { 0 };
    let total = resp.header("Content-Length").and_then(|v| v.parse::<i64>().ok()).map(|n| n + start as i64);
    let mut out = fs::OpenOptions::new().create(true).write(true).append(resumed).truncate(!resumed).open(&part)?;
    let mut reader = resp.into_reader();
    let mut buf = vec![0u8; 1 << 16];
    let mut received = start as i64;
    let (mut mark, mut mark_bytes) = (std::time::Instant::now(), received);
    loop {
        match control.load(Ordering::Relaxed) {
            PAUSE => {
                conn.execute("UPDATE downloads SET status='paused', received=?2, total=?3 WHERE id=?1", params![d.id, received, total])?;
                return Ok(());
            }
            CANCEL => {
                drop(out);
                let _ = fs::remove_file(&part);
                conn.execute("UPDATE downloads SET status='cancelled', received=0 WHERE id=?1", [d.id])?;
                return Ok(());
            }
            _ => {}
        }
        let n = reader.read(&mut buf).context("Connexion interrompue (reprise possible)")?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
        received += n as i64;
        let ms = mark.elapsed().as_millis() as u64;
        if ms >= 500 {
            progress(received, total, (received - mark_bytes) as u64 * 1000 / ms);
            conn.execute("UPDATE downloads SET received=?2, total=?3 WHERE id=?1", params![d.id, received, total])?;
            (mark, mark_bytes) = (std::time::Instant::now(), received);
        }
    }
    out.flush()?;
    drop(out);
    if total.is_some_and(|t| t != received) {
        bail!("Fichier incomplet (reprise possible).");
    }
    let hash = fsx::hash_file(&part)?;
    if !d.expected.is_empty() && d.expected != hash {
        let _ = fs::remove_file(&part);
        bail!("Empreinte différente de celle attendue : fichier supprimé.");
    }
    fsx::move_new(&part, Path::new(&d.path))?;
    conn.execute("UPDATE downloads SET status='scanning', received=?2, total=?2, sha256=?3 WHERE id=?1", params![d.id, received, hash])?;
    let scan = defender_scan(Path::new(&d.path));
    conn.execute("UPDATE downloads SET status='done', scan=?2 WHERE id=?1", params![d.id, scan])?;
    db::log(conn, "download_done", &format!("Téléchargement terminé : {} — {scan}", d.file_name), None)?;
    Ok(())
}

/// Au démarrage, ce qui « tournait » est simplement en pause.
pub fn recover(conn: &Connection) -> Result<()> {
    conn.execute("UPDATE downloads SET status='paused' WHERE status IN ('running','queued','scanning')", [])?;
    Ok(())
}

/// Retire de l'historique ; le fichier n'est supprimé que sur demande confirmée.
pub fn remove(conn: &Connection, id: i64, delete_file: bool) -> Result<()> {
    let d = get(conn, id)?;
    let _ = fs::remove_file(part_path(&d));
    if delete_file && d.status == "done" {
        let _ = fs::remove_file(&d.path);
    }
    conn.execute("DELETE FROM downloads WHERE id=?1", [id])?;
    Ok(())
}
