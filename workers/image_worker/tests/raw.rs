//! Vrais fichiers RAW, du domaine public (`tools/libraw/fichiers.py`). Hors de Git : sans
//! eux, ou sans LibRaw, rien n'est contrôlé et l'essai le dit.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::time::Instant;

use common::{Worker, local};
use tp_protocol::common::*;
use tp_protocol::worker::*;

/// Appareils absents de la liste de LibRaw 0.22.2 : refusés, même si le fichier s'ouvre.
const UNKNOWN: [&str; 3] = [
    "Canon_EOS_R6_Mark_III.cr3",
    "Fujifilm_X_T30_III.raf",
    "Sony_ILCE_7M5.arw",
];

fn check(part: usize) {
    let folder = local("raw");
    let ready = local("libraw/tp-raw.dll").exists() && folder.exists();
    if !ready {
        println!("NON CONTRÔLÉ : LibRaw ou les fichiers RAW manquent");
        return;
    }
    let mut names: Vec<String> = fs::read_dir(&folder)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok())
        .filter(|n| folder.join(n).is_file() && !n.ends_with(".jpg"))
        .collect();
    names.sort();
    let views = folder.join("vues");
    fs::create_dir_all(&views).unwrap();
    let mut w = Worker::new(&format!("raw-{part}"));
    for name in names.iter().skip(part).step_by(4) {
        fs::copy(folder.join(name), w.dir.join("in.bin")).unwrap();
        let probe = w.run(Operation::ImageProbe(Empty {}), &["in.bin"], None);
        if UNKNOWN.contains(&name.as_str()) {
            assert_eq!(probe, Err(ErrorCode::FormatUnsupported), "{name}");
            println!("{name} : refusé");
            continue;
        }
        let Ok(WorkerResult::Probe { info, .. }) = probe else {
            panic!("{name} : {probe:?}")
        };
        assert_eq!(info.media_type.0, "image/x-raw");
        let started = Instant::now();
        let step = Operation::ImageThumbnail(ThumbnailParams {
            max_pixels: 250_000_000,
            long_edge: 640,
        });
        w.run(step, &["in.bin"], Some("t.jpg")).unwrap();
        let small = started.elapsed();
        fs::rename(w.dir.join("t.jpg"), views.join(format!("{name}.jpg"))).unwrap();
        let started = Instant::now();
        w.decode("in.bin", "out.tpr", false).unwrap();
        let whole = started.elapsed();
        let (found, pixels) = w.pixels("out.tpr");
        fs::remove_file(w.dir.join("out.tpr")).unwrap();
        // Relu comme un export, il est refusé sans être ouvert.
        let again = w.decode("in.bin", "out.tpr", true);
        assert_eq!(again, Err(ErrorCode::InvalidInput), "{name}");
        assert_eq!(
            (found.width, found.height),
            (info.size.width, info.size.height)
        );
        let mean = pixels.iter().sum::<f32>() / pixels.len() as f32;
        let top = pixels.iter().copied().fold(0.0, f32::max);
        println!(
            "{name} : {}, {} × {}, {} K, {}, moyenne {mean:.2}, plus clair {top:.2}, vignette {small:.1?}, développement {whole:.1?}",
            info.camera.unwrap().0,
            found.width,
            found.height,
            info.shot_kelvin.unwrap_or(0.0),
            info.taken_at.map_or("sans date".into(), |t| t.0),
        );
        assert!((0.05..0.9).contains(&mean), "{name} : moyenne {mean}");
    }
}

#[test]
fn real_raw_files_1() {
    check(0);
}

#[test]
fn real_raw_files_2() {
    check(1);
}

#[test]
fn real_raw_files_3() {
    check(2);
}

#[test]
fn real_raw_files_4() {
    check(3);
}
