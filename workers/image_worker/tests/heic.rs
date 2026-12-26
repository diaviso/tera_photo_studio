//! Photos HEIC, par le vrai programme. Les pixels ne se contrôlent que sur un ordinateur qui a
//! les deux extensions de Windows ; sinon, le refus doit dire laquelle manque.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::Worker;
use tp_heif::{Missing, support};
use tp_image_core::raster::Info;
use tp_protocol::common::ErrorCode;

/// Raison attendue sur cet ordinateur, ou rien si Windows sait lire ces photos.
fn absent() -> Option<&'static str> {
    support().err().map(|missing| match missing {
        Missing::Media => "import.heic_media",
        Missing::Image => "import.heic_image",
        Missing::Video => "import.heic_video",
        Missing::Both => "import.heic_both",
    })
}

fn refused(w: &mut Worker, name: &str, code: ErrorCode, reason: Option<&str>) {
    w.put(&format!("heic/{name}.heic"), "in.bin");
    w.reason = None;
    assert_eq!(w.decode("in.bin", "out.tpr", false), Err(code), "{name}");
    assert_eq!(w.reason.as_deref(), reason, "{name}");
}

/// Plus grand écart au cœur des aplats, sur 255 : les bords sont adoucis par la compression.
fn gap(info: &Info, a: &[f32], b: &[f32], cell: (usize, usize)) -> f32 {
    let (width, n) = (info.width as usize, info.channels as usize);
    let heart = |at: usize, cell: usize| (cell / 4..cell - cell / 4).contains(&(at % cell));
    let mut worst = 0.0f32;
    for (i, (a, b)) in a.iter().zip(b).enumerate() {
        let (x, y) = (i / n % width, i / n / width);
        if heart(x, cell.0) && heart(y, cell.1) {
            worst = worst.max((a - b).abs() * 255.0);
        }
    }
    worst
}

#[test]
fn an_unusual_heic_is_refused_with_its_reason() {
    let mut w = Worker::new("heic-refus");
    let unsupported = ErrorCode::FormatUnsupported;
    for name in ["hdr", "cropped"] {
        refused(&mut w, name, unsupported, Some("import.heic_unusual"));
    }
    refused(&mut w, "avif", unsupported, None);
}

#[test]
fn a_heic_opens_upright_or_says_what_windows_lacks() {
    let mut w = Worker::new("heic");
    if let Some(reason) = absent() {
        println!("NON CONTRÔLÉ : les pixels des HEIC ({reason})");
        for name in ["turn-6", "single", "p3-10bit"] {
            refused(&mut w, name, ErrorCode::FormatUnsupported, Some(reason));
        }
        return;
    }
    let (plain, upright) = w.open("orientation/upright.png");
    let names = (1..=8).map(|n| format!("turn-{n}"));
    for name in names.chain(["single".into()]) {
        let (info, seen) = w.open(&format!("heic/{name}.heic"));
        assert_eq!((info.width, info.height), (plain.width, plain.height));
        assert!(gap(&info, &seen, &upright, (80, 48)) < 8.0, "{name}");
    }
    // Les mêmes couleurs, venues d'un TIFF sans perte.
    let (_, chart) = w.open("colour/chart-display-p3.tif");
    for name in ["p3", "p3-coded", "p3-10bit"] {
        let (info, seen) = w.open(&format!("heic/{name}.heic"));
        let gap = gap(&info, &seen, &chart, (32, 32));
        assert!(gap < 5.0, "{name} : {gap}");
    }
    for name in ["truncated", "bomb"] {
        w.put(&format!("heic/{name}.heic"), "in.bin");
        assert!(w.decode("in.bin", "out.tpr", false).is_err(), "{name}");
    }
}
