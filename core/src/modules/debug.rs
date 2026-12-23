//! Centre de débogage : tout est en lecture seule. Aucun processus de jeu n'est ouvert ni modifié.
use super::{builds, diagnostics, mods, process, tools};
use crate::fsx;
use crate::{bail, Context, Ctx, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

const ANALYZED: u64 = 2 << 20;
const CHUNK: u64 = 256 << 10;

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Request {
    Logs { build_id: i64 },
    /// Suite d'un journal à partir de `offset` (0 : sa fin).
    Tail { build_id: i64, path: String, offset: u64 },
    Analyze { build_id: i64, path: String },
    Search { build_id: i64, query: String },
    Crashes { build_id: i64 },
    Activity { build_id: i64, since: i64 },
    Report { build_id: i64, dest: String },
}

#[derive(Debug, Serialize, PartialEq, Eq, Clone, Copy, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    Warn,
    Info,
}

#[derive(Debug, Serialize)]
pub struct Line {
    pub level: Level,
    pub text: String,
}

pub fn level(line: &str) -> Level {
    let l = line.to_lowercase();
    let tag = |names: &[&str]| names.iter().any(|n| l.contains(&format!("[{n}]")));
    // Un niveau écrit par le programme l'emporte sur les mots de la ligne.
    if tag(&["error", "fatal", "err"]) {
        return Level::Error;
    }
    if tag(&["warn", "warning"]) {
        return Level::Warn;
    }
    if tag(&["info", "debug", "trace"]) {
        return Level::Info;
    }
    let l = ["failed=0", "errors=0", "0 errors", "0 failed", "error=0"].iter().fold(l.clone(), |s, x| s.replace(x, ""));
    if ["error", "fatal", "exception", "crash", "panic", "failed"].iter().any(|k| l.contains(k)) {
        Level::Error
    } else if l.contains("warn") {
        Level::Warn
    } else {
        Level::Info
    }
}

/// La ligne sans ses nombres, pour regrouper les répétitions d'un même message.
fn shape(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            let hex = c == '0' && chars.peek() == Some(&'x');
            if hex {
                chars.next();
            }
            while chars.peek().is_some_and(|n| if hex { n.is_ascii_hexdigit() } else { n.is_ascii_digit() }) {
                chars.next();
            }
            out.push('#');
        } else {
            out.push(c);
        }
    }
    out
}

#[derive(Debug, Serialize)]
pub struct Group {
    pub level: Level,
    pub sample: String,
    pub count: usize,
}

/// Erreurs puis avertissements, les plus répétés d'abord.
pub fn group(text: &str) -> Vec<Group> {
    let mut seen: HashMap<(Level, String), usize> = HashMap::new();
    let mut out: Vec<Group> = vec![];
    for line in text.lines() {
        let lv = level(line);
        if lv == Level::Info {
            continue;
        }
        let i = *seen.entry((lv, shape(line))).or_insert_with(|| {
            out.push(Group { level: lv, sample: line.chars().take(500).collect(), count: 0 });
            out.len() - 1
        });
        out[i].count += 1;
    }
    out.sort_by_key(|g| (g.level != Level::Error, usize::MAX - g.count));
    out.truncate(100);
    out
}

/// Fin d'un fichier, au plus `max` octets, sans la première ligne coupée.
fn end_of(path: &Path, max: u64) -> Result<(String, u64)> {
    let mut f = fs::File::open(path).context("Journal illisible")?;
    let len = f.metadata()?.len();
    let start = len.saturating_sub(max);
    f.seek(SeekFrom::Start(start))?;
    let mut bytes = vec![];
    f.take(max).read_to_end(&mut bytes)?;
    let end = start + bytes.len() as u64;
    let skip = if start > 0 { bytes.iter().position(|b| *b == b'\n').map_or(0, |p| p + 1) } else { 0 };
    Ok((String::from_utf8_lossy(&bytes[skip..]).into_owned(), end))
}

fn lines(text: &str) -> Vec<Line> {
    text.lines().map(|l| Line { level: level(l), text: l.chars().take(2000).collect() }).collect()
}

pub fn tail(path: &Path, offset: u64) -> Result<Value> {
    let mut f = fs::File::open(path).context("Journal illisible")?;
    let len = f.metadata()?.len();
    // Premier appel, journal recréé, ou trop de retard : on repart de la fin.
    let reset = offset == 0 || offset > len || len - offset > CHUNK;
    if reset {
        let (text, end) = end_of(path, CHUNK)?;
        return Ok(json!({"offset": end, "reset": true, "lines": lines(&text)}));
    }
    f.seek(SeekFrom::Start(offset))?;
    let mut bytes = vec![];
    f.take(CHUNK).read_to_end(&mut bytes)?;
    // Une ligne en cours d'écriture sera lue au prochain passage.
    let complete = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |p| p + 1);
    Ok(json!({"offset": offset + complete as u64, "reset": false, "lines": lines(&String::from_utf8_lossy(&bytes[..complete]))}))
}

fn log_path(conn: &Connection, build_id: i64, path: &str) -> Result<std::path::PathBuf> {
    let p = std::path::PathBuf::from(path);
    if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("log")) {
        bail!("Seuls les journaux .log sont lus ici.");
    }
    tools::ensure_owned(conn, build_id, &p)?;
    Ok(p)
}

/// Mods dont un nom de fichier apparaît dans les erreurs. Une mention n'établit pas la cause.
fn mentioned(conn: &Connection, build_id: i64, groups: &[Group]) -> Result<Vec<Value>> {
    let texts: Vec<(String, usize)> = groups.iter().map(|g| (g.sample.to_lowercase(), g.count)).collect();
    let mut out = vec![];
    for m in mods::list(conn, Some(build_id))? {
        let names: Vec<String> = m
            .files
            .iter()
            .filter_map(|f| Path::new(&f.rel).file_name().map(|n| n.to_string_lossy().to_lowercase().trim_end_matches(".disabled").to_string()))
            .filter(|n| n.len() >= 6 && n.contains('.'))
            .collect();
        let count: usize = texts.iter().filter(|(t, _)| names.iter().any(|n| t.contains(n))).map(|(_, c)| c).sum();
        if count > 0 {
            out.push(json!({"name": m.name, "enabled": m.enabled, "count": count}));
        }
    }
    Ok(out)
}

fn search(conn: &Connection, build_id: i64, query: &str) -> Result<Vec<Value>> {
    let q = query.trim().to_lowercase();
    if q.chars().count() < 2 {
        bail!("Saisissez au moins deux caractères.");
    }
    let mut out = vec![];
    for file in tools::logs(conn, build_id)?.into_iter().take(60) {
        let Ok((text, _)) = end_of(Path::new(&file.path), ANALYZED) else { continue };
        for line in text.lines().rev().filter(|l| l.to_lowercase().contains(&q)).take(100) {
            out.push(json!({"path": file.path, "level": level(line), "text": line.chars().take(500).collect::<String>()}));
        }
        if out.len() >= 300 {
            break;
        }
    }
    Ok(out)
}

// ───────────── Plantages (journal « Application » de Windows) ─────────────

#[derive(Debug, Serialize, PartialEq)]
pub struct Crash {
    pub time: i64,
    /// `crash` (1000) ou `hang` (1002).
    pub kind: String,
    pub app: String,
    pub module: String,
    pub code: String,
    pub offset: String,
    pub meaning: String,
}

/// Codes d'exception Windows documentés (NTSTATUS).
pub fn meaning(code: &str) -> &'static str {
    match code.trim_start_matches("0x").to_lowercase().as_str() {
        "c0000005" => "Violation d'accès mémoire.",
        "c000001d" => "Instruction processeur non reconnue.",
        "c00000fd" => "Dépassement de pile.",
        "c0000135" => "Une DLL nécessaire est introuvable.",
        "c000007b" => "Fichier exécutable ou DLL invalide (souvent 32/64 bits).",
        "c0000142" => "Une DLL n'a pas pu s'initialiser.",
        "c0000374" => "Mémoire interne (tas) corrompue.",
        "c0000409" => "Arrêt immédiat demandé par le programme ou corruption de pile.",
        "c0000017" => "Mémoire insuffisante.",
        "e06d7363" => "Exception C++ non gérée.",
        _ => "",
    }
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// Texte compris entre la première balise ouvrante `<tag` et sa fermeture.
fn element<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let rest = &xml[xml.find(&format!("<{tag}"))?..];
    let rest = &rest[rest.find('>')? + 1..];
    Some(&rest[..rest.find(&format!("</{tag}>"))?])
}

/// Lit la sortie XML de `wevtutil`, en gardant les événements des programmes `exes`.
pub fn parse_crashes(xml: &str, exes: &[String]) -> Vec<Crash> {
    xml.split("</Event>")
        .filter_map(|event| {
            let id = element(event, "EventID")?;
            let kind = match (id, event.contains("Application Error"), event.contains("Application Hang")) {
                ("1000", true, _) => "crash",
                ("1002", _, true) => "hang",
                _ => return None,
            };
            let mut data = vec![];
            let mut rest = element(event, "EventData")?;
            while let Some(i) = rest.find("<Data") {
                rest = &rest[i..];
                let close = rest.find('>')?;
                if rest[..close].ends_with('/') {
                    data.push(String::new());
                    rest = &rest[close + 1..];
                } else {
                    let end = rest.find("</Data>")?;
                    data.push(unescape(&rest[close + 1..end]));
                    rest = &rest[end + 7..];
                }
            }
            let field = |i: usize| data.get(i).cloned().unwrap_or_default();
            let app = field(0);
            if !exes.iter().any(|x| x.eq_ignore_ascii_case(&app)) {
                return None;
            }
            let time = event.split("SystemTime=").nth(1).and_then(|s| s.get(1..s[1..].find(['\'', '"'])? + 1))?;
            let (module, code, offset) = if kind == "crash" { (field(3), field(6), field(7)) } else { Default::default() };
            Some(Crash {
                time: chrono::DateTime::parse_from_rfc3339(time).ok()?.timestamp(),
                kind: kind.into(),
                app,
                module,
                meaning: meaning(&code).into(),
                code,
                offset,
            })
        })
        .collect()
}

fn file_name(path: &str) -> Option<String> {
    Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned())
}

/// Commande fixe : aucune valeur de l'interface n'y entre.
fn crashes(b: &builds::Build) -> Result<Vec<Crash>> {
    let out = Command::new("wevtutil.exe")
        .args(["qe", "Application", "/q:*[System[(EventID=1000 or EventID=1002)]]", "/f:xml", "/rd:true", "/c:500"])
        .creation_flags(0x0800_0000)
        .output()
        .context("Lecture du journal Windows impossible")?;
    if !out.status.success() {
        bail!("Lecture du journal Windows impossible : {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let exes: Vec<String> = [&b.engine_exe, &b.launch_exe].into_iter().filter_map(|p| file_name(p)).collect();
    Ok(parse_crashes(&String::from_utf8_lossy(&out.stdout), &exes))
}

// ───────────── Activité ─────────────

fn activity(b: &builds::Build, since: i64) -> Value {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut system = System::new();
    let what = ProcessRefreshKind::nothing().with_cpu().with_memory().with_exe(UpdateKind::OnlyIfNotSet);
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, what);
    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, what);
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
    let root = format!("{}\\", b.runtime_dir.replace('/', "\\").trim_end_matches('\\').to_lowercase());
    let processes: Vec<Value> = system
        .processes()
        .values()
        .filter_map(|p| {
            let exe = p.exe()?.to_string_lossy().into_owned();
            let ours = exe.replace('/', "\\").to_lowercase().starts_with(&root) || process::same_path(&exe, &b.engine_exe) || process::same_path(&exe, &b.launch_exe);
            ours.then(|| json!({"pid": p.pid().as_u32(), "name": p.name().to_string_lossy(), "cpu": p.cpu_usage() / cores, "memory": p.memory(), "seconds": p.run_time()}))
        })
        .collect();
    let mut files: Vec<(i64, u64, String)> = [&b.runtime_dir]
        .into_iter()
        .chain(&b.save_paths)
        .filter(|d| !d.is_empty())
        .flat_map(|d| fsx::list_files(Path::new(d)).into_iter().filter(|e| e.mtime >= since).map(|e| (e.mtime, e.size, Path::new(d).join(&e.rel).display().to_string())))
        .collect();
    files.sort_by(|a, b| b.cmp(a));
    files.dedup_by(|a, b| a.2 == b.2);
    let total = files.len();
    let files: Vec<Value> = files.into_iter().take(100).map(|(mtime, size, path)| json!({"mtime": mtime, "size": size, "path": path})).collect();
    json!({"processes": processes, "files": files, "total": total})
}

// ───────────── Rapport ─────────────

/// Le nom du compte Windows n'a pas à figurer dans un rapport qu'on partage.
pub fn anonymize(text: &str, profile: &str) -> String {
    if profile.len() < 4 {
        return text.to_string();
    }
    let mut out = text.to_string();
    for p in [profile.to_string(), profile.replace('\\', "/")] {
        let needle = p.to_ascii_lowercase();
        let mut from = 0;
        while let Some(i) = out[from..].to_ascii_lowercase().find(&needle) {
            out.replace_range(from + i..from + i + needle.len(), "%USERPROFILE%");
            from += i + "%USERPROFILE%".len();
        }
    }
    out
}

fn report(ctx: &Ctx, conn: &Connection, build_id: i64) -> Result<String> {
    use std::fmt::Write;
    let b = builds::get(conn, build_id)?;
    let mut s = format!("# Rapport de diagnostic — {}\n\nPortage : {} · version {} · jeu {}\nCréé : {}\n", b.name, b.port, b.version, b.game_version, chrono::Local::now().format("%Y-%m-%d %H:%M"));
    s.push_str("\n## Contrôles\n");
    for c in diagnostics::run(ctx, conn, build_id)? {
        writeln!(s, "- [{}] {} : {}", c.status, c.label, c.detail)?;
    }
    s.push_str("\n## Mods activés\n");
    for m in mods::list(conn, Some(build_id))?.iter().filter(|m| m.enabled && !m.core) {
        writeln!(s, "- {} {}", m.name, m.version)?;
    }
    s.push_str("\n## Conflits et dépendances\n");
    for c in mods::conflicts(conn)?.iter().filter(|c| c.build_id == build_id) {
        writeln!(s, "- {} : {} ({})", c.kind, c.detail, c.mods.join(", "))?;
    }
    s.push_str("\n## Plantages signalés par Windows\n");
    match crashes(&b) {
        Ok(list) if list.is_empty() => s.push_str("Aucun dans le journal Application.\n"),
        Ok(list) => {
            for c in list.iter().take(10) {
                let when = chrono::DateTime::from_timestamp(c.time, 0).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default();
                writeln!(s, "- {when} {} {} module={} code={} {}", c.kind, c.app, c.module, c.code, c.meaning)?;
            }
        }
        Err(e) => writeln!(s, "Indisponible : {e}")?,
    }
    s.push_str("\n## Journaux récents\n");
    for file in tools::logs(conn, build_id)?.into_iter().take(3) {
        writeln!(s, "\n### {}\n", file.path)?;
        let Ok((text, _)) = end_of(Path::new(&file.path), ANALYZED) else { continue };
        for g in group(&text).into_iter().take(15) {
            writeln!(s, "    {}× {}", g.count, g.sample)?;
        }
    }
    Ok(anonymize(&s, &std::env::var("USERPROFILE").unwrap_or_default()))
}

pub fn handle(ctx: &Ctx, conn: &Connection, request: Request) -> Result<Value> {
    use Request as R;
    Ok(match request {
        R::Logs { build_id } => json!(tools::logs(conn, build_id)?),
        R::Tail { build_id, path, offset } => tail(&log_path(conn, build_id, &path)?, offset)?,
        R::Analyze { build_id, path } => {
            let (text, _) = end_of(&log_path(conn, build_id, &path)?, ANALYZED)?;
            let groups = group(&text);
            let mods = mentioned(conn, build_id, &groups)?;
            json!({"groups": groups, "mods": mods, "lines": text.lines().count()})
        }
        R::Search { build_id, query } => json!(search(conn, build_id, &query)?),
        R::Crashes { build_id } => json!(crashes(&builds::get(conn, build_id)?)?),
        R::Activity { build_id, since } => activity(&builds::get(conn, build_id)?, since),
        R::Report { build_id, dest } => {
            if !Path::new(&dest).extension().is_some_and(|x| x.eq_ignore_ascii_case("md")) {
                bail!("Le rapport doit être un fichier .md.");
            }
            fs::write(&dest, report(ctx, conn, build_id)?)?;
            Value::Null
        }
    })
}
