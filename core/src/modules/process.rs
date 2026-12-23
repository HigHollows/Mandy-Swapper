//! Processus Windows : détection par chemin complet d'exécutable, lancement, arrêt.
use crate::{bail, Context, Result};
use std::collections::BTreeMap;
use std::path::Path;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[derive(Debug, Clone)]
pub struct Proc {
    pub pid: u32,
    pub exe: String,
    pub start: i64,
}

pub struct Watcher(System);

impl Default for Watcher {
    fn default() -> Self {
        Self(System::new())
    }
}

impl Watcher {
    pub fn list(&mut self) -> Vec<Proc> {
        self.0.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet));
        self.0
            .processes()
            .values()
            .filter_map(|p| Some(Proc { pid: p.pid().as_u32(), exe: p.exe()?.to_string_lossy().to_string(), start: p.start_time() as i64 }))
            .collect()
    }
}

pub fn same_path(a: &str, b: &str) -> bool {
    a.replace('/', "\\").eq_ignore_ascii_case(&b.replace('/', "\\"))
}

/// Refuse une modification tant que le jeu ou son lanceur tourne.
pub fn ensure_stopped(exes: &[&str]) -> Result<()> {
    let procs = Watcher::default().list();
    if let Some(p) = procs.iter().find(|p| exes.iter().any(|e| !e.is_empty() && same_path(&p.exe, e))) {
        bail!("Fermez d'abord le jeu et son lanceur ({} est en cours d'exécution).", p.exe);
    }
    Ok(())
}

/// Variables qui permettraient de détourner le chargement de code.
const FORBIDDEN_ENV: &[&str] = &["PATH", "PATHEXT", "COMSPEC", "SYSTEMROOT", "WINDIR", "PSMODULEPATH"];

pub fn spawn(exe: &Path, args: &[String], work_dir: &Path, env: &BTreeMap<String, String>) -> Result<u32> {
    if !exe.is_file() || exe.extension().map_or(true, |e| !e.eq_ignore_ascii_case("exe")) {
        bail!("Exécutable introuvable ou non .exe : {}", exe.display());
    }
    for k in env.keys() {
        if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || FORBIDDEN_ENV.contains(&k.to_ascii_uppercase().as_str()) {
            bail!("Variable d'environnement non autorisée : {k}");
        }
    }
    let child = std::process::Command::new(exe).args(args).envs(env).current_dir(work_dir).spawn()
        .with_context(|| format!("Lancement impossible : {} (des droits administrateur sont peut-être requis)", exe.display()))?;
    Ok(child.id())
}

pub fn kill(exe: &str) -> usize {
    let mut s = System::new();
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::Always));
    s.processes().values().filter(|p| p.exe().is_some_and(|e| same_path(&e.to_string_lossy(), exe))).filter(|p| p.kill()).count()
}
