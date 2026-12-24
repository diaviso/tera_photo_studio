//! Changement de taille classique, sans aucun détail inventé.
//!
//! Agrandir : Lanczos 3 dans l'espace perçu (courbe sRGB), dépassements limités à
//! un quart de l'écart entre les deux pixels voisins. Mesuré en P1 sur 14 photos :
//! 1,2 dB de mieux qu'en lumière linéaire, où les halos étaient très visibles.
//! Réduire : moyenne exacte, en lumière linéaire.

use std::ops::Range;

use rayon::prelude::*;

use crate::color::{decode, encode};
use crate::raster::{Info, Rows, Writer};
use crate::{Error, Progress, Result};

/// Part de l'écart local qu'un halo peut atteindre.
const OVERSHOOT: f32 = 0.25;
/// Taille visée d'une bande de sortie, en valeurs.
const BAND_SAMPLES: usize = 16 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kernel {
    Identity,
    Lanczos3Clamped,
    Area,
}

/// Pour chaque position de sortie, les positions d'entrée et leurs poids.
struct Axis {
    taps: usize,
    index: Vec<u32>,
    weight: Vec<f32>,
}

impl Axis {
    fn lanczos(from: u32, to: u32) -> Self {
        let sinc = |x: f64| {
            let p = x * std::f64::consts::PI;
            if x == 0.0 { 1.0 } else { p.sin() / p }
        };
        let last = i64::from(from) - 1;
        let mut axis = Self::with_taps(6, to);
        for i in 0..to {
            let center = (f64::from(i) + 0.5) * f64::from(from) / f64::from(to) - 0.5;
            let base = center.floor();
            let weights: [f64; 6] = std::array::from_fn(|t| {
                let x = center - (base + t as f64 - 2.0);
                if x.abs() < 3.0 {
                    sinc(x) * sinc(x / 3.0)
                } else {
                    0.0
                }
            });
            let sum: f64 = weights.iter().sum();
            for (t, w) in weights.iter().enumerate() {
                let at = (base as i64 + t as i64 - 2).clamp(0, last);
                axis.index.push(at as u32);
                axis.weight.push((w / sum) as f32);
            }
        }
        axis
    }

    fn area(from: u32, to: u32) -> Self {
        let step = f64::from(from) / f64::from(to);
        let taps = step.ceil() as usize + 1;
        let mut axis = Self::with_taps(taps, to);
        for i in 0..to {
            let (start, end) = (f64::from(i) * step, f64::from(i + 1) * step);
            let first = start.floor() as u32;
            for t in 0..taps as u32 {
                let at = f64::from(first + t);
                let part = (end.min(at + 1.0) - start.max(at)).max(0.0);
                axis.index.push((first + t).min(from - 1));
                axis.weight.push((part / step) as f32);
            }
        }
        axis
    }

    fn with_taps(taps: usize, to: u32) -> Self {
        let n = taps * to as usize;
        Self {
            taps,
            index: Vec::with_capacity(n),
            weight: Vec::with_capacity(n),
        }
    }

    fn at(&self, i: usize) -> (&[u32], &[f32]) {
        let r = i * self.taps..(i + 1) * self.taps;
        (&self.index[r.clone()], &self.weight[r])
    }
}

pub struct Plan {
    pub from: Info,
    pub to: Info,
    pub kernel: Kernel,
    x: Axis,
    y: Axis,
}

/// Mémoire de travail réutilisée d'une bande à l'autre.
#[derive(Default)]
pub struct Scratch {
    rows: Vec<f32>,
    wide: Vec<f32>,
}

impl Plan {
    pub fn new(from: Info, width: u32, height: u32) -> Result<Self> {
        let to = Info::new(width, height, from.channels, from.space)?;
        let kernel = if (width, height) == (from.width, from.height) {
            Kernel::Identity
        } else if width >= from.width && height >= from.height {
            Kernel::Lanczos3Clamped
        } else if width <= from.width && height <= from.height {
            Kernel::Area
        } else {
            return Err(Error::Invalid("agrandir et réduire à la fois"));
        };
        let axis = match kernel {
            Kernel::Lanczos3Clamped => Axis::lanczos,
            _ => Axis::area,
        };
        Ok(Self {
            from,
            to,
            kernel,
            x: axis(from.width, width),
            y: axis(from.height, height),
        })
    }

    /// Lignes de sortie calculées à la fois.
    pub fn band(&self) -> u32 {
        (BAND_SAMPLES / self.to.row_len()).clamp(1, 512) as u32
    }

    /// Calcule les lignes `ys` de l'image de sortie.
    pub fn rows(
        &self,
        source: &mut dyn Rows,
        ys: Range<u32>,
        scratch: &mut Scratch,
        out: &mut [f32],
    ) -> Result<()> {
        let (row_in, row_out) = (self.from.row_len(), self.to.row_len());
        if ys.end > self.to.height || out.len() != ys.len() * row_out {
            return Err(Error::Invalid("lignes hors de l'image"));
        }
        if self.kernel == Kernel::Identity {
            return source.read(ys.start, out);
        }
        let used = &self.y.index[ys.start as usize * self.y.taps..ys.end as usize * self.y.taps];
        let first = used.iter().copied().min().unwrap_or(0);
        let last = used.iter().copied().max().unwrap_or(0);
        let count = (last - first + 1) as usize;
        scratch.rows.resize(count * row_in, 0.0);
        scratch.wide.resize(count * row_out, 0.0);
        let rows = &mut scratch.rows[..count * row_in];
        let wide = &mut scratch.wide[..count * row_out];
        source.read(first, rows)?;

        let (perceptual, channels) = (
            self.kernel == Kernel::Lanczos3Clamped,
            self.from.channels as usize,
        );
        rows.par_chunks_exact_mut(row_in)
            .zip(wide.par_chunks_exact_mut(row_out))
            .for_each(|(row, wide)| {
                enter(row, channels, perceptual);
                if channels == 4 {
                    self.across::<4>(row, wide);
                } else {
                    self.across::<3>(row, wide);
                }
            });
        let wide = &*wide;
        out.par_chunks_exact_mut(row_out)
            .enumerate()
            .for_each(|(i, out)| {
                let (index, weight) = self.y.at(ys.start as usize + i);
                let line = |at: u32| {
                    let at = (at - first) as usize * row_out;
                    &wide[at..at + row_out]
                };
                out.fill(0.0);
                for (&at, &w) in index.iter().zip(weight) {
                    if w != 0.0 {
                        for (o, v) in out.iter_mut().zip(line(at)) {
                            *o += v * w;
                        }
                    }
                }
                if perceptual {
                    for ((o, a), b) in out.iter_mut().zip(line(index[2])).zip(line(index[3])) {
                        *o = limit(*o, *a, *b);
                    }
                }
                leave(out, channels, perceptual);
            });
        Ok(())
    }

    fn across<const C: usize>(&self, row: &[f32], out: &mut [f32]) {
        let (pixels, _) = row.as_chunks::<C>();
        let (outs, _) = out.as_chunks_mut::<C>();
        for (i, o) in outs.iter_mut().enumerate() {
            let (index, weight) = self.x.at(i);
            let mut sum = [0.0f32; C];
            for (&at, &w) in index.iter().zip(weight) {
                let p = &pixels[at as usize];
                for c in 0..C {
                    sum[c] += p[c] * w;
                }
            }
            if self.kernel == Kernel::Lanczos3Clamped {
                let (a, b) = (&pixels[index[2] as usize], &pixels[index[3] as usize]);
                for c in 0..C {
                    sum[c] = limit(sum[c], a[c], b[c]);
                }
            }
            *o = sum;
        }
    }

    /// Calcule toute l'image, bande par bande.
    pub fn run(
        &self,
        source: &mut dyn Rows,
        progress: Progress<'_>,
        sink: &mut dyn FnMut(u32, &[f32]) -> Result<()>,
    ) -> Result<()> {
        let mut scratch = Scratch::default();
        let mut out = vec![0.0; self.band() as usize * self.to.row_len()];
        let mut y = 0;
        while y < self.to.height {
            if !progress(y, self.to.height) {
                return Err(Error::Cancelled);
            }
            let end = (y + self.band()).min(self.to.height);
            let out = &mut out[..(end - y) as usize * self.to.row_len()];
            self.rows(source, y..end, &mut scratch, out)?;
            sink(y, out)?;
            y = end;
        }
        progress(self.to.height, self.to.height);
        Ok(())
    }

    pub fn write(
        &self,
        source: &mut dyn Rows,
        mut writer: Writer,
        progress: Progress<'_>,
    ) -> Result<String> {
        self.run(source, progress, &mut |_, rows| writer.write(rows))?;
        writer.finish()
    }
}

fn limit(v: f32, a: f32, b: f32) -> f32 {
    let (lo, hi) = (a.min(b), a.max(b));
    let margin = (hi - lo) * OVERSHOOT;
    v.max(lo - margin).min(hi + margin)
}

/// Vers le domaine de calcul : courbe perçue si besoin, puis couleur × opacité.
fn enter(row: &mut [f32], channels: usize, perceptual: bool) {
    for p in row.chunks_exact_mut(channels) {
        let (color, alpha) = p.split_at_mut(3);
        if perceptual {
            for v in color.iter_mut() {
                *v = encode(*v);
            }
        }
        if let [a] = alpha {
            for v in color.iter_mut() {
                *v *= *a;
            }
        }
    }
}

fn leave(row: &mut [f32], channels: usize, perceptual: bool) {
    for p in row.chunks_exact_mut(channels) {
        let (color, alpha) = p.split_at_mut(3);
        if let [a] = alpha {
            *a = a.clamp(0.0, 1.0);
            for v in color.iter_mut() {
                *v = if *a > 1e-6 { *v / *a } else { 0.0 };
            }
        }
        if perceptual {
            for v in color.iter_mut() {
                *v = decode(*v);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::{Memory, Space};

    fn image(w: u32, h: u32, channels: u32, f: impl Fn(u32, u32, u32) -> f32) -> Memory {
        let mut samples = Vec::new();
        for y in 0..h {
            for x in 0..w {
                samples.extend((0..channels).map(|c| f(x, y, c)));
            }
        }
        Memory {
            info: Info::new(w, h, channels, Space::LinearSrgb).unwrap(),
            samples,
        }
    }

    fn run(source: &mut Memory, w: u32, h: u32) -> Vec<f32> {
        let plan = Plan::new(source.info, w, h).unwrap();
        let mut out = Vec::new();
        plan.run(source, &mut |_, _| true, &mut |_, r| {
            out.extend_from_slice(r);
            Ok(())
        })
        .unwrap();
        out
    }

    #[test]
    fn same_size_is_bit_exact() {
        let mut a = image(7, 5, 3, |x, y, c| (x * 31 + y * 7 + c) as f32 / 211.0 - 0.1);
        assert_eq!(run(&mut a, 7, 5), a.samples);
    }

    #[test]
    fn flat_colour_stays_flat_and_edges_do_not_drift() {
        let mut a = image(9, 4, 3, |_, _, c| [0.2, 0.5, 0.9][c as usize]);
        for (w, h) in [(36, 16), (72, 32), (3, 2), (1, 1)] {
            for p in run(&mut a, w, h).chunks(3) {
                for (v, want) in p.iter().zip([0.2, 0.5, 0.9]) {
                    assert!((v - want).abs() < 1e-5, "{v} au lieu de {want}");
                }
            }
        }
    }

    #[test]
    fn halo_never_exceeds_a_quarter_of_the_local_step() {
        let (lo, hi) = (decode(0.3), decode(0.7));
        let mut a = image(16, 16, 3, |x, _, _| if x < 8 { lo } else { hi });
        for v in run(&mut a, 128, 128) {
            let e = encode(v);
            assert!((0.3 - 0.1001..=0.7 + 0.1001).contains(&e), "{e}");
        }
    }

    #[test]
    fn reducing_keeps_the_average_light() {
        let mut a = image(64, 48, 3, |x, y, c| ((x * y + c * 5) % 17) as f32 / 17.0);
        let mean = |v: &[f32]| v.iter().map(|x| f64::from(*x)).sum::<f64>() / v.len() as f64;
        let small = run(&mut a, 10, 7);
        assert!((mean(&small) - mean(&a.samples)).abs() < 1e-5);
    }

    #[test]
    fn hidden_colour_does_not_bleed_from_transparent_pixels() {
        // Rouge opaque à gauche, vert invisible à droite.
        let mut a = image(8, 8, 4, |x, _, c| match (x < 4, c) {
            (true, 0 | 3) | (false, 1) => 1.0,
            _ => 0.0,
        });
        for p in run(&mut a, 32, 32).chunks(4).filter(|p| p[3] > 0.01) {
            assert!(p[1] < 1e-3, "vert visible : {p:?}");
        }
    }

    #[test]
    fn bands_do_not_change_the_result() {
        let mut a = image(20, 30, 3, |x, y, c| {
            ((x * 7 + y * 13 + c) % 23) as f32 / 23.0
        });
        let plan = Plan::new(a.info, 60, 90).unwrap();
        let whole = run(&mut a, 60, 90);
        let mut scratch = Scratch::default();
        for y in 0..90u32 {
            let mut row = vec![0.0; 180];
            plan.rows(&mut a, y..y + 1, &mut scratch, &mut row).unwrap();
            assert_eq!(row, whole[y as usize * 180..][..180], "ligne {y}");
        }
    }

    #[test]
    fn extreme_shapes_and_mixed_directions() {
        let mut thin = image(1, 500, 3, |_, y, _| y as f32 / 500.0);
        assert_eq!(run(&mut thin, 4, 2000).len(), 4 * 2000 * 3);
        assert!(Plan::new(thin.info, 2, 100).is_err());
        assert!(Plan::new(thin.info, 0, 100).is_err());
    }

    #[test]
    fn cancelling_stops_the_work() {
        let mut a = image(4, 4, 3, |_, _, _| 0.5);
        let plan = Plan::new(a.info, 8, 8).unwrap();
        let r = plan.run(&mut a, &mut |_, _| false, &mut |_, _| Ok(()));
        assert!(matches!(r, Err(Error::Cancelled)));
    }
}
