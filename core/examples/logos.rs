//! Essai en lecture seule : pour chaque fichier donné (racine puis chemins relatifs), dit quel logo est trouvé.
use mandy_core::modules::{modlogo, mods::{Mod, ModFile}};
fn main() {
    let mut args = std::env::args().skip(1);
    let Some(root) = args.next() else { return };
    for rel in args {
        let m = Mod { files: vec![ModFile { root: root.clone(), rel: rel.clone(), ..Default::default() }], ..Default::default() };
        println!("{rel} : {}", modlogo::find(&m).map_or("aucun".into(), |l| l.from));
    }
}
