//! Atelier de mods : chaque projet est un dossier ordinaire. Rien d'un projet n'est exécuté.
use super::archive;
use crate::fsx;
use crate::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const MANIFEST: &str = "mandy-mod.json";
const MAX_TEXT: u64 = 2 << 20;
const MAX_FILES: usize = 5_000;
const MAX_TOTAL: u64 = 512 << 20;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub url: String,
    pub requires: Vec<String>,
    pub incompatible: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Request {
    List,
    Create { name: String, author: String, script: bool },
    Import { source: String },
    Project { project: String },
    Manifest { project: String, manifest: Manifest },
    Read { project: String, path: String },
    Write { project: String, path: String, content: String, expected: String },
    NewFile { project: String, path: String },
    Rename { project: String, from: String, to: String },
    Delete { project: String, path: String },
    Version { project: String, label: String },
    /// Compare un fichier à sa copie dans une version, ou à un autre fichier du projet.
    Diff { project: String, path: String, version: Option<String>, other: Option<String> },
    Restore { project: String, version: String },
    Package { project: String, dest: String },
    GitInit { project: String },
    GitCommit { project: String, message: String },
}

/// Dossiers internes : jamais listés, modifiés, importés ni empaquetés.
fn internal(part: &str) -> bool {
    let p = part.to_ascii_lowercase();
    p == ".git" || p == ".mandy" || p.starts_with("git~") || p.starts_with("mandy~")
}

fn project_dir(root: &Path, project: &str) -> Result<PathBuf> {
    let rel = fsx::safe_rel(project)?;
    if rel.components().count() != 1 || project.starts_with('.') {
        bail!("Projet invalide.");
    }
    let dir = fsx::safe_join(root, project)?;
    if !dir.join(MANIFEST).is_file() {
        bail!("Projet introuvable.");
    }
    Ok(dir)
}

fn file_path(dir: &Path, path: &str) -> Result<PathBuf> {
    if fsx::safe_rel(path)?.components().any(|c| internal(&c.as_os_str().to_string_lossy())) {
        bail!("Ce dossier est réservé.");
    }
    fsx::safe_join(dir, path)
}

fn files(dir: &Path) -> Vec<fsx::Entry> {
    let mut list: Vec<_> = fsx::list_files(dir).into_iter().filter(|e| !e.rel.split('/').any(internal)).collect();
    list.sort_by(|a, b| a.rel.to_lowercase().cmp(&b.rel.to_lowercase()));
    list
}

fn manifest(dir: &Path) -> Result<Manifest> {
    let text = fs::read_to_string(dir.join(MANIFEST))?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).context("mandy-mod.json illisible")
}

fn save_manifest(dir: &Path, m: &Manifest) -> Result<()> {
    if m.name.trim().is_empty() {
        bail!("Le nom du mod est obligatoire.");
    }
    fs::write(dir.join(MANIFEST), serde_json::to_string_pretty(m)?)?;
    Ok(())
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn log(dir: &Path, message: &str) -> Result<()> {
    fs::create_dir_all(dir.join(".mandy"))?;
    let mut f = fs::OpenOptions::new().create(true).append(true).open(dir.join(".mandy/history.jsonl"))?;
    writeln!(f, "{}", json!({"ts": now() / 1000, "message": message}))?;
    Ok(())
}

/// Crée un dossier libre à partir du nom du mod.
fn new_folder(root: &Path, name: &str) -> Result<(String, PathBuf)> {
    let base: String = name.chars().map(|c| if c.is_alphanumeric() || " _-".contains(c) { c } else { '-' }).take(60).collect();
    let base = base.trim().to_string();
    if base.is_empty() {
        bail!("Le nom du mod est obligatoire.");
    }
    fs::create_dir_all(root)?;
    for n in 1..100 {
        let id = if n == 1 { base.clone() } else { format!("{base} {n}") };
        let dir = root.join(fsx::safe_rel(&id)?);
        if !dir.exists() {
            fs::create_dir(&dir)?;
            return Ok((id, dir));
        }
    }
    bail!("Trop de projets portent ce nom.")
}

fn create(root: &Path, name: &str, author: &str, script: bool) -> Result<String> {
    let (id, dir) = new_folder(root, name)?;
    save_manifest(&dir, &Manifest { name: name.trim().into(), version: "0.1.0".into(), author: author.trim().into(), ..Default::default() })?;
    fs::write(dir.join("README.md"), format!("# {}\n", name.trim()))?;
    if script {
        fs::create_dir(dir.join("scripts"))?;
        // Aucune interface de modding n'est supposée : le fichier ne contient qu'un commentaire.
        fs::write(dir.join("scripts").join(format!("{}.luau", id.replace(' ', "_"))), "-- Votre script. Consultez la documentation de votre portage pour les fonctions disponibles.\n")?;
    }
    log(&dir, "Projet créé")?;
    Ok(id)
}

/// Copie un dossier ou une archive dans un nouveau projet. La source n'est pas modifiée.
fn import(root: &Path, source: &Path) -> Result<String> {
    let staging = root.join(".staging");
    let _ = fs::remove_dir_all(&staging);
    let mut base = if source.is_dir() {
        source.to_path_buf()
    } else {
        archive::extract(source, &staging)?;
        staging.clone()
    };
    if fsx::is_within(root, &base) {
        bail!("Ce dossier contient l'atelier lui-même.");
    }
    // Une archive contient souvent un unique dossier racine.
    let top: Vec<_> = fs::read_dir(&base)?.flatten().collect();
    if let [only] = top.as_slice() {
        if only.file_type()?.is_dir() {
            base = only.path();
        }
    }
    let found = files(&base);
    if found.len() > MAX_FILES || found.iter().map(|e| e.size).sum::<u64>() > MAX_TOTAL {
        bail!("Projet trop volumineux pour l'atelier.");
    }
    let mut m = manifest(&base).unwrap_or_default();
    if m.name.trim().is_empty() {
        m.name = source.file_stem().unwrap_or_default().to_string_lossy().into();
    }
    let (id, dir) = new_folder(root, &m.name)?;
    for e in found {
        fsx::copy_new(&fsx::safe_join(&base, &e.rel)?, &fsx::safe_join(&dir, &e.rel)?)?;
    }
    save_manifest(&dir, &m)?;
    log(&dir, &format!("Importé depuis {}", source.display()))?;
    let _ = fs::remove_dir_all(&staging);
    Ok(id)
}

fn read(dir: &Path, path: &str) -> Result<Value> {
    let p = file_path(dir, path)?;
    let size = fs::metadata(&p)?.len();
    let text = (size <= MAX_TEXT).then(|| fs::read(&p)).transpose()?.filter(|b| !b.contains(&0)).and_then(|b| String::from_utf8(b).ok());
    Ok(json!({"text": text, "size": size, "sha256": fsx::hash_file(&p)?}))
}

/// `expected` est l'empreinte lue à l'ouverture : un changement fait ailleurs n'est jamais écrasé.
fn write(dir: &Path, path: &str, content: &str, expected: &str) -> Result<String> {
    let p = file_path(dir, path)?;
    if fsx::hash_file(&p)? != expected {
        bail!("Ce fichier a été modifié en dehors de l'atelier : rouvrez-le.");
    }
    if content.len() as u64 > MAX_TEXT {
        bail!("Fichier trop volumineux.");
    }
    // L'éditeur rend des fins de ligne « \n » : on conserve celles du fichier.
    let crlf = fs::read(&p)?.windows(2).any(|w| w == b"\r\n");
    let text = content.replace("\r\n", "\n");
    let text = if crlf { text.replace('\n', "\r\n") } else { text };
    fs::create_dir_all(dir.join(".mandy"))?;
    let tmp = dir.join(".mandy/write.tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, &p)?;
    if path.eq_ignore_ascii_case(MANIFEST) {
        manifest(dir)?;
    }
    log(dir, &format!("Modifié : {path}"))?;
    fsx::hash_file(&p)
}

/// Retrait réversible : le fichier part dans `.mandy/trash`.
fn trash(dir: &Path, path: &str) -> Result<()> {
    if path.eq_ignore_ascii_case(MANIFEST) {
        bail!("Le manifeste fait partie du projet.");
    }
    fsx::move_new(&file_path(dir, path)?, &dir.join(".mandy/trash").join(now().to_string()).join(fsx::safe_rel(path)?))
}

fn zip_to(dest: &Path, dir: &Path, manifest_text: Option<&str>) -> Result<usize> {
    let mut zip = zip::ZipWriter::new(fs::File::create(dest)?);
    let options = zip::write::SimpleFileOptions::default();
    let mut count = 0;
    for e in files(dir) {
        zip.start_file(e.rel.as_str(), options)?;
        match manifest_text.filter(|_| e.rel == MANIFEST) {
            Some(text) => zip.write_all(text.as_bytes())?,
            None => {
                std::io::copy(&mut fs::File::open(fsx::safe_join(dir, &e.rel)?)?, &mut zip)?;
            }
        }
        count += 1;
    }
    zip.finish()?;
    Ok(count)
}

fn version_create(dir: &Path, label: &str) -> Result<String> {
    let id = now().to_string();
    let store = dir.join(".mandy/versions");
    fs::create_dir_all(&store)?;
    let count = zip_to(&store.join(format!("{id}.zip")), dir, None)?;
    let m = manifest(dir)?;
    fs::write(store.join(format!("{id}.json")), json!({"id": id, "version": m.version, "label": label.trim(), "created": now() / 1000, "files": count}).to_string())?;
    log(dir, &format!("Version enregistrée : {} {}", m.version, label.trim()))?;
    Ok(id)
}

fn versions(dir: &Path) -> Vec<Value> {
    let mut list: Vec<Value> = fs::read_dir(dir.join(".mandy/versions"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_str(&fs::read_to_string(e.path()).ok()?).ok())
        .collect();
    list.sort_by(|a, b| b["id"].as_str().cmp(&a["id"].as_str()));
    list
}

fn open_version(dir: &Path, id: &str) -> Result<zip::ZipArchive<fs::File>> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        bail!("Version invalide.");
    }
    Ok(zip::ZipArchive::new(fs::File::open(dir.join(".mandy/versions").join(format!("{id}.zip"))).context("Version introuvable")?)?)
}

fn text_of(bytes: Vec<u8>) -> Result<String> {
    if bytes.len() as u64 > MAX_TEXT || bytes.contains(&0) {
        bail!("Seuls les fichiers texte peuvent être comparés.");
    }
    String::from_utf8(bytes).context("Seuls les fichiers texte peuvent être comparés.")
}

fn diff(dir: &Path, path: &str, version: Option<&str>, other: Option<&str>) -> Result<Vec<Value>> {
    let current = text_of(fs::read(file_path(dir, path)?)?)?;
    let old = match (version, other) {
        (Some(v), _) => {
            let mut bytes = vec![];
            if let Ok(mut f) = open_version(dir, v)?.by_name(path) {
                (&mut f).take(MAX_TEXT + 1).read_to_end(&mut bytes)?;
            }
            text_of(bytes)?
        }
        (None, Some(o)) => text_of(fs::read(file_path(dir, o)?)?)?,
        _ => bail!("Rien à comparer."),
    };
    Ok(similar::TextDiff::from_lines(&old.replace("\r\n", "\n"), &current.replace("\r\n", "\n"))
        .iter_all_changes()
        .take(20_000)
        .map(|c| {
            let tag = match c.tag() {
                similar::ChangeTag::Insert => "+",
                similar::ChangeTag::Delete => "-",
                similar::ChangeTag::Equal => " ",
            };
            json!({"tag": tag, "text": c.value().trim_end_matches('\n')})
        })
        .collect())
}

/// Revient à une version, après avoir enregistré l'état actuel.
fn restore(dir: &Path, id: &str) -> Result<()> {
    let mut zip = open_version(dir, id)?;
    let names: Vec<String> = zip.file_names().map(str::to_string).collect();
    for n in &names {
        file_path(dir, n)?;
    }
    version_create(dir, "avant restauration")?;
    for e in files(dir) {
        if !names.contains(&e.rel) && e.rel != MANIFEST {
            trash(dir, &e.rel)?;
        }
    }
    for n in &names {
        let to = file_path(dir, n)?;
        fs::create_dir_all(to.parent().context("chemin")?)?;
        std::io::copy(&mut zip.by_name(n)?, &mut fs::File::create(to)?)?;
    }
    log(dir, "Version restaurée")
}

/// Archive installable : les fichiers du projet et un manifeste avec leurs empreintes.
fn package(dir: &Path, dest: &Path) -> Result<usize> {
    if !dest.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")) {
        bail!("Le paquet doit être un fichier .zip.");
    }
    if dest.parent().is_some_and(|p| fsx::is_within(p, dir)) {
        bail!("Enregistrez le paquet en dehors du projet.");
    }
    let mut m = serde_json::to_value(manifest(dir)?)?;
    let mut listed = vec![];
    for e in files(dir).into_iter().filter(|e| e.rel != MANIFEST) {
        listed.push(json!({"path": e.rel, "size": e.size, "sha256": fsx::hash_file(&fsx::safe_join(dir, &e.rel)?)?}));
    }
    m["files"] = listed.into();
    let count = zip_to(dest, dir, Some(&serde_json::to_string_pretty(&m)?))?;
    log(dir, &format!("Paquet créé : {}", dest.display()))?;
    Ok(count)
}

// ───────────── Git ─────────────

/// Commandes fixes, sans shell. Les crochets et le moniteur de fichiers d'un dépôt sont désactivés.
fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "core.hooksPath=NUL", "-c", "core.fsmonitor=false", "-c", "core.quotepath=false"])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .creation_flags(0x0800_0000)
        .output()
        .context("Git n'est pas installé.")?;
    if !out.status.success() {
        bail!("Git : {}", String::from_utf8_lossy(if out.stderr.is_empty() { &out.stdout } else { &out.stderr }).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn git_state(dir: &Path) -> Value {
    let lines = |r: Result<String>| r.map(|s| s.lines().map(str::to_string).collect::<Vec<_>>()).unwrap_or_default();
    let available = Command::new("git").arg("--version").creation_flags(0x0800_0000).output().is_ok();
    let repo = available && dir.join(".git").is_dir();
    json!({
        "available": available, "repo": repo,
        "changes": if repo { lines(git(dir, &["status", "--porcelain"])) } else { vec![] },
        "log": if repo { lines(git(dir, &["log", "--oneline", "-n", "20"])) } else { vec![] },
    })
}

pub fn handle(root: &Path, request: Request) -> Result<Value> {
    use Request as R;
    Ok(match request {
        R::List => {
            let mut list: Vec<Value> = fs::read_dir(root)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| {
                    let id = e.file_name().to_string_lossy().to_string();
                    let m = manifest(&project_dir(root, &id).ok()?).ok()?;
                    Some(json!({"id": id, "name": m.name, "version": m.version}))
                })
                .collect();
            list.sort_by_key(|p| p["name"].as_str().unwrap_or("").to_lowercase());
            json!({"root": root.display().to_string(), "projects": list})
        }
        R::Create { name, author, script } => create(root, &name, &author, script)?.into(),
        R::Import { source } => import(root, Path::new(&source))?.into(),
        R::Project { project } => {
            let dir = project_dir(root, &project)?;
            let history: Vec<Value> = fs::read_to_string(dir.join(".mandy/history.jsonl"))
                .unwrap_or_default()
                .lines()
                .rev()
                .take(60)
                .filter_map(|l| serde_json::from_str(l).ok())
                .collect();
            json!({
                "id": project, "path": dir.display().to_string(), "manifest": manifest(&dir)?,
                "files": files(&dir).into_iter().map(|e| json!({"path": e.rel, "size": e.size})).collect::<Vec<_>>(),
                "versions": versions(&dir), "history": history, "git": git_state(&dir),
            })
        }
        R::Manifest { project, manifest: m } => {
            let dir = project_dir(root, &project)?;
            save_manifest(&dir, &m)?;
            log(&dir, "Informations modifiées")?;
            Value::Null
        }
        R::Read { project, path } => read(&project_dir(root, &project)?, &path)?,
        R::Write { project, path, content, expected } => write(&project_dir(root, &project)?, &path, &content, &expected)?.into(),
        R::NewFile { project, path } => {
            let dir = project_dir(root, &project)?;
            let p = file_path(&dir, &path)?;
            fs::create_dir_all(p.parent().context("chemin")?)?;
            fs::OpenOptions::new().write(true).create_new(true).open(&p).context("Ce fichier existe déjà.")?;
            log(&dir, &format!("Créé : {path}"))?;
            Value::Null
        }
        R::Rename { project, from, to } => {
            let dir = project_dir(root, &project)?;
            if from.eq_ignore_ascii_case(MANIFEST) {
                bail!("Le manifeste fait partie du projet.");
            }
            fsx::move_new(&file_path(&dir, &from)?, &file_path(&dir, &to)?)?;
            log(&dir, &format!("Renommé : {from} → {to}"))?;
            Value::Null
        }
        R::Delete { project, path } => {
            let dir = project_dir(root, &project)?;
            trash(&dir, &path)?;
            log(&dir, &format!("Mis à la corbeille du projet : {path}"))?;
            Value::Null
        }
        R::Version { project, label } => version_create(&project_dir(root, &project)?, &label)?.into(),
        R::Diff { project, path, version, other } => diff(&project_dir(root, &project)?, &path, version.as_deref(), other.as_deref())?.into(),
        R::Restore { project, version } => {
            restore(&project_dir(root, &project)?, &version)?;
            Value::Null
        }
        R::Package { project, dest } => package(&project_dir(root, &project)?, Path::new(&dest))?.into(),
        R::GitInit { project } => {
            let dir = project_dir(root, &project)?;
            git(&dir, &["init"])?;
            if !dir.join(".gitignore").exists() {
                fs::write(dir.join(".gitignore"), ".mandy/\n")?;
            }
            log(&dir, "Dépôt Git créé")?;
            Value::Null
        }
        R::GitCommit { project, message } => {
            let dir = project_dir(root, &project)?;
            if !dir.join(".git").is_dir() || message.trim().is_empty() {
                bail!("Un dépôt Git et un message sont nécessaires.");
            }
            git(&dir, &["add", "-A"])?;
            git(&dir, &["commit", "-m", message.trim()])?;
            log(&dir, &format!("Commit : {}", message.trim()))?;
            Value::Null
        }
    })
}
