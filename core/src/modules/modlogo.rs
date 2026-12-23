//! Cherche le logo d'un mod dans ses propres fichiers. Lecture seule : rien n'est exécuté ni inventé.
use super::{icon, mods::Mod};
use crate::fsx;
use std::fs;
use std::path::{Path, PathBuf};

const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "webp", "ico"];
/// Noms d'image qui désignent un logo, du plus au moins probable.
const NAMES: &[&str] = &["logo", "icon", "cover", "banner", "preview", "thumbnail"];
const MAX_IMAGE: u64 = 4 << 20;
const MAX_SCRIPT: u64 = 512 << 10;

pub struct Logo {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
    /// D'où vient l'image, pour l'afficher à l'utilisateur.
    pub from: String,
}

fn ext(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Nom réel d'un plugin, même désactivé par renommage (`X.asi.disabled`).
fn live(p: &Path) -> PathBuf {
    if ext(p) == "disabled" { p.with_extension("") } else { p.to_path_buf() }
}

/// Rang d'une image d'après son nom : plus petit = meilleur.
fn rank(p: &Path) -> Option<usize> {
    if !IMAGE_EXT.contains(&ext(p).as_str()) {
        return None;
    }
    let stem = p.file_stem()?.to_string_lossy().to_lowercase();
    NAMES.iter().position(|n| stem == *n || stem.starts_with(&format!("{n}_")) || stem.ends_with(&format!("_{n}")) || stem.ends_with(&format!("-{n}")))
}

fn load(p: &Path, from: &str) -> Option<Logo> {
    let meta = fs::symlink_metadata(p).ok()?;
    if !meta.is_file() || meta.len() > MAX_IMAGE {
        return None;
    }
    let mime = match ext(p).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        _ => return None,
    };
    Some(Logo { mime, bytes: fs::read(p).ok()?, from: format!("{from} : {}", p.file_name()?.to_string_lossy()) })
}

/// Chemins d'images cités entre guillemets dans un script.
fn quoted_images(code: &str) -> impl Iterator<Item = &str> {
    code.split(['"', '\'']).filter(|s| s.len() < 160 && !s.contains('\n') && IMAGE_EXT.contains(&ext(Path::new(s)).as_str()))
}

pub fn find(m: &Mod) -> Option<Logo> {
    // Emplacement réel de chaque fichier : en place, ou rangé si le mod est désactivé.
    let real: Vec<(PathBuf, PathBuf, &str)> = m.files.iter()
        .filter_map(|f| {
            let target = f.target().ok()?;
            let now = f.parked.as_ref().map(PathBuf::from).unwrap_or_else(|| target.clone());
            Some((now, target, f.root.as_str()))
        })
        .collect();

    // 1. Une image du mod dont le nom désigne un logo.
    let mut own: Vec<&PathBuf> = real.iter().map(|f| &f.0).filter(|p| rank(p).is_some()).collect();
    own.sort_by_key(|p| rank(p));
    if let Some(logo) = own.into_iter().find_map(|p| load(p, "image du mod")) {
        return Some(logo);
    }
    // 2. Le dossier qui porte le nom du mod : plugins/X.asi → plugins/X/banner.png.
    for (_, target, _) in &real {
        let name = live(target);
        let (Some(dir), Some(stem)) = (name.parent(), name.file_stem()) else { continue };
        let stem = stem.to_string_lossy();
        for folder in [dir.join(&*stem), dir.join(format!("{stem}_assets"))] {
            let mut found: Vec<PathBuf> = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| rank(p).is_some()).collect();
            found.sort_by_key(|p| rank(p));
            if let Some(logo) = found.iter().find_map(|p| load(p, "dossier du mod")) {
                return Some(logo);
            }
        }
    }
    // 3. Une image citée dans le code d'un script (uniquement sous la racine du mod).
    for (now, target, root) in &real {
        if !["lua", "luau"].contains(&ext(target).as_str()) || fs::metadata(now).map_or(true, |x| x.len() > MAX_SCRIPT) {
            continue;
        }
        let code = fs::read_to_string(now).unwrap_or_default();
        let base = target.parent().unwrap_or(Path::new(root));
        let mut cited: Vec<PathBuf> = quoted_images(&code)
            .flat_map(|s| {
                let s = s.replace('\\', "/");
                let from_base = base.strip_prefix(root).ok().map(|b| format!("{}/{s}", b.to_string_lossy().replace('\\', "/")));
                [from_base, Some(s)].into_iter().flatten().filter_map(|rel| fsx::safe_join(Path::new(root), rel.trim_start_matches('/')).ok())
            })
            .filter(|p| rank(p).is_some() && p.is_file())
            .collect();
        cited.sort_by_key(|p| rank(p));
        if let Some(logo) = cited.iter().find_map(|p| load(p, "cité dans le code")) {
            return Some(logo);
        }
    }
    // 4. L'icône embarquée dans un plugin compilé.
    real.iter().filter(|f| ["asi", "dll"].contains(&ext(&live(&f.1)).as_str())).find_map(|f| {
        let bytes = icon::exe_icon(&f.0).ok()?;
        Some(Logo { mime: "image/x-icon", bytes, from: format!("icône de {}", f.1.file_name()?.to_string_lossy()) })
    })
}
