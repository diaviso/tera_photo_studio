//! Assemble les tuiles, puis passe de la luminance et des couleurs au rouge, vert, bleu.

use rayon::prelude::*;

use crate::container::{Coded, Photo};
use crate::hevc::{Library, Planes};
use crate::{Error, Result};

/// Tuiles décompressées ensemble : la mémoire reste proche de celle de la photo.
const TOGETHER: usize = 16;

/// Rouge, vert, bleu.
pub enum Pixels {
    Eight(Vec<u8>),
    Sixteen(Vec<u16>),
}

impl Library {
    /// Couleurs de la photo : celles du fichier, sinon celles que dit l'image compressée.
    pub fn coded(&self, file: &[u8], photo: &Photo) -> Result<Coded> {
        match photo.coded {
            Some(coded) => Ok(coded),
            None => {
                let first = photo.tiles.first().ok_or(Error::Damaged)?;
                Ok(self.tile(file, first)?.coded)
            }
        }
    }

    /// Pixels de la photo, tels qu'enregistrés : le redressement vient ensuite.
    pub fn decode(&self, file: &[u8], photo: &Photo) -> Result<Pixels> {
        let mut whole: Option<Planes> = None;
        for (turn, tiles) in photo.tiles.chunks(TOGETHER).enumerate() {
            let read = tiles.par_iter().map(|t| self.tile(file, t));
            for (i, tile) in read.collect::<Result<Vec<_>>>()?.iter().enumerate() {
                if whole.is_none() {
                    whole = Some(canvas(photo, tile)?);
                }
                if let Some(whole) = &mut whole {
                    put(whole, tile, turn * TOGETHER + i, photo.columns)?;
                }
            }
        }
        let whole = whole.ok_or(Error::Damaged)?;
        Ok(match rgb(&whole, photo.coded.unwrap_or(whole.coded))? {
            Pixels::Eight(v) => Pixels::Eight(cut(v, photo)),
            Pixels::Sixteen(v) => Pixels::Sixteen(cut(v, photo)),
        })
    }
}

/// Garde la partie à montrer.
fn cut<T: Copy>(whole: Vec<T>, photo: &Photo) -> Vec<T> {
    let (width, height) = (photo.width as usize, photo.height as usize);
    if (width, height) == photo.stored {
        return whole;
    }
    let (left, top) = photo.corner;
    let lines = whole
        .chunks_exact(photo.stored.0 * 3)
        .skip(top)
        .take(height);
    let kept = lines.flat_map(|l| &l[left * 3..][..width * 3]);
    kept.copied().collect()
}

fn room(len: usize) -> Result<Vec<u16>> {
    let mut v = Vec::new();
    v.try_reserve_exact(len).map_err(|_| Error::Memory)?;
    v.resize(len, 0);
    Ok(v)
}

fn half(n: usize, by: bool) -> usize {
    if by { n.div_ceil(2) } else { n }
}

/// Photo vide, à la taille annoncée. La première tuile doit s'y ranger exactement : ni trou,
/// ni tuile de trop.
fn canvas(photo: &Photo, tile: &Planes) -> Result<Planes> {
    let (width, height) = photo.stored;
    let rows = photo.tiles.len() / photo.columns.max(1);
    let fits = if photo.tiles.len() == 1 {
        (tile.width, tile.height) == (width, height)
            || (tile.width >= width && tile.height >= height && photo.gridded)
    } else {
        width.div_ceil(tile.width) == photo.columns && height.div_ceil(tile.height) == rows
    };
    if !fits {
        return Err(Error::Damaged);
    }
    // Une tuile de taille impaire décalerait les couleurs de ses voisines.
    if let Some((x, y)) = tile.halved
        && ((x && photo.columns > 1 && tile.width % 2 == 1)
            || (y && rows > 1 && tile.height % 2 == 1))
    {
        return Err(Error::Unsupported);
    }
    let colours = match tile.halved {
        Some((x, y)) => half(width, x) * half(height, y),
        None => 0,
    };
    Ok(Planes {
        width,
        height,
        halved: tile.halved,
        bits: tile.bits,
        data: [room(width * height)?, room(colours)?, room(colours)?],
        coded: tile.coded,
    })
}

fn put(whole: &mut Planes, tile: &Planes, index: usize, columns: usize) -> Result<()> {
    // Toutes les tuiles se ressemblent, et ressemblent donc à la première.
    if tile.halved != whole.halved || tile.bits != whole.bits || tile.coded != whole.coded {
        return Err(Error::Unsupported);
    }
    let (column, row) = (index % columns, index / columns);
    let (left, top) = (column * tile.width, row * tile.height);
    for channel in 0..3 {
        let (x, y) = match (channel, whole.halved) {
            (0, _) => (false, false),
            (_, Some(h)) => h,
            (_, None) => continue,
        };
        let (width, height) = (half(whole.width, x), half(whole.height, y));
        let step = half(tile.width, x);
        let (left, top) = (half(left, x), half(top, y));
        let kept = step.min(width.saturating_sub(left));
        let source = tile.data[channel].chunks_exact(step);
        let target = whole.data[channel].chunks_exact_mut(width).skip(top);
        if source.len() < half(tile.height, y) || kept == 0 || top >= height {
            return Err(Error::Damaged);
        }
        for (to, from) in target.zip(source) {
            to[left..left + kept].copy_from_slice(&from[..kept]);
        }
    }
    Ok(())
}

/// Parts du rouge et du bleu dans la luminance (norme H.273).
fn weights(matrix: u16) -> Result<(f32, f32)> {
    Ok(match matrix {
        1 => (0.2126, 0.0722),
        4 => (0.30, 0.11),
        // Non dit : comme le font les appareils et les autres lecteurs.
        2 | 5 | 6 => (0.299, 0.114),
        7 => (0.212, 0.087),
        9 => (0.2627, 0.0593),
        _ => return Err(Error::Unsupported),
    })
}

/// Origine et étendue des valeurs enregistrées.
struct Scale {
    zero: f32,
    span: f32,
}

impl Scale {
    fn light(bits: u32, full: bool) -> Self {
        let one = (1u32 << (bits - 8)) as f32;
        if full {
            Self {
                zero: 0.0,
                span: ((1u32 << bits) - 1) as f32,
            }
        } else {
            Self {
                zero: 16.0 * one,
                span: 219.0 * one,
            }
        }
    }

    fn colour(bits: u32, full: bool) -> Self {
        let one = (1u32 << (bits - 8)) as f32;
        Self {
            zero: 128.0 * one,
            span: if full {
                ((1u32 << bits) - 1) as f32
            } else {
                224.0 * one
            },
        }
    }
}

fn rgb(p: &Planes, coded: Coded) -> Result<Pixels> {
    if p.bits == [8, 8] {
        convert(p, coded, 255.0, |v| v as u8).map(Pixels::Eight)
    } else {
        convert(p, coded, 65_535.0, |v| v as u16).map(Pixels::Sixteen)
    }
}

fn convert<T: Copy + Default + Send>(
    p: &Planes,
    coded: Coded,
    top: f32,
    round: impl Fn(f32) -> T + Sync,
) -> Result<Vec<T>> {
    let mut out = Vec::new();
    let len = p.width * p.height * 3;
    out.try_reserve_exact(len).map_err(|_| Error::Memory)?;
    out.resize(len, T::default());
    // Rouge, vert et bleu enregistrés tels quels, dans l'ordre vert, bleu, rouge.
    let plain = coded.matrix == 0;
    if plain && p.halved != Some((false, false)) {
        return Err(Error::Unsupported);
    }
    let (kr, kb) = if plain {
        (0.0, 0.0)
    } else {
        weights(coded.matrix)?
    };
    let light = Scale::light(p.bits[0], coded.full);
    let colour = if plain {
        Scale::light(p.bits[1], coded.full)
    } else {
        Scale::colour(p.bits[1], coded.full)
    };
    let value = |v: f32| round((v * top).clamp(0.0, top) + 0.5);
    out.par_chunks_exact_mut(p.width * 3)
        .enumerate()
        .for_each_init(
            || [const { Vec::new() }; 2],
            |rows, (y, line)| {
                let lights = &p.data[0][y * p.width..][..p.width];
                for (row, plane) in rows.iter_mut().zip(&p.data[1..]) {
                    colours(p, plane, y, row);
                }
                let (pixels, _) = line.as_chunks_mut::<3>();
                for (x, (pixel, l)) in pixels.iter_mut().zip(lights).enumerate() {
                    let l = (f32::from(*l) - light.zero) / light.span;
                    let read = |row: &Vec<f32>| {
                        row.get(x).map_or(0.0, |v| (v - colour.zero) / colour.span)
                    };
                    let (cb, cr) = (read(&rows[0]), read(&rows[1]));
                    *pixel = if plain {
                        [value(cr), value(l), value(cb)]
                    } else {
                        let r = l + 2.0 * (1.0 - kr) * cr;
                        let b = l + 2.0 * (1.0 - kb) * cb;
                        let g = (l - kr * r - kb * b) / (1.0 - kr - kb);
                        [value(r), value(g), value(b)]
                    };
                }
            },
        );
    Ok(out)
}

/// Une couleur pour chaque point de la ligne `y`. Enregistrée une fois sur deux, elle est
/// placée sur les colonnes paires, à mi-hauteur entre deux lignes : l'usage du HEVC.
fn colours(p: &Planes, plane: &[u16], y: usize, out: &mut Vec<f32>) {
    out.clear();
    let Some((wide, high)) = p.halved else {
        return;
    };
    let (width, height) = (half(p.width, wide), half(p.height, high));
    let row = |y: usize| &plane[y * width..][..width];
    let (near, far) = if high {
        let near = y / 2;
        let far = if y.is_multiple_of(2) {
            near.saturating_sub(1)
        } else {
            (near + 1).min(height - 1)
        };
        (row(near), row(far))
    } else {
        (row(y), row(y))
    };
    let at = |x: usize| f32::from(near[x]).mul_add(0.75, f32::from(far[x]) * 0.25);
    if wide {
        out.extend((0..p.width).map(|x| {
            let left = at(x / 2);
            if x % 2 == 0 {
                left
            } else {
                (left + at((x / 2 + 1).min(width - 1))) / 2.0
            }
        }));
    } else {
        out.extend((0..width).map(at));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn one(l: u16, cb: u16, cr: u16, bits: u32, coded: Coded) -> [f32; 3] {
        let planes = Planes {
            width: 1,
            height: 1,
            halved: Some((true, true)),
            bits: [bits; 2],
            data: [vec![l], vec![cb], vec![cr]],
            coded,
        };
        match rgb(&planes, coded).unwrap() {
            Pixels::Eight(v) => [v[0], v[1], v[2]].map(|v| f32::from(v) / 255.0),
            Pixels::Sixteen(v) => [v[0], v[1], v[2]].map(|v| f32::from(v) / 65_535.0),
        }
    }

    #[test]
    fn known_colours_come_back() {
        let coded = |matrix, full| Coded {
            primaries: 1,
            transfer: 13,
            matrix,
            full,
        };
        let near = |a: [f32; 3], b: [f32; 3]| {
            assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.007), "{a:?}");
        };
        // Rouge pur, valeurs des normes BT.601 et BT.709.
        near(one(76, 85, 255, 8, coded(6, true)), [1.0, 0.0, 0.0]);
        near(one(81, 90, 240, 8, coded(6, false)), [1.0, 0.0, 0.0]);
        near(one(63, 102, 240, 8, coded(1, false)), [1.0, 0.0, 0.0]);
        near(one(250, 409, 960, 10, coded(1, false)), [1.0, 0.0, 0.0]);
        near(one(235, 128, 128, 8, coded(1, false)), [1.0; 3]);
        assert!(weights(8).is_err());
    }

    #[test]
    fn halved_colours_are_smoothed_between_points() {
        let planes = Planes {
            width: 4,
            height: 4,
            halved: Some((true, true)),
            bits: [8; 2],
            data: [vec![0; 16], vec![0, 100, 0, 100], vec![0; 4]],
            coded: Coded::default(),
        };
        let mut row = Vec::new();
        colours(&planes, &planes.data[1], 1, &mut row);
        assert_eq!(row, [0.0, 50.0, 100.0, 100.0]);
    }
}
