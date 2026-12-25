//! Réparations au pinceau : poussières, rayures, détails gênants (classe E du doc 19).
//!
//! Une zone peinte est remplacée par un autre endroit de la même photo : rien n'est inventé.
//! Avec `Heal`, la différence de couleur au bord est étalée dans la zone, le raccord ne se voit
//! pas. Le calcul se fait sur la photo entière, avant tout réglage : l'aperçu réduit et le
//! résultat montrent le même morceau.

use std::sync::Arc;

use rayon::prelude::*;
use tp_protocol::adjustments::{Repair, RepairKind};

use crate::Result;
use crate::color::{decode, encode};
use crate::geometry::Rect;
use crate::mask::Shade;
use crate::raster::Rows;
use crate::tone::Rgb;

/// Côté d'un morceau, en pixels : un long trait est réparé bout à bout.
const PIECE: f32 = 768.0;
/// Bord observé autour de la zone.
const RING: (f32, f32) = (4.0, 24.0);
/// Distances essayées pour trouver un morceau, en rayons du pinceau.
const AWAY: [f32; 7] = [2.4, 3.2, 4.5, 6.5, 9.0, 13.0, 19.0];
const TURNS: usize = 16;
/// Côté de la partie de photo où l'on cherche.
const SEARCH: f32 = 3000.0;
/// Rayon du pinceau dans l'image de recherche : au-delà, elle est réduite.
const FINE: f32 = 10.0;

/// Trait en pixels de la photo.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    points: Vec<[f32; 2]>,
    radius: f32,
    soft: f32,
}

impl Line {
    /// Force du pinceau en ce point, de 0 à 1.
    fn at(&self, x: f32, y: f32) -> f32 {
        let mut near = f32::INFINITY;
        for i in 0..self.points.len().saturating_sub(1).max(1) {
            let a = self.points[i];
            let b = self.points[(i + 1).min(self.points.len() - 1)];
            let d = [b[0] - a[0], b[1] - a[1]];
            let p = [x - a[0], y - a[1]];
            let n = (d[0] * d[0] + d[1] * d[1]).max(1e-9);
            let t = ((p[0] * d[0] + p[1] * d[1]) / n).clamp(0.0, 1.0);
            let (dx, dy) = (p[0] - d[0] * t, p[1] - d[1] * t);
            near = near.min(dx * dx + dy * dy);
        }
        let t = ((self.radius - near.sqrt()) / self.soft).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Le même trait, en bouts qui se suivent.
    fn pieces(&self) -> Vec<Self> {
        let mut close = vec![self.points[0]];
        for w in self.points.windows(2) {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            let n = (d[0].hypot(d[1]) / (PIECE / 2.0)).ceil().max(1.0) as usize;
            let part = |i: usize| i as f32 / n as f32;
            close.extend((1..=n).map(|i| [w[0][0] + d[0] * part(i), w[0][1] + d[1] * part(i)]));
        }
        let mut out: Vec<Vec<[f32; 2]>> = vec![vec![close[0]]];
        for p in close.into_iter().skip(1) {
            let Some(now) = out.last_mut() else { break };
            let wide = |i: usize| {
                let v = now.iter().map(|q| q[i]).chain([p[i]]);
                v.clone().fold(f32::MIN, f32::max) - v.fold(f32::MAX, f32::min)
            };
            if now.len() > 1 && wide(0).max(wide(1)) > PIECE {
                let last = now[now.len() - 1];
                out.push(vec![last, p]);
            } else {
                now.push(p);
            }
        }
        let same = |points| Self {
            points,
            ..self.clone()
        };
        out.into_iter().map(same).collect()
    }

    /// Partie de la photo que ce trait peut changer.
    fn rect(&self, (width, height): (u32, u32)) -> Option<Rect> {
        let side = |i: usize, n: u32| {
            let v = self.points.iter().map(|p| p[i]);
            let low = v.clone().fold(f32::MAX, f32::min) - self.radius;
            let high = v.fold(f32::MIN, f32::max) + self.radius;
            let (a, b) = (low.floor().max(0.0), high.ceil().min(n as f32));
            (b > a).then_some((a as u32, (b - a) as u32))
        };
        let ((x, w), (y, h)) = (side(0, width)?, side(1, height)?);
        Some(Rect {
            x,
            y,
            width: w,
            height: h,
        })
    }
}

/// Un bout de réparation demandé.
#[derive(Clone, Debug, PartialEq)]
struct Wish {
    kind: RepairKind,
    line: Line,
    /// Écart jusqu'au morceau repris, en pixels. Rien : le meilleur est cherché.
    from: Option<[i32; 2]>,
    opacity: f32,
}

/// Pixels prêts à poser sur la photo.
#[derive(Debug)]
struct Piece {
    rect: Rect,
    force: Vec<f32>,
    rgb: Vec<Rgb>,
}

impl Piece {
    /// Pose ce morceau sur la partie `r`, canaux entrelacés.
    fn cover(&self, r: Rect, channels: usize, out: &mut [f32]) {
        let own = self.rect;
        let (x0, x1) = (own.x.max(r.x), own.right().min(r.right()));
        let (y0, y1) = (own.y.max(r.y), own.bottom().min(r.bottom()));
        for y in y0..y1 {
            for x in x0..x1 {
                let k = ((y - own.y) * own.width + x - own.x) as usize;
                let force = self.force[k];
                if force > 0.0 {
                    let at =
                        ((y - r.y) as usize * r.width as usize + (x - r.x) as usize) * channels;
                    for (v, to) in out[at..at + 3].iter_mut().zip(self.rgb[k]) {
                        *v += (to - *v) * force;
                    }
                }
            }
        }
    }

    /// Le même morceau sur la photo réduite de moitié.
    fn halved(&self, (width, height): (u32, u32)) -> Self {
        let r = self.rect;
        let (x, y) = (r.x / 2, r.y / 2);
        let rect = Rect {
            x,
            y,
            width: r.right().div_ceil(2) - x,
            height: r.bottom().div_ceil(2) - y,
        };
        let (mut force, mut rgb) = (Vec::new(), Vec::new());
        for j in rect.y..rect.bottom() {
            for i in rect.x..rect.right() {
                let (mut sum, mut color, mut count) = (0.0f32, [0.0f32; 3], 0.0f32);
                for (px, py) in [(0, 0), (1, 0), (0, 1), (1, 1)].map(|d| (i * 2 + d.0, j * 2 + d.1))
                {
                    if px >= width || py >= height {
                        continue;
                    }
                    count += 1.0;
                    let inside = px >= r.x && px < r.right() && py >= r.y && py < r.bottom();
                    if inside {
                        let k = ((py - r.y) * r.width + px - r.x) as usize;
                        let f = self.force[k];
                        sum += f;
                        color = std::array::from_fn(|c| color[c] + self.rgb[k][c] * f);
                    }
                }
                force.push(sum / count.max(1.0));
                rgb.push(color.map(|v| if sum > 0.0 { v / sum } else { 0.0 }));
            }
        }
        Self { rect, force, rgb }
    }
}

/// Réparations d'une photo, prêtes à poser. Vide : rien à réparer.
#[derive(Clone, Debug, Default)]
pub struct Patches {
    native: (u32, u32),
    pieces: Vec<(Wish, Arc<Piece>)>,
    /// Zones protégées au moment du calcul.
    protect: Option<Arc<Shade>>,
}

impl Patches {
    /// Calcule ce que `repairs` demande. Ce que `self` sait déjà n'est pas refait : ajouter une
    /// retouche ne recalcule pas les précédentes.
    pub fn follow(
        &mut self,
        source: &mut dyn Rows,
        repairs: &[Repair],
        protect: Option<&Arc<Shade>>,
    ) -> Result<()> {
        let info = source.info();
        let native = (info.width, info.height);
        let same = match (&self.protect, protect) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
            _ => false,
        };
        if !same || self.native != native {
            *self = Self {
                native,
                pieces: Vec::new(),
                protect: protect.cloned(),
            };
        }
        let wishes = wishes(repairs, native);
        let kept = self.pieces.iter().zip(&wishes);
        let kept = kept.take_while(|((done, _), wish)| done == *wish).count();
        self.pieces.truncate(kept);
        for wish in wishes.into_iter().skip(kept) {
            if let Some(piece) = self.piece(source, &wish)? {
                self.pieces.push((wish, Arc::new(piece)));
            } else {
                // Hors de la photo : gardé vide, pour que la suite reste reconnue.
                let rect = Rect {
                    x: 0,
                    y: 0,
                    width: 0,
                    height: 0,
                };
                let empty = Piece {
                    rect,
                    force: Vec::new(),
                    rgb: Vec::new(),
                };
                self.pieces.push((wish, Arc::new(empty)));
            }
        }
        Ok(())
    }

    /// Vrai si ces réparations sont celles de `repairs`, calculées avec les mêmes personnes.
    pub fn is_for(&self, repairs: &[Repair], protect: Option<&Arc<Shade>>) -> bool {
        let same = match (&self.protect, protect) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
            _ => false,
        };
        let wishes = wishes(repairs, self.native);
        let known = self
            .pieces
            .iter()
            .zip(&wishes)
            .all(|((done, _), w)| done == w);
        same && self.pieces.len() == wishes.len() && known
    }

    /// Morceaux à l'échelle d'une photo réduite `depth` fois de moitié.
    pub fn level(&self, depth: u32) -> Overlay {
        let mut pieces: Vec<Arc<Piece>> = self.pieces.iter().map(|(_, p)| p.clone()).collect();
        pieces.retain(|p| p.rect.area() > 0);
        let mut size = self.native;
        for _ in 0..depth {
            pieces = pieces
                .par_iter()
                .map(|p| Arc::new(p.halved(size)))
                .collect();
            size = (size.0.div_ceil(2), size.1.div_ceil(2));
        }
        Overlay { pieces }
    }

    /// Partie de la photo, réparations précédentes comprises.
    fn read(&self, source: &mut dyn Rows, r: Rect) -> Result<Vec<Rgb>> {
        let channels = source.info().channels as usize;
        let mut v = vec![0.0; r.area() as usize * channels];
        source.read_rect(r, &mut v)?;
        for (_, piece) in &self.pieces {
            piece.cover(r, channels, &mut v);
        }
        Ok(v.chunks_exact(channels)
            .map(|p| [encode(p[0]), encode(p[1]), encode(p[2])])
            .collect())
    }

    /// La même partie, réduite `step` fois par moyenne.
    fn small(&self, source: &mut dyn Rows, r: Rect, step: u32) -> Result<Small> {
        let (w, h) = ((r.width / step) as usize, (r.height / step) as usize);
        let mut rgb = Vec::with_capacity(w * h);
        for y in 0..h as u32 {
            let band = Rect {
                x: r.x,
                y: r.y + y * step,
                width: w as u32 * step,
                height: step,
            };
            let pixels = self.read(source, band)?;
            let mut row = vec![[0.0f32; 3]; w];
            for (k, p) in pixels.iter().enumerate() {
                let slot = &mut row[k % band.width as usize / step as usize];
                *slot = std::array::from_fn(|c| slot[c] + p[c]);
            }
            let n = (step * step) as f32;
            rgb.extend(row.into_iter().map(|c| c.map(|v| v / n)));
        }
        Ok(Small {
            origin: (r.x, r.y),
            step,
            width: w,
            height: h,
            rgb,
        })
    }

    fn held(&self, x: f32, y: f32) -> f32 {
        let (w, h) = (self.native.0 as f32, self.native.1 as f32);
        self.protect.as_ref().map_or(0.0, |p| p.at(x / w, y / h))
    }

    fn piece(&self, source: &mut dyn Rows, wish: &Wish) -> Result<Option<Piece>> {
        let (line, native) = (&wish.line, self.native);
        let Some(rect) = line.rect(native) else {
            return Ok(None);
        };
        let from = match wish.from {
            Some(from) => Some(from),
            None => self.nearest(source, line, rect)?,
        };
        let ring = (line.radius / 2.0).clamp(RING.0, RING.1) as u32;
        let around = rect.grown(ring, native.0, native.1);
        let here = self.read(source, around)?;
        let place = |k: usize, r: Rect| {
            let (x, y) = (k as u32 % r.width + r.x, k as u32 / r.width + r.y);
            (x as f32 + 0.5, y as f32 + 0.5)
        };
        let force: Vec<f32> = (0..here.len())
            .into_par_iter()
            .map(|k| place(k, around))
            .map(|(x, y)| line.at(x, y))
            .collect();
        // Pixels repris ailleurs : ceux qui sortent de la photo ou viennent d'une personne
        // manquent, et la zone est alors comblée par ses bords.
        let mut taken: Vec<Option<Rgb>> = vec![None; here.len()];
        if let Some([dx, dy]) = from {
            let shift =
                |v: u32, d: i32, n: u32| (i64::from(v) + i64::from(d)).clamp(0, i64::from(n));
            let (x0, y0) = (shift(around.x, dx, native.0), shift(around.y, dy, native.1));
            let x1 = shift(around.right(), dx, native.0);
            let y1 = shift(around.bottom(), dy, native.1);
            if x1 > x0 && y1 > y0 {
                let there = Rect {
                    x: x0 as u32,
                    y: y0 as u32,
                    width: (x1 - x0) as u32,
                    height: (y1 - y0) as u32,
                };
                for (k, p) in self.read(source, there)?.into_iter().enumerate() {
                    let (x, y) = place(k, there);
                    if self.held(x, y) > 0.0 {
                        continue;
                    }
                    let (x, y) = (x as i64 - i64::from(dx), y as i64 - i64::from(dy));
                    let (i, j) = (x - i64::from(around.x), y - i64::from(around.y));
                    taken[(j * i64::from(around.width) + i) as usize] = Some(p);
                }
            }
        }
        let filled = match wish.kind {
            RepairKind::Heal => healed(&here, &taken, &force, around.width as usize),
            // Une copie simple laisse la photo telle quelle là où rien n'est repris.
            RepairKind::Clone => {
                let both = taken.iter().zip(&here);
                both.map(|(t, h)| t.unwrap_or(*h)).collect()
            }
        };
        let (mut out, mut rgb) = (Vec::new(), Vec::new());
        for y in rect.y..rect.bottom() {
            for x in rect.x..rect.right() {
                let k = ((y - around.y) * around.width + x - around.x) as usize;
                out.push(force[k] * wish.opacity);
                rgb.push(filled[k].map(|v| decode(v.clamp(0.0, 1.5))));
            }
        }
        Ok(Some(Piece {
            rect,
            force: out,
            rgb,
        }))
    }

    /// Endroit proche dont le bord ressemble le plus à celui de la zone.
    fn nearest(&self, source: &mut dyn Rows, line: &Line, rect: Rect) -> Result<Option<[i32; 2]>> {
        let step = (line.radius / FINE).floor().max(1.0) as u32;
        let reach = ((SEARCH - rect.width.max(rect.height) as f32) / 2.0)
            .min(line.radius * AWAY[AWAY.len() - 1])
            .max(line.radius * AWAY[1]);
        let ring = (line.radius / 2.0).clamp(RING.0, RING.1);
        let area = rect.grown((reach + ring) as u32 + step, self.native.0, self.native.1);
        if area.width < step || area.height < step {
            return Ok(None);
        }
        let seen = self.small(source, area, step)?;
        // Points du bord, et de la zone, sur la petite image.
        let (mut edge, mut inside) = (Vec::new(), Vec::new());
        let close = rect.grown(ring as u32 + 1, self.native.0, self.native.1);
        let wide = Line {
            radius: line.radius + ring,
            soft: 1.0,
            points: line.points.clone(),
        };
        for j in 0..seen.height {
            for i in 0..seen.width {
                let (x, y) = seen.place(i, j);
                let (px, py) = (x as u32, y as u32);
                let near = (close.x..close.right()).contains(&px)
                    && (close.y..close.bottom()).contains(&py);
                if !near || wide.at(x, y) == 0.0 {
                    continue;
                }
                if line.at(x, y) > 0.0 {
                    inside.push((i, j));
                } else {
                    edge.push((i, j));
                }
            }
        }
        if edge.len() < 8 {
            return Ok(None);
        }
        let thin = |v: Vec<(usize, usize)>, most: usize| {
            let every = v.len().div_ceil(most).max(1);
            v.into_iter().step_by(every).collect::<Vec<_>>()
        };
        let (edge, inside) = (thin(edge, 900), thin(inside, 500));
        let mut tries = Vec::new();
        for (n, away) in AWAY.iter().enumerate() {
            let away = away * line.radius;
            if away > reach {
                break;
            }
            for t in 0..TURNS {
                // Un demi-pas de plus un tour sur deux : les directions ne se répètent pas.
                let turn = (t as f32 + (n % 2) as f32 / 2.0) * std::f32::consts::TAU / TURNS as f32;
                let cells = |v: f32| (v * away / step as f32).round() as i32;
                tries.push((away, [cells(turn.cos()), cells(turn.sin())]));
            }
        }
        let score = |&(away, d): &(f32, [i32; 2])| -> Option<f32> {
            for &(i, j) in &inside {
                let (x, y) = seen.shifted(i, j, d)?;
                let (x, y) = seen.place(x, y);
                if line.at(x, y) > 0.0 || self.held(x, y) > 0.0 {
                    return None;
                }
            }
            let (mut sum, mut square, mut n) = ([0.0f32; 3], [0.0f32; 3], 0.0f32);
            for &(i, j) in &edge {
                let Some((x, y)) = seen.shifted(i, j, d) else {
                    continue;
                };
                let (a, b) = (seen.at(i, j), seen.at(x, y));
                for c in 0..3 {
                    let e = a[c] - b[c];
                    sum[c] += e;
                    square[c] += e * e;
                }
                n += 1.0;
            }
            if n < edge.len() as f32 / 2.0 {
                return None;
            }
            // La différence de teinte se corrige ; celle du dessin, non.
            let shape: f32 = (0..3).map(|c| square[c] / n - (sum[c] / n).powi(2)).sum();
            let tint: f32 = (0..3).map(|c| (sum[c] / n).powi(2)).sum();
            Some(shape + tint * 0.15 + away / line.radius * 1e-6)
        };
        let scores: Vec<Option<f32>> = tries.par_iter().map(score).collect();
        let best = scores
            .iter()
            .zip(&tries)
            .filter_map(|(s, t)| Some(((*s)?, t.1)));
        let best = best.min_by(|a, b| a.0.total_cmp(&b.0));
        Ok(best.map(|(_, d)| d.map(|v| v * step as i32)))
    }
}

/// Morceaux à poser sur l'image lue, à son échelle.
#[derive(Clone, Debug, Default)]
pub struct Overlay {
    pieces: Vec<Arc<Piece>>,
}

impl Overlay {
    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// Vrai si la partie `r` est concernée.
    pub fn touches(&self, r: Rect) -> bool {
        self.pieces.iter().any(|p| {
            let o = p.rect;
            o.x < r.right() && r.x < o.right() && o.y < r.bottom() && r.y < o.bottom()
        })
    }

    pub fn cover(&self, r: Rect, channels: usize, out: &mut [f32]) {
        for piece in &self.pieces {
            piece.cover(r, channels, out);
        }
    }
}

/// Partie de photo réduite, où l'on cherche un morceau.
struct Small {
    origin: (u32, u32),
    step: u32,
    width: usize,
    height: usize,
    rgb: Vec<Rgb>,
}

impl Small {
    fn at(&self, i: usize, j: usize) -> Rgb {
        self.rgb[j * self.width + i]
    }

    /// Centre de ce point, en pixels de la photo.
    fn place(&self, i: usize, j: usize) -> (f32, f32) {
        let one = |v: usize, from: u32| from as f32 + (v as f32 + 0.5) * self.step as f32;
        (one(i, self.origin.0), one(j, self.origin.1))
    }

    fn shifted(&self, i: usize, j: usize, d: [i32; 2]) -> Option<(usize, usize)> {
        let x = usize::try_from(i as i64 + i64::from(d[0])).ok()?;
        let y = usize::try_from(j as i64 + i64::from(d[1])).ok()?;
        (x < self.width && y < self.height).then_some((x, y))
    }
}

fn wishes(repairs: &[Repair], (width, height): (u32, u32)) -> Vec<Wish> {
    let long = width.max(height) as f32;
    let mut out = Vec::new();
    for r in repairs.iter().filter(|r| !r.disabled && r.opacity.0 > 0.0) {
        let radius = (r.radius as f32 * long).max(1.0);
        let at = |p: &tp_protocol::adjustments::Position| {
            [p.0[0] as f32 * width as f32, p.0[1] as f32 * height as f32]
        };
        let line = Line {
            points: r.points.iter().map(at).collect(),
            radius,
            soft: (r.feather.0 as f32 * radius).max(1.0),
        };
        if line.points.is_empty() {
            continue;
        }
        let pixels = |v: f64, n: u32| (v * f64::from(n)).round() as i32;
        let from = r.source.as_ref();
        let from = from.map(|p| [pixels(p.0[0], width), pixels(p.0[1], height)]);
        out.extend(line.pieces().into_iter().map(|line| Wish {
            kind: r.kind,
            line,
            from,
            opacity: r.opacity.0 as f32,
        }));
    }
    out
}

/// Morceau repris, plus la différence du bord étalée dans la zone.
fn healed(here: &[Rgb], taken: &[Option<Rgb>], force: &[f32], width: usize) -> Vec<Rgb> {
    let known = here
        .iter()
        .zip(taken)
        .zip(force)
        .map(|((h, t), f)| match t {
            Some(t) if *f == 0.0 => ([h[0] - t[0], h[1] - t[1], h[2] - t[2]], 1.0),
            _ => ([0.0; 3], 0.0),
        });
    let known: Vec<(Rgb, f32)> = known.collect();
    let none = !known.iter().any(|k| k.1 > 0.0);
    // Aucun morceau : la couleur du bord elle-même est étalée.
    let bare = here
        .iter()
        .zip(force)
        .map(|(h, f)| (*h, f32::from(*f == 0.0)));
    let bare: Vec<(Rgb, f32)> = bare.collect();
    let missing = none
        || taken
            .iter()
            .zip(force)
            .any(|(t, f)| t.is_none() && *f > 0.0);
    let plain = missing.then(|| spread(&bare, width));
    let gap = if none {
        Vec::new()
    } else {
        spread(&known, width)
    };
    (0..here.len())
        .map(|k| match (taken[k], gap.get(k)) {
            (Some(t), Some(g)) => std::array::from_fn(|c| t[c] + g[c]),
            _ => plain.as_ref().map_or(here[k], |p| p[k]),
        })
        .collect()
}

/// Étale les valeurs connues vers les inconnues, du plus grossier au plus fin.
fn spread(known: &[(Rgb, f32)], width: usize) -> Vec<Rgb> {
    let height = known.len() / width;
    let coarse = if width.max(height) > 1 {
        let (w, h) = (width.div_ceil(2), height.div_ceil(2));
        let mut small = vec![([0.0f32; 3], 0.0f32); w * h];
        for (k, (v, weight)) in known.iter().enumerate() {
            let slot = &mut small[k / width / 2 * w + k % width / 2];
            slot.0 = std::array::from_fn(|c| slot.0[c] + v[c] * weight);
            slot.1 += weight;
        }
        for s in &mut small {
            if s.1 > 0.0 {
                s.0 = s.0.map(|v| v / s.1);
                s.1 = s.1.min(1.0);
            }
        }
        Some((spread(&small, w), w, h))
    } else {
        None
    };
    let mut out: Vec<Rgb> = known.iter().map(|k| k.0).collect();
    let Some((coarse, w, h)) = coarse else {
        return out;
    };
    for (k, (v, weight)) in known.iter().enumerate() {
        if *weight >= 1.0 {
            continue;
        }
        let place = |i: usize, n: usize| {
            let at = ((i as f32 + 0.5) / 2.0 - 0.5).clamp(0.0, (n - 1) as f32);
            let low = at as usize;
            (low, (low + 1).min(n - 1), at - low as f32)
        };
        let ((x0, x1, fx), (y0, y1, fy)) = (place(k % width, w), place(k / width, h));
        out[k] = std::array::from_fn(|c| {
            let line = |y: usize| {
                let (a, b) = (coarse[y * w + x0][c], coarse[y * w + x1][c]);
                a + (b - a) * fx
            };
            let from = line(y0) + (line(y1) - line(y0)) * fy;
            from + (v[c] - from) * weight
        });
    }
    // Quelques passes adoucissent les marches laissées par les moitiés successives.
    for _ in 0..12 {
        let before = out.clone();
        for (k, (_, weight)) in known.iter().enumerate() {
            if *weight >= 1.0 {
                continue;
            }
            let (x, y) = (k % width, k / width);
            let four = [
                y * width + x.saturating_sub(1),
                y * width + (x + 1).min(width - 1),
                y.saturating_sub(1) * width + x,
                (y + 1).min(height - 1) * width + x,
            ];
            out[k] = std::array::from_fn(|c| four.iter().map(|i| before[*i][c]).sum::<f32>() / 4.0);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::raster::{Info, Space};
    use serde_json::json;

    const W: u32 = 600;
    const H: u32 = 400;

    struct Photo(Vec<f32>);

    impl Rows for Photo {
        fn info(&self) -> Info {
            Info::new(W, H, 3, Space::LinearSrgb).unwrap()
        }
        fn read(&mut self, y: u32, out: &mut [f32]) -> Result<()> {
            let at = y as usize * W as usize * 3;
            out.copy_from_slice(&self.0[at..at + out.len()]);
            Ok(())
        }
    }

    /// Dégradé rayé : une matière qui se répète, une lumière qui change.
    fn plain(x: u32, y: u32) -> Rgb {
        let light = 0.3 + 0.3 * x as f32 / W as f32 + 0.1 * y as f32 / H as f32;
        let line = if (y / 4).is_multiple_of(2) { 0.03 } else { 0.0 };
        [light + line, light, light * 0.8].map(decode)
    }

    fn photo(spoiled: impl Fn(u32, u32) -> bool) -> Photo {
        let pixels = (0..H).flat_map(|y| (0..W).map(move |x| (x, y)));
        Photo(
            pixels
                .flat_map(|(x, y)| {
                    if spoiled(x, y) {
                        [0.9, 0.0, 0.0]
                    } else {
                        plain(x, y)
                    }
                })
                .collect(),
        )
    }

    fn repairs(v: serde_json::Value) -> Vec<Repair> {
        serde_json::from_value(v).unwrap()
    }

    fn one(kind: &str, points: &[[f64; 2]], radius: f64, source: serde_json::Value) -> Vec<Repair> {
        repairs(
            json!([{"kind": kind, "points": points, "radius": radius, "feather": 0.2,
            "opacity": 1, "source": source, "disabled": false}]),
        )
    }

    fn shown(source: &mut Photo, patches: &Patches) -> Vec<f32> {
        let all = Rect {
            x: 0,
            y: 0,
            width: W,
            height: H,
        };
        let mut out = vec![0.0; source.0.len()];
        source.read(0, &mut out).unwrap();
        patches.level(0).cover(all, 3, &mut out);
        out
    }

    /// Plus grand écart, en valeurs codées, avec la photo intacte.
    fn worst(pixels: &[f32]) -> f32 {
        let gap = |(k, p): (usize, &[f32; 3])| {
            let want = plain(k as u32 % W, k as u32 / W);
            (0..3)
                .map(|c| (encode(p[c]) - encode(want[c])).abs())
                .fold(0.0, f32::max)
        };
        pixels
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .map(gap)
            .fold(0.0, f32::max)
    }

    #[test]
    fn a_spot_and_a_long_scratch_disappear() {
        let spot = |x: u32, y: u32| x.abs_diff(300).pow(2) + y.abs_diff(200).pow(2) < 64;
        let scratch = |x: u32, y: u32| y.abs_diff(100 + x / 10) < 2 && (30..570).contains(&x);
        for (spoiled, wanted) in [
            (
                &spot as &dyn Fn(u32, u32) -> bool,
                one("heal", &[[0.5, 0.5]], 0.024, json!(null)),
            ),
            (
                &scratch,
                one("heal", &[[0.04, 0.256], [0.96, 0.393]], 0.012, json!(null)),
            ),
        ] {
            let mut source = photo(spoiled);
            assert!(worst(&source.0) > 0.4);
            let mut patches = Patches::default();
            patches.follow(&mut source, &wanted, None).unwrap();
            assert!(patches.is_for(&wanted, None));
            let done = shown(&mut source, &patches);
            assert!(worst(&done) < 0.06, "{}", worst(&done));
        }
    }

    #[test]
    fn only_the_painted_place_changes_and_a_copy_is_exact() {
        let mut source = photo(|_, _| false);
        let wanted = one("clone", &[[0.5, 0.5]], 0.05, json!([0.2, 0.0]));
        let mut patches = Patches::default();
        patches.follow(&mut source, &wanted, None).unwrap();
        let done = shown(&mut source, &patches);
        let at = |v: &[f32], x: u32, y: u32| v[(y * W + x) as usize * 3];
        assert!((at(&done, 300, 200) - at(&source.0, 420, 200)).abs() < 1e-5);
        for (k, (a, b)) in done.iter().zip(&source.0).enumerate() {
            let (x, y) = ((k / 3) as u32 % W, (k / 3) as u32 / W);
            if x.abs_diff(300).pow(2) + y.abs_diff(200).pow(2) > 31 * 31 {
                assert_eq!(a, b, "({x}, {y})");
            }
        }
    }

    #[test]
    fn nothing_is_ever_taken_from_a_protected_person() {
        // Tout sauf une bande étroite est protégé : aucun morceau n'est permis.
        let shape = json!({"shape": {"kind": "linear", "from": [0.5, 0.0], "to": [0.501, 0.0]},
            "invert": false, "disabled": false, "adjustments": {}});
        let shade = Arc::new(Shade::new(
            &serde_json::from_value(shape).unwrap(),
            W,
            H,
            None,
        ));
        let face = |x: u32, _: u32| x < 300;
        let mut source = photo(face);
        // Le morceau demandé vient de la personne : la zone se comble par ses bords.
        for source_at in [json!([-0.4, 0.0]), json!(null)] {
            let wanted = one("heal", &[[0.8, 0.5]], 0.03, source_at);
            let mut patches = Patches::default();
            patches.follow(&mut source, &wanted, Some(&shade)).unwrap();
            let done = shown(&mut source, &patches);
            let k = (200 * W + 480) as usize * 3;
            assert!(done[k + 1] > 0.1, "rouge recopié : {:?}", &done[k..k + 3]);
            assert!(!patches.is_for(&wanted, None));
        }
        let wanted = one("clone", &[[0.8, 0.5]], 0.03, json!([-0.4, 0.0]));
        let mut patches = Patches::default();
        patches.follow(&mut source, &wanted, Some(&shade)).unwrap();
        let done = shown(&mut source, &patches);
        assert_eq!(worst(&done[..]).to_bits(), worst(&source.0).to_bits());
    }

    #[test]
    fn adding_a_repair_keeps_the_others_and_a_smaller_view_agrees() {
        let mut source = photo(|x, y| x.abs_diff(300) < 6 && y.abs_diff(200) < 6);
        let mut wanted = one("heal", &[[0.5, 0.5]], 0.03, json!(null));
        let mut patches = Patches::default();
        patches.follow(&mut source, &wanted, None).unwrap();
        let first = Arc::clone(&patches.pieces[0].1);
        wanted.extend(one("heal", &[[0.2, 0.2]], 0.02, json!(null)));
        patches.follow(&mut source, &wanted, None).unwrap();
        assert!(Arc::ptr_eq(&first, &patches.pieces[0].1));
        // Moitié de la photo réparée, ou réparation de la moitié : la même image.
        let half = |v: &[f32]| -> Vec<f32> {
            let at = |x: u32, y: u32, c: usize| v[(y * W + x) as usize * 3 + c];
            let mut out = Vec::new();
            for y in 0..H / 2 {
                for x in 0..W / 2 {
                    for c in 0..3 {
                        let (x, y) = (x * 2, y * 2);
                        out.push(
                            (at(x, y, c) + at(x + 1, y, c) + at(x, y + 1, c) + at(x + 1, y + 1, c))
                                / 4.0,
                        );
                    }
                }
            }
            out
        };
        let exact = half(&shown(&mut source, &patches));
        let mut quick = half(&source.0);
        let all = Rect {
            x: 0,
            y: 0,
            width: W / 2,
            height: H / 2,
        };
        patches.level(1).cover(all, 3, &mut quick);
        let gap = exact
            .iter()
            .zip(&quick)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(gap < 0.08, "{gap}");
        // Une réparation retirée ne laisse rien.
        patches.follow(&mut source, &[], None).unwrap();
        assert!(patches.level(0).is_empty());
    }
}
