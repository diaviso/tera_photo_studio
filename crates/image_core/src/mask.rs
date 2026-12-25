//! Masques d'une photo : pinceau, dégradé, ellipse.
//!
//! Positions en fractions de l'image redressée : un masque ne dépend ni de la
//! taille d'affichage, ni du recadrage.

use rayon::prelude::*;
use tp_protocol::adjustments::{Mask, MaskShape, Position, Stroke};

use crate::{Error, Result};

/// Grand côté de la carte où se dessine un pinceau.
const EDGE: f32 = 2048.0;
/// Le même, pour une simple estimation.
const SKETCH: f32 = 256.0;

enum Shape {
    /// Carte calculée une fois, puis interpolée.
    Map {
        width: usize,
        height: usize,
        values: Vec<f32>,
    },
    Linear {
        from: [f32; 2],
        step: [f32; 2],
    },
    Radial {
        center: [f32; 2],
        turn: [f32; 2],
        radius: [f32; 2],
        inner: f32,
    },
}

pub struct Shade {
    shape: Shape,
    invert: bool,
    /// Côtés de l'image, le plus grand valant 1.
    aspect: [f32; 2],
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Shade {
    pub fn new(mask: &Mask, width: u32, height: u32) -> Self {
        Self::drawn(mask, width, height, EDGE)
    }

    /// Dessin grossier : assez pour savoir où des zones se superposent, et vite fait.
    pub fn sketch(mask: &Mask, width: u32, height: u32) -> Self {
        Self::drawn(mask, width, height, SKETCH)
    }

    /// Plein partout.
    pub fn everywhere() -> Self {
        Self::map(1, 1, vec![1.0])
    }

    fn map(width: usize, height: usize, values: Vec<f32>) -> Self {
        let shape = Shape::Map {
            width,
            height,
            values,
        };
        Self {
            shape,
            invert: false,
            aspect: [1.0; 2],
        }
    }

    fn drawn(mask: &Mask, width: u32, height: u32, edge: f32) -> Self {
        let long = width.max(height) as f32;
        let aspect = [width as f32 / long, height as f32 / long];
        let place = |p: &Position| [p.0[0] as f32 * aspect[0], p.0[1] as f32 * aspect[1]];
        let shape = match &mask.shape {
            MaskShape::Brush { strokes } => brush(strokes, aspect, edge),
            MaskShape::Linear { from, to } => {
                let (a, b) = (place(from), place(to));
                let d = [b[0] - a[0], b[1] - a[1]];
                let n = (d[0] * d[0] + d[1] * d[1]).max(1e-9);
                Shape::Linear {
                    from: a,
                    step: [d[0] / n, d[1] / n],
                }
            }
            MaskShape::Radial {
                center,
                radius_x,
                radius_y,
                angle,
                feather,
            } => {
                let (s, c) = (angle.0 as f32).to_radians().sin_cos();
                Shape::Radial {
                    center: place(center),
                    turn: [c, s],
                    radius: [*radius_x as f32, *radius_y as f32],
                    inner: 1.0 - feather.0 as f32,
                }
            }
        };
        Self {
            shape,
            invert: mask.invert,
            aspect,
        }
    }

    /// Force du masque au point (x, y), en fractions de l'image.
    pub fn at(&self, x: f32, y: f32) -> f32 {
        let p = [x * self.aspect[0], y * self.aspect[1]];
        let v = match &self.shape {
            Shape::Map {
                width,
                height,
                values,
            } => sample(values, *width, *height, x, y),
            Shape::Linear { from, step } => {
                let t = (p[0] - from[0]) * step[0] + (p[1] - from[1]) * step[1];
                1.0 - smooth(t)
            }
            Shape::Radial {
                center,
                turn,
                radius,
                inner,
            } => {
                let d = [p[0] - center[0], p[1] - center[1]];
                let u = (d[0] * turn[0] + d[1] * turn[1]) / radius[0];
                let v = (d[1] * turn[0] - d[0] * turn[1]) / radius[1];
                let r = u.hypot(v);
                smooth((1.0 - r) / (1.0 - inner).max(1e-3))
            }
        };
        if self.invert { 1.0 - v } else { v }
    }
}

/// Carte des personnes d'une photo redressée : 255 protège entièrement, 0 pas du tout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cover {
    width: u32,
    height: u32,
    values: Vec<u8>,
}

const COVER: &[u8; 8] = b"TPCOVER1";
/// Côtés permis à une carte.
const COVER_SIDE: std::ops::RangeInclusive<u32> = 1..=4096;
/// Taille du plus grand fichier de carte.
pub const MAX_COVER: u64 = 16 + 4096 * 4096;

impl Cover {
    pub fn new(width: u32, height: u32, values: Vec<u8>) -> Result<Self> {
        let known = COVER_SIDE.contains(&width) && COVER_SIDE.contains(&height);
        if !known || values.len() as u64 != u64::from(width) * u64::from(height) {
            return Err(Error::Invalid("carte des personnes refusée"));
        }
        Ok(Self {
            width,
            height,
            values,
        })
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let refused = Error::Invalid("carte des personnes illisible");
        let Some((head, values)) = bytes.split_at_checked(16) else {
            return Err(refused);
        };
        let side =
            |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        if !head.starts_with(COVER) {
            return Err(refused);
        }
        Self::new(side(8), side(12), values.to_vec())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let sides = [self.width.to_le_bytes(), self.height.to_le_bytes()].concat();
        [COVER.as_slice(), &sides, &self.values].concat()
    }

    /// Vrai si la carte a la forme de la photo, à un point près : une carte couchée sur une
    /// photo debout protégerait les mauvais pixels.
    pub fn fits(&self, width: u32, height: u32) -> bool {
        let across = u64::from(self.width) * u64::from(height);
        let down = u64::from(self.height) * u64::from(width);
        across.abs_diff(down) <= u64::from(width.max(height))
    }

    /// Vrai si au moins un point est entièrement protégé.
    pub fn protects(&self) -> bool {
        self.values.contains(&255)
    }

    pub fn shade(&self) -> Shade {
        let values = self.values.iter().map(|v| f32::from(*v) / 255.0).collect();
        Shade::map(self.width as usize, self.height as usize, values)
    }
}

/// Valeur d'une carte au point (x, y), en fractions, entre ses quatre voisines.
pub fn sample(values: &[f32], width: usize, height: usize, x: f32, y: f32) -> f32 {
    let px = (x * width as f32 - 0.5).clamp(0.0, (width - 1) as f32);
    let py = (y * height as f32 - 0.5).clamp(0.0, (height - 1) as f32);
    let (x0, y0) = (px as usize, py as usize);
    let (x1, y1) = ((x0 + 1).min(width - 1), (y0 + 1).min(height - 1));
    let (fx, fy) = (px - x0 as f32, py - y0 as f32);
    let get = |x: usize, y: usize| values[y * width + x];
    let top = get(x0, y0) + (get(x1, y0) - get(x0, y0)) * fx;
    let low = get(x0, y1) + (get(x1, y1) - get(x0, y1)) * fx;
    top + (low - top) * fy
}

fn brush(strokes: &[Stroke], aspect: [f32; 2], edge: f32) -> Shape {
    let width = (aspect[0] * edge).round().max(1.0) as usize;
    let height = (aspect[1] * edge).round().max(1.0) as usize;
    let mut values = vec![0.0f32; width * height];
    // Chaque trait, en pixels de la carte.
    let lines: Vec<(Vec<[f32; 2]>, f32, f32, bool)> = strokes
        .iter()
        .map(|s| {
            let at = |p: &Position| [p.0[0] as f32 * width as f32, p.0[1] as f32 * height as f32];
            let radius = (s.radius as f32 * edge).max(0.5);
            let soft = (s.feather.0 as f32 * radius).max(1.0);
            (s.points.iter().map(at).collect(), radius, soft, s.erase)
        })
        .collect();
    values
        .par_chunks_exact_mut(width)
        .enumerate()
        .for_each(|(y, row)| {
            let cy = y as f32 + 0.5;
            let mut near = vec![f32::INFINITY; width];
            for (points, radius, soft, erase) in &lines {
                near.fill(f32::INFINITY);
                let mut span = (width, 0usize);
                let ends = |i: usize| (points[i], points[(i + 1).min(points.len() - 1)]);
                for i in 0..points.len().saturating_sub(1).max(1) {
                    let (a, b) = ends(i);
                    if cy < a[1].min(b[1]) - radius || cy > a[1].max(b[1]) + radius {
                        continue;
                    }
                    let from = (a[0].min(b[0]) - radius).max(0.0) as usize;
                    let to = ((a[0].max(b[0]) + radius).max(0.0) as usize + 1).min(width);
                    let d = [b[0] - a[0], b[1] - a[1]];
                    let n = (d[0] * d[0] + d[1] * d[1]).max(1e-9);
                    for (x, near) in near.iter_mut().enumerate().take(to).skip(from) {
                        let p = [x as f32 + 0.5 - a[0], cy - a[1]];
                        let t = ((p[0] * d[0] + p[1] * d[1]) / n).clamp(0.0, 1.0);
                        let (dx, dy) = (p[0] - d[0] * t, p[1] - d[1] * t);
                        *near = near.min(dx * dx + dy * dy);
                    }
                    span = (span.0.min(from), span.1.max(to));
                }
                for x in span.0..span.1 {
                    let v = smooth((radius - near[x].sqrt()) / soft);
                    row[x] = if *erase {
                        row[x] * (1.0 - v)
                    } else {
                        row[x].max(v)
                    };
                }
            }
        });
    Shape::Map {
        width,
        height,
        values,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shade(shape: serde_json::Value, invert: bool) -> Shade {
        let mask = serde_json::from_value(
            json!({"shape": shape, "invert": invert, "disabled": false, "adjustments": {}}),
        );
        Shade::new(&mask.unwrap(), 3000, 2000)
    }

    #[test]
    fn a_brush_paints_erases_and_fades_at_its_edge() {
        let line = |y: f64, erase| json!({"points": [[0.2, y], [0.8, y]], "radius": 0.05, "feather": 0.5, "erase": erase});
        let one = shade(
            json!({"kind": "brush", "strokes": [line(0.5, false)]}),
            false,
        );
        assert!(one.at(0.5, 0.5) > 0.99);
        assert_eq!(one.at(0.5, 0.65), 0.0);
        assert_eq!(one.at(0.05, 0.5), 0.0);
        let edge = one.at(0.5, 0.5 + 0.0375 * 1.5);
        assert!((0.3..0.7).contains(&edge), "{edge}");
        let both = json!({"kind": "brush", "strokes": [line(0.5, false), line(0.5, true)]});
        assert!(shade(both.clone(), false).at(0.5, 0.5) < 0.01);
        assert!(shade(both, true).at(0.5, 0.5) > 0.99);
        // Un simple point est un rond.
        let dot = json!({"points": [[0.5, 0.5]], "radius": 0.1, "feather": 0, "erase": false});
        let dot = shade(json!({"kind": "brush", "strokes": [dot]}), false);
        assert!(dot.at(0.59, 0.5) > 0.9 && dot.at(0.5, 0.64) > 0.9 && dot.at(0.62, 0.5) < 0.1);
    }

    #[test]
    fn gradients_are_full_on_one_side_and_absent_on_the_other() {
        let sky = shade(
            json!({"kind": "linear", "from": [0.5, 0.2], "to": [0.5, 0.6]}),
            false,
        );
        assert_eq!((sky.at(0.1, 0.1), sky.at(0.9, 0.7)), (1.0, 0.0));
        assert!((sky.at(0.3, 0.4) - 0.5).abs() < 1e-3);
        let shape = json!({"kind": "radial", "center": [0.5, 0.5], "radius_x": 0.3,
            "radius_y": 0.1, "angle": 90, "feather": 0.5});
        let oval = shade(shape, false);
        assert!(oval.at(0.5, 0.5) > 0.99 && oval.at(0.5, 0.85) > 0.0);
        assert_eq!(oval.at(0.65, 0.5), 0.0);
    }

    #[test]
    fn a_map_of_people_keeps_its_shape_and_refuses_anything_else() {
        let mut values = vec![0u8; 60 * 40];
        values[20 * 60 + 30] = 255;
        values[20 * 60 + 31] = 255;
        values[21 * 60 + 30] = 255;
        values[21 * 60 + 31] = 255;
        let cover = Cover::new(60, 40, values).unwrap();
        assert!(cover.protects() && cover.fits(6000, 4000) && cover.fits(5999, 4000));
        assert!(!cover.fits(4000, 6000) && !cover.fits(6000, 3000));
        let shade = cover.shade();
        // Entre quatre points pleins, la protection est exactement entière.
        assert_eq!(shade.at(31.0 / 60.0, 21.0 / 40.0), 1.0);
        assert_eq!(shade.at(0.1, 0.1), 0.0);
        assert_eq!(Shade::everywhere().at(0.3, 0.9), 1.0);

        let bytes = cover.to_bytes();
        assert_eq!(Cover::from_bytes(&bytes).unwrap(), cover);
        let mut other = bytes.clone();
        other[0] = b'X';
        for bad in [&bytes[..bytes.len() - 1], &bytes[..15], &other, &[]] {
            assert!(Cover::from_bytes(bad).is_err());
        }
        assert!(Cover::new(0, 40, Vec::new()).is_err());
        assert!(Cover::new(5000, 1, vec![0; 5000]).is_err());
        assert!(!Cover::new(2, 1, vec![254, 0]).unwrap().protects());
    }
}
