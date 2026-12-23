//! Commandes exposées à l'interface. Chaque opération sensible est validée dans `mandy-core` ;
//! l'interface n'a aucun accès direct au système de fichiers ni au shell.
use base64::Engine;
use crate::perf::{self, Perf};
use mandy_core::fsx::{self, Report};
use mandy_core::{archive, builds, db, diagnostics, downloads, gfx, modlogo, mods, playtime, process, profiles, saves, scanner, snapshots, tools, workspace, debug, explorer, Ctx};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::UpdaterExt;

pub struct App {
    ctx: Ctx,
    pending: Arc<Mutex<Vec<playtime::Pending>>>,
    scan_cancel: Arc<AtomicBool>,
    transfers: Arc<Mutex<HashMap<i64, Arc<AtomicU8>>>>,
    notices: Vec<String>,
    /// Préparations de shaders en cours, par build. Leur processus n'est pas une partie.
    preparing: Preparing,
}

type Preparing = Arc<Mutex<HashMap<i64, std::process::Child>>>;

type R<T> = Result<T, String>;

fn e<T>(r: anyhow::Result<T>) -> R<T> {
    r.map_err(|x| format!("{x:#}"))
}

/// Ouvre la base et exécute une opération.
fn with<T>(app: &App, f: impl FnOnce(&Ctx, &rusqlite::Connection) -> anyhow::Result<T>) -> R<T> {
    let conn = e(app.ctx.db())?;
    e(f(&app.ctx, &conn))
}


/// Paramètres que l'interface a le droit de modifier.
const SETTINGS: &[&str] = &[
    "onboarded", "scan_roots", "downloads_dir", "saves_dir", "snapshots_dir", "auto_save_hours", "backup_before_mod", "dry_run",
    "notifications", "theme", "language", "banner_image", "update_check", "overlay", "perf_record", "perf_interval",
];

#[tauri::command(async)]
fn state(app: State<App>) -> R<Value> {
    with(&app, |ctx, c| {
        let mut settings = serde_json::Map::new();
        for k in SETTINGS {
            if let Some(v) = db::setting(c, k)? {
                settings.insert((*k).into(), v.into());
            }
        }
        mods::sync(c)?;
        let list = builds::list(c)?;
        let procs = process::Watcher::default().list();
        let running: Vec<i64> = list.iter().filter(|b| procs.iter().any(|p| process::same_path(&p.exe, &b.engine_exe))).map(|b| b.id).collect();
        let mut q = c.prepare("SELECT name FROM categories ORDER BY name")?;
        let categories: Vec<String> = q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let mut q = c.prepare("SELECT id,name,url,logo,description,kind,enabled,compat,access FROM sources ORDER BY name")?;
        let sources: Vec<Value> = q
            .query_map([], |r| {
                Ok(json!({"id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "url": r.get::<_, String>(2)?, "logo": r.get::<_, String>(3)?,
                    "description": r.get::<_, String>(4)?, "kind": r.get::<_, String>(5)?, "enabled": r.get::<_, bool>(6)?,
                    "compat": r.get::<_, String>(7)?, "access": r.get::<_, String>(8)?}))
            })?
            .collect::<Result<_, _>>()?;
        let mods = mods::list(c, None)?;
        Ok(json!({
            "builds": list, "running": running, "preparing": app.preparing.lock().unwrap().keys().copied().collect::<Vec<_>>(), "mods": mods, "conflicts": mods::conflicts(c)?, "profiles": profiles::list(c)?,
            "saves": saves::list(c)?, "snapshots": snapshots::list(c)?, "sessions": playtime::sessions(c)?,
            "downloads": downloads::list(c)?, "sources": sources, "categories": categories, "history": tools::history(c, 200)?,
            "settings": settings, "notices": app.notices, "data_dir": ctx.data_dir.display().to_string(),
        }))
    })
}

#[tauri::command(async)]
fn set_setting(app: State<App>, key: String, value: String) -> R<()> {
    with(&app, |_, c| {
        if !SETTINGS.contains(&key.as_str()) {
            anyhow::bail!("Paramètre inconnu : {key}");
        }
        db::set_setting(c, &key, &value)
    })
}

// ───────────── Scan et builds ─────────────

#[tauri::command(async)]
fn scan(handle: AppHandle, app: State<App>, roots: Vec<String>) -> R<scanner::ScanResult> {
    app.scan_cancel.store(false, Ordering::Relaxed);
    let roots: Vec<PathBuf> = roots.into_iter().map(PathBuf::from).filter(|p| p.is_dir()).collect();
    let hints = std::env::var("APPDATA").map(|d| scanner::read_hints(Path::new(&d))).unwrap_or_default();
    e(scanner::scan(&roots, &hints, &app.scan_cancel, |p| {
        let _ = handle.emit("scan-progress", p);
    }))
}

#[tauri::command(async)]
fn scan_cancel(app: State<App>) {
    app.scan_cancel.store(true, Ordering::Relaxed);
}

/// Enregistre les builds validées par l'utilisateur. Aucun fichier du jeu n'est modifié.
#[tauri::command(async)]
fn import_scan(app: State<App>, runtimes: Vec<scanner::Runtime>) -> R<Vec<String>> {
    with(&app, |_, c| {
        let mut messages = vec![];
        for r in &runtimes {
            match builds::save(c, &builds::from_runtime(r)) {
                Ok(id) => {
                    let n = mods::discover(c, id)?;
                    messages.push(format!("{} ajoutée, {n} mod(s) détecté(s)", r.name));
                }
                Err(x) => messages.push(format!("{} : {x:#}", r.name)),
            }
        }
        Ok(messages)
    })
}

#[tauri::command(async)]
fn save_build(app: State<App>, build: builds::Build) -> R<i64> {
    with(&app, |_, c| builds::save(c, &build))
}

#[tauri::command(async)]
fn remove_build(app: State<App>, id: i64) -> R<()> {
    with(&app, |_, c| builds::remove(c, id))
}

#[tauri::command(async)]
fn executables(dir: String) -> Vec<String> {
    scanner::executables(Path::new(&dir))
}

#[tauri::command(async)]
fn compare_builds(app: State<App>, a: String, b: String, hashes: bool) -> R<builds::Comparison> {
    with(&app, |_, c| builds::compare(c, Path::new(&a), Path::new(&b), hashes))
}

#[tauri::command(async)]
fn top_entries(dir: String) -> R<Vec<builds::TopEntry>> {
    e(builds::top_entries(Path::new(&dir)))
}

#[tauri::command(async)]
fn largest_files(dir: String) -> Vec<tools::FileRef> {
    tools::largest_files(Path::new(&dir), 40)
}

#[tauri::command(async)]
fn clone_build(app: State<App>, id: i64, dest: String, items: Vec<String>, name: String, dry: bool) -> R<Report> {
    with(&app, |ctx, c| builds::clone(ctx, c, id, Path::new(&dest), &items, &name, dry))
}

// ───────────── Lancement ─────────────

#[derive(Serialize)]
struct Launch {
    needs_confirm: bool,
    exe: String,
    hash: String,
    args: Vec<String>,
}

#[tauri::command(async)]
fn launch(app: State<App>, build_id: i64, profile_id: Option<i64>, confirm_hash: Option<String>) -> R<Launch> {
    with(&app, |ctx, c| {
        if !app.preparing.lock().unwrap().is_empty() {
            anyhow::bail!("Préparation des shaders en cours : attendez la fin ou arrêtez-la.");
        }
        let b = builds::get(c, build_id)?;
        let profile = profile_id.or(b.active_profile_id).map(|id| profiles::get(c, id)).transpose()?;
        if profile.as_ref().is_some_and(|p| p.build_id != b.id) {
            anyhow::bail!("Ce profil appartient à une autre build.");
        }
        let mut args = b.args.clone();
        args.extend(profile.iter().flat_map(|p| p.args.clone()));
        // Premier lancement, ou exécutable remplacé : confirmation de l'empreinte.
        let hash = fsx::hash_cached(c, Path::new(&b.launch_exe))?;
        let trusted: Option<String> = c.query_row("SELECT trusted_hash FROM builds WHERE id=?1", [b.id], |r| r.get(0))?;
        if trusted.as_deref() != Some(&hash) && confirm_hash.as_deref() != Some(&hash) {
            return Ok(Launch { needs_confirm: true, exe: b.launch_exe, hash, args });
        }
        c.execute("UPDATE builds SET trusted_hash=?2 WHERE id=?1", rusqlite::params![b.id, hash])?;
        if process::Watcher::default().list().iter().any(|p| process::same_path(&p.exe, &b.launch_exe) || process::same_path(&p.exe, &b.engine_exe)) {
            anyhow::bail!("{} est déjà en cours d'exécution.", b.name);
        }
        if let Some(p) = &profile {
            if Some(p.id) != b.active_profile_id || profile_id.is_some() {
                profiles::activate(ctx, c, p.id, false)?;
            }
        }
        process::spawn(Path::new(&b.launch_exe), &args, Path::new(&b.work_dir), &b.env)?;
        let mut pending = app.pending.lock().unwrap();
        pending.retain(|p| p.build_id != b.id);
        pending.push(playtime::Pending { build_id: b.id, at: db::now(), profile: profile.map(|p| p.name).unwrap_or_default() });
        db::log(c, "launch", &format!("Lanceur démarré : {}", b.name), Some(b.id))?;
        Ok(Launch { needs_confirm: false, exe: b.launch_exe, hash, args })
    })
}

#[tauri::command(async)]
fn close_game(app: State<App>, build_id: i64) -> R<usize> {
    with(&app, |_, c| {
        let b = builds::get(c, build_id)?;
        Ok(process::kill(&b.engine_exe))
    })
}

fn appdata(handle: &AppHandle) -> R<PathBuf> {
    handle.path().data_dir().map_err(|x| x.to_string())
}

#[tauri::command(async)]
fn gfx_get(app: State<App>, handle: AppHandle, build_id: i64) -> R<gfx::Gfx> {
    let dir = appdata(&handle)?;
    with(&app, |_, c| gfx::read(&dir, &builds::get(c, build_id)?.engine_exe))
}

#[tauri::command(async)]
fn gfx_save(app: State<App>, handle: AppHandle, build_id: i64, settings: std::collections::BTreeMap<String, String>, launch: serde_json::Map<String, serde_json::Value>) -> R<()> {
    let dir = appdata(&handle)?;
    with(&app, |ctx, c| gfx::save(ctx, c, &dir, build_id, &settings, &launch))
}

#[derive(Clone, Serialize)]
struct PrepareEvent {
    build_id: i64,
    line: String,
    done: bool,
    ok: bool,
}

/// Retire les séquences de couleur des journaux du moteur.
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut escape = false;
    for ch in line.chars() {
        match ch {
            '\u{1b}' => escape = true,
            c if escape => escape = !c.is_ascii_alphabetic(),
            c => out.push(c),
        }
    }
    out.chars().take(220).collect()
}

fn relay(stream: impl std::io::Read + Send + 'static, handle: AppHandle, build_id: i64) {
    use std::io::BufRead;
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(stream).split(b'\n').map_while(Result::ok) {
            let line = plain(String::from_utf8_lossy(&line).trim());
            if !line.is_empty() {
                let _ = handle.emit("prepare", PrepareEvent { build_id, line, done: false, ok: false });
            }
        }
    });
}

#[tauri::command(async)]
fn shaders_prepare(app: State<App>, handle: AppHandle, build_id: i64, mode: String, confirm_hash: Option<String>) -> R<Launch> {
    let dir = appdata(&handle)?;
    let preparing = app.preparing.clone();
    with(&app, |_, c| {
        let b = builds::get(c, build_id)?;
        let p = gfx::prepare(&dir, &b.engine_exe, &mode)?;
        let mut map = preparing.lock().unwrap();
        if !map.is_empty() {
            anyhow::bail!("Une préparation est déjà en cours.");
        }
        builds::ensure_stopped(&b)?;
        // Même règle que pour Jouer : premier lancement ou moteur remplacé, on confirme l'empreinte.
        let hash = fsx::hash_cached(c, &p.exe)?;
        let key = format!("trusted_engine_{build_id}");
        if db::setting(c, &key)?.as_deref() != Some(hash.as_str()) && confirm_hash.as_deref() != Some(hash.as_str()) {
            return Ok(Launch { needs_confirm: true, exe: b.engine_exe, hash, args: p.args });
        }
        db::set_setting(c, &key, &hash)?;
        use std::os::windows::process::CommandExt;
        use std::process::Stdio;
        let mut child = std::process::Command::new(&p.exe)
            .args(&p.args)
            .envs(&p.env)
            .current_dir(p.exe.parent().unwrap_or(Path::new(".")))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(0x0800_0000) // sans fenêtre de console
            .spawn()?;
        relay(child.stdout.take().unwrap(), handle.clone(), build_id);
        relay(child.stderr.take().unwrap(), handle.clone(), build_id);
        map.insert(build_id, child);
        drop(map);
        let (preparing, handle) = (preparing.clone(), handle.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let mut map = preparing.lock().unwrap();
            let Some(child) = map.get_mut(&build_id) else { return };
            let status = match child.try_wait() {
                Ok(None) => continue,
                Ok(Some(s)) => Some(s),
                Err(_) => None,
            };
            map.remove(&build_id);
            drop(map);
            let ok = status.is_some_and(|s| s.success());
            let line = if ok { "Shaders prêts.".into() } else { format!("Préparation arrêtée ({})", status.map_or("état inconnu".into(), |s| s.to_string())) };
            let _ = handle.emit("prepare", PrepareEvent { build_id, line, done: true, ok });
            let _ = handle.emit("changed", ());
            return;
        });
        db::log(c, "launch", &format!("Préparation des shaders : {}", b.name), Some(build_id))?;
        Ok(Launch { needs_confirm: false, exe: b.engine_exe, hash, args: p.args })
    })
}

#[tauri::command(async)]
fn shaders_cancel(app: State<App>, build_id: i64) -> R<()> {
    if let Some(child) = app.preparing.lock().unwrap().get_mut(&build_id) {
        child.kill().map_err(|x| x.to_string())?;
    }
    Ok(())
}

#[tauri::command(async)]
fn open_folder(path: String) -> R<()> {
    let p = Path::new(&path);
    let dir = if p.is_dir() { p } else { p.parent().ok_or("Chemin invalide")? };
    if !dir.is_dir() {
        return Err("Dossier introuvable".into());
    }
    let dir: PathBuf = dir.components().collect(); // séparateurs Windows
    std::process::Command::new("explorer.exe").arg(dir).spawn().map(|_| ()).map_err(|x| x.to_string())
}

#[tauri::command(async)]
fn open_url(url: String) -> R<()> {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c == '"') {
        return Err("Seules les adresses https sont ouvertes.".into());
    }
    std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", &url]).spawn().map(|_| ()).map_err(|x| x.to_string())
}

// ───────────── Mods et profils ─────────────

#[tauri::command(async)]
fn mod_preview(source: String) -> R<mods::Plan> {
    e(mods::preview(Path::new(&source)))
}

#[tauri::command(async)]
fn archive_list(source: String) -> R<Vec<archive::Item>> {
    e(archive::list(Path::new(&source)))
}

/// Sauvegarde de précaution avant une modification de mods, si l'option est active.
fn safety_save(ctx: &Ctx, c: &rusqlite::Connection, build_id: i64, reason: &str) -> anyhow::Result<()> {
    let b = builds::get(c, build_id)?;
    if db::setting(c, "backup_before_mod")?.as_deref() != Some("0") && b.save_paths.iter().any(|p| Path::new(p).exists()) {
        saves::create(ctx, c, build_id, "", reason)?;
    }
    Ok(())
}

#[tauri::command(async)]
fn mod_install(app: State<App>, request: mods::InstallRequest, dry: bool) -> R<Report> {
    with(&app, |ctx, c| {
        if !dry {
            safety_save(ctx, c, request.build_id, "avant installation")?;
        }
        mods::install(ctx, c, &request, dry)
    })
}

#[tauri::command(async)]
fn mod_set_enabled(app: State<App>, id: i64, enabled: bool, dry: bool) -> R<Report> {
    with(&app, |ctx, c| mods::set_enabled(ctx, c, &[(id, enabled)], dry))
}

#[tauri::command(async)]
fn mod_uninstall(app: State<App>, id: i64, dry: bool) -> R<Report> {
    with(&app, |ctx, c| mods::uninstall(ctx, c, id, dry))
}

#[tauri::command(async)]
fn mod_update(app: State<App>, item: mods::Mod) -> R<()> {
    with(&app, |_, c| mods::update_meta(c, &item))
}

#[tauri::command(async)]
fn mod_discover(app: State<App>, build_id: i64) -> R<usize> {
    with(&app, |_, c| mods::discover(c, build_id))
}

#[tauri::command(async)]
fn mods_set_enabled(app: State<App>, ids: Vec<i64>, enabled: bool, dry: bool) -> R<Report> {
    with(&app, |ctx, c| {
        let changes: Vec<(i64, bool)> = ids.iter().map(|id| (*id, enabled)).collect();
        mods::set_enabled(ctx, c, &changes, dry)
    })
}

#[tauri::command(async)]
fn mods_uninstall(app: State<App>, ids: Vec<i64>, dry: bool) -> R<Report> {
    with(&app, |ctx, c| mods::uninstall_many(ctx, c, &ids, dry))
}

#[tauri::command(async)]
fn mod_logo(app: State<App>, id: i64) -> R<Option<Value>> {
    with(&app, |_, c| {
        Ok(modlogo::find(&mods::get(c, id)?).map(|l| {
            json!({ "src": format!("data:{};base64,{}", l.mime, base64::engine::general_purpose::STANDARD.encode(l.bytes)), "from": l.from })
        }))
    })
}

#[tauri::command(async)]
fn mod_history(app: State<App>, id: i64) -> R<Vec<(i64, String)>> {
    with(&app, |_, c| mods::history(c, id))
}

#[tauri::command(async)]
fn mod_list_export(app: State<App>, build_id: i64, path: String) -> R<()> {
    if !path.to_lowercase().ends_with(".json") {
        return Err("Le fichier exporté doit être un .json.".into());
    }
    with(&app, |_, c| Ok(std::fs::write(&path, mods::export_list(c, build_id)?)?))
}

#[tauri::command(async)]
fn mod_list_import(app: State<App>, build_id: i64, path: String, dry: bool) -> R<Report> {
    with(&app, |ctx, c| {
        if std::fs::metadata(&path)?.len() > 4 << 20 {
            anyhow::bail!("Fichier trop volumineux.");
        }
        mods::import_list(ctx, c, build_id, &std::fs::read_to_string(&path)?, dry)
    })
}

#[tauri::command(async)]
fn perf_live(app: State<App>, perf_state: State<Perf>) -> R<Value> {
    let mut live = perf_state.live();
    with(&app, |_, c| {
        live["presentmon"] = db::setting(c, "presentmon_path")?.unwrap_or_default().into();
        Ok(live)
    })
}

#[tauri::command(async)]
fn perf_sessions(app: State<App>) -> R<Vec<Value>> {
    with(&app, |_, c| mandy_core::modules::perf::list(c))
}

#[tauri::command(async)]
fn perf_points(app: State<App>, id: i64) -> R<Vec<Value>> {
    with(&app, |_, c| mandy_core::modules::perf::points(c, id))
}

#[tauri::command(async)]
fn perf_remove(app: State<App>, perf_state: State<Perf>, id: i64) -> R<()> {
    if perf_state.live()["recording"] == id {
        return Err("Cette session est en cours d'enregistrement.".into());
    }
    with(&app, |_, c| mandy_core::modules::perf::remove(c, id))
}

#[tauri::command(async)]
fn perf_export(app: State<App>, id: i64, format: String, path: String) -> R<()> {
    if !["csv", "json", "html"].contains(&format.as_str()) || !path.to_lowercase().ends_with(&format!(".{format}")) {
        return Err("Le nom du fichier doit correspondre au format choisi.".into());
    }
    with(&app, |_, c| Ok(std::fs::write(&path, mandy_core::modules::perf::export(c, id, &format)?)?))
}

#[tauri::command(async)]
fn perf_record(app: State<App>, perf_state: State<Perf>, build_id: i64, seconds: u64) -> R<()> {
    with(&app, |_, c| builds::get(c, build_id))?;
    perf_state.record(build_id, seconds.min(4 * 3600));
    Ok(())
}

#[tauri::command(async)]
fn perf_stop(perf_state: State<Perf>) {
    perf_state.stop();
}

#[tauri::command(async)]
fn perf_presentmon(app: State<App>, path: String) -> R<()> {
    with(&app, |_, c| perf::set_presentmon(c, &path))
}

#[tauri::command(async)]
fn overlay_toggle(app: State<App>, handle: AppHandle) -> R<bool> {
    e(perf::toggle(&handle, &app.ctx))
}

#[tauri::command(async)]
fn overlay_edit(app: State<App>, handle: AppHandle, perf_state: State<Perf>, on: bool) -> R<()> {
    e(perf::edit(&handle, &app.ctx, &perf_state, on))
}

#[tauri::command(async)]
fn overlay_config(app: State<App>) -> R<Value> {
    with(&app, |_, c| Ok(perf::config(c)))
}

#[tauri::command(async)]
fn overlay_apply(app: State<App>, handle: AppHandle, perf_state: State<Perf>) -> R<()> {
    e(perf::apply(&handle, &app.ctx, &perf_state))
}

/// Atelier de mods. Les actions possibles sont celles de `workspace::Request`, rien d'autre.
#[tauri::command(async)]
fn dev(handle: AppHandle, request: workspace::Request) -> R<Value> {
    let root = handle.path().document_dir().map_err(|x| x.to_string())?.join("Mandy Swapper").join("Projets");
    e(workspace::handle(&root, request))
}

/// Centre de débogage : lecture seule, hormis le rapport enregistré à l'endroit choisi.
#[tauri::command(async)]
fn debug(app: State<App>, request: debug::Request) -> R<Value> {
    with(&app, |ctx, c| debug::handle(ctx, c, request))
}

/// Explorateur de données : seule la référence d'intégrité est écrite, dans les données de Mandy.
#[tauri::command(async)]
fn explore(app: State<App>, request: explorer::Request) -> R<Value> {
    with(&app, |ctx, c| explorer::handle(ctx, c, request))
}

#[tauri::command(async)]
fn category_set(app: State<App>, name: String, remove: bool) -> R<()> {
    with(&app, |_, c| {
        if remove {
            c.execute("UPDATE mods SET category='Divers' WHERE category=?1", [&name])?;
            c.execute("DELETE FROM categories WHERE name=?1 AND name NOT IN ('Divers','Composant du port')", [&name])?;
        } else if !name.trim().is_empty() {
            c.execute("INSERT OR IGNORE INTO categories VALUES(?1)", [name.trim()])?;
        }
        Ok(())
    })
}

#[tauri::command(async)]
fn profile_save(app: State<App>, profile: profiles::Profile) -> R<i64> {
    with(&app, |_, c| profiles::save(c, &profile))
}

#[tauri::command(async)]
fn profile_remove(app: State<App>, id: i64) -> R<()> {
    with(&app, |_, c| profiles::remove(c, id))
}

#[tauri::command(async)]
fn profile_activate(app: State<App>, id: i64, dry: bool) -> R<Report> {
    with(&app, |ctx, c| {
        if !dry {
            safety_save(ctx, c, profiles::get(c, id)?.build_id, "avant changement de profil")?;
        }
        profiles::activate(ctx, c, id, dry)
    })
}

#[tauri::command(async)]
fn profile_export(app: State<App>, id: i64, path: String) -> R<()> {
    with(&app, |_, c| Ok(std::fs::write(json_path(&path)?, profiles::export(c, id)?)?))
}

#[tauri::command(async)]
fn profile_import(app: State<App>, build_id: i64, path: String) -> R<Vec<String>> {
    with(&app, |_, c| profiles::import(c, build_id, &read_small(&json_path(&path)?)?))
}

/// Les exports/imports texte se limitent à des fichiers .json ou .md choisis par l'utilisateur.
fn json_path(path: &str) -> anyhow::Result<PathBuf> {
    let p = PathBuf::from(path);
    if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json") || x.eq_ignore_ascii_case("md")) {
        anyhow::bail!("Extension attendue : .json ou .md");
    }
    Ok(p)
}

fn read_small(path: &Path) -> anyhow::Result<String> {
    if std::fs::metadata(path)?.len() > 4 << 20 {
        anyhow::bail!("Fichier trop volumineux.");
    }
    Ok(std::fs::read_to_string(path)?)
}

// ───────────── Sauvegardes et snapshots ─────────────

#[tauri::command(async)]
fn save_create(app: State<App>, build_id: i64, name: String) -> R<i64> {
    with(&app, |ctx, c| saves::create(ctx, c, build_id, &name, "manuelle"))
}

#[tauri::command(async)]
fn save_restore(app: State<App>, id: i64, dry: bool) -> R<Report> {
    with(&app, |ctx, c| saves::restore(ctx, c, id, dry))
}

#[tauri::command(async)]
fn save_rename(app: State<App>, id: i64, name: String) -> R<()> {
    with(&app, |_, c| saves::rename(c, id, &name))
}

#[tauri::command(async)]
fn save_remove(app: State<App>, id: i64) -> R<()> {
    with(&app, |_, c| saves::remove(c, id))
}

#[tauri::command(async)]
fn save_export(app: State<App>, id: i64, path: String) -> R<()> {
    with(&app, |_, c| saves::export(c, id, Path::new(&path)))
}

#[tauri::command(async)]
fn save_import(app: State<App>, build_id: i64, path: String) -> R<i64> {
    with(&app, |ctx, c| saves::import(ctx, c, build_id, Path::new(&path)))
}

#[tauri::command(async)]
fn snapshot_create(app: State<App>, build_id: i64, name: String, include_game: bool) -> R<i64> {
    with(&app, |ctx, c| snapshots::create(ctx, c, build_id, &name, "manuel", include_game))
}

#[tauri::command(async)]
fn snapshot_compare(app: State<App>, id: i64) -> R<Vec<snapshots::Delta>> {
    with(&app, |_, c| snapshots::compare(c, id))
}

#[tauri::command(async)]
fn snapshot_restore(app: State<App>, id: i64, remove_added: bool, dry: bool) -> R<Report> {
    with(&app, |ctx, c| snapshots::restore(ctx, c, id, remove_added, dry))
}

#[tauri::command(async)]
fn snapshot_remove(app: State<App>, id: i64) -> R<()> {
    with(&app, |ctx, c| snapshots::remove(ctx, c, id))
}

// ───────────── Téléchargements et sources ─────────────

fn start_transfer(handle: AppHandle, app: &App, id: i64) {
    let control = Arc::new(AtomicU8::new(downloads::RUN));
    {
        let mut t = app.transfers.lock().unwrap();
        if t.contains_key(&id) {
            return;
        }
        t.insert(id, control.clone());
    }
    let (ctx, transfers) = (app.ctx.clone(), app.transfers.clone());
    std::thread::spawn(move || {
        if let Ok(conn) = ctx.db() {
            let _ = downloads::run(&conn, id, &control, |received, total, speed| {
                let _ = handle.emit("download-progress", json!({"id": id, "received": received, "total": total, "speed": speed}));
            });
        }
        transfers.lock().unwrap().remove(&id);
        let _ = handle.emit("changed", ());
    });
}

#[tauri::command(async)]
fn download_add(handle: AppHandle, app: State<App>, url: String, expected: String) -> R<i64> {
    let id = with(&app, |ctx, c| downloads::add(ctx, c, url.trim(), &expected))?;
    start_transfer(handle, &app, id);
    Ok(id)
}

#[tauri::command(async)]
fn download_resume(handle: AppHandle, app: State<App>, id: i64) {
    start_transfer(handle, &app, id);
}

#[tauri::command(async)]
fn download_control(app: State<App>, id: i64, cancel: bool) -> R<()> {
    if let Some(c) = app.transfers.lock().unwrap().get(&id) {
        c.store(if cancel { downloads::CANCEL } else { downloads::PAUSE }, Ordering::Relaxed);
        return Ok(());
    }
    with(&app, |_, c| {
        if cancel {
            downloads::remove(c, id, false)?;
        }
        Ok(())
    })
}

#[tauri::command(async)]
fn download_remove(app: State<App>, id: i64, delete_file: bool) -> R<()> {
    if app.transfers.lock().unwrap().contains_key(&id) {
        return Err("Mettez d'abord ce téléchargement en pause.".into());
    }
    with(&app, |_, c| downloads::remove(c, id, delete_file))
}

#[derive(serde::Deserialize)]
struct Source {
    id: i64,
    name: String,
    url: String,
    logo: String,
    description: String,
    kind: String,
    enabled: bool,
    compat: String,
    access: String,
}

#[tauri::command(async)]
fn source_save(app: State<App>, s: Source) -> R<()> {
    with(&app, |_, c| {
        if s.name.trim().is_empty() || !s.url.starts_with("https://") {
            anyhow::bail!("Nom et adresse https:// obligatoires.");
        }
        let p = rusqlite::params![s.name, s.url, s.logo, s.description, s.kind, s.enabled, s.compat, s.access];
        if s.id == 0 {
            c.execute("INSERT INTO sources(name,url,logo,description,kind,enabled,compat,access) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)", p)?;
        } else {
            let mut all = p.to_vec();
            all.push(&s.id);
            c.execute("UPDATE sources SET name=?1,url=?2,logo=?3,description=?4,kind=?5,enabled=?6,compat=?7,access=?8 WHERE id=?9", all.as_slice())?;
        }
        Ok(())
    })
}

#[tauri::command(async)]
fn source_remove(app: State<App>, id: i64) -> R<()> {
    with(&app, |_, c| Ok(c.execute("DELETE FROM sources WHERE id=?1", [id]).map(|_| ())?))
}

// ───────────── Diagnostic et outils ─────────────

#[tauri::command(async)]
fn diagnose(app: State<App>, build_id: i64) -> R<Vec<diagnostics::Check>> {
    with(&app, |ctx, c| diagnostics::run(ctx, c, build_id))
}

#[tauri::command(async)]
fn logs(app: State<App>, build_id: i64) -> R<Vec<tools::FileRef>> {
    with(&app, |_, c| tools::logs(c, build_id))
}

#[tauri::command(async)]
fn read_log(app: State<App>, build_id: i64, path: String) -> R<tools::LogView> {
    with(&app, |_, c| tools::read_log(c, build_id, Path::new(&path)))
}

#[tauri::command(async)]
fn read_config(app: State<App>, build_id: i64, path: String) -> R<String> {
    with(&app, |_, c| tools::read_config(c, build_id, Path::new(&path)))
}

#[tauri::command(async)]
fn write_config(app: State<App>, build_id: i64, path: String, content: String) -> R<String> {
    with(&app, |ctx, c| tools::write_config(ctx, c, build_id, Path::new(&path), &content))
}

#[tauri::command(async)]
fn temp_files(app: State<App>) -> R<Vec<tools::FileRef>> {
    with(&app, |ctx, c| tools::temp_files(ctx, c))
}

#[tauri::command(async)]
fn clean(app: State<App>, selected: Vec<String>) -> R<(usize, u64)> {
    with(&app, |ctx, c| tools::clean(ctx, c, &selected))
}

#[tauri::command(async)]
fn export_report(app: State<App>, path: String) -> R<()> {
    with(&app, |ctx, c| Ok(std::fs::write(json_path(&path)?, tools::report(ctx, c)?)?))
}

#[tauri::command(async)]
fn export_config(app: State<App>, path: String) -> R<()> {
    with(&app, |_, c| {
        let mut settings = serde_json::Map::new();
        for k in SETTINGS {
            if let Some(v) = db::setting(c, k)? {
                settings.insert((*k).into(), v.into());
            }
        }
        Ok(std::fs::write(json_path(&path)?, serde_json::to_string_pretty(&json!({"settings": settings, "builds": builds::list(c)?}))?)?)
    })
}

/// Les builds importées redemandent une confirmation avant leur premier lancement.
#[tauri::command(async)]
fn import_config(app: State<App>, path: String) -> R<Vec<String>> {
    with(&app, |_, c| {
        let v: Value = serde_json::from_str(&read_small(&json_path(&path)?)?)?;
        let mut out = vec![];
        for (k, val) in v["settings"].as_object().into_iter().flatten() {
            if let (true, Some(s)) = (SETTINGS.contains(&k.as_str()), val.as_str()) {
                db::set_setting(c, k, s)?;
            }
        }
        for b in v["builds"].as_array().into_iter().flatten() {
            let mut b: builds::Build = serde_json::from_value(b.clone())?;
            b.id = 0;
            b.env.clear();
            out.push(match builds::save(c, &b) {
                Ok(_) => format!("{} importée", b.name),
                Err(x) => format!("{} : {x:#}", b.name),
            });
        }
        Ok(out)
    })
}

#[tauri::command(async)]
fn backup_database(app: State<App>, path: String) -> R<()> {
    with(&app, |_, c| {
        let p = PathBuf::from(&path);
        if p.exists() || !p.extension().is_some_and(|x| x == "db") {
            anyhow::bail!("Choisissez un nouveau fichier .db");
        }
        db::backup(c, &p)
    })
}

/// Image locale ou icône d'un exécutable, transmise en data URL.
#[tauri::command(async)]
fn read_image(path: String) -> R<String> {
    let p = Path::new(&path);
    let data = |mime: &str, bytes: Vec<u8>| format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes));
    let mime = match p.extension().map(|x| x.to_string_lossy().to_lowercase()).as_deref() {
        Some("exe") => return Ok(data("image/x-icon", mandy_core::modules::icon::exe_icon(p).map_err(|x| x.to_string())?)),
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        _ => return Err("Image PNG, JPEG ou WebP uniquement.".into()),
    };
    if std::fs::metadata(p).map_err(|x| x.to_string())?.len() > 12 << 20 {
        return Err("Image de plus de 12 Mo.".into());
    }
    let bytes = std::fs::read(p).map_err(|x| x.to_string())?;
    Ok(data(mime, bytes))
}

// ───────────── Mise à jour (releases GitHub signées) ─────────────

#[derive(Serialize)]
struct UpdateInfo {
    current: String,
    version: Option<String>,
    notes: String,
}

#[tauri::command]
async fn check_update(handle: AppHandle) -> R<UpdateInfo> {
    let current = handle.package_info().version.to_string();
    let found = handle.updater().map_err(|x| x.to_string())?.check().await
        .map_err(|x| format!("Vérification impossible (aucune version publiée, ou pas de connexion) : {x}"))?;
    Ok(match found {
        Some(u) => UpdateInfo { current, version: Some(u.version.clone()), notes: u.body.clone().unwrap_or_default() },
        None => UpdateInfo { current, version: None, notes: String::new() },
    })
}

/// Télécharge, vérifie la signature puis lance l'installateur. Demandé explicitement par l'utilisateur.
#[tauri::command]
async fn install_update(handle: AppHandle, version: String) -> R<()> {
    {
        let app = handle.state::<App>();
        if app.ctx.data_dir.join("journal.json").exists() || !app.transfers.lock().unwrap().is_empty() {
            return Err("Attendez la fin de l'opération ou du téléchargement en cours.".into());
        }
        let playing: bool = with(&app, |_, c| Ok(c.query_row("SELECT EXISTS(SELECT 1 FROM sessions WHERE end IS NULL)", [], |r| r.get(0))?))?;
        if playing {
            return Err("Fermez le jeu avant de mettre à jour.".into());
        }
        // Copie de la base avant tout changement de version.
        with(&app, |ctx, c| db::backup(c, &ctx.data_dir.join(format!("mandy-avant-{version}.db"))))?;
    }
    let update = handle.updater().map_err(|x| x.to_string())?.check().await.map_err(|x| x.to_string())?
        .filter(|u| u.version == version)
        .ok_or("La version proposée n'est plus disponible : relancez la vérification.")?;
    let events = handle.clone();
    let mut got = 0usize;
    update
        .download_and_install(move |chunk, total| { got += chunk; let _ = events.emit("update-progress", json!({"received": got, "total": total})); }, || {})
        .await
        .map_err(|x| format!("Mise à jour refusée ou échouée : {x}"))?;
    handle.restart();
}

/// Fil de suivi : sessions de jeu et sauvegardes automatiques.
fn tracker(handle: AppHandle, ctx: Ctx, pending: Arc<Mutex<Vec<playtime::Pending>>>, preparing: Preparing) {
    std::thread::spawn(move || {
        let mut watcher = process::Watcher::default();
        let mut n = 0u64;
        loop {
            if let Ok(conn) = ctx.db() {
                let events = {
                    let mut procs = watcher.list();
                    let ids: Vec<u32> = preparing.lock().unwrap().values().map(|c| c.id()).collect();
                    procs.retain(|p| !ids.contains(&p.pid));
                    playtime::tick(&conn, &procs, db::now(), &mut pending.lock().unwrap())
                };
                match events {
                    Ok(ev) if !ev.is_empty() => {
                        let _ = handle.emit("changed", ());
                    }
                    Err(x) => eprintln!("suivi : {x:#}"),
                    _ => {}
                }
                let playing: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM sessions WHERE end IS NULL)", [], |r| r.get(0)).unwrap_or(true);
                if n % 200 == 0 && !playing && saves::auto_due(&ctx, &conn).unwrap_or(0) > 0 {
                    let _ = handle.emit("changed", ());
                }
            }
            n += 1;
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
    });
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None))
        .setup(|tauri_app| {
            let ctx = Ctx::new(tauri_app.path().app_data_dir()?)?;
            let mut notices = vec![];
            notices.extend(db::recover_if_corrupt(&ctx.data_dir.join("mandy.db"))?);
            match fsx::recover_journal(&ctx.data_dir) {
                Ok(n) => notices.extend(n),
                Err(x) => notices.push(format!("{x:#}")),
            }
            downloads::recover(&ctx.db()?)?;
            mandy_core::modules::perf::recover(&ctx.db()?)?;
            let perf_state = Perf::default();
            perf::apply(tauri_app.handle(), &ctx, &perf_state)?;
            perf::start(tauri_app.handle().clone(), perf_state.clone(), ctx.clone());
            tauri_app.manage(perf_state);
            let pending = Arc::new(Mutex::new(vec![]));
            let preparing = Preparing::default();
            tracker(tauri_app.handle().clone(), ctx.clone(), pending.clone(), preparing.clone());
            tauri_app.manage(App { ctx, pending, scan_cancel: Default::default(), transfers: Default::default(), notices, preparing });
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![
            state, set_setting, scan, scan_cancel, import_scan, save_build, remove_build, executables, compare_builds, top_entries,
            largest_files, clone_build, launch, close_game, open_folder, open_url, mod_preview, archive_list, mod_install, mod_set_enabled,
            mod_uninstall, mod_update, mod_discover, category_set, profile_save, profile_remove, profile_activate, profile_export,
            profile_import, save_create, save_restore, save_rename, save_remove, save_export, save_import, snapshot_create,
            snapshot_compare, snapshot_restore, snapshot_remove, download_add, download_resume, download_control, download_remove,
            source_save, source_remove, diagnose, logs, read_log, read_config, write_config, temp_files, clean, export_report,
            export_config, import_config, backup_database, read_image, check_update, install_update, gfx_get, gfx_save,
            shaders_prepare, shaders_cancel, mods_set_enabled, mods_uninstall, mod_logo, mod_history, mod_list_export, mod_list_import,
            perf_live, perf_sessions, perf_points, perf_remove, perf_export, perf_record, perf_stop, perf_presentmon, overlay_toggle,
            overlay_edit, overlay_config, overlay_apply, dev, debug, explore
        ])
        .run(tauri::generate_context!())
        .expect("démarrage de Mandy Swapper impossible");
}
