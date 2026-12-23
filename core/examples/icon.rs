//! Essai en lecture seule : affiche la taille de l'icône de chaque exécutable donné.
fn main() {
    for p in std::env::args().skip(1) {
        match mandy_core::modules::icon::exe_icon(p.as_ref()) {
            Ok(i) => println!("{p} : {} octets, {} tailles", i.len(), u16::from_le_bytes([i[4], i[5]])),
            Err(e) => println!("{p} : {e}"),
        }
    }
}
