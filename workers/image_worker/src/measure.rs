//! Mesures de tri : netteté, lumière, ressemblance. Du calcul, aucune IA.
//!
//! La photo est d'abord réduite à [`EDGE`] pixels : on juge le flou qui se voit
//! à l'écran, pas celui d'un seul pixel d'un capteur de 48 millions.

use std::f32::consts::PI;
use std::fmt::Write;

use tp_image_core::color::encode;
use tp_image_core::raster::Memory;
use tp_protocol::common::Unit;
use tp_protocol::worker::{MEASURE_VERSION, PhotoMetrics};

/// Grand côté de l'image mesurée.
pub const EDGE: u32 = 1536;
/// Longueur d'un segment où l'on cherche un bord.
const WINDOW: usize = 17;
/// Écart de lumière qui fait un vrai bord, au-dessus du bruit et des dégradés.
const CONTRAST: f32 = 0.12;
/// Bords nécessaires pour juger une direction.
const ENOUGH: usize = 40;

/// Image en lumière perçue, de 0 à 1.
struct Grey {
    width: usize,
    height: usize,
    values: Vec<f32>,
}

fn part(count: usize, all: usize) -> Unit {
    Unit((count as f64 / all.max(1) as f64 * 1000.0).round() / 1000.0)
}

fn unit(v: f32) -> Unit {
    Unit((f64::from(v.clamp(0.0, 1.0)) * 1000.0).round() / 1000.0)
}

pub fn photo(image: &Memory) -> PhotoMetrics {
    let (width, height) = (image.info.width as usize, image.info.height as usize);
    let channels = image.info.channels as usize;
    let pixels = || image.samples.chunks_exact(channels);
    let light = |p: &[f32]| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
    let grey = Grey {
        width,
        height,
        values: pixels().map(|p| encode(light(p)).clamp(0.0, 1.0)).collect(),
    };
    let all = grey.values.len();
    let black = grey.values.iter().filter(|v| **v <= 0.02).count();
    // Brûlé : les trois couleurs au maximum, plus rien à y retrouver.
    let burnt = pixels().filter(|p| p[..3].iter().all(|v| *v >= 0.96));
    let mean = grey.values.iter().sum::<f32>() / all.max(1) as f32;
    let colours = cells(width, height, 4)
        .flat_map(|cell| {
            (0..3).map(move |c| {
                let mut sum = 0.0;
                cell.each(width, |at| sum += image.samples[at * channels + c]);
                encode(sum / cell.len() as f32)
            })
        })
        .fold(String::new(), |mut text, v| {
            let _ = write!(text, "{:02x}", (v.clamp(0.0, 1.0) * 255.0).round() as u8);
            text
        });
    PhotoMetrics {
        version: MEASURE_VERSION,
        sharpness: grey.sharpness().map(unit),
        brightness: unit(mean),
        black: part(black, all),
        white: part(burnt.count(), all),
        fingerprint: format!("{:016x}", grey.fingerprint()),
        colours,
    }
}

/// Zone rectangulaire, jamais vide.
struct Cell {
    x: std::ops::Range<usize>,
    y: std::ops::Range<usize>,
}

impl Cell {
    fn len(&self) -> usize {
        self.x.len() * self.y.len()
    }

    fn each(&self, width: usize, mut run: impl FnMut(usize)) {
        for y in self.y.clone() {
            for x in self.x.clone() {
                run(y * width + x);
            }
        }
    }
}

/// Découpe l'image en `n` × `n` zones, ligne par ligne.
fn cells(width: usize, height: usize, n: usize) -> impl Iterator<Item = Cell> {
    let side = move |i: usize, len: usize| {
        let from = (i * len / n).min(len - 1);
        from..((i + 1) * len / n).clamp(from + 1, len)
    };
    (0..n * n).map(move |i| Cell {
        x: side(i % n, width),
        y: side(i / n, height),
    })
}

impl Grey {
    /// Un bord net change de lumière en un ou deux pixels ; flou, il s'étale. On compare
    /// donc la plus forte pente de chaque segment à l'écart de lumière qu'il contient :
    /// le résultat ne dépend ni du contraste ni du sujet.
    ///
    /// Seuls les bords les plus nets comptent : un portrait au fond flou reste net.
    fn sharpness(&self) -> Option<f32> {
        let rows = self.slopes(self.height, self.width, |line, i| line * self.width + i);
        let columns = self.slopes(self.width, self.height, |line, i| i * self.width + line);
        let best = |mut found: Vec<f32>| {
            if found.len() < ENOUGH {
                return None;
            }
            let at = found.len() * 95 / 100;
            Some(*found.select_nth_unstable_by(at, f32::total_cmp).1)
        };
        // Un bougé n'efface les bords que dans un sens : la direction la moins nette décide.
        match (best(rows), best(columns)) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn slopes(&self, lines: usize, len: usize, at: impl Fn(usize, usize) -> usize) -> Vec<f32> {
        let mut out = Vec::new();
        for line in 0..lines {
            let mut start = 1;
            while start + WINDOW <= len {
                let step =
                    |i: usize| (self.values[at(line, i)] - self.values[at(line, i - 1)]).abs();
                let steep = (start..start + WINDOW).max_by(|a, b| step(*a).total_cmp(&step(*b)));
                // L'écart se mesure autour de la pente : un bord coupé en deux paraîtrait net.
                let edge = steep.unwrap_or(start);
                let around = edge.saturating_sub(WINDOW / 2 + 1)..(edge + WINDOW / 2 + 1).min(len);
                let (mut low, mut high) = (1.0f32, 0.0f32);
                for v in around.map(|i| self.values[at(line, i)]) {
                    (low, high) = (low.min(v), high.max(v));
                }
                if high - low >= CONTRAST {
                    out.push(step(edge) / (high - low));
                }
                start += WINDOW;
            }
        }
        out
    }

    /// Empreinte visuelle : signe des 64 plus lentes variations de lumière. La taille,
    /// la compression et de légères retouches n'y changent presque rien.
    fn fingerprint(&self) -> u64 {
        const N: usize = 32;
        const KEPT: usize = 8;
        let small: Vec<f32> = cells(self.width, self.height, N)
            .map(|cell| {
                let mut sum = 0.0;
                cell.each(self.width, |i| sum += self.values[i]);
                sum / cell.len() as f32
            })
            .collect();
        let wave = |k: usize, i: usize| (PI * k as f32 * (i as f32 + 0.5) / N as f32).cos();
        let mut kept = Vec::with_capacity(KEPT * KEPT);
        for v in 0..KEPT {
            for u in 0..KEPT {
                let mut sum = 0.0;
                for y in 0..N {
                    let line: f32 = (0..N).map(|x| small[y * N + x] * wave(u, x)).sum();
                    sum += line * wave(v, y);
                }
                kept.push(sum);
            }
        }
        // La lumière moyenne ne compte pas : une photo éclaircie se reconnaît encore.
        let mut order = kept[1..].to_vec();
        let middle = *order.select_nth_unstable_by(31, f32::total_cmp).1;
        let bits = kept.iter().enumerate().skip(1);
        bits.fold(0, |all, (i, v)| all | u64::from(*v > middle) << i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tp_image_core::color::decode;
    use tp_image_core::raster::{Info, Space};

    /// Carrés de lumière différente, puis flou gaussien de `sigma` pixels dans chaque sens.
    fn squares(sigma: (f32, f32), gain: f32) -> Memory {
        let (w, h) = (600usize, 400usize);
        let value = |x: usize, y: usize| ((x / 40 * 7 + y / 40 * 13) % 11) as f32 / 14.0 + 0.1;
        let mut grey: Vec<f32> = (0..w * h).map(|i| value(i % w, i / w)).collect();
        for (sigma, step, len) in [(sigma.0, 1, w), (sigma.1, w, h)] {
            if sigma == 0.0 {
                continue;
            }
            let reach = (sigma * 3.0).ceil() as i64;
            let weight = |d: i64| (-(d * d) as f32 / (2.0 * sigma * sigma)).exp();
            let total: f32 = (-reach..=reach).map(weight).sum();
            let from = grey.clone();
            for (i, out) in grey.iter_mut().enumerate() {
                let (line, at) = if step == 1 {
                    (i / w * w, i % w)
                } else {
                    (i % w, i / w)
                };
                *out = (-reach..=reach)
                    .map(|d| {
                        let near = (at as i64 + d).clamp(0, len as i64 - 1) as usize;
                        from[line + near * step] * weight(d)
                    })
                    .sum::<f32>()
                    / total;
            }
        }
        let info = Info::new(w as u32, h as u32, 3, Space::LinearSrgb).unwrap();
        let samples = grey
            .iter()
            .flat_map(|v| [decode((v * gain).min(1.0)); 3])
            .collect();
        Memory { info, samples }
    }

    fn sharp(sigma: (f32, f32), gain: f32) -> f64 {
        photo(&squares(sigma, gain)).sharpness.unwrap().0
    }

    #[test]
    fn blur_lowers_sharpness_whatever_the_contrast() {
        let clear = sharp((0.0, 0.0), 1.0);
        assert!(clear > 0.9, "{clear}");
        let soft = sharp((1.0, 1.0), 1.0);
        let blurred = sharp((3.0, 3.0), 1.0);
        // La plus forte pente d'un bord flou vaut 0,4 / sigma de son écart.
        assert!((soft - 0.4).abs() < 0.06, "{soft}");
        assert!((blurred - 0.133).abs() < 0.04, "{blurred}");
        assert!((sharp((3.0, 3.0), 0.6) - blurred).abs() < 0.03);
        // Bougé dans un seul sens.
        assert!(sharp((4.0, 0.0), 1.0) < 0.16);
        // Un aplat n'a pas de bord : on ne se prononce pas.
        let info = Info::new(64, 64, 3, Space::LinearSrgb).unwrap();
        let samples = vec![0.5; 64 * 64 * 3];
        assert!(photo(&Memory { info, samples }).sharpness.is_none());
    }

    #[test]
    fn light_and_fingerprint() {
        let bits = |m: &PhotoMetrics| u64::from_str_radix(&m.fingerprint, 16).unwrap();
        let plain = photo(&squares((0.0, 0.0), 1.0));
        let dark = photo(&squares((1.0, 1.0), 0.2));
        assert!(dark.brightness.0 < 0.2 && plain.brightness.0 > 0.3);
        let apart = (bits(&plain) ^ bits(&dark)).count_ones();
        assert!(
            apart <= 6,
            "{apart} bits d'écart après assombrissement et léger flou"
        );
        assert_eq!(plain.colours.len(), 96);
        let info = Info::new(1, 3, 4, Space::LinearSrgb).unwrap();
        let tiny = photo(&Memory {
            info,
            samples: vec![1.0; 12],
        });
        assert_eq!((tiny.white.0, tiny.black.0), (1.0, 0.0));
    }
}
