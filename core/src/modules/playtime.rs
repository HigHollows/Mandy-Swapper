//! Suivi du temps de jeu. Une session = un moteur en cours, identifié par son chemin complet.
//! Le « battement » enregistré à chaque tick borne la durée en cas d'arrêt brutal.
use super::process::{same_path, Proc};
use crate::{db, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

/// Au-delà de cet écart sans battement (veille, PC éteint, application fermée), on ne compte pas le trou.
pub const GAP: i64 = 120;
/// Durée pendant laquelle un lancement depuis l'application attend l'apparition du moteur.
pub const PENDING_TTL: i64 = 2 * 3600;

#[derive(Debug, Clone)]
pub struct Pending {
    pub build_id: i64,
    pub at: i64,
    pub profile: String,
}

#[derive(Debug, Serialize)]
pub struct Session {
    pub id: i64,
    pub build_id: Option<i64>,
    pub build_name: String,
    pub profile_name: String,
    pub start: i64,
    pub end: Option<i64>,
    pub duration: i64,
    pub mode: String,
    pub status: String,
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Started(i64),
    Ended(i64, i64),
}

fn close(conn: &Connection, id: i64, end: i64, status: &str) -> Result<i64> {
    conn.execute("UPDATE sessions SET end=MAX(start,?2), heartbeat=?2, status=?3 WHERE id=?1", params![id, end, status])?;
    Ok(conn.query_row("SELECT end-start FROM sessions WHERE id=?1", [id], |r| r.get(0))?)
}

/// Fait avancer le suivi d'un pas. Idempotent : rejouer le même instant ne compte rien deux fois.
pub fn tick(conn: &Connection, procs: &[Proc], now: i64, pending: &mut Vec<Pending>) -> Result<Vec<Event>> {
    pending.retain(|p| now - p.at < PENDING_TTL);
    let builds: Vec<(i64, String, String, String)> = {
        let mut q = conn.prepare("SELECT b.id,b.name,b.engine_exe,COALESCE(p.name,'') FROM builds b LEFT JOIN profiles p ON p.id=b.active_profile_id")?;
        let r = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<std::result::Result<_, _>>()?;
        r
    };
    let mut events = vec![];
    for (id, name, engine, profile) in builds {
        // Plusieurs processus du même moteur = une seule session.
        let running = procs.iter().filter(|p| same_path(&p.exe, &engine)).min_by_key(|p| p.start);
        let open: Option<(i64, i64, i64, i64)> = conn
            .query_row("SELECT id,heartbeat,pid,proc_start FROM sessions WHERE build_id=?1 AND end IS NULL", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()?;
        let mut current = open;
        if let Some((sid, beat, pid, pstart)) = open {
            let same = running.is_some_and(|p| p.pid as i64 == pid && p.start == pstart);
            let gap = now - beat > GAP;
            if !same || gap {
                // Fin observée à ce tick si le battement est récent, sinon au dernier battement.
                let end = if gap { beat } else { now };
                let d = close(conn, sid, end, if gap { "recovered" } else { "closed" })?;
                events.push(Event::Ended(sid, d));
                db::log(conn, "game_closed", &format!("{name} fermé après {} min", d / 60), Some(id))?;
                current = None;
            } else {
                conn.execute("UPDATE sessions SET heartbeat=?2 WHERE id=?1", params![sid, now])?;
            }
        }
        if current.is_none() {
            if let Some(p) = running {
                let at = pending.iter().position(|x| x.build_id == id);
                let launched = at.map(|i| pending.remove(i));
                let last_end: i64 = conn.query_row("SELECT COALESCE(MAX(end),0) FROM sessions WHERE build_id=?1", [id], |r| r.get(0))?;
                // Début réel du processus, sans recouvrir une session déjà comptée ni inventer le trou d'une veille.
                let resumed = conn.query_row("SELECT 1 FROM sessions WHERE pid=?1 AND proc_start=?2", params![p.pid, p.start], |_| Ok(())).optional()?.is_some();
                let start = if resumed { now } else { p.start.max(last_end).min(now) };
                let mode = if launched.is_some() { "launcher" } else { "external" };
                let profile = launched.map(|l| l.profile).filter(|s| !s.is_empty()).unwrap_or(profile);
                conn.execute(
                    "INSERT INTO sessions(build_id,build_name,profile_name,start,heartbeat,mode,pid,proc_start) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                    params![id, name, profile, start, now, mode, p.pid, p.start],
                )?;
                let sid = conn.last_insert_rowid();
                events.push(Event::Started(sid));
                db::log(conn, "game_started", &format!("{name} lancé"), Some(id))?;
            }
        }
    }
    Ok(events)
}

pub fn sessions(conn: &Connection) -> Result<Vec<Session>> {
    let mut q = conn.prepare(
        "SELECT id,build_id,build_name,profile_name,start,end,COALESCE(end,heartbeat)-start,mode,status FROM sessions ORDER BY start DESC",
    )?;
    let rows = q
        .query_map([], |r| {
            Ok(Session {
                id: r.get(0)?, build_id: r.get(1)?, build_name: r.get(2)?, profile_name: r.get(3)?,
                start: r.get(4)?, end: r.get(5)?, duration: r.get::<_, i64>(6)?.max(0), mode: r.get(7)?, status: r.get(8)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(rows)
}
