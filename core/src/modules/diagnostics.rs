//! « Préparation » : contrôles explicites avant lancement.
use super::{builds, mods};
use crate::{Context, Ctx, Result};
use rusqlite::Connection;
use serde::Serialize;
use std::fs;
use std::path::Path;

#[derive(Debug, Serialize)]
pub struct Check {
    pub label: String,
    /// `ok`, `warn`, `error`, `unknown`.
    pub status: String,
    pub detail: String,
}

fn check(v: &mut Vec<Check>, label: &str, status: &str, detail: impl Into<String>) {
    v.push(Check { label: label.into(), status: status.into(), detail: detail.into() });
}

pub fn run(_ctx: &Ctx, conn: &Connection, build_id: i64) -> Result<Vec<Check>> {
    let b = builds::get(conn, build_id)?;
    let rt = Path::new(&b.runtime_dir);
    let mut v = vec![];
    for (label, p) in [("Lanceur", &b.launch_exe), ("Moteur", &b.engine_exe)] {
        match fs::File::open(p) {
            Ok(_) => check(&mut v, label, "ok", p.clone()),
            Err(e) => check(&mut v, label, "error", format!("{p} : {e}. Corrigez le chemin dans la fiche ; un antivirus a pu le mettre en quarantaine.")),
        }
    }
    check(&mut v, "Dossier de travail", if Path::new(&b.work_dir).is_dir() { "ok" } else { "error" }, b.work_dir.clone());

    let game = Path::new(&b.game_dir);
    if b.game_dir.is_empty() || !game.is_dir() {
        check(&mut v, "Données du jeu", "error", "Dossier du jeu absent ou non défini.");
    } else {
        let missing: Vec<&str> = ["common.rpf", "data.rpf", "levels.rpf"].into_iter().filter(|f| !game.join(f).is_file()).collect();
        if missing.is_empty() {
            check(&mut v, "Données du jeu", "ok", b.game_dir.clone());
        } else {
            check(&mut v, "Données du jeu", "error", format!("Fichiers critiques absents : {}", missing.join(", ")));
        }
        let patched = ["anim.rpf", "common.rpf", "data.rpf", "levels.rpf", "packs.rpf", "script.rpf"].iter().filter(|f| game.join(format!("{f}.orig")).is_file()).map(|f| f.to_string()).collect::<Vec<_>>();
        if !patched.is_empty() {
            check(&mut v, "Archives modifiées", "warn", format!("Copies .orig présentes : {} a probablement été modifié par un installateur externe.", patched.join(", ")));
        }
    }

    // Le manifeste VISE indique la version du jeu visée.
    let target = fs::read_to_string(rt.join("vise-bundle.json")).ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s.trim_start_matches('\u{feff}')).ok())
        .and_then(|j| j["target_build"].as_str().map(String::from));
    match (target, b.game_version.is_empty()) {
        (Some(t), false) if t == b.game_version => check(&mut v, "Version visée par VISE", "ok", format!("{t} = version du jeu")),
        (Some(t), false) => check(&mut v, "Version visée par VISE", "warn", format!("VISE vise {t}, le dossier du jeu annonce {} : les plugins peuvent échouer.", b.game_version)),
        _ => check(&mut v, "Version visée par VISE", "unknown", "Information indisponible."),
    }
    if rt.join("D3D12").is_dir() {
        check(&mut v, "Runtime D3D12", if rt.join("D3D12/D3D12Core.dll").is_file() { "ok" } else { "error" }, "D3D12/D3D12Core.dll");
    }

    for c in &b.config_paths {
        check(&mut v, "Configuration", if fs::File::open(c).is_ok() { "ok" } else { "warn" }, c.clone());
    }
    if b.config_paths.is_empty() {
        check(&mut v, "Configuration", "unknown", "Aucun fichier de configuration déclaré.");
    }
    let saves = b.save_paths.iter().filter(|p| Path::new(p).exists()).count();
    check(&mut v, "Sauvegardes", if saves > 0 { "ok" } else { "warn" }, if saves > 0 { format!("{saves} emplacement(s) accessible(s)") } else { "Aucun emplacement accessible.".into() });
    match b.active_profile_id {
        Some(_) => check(&mut v, "Profil", "ok", b.profile_name.clone()),
        None => check(&mut v, "Profil", "unknown", "Aucun profil activé."),
    }
    let problems: Vec<_> = mods::conflicts(conn)?.into_iter().filter(|c| c.build_id == build_id).collect();
    if problems.is_empty() {
        check(&mut v, "Mods", "ok", format!("{} actif(s), aucun conflit ni fichier manquant", b.mods_enabled));
    }
    for c in problems {
        let status = if matches!(c.kind.as_str(), "missing_file" | "missing_dependency") { "error" } else { "warn" };
        let label = match c.kind.as_str() {
            "same_path" => "Conflit de fichiers",
            "missing_dependency" => "Dépendance manquante",
            "incompatible" => "Mods incompatibles",
            "missing_file" => "Fichier de mod absent",
            _ => "Fichier de mod modifié",
        };
        check(&mut v, label, status, format!("{} — {} {}", c.mods.join(", "), c.detail, c.solution));
    }
    match builds::free_space(rt).context("disque") {
        Ok(f) => check(&mut v, "Espace disque", if f < 10 << 30 { "warn" } else { "ok" }, format!("{:.1} Go libres", f as f64 / (1u64 << 30) as f64)),
        Err(_) => check(&mut v, "Espace disque", "unknown", "Non mesurable."),
    }
    Ok(v)
}
