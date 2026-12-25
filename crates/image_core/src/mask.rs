//! Masques d'une photo : pinceau, dégradé, ellipse.
//!
//! Positions en fractions de l'image redressée : un masque ne dépend ni de la
//! taille d'affichage, ni du recadrage.

use rayon::prelude::*;
use tp_protocol::adjustments::{Mask, MaskShape, Position, Stroke};

use crate::Result;
use crate::pick::Guide;
use crate::shield::Shield;
use crate::tone::Rgb;

/// Grand côté de la carte où se dessine un pinceau.
const EDGE: f32 = 2048.0;
/// Le même, pour une simple estimation.
const SKETCH: f32 = 256.0;
/// Jusqu'où un pixel rendu va chercher ses voisins, en pixels de la photo : trois pour
/// l'agrandissement, trois pour une rotation.
const REACH: f64 = 6.0;

#[derive(Debug, PartialEq)]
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

#[derive(Debug, PartialEq)]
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

/// Couleur à la limite d'une zone protégée, tenue à `held`. Aux deux bouts, un seul des deux
/// calculs est fait : ce qui vaut autour des personnes ne peut rien changer sur elles.
pub fn mixed(held: f32, around: impl FnOnce() -> Rgb, people: impl FnOnce() -> Rgb) -> Rgb {
    if held <= 0.0 {
        return around();
    }
    if held >= 1.0 {
        return people();
    }
    let (a, b) = (around(), people());
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * held)
}

/// Carte dont les zones débordent de ce que l'agrandissement et la rotation mélangent. Un
/// point protégé le reste alors jusque dans le résultat ; la pente vers le décor recule
/// d'autant. `width` et `height` : taille de la photo.
pub fn widened(shield: &Shield, width: u32, height: u32) -> Result<Shield> {
    let cell = f64::from(width.max(height).max(1)) / f64::from(Shield::EDGE);
    // Une cellule de plus : la force d'un point se lit entre quatre cellules.
    let reach = (REACH / cell).ceil() as usize + 1;
    let (w, h) = shield.size();
    let across = spread(shield.cells(), w as usize, reach);
    Shield::new(w, h, spread(&across, h as usize, reach))
}

/// Plus grande valeur à `reach` cellules au plus, le long de chaque ligne. Rend la carte
/// couchée : la seconde fois, elle se redresse.
fn spread(cells: &[u8], width: usize, reach: usize) -> Vec<u8> {
    let height = cells.len() / width;
    let mut out = vec![0; cells.len()];
    for (y, row) in cells.chunks_exact(width).enumerate() {
        for x in 0..width {
            let near = &row[x.saturating_sub(reach)..(x + reach + 1).min(width)];
            out[x * height + y] = near.iter().fold(0, |a, b| a.max(*b));
        }
    }
    out
}

impl Shade {
    /// `guide` : copie de la photo, pour les zones trouvées d'après ses couleurs. Sans elle,
    /// une telle zone est supposée pleine : c'est le plus prudent.
    pub fn new(mask: &Mask, width: u32, height: u32, guide: Option<&Guide>) -> Self {
        Self::drawn(mask, width, height, EDGE, guide)
    }

    /// Dessin grossier : assez pour savoir où des zones se superposent, et vite fait.
    pub fn sketch(mask: &Mask, width: u32, height: u32) -> Self {
        Self::drawn(mask, width, height, SKETCH, None)
    }

    /// Plein partout.
    pub fn everywhere() -> Self {
        Self {
            shape: Shape::Map {
                width: 1,
                height: 1,
                values: vec![1.0],
            },
            invert: false,
            aspect: [1.0; 2],
        }
    }

    fn drawn(mask: &Mask, width: u32, height: u32, edge: f32, guide: Option<&Guide>) -> Self {
        let long = width.max(height) as f32;
        let aspect = [width as f32 / long, height as f32 / long];
        let place = |p: &Position| [p.0[0] as f32 * aspect[0], p.0[1] as f32 * aspect[1]];
        let found = |values: &dyn Fn(&Guide) -> Vec<f32>| match guide {
            Some(g) => Shape::Map {
                width: g.width,
                height: g.height,
                values: values(g),
            },
            // Pleine dans les deux sens : inversée, elle ne doit pas paraître vide.
            None => Shape::Map {
                width: 1,
                height: 1,
                values: vec![if mask.invert { 0.0 } else { 1.0 }],
            },
        };
        let shape = match &mask.shape {
            MaskShape::Similar {
                at,
                tolerance,
                touching,
            } => found(&|g| {
                let at = at.0.map(|v| v as f32);
                g.similar(at, tolerance.0 as f32, *touching)
            }),
            MaskShape::Sky {} => found(&Guide::sky),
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

    /// Zones protégées d'une photo, pour [`crate::develop::Recipe::protect`]. Une carte
    /// incomplète protège tout.
    pub fn guard(shield: &Shield) -> Self {
        let (width, height) = shield.size();
        let shape = if shield.is_complete() {
            let share = |c: &u8| f32::from(*c) / 255.0;
            Shape::Map {
                width: width as usize,
                height: height as usize,
                values: shield.cells().iter().map(share).collect(),
            }
        } else {
            Shape::Map {
                width: 1,
                height: 1,
                values: vec![1.0],
            }
        };
        Self {
            shape,
            invert: false,
            aspect: [1.0; 2],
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
        Shade::new(&mask.unwrap(), 3000, 2000, None)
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
    fn widened_zones_cover_what_neighbours_reach() {
        // Une photo de 512 sur 256 : deux cellules par pixel, donc treize cellules.
        let (w, h) = Shield::size_for(512, 256).unwrap();
        let mut cells = vec![0u8; (w * h) as usize];
        let at = |x: u32, y: u32| (y * w + x) as usize;
        (cells[at(500, 200)], cells[at(600, 200)], cells[at(0, 0)]) = (255, 90, 255);
        let wide = widened(&Shield::new(w, h, cells).unwrap(), 512, 256).unwrap();
        assert!(
            !wide.is_complete(),
            "seul le cœur décide qu'une carte suffit"
        );
        for (x, y, value) in [
            (500, 200, 255),
            (487, 187, 255),
            (513, 213, 255),
            (514, 200, 0),
            (500, 214, 0),
            (600, 213, 90),
            (13, 13, 255),
            (14, 0, 0),
        ] {
            assert_eq!(wide.cells()[at(x, y)], value, "({x}, {y})");
        }
        // À six pixels de là, dans toutes les directions, tout est encore protégé.
        let shade = Shade::guard(&wide.completed());
        for (dx, dy) in [(6.0, 0.0), (-6.0, 6.0), (0.0, -6.0), (6.0, 6.0)] {
            let (x, y) = (500.5 / 2.0 + dx, 200.5 / 2.0 + dy);
            assert_eq!(shade.at(x / 512.0, y / 256.0), 1.0, "({dx}, {dy})");
        }
    }
}
