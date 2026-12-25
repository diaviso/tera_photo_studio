//! Mesure des photos, pour régler les seuils : `cargo run --example mesure -- <fichiers>`.
fn main() {
    for path in std::env::args().skip(1) {
        let name = path.rsplit(['/', '\\']).next().unwrap_or(&path);
        match tp_image_worker::measure_file(std::path::Path::new(&path)) {
            Ok(m) => println!(
                "{name}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{}\t{}",
                m.sharpness.map_or(-1.0, |s| s.0),
                m.brightness.0,
                m.black.0,
                m.white.0,
                m.fingerprint,
                m.colours
            ),
            Err(e) => println!("{name}\t{e}"),
        }
    }
}
