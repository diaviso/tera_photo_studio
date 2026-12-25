//! Compare YuNet, BlazeFace et leur union sur un dossier de photos. Programme d'essai, jamais
//! livré. Il n'écrit que des nombres : ni nom de fichier, ni place d'un visage, ni image.
//!
//! `cargo run --release -p tp-ai-worker --example compare -- <dossier d'onnxruntime.dll>
//! <dossier des modèles> <dossier de photos> [grand côté, 4096 par défaut]`
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageReader};
use sha2::{Digest, Sha256};
use tp_ai_worker::Engine;
use tp_image_core::raster::hex;
use tp_people::analyse;
use tp_people::coverage::is_clear;
use tp_people::faces::Tensor;
use tp_people::found::{Found, distinct};
use tp_people::persons;
use tp_people::picture::{MAX_SIDE, Picture};
use tp_people::search::{Answer, Networks};
use tp_protocol::ai_worker::ModelRole::{FacesBlazeface, FacesYunet, HeadParts, Persons};
use tp_protocol::ai_worker::*;
use tp_protocol::common::*;

const MODELS: [(ModelRole, &str); 4] = [
    (FacesYunet, "yunet/face_detection_yunet_2026may.onnx"),
    (FacesBlazeface, "blazeface-onnx/model.onnx"),
    (Persons, "yolox/object_detection_yolox_2022nov.onnx"),
    (HeadParts, "multiclasse-onnx/model.onnx"),
];

const SETS: [(&str, &[ModelRole]); 3] = [
    ("YuNet", &[FacesYunet, Persons, HeadParts]),
    ("BlazeFace", &[FacesBlazeface, Persons, HeadParts]),
    (
        "les deux",
        &[FacesYunet, FacesBlazeface, Persons, HeadParts],
    ),
];

/// Le moteur, dont seuls certains modèles existent.
struct Only<'a> {
    engine: &'a mut Engine,
    roles: &'a [ModelRole],
}

impl Networks for Only<'_> {
    fn models(&self) -> Vec<ModelStatus> {
        let mut all = self.engine.models();
        all.retain(|m| self.roles.contains(&m.role));
        all
    }

    fn run(&mut self, role: ModelRole, input: Tensor) -> Answer {
        self.engine.run(role, input)
    }

    fn run_all(&mut self, role: ModelRole, inputs: Vec<Tensor>) -> Vec<Answer> {
        self.engine.run_all(role, inputs)
    }
}

fn photos(folder: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(folder)
        .map(|all| all.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    entries.sort();
    for path in entries {
        let kind = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        if path.is_dir() {
            photos(&path, out);
        } else if ["jpg", "jpeg", "png"].contains(&kind.to_ascii_lowercase().as_str()) {
            out.push(path);
        }
    }
}

/// Photo redressée et réduite comme le fera le cœur.
fn open(path: &Path, side: u32) -> Option<Picture> {
    let mut decoder = ImageReader::open(path).ok()?.into_decoder().ok()?;
    let turn = decoder.orientation().ok()?;
    let mut photo = DynamicImage::from_decoder(decoder).ok()?;
    photo.apply_orientation(turn);
    if photo.width().max(photo.height()) > side {
        photo = photo.resize(side, side, FilterType::Triangle);
    }
    let rgb = photo.into_rgb8();
    Picture::new(rgb.width(), rgb.height(), rgb.into_raw()).ok()
}

fn middle(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(f64::NAN)
}

#[derive(Default)]
struct Total {
    states: [usize; 3],
    clear: usize,
    doubtful: usize,
    times: Vec<f64>,
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let [runtime, folder, pictures, rest @ ..] = &words[..] else {
        eprintln!("emplacements attendus : bibliothèque, modèles, photos, [grand côté]");
        return ExitCode::FAILURE;
    };
    let side = rest
        .first()
        .and_then(|s| s.parse().ok())
        .unwrap_or(MAX_SIDE);
    let dll = Path::new(runtime).join("onnxruntime.dll");
    // Programme d'essai : il prend les fichiers qu'on lui donne.
    let hash = |path: &Path| Sha256Hex(hex(&Sha256::digest(fs::read(path).unwrap())));
    let mut engine = Engine::default();
    let state = engine.load(&LoadParams {
        runtime: RuntimeFile {
            sha256: hash(&dll),
            path: LocalPath(dll.display().to_string()),
        },
        folder: LocalPath(folder.clone()),
        models: MODELS
            .map(|(role, path)| ModelFile {
                role,
                sha256: hash(&Path::new(folder).join(path)),
                path: path.to_owned().try_into().unwrap(),
            })
            .to_vec(),
        threads: 6,
    });
    println!("bibliothèque {state:?}, modèles {:?}", engine.models());

    let mut list = Vec::new();
    photos(Path::new(pictures), &mut list);
    let mut totals: [Total; 3] = Default::default();
    // Boîtes du même visage : BlazeFace rapportée à YuNet.
    let (mut widths, mut heights, mut across, mut down) = (vec![], vec![], vec![], vec![]);
    let (mut shared, mut alone) = ([0; 2], [0; 2]);
    let mut orders = [0; 2];
    let mut unreadable = 0;
    for (number, path) in list.iter().enumerate() {
        let Some(photo) = open(path, side) else {
            unreadable += 1;
            continue;
        };
        let size = photo.size();
        let mut line = format!("{number:4} {:4}×{:<4}", size.0, size.1);

        // Personnes vues sur la photo entière, dans chaque ordre des couleurs.
        let whole = photo.whole();
        for (count, bgr) in orders.iter_mut().zip([true, false]) {
            let mut input = persons::input(&photo, whole);
            if !bgr {
                let (blue, rest) = input.values.split_at_mut(640 * 640);
                blue.swap_with_slice(&mut rest[640 * 640..]);
            }
            let out = engine.run(Persons, input);
            let seen = out.and_then(|out| persons::read(size, whole, &out));
            let n = distinct(&seen.unwrap_or_default(), persons::SAME).len();
            *count += n;
            line += &format!(" {n:3}");
        }

        let mut faces: Vec<Vec<Found>> = Vec::new();
        for ((_, roles), total) in SETS.iter().zip(&mut totals) {
            let Some(photo) = open(path, side) else {
                continue;
            };
            let mut only = Only {
                engine: &mut engine,
                roles,
            };
            let started = Instant::now();
            let out = analyse(photo, &mut only, MIN_MARGIN, &mut |_, _, _| true).unwrap();
            let time = started.elapsed().as_secs_f64() * 1000.0;
            let clear = out.faces.iter().filter(|f| is_clear(f, size)).count();
            let doubtful = out.faces.len() - clear;
            let (place, state) = match out.verdict.state {
                CoverageState::Reliable => (0, "fiable"),
                CoverageState::NoneFound => (1, "personne"),
                _ => (2, "incertain"),
            };
            total.states[place] += 1;
            total.clear += clear;
            total.doubtful += doubtful;
            total.times.push(time);
            line += &format!(" | {clear:3} {doubtful:3} {state:9} {time:6.0} ms");
            faces.push(out.faces);
        }
        println!("{line}");

        let [yunet, blaze, ..] = &faces[..] else {
            continue;
        };
        for (n, (own, other)) in [(yunet, blaze), (blaze, yunet)].into_iter().enumerate() {
            for f in own.iter().filter(|f| is_clear(f, size)) {
                if other.iter().any(|o| o.likeness(f) >= 0.35) {
                    shared[n] += 1;
                } else {
                    alone[n] += 1;
                }
            }
        }
        for y in yunet.iter().filter(|f| is_clear(f, size)) {
            let near = blaze.iter().filter(|b| b.likeness(y) >= 0.35);
            let best = near.max_by(|a, b| a.likeness(y).total_cmp(&b.likeness(y)));
            if let Some(b) = best {
                let (from, to) = (y.center(), b.center());
                widths.push(b.width / y.width);
                heights.push(b.height / y.height);
                across.push((to[0] - from[0]) / y.width);
                down.push((to[1] - from[1]) / y.height);
            }
        }
    }

    println!("\n{} photos, {unreadable} illisibles", list.len());
    for ((name, _), total) in SETS.iter().zip(totals) {
        let [reliable, nobody, uncertain] = total.states;
        println!(
            "{name} : {} visages nets, {} douteux ; {reliable} fiables, {nobody} sans personne, \
             {uncertain} incertaines ; {:.0} ms par photo, valeur du milieu",
            total.clear,
            total.doubtful,
            middle(total.times)
        );
    }
    println!(
        "visages nets de YuNet : {} vus aussi par BlazeFace, {} par lui seul",
        shared[0], alone[0]
    );
    println!(
        "visages nets de BlazeFace : {} vus aussi par YuNet, {} par lui seul",
        shared[1], alone[1]
    );
    println!(
        "boîte de BlazeFace rapportée à celle de YuNet, valeurs du milieu : largeur {:.3}, \
         hauteur {:.3}, décalage {:+.3} et {:+.3}",
        middle(widths),
        middle(heights),
        middle(across),
        middle(down)
    );
    println!(
        "personnes : {} en bleu-vert-rouge, {} en rouge-vert-bleu",
        orders[0], orders[1]
    );
    ExitCode::SUCCESS
}
