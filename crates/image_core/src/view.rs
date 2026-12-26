//! Aperçu d'une partie d'image, en sRGB 8 bits avec opacité.
//!
//! Une image réduite de moitié, puis encore de moitié, est gardée en mémoire :
//! voir une photo entière ne demande pas de relire tous ses pixels. La recette
//! s'applique à la réduction juste au-dessus de la taille affichée.

use std::sync::OnceLock;

use rayon::prelude::*;

use crate::color::{Gamut, Output, decode, encode};
use crate::develop::Developer;
use crate::geometry::Rect;
use crate::raster::{Info, Rows, Space};
use crate::{Error, Progress, Result};

const SCREEN: Output = Output {
    gamut: Gamut::Srgb,
    sixteen_bits: false,
    alpha: true,
};
/// On cesse de réduire quand les deux côtés passent sous cette taille.
const SMALLEST: u32 = 256;
/// Pixels développés d'un coup : 128 Mo au plus.
const AT_ONCE: u32 = 8_000_000;

/// Réduction gardée en 16 bits sur la courbe perçue, avec de la marge autour de
/// 0–1 : éclaircir une ombre ou rattraper un ciel ne montre pas de marches.
struct Level {
    width: u32,
    height: u32,
    rgba: Vec<u16>,
}

const LOW: f32 = -0.25;
const SPAN: f32 = 1.75;

fn pack(linear: f32) -> u16 {
    ((encode(linear) - LOW) / SPAN * 65535.0).round() as u16
}

fn unpack() -> &'static [f32] {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..=65535u32)
            .map(|i| decode(i as f32 / 65535.0 * SPAN + LOW))
            .collect()
    })
}

pub struct Pyramid {
    levels: Vec<Level>,
}

/// Partie demandée, en pixels de l'image, et taille à produire.
#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub out_width: u32,
    pub out_height: u32,
}

/// Dernière étape avant l'écran, sur une ligne de pixels en lumière linéaire.
pub type Finish<'a> = &'a (dyn Fn(&mut [[f32; 4]]) + Sync);

/// Somme de pixels en lumière linéaire, pondérée par l'opacité.
#[derive(Clone, Copy, Default)]
struct Mix([f32; 4], f32);

impl Mix {
    fn add(&mut self, p: [f32; 4], w: f32) {
        for c in 0..3 {
            self.0[c] += p[c] * p[3] * w;
        }
        self.0[3] += p[3] * w;
        self.1 += w;
    }

    fn pixel(self) -> [f32; 4] {
        let a = self.0[3];
        let c = |i: usize| if a > 1e-6 { self.0[i] / a } else { 0.0 };
        [c(0), c(1), c(2), a / self.1.max(1e-9)]
    }

    fn packed(self) -> [u16; 4] {
        let [r, g, b, a] = self.pixel();
        let a = (a.clamp(0.0, 1.0) * 65535.0).round() as u16;
        [pack(r), pack(g), pack(b), a]
    }
}

fn pixel(row: &[f32], channels: usize, x: usize) -> [f32; 4] {
    let p = &row[x * channels..(x + 1) * channels];
    [p[0], p[1], p[2], p.get(3).copied().unwrap_or(1.0)]
}

impl Pyramid {
    pub fn build(source: &mut dyn Rows, progress: Progress<'_>) -> Result<Self> {
        let info = source.info();
        let mut levels = Vec::new();
        if info.width.max(info.height) <= SMALLEST {
            return Ok(Self { levels });
        }
        let (w, h) = (info.width.div_ceil(2), info.height.div_ceil(2));
        let mut rgba = Vec::new();
        let wanted = w as usize * h as usize * 4;
        rgba.try_reserve_exact(wanted)
            .map_err(|_| Error::Invalid("mémoire insuffisante"))?;
        rgba.resize(wanted, 0);
        let (row, channels) = (info.row_len(), info.channels as usize);
        // Nombre pair de lignes, 64 Mo au plus.
        let band = ((16 << 20) / row / 2).clamp(1, 256) as u32;
        let mut buffer = vec![0.0; row * band as usize * 2];
        for (i, out) in rgba.chunks_mut(band as usize * w as usize * 4).enumerate() {
            let y = i as u32 * band * 2;
            if !progress(y, info.height) {
                return Err(Error::Cancelled);
            }
            let rows = (info.height - y).min(band * 2) as usize;
            let buffer = &mut buffer[..rows * row];
            source.read(y, buffer)?;
            let buffer = &*buffer;
            out.par_chunks_exact_mut(w as usize * 4)
                .enumerate()
                .for_each(|(j, out)| {
                    let lines = buffer.chunks_exact(row).skip(j * 2).take(2);
                    let lines: Vec<&[f32]> = lines.collect();
                    for (x, o) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let mut mix = Mix::default();
                        for line in &lines {
                            for at in x * 2..(x * 2 + 2).min(info.width as usize) {
                                mix.add(pixel(line, channels, at), 1.0);
                            }
                        }
                        *o = mix.packed();
                    }
                });
        }
        levels.push(Level {
            width: w,
            height: h,
            rgba,
        });
        while let Some(l) = levels.last()
            && l.width.max(l.height) > SMALLEST
        {
            let half = l.half();
            levels.push(half);
        }
        progress(info.height, info.height);
        Ok(Self { levels })
    }

    /// Mémoire occupée, en octets.
    pub fn bytes(&self) -> usize {
        self.levels.iter().map(|l| l.rgba.len() * 2).sum()
    }

    /// Nombre de moitiés que supporte cette partie sans perdre de détail à l'écran.
    pub fn depth(&self, r: &Region) -> u32 {
        let ratio = f64::from(r.width) / f64::from(r.out_width.max(1));
        let ratio = ratio.min(f64::from(r.height) / f64::from(r.out_height.max(1)));
        (ratio.max(1.0).log2().floor() as usize).min(self.levels.len()) as u32
    }

    /// `source` est l'image entière dont vient cette pyramide. `r` se compte en pixels
    /// de l'image développée par `recipe`, préparée pour [`Self::depth`].
    pub fn render(
        &self,
        source: &mut dyn Rows,
        recipe: Option<&Developer>,
        r: &Region,
    ) -> Result<Vec<u8>> {
        self.render_as(source, recipe, r, None)
    }

    /// Le même, avec une épreuve de sortie.
    pub fn render_as(
        &self,
        source: &mut dyn Rows,
        recipe: Option<&Developer>,
        r: &Region,
        finish: Option<Finish<'_>>,
    ) -> Result<Vec<u8>> {
        let info = source.info();
        let native = recipe.map_or((info.width, info.height), |d| {
            let s = d.geometry().size();
            (s.width, s.height)
        });
        let inside = u64::from(r.x) + u64::from(r.width) <= u64::from(native.0)
            && u64::from(r.y) + u64::from(r.height) <= u64::from(native.1);
        let shrinks =
            (1..=r.width).contains(&r.out_width) && (1..=r.height).contains(&r.out_height);
        if !inside || !shrinks {
            return Err(Error::Invalid("partie d'image refusée"));
        }
        let depth = self.depth(r) as usize;
        let scale = 1.0 / f64::from(1u32 << depth);
        let mut level;
        let source: &mut dyn Rows = if depth > 0 {
            level = Reduced(&self.levels[depth - 1]);
            &mut level
        } else {
            source
        };
        let info = source.info();
        let (size, shift) = recipe.map_or(((info.width, info.height), [0.0; 2]), |d| {
            (d.size(), d.shift())
        });
        let axis = |start: u32, len: u32, n: u32, shift: f64, limit: u32| Axis {
            start: f64::from(start) * scale + shift,
            step: f64::from(len) / f64::from(n) * scale,
            limit,
            count: n,
        };
        let across = axis(r.x, r.width, r.out_width, shift[0], size.0);
        let down = axis(r.y, r.height, r.out_height, shift[1], size.1);
        let (left, right) = (across.at(0).2, across.at(r.out_width - 1).3);
        let channels = info.channels as usize;
        let mut out = vec![0u8; r.out_width as usize * r.out_height as usize * 4];
        // Par bandes : une grande fenêtre à 100 % ne tient pas toute en mémoire. Les plus
        // hautes possible : une bande basse ne donne pas de travail à tous les fils.
        let lines = AT_ONCE as f64 / (right - left) as f64 / down.step;
        let band = (lines as usize).clamp(16, r.out_height.max(16) as usize);
        for (i, out) in out.chunks_mut(band * r.out_width as usize * 4).enumerate() {
            let first = (i * band) as u32;
            let rows = (out.len() / (r.out_width as usize * 4)) as u32;
            let (top, bottom) = (down.at(first).2, down.at(first + rows - 1).3);
            let part = Rect {
                x: left as u32,
                y: top as u32,
                width: (right - left) as u32,
                height: (bottom - top) as u32,
            };
            let pixels = match recipe {
                Some(d) => d.render(source, part)?,
                None => {
                    let mut p = vec![0.0; part.area() as usize * channels];
                    source.read_rect(part, &mut p)?;
                    p
                }
            };
            let channels = recipe.map_or(channels, |d| d.channels(info.channels) as usize);
            let row = part.width as usize * channels;
            let get =
                |x: usize, y: usize| pixel(&pixels[(y - top) * row..][..row], channels, x - left);
            average(&across, &down, first, finish, out, &get);
        }
        Ok(out)
    }
}

/// Réduction lue comme une image ordinaire.
struct Reduced<'a>(&'a Level);

impl Rows for Reduced<'_> {
    fn info(&self) -> Info {
        Info {
            width: self.0.width,
            height: self.0.height,
            channels: 4,
            space: Space::LinearSrgb,
        }
    }

    fn read(&mut self, y: u32, out: &mut [f32]) -> Result<()> {
        let rows = out.len() / self.info().row_len();
        let r = Rect {
            x: 0,
            y,
            width: self.0.width,
            height: rows as u32,
        };
        self.read_rect(r, out)
    }

    fn read_rect(&mut self, r: Rect, out: &mut [f32]) -> Result<()> {
        let wide = r.width as usize * 4;
        let inside = r.right() <= self.0.width && r.bottom() <= self.0.height;
        if !inside || wide == 0 || out.len() != wide * r.height as usize {
            return Err(Error::Invalid("partie d'image refusée"));
        }
        let table = unpack();
        let width = self.0.width as usize;
        out.par_chunks_exact_mut(wide)
            .enumerate()
            .for_each(|(i, out)| {
                let y = r.y as usize + i;
                let from = &self.0.rgba[(y * width + r.x as usize) * 4..][..wide];
                let points = from.as_chunks::<4>().0;
                for (o, p) in out.as_chunks_mut::<4>().0.iter_mut().zip(points) {
                    for c in 0..3 {
                        o[c] = table[usize::from(p[c])];
                    }
                    o[3] = f32::from(p[3]) / 65535.0;
                }
            });
        Ok(())
    }
}

impl Level {
    fn half(&self) -> Self {
        let (w, h) = (self.width.div_ceil(2), self.height.div_ceil(2));
        let table = unpack();
        let width = self.width as usize;
        let mut rgba = vec![0u16; w as usize * h as usize * 4];
        rgba.par_chunks_exact_mut(w as usize * 4)
            .enumerate()
            .for_each(|(y, out)| {
                for (x, o) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let mut mix = Mix::default();
                    for y in y * 2..(y * 2 + 2).min(self.height as usize) {
                        for x in x * 2..(x * 2 + 2).min(width) {
                            let p = &self.rgba[(y * width + x) * 4..][..4];
                            let c = |i: usize| table[usize::from(p[i])];
                            mix.add([c(0), c(1), c(2), f32::from(p[3]) / 65535.0], 1.0);
                        }
                    }
                    *o = mix.packed();
                }
            });
        Self {
            width: w,
            height: h,
            rgba,
        }
    }
}

/// Correspondance d'un axe de l'écran vers l'image lue.
struct Axis {
    start: f64,
    step: f64,
    limit: u32,
    /// Nombre de pixels d'écran.
    count: u32,
}

impl Axis {
    /// Début, fin, premier pixel lu, premier pixel non lu.
    fn at(&self, i: u32) -> (f64, f64, usize, usize) {
        let limit = f64::from(self.limit);
        let a = (self.start + f64::from(i) * self.step).clamp(0.0, limit - 1e-6);
        let b = (a + self.step).min(limit);
        let first = a.floor() as usize;
        (a, b, first, (b.ceil() as usize).max(first + 1))
    }
}

/// Moyenne exacte de chaque pixel d'écran.
fn average(
    across: &Axis,
    down: &Axis,
    first: u32,
    finish: Option<Finish<'_>>,
    out: &mut [u8],
    get: &(dyn Fn(usize, usize) -> [f32; 4] + Sync),
) {
    let columns: Vec<_> = (0..across.count).map(|i| across.at(i)).collect();
    out.par_chunks_exact_mut(columns.len() * 4)
        .enumerate()
        .for_each(|(j, row)| {
            let (y0, y1, top, bottom) = down.at(first + j as u32);
            let made = |&(x0, x1, left, right): &(f64, f64, usize, usize)| {
                let mut mix = Mix::default();
                for y in top..bottom {
                    let wy = (y1.min(y as f64 + 1.0) - y0.max(y as f64)) as f32;
                    for x in left..right {
                        let wx = (x1.min(x as f64 + 1.0) - x0.max(x as f64)) as f32;
                        let w = wx * wy;
                        if w > 1e-6 {
                            mix.add(get(x, y), w);
                        }
                    }
                }
                mix.pixel()
            };
            let mut line: Vec<[f32; 4]> = columns.iter().map(made).collect();
            if let Some(finish) = finish {
                finish(&mut line);
            }
            for (o, p) in row.as_chunks_mut::<4>().0.iter_mut().zip(&line) {
                *o = SCREEN.quantize(p).map(|v| v as u8);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::{Info, Memory, Space};

    fn photo(w: u32, h: u32) -> Memory {
        let mut samples = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let v = |k: u32| decode(((x * k + y * 3) % 256) as f32 / 255.0);
                samples.extend([v(1), v(2), v(5)]);
            }
        }
        Memory {
            info: Info::new(w, h, 3, Space::LinearSrgb).unwrap(),
            samples,
        }
    }

    fn region(x: u32, y: u32, width: u32, height: u32, out_width: u32, out_height: u32) -> Region {
        Region {
            x,
            y,
            width,
            height,
            out_width,
            out_height,
        }
    }

    #[test]
    fn real_pixels_are_shown_exactly() {
        let mut p = photo(700, 500);
        let pyramid = Pyramid::build(&mut p, &mut |_, _| true).unwrap();
        let out = pyramid
            .render(&mut p, None, &region(300, 100, 80, 90, 80, 90))
            .unwrap();
        for y in 0..90u32 {
            for x in 0..80u32 {
                let at = ((y * 80 + x) * 4) as usize;
                let want = |k: u32| (((x + 300) * k + (y + 100) * 3) % 256) as u8;
                assert_eq!(out[at..at + 4], [want(1), want(2), want(5), 255]);
            }
        }
    }

    #[test]
    fn every_reduction_keeps_the_average_light() {
        let mut p = photo(701, 503);
        let pyramid = Pyramid::build(&mut p, &mut |_, _| true).unwrap();
        let light = |v: &[u8]| {
            let t: Vec<f32> = (0..256).map(|i| decode(i as f32 / 255.0)).collect();
            let n = v.len() as f32 / 4.0;
            v.chunks(4).map(|p| t[usize::from(p[1])]).sum::<f32>() / n
        };
        let whole = pyramid
            .render(&mut p, None, &region(0, 0, 701, 503, 701, 503))
            .unwrap();
        for (w, h) in [
            (600, 431),
            (350, 251),
            (200, 143),
            (87, 62),
            (30, 21),
            (1, 1),
        ] {
            let small = pyramid
                .render(&mut p, None, &region(0, 0, 701, 503, w, h))
                .unwrap();
            assert_eq!(small.len(), (w * h * 4) as usize);
            assert!((light(&small) - light(&whole)).abs() < 0.01, "{w}×{h}");
        }
    }

    #[test]
    fn a_region_outside_or_enlarged_is_refused() {
        let mut p = photo(40, 30);
        let pyramid = Pyramid::build(&mut p, &mut |_, _| true).unwrap();
        for r in [
            region(1, 0, 40, 30, 10, 10),
            region(0, 0, 40, 30, 41, 30),
            region(0, 0, 40, 30, 0, 30),
            region(u32::MAX, 0, 2, 2, 1, 1),
        ] {
            assert!(pyramid.render(&mut p, None, &r).is_err());
        }
    }

    /// Aperçu réduit contre réduction du résultat exact (T35).
    #[test]
    fn a_reduced_preview_looks_like_the_final_image() {
        use crate::develop::{Facts, Recipe};
        use std::sync::Arc;
        let mut p = photo(1300, 900);
        for (i, v) in p.samples.iter_mut().enumerate() {
            let (x, y) = ((i / 3) % 1300, (i / 3) / 1300);
            let t = ((x as f32 / 90.0).sin() * (y as f32 / 70.0).cos() + 1.2) * 0.35;
            *v = t * [1.0, 0.7, 0.4][i % 3] + 0.02;
        }
        let pyramid = Pyramid::build(&mut p, &mut |_, _| true).unwrap();
        let cases = [
            serde_json::json!({"exposure_ev": 0.6, "contrast": 40, "shadows": 50, "vibrance": 50}),
            serde_json::json!({"rotation_deg": 7, "vignette": 0.6, "temperature_shift": 30}),
            serde_json::json!({"rotation_deg": 270, "flip_horizontal": true, "tint": 20,
                "crop": {"x": 0.123, "y": 0.077, "width": 0.61, "height": 0.7}}),
            serde_json::json!({"local_contrast": 60, "dehaze": 0.5, "denoise_luma": 0.2}),
        ];
        for a in cases {
            let a = serde_json::from_value(a).unwrap();
            let mut facts = Facts::default();
            facts.complete(&mut p, &a).unwrap();
            let facts = Arc::new(facts);
            let make =
                |depth| Developer::new(&Recipe::new(&a), (1300, 900), &facts, depth).unwrap();
            let exact = make(0);
            let (w, h) = exact.size();
            let whole = region(0, 0, w, h, w, h);
            let exact = pyramid.render(&mut p, Some(&exact), &whole).unwrap();
            let r = region(0, 0, w, h, w / 5, h / 5);
            let depth = pyramid.depth(&r);
            assert_eq!(depth, 2);
            let quick = pyramid.render(&mut p, Some(&make(depth)), &r).unwrap();
            let mut worst = 0.0f32;
            for y in 1..h / 5 - 1 {
                for x in 1..w / 5 - 1 {
                    for c in 0..3 {
                        let mut sum = 0.0;
                        for (dx, dy) in (0..25).map(|i| (i % 5, i / 5)) {
                            let at = ((y * 5 + dy) * w + x * 5 + dx) * 4 + c;
                            sum += decode(f32::from(exact[at as usize]) / 255.0);
                        }
                        let near = f32::from(quick[((y * (w / 5) + x) * 4 + c) as usize]);
                        worst = worst.max((encode(sum / 25.0) * 255.0 - near).abs());
                    }
                }
            }
            assert!(worst < 5.0, "écart de {worst} sur 255 avec {a:?}");
        }
    }

    /// Mesure à la main : `cargo test --release -p tp-image-core -- --ignored --nocapture speed`.
    #[test]
    #[ignore = "mesure de vitesse"]
    fn speed_of_a_preview() {
        use crate::develop::{Facts, Recipe};
        use std::{sync::Arc, time::Instant};
        use tp_protocol::adjustments::Adjustments;
        let mut m = photo(6000, 4000);
        let pyramid = Pyramid::build(&mut m, &mut |_, _| true).unwrap();
        let facts = Arc::new(Facts::default());
        for (name, a) in [
            ("rien", serde_json::json!({})),
            ("exposition", serde_json::json!({"exposure_ev": 0.5})),
            ("ombres", serde_json::json!({"shadows": 30})),
            ("saturation", serde_json::json!({"saturation": 20})),
            (
                "tout",
                serde_json::json!({"exposure_ev": 0.5, "shadows": 30, "saturation": 20,
                "curve_red": [[0.0, 0.0], [0.5, 0.55], [1.0, 1.0]], "denoise_luma": 0.2}),
            ),
        ] {
            let a: Adjustments = serde_json::from_value(a).unwrap();
            for out in [1512, 1488] {
                let r = region(0, 0, 6000, 4000, out, out * 2 / 3);
                let depth = pyramid.depth(&r);
                let begun = Instant::now();
                for _ in 0..5 {
                    let d = Developer::new(&Recipe::new(&a), (6000, 4000), &facts, depth).unwrap();
                    let used = (!d.is_neutral()).then_some(&d);
                    pyramid.render(&mut m, used, &r).unwrap();
                }
                let ms = begun.elapsed().as_secs_f64() * 200.0;
                println!("{name} {out} (moitiés : {depth}) : {ms:.0} ms");
            }
        }
    }
}
