//! Explorateur de données, en lecture seule. L'interface ne désigne jamais un chemin libre :
//! seulement un dossier connu d'une build (`root`) et un chemin relatif confiné dedans.
//! Les formats propriétaires sont reconnus à leurs premiers octets, jamais décodés ni modifiés.
use super::{builds, tools};
use crate::fsx;
use crate::{bail, Context, Ctx, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const PAGE: u64 = 4096;
const MAX_FILES: usize = 100_000;
const TEXT_PREVIEW: u64 = 64 << 10;
const TEXT_SEARCHED: &[&str] = &["ini", "json", "toml", "cfg", "meta", "xml", "txt", "lua", "luau", "js", "log", "md"];

#[derive(Debug, Deserialize, Clone)]
pub struct Target {
    pub build_id: i64,
    pub root: String,
    #[serde(default)]
    pub rel: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Stamp {
    pub rel: String,
    pub size: u64,
    pub mtime: i64,
    #[serde(default)]
    pub sha: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Baseline {
    created: i64,
    files: Vec<Stamp>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Request {
    Roots { build_id: i64 },
    List { at: Target },
    Info { at: Target },
    Hex { at: Target, offset: u64 },
    /// Position suivante d'un texte (ou d'octets écrits en hexadécimal) à partir de `offset`.
    Find { at: Target, offset: u64, needle: String, hex: bool },
    Hash { at: Target },
    Compare { a: Target, b: Target },
    Catalog { at: Target },
    Files { at: Target, ext: String },
    Search { at: Target, query: String, content: bool },
    Walk { at: Target },
    BaselineSave { at: Target, files: Vec<Stamp> },
    Check { at: Target },
}

#[derive(Debug, Serialize)]
pub struct Root {
    pub key: String,
    pub path: String,
}

pub fn roots(conn: &Connection, build_id: i64) -> Result<Vec<Root>> {
    let b = builds::get(conn, build_id)?;
    let mut out: Vec<Root> = [("runtime".to_string(), b.runtime_dir), ("game".to_string(), b.game_dir)]
        .into_iter()
        .chain(b.save_paths.into_iter().enumerate().map(|(i, p)| (format!("save{i}"), p)))
        .map(|(key, path)| Root { key, path })
        .collect();
    out.retain(|r| !r.path.is_empty() && Path::new(&r.path).is_dir());
    Ok(out)
}

fn resolve(conn: &Connection, t: &Target) -> Result<(PathBuf, PathBuf)> {
    let root = roots(conn, t.build_id)?.into_iter().find(|r| r.key == t.root).context("Dossier inconnu pour cette build.")?;
    let root = PathBuf::from(root.path);
    let path = if t.rel.is_empty() { root.clone() } else { fsx::safe_join(&root, &t.rel)? };
    Ok((root, path))
}

fn file(conn: &Connection, t: &Target) -> Result<PathBuf> {
    let (_, p) = resolve(conn, t)?;
    if !p.is_file() {
        bail!("Ce n'est pas un fichier.");
    }
    Ok(p)
}

fn head(path: &Path, offset: u64, len: u64) -> Result<Vec<u8>> {
    let mut f = fs::File::open(path).context("Lecture impossible")?;
    f.seek(SeekFrom::Start(offset))?;
    let mut out = vec![];
    f.take(len).read_to_end(&mut out)?;
    Ok(out)
}

fn as_text(bytes: &[u8]) -> Option<String> {
    if bytes.contains(&0) {
        return None;
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => Some(s.to_string()),
        // La coupure peut tomber au milieu d'un caractère.
        Err(e) if e.error_len().is_none() => Some(String::from_utf8_lossy(&bytes[..e.valid_up_to()]).into_owned()),
        Err(_) => None,
    }
}

/// Type annoncé par les premiers octets. Une signature ne dit rien du contenu.
pub fn signature(b: &[u8]) -> String {
    let starts = |s: &[u8]| b.starts_with(s);
    let known = if starts(b"MZ") {
        "Exécutable ou DLL Windows"
    } else if starts(b"\x89PNG") {
        "Image PNG"
    } else if starts(b"\xff\xd8\xff") {
        "Image JPEG"
    } else if starts(b"GIF8") {
        "Image GIF"
    } else if starts(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        "Image WebP"
    } else if starts(b"DDS ") {
        "Texture DDS"
    } else if starts(b"PK\x03\x04") {
        "Archive ZIP"
    } else if starts(b"7z\xbc\xaf") {
        "Archive 7Z"
    } else if starts(b"Rar!") {
        "Archive RAR"
    } else if starts(b"SQLite format 3\0") {
        "Base SQLite"
    } else if b.get(1..4) == Some(b"FPR") || starts(b"RPF") {
        "Archive RAGE (RPF), non décodée"
    } else if starts(b"<?xml") {
        "Texte XML"
    } else if as_text(b).is_some() {
        "Texte"
    } else {
        let magic: String = b.iter().take(4).map(|c| if c.is_ascii_graphic() { *c as char } else { '.' }).collect();
        return format!("Binaire non reconnu (début : {magic})");
    };
    known.to_string()
}

/// En-tête PE : format documenté par Microsoft.
fn pe(b: &[u8]) -> Option<Value> {
    let u16_at = |i: usize| b.get(i..i + 2).map(|s| u16::from_le_bytes([s[0], s[1]]));
    let u32_at = |i: usize| b.get(i..i + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]));
    if !b.starts_with(b"MZ") {
        return None;
    }
    let at = u32_at(0x3c)? as usize;
    if b.get(at..at + 4)? != b"PE\0\0" {
        return None;
    }
    let machine = match u16_at(at + 4)? {
        0x8664 => "x86-64",
        0x14c => "x86 (32 bits)",
        0xaa64 => "ARM64",
        _ => "autre",
    };
    Some(json!({"machine": machine, "built": u32_at(at + 8)?, "dll": u16_at(at + 22)? & 0x2000 != 0}))
}

fn list(dir: &Path) -> Result<Vec<Value>> {
    let mut out: Vec<(bool, String, Value)> = fs::read_dir(dir)
        .context("Dossier illisible")?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let m = fs::symlink_metadata(e.path()).ok()?;
            let link = m.file_type().is_symlink();
            let dir = m.is_dir();
            Some((!dir, name.to_lowercase(), json!({"name": name, "dir": dir, "link": link, "size": if dir { 0 } else { m.len() }, "mtime": fsx::mtime(&m)})))
        })
        .collect();
    out.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    Ok(out.into_iter().map(|x| x.2).collect())
}

fn info(conn: &Connection, t: &Target) -> Result<Value> {
    let p = file(conn, t)?;
    let m = fs::metadata(&p)?;
    let first = head(&p, 0, PAGE)?;
    let kind = signature(&first);
    let preview = (kind == "Texte" || kind == "Texte XML").then(|| head(&p, 0, TEXT_PREVIEW).ok().and_then(|b| as_text(&b))).flatten();
    let created = m.created().ok().and_then(|x| x.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs());
    Ok(json!({
        "path": p.display().to_string(), "size": m.len(), "mtime": fsx::mtime(&m), "created": created, "readonly": m.permissions().readonly(),
        "kind": kind, "pe": pe(&first), "text": preview, "truncated": m.len() > TEXT_PREVIEW,
        "image": kind.starts_with("Image ") && m.len() < 8 << 20,
        // Modifiable seulement si l'éditeur de configuration existant l'accepte.
        "editable": tools::read_config(conn, t.build_id, &p).is_ok(),
    }))
}

pub fn find(path: &Path, offset: u64, needle: &[u8]) -> Result<Option<u64>> {
    if needle.is_empty() {
        bail!("Rien à chercher.");
    }
    let mut f = fs::File::open(path)?;
    f.seek(SeekFrom::Start(offset))?;
    let mut buf = vec![0u8; 1 << 20];
    let (mut kept, mut base) = (0usize, offset);
    loop {
        let n = f.read(&mut buf[kept..])?;
        if n == 0 {
            return Ok(None);
        }
        let len = kept + n;
        if let Some(i) = buf[..len].windows(needle.len()).position(|w| w == needle) {
            return Ok(Some(base + i as u64));
        }
        // La fin est gardée : l'occurrence peut chevaucher deux blocs.
        kept = (needle.len() - 1).min(len);
        base += (len - kept) as u64;
        buf.copy_within(len - kept..len, 0);
    }
}

fn hex_bytes(s: &str) -> Result<Vec<u8>> {
    let digits: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if digits.len() % 2 != 0 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("Octets attendus sous la forme « 4D 5A ».");
    }
    Ok((0..digits.len()).step_by(2).map(|i| u8::from_str_radix(&digits[i..i + 2], 16).unwrap_or(0)).collect())
}

fn read_full(f: &mut fs::File, buf: &mut [u8]) -> Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

/// Une seule lecture de chaque fichier : empreintes, première différence et nombre d'octets différents.
pub fn compare(a: &Path, b: &Path) -> Result<Value> {
    let (mut fa, mut fb) = (fs::File::open(a)?, fs::File::open(b)?);
    let (mut ha, mut hb) = (Sha256::new(), Sha256::new());
    let (mut ba, mut bb) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    let (mut size_a, mut size_b, mut first, mut differing) = (0u64, 0u64, None, 0u64);
    loop {
        let (na, nb) = (read_full(&mut fa, &mut ba)?, read_full(&mut fb, &mut bb)?);
        if na == 0 && nb == 0 {
            break;
        }
        ha.update(&ba[..na]);
        hb.update(&bb[..nb]);
        let common = na.min(nb);
        if ba[..common] != bb[..common] {
            for i in 0..common {
                if ba[i] != bb[i] {
                    first.get_or_insert(size_a + i as u64);
                    differing += 1;
                }
            }
        }
        if na != nb {
            first.get_or_insert(size_a + common as u64);
        }
        size_a += na as u64;
        size_b += nb as u64;
    }
    let text = |p: &Path, size: u64| (size <= 1 << 20).then(|| head(p, 0, size).ok().and_then(|x| as_text(&x))).flatten();
    let lines = match (text(a, size_a), text(b, size_b)) {
        (Some(x), Some(y)) => Some(
            similar::TextDiff::from_lines(&x.replace("\r\n", "\n"), &y.replace("\r\n", "\n"))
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
                .collect::<Vec<_>>(),
        ),
        _ => None,
    };
    let (sha_a, sha_b) = (format!("{:x}", ha.finalize()), format!("{:x}", hb.finalize()));
    Ok(json!({"size_a": size_a, "size_b": size_b, "sha_a": sha_a, "sha_b": sha_b, "first": first, "differing": differing, "lines": lines}))
}

fn walk(dir: &Path) -> Result<Vec<fsx::Entry>> {
    let files = fsx::list_files(dir);
    if files.len() > MAX_FILES {
        bail!("Plus de {MAX_FILES} fichiers : choisissez un sous-dossier.");
    }
    Ok(files)
}

fn extension(rel: &str) -> String {
    Path::new(rel).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn catalog(dir: &Path) -> Result<Value> {
    let mut kinds: BTreeMap<String, (u64, u64, String)> = BTreeMap::new();
    let files = walk(dir)?;
    for f in &files {
        let k = kinds.entry(extension(&f.rel)).or_insert((0, 0, f.rel.clone()));
        k.0 += 1;
        k.1 += f.size;
    }
    let mut out: Vec<Value> = kinds
        .into_iter()
        .map(|(ext, (count, bytes, sample))| {
            let kind = fsx::safe_join(dir, &sample).and_then(|p| head(&p, 0, PAGE)).map(|b| signature(&b)).unwrap_or_default();
            json!({"ext": ext, "count": count, "bytes": bytes, "kind": kind, "sample": sample})
        })
        .collect();
    out.sort_by_key(|v| std::cmp::Reverse(v["bytes"].as_u64()));
    Ok(json!({"kinds": out, "count": files.len(), "bytes": files.iter().map(|f| f.size).sum::<u64>()}))
}

fn search(dir: &Path, query: &str, content: bool) -> Result<Vec<Value>> {
    let q = query.trim().to_lowercase();
    if q.chars().count() < 2 {
        bail!("Saisissez au moins deux caractères.");
    }
    let mut out = vec![];
    for f in walk(dir)? {
        if content {
            if f.size > 2 << 20 || !TEXT_SEARCHED.contains(&extension(&f.rel).as_str()) {
                continue;
            }
            let Ok(bytes) = fsx::safe_join(dir, &f.rel).and_then(|p| head(&p, 0, 2 << 20)) else { continue };
            let text = String::from_utf8_lossy(&bytes);
            if let Some((i, line)) = text.lines().enumerate().find(|(_, l)| l.to_lowercase().contains(&q)) {
                out.push(json!({"rel": f.rel, "size": f.size, "line": i + 1, "text": line.trim().chars().take(200).collect::<String>()}));
            }
        } else if f.rel.to_lowercase().contains(&q) {
            out.push(json!({"rel": f.rel, "size": f.size}));
        }
        if out.len() >= 300 {
            break;
        }
    }
    Ok(out)
}

fn baseline_path(ctx: &Ctx, t: &Target) -> PathBuf {
    // `root` a été validé par `resolve` : « runtime », « game » ou « saveN ».
    let sub = if t.rel.is_empty() { String::new() } else { format!("-{:x}", Sha256::digest(t.rel.to_lowercase().as_bytes())) };
    ctx.data_dir.join("integrity").join(format!("{}-{}{sub}.json", t.build_id, t.root))
}

/// Différences avec la référence d'après la taille et la date. Les empreintes se revérifient à part.
fn check(ctx: &Ctx, t: &Target, dir: &Path) -> Result<Value> {
    let Ok(text) = fs::read_to_string(baseline_path(ctx, t)) else { return Ok(Value::Null) };
    let base: Baseline = serde_json::from_str(&text).context("Référence illisible")?;
    let mut now: HashMap<String, fsx::Entry> = walk(dir)?.into_iter().map(|f| (f.rel.clone(), f)).collect();
    let (mut missing, mut changed, mut hashed, mut same) = (vec![], vec![], vec![], 0u64);
    for old in base.files {
        match now.remove(&old.rel) {
            None => missing.push(old.rel),
            Some(f) => {
                if f.size != old.size || f.mtime != old.mtime {
                    changed.push(old.rel.clone());
                } else {
                    same += 1;
                }
                if old.sha.is_some() {
                    hashed.push(old);
                }
            }
        }
    }
    let mut added: Vec<String> = now.into_keys().collect();
    added.sort();
    Ok(json!({"created": base.created, "missing": missing, "changed": changed, "added": added, "same": same, "hashed": hashed}))
}

pub fn handle(ctx: &Ctx, conn: &Connection, request: Request) -> Result<Value> {
    use Request as R;
    Ok(match request {
        R::Roots { build_id } => json!(roots(conn, build_id)?),
        R::List { at } => json!(list(&resolve(conn, &at)?.1)?),
        R::Info { at } => info(conn, &at)?,
        R::Hex { at, offset } => {
            let p = file(conn, &at)?;
            json!({"offset": offset, "size": fs::metadata(&p)?.len(), "bytes": head(&p, offset, PAGE)?})
        }
        R::Find { at, offset, needle, hex } => {
            let needle = if hex { hex_bytes(&needle)? } else { needle.into_bytes() };
            json!(find(&file(conn, &at)?, offset, &needle)?)
        }
        R::Hash { at } => fsx::hash_file(&file(conn, &at)?)?.into(),
        R::Compare { a, b } => compare(&file(conn, &a)?, &file(conn, &b)?)?,
        R::Catalog { at } => catalog(&resolve(conn, &at)?.1)?,
        R::Files { at, ext } => {
            let mut files: Vec<_> = walk(&resolve(conn, &at)?.1)?.into_iter().filter(|f| extension(&f.rel) == ext).collect();
            files.sort_by(|a, b| b.size.cmp(&a.size));
            json!(files.iter().take(500).map(|f| json!({"rel": f.rel, "size": f.size})).collect::<Vec<_>>())
        }
        R::Search { at, query, content } => json!(search(&resolve(conn, &at)?.1, &query, content)?),
        R::Walk { at } => json!(walk(&resolve(conn, &at)?.1)?.into_iter().map(|f| Stamp { rel: f.rel, size: f.size, mtime: f.mtime, sha: None }).collect::<Vec<_>>()),
        R::BaselineSave { at, files } => {
            resolve(conn, &at)?;
            let p = baseline_path(ctx, &at);
            fs::create_dir_all(p.parent().context("chemin")?)?;
            fs::write(p, serde_json::to_vec(&Baseline { created: chrono::Utc::now().timestamp(), files })?)?;
            Value::Null
        }
        R::Check { at } => {
            let (_, dir) = resolve(conn, &at)?;
            check(ctx, &at, &dir)?
        }
    })
}
