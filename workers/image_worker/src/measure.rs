//! Mesures de tri : netteté, lumière, ressemblance. Du calcul, aucune IA.
//!
//! La photo est d'abord réduite à [`EDGE`] pixels : on juge le flou qui se voit
//! à l'écran, pas celui d'un seul pixel d'un capteur de 48 millions.

use std::f32::consts::PI;
use std::fmt::Write;

use tp_image_core::color::encode;
use tp_image_core::raster::Memory;
use tp_protocol::common::Unit;
use tp_protocol::worker::{LightColour, MEASURE_VERSION, PhotoMetrics};

/// Grand côté de l'image mesurée.
pub const EDGE: u32 = 1536;
/// Longueur d'un segment où l'on cherche un bord.
const WINDOW: usize = 17;
/// Écart de lumière qui fait un vrai bord, au-dessus du bruit et des dégradés.
const CONTRAST: f32 = 0.12;
/// Bords nécessaires pour juger une direction.
const ENOUGH: usize = 40;

/// Côté des carrés où l'on mesure le bruit.
const FLAT: usize = 12;
/// Écart accepté entre deux estimations de la lumière, en radians (environ 3 degrés).
const AGREE: f64 = 0.052;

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
    let (low, high) = grey.range();
    PhotoMetrics {
        version: MEASURE_VERSION,
        sharpness: grey.sharpness().map(unit),
        brightness: unit(mean),
        black: part(black, all),
        white: part(burnt.count(), all),
        low: unit(low),
        high: unit(high),
        noise: grey.noise().map(unit),
        light: light_colour(&grey, high, || pixels().map(|p| [p[0], p[1], p[2]])),
        fingerprint: format!("{:016x}", grey.fingerprint()),
        colours,
    }
}

/// Couleur de la lumière, seulement si deux méthodes s'accordent : les surfaces les plus
/// claires, et la moyenne qui favorise les pixels clairs (« shades of gray », p = 6).
/// Une forêt ou un coucher de soleil les met en désaccord : on ne se prononce pas.
fn light_colour<I: Iterator<Item = [f32; 3]>>(
    grey: &Grey,
    high: f32,
    pixels: impl Fn() -> I,
) -> Option<LightColour> {
    let usable = |p: &[f32; 3], v: f32| v > 0.08 && p.iter().all(|c| (0.0..0.96).contains(c));
    let (mut bright, mut mean, mut count) = ([0f64; 3], [0f64; 3], [0usize; 2]);
    for (p, v) in pixels().zip(&grey.values) {
        if !usable(&p, *v) {
            continue;
        }
        count[0] += 1;
        for c in 0..3 {
            mean[c] += f64::from(p[c]).powi(6);
        }
        if *v >= high * 0.85 {
            count[1] += 1;
            for c in 0..3 {
                bright[c] += f64::from(p[c]);
            }
        }
    }
    let all = grey.values.len();
    // Trop peu de surface : un seul objet coloré déciderait pour toute la photo.
    if count[0] < all / 4 || count[1] < all / 200 {
        return None;
    }
    let normal = |v: [f64; 3]| {
        let n = v.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-12);
        v.map(|x| x / n)
    };
    let (a, b) = (
        normal(bright),
        normal(mean.map(|v| (v / count[0] as f64).powf(1.0 / 6.0))),
    );
    let near = a.iter().zip(&b).map(|(x, y)| x * y).sum::<f64>();
    if near.clamp(-1.0, 1.0).acos() > AGREE {
        return None;
    }
    let both = [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    let ratio = |v: f64| round(v / both[1].max(1e-12)).clamp(0.01, 100.0);
    Some(LightColour {
        red: ratio(both[0]),
        blue: ratio(both[2]),
    })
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

    /// Lumière sous laquelle se trouve 1 % de l'image, puis 99 %.
    fn range(&self) -> (f32, f32) {
        let mut counts = [0usize; 1024];
        for v in &self.values {
            counts[(v * 1023.0) as usize] += 1;
        }
        let all = self.values.len();
        let at = |wanted: usize| {
            let mut seen = 0;
            let found = counts.iter().position(|n| {
                seen += n;
                seen > wanted
            });
            found.unwrap_or(1023) as f32 / 1023.0
        };
        (
            at(all / 100),
            at((all * 99 / 100).min(all.saturating_sub(1))),
        )
    }

    /// Écart type du bruit (Immerkær 1996), dans les carrés les plus unis : un détail de
    /// l'image n'est pas du bruit.
    fn noise(&self) -> Option<f32> {
        let mut found = Vec::new();
        for top in (0..self.height.saturating_sub(FLAT + 1)).step_by(FLAT) {
            for left in (0..self.width.saturating_sub(FLAT + 1)).step_by(FLAT) {
                let (mut sum, mut mean) = (0.0, 0.0);
                for y in top + 1..=top + FLAT {
                    for x in left + 1..=left + FLAT {
                        let v = |dy: usize, dx: usize| {
                            self.values[(y + dy - 1) * self.width + x + dx - 1]
                        };
                        let corners = v(0, 0) + v(0, 2) + v(2, 0) + v(2, 2);
                        let sides = v(0, 1) + v(1, 0) + v(1, 2) + v(2, 1);
                        sum += (corners - 2.0 * sides + 4.0 * v(1, 1)).abs();
                        mean += v(1, 1);
                    }
                }
                let n = (FLAT * FLAT) as f32;
                // Dans un noir ou un blanc bouché, le bruit ne se voit plus.
                if (0.08..0.92).contains(&(mean / n)) {
                    found.push(sum / n / 6.0 * (PI / 2.0).sqrt());
                }
            }
        }
        if found.len() < ENOUGH {
            return None;
        }
        let at = found.len() / 10;
        Some(*found.select_nth_unstable_by(at, f32::total_cmp).1)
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

    /// Bruit reproductible, d'écart type connu en lumière perçue.
    fn with_noise(mut image: Memory, sigma: f32) -> Memory {
        let mut seed = 7u32;
        let mut next = || {
            let mut sum = 0.0;
            for _ in 0..12 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                sum += seed as f32 / u32::MAX as f32;
            }
            sum - 6.0
        };
        for p in image.samples.as_chunks_mut::<3>().0.iter_mut() {
            let v = (encode(p[1]) + next() * sigma).clamp(0.0, 1.0);
            p.fill(decode(v));
        }
        image
    }

    #[test]
    fn noise_is_measured_apart_from_details() {
        for sigma in [0.0, 0.01, 0.03] {
            let made = with_noise(squares((0.0, 0.0), 1.0), sigma);
            let seen = photo(&made).noise.unwrap().0 as f32;
            // Le dixième le plus uni lit un peu moins que la moyenne.
            assert!(
                (sigma * 0.75..=sigma * 1.1 + 0.001).contains(&seen),
                "{sigma} : {seen}"
            );
        }
    }

    #[test]
    fn a_coloured_light_is_seen_only_when_sure() {
        let lit = |light: [f32; 3]| {
            let mut m = squares((0.0, 0.0), 0.8);
            for p in m.samples.as_chunks_mut::<3>().0.iter_mut() {
                for c in 0..3 {
                    p[c] *= light[c];
                }
            }
            photo(&m).light
        };
        let warm = lit([1.0, 0.8, 0.5]).unwrap();
        assert!(
            (warm.red - 1.25).abs() < 0.03 && (warm.blue - 0.625).abs() < 0.03,
            "{warm:?}"
        );
        let plain = lit([1.0; 3]).unwrap();
        assert!((plain.red - 1.0).abs() < 0.01 && (plain.blue - 1.0).abs() < 0.01);
        // Moitié verte foncée, moitié bleu clair : rien ne dit la couleur de la lumière.
        let mut mixed = squares((0.0, 0.0), 1.0);
        for (i, p) in mixed.samples.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let sky = i / 600 < 40;
            p.copy_from_slice(if sky {
                &[0.3, 0.5, 0.9]
            } else {
                &[0.25, 0.45, 0.1]
            });
        }
        assert!(photo(&mixed).light.is_none());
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
