//! Images à quatre encres, profils d'appareil et épreuve à l'écran.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::io::Read;

use common::press::{icc, jpeg, paper, press, tiff};
use common::{Worker, worst};
use tp_image_core::color::{Gamut, Output, encode};
use tp_image_core::raster::{Info, Space, Writer};
use tp_protocol::commands::Viewport;
use tp_protocol::common::*;
use tp_protocol::proof::{Proof, ProofIntent};
use tp_protocol::worker::*;

/// Encres des quatre carrés, de 0 à 1 : rien, tout le cyan, tout le noir, un mélange.
const INKS: [[f64; 4]; 4] = [
    [0.0, 0.0, 0.0, 0.0],
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
    [0.25, 0.5, 0.75, 0.0],
];

fn stored(inverted: bool) -> [[u8; 4]; 4] {
    let v = |v: f64| ((if inverted { 1.0 - v } else { v }) * 255.0).round() as u8;
    INKS.map(|ink| ink.map(v))
}

/// Couleur attendue au milieu de chaque carré de l'image de 16 sur 16.
fn seen(pixels: &[f32], inks: [[f64; 4]; 4], limit: f32) {
    for (i, ink) in inks.iter().enumerate() {
        let at = ((i / 2 * 8 + 4) * 16 + i % 2 * 8 + 4) * 3;
        let want = paper(*ink).map(|v| encode(v as f32));
        let far = worst(&pixels[at..at + 3], &want);
        assert!(far <= limit, "carré {i} : {far}, {:?}", &pixels[at..at + 3]);
    }
}

fn refusal(w: &mut Worker, bytes: &[u8]) -> (ErrorCode, Option<String>) {
    fs::write(w.dir.join("in.bin"), bytes).unwrap();
    let refused = w.decode("in.bin", "out.tpr", false).unwrap_err();
    // La même raison dès l'import, avant toute lecture des pixels.
    let probe = w.run(Operation::ImageProbe(Empty {}), &["in.bin"], None);
    assert_eq!(probe.unwrap_err(), refused);
    (refused, w.reason.clone())
}

#[test]
fn printing_colours_open_with_their_profile() {
    let mut w = Worker::new("cmyk");
    let press = press();
    let mut open = |bytes: &[u8]| {
        fs::write(w.dir.join("in.bin"), bytes).unwrap();
        w.decode("in.bin", "out.tpr", false).unwrap();
        let (info, pixels) = w.pixels("out.tpr");
        assert_eq!((info.width, info.height, info.channels), (16, 16, 3));
        fs::remove_file(w.dir.join("out.tpr")).unwrap();
        let probe = w.run(Operation::ImageProbe(Empty {}), &["in.bin"], None);
        let Ok(WorkerResult::Probe { info, .. }) = probe else {
            panic!()
        };
        assert!(!info.has_alpha);
        assert_eq!(info.icc_name.unwrap().0, "Papier d'essai");
        pixels
    };
    // Un JPEG d'imprimerie est enregistré à l'envers : 255 veut dire « pas d'encre ».
    let plain = open(&jpeg(stored(true), Some(&press), Some(0)));
    seen(&plain, INKS, 3.0);
    // Le même, dont les couleurs sont passées en luminance et chrominance. Cet arrondi déplace
    // une encre pure d'un cran sur 255, très visible dans le noir : on attend l'encre ainsi
    // enregistrée, pas l'encre idéale.
    let mut inks = INKS;
    let turned = stored(true).map(|[c, m, y, k]| {
        let [r, g, b] = [c, m, y].map(|v| 255.0 - f64::from(v));
        let light = 0.299 * r + 0.587 * g + 0.114 * b;
        let blue = (b - light) / 1.772 + 128.0;
        let red = (r - light) / 1.402 + 128.0;
        let [light, blue, red] = [light, blue, red].map(|v| v.round().clamp(0.0, 255.0) as u8);
        [light, blue, red, k]
    });
    for (ink, [light, blue, red, _]) in inks.iter_mut().zip(turned.map(|v| v.map(f64::from))) {
        let (blue, red) = (blue - 128.0, red - 128.0);
        let green = light - 0.344_136 * blue - 0.714_136 * red;
        let back = [light + 1.402 * red, green, light + 1.772 * blue];
        for (ink, v) in ink.iter_mut().zip(back) {
            // Ces trois couleurs sont l'envers des valeurs enregistrées : donc l'encre.
            *ink = v.round().clamp(0.0, 255.0) / 255.0;
        }
    }
    seen(&open(&jpeg(turned, Some(&press), Some(2))), inks, 3.0);
    // Un TIFF, lui, compte l'encre à l'endroit.
    let inks = stored(false);
    let pixel = |i: usize| inks[i / 16 / 8 * 2 + i % 16 / 8];
    let pixels: Vec<[u8; 4]> = (0..256).map(pixel).collect();
    let same = open(&tiff(&pixels, 16, 1, &[(34675, &press)]));
    assert!(worst(&same, &plain) < 2.5);
}

#[test]
fn printing_colours_without_a_sure_meaning_are_refused() {
    let mut w = Worker::new("cmyk-refused");
    let press = press();
    let printed = (
        ErrorCode::FormatUnsupported,
        Some("import.print_colours".to_owned()),
    );
    let (up, down) = (stored(true), stored(false));
    let flat = [down[3]; 256];
    let screen = icc(b"mntr", b"RGB ", Vec::new());
    for bytes in [
        // Ni profil, ni marqueur ; un profil d'écran ; un profil abîmé.
        jpeg(up, None, Some(0)),
        jpeg(up, Some(&press), None),
        jpeg(up, Some(&screen), Some(0)),
        jpeg(up, Some(&press[..200]), Some(0)),
        tiff(&flat, 16, 1, &[]),
        tiff(&flat, 16, 2, &[(34675, &press)]),
        tiff(&flat, 16, 1, &[(34675, &screen)]),
    ] {
        assert_eq!(refusal(&mut w, &bytes), printed);
    }
    // Relu comme l'un de nos exports, il n'a rien à faire là.
    fs::write(w.dir.join("in.bin"), jpeg(up, Some(&press), Some(0))).unwrap();
    assert!(w.decode("in.bin", "out.tpr", true).is_err());
    // Profil modifié octet par octet : le moteur répond toujours, sans tomber.
    let good = jpeg(up, Some(&press), Some(0));
    for at in (34..700).step_by(7) {
        let mut bad = good.clone();
        bad[at] ^= 0xff;
        fs::write(w.dir.join("in.bin"), &bad).unwrap();
        let _ = w.run(Operation::ImageProbe(Empty {}), &["in.bin"], None);
    }
    fs::write(w.dir.join("in.bin"), &good).unwrap();
    w.decode("in.bin", "out.tpr", false).unwrap();
}

#[test]
fn a_device_profile_is_opened_in_both_directions() {
    let mut w = Worker::new("profile");
    let mut check = |bytes: &[u8]| {
        fs::write(w.dir.join("p.icc"), bytes).unwrap();
        let step = Operation::ImageProfile(Empty {});
        (w.run(step, &["p.icc"], None), w.reason.take())
    };
    let good = press();
    let name = match check(&good).0 {
        Ok(WorkerResult::Profile { name, .. }) => name,
        other => panic!("{other:?}"),
    };
    assert_eq!(name.unwrap().0, "Papier d'essai");
    // Un profil sans table, une photo, un fichier coupé.
    let empty = icc(b"prtr", b"CMYK", Vec::new());
    for bad in [&empty[..], b"\xff\xd8\xff\xe0", &good[..good.len() / 2]] {
        let (refused, reason) = check(bad);
        assert_eq!(refused, Err(ErrorCode::FormatUnsupported));
        assert_eq!(reason.as_deref(), Some("import.not_a_profile"));
    }
    for at in (0..500).step_by(3) {
        let mut bad = good.clone();
        bad[at] ^= 0xff;
        // Accepté ou refusé, mais toujours une réponse.
        let _ = check(&bad);
    }
}

fn shown(w: &mut Worker, proof: Option<Proof>, inputs: &[&str], width: u32) -> Vec<[u8; 4]> {
    let size = PixelSize { width, height: 1 };
    let viewport = Viewport {
        x: 0,
        y: 0,
        size,
        output: size,
    };
    let step = Operation::PreviewRender(Box::new(PreviewParams {
        development: Development::default(),
        uncropped: false,
        viewport,
        generation: 1,
        proof,
    }));
    let mut pixels = match w.run(step, inputs, None) {
        Ok(WorkerResult::PreviewFrame { payload_bytes, .. }) => vec![0u8; payload_bytes as usize],
        other => panic!("{other:?}"),
    };
    w.receive.read_exact(&mut pixels).unwrap();
    pixels.as_chunks::<4>().0.to_vec()
}

#[test]
fn a_proof_shows_what_the_output_will_keep() {
    let mut w = Worker::new("proof");
    // Blanc, gris, peau claire, vert hors de sRGB, rouge hors de sRGB, bleu plein.
    let colours: [[f32; 3]; 6] = [
        [1.0; 3],
        [0.2159; 3],
        [0.79, 0.46, 0.30],
        [-0.2249, 1.042, -0.0786],
        [1.2249, -0.042, -0.0196],
        [0.0, 0.0, 1.0],
    ];
    let info = Info::new(6, 1, 3, Space::LinearSrgb).unwrap();
    let mut file = Writer::create(&w.dir.join("a.tpr"), info).unwrap();
    file.write(colours.as_flattened()).unwrap();
    file.finish().unwrap();
    fs::write(w.dir.join("p.icc"), press()).unwrap();
    const MAGENTA: [u8; 4] = [255, 0, 255, 255];
    let proof = |color, alert| Proof {
        color,
        intent: ProofIntent::Relative,
        alert,
    };
    let screen = |c: [f32; 3]| {
        let out = Output {
            gamut: Gamut::Srgb,
            sixteen_bits: false,
            alpha: true,
        };
        out.quantize(&c).map(|v| v as u8)
    };
    let plain = shown(&mut w, None, &["a.tpr"], 6);
    for (color, gamut, lost) in [
        (
            OutputColor::Srgb,
            Gamut::Srgb,
            [false, false, false, true, true, false],
        ),
        (OutputColor::DisplayP3, Gamut::DisplayP3, [false; 6]),
        (
            OutputColor::AdobeRgb,
            Gamut::AdobeRgb,
            [false, false, false, true, true, false],
        ),
        (OutputColor::Prophoto, Gamut::Prophoto, [false; 6]),
    ] {
        // Même calcul que le fichier exporté.
        let quiet = shown(&mut w, Some(proof(color, false)), &["a.tpr"], 6);
        let want: Vec<[u8; 4]> = colours.iter().map(|c| screen(gamut.proof(*c).0)).collect();
        assert_eq!(quiet, want, "{gamut:?}");
        assert_eq!(quiet[..3], plain[..3]);
        let loud = shown(&mut w, Some(proof(color, true)), &["a.tpr"], 6);
        assert_eq!(
            loud.iter().map(|p| *p == MAGENTA).collect::<Vec<_>>(),
            lost,
            "{gamut:?}"
        );
    }

    let profile_id = ColorProfileId::random();
    let custom = OutputColor::Custom { profile_id };
    let both = ["a.tpr", "p.icc"];
    let quiet = shown(&mut w, Some(proof(custom, false)), &both, 6);
    let near = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 16);
    assert!((0..3).all(|i| near(quiet[i], plain[i])), "{quiet:?}");
    // Le vert le plus vif que cette presse sait faire.
    assert!(near(quiet[3], [8, 231, 4, 255]), "{quiet:?}");
    let loud = shown(&mut w, Some(proof(custom, true)), &both, 6);
    let lost: Vec<bool> = loud.iter().map(|p| *p == MAGENTA).collect();
    assert_eq!(lost[..5], [false, false, false, true, true]);
    // Sans autre table, l'intention perceptive de ce profil donne la même chose.
    let soft = Proof {
        intent: ProofIntent::Perceptual,
        ..proof(custom, false)
    };
    let soft = shown(&mut w, Some(soft), &both, 6);
    assert!((0..6).all(|i| near(soft[i], quiet[i])));

    // Le profil ne manque pas, et n'est jamais en trop.
    let size = PixelSize {
        width: 6,
        height: 1,
    };
    for (proof, inputs) in [
        (Some(proof(custom, true)), &both[..1]),
        (Some(proof(OutputColor::Srgb, true)), &both[..]),
        (None, &both[..]),
    ] {
        let step = Operation::PreviewRender(Box::new(PreviewParams {
            development: Development::default(),
            uncropped: false,
            viewport: Viewport {
                x: 0,
                y: 0,
                size,
                output: size,
            },
            generation: 1,
            proof,
        }));
        assert!(w.run(step, inputs, None).is_err());
    }
}
