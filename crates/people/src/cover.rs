//! Masque protecteur : des têtes entières, une marge proportionnelle, puis une pente douce
//! vers le décor (docs 05 et 19, ADR-06).
//!
//! Tout s'ajoute, rien ne se retire : une détection, une zone ou une marge de plus ne rend
//! jamais le masque plus petit. Chaque détection compte, même un doublon ou un doute.

use std::collections::BTreeMap;

use rayon::prelude::*;
use tp_image_core::shield::Shield;
use tp_image_core::{Error, Result};
use tp_protocol::ai_worker::MIN_MARGIN;

use crate::found::Found;
use crate::outline::Outline;

/// Pente, en part de la taille de la tête : environ la moitié de la hauteur du masque.
const RAMP: f64 = 0.9;
/// Marge de calcul, en cellules : un point est à moins d'une diagonale des quatre cellules
/// qui l'entourent. Toutes valent 255 autour d'un point protégé, donc il vaut 1 exactement.
const GUARD: f64 = 1.5;
/// Une cellule touche une zone si son centre en est à moins d'une demi-diagonale.
const TOUCH: f64 = 0.75;
/// Les têtes se rangent par taille : chaque rang a la marge de sa plus grande tête.
const RANK: f64 = 1.25;
/// Hauteur d'une enveloppe minimale, en part de la taille de la tête.
const TALL: f64 = 2.2;

/// Zone ajoutée à la main, dans les unités d'un masque de retouche en ellipse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ellipse {
    /// En fractions de la photo entière.
    pub center: [f64; 2],
    /// En part du grand côté de la photo.
    pub radius: [f64; 2],
    /// En degrés.
    pub angle: f64,
}

/// Tout ce qu'il faut protéger.
#[derive(Clone, Copy, Debug, Default)]
pub struct Zones<'a> {
    /// Toutes les détections de visages, doublons et doutes compris.
    pub faces: &'a [Found],
    /// Contours reconnus. Une tête sans contour garde une enveloppe large.
    pub outlines: &'a [Outline],
    /// Personnes sans visage net : leur tête est quelque part en haut.
    pub faceless: &'a [Found],
    pub added: &'a [Ellipse],
}

/// Ellipse droite, dans une unité quelconque, la même dans les deux sens.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Oval {
    pub center: [f64; 2],
    pub radius: [f64; 2],
}

/// Enveloppe minimale d'une tête, même quand son contour est reconnu : elle ne dépend pas de
/// la carte des parties du corps, moins sûre sur les peaux les plus foncées. Un visage de
/// profil est étroit, un visage couché est large : la tête ne l'est pas.
fn tight([x, y, w, h]: [f64; 4]) -> Oval {
    Oval {
        center: [x + w / 2.0, y + h * 0.45],
        radius: [0.95 * w.max(0.85 * h), 1.1 * h.max(0.85 * w)],
    }
}

/// Enveloppe d'une tête dont on ne connaît pas le contour : chignon, chapeau, barbe et cou.
pub(crate) fn wide([x, y, w, h]: [f64; 4]) -> Oval {
    let size = w.max(h);
    Oval {
        center: [x + w / 2.0, y + h / 2.0 - 0.1 * size],
        radius: [1.2 * size, 1.45 * size],
    }
}

/// Haut du corps, où se trouve la tête d'une personne sans visage net. Tout le corps si la
/// personne est couchée.
fn bust([x, y, w, h]: [f64; 4]) -> Oval {
    let part = (0.9 * w).max(0.22 * h).min(h);
    // Autour du rectangle entier, coins compris.
    Oval {
        center: [x + w / 2.0, y + part / 2.0],
        radius: [w, part].map(|side| side * std::f64::consts::FRAC_1_SQRT_2),
    }
}

/// Zones d'un même rang de taille.
struct Layer {
    /// Taille de tête, en cellules, qui fixe la marge et la pente du rang.
    size: f64,
    cells: Vec<bool>,
}

struct Canvas {
    width: usize,
    height: usize,
    layers: BTreeMap<u32, Layer>,
}

impl Canvas {
    fn new((width, height): (u32, u32)) -> Self {
        Self {
            width: width as usize,
            height: height as usize,
            layers: BTreeMap::new(),
        }
    }

    /// Une zone, de fractions de la photo en cellules.
    fn cells(&self, f: &Found) -> [f64; 4] {
        let (w, h) = (self.width as f64, self.height as f64);
        [f.x * w, f.y * h, f.width * w, f.height * h]
    }

    fn layer(&mut self, size: f64) -> &mut Layer {
        let (mut rank, mut top) = (0, 1.0);
        while top < size {
            rank += 1;
            top *= RANK;
        }
        let n = self.width * self.height;
        let new = || Layer {
            size: top,
            cells: vec![false; n],
        };
        self.layers.entry(rank).or_insert_with(new)
    }

    /// Marque toutes les cellules touchées par une ellipse tournée d'un angle de cosinus `c`
    /// et de sinus `s`.
    fn oval(&mut self, oval: Oval, [c, s]: [f64; 2], size: f64) {
        let (width, height) = (self.width, self.height);
        let cells = &mut self.layer(size).cells;
        // Ellipse qui contient la première élargie de `TOUCH` dans toutes les directions.
        let thin = oval.radius[0].min(oval.radius[1]);
        let grown = |r: f64| (1.0 + TOUCH / thin) * r * r + (1.0 + thin / TOUCH) * TOUCH * TOUCH;
        let [a, b] = oval.radius.map(grown);
        let [cx, cy] = oval.center;
        let far = a.max(b).sqrt();
        let first = (cy - far).floor().max(0.0) as usize;
        let last = (cy + far).ceil().clamp(0.0, height as f64) as usize;
        for row in first..last {
            // Points de la ligne dans l'ellipse : p·x² + 2·q·x + r ≤ 0.
            let y = row as f64 + 0.5 - cy;
            let p = c * c / a + s * s / b;
            let q = c * s * y * (1.0 / a - 1.0 / b);
            let r = y * y * (s * s / a + c * c / b) - 1.0;
            let gap = q * q - p * r;
            if gap < 0.0 {
                continue;
            }
            let ends = [-1.0, 1.0].map(|side| cx + (side * gap.sqrt() - q) / p - 0.5);
            let from = ends[0].ceil().max(0.0) as usize;
            let to = (ends[1].floor() + 1.0).clamp(0.0, width as f64) as usize;
            if from < to {
                cells[row * width + from..row * width + to].fill(true);
            }
        }
    }

    fn outline(&mut self, outline: &Outline) {
        let [_, _, w, h] = self.cells(&outline.face);
        let (width, height) = (self.width, self.height);
        let cells = &mut self.layer(w.max(h)).cells;
        let place = |v: f64, n: usize| (v * n as f64).clamp(0.0, n as f64);
        for [left, top, right, bottom] in outline.pieces() {
            let from = place(left, width).floor() as usize;
            let to = place(right, width).ceil() as usize;
            let rows = place(top, height).floor() as usize..place(bottom, height).ceil() as usize;
            for row in rows.filter(|_| from < to) {
                cells[row * width + from..row * width + to].fill(true);
            }
        }
    }

    /// `known` : têtes dont le contour est reconnu.
    fn people(&mut self, faces: &[Found], faceless: &[Found], known: impl Fn(&Found) -> bool) {
        for f in faces {
            let place = self.cells(f);
            let shape = if known(f) { tight(place) } else { wide(place) };
            self.oval(shape, [1.0, 0.0], place[2].max(place[3]));
        }
        for p in faceless {
            let shape = bust(self.cells(p));
            self.oval(shape, [1.0, 0.0], shape.radius[0].min(shape.radius[1]));
        }
    }

    /// Carte finie : chaque rang avec sa marge et sa pente, réunis par le plus fort.
    fn finish(self, margin: f64) -> Vec<u8> {
        let (width, height) = (self.width, self.height);
        let mut out = vec![0u8; width * height];
        for layer in self.layers.values() {
            let inner = margin * layer.size + GUARD;
            let ramp = RAMP * layer.size;
            let Some([x0, y0, x1, y1]) = extent(&layer.cells, width) else {
                continue;
            };
            // Rien ne change au-delà de la pente : seule la partie utile est calculée.
            let far = (inner + ramp).ceil() as usize;
            let (x0, y0) = (x0.saturating_sub(far), y0.saturating_sub(far));
            let (x1, y1) = ((x1 + far).min(width), (y1 + far).min(height));
            let rows = (y0..y1).flat_map(|y| &layer.cells[y * width + x0..y * width + x1]);
            let near = distances(&rows.copied().collect::<Vec<_>>(), x1 - x0);
            out[y0 * width..y1 * width]
                .par_chunks_exact_mut(width)
                .zip(near.par_chunks_exact(x1 - x0))
                .for_each(|(out, near)| {
                    for (out, square) in out[x0..x1].iter_mut().zip(near) {
                        *out = (*out).max(strength(*square, inner, ramp));
                    }
                });
        }
        out
    }
}

/// Plus petit rectangle qui contient toutes les cellules marquées.
fn extent(cells: &[bool], width: usize) -> Option<[usize; 4]> {
    let mut out: Option<[usize; 4]> = None;
    for (y, row) in cells.chunks_exact(width).enumerate() {
        let Some(first) = row.iter().position(|c| *c) else {
            continue;
        };
        let last = row.iter().rposition(|c| *c).unwrap_or(first) + 1;
        let [x0, y0, x1, _] = out.unwrap_or([first, y, last, y]);
        out = Some([x0.min(first), y0, x1.max(last), y + 1]);
    }
    out
}

/// Force à une distance d'une zone, donnée au carré. Le calcul final est entier : elle ne
/// remonte jamais en s'éloignant, ni ne baisse si la marge grandit.
fn strength(square: u64, inner: f64, ramp: f64) -> u8 {
    let away = (square as f64).sqrt() - inner;
    if away <= 0.0 {
        return Shield::FULL;
    }
    // Part de pente restante, de 0 à 1024, puis départ et arrivée adoucis.
    let left = ((1.0 - away / ramp) * 1024.0) as u64;
    ((254 * left * left * (3072 - 2 * left)) >> 30) as u8
}

/// Carré de la distance de chaque cellule à la plus proche cellule marquée. Exact, en
/// nombres entiers (A. Meijster, 2000).
fn distances(marked: &[bool], width: usize) -> Vec<u64> {
    let height = marked.len() / width;
    // Plus loin que toute distance possible.
    let never = (width + height) as i64;
    let mut column: Vec<i64> = marked.iter().map(|m| if *m { 0 } else { never }).collect();
    for i in width..column.len() {
        column[i] = column[i].min(column[i - width] + 1);
    }
    for i in (0..column.len() - width).rev() {
        column[i] = column[i].min(column[i + width] + 1);
    }
    let mut out = vec![0u64; marked.len()];
    let line = |(out, down): (&mut [u64], &[i64])| {
        let to = |x: i64, i: usize| (x - i as i64).pow(2) + down[i].pow(2);
        // Paraboles les plus basses, et la première position où chacune l'emporte.
        let mut lowest: Vec<(usize, i64)> = vec![(0, 0)];
        for i in 1..width {
            while let Some((best, from)) = lowest.last() {
                if to(*from, *best) <= to(*from, i) {
                    break;
                }
                lowest.pop();
            }
            let from = match lowest.last() {
                None => 0,
                Some((best, _)) => {
                    let (b, i) = (*best as i64, i as i64);
                    let rise = i * i - b * b + down[i as usize].pow(2) - down[*best].pow(2);
                    1 + rise / (2 * (i - b))
                }
            };
            if from < width as i64 {
                lowest.push((i, from));
            }
        }
        for (x, out) in out.iter_mut().enumerate().rev() {
            let x = x as i64;
            while lowest.len() > 1 && lowest.last().is_some_and(|(_, from)| *from > x) {
                lowest.pop();
            }
            if let Some((best, _)) = lowest.last() {
                *out = to(x, *best) as u64;
            }
        }
    };
    let rows = out.par_chunks_exact_mut(width);
    rows.zip(column.par_chunks_exact(width)).for_each(line);
    out
}

fn sound(margin: f64) -> Result<f64> {
    if margin.is_finite() {
        Ok(margin.clamp(MIN_MARGIN, 4.0))
    } else {
        Err(Error::Invalid("marge refusée"))
    }
}

fn canvas(size: (u32, u32)) -> Result<Canvas> {
    let cells = Shield::size_for(size.0, size.1).ok_or(Error::Invalid("photo sans surface"))?;
    Ok(Canvas::new(cells))
}

fn shield(canvas: Canvas, margin: f64) -> Result<Shield> {
    let (width, height) = (canvas.width as u32, canvas.height as u32);
    Shield::new(width, height, canvas.finish(margin))
}

/// Masque d'une photo de cette taille. Il reste incomplet, donc protège toute la photo, tant
/// que [`Shield::completed`] n'est pas appelé. Une marge trop petite est relevée.
pub fn draw(size: (u32, u32), zones: &Zones<'_>, margin: f64) -> Result<Shield> {
    let margin = sound(margin)?;
    let mut canvas = canvas(size)?;
    let known = |f: &Found| zones.outlines.iter().any(|o| o.speaks_for(f));
    canvas.people(zones.faces, zones.faceless, known);
    for o in zones.outlines {
        canvas.outline(o);
    }
    let edge = f64::from(Shield::EDGE);
    for e in zones.added {
        let [x, y] = e.center;
        let [a, b] = e.radius;
        let near = [x, y].iter().all(|v| (-1.0..=2.0).contains(v));
        let sized = [a, b].iter().all(|v| (1e-6..=4.0).contains(v));
        if !(near && sized && e.angle.is_finite()) {
            return Err(Error::Invalid("zone ajoutée refusée"));
        }
        let (s, c) = e.angle.to_radians().sin_cos();
        let oval = Oval {
            center: [x * canvas.width as f64, y * canvas.height as f64],
            radius: [a * edge, b * edge],
        };
        canvas.oval(oval, [c, s], 2.0 * a.min(b) * edge / TALL);
    }
    shield(canvas, margin)
}

/// Le moins qu'un masque doit couvrir pour ces visages et ces personnes, contours reconnus
/// ou non. Le cœur y compare le masque rendu par le moteur.
pub(crate) fn least(
    size: (u32, u32),
    faces: &[Found],
    faceless: &[Found],
    margin: f64,
) -> Result<Shield> {
    let mut canvas = canvas(size)?;
    canvas.people(faces, faceless, |_| true);
    shield(canvas, sound(margin)?)
}

#[cfg(test)]
mod tests {
    use tp_image_core::mask::Shade;

    use super::*;

    /// Suite fixe de nombres entre 0 et 1.
    struct Dice(u64);

    impl Dice {
        fn next(&mut self) -> f64 {
            let next = self.0.wrapping_mul(6_364_136_223_846_793_005);
            self.0 = next.wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 40) as f64 / (1u64 << 24) as f64
        }

        fn between(&mut self, low: f64, high: f64) -> f64 {
            low + self.next() * (high - low)
        }

        fn face(&mut self, size: (u32, u32)) -> Found {
            // De 0,5 % à 60 % du grand côté, debout, de profil ou couché.
            let long = f64::from(size.0.max(size.1));
            loop {
                let h = 0.005 * 120f64.powf(self.next()) * long;
                let w = h * self.between(0.45, 1.5);
                let (x, y) = (self.between(-0.05, 1.0), self.between(-0.05, 1.0));
                let (width, height) = (w / f64::from(size.0), h / f64::from(size.1));
                // Dans un ruban, certains visages ne tiendraient pas : on en tire un autre.
                if let Some(f) = Found::new(x, y, width, height, self.between(0.3, 1.0)) {
                    return f;
                }
            }
        }
    }

    const SIZES: [(u32, u32); 5] = [
        (3000, 2000),
        (2000, 3000),
        (900, 900),
        (4096, 520),
        (640, 80),
    ];

    /// Rien de `small` ne dépasse `large`.
    fn covers(large: &Shield, small: &Shield) -> bool {
        large.size() == small.size() && large.cells().iter().zip(small.cells()).all(|(a, b)| a >= b)
    }

    #[test]
    fn distances_are_exact() {
        let mut dice = Dice(3);
        for (w, h, share) in [
            (1, 1, 1.0),
            (1, 30, 0.1),
            (40, 1, 0.1),
            (37, 23, 0.02),
            (50, 41, 0.3),
        ] {
            let mut marked: Vec<bool> = (0..w * h).map(|_| dice.next() < share).collect();
            marked[w * h / 2] = true;
            for (i, fast) in distances(&marked, w).into_iter().enumerate() {
                let (x, y) = (i % w, i / w);
                let near = (0..w * h)
                    .filter(|j| marked[*j])
                    .map(|j| (j % w).abs_diff(x).pow(2) as u64 + (j / w).abs_diff(y).pow(2) as u64);
                assert_eq!(fast, near.min().unwrap(), "{w}×{h}, case {i}");
            }
        }
    }

    /// Points d'une tête, autour d'un visage de centre (0, 0) et de côtés 1 × 1 : crâne et
    /// cheveux, oreilles, barbe, cou. Proportions larges.
    fn head(profile: f64) -> Vec<[f64; 2]> {
        let turn = |i: u32| f64::from(i) * std::f64::consts::TAU / 48.0;
        let ring = move |cx: f64, cy: f64, a: f64, b: f64| {
            (0..48).map(move |i| [cx + a * turn(i).cos(), cy + b * turn(i).sin()])
        };
        let mut out: Vec<[f64; 2]> = ring(0.35 * profile, -0.12, 0.72, 0.8).collect();
        out.extend(ring(0.0, 0.5, 0.45, 0.28));
        out.extend([[-0.68, 0.0], [0.68, 0.0], [-0.68, -0.2], [0.68, -0.2]]);
        out.extend([[-0.38, 0.9], [0.38, 0.9], [0.0, 0.95], [0.0, 0.0]]);
        out
    }

    #[test]
    fn the_mask_is_never_smaller_than_the_head() {
        let mut dice = Dice(1);
        let mut tried = 0;
        for size in SIZES.iter().cycle().take(60) {
            let (w, h) = (f64::from(size.0), f64::from(size.1));
            let mut face = dice.face(*size);
            // Un visage de face : largeur, 78 % de la hauteur. De profil, 55 %.
            let profile = [0.0, -1.0, 1.0][tried % 3];
            let share = if profile == 0.0 { 0.78 } else { 0.55 };
            face.width = face.height * h * share / w;
            let zones = Zones {
                faces: &[face],
                ..Zones::default()
            };
            let masks = [
                draw(*size, &zones, MIN_MARGIN).unwrap(),
                least(*size, &[face], &[], MIN_MARGIN).unwrap(),
            ];
            assert!(
                covers(&masks[0], &masks[1]),
                "l'enveloppe large contient l'autre"
            );
            for mask in masks {
                let shade = Shade::guard(&mask.completed());
                let [cx, cy] = face.center();
                for [u, v] in head(profile) {
                    let (x, y) = (cx + u * face.width, cy + v * face.height);
                    if (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) {
                        assert_eq!(shade.at(x as f32, y as f32), 1.0, "{face:?} en {u}, {v}");
                        tried += 1;
                    }
                }
            }
            tried += 1;
        }
        assert!(tried > 5000, "{tried}");
    }

    #[test]
    fn nothing_added_ever_uncovers_anything() {
        let mut dice = Dice(7);
        for size in SIZES.iter().cycle().take(40) {
            let mut faces: Vec<Found> = (0..3).map(|_| dice.face(*size)).collect();
            let mut faceless = vec![dice.face(*size)];
            let mut added = Vec::new();
            let mut margin = MIN_MARGIN;
            let mut before = draw(*size, &Zones::default(), margin).unwrap();
            assert!(before.is_empty());
            for step in 0..8 {
                match step % 4 {
                    0 => faces.push(dice.face(*size)),
                    1 => margin += dice.between(0.0, 0.1),
                    2 => faceless.push(dice.face(*size)),
                    _ => added.push(Ellipse {
                        center: [dice.next(), dice.next()],
                        radius: [dice.between(0.001, 0.3), dice.between(0.001, 0.3)],
                        angle: dice.between(-180.0, 180.0),
                    }),
                }
                let zones = Zones {
                    faces: &faces,
                    outlines: &[],
                    faceless: &faceless,
                    added: &added,
                };
                let after = draw(*size, &zones, margin).unwrap();
                assert!(covers(&after, &before), "étape {step}");
                before = after;
            }
        }
    }

    #[test]
    fn an_added_zone_covers_exactly_the_ellipse_drawn() {
        let mut dice = Dice(5);
        for size in SIZES.iter().cycle().take(30) {
            let e = Ellipse {
                center: [dice.next(), dice.next()],
                radius: [dice.between(0.001, 0.3), dice.between(0.001, 0.3)],
                angle: dice.between(-180.0, 180.0),
            };
            // Le même masque que celui dessiné dans l'écran de retouche.
            let mask = serde_json::from_value(serde_json::json!({
                "shape": {"kind": "radial", "center": e.center, "radius_x": e.radius[0],
                    "radius_y": e.radius[1], "angle": e.angle, "feather": 0},
                "invert": false, "disabled": false, "adjustments": {}
            }))
            .unwrap();
            let drawn = Shade::new(&mask, size.0, size.1, None);
            let zones = Zones {
                added: &[e],
                ..Zones::default()
            };
            let shade = Shade::guard(&draw(*size, &zones, 0.0).unwrap().completed());
            for _ in 0..4000 {
                let (x, y) = (dice.next() as f32, dice.next() as f32);
                assert!(
                    drawn.at(x, y) == 0.0 || shade.at(x, y) == 1.0,
                    "{e:?} {x} {y}"
                );
            }
        }
    }

    #[test]
    fn the_slope_is_outside_and_smooth() {
        let face = Found::new(0.45, 0.4, 0.1, 0.2, 0.9).unwrap();
        let zones = Zones {
            faces: &[face],
            ..Zones::default()
        };
        let mask = draw((2000, 2000), &zones, MIN_MARGIN).unwrap();
        // À droite du centre, sur une ligne : plein, puis pente, puis rien.
        let row: Vec<u8> = mask.cells()[512 * 1024 + 512..512 * 1024 + 1024].to_vec();
        assert!(row.windows(2).all(|p| p[0] >= p[1] && p[0] - p[1] <= 3));
        let full = row.iter().filter(|v| **v == 255).count() as f64;
        let slope = row.iter().filter(|v| (1..255).contains(*v)).count() as f64;
        // Taille de tête : 204,8 cellules, au rang de 217,4 au plus.
        assert!((1.2 * 204.8 + 0.12 * 204.8..1.2 * 204.8 + 0.12 * 256.0 + 4.0).contains(&full));
        assert!((0.8 * 204.8..0.9 * 256.0).contains(&slope), "{slope}");
        assert_eq!(row[511], 0);
        assert!(!mask.is_complete());
    }

    #[test]
    fn the_same_zones_always_give_the_same_bytes() {
        let mut dice = Dice(11);
        let faces: Vec<Found> = (0..40).map(|_| dice.face((3000, 2000))).collect();
        let bytes = |faces: &[Found], threads: usize| {
            let zones = Zones {
                faces,
                faceless: &faces[..5],
                ..Zones::default()
            };
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
            let draw = || draw((3000, 2000), &zones, 0.2).unwrap().encode();
            pool.unwrap().install(draw)
        };
        let first = bytes(&faces, 1);
        assert_eq!(bytes(&faces, 8), first);
        // Même en double, même dans un autre ordre.
        let mut twice = [faces.clone(), faces[5..].to_vec()].concat();
        twice[5..].reverse();
        assert_eq!(bytes(&twice, 4), first);
    }

    #[test]
    fn a_person_seen_from_behind_gets_a_large_zone_on_top() {
        // Debout, puis couchée.
        for (w, h, inside, outside) in [
            (0.1, 0.8, [0.5, 0.1], [0.5, 0.7]),
            (0.6, 0.15, [0.02, 0.5], [0.5, 4.0]),
            // À moitié cachée : la boîte est plus étroite que la tête n'est haute.
            (0.03, 0.8, [0.5, 0.2], [0.5, 0.8]),
        ] {
            let person = Found::new(0.2, 0.1, w, h, 0.9).unwrap();
            let zones = Zones {
                faceless: &[person],
                ..Zones::default()
            };
            let mask = draw((1000, 1000), &zones, MIN_MARGIN).unwrap();
            let shade = Shade::guard(&mask.completed());
            let at = |[u, v]: [f64; 2]| shade.at((0.2 + u * w) as f32, (0.1 + v * h) as f32);
            assert_eq!(at(inside), 1.0);
            assert_eq!(at([0.02, 0.02]), 1.0);
            assert_eq!(at([0.98, 0.02]), 1.0);
            assert!(at(outside) < 1.0);
        }
    }

    #[test]
    fn senseless_requests_are_refused() {
        let size = (300, 200);
        let zone = Ellipse {
            center: [0.5, 0.5],
            radius: [0.1, 0.1],
            angle: 0.0,
        };
        let with = |e: Ellipse, margin: f64| {
            let zones = Zones {
                added: &[e],
                ..Zones::default()
            };
            draw(size, &zones, margin)
        };
        assert!(with(zone, 0.12).is_ok());
        assert!(with(zone, f64::NAN).is_err());
        assert!(draw((0, 9), &Zones::default(), 0.12).is_err());
        for bad in [
            Ellipse {
                radius: [0.0, 0.1],
                ..zone
            },
            Ellipse {
                radius: [0.1, f64::INFINITY],
                ..zone
            },
            Ellipse {
                center: [f64::NAN, 0.5],
                ..zone
            },
            Ellipse {
                center: [0.5, 40.0],
                ..zone
            },
            Ellipse {
                angle: f64::NAN,
                ..zone
            },
        ] {
            assert!(with(bad, 0.12).is_err());
        }
        // Une marge trop petite, ou négative, vaut la marge minimale.
        assert_eq!(with(zone, -5.0).unwrap(), with(zone, MIN_MARGIN).unwrap());
    }
}
