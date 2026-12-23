//! Scan en lecture seule : `cargo run -p mandy-core --example scan -- <base temporaire> <dossiers…>`
//! Écrit uniquement dans la base temporaire indiquée.
use mandy_core::{archive, builds, diagnostics, mods, scanner, Ctx};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

fn main() -> mandy_core::Result<()> {
    let mut args = std::env::args().skip(1);
    let ctx = Ctx::new(args.next().expect("base temporaire"))?;
    let roots: Vec<PathBuf> = args.map(PathBuf::from).collect();
    let hints = scanner::read_hints(std::path::Path::new(&std::env::var("APPDATA")?));
    let t = std::time::Instant::now();
    let r = scanner::scan(&roots, &hints, &AtomicBool::new(false), |_| {})?;
    println!("{} dossiers, {} fichiers, {:?}, {} erreurs", r.dirs, r.files, t.elapsed(), r.errors.len());
    for g in &r.games {
        println!("JEU {} v{} {}% {}", g.path, g.version, g.confidence, g.evidence.join(", "));
    }
    let conn = ctx.db()?;
    for rt in &r.runtimes {
        println!("BUILD {} v{} {}% {}\n  lanceur {}\n  moteur {}\n  jeu {}\n  données {}\n  mods {}", rt.name, rt.version, rt.confidence, rt.evidence.join(", "), rt.launch_exe, rt.engine_exe, rt.game_dir, rt.data_dir, rt.mods_dir);
        let id = builds::save(&conn, &builds::from_runtime(rt))?;
        mods::discover(&conn, id)?;
        for m in mods::list(&conn, Some(id))? {
            println!("    mod {:40} actif={} composant={} fichiers={}", m.name, m.enabled, m.core, m.files.len());
        }
        for c in diagnostics::run(&ctx, &conn, id)? {
            println!("    [{}] {} : {}", c.status, c.label, c.detail);
        }
    }
    println!("--- archives");
    for a in r.archives.iter().filter(|a| a.ends_with(".7z") || a.contains("WebShooters")) {
        match archive::list(std::path::Path::new(a)) {
            Ok(v) => println!("ARCHIVE {a} : {} fichiers", v.len()),
            Err(e) => println!("ARCHIVE {a} : {e}"),
        }
    }
    println!("{} archives liées", r.archives.len());
    Ok(())
}
