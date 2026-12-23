//! Opérations fichiers sûres : chemins confinés, empreintes en cache, transactions annulables.
use crate::{anyhow, bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// Normalise un chemin relatif venant d'une source non fiable (archive, profil importé).
/// Refuse les chemins absolus, `..`, les lecteurs, les flux NTFS et les noms réservés Windows.
pub fn safe_rel(rel: &str) -> Result<PathBuf> {
    let rel = rel.replace('\\', "/");
    if rel.starts_with('/') {
        bail!("Chemin absolu refusé : {rel}");
    }
    let mut out = PathBuf::new();
    for part in rel.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
        let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit()));
        if part == ".." || reserved || part.ends_with(' ') || part.ends_with('.') || part.chars().any(|c| "<>:\"|?*".contains(c) || c < ' ') {
            bail!("Chemin dangereux refusé : {rel}");
        }
        out.push(part);
    }
    if out.as_os_str().is_empty() || out.components().any(|c| !matches!(c, Component::Normal(_))) {
        bail!("Chemin invalide : {rel}");
    }
    Ok(out)
}

/// `root/rel`, en refusant toute jonction ou lien qui ferait sortir de `root`.
pub fn safe_join(root: &Path, rel: &str) -> Result<PathBuf> {
    let mut p = root.to_path_buf();
    for c in safe_rel(rel)?.components() {
        p.push(c);
        if fs::symlink_metadata(&p).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
            bail!("Lien ou jonction refusé : {}", p.display());
        }
    }
    Ok(p)
}

pub fn is_within(path: &Path, root: &Path) -> bool {
    match (dunce(path), dunce(root)) {
        (Some(p), Some(r)) => p.starts_with(&r),
        _ => false,
    }
}

fn dunce(p: &Path) -> Option<String> {
    let c = fs::canonicalize(p).ok()?;
    Some(c.to_string_lossy().to_lowercase() + "\\")
}

pub fn mtime(m: &fs::Metadata) -> i64 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn hash_file(path: &Path) -> Result<String> {
    let mut f = fs::File::open(path).with_context(|| format!("Lecture impossible : {}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Empreinte réutilisée tant que taille et date n'ont pas changé.
pub fn hash_cached(conn: &Connection, path: &Path) -> Result<String> {
    let m = fs::metadata(path)?;
    let key = path.to_string_lossy().to_string();
    let hit: Option<String> = conn
        .query_row("SELECT hash FROM file_cache WHERE path=?1 AND size=?2 AND mtime=?3", params![key, m.len() as i64, mtime(&m)], |r| r.get(0))
        .optional()?;
    if let Some(h) = hit {
        return Ok(h);
    }
    let h = hash_file(path)?;
    conn.execute("INSERT OR REPLACE INTO file_cache VALUES(?1,?2,?3,?4)", params![key, m.len() as i64, mtime(&m), h])?;
    Ok(h)
}

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub rel: String,
    pub size: u64,
    pub mtime: i64,
}

/// Fichiers d'un dossier (liens et jonctions ignorés), chemins relatifs avec `/`.
pub fn list_files(root: &Path) -> Vec<Entry> {
    walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let rel = e.path().strip_prefix(root).ok()?.to_string_lossy().replace('\\', "/");
            Some(Entry { rel, size: m.len(), mtime: mtime(&m) })
        })
        .collect()
}

pub fn dir_size(root: &Path) -> u64 {
    list_files(root).iter().map(|e| e.size).sum()
}

pub fn copy_new(from: &Path, to: &Path) -> Result<()> {
    if to.exists() {
        bail!("Écrasement refusé : {}", to.display());
    }
    if let Some(p) = to.parent() {
        fs::create_dir_all(p)?;
    }
    fs::copy(from, to).with_context(|| format!("Copie impossible vers {}", to.display()))?;
    Ok(())
}

/// Déplacement sans écrasement ; copie vérifiée puis suppression entre deux volumes.
pub fn move_new(from: &Path, to: &Path) -> Result<()> {
    if to.exists() {
        bail!("Écrasement refusé : {}", to.display());
    }
    if let Some(p) = to.parent() {
        fs::create_dir_all(p)?;
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to)?;
    if hash_file(from)? != hash_file(to)? {
        let _ = fs::remove_file(to);
        bail!("Copie corrompue : {}", to.display());
    }
    fs::remove_file(from)?;
    Ok(())
}

#[derive(Serialize, Deserialize, Debug)]
enum Undo {
    MoveBack { from: PathBuf, to: PathBuf },
    Remove(PathBuf),
}

/// Suite d'opérations fichiers journalisée sur disque : annulée en cas d'erreur, ou au
/// démarrage suivant si l'application s'est arrêtée au milieu.
pub struct Txn {
    journal: PathBuf,
    trash: PathBuf,
    undo: Vec<Undo>,
    done: bool,
}

impl Txn {
    pub fn begin(data_dir: &Path) -> Result<Self> {
        let journal = data_dir.join("journal.json");
        let trash = data_dir.join("txn-trash");
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&journal)
            .map_err(|_| anyhow!("Une autre opération sur les fichiers est en cours (ou interrompue : redémarrez l'application)."))?;
        std::io::Write::write_all(&mut file, b"[]")?;
        Ok(Self { journal, trash, undo: vec![], done: false })
    }
    fn note(&mut self, u: Undo) -> Result<()> {
        self.undo.push(u);
        let tmp = self.journal.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec(&self.undo)?)?;
        fs::rename(&tmp, &self.journal)?;
        Ok(())
    }
    pub fn copy(&mut self, from: &Path, to: &Path) -> Result<()> {
        if to.exists() {
            bail!("Écrasement refusé : {}", to.display());
        }
        self.note(Undo::Remove(to.into()))?;
        copy_new(from, to)
    }
    pub fn mv(&mut self, from: &Path, to: &Path) -> Result<()> {
        if to.exists() {
            bail!("Écrasement refusé : {}", to.display());
        }
        self.note(Undo::MoveBack { from: to.into(), to: from.into() })?;
        move_new(from, to)
    }
    /// Retrait réversible : le fichier n'est détruit qu'à la validation.
    pub fn delete(&mut self, path: &Path) -> Result<()> {
        let slot = self.trash.join(format!("{}-{}", self.undo.len(), path.file_name().and_then(|n| n.to_str()).unwrap_or("f")));
        let _ = fs::remove_file(&slot);
        self.mv(path, &slot)
    }
    pub fn commit(mut self) {
        self.done = true;
        let _ = fs::remove_file(&self.journal);
        let _ = fs::remove_dir_all(&self.trash);
    }
}

fn rollback(undo: &[Undo]) -> Vec<String> {
    let mut errors = vec![];
    for u in undo.iter().rev() {
        let r = match u {
            Undo::MoveBack { from, to } if from.exists() && !to.exists() => move_new(from, to),
            Undo::Remove(p) if p.exists() => fs::remove_file(p).map_err(Into::into),
            _ => Ok(()),
        };
        if let Err(e) = r {
            errors.push(e.to_string());
        }
    }
    errors
}

impl Drop for Txn {
    fn drop(&mut self) {
        // Le journal reste en place si l'annulation échoue : elle sera retentée au démarrage.
        if !self.done && rollback(&self.undo).is_empty() {
            let _ = fs::remove_file(&self.journal);
        }
    }
}

/// À appeler au démarrage : annule une opération interrompue.
pub fn recover_journal(data_dir: &Path) -> Result<Option<String>> {
    let journal = data_dir.join("journal.json");
    if !journal.exists() {
        return Ok(None);
    }
    let undo: Vec<Undo> = serde_json::from_slice(&fs::read(&journal)?).context("Journal d'opération illisible")?;
    let errors = rollback(&undo);
    if !errors.is_empty() {
        bail!("Annulation incomplète : {}", errors.join(" ; "));
    }
    fs::remove_file(journal)?;
    Ok(Some(format!("Opération interrompue annulée ({} étape(s))", undo.len())))
}

/// Ligne d'un aperçu avant action (mode simulation).
#[derive(Debug, Clone, Serialize)]
pub struct Change {
    pub action: String,
    pub path: String,
    pub note: String,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct Report {
    pub dry_run: bool,
    pub changes: Vec<Change>,
    pub warnings: Vec<String>,
}

impl Report {
    pub fn new(dry_run: bool) -> Self {
        Self { dry_run, ..Default::default() }
    }
    pub fn add(&mut self, action: &str, path: impl AsRef<Path>, note: impl Into<String>) {
        self.changes.push(Change { action: action.into(), path: path.as_ref().display().to_string(), note: note.into() });
    }
}
