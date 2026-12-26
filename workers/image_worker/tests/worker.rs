//! Le vrai programme, lancé dans un dossier vide, sur les images de test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::io::Read;
use std::path::PathBuf;

use common::{Worker, fixture, rendition, worst};
use tp_image_core::color::{Gamut, Output, decode as linear};
use tp_image_core::raster::{Info, Reader, Rows, Space, Writer};
use tp_image_core::shield::Shield;
use tp_protocol::adjustments::Adjustments;
use tp_protocol::commands::Viewport;
use tp_protocol::common::*;
use tp_protocol::worker::*;

#[test]
fn says_hello_and_checks_itself() {
    let mut w = Worker::new("hello");
    let (jsonrpc, id) = (JsonRpc2, RequestId::random());
    w.write(&WorkerCommand::Hello {
        jsonrpc,
        id,
        params: HelloParams {
            protocol_version: ProtocolV1,
            build_hash: Sha256Hex("0".repeat(64)),
        },
    });
    assert!(
        matches!(w.answer(), Ok(WorkerResult::Hello { operations, .. }) if operations.len() == 12)
    );
    w.write(&WorkerCommand::SelfTest {
        jsonrpc,
        id,
        params: Empty {},
    });
    assert!(matches!(
        w.answer(),
        Ok(WorkerResult::SelfTest { passed: true, .. })
    ));
    w.write(&WorkerCommand::Shutdown {
        jsonrpc,
        params: Empty {},
    });
    assert!(w.child.wait().unwrap().success());
}

#[test]
fn all_eight_orientations_are_straightened() {
    let mut w = Worker::new("orientation");
    let (info, upright) = w.open("orientation/upright.png");
    assert_eq!((info.width, info.height), (160, 96));
    for i in 1..=8 {
        let (turned, pixels) = w.open(&format!("orientation/exif-{i}.jpg"));
        assert_eq!((turned.width, turned.height), (160, 96), "exif-{i}");
        assert!(
            worst(&pixels, &upright) <= 8.0,
            "exif-{i} : {}",
            worst(&pixels, &upright)
        );
    }
}

#[test]
fn traps_are_refused_and_harmless_oddities_open() {
    let mut w = Worker::new("hostile");
    for name in [
        "bomb.png",
        "corrupt.png",
        "empty.jpg",
        "text.jpg",
        "truncated.jpg",
        "truncated.png",
        "zero-width.png",
        "bad-offset.tif",
        "loop.tif",
    ] {
        w.put(&format!("hostile/{name}"), "in.bin");
        assert!(
            w.decode("in.bin", "out.tpr", false).is_err(),
            "{name} accepté"
        );
        assert!(!w.dir.join("out.tpr").exists(), "{name} : reste un fichier");
        let step = Operation::ImageThumbnail(ThumbnailParams {
            max_pixels: 250_000_000,
            long_edge: 512,
        });
        assert!(
            w.run(step, &["in.bin"], Some("t.jpg")).is_err(),
            "{name} accepté"
        );
    }
    let (_, upright) = w.open("orientation/upright.png");
    assert_eq!(worst(&w.open("hostile/really-png.jpg").1, &upright), 0.0);
    w.put("hostile/bad-icc.png", "bad.png");
    assert_eq!(
        w.decode("bad.png", "bad.tpr", false).unwrap(),
        ["image.icc_ignored"]
    );
    assert_eq!(worst(&w.pixels("bad.tpr").1, &upright), 0.0);
}

#[test]
fn every_damaged_byte_is_survived() {
    let mut w = Worker::new("fuzz");
    for name in ["orientation/gps.jpg", "orientation/upright.png"] {
        let good = fs::read(fixture(name)).unwrap();
        for at in (0..good.len()).step_by(5) {
            let mut bad = good.clone();
            bad[at] ^= 0xff;
            fs::write(w.dir.join("in.bin"), &bad).unwrap();
            // Peu importe la réponse : il doit y en avoir une, puis une autre.
            let _ = w.decode("in.bin", "out.tpr", false);
            let _ = fs::remove_file(w.dir.join("out.tpr"));
            let _ = w.run(Operation::ImageProbe(Empty {}), &["in.bin"], None);
        }
    }
}

#[test]
fn sixteen_bits_and_a_wide_profile_are_kept() {
    let mut w = Worker::new("tonal");
    w.put("tonal/ramp16.png", "ramp.png");
    w.decode("ramp.png", "raw.tpr", true).unwrap();
    let (info, raw) = w.pixels("raw.tpr");
    let mut seen: Vec<u32> = raw
        .chunks(3)
        .map(|p| (p[0] * 65535.0).round() as u32)
        .collect();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!((info.space, seen.len()), (Space::Encoded, 65536));

    w.decode("ramp.png", "wide.tpr", false).unwrap();
    let mut r = Reader::open(&w.dir.join("wide.tpr")).unwrap();
    let mut v = vec![0.0; 256 * 256 * 3];
    r.read(0, &mut v).unwrap();
    // ProPhoto dépasse sRGB : les valeurs hors de 0–1 doivent survivre.
    assert!(v.iter().any(|x| *x < -0.01) && v.iter().any(|x| *x > 1.01));

    let Ok(WorkerResult::Probe { info, .. }) =
        w.run(Operation::ImageProbe(Empty {}), &["ramp.png"], None)
    else {
        panic!()
    };
    assert_eq!(info.bit_depth, BitDepth::Sixteen);
    assert!(info.icc_name.is_some());
}

#[test]
fn grey_and_transparent_images_open() {
    let mut w = Worker::new("gray");
    let (info, gray) = w.open("tonal/gray8.jpg");
    assert_eq!(info.channels, 3);
    assert!(gray.chunks(3).all(|p| p[0] == p[1] && p[1] == p[2]));
    for name in ["geometry/alpha8.png", "geometry/alpha16.png"] {
        let (info, v) = w.open(name);
        assert_eq!(info.channels, 4, "{name}");
        let alpha = || v.chunks(4).map(|p| p[3]);
        assert!(alpha().any(|a| a < 0.1) && alpha().any(|a| a > 0.9));
    }
    assert_eq!(w.open("geometry/one.png").0.pixels(), 1);
}

fn psnr(a: &[f32], b: &[f32]) -> f64 {
    let e: f64 = a
        .iter()
        .zip(b)
        .map(|(a, b)| f64::from(a.clamp(0.0, 1.0) - b).powi(2))
        .sum();
    -10.0 * (e / a.len() as f64).log10()
}

#[test]
fn enlarging_is_close_to_the_truth_and_exports_come_back_identical() {
    let mut w = Worker::new("quality");
    let (truth_info, truth) = w.open("quality/truth.png");
    // Lanczos de Pillow 12, mesuré sur les mêmes images : 27,72 et 23,80 dB.
    for (name, reference) in [("quality/half-2.png", 27.72), ("quality/half-4.png", 23.80)] {
        w.put(name, "small.png");
        w.decode("small.png", "small.tpr", false).unwrap();
        let target = PixelSize {
            width: truth_info.width,
            height: truth_info.height,
        };
        let step = |kernel| {
            Operation::ClassicResample(Box::new(ResampleParams {
                development: Development::default(),
                target,
                kernel,
            }))
        };
        let wrong = w.run(step(ResampleKernel::Area), &["small.tpr"], Some("big.tpr"));
        assert_eq!(wrong, Err(ErrorCode::InvalidInput));
        w.run(
            step(ResampleKernel::Lanczos3Clamped),
            &["small.tpr"],
            Some("big.tpr"),
        )
        .unwrap();
        let (_, big) = w.pixels("big.tpr");
        let ours = psnr(&big, &truth);
        assert!(ours >= reference, "{name} : {ours:.2} contre {reference}");

        // PNG : ce qui est relu est exactement ce qui devait être écrit.
        for (color, gamut) in [
            (OutputColor::Srgb, Gamut::Srgb),
            (OutputColor::DisplayP3, Gamut::DisplayP3),
        ] {
            for bit_depth in [BitDepth::Eight, BitDepth::Sixteen] {
                let mut r = rendition(OutputFormat::Png, None);
                (r.color, r.bit_depth) = (color, bit_depth);
                w.run(
                    Operation::ImageEncode(EncodeParams {
                        stars: 0,
                        rendition: r,
                    }),
                    &["big.tpr"],
                    Some("o.png"),
                )
                .unwrap();
                w.decode("o.png", "o.tpr", true).unwrap();
                let (_, back) = w.pixels("o.tpr");
                let out = Output {
                    gamut,
                    sixteen_bits: bit_depth == BitDepth::Sixteen,
                    alpha: false,
                };
                let max = out.max();
                let same = big.chunks(3).zip(back.chunks(3)).all(|(p, b)| {
                    let want = out.quantize(&[linear(p[0]), linear(p[1]), linear(p[2])]);
                    // `big` a fait un aller-retour par la courbe : une unité sur 65 535 au plus.
                    let slack = if bit_depth == BitDepth::Sixteen {
                        1.0
                    } else {
                        0.0
                    };
                    (0..3).all(|c| ((b[c] * max).round() - f32::from(want[c])).abs() <= slack)
                });
                assert!(same, "{color:?} {bit_depth:?}");
                for f in ["o.png", "o.tpr"] {
                    fs::remove_file(w.dir.join(f)).unwrap();
                }
            }
        }
        for f in ["small.tpr", "big.tpr"] {
            fs::remove_file(w.dir.join(f)).unwrap();
        }
    }
}

#[test]
fn a_jpeg_export_keeps_the_shot_but_not_the_place() {
    let mut w = Worker::new("jpeg");
    w.put("orientation/gps.jpg", "original.jpg");
    w.decode("original.jpg", "a.tpr", false).unwrap();
    let gps =
        |w: &mut Worker, name: &str| match w.run(Operation::ImageProbe(Empty {}), &[name], None) {
            Ok(WorkerResult::Probe { info, .. }) => (info.has_gps, info.icc_name),
            r => panic!("{r:?}"),
        };
    assert!(gps(&mut w, "original.jpg").0);
    for (metadata, kept) in [
        (MetadataPolicy::WithoutGps, false),
        (MetadataPolicy::All, true),
        (MetadataPolicy::None, false),
    ] {
        let mut r = rendition(OutputFormat::Jpeg, Some(95));
        r.metadata = metadata;
        let step = Operation::ImageEncode(EncodeParams {
            stars: 0,
            rendition: r,
        });
        w.run(step.clone(), &["a.tpr", "original.jpg"], Some("o.jpg"))
            .unwrap();
        let first = fs::read(w.dir.join("o.jpg")).unwrap();
        assert_eq!(gps(&mut w, "o.jpg").0, kept, "{metadata:?}");
        w.decode("o.jpg", "o.tpr", false).unwrap();
        let (_, a) = w.pixels("a.tpr");
        let (_, o) = w.pixels("o.tpr");
        assert!(worst(&a, &o) < 16.0, "{}", worst(&a, &o));
        fs::remove_file(w.dir.join("o.jpg")).unwrap();
        fs::remove_file(w.dir.join("o.tpr")).unwrap();
        w.run(step, &["a.tpr", "original.jpg"], Some("o.jpg"))
            .unwrap();
        assert_eq!(
            fs::read(w.dir.join("o.jpg")).unwrap(),
            first,
            "export non reproductible"
        );
        fs::remove_file(w.dir.join("o.jpg")).unwrap();
    }
}

#[test]
fn a_preview_sends_pixels_and_an_existing_file_is_never_replaced() {
    let mut w = Worker::new("preview");
    let (info, upright) = w.open("orientation/upright.png");
    w.decode("in.bin", "a.tpr", false).unwrap();
    let view = |width, height| {
        let size = PixelSize {
            width: 160,
            height: 96,
        };
        Operation::PreviewRender(Box::new(PreviewParams {
            proof: None,
            development: Development::default(),
            uncropped: false,
            viewport: Viewport {
                x: 0,
                y: 0,
                size,
                output: PixelSize { width, height },
            },
            generation: 7,
        }))
    };
    let Ok(WorkerResult::PreviewFrame {
        payload_bytes,
        generation,
        ..
    }) = w.run(view(160, 96), &["a.tpr"], None)
    else {
        panic!()
    };
    let mut pixels = vec![0u8; payload_bytes as usize];
    w.receive.read_exact(&mut pixels).unwrap();
    assert_eq!((generation, pixels.len() as u64), (7, info.pixels() * 4));
    let shown: Vec<f32> = pixels
        .chunks(4)
        .flat_map(|p| [p[0], p[1], p[2]])
        .map(|v| f32::from(v) / 255.0)
        .collect();
    assert!(worst(&shown, &upright) < 0.001);
    // Le tube reste aligné après les pixels.
    assert_eq!(
        w.run(view(161, 96), &["a.tpr"], None),
        Err(ErrorCode::InvalidInput)
    );

    let step = Operation::ImageDecode(DecodeParams {
        max_pixels: 1_000_000,
        keep_encoded: false,
    });
    let before = fs::read(w.dir.join("a.tpr")).unwrap();
    assert!(w.run(step, &["in.bin"], Some("a.tpr")).is_err());
    assert_eq!(fs::read(w.dir.join("a.tpr")).unwrap(), before);
}

#[test]
fn a_file_read_back_is_one_of_ours() {
    let mut w = Worker::new("relecture");
    // Un export porte toujours l'un de nos profils ; une photo, ce qu'elle veut.
    w.put("protection/scene.png", "in.bin");
    assert_eq!(w.decode("in.bin", "photo.tpr", false), Ok(vec![]));
    let foreign = vec!["image.icc_ignored".to_owned()];
    assert_eq!(w.decode("in.bin", "export.tpr", true), Ok(foreign));
    // Le lecteur RAW n'est même pas appelé.
    let mut raw = b"IIRO".to_vec();
    raw.resize(4096, 0);
    fs::write(w.dir.join("in.bin"), raw).unwrap();
    let raw = w.decode("in.bin", "raw.tpr", false);
    assert_eq!(raw, Err(ErrorCode::FormatUnsupported));
    let raw = w.decode("in.bin", "raw.tpr", true);
    assert_eq!(raw, Err(ErrorCode::InvalidInput));
}

#[test]
fn a_long_job_stops_when_asked() {
    let mut w = Worker::new("cancel");
    let info = Info::new(3000, 2000, 3, Space::LinearSrgb).unwrap();
    let mut f = Writer::create(&w.dir.join("a.tpr"), info).unwrap();
    f.write(&vec![0.5; 3000 * 2000 * 3]).unwrap();
    f.finish().unwrap();
    let step = Operation::ClassicResample(Box::new(ResampleParams {
        development: Development::default(),
        target: PixelSize {
            width: 12000,
            height: 8000,
        },
        kernel: ResampleKernel::Lanczos3Clamped,
    }));
    let (request_id, command) = Worker::command(step, &["a.tpr"], Some("b.tpr"));
    w.write(&command);
    assert!(
        matches!(w.message(), WorkerMessage::Notification(_)),
        "aucune progression"
    );
    w.write(&WorkerCommand::Cancel {
        jsonrpc: JsonRpc2,
        params: CancelParams { request_id },
    });
    assert_eq!(w.answer(), Err(ErrorCode::Cancelled));
    assert!(!w.dir.join("b.tpr").exists());
}

/// Mesure ce que le JPEG perd, pour fixer la tolérance du contrôle d'export.
/// `TP_PHOTOS` ajoute un dossier de vraies photos, jamais enregistrées dans le dépôt.
#[test]
fn jpeg_drift_stays_far_below_the_limit() {
    let mut w = Worker::new("drift");
    let mut files: Vec<PathBuf> = [
        "quality/truth.png",
        "geometry/edge.png",
        "geometry/zoneplate.png",
        "protection/scene.png",
    ]
    .map(fixture)
    .into();
    if let Ok(dir) = std::env::var("TP_PHOTOS") {
        let found = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
        files.extend(found.filter(|p| p.extension().is_some_and(|e| e == "jpg")));
    }
    let out = Output {
        gamut: Gamut::Srgb,
        sixteen_bits: false,
        alpha: false,
    };
    let clean = |w: &Worker, names: &[&str]| {
        for n in names {
            fs::remove_file(w.dir.join(n)).unwrap();
        }
    };
    for q in [60, 80, 95, 100] {
        let (mut block, mut rms) = (0.0f32, 0.0f32);
        for file in &files {
            fs::copy(file, w.dir.join("in.bin")).unwrap();
            w.decode("in.bin", "a.tpr", false).unwrap();
            let step = Operation::ImageEncode(EncodeParams {
                stars: 0,
                rendition: rendition(OutputFormat::Jpeg, Some(q)),
            });
            w.run(step, &["a.tpr"], Some("o.jpg")).unwrap();
            w.decode("o.jpg", "o.tpr", true).unwrap();
            let mut master = Reader::open(&w.dir.join("a.tpr")).unwrap();
            let mut back = Reader::open(&w.dir.join("o.tpr")).unwrap();
            let d = tp_export_guard::measure(&mut master, &mut back, out, &mut |_, _| true)
                .unwrap()
                .unwrap();
            (block, rms) = (block.max(d.block), rms.max(d.rms));
            let check =
                tp_export_guard::check_file(&mut master, &mut back, out, Some(q), &mut |_, _| true);
            assert_eq!(check.unwrap(), None, "{} q{q} : {d:?}", file.display());
            drop((master, back));
            clean(&w, &["a.tpr", "o.jpg", "o.tpr"]);
        }
        println!(
            "qualité {q} : carré {block:.2}, ensemble {rms:.2}, {} images",
            files.len()
        );
    }
}

#[test]
fn a_thumbnail_comes_with_its_measures() {
    let mut w = Worker::new("mesures");
    for name in ["upright.png", "exif-6.jpg"] {
        w.put(&format!("orientation/{name}"), "in.bin");
        let step = Operation::ImageThumbnail(ThumbnailParams {
            max_pixels: 250_000_000,
            long_edge: 80,
        });
        let _ = fs::remove_file(w.dir.join("t.jpg"));
        let done = w.run(step, &["in.bin"], Some("t.jpg")).unwrap();
        let WorkerResult::Thumbnail {
            size,
            measured,
            sha256,
            ..
        } = done
        else {
            panic!("{done:?}");
        };
        assert_eq!((size.width, size.height), (80, 48), "{name}");
        assert_eq!(measured.version, MEASURE_VERSION);
        assert!(measured.brightness.0 > 0.05 && measured.white.0 < 1.0);
        assert_eq!(
            (measured.fingerprint.len(), measured.colours.len()),
            (16, 96)
        );
        let file = fs::read(w.dir.join("t.jpg")).unwrap();
        use sha2::{Digest, Sha256};
        assert_eq!(sha256.0, tp_image_core::raster::hex(&Sha256::digest(file)));
    }
}

#[test]
fn a_photo_is_reduced_for_the_search_of_people() {
    let mut w = Worker::new("reduite");
    w.put("orientation/exif-6.jpg", "in.bin");
    let mut run = |step, name: &str| match w.run(step, &["in.bin"], Some(name)).unwrap() {
        WorkerResult::File { size, sha256, .. } => ((size.width, size.height), sha256.0),
        other => panic!("{other:?}"),
    };
    let (whole, straight) = run(
        Operation::ImageDecode(DecodeParams {
            max_pixels: 250_000_000,
            keep_encoded: false,
        }),
        "entiere.tpr",
    );
    let reduce = |long_edge| {
        Operation::ImageReduce(ReduceParams {
            max_pixels: 250_000_000,
            long_edge,
        })
    };
    // Une petite photo garde sa taille et ses valeurs, une grande est ramenée à la limite.
    assert_eq!(run(reduce(4096), "seen.tpr"), (whole, straight));
    assert_eq!(run(reduce(80), "small.tpr").0, (80, 48));
}

/// Deux recettes et un masque : les personnes reçoivent la leur, au bit près. Rien ne manque
/// ni ne dépasse dans la demande.
#[test]
fn a_mask_keeps_people_out_of_the_local_work() {
    let mut w = Worker::new("people");
    let (info, _) = w.open("quality/truth.png");
    w.decode("in.bin", "a.tpr", false).unwrap();
    let (width, height) = Shield::size_for(info.width, info.height).unwrap();
    let inside = |x: u32, y: u32| {
        (width / 4..width / 2).contains(&x) && (height / 4..height / 2).contains(&y)
    };
    let cells = (0..width * height).map(|i| u8::from(inside(i % width, i / width)) * 255);
    let map = Shield::new(width, height, cells.collect()).unwrap();
    fs::write(w.dir.join("people.mask"), map.clone().completed().encode()).unwrap();
    fs::write(w.dir.join("open.mask"), map.encode()).unwrap();
    let mut damaged = map.completed().encode();
    damaged[40] ^= 1;
    fs::write(w.dir.join("damaged.mask"), damaged).unwrap();
    let narrow = Shield::new(1024, 1, vec![255; 1024]).unwrap().completed();
    fs::write(w.dir.join("other.mask"), narrow.encode()).unwrap();

    let of = |text: &str| serde_json::from_str::<Adjustments>(text).unwrap();
    let strong = of(r#"{"exposure_ev": 0.3, "sharpen_amount": 1, "masks": [{
        "shape": {"kind": "linear", "from": [0, 1.9], "to": [0, 2]}, "invert": false,
        "disabled": false, "adjustments": {"exposure_ev": 0.5}}]}"#);
    let soft = of(r#"{"exposure_ev": 0.3}"#);
    let develop = |a: &Adjustments, people: Option<&Adjustments>| Development {
        adjustments: a.clone(),
        people: people.cloned(),
        shot_kelvin: None,
    };
    let size = PixelSize {
        width: info.width,
        height: info.height,
    };
    let mut made = |a: &Adjustments, people: Option<&Adjustments>, inputs: &[&str]| {
        let step = Operation::ClassicResample(Box::new(ResampleParams {
            development: develop(a, people),
            target: size,
            kernel: ResampleKernel::Lanczos3Clamped,
        }));
        w.run(step, inputs, Some("o.tpr"))?;
        let pixels = w.pixels("o.tpr").1;
        fs::remove_file(w.dir.join("o.tpr")).unwrap();
        Ok::<_, ErrorCode>(pixels)
    };
    let around = made(&strong, None, &["a.tpr"]).unwrap();
    let held = made(&soft, None, &["a.tpr"]).unwrap();
    let both = made(&strong, Some(&soft), &["a.tpr", "people.mask"]).unwrap();
    let (mut people, mut others) = (0, 0);
    for (n, c) in both.chunks(3).enumerate() {
        let (x, y) = (n as u32 % info.width, n as u32 / info.width);
        let at = |v: u32, n: u32| f64::from(v) / f64::from(n);
        let (u, v) = (at(x, info.width), at(y, info.height));
        let here = n * 3..n * 3 + 3;
        if (0.26..0.49).contains(&u) && (0.26..0.49).contains(&v) {
            people += 1;
            assert_eq!(c, &held[here], "({x}, {y}) sur la personne");
        } else if !(0.2..0.55).contains(&u) || !(0.2..0.55).contains(&v) {
            others += 1;
            assert_eq!(c, &around[here], "({x}, {y}) loin d'elle");
        }
    }
    assert!(people > 1000 && others > 10_000);
    assert!(worst(&around, &held) > 10.0);
    // Une carte qui ne dit pas être complète protège toute la photo.
    assert_eq!(
        made(&strong, Some(&soft), &["a.tpr", "open.mask"]).unwrap(),
        held
    );

    let brighter = of(r#"{"exposure_ev": 0.4}"#);
    for (people, inputs, why) in [
        (Some(&soft), &["a.tpr"] as &[&str], "masque absent"),
        (None, &["a.tpr", "people.mask"], "masque sans recette"),
        (
            Some(&soft),
            &["a.tpr", "people.mask", "open.mask"],
            "fichier en trop",
        ),
        (Some(&soft), &["a.tpr", "damaged.mask"], "masque abîmé"),
        (
            Some(&soft),
            &["a.tpr", "other.mask"],
            "masque d'une autre photo",
        ),
        (
            Some(&brighter),
            &["a.tpr", "people.mask"],
            "autre recette, pas plus douce",
        ),
    ] {
        let refused = made(&strong, people, inputs);
        assert_eq!(refused, Err(ErrorCode::InvalidInput), "{why}");
    }

    // L'aperçu suit la même règle.
    let mut shown = |a: &Adjustments, people: Option<&Adjustments>, inputs: &[&str]| {
        let step = Operation::PreviewRender(Box::new(PreviewParams {
            proof: None,
            development: develop(a, people),
            uncropped: false,
            viewport: Viewport {
                x: 0,
                y: 0,
                size,
                output: size,
            },
            generation: 1,
        }));
        w.run(step, inputs, None).unwrap();
        let mut pixels = vec![0u8; info.pixels() as usize * 4];
        w.receive.read_exact(&mut pixels).unwrap();
        pixels
    };
    let held = shown(&soft, None, &["a.tpr"]);
    for mask in ["people.mask", "open.mask"] {
        let both = shown(&strong, Some(&soft), &["a.tpr", mask]);
        let here = (info.height * 3 / 8 * info.width + info.width * 3 / 8) as usize * 4;
        assert_eq!(both[here..here + 40], held[here..here + 40]);
        assert_eq!(both == held, mask == "open.mask");
    }
}

/// Agrandissement par un modèle appris : ce qu'il a le droit de voir, puis ce qu'il a le droit
/// de changer.
#[test]
fn a_learnt_image_never_sees_nor_touches_people() {
    let mut w = Worker::new("learnt");
    let (info, _) = w.open("quality/truth.png");
    w.decode("in.bin", "a.tpr", false).unwrap();
    let (width, height) = Shield::size_for(info.width, info.height).unwrap();
    let inside = |x: u32, y: u32| {
        (width / 4..width / 2).contains(&x) && (height / 4..height / 2).contains(&y)
    };
    let cells = (0..width * height).map(|i| u8::from(inside(i % width, i / width)) * 255);
    let map = Shield::new(width, height, cells.collect()).unwrap();
    fs::write(w.dir.join("people.mask"), map.completed().encode()).unwrap();

    let samples = |w: &Worker, name: &str| {
        let mut r = Reader::open(&w.dir.join(name)).unwrap();
        let mut v = vec![0.0f32; r.info().row_len() * r.info().height as usize];
        r.read(0, &mut v).unwrap();
        (r.info(), v)
    };
    let write = |w: &Worker, name: &str, info: Info, v: &[f32]| {
        let mut out = Writer::create(&w.dir.join(name), info).unwrap();
        out.write(v).unwrap();
        out.finish().unwrap();
    };
    let person = |x: u32, y: u32, (w, h): (u32, u32)| {
        let (u, v) = (f64::from(x) / f64::from(w), f64::from(y) / f64::from(h));
        (0.26..0.49).contains(&u) && (0.26..0.49).contains(&v)
    };

    // Deux photos qui ne diffèrent que sur la personne : le modèle reçoit la même image.
    let (work, mut other) = samples(&w, "a.tpr");
    let n = work.channels as usize;
    for (i, v) in other.iter_mut().enumerate() {
        let (x, y) = ((i / n) as u32 % work.width, (i / n) as u32 / work.width);
        if person(x, y, (work.width, work.height)) {
            *v = 0.9 - *v * 0.5;
        }
    }
    write(&w, "b.tpr", work, &other);
    let plain = Development {
        adjustments: Adjustments::default(),
        people: None,
        shot_kelvin: None,
    };
    let hide = |guarded| {
        Operation::EnhanceHide(Box::new(HideParams {
            development: plain.clone(),
            guarded,
        }))
    };
    let mut hidden = |photo: &str, out: &str| {
        w.run(hide(true), &[photo, "people.mask"], Some(out))
            .unwrap();
        samples(&w, out)
    };
    let (one, two) = (hidden("a.tpr", "ha.tpr"), hidden("b.tpr", "hb.tpr"));
    assert_eq!(one.0.channels, 3);
    assert!(one == two, "le modèle verrait la personne");
    w.run(hide(false), &["b.tpr"], Some("hc.tpr")).unwrap();
    assert!(
        samples(&w, "hc.tpr") != one,
        "sans personne, rien n'est caché"
    );
    let refused = w.run(hide(true), &["a.tpr"], Some("no.tpr"));
    assert_eq!(refused, Err(ErrorCode::InvalidInput), "masque absent");
    let refused = w.run(hide(false), &["a.tpr", "people.mask"], Some("no.tpr"));
    assert_eq!(refused, Err(ErrorCode::InvalidInput), "masque en trop");

    // La méthode classique, puis des images apprises plus ou moins folles.
    let target = PixelSize {
        width: info.width * 2,
        height: info.height * 2,
    };
    let step = Operation::ClassicResample(Box::new(ResampleParams {
        development: plain.clone(),
        target,
        kernel: ResampleKernel::Lanczos3Clamped,
    }));
    let Ok(WorkerResult::File { sha256: truth, .. }) = w.run(step, &["a.tpr"], Some("c.tpr"))
    else {
        panic!("méthode classique");
    };
    let (large, classic) = samples(&w, "c.tpr");
    let shape = Info::new(target.width, target.height, 3, large.space).unwrap();
    let colours = |f: &dyn Fn(usize, f32) -> f32| {
        let pixels = classic.chunks_exact(large.channels as usize);
        let values = pixels.flat_map(|p| p[..3].to_vec()).enumerate();
        values.map(|(i, v)| f(i, v)).collect::<Vec<f32>>()
    };
    let noise = |i: usize| (i.wrapping_mul(2_654_435_761) >> 7) % 97;
    let learnt = [
        (
            "fidèle",
            colours(&|i, v| (v + noise(i / 3) as f32 * 4e-4).max(0.0)),
        ),
        ("noire", colours(&|_, _| 0.0)),
        ("folle", colours(&|i, _| noise(i) as f32 / 97.0)),
        ("démesurée", colours(&|_, _| 1e30)),
    ];
    for (name, image) in &learnt {
        write(&w, "l.tpr", shape, image);
        let blend = Operation::EnhanceBlend(Box::new(BlendParams {
            development: plain.clone(),
            guarded: true,
            target,
            strength: Unit(1.0),
        }));
        let inputs = ["a.tpr", "people.mask", "l.tpr"];
        let Ok(WorkerResult::Blended {
            sha256, dose, size, ..
        }) = w.run(blend, &inputs, Some("o.tpr"))
        else {
            panic!("{name}");
        };
        assert_eq!(size, target);
        let (_, made) = samples(&w, "o.tpr");
        let n = large.channels as usize;
        let mut moved = 0;
        for (i, (a, b)) in made.chunks(n).zip(classic.chunks(n)).enumerate() {
            let (x, y) = (i as u32 % target.width, i as u32 / target.width);
            if person(x, y, (target.width, target.height)) {
                let same = a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits());
                assert!(same, "{name} : ({x}, {y}) sur la personne");
            } else {
                moved += u32::from(a != b);
            }
        }
        println!("{name} : {dose:?}, {moved} pixels changés");
        if dose.step == 0 {
            assert_eq!(
                sha256, truth,
                "{name} : dosage nul, donc la méthode classique"
            );
        }
        assert!(*name != "fidèle" || (dose.step > 0 && moved > 1000));
        fs::remove_file(w.dir.join("l.tpr")).unwrap();
        fs::remove_file(w.dir.join("o.tpr")).unwrap();
    }
}
