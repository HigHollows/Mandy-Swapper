//! Builds (runtimes de ports) et leurs données de jeu : références, comparaison, clonage.
//! Supprimer une build ne supprime jamais ses fichiers.
use super::{process, scanner::Runtime};
use crate::fsx::{self, Entry, Report};
use crate::{bail, db, Context, Ctx, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Build {
    pub id: i64,
    pub name: String,
    pub port: String,
    pub runtime_dir: String,
    pub game_dir: String,
    pub launch_exe: String,
    pub engine_exe: String,
    pub args: Vec<String>,
    pub work_dir: String,
    pub env: BTreeMap<String, String>,
    pub config_paths: Vec<String>,
    pub save_paths: Vec<String>,
    pub mods_dir: String,
    pub image: String,
    pub version: String,
    pub confidence: u8,
    pub active_profile_id: Option<i64>,
    // Calculés à la lecture.
    pub game_version: String,
    pub profile_name: String,
    pub playtime: i64,
    pub last_played: Option<i64>,
    pub mods_total: i64,
    pub mods_enabled: i64,
    pub status: String,
}

const SELECT: &str = "SELECT b.id,b.name,b.port,b.runtime_dir,COALESCE(i.path,''),b.launch_exe,b.engine_exe,b.args,b.work_dir,b.env,
 b.config_paths,b.save_paths,b.mods_dir,b.image,b.version,b.confidence,b.active_profile_id,COALESCE(i.version,''),COALESCE(p.name,''),
 (SELECT COALESCE(SUM(MAX(0,COALESCE(end,heartbeat)-start)),0) FROM sessions s WHERE s.build_id=b.id),
 (SELECT MAX(start) FROM sessions s WHERE s.build_id=b.id),
 (SELECT COUNT(*) FROM mods m WHERE m.build_id=b.id AND m.core=0),
 (SELECT COUNT(*) FROM mods m WHERE m.build_id=b.id AND m.core=0 AND m.enabled=1)
 FROM builds b LEFT JOIN installs i ON i.id=b.install_id LEFT JOIN profiles p ON p.id=b.active_profile_id";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Build> {
    let j = |i: usize| -> rusqlite::Result<String> { r.get(i) };
    let mut b = Build {
        id: r.get(0)?, name: j(1)?, port: j(2)?, runtime_dir: j(3)?, game_dir: j(4)?, launch_exe: j(5)?, engine_exe: j(6)?,
        args: serde_json::from_str(&j(7)?).unwrap_or_default(), work_dir: j(8)?, env: serde_json::from_str(&j(9)?).unwrap_or_default(),
        config_paths: serde_json::from_str(&j(10)?).unwrap_or_default(), save_paths: serde_json::from_str(&j(11)?).unwrap_or_default(),
        mods_dir: j(12)?, image: j(13)?, version: j(14)?, confidence: r.get(15)?, active_profile_id: r.get(16)?, game_version: j(17)?,
        profile_name: j(18)?, playtime: r.get(19)?, last_played: r.get(20)?, mods_total: r.get(21)?, mods_enabled: r.get(22)?, status: String::new(),
    };
    b.status = if !Path::new(&b.launch_exe).is_file() || !Path::new(&b.engine_exe).is_file() {
        "missing".into()
    } else if b.game_dir.is_empty() || !Path::new(&b.game_dir).is_dir() {
        "no_game".into()
    } else {
        "ready".into()
    };
    Ok(b)
}

pub fn list(conn: &Connection) -> Result<Vec<Build>> {
    let mut q = conn.prepare(&format!("{SELECT} ORDER BY b.name"))?;
    let v = q.query_map([], row)?.collect::<std::result::Result<_, _>>()?;
    Ok(v)
}

pub fn get(conn: &Connection, id: i64) -> Result<Build> {
    conn.query_row(&format!("{SELECT} WHERE b.id=?1"), [id], row).optional()?.context("Build introuvable")
}

fn install_id(conn: &Connection, dir: &str) -> Result<Option<i64>> {
    if dir.trim().is_empty() {
        return Ok(None);
    }
    if !Path::new(dir).is_dir() {
        bail!("Dossier du jeu introuvable : {dir}");
    }
    let name = Path::new(dir).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    conn.execute(
        "INSERT OR IGNORE INTO installs(path,name,version) VALUES(?1,?2,?3)",
        params![dir, name, super::scanner::find_version(&name).unwrap_or_default()],
    )?;
    Ok(Some(conn.query_row("SELECT id FROM installs WHERE path=?1", [dir], |r| r.get(0))?))
}

/// Création (id = 0) ou mise à jour d'une référence.
pub fn save(conn: &Connection, b: &Build) -> Result<i64> {
    if b.name.trim().is_empty() {
        bail!("Le nom est obligatoire.");
    }
    if !Path::new(&b.runtime_dir).is_dir() {
        bail!("Dossier de la build introuvable : {}", b.runtime_dir);
    }
    for exe in [&b.launch_exe, &b.engine_exe] {
        let p = Path::new(exe);
        if !p.is_file() || p.extension().map_or(true, |e| !e.eq_ignore_ascii_case("exe")) {
            bail!("Exécutable invalide : {exe}");
        }
    }
    let install = install_id(conn, &b.game_dir)?;
    let work = if b.work_dir.is_empty() { &b.runtime_dir } else { &b.work_dir };

    let values = params![
        b.name.trim(), b.port, b.runtime_dir, install, b.launch_exe, b.engine_exe, serde_json::to_string(&b.args)?, work, serde_json::to_string(&b.env)?,
        serde_json::to_string(&b.config_paths)?, serde_json::to_string(&b.save_paths)?, b.mods_dir, b.image, b.version, b.confidence
    ];
    if b.id == 0 {
        conn.execute(
            "INSERT INTO builds(name,port,runtime_dir,install_id,launch_exe,engine_exe,args,work_dir,env,config_paths,save_paths,mods_dir,image,version,confidence)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
            values,
        )
        .context("Cette build est déjà référencée.")?;
        let id = conn.last_insert_rowid();
        db::log(conn, "build_added", &format!("Build ajoutée : {}", b.name), Some(id))?;
        Ok(id)
    } else {
        // Un exécutable remplacé redemande une confirmation au prochain lancement.
        conn.execute("UPDATE builds SET trusted_hash=NULL WHERE id=?1 AND launch_exe<>?2", params![b.id, b.launch_exe])?;
        let mut all: Vec<&dyn rusqlite::ToSql> = values.to_vec();
        all.push(&b.id);
        conn.execute(
            "UPDATE builds SET name=?1,port=?2,runtime_dir=?3,install_id=?4,launch_exe=?5,engine_exe=?6,args=?7,work_dir=?8,env=?9,
             config_paths=?10,save_paths=?11,mods_dir=?12,image=?13,version=?14,confidence=?15 WHERE id=?16",
            all.as_slice(),
        )?;
        Ok(b.id)
    }
}

pub fn from_runtime(r: &Runtime) -> Build {
    let exists = |p: PathBuf| p.is_file().then(|| p.display().to_string());
    let rt = Path::new(&r.path);
    let mut config: Vec<String> = ["vise.ini", "ViceHook.ini", "plugins/vise-menu-settings.json"].iter().filter_map(|f| exists(rt.join(f))).collect();
    if let Some(data) = Path::new(&r.data_dir).parent() {
        config.extend(["launcher-config.json", "bindings.ini"].iter().filter_map(|f| exists(data.join(f))));
    }
    Build {
        name: r.name.clone(),
        port: r.name.clone(),
        runtime_dir: r.path.clone(),
        game_dir: r.game_dir.clone(),
        launch_exe: r.launch_exe.clone(),
        engine_exe: r.engine_exe.clone(),
        config_paths: config,
        save_paths: if r.data_dir.is_empty() { vec![] } else { vec![r.data_dir.clone()] },
        mods_dir: r.mods_dir.clone(),
        version: r.version.clone(),
        confidence: r.confidence,
        ..Default::default()
    }
}

/// Retire la référence uniquement. Les sessions restent dans l'historique.
pub fn remove(conn: &Connection, id: i64) -> Result<()> {
    let b = get(conn, id)?;
    conn.execute("UPDATE sessions SET end=MAX(start,heartbeat), status='closed' WHERE build_id=?1 AND end IS NULL", [id])?;
    conn.execute("DELETE FROM builds WHERE id=?1", [id])?;
    db::log(conn, "build_removed", &format!("Référence retirée : {} (fichiers conservés)", b.name), None)
}

pub fn ensure_stopped(b: &Build) -> Result<()> {
    process::ensure_stopped(&[&b.engine_exe, &b.launch_exe])
}

#[derive(Debug, Serialize)]
pub struct Diff {
    pub rel: String,
    pub kind: String,
    pub size_a: Option<u64>,
    pub size_b: Option<u64>,
    pub mtime_a: Option<i64>,
    pub mtime_b: Option<i64>,
}

#[derive(Debug, Serialize, Default)]
pub struct Comparison {
    pub only_a: usize,
    pub only_b: usize,
    pub same: usize,
    pub different: usize,
    pub date_only: usize,
    pub diffs: Vec<Diff>,
}

/// Une différence n'est pas une erreur : elle est seulement décrite.
/// `hashes` compare aussi le contenu des fichiers de même taille (jusqu'à 256 Mo).
pub fn compare(conn: &Connection, a: &Path, b: &Path, hashes: bool) -> Result<Comparison> {
    if !a.is_dir() || !b.is_dir() {
        bail!("Les deux dossiers doivent exister.");
    }
    let map = |p: &Path| -> BTreeMap<String, Entry> { fsx::list_files(p).into_iter().map(|e| (e.rel.to_lowercase(), e)).collect() };
    let (ma, mb) = (map(a), map(b));
    let mut c = Comparison::default();
    for key in ma.keys().chain(mb.keys()).collect::<BTreeSet<_>>() {
        let (x, y) = (ma.get(key), mb.get(key));
        let kind = match (x, y) {
            (Some(x), Some(y)) => {
                let content = x.size != y.size
                    || (hashes && x.size <= 256 << 20 && fsx::hash_cached(conn, &a.join(&x.rel))? != fsx::hash_cached(conn, &b.join(&y.rel))?);
                if content {
                    c.different += 1;
                    "content"
                } else if (x.mtime - y.mtime).abs() > 2 {
                    c.date_only += 1;
                    "date"
                } else {
                    c.same += 1;
                    continue;
                }
            }
            (Some(_), None) => {
                c.only_a += 1;
                "only_a"
            }
            _ => {
                c.only_b += 1;
                "only_b"
            }
        };
        if c.diffs.len() < 3000 {
            c.diffs.push(Diff {
                rel: x.or(y).unwrap().rel.clone(), kind: kind.into(),
                size_a: x.map(|e| e.size), size_b: y.map(|e| e.size), mtime_a: x.map(|e| e.mtime), mtime_b: y.map(|e| e.mtime),
            });
        }
    }
    Ok(c)
}

#[derive(Debug, Serialize)]
pub struct TopEntry {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
}

pub fn top_entries(dir: &Path) -> Result<Vec<TopEntry>> {
    let mut out: Vec<TopEntry> = std::fs::read_dir(dir)?
        .flatten()
        .filter_map(|e| {
            let t = e.file_type().ok()?;
            if t.is_symlink() {
                return None;
            }
            let size = if t.is_dir() { fsx::dir_size(&e.path()) } else { e.metadata().ok()?.len() };
            Some(TopEntry { name: e.file_name().to_string_lossy().to_string(), size, is_dir: t.is_dir() })
        })
        .collect();
    out.sort_by(|a, b| b.size.cmp(&a.size));
    Ok(out)
}

pub fn free_space(path: &Path) -> Option<u64> {
    let p = path.ancestors().find(|p| p.exists())?;
    let p = p.to_string_lossy().to_lowercase();
    sysinfo::Disks::new_with_refreshed_list()
        .iter()
        .filter(|d| p.starts_with(&d.mount_point().to_string_lossy().to_lowercase()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space())
}

/// Copie le runtime vers un dossier neuf. La source n'est que lue.
pub fn clone(ctx: &Ctx, conn: &Connection, id: i64, dest: &Path, items: &[String], name: &str, dry: bool) -> Result<Report> {
    let src = get(conn, id)?;
    let from = Path::new(&src.runtime_dir);
    if dest.exists() && std::fs::read_dir(dest)?.next().is_some() {
        bail!("Le dossier de destination doit être vide ou inexistant.");
    }
    let mut r = Report::new(dry);
    let mut total = 0;
    let mut files = vec![];
    for e in fsx::list_files(from) {
        let top = e.rel.split('/').next().unwrap_or("");
        if items.iter().any(|i| i.eq_ignore_ascii_case(top)) {
            total += e.size;
            files.push(e);
        }
    }
    let exe_tops = [&src.launch_exe, &src.engine_exe].map(|x| Path::new(x).strip_prefix(from).ok().map(|p| p.to_string_lossy().to_string()));
    for t in exe_tops.iter().flatten() {
        if !files.iter().any(|f| f.rel.eq_ignore_ascii_case(&t.replace('\\', "/"))) {
            bail!("Les exécutables doivent faire partie de la sélection.");
        }
    }
    let parent = dest.parent().context("Destination invalide")?;
    if fsx::is_within(parent, from) {
        bail!("La destination ne peut pas être dans la source.");
    }
    r.add("copier", dest, format!("{} fichiers, {:.1} Mo", files.len(), total as f64 / 1048576.0));
    match free_space(dest) {
        Some(free) if free < total + (256 << 20) => bail!("Espace disque insuffisant."),
        None => r.warnings.push("Espace libre non vérifiable.".into()),
        _ => {}
    }
    r.warnings.push("Le dossier du jeu reste partagé avec la build d'origine ; les sauvegardes ne sont pas copiées.".into());
    if dry {
        return Ok(r);
    }
    ensure_stopped(&src)?;
    let created = !dest.exists();
    let result = (|| -> Result<()> {
        for f in &files {
            let to = fsx::safe_join(dest, &f.rel)?;
            fsx::copy_new(&from.join(&f.rel), &to)?;
            if fsx::hash_file(&from.join(&f.rel))? != fsx::hash_file(&to)? {
                bail!("Vérification échouée : {}", f.rel);
            }
        }
        Ok(())
    })();
    if let Err(e) = result {
        if created {
            let _ = std::fs::remove_dir_all(dest); // dossier créé par cette opération
        }
        return Err(e);
    }
    let moved = |p: &str| match Path::new(p).strip_prefix(from) {
        Ok(rel) => dest.join(rel).display().to_string(),
        Err(_) => p.to_string(),
    };
    let copy = Build {
        id: 0,
        name: name.to_string(),
        runtime_dir: dest.display().to_string(),
        launch_exe: moved(&src.launch_exe),
        engine_exe: moved(&src.engine_exe),
        work_dir: moved(&src.work_dir),
        mods_dir: moved(&src.mods_dir),
        config_paths: src.config_paths.iter().map(|p| moved(p)).collect(),
        save_paths: vec![],
        ..src.clone()
    };
    save(conn, &copy)?;
    db::log(conn, "build_cloned", &format!("{} clonée vers {}", src.name, dest.display()), Some(id))?;
    let _ = ctx;
    Ok(r)
}
