//! Icône embarquée dans un exécutable : lue comme donnée, le programme n'est jamais lancé.
use anyhow::{bail, Context, Result};
use std::path::Path;

const MAX_EXE: u64 = 300 << 20;

/// Premier groupe d'icônes du fichier (celui que l'Explorateur affiche), au format .ico.
pub fn exe_icon(exe: &Path) -> Result<Vec<u8>> {
    if std::fs::metadata(exe)?.len() > MAX_EXE {
        bail!("Exécutable trop volumineux.");
    }
    let bytes = std::fs::read(exe)?;
    let resources = pelite::PeFile::from_bytes(&bytes)?.resources()?;
    let (_, group) = resources.icons().find_map(|g| g.ok()).context("Ce programme n'a pas d'icône.")?;
    let mut ico = Vec::new();
    group.write(&mut ico)?;
    Ok(ico)
}
