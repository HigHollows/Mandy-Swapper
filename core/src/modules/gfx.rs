//! Réglages graphiques et préparation des shaders des ports « LARP » (VODKA, Tequila…).
//! Repose sur leur `launcher-config.json` et leur `settings.ini` : seules des clés déjà présentes sont modifiées.
use super::{builds, process::same_path};
use crate::{db, Ctx, Result};
use anyhow::{bail, Context};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Options du lanceur modifiables depuis Mandy.
const LAUNCH_KEYS: &[&str] = &["console", "resolution", "prepareMode", "vsync", "allowTearing", "asyncCompute", "ultrawide", "skipIntro", "lazyPipelines"];

#[derive(Debug, Serialize)]
pub struct Setting {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Serialize)]
pub struct Gfx {
    pub settings_path: Option<String>,
    pub settings: Vec<Setting>,
    pub config_path: String,
    pub launch: Map<String, Value>,
}

/// Commande officielle `prepare-shaders` du moteur.
#[derive(Debug)]
pub struct Prepare {
    pub exe: PathBuf,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
}

fn config(appdata: &Path, engine: &str) -> Result<(PathBuf, Value)> {
    for d in fs::read_dir(appdata)?.flatten() {
        let f = d.path().join("launcher-config.json");
        let Ok(text) = fs::read_to_string(&f) else { continue };
        let Ok(v) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else { continue };
        if v["paths"]["larpExe"].as_str().is_some_and(|e| same_path(e, engine)) {
            return Ok((f, v));
        }
    }
    bail!("Aucune configuration de lanceur ne désigne ce moteur. Lancez d'abord son lanceur une fois.")
}

/// `data/<identifiant>/settings.ini` le plus récent.
fn settings_file(cfg: &Value) -> Option<PathBuf> {
    let data = PathBuf::from(cfg["paths"]["dataDir"].as_str()?);
    fs::read_dir(data).ok()?.flatten().map(|d| d.path().join("settings.ini")).filter(|p| p.is_file())
        .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
}

fn pair(line: &str) -> Option<(&str, &str)> {
    let l = line.trim();
    if l.starts_with(['#', ';', '[']) {
        return None;
    }
    l.split_once('=').map(|(k, v)| (k.trim(), v.trim()))
}

pub fn read(appdata: &Path, engine: &str) -> Result<Gfx> {
    let (path, cfg) = config(appdata, engine)?;
    let file = settings_file(&cfg);
    let text = file.as_ref().map(fs::read_to_string).transpose()?.unwrap_or_default();
    let settings = text.lines().filter_map(pair).map(|(k, v)| Setting { key: k.into(), value: v.into() }).collect();
    let launch = LAUNCH_KEYS.iter().filter_map(|k| Some((k.to_string(), cfg["launch"].get(*k)?.clone()))).collect();
    Ok(Gfx { settings_path: file.map(|p| p.display().to_string()), settings, config_path: path.display().to_string(), launch })
}

fn replace(text: &str, changes: &BTreeMap<String, String>) -> Result<String> {
    for (k, v) in changes {
        if v.is_empty() || v.len() > 32 || !v.chars().all(|c| c.is_ascii_alphanumeric() || " %._-".contains(c)) {
            bail!("Valeur refusée pour {k}.");
        }
        if !text.lines().filter_map(pair).any(|(key, _)| key == k) {
            bail!("Réglage absent du fichier : {k}.");
        }
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out: Vec<String> = text.lines().map(|l| match pair(l).and_then(|(k, _)| changes.get_key_value(k)) {
        Some((k, v)) => format!("{k} = {v}"),
        None => l.to_string(),
    }).collect();
    out.push(String::new());
    Ok(out.join(eol))
}

fn backup(ctx: &Ctx, file: &Path, tag: &str) -> Result<()> {
    let dir = ctx.data_dir.join("config-backups");
    fs::create_dir_all(&dir)?;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    fs::copy(file, dir.join(format!("{}-{tag}-{name}", db::now())))?;
    Ok(())
}

pub fn save(ctx: &Ctx, conn: &Connection, appdata: &Path, build_id: i64, settings: &BTreeMap<String, String>, launch: &Map<String, Value>) -> Result<()> {
    let b = builds::get(conn, build_id)?;
    builds::ensure_stopped(&b)?;
    let (path, mut cfg) = config(appdata, &b.engine_exe)?;
    // Tout est validé avant la première écriture.
    let ini = if settings.is_empty() {
        None
    } else {
        let file = settings_file(&cfg).context("Fichier settings.ini introuvable.")?;
        let text = replace(&fs::read_to_string(&file)?, settings)?;
        Some((file, text))
    };
    for (k, v) in launch {
        let old = cfg["launch"].get(k).filter(|_| LAUNCH_KEYS.contains(&k.as_str())).with_context(|| format!("Option non modifiable : {k}."))?;
        let ok = match (old, v) {
            (Value::Bool(_), Value::Bool(_)) => true,
            (Value::String(_), Value::String(s)) => !s.is_empty() && s.len() <= 32 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
            _ => false,
        };
        if !ok {
            bail!("Valeur refusée pour {k}.");
        }
    }
    if let Some((file, text)) = ini {
        backup(ctx, &file, "gfx")?;
        fs::write(file, text)?;
    }
    if !launch.is_empty() {
        for (k, v) in launch {
            cfg["launch"][k] = v.clone();
        }
        backup(ctx, &path, "gfx")?;
        fs::write(&path, serde_json::to_string_pretty(&cfg)?)?;
    }
    db::log(conn, "config_changed", &format!("Graphismes modifiés : {}", b.name), Some(build_id))?;
    Ok(())
}

pub fn prepare(appdata: &Path, engine: &str, mode: &str) -> Result<Prepare> {
    if !["fast", "balanced", "full"].contains(&mode) {
        bail!("Mode de préparation inconnu.");
    }
    let (_, cfg) = config(appdata, engine)?;
    let get = |k: &str| cfg["paths"][k].as_str().filter(|s| !s.is_empty()).map(str::to_string);
    let game = get("gameDir").context("Dossier du jeu non renseigné dans le lanceur.")?;
    let mut env = BTreeMap::new();
    env.insert("LARP_CACHE_DIR".into(), get("cacheDir").context("Dossier de cache non renseigné dans le lanceur.")?);
    env.insert("LARP_DATA_DIR".into(), get("dataDir").context("Dossier de données non renseigné dans le lanceur.")?);
    if let Some(r) = cfg["launch"]["resolution"].as_str().filter(|r| r.contains('x')) {
        env.insert("LARP_RESOLUTION".into(), r.into());
    }
    let mut args = vec!["prepare-shaders".into(), game, "--prepare-mode".into(), mode.into()];
    // Sans le profil console, une Series S préparerait d'autres pipelines qu'en jeu.
    if let Some(c) = cfg["launch"]["console"].as_str().filter(|c| ["series-s", "series-x"].contains(c)) {
        args.extend(["--console".to_string(), c.to_string()]);
    }
    Ok(Prepare { exe: engine.into(), args, env })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remplace_seulement_les_cles_existantes() {
        let text = "[picture]\r\nvignette = off\r\nframe_rate = 60\r\n";
        let one = |k: &str, v: &str| BTreeMap::from([(k.to_string(), v.to_string())]);
        assert_eq!(replace(text, &one("vignette", "on")).unwrap(), "[picture]\r\nvignette = on\r\nframe_rate = 60\r\n");
        assert!(replace(text, &one("inconnu", "on")).is_err());
        assert!(replace(text, &one("vignette", "on\nx = 1")).is_err());
    }
}
