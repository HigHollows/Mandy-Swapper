//! Cœur de Mandy Swapper : toute la logique sensible, sans dépendance à l'interface.
pub mod db;
pub mod fsx;
pub mod modules;

pub use anyhow::{anyhow, bail, Context, Result};
pub use modules::*;

/// Contexte d'exécution : emplacement des données propres à Mandy Swapper.
#[derive(Clone, Debug)]
pub struct Ctx {
    pub data_dir: std::path::PathBuf,
}

impl Ctx {
    pub fn new(data_dir: impl Into<std::path::PathBuf>) -> Result<Self> {
        let data_dir = data_dir.into();
        std::fs::create_dir_all(&data_dir)?;
        Ok(Self { data_dir })
    }
    pub fn db(&self) -> Result<rusqlite::Connection> {
        db::open(&self.data_dir.join("mandy.db"))
    }
    /// Dossier choisi dans les paramètres, sinon sous-dossier des données de l'application.
    pub fn dir(&self, conn: &rusqlite::Connection, key: &str, default: &str) -> Result<std::path::PathBuf> {
        let p = match db::setting(conn, key)? {
            Some(v) if !v.trim().is_empty() => std::path::PathBuf::from(v),
            _ => self.data_dir.join(default),
        };
        std::fs::create_dir_all(&p)?;
        Ok(p)
    }
}
