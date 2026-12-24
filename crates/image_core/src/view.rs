//! Aperçu d'une partie d'image, en sRGB 8 bits avec opacité.
//!
//! Une image réduite de moitié, puis encore de moitié, est gardée en mémoire :
//! voir une photo entière ne demande pas de relire tous ses pixels.

use rayon::prelude::*;

use crate::color::{Gamut, Output, decode};
use crate::raster::Rows;
use crate::{Error, Progress, Result};

const SCREEN: Output = Output {
    gamut: Gamut::Srgb,
    sixteen_bits: false,
    alpha: true,
};
/// On cesse de réduire quand les deux côtés passent sous cette taille.
const SMALLEST: u32 = 256;

struct Level {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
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

    fn rgba(self) -> [u8; 4] {
        let a = self.0[3];
        let c = |i: usize| if a > 1e-6 { self.0[i] / a } else { 0.0 };
        let q = SCREEN.quantize(&[c(0), c(1), c(2), a / self.1.max(1e-9)]);
        q.map(|v| v as u8)
    }
}

fn pixel(row: &[f32], channels: usize, x: usize) -> [f32; 4] {
    let p = &row[x * channels..(x + 1) * channels];
    [p[0], p[1], p[2], p.get(3).copied().unwrap_or(1.0)]
}

fn table() -> [f32; 256] {
    std::array::from_fn(|i| decode(i as f32 / 255.0))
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
                        *o = mix.rgba();
                    }
                });
        }
        levels.push(Level {
            width: w,
            height: h,
            rgba,
        });
        let table = table();
        while let Some(l) = levels.last()
            && l.width.max(l.height) > SMALLEST
        {
            let (w, h) = (l.width.div_ceil(2), l.height.div_ceil(2));
            let whole = Region {
                x: 0,
                y: 0,
                width: l.width,
                height: l.height,
                out_width: w,
                out_height: h,
            };
            let rgba = l.reduce(&whole, 1.0, &table);
            levels.push(Level {
                width: w,
                height: h,
                rgba,
            });
        }
        progress(info.height, info.height);
        Ok(Self { levels })
    }

    /// Mémoire occupée, en octets.
    pub fn bytes(&self) -> usize {
        self.levels.iter().map(|l| l.rgba.len()).sum()
    }

    /// `source` est l'image entière dont vient cette pyramide.
    pub fn render(&self, source: &mut dyn Rows, r: &Region) -> Result<Vec<u8>> {
        let info = source.info();
        let inside = u64::from(r.x) + u64::from(r.width) <= u64::from(info.width)
            && u64::from(r.y) + u64::from(r.height) <= u64::from(info.height);
        let shrinks =
            (1..=r.width).contains(&r.out_width) && (1..=r.height).contains(&r.out_height);
        if !inside || !shrinks {
            return Err(Error::Invalid("partie d'image refusée"));
        }
        let ratio = f64::from(r.width) / f64::from(r.out_width);
        let ratio = ratio.min(f64::from(r.height) / f64::from(r.out_height));
        let depth = (ratio.log2().floor() as usize).min(self.levels.len());
        if depth > 0 {
            let scale = 1.0 / f64::from(1u32 << depth);
            return Ok(self.levels[depth - 1].reduce(r, scale, &table()));
        }
        // Moins de deux fois plus petit : on part des vrais pixels.
        let (row, channels) = (info.row_len(), info.channels as usize);
        let mut out = vec![0u8; r.out_width as usize * r.out_height as usize * 4];
        let band = 64u32;
        let mut buffer = Vec::new();
        for (i, out) in out
            .chunks_mut((band * r.out_width * 4) as usize)
            .enumerate()
        {
            let first = i as u32 * band;
            let rows = out.len() / (r.out_width as usize * 4);
            let step = f64::from(r.height) / f64::from(r.out_height);
            let top = r.y + (f64::from(first) * step).floor() as u32;
            let bottom = r.y + (f64::from(first + rows as u32) * step).ceil() as u32;
            let bottom = bottom.min(r.y + r.height);
            buffer.resize((bottom - top) as usize * row, 0.0);
            source.read(top, &mut buffer)?;
            let get =
                |x: usize, y: usize| pixel(&buffer[(y - top as usize) * row..][..row], channels, x);
            reduce_rows(r, 1.0, first, out, (info.width, bottom), &get);
        }
        Ok(out)
    }
}

impl Level {
    fn reduce(&self, r: &Region, scale: f64, table: &[f32; 256]) -> Vec<u8> {
        let mut out = vec![0u8; r.out_width as usize * r.out_height as usize * 4];
        let get = |x: usize, y: usize| {
            let at = (y * self.width as usize + x) * 4;
            let p = &self.rgba[at..at + 4];
            let c = |i: usize| table[usize::from(p[i])];
            [c(0), c(1), c(2), f32::from(p[3]) / 255.0]
        };
        reduce_rows(r, scale, 0, &mut out, (self.width, self.height), &get);
        out
    }
}

/// Moyenne exacte de la partie `r`, dont les coordonnées sont multipliées par `scale`.
fn reduce_rows(
    r: &Region,
    scale: f64,
    first: u32,
    out: &mut [u8],
    limit: (u32, u32),
    get: &(dyn Fn(usize, usize) -> [f32; 4] + Sync),
) {
    let span = |start: u32, len: u32, n: u32, i: u32, limit: u32| {
        let step = f64::from(len) * scale / f64::from(n);
        let from = f64::from(start) * scale + step * f64::from(i);
        let (a, b) = (from, (from + step).min(f64::from(limit)));
        (
            a,
            b,
            a.floor() as usize,
            (b.ceil() as usize).min(limit as usize),
        )
    };
    let columns: Vec<_> = (0..r.out_width)
        .map(|i| span(r.x, r.width, r.out_width, i, limit.0))
        .collect();
    out.par_chunks_exact_mut(r.out_width as usize * 4)
        .enumerate()
        .for_each(|(j, row)| {
            let (y0, y1, top, bottom) =
                span(r.y, r.height, r.out_height, first + j as u32, limit.1);
            for (o, &(x0, x1, left, right)) in row.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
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
                *o = mix.rgba();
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
            .render(&mut p, &region(300, 100, 80, 90, 80, 90))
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
            let t = table();
            let n = v.len() as f32 / 4.0;
            v.chunks(4).map(|p| t[usize::from(p[1])]).sum::<f32>() / n
        };
        let whole = pyramid
            .render(&mut p, &region(0, 0, 701, 503, 701, 503))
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
                .render(&mut p, &region(0, 0, 701, 503, w, h))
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
            assert!(pyramid.render(&mut p, &r).is_err());
        }
    }
}
