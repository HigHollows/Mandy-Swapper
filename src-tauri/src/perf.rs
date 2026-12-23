//! Service de mesures en arrière-plan, overlay et raccourcis. Aucune injection dans le jeu.
use mandy_core::modules::telemetry::{self, Collector, Frame, Sample};
use mandy_core::{builds, db, fsx, gfx, perf, process, Ctx};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Default)]
struct Shared {
    watching_until: Option<Instant>,
    manual: Option<(i64, Option<Instant>)>,
    recording: Option<i64>,
    latest: Option<Sample>,
    frames_status: String,
    shortcut_errors: Vec<String>,
    edit: bool,
}

#[derive(Clone, Default)]
pub struct Perf(Arc<Mutex<Shared>>);

/// Réglages de l'overlay enregistrés par l'interface.
pub fn config(conn: &rusqlite::Connection) -> Value {
    db::setting(conn, "overlay").ok().flatten().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| json!({}))
}

impl Perf {
    pub fn live(&self) -> Value {
        let mut s = self.0.lock().unwrap();
        s.watching_until = Some(Instant::now() + Duration::from_secs(5));
        json!({ "sample": s.latest, "recording": s.recording, "manual": s.manual.map(|m| m.0), "frames_status": s.frames_status,
            "shortcut_errors": s.shortcut_errors, "edit": s.edit })
    }

    pub fn record(&self, build_id: i64, seconds: u64) {
        self.0.lock().unwrap().manual = Some((build_id, (seconds > 0).then(|| Instant::now() + Duration::from_secs(seconds))));
    }

    pub fn stop(&self) {
        self.0.lock().unwrap().manual = None;
    }
}

// ───────────── PresentMon ─────────────

struct Capture {
    child: Child,
    pid: u32,
    frames: Arc<Mutex<Vec<Frame>>>,
    error: Arc<Mutex<String>>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// L'exécutable doit avoir été choisi par l'utilisateur et ne pas avoir changé depuis.
fn presentmon(conn: &rusqlite::Connection) -> anyhow::Result<Option<PathBuf>> {
    let Some(path) = db::setting(conn, "presentmon_path")?.filter(|p| !p.is_empty()) else { return Ok(None) };
    let path = PathBuf::from(path);
    if !path.is_file() || Some(fsx::hash_file(&path)?) != db::setting(conn, "presentmon_sha")? {
        anyhow::bail!("PresentMon est absent ou a changé : choisissez-le à nouveau.");
    }
    Ok(Some(path))
}

pub fn set_presentmon(conn: &rusqlite::Connection, path: &str) -> anyhow::Result<()> {
    let (mut hash, p) = (String::new(), Path::new(path));
    if !path.is_empty() {
        let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        if !name.starts_with("presentmon") || !name.ends_with(".exe") {
            anyhow::bail!("Choisissez l'exécutable PresentMon (PresentMon-….exe).");
        }
        hash = fsx::hash_file(p)?;
    }
    db::set_setting(conn, "presentmon_path", path)?;
    db::set_setting(conn, "presentmon_sha", &hash)
}

fn capture(exe: &Path, pid: u32) -> std::io::Result<Capture> {
    let mut child = Command::new(exe)
        .args(["--process_id", &pid.to_string(), "--output_stdout", "--session_name", "MandySwapper", "--stop_existing_session", "--terminate_on_proc_exit"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(NO_WINDOW)
        .spawn()?;
    let frames = Arc::new(Mutex::new(Vec::new()));
    let error = Arc::new(Mutex::new(String::new()));
    if let Some(out) = child.stdout.take() {
        let frames = frames.clone();
        std::thread::spawn(move || {
            let mut columns = None;
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                match &columns {
                    None => columns = telemetry::parse_header(&line),
                    Some(c) => {
                        if let Some(f) = telemetry::parse_line(c, &line) {
                            let mut frames = frames.lock().unwrap();
                            if frames.len() < 100_000 {
                                frames.push(f);
                            }
                        }
                    }
                }
            }
        });
    }
    if let Some(mut err) = child.stderr.take() {
        let error = error.clone();
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = (&mut err).take(2000).read_to_string(&mut text);
            *error.lock().unwrap() = text.trim().to_string();
        });
    }
    Ok(Capture { child, pid, frames, error })
}

// ───────────── Boucle de mesure ─────────────

fn environment(conn: &rusqlite::Connection, appdata: Option<&Path>, collector: &Collector, s: &Sample, build_id: i64) -> Value {
    let graphics = builds::get(conn, build_id).ok().zip(appdata).and_then(|(b, dir)| gfx::read(dir, &b.engine_exe).ok()).map(|g| {
        json!({"launch": g.launch, "settings": g.settings.iter().map(|x| (x.key.clone(), x.value.clone())).collect::<std::collections::BTreeMap<_, _>>()})
    });
    json!({
        "cpu": collector.cpu_name(), "threads": s.cores.len(), "ram_bytes": s.ram_total,
        "gpu": s.gpu.as_ref().map(|g| g.name.clone()), "driver": s.gpu.as_ref().map(|g| g.driver.clone()),
        "windows": sysinfo_os(), "graphics": graphics, "interval_ms": interval(conn),
    })
}

fn sysinfo_os() -> Option<String> {
    mandy_core::modules::telemetry::os_version()
}

fn interval(conn: &rusqlite::Connection) -> u64 {
    db::setting(conn, "perf_interval").ok().flatten().and_then(|v| v.parse().ok()).unwrap_or(1000).clamp(250, 5000)
}

pub fn start(app: AppHandle, perf_state: Perf, ctx: Ctx) {
    std::thread::spawn(move || {
        let mut collector: Option<Collector> = None;
        let mut watcher = process::Watcher::default();
        let mut pm: Option<Capture> = None;
        let mut window: VecDeque<Frame> = VecDeque::new();
        // Build et processus de la session en cours d'enregistrement.
        let mut session: Option<(i64, i64, Option<u32>)> = None;
        let appdata = app.path().data_dir().ok();
        loop {
            let started = Instant::now();
            let Ok(conn) = ctx.db() else {
                std::thread::sleep(Duration::from_secs(2));
                continue;
            };
            let auto = db::setting(&conn, "perf_record").ok().flatten().as_deref() != Some("0");
            let game_build: Option<i64> = conn.query_row("SELECT build_id FROM sessions WHERE end IS NULL AND build_id IS NOT NULL ORDER BY start DESC LIMIT 1", [], |r| r.get(0)).ok();
            let (manual, watching) = {
                let mut s = perf_state.0.lock().unwrap();
                if s.manual.is_some_and(|m| m.1.is_some_and(|end| Instant::now() >= end)) {
                    s.manual = None;
                }
                (s.manual, s.watching_until.is_some_and(|t| t > Instant::now()))
            };
            let overlay = app.get_webview_window("overlay").is_some_and(|w| w.is_visible().unwrap_or(false));
            let pid = manual.map(|m| m.0).or(game_build).and_then(|id| builds::get(&conn, id).ok()).and_then(|b| {
                watcher.list().into_iter().find(|p| process::same_path(&p.exe, &b.engine_exe)).map(|p| p.pid)
            });
            // La partie reste « ouverte » quelques secondes après la fermeture du jeu : sans processus, on n'enregistre rien.
            let target = manual.map(|m| (m.0, "benchmark")).or_else(|| game_build.filter(|_| auto && pid.is_some()).map(|b| (b, "game")));

            // La build, le processus ou la demande a changé : la session précédente est close.
            if let Some((id, build, seen)) = session {
                if target.map(|t| t.0) != Some(build) || (seen.is_some() && pid != seen) {
                    if let Err(x) = perf::finish(&conn, id) {
                        eprintln!("mesures : {x:#}");
                    }
                    session = None;
                    let _ = app.emit("changed", ());
                }
            }

            if target.is_none() && !overlay && !watching {
                pm = None;
                window.clear();
                let mut s = perf_state.0.lock().unwrap();
                let stale = s.latest.is_some();
                (s.latest, s.recording) = (None, None);
                drop(s);
                // Un overlay masqué ne doit pas réafficher de vieux chiffres à sa réouverture.
                if stale {
                    let _ = app.emit("perf", json!({ "sample": null, "recording": null, "frames_status": "", "edit": false }));
                }
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }

            let collector = collector.get_or_insert_with(Collector::new);

            // Capture des images : seulement tant que le processus du jeu existe.
            let mut status = String::new();
            match pid {
                None => {
                    pm = None;
                    window.clear();
                    let configured = db::setting(&conn, "presentmon_path").ok().flatten().is_some_and(|p| !p.is_empty());
                    status = if configured { "Aucun jeu en cours." } else { "PresentMon n'est pas configuré : FPS indisponibles." }.into();
                }
                Some(pid) => {
                    if pm.as_ref().is_some_and(|c| c.pid != pid) {
                        pm = None;
                        window.clear();
                    }
                    if pm.is_none() {
                        match presentmon(&conn) {
                            Ok(Some(exe)) => match capture(&exe, pid) {
                                Ok(c) => pm = Some(c),
                                Err(x) => status = format!("PresentMon n'a pas démarré : {x}"),
                            },
                            Ok(None) => status = "PresentMon n'est pas configuré : FPS indisponibles.".into(),
                            Err(x) => status = format!("{x:#}"),
                        }
                    }
                }
            }
            let mut fresh = vec![];
            if let Some(c) = pm.as_mut() {
                fresh = std::mem::take(&mut *c.frames.lock().unwrap());
                // Arrêté : on garde la capture pour ne pas le relancer en boucle, et on dit pourquoi.
                if let Ok(Some(code)) = c.child.try_wait() {
                    let error = c.error.lock().unwrap().clone();
                    status = if error.is_empty() { format!("PresentMon s'est arrêté ({code}).") } else { error };
                }
            }
            window.extend(fresh.iter().copied());
            // Fenêtre glissante d'une minute de jeu.
            let mut total: f32 = window.iter().map(|f| f.ms).sum();
            while total > 60_000.0 {
                total -= window.pop_front().map_or(total, |f| f.ms);
            }

            let mut sample = collector.sample(pid);
            let times: Vec<f32> = window.iter().map(|f| f.ms).collect();
            sample.frames = telemetry::stats(&times).filter(|_| !fresh.is_empty()).map(|mut f| {
                let lat: Vec<f32> = fresh.iter().filter_map(|x| x.latency).collect();
                f.latency = (!lat.is_empty()).then(|| lat.iter().sum::<f32>() / lat.len() as f32);
                f
            });

            if let (None, Some((build, kind))) = (session, target) {
                let env = environment(&conn, appdata.as_deref(), collector, &sample, build);
                match perf::start(&conn, build, kind, &env) {
                    Ok(id) => session = Some((id, build, pid)),
                    Err(x) => eprintln!("mesures : {x:#}"),
                }
            }
            if let Some((id, build, seen)) = session {
                let new: Vec<f32> = fresh.iter().map(|f| f.ms).collect();
                if let Err(x) = perf::add(&conn, id, &sample, &new) {
                    eprintln!("mesures : {x:#}");
                }
                session = Some((id, build, seen.or(pid)));
            }

            let payload = {
                let mut s = perf_state.0.lock().unwrap();
                (s.latest, s.recording, s.frames_status) = (Some(sample), session.map(|x| x.0), status);
                json!({ "sample": s.latest, "recording": s.recording, "frames_status": s.frames_status, "edit": s.edit })
            };
            let _ = app.emit("perf", payload);
            std::thread::sleep(Duration::from_millis(interval(&conn)).saturating_sub(started.elapsed()));
        }
    });
}

// ───────────── Overlay ─────────────

fn number(v: &Value, key: &str, default: f64) -> f64 {
    v[key].as_f64().unwrap_or(default)
}

fn place(w: &tauri::WebviewWindow, cfg: &Value) {
    let _ = w.set_size(PhysicalSize::new(number(cfg, "w", 260.0).clamp(160.0, 1600.0) as u32, number(cfg, "h", 310.0).clamp(60.0, 1600.0) as u32));
    let (x, y) = (number(cfg, "x", 24.0) as i32, number(cfg, "y", 24.0) as i32);
    // Un écran débranché ne doit pas laisser l'overlay hors champ.
    let visible = w.available_monitors().map_or(true, |m| {
        m.iter().any(|m| {
            let (p, s) = (m.position(), m.size());
            x >= p.x && y >= p.y && x < p.x + s.width as i32 - 40 && y < p.y + s.height as i32 - 40
        })
    });
    let _ = w.set_position(if visible { PhysicalPosition::new(x, y) } else { PhysicalPosition::new(24, 24) });
}

/// Affiche ou masque l'overlay. À appeler hors du fil principal (création de fenêtre).
pub fn toggle(app: &AppHandle, ctx: &Ctx) -> anyhow::Result<bool> {
    if let Some(w) = app.get_webview_window("overlay") {
        let show = !w.is_visible()?;
        if show {
            w.show()?;
        } else {
            w.hide()?;
        }
        return Ok(show);
    }
    let w = WebviewWindowBuilder::new(app, "overlay", WebviewUrl::App("index.html#overlay".into()))
        .title("Mandy Overlay")
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(false)
        .build()?;
    w.set_ignore_cursor_events(true)?;
    place(&w, &config(&ctx.db()?));
    w.show()?;
    Ok(true)
}

/// En édition l'overlay capte la souris pour être déplacé ou redimensionné ; la position est ensuite mémorisée.
pub fn edit(app: &AppHandle, ctx: &Ctx, state: &Perf, on: bool) -> anyhow::Result<()> {
    if app.get_webview_window("overlay").is_none() {
        toggle(app, ctx)?;
    }
    let Some(w) = app.get_webview_window("overlay") else { return Ok(()) };
    w.show()?;
    w.set_ignore_cursor_events(!on)?;
    w.set_focusable(on)?;
    w.set_resizable(on)?;
    state.0.lock().unwrap().edit = on;
    if !on {
        let conn = ctx.db()?;
        let mut cfg = config(&conn);
        let (p, s) = (w.outer_position()?, w.inner_size()?);
        (cfg["x"], cfg["y"], cfg["w"], cfg["h"]) = (p.x.into(), p.y.into(), s.width.into(), s.height.into());
        db::set_setting(&conn, "overlay", &cfg.to_string())?;
    }
    app.emit("overlay-config", ())?;
    Ok(())
}

/// Applique les réglages enregistrés : position, taille et raccourcis.
pub fn apply(app: &AppHandle, ctx: &Ctx, state: &Perf) -> anyhow::Result<()> {
    let cfg = config(&ctx.db()?);
    if let Some(w) = app.get_webview_window("overlay") {
        place(&w, &cfg);
    }
    app.emit("overlay-config", ())?;
    let _ = app.global_shortcut().unregister_all();
    let mut errors = vec![];
    for (action, default) in [("toggle", "Ctrl+Shift+O"), ("edit", "Ctrl+Shift+E"), ("record", "Ctrl+Shift+R")] {
        let keys = cfg["shortcuts"][action].as_str().unwrap_or(default).trim().to_string();
        if keys.is_empty() {
            continue;
        }
        let (ctx, state) = (ctx.clone(), state.clone());
        let registered = app.global_shortcut().on_shortcut(keys.as_str(), move |app, _, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let (app, ctx, state) = (app.clone(), ctx.clone(), state.clone());
            std::thread::spawn(move || {
                let done = match action {
                    "toggle" => toggle(&app, &ctx).map(|_| ()),
                    "edit" => {
                        let on = !state.0.lock().unwrap().edit;
                        edit(&app, &ctx, &state, on)
                    }
                    _ => toggle_record(&ctx, &state),
                };
                if let Err(x) = done {
                    eprintln!("raccourci : {x:#}");
                }
            });
        });
        if registered.is_err() {
            errors.push(keys);
        }
    }
    state.0.lock().unwrap().shortcut_errors = errors;
    Ok(())
}

fn toggle_record(ctx: &Ctx, state: &Perf) -> anyhow::Result<()> {
    if state.0.lock().unwrap().manual.is_some() {
        state.stop();
        return Ok(());
    }
    let build: i64 = ctx.db()?.query_row(
        "SELECT COALESCE((SELECT build_id FROM sessions WHERE end IS NULL AND build_id IS NOT NULL ORDER BY start DESC LIMIT 1),(SELECT MIN(id) FROM builds))",
        [],
        |r| r.get(0),
    )?;
    state.record(build, 0);
    Ok(())
}
