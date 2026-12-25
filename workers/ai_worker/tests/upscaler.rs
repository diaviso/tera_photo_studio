//! Agrandir, sans aucun vrai modèle : une puce en panne ne laisse jamais une moitié d'image.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{Worker, folder, local, sha256};
use tp_ai_worker::upscaler::{Device, Upscaler};
use tp_enhance::tiles::Network;
use tp_image_core::raster::{Info, Memory, Reader, Rows, Space};
use tp_protocol::ai_worker::*;
use tp_protocol::common::*;

const TARGET: PixelSize = PixelSize {
    width: 500,
    height: 380,
};

/// Répète chaque pixel, plus ou moins clair, et tombe en panne à la tuile dite.
struct Fake {
    gain: f32,
    left: u32,
}

impl Network for Fake {
    fn scale(&self) -> u32 {
        2
    }

    fn run(&mut self, input: Vec<f32>, w: usize, h: usize) -> Option<Vec<f32>> {
        self.left = self.left.checked_sub(1)?;
        let at = |i: usize| {
            let (c, y, x) = (i / (4 * w * h), i / (2 * w) % (2 * h), i % (2 * w));
            input[(c * h + y / 2) * w + x / 2] * self.gain
        };
        Some((0..12 * w * h).map(at).collect())
    }
}

fn device(kind: ChipKind, gain: f32, left: u32) -> Device {
    Device {
        network: Box::new(Fake { gain, left }),
        chip: Chip { kind, maker: None },
        side: 96,
    }
}

fn photo() -> Memory {
    let samples = (0..300 * 200 * 3).map(|i| (i * 7919 % 997) as f32 / 997.0);
    Memory {
        info: Info::new(300, 200, 3, Space::LinearSrgb).unwrap(),
        samples: samples.collect(),
    }
}

fn place(name: &str) -> PathBuf {
    folder(name).join("out.tpr")
}

fn pixels(path: &Path) -> Vec<f32> {
    let mut reader = Reader::open(path).unwrap();
    let mut out = vec![0.0; reader.info().row_len() * reader.info().height as usize];
    reader.read(0, &mut out).unwrap();
    out
}

#[test]
fn a_chip_lost_on_the_way_leaves_nothing_behind() {
    let (graphics, processor) = (ChipKind::Graphics, ChipKind::Processor);
    let go = &mut |_, _| true;
    let alone = place("alone");
    let mut only = Upscaler::with(vec![device(processor, 0.5, 999)], 20);
    let made = only.enlarge(&mut photo(), &alone, TARGET, go).unwrap();
    assert_eq!((made.chip.kind, made.fallback), (processor, None));
    assert_eq!(made.sha256, Reader::open(&alone).unwrap().sha256().unwrap());

    // Elle s'arrête à la première tuile, au milieu, à la dernière : le résultat est toujours
    // celui du processeur seul.
    for left in [0, 1, 7, made.tiles - 1] {
        let path = place(&format!("lost-{left}"));
        let both = vec![device(graphics, 1.0, left), device(processor, 0.5, 999)];
        let mut both = Upscaler::with(both, 20);
        let again = both.enlarge(&mut photo(), &path, TARGET, go).unwrap();
        assert_eq!(again.chip.kind, processor);
        assert_eq!(again.fallback, Some("enhance.chip_lost"));
        assert_eq!(again.sha256, made.sha256, "{left}");
        // La puce perdue ne resservira pas.
        assert_eq!(both.chip().unwrap().kind, processor);
    }

    let path = place("both-lost");
    let mut none = Upscaler::with(
        vec![device(graphics, 1.0, 3), device(processor, 1.0, 3)],
        20,
    );
    assert!(none.enlarge(&mut photo(), &path, TARGET, go).is_err());
    assert!(!path.exists());
    assert!(none.enlarge(&mut photo(), &path, TARGET, go).is_err());
}

/// La puce graphique n'accepte qu'une taille de tuile, quelle que soit la largeur de la photo.
#[test]
fn a_very_wide_photo_keeps_the_only_size_a_chip_accepts() {
    struct Fixed(Fake);
    impl Network for Fixed {
        fn scale(&self) -> u32 {
            2
        }
        fn run(&mut self, input: Vec<f32>, w: usize, h: usize) -> Option<Vec<f32>> {
            ((w, h) == (512, 512)).then(|| self.0.run(input, w, h))?
        }
    }
    let kind = ChipKind::Graphics;
    let fixed = Device {
        network: Box::new(Fixed(Fake {
            gain: 1.0,
            left: 999,
        })),
        side: 512,
        ..device(kind, 1.0, 0)
    };
    let mut wide = Memory {
        info: Info::new(20_000, 24, 3, Space::LinearSrgb).unwrap(),
        samples: vec![0.25; 20_000 * 24 * 3],
    };
    let target = PixelSize {
        width: 40_000,
        height: 48,
    };
    let mut one = Upscaler::with(vec![fixed], 20);
    let made = one.enlarge(&mut wide, &place("wide"), target, &mut |_, _| true);
    assert_eq!(made.unwrap().chip.kind, kind);
}

#[test]
fn stopping_between_two_tiles_leaves_nothing_behind() {
    let path = place("stopped");
    let mut one = Upscaler::with(vec![device(ChipKind::Processor, 1.0, 999)], 20);
    let stop = &mut |done, _| done < 4;
    let r = one.enlarge(&mut photo(), &path, TARGET, stop);
    assert_eq!(r.err().unwrap().code, ErrorCode::Cancelled);
    assert!(!path.exists());
    // Le moteur sert encore.
    assert!(
        one.enlarge(&mut photo(), &path, TARGET, &mut |_, _| true)
            .is_ok()
    );
    assert!(pixels(&path).iter().all(|v| v.is_finite()));
}

fn params(dir: &Path, sha: &str) -> PrepareParams {
    let sha = Sha256Hex(sha.into());
    PrepareParams {
        runtime: RuntimeFile {
            path: local(&dir.join("onnxruntime.dll")),
            sha256: sha.clone(),
        },
        model: UpscalerFile {
            path: local(&dir.join("model.onnx")),
            sha256: sha,
            scale: 2,
            look: 18,
            side: None,
        },
        chip: ChipChoice::Auto,
        threads: 2,
    }
}

#[test]
fn without_a_model_nothing_is_enlarged() {
    const OTHER: &[u8] = b"pas le bon fichier";
    for (name, present, sha) in [
        ("absent", false, "0".repeat(64)),
        ("foreign", true, "0".repeat(64)),
        ("broken", true, sha256(OTHER)),
    ] {
        let mut w = Worker::new(&format!("enlarge-{name}"));
        if present {
            fs::write(w.dir.join("onnxruntime.dll"), OTHER).unwrap();
            fs::write(w.dir.join("model.onnx"), OTHER).unwrap();
        }
        let given = params(&w.dir, &sha);
        let (state, chip, _) = w.prepare(given);
        assert_eq!((state, chip), (LoadState::Failed, None), "{name}");
        w.put("photo.tpr", (64, 48), &[120; 64 * 48 * 3]);
        w.write(&Worker::enlarge("photo.tpr", "out.tpr", (128, 96)).1);
        assert_eq!(w.answer(), Err(ErrorCode::InvalidInput));
        assert!(!w.dir.join("out.tpr").exists());
        assert!(w.shut_down());
    }
}
