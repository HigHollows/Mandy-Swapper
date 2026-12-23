//! Snapshots différentiels : un manifeste par état, contenus dédupliqués par empreinte.
//! Les gros fichiers (données du jeu) sont décrits mais pas dupliqués.
use super::{builds, mods};
use crate::fsx::{self, Report, Txn};
use crate::{bail, db, Context, Ctx, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Taille maximale d'un fichier dont le contenu est conservé.
pub const STORE_LIMIT: u64 = 64 << 20;

#[derive(Debug, Serialize)]
pub struct Snapshot {
    pub id: i64,
    pub build_id: i64,
    pub build_name: String,
    pub name: String,
    pub reason: String,
    pub created: i64,
    pub profile_name: String,
    pub include_game: bool,
    pub files: i64,
    pub size: i64,
    pub stored: i64,
}

#[derive(Debug, Serialize)]
pub struct Delta {
    pub root: String,
    pub rel: String,
    /// `added`, `removed`, `modified`.
    pub kind: String,
    pub restorable: bool,
}

pub fn list(conn: &Connection) -> Result<Vec<Snapshot>> {
    let mut q = conn.prepare(
        "SELECT s.id,s.build_id,b.name,s.name,s.reason,s.created,s.profile_name,s.include_game,COUNT(f.rel),COALESCE(SUM(f.size),0),COALESCE(SUM(f.stored),0)
         FROM snapshots s JOIN builds b ON b.id=s.build_id LEFT JOIN snapshot_files f ON f.snapshot_id=s.id GROUP BY s.id ORDER BY s.id DESC",
    )?;
    let v = q
        .query_map([], |r| {
            Ok(Snapshot { id: r.get(0)?, build_id: r.get(1)?, build_name: r.get(2)?, name: r.get(3)?, reason: r.get(4)?, created: r.get(5)?,
                profile_name: r.get(6)?, include_game: r.get(7)?, files: r.get(8)?, size: r.get(9)?, stored: r.get(10)? })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(v)
}

fn object(store: &Path, hash: &str) -> PathBuf {
    store.join(&hash[..2]).join(hash)
}

fn roots(b: &builds::Build, include_game: bool) -> Vec<String> {
    let mut v = vec![b.runtime_dir.clone()];
    if !b.mods_dir.is_empty() && !fsx::is_within(Path::new(&b.mods_dir), Path::new(&b.runtime_dir)) && Path::new(&b.mods_dir).is_dir() {
        v.push(b.mods_dir.clone());
    }
    if include_game && !b.game_dir.is_empty() {
        v.push(b.game_dir.clone());
    }
    v
}

fn volatile(rel: &str) -> bool {
    let l = rel.to_lowercase();
    l.ends_with(".log") || l.ends_with(".lock") || l.ends_with(".status.json")
}

pub fn create(ctx: &Ctx, conn: &Connection, build_id: i64, name: &str, reason: &str, include_game: bool) -> Result<i64> {
    let b = builds::get(conn, build_id)?;
    let store = ctx.dir(conn, "snapshots_dir", "snapshots")?;
    let states: Vec<(String, bool)> = mods::list(conn, Some(build_id))?.into_iter().map(|m| (m.name, m.enabled)).collect();
    let tx = conn.unchecked_transaction()?;
    let name = if name.trim().is_empty() { format!("{} — {}", b.name, chrono::Local::now().format("%d/%m/%Y %H:%M")) } else { name.trim().to_string() };
    tx.execute("INSERT INTO snapshots(build_id,name,reason,created,profile_name,mods,include_game) VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![build_id, name, reason, db::now(), b.profile_name, serde_json::to_string(&states)?, include_game])?;
    let id = tx.last_insert_rowid();
    for root in roots(&b, include_game) {
        for e in fsx::list_files(Path::new(&root)) {
            if volatile(&e.rel) {
                continue;
            }
            let path = Path::new(&root).join(&e.rel);
            let (mut hash, mut stored) = (None, false);
            if e.size <= STORE_LIMIT {
                let h = fsx::hash_cached(&tx, &path)?;
                let o = object(&store, &h);
                if !o.exists() {
                    fs::create_dir_all(o.parent().context("chemin")?)?;
                    let part = o.with_extension("part");
                    fs::copy(&path, &part)?;
                    if fsx::hash_file(&part)? != h {
                        bail!("{} a changé pendant la capture.", path.display());
                    }
                    fs::rename(part, &o)?;
                }
                hash = Some(h);
                stored = true;
            }
            tx.execute("INSERT INTO snapshot_files VALUES(?1,?2,?3,?4,?5,?6,?7)", params![id, root, e.rel, e.size as i64, e.mtime, hash, stored])?;
        }
    }
    db::log(&tx, "snapshot_created", &format!("Snapshot créé : {name}"), Some(build_id))?;
    tx.commit()?;
    Ok(id)
}

struct Row {
    size: i64,
    mtime: i64,
    hash: Option<String>,
    stored: bool,
}

fn rows(conn: &Connection, id: i64) -> Result<(i64, bool, BTreeMap<(String, String), Row>)> {
    let (build, game): (i64, bool) = conn
        .query_row("SELECT build_id,include_game FROM snapshots WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .context("Snapshot introuvable")?;
    let mut q = conn.prepare("SELECT root,rel,size,mtime,hash,stored FROM snapshot_files WHERE snapshot_id=?1")?;
    let v = q
        .query_map([id], |r| Ok(((r.get(0)?, r.get(1)?), Row { size: r.get(2)?, mtime: r.get(3)?, hash: r.get(4)?, stored: r.get(5)? })))?
        .collect::<std::result::Result<_, _>>()?;
    Ok((build, game, v))
}

pub fn compare(conn: &Connection, id: i64) -> Result<Vec<Delta>> {
    let (build, game, mut old) = rows(conn, id)?;
    let b = builds::get(conn, build)?;
    let mut out = vec![];
    for root in roots(&b, game) {
        for e in fsx::list_files(Path::new(&root)) {
            if volatile(&e.rel) {
                continue;
            }
            match old.remove(&(root.clone(), e.rel.clone())) {
                None => out.push(Delta { root: root.clone(), rel: e.rel, kind: "added".into(), restorable: true }),
                Some(r) => {
                    let changed = r.size != e.size as i64
                        || (r.mtime != e.mtime
                            && match &r.hash {
                                Some(h) => *h != fsx::hash_cached(conn, &Path::new(&root).join(&e.rel))?,
                                None => true,
                            });
                    if changed {
                        out.push(Delta { root: root.clone(), rel: e.rel, kind: "modified".into(), restorable: r.stored });
                    }
                }
            }
        }
    }
    out.extend(old.into_iter().map(|((root, rel), r)| Delta { root, rel, kind: "removed".into(), restorable: r.stored }));
    Ok(out)
}

/// Restaure les fichiers modifiés ou disparus. Les fichiers ajoutés depuis ne sont
/// déplacés (corbeille de l'application) que si `remove_added` est demandé.
pub fn restore(ctx: &Ctx, conn: &Connection, id: i64, remove_added: bool, dry: bool) -> Result<Report> {
    let deltas = compare(conn, id)?;
    let (build, game, old) = rows(conn, id)?;
    let b = builds::get(conn, build)?;
    let store = ctx.dir(conn, "snapshots_dir", "snapshots")?;
    let mut report = Report::new(dry);
    let mut todo = vec![];
    for d in deltas {
        let path = fsx::safe_join(Path::new(&d.root), &d.rel)?;
        match d.kind.as_str() {
            "added" if remove_added => report.add("retirer", &path, "vers la corbeille"),
            "added" => continue,
            _ if d.restorable => report.add("restaurer", &path, ""),
            _ => {
                report.warnings.push(format!("Non restaurable (fichier volumineux, contenu non conservé) : {}", path.display()));
                continue;
            }
        }
        todo.push((d, path));
    }
    if dry || todo.is_empty() {
        return Ok(report);
    }
    builds::ensure_stopped(&b)?;
    create(ctx, conn, build, "Avant restauration", "avant restauration", game)?;
    let trash = ctx.data_dir.join("trash").join(format!("snapshot-{id}-{}", db::now()));
    let mut txn = Txn::begin(&ctx.data_dir)?;
    for (n, (d, path)) in todo.into_iter().enumerate() {
        if d.kind == "added" {
            txn.mv(&path, &trash.join(format!("{n}-{}", path.file_name().context("chemin")?.to_string_lossy())))?;
            continue;
        }
        let hash = old[&(d.root, d.rel)].hash.clone().context("empreinte absente")?;
        let source = object(&store, &hash);
        if fsx::hash_file(&source)? != hash {
            bail!("Objet de snapshot corrompu : restauration annulée.");
        }
        if path.exists() {
            txn.delete(&path)?;
        }
        txn.copy(&source, &path)?;
    }
    txn.commit();
    db::log(conn, "snapshot_restored", &format!("Snapshot restauré (#{id}) sur {}", b.name), Some(build))?;
    Ok(report)
}

pub fn remove(ctx: &Ctx, conn: &Connection, id: i64) -> Result<()> {
    let store = ctx.dir(conn, "snapshots_dir", "snapshots")?;
    conn.execute("DELETE FROM snapshots WHERE id=?1", [id])?;
    // Ramasse-miettes : seuls les objets plus référencés sont supprimés.
    let mut q = conn.prepare("SELECT DISTINCT hash FROM snapshot_files WHERE stored=1")?;
    let used: std::collections::BTreeSet<String> = q.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
    for e in fsx::list_files(&store) {
        let name = e.rel.rsplit('/').next().unwrap_or("");
        if name.len() == 64 && !used.contains(name) {
            let _ = fs::remove_file(store.join(&e.rel));
        }
    }
    Ok(())
}
