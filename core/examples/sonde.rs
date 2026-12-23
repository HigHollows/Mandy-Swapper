//! Lecture réelle des capteurs de ce PC (lecture seule) : `cargo run -p mandy-core --example sonde`.
use mandy_core::modules::telemetry::Collector;
fn main() {
    let mut c = Collector::new();
    let pid = std::process::id();
    c.sample(Some(pid));
    std::thread::sleep(std::time::Duration::from_secs(1));
    println!("{}", c.cpu_name());
    println!("{}", serde_json::to_string_pretty(&c.sample(Some(pid))).unwrap());
    let start = std::time::Instant::now();
    for _ in 0..20 {
        c.sample(Some(pid));
    }
    println!("coût moyen d'une mesure : {:.2} ms", start.elapsed().as_secs_f64() * 50.0);
}
