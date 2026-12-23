//! Sessions de mesures : enregistrement, reprise après arrêt brutal, résumé et export.
use super::telemetry::{self, Sample};
use crate::{db, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

/// Crée une session. La build, le profil et les mods actifs sont figés à cet instant.
pub fn start(conn: &Connection, build_id: i64, kind: &str, env: &Value) -> Result<i64> {
    let (build, profile): (String, Option<String>) = conn
        .query_row(
            "SELECT b.name||' '||b.version, p.name FROM builds b LEFT JOIN profiles p ON p.id=b.active_profile_id WHERE b.id=?1",
            [build_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .context("Build introuvable")?;
    let mut q = conn.prepare("SELECT name FROM mods WHERE build_id=?1 AND enabled=1 ORDER BY name")?;
    let mods: Vec<String> = q.query_map([build_id], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
    conn.execute(
        "INSERT INTO perf_sessions(build_id,build_name,profile_name,mods,kind,start,env) VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![build_id, build.trim(), profile.unwrap_or_default(), serde_json::to_string(&mods)?, kind, db::now(), env.to_string()],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Ajoute une mesure et les temps d'image arrivés depuis la précédente.
pub fn add(conn: &Connection, id: i64, sample: &Sample, frames: &[f32]) -> Result<()> {
    let mut light = sample.clone();
    if let Some(f) = light.frames.as_mut() {
        f.graph.clear();
    }
    let blob: Vec<u8> = frames.iter().flat_map(|x| x.to_le_bytes()).collect();
    conn.execute("INSERT INTO perf_samples(session_id,t,data,frames) VALUES(?1,?2,?3,?4)", params![id, sample.t, serde_json::to_string(&light)?, blob])?;
    Ok(())
}

fn samples(conn: &Connection, id: i64) -> Result<(Vec<Sample>, Vec<f32>)> {
    let mut q = conn.prepare("SELECT data,frames FROM perf_samples WHERE session_id=?1 ORDER BY t")?;
    let rows = q.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)))?;
    let (mut out, mut frames) = (vec![], vec![]);
    for row in rows {
        let (data, blob) = row?;
        out.push(serde_json::from_str(&data)?);
        frames.extend(blob.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])));
    }
    Ok((out, frames))
}

/// Colonnes d'une mesure, dans l'ordre de l'export. Sert aussi au résumé.
pub const COLUMNS: [&str; 17] = [
    "fps", "frametime_ms", "cpu_pct", "cpu_mhz", "ram_bytes", "gpu_pct", "gpu_temp_c", "gpu_power_w", "gpu_clock_mhz", "vram_bytes",
    "gpu_fan_pct", "game_cpu_pct", "game_ram_bytes", "game_gpu_pct", "game_vram_bytes", "disk_read_bps", "disk_write_bps",
];

fn row(s: &Sample) -> [Option<f64>; 17] {
    let f = |v: Option<f32>| v.map(|x| x as f64);
    let u = |v: Option<u64>| v.map(|x| x as f64);
    let gpu = s.gpu.as_ref();
    let game = s.game.as_ref();
    let frames = s.frames.as_ref();
    [
        f(frames.map(|x| x.fps)), f(frames.map(|x| x.frametime)), f(s.cpu), f(s.cpu_mhz), Some(s.ram_used as f64),
        f(gpu.and_then(|x| x.usage)), f(gpu.and_then(|x| x.temp)), f(gpu.and_then(|x| x.power)), f(gpu.and_then(|x| x.clock)), u(gpu.and_then(|x| x.vram_used)),
        f(gpu.and_then(|x| x.fan)), f(game.and_then(|x| x.cpu)), u(game.and_then(|x| x.ram)), f(game.and_then(|x| x.gpu)), u(game.and_then(|x| x.vram)),
        s.disk_read, s.disk_write,
    ]
}

/// Moyenne et maximum de chaque mesure disponible, puis statistiques d'images sur toute la session.
fn summarize(samples: &[Sample], frames: &[f32]) -> Value {
    let rows: Vec<_> = samples.iter().map(row).collect();
    let mut metrics = serde_json::Map::new();
    for (i, name) in COLUMNS.iter().enumerate() {
        let v: Vec<f64> = rows.iter().filter_map(|r| r[i]).collect();
        if !v.is_empty() {
            metrics.insert((*name).into(), json!({"avg": v.iter().sum::<f64>() / v.len() as f64, "max": v.iter().copied().fold(f64::MIN, f64::max)}));
        }
    }
    let fps = telemetry::stats(frames).map(|s| json!({"avg": s.avg, "low1": s.low1, "low01": s.low01, "stutters": s.stutters, "frames": s.count,
        "frametime": frames.iter().sum::<f32>() / frames.len() as f32}));
    json!({ "samples": samples.len(), "metrics": metrics, "fps": fps })
}

/// Ferme une session. Sans aucune mesure, elle est simplement supprimée.
pub fn finish(conn: &Connection, id: i64) -> Result<()> {
    let (samples, frames) = samples(conn, id)?;
    let Some(last) = samples.last() else {
        conn.execute("DELETE FROM perf_sessions WHERE id=?1", [id])?;
        return Ok(());
    };
    conn.execute("UPDATE perf_sessions SET end=?2, summary=?3 WHERE id=?1", params![id, last.t / 1000, summarize(&samples, &frames).to_string()])?;
    Ok(())
}

/// Au démarrage : les sessions interrompues sont fermées avec ce qui a été mesuré.
pub fn recover(conn: &Connection) -> Result<usize> {
    let mut q = conn.prepare("SELECT id FROM perf_sessions WHERE end IS NULL")?;
    let ids: Vec<i64> = q.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
    for id in &ids {
        finish(conn, *id)?;
    }
    Ok(ids.len())
}

pub fn list(conn: &Connection) -> Result<Vec<Value>> {
    let mut q = conn.prepare("SELECT id,build_id,build_name,profile_name,mods,kind,start,end,env,summary FROM perf_sessions ORDER BY start DESC, id DESC")?;
    let parse = |s: String| serde_json::from_str::<Value>(&s).unwrap_or(Value::Null);
    let rows = q.query_map([], |r| {
        Ok(json!({"id": r.get::<_, i64>(0)?, "build_id": r.get::<_, Option<i64>>(1)?, "build_name": r.get::<_, String>(2)?,
            "profile_name": r.get::<_, String>(3)?, "mods": parse(r.get(4)?), "kind": r.get::<_, String>(5)?, "start": r.get::<_, i64>(6)?,
            "end": r.get::<_, Option<i64>>(7)?, "env": parse(r.get(8)?), "summary": parse(r.get(9)?)}))
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

fn session(conn: &Connection, id: i64) -> Result<Value> {
    let exists: Option<i64> = conn.query_row("SELECT id FROM perf_sessions WHERE id=?1", [id], |r| r.get(0)).optional()?;
    exists.context("Session introuvable")?;
    list(conn)?.into_iter().find(|s| s["id"] == id).context("Session introuvable")
}

/// Points d'une session : `[secondes écoulées, …colonnes]`.
pub fn points(conn: &Connection, id: i64) -> Result<Vec<Value>> {
    let (samples, _) = samples(conn, id)?;
    let first = samples.first().map_or(0, |s| s.t);
    Ok(samples
        .iter()
        .map(|s| {
            let mut m = serde_json::Map::new();
            m.insert("t".into(), ((s.t - first) as f64 / 1000.0).into());
            for (name, v) in COLUMNS.iter().zip(row(s)) {
                m.insert((*name).into(), v.map_or(Value::Null, Value::from));
            }
            Value::Object(m)
        })
        .collect())
}

pub fn remove(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM perf_sessions WHERE id=?1", [id])?;
    Ok(())
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn chart(points: &[Value], name: &str, title: &str) -> String {
    let v: Vec<(f64, f64)> = points.iter().filter_map(|p| Some((p["t"].as_f64()?, p[name].as_f64()?))).collect();
    if v.len() < 2 {
        return format!("<h3>{title}</h3><p>Indisponible sur cette session.</p>");
    }
    let (t, top) = (v[v.len() - 1].0.max(1.0), v.iter().map(|x| x.1).fold(1.0, f64::max));
    let line: String = v.iter().map(|(x, y)| format!("{:.1},{:.1} ", x / t * 800.0, 160.0 - y / top * 150.0)).collect();
    format!("<h3>{title} <small>max {top:.1}</small></h3><svg viewBox=\"0 0 800 160\" width=\"100%\"><polyline fill=\"none\" stroke=\"#e879a5\" stroke-width=\"1.5\" points=\"{line}\"/></svg>")
}

/// `csv`, `json` ou `html` (page autonome).
pub fn export(conn: &Connection, id: i64, format: &str) -> Result<String> {
    let s = session(conn, id)?;
    let points = points(conn, id)?;
    Ok(match format {
        "json" => serde_json::to_string_pretty(&json!({"session": s, "points": points}))?,
        "csv" => {
            let mut out = format!("seconds,{}\n", COLUMNS.join(","));
            for p in &points {
                let cells: Vec<String> = std::iter::once("t").chain(COLUMNS).map(|c| p[c].as_f64().map_or(String::new(), |v| format!("{v:.2}"))).collect();
                out.push_str(&cells.join(","));
                out.push('\n');
            }
            out
        }
        "html" => {
            let info = [("Build", &s["build_name"]), ("Profil", &s["profile_name"]), ("Mods actifs", &s["mods"]), ("Environnement", &s["env"]), ("Résumé", &s["summary"])]
                .map(|(k, v)| format!("<tr><th>{k}</th><td><pre>{}</pre></td></tr>", escape(&v.as_str().map_or_else(|| serde_json::to_string_pretty(v).unwrap_or_default(), str::to_string))))
                .join("");
            let charts = [("fps", "FPS"), ("frametime_ms", "Temps d'image (ms)"), ("cpu_pct", "Processeur (%)"), ("gpu_pct", "Carte graphique (%)"), ("gpu_temp_c", "Température GPU (°C)"), ("vram_bytes", "Mémoire vidéo (octets)")]
                .map(|(n, t)| chart(&points, n, t))
                .join("");
            format!("<!doctype html><meta charset=\"utf-8\"><title>Rapport Mandy Swapper</title><style>body{{background:#101015;color:#f2f0f5;font:14px system-ui;max-width:860px;margin:auto;padding:24px}}th{{text-align:left;vertical-align:top;color:#92909f;padding-right:16px}}pre{{margin:0;white-space:pre-wrap}}svg{{background:#1b1b24;border-radius:8px}}small{{color:#92909f}}</style><h1>Rapport de performances</h1><table>{info}</table>{charts}")
        }
        other => crate::bail!("Format inconnu : {other}"),
    })
}
