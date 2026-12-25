//! Contrôle de chaque image avant qu'elle ne sorte de l'application (doc 05).
//!
//! Cette bibliothèque tourne dans le cœur, pas dans le worker qui a produit
//! l'image. Elle ne lit que le format interne et refait elle-même les calculs.
//!
//! Aucune IA ne touche une photo et aucun détecteur ne cherche de personne : tout
//! pixel est donc protégé. Le résultat doit être exactement la photo développée
//! selon sa recette, puis agrandie par la méthode classique. Les bornes de la
//! recette sont contrôlées par le cœur (doc 19).

use rayon::prelude::*;
use tp_image_core::color::Output;
use tp_image_core::raster::{Rows, Space};
use tp_image_core::resample::{Plan, Scratch};
use tp_image_core::{Error, Progress, Result};

/// Version des règles ci-dessous. Change avec elles.
pub const POLICY: &str = "classic-full-2";

/// Écart admis pour un JPEG relu, sur 255 : moyenne de chaque carré de 8 × 8
/// pixels, et écart quadratique de toute l'image. Mesuré sur 26 photos et quatre
/// images de synthèse volontairement difficiles : 10,1 en qualité 60, 5,6 en
/// qualité 80, 2,3 en qualité 95. Les limites laissent une marge d'un quart.
fn jpeg_limit(quality: u32) -> f32 {
    let q = quality.clamp(60, 95) as f32;
    if q < 80.0 {
        12.5 - (q - 60.0) * 0.275
    } else {
        7.0 - (q - 80.0) * 0.27
    }
}

/// Qualité minimale proposée : en dessous, le contrôle ne dirait plus rien d'utile.
pub const MIN_JPEG_QUALITY: u32 = 60;
const BLOCK: usize = 8;

/// Raison d'un refus : clé d'un texte de l'interface. `None` : l'image passe.
pub type Refusal = Option<&'static str>;

/// Refait tout l'agrandissement depuis `base`, la photo développée par le cœur, et exige l'égalité exacte.
pub fn check_master(
    base: &mut dyn Rows,
    master: &mut dyn Rows,
    progress: Progress<'_>,
) -> Result<Refusal> {
    let to = master.info();
    if base.info().space != Space::LinearSrgb || to.space != Space::LinearSrgb {
        return Ok(Some("guard.wrong_space"));
    }
    let plan = Plan::new(base.info(), to.width, to.height)?;
    if plan.to != to {
        return Ok(Some("guard.wrong_shape"));
    }
    let row = to.row_len();
    let (mut scratch, mut expected, mut found) = (Scratch::default(), Vec::new(), Vec::new());
    let mut y = 0;
    while y < to.height {
        if !progress(y, to.height) {
            return Err(Error::Cancelled);
        }
        let end = (y + plan.band()).min(to.height);
        let len = (end - y) as usize * row;
        expected.resize(len, 0.0);
        found.resize(len, 0.0);
        plan.rows(base, y..end, &mut scratch, &mut expected)?;
        master.read(y, &mut found)?;
        // Une valeur qui n'est pas un nombre est différente de tout, elle-même comprise.
        let same = expected
            .par_chunks(row)
            .zip(found.par_chunks(row))
            .all(|(a, b)| a == b);
        if !same {
            return Ok(Some("guard.not_classic"));
        }
        y = end;
    }
    progress(to.height, to.height);
    Ok(None)
}

/// Plus grand écart d'un carré, et écart quadratique moyen, sur 255.
#[derive(Clone, Copy, Debug, Default)]
pub struct Drift {
    pub block: f32,
    pub rms: f32,
}

/// Compare le fichier relu à ce que l'image contrôlée doit donner une fois écrite.
pub fn measure(
    master: &mut dyn Rows,
    file: &mut dyn Rows,
    out: Output,
    progress: Progress<'_>,
) -> Result<Option<Drift>> {
    let (from, to) = (master.info(), file.info());
    let same_shape = (from.width, from.height) == (to.width, to.height)
        && to.channels as usize == out.channels();
    if !same_shape || from.space != Space::LinearSrgb || to.space != Space::Encoded {
        return Ok(None);
    }
    let (row, wide) = (from.row_len(), to.row_len());
    let band = ((16 << 20) / (row * BLOCK)).clamp(1, 64) * BLOCK;
    let (mut a, mut b) = (Vec::new(), Vec::new());
    let (mut worst, mut squares) = (0.0f32, 0.0f64);
    let mut y = 0;
    while y < from.height {
        if !progress(y, from.height) {
            return Err(Error::Cancelled);
        }
        let rows = band.min((from.height - y) as usize);
        a.resize(rows * row, 0.0);
        b.resize(rows * wide, 0.0);
        master.read(y, &mut a)?;
        file.read(y, &mut b)?;
        let strips = a.par_chunks(row * BLOCK).zip(b.par_chunks(wide * BLOCK));
        let strip = |(a, b): (&[f32], &[f32])| {
            strip_drift(a, b, from.channels as usize, out, from.width as usize)
        };
        let (w, s) = strips
            .map(strip)
            .reduce(|| (0.0, 0.0), |x, y| (x.0.max(y.0), x.1 + y.1));
        worst = worst.max(w);
        squares += s;
        y += rows as u32;
    }
    progress(from.height, from.height);
    let count = to.pixels() * u64::from(to.channels);
    Ok(Some(Drift {
        block: worst,
        rms: (squares / count as f64).sqrt() as f32,
    }))
}

/// Pire carré d'une bande de huit lignes, et somme des carrés des écarts.
fn strip_drift(a: &[f32], b: &[f32], from: usize, out: Output, width: usize) -> (f32, f64) {
    let (n, max) = (out.channels(), out.max());
    let blocks = width.div_ceil(BLOCK);
    let mut sums = vec![0.0f32; blocks * n];
    let mut counts = vec![0.0f32; blocks];
    let mut squares = 0.0f64;
    for (a, b) in a.chunks(width * from).zip(b.chunks(width * n)) {
        for (x, (p, q)) in a.chunks_exact(from).zip(b.chunks_exact(n)).enumerate() {
            let want = out.quantize(p);
            counts[x / BLOCK] += 1.0;
            for c in 0..n {
                let gap = ((q[c] * max).round() - f32::from(want[c])) * 255.0 / max;
                sums[x / BLOCK * n + c] += gap;
                squares += f64::from(gap) * f64::from(gap);
            }
        }
    }
    let means = sums.iter().zip(0..).map(|(s, i)| (s / counts[i / n]).abs());
    (means.fold(0.0, f32::max), squares)
}

/// `quality` : celle du JPEG. `None` pour un PNG, qui doit être identique.
pub fn check_file(
    master: &mut dyn Rows,
    file: &mut dyn Rows,
    out: Output,
    quality: Option<u32>,
    progress: Progress<'_>,
) -> Result<Refusal> {
    let Some(drift) = measure(master, file, out, progress)? else {
        return Ok(Some("guard.wrong_shape"));
    };
    // Écrit ainsi, un écart qui n'est pas un nombre est refusé.
    let limit = quality.map_or(0.0, jpeg_limit);
    let close = drift.block <= limit && drift.rms <= limit;
    Ok(if close {
        None
    } else {
        Some("guard.file_differs")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tp_image_core::color::{Gamut, decode};
    use tp_image_core::raster::{Info, Memory};

    fn photo() -> Memory {
        let value = |i: u32| decode(((i * 37) % 200 + 20) as f32 / 255.0);
        Memory {
            info: Info::new(40, 24, 3, Space::LinearSrgb).unwrap(),
            samples: (0..40 * 24 * 3).map(value).collect(),
        }
    }

    fn enlarged(base: &mut Memory) -> Memory {
        let plan = Plan::new(base.info, 80, 48).unwrap();
        let mut samples = Vec::new();
        plan.run(base, &mut |_, _| true, &mut |_, r| {
            samples.extend_from_slice(r);
            Ok(())
        })
        .unwrap();
        Memory {
            info: plan.to,
            samples,
        }
    }

    const PNG: Output = Output {
        gamut: Gamut::Srgb,
        sixteen_bits: false,
        alpha: false,
    };

    fn written(master: &Memory) -> Memory {
        let mut info = master.info;
        info.space = Space::Encoded;
        let pixels = master.samples.chunks(3);
        let samples = pixels.flat_map(|p| PNG.quantize(p).into_iter().take(3));
        Memory {
            info,
            samples: samples.map(|v| f32::from(v) / 255.0).collect(),
        }
    }

    #[test]
    fn an_honest_enlargement_passes_and_one_changed_value_does_not() {
        let mut base = photo();
        let mut master = enlarged(&mut base);
        let mut check = |m: &mut Memory| check_master(&mut base, m, &mut |_, _| true).unwrap();
        assert_eq!(check(&mut master), None);
        for changed in [1e-6, f32::NAN, f32::INFINITY] {
            let before = master.samples[5000];
            master.samples[5000] += changed;
            assert_eq!(check(&mut master), Some("guard.not_classic"));
            master.samples[5000] = before;
        }
        master.info.space = Space::Encoded;
        assert_eq!(check(&mut master), Some("guard.wrong_space"));
    }

    #[test]
    fn a_lossless_file_must_be_identical() {
        let mut master = enlarged(&mut photo());
        let mut file = written(&master);
        let mut check = |f: &mut Memory, quality| {
            check_file(&mut master, f, PNG, quality, &mut |_, _| true).unwrap()
        };
        assert_eq!(check(&mut file, None), None);
        file.samples[77] += 1.0 / 255.0;
        assert_eq!(check(&mut file, None), Some("guard.file_differs"));
        assert_eq!(check(&mut file, Some(95)), None);
        // Un carré de 8 × 8 repeint : l'image entière bouge peu, le carré beaucoup.
        for y in 16..24 {
            for x in 32..40 {
                for c in 0..3 {
                    file.samples[(y * 80 + x) * 3 + c] = 1.0;
                }
            }
        }
        assert_eq!(check(&mut file, Some(95)), Some("guard.file_differs"));
        file.info.height -= 1;
        assert_eq!(check(&mut file, Some(95)), Some("guard.wrong_shape"));
    }
}
