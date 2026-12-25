//! Essai d'un modèle qui rend une image, avant qu'il serve : deux passages sur un carré connu.
//! Le moteur mesure, le cœur décide.

use std::path::Path;
use std::time::Instant;

use ort::session::Session;
use tp_protocol::ai_worker::{AiResult, LoadState, TryParams};
use tp_protocol::common::PixelSize;

use crate::engine::{calm, checked, loaded, open_model, open_runtime};

/// Plus grande sortie acceptée d'un si petit carré.
const MAX_SCALE: usize = 16;

/// Dégradés différents dans chaque couleur, avec un léger motif : une image banale, qu'un
/// modèle honnête doit laisser reconnaissable. Rouge, vert, bleu, l'un après l'autre.
fn picture(side: usize) -> Vec<f32> {
    let at = |n: usize| (n % side, n / side % side, n / (side * side));
    let value = |n: usize| {
        let (x, y, colour) = at(n);
        let (u, v) = (x as f32 / side as f32, y as f32 / side as f32);
        let base = match colour {
            0 => 0.15 + 0.6 * u,
            1 => 0.2 + 0.5 * v,
            _ => 0.75 - 0.5 * u,
        };
        base + if (x / 8 + y / 8) % 2 == 0 { 0.03 } else { 0.0 }
    };
    (0..side * side * 3).map(value).collect()
}

struct Seen {
    width: usize,
    height: usize,
    values: Vec<f32>,
}

/// Une entrée, une sortie : un modèle qui demande autre chose n'est pas compris.
fn pass(session: &mut Session, side: usize, input: &[f32]) -> Option<Seen> {
    let ([entry], [exit]) = (session.inputs(), session.outputs()) else {
        return None;
    };
    let (entry, exit) = (entry.name().to_owned(), exit.name().to_owned());
    let value = ort::value::Tensor::from_array((vec![1, 3, side, side], input.to_vec())).ok()?;
    let found = session.run(vec![(entry, value)]).ok()?;
    let (shape, values) = found.get(&exit)?.try_extract_tensor::<f32>().ok()?;
    let [1, 3, height, width] = shape[..] else {
        return None;
    };
    let (width, height) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?);
    let fits = |n: usize| (1..=side * MAX_SCALE).contains(&n);
    (fits(width) && fits(height) && values.len() == width * height * 3).then(|| Seen {
        width,
        height,
        values: values.to_vec(),
    })
}

/// Écart moyen, chaque point de l'image rendue comparé à celui dont il vient.
fn drift(input: &[f32], side: usize, seen: &Seen) -> f64 {
    let gap = |(n, value): (usize, &f32)| {
        let (x, y) = (n % seen.width, n / seen.width % seen.height);
        let colour = n / (seen.width * seen.height);
        let from = (y * side / seen.height * side) + x * side / seen.width;
        f64::from((value - input[colour * side * side + from]).abs())
    };
    let sum: f64 = seen.values.iter().enumerate().map(gap).sum();
    (sum / seen.values.len() as f64).min(1_000_000.0)
}

pub fn try_model(p: &TryParams) -> AiResult {
    let nothing = |runtime, model| AiResult::Tried {
        runtime,
        model,
        output: None,
        finite: false,
        repeatable: false,
        drift: None,
        elapsed_us: 0,
    };
    let library = Path::new(&p.runtime.path.0);
    let runtime = match checked(library, &p.runtime.sha256.0) {
        // Le fichier reste ouvert jusqu'à son chargement : c'est bien lui qui est chargé.
        Ok(_held) => open_runtime(library),
        Err(state) => return nothing(state, LoadState::Missing),
    };
    let Some(runtime) = runtime else {
        return nothing(LoadState::Failed, LoadState::Missing);
    };
    let file = Path::new(&p.folder.0).join(p.path.as_str());
    let session = match checked(&file, &p.sha256.0) {
        Ok((_, bytes)) => open_model(&runtime, &bytes, p.threads),
        Err(state) => return nothing(LoadState::Ready, state),
    };
    let model = loaded(session.is_some());
    let Some(mut session) = session else {
        return nothing(LoadState::Ready, model);
    };
    let side = p.side as usize;
    let input = picture(side);
    let first = calm(|| pass(&mut session, side, &input));
    let started = Instant::now();
    let second = calm(|| pass(&mut session, side, &input));
    let elapsed_us = started.elapsed().as_micros() as u64;
    let (Some(first), Some(second)) = (first, second) else {
        return nothing(LoadState::Ready, model);
    };
    let finite = first.values.iter().all(|v| v.is_finite());
    AiResult::Tried {
        runtime: LoadState::Ready,
        model,
        output: Some(PixelSize {
            width: first.width as u32,
            height: first.height as u32,
        }),
        finite,
        repeatable: finite && first.values == second.values,
        drift: finite.then(|| drift(&input, side, &first)),
        elapsed_us,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_picture_has_no_drift_and_swapped_colours_do() {
        let input = picture(32);
        assert!(input.iter().all(|v| (0.0..=1.0).contains(v)));
        let seen = |values: Vec<f32>, times: usize| Seen {
            width: 32 * times,
            height: 32 * times,
            values,
        };
        assert_eq!(drift(&input, 32, &seen(input.clone(), 1)), 0.0);
        let double: Vec<f32> = (0..64 * 64 * 3)
            .map(|n| input[n / 4096 * 1024 + n / 64 % 64 / 2 * 32 + n % 64 / 2])
            .collect();
        assert_eq!(drift(&input, 32, &seen(double, 2)), 0.0);
        let swapped = [&input[2048..], &input[1024..2048], &input[..1024]].concat();
        assert!(drift(&input, 32, &seen(swapped, 1)) > 0.12);
    }
}
