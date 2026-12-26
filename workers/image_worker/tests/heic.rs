//! Photos HEIC, par le vrai programme. Les pixels ne se contrôlent que si le lecteur a été
//! construit (`scripts/heic.ps1`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Worker, local};
use tp_image_core::raster::Info;
use tp_protocol::common::ErrorCode;

fn reader() -> bool {
    let built = local("libde265/tp-heic.dll").is_file();
    if !built {
        println!("NON CONTRÔLÉ : les HEIC, lancer scripts/heic.ps1");
    }
    built
}

fn refused(w: &mut Worker, name: &str, code: ErrorCode, reason: Option<&str>) {
    w.put(&format!("heic/{name}.heic"), "in.bin");
    w.reason = None;
    assert_eq!(w.decode("in.bin", "out.tpr", false), Err(code), "{name}");
    assert_eq!(w.reason.as_deref(), reason, "{name}");
}

/// Plus grand écart sur 255, là où l'original est uni : enregistrées une fois sur deux, les
/// couleurs sont adoucies au passage d'un aplat à l'autre.
fn gap(info: &Info, seen: &[f32], wanted: &[f32]) -> f32 {
    let (width, n) = (info.width as usize, info.channels as usize);
    let height = info.height as usize;
    let (mut worst, mut count) = (0.0f32, 0);
    for y in 2..height - 2 {
        for x in 2..width - 2 {
            let at = |x: usize, y: usize| &wanted[(y * width + x) * n..][..3];
            let here = at(x, y);
            let around = |y| [x - 2, x, x + 2].iter().any(|x| at(*x, y) != here);
            if [y - 2, y, y + 2].into_iter().any(around) {
                continue;
            }
            count += 1;
            for (a, b) in seen[(y * width + x) * n..].iter().zip(here) {
                worst = worst.max((a - b).abs() * 255.0);
            }
        }
    }
    assert!(count > width * height / 2, "trop peu de points comparés");
    worst
}

#[test]
fn an_unusual_heic_is_refused_with_its_reason() {
    if !reader() {
        return;
    }
    let mut w = Worker::new("heic-refus");
    let unsupported = ErrorCode::FormatUnsupported;
    refused(&mut w, "hdr", unsupported, Some("import.heic_unusual"));
    refused(&mut w, "avif", unsupported, None);
}

#[test]
fn a_heic_opens_upright_in_its_colours() {
    if !reader() {
        return;
    }
    let mut w = Worker::new("heic");
    let (plain, upright) = w.open("orientation/upright.png");
    let names = (1..=8).map(|n| format!("turn-{n}"));
    for name in names.chain(["single".into()]) {
        let (info, seen) = w.open(&format!("heic/{name}.heic"));
        assert_eq!((info.width, info.height), (plain.width, plain.height));
        let gap = gap(&info, &seen, &upright);
        println!("{name} : écart {gap}");
        assert!(gap < 4.0, "{name} : {gap}");
    }
    // Les mêmes couleurs, venues d'un TIFF sans perte.
    let (_, chart) = w.open("colour/chart-display-p3.tif");
    for name in ["p3", "p3-coded", "p3-10bit"] {
        let (info, seen) = w.open(&format!("heic/{name}.heic"));
        let gap = gap(&info, &seen, &chart);
        println!("{name} : écart {gap}");
        assert!(gap < 5.0, "{name} : {gap}");
    }
    for name in ["truncated", "bomb"] {
        w.put(&format!("heic/{name}.heic"), "in.bin");
        assert!(w.decode("in.bin", "out.tpr", false).is_err(), "{name}");
    }
}
