//! Tests d'intégration sur de faux dossiers : aucune installation réelle n'est touchée.
use mandy_core::fsx::{self, Txn};
use mandy_core::process::Proc;
use mandy_core::{archive, builds, diagnostics, mods, playtime, profiles, saves, scanner, snapshots, tools, Ctx};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

fn put(p: &Path, content: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

struct Env {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    ctx: Ctx,
}

fn env() -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_path_buf();
    let game = root.join("GTA6.Fake.v1.0.2.1");
    for f in ["game_scarlett_master.exe", "common.rpf", "data.rpf", "levels.rpf", "audio.rpf", "MicrosoftGame.Config"] {
        put(&game.join(f), f);
    }
    for port in ["vodka", "tequila"] {
        let rt = root.join(format!("dossier-{port}"));
        put(&rt.join(format!("{port}.exe")), "engine");
        put(&rt.join(format!("{port}-launcher.exe")), "launcher");
        put(&rt.join("vise-bundle.json"), r#"{"target_build":"1.0.2.1"}"#);
        put(&rt.join("README.md"), "# Demo v0.8.1");
        put(&rt.join("plugins/core.asi"), "core");
        put(&rt.join("plugins/extra.asi"), "extra");
        put(&rt.join("plugins/.disabled/off.asi"), "off");
        put(&rt.join("mods/README.txt"), "doc");
        put(&rt.join(".vise-install-manifest.json"), r#"{"installed_files":["plugins/core.asi"]}"#);
        put(&root.join(format!("data-{port}/1/saves/slot")), "progression");
        put(&root.join(format!("appdata/app.{port}/launcher-config.json")), &serde_json::json!({"paths": {
            "larpExe": rt.join(format!("{port}.exe")), "gameDir": game, "dataDir": root.join(format!("data-{port}"))}}).to_string());
    }
    // Un dossier au nom trompeur ne doit rien donner.
    put(&root.join("Vodka GTA VI ultimate/notes.txt"), "rien");
    let ctx = Ctx::new(root.join("app")).unwrap();
    Env { _tmp: tmp, root, ctx }
}

fn scan(e: &Env) -> scanner::ScanResult {
    let hints = scanner::read_hints(&e.root.join("appdata"));
    scanner::scan(&[e.root.clone()], &hints, &AtomicBool::new(false), |_| {}).unwrap()
}

fn setup(e: &Env) -> Vec<builds::Build> {
    let conn = e.ctx.db().unwrap();
    for r in scan(e).runtimes {
        let id = builds::save(&conn, &builds::from_runtime(&r)).unwrap();
        mods::discover(&conn, id).unwrap();
    }
    builds::list(&conn).unwrap()
}

#[test]
fn detects_two_builds_and_one_game_without_writing() {
    let e = env();
    let before = fsx::list_files(&e.root.join("dossier-vodka")).len();
    let r = scan(&e);
    assert_eq!(r.games.len(), 1);
    assert_eq!(r.games[0].version, "1.0.2.1");
    let mut names: Vec<_> = r.runtimes.iter().map(|x| x.name.clone()).collect();
    names.sort();
    assert_eq!(names, ["Tequila", "VODKA"]);
    assert!(r.runtimes.iter().all(|x| x.engine_exe.ends_with(".exe") && !x.engine_exe.ends_with("-launcher.exe")));
    assert!(r.runtimes.iter().all(|x| x.launch_exe.ends_with("-launcher.exe") && x.version == "0.8.1" && x.confidence >= 80));
    assert_eq!(fsx::list_files(&e.root.join("dossier-vodka")).len(), before);
}

#[test]
fn scan_can_be_cancelled() {
    let e = env();
    let r = scanner::scan(&[e.root.clone()], &[], &AtomicBool::new(true), |_| {}).unwrap();
    assert!(r.cancelled && r.runtimes.is_empty());
}

#[test]
fn playtime_is_attributed_without_double_count_and_survives_crashes() {
    let e = env();
    let bs = setup(&e);
    let conn = e.ctx.db().unwrap();
    let (a, b) = (&bs[0], &bs[1]);
    let proc = |x: &builds::Build, pid, start| Proc { pid, exe: x.engine_exe.to_uppercase(), start };
    let mut pending = vec![];
    // Le lanceur seul ne compte pas.
    playtime::tick(&conn, &[Proc { pid: 1, exe: a.launch_exe.clone(), start: 990 }], 1000, &mut pending).unwrap();
    assert!(playtime::sessions(&conn).unwrap().is_empty());
    // Deux processus du même moteur = une session.
    let run = [proc(a, 10, 1000), proc(a, 11, 1001)];
    for t in [1000, 1060, 1060, 1120] {
        playtime::tick(&conn, &run, t, &mut pending).unwrap();
    }
    assert_eq!(playtime::sessions(&conn).unwrap().len(), 1);
    playtime::tick(&conn, &[], 1180, &mut pending).unwrap();
    assert_eq!(playtime::sessions(&conn).unwrap()[0].duration, 180);
    // Application tuée en pleine partie : au redémarrage on s'arrête au dernier battement.
    playtime::tick(&conn, &[proc(b, 20, 2000)], 2000, &mut pending).unwrap();
    playtime::tick(&conn, &[proc(b, 20, 2000)], 2060, &mut pending).unwrap();
    playtime::tick(&conn, &[], 90_000, &mut pending).unwrap();
    let s = playtime::sessions(&conn).unwrap();
    assert_eq!((s[0].duration, s[0].status.as_str()), (60, "recovered"));
    // Trou (veille) avec le même processus : le trou n'est pas compté.
    playtime::tick(&conn, &[proc(a, 30, 100_000)], 100_000, &mut pending).unwrap();
    playtime::tick(&conn, &[proc(a, 30, 100_000)], 103_600, &mut pending).unwrap();
    playtime::tick(&conn, &[proc(a, 30, 100_000)], 103_660, &mut pending).unwrap();
    playtime::tick(&conn, &[], 103_660, &mut pending).unwrap();
    let total: i64 = playtime::sessions(&conn).unwrap().iter().map(|s| s.duration).sum();
    assert_eq!(total, 180 + 60 + 60);
    assert_eq!(builds::list(&conn).unwrap().iter().map(|b| b.playtime).sum::<i64>(), total);
}

#[test]
fn discovers_existing_mods_and_toggles_them_natively() {
    let e = env();
    let b = setup(&e).into_iter().find(|b| b.name == "VODKA").unwrap();
    let conn = e.ctx.db().unwrap();
    let list = mods::list(&conn, Some(b.id)).unwrap();
    assert_eq!(list.len(), 3);
    assert!(list.iter().find(|m| m.name == "core").unwrap().core);
    let off = list.iter().find(|m| m.name == "off").unwrap();
    assert!(!off.enabled);
    let extra = list.iter().find(|m| m.name == "extra").unwrap();
    mods::set_enabled(&e.ctx, &conn, &[(extra.id, false), (off.id, true)], false).unwrap();
    let rt = Path::new(&b.runtime_dir);
    assert!(rt.join("plugins/.disabled/extra.asi").is_file() && !rt.join("plugins/extra.asi").exists());
    assert!(rt.join("plugins/off.asi").is_file());
    mods::set_enabled(&e.ctx, &conn, &[(extra.id, true)], false).unwrap();
    assert!(rt.join("plugins/extra.asi").is_file());
}

fn zip_file(path: &Path, entries: &[(&str, &str)]) {
    let mut z = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for (n, c) in entries {
        z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(c.as_bytes()).unwrap();
    }
    z.finish().unwrap();
}

fn install(e: &Env, conn: &rusqlite::Connection, build: i64, name: &str, entries: &[(&str, &str)]) -> i64 {
    let zip = e.root.join(format!("{name}.zip"));
    zip_file(&zip, entries);
    let plan = mods::preview(&zip).unwrap();
    let req = mods::InstallRequest {
        build_id: build,
        source: zip.display().to_string(),
        meta: mods::Mod { name: name.into(), ..Default::default() },
        files: plan.files,
        allow_game: false,
    };
    mods::install(&e.ctx, conn, &req, false).unwrap();
    mods::list(conn, Some(build)).unwrap().into_iter().find(|m| m.name == name).unwrap().id
}

#[test]
fn install_backs_up_detects_conflicts_and_uninstall_restores() {
    let e = env();
    let b = setup(&e).remove(0);
    let conn = e.ctx.db().unwrap();
    let rt = Path::new(&b.runtime_dir);
    put(&rt.join("mods/common/data/handling.meta"), "original");
    let read = || fs::read_to_string(rt.join("mods/common/data/handling.meta")).unwrap();

    let a = install(&e, &conn, b.id, "A", &[("Pack/mods/common/data/handling.meta", "A"), ("Pack/readme.txt", "doc")]);
    assert_eq!(read(), "A");
    let second = install(&e, &conn, b.id, "B", &[("mods/common/data/handling.meta", "B")]);
    assert_eq!(read(), "B");
    assert!(mods::conflicts(&conn).unwrap().iter().any(|c| c.kind == "same_path"));
    assert!(mods::uninstall(&e.ctx, &conn, a, false).is_err(), "A est recouvert par B");
    mods::uninstall(&e.ctx, &conn, second, false).unwrap();
    assert_eq!(read(), "A");
    mods::uninstall(&e.ctx, &conn, a, false).unwrap();
    assert_eq!(read(), "original");
}

#[test]
fn externally_modified_file_is_preserved() {
    let e = env();
    let b = setup(&e).remove(0);
    let conn = e.ctx.db().unwrap();
    let id = install(&e, &conn, b.id, "Perso", &[("x.asi", "v1")]);
    let target = Path::new(&b.runtime_dir).join("plugins/x.asi");
    fs::write(&target, "modifié à la main").unwrap();
    assert!(mods::set_enabled(&e.ctx, &conn, &[(id, false)], false).is_err());
    let report = mods::uninstall(&e.ctx, &conn, id, false).unwrap();
    assert!(target.is_file() && !report.warnings.is_empty());
}

#[test]
fn dry_run_changes_nothing() {
    let e = env();
    let b = setup(&e).remove(0);
    let conn = e.ctx.db().unwrap();
    let m = mods::list(&conn, Some(b.id)).unwrap().into_iter().find(|m| m.name == "extra").unwrap();
    let r = mods::set_enabled(&e.ctx, &conn, &[(m.id, false)], true).unwrap();
    assert!(!r.changes.is_empty() && Path::new(&b.runtime_dir).join("plugins/extra.asi").is_file());
    let r = mods::uninstall(&e.ctx, &conn, m.id, true).unwrap();
    assert!(!r.changes.is_empty() && mods::get(&conn, m.id).unwrap().enabled);
}

#[test]
fn profile_switch_is_exact_and_importable() {
    let e = env();
    let b = setup(&e).remove(0);
    let conn = e.ctx.db().unwrap();
    let all = mods::list(&conn, Some(b.id)).unwrap();
    let off = all.iter().find(|m| m.name == "off").unwrap().id;
    let p = profiles::save(&conn, &profiles::Profile { build_id: b.id, name: "Ultimate".into(), mods: [(off, true)].into(), ..Default::default() }).unwrap();
    profiles::activate(&e.ctx, &conn, p, false).unwrap();
    let after = mods::list(&conn, Some(b.id)).unwrap();
    assert!(after.iter().find(|m| m.name == "off").unwrap().enabled);
    assert!(!after.iter().find(|m| m.name == "extra").unwrap().enabled);
    assert!(after.iter().find(|m| m.name == "core").unwrap().enabled, "les composants du port restent");
    let json = profiles::export(&conn, p).unwrap();
    assert!(profiles::import(&conn, b.id, &json).unwrap().is_empty());
}

#[test]
fn failed_profile_switch_rolls_back() {
    let e = env();
    let b = setup(&e).remove(0);
    let conn = e.ctx.db().unwrap();
    let all = mods::list(&conn, Some(b.id)).unwrap();
    let id = |n: &str| all.iter().find(|m| m.name == n).unwrap().id;
    // La copie désactivée de « off » est altérée : l'activation doit échouer après la désactivation de « extra ».
    fs::write(Path::new(&b.runtime_dir).join("plugins/.disabled/off.asi"), "altéré").unwrap();
    assert!(mods::set_enabled(&e.ctx, &conn, &[(id("extra"), false), (id("off"), true)], false).is_err());
    assert!(Path::new(&b.runtime_dir).join("plugins/extra.asi").is_file());
    assert!(mods::get(&conn, id("extra")).unwrap().enabled);
}

#[test]
fn hostile_archives_are_refused() {
    let e = env();
    for bad in ["../evil.asi", "plugins/../../evil.asi", "C:/Windows/evil.asi", "/abs.asi", "a/CON.asi", "x.asi:stream"] {
        let z = e.root.join("bad.zip");
        zip_file(&z, &[(bad, "x")]);
        assert!(archive::list(&z).is_err(), "{bad}");
        assert!(archive::extract(&z, &e.root.join("out")).is_err(), "{bad}");
    }
    assert!(!e.root.join("evil.asi").exists());
    assert!(fsx::safe_join(&e.root, "ok/fichier.txt").is_ok());
}

#[test]
fn seven_zip_free_formats_and_scripts_are_not_installed() {
    let plan = mods::plan(&["Mod/INSTALL.cmd".into(), "Mod/plugins/a.asi".into(), "model.ydr".into()]);
    assert!(plan.files[0].root.is_empty());
    assert_eq!(plan.files[1].dest, "plugins/a.asi");
    assert_eq!((plan.files[2].root.as_str(), plan.files[2].dest.as_str()), ("mods", "stream/model.ydr"));
    assert!(!plan.warnings.is_empty());
}

#[test]
fn save_and_restore_keep_a_safety_copy() {
    let e = env();
    let b = setup(&e).remove(0);
    let conn = e.ctx.db().unwrap();
    let data = PathBuf::from(&b.save_paths[0]);
    put(&data.join("1/temp/core.dmp"), "bruit");
    let id = saves::create(&e.ctx, &conn, b.id, "Début", "manuelle").unwrap();
    fs::write(data.join("1/saves/slot"), "écrasé").unwrap();
    put(&data.join("1/saves/nouveau"), "n");
    let preview = saves::restore(&e.ctx, &conn, id, true).unwrap();
    assert_eq!(fs::read_to_string(data.join("1/saves/slot")).unwrap(), "écrasé");
    assert!(preview.changes.iter().any(|c| c.action == "retirer"));
    saves::restore(&e.ctx, &conn, id, false).unwrap();
    assert_eq!(fs::read_to_string(data.join("1/saves/slot")).unwrap(), "progression");
    assert!(!data.join("1/saves/nouveau").exists());
    assert!(data.join("1/temp/core.dmp").exists(), "les fichiers hors sauvegarde restent");
    assert_eq!(saves::list(&conn).unwrap().len(), 2, "filet créé avant restauration");
}

#[test]
fn snapshot_compare_and_restore() {
    let e = env();
    let b = setup(&e).remove(0);
    let conn = e.ctx.db().unwrap();
    let rt = Path::new(&b.runtime_dir);
    let id = snapshots::create(&e.ctx, &conn, b.id, "Référence", "manuel", false).unwrap();
    fs::write(rt.join("plugins/extra.asi"), "cassé !!").unwrap();
    fs::remove_file(rt.join("plugins/core.asi")).unwrap();
    put(&rt.join("plugins/intrus.asi"), "i");
    let kinds: Vec<_> = snapshots::compare(&conn, id).unwrap().into_iter().map(|d| d.kind).collect();
    assert_eq!(kinds.len(), 3, "{kinds:?}");
    snapshots::restore(&e.ctx, &conn, id, true, false).unwrap();
    assert_eq!(fs::read_to_string(rt.join("plugins/extra.asi")).unwrap(), "extra");
    assert!(rt.join("plugins/core.asi").is_file() && !rt.join("plugins/intrus.asi").exists());
    assert!(snapshots::compare(&conn, id).unwrap().is_empty());
}

#[test]
fn interrupted_transaction_is_rolled_back_at_startup() {
    let e = env();
    let a = e.root.join("t/a");
    put(&a, "a");
    let mut t = Txn::begin(&e.ctx.data_dir).unwrap();
    t.mv(&a, &e.root.join("t/b")).unwrap();
    assert!(Txn::begin(&e.ctx.data_dir).is_err(), "une seule opération à la fois");
    std::mem::forget(t); // simule un arrêt brutal
    assert!(fsx::recover_journal(&e.ctx.data_dir).unwrap().is_some());
    assert!(a.is_file() && !e.root.join("t/b").exists());
}

#[test]
fn clone_compare_diagnose_and_clean() {
    let e = env();
    let b = setup(&e).remove(0);
    let conn = e.ctx.db().unwrap();
    let dest = e.root.join("clone");
    let items: Vec<String> = builds::top_entries(Path::new(&b.runtime_dir)).unwrap().into_iter().map(|x| x.name).collect();
    builds::clone(&e.ctx, &conn, b.id, &dest, &items, "Copie", false).unwrap();
    let c = builds::compare(&conn, Path::new(&b.runtime_dir), &dest, true).unwrap();
    assert_eq!((c.only_a, c.only_b, c.different), (0, 0, 0));
    assert!(builds::clone(&e.ctx, &conn, b.id, &dest, &items, "Encore", false).is_err(), "destination non vide");

    let checks = diagnostics::run(&e.ctx, &conn, b.id).unwrap();
    assert!(checks.iter().all(|c| c.status != "error"), "{checks:?}");
    fs::remove_file(&b.engine_exe).unwrap();
    assert!(diagnostics::run(&e.ctx, &conn, b.id).unwrap().iter().any(|c| c.status == "error"));

    put(&Path::new(&b.save_paths[0]).join("1/temp/x.dmp"), "dump");
    let temp = tools::temp_files(&e.ctx, &conn).unwrap();
    assert_eq!(temp.len(), 1);
    let outsider = e.root.join("GTA6.Fake.v1.0.2.1/common.rpf").display().to_string();
    assert_eq!(tools::clean(&e.ctx, &conn, &[outsider.clone()]).unwrap().0, 0);
    assert!(Path::new(&outsider).is_file());

    builds::remove(&conn, b.id).unwrap();
    assert!(Path::new(&b.launch_exe).is_file(), "retirer la référence ne supprime rien");
}

#[test]
fn detected_mod_that_rewrote_its_settings_can_still_be_toggled() {
    let e = env();
    let b = setup(&e).remove(0);
    let conn = e.ctx.db().unwrap();
    let id = mods::list(&conn, Some(b.id)).unwrap().into_iter().find(|m| m.name == "extra").unwrap().id;
    let file = Path::new(&b.runtime_dir).join("plugins/extra.asi");
    fs::write(&file, "réglages réécrits par le mod").unwrap();
    mods::set_enabled(&e.ctx, &conn, &[(id, false)], false).unwrap();
    mods::set_enabled(&e.ctx, &conn, &[(id, true)], false).unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), "réglages réécrits par le mod");
}

#[test]
fn icone_executable_refuse_un_faux_programme() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("faux.exe");
    std::fs::write(&exe, b"pas un programme").unwrap();
    assert!(mandy_core::modules::icon::exe_icon(&exe).is_err());
}

#[test]
fn graphismes_lecture_et_commande_de_preparation() {
    use mandy_core::modules::gfx;
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app.port.test");
    let data = app.join("data").join("ABC");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("settings.ini"), "[picture]\r\nvignette = off\r\n").unwrap();
    let cfg = serde_json::json!({"paths": {"larpExe": "C:\\p\\port.exe", "gameDir": "C:\\jeu", "cacheDir": "C:\\cache", "dataDir": app.join("data")},
        "launch": {"console": "series-s", "vsync": false, "resolution": "1920x1080", "mfgUnlocker": "x"}});
    std::fs::write(app.join("launcher-config.json"), cfg.to_string()).unwrap();

    let g = gfx::read(dir.path(), "C:/p/port.exe").unwrap();
    assert_eq!((g.settings[0].key.as_str(), g.settings[0].value.as_str()), ("vignette", "off"));
    assert!(g.launch.contains_key("vsync") && !g.launch.contains_key("mfgUnlocker"));
    let p = gfx::prepare(dir.path(), "C:\\p\\port.exe", "balanced").unwrap();
    assert_eq!(p.args, ["prepare-shaders", "C:\\jeu", "--prepare-mode", "balanced", "--console", "series-s"]);
    assert_eq!(p.env["LARP_RESOLUTION"], "1920x1080");
    assert!(gfx::prepare(dir.path(), "C:\\p\\port.exe", "--pipelines").is_err());
    assert!(gfx::read(dir.path(), "C:\\autre.exe").is_err());
}

#[test]
fn logo_de_mod_trouve_dans_le_dossier_ou_le_code() {
    use mandy_core::modules::{modlogo, mods::{Mod, ModFile}};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_string_lossy().to_string();
    std::fs::create_dir_all(dir.path().join("plugins/Demo")).unwrap();
    std::fs::create_dir_all(dir.path().join("scripts/art")).unwrap();
    std::fs::write(dir.path().join("plugins/Demo.asi"), b"x").unwrap();
    std::fs::write(dir.path().join("plugins/Demo/banner.png"), b"png").unwrap();
    std::fs::write(dir.path().join("scripts/s.luau"), "local a = load(\"art/logo.png\")\nlocal b = \"../../dehors/logo.png\"").unwrap();
    std::fs::write(dir.path().join("scripts/art/logo.png"), b"png2").unwrap();
    let one = |rel: &str| Mod { files: vec![ModFile { root: root.clone(), rel: rel.into(), ..Default::default() }], ..Default::default() };
    assert_eq!(modlogo::find(&one("plugins/Demo.asi")).unwrap().bytes, b"png");
    assert_eq!(modlogo::find(&one("scripts/s.luau")).unwrap().bytes, b"png2");
    assert!(modlogo::find(&one("plugins/Rien.asi")).is_none());
}

#[test]
fn actions_groupees_historique_export_et_import_de_liste() {
    let e = env();
    let b = setup(&e).remove(0);
    let conn = e.ctx.db().unwrap();
    let rt = Path::new(&b.runtime_dir);
    let id = |n: &str| mods::list(&conn, Some(b.id)).unwrap().into_iter().find(|m| m.name == n).unwrap().id;
    let (extra, off) = (id("extra"), id("off"));
    let list = mods::export_list(&conn, b.id).unwrap();
    assert!(list.contains("\"extra\"") && !list.contains("\"core\""));

    mods::set_enabled(&e.ctx, &conn, &[(extra, false), (off, true)], false).unwrap();
    assert_eq!(mods::history(&conn, extra).unwrap().len(), 1);

    // La liste exportée remet les états d'origine ; un mod absent est seulement signalé.
    let with_ghost = list.replacen("\"mods\": [", "\"mods\": [{\"name\":\"fantome\"},", 1);
    let dry = mods::import_list(&e.ctx, &conn, b.id, &with_ghost, true).unwrap();
    assert!(!dry.changes.is_empty() && dry.warnings.iter().any(|w| w.contains("fantome")));
    assert!(rt.join("plugins/off.asi").is_file());
    mods::import_list(&e.ctx, &conn, b.id, &with_ghost, false).unwrap();
    assert!(rt.join("plugins/extra.asi").is_file() && rt.join("plugins/.disabled/off.asi").is_file());
    assert!(mods::import_list(&e.ctx, &conn, b.id, "{}", false).is_err());

    mods::uninstall_many(&e.ctx, &conn, &[extra, off], true).unwrap();
    assert!(mods::get(&conn, extra).is_ok() && rt.join("plugins/extra.asi").is_file());
    mods::uninstall_many(&e.ctx, &conn, &[extra, off], false).unwrap();
    assert!(mods::get(&conn, extra).is_err() && mods::get(&conn, off).is_err() && !rt.join("plugins/extra.asi").exists());
}

#[test]
fn desactivation_faite_hors_de_mandy_est_reconnue() {
    let e = env();
    let rt = e.root.join("dossier-vodka");
    put(&rt.join("mods/Outil.asi"), "code");
    put(&rt.join("mods/Outil.ini"), "reglage");
    let b = setup(&e).into_iter().find(|b| b.name == "VODKA").unwrap();
    let conn = e.ctx.db().unwrap();
    let get = |n: &str| mods::list(&conn, Some(b.id)).unwrap().into_iter().find(|m| m.name == n).unwrap();
    assert!(get("Outil").enabled);
    let rt = Path::new(&b.runtime_dir);

    // Le lanceur renomme un fichier et déplace un plugin : Mandy le voit sans rien toucher.
    fs::rename(rt.join("mods/Outil.asi"), rt.join("mods/Outil.asi.disabled")).unwrap();
    fs::rename(rt.join("plugins/extra.asi"), rt.join("plugins/.disabled/extra.asi")).unwrap();
    assert_eq!(mods::sync(&conn).unwrap(), 2);
    assert!(!get("Outil").enabled && !get("extra").enabled);
    assert_eq!(mods::sync(&conn).unwrap(), 0);
    let count = mods::list(&conn, Some(b.id)).unwrap().len();
    assert_eq!(mods::discover(&conn, b.id).unwrap(), 0);
    assert_eq!(mods::list(&conn, Some(b.id)).unwrap().len(), count);

    // Réactivation depuis Mandy : le fichier reprend son nom.
    let id = get("Outil").id;
    mods::set_enabled(&e.ctx, &conn, &[(id, true)], false).unwrap();
    assert!(rt.join("mods/Outil.asi").is_file() && !rt.join("mods/Outil.asi.disabled").exists());

    // Réactivation hors de Mandy : reconnue aussi.
    fs::rename(rt.join("plugins/.disabled/extra.asi"), rt.join("plugins/extra.asi")).unwrap();
    assert_eq!(mods::sync(&conn).unwrap(), 1);
    assert!(get("extra").enabled);

    // Un mod déjà désactivé au moment de la détection ne fait qu'une seule entrée.
    conn.execute("DELETE FROM mods WHERE id=?1", [id]).unwrap();
    fs::rename(rt.join("mods/Outil.asi"), rt.join("mods/Outil.asi.disabled")).unwrap();
    assert_eq!(mods::discover(&conn, b.id).unwrap(), 1);
    let m = get("Outil");
    assert!(!m.enabled && m.files.len() == 2);
    mods::uninstall(&e.ctx, &conn, m.id, false).unwrap();
    assert!(!rt.join("mods/Outil.asi.disabled").exists() && !rt.join("mods/Outil.ini").exists());
}

#[test]
fn statistiques_d_images_et_lecture_presentmon() {
    use mandy_core::modules::telemetry::{gpu_engine_usage, parse_header, parse_line, stats};
    let c = parse_header("Application,ProcessID,MsBetweenPresents,MsUntilDisplayed").unwrap();
    assert_eq!(parse_line(&c, "x.exe,1,16.5,20").unwrap().ms, 16.5);
    assert_eq!(parse_line(&c, "x.exe,1,10,NA").unwrap().latency, None);
    assert!(parse_line(&c, "x.exe,1,NA,NA").is_none() && parse_header("warning: something").is_none());

    // Données synthétiques : 990 images à 10 ms et 10 à 100 ms.
    let mut f = vec![10.0f32; 990];
    f.extend([100.0; 10]);
    let s = stats(&f).unwrap();
    assert!((s.avg - 91.74).abs() < 0.1);
    assert!((s.low1.unwrap() - 10.0).abs() < 0.01 && (s.low01.unwrap() - 10.0).abs() < 0.01);
    assert_eq!(s.stutters, 10);
    let short = stats(&[10.0; 50]).unwrap();
    assert!(short.low1.is_none() && short.low01.is_none() && stats(&[]).is_none());

    let i = |n: &str, v: f64| (n.to_string(), v);
    let engines = [i("pid_1_luid_0_eng_0", 30.0), i("pid_2_luid_0_eng_0", 40.0), i("pid_2_luid_0_eng_1", 5.0)];
    assert_eq!(gpu_engine_usage(&engines, None), Some(70.0));
    assert_eq!(gpu_engine_usage(&engines, Some(1)), Some(30.0));
    assert_eq!(gpu_engine_usage(&engines, Some(9)), None);
}

#[test]
fn session_de_mesures_enregistree_reprise_et_exportee() {
    use mandy_core::modules::{perf, telemetry::{Frames, Sample}};
    let e = env();
    let b = setup(&e).remove(0);
    let conn = e.ctx.db().unwrap();
    let env_info = serde_json::json!({"cpu": "<test>"});
    let empty = perf::start(&conn, b.id, "benchmark", &env_info).unwrap();
    let id = perf::start(&conn, b.id, "game", &env_info).unwrap();
    for t in 0..3 {
        let s = Sample { t: 1_000_000 + t * 1000, cpu: Some(10.0 * t as f32), frames: Some(Frames { fps: 100.0, frametime: 10.0, ..Default::default() }), ..Default::default() };
        perf::add(&conn, id, &s, &[10.0; 100]).unwrap();
    }
    assert_eq!(perf::recover(&conn).unwrap(), 2);
    let list = perf::list(&conn).unwrap();
    assert_eq!(list.len(), 1, "la session vide {empty} est supprimée");
    assert_eq!(list[0]["summary"]["metrics"]["cpu_pct"]["avg"], 10.0);
    assert!(list[0]["summary"]["metrics"].get("gpu_temp_c").is_none());
    assert_eq!(list[0]["summary"]["fps"]["avg"], 100.0);
    let csv = perf::export(&conn, id, "csv").unwrap();
    assert!(csv.lines().count() == 4 && csv.starts_with("seconds,fps"));
    assert!(perf::export(&conn, id, "html").unwrap().contains("&lt;test&gt;"));
    assert!(perf::export(&conn, id, "exe").is_err());
    perf::remove(&conn, id).unwrap();
    assert!(perf::list(&conn).unwrap().is_empty());
}

#[test]
fn lecture_d_une_vraie_sortie_presentmon_2_6_1() {
    use mandy_core::modules::telemetry::{parse_header, parse_line};
    // En-tête et ligne relevés avec PresentMon 2.6.1 ; le nom du programme est remplacé.
    let c = parse_header("Application,ProcessID,SwapChainAddress,PresentRuntime,SyncInterval,PresentFlags,AllowsTearing,PresentMode,TimeInMs,MsBetweenSimulationStart,MsBetweenPresents,MsBetweenDisplayChange,MsInPresentAPI,MsRenderPresentLatency,MsUntilDisplayed,CPUStartTimeInMs,MsBetweenAppStart,MsCPUBusy,MsCPUWait,MsGPULatency,MsGPUTime,MsGPUBusy,MsGPUWait,MsAnimationError,AnimationTime,MsFlipDelay,MsAllInputToPhotonLatency,MsClickToPhotonLatency").unwrap();
    let f = parse_line(&c, "jeu.exe,1,0x20F067C3DC0,DXGI,0,0,0,Composed: Flip,11.7621,NA,5.26110000000000,5.57220000000000,0.05350000000000,0.20260000000000,10.6243,6.5769,5.2387,5.1852,0.0535,5.2446,0.1432,0.0848,0.0584,-0.8192,6.5769,NA,NA,NA").unwrap();
    assert!((f.ms - 5.2611).abs() < 0.001 && (f.latency.unwrap() - 10.6243).abs() < 0.001);
}

#[test]
fn atelier_de_mods() {
    use mandy_core::modules::workspace::{handle, Request as R};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("projets");
    let id = handle(&root, R::Create { name: "Mon mod".into(), author: "moi".into(), script: true }).unwrap().as_str().unwrap().to_string();
    let p = || id.clone();
    let script = "scripts/Mon_mod.luau".to_string();
    let dir = root.join(&id);
    let read = |path: &str| handle(&root, R::Read { project: p(), path: path.into() }).unwrap();

    // Écriture protégée par l'empreinte ; les fins de ligne du fichier sont conservées.
    fs::write(dir.join(&script), "a\r\nb\r\n").unwrap();
    let sha = read(&script)["sha256"].as_str().unwrap().to_string();
    handle(&root, R::Version { project: p(), label: "base".into() }).unwrap();
    handle(&root, R::Write { project: p(), path: script.clone(), content: "a\nc\n".into(), expected: sha.clone() }).unwrap();
    assert_eq!(fs::read(dir.join(&script)).unwrap(), b"a\r\nc\r\n");
    assert!(handle(&root, R::Write { project: p(), path: script.clone(), content: "x".into(), expected: sha }).is_err());

    // Chemins sortants et dossiers réservés refusés.
    for bad in ["../x", ".git/config", "a/.GIT/hooks/x", "GIT~1/config", ".mandy/x"] {
        assert!(handle(&root, R::NewFile { project: p(), path: bad.into() }).is_err(), "{bad}");
    }
    assert!(handle(&root, R::Project { project: "..".into() }).is_err());

    let detail = handle(&root, R::Project { project: p() }).unwrap();
    let version = detail["versions"][0]["id"].as_str().unwrap().to_string();
    let diff = handle(&root, R::Diff { project: p(), path: script.clone(), version: Some(version.clone()), other: None }).unwrap();
    let tags: String = diff.as_array().unwrap().iter().map(|l| l["tag"].as_str().unwrap()).collect();
    assert_eq!(tags, " -+");

    // Restauration : l'état actuel est d'abord gardé, les fichiers ajoutés vont à la corbeille.
    handle(&root, R::NewFile { project: p(), path: "nouveau.txt".into() }).unwrap();
    handle(&root, R::Restore { project: p(), version }).unwrap();
    assert_eq!(fs::read(dir.join(&script)).unwrap(), b"a\r\nb\r\n");
    assert!(!dir.join("nouveau.txt").exists() && dir.join(".mandy/trash").is_dir());
    assert_eq!(handle(&root, R::Project { project: p() }).unwrap()["versions"].as_array().unwrap().len(), 2);

    // Le paquet est installable tel quel par le gestionnaire de mods.
    let zip = tmp.path().join("paquet.zip");
    assert!(handle(&root, R::Package { project: p(), dest: dir.join("dedans.zip").display().to_string() }).is_err());
    handle(&root, R::Package { project: p(), dest: zip.display().to_string() }).unwrap();
    let plan = mods::preview(&zip).unwrap();
    assert!(plan.recognized, "{:?}", plan.warnings);
    assert!(plan.files.iter().any(|f| f.root == "runtime" && f.dest == script));

    // Import : la source reste intacte et un dépôt Git étranger n'est pas copié.
    let source = tmp.path().join("source");
    put(&source.join(".git/config"), "[core]");
    put(&source.join("scripts/s.luau"), "-- s");
    let other = handle(&root, R::Import { source: source.display().to_string() }).unwrap().as_str().unwrap().to_string();
    assert!(!root.join(&other).join(".git").exists() && root.join(&other).join("scripts/s.luau").is_file());
    assert!(source.join(".git/config").is_file());
    let again = handle(&root, R::Import { source: zip.display().to_string() }).unwrap();
    assert_eq!(again.as_str().unwrap(), "Mon mod 2");
    assert_eq!(handle(&root, R::List).unwrap()["projects"].as_array().unwrap().len(), 3);

    if handle(&root, R::Project { project: p() }).unwrap()["git"]["available"] == true {
        handle(&root, R::GitInit { project: p() }).unwrap();
        let git = handle(&root, R::Project { project: p() }).unwrap()["git"].clone();
        assert!(git["repo"] == true && !git["changes"].as_array().unwrap().is_empty());
    }
}

#[test]
fn requetes_de_l_interface_de_l_atelier() {
    // Formes exactes envoyées par src/pages/Workshop.tsx.
    for json in [
        r#"{"action":"list"}"#,
        r#"{"action":"create","name":"a","author":"","script":true}"#,
        r#"{"action":"import","source":"C:\\x.zip"}"#,
        r#"{"action":"project","project":"a"}"#,
        r#"{"action":"manifest","project":"a","manifest":{"name":"a","version":"1","author":"","description":"","url":"","requires":[],"incompatible":[]}}"#,
        r#"{"action":"read","project":"a","path":"f"}"#,
        r#"{"action":"write","project":"a","path":"f","content":"","expected":"h"}"#,
        r#"{"action":"new_file","project":"a","path":"f"}"#,
        r#"{"action":"rename","project":"a","from":"f","to":"g"}"#,
        r#"{"action":"delete","project":"a","path":"f"}"#,
        r#"{"action":"version","project":"a","label":""}"#,
        r#"{"action":"diff","project":"a","path":"f","version":"1","other":null}"#,
        r#"{"action":"restore","project":"a","version":"1"}"#,
        r#"{"action":"package","project":"a","dest":"C:\\p.zip"}"#,
        r#"{"action":"git_init","project":"a"}"#,
        r#"{"action":"git_commit","project":"a","message":"m"}"#,
    ] {
        serde_json::from_str::<mandy_core::modules::workspace::Request>(json).unwrap_or_else(|e| panic!("{json} : {e}"));
    }
}

#[test]
fn niveaux_et_regroupement_des_journaux() {
    use mandy_core::modules::debug::{group, level, Level};
    assert_eq!(level("[INFO] plugin load complete: loaded=8, failed=0"), Level::Info);
    assert_eq!(level("[WARN] game ui: read failed"), Level::Warn);
    assert_eq!(level("[ERROR] x"), Level::Error);
    assert_eq!(level("load finished, failed=0"), Level::Info);
    assert_eq!(level("Unhandled exception at 0x10"), Level::Error);
    let g = group("[WARN] a 1\n[ERROR] hook 0x7FF9AD at 12\n[ERROR] hook 0x1000 at 7\n[INFO] rien");
    assert_eq!((g.len(), g[0].level, g[0].count), (2, Level::Error, 2));
}

#[test]
fn plantages_windows_et_anonymisation() {
    use mandy_core::modules::debug::{anonymize, parse_crashes};
    // Même forme que la sortie réelle de wevtutil ; valeurs fictives.
    let event = |provider: &str, id: u32, data: &str| format!("<Event xmlns='x'><System><Provider Name='{provider}'/><EventID>{id}</EventID><TimeCreated SystemTime='2026-12-23T19:05:13.5738015Z'/></System><EventData>{data}</EventData></Event>");
    let data = |v: &[&str]| v.iter().enumerate().map(|(i, x)| format!("<Data Name='f{i}'>{x}</Data>")).collect::<String>();
    let xml = [
        event("Application Error", 1000, &data(&["Game.exe", "1", "0", "plug&amp;in.asi", "1", "0", "c0000005", "0x1a2b"])),
        event("Application Hang", 1002, &(data(&["game.exe"]) + "<Data Name='v'/>")),
        event("Application Error", 1000, &data(&["autre.exe"])),
        event("Autre source", 1000, &data(&["game.exe"])),
    ]
    .join("\n");
    let c = parse_crashes(&xml, &["game.exe".into()]);
    assert_eq!(c.len(), 2);
    assert_eq!((c[0].kind.as_str(), c[0].module.as_str(), c[0].code.as_str(), c[0].meaning.as_str()), ("crash", "plug&in.asi", "c0000005", "Violation d'accès mémoire."));
    assert_eq!((c[1].kind.as_str(), c[1].time), ("hang", 1798052713));

    let text = r"C:\Users\Jean Dupont\a et c:/users/jean dupont/b";
    assert_eq!(anonymize(text, r"C:\Users\Jean Dupont"), r"%USERPROFILE%\a et %USERPROFILE%/b");
}

#[test]
fn centre_de_debogage_sur_une_fausse_build() {
    use mandy_core::modules::debug::{handle, Request as R};
    let e = env();
    let builds = setup(&e);
    let conn = e.ctx.db().unwrap();
    let b = builds.iter().find(|b| b.name.to_lowercase().contains("vodka")).unwrap();
    let id = b.id;
    let log = Path::new(&b.runtime_dir).join("vise.log");
    put(&log, "[INFO] début\n[ERROR] extra.asi: load failed\n");
    let ask = |r| handle(&e.ctx, &conn, r);
    let path = log.display().to_string();

    let logs = ask(R::Logs { build_id: id }).unwrap();
    assert!(logs.as_array().unwrap().iter().any(|l| l["path"].as_str().unwrap().ends_with("vise.log")));
    let first = ask(R::Tail { build_id: id, path: path.clone(), offset: 0 }).unwrap();
    assert_eq!(first["lines"].as_array().unwrap().len(), 2);
    // La ligne incomplète attend le passage suivant.
    std::fs::OpenOptions::new().append(true).open(&log).unwrap().write_all(b"[WARN] suite\ncoup").unwrap();
    let next = ask(R::Tail { build_id: id, path: path.clone(), offset: first["offset"].as_u64().unwrap() }).unwrap();
    assert_eq!((next["reset"] == false, next["lines"].as_array().unwrap().len()), (true, 1));

    let analysis = ask(R::Analyze { build_id: id, path: path.clone() }).unwrap();
    assert_eq!(analysis["groups"][0]["level"], "error");
    assert_eq!(analysis["mods"].as_array().unwrap().len(), 1);
    assert_eq!(ask(R::Search { build_id: id, query: "EXTRA.asi".into() }).unwrap().as_array().unwrap().len(), 1);

    // Hors des dossiers de la build ou autre extension : refusé.
    put(&e.root.join("ailleurs.log"), "x");
    assert!(ask(R::Tail { build_id: id, path: e.root.join("ailleurs.log").display().to_string(), offset: 0 }).is_err());
    assert!(ask(R::Tail { build_id: id, path: b.engine_exe.clone(), offset: 0 }).is_err());

    let activity = ask(R::Activity { build_id: id, since: 0 }).unwrap();
    assert!(activity["processes"].as_array().unwrap().is_empty() && activity["total"].as_u64().unwrap() > 3);
    let report = e.root.join("rapport.md");
    ask(R::Report { build_id: id, dest: report.display().to_string() }).unwrap();
    let text = fs::read_to_string(report).unwrap();
    assert!(text.contains("## Contrôles") && text.contains("extra.asi: load failed"), "{text}");
}

#[test]
fn requetes_de_l_interface_de_debogage() {
    // Formes exactes envoyées par src/pages/Debug.tsx.
    for json in [
        r#"{"action":"logs","build_id":1}"#,
        r#"{"action":"tail","build_id":1,"path":"a.log","offset":0}"#,
        r#"{"action":"analyze","build_id":1,"path":"a.log"}"#,
        r#"{"action":"search","build_id":1,"query":"ab"}"#,
        r#"{"action":"crashes","build_id":1}"#,
        r#"{"action":"activity","build_id":1,"since":0}"#,
        r#"{"action":"report","build_id":1,"dest":"r.md"}"#,
    ] {
        serde_json::from_str::<mandy_core::modules::debug::Request>(json).unwrap_or_else(|e| panic!("{json} : {e}"));
    }
}

#[test]
fn explorateur_de_donnees() {
    use mandy_core::modules::explorer::{find, handle, signature, Request as R, Stamp, Target};
    assert_eq!(signature(b"9FPRp\xb0\x01\0"), "Archive RAGE (RPF), non décodée");
    assert!(signature(b"RDS5\xef\x60\0\0").contains("RDS5"));
    assert_eq!(signature(b"[section]\n"), "Texte");

    let e = env();
    let builds = setup(&e);
    let conn = e.ctx.db().unwrap();
    let b = builds.iter().find(|b| b.name.to_lowercase().contains("vodka")).unwrap();
    let rt = Path::new(&b.runtime_dir);
    put(&rt.join("a.ini"), "un\ndeux\n");
    put(&rt.join("b.ini"), "un\ntrois\n");
    let at = |rel: &str| Target { build_id: b.id, root: "runtime".into(), rel: rel.into() };
    let ask = |r| handle(&e.ctx, &conn, r);

    assert!(ask(R::Roots { build_id: b.id }).unwrap().as_array().unwrap().iter().any(|r| r["key"] == "game"));
    // Aucune sortie du dossier de la build.
    for bad in ["../vodka/x", "C:/Windows/win.ini", "plugins/../../x"] {
        assert!(ask(R::Info { at: at(bad) }).is_err(), "{bad}");
    }
    assert!(ask(R::List { at: Target { build_id: b.id, root: "ailleurs".into(), rel: String::new() } }).is_err());

    let info = ask(R::Info { at: at("a.ini") }).unwrap();
    assert!(info["kind"] == "Texte" && info["editable"] == true && info["text"] == "un\ndeux\n", "{info}");
    assert_eq!(ask(R::Hex { at: at("a.ini"), offset: 3 }).unwrap()["bytes"][0], b'd');
    assert_eq!(ask(R::Find { at: at("a.ini"), offset: 0, needle: "64 65".into(), hex: true }).unwrap(), 3);
    let cmp = ask(R::Compare { a: at("a.ini"), b: at("b.ini") }).unwrap();
    assert!(cmp["first"] == 3 && cmp["lines"].as_array().unwrap().len() == 3, "{cmp}");
    assert_eq!(ask(R::Search { at: at(""), query: "TROIS".into(), content: true }).unwrap()[0]["rel"], "b.ini");
    assert!(ask(R::Catalog { at: at("") }).unwrap()["kinds"].as_array().unwrap().iter().any(|k| k["ext"] == "ini" && k["count"] == 2));

    // Occurrence à cheval sur deux blocs de lecture.
    let big = e.root.join("gros.bin");
    let mut bytes = vec![0u8; (1 << 20) - 2];
    bytes.extend_from_slice(b"MARQUE");
    fs::write(&big, bytes).unwrap();
    assert_eq!(find(&big, 0, b"MARQUE").unwrap(), Some((1 << 20) - 2));

    // Référence : ajout, disparition et changement sont signalés.
    assert!(ask(R::Check { at: at("") }).unwrap().is_null());
    let mut files: Vec<Stamp> = serde_json::from_value(ask(R::Walk { at: at("") }).unwrap()).unwrap();
    files.iter_mut().find(|f| f.rel == "a.ini").unwrap().sha = ask(R::Hash { at: at("a.ini") }).unwrap().as_str().map(String::from);
    ask(R::BaselineSave { at: at(""), files }).unwrap();
    put(&rt.join("a.ini"), "changé et plus long\n");
    put(&rt.join("nouveau.txt"), "n");
    fs::remove_file(rt.join("b.ini")).unwrap();
    let c = ask(R::Check { at: at("") }).unwrap();
    assert_eq!((c["changed"][0].as_str(), c["added"][0].as_str(), c["missing"][0].as_str()), (Some("a.ini"), Some("nouveau.txt"), Some("b.ini")));
    assert_eq!(c["hashed"].as_array().unwrap().len(), 1);
}

#[test]
fn requetes_de_l_interface_de_l_explorateur() {
    // Formes exactes envoyées par src/pages/Explorer.tsx.
    let at = r#"{"build_id":1,"root":"runtime","rel":"a"}"#;
    for json in [
        r#"{"action":"roots","build_id":1}"#.to_string(),
        format!(r#"{{"action":"list","at":{at}}}"#),
        format!(r#"{{"action":"info","at":{at}}}"#),
        format!(r#"{{"action":"hex","at":{at},"offset":0}}"#),
        format!(r#"{{"action":"find","at":{at},"offset":0,"needle":"a","hex":false}}"#),
        format!(r#"{{"action":"hash","at":{at}}}"#),
        format!(r#"{{"action":"compare","a":{at},"b":{at}}}"#),
        format!(r#"{{"action":"catalog","at":{at}}}"#),
        format!(r#"{{"action":"files","at":{at},"ext":"rpf"}}"#),
        format!(r#"{{"action":"search","at":{at},"query":"ab","content":true}}"#),
        format!(r#"{{"action":"walk","at":{at}}}"#),
        format!(r#"{{"action":"baseline_save","at":{at},"files":[{{"rel":"a","size":1,"mtime":2,"sha":"x"}}]}}"#),
        format!(r#"{{"action":"check","at":{at}}}"#),
    ] {
        serde_json::from_str::<mandy_core::modules::explorer::Request>(&json).unwrap_or_else(|e| panic!("{json} : {e}"));
    }
}
