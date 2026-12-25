//! Le vrai modèle d'agrandissement, sur des scènes dessinées. Ses fichiers ne sont pas dans le
//! projet : ces essais se lancent à la main, un par un, avec `--ignored --nocapture
//! --test-threads=1` et deux variables.
//!
//! - `TP_PULSE` : dossier de `2x_pulse.onnx` et `4x_pulse.onnx` ;
//! - `TP_AI_RUNTIME` : dossier d'`onnxruntime.dll`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::PathBuf;

use common::{RUNTIME, Worker, local};
use tp_image_core::color::encode;
use tp_image_core::raster::{Reader, Rows};
use tp_protocol::ai_worker::*;
use tp_protocol::common::*;

const MODELS: [(u32, &str, &str); 2] = [
    (
        2,
        "2x_pulse.onnx",
        "baeeb9f310aa4dfad5f3a5f7961254270ba09256d6fb49fbcb4b2b5e63c34251",
    ),
    (
        4,
        "4x_pulse.onnx",
        "c616de7389281ad0a5cb9fa09c5ca13b4786f72a33ddf1535c0abefb6893a766",
    ),
];

fn place(name: &str) -> PathBuf {
    let place = std::env::var_os(name);
    place
        .unwrap_or_else(|| panic!("variable {name} absente"))
        .into()
}

fn params(scale: u32, chip: ChipChoice) -> PrepareParams {
    let model = MODELS.iter().find(|m| m.0 == scale).unwrap();
    PrepareParams {
        runtime: RuntimeFile {
            path: local(&place("TP_AI_RUNTIME").join("onnxruntime.dll")),
            sha256: Sha256Hex(RUNTIME.into()),
        },
        model: UpscalerFile {
            path: local(&place("TP_PULSE").join(model.1)),
            sha256: Sha256Hex(model.2.into()),
            scale,
            look: 18,
            side: None,
        },
        chip,
        threads: 6,
    }
}

/// Le moteur isolé, comme dans l'application.
fn ready(name: &str, scale: u32, chip: ChipChoice) -> (Worker, Chip) {
    let runtime = place("TP_AI_RUNTIME");
    let mut files: Vec<PathBuf> = fs::read_dir(&runtime)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "dll"))
        .collect();
    files.extend(MODELS.map(|m| place("TP_PULSE").join(m.1)));
    let mut w = Worker::isolated(name, &files, 8 << 30);
    let started = std::time::Instant::now();
    let (state, found, fallback) = w.prepare(params(scale, chip));
    assert_eq!(state, LoadState::Ready);
    let found = found.unwrap();
    eprintln!(
        "×{scale} prêt en {} ms : {found:?}, repli {fallback:?}",
        started.elapsed().as_millis()
    );
    (w, found)
}

/// Façades, feuillage et ciel dessinés, avec un peu de bruit.
fn town((w, h): (u32, u32)) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            let noise = (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663)) % 13;
            let window = (x % 97 < 40) && (y % 131 < 70);
            let leaf = ((x as f32 * 0.31).sin() * (y as f32 * 0.27).cos() * 60.0) as i32;
            let base = if y < h / 4 {
                [140, 180, 220]
            } else if x < w / 2 {
                if window {
                    [40, 50, 70]
                } else {
                    [190, 170, 140]
                }
            } else {
                [70 + leaf / 2, 110 + leaf, 50 + leaf / 3]
            };
            out.extend(base.map(|v| (v + noise as i32 - 6).clamp(0, 255) as u8));
        }
    }
    out
}

fn pixels(w: &Worker, name: &str) -> Vec<f32> {
    let mut reader = Reader::open(&w.dir.join(name)).unwrap();
    let mut out = vec![0.0; reader.info().row_len() * reader.info().height as usize];
    reader.read(0, &mut out).unwrap();
    out
}

fn enlarge(w: &mut Worker, from: &str, to: &str, size: (u32, u32)) -> (Chip, u32, u64) {
    w.write(&Worker::enlarge(from, to, size).1);
    match w.answer() {
        Ok(AiResult::Enlarged {
            chip,
            fallback,
            tiles,
            metrics,
            ..
        }) => {
            assert_eq!(fallback, None);
            (chip, tiles, metrics.wall_us / 1000)
        }
        r => panic!("{r:?}"),
    }
}

/// Ce que le modèle regarde autour d'un point, mesuré : un pixel change, on cherche jusqu'où.
#[test]
#[ignore = "demande le vrai modèle"]
fn the_model_looks_eighteen_pixels_around() {
    for scale in [2, 4] {
        let (mut w, _) = ready(&format!("look-{scale}"), scale, ChipChoice::Processor);
        let size = (120u32, 120u32);
        let mut scene = town(size);
        w.put("a.tpr", size, &scene);
        let middle = ((60 * 120 + 60) * 3) as usize;
        scene[middle..middle + 3]
            .iter_mut()
            .for_each(|v| *v ^= 0x80);
        w.put("b.tpr", size, &scene);
        let to = (size.0 * scale, size.1 * scale);
        enlarge(&mut w, "a.tpr", "a-out.tpr", to);
        enlarge(&mut w, "b.tpr", "b-out.tpr", to);
        let (a, b) = (pixels(&w, "a-out.tpr"), pixels(&w, "b-out.tpr"));
        let mut far = 0;
        for (i, (a, b)) in a.iter().zip(&b).enumerate() {
            if a != b {
                let (x, y) = (i as u32 / 3 % to.0 / scale, i as u32 / 3 / to.0 / scale);
                far = far.max(x.abs_diff(60)).max(y.abs_diff(60));
            }
        }
        eprintln!("×{scale} : un pixel en change d'autres jusqu'à {far} pixels");
        assert!((10..=18).contains(&far), "{far}");
    }
}

/// La puce graphique et le processeur rendent la même image, à l'œil près.
#[test]
#[ignore = "demande le vrai modèle"]
fn both_chips_agree() {
    let size = (900u32, 700u32);
    for scale in [2, 4] {
        let to = (size.0 * scale, size.1 * scale);
        let made = [ChipChoice::Auto, ChipChoice::Processor].map(|choice| {
            let (mut w, chip) = ready(&format!("agree-{scale}-{choice:?}"), scale, choice);
            w.put("a.tpr", size, &town(size));
            let (used, tiles, ms) = enlarge(&mut w, "a.tpr", "out.tpr", to);
            assert_eq!(used, chip);
            eprintln!("×{scale} {used:?} : {tiles} tuiles, {ms} ms");
            // Deux fois la même demande : la même image, au bit près ou non.
            enlarge(&mut w, "a.tpr", "again.tpr", to);
            let same = pixels(&w, "out.tpr") == pixels(&w, "again.tpr");
            eprintln!("  répétée à l'identique : {same}");
            pixels(&w, "out.tpr")
        });
        let gaps = made[0].iter().zip(&made[1]);
        let gaps = gaps.map(|(a, b)| f64::from((encode(*a) - encode(*b)).abs()) * 255.0);
        let (mut worst, mut squares) = (0.0f64, 0.0);
        for g in gaps {
            worst = worst.max(g);
            squares += g * g;
        }
        let rms = (squares / made[0].len() as f64).sqrt();
        eprintln!(
            "×{scale} : écart puce/processeur {worst:.4} au pire, {rms:.5} en moyenne, sur 255"
        );
        assert!(worst < 1.0);
    }
}

/// Durée et mémoire. `TP_CHIP=processor` pour le processeur ; `TP_SIZES=2,12,24` ;
/// `TP_SCALE=2`.
#[test]
#[ignore = "mesure"]
fn time_and_memory() {
    let get = |name: &str, other: &str| std::env::var(name).unwrap_or(other.into());
    let scale: u32 = get("TP_SCALE", "2").parse().unwrap();
    let choice = match get("TP_CHIP", "auto").as_str() {
        "processor" => ChipChoice::Processor,
        _ => ChipChoice::Auto,
    };
    for millions in get("TP_SIZES", "2").split(',') {
        let millions: f64 = millions.parse().unwrap();
        let height = (millions * 1e6 / 1.5).sqrt() as u32;
        let size = (height * 3 / 2, height);
        let (mut w, _) = ready("time", scale, choice);
        w.put("a.tpr", size, &town(size));
        let to = (size.0 * scale, size.1 * scale);
        let (chip, tiles, ms) = enlarge(&mut w, "a.tpr", "out.tpr", to);
        let (busy, asked) = w.peak_memory();
        eprintln!(
            "MESURE {millions} Mpx ×{scale} {:?} {:?} : {ms} ms, {tiles} tuiles, mémoire {busy} Mio (réservée {asked})",
            chip.kind, chip.maker
        );
    }
}

/// Annuler rend la main entre deux tuiles, et la puce sert encore.
#[test]
#[ignore = "demande le vrai modèle"]
fn stopping_is_quick() {
    use tp_protocol::worker::CancelParams;
    let size = (3000, 2000);
    let (mut w, _) = ready("stop", 2, ChipChoice::Auto);
    w.put("a.tpr", size, &town(size));
    let (request_id, order) = Worker::enlarge("a.tpr", "out.tpr", (6000, 4000));
    w.write(&order);
    // La première annonce d'avancement : le calcul est en route.
    while !matches!(w.message().unwrap(), AiMessage::Notification(_)) {}
    let asked = std::time::Instant::now();
    w.write(&AiCommand::Cancel {
        jsonrpc: JsonRpc2,
        params: CancelParams { request_id },
    });
    assert_eq!(w.answer(), Err(ErrorCode::Cancelled));
    eprintln!("arrêt en {} ms", asked.elapsed().as_millis());
    assert!(!w.dir.join("out.tpr").exists());
    enlarge(&mut w, "a.tpr", "out.tpr", (6000, 4000));
}
