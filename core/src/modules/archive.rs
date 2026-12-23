//! Archives ZIP / 7Z / RAR : liste puis extraction dans un dossier de transit, jamais dans le jeu.
use crate::fsx;
use crate::{anyhow, bail, Context, Result};
use serde::Serialize;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

const MAX_ENTRIES: usize = 50_000;
const MAX_TOTAL: u64 = 20 << 30;

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub name: String,
    pub size: u64,
}

fn kind(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn check(items: &[Item]) -> Result<()> {
    if items.len() > MAX_ENTRIES || items.iter().map(|i| i.size).sum::<u64>() > MAX_TOTAL {
        bail!("Archive anormalement volumineuse (bombe de décompression possible).");
    }
    for i in items {
        fsx::safe_rel(&i.name)?;
    }
    Ok(())
}

/// Liste les fichiers ; une seule entrée dangereuse fait refuser toute l'archive.
pub fn list(path: &Path) -> Result<Vec<Item>> {
    let items: Vec<Item> = match kind(path).as_str() {
        "zip" => {
            let mut z = zip::ZipArchive::new(fs::File::open(path)?)?;
            let mut v = vec![];
            for i in 0..z.len() {
                let f = z.by_index_raw(i)?;
                if !f.is_dir() {
                    v.push(Item { name: f.name().replace('\\', "/"), size: f.size() });
                }
            }
            v
        }
        "7z" => {
            let r = sevenz_rust2::SevenZReader::open(path, sevenz_rust2::Password::empty()).map_err(|e| anyhow!("7z illisible : {e}"))?;
            r.archive().files.iter().filter(|f| !f.is_directory()).map(|f| Item { name: f.name().replace('\\', "/"), size: f.size() }).collect()
        }
        "rar" => {
            let list = unrar::Archive::new(path).open_for_listing().map_err(|e| anyhow!("RAR illisible : {e}"))?;
            let mut v = vec![];
            for e in list {
                let e = e.map_err(|e| anyhow!("RAR illisible : {e}"))?;
                if e.is_file() {
                    v.push(Item { name: e.filename.to_string_lossy().replace('\\', "/"), size: e.unpacked_size });
                }
            }
            v
        }
        other => bail!("Format non pris en charge : .{other}"),
    };
    check(&items)?;
    Ok(items)
}

/// Extrait dans `dest` (neuf). Chaque chemin est revalidé et la taille réelle plafonnée.
pub fn extract(path: &Path, dest: &Path) -> Result<()> {
    list(path)?;
    fs::create_dir_all(dest)?;
    let mut total = 0u64;
    let mut write = |name: &str, r: &mut dyn Read| -> Result<()> {
        let to = fsx::safe_join(dest, name)?;
        fs::create_dir_all(to.parent().context("chemin")?)?;
        let mut out = fs::OpenOptions::new().write(true).create_new(true).open(&to).with_context(|| format!("Entrée en double : {name}"))?;
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let n = r.read(&mut buf)?;
            if n == 0 {
                return Ok(());
            }
            total += n as u64;
            if total > MAX_TOTAL {
                bail!("Archive trop volumineuse.");
            }
            out.write_all(&buf[..n])?;
        }
    };
    match kind(path).as_str() {
        "zip" => {
            let mut z = zip::ZipArchive::new(fs::File::open(path)?)?;
            for i in 0..z.len() {
                let mut f = z.by_index(i)?;
                if !f.is_dir() {
                    let name = f.name().replace('\\', "/");
                    write(&name, &mut f)?;
                }
            }
        }
        "7z" => {
            let mut r = sevenz_rust2::SevenZReader::open(path, sevenz_rust2::Password::empty()).map_err(|e| anyhow!("7z illisible : {e}"))?;
            let mut failed = None;
            r.for_each_entries(|e, reader| {
                if !e.is_directory() {
                    if let Err(err) = write(&e.name().replace('\\', "/"), reader) {
                        failed = Some(err);
                        return Ok(false);
                    }
                }
                Ok(true)
            })
            .map_err(|e| anyhow!("Extraction 7z : {e}"))?;
            if let Some(e) = failed {
                return Err(e);
            }
        }
        _ => {
            let mut a = unrar::Archive::new(path).open_for_processing().map_err(|e| anyhow!("RAR illisible : {e}"))?;
            while let Some(h) = a.read_header().map_err(|e| anyhow!("RAR : {e}"))? {
                a = if h.entry().is_file() {
                    let name = h.entry().filename.to_string_lossy().replace('\\', "/");
                    // Lecture en mémoire : la bibliothèque n'écrit jamais elle-même sur le disque.
                    if h.entry().unpacked_size > 1 << 30 {
                        bail!("Fichier RAR de plus de 1 Go non pris en charge : {name}");
                    }
                    let (data, next) = h.read().map_err(|e| anyhow!("RAR : {e}"))?;
                    write(&name, &mut data.as_slice())?;
                    next
                } else {
                    h.skip().map_err(|e| anyhow!("RAR : {e}"))?
                };
            }
        }
    }
    Ok(())
}
