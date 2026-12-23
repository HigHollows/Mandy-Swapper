//! Mods : détection de l'existant, installation guidée, activation, désinstallation, conflits.
//! Aucun fichier n'est retiré sans que son empreinte ait été vérifiée.
use super::{archive, builds, builds::Build};
use crate::fsx::{self, Report, Txn};
use crate::{bail, db, Context, Ctx, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mod {
    pub id: i64,
    pub build_id: i64,
    pub name: String,
    pub description: String,
    pub author: String,
    pub version: String,
    pub category: String,
    pub image: String,
    pub source: String,
    pub url: String,
    pub installed_at: i64,
    pub size: i64,
    pub enabled: bool,
    pub managed: bool,
    pub core: bool,
    pub requires: Vec<String>,
    pub incompatible: Vec<String>,
    pub files: Vec<ModFile>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ModFile {
    pub id: i64,
    pub root: String,
    pub rel: String,
    pub hash: String,
    pub size: i64,
    pub backup: Option<String>,
    pub parked: Option<String>,
}

impl ModFile {
    pub fn target(&self) -> Result<PathBuf> {
        fsx::safe_join(Path::new(&self.root), &self.rel)
    }
}

pub fn list(conn: &Connection, build_id: Option<i64>) -> Result<Vec<Mod>> {
    let mut q = conn.prepare(
        "SELECT id,build_id,name,description,author,version,category,image,source,url,installed_at,size,enabled,managed,core,requires,incompatible
         FROM mods WHERE ?1 IS NULL OR build_id=?1 ORDER BY core,name",
    )?;
    let mut mods: Vec<Mod> = q
        .query_map([build_id], |r| {
            Ok(Mod {
                id: r.get(0)?, build_id: r.get(1)?, name: r.get(2)?, description: r.get(3)?, author: r.get(4)?, version: r.get(5)?,
                category: r.get(6)?, image: r.get(7)?, source: r.get(8)?, url: r.get(9)?, installed_at: r.get(10)?, size: r.get(11)?,
                enabled: r.get(12)?, managed: r.get(13)?, core: r.get(14)?,
                requires: serde_json::from_str(&r.get::<_, String>(15)?).unwrap_or_default(),
                incompatible: serde_json::from_str(&r.get::<_, String>(16)?).unwrap_or_default(),
                files: vec![],
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    let mut f = conn.prepare("SELECT id,root,rel,hash,size,backup,parked FROM mod_files WHERE mod_id=?1 ORDER BY rel")?;
    for m in &mut mods {
        m.files = f
            .query_map([m.id], |r| {
                Ok(ModFile { id: r.get(0)?, root: r.get(1)?, rel: r.get(2)?, hash: r.get(3)?, size: r.get(4)?, backup: r.get(5)?, parked: r.get(6)? })
            })?
            .collect::<std::result::Result<_, _>>()?;
    }
    Ok(mods)
}

pub fn get(conn: &Connection, id: i64) -> Result<Mod> {
    let build: i64 = conn.query_row("SELECT build_id FROM mods WHERE id=?1", [id], |r| r.get(0)).context("Mod introuvable")?;
    list(conn, Some(build))?.into_iter().find(|m| m.id == id).context("Mod introuvable")
}

pub fn update_meta(conn: &Connection, m: &Mod) -> Result<()> {
    conn.execute(
        "UPDATE mods SET name=?2,description=?3,author=?4,version=?5,category=?6,image=?7,source=?8,url=?9,requires=?10,incompatible=?11 WHERE id=?1",
        params![m.id, m.name, m.description, m.author, m.version, m.category, m.image, m.source, m.url,
            serde_json::to_string(&m.requires)?, serde_json::to_string(&m.incompatible)?],
    )?;
    Ok(())
}

fn mods_root(b: &Build) -> PathBuf {
    if b.mods_dir.is_empty() { Path::new(&b.runtime_dir).join("mods") } else { PathBuf::from(&b.mods_dir) }
}

// ───────────── Détection des mods déjà présents ─────────────

/// Enregistre l'existant sans toucher au moindre fichier. Retourne le nombre ajouté.
pub fn discover(conn: &Connection, build_id: i64) -> Result<usize> {
    let b = builds::get(conn, build_id)?;
    let rt = PathBuf::from(&b.runtime_dir);
    // Fichiers livrés avec le port (manifeste VISE) : composants, pas des mods utilisateur.
    let bundled: BTreeSet<String> = fs::read_to_string(rt.join(".vise-install-manifest.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v["installed_files"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect()))
        .unwrap_or_default();
    let known: BTreeSet<String> = {
        let mut q = conn.prepare("SELECT lower(f.root||'|'||f.rel) FROM mod_files f JOIN mods m ON m.id=f.mod_id WHERE m.build_id=?1")?;
        let v = q.query_map([build_id], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
        v
    };
    // (nom, catégorie, racine, [(rel, fichier rangé)])
    let mut found: Vec<(String, &str, PathBuf, Vec<(String, Option<PathBuf>)>)> = vec![];
    for (sub, ext, cat) in [("plugins", "asi", "Gameplay"), ("scripts", "luau", "Scripts")] {
        for (dir, disabled) in [(rt.join(sub), false), (rt.join(sub).join(".disabled"), true)] {
            for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case(ext)) {
                    let file = e.file_name().to_string_lossy().to_string();
                    let name = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
                    found.push((name, cat, rt.clone(), vec![(format!("{sub}/{file}"), disabled.then(|| p.clone()))]));
                }
            }
        }
    }
    let mr = mods_root(&b);
    let entries: Vec<String> = fsx::list_files(&mr)
        .into_iter()
        .map(|e| e.rel)
        .filter(|rel| {
            let l = rel.to_lowercase();
            !l.ends_with(".log") && l.rsplit('/').next() != Some("readme.txt")
        })
        .collect();
    let mut groups: BTreeMap<String, Vec<(String, Option<PathBuf>)>> = BTreeMap::new();
    let present: BTreeSet<String> = entries.iter().map(|r| r.to_lowercase()).collect();
    let mut parked = BTreeMap::new();
    let logical: Vec<String> = entries
        .into_iter()
        .map(|rel| match rel.strip_suffix(".disabled") {
            Some(name) if !present.contains(&name.to_lowercase()) => {
                parked.insert(name.to_string(), mr.join(&rel));
                name.to_string()
            }
            _ => rel,
        })
        .collect();
    for (key, rel) in group_loose(&logical) {
        let off = parked.get(&rel).cloned();
        groups.entry(key).or_default().push((rel, off));
    }
    found.extend(groups.into_iter().map(|(k, v)| (k, "Divers", mr.clone(), v)));

    let mut added = 0;
    for (name, cat, root, files) in found {
        let root_s = root.display().to_string();
        if files.iter().any(|(rel, _)| known.contains(&format!("{root_s}|{rel}").to_lowercase())) {
            continue;
        }
        let core = files.iter().all(|(rel, _)| bundled.contains(&rel.to_lowercase()));
        let code = files.iter().filter(|(rel, _)| is_code(rel)).collect::<Vec<_>>();
        let enabled = if code.is_empty() { files.iter().any(|(_, p)| p.is_none()) } else { code.iter().any(|(_, p)| p.is_none()) };
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO mods(build_id,name,category,source,installed_at,enabled,managed,core) VALUES(?1,?2,?3,'Détecté sur le disque',?4,?5,0,?6)",
            params![build_id, name, if core { "Composant du port" } else { cat }, db::now(), enabled, core],
        )?;
        let id = tx.last_insert_rowid();
        let mut total = 0;
        for (rel, parked) in files {
            let real = parked.clone().unwrap_or_else(|| root.join(&rel));
            let size = fs::metadata(&real)?.len() as i64;
            total += size;
            tx.execute(
                "INSERT INTO mod_files(mod_id,root,rel,hash,size,parked) VALUES(?1,?2,?3,?4,?5,?6)",
                params![id, root_s, rel, fsx::hash_cached(&tx, &real)?, size, parked.map(|p| p.display().to_string())],
            )?;
        }
        tx.execute("UPDATE mods SET size=?2 WHERE id=?1", params![id, total])?;
        tx.commit()?;
        added += 1;
    }
    Ok(added)
}

/// Regroupe le contenu d'un dossier `mods` : un dossier = un mod, et les fichiers libres
/// (« X.asi », « X.ini », « X_added.txt ») rejoignent le mod « X ».
pub fn group_loose(rels: &[String]) -> Vec<(String, String)> {
    let stem = |f: &str| f.rsplit_once('.').map_or(f, |(s, _)| s).to_string();
    let top = |rel: &str| -> Option<String> {
        match rel.split('/').collect::<Vec<_>>().as_slice() {
            ["stream", folder, _, ..] => Some(folder.to_string()),
            [folder, _, ..] => Some(folder.to_string()),
            _ => None,
        }
    };
    let mut anchors: Vec<String> = rels.iter().filter_map(|r| top(r)).collect();
    anchors.extend(rels.iter().filter(|r| !r.contains('/') && (r.to_lowercase().ends_with(".asi") || r.to_lowercase().ends_with(".dll"))).map(|r| stem(r)));
    // Le préfixe le plus court gagne : « XArchives.dll » rejoint « X ».
    anchors.sort_by_key(|a| a.len());
    rels.iter()
        .map(|rel| {
            let key = top(rel).unwrap_or_else(|| {
                let s = stem(rel);
                anchors.iter().find(|a| a.len() >= 4 && s.to_lowercase().starts_with(&a.to_lowercase())).cloned().unwrap_or(s)
            });
            (key, rel.clone())
        })
        .collect()
}

// ───────────── État réel sur le disque ─────────────

fn is_code(rel: &str) -> bool {
    matches!(ext(rel).as_str(), "asi" | "dll" | "luau")
}

/// Où un lanceur range un fichier qu'il désactive : `X.disabled`, ou `.disabled/X`.
fn disabled_copy(target: &Path) -> Option<PathBuf> {
    let name = target.file_name()?.to_string_lossy();
    [target.with_file_name(format!("{name}.disabled")), target.parent()?.join(".disabled").join(&*name)].into_iter().find(|p| p.is_file())
}

/// Aligne la base sur ce qui a été activé ou désactivé en dehors de Mandy Swapper.
/// Aucun fichier n'est touché. Retourne le nombre de mods dont l'état a changé.
pub fn sync(conn: &Connection) -> Result<usize> {
    let mut changed = 0;
    for m in list(conn, None)? {
        // Pour chaque fichier : (chemin de la copie désactivée, présent à sa place).
        let mut seen = vec![];
        for f in &m.files {
            let Ok(target) = f.target() else { continue };
            let kept = f.parked.clone().filter(|p| Path::new(p).is_file());
            let off = kept.or_else(|| (!target.is_file()).then(|| disabled_copy(&target)).flatten().map(|p| p.display().to_string()));
            let on = off.is_none() && target.is_file();
            seen.push((f, off, on));
        }
        let has_code = seen.iter().any(|s| is_code(&s.0.rel));
        let deciding: Vec<_> = seen.iter().filter(|s| !has_code || is_code(&s.0.rel)).collect();
        if deciding.is_empty() {
            continue;
        }
        let enabled = if deciding.iter().all(|s| s.1.is_some()) {
            false
        } else if deciding.iter().all(|s| s.2) {
            true
        } else {
            continue;
        };
        let stale = seen.iter().any(|(f, off, _)| f.parked != *off);
        if enabled == m.enabled && !stale {
            continue;
        }
        let tx = conn.unchecked_transaction()?;
        for (f, off, _) in &seen {
            tx.execute("UPDATE mod_files SET parked=?2 WHERE id=?1", params![f.id, off])?;
        }
        if enabled != m.enabled {
            tx.execute("UPDATE mods SET enabled=?2 WHERE id=?1", params![m.id, enabled])?;
            let what = if enabled { "Mod activé" } else { "Mod désactivé" };
            db::log(&tx, if enabled { "mod_enabled" } else { "mod_disabled" }, &format!("{what} : {} (hors de Mandy Swapper)", m.name), Some(m.build_id))?;
            changed += 1;
        }
        tx.commit()?;
    }
    Ok(changed)
}

// ───────────── Installation ─────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanFile {
    /// Nom dans l'archive (ou chemin relatif de la source).
    pub source: String,
    /// `runtime`, `mods`, `game`, ou vide si aucune destination reconnue.
    pub root: String,
    pub dest: String,
}

#[derive(Debug, Serialize)]
pub struct Plan {
    pub files: Vec<PlanFile>,
    pub recognized: bool,
    pub warnings: Vec<String>,
}

const STREAM_EXT: &[&str] = &["yft", "ydr", "ytd", "ycd", "ydd", "ybn", "ymap", "ytyp", "ymt", "zft", "zdr", "ztd", "zcd", "zdd", "zbn", "zmap", "ztyp", "zmt"];
const DOC_EXT: &[&str] = &["txt", "md", "png", "jpg", "jpeg", "url", "pdf"];
const RUNNABLE: &[&str] = &["exe", "cmd", "bat", "ps1", "vbs", "msi", "lnk", "reg", "scr", "com", "js"];

fn ext(name: &str) -> String {
    Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Propose une destination par fichier. Rien n'est deviné quand la structure est inconnue.
pub fn plan(names: &[String]) -> Plan {
    let mut warnings = vec![];
    if names.iter().any(|n| RUNNABLE.contains(&ext(n).as_str())) {
        warnings.push("L'archive contient des programmes ou scripts d'installation. Mandy Swapper ne les exécute pas et ne les copie pas. Pour un mod qui a son propre installateur, créez un snapshot avant de le lancer vous-même, puis comparez.".into());
    }
    let files: Vec<PlanFile> = names
        .iter()
        .map(|n| {
            let parts: Vec<&str> = n.split('/').collect();
            let anchor = parts.iter().position(|p| matches!(p.to_lowercase().as_str(), "plugins" | "scripts" | "mods" | "shader-replace"));
            let e = ext(n);
            let file = parts.last().copied().unwrap_or("");
            let (root, dest) = if RUNNABLE.contains(&e.as_str()) {
                ("", String::new())
            } else if let Some(i) = anchor.filter(|i| *i + 1 < parts.len()) {
                if parts[i].eq_ignore_ascii_case("mods") {
                    ("mods", parts[i + 1..].join("/"))
                } else {
                    ("runtime", format!("{}/{}", parts[i].to_lowercase(), parts[i + 1..].join("/")))
                }
            } else if e == "asi" {
                ("runtime", format!("plugins/{file}"))
            } else if e == "luau" {
                ("runtime", format!("scripts/{file}"))
            } else if STREAM_EXT.contains(&e.as_str()) {
                ("mods", format!("stream/{file}"))
            } else {
                ("", String::new())
            };
            PlanFile { source: n.clone(), root: root.into(), dest }
        })
        .collect();
    let recognized = files.iter().any(|f| !f.root.is_empty())
        && files.iter().all(|f| !f.root.is_empty() || f.source == "mandy-mod.json" || DOC_EXT.contains(&ext(&f.source).as_str()) || RUNNABLE.contains(&ext(&f.source).as_str()));
    if !recognized {
        warnings.push("Structure non reconnue en totalité : vérifiez la destination de chaque fichier.".into());
    }
    Plan { files, recognized, warnings }
}

/// Aperçu d'une archive, d'un fichier isolé ou d'un dossier.
pub fn preview(source: &Path) -> Result<Plan> {
    let names = if source.is_dir() {
        fsx::list_files(source).into_iter().map(|e| e.rel).collect()
    } else if matches!(ext(&source.to_string_lossy()).as_str(), "zip" | "rar" | "7z") {
        archive::list(source)?.into_iter().map(|i| i.name).collect()
    } else {
        vec![source.file_name().context("Fichier invalide")?.to_string_lossy().to_string()]
    };
    Ok(plan(&names))
}

#[derive(Debug, Deserialize)]
pub struct InstallRequest {
    pub build_id: i64,
    pub source: String,
    pub meta: Mod,
    pub files: Vec<PlanFile>,
    /// Confirmation explicite pour écrire dans le dossier du jeu partagé.
    #[serde(default)]
    pub allow_game: bool,
}

pub fn install(ctx: &Ctx, conn: &Connection, req: &InstallRequest, dry: bool) -> Result<Report> {
    let b = builds::get(conn, req.build_id)?;
    let chosen: Vec<&PlanFile> = req.files.iter().filter(|f| !f.root.is_empty() && !f.dest.is_empty()).collect();
    if chosen.is_empty() {
        bail!("Aucun fichier sélectionné.");
    }
    if req.meta.name.trim().is_empty() {
        bail!("Le nom du mod est obligatoire.");
    }
    let mut report = Report::new(dry);
    let mut targets = vec![];
    let mut seen = BTreeSet::new();
    let owners = list(conn, Some(b.id))?;
    for f in &chosen {
        if RUNNABLE.contains(&ext(&f.dest).as_str()) {
            bail!("Installation d'un programme ou script refusée : {}", f.dest);
        }
        let root = match f.root.as_str() {
            "runtime" => PathBuf::from(&b.runtime_dir),
            "mods" => mods_root(&b),
            "game" if req.allow_game && !b.game_dir.is_empty() => PathBuf::from(&b.game_dir),
            "game" => bail!("L'écriture dans le dossier du jeu doit être confirmée explicitement."),
            other => bail!("Destination inconnue : {other}"),
        };
        let to = fsx::safe_join(&root, &f.dest)?;
        if !seen.insert(to.to_string_lossy().to_lowercase()) {
            bail!("Deux fichiers visent la même destination : {}", to.display());
        }
        let rel = f.dest.replace('\\', "/");
        let owner = owners.iter().find(|m| m.enabled && m.files.iter().any(|x| super::process::same_path(&x.root, &root.to_string_lossy()) && x.rel.eq_ignore_ascii_case(&rel)));
        match owner {
            Some(o) => report.add("remplacer", &to, format!("fichier du mod « {} » (sauvegardé)", o.name)),
            None if to.exists() => report.add("remplacer", &to, "fichier existant sauvegardé"),
            None => report.add("ajouter", &to, ""),
        }
        targets.push((f, root, rel, to));
    }
    if targets.iter().any(|t| t.0.root == "game") {
        report.warnings.push("Le dossier du jeu est partagé : ce mod affectera toutes les builds qui l'utilisent.".into());
    }
    if dry {
        return Ok(report);
    }
    builds::ensure_stopped(&b)?;

    let source = Path::new(&req.source);
    let staging = ctx.data_dir.join("staging");
    let _ = fs::remove_dir_all(&staging);
    let base = if source.is_dir() {
        source.to_path_buf()
    } else if matches!(ext(&req.source).as_str(), "zip" | "rar" | "7z") {
        archive::extract(source, &staging)?;
        staging.clone()
    } else {
        source.parent().context("Source invalide")?.to_path_buf()
    };

    let tx = conn.unchecked_transaction()?;
    let m = &req.meta;
    tx.execute(
        "INSERT INTO mods(build_id,name,description,author,version,category,image,source,url,installed_at,requires,incompatible)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
        params![b.id, m.name.trim(), m.description, m.author, m.version, if m.category.is_empty() { "Divers" } else { &m.category },
            m.image, req.source, m.url, db::now(), serde_json::to_string(&m.requires)?, serde_json::to_string(&m.incompatible)?],
    )?;
    let id = tx.last_insert_rowid();
    let backups = ctx.data_dir.join("mod-backups").join(format!("{id}-{}", db::now()));
    let mut files = Txn::begin(&ctx.data_dir)?;
    let mut total = 0;
    for (n, (f, root, rel, to)) in targets.iter().enumerate() {
        let from = fsx::safe_join(&base, &f.source)?;
        let mut backup = None;
        if to.exists() {
            let slot = backups.join(n.to_string());
            files.mv(to, &slot)?;
            backup = Some(slot.display().to_string());
        }
        files.copy(&from, to)?;
        let size = fs::metadata(to)?.len() as i64;
        total += size;
        tx.execute(
            "INSERT INTO mod_files(mod_id,root,rel,hash,size,backup) VALUES(?1,?2,?3,?4,?5,?6)",
            params![id, root.display().to_string(), rel, fsx::hash_file(to)?, size, backup],
        )?;
    }
    tx.execute("UPDATE mods SET size=?2 WHERE id=?1", params![id, total])?;
    db::log(&tx, "mod_installed", &format!("Mod installé : {} ({})", m.name, b.name), Some(b.id))?;
    tx.commit()?;
    files.commit();
    let _ = fs::remove_dir_all(&staging);
    Ok(report)
}

// ───────────── Activation / désactivation / désinstallation ─────────────

/// Un mod installé plus tard et toujours actif qui recouvre les mêmes fichiers.
fn covering<'a>(all: &'a [Mod], m: &Mod) -> Option<&'a Mod> {
    all.iter().find(|o| {
        o.id > m.id && o.enabled && o.files.iter().any(|x| m.files.iter().any(|y| x.root.eq_ignore_ascii_case(&y.root) && x.rel.eq_ignore_ascii_case(&y.rel)))
    })
}

fn park_path(ctx: &Ctx, m: &Mod, f: &ModFile, n: usize) -> Result<PathBuf> {
    let target = f.target()?;
    // Convention native VISE : un plugin désactivé va dans plugins/.disabled.
    if f.rel.to_lowercase().starts_with("plugins/") && f.rel.matches('/').count() == 1 && f.rel.to_lowercase().ends_with(".asi") {
        let native = target.parent().context("chemin")?.join(".disabled").join(target.file_name().context("chemin")?);
        if !native.exists() {
            return Ok(native);
        }
    }
    Ok(ctx.data_dir.join("parked").join(m.id.to_string()).join(format!("{n}-{}", target.file_name().context("chemin")?.to_string_lossy())))
}

/// Bascule plusieurs mods dans une seule transaction : tout réussit ou rien ne change.
pub fn set_enabled(ctx: &Ctx, conn: &Connection, changes: &[(i64, bool)], dry: bool) -> Result<Report> {
    let mut report = Report::new(dry);
    if changes.is_empty() {
        return Ok(report);
    }
    let build_id = get(conn, changes[0].0)?.build_id;
    let b = builds::get(conn, build_id)?;
    if !dry {
        builds::ensure_stopped(&b)?;
    }
    let mut txn = if dry { None } else { Some(Txn::begin(&ctx.data_dir)?) };
    let tx = conn.unchecked_transaction()?;
    // Désactivations d'abord (les plus récentes en premier), puis activations par ancienneté.
    let mut ordered = changes.to_vec();
    ordered.sort_by_key(|(id, on)| (*on, if *on { *id } else { -*id }));
    let mut planned_off = BTreeSet::new();
    for (id, enable) in ordered {
        let mut all = list(&tx, Some(build_id))?;
        for m in all.iter_mut().filter(|m| planned_off.contains(&m.id)) {
            m.enabled = false;
        }
        let m = all.iter().find(|m| m.id == id).context("Mod d'une autre build")?.clone();
        if m.enabled == enable {
            continue;
        }
        if !enable {
            planned_off.insert(id);
            if let Some(o) = covering(&all, &m) {
                bail!("« {} » est recouvert par « {} » : désactivez d'abord ce dernier.", m.name, o.name);
            }
        }
        for (n, f) in m.files.iter().enumerate() {
            let target = f.target()?;
            if enable {
                // Fichier resté en place (réglages d'un mod désactivé par son lanceur).
                if f.parked.is_none() && target.is_file() {
                    continue;
                }
                let parked = f.parked.clone().map(PathBuf::from).with_context(|| format!("Copie rangée inconnue pour {}", f.rel))?;
                if !parked.is_file() || fsx::hash_file(&parked)? != f.hash {
                    bail!("La copie désactivée de {} est absente ou modifiée.", f.rel);
                }
                let mut backup = None;
                if target.exists() {
                    let slot = ctx.data_dir.join("mod-backups").join(format!("{id}-{}", db::now())).join(n.to_string());
                    report.add("sauvegarder", &target, "fichier présent à cet emplacement");
                    if let Some(t) = txn.as_mut() {
                        t.mv(&target, &slot)?;
                    }
                    backup = Some(slot.display().to_string());
                }
                report.add("activer", &target, &m.name);
                if let Some(t) = txn.as_mut() {
                    t.mv(&parked, &target)?;
                    tx.execute("UPDATE mod_files SET parked=NULL, backup=?2 WHERE id=?1", params![f.id, backup])?;
                }
            } else {
                if !target.is_file() {
                    report.warnings.push(format!("Déjà absent : {}", target.display()));
                    continue;
                }
                let hash = fsx::hash_file(&target)?;
                if hash != f.hash {
                    // Un mod détecté peut réécrire ses propres réglages : le ranger tel quel ne perd rien.
                    // Un mod installé ici a un état de référence à respecter.
                    if m.managed || f.backup.is_some() {
                        bail!("{} a été modifié en dehors de Mandy Swapper : désactivation annulée pour le préserver.", target.display());
                    }
                    if txn.is_some() {
                        tx.execute("UPDATE mod_files SET hash=?2, size=?3 WHERE id=?1", params![f.id, hash, fs::metadata(&target)?.len() as i64])?;
                    }
                }
                let parked = park_path(ctx, &m, f, n)?;
                report.add("désactiver", &target, format!("rangé dans {}", parked.display()));
                if let Some(t) = txn.as_mut() {
                    t.mv(&target, &parked)?;
                }
                if let Some(bk) = &f.backup {
                    report.add("restaurer", &target, "fichier d'origine");
                    if let Some(t) = txn.as_mut() {
                        t.mv(Path::new(bk), &target)?;
                    }
                }
                if txn.is_some() {
                    tx.execute("UPDATE mod_files SET parked=?2, backup=NULL WHERE id=?1", params![f.id, parked.display().to_string()])?;
                }
            }
        }
        if txn.is_some() {
            tx.execute("UPDATE mods SET enabled=?2 WHERE id=?1", params![id, enable])?;
            db::log(&tx, if enable { "mod_enabled" } else { "mod_disabled" }, &format!("{} : {}", if enable { "Mod activé" } else { "Mod désactivé" }, m.name), Some(build_id))?;
        }
    }
    if let Some(t) = txn {
        tx.commit()?;
        t.commit();
    }
    Ok(report)
}

pub fn uninstall(ctx: &Ctx, conn: &Connection, id: i64, dry: bool) -> Result<Report> {
    let m = get(conn, id)?;
    let b = builds::get(conn, m.build_id)?;
    let all = list(conn, Some(b.id))?;
    if m.core {
        bail!("« {} » est un composant du port : désactivez-le plutôt que de le supprimer.", m.name);
    }
    if m.enabled {
        if let Some(o) = covering(&all, &m) {
            bail!("« {} » est recouvert par « {} » : désinstallez d'abord ce dernier.", m.name, o.name);
        }
    }
    let mut report = Report::new(dry);
    if !m.managed {
        report.warnings.push("Ce mod n'a pas été installé par Mandy Swapper : ses fichiers seront déplacés dans la corbeille de l'application, pas détruits.".into());
    }
    if !dry {
        builds::ensure_stopped(&b)?;
    }
    let mut txn = if dry { None } else { Some(Txn::begin(&ctx.data_dir)?) };
    let trash = ctx.data_dir.join("trash").join(format!("mod-{id}-{}", db::now()));
    for (n, f) in m.files.iter().enumerate() {
        let target = f.target()?;
        // Un mod détecté désactivé peut avoir gardé des fichiers en place.
        let current = match &f.parked {
            Some(p) if !m.enabled => Some(PathBuf::from(p)),
            None if !m.enabled && m.managed => None,
            _ => Some(target.clone()),
        };
        let Some(current) = current.filter(|p| p.is_file()) else {
            report.warnings.push(format!("Déjà absent : {}", target.display()));
            continue;
        };
        if fsx::hash_file(&current)? != f.hash {
            report.warnings.push(format!("Conservé car modifié depuis l'installation : {}", current.display()));
            continue;
        }
        report.add("retirer", &current, if m.managed { "" } else { "vers la corbeille" });
        if let Some(t) = txn.as_mut() {
            if m.managed {
                t.delete(&current)?;
            } else {
                t.mv(&current, &trash.join(format!("{n}-{}", current.file_name().context("chemin")?.to_string_lossy())))?;
            }
        }
        if m.enabled {
            if let Some(bk) = &f.backup {
                report.add("restaurer", &target, "fichier d'origine");
                if let Some(t) = txn.as_mut() {
                    t.mv(Path::new(bk), &target)?;
                }
            }
        }
    }
    if let Some(t) = txn {
        conn.execute("DELETE FROM mods WHERE id=?1", [id])?;
        db::log(conn, "mod_removed", &format!("Mod supprimé : {}", m.name), Some(b.id))?;
        t.commit();
    }
    Ok(report)
}

// ───────────── Conflits ─────────────

#[derive(Debug, Serialize)]
pub struct Conflict {
    pub build_id: i64,
    pub kind: String,
    pub detail: String,
    pub mods: Vec<String>,
    pub solution: String,
}

pub fn conflicts(conn: &Connection) -> Result<Vec<Conflict>> {
    let all = list(conn, None)?;
    let mut out = vec![];
    let mut paths: BTreeMap<(i64, String), Vec<&Mod>> = BTreeMap::new();
    for m in all.iter().filter(|m| m.enabled) {
        for f in &m.files {
            paths.entry((m.build_id, format!("{}\\{}", f.root, f.rel).to_lowercase())).or_default().push(m);
        }
    }
    for ((build_id, path), mods) in paths.into_iter().filter(|(_, v)| v.len() > 1) {
        out.push(Conflict {
            build_id, kind: "same_path".into(), detail: path, mods: mods.iter().map(|m| m.name.clone()).collect(),
            solution: "Le mod installé en dernier l'emporte. Désactivez-le pour revenir au précédent.".into(),
        });
    }
    for m in all.iter().filter(|m| m.enabled) {
        let find = |n: &str| all.iter().find(|o| o.build_id == m.build_id && o.enabled && o.name.eq_ignore_ascii_case(n));
        for dep in m.requires.iter().filter(|d| find(d).is_none()) {
            out.push(Conflict { build_id: m.build_id, kind: "missing_dependency".into(), detail: dep.clone(), mods: vec![m.name.clone()], solution: format!("Installez ou activez « {dep} ».") });
        }
        for bad in m.incompatible.iter().filter(|d| find(d).is_some()) {
            out.push(Conflict { build_id: m.build_id, kind: "incompatible".into(), detail: bad.clone(), mods: vec![m.name.clone(), bad.clone()], solution: "Désactivez l'un des deux mods.".into() });
        }
        for f in &m.files {
            let Ok(t) = f.target() else { continue };
            let meta = fs::metadata(&t);
            if meta.is_err() {
                out.push(Conflict { build_id: m.build_id, kind: "missing_file".into(), detail: t.display().to_string(), mods: vec![m.name.clone()], solution: "Réinstallez le mod.".into() });
            } else if meta.is_ok_and(|x| x.len() as i64 != f.size) {
                out.push(Conflict { build_id: m.build_id, kind: "modified_file".into(), detail: t.display().to_string(), mods: vec![m.name.clone()], solution: "Fichier modifié hors de l'application ; il sera préservé.".into() });
            }
        }
    }
    Ok(out)
}

// ───────────── Actions groupées, historique et liste exportable ─────────────

/// Désinstalle plusieurs mods, chacun dans sa propre opération réversible.
pub fn uninstall_many(ctx: &Ctx, conn: &Connection, ids: &[i64], dry: bool) -> Result<Report> {
    let mut report = Report::new(dry);
    // Les plus récents d'abord : ils peuvent recouvrir les plus anciens.
    let mut ordered = ids.to_vec();
    ordered.sort_by_key(|id| -id);
    for (done, id) in ordered.iter().enumerate() {
        let one = uninstall(ctx, conn, *id, dry).with_context(|| format!("{done} mod(s) désinstallé(s), arrêt sur le suivant"))?;
        report.changes.extend(one.changes);
        report.warnings.extend(one.warnings);
    }
    Ok(report)
}

pub fn history(conn: &Connection, id: i64) -> Result<Vec<(i64, String)>> {
    let m = get(conn, id)?;
    let mut q = conn.prepare("SELECT ts,message FROM history WHERE build_id=?1 AND kind LIKE 'mod_%' ORDER BY ts DESC, id DESC")?;
    let rows = q.query_map([m.build_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?.collect::<std::result::Result<Vec<_>, _>>()?;
    let (end, middle) = (format!(": {}", m.name), format!(": {} (", m.name));
    Ok(rows.into_iter().filter(|(_, s)| s.ends_with(&end) || s.contains(&middle)).take(50).collect())
}

#[derive(Debug, Serialize, Deserialize)]
struct ListEntry {
    name: String,
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    category: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    requires: Vec<String>,
    #[serde(default)]
    incompatible: Vec<String>,
    #[serde(default)]
    files: Vec<String>,
}

/// Liste des mods d'une build en JSON : noms, états et métadonnées, sans aucun fichier du mod.
pub fn export_list(conn: &Connection, build_id: i64) -> Result<String> {
    let entries: Vec<ListEntry> = list(conn, Some(build_id))?.into_iter().filter(|m| !m.core).map(|m| ListEntry {
        name: m.name, enabled: m.enabled, category: m.category, version: m.version, author: m.author, description: m.description,
        url: m.url, requires: m.requires, incompatible: m.incompatible, files: m.files.into_iter().map(|f| f.rel).collect(),
    }).collect();
    Ok(serde_json::to_string_pretty(&serde_json::json!({ "format": "mandy-mods-1", "mods": entries }))?)
}

/// Applique une liste aux mods déjà présents (même nom) : métadonnées renseignées et état activé.
/// Rien n'est installé : les mods absents sont seulement signalés.
pub fn import_list(ctx: &Ctx, conn: &Connection, build_id: i64, text: &str, dry: bool) -> Result<Report> {
    let value: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).context("Fichier illisible.")?;
    if value["format"] != "mandy-mods-1" {
        bail!("Ce fichier n'est pas une liste de mods Mandy Swapper.");
    }
    let entries: Vec<ListEntry> = serde_json::from_value(value["mods"].clone())?;
    let current = list(conn, Some(build_id))?;
    let mut changes = vec![];
    let mut missing = vec![];
    let mut metadata = vec![];
    for e in entries {
        let Some(m) = current.iter().find(|m| !m.core && m.name.eq_ignore_ascii_case(&e.name)) else {
            missing.push(e.name);
            continue;
        };
        if m.enabled != e.enabled {
            changes.push((m.id, e.enabled));
        }
        let pick = |new: String, old: &str| if new.is_empty() { old.to_string() } else { new };
        let mut next = m.clone();
        next.version = pick(e.version, &m.version);
        next.author = pick(e.author, &m.author);
        next.description = pick(e.description, &m.description);
        next.url = pick(e.url, &m.url);
        next.category = pick(e.category, &m.category);
        if !e.requires.is_empty() {
            next.requires = e.requires;
        }
        if !e.incompatible.is_empty() {
            next.incompatible = e.incompatible;
        }
        metadata.push(next);
    }
    let mut report = set_enabled(ctx, conn, &changes, dry)?;
    if !missing.is_empty() {
        report.warnings.push(format!("Absents de cette build, ignorés : {}", missing.join(", ")));
    }
    if !dry {
        for m in &metadata {
            conn.execute("INSERT OR IGNORE INTO categories VALUES(?1)", [&m.category])?;
            update_meta(conn, m)?;
        }
    }
    Ok(report)
}
