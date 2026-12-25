//! Photo réduite, ses échelles, et ses pixels tels que chaque modèle les attend.

use rayon::prelude::*;
use tp_image_core::color::encode;
use tp_image_core::raster::{Rows, Space};
use tp_image_core::{Error, Result};

/// Grand côté admis. Une photo plus grande se réduit avant.
pub const MAX_SIDE: u32 = 4096;
/// En dessous, la photo est aussi regardée agrandie deux fois : les petits visages y gagnent.
const ENLARGED_BELOW: u32 = 1280;
/// La plus petite échelle utile à un détecteur.
const SMALLEST: u32 = 96;
/// Lignes lues à la fois.
const BAND: usize = 64;

/// Photo en sRGB, 8 bits, sans transparence.
pub struct Picture {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
}

/// Partie d'une photo, en pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Comment un modèle veut ses pixels.
#[derive(Clone, Copy, Debug)]
pub struct Feed {
    /// Un plan par couleur ; sinon, les trois couleurs côte à côte.
    pub planes: bool,
    /// Bleu d'abord ; sinon, rouge d'abord.
    pub bgr: bool,
    /// De −1 à 1 ; sinon, de 0 à 255.
    pub signed: bool,
    /// Gris du bord ajouté, de 0 à 255.
    pub edge: u8,
}

/// Agrandissement de l'échelle la plus fine, par rapport à la photo reçue.
pub fn finest(width: u32, height: u32) -> u32 {
    if width.max(height) < ENLARGED_BELOW {
        2
    } else {
        1
    }
}

/// Fenêtres de `side` pixels au plus, qui couvrent toute l'image. Deux voisines ont au
/// moins `shared` pixels en commun : ce qui ne dépasse pas `shared` est entier dans l'une.
pub fn windows(width: u32, height: u32, side: u32, shared: u32) -> Vec<Window> {
    let starts = |n: u32| {
        let last = n.saturating_sub(side);
        let step = side.saturating_sub(shared).max(1);
        (0..=last.div_ceil(step)).map(move |i| (i * step).min(last))
    };
    let across = |y| {
        starts(width).map(move |x| Window {
            x,
            y,
            width: width.min(side),
            height: height.min(side),
        })
    };
    starts(height).flat_map(across).collect()
}

/// Pour chaque position de sortie : positions d'entrée et poids, de somme 1. Réduire fait la
/// moyenne exacte de la surface recouverte ; agrandir, une interpolation.
fn taps(from: f64, length: f64, out: u32, limit: u32) -> Vec<Vec<(usize, f32)>> {
    let ratio = length / f64::from(out);
    let last = i64::from(limit) - 1;
    (0..out)
        .map(|i| {
            let (low, high) = if ratio < 1.0 {
                // Un pixel de large, autour du centre.
                let center = from + (f64::from(i) + 0.5) * ratio;
                (center - 0.5, center + 0.5)
            } else {
                let low = from + f64::from(i) * ratio;
                (low, low + ratio)
            };
            let part = |k: i64| (k as f64 + 1.0).min(high) - (k as f64).max(low);
            let near = low.floor() as i64..=high.floor() as i64;
            let near: Vec<_> = near
                .map(|k| (k, part(k)))
                .filter(|(_, w)| *w > 0.0)
                .collect();
            let sum: f64 = near.iter().map(|(_, w)| w).sum();
            let place = |(k, w): &(i64, f64)| ((*k).clamp(0, last) as usize, (w / sum) as f32);
            near.iter().map(place).collect()
        })
        .collect()
}

impl Picture {
    pub fn new(width: u32, height: u32, rgb: Vec<u8>) -> Result<Self> {
        let sides = (1..=2 * MAX_SIDE).contains(&width) && (1..=2 * MAX_SIDE).contains(&height);
        if !sides || rgb.len() != width as usize * height as usize * 3 {
            return Err(Error::Invalid("photo à analyser refusée"));
        }
        Ok(Self { width, height, rgb })
    }

    /// Lit une photo au format de travail. La transparence est ignorée : une personne
    /// cachée par elle reste protégée.
    pub fn read(rows: &mut dyn Rows) -> Result<Self> {
        let info = rows.info();
        if info.width.max(info.height) > MAX_SIDE {
            return Err(Error::Invalid("photo trop grande pour l'analyse"));
        }
        let table: Vec<u8> = (0..=u16::MAX)
            .map(|v| {
                let v = f32::from(v) / 65535.0;
                let v = match info.space {
                    Space::LinearSrgb => encode(v),
                    Space::Encoded => v,
                };
                (v * 255.0 + 0.5) as u8
            })
            .collect();
        // Une valeur qui n'est pas un nombre devient noire.
        let byte = |v: f32| table[(v.clamp(0.0, 1.0) * 65535.0 + 0.5) as usize];
        let (n, wide) = (info.channels as usize, info.width as usize * 3);
        let mut rgb = vec![0u8; wide * info.height as usize];
        let mut band = vec![0.0f32; info.row_len() * BAND];
        for (i, out) in rgb.chunks_mut(wide * BAND).enumerate() {
            let band = &mut band[..out.len() / 3 * n];
            rows.read((i * BAND) as u32, band)?;
            out.par_chunks_exact_mut(3)
                .zip(band.par_chunks_exact(n))
                .for_each(|(out, p)| out.copy_from_slice(&[byte(p[0]), byte(p[1]), byte(p[2])]));
        }
        Self::new(info.width, info.height, rgb)
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn whole(&self) -> Window {
        Window {
            x: 0,
            y: 0,
            width: self.width,
            height: self.height,
        }
    }

    /// Partie `[x, y, largeur, hauteur]`, en pixels, amenée à une autre taille. Hors de la
    /// photo, le bord se répète.
    pub fn sampled(&self, [x, y, w, h]: [f64; 4], width: u32, height: u32) -> Self {
        let across = taps(x, w, width, self.width);
        let down = taps(y, h, height, self.height);
        let columns = || across.iter().flatten().map(|(k, _)| *k);
        let first = columns().min().unwrap_or(0) * 3;
        let last = columns().max().unwrap_or(0) * 3 + 3;
        let (stride, wide) = (self.width as usize * 3, width as usize * 3);
        let mut rgb = vec![0u8; wide * height as usize];
        rgb.par_chunks_exact_mut(wide).zip(&down).for_each_init(
            || vec![0.0f32; last - first],
            |line, (out, down)| {
                line.fill(0.0);
                for (row, part) in down {
                    let row = &self.rgb[row * stride..][first..last];
                    for (sum, v) in line.iter_mut().zip(row) {
                        *sum += f32::from(*v) * part;
                    }
                }
                for (out, across) in out.as_chunks_mut::<3>().0.iter_mut().zip(&across) {
                    for (c, out) in out.iter_mut().enumerate() {
                        let part = |(k, w): &(usize, f32)| line[k * 3 + c - first] * w;
                        *out = (across.iter().map(part).sum::<f32>() + 0.5) as u8;
                    }
                }
            },
        );
        Self { width, height, rgb }
    }

    fn resized(&self, width: u32, height: u32) -> Self {
        let whole = [0.0, 0.0, f64::from(self.width), f64::from(self.height)];
        self.sampled(whole, width, height)
    }

    /// La photo à plusieurs échelles, de la plus fine à la plus petite, chacune moitié de
    /// la précédente.
    pub fn levels(self) -> Vec<Self> {
        let mut out = Vec::new();
        if finest(self.width, self.height) == 2 {
            out.push(self.resized(self.width * 2, self.height * 2));
        }
        let mut now = self;
        while now.width.max(now.height) > SMALLEST {
            let half = |n: u32| n.div_ceil(2);
            let next = now.resized(half(now.width), half(now.height));
            out.push(now);
            now = next;
        }
        out.push(now);
        out
    }

    /// Pixels d'une fenêtre, complétés à droite et en bas jusqu'à `width` × `height`.
    pub fn feed(&self, from: Window, width: u32, height: u32, how: Feed) -> Vec<f32> {
        let value = |v: u8| {
            if how.signed {
                (f32::from(v) - 127.5) / 127.5
            } else {
                f32::from(v)
            }
        };
        let (width, height) = (width as usize, height as usize);
        let (inner, rows) = (from.width as usize, from.height as usize);
        let mut out = vec![value(how.edge); width * height * 3];
        for y in 0..rows.min(height) {
            let at = ((from.y as usize + y) * self.width as usize + from.x as usize) * 3;
            let row = &self.rgb[at..at + inner * 3];
            for (x, p) in row.as_chunks::<3>().0.iter().take(width).enumerate() {
                for c in 0..3 {
                    let v = value(p[if how.bgr { 2 - c } else { c }]);
                    let place = if how.planes {
                        (c * height + y) * width + x
                    } else {
                        (y * width + x) * 3 + c
                    };
                    out[place] = v;
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use tp_image_core::raster::{Info, Memory};

    use super::*;

    fn ramp(width: u32, height: u32) -> Picture {
        let byte = |i: u32| (i.wrapping_mul(2_654_435_761) >> 24) as u8;
        Picture::new(width, height, (0..width * height * 3).map(byte).collect()).unwrap()
    }

    #[test]
    fn nothing_is_lost_where_two_windows_meet() {
        for (side, shared) in [(640, 160), (192, 64), (100, 50)] {
            for n in [
                1, 50, 99, 100, 101, 191, 192, 193, 640, 641, 1120, 1121, 2560, 4096,
            ] {
                let all = windows(n, 300, side, shared);
                for w in &all {
                    assert!(w.x + w.width <= n && w.y + w.height <= 300);
                    assert!(w.width <= side && w.height <= side);
                }
                // Tout objet de `shared` pixels est entier quelque part, dans les deux sens.
                for (length, at) in [(n, 0), (300, 1)] {
                    for start in 0..=length.saturating_sub(shared) {
                        let end = (start + shared).min(length);
                        let holds = |w: &Window| {
                            let (a, b) = [(w.x, w.width), (w.y, w.height)][at];
                            a <= start && a + b >= end
                        };
                        assert!(all.iter().any(holds), "{n}, {side}, {start}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_working_file_becomes_ordinary_pixels() {
        let samples = vec![
            0.0,
            1.0,
            0.5,
            0.2, //
            -3.0,
            7.0,
            f32::NAN,
            1.0,
        ];
        let info = Info::new(2, 1, 4, Space::LinearSrgb).unwrap();
        let photo = Picture::read(&mut Memory { info, samples }).unwrap();
        assert_eq!(photo.rgb, [0, 255, 188, 0, 255, 0]);
        let info = Info::new(1, 1, 3, Space::Encoded).unwrap();
        let samples = vec![0.0, 1.0, 0.5];
        let photo = Picture::read(&mut Memory { info, samples }).unwrap();
        assert_eq!(photo.rgb, [0, 255, 128]);
        let info = Info::new(MAX_SIDE + 1, 1, 3, Space::Encoded).unwrap();
        let samples = vec![0.0; info.row_len()];
        assert!(Picture::read(&mut Memory { info, samples }).is_err());
        // Plusieurs bandes de lecture.
        let info = Info::new(3, 200, 3, Space::Encoded).unwrap();
        let samples = (0..1800).map(|i| (i % 256) as f32 / 255.0).collect();
        let photo = Picture::read(&mut Memory { info, samples }).unwrap();
        assert!(
            photo
                .rgb
                .iter()
                .enumerate()
                .all(|(i, v)| *v == (i % 256) as u8)
        );
    }

    #[test]
    fn changing_size_keeps_flat_colours_and_places() {
        let flat = Picture::new(50, 30, [10, 200, 77].repeat(1500)).unwrap();
        for (w, h) in [(100, 60), (25, 15), (7, 5), (256, 256)] {
            let out = flat.resized(w, h);
            assert_eq!(out.size(), (w, h));
            assert!(out.rgb.chunks(3).all(|p| p == [10, 200, 77]));
        }
        // Même taille : mêmes pixels.
        let photo = ramp(40, 30);
        assert_eq!(photo.resized(40, 30).rgb, photo.rgb);
        // Un carré blanc garde sa place, réduit ou agrandi.
        let white = |i: usize| (20..40).contains(&(i % 100)) && (60..80).contains(&(i / 100));
        let rgb = (0..10_000).flat_map(|i| [if white(i) { 255 } else { 0 }; 3]);
        let photo = Picture::new(100, 100, rgb.collect()).unwrap();
        for n in [50, 200] {
            let out = photo.resized(n, n);
            let at = |x: f64, y: f64| {
                let place = |v: f64| (v * f64::from(n)) as usize;
                out.rgb[(place(y) * n as usize + place(x)) * 3]
            };
            assert_eq!((at(0.3, 0.7), at(0.3, 0.3), at(0.7, 0.7)), (255, 0, 0));
        }
        // Un carré pris en partie hors de la photo répète le bord.
        let out = photo.sampled([-50.0, 50.0, 100.0, 100.0], 10, 10);
        assert_eq!(out.rgb[0], 0);
        assert_eq!(out.rgb[(2 * 10 + 7) * 3], 255);
    }

    #[test]
    fn the_scales_go_from_fine_to_tiny() {
        let sizes =
            |w, h| -> Vec<(u32, u32)> { ramp(w, h).levels().iter().map(Picture::size).collect() };
        assert_eq!(
            sizes(1000, 501),
            [
                (2000, 1002),
                (1000, 501),
                (500, 251),
                (250, 126),
                (125, 63),
                (63, 32)
            ]
        );
        assert_eq!(sizes(1300, 100)[0], (1300, 100));
        assert_eq!(sizes(40, 30), [(80, 60), (40, 30)]);
    }

    #[test]
    fn each_model_gets_its_own_layout() {
        let photo = Picture::new(2, 1, vec![1, 2, 3, 4, 5, 6]).unwrap();
        let mut how = Feed {
            planes: true,
            bgr: true,
            signed: false,
            edge: 114,
        };
        let out = photo.feed(photo.whole(), 3, 2, how);
        let e = 114.0;
        assert_eq!(
            out,
            [
                3.0, 6.0, e, e, e, e, 2.0, 5.0, e, e, e, e, 1.0, 4.0, e, e, e, e
            ]
        );
        (how.planes, how.bgr, how.signed, how.edge) = (false, false, true, 0);
        let second = Window {
            x: 1,
            ..photo.whole()
        };
        let second = Window { width: 1, ..second };
        let out = photo.feed(second, 2, 1, how);
        let signed = |v: f32| (v - 127.5) / 127.5;
        assert_eq!(
            out,
            [signed(4.0), signed(5.0), signed(6.0), -1.0, -1.0, -1.0]
        );
    }
}
