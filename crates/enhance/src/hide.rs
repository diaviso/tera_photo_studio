//! Ce que le modèle voit à la place des personnes : une couleur douce tirée du décor qui les
//! entoure, jamais une version floue d'elles (doc 05, étape 3).

use rayon::prelude::*;
use tp_image_core::mask::sample;
use tp_image_core::raster::{Info, Rows};
use tp_image_core::tone::Rgb;
use tp_image_core::{Error, Progress, Result};

/// Grand côté de la carte du décor.
const EDGE: u32 = 512;
/// Un pixel plus transparent que cela ne montre pas sa couleur.
const SEEN: f32 = 1.0 / 255.0;

/// Carte réduite du décor, où les trous sont comblés par ce qui les borde.
struct Backdrop {
    /// Chaque couleur à part, pour l'interpoler.
    planes: [Vec<f32>; 3],
    width: usize,
    height: usize,
}

/// Couleur et poids de chaque cellule.
type Sums = Vec<([f64; 3], f64)>;

impl Backdrop {
    fn new(sums: Sums, width: usize) -> Self {
        let height = sums.len() / width;
        let filled = fill(sums, width);
        let plane = |c: usize| filled.iter().map(|p| p[c]).collect();
        Self {
            planes: [plane(0), plane(1), plane(2)],
            width,
            height,
        }
    }

    fn at(&self, x: f32, y: f32) -> Rgb {
        std::array::from_fn(|c| sample(&self.planes[c], self.width, self.height, x, y))
    }
}

/// Moyenne de chaque cellule ; une cellule vide prend celle de la carte deux fois plus petite,
/// comblée de la même façon. Une carte entièrement vide devient un gris moyen.
fn fill(sums: Sums, width: usize) -> Vec<Rgb> {
    let height = sums.len() / width;
    let mean = |(c, n): &([f64; 3], f64)| c.map(|v| (v / n) as f32);
    if sums.iter().all(|s| s.1 > 0.0) {
        return sums.iter().map(mean).collect();
    }
    if sums.len() == 1 {
        return vec![[0.2; 3]];
    }
    let (w, h) = (width.div_ceil(2), height.div_ceil(2));
    let mut half: Sums = vec![([0.0; 3], 0.0); w * h];
    for (i, (c, n)) in sums.iter().enumerate() {
        let to = &mut half[i / width / 2 * w + i % width / 2];
        // Chaque cellule remplie compte autant : une cellule entamée ne pèse pas moins.
        if *n > 0.0 {
            (0..3).for_each(|k| to.0[k] += c[k] / n);
            to.1 += 1.0;
        }
    }
    let small = fill(half, w);
    let planes: [Vec<f32>; 3] = std::array::from_fn(|c| small.iter().map(|p| p[c]).collect());
    let one = |(i, s): (usize, &([f64; 3], f64))| {
        if s.1 > 0.0 {
            return mean(s);
        }
        let x = ((i % width) as f32 + 0.5) / 2.0 / w as f32;
        let y = ((i / width) as f32 + 0.5) / 2.0 / h as f32;
        std::array::from_fn(|c| sample(&planes[c], w, h, x, y))
    };
    sums.iter().enumerate().map(one).collect()
}

/// Rend `source` en trois couleurs, sans ce que `hidden` désigne ni ce qui est transparent.
/// `sink` reçoit les lignes dans l'ordre. L'image est lue deux fois.
pub fn hide(
    source: &mut dyn Rows,
    hidden: &(dyn Fn(u32, u32) -> bool + Sync),
    progress: Progress<'_>,
    sink: &mut dyn FnMut(&[f32]) -> Result<()>,
) -> Result<()> {
    let info = source.info();
    let (row, n) = (info.row_len(), info.channels as usize);
    let step = info.width.max(info.height).div_ceil(EDGE);
    let (w, h) = (info.width.div_ceil(step), info.height.div_ceil(step));
    let gone = |p: &[f32], x: u32, y: u32| p.get(3).is_some_and(|a| *a < SEEN) || hidden(x, y);
    let mut sums: Sums = Vec::with_capacity(w as usize * h as usize);
    let total = info.height * 2;
    let mut rows = Vec::new();
    for top in (0..info.height).step_by(step as usize) {
        if !progress(top, total) {
            return Err(Error::Cancelled);
        }
        rows.resize(step.min(info.height - top) as usize * row, 0.0);
        source.read(top, &mut rows)?;
        let cell = |i: u32| {
            let mut sum = ([0.0f64; 3], 0.0f64);
            for (line, y) in rows.chunks_exact(row).zip(top..) {
                for x in i * step..((i + 1) * step).min(info.width) {
                    let p = &line[x as usize * n..][..n];
                    if !gone(p, x, y) {
                        (0..3).for_each(|c| sum.0[c] += f64::from(p[c]));
                        sum.1 += 1.0;
                    }
                }
            }
            sum
        };
        sums.par_extend((0..w).into_par_iter().map(cell));
    }
    let backdrop = Backdrop::new(sums, w as usize);
    // Une cellule entamée au bord compte pour une entière.
    let (wide, high) = ((w * step) as f32, (h * step) as f32);

    let band = ((8 << 20) / row).clamp(1, 256) as u32;
    let mut out = Vec::new();
    for top in (0..info.height).step_by(band as usize) {
        if !progress(info.height + top, total) {
            return Err(Error::Cancelled);
        }
        let count = band.min(info.height - top) as usize;
        rows.resize(count * row, 0.0);
        out.resize(count * info.width as usize * 3, 0.0f32);
        source.read(top, &mut rows)?;
        out.par_chunks_exact_mut(info.width as usize * 3)
            .zip(rows.par_chunks_exact(row))
            .zip(top..top + count as u32)
            .for_each(|((out, line), y)| {
                let pixels = out.as_chunks_mut::<3>().0.iter_mut();
                for ((o, p), x) in pixels.zip(line.chunks_exact(n)).zip(0..) {
                    *o = if gone(p, x, y) {
                        backdrop.at((x as f32 + 0.5) / wide, (y as f32 + 0.5) / high)
                    } else {
                        [p[0], p[1], p[2]]
                    };
                }
            });
        sink(&out)?;
    }
    progress(total, total);
    Ok(())
}

/// Forme de ce que [`hide`] écrit.
pub fn shape(from: Info) -> Result<Info> {
    Info::new(from.width, from.height, 3, from.space)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tp_image_core::raster::{Memory, Space};

    /// Décor bleu à gauche, vert à droite, avec un carré au milieu de la couleur `inside`.
    fn hidden(inside: Rgb, channels: u32) -> Vec<f32> {
        let (w, h) = (1300u32, 900u32);
        let zone = |x: u32, y: u32| (400..900).contains(&x) && (200..700).contains(&y);
        let mut samples = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let around = if x < 650 {
                    [0.1, 0.2, 0.6]
                } else {
                    [0.1, 0.6, 0.2]
                };
                samples.extend(if zone(x, y) { inside } else { around });
                if channels == 4 {
                    samples.push(if zone(x, y) { 0.0 } else { 1.0 });
                }
            }
        }
        let info = Info::new(w, h, channels, Space::LinearSrgb).unwrap();
        let mut source = Memory { info, samples };
        let mut out = Vec::new();
        let seen = |x, y| channels == 3 && zone(x, y);
        hide(&mut source, &seen, &mut |_, _| true, &mut |rows| {
            out.extend_from_slice(rows);
            Ok(())
        })
        .unwrap();
        out
    }

    #[test]
    fn nothing_of_a_person_reaches_the_model() {
        let (a, b) = (hidden([0.9, 0.5, 0.4], 3), hidden([0.0, 0.0, 9.0], 3));
        assert_eq!(a.len(), 1300 * 900 * 3);
        assert_eq!(a, b, "ce qui est caché ne change rien");
        // La couleur du trou vient de ses bords : entre les deux côtés du décor.
        let at = |x: usize, y: usize| &a[(y * 1300 + x) * 3..][..3];
        assert_eq!(at(10, 10), [0.1, 0.2, 0.6]);
        for (x, y) in [(401, 450), (650, 450), (898, 699)] {
            let p = at(x, y);
            assert!((p[0] - 0.1).abs() < 1e-5, "{p:?}");
            assert!((p[1] + p[2] - 0.8).abs() < 1e-5, "{p:?}");
        }
    }

    #[test]
    fn transparent_pixels_are_hidden_too() {
        assert_eq!(hidden([0.9, 0.5, 0.4], 4), hidden([0.9, 0.5, 0.4], 3));
    }

    #[test]
    fn a_photo_that_is_all_hidden_becomes_grey() {
        let info = Info::new(7, 5, 3, Space::LinearSrgb).unwrap();
        let samples = vec![0.9; 105];
        let mut source = Memory { info, samples };
        let mut out = Vec::new();
        hide(&mut source, &|_, _| true, &mut |_, _| true, &mut |r| {
            out.extend_from_slice(r);
            Ok(())
        })
        .unwrap();
        assert!(out.iter().all(|v| (v - 0.2).abs() < 1e-6));
    }
}
