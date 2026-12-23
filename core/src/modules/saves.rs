//! Sauvegardes : archives ZIP indépendantes, jamais écrasées. Restaurer crée d'abord un filet.
use super::builds::{self, Build};
use crate::fsx::{self, Report, Txn};
use crate::{bail, db, Context, Ctx, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct Save {
    pub id: i64,
    pub build_id: i64,
    pub build_name: String,
    pub profile_id: Option<i64>,
    pub name: String,
    pub file: String,
    pub size: i64,
    pub reason: String,
    pub created: i64,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    /// Emplacements d'origine, dans l'ordre des dossiers `0/`, `1/`… de l'archive.
    roots: Vec<String>,
}

/// Journaux, caches et vidages mémoire ne sont pas des sauvegardes.
fn is_noise(rel: &str) -> bool {
    let l = rel.to_lowercase();
    l.split('/').any(|p| matches!(p, "temp" | "cache" | "logs" | "webview")) || l.ends_with(".dmp") || l.ends_with(".log") || l.ends_with(".owner")
}

fn files_of(root: &Path) -> Vec<(String, PathBuf)> {
    if root.is_file() {
        let name = root.file_name().unwrap_or_default().to_string_lossy().to_string();
        return vec![(name, root.to_path_buf())];
    }
    fsx::list_files(root).into_iter().filter(|e| !is_noise(&e.rel)).map(|e| (e.rel.clone(), root.join(&e.rel))).collect()
}

pub fn list(conn: &Connection) -> Result<Vec<Save>> {
    let mut q = conn.prepare(
        "SELECT s.id,s.build_id,b.name,s.profile_id,s.name,s.file,s.size,s.reason,s.created FROM saves s JOIN builds b ON b.id=s.build_id ORDER BY s.created DESC,s.id DESC",
    )?;
    let v = q
        .query_map([], |r| {
            Ok(Save { id: r.get(0)?, build_id: r.get(1)?, build_name: r.get(2)?, profile_id: r.get(3)?, name: r.get(4)?, file: r.get(5)?, size: r.get(6)?, reason: r.get(7)?, created: r.get(8)? })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(v)
}

fn get(conn: &Connection, id: i64) -> Result<Save> {
    list(conn)?.into_iter().find(|s| s.id == id).context("Sauvegarde introuvable")
}

fn register(conn: &Connection, b: &Build, name: &str, file: &Path, reason: &str) -> Result<i64> {
    conn.execute(
        "INSERT INTO saves(build_id,profile_id,name,file,size,sha256,reason,created) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        params![b.id, b.active_profile_id, name, file.display().to_string(), fs::metadata(file)?.len() as i64, fsx::hash_file(file)?, reason, db::now()],
    )?;
    Ok(conn.last_insert_rowid())
}

fn free_name(dir: &Path, stem: &str) -> PathBuf {
    (0..).map(|n| dir.join(if n == 0 { format!("{stem}.zip") } else { format!("{stem}-{n}.zip") })).find(|p| !p.exists()).unwrap()
}

pub fn create(ctx: &Ctx, conn: &Connection, build_id: i64, name: &str, reason: &str) -> Result<i64> {
    let b = builds::get(conn, build_id)?;
    let roots: Vec<&String> = b.save_paths.iter().filter(|p| Path::new(p).exists()).collect();
    if roots.is_empty() {
        bail!("Aucun emplacement de sauvegarde existant pour {}. Définissez-le dans la fiche de la build.", b.name);
    }
    let dir = ctx.dir(conn, "saves_dir", "saves")?.join(b.id.to_string());
    fs::create_dir_all(&dir)?;
    let file = free_name(&dir, &chrono::Local::now().format("%Y%m%d-%H%M%S").to_string());
    let part = file.with_extension("part");
    let result = (|| -> Result<()> {
        let mut z = zip::ZipWriter::new(fs::File::create(&part)?);
        let opts = zip::write::SimpleFileOptions::default().large_file(true);
        z.start_file("manifest.json", opts)?;
        z.write_all(&serde_json::to_vec(&Manifest { roots: roots.iter().map(|s| s.to_string()).collect() })?)?;
        for (i, root) in roots.iter().enumerate() {
            for (rel, path) in files_of(Path::new(root)) {
                z.start_file(format!("{i}/{rel}"), opts)?;
                std::io::copy(&mut fs::File::open(&path).with_context(|| format!("Lecture impossible : {}", path.display()))?, &mut z)?;
            }
        }
        z.finish()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result?;
    fs::rename(&part, &file)?;
    let name = if name.trim().is_empty() { format!("{} — {}", b.name, chrono::Local::now().format("%d/%m/%Y %H:%M")) } else { name.trim().into() };
    let id = register(conn, &b, &name, &file, reason)?;
    db::log(conn, "save_created", &format!("Sauvegarde créée : {name}"), Some(b.id))?;
    Ok(id)
}

fn read_archive(file: &Path) -> Result<(Manifest, zip::ZipArchive<fs::File>)> {
    let mut z = zip::ZipArchive::new(fs::File::open(file)?)?;
    let mut s = String::new();
    z.by_name("manifest.json").context("Ce ZIP n'est pas une sauvegarde Mandy Swapper.")?.read_to_string(&mut s)?;
    Ok((serde_json::from_str(&s)?, z))
}

/// Affiche (dry) ou applique la restauration, vers les emplacements actuels de la build.
pub fn restore(ctx: &Ctx, conn: &Connection, id: i64, dry: bool) -> Result<Report> {
    let s = get(conn, id)?;
    let b = builds::get(conn, s.build_id)?;
    let stored: String = conn.query_row("SELECT sha256 FROM saves WHERE id=?1", [id], |r| r.get(0))?;
    if fsx::hash_file(Path::new(&s.file))? != stored {
        bail!("L'archive de sauvegarde a été altérée : restauration refusée.");
    }
    let (manifest, mut z) = read_archive(Path::new(&s.file))?;
    // Seuls les emplacements déclarés pour la build sont autorisés : l'archive ne choisit pas la destination.
    let roots: Vec<PathBuf> = manifest
        .roots
        .iter()
        .enumerate()
        .map(|(i, r)| {
            b.save_paths.iter().find(|p| p.eq_ignore_ascii_case(r)).or_else(|| b.save_paths.get(i)).map(PathBuf::from)
                .context("Emplacement de sauvegarde non déclaré pour cette build.")
        })
        .collect::<Result<_>>()?;
    let mut wanted: BTreeMap<String, (usize, PathBuf)> = BTreeMap::new();
    for i in 0..z.len() {
        let f = z.by_index(i)?;
        let Some((root, rel)) = f.name().split_once('/') else { continue };
        let root: usize = root.parse().context("Archive invalide")?;
        let base = roots.get(root).context("Archive invalide")?;
        let to = if base.is_file() { base.clone() } else { fsx::safe_join(base, rel)? };
        wanted.insert(to.to_string_lossy().to_lowercase(), (i, to));
    }
    let mut report = Report::new(dry);
    let mut remove = vec![];
    for root in &roots {
        for (_, p) in files_of(root) {
            if !wanted.contains_key(&p.to_string_lossy().to_lowercase()) {
                report.add("retirer", &p, "absent de la sauvegarde (présent dans le filet)");
                remove.push(p);
            }
        }
    }
    for (_, to) in wanted.values() {
        report.add(if to.exists() { "remplacer" } else { "ajouter" }, to, "");
    }
    if dry {
        return Ok(report);
    }
    builds::ensure_stopped(&b)?;
    if roots.iter().any(|r| r.exists()) {
        create(ctx, conn, b.id, &format!("Avant restauration de « {} »", s.name), "avant restauration")?;
    }
    let staging = ctx.data_dir.join("restore-staging");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)?;
    let mut txn = Txn::begin(&ctx.data_dir)?;
    for p in remove {
        txn.delete(&p)?;
    }
    for (i, to) in wanted.values() {
        let tmp = staging.join(i.to_string());
        std::io::copy(&mut z.by_index(*i)?, &mut fs::File::create(&tmp)?)?;
        if to.exists() {
            txn.delete(to)?;
        }
        txn.copy(&tmp, to)?;
    }
    txn.commit();
    let _ = fs::remove_dir_all(&staging);
    db::log(conn, "save_restored", &format!("Sauvegarde restaurée : {}", s.name), Some(b.id))?;
    Ok(report)
}

pub fn rename(conn: &Connection, id: i64, name: &str) -> Result<()> {
    if name.trim().is_empty() {
        bail!("Nom vide.");
    }
    conn.execute("UPDATE saves SET name=?2 WHERE id=?1", params![id, name.trim()])?;
    Ok(())
}

/// Suppression confirmée par l'interface.
pub fn remove(conn: &Connection, id: i64) -> Result<()> {
    let s = get(conn, id)?;
    match fs::remove_file(&s.file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    conn.execute("DELETE FROM saves WHERE id=?1", [id])?;
    db::log(conn, "save_removed", &format!("Sauvegarde supprimée : {}", s.name), Some(s.build_id))
}

pub fn export(conn: &Connection, id: i64, dest: &Path) -> Result<()> {
    fsx::copy_new(Path::new(&get(conn, id)?.file), dest)
}

pub fn import(ctx: &Ctx, conn: &Connection, build_id: i64, source: &Path) -> Result<i64> {
    let b = builds::get(conn, build_id)?;
    read_archive(source)?;
    let dir = ctx.dir(conn, "saves_dir", "saves")?.join(b.id.to_string());
    let file = free_name(&dir, &format!("import-{}", db::now()));
    fsx::copy_new(source, &file)?;
    let name = source.file_stem().unwrap_or_default().to_string_lossy().to_string();
    register(conn, &b, &name, &file, "importée")
}

/// Sauvegardes automatiques dues (fréquence en heures, 0 = désactivées).
pub fn auto_due(ctx: &Ctx, conn: &Connection) -> Result<usize> {
    let hours: i64 = db::setting(conn, "auto_save_hours")?.and_then(|v| v.parse().ok()).unwrap_or(0);
    if hours <= 0 {
        return Ok(0);
    }
    let mut n = 0;
    for b in builds::list(conn)? {
        let last: i64 = conn.query_row("SELECT COALESCE(MAX(created),0) FROM saves WHERE build_id=?1 AND reason='automatique'", [b.id], |r| r.get(0))?;
        if db::now() - last >= hours * 3600 && b.save_paths.iter().any(|p| Path::new(p).exists()) {
            create(ctx, conn, b.id, "", "automatique")?;
            n += 1;
        }
    }
    Ok(n)
}
