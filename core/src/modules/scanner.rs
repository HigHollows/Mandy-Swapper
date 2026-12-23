//! Découverte en lecture seule. Plusieurs indices sont requis ; un nom de dossier seul ne suffit jamais.
use crate::fsx::list_files;
use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameData {
    pub path: String,
    pub name: String,
    pub version: String,
    pub confidence: u8,
    pub evidence: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Runtime {
    pub path: String,
    pub name: String,
    pub engine_exe: String,
    pub launch_exe: String,
    pub version: String,
    pub game_dir: String,
    pub data_dir: String,
    pub mods_dir: String,
    pub confidence: u8,
    pub evidence: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct ScanResult {
    pub games: Vec<GameData>,
    pub runtimes: Vec<Runtime>,
    pub archives: Vec<String>,
    pub errors: Vec<String>,
    pub dirs: u64,
    pub files: u64,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub dirs: u64,
    pub files: u64,
    pub current: String,
    pub found: usize,
}

/// Réglages écrits par les lanceurs des ports (indice le plus fort : ils désignent moteur, jeu et sauvegardes).
#[derive(Debug, Clone, Default)]
pub struct Hint {
    pub engine: String,
    pub game_dir: String,
    pub data_dir: String,
    pub mods_dir: String,
    pub source: String,
}

pub fn read_hints(appdata: &Path) -> Vec<Hint> {
    let Ok(dirs) = fs::read_dir(appdata) else { return vec![] };
    dirs.flatten()
        .filter_map(|d| {
            let f = d.path().join("launcher-config.json");
            let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&f).ok()?).ok()?;
            let get = |k: &str| v["paths"][k].as_str().unwrap_or("").to_string();
            let engine = get("larpExe");
            (!engine.is_empty()).then(|| Hint {
                engine,
                game_dir: get("gameDir"),
                data_dir: get("dataDir"),
                mods_dir: get("modsDir"),
                source: f.display().to_string(),
            })
        })
        .collect()
}

fn head(path: &Path, max: u64) -> String {
    let mut s = Vec::new();
    if let Ok(f) = fs::File::open(path) {
        let _ = f.take(max).read_to_end(&mut s);
    }
    String::from_utf8_lossy(&s).into_owned()
}

/// Première suite `chiffres.chiffres[.…]` suivant un « v » isolé.
pub fn find_version(text: &str) -> Option<String> {
    let c: Vec<char> = text.chars().collect();
    for i in 0..c.len() {
        if (c[i] == 'v' || c[i] == 'V') && (i == 0 || !c[i - 1].is_alphanumeric()) {
            let v: String = c[i + 1..].iter().take_while(|x| x.is_ascii_digit() || **x == '.').collect();
            let v = v.trim_end_matches('.');
            if v.starts_with(|x: char| x.is_ascii_digit()) && v.contains('.') {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// Version d'un titre de journal des modifications : « ## 0.9.1 - … » ou « ## [1.2.0] ».
pub fn changelog_version(text: &str) -> Option<String> {
    text.lines().filter_map(|l| l.strip_prefix("## ")).find_map(|l| {
        let v: String = l.trim_start_matches(['[', 'v']).chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        (v.contains('.') && v.starts_with(|c: char| c.is_ascii_digit())).then(|| v.trim_end_matches('.').to_string())
    })
}

struct Dir {
    files: BTreeSet<String>,
    subdirs: BTreeSet<String>,
}

pub fn detect_game(path: &Path, files: &BTreeSet<String>) -> Option<GameData> {
    let mut score = 0u32;
    let mut evidence = vec![];
    let mut hit = |cond: bool, pts: u32, why: &str| {
        if cond {
            score += pts;
            evidence.push(why.to_string());
        }
    };
    let has = |n: &str| files.contains(n);
    hit(has("game_scarlett_master.exe") || has("gta6.exe") || has("gtavi.exe"), 40, "exécutable principal du jeu");
    let rpf = ["common.rpf", "data.rpf", "levels.rpf", "audio.rpf", "script.rpf", "textures.rpf"].iter().filter(|n| has(n)).count();
    hit(rpf >= 3, 40, "archives RPF caractéristiques");
    hit(has("microsoftgame.config") || has("appxmanifest.xml"), 10, "métadonnées de paquet console");
    hit(rpf >= 5, 10, "jeu d'archives complet");
    // Des archives RPF seules existent aussi dans d'autres titres : l'exécutable ou les métadonnées sont requis.
    let strong = has("game_scarlett_master.exe") || has("gta6.exe") || has("gtavi.exe");
    if score < 50 || (!strong && !has("microsoftgame.config")) {
        return None;
    }
    let name = path.file_name()?.to_string_lossy().to_string();
    Some(GameData {
        path: path.display().to_string(),
        version: find_version(&name).unwrap_or_default(),
        name: format!("GTA VI — {name}"),
        confidence: score.min(100) as u8,
        evidence,
    })
}

fn detect_runtime(path: &Path, d: &Dir, hints: &[Hint]) -> Option<Runtime> {
    // Moteur : exécutable désigné par un réglage de lanceur, sinon paire « X.exe » + « X-launcher.exe ».
    let hinted = hints.iter().find(|h| {
        let e = Path::new(&h.engine);
        e.parent().is_some_and(|p| super::process::same_path(&p.to_string_lossy(), &path.to_string_lossy()))
            && e.file_name().is_some_and(|n| d.files.contains(&n.to_string_lossy().to_lowercase()))
    });
    let paired = d.files.iter().find_map(|f| {
        let stem = f.strip_suffix("-launcher.exe")?;
        d.files.contains(&format!("{stem}.exe")).then(|| stem.to_string())
    });
    let known = ["vodka", "tequila", "lmb", "larp"].into_iter().find(|k| d.files.contains(&format!("{k}.exe"))).map(String::from);
    let stem = hinted
        .and_then(|h| Path::new(&h.engine).file_stem().map(|s| s.to_string_lossy().to_lowercase()))
        .or(paired)
        .or(known)?;
    let mut score = 0u32;
    let mut evidence = vec![];
    let mut hit = |cond: bool, pts: u32, why: &str| {
        if cond {
            score += pts;
            evidence.push(why.to_string());
        }
    };
    let launcher = format!("{stem}-launcher.exe");
    hit(true, 20, "moteur présent");
    hit(d.files.contains(&launcher), 20, "lanceur associé");
    hit(d.files.contains("vise-bundle.json") || d.files.contains("vise_core.dll"), 20, "composants VISE");
    hit(d.files.contains("vicehook.dll"), 10, "ViceHook");
    hit(d.subdirs.contains("d3d12"), 10, "runtime D3D12 embarqué");
    hit(hinted.is_some(), 30, "désigné par le réglage d'un lanceur");
    if score < 40 {
        return None;
    }
    let real = |n: &str| {
        fs::read_dir(path).ok().and_then(|r| r.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(n)).map(|e| e.path()))
    };
    let engine = real(&format!("{stem}.exe"))?;
    let launch = real(&launcher).unwrap_or_else(|| engine.clone());
    let mut name = stem.clone();
    if let Some(f) = name.get_mut(0..1) {
        f.make_ascii_uppercase();
    }
    if matches!(name.as_str(), "Vodka" | "Lmb") {
        name = name.to_uppercase();
    }
    let version = changelog_version(&head(&path.join("CHANGELOG.md"), 4096))
        .or_else(|| find_version(&head(&path.join("README.md"), 4096)))
        .unwrap_or_default();
    let h = hinted.cloned().unwrap_or_default();
    let mods_dir = if h.mods_dir.is_empty() && d.subdirs.contains("mods") { path.join("mods").display().to_string() } else { h.mods_dir };
    Some(Runtime {
        path: path.display().to_string(),
        name,
        engine_exe: engine.display().to_string(),
        launch_exe: launch.display().to_string(),
        version,
        game_dir: h.game_dir,
        data_dir: h.data_dir,
        mods_dir,
        confidence: score.min(100) as u8,
        evidence,
    })
}

const SKIP: &[&str] = &["windows", "$recycle.bin", "system volume information", "node_modules", ".git", "winsxs", "$windows.~bt"];
const MAX_DEPTH: usize = 7;

pub fn scan(roots: &[PathBuf], hints: &[Hint], cancel: &AtomicBool, mut progress: impl FnMut(Progress)) -> Result<ScanResult> {
    let mut out = ScanResult::default();
    let mut seen = BTreeSet::new();
    let mut stack: Vec<(PathBuf, usize)> = roots.iter().map(|r| (r.components().collect(), 0)).collect();
    // Les dossiers désignés par les lanceurs sont examinés même hors des racines choisies.
    for h in hints {
        if let Some(p) = Path::new(&h.engine).parent() {
            stack.push((p.into(), MAX_DEPTH));
        }
        if !h.game_dir.is_empty() {
            stack.push((Path::new(&h.game_dir).components().collect(), MAX_DEPTH));
        }
    }
    while let Some((path, depth)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            out.cancelled = true;
            break;
        }
        if !seen.insert(path.to_string_lossy().to_lowercase()) {
            continue;
        }
        let entries = match fs::read_dir(&path) {
            Ok(e) => e,
            Err(e) => {
                if out.errors.len() < 200 {
                    out.errors.push(format!("{} : {e}", path.display()));
                }
                continue;
            }
        };
        let mut d = Dir { files: BTreeSet::new(), subdirs: BTreeSet::new() };
        let mut children = vec![];
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                d.subdirs.insert(name.clone());
                if !SKIP.contains(&name.as_str()) {
                    children.push(e.path());
                }
            } else if t.is_file() {
                out.files += 1;
                let archive = [".zip", ".rar", ".7z"].iter().any(|x| name.ends_with(x));
                let related = ["gta", "leonida", "vise", "menyoo", "modmee", "wardrobe", "webshooter", "vi-", "tequila", "vodka"].iter().any(|k| name.contains(k));
                if archive && related && out.archives.len() < 500 {
                    out.archives.push(e.path().display().to_string());
                }
                d.files.insert(name);
            }
        }
        out.dirs += 1;
        let mut recurse = true;
        if let Some(g) = detect_game(&path, &d.files) {
            out.games.push(g);
            recurse = false; // inutile de parcourir les données du jeu
        }
        if let Some(r) = detect_runtime(&path, &d, hints) {
            out.runtimes.push(r);
            recurse = false;
        }
        if recurse && depth < MAX_DEPTH {
            stack.extend(children.into_iter().map(|c| (c, depth + 1)));
        }
        if out.dirs % 50 == 0 {
            progress(Progress { dirs: out.dirs, files: out.files, current: path.display().to_string(), found: out.games.len() + out.runtimes.len() });
        }
    }
    // Un seul dossier de jeu : association proposée aux runtimes qui n'en désignent aucun.
    if out.games.len() == 1 {
        for r in out.runtimes.iter_mut().filter(|r| r.game_dir.is_empty()) {
            r.game_dir = out.games[0].path.clone();
            r.evidence.push("jeu associé par défaut (à confirmer)".into());
        }
    }
    progress(Progress { dirs: out.dirs, files: out.files, current: String::new(), found: out.games.len() + out.runtimes.len() });
    Ok(out)
}

/// Recherche d'exécutables dans un dossier ajouté à la main.
pub fn executables(dir: &Path) -> Vec<String> {
    list_files(dir).into_iter().filter(|e| e.rel.to_lowercase().ends_with(".exe")).take(100).map(|e| dir.join(e.rel).display().to_string()).collect()
}
