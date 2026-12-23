//! Profils de mods, indépendants pour chaque build.
use super::{builds, mods};
use crate::fsx::Report;
use crate::{bail, db, Context, Ctx, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub id: i64,
    pub build_id: i64,
    pub name: String,
    pub args: Vec<String>,
    pub notes: String,
    pub image: String,
    pub created: i64,
    /// id du mod → activé.
    pub mods: BTreeMap<i64, bool>,
}

pub fn list(conn: &Connection) -> Result<Vec<Profile>> {
    let mut q = conn.prepare("SELECT id,build_id,name,args,notes,image,created FROM profiles ORDER BY build_id,name")?;
    let mut v: Vec<Profile> = q
        .query_map([], |r| {
            Ok(Profile {
                id: r.get(0)?, build_id: r.get(1)?, name: r.get(2)?, args: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
                notes: r.get(4)?, image: r.get(5)?, created: r.get(6)?, mods: BTreeMap::new(),
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    let mut m = conn.prepare("SELECT mod_id,enabled FROM profile_mods WHERE profile_id=?1")?;
    for p in &mut v {
        p.mods = m.query_map([p.id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?;
    }
    Ok(v)
}

pub fn get(conn: &Connection, id: i64) -> Result<Profile> {
    list(conn)?.into_iter().find(|p| p.id == id).context("Profil introuvable")
}

fn write_mods(conn: &Connection, id: i64, mods: &BTreeMap<i64, bool>) -> Result<()> {
    conn.execute("DELETE FROM profile_mods WHERE profile_id=?1", [id])?;
    for (m, on) in mods {
        conn.execute(
            "INSERT INTO profile_mods SELECT ?1,id,?3 FROM mods WHERE id=?2 AND core=0 AND build_id=(SELECT build_id FROM profiles WHERE id=?1)",
            params![id, m, on],
        )?;
    }
    Ok(())
}

/// Création (id = 0) à partir de la sélection fournie, ou mise à jour.
pub fn save(conn: &Connection, p: &Profile) -> Result<i64> {
    if p.name.trim().is_empty() {
        bail!("Le nom du profil est obligatoire.");
    }
    let tx = conn.unchecked_transaction()?;
    let args = serde_json::to_string(&p.args)?;
    let id = if p.id == 0 {
        tx.execute("INSERT INTO profiles(build_id,name,args,notes,image,created) VALUES(?1,?2,?3,?4,?5,?6)",
            params![p.build_id, p.name.trim(), args, p.notes, p.image, db::now()]).context("Un profil porte déjà ce nom pour cette build.")?;
        tx.last_insert_rowid()
    } else {
        tx.execute("UPDATE profiles SET name=?2,args=?3,notes=?4,image=?5 WHERE id=?1", params![p.id, p.name.trim(), args, p.notes, p.image])?;
        p.id
    };
    write_mods(&tx, id, &p.mods)?;
    db::log(&tx, "profile_changed", &format!("Profil enregistré : {}", p.name), Some(p.build_id))?;
    tx.commit()?;
    Ok(id)
}

pub fn remove(conn: &Connection, id: i64) -> Result<()> {
    let p = get(conn, id)?;
    conn.execute("UPDATE builds SET active_profile_id=NULL WHERE active_profile_id=?1", [id])?;
    conn.execute("DELETE FROM profiles WHERE id=?1", [id])?;
    db::log(conn, "profile_changed", &format!("Profil supprimé : {}", p.name), Some(p.build_id))
}

/// Applique exactement le profil : un mod absent du profil est désactivé (aucun mélange).
pub fn activate(ctx: &Ctx, conn: &Connection, id: i64, dry: bool) -> Result<Report> {
    let p = get(conn, id)?;
    let changes: Vec<(i64, bool)> = mods::list(conn, Some(p.build_id))?
        .into_iter()
        .filter(|m| !m.core)
        .filter_map(|m| {
            let want = p.mods.get(&m.id).copied().unwrap_or(false);
            (want != m.enabled).then_some((m.id, want))
        })
        .collect();
    let report = mods::set_enabled(ctx, conn, &changes, dry)?;
    if !dry {
        conn.execute("UPDATE builds SET active_profile_id=?2 WHERE id=?1", params![p.build_id, id])?;
        let b = builds::get(conn, p.build_id)?;
        db::log(conn, "profile_changed", &format!("Profil « {} » activé sur {}", p.name, b.name), Some(b.id))?;
    }
    Ok(report)
}

/// Export portable : les mods sont désignés par leur nom.
#[derive(Debug, Serialize, Deserialize)]
pub struct Exported {
    pub name: String,
    pub args: Vec<String>,
    pub notes: String,
    pub mods: BTreeMap<String, bool>,
}

pub fn export(conn: &Connection, id: i64) -> Result<String> {
    let p = get(conn, id)?;
    let names: BTreeMap<i64, String> = mods::list(conn, Some(p.build_id))?.into_iter().map(|m| (m.id, m.name)).collect();
    let e = Exported { name: p.name, args: p.args, notes: p.notes, mods: p.mods.iter().filter_map(|(k, v)| Some((names.get(k)?.clone(), *v))).collect() };
    Ok(serde_json::to_string_pretty(&e)?)
}

/// Les arguments importés ne sont pas repris automatiquement : ils viennent d'un fichier tiers.
pub fn import(conn: &Connection, build_id: i64, json: &str) -> Result<Vec<String>> {
    let e: Exported = serde_json::from_str(json).context("Fichier de profil invalide")?;
    let have = mods::list(conn, Some(build_id))?;
    let mut missing = vec![];
    let mut sel = BTreeMap::new();
    for (name, on) in &e.mods {
        match have.iter().find(|m| m.name.eq_ignore_ascii_case(name)) {
            Some(m) => {
                sel.insert(m.id, *on);
            }
            None => missing.push(format!("Mod absent : {name}")),
        }
    }
    if !e.args.is_empty() {
        missing.push(format!("Arguments non importés (à saisir vous-même) : {}", e.args.join(" ")));
    }
    let taken = list(conn)?.iter().any(|p| p.build_id == build_id && p.name.eq_ignore_ascii_case(&e.name));
    let name = if taken { format!("{} (importé {})", e.name, db::now()) } else { e.name };
    save(conn, &Profile { build_id, name, notes: e.notes, mods: sel, ..Default::default() })?;
    Ok(missing)
}
