//! TIFF, WebP et espaces couleur d'export.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;

use common::{Worker, rendition, worst};
use tp_image_core::color::{Gamut, Output};
use tp_image_core::raster::{Info, Space, Writer};
use tp_protocol::common::*;
use tp_protocol::worker::*;

#[test]
fn every_tiff_variant_gives_the_same_pixels() {
    let mut w = Worker::new("tiff");
    let (info, plain) = w.open("tiff/plain.tif");
    assert_eq!((info.width, info.height, info.channels), (240, 160, 3));
    for name in ["lzw-predictor", "tiled", "bigtiff", "bigendian", "libtiff"] {
        let (_, other) = w.open(&format!("tiff/{name}.tif"));
        assert_eq!(worst(&other, &plain), 0.0, "{name}");
    }
    for (refused, reason) in [
        ("planar", "import.separate_planes"),
        ("cmyk", "import.print_colours"),
        ("palette", "import.unusual_colours"),
        ("float", "import.unusual_depth"),
    ] {
        w.put(&format!("tiff/{refused}.tif"), "in.bin");
        let refusal = w.decode("in.bin", "out.tpr", false);
        assert_eq!(refusal, Err(ErrorCode::FormatUnsupported), "{refused}");
        assert_eq!(w.reason.as_deref(), Some(reason), "{refused}");
    }
    // Une autre page est signalée ; une copie réduite de la première, non.
    w.put("tiff/two-pages.tif", "two.bin");
    let told = w.decode("two.bin", "two.tpr", false).unwrap();
    assert_eq!(told, ["image.first_page_only"]);
    w.put("tiff/with-preview.tif", "one.bin");
    assert!(w.decode("one.bin", "one.tpr", false).unwrap().is_empty());
    assert_eq!(worst(&w.pixels("two.tpr").1, &w.pixels("one.tpr").1), 0.0);
    // Le même dégradé en PNG et en TIFF, avec son profil.
    assert_eq!(
        worst(&w.open("tonal/ramp16.tif").1, &w.open("tonal/ramp16.png").1),
        0.0
    );
    assert_eq!(w.open("tonal/gray16.tif").0.channels, 3);
}

#[test]
fn webp_opens_upright_and_an_animation_is_refused() {
    let mut w = Worker::new("webp");
    let (info, plain) = w.open("webp/plain.png");
    let (turned, lossless) = w.open("webp/lossless.webp");
    assert_eq!((turned.width, turned.height), (info.width, info.height));
    assert_eq!(worst(&lossless, &plain), 0.0);
    assert!(worst(&w.open("webp/lossy.webp").1, &plain) < 120.0);
    let (info, clear) = w.open("webp/alpha.webp");
    assert_eq!(info.channels, 4);
    assert!(clear.chunks(4).any(|p| p[3] == 0.0) && clear.chunks(4).any(|p| p[3] > 0.999));
    w.put("webp/animated.webp", "in.bin");
    assert_eq!(
        w.decode("in.bin", "out.tpr", false),
        Err(ErrorCode::FormatUnsupported)
    );
    assert_eq!(w.reason.as_deref(), Some("import.animated"));
}

/// Dégradé de couleurs vives, transparent d'un côté.
fn colours(w: &Worker, channels: u32) -> Vec<f32> {
    let info = Info::new(97, 61, channels, Space::LinearSrgb).unwrap();
    let mut samples = Vec::new();
    for y in 0..61u32 {
        for x in 0..97u32 {
            let (u, v) = (x as f32 / 96.0, y as f32 / 60.0);
            let pixel = [u * 1.05 - 0.02, v, (1.0 - u) * v, u];
            samples.extend(&pixel[..channels as usize]);
        }
    }
    let mut out = Writer::create(&w.dir.join("master.tpr"), info).unwrap();
    out.write(&samples).unwrap();
    out.finish().unwrap();
    samples
}

#[test]
fn every_lossless_export_comes_back_identical() {
    let mut w = Worker::new("lossless");
    let gamuts = [
        (OutputColor::Srgb, Gamut::Srgb),
        (OutputColor::DisplayP3, Gamut::DisplayP3),
        (OutputColor::AdobeRgb, Gamut::AdobeRgb),
        (OutputColor::Prophoto, Gamut::Prophoto),
    ];
    for channels in [3u32, 4] {
        let master = colours(&w, channels);
        for (color, gamut) in gamuts {
            for (format, bit_depth) in [
                (OutputFormat::Tiff, BitDepth::Sixteen),
                (OutputFormat::Tiff, BitDepth::Eight),
                (OutputFormat::Png, BitDepth::Sixteen),
                (OutputFormat::Webp, BitDepth::Eight),
            ] {
                if gamut == Gamut::Prophoto && bit_depth == BitDepth::Eight {
                    // Refusé par le contrat : les paliers se verraient.
                    continue;
                }
                let mut r = rendition(format, None);
                (r.color, r.bit_depth) = (color, bit_depth);
                let what = format!("{format:?} {bit_depth:?} {color:?} {channels}");
                w.run(
                    Operation::ImageEncode(EncodeParams {
                        rendition: r,
                        stars: 0,
                    }),
                    &["master.tpr"],
                    Some("o.bin"),
                )
                .unwrap();
                w.decode("o.bin", "o.tpr", true).unwrap();
                let (info, back) = w.pixels("o.tpr");
                let out = Output {
                    gamut,
                    sixteen_bits: bit_depth == BitDepth::Sixteen,
                    alpha: channels == 4,
                };
                assert_eq!(info.channels, channels, "{what}");
                let n = channels as usize;
                let pairs = master.chunks(n).zip(back.chunks(n));
                for (p, b) in pairs {
                    let want = out.quantize(p);
                    for c in 0..n {
                        assert_eq!((b[c] * out.max()).round() as u16, want[c], "{what}");
                    }
                }
                // Relu avec son profil, il redonne la couleur de départ.
                w.decode("o.bin", "wide.tpr", false).unwrap();
                let (_, seen) = w.pixels("wide.tpr");
                let limit = if bit_depth == BitDepth::Sixteen {
                    0.6
                } else {
                    4.0
                };
                if gamut != Gamut::Srgb && channels == 3 {
                    let gap = master
                        .chunks(3)
                        .zip(seen.chunks(3))
                        .filter(|(p, _)| p.iter().all(|v| (0.02..=1.0).contains(v)));
                    let gap = gap.flat_map(|(p, s)| {
                        (0..3).map(|c| (tp_image_core::color::encode(p[c]) - s[c]).abs() * 255.0)
                    });
                    let gap = gap.fold(0.0, f32::max);
                    assert!(gap < limit, "{what} : écart {gap}");
                }
                for f in ["o.bin", "o.tpr", "wide.tpr"] {
                    fs::remove_file(w.dir.join(f)).unwrap();
                }
            }
        }
        fs::remove_file(w.dir.join("master.tpr")).unwrap();
    }
}

#[test]
fn a_tiff_or_webp_export_keeps_the_shot_but_not_the_place() {
    let mut w = Worker::new("shot");
    w.put("orientation/gps.jpg", "original.jpg");
    w.decode("original.jpg", "a.tpr", false).unwrap();
    for format in [OutputFormat::Tiff, OutputFormat::Webp] {
        for (metadata, place) in [
            (MetadataPolicy::WithoutGps, false),
            (MetadataPolicy::All, true),
        ] {
            let mut r = rendition(format, None);
            r.metadata = metadata;
            let step = Operation::ImageEncode(EncodeParams {
                rendition: r,
                stars: 0,
            });
            w.run(step, &["a.tpr", "original.jpg"], Some("o.bin"))
                .unwrap();
            let Ok(WorkerResult::Probe { info, .. }) =
                w.run(Operation::ImageProbe(Empty {}), &["o.bin"], None)
            else {
                panic!()
            };
            assert_eq!(info.has_gps, place, "{format:?}");
            assert_eq!(info.exif_orientation, 1);
            assert!(info.camera.unwrap().0.contains("TeraPhoto"));
            fs::remove_file(w.dir.join("o.bin")).unwrap();
        }
    }
}

#[test]
fn a_print_shop_reads_300_dots_per_inch() {
    let mut w = Worker::new("dpi");
    colours(&w, 3);
    let per_meter = 11_811u32.to_be_bytes();
    let png = [&b"pHYs"[..], &per_meter, &per_meter, &[1]].concat();
    let marks: [(OutputFormat, Vec<u8>); 3] = [
        // JFIF 1.02, unité « pouce », 300 dans chaque sens.
        (OutputFormat::Jpeg, vec![1, 1, 0x2c, 1, 0x2c]),
        (OutputFormat::Png, png),
        // Champ 0x0128 : pouce.
        (OutputFormat::Tiff, vec![0x28, 1, 3, 0, 1, 0, 0, 0, 2, 0]),
    ];
    for (format, mark) in marks {
        let quality = (format == OutputFormat::Jpeg).then_some(90);
        let mut r = rendition(format, quality);
        r.bit_depth = BitDepth::Eight;
        let step = Operation::ImageEncode(EncodeParams {
            rendition: r,
            stars: 0,
        });
        w.run(step, &["master.tpr"], Some("o.bin")).unwrap();
        let file = fs::read(w.dir.join("o.bin")).unwrap();
        let there = file.windows(mark.len()).any(|b| b == mark);
        assert!(there, "{format:?}");
        fs::remove_file(w.dir.join("o.bin")).unwrap();
    }
}
