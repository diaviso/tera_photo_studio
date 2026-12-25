//! Le vrai programme, lancé dans un dossier vide, sur les images de test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use tp_image_core::color::{Gamut, Output, decode as linear, encode};
use tp_image_core::raster::{Info, Reader, Rows, Space, Writer};
use tp_protocol::commands::Viewport;
use tp_protocol::common::*;
use tp_protocol::worker::*;

struct Worker {
    child: Child,
    send: ChildStdin,
    receive: BufReader<ChildStdout>,
    dir: PathBuf,
}

fn fixture(name: &str) -> PathBuf {
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    Path::new(&root).join("../../fixtures/images").join(name)
}

fn relative(name: &str) -> RelativePath {
    name.to_owned().try_into().unwrap()
}

fn rendition(format: OutputFormat, quality: Option<u32>) -> RenditionSpec {
    RenditionSpec {
        dimension: None,
        upscale_only: true,
        format,
        bit_depth: BitDepth::Eight,
        quality,
        color: OutputColor::Srgb,
        metadata: MetadataPolicy::WithoutGps,
        watermark_id: None,
    }
}

impl Worker {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("tp-worker-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_tp-image-worker"))
            .current_dir(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            send: child.stdin.take().unwrap(),
            receive: BufReader::new(child.stdout.take().unwrap()),
            child,
            dir,
        }
    }

    fn write(&mut self, command: &WorkerCommand) {
        let line = serde_json::to_string(command).unwrap();
        writeln!(self.send, "{line}").unwrap();
    }

    fn message(&mut self) -> WorkerMessage {
        let mut line = String::new();
        self.receive.read_line(&mut line).unwrap();
        assert!(!line.is_empty(), "le moteur s'est arrêté");
        tp_protocol::decode(line.trim_end()).unwrap()
    }

    fn answer(&mut self) -> Result<WorkerResult, ErrorCode> {
        loop {
            match self.message() {
                WorkerMessage::Success(s) => return Ok(s.result),
                WorkerMessage::Failure(f) => return Err(f.error.data.code),
                WorkerMessage::Notification(_) => {}
            }
        }
    }

    fn command(
        step: Operation,
        inputs: &[&str],
        output: Option<&str>,
    ) -> (RequestId, WorkerCommand) {
        let id = RequestId::random();
        let input = |p: &&str| WorkerInput {
            path: relative(p),
            sha256: Sha256Hex("0".repeat(64)),
        };
        let params = RunParams {
            protocol_version: ProtocolV1,
            job_id: JobId::random(),
            step,
            inputs: inputs.iter().map(input).collect(),
            output: output.map(relative),
            expected: None,
            budget: Budget {
                max_ram_bytes: 1 << 30,
                timeout_ms: 60_000,
            },
            policy: WorkerPolicy {
                mode: IdentityMode::Strict,
                deny_generative: true,
            },
        };
        let jsonrpc = JsonRpc2;
        let params = Box::new(params);
        (
            id,
            WorkerCommand::Run {
                jsonrpc,
                id,
                params,
            },
        )
    }

    fn run(
        &mut self,
        step: Operation,
        inputs: &[&str],
        output: Option<&str>,
    ) -> Result<WorkerResult, ErrorCode> {
        self.write(&Self::command(step, inputs, output).1);
        self.answer()
    }

    fn put(&self, fixture_name: &str, name: &str) {
        fs::copy(fixture(fixture_name), self.dir.join(name)).unwrap();
    }

    fn decode(
        &mut self,
        input: &str,
        output: &str,
        keep_encoded: bool,
    ) -> Result<Vec<String>, ErrorCode> {
        let step = Operation::ImageDecode(DecodeParams {
            max_pixels: 250_000_000,
            keep_encoded,
        });
        match self.run(step, &[input], Some(output))? {
            WorkerResult::File {
                sha256,
                warning_keys,
                ..
            } => {
                let mut r = Reader::open(&self.dir.join(output)).unwrap();
                assert_eq!(r.sha256().unwrap(), sha256.0);
                Ok(warning_keys.into_iter().map(|k| k.0).collect())
            }
            r => panic!("{r:?}"),
        }
    }

    /// Ouvre une image de test et rend ses valeurs, courbe sRGB appliquée.
    fn open(&mut self, name: &str) -> (Info, Vec<f32>) {
        self.put(name, "in.bin");
        self.decode("in.bin", "out.tpr", false).unwrap();
        let r = self.pixels("out.tpr");
        fs::remove_file(self.dir.join("out.tpr")).unwrap();
        r
    }

    fn pixels(&self, name: &str) -> (Info, Vec<f32>) {
        let mut r = Reader::open(&self.dir.join(name)).unwrap();
        let info = r.info();
        let mut v = vec![0.0; info.row_len() * info.height as usize];
        r.read(0, &mut v).unwrap();
        if info.space == Space::LinearSrgb {
            v.iter_mut().for_each(|x| *x = encode(*x));
        }
        (info, v)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn worst(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    let gaps = a.iter().zip(b).map(|(a, b)| (a - b).abs());
    gaps.fold(0.0, f32::max) * 255.0
}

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
        matches!(w.answer(), Ok(WorkerResult::Hello { operations, .. }) if operations.len() == 6)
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
        let step = |kernel| Operation::ClassicResample(ResampleParams { target, kernel });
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
                    Operation::ImageEncode(EncodeParams { rendition: r }),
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
        let step = Operation::ImageEncode(EncodeParams { rendition: r });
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
            adjustments: Default::default(),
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
fn a_long_job_stops_when_asked() {
    let mut w = Worker::new("cancel");
    let info = Info::new(3000, 2000, 3, Space::LinearSrgb).unwrap();
    let mut f = Writer::create(&w.dir.join("a.tpr"), info).unwrap();
    f.write(&vec![0.5; 3000 * 2000 * 3]).unwrap();
    f.finish().unwrap();
    let step = Operation::ClassicResample(ResampleParams {
        target: PixelSize {
            width: 12000,
            height: 8000,
        },
        kernel: ResampleKernel::Lanczos3Clamped,
    });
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
