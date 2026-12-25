//! Second regard sur un visage douteux : redressé sous huit angles et cadré de trois façons.
//!
//! Un vrai visage, même penché ou petit, est revu sous plusieurs vues. Un feuillage, une
//! étiquette ou un reflet ne ressemblait à un visage que par hasard, sous une seule.
//! Ce regard ne sert qu'à compter : ce qu'il écarte reste dans le masque.

use std::f64::consts::FRAC_PI_4;

use rayon::prelude::*;

use crate::faces::{Abnormal, FaceDetector, Tensor};
use crate::found::Found;
use crate::picture::{Feed, Picture};

/// Vues d'un visage.
pub const LOOKS: usize = SHARES.len() * TURNS;
/// Vues qui suffisent à le garder.
const ENOUGH: usize = 3;
/// Une seule vue aussi sûre suffit.
const SURE: f64 = 0.7;
/// Confiance à partir de laquelle une vue le revoit.
const AGAIN: f64 = 0.5;

/// Au-dessous, en pixels, un visage a trop peu de détails pour être revu souvent : une vue
/// suffit, s'il était déjà vu avec la confiance [`AGAIN`].
const TINY: f64 = 12.0;

/// Part de la vue occupée par le visage.
const SHARES: [f64; 3] = [0.2, 0.33, 0.5];
const TURNS: usize = 8;
const SIDE: u32 = 192;
/// Carré qui contient la vue sous tous les angles : 192 × √2, et de quoi interpoler.
const WIDE: u32 = 288;

fn view(square: &[f32], turn: usize) -> Vec<u8> {
    let (sin, cos) = (turn as f64 * FRAC_PI_4).sin_cos();
    let (middle, center) = (f64::from(SIDE - 1) / 2.0, f64::from(WIDE - 1) / 2.0);
    let last = f64::from(WIDE - 2);
    let mut rgb = Vec::with_capacity((SIDE * SIDE * 3) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (u, v) = (f64::from(x) - middle, f64::from(y) - middle);
            let a = (u * cos - v * sin + center).clamp(0.0, last);
            let b = (u * sin + v * cos + center).clamp(0.0, last);
            let (i, j) = (a as usize, b as usize);
            let (p, q) = (a.fract() as f32, b.fract() as f32);
            for c in 0..3 {
                let at = |i: usize, j: usize| square[(j * WIDE as usize + i) * 3 + c];
                let above = at(i, j) * (1.0 - p) + at(i + 1, j) * p;
                let below = at(i, j + 1) * (1.0 - p) + at(i + 1, j + 1) * p;
                rgb.push((above * (1.0 - q) + below * q + 0.5) as u8);
            }
        }
    }
    rgb
}

/// Les [`LOOKS`] vues de ce visage, prêtes pour ce détecteur.
pub fn inputs(d: &dyn FaceDetector, photo: &Picture, face: &Found) -> Vec<Tensor> {
    let (width, height) = (f64::from(photo.size().0), f64::from(photo.size().1));
    let long = (face.width * width).max(face.height * height);
    let [cx, cy] = face.center();
    let how = Feed {
        planes: false,
        bgr: false,
        signed: false,
        edge: 0,
    };
    let squares = SHARES.map(|share| {
        let side = long / share * f64::from(WIDE) / f64::from(SIDE);
        let from = [
            cx * width - side / 2.0,
            cy * height - side / 2.0,
            side,
            side,
        ];
        let square = photo.sampled(from, WIDE, WIDE);
        square.feed(square.whole(), WIDE, WIDE, how)
    });
    (0..LOOKS)
        .into_par_iter()
        .filter_map(|i| Picture::new(SIDE, SIDE, view(&squares[i / TURNS], i % TURNS)).ok())
        .map(|p| d.input(&p, p.whole()))
        .collect()
}

/// Meilleure confiance d'un visage revu au milieu de la vue `look`, à la taille attendue.
pub fn read(d: &dyn FaceDetector, look: usize, outputs: &[Tensor]) -> Result<f64, Abnormal> {
    let share = SHARES[look / TURNS % SHARES.len()];
    let size = (SIDE, SIDE);
    let whole = crate::picture::Window {
        x: 0,
        y: 0,
        width: SIDE,
        height: SIDE,
    };
    let middle = |f: &Found| {
        let [x, y] = f.center();
        let ratio = f.width.max(f.height) / share;
        (x - 0.5).hypot(y - 0.5) < 0.4 * share && (0.5..=2.0).contains(&ratio)
    };
    let found = d.read(size, whole, outputs)?;
    Ok(found
        .iter()
        .filter(|f| middle(f))
        .map(|f| f.score)
        .fold(0.0, f64::max))
}

/// Ces vues confirment-elles que `face`, de `side` pixels à l'échelle la plus fine, peut être
/// un visage ? Une vue manquante aussi.
pub fn holds(face: &Found, side: f64, scores: &[f64]) -> bool {
    let tiny = side < TINY && face.score >= AGAIN;
    let enough = if tiny { 1 } else { ENOUGH };
    scores.len() < LOOKS
        || scores.iter().any(|s| *s >= SURE)
        || scores.iter().filter(|s| **s >= AGAIN).count() >= enough
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_doubt_stays_unless_every_view_was_read() {
        let with = |n: usize, score: f64| {
            let mut all = vec![0.0; LOOKS];
            all[..n].fill(score);
            all
        };
        let face = |score| Found::new(0.1, 0.1, 0.1, 0.1, score).unwrap();
        let holds = |scores: &[f64]| super::holds(&face(0.6), 40.0, scores);
        assert!(!holds(&with(0, 0.0)));
        assert!(!holds(&with(2, 0.69)));
        assert!(holds(&with(1, 0.7)));
        assert!(holds(&with(3, 0.5)));
        assert!(!holds(&with(LOOKS, 0.49)));
        assert!(holds(&with(0, 0.0)[1..]));
        assert!(holds(&[]));
        // Minuscule : une vue, s'il était déjà assez sûr.
        assert!(super::holds(&face(0.5), 11.0, &with(1, 0.5)));
        assert!(!super::holds(&face(0.5), 11.0, &with(0, 0.0)));
        assert!(!super::holds(&face(0.49), 11.0, &with(1, 0.5)));
        assert!(!super::holds(&face(0.6), 12.0, &with(1, 0.5)));
    }

    #[test]
    fn views_turn_around_the_middle() {
        // Un point clair à droite du milieu : le tour l'amène en haut, à gauche, en bas.
        let mut square = vec![0.0f32; (WIDE * WIDE * 3) as usize];
        for y in 140..148 {
            for x in 200..208 {
                let i = (y * WIDE as usize + x) * 3;
                square[i..i + 3].fill(200.0);
            }
        }
        let place = |turn| {
            let rgb = view(&square, turn);
            let at = rgb.iter().step_by(3).position(|v| *v > 150).unwrap();
            (at % SIDE as usize, at / SIDE as usize)
        };
        let near = |(x, y): (usize, usize), u: usize, v: usize| {
            assert!(x.abs_diff(u) <= 8 && y.abs_diff(v) <= 8, "{x}, {y}");
        };
        near(place(0), 156, 96);
        near(place(2), 96, 36);
        near(place(4), 36, 96);
        near(place(6), 96, 156);
    }
}
