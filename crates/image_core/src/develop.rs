//! Développement d'une photo selon sa recette, sans jamais toucher à l'original.
//!
//! Ordre : détail (pixels voisins), lumière et couleur, zones, cadrage, rendu.
//! L'agrandissement vient après. L'aperçu, le moteur et le contrôle d'export
//! appellent ce même code : ce qu'on voit est ce qu'on obtient.

use std::sync::Arc;

use rayon::prelude::*;
use tp_protocol::adjustments::{Adjustments, Fill, MaskShape};
use tp_protocol::common::PixelSize;

use crate::color::{decode, encode};
use crate::geometry::{Geometry, Rect};
use crate::lut::Lut;
use crate::mask::{Shade, mixed};
use crate::pick::Guide;
use crate::raster::{Info, Rows, Space};
use crate::repair::{Overlay, Patches};
use crate::resample::Plan;
use crate::spatial::{Detail, Maps, Tile, cubic, luma, near};
use crate::tone::{Grade, Look, Rgb, Shot, grade, look, luminance};
use crate::{Error, Result};

/// Côté d'un morceau calculé par un fil.
const TILE: u32 = 256;
/// Mémoire admise pour lire d'un coup la partie utile à plusieurs morceaux.
const AT_ONCE: u64 = 40_000_000;
/// Grand côté des cartes réduites.
const MAP_EDGE: u32 = 1024;

/// Mesures de la photo entière dont certains réglages ont besoin.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub mean: Option<f32>,
    /// Taille du rouge et du bleu par rapport au vert.
    pub aberration: Option<[f32; 2]>,
    /// Position des carrés de compression JPEG, si on en voit.
    pub grid: Option<[u32; 2]>,
    pub maps: Option<Maps>,
    /// Copie réduite, pour les zones trouvées d'après les couleurs.
    guide: Option<Arc<Guide>>,
    /// Réparations de la recette, calculées sur la photo entière.
    patches: Patches,
    looked: [bool; 3],
}

impl Facts {
    /// Mesure ce que `a` demande et qui n'est pas encore connu.
    pub fn complete(&mut self, source: &mut dyn Rows, a: &Adjustments) -> Result<()> {
        let positive = |u: Option<tp_protocol::common::Unit>| u.is_some_and(|v| v.0 > 0.0);
        let wide = a.auto_exposure_max_ev.is_some()
            || positive(a.dehaze)
            || a.local_contrast.is_some_and(|v| v.0 != 0.0);
        let picked = |m: &tp_protocol::adjustments::Mask| {
            !m.disabled && matches!(m.shape, MaskShape::Similar { .. } | MaskShape::Sky {})
        };
        if self.guide.is_none() && a.masks.iter().flat_map(|m| &m.0).any(picked) {
            let (pixels, w, h) = reduced(source, MAP_EDGE)?;
            self.guide = Some(Arc::new(Guide::new(&pixels, w, h)));
        }
        if wide && !self.looked[0] {
            self.looked[0] = true;
            let (pixels, w, h) = reduced(source, MAP_EDGE)?;
            let sum: f64 = pixels.iter().map(|c| f64::from(luminance(*c))).sum();
            self.mean = Some((sum / pixels.len() as f64) as f32);
            self.maps = Some(Maps::new(&pixels, w, h));
        }
        if a.chromatic_aberration == Some(true) && !self.looked[1] {
            self.looked[1] = true;
            self.aberration = find_aberration(source)?;
        }
        if positive(a.deblock) && !self.looked[2] {
            self.looked[2] = true;
            self.grid = find_grid(source)?;
        }
        Ok(())
    }
}

impl Facts {
    /// Calcule les réparations de `a`, sans jamais rien reprendre d'une zone protégée.
    pub fn mend(
        &mut self,
        source: &mut dyn Rows,
        a: &Adjustments,
        protect: Option<&Arc<Shade>>,
    ) -> Result<()> {
        let wanted = a.repairs.as_ref().map_or(&[][..], |r| &r.0);
        self.patches.follow(source, wanted, protect)
    }
}

/// Photo entière, réduite et sans opacité.
pub fn reduced(source: &mut dyn Rows, edge: u32) -> Result<(Vec<Rgb>, usize, usize)> {
    let from = source.info();
    let scale = (f64::from(edge) / f64::from(from.width.max(from.height))).min(1.0);
    let side = |n: u32| ((f64::from(n) * scale).round() as u32).max(1);
    let plan = Plan::new(from, side(from.width), side(from.height))?;
    let mut out = Vec::new();
    plan.run(source, &mut |_, _| true, &mut |_, rows| {
        let pixels = rows.chunks_exact(from.channels as usize);
        out.extend(pixels.map(|p| [p[0], p[1], p[2]]));
        Ok(())
    })?;
    Ok((out, plan.to.width as usize, plan.to.height as usize))
}

/// Cherche de combien le rouge et le bleu débordent du vert, loin du centre.
fn find_aberration(source: &mut dyn Rows) -> Result<Option<[f32; 2]>> {
    const SIDE: u32 = 192;
    let info = source.info();
    let (w, h) = (info.width, info.height);
    if w < SIDE * 3 || h < SIDE * 3 {
        return Ok(None);
    }
    let channels = info.channels as usize;
    let mut patches = Vec::new();
    for (fx, fy) in [
        (0, 0),
        (2, 0),
        (0, 2),
        (2, 2),
        (0, 1),
        (2, 1),
        (1, 0),
        (1, 2),
    ] {
        let place = |f: u32, n: u32| 16 + (n - SIDE - 32) / 2 * f;
        let r = Rect {
            x: place(fx, w),
            y: place(fy, h),
            width: SIDE,
            height: SIDE,
        };
        let mut v = vec![0.0; (SIDE * SIDE) as usize * channels];
        source.read_rect(r, &mut v)?;
        let tile = Tile {
            x: r.x,
            y: r.y,
            width: SIDE as usize,
            height: SIDE as usize,
            rgb: v
                .chunks_exact(channels)
                .map(|p| [encode(p[0]), encode(p[1]), encode(p[2])])
                .collect(),
        };
        patches.push(tile);
    }
    let center = [f64::from(w) / 2.0, f64::from(h) / 2.0];
    // Écart entre les contours du vert et ceux d'une couleur agrandie de `k`.
    let gap = |c: usize, k: f32| -> f64 {
        let one = |t: &Tile| -> f64 {
            let n = t.width;
            let mut sum = 0.0f64;
            for y in (12..n - 12).step_by(2) {
                for x in (12..n - 12).step_by(2) {
                    let green = [
                        t.rgb[y * n + x + 1][1] - t.rgb[y * n + x - 1][1],
                        t.rgb[(y + 1) * n + x][1] - t.rgb[(y - 1) * n + x][1],
                    ];
                    if green[0].abs() + green[1].abs() < 0.08 {
                        continue;
                    }
                    let place =
                        |i: usize, start: u32, d: f64| f64::from(start) + i as f64 + 0.5 + d;
                    let (px, py) = (place(x, t.x, 0.0), place(y, t.y, 0.0));
                    let k = f64::from(k);
                    let at = |dx: f64, dy: f64| {
                        let sx = near(center[0] + (px + dx - center[0]) * k, t.x, n);
                        let sy = near(center[1] + (py + dy - center[1]) * k, t.y, n);
                        cubic(|x, y| t.rgb[y * n + x][c], &sx, &sy)
                    };
                    let other = [at(1.0, 0.0) - at(-1.0, 0.0), at(0.0, 1.0) - at(0.0, -1.0)];
                    sum += f64::from((other[0] - green[0]).abs() + (other[1] - green[1]).abs());
                }
            }
            sum
        };
        patches.par_iter().map(one).collect::<Vec<_>>().iter().sum()
    };
    // Au plus quelques pixels dans les coins.
    let reach = 4.0 / w.hypot_half(h);
    let mut found = [1.0f32; 2];
    for (slot, c) in [(0, 0), (1, 2)] {
        let (mut best, mut width) = (1.0f32, reach / 2.0);
        let start = gap(c, 1.0);
        let mut least = start;
        for _ in 0..5 {
            for k in [
                best - 2.0 * width,
                best - width,
                best + width,
                best + 2.0 * width,
            ] {
                let g = gap(c, k);
                if g < least {
                    (least, best) = (g, k);
                }
            }
            width /= 2.0;
        }
        // Un gain trop faible n'est pas une preuve.
        if least < start * 0.97 {
            found[slot] = best;
        }
    }
    Ok((found != [1.0; 2]).then_some(found))
}

trait HalfDiagonal {
    fn hypot_half(self, other: u32) -> f32;
}

impl HalfDiagonal for u32 {
    fn hypot_half(self, other: u32) -> f32 {
        (self as f32).hypot(other as f32) / 2.0
    }
}

/// Cherche le quadrillage de 8 pixels laissé par la compression.
fn find_grid(source: &mut dyn Rows) -> Result<Option<[u32; 2]>> {
    let info = source.info();
    let (w, channels) = (info.width as usize, info.channels as usize);
    if info.width < 64 || info.height < 64 {
        return Ok(None);
    }
    let mut steps = [[0.0f64; 8]; 2];
    let bands = (info.height / 33).min(24);
    let mut rows = vec![0.0; 33 * info.row_len()];
    for b in 0..bands {
        let y0 = (info.height - 33) / bands.max(1) * b;
        source.read(y0, &mut rows)?;
        let y: Vec<f32> = rows
            .par_chunks_exact(channels)
            .map(|p| luma([encode(p[0]), encode(p[1]), encode(p[2])]))
            .collect();
        for j in 1..33 {
            for x in 1..w {
                let here = y[j * w + x];
                // Une vraie marche d'image compte peu : on plafonne.
                let cap = |v: f32| f64::from(v.abs().min(0.04));
                steps[0][x % 8] += cap(here - y[j * w + x - 1]);
                steps[1][(y0 as usize + j) % 8] += cap(here - y[(j - 1) * w + x]);
            }
        }
    }
    let phase = |s: &[f64; 8]| {
        let best = (0..8).max_by(|a, b| s[*a].total_cmp(&s[*b])).unwrap_or(0);
        let others = (s.iter().sum::<f64>() - s[best]) / 7.0;
        (s[best] > others * 1.05 && others > 0.0).then_some(best as u32)
    };
    Ok(phase(&steps[0]).zip(phase(&steps[1])).map(|(x, y)| [x, y]))
}

/// Recette sans ce qui change d'un endroit à l'autre de la photo : netteté, défloutage, zones
/// et réparations. C'est la référence du contrôle (doc 05).
pub fn uniform(a: &Adjustments) -> Adjustments {
    Adjustments {
        sharpen_amount: None,
        sharpen_radius_px: None,
        sharpen_threshold: None,
        deblur: None,
        masks: None,
        repairs: None,
        ..a.clone()
    }
}

/// Recette et ce qu'elle suppose connu.
#[derive(Clone)]
pub struct Recipe<'a> {
    pub adjustments: &'a Adjustments,
    /// Température notée par l'appareil : RAW seulement.
    pub kelvin: Option<f64>,
    pub lut: Option<Lut>,
    /// Zones protégées, où les traitements réservés au décor ne s'appliquent pas (doc 19).
    pub protect: Option<Arc<Shade>>,
    /// Ce que ces zones reçoivent à la place. Rien : ni netteté, ni défloutage, ni zone.
    pub people: Option<&'a Adjustments>,
    /// Toute la photo tournée, pour choisir son cadre.
    pub uncropped: bool,
}

impl<'a> Recipe<'a> {
    pub fn new(adjustments: &'a Adjustments) -> Self {
        Self {
            adjustments,
            kelvin: None,
            lut: None,
            protect: None,
            people: None,
            uncropped: false,
        }
    }
}

struct Grain {
    amount: f32,
    seed: u32,
    cell: f32,
}

struct Zone {
    shade: Shade,
    grade: Grade,
    fill: Option<Fill>,
}

type Zones = Vec<Zone>;

fn zones(a: &Adjustments, (width, height): (u32, u32), guide: Option<&Guide>) -> Zones {
    let masks = a.masks.iter().flat_map(|m| &m.0).filter(|m| !m.disabled);
    masks
        .map(|m| (m, Grade::local(&m.adjustments)))
        .filter(|(m, g)| !g.is_neutral() || m.fill.is_some())
        .map(|(m, grade)| Zone {
            shade: Shade::new(m, width, height, guide),
            grade,
            fill: m.fill,
        })
        .collect()
}

/// Opacité laissée par les zones transparentes.
fn left(zones: &Zones, [x, y]: [f32; 2]) -> f32 {
    let clear = zones
        .iter()
        .filter(|z| matches!(z.fill, Some(Fill::Transparent {})));
    clear.map(|z| 1.0 - z.shade.at(x, y)).product()
}

/// Passe `c` par chaque zone, dans l'ordre.
fn through(zones: &Zones, mut c: Rgb, [x, y]: [f32; 2]) -> Rgb {
    for zone in zones {
        let part = zone.shade.at(x, y);
        if part > 0.0 {
            let to = match zone.fill {
                Some(Fill::Color { red, green, blue }) => {
                    [red, green, blue].map(|v| decode(v.0 as f32))
                }
                _ => zone.grade.apply(c),
            };
            c = std::array::from_fn(|i| c[i] + (to[i] - c[i]) * part);
        }
    }
    c
}

fn zones_clear(a: &Adjustments) -> bool {
    let mut masks = a.masks.iter().flat_map(|m| &m.0);
    masks.any(|m| !m.disabled && matches!(m.fill, Some(Fill::Transparent {})))
}

/// Recette prête à calculer, pour la photo entière ou une réduction de moitié répétée.
pub struct Developer {
    geometry: Geometry,
    detail: Detail,
    mend: Overlay,
    grade: Grade,
    zones: Zones,
    /// Une zone rend une partie de la photo transparente.
    clears: bool,
    /// Zones locales telles que les personnes protégées les reçoivent.
    held: Zones,
    look: Look,
    vignette: f32,
    grain: Option<Grain>,
    protect: Option<Arc<Shade>>,
    native: (u32, u32),
    /// Taille de l'image lue, et sa proportion.
    level: (u32, u32),
    scale: f64,
    /// Partie lue quand les pixels sont recopiés.
    taken: Rect,
    size: (u32, u32),
}

impl Developer {
    pub fn new(r: &Recipe<'_>, native: (u32, u32), facts: &Arc<Facts>, depth: u32) -> Result<Self> {
        let a = r.adjustments;
        if let Some(p) = r.people
            && (r.protect.is_none() || uniform(p) != uniform(a))
        {
            return Err(Error::Invalid("recette des personnes refusée"));
        }
        let geometry = if r.uncropped {
            Geometry::uncropped(a, native.0, native.1)
        } else {
            Geometry::new(a, native.0, native.1)?
        };
        let halved = |n: u32| (0..depth).fold(n, |n, _| n.div_ceil(2));
        let level = (halved(native.0), halved(native.1));
        let scale = 0.5f64.powi(depth as i32);
        let s = geometry.size();
        let whole = [0.0, 0.0, f64::from(s.width), f64::from(s.height)];
        let taken = geometry.needed(whole, 0.0, scale, level);
        let size = if geometry.warps() {
            let side = |n: u32| (f64::from(n) * scale).ceil() as u32;
            (side(s.width), side(s.height))
        } else if geometry.turned() {
            (taken.height, taken.width)
        } else {
            (taken.width, taken.height)
        };
        let shot = Shot {
            kelvin: r.kelvin,
            mean: facts.mean,
        };
        let long = s.width.max(s.height) as f32;
        let wanted = a.repairs.as_ref().map_or(&[][..], |r| &r.0);
        if !wanted.is_empty() && !facts.patches.is_for(wanted, r.protect.as_ref()) {
            return Err(Error::Invalid("réparations pas encore calculées"));
        }
        let mend = if wanted.is_empty() {
            Overlay::default()
        } else {
            facts.patches.level(depth)
        };
        Ok(Self {
            mend,
            detail: Detail::new(a, r.people, facts, depth),
            grade: grade(a, shot),
            clears: zones_clear(a),
            zones: zones(a, native, facts.guide.as_deref()),
            held: r
                .people
                .map_or(Zones::new(), |p| zones(p, native, facts.guide.as_deref())),
            look: look(a, r.lut.clone()),
            vignette: a.vignette.map_or(0.0, |v| v.0 as f32),
            grain: a.grain.filter(|g| g.amount.0 > 0.0).map(|g| Grain {
                amount: g.amount.0 as f32,
                seed: g.seed,
                cell: (long / 2600.0).max(1.2),
            }),
            protect: r.protect.clone(),
            geometry,
            native,
            level,
            scale,
            taken,
            size,
        })
    }

    pub fn geometry(&self) -> &Geometry {
        &self.geometry
    }

    /// Taille développée à cette échelle.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Rien à calculer : l'image est la photo.
    pub fn is_neutral(&self) -> bool {
        self.geometry.is_neutral() && self.keeps_pixels()
    }

    /// Canaux rendus : le vide autour d'une photo tournée demande une opacité.
    pub fn channels(&self, from: u32) -> u32 {
        if self.geometry.is_open() || self.clears {
            4
        } else {
            from
        }
    }

    fn keeps_pixels(&self) -> bool {
        self.detail.is_neutral()
            && self.mend.is_empty()
            && self.grade.is_neutral()
            && self.zones.is_empty()
            && self.held.is_empty()
            && self.look.is_neutral()
            && self.vignette == 0.0
            && self.grain.is_none()
    }

    /// Chaque pixel rendu ne dépend que du pixel lu au même endroit du cadre.
    fn stays_in_place(&self) -> bool {
        let (w, h) = self.size;
        self.detail.is_neutral()
            && self.mend.is_empty()
            && !self.geometry.warps()
            && !self.geometry.turned()
            && self.geometry.oriented(0, 0, w, h) == (0, 0)
    }

    /// Pixel lu pour le pixel (i, j), quand ils sont recopiés.
    fn copied(&self, i: u32, j: u32) -> (u32, u32) {
        let (w, h) = self.size;
        let (x, y) = self.geometry.oriented(i, j, w, h);
        (self.taken.x + x, self.taken.y + y)
    }

    /// Où tombe le coin du cadre dans l'image développée à cette échelle, en pixels.
    pub fn shift(&self) -> [f64; 2] {
        if self.geometry.warps() {
            return [0.0; 2];
        }
        let at = |x: f64, y: f64| {
            let [sx, sy] = self.geometry.source(x, y);
            [sx * self.scale, sy * self.scale]
        };
        // Coin de la partie lue le plus proche du coin du cadre.
        let (corner, side) = (at(0.0, 0.0), at(1.0, 0.0));
        let start = |i: usize, from: u32, n: u32| {
            let (low, high) = (f64::from(from), f64::from(from + n));
            if (corner[i] - low).abs() < (corner[i] - high).abs() {
                corner[i] - low
            } else {
                high - corner[i]
            }
        };
        let (dx, dy) = (
            start(0, self.taken.x, self.taken.width),
            start(1, self.taken.y, self.taken.height),
        );
        if (side[0] - corner[0]).abs() > (side[1] - corner[1]).abs() {
            [dx, dy]
        } else {
            [dy, dx]
        }
    }

    fn margin(&self) -> u32 {
        let warp = if self.geometry.warps() { 3 } else { 0 };
        self.detail.margin(self.level.0.max(self.level.1)) + warp
    }

    /// Partie de la photo que demande le rectangle `r`.
    fn needed(&self, r: Rect) -> Rect {
        let exact = if self.geometry.warps() {
            let n = |v: u32| f64::from(v) / self.scale;
            let r = [n(r.x), n(r.y), n(r.right()), n(r.bottom())];
            self.geometry.needed(r, 0.0, self.scale, self.level)
        } else {
            let (a, b) = (
                self.copied(r.x, r.y),
                self.copied(r.right() - 1, r.bottom() - 1),
            );
            let (x, y) = (a.0.min(b.0), a.1.min(b.1));
            Rect {
                x,
                y,
                width: a.0.max(b.0) - x + 1,
                height: a.1.max(b.1) - y + 1,
            }
        };
        exact.grown(self.margin(), self.level.0, self.level.1)
    }

    /// Calcule le rectangle `out` de l'image développée, canaux entrelacés.
    pub fn render(&self, source: &mut dyn Rows, out: Rect) -> Result<Vec<f32>> {
        let info = source.info();
        let channels = info.channels as usize;
        let inside = out.right() <= self.size.0 && out.bottom() <= self.size.1;
        if (info.width, info.height) != self.level || !inside || out.area() == 0 {
            return Err(Error::Invalid("partie d'image refusée"));
        }
        let outs = self.channels(info.channels) as usize;
        let mut result = vec![0.0f32; out.area() as usize * outs];
        if self.is_neutral() {
            source.read_rect(out, &mut result)?;
            return Ok(result);
        }
        if self.stays_in_place() && outs == channels && !self.clears {
            // Lumière et couleur seulement : chaque pixel est calculé où il est lu.
            let (x, y) = (self.taken.x + out.x, self.taken.y + out.y);
            source.read_rect(Rect { x, y, ..out }, &mut result)?;
            let rows = result.par_chunks_exact_mut(out.width as usize * outs);
            rows.zip(out.y..out.bottom()).for_each(|(row, j)| {
                for (p, i) in row.chunks_exact_mut(outs).zip(out.x..) {
                    let place = self.place(self.taken.x + i, self.taken.y + j);
                    let c = self.shaded([p[0], p[1], p[2]], place, i, j);
                    p[..3].copy_from_slice(&c);
                }
            });
            return Ok(result);
        }
        let mut tiles = Vec::new();
        for y in (out.y..out.bottom()).step_by(TILE as usize) {
            for x in (out.x..out.right()).step_by(TILE as usize) {
                tiles.push(Rect {
                    x,
                    y,
                    width: TILE.min(out.right() - x),
                    height: TILE.min(out.bottom() - y),
                });
            }
        }
        let wanted: Vec<Rect> = tiles.iter().map(|t| self.needed(*t)).collect();
        let all = wanted.iter().skip(1).fold(wanted[0], |a, b| a.union(*b));
        let done: Vec<Vec<f32>> = if all.area() <= AT_ONCE {
            let mut pixels = vec![0.0; all.area() as usize * channels];
            source.read_rect(all, &mut pixels)?;
            let cut = |r: &Rect| {
                let mut part = Vec::with_capacity(r.area() as usize * channels);
                for y in r.y..r.bottom() {
                    let at = ((y - all.y) * all.width + r.x - all.x) as usize * channels;
                    part.extend_from_slice(&pixels[at..at + r.width as usize * channels]);
                }
                part
            };
            let work = tiles.par_iter().zip(&wanted);
            work.map(|(t, r)| self.tile(*t, *r, &cut(r), channels))
                .collect()
        } else {
            // Trop grand pour tout lire d'un coup : quelques morceaux à la fois.
            let mut done = Vec::with_capacity(tiles.len());
            for (tiles, wanted) in tiles.chunks(32).zip(wanted.chunks(32)) {
                let mut parts = Vec::with_capacity(tiles.len());
                for r in wanted {
                    let mut part = vec![0.0; r.area() as usize * channels];
                    source.read_rect(*r, &mut part)?;
                    parts.push(part);
                }
                let work = tiles.par_iter().zip(wanted).zip(&parts);
                done.par_extend(work.map(|((t, r), part)| self.tile(*t, *r, part, channels)));
            }
            done
        };
        // Chaque rangée de morceaux est recopiée par un fil.
        let across = out.width.div_ceil(TILE) as usize;
        let row = out.width as usize * outs;
        let rows = result.par_chunks_mut(TILE as usize * row);
        rows.zip(tiles.par_chunks(across).zip(done.par_chunks(across)))
            .for_each(|(result, (tiles, done))| {
                for (t, pixels) in tiles.iter().zip(done) {
                    let (from, wide) = ((t.x - out.x) as usize * outs, t.width as usize * outs);
                    let lines = result.chunks_exact_mut(row).zip(pixels.chunks_exact(wide));
                    for (line, pixels) in lines {
                        line[from..from + wide].copy_from_slice(pixels);
                    }
                }
            });
        Ok(result)
    }

    /// Partie `r` de la photo, après les réglages qui regardent les pixels voisins.
    fn detailed(&self, r: Rect, pixels: &[f32], channels: usize) -> Tile {
        let mut tile = Tile {
            x: r.x,
            y: r.y,
            width: r.width as usize,
            height: r.height as usize,
            rgb: pixels
                .chunks_exact(channels)
                .map(|p| [p[0], p[1], p[2]])
                .collect(),
        };
        self.detail
            .apply(&mut tile, self.level, self.protect.as_deref());
        tile
    }

    /// La même partie, réparée. Une personne protégée garde le calcul fait sans réparation,
    /// même là où la netteté ou le débruitage regardent à côté d'elle.
    fn mended(&self, r: Rect, pixels: &[f32], channels: usize) -> Tile {
        if !self.mend.touches(r) {
            return self.detailed(r, pixels, channels);
        }
        let mut over = pixels.to_vec();
        self.mend.cover(r, channels, &mut over);
        let mut tile = self.detailed(r, &over, channels);
        if let Some(protect) = &self.protect {
            let plain = self.detailed(r, pixels, channels);
            for (k, (c, before)) in tile.rgb.iter_mut().zip(&plain.rgb).enumerate() {
                let (x, y) = (k as u32 % r.width + r.x, k as u32 / r.width + r.y);
                let [x, y] = self.place(x, y);
                let new = *c;
                *c = mixed(protect.at(x, y), || new, || *before);
            }
        }
        tile
    }

    /// Un morceau, à partir de la partie `r` de la photo.
    fn tile(&self, t: Rect, r: Rect, pixels: &[f32], channels: usize) -> Vec<f32> {
        let mut tile = self.mended(r, pixels, channels);
        let alpha: Vec<f32> = if channels == 4 {
            pixels.iter().skip(3).step_by(4).copied().collect()
        } else {
            Vec::new()
        };
        let warps = self.geometry.warps();
        if warps {
            for (i, c) in tile.rgb.iter_mut().enumerate() {
                let a = alpha.get(i).copied().unwrap_or(1.0);
                *c = c.map(|v| encode(v) * a);
            }
        }
        let outs = self.channels(channels as u32) as usize;
        let mut out = Vec::with_capacity(t.area() as usize * outs);
        for j in t.y..t.bottom() {
            for i in t.x..t.right() {
                let (mut c, mut a, at);
                if warps {
                    let n = |v: u32| (f64::from(v) + 0.5) / self.scale;
                    let p = self.geometry.source(n(i), n(j));
                    let x = near(p[0] * self.scale, tile.x, tile.width);
                    let y = near(p[1] * self.scale, tile.y, tile.height);
                    c = sampled(&tile, &x, &y);
                    a = 1.0;
                    if !alpha.is_empty() {
                        a = cubic(|x, y| alpha[y * tile.width + x], &x, &y).clamp(0.0, 1.0);
                        c = c.map(|v| if a > 1e-6 { v / a } else { 0.0 });
                    }
                    c = c.map(decode);
                    a *= self.geometry.shown(p);
                    at = self.fraction(p);
                } else {
                    let (x, y) = self.copied(i, j);
                    let k = (y - tile.y) as usize * tile.width + (x - tile.x) as usize;
                    c = tile.rgb[k];
                    a = alpha.get(k).copied().unwrap_or(1.0);
                    at = self.place(x, y);
                }
                out.extend_from_slice(&self.shaded(c, at, i, j));
                if outs == 4 {
                    if self.clears {
                        a *= self.opacity(at);
                    }
                    out.push(a);
                }
            }
        }
        out
    }

    /// Vrai si ce pixel rendu ne vient que de points entièrement couverts par `protect`.
    pub fn holds(&self, protect: &Shade, i: u32, j: u32) -> bool {
        let full = |[x, y]: [f32; 2]| protect.at(x, y) >= 1.0;
        if !self.geometry.warps() {
            let (x, y) = self.copied(i, j);
            return full(self.place(x, y));
        }
        let n = |v: u32| (f64::from(v) + 0.5) / self.scale;
        let p = self.geometry.source(n(i), n(j));
        let (columns, _) = near(p[0] * self.scale, 0, self.level.0 as usize);
        let (rows, _) = near(p[1] * self.scale, 0, self.level.1 as usize);
        let read = |x: &usize| rows.iter().all(|y| full(self.place(*x as u32, *y as u32)));
        full(self.fraction(p)) && columns.iter().all(read)
    }

    fn fraction(&self, p: [f64; 2]) -> [f32; 2] {
        [
            (p[0] / f64::from(self.native.0)) as f32,
            (p[1] / f64::from(self.native.1)) as f32,
        ]
    }

    /// Place d'un pixel lu, en fractions de la photo.
    fn place(&self, x: u32, y: u32) -> [f32; 2] {
        [
            (x as f32 + 0.5) / self.level.0 as f32,
            (y as f32 + 0.5) / self.level.1 as f32,
        ]
    }

    /// Couleur finale du pixel (i, j), lu en `at`.
    fn shaded(&self, c: Rgb, at: [f32; 2], i: u32, j: u32) -> Rgb {
        let c = self.color(c, at);
        if self.vignette != 0.0 || self.grain.is_some() {
            self.finish(c, i, j)
        } else {
            c
        }
    }

    /// Part de la photo que les zones transparentes laissent. Une personne protégée reste entière.
    fn opacity(&self, at: [f32; 2]) -> f32 {
        let held = self.protect.as_ref().map_or(0.0, |p| p.at(at[0], at[1]));
        let open = left(&self.zones, at);
        open + (1.0 - open) * held.clamp(0.0, 1.0)
    }

    fn color(&self, c: Rgb, at: [f32; 2]) -> Rgb {
        let mut c = self.grade.apply(c);
        if !self.zones.is_empty() || !self.held.is_empty() {
            let held = self.protect.as_ref().map_or(0.0, |p| p.at(at[0], at[1]));
            let through = |zones| through(zones, c, at);
            c = mixed(held, || through(&self.zones), || through(&self.held));
        }
        self.look.apply(c)
    }

    /// Vignette et grain : placés dans le cadre final.
    fn finish(&self, mut c: Rgb, i: u32, j: u32) -> Rgb {
        let shift = self.shift();
        let place = |v: u32, s: f64| ((f64::from(v) + 0.5 - s) / self.scale) as f32;
        let (x, y) = (place(i, shift[0]), place(j, shift[1]));
        let PixelSize { width, height } = self.geometry.size();
        if self.vignette != 0.0 {
            let (u, v) = (x / width as f32 * 2.0 - 1.0, y / height as f32 * 2.0 - 1.0);
            let t = ((u.hypot(v) / std::f32::consts::SQRT_2 - 0.3) / 0.7).clamp(0.0, 1.0);
            let k = 1.0 - 0.85 * self.vignette * t * t * (3.0 - 2.0 * t);
            c = c.map(|v| v * k);
        }
        if let Some(g) = &self.grain {
            let e = c.map(encode);
            let l = luma(e).clamp(0.0, 1.0);
            // Réduite, l'image fait la moyenne des grains : ils s'adoucissent.
            let soft = (g.cell * self.scale as f32).min(1.0);
            let part = g.amount * 0.12 * (0.25 + 3.0 * l * (1.0 - l)) * soft;
            let more = noise(g.seed, x / g.cell, y / g.cell) * part;
            c = e.map(|v| decode(v + more));
        }
        c
    }
}

/// Interpolation des trois couleurs, dépassements limités à un quart de l'écart voisin.
fn sampled(t: &Tile, (columns, wx): &([usize; 4], [f32; 4]), y: &([usize; 4], [f32; 4])) -> Rgb {
    let mut sum = [0.0f32; 3];
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    for (j, (row, wy)) in y.0.iter().zip(&y.1).enumerate() {
        let row = row * t.width;
        for (i, wx) in wx.iter().enumerate() {
            let p = &t.rgb[row + columns[i]];
            let w = wx * wy;
            let near = (1..=2).contains(&i) && (1..=2).contains(&j);
            for c in 0..3 {
                sum[c] += p[c] * w;
                if near {
                    low[c] = low[c].min(p[c]);
                    high[c] = high[c].max(p[c]);
                }
            }
        }
    }
    std::array::from_fn(|c| {
        let room = (high[c] - low[c]) * 0.25;
        sum[c].clamp(low[c] - room, high[c] + room)
    })
}

/// Bruit continu entre -1 et 1, toujours le même pour une même graine.
fn noise(seed: u32, x: f32, y: f32) -> f32 {
    let hash = |x: i32, y: i32| {
        let mut h =
            seed ^ (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
        h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
        h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
        ((h ^ (h >> 15)) >> 8) as f32 / 8_388_607.5 - 1.0
    };
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (i, j) = (x0 as i32, y0 as i32);
    let top = hash(i, j) + (hash(i + 1, j) - hash(i, j)) * fx;
    let low = hash(i, j + 1) + (hash(i + 1, j + 1) - hash(i, j + 1)) * fx;
    top + (low - top) * fy
}

/// Photo développée à sa taille, lue ligne à ligne comme une image ordinaire.
pub struct Developed<'a> {
    source: &'a mut dyn Rows,
    developer: &'a Developer,
    info: Info,
    /// Dernières bandes calculées : une ligne n'est développée qu'une fois.
    ready: Vec<(u32, Vec<f32>)>,
}

const BAND: u32 = 256;

impl<'a> Developed<'a> {
    pub fn new(source: &'a mut dyn Rows, developer: &'a Developer) -> Result<Self> {
        let from = source.info();
        let (w, h) = developer.size();
        if from.space != Space::LinearSrgb {
            return Err(Error::Invalid("espace couleur inattendu"));
        }
        Ok(Self {
            info: Info::new(w, h, developer.channels(from.channels), from.space)?,
            source,
            developer,
            ready: Vec::new(),
        })
    }
}

impl Rows for Developed<'_> {
    fn info(&self) -> Info {
        self.info
    }

    fn read(&mut self, y: u32, out: &mut [f32]) -> Result<()> {
        let row = self.info.row_len();
        let rows = (out.len() / row) as u32;
        if !out.len().is_multiple_of(row)
            || u64::from(y) + u64::from(rows) > u64::from(self.info.height)
        {
            return Err(Error::Invalid("lignes hors de l'image"));
        }
        for (line, out) in (y..y + rows).zip(out.chunks_exact_mut(row)) {
            let start = line / BAND * BAND;
            if !self.ready.iter().any(|b| b.0 == start) {
                let band = Rect {
                    x: 0,
                    y: start,
                    width: self.info.width,
                    height: BAND.min(self.info.height - start),
                };
                let pixels = self.developer.render(self.source, band)?;
                if self.ready.len() >= 2 {
                    self.ready.remove(0);
                }
                self.ready.push((start, pixels));
            }
            if let Some((start, pixels)) = self.ready.iter().find(|b| b.0 == start) {
                let at = (line - start) as usize * row;
                out.copy_from_slice(&pixels[at..at + row]);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::Memory;
    use serde_json::json;

    pub fn scene(w: u32, h: u32, channels: u32) -> Memory {
        let mut samples = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
                let wave = ((x as f32 * 0.7).sin() * (y as f32 * 0.4).cos() + 1.0) * 0.12;
                let edge = if (x / 23 + y / 17) % 2 == 0 {
                    0.35
                } else {
                    0.0
                };
                samples.extend([u * 0.5 + wave, edge + v * 0.4, (1.0 - u) * 0.6 + wave * 0.5]);
                if channels == 4 {
                    samples.push(if x < w / 5 { 0.4 } else { 1.0 });
                }
            }
        }
        Memory {
            info: Info::new(w, h, channels, Space::LinearSrgb).unwrap(),
            samples,
        }
    }

    fn developer(a: &serde_json::Value, source: &mut Memory, depth: u32) -> Developer {
        let a: Adjustments = serde_json::from_value(a.clone()).unwrap();
        let mut facts = Facts::default();
        facts.complete(source, &a).unwrap();
        let native = (source.info.width, source.info.height);
        Developer::new(&Recipe::new(&a), native, &Arc::new(facts), depth).unwrap()
    }

    fn everything() -> serde_json::Value {
        json!({
            "exposure_ev": 0.4, "temperature_shift": 20, "contrast": 25, "shadows": 30,
            "curve_blue": [[0, 0.05], [1, 0.95]], "vibrance": 40,
            "hsl": {"green": {"hue": 12, "luminance": -20}},
            "split_tone": {"shadows": {"hue": 240, "saturation": 30},
                "highlights": {"hue": 60, "saturation": 20}, "balance": 10},
            "sharpen_amount": 0.5, "sharpen_radius_px": 1.4, "denoise_luma": 0.3,
            "denoise_chroma": 0.5, "moire": 0.7, "deblur": 0.4, "local_contrast": 30,
            "dehaze": 0.3,
            "vignette": 0.5, "grain": {"amount": 0.4, "seed": 9}, "hot_pixels": true,
            "deblock": 0.5, "chromatic_aberration": true, "rotation_deg": 97.5,
            "perspective": {"vertical": 12, "horizontal": -5},
            "masks": [{"shape": {"kind": "radial", "center": [0.5, 0.5], "radius_x": 0.3,
                "radius_y": 0.2, "angle": 20, "feather": 0.5}, "invert": false,
                "disabled": false, "adjustments": {"exposure_ev": 1, "saturation": -40}}]
        })
    }

    #[test]
    fn neutral_recipe_returns_the_photo_untouched() {
        let mut s = scene(300, 200, 4);
        let d = developer(&json!({"contrast": 0, "vignette": 0}), &mut s, 0);
        assert!(d.is_neutral());
        let r = Rect {
            x: 10,
            y: 20,
            width: 100,
            height: 50,
        };
        let out = d.render(&mut s, r).unwrap();
        let at = (20 * 300 + 10) * 4;
        assert_eq!(out[..400], s.samples[at..at + 400]);
    }

    #[test]
    fn the_same_pixel_never_depends_on_how_the_work_is_cut() {
        for channels in [3, 4] {
            let mut s = scene(700, 640, channels);
            let d = developer(&everything(), &mut s, 0);
            let (w, h) = d.size();
            let n = channels as usize;
            let whole = Rect {
                x: 0,
                y: 0,
                width: w,
                height: h,
            };
            let whole = d.render(&mut s, whole).unwrap();
            let r = Rect {
                x: 131,
                y: 77,
                width: 203,
                height: 111,
            };
            let part = d.render(&mut s, r).unwrap();
            for j in 0..r.height {
                let at = ((j + r.y) * w + r.x) as usize * n;
                let from = (j * r.width) as usize * n;
                let wide = r.width as usize * n;
                assert_eq!(whole[at..at + wide], part[from..from + wide], "ligne {j}");
            }
            let mut rows = Developed::new(&mut s, &d).unwrap();
            let mut line = vec![0.0; rows.info().row_len() * 3];
            rows.read(255, &mut line).unwrap();
            assert_eq!(line, whole[255 * w as usize * n..258 * w as usize * n]);
        }
    }

    #[test]
    fn turning_four_times_gives_back_the_photo_and_a_crop_copies_pixels() {
        let mut s = scene(90, 60, 3);
        let mut now = Memory {
            info: s.info,
            samples: s.samples.clone(),
        };
        for _ in 0..4 {
            let d = developer(&json!({"rotation_deg": 90}), &mut now, 0);
            let (w, h) = d.size();
            let samples = d
                .render(
                    &mut now,
                    Rect {
                        x: 0,
                        y: 0,
                        width: w,
                        height: h,
                    },
                )
                .unwrap();
            now = Memory {
                info: Info::new(w, h, 3, Space::LinearSrgb).unwrap(),
                samples,
            };
        }
        assert_eq!(now.samples, s.samples);
        let crop = json!({"crop": {"x": 0.5, "y": 0.5, "width": 0.5, "height": 0.5}});
        let d = developer(&crop, &mut s, 0);
        assert_eq!(d.size(), (45, 30));
        let out = d
            .render(
                &mut s,
                Rect {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                },
            )
            .unwrap();
        let at = (30 * 90 + 45) * 3;
        assert_eq!(out, s.samples[at..at + 3]);
    }

    #[test]
    fn noise_goes_away_and_edges_stay() {
        let mut s = scene(256, 256, 3);
        for (i, v) in s.samples.iter_mut().enumerate() {
            let flat = if (i / 3) % 256 < 128 { 0.05 } else { 0.5 };
            *v = decode(encode(flat) + noise(3, (i % 768) as f32, (i / 768) as f32) * 0.03);
        }
        let d = developer(
            &json!({"denoise_luma": 0.8, "denoise_chroma": 0.8}),
            &mut s,
            0,
        );
        let whole = Rect {
            x: 0,
            y: 0,
            width: 256,
            height: 256,
        };
        let out = d.render(&mut s, whole).unwrap();
        let spread = |v: &[f32]| {
            let row = |y: usize| (20..100).map(move |x| (y * 256 + x) * 3);
            let all: Vec<f32> = (20..230).flat_map(row).map(|i| encode(v[i])).collect();
            let m = all.iter().sum::<f32>() / all.len() as f32;
            (all.iter().map(|v| (v - m).powi(2)).sum::<f32>() / all.len() as f32).sqrt()
        };
        let (before, after) = (spread(&s.samples), spread(&out));
        assert!(after < before * 0.35, "{before} puis {after}");
        let step = |v: &[f32]| encode(v[(128 * 256 + 131) * 3]) - encode(v[(128 * 256 + 124) * 3]);
        assert!(step(&out) > 0.40, "{}", step(&out));
    }

    #[test]
    fn waves_of_colour_go_away_without_touching_light_or_edges() {
        let whole = Rect {
            x: 0,
            y: 0,
            width: 256,
            height: 256,
        };
        let luma = |c: [f32; 3]| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
        // Vagues de couleur à lumière égale, puis deux couleurs franches côte à côte.
        let mut s = scene(256, 256, 3);
        for (i, p) in s.samples.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let (x, y) = ((i % 256) as f32, (i / 256) as f32);
            let wave = ((x * 0.8 + y * 0.6) * std::f32::consts::TAU / 9.0).sin();
            let (r, b) = if y < 128.0 {
                (0.5 + 0.06 * wave, 0.5 - 0.08 * wave)
            } else if x < 128.0 {
                (0.7, 0.3)
            } else {
                (0.3, 0.7)
            };
            let g = (0.5 - 0.299 * r - 0.114 * b) / 0.587;
            p.copy_from_slice(&[r, g, b].map(decode));
        }
        let d = developer(&json!({"moire": 1}), &mut s, 0);
        let out = d.render(&mut s, whole).unwrap();
        let at = |v: &[f32], x: usize, y: usize| -> [f32; 3] {
            std::array::from_fn(|k| encode(v[(y * 256 + x) * 3 + k]))
        };
        let mut left = 0.0f32;
        for y in 40..80 {
            for x in 40..216 {
                left = left.max((at(&out, x, y)[2] - 0.5).abs());
            }
        }
        assert!(left < 0.004, "{left}");
        for y in [60, 128, 200] {
            for x in 0..256 {
                assert!((luma(at(&out, x, y)) - 0.5).abs() < 1e-3, "{x} {y}");
            }
        }
        for x in [100, 126, 127, 128, 129, 160] {
            let far = at(&out, x, 220)[2] - at(&s.samples, x, 220)[2];
            assert!(far.abs() < 0.01, "{x} : {far}");
        }
        // Une image réduite de seize n'a plus ces vagues : rien à faire.
        let d = developer(&json!({"moire": 1}), &mut s, 4);
        assert!(d.is_neutral());
    }

    #[test]
    fn protected_zones_keep_their_grain_and_get_no_local_light() {
        let mut s = scene(300, 200, 3);
        let a: Adjustments = serde_json::from_value(json!({
            "sharpen_amount": 1, "deblur": 0.5, "exposure_ev": 0.5,
            "masks": [{"shape": {"kind": "linear", "from": [0, 1.9], "to": [0, 2]},
                "invert": false, "disabled": false, "adjustments": {"exposure_ev": 1}}]
        }))
        .unwrap();
        let zone = serde_json::from_value(json!({
            "shape": {"kind": "radial", "center": [0.5, 0.5], "radius_x": 0.2, "radius_y": 0.2,
                "angle": 0, "feather": 0.3},
            "invert": false, "disabled": false, "adjustments": {}
        }))
        .unwrap();
        let mut recipe = Recipe::new(&a);
        recipe.protect = Some(Arc::new(Shade::new(&zone, 300, 200, None)));
        let facts = Arc::new(Facts::default());
        let d = Developer::new(&recipe, (300, 200), &facts, 0).unwrap();
        let out = d
            .render(
                &mut s,
                Rect {
                    x: 0,
                    y: 0,
                    width: 300,
                    height: 200,
                },
            )
            .unwrap();
        let only: Adjustments = serde_json::from_value(json!({"exposure_ev": 0.5})).unwrap();
        let g = grade(&only, Shot::default());
        let at = |x: usize, y: usize| (y * 300 + x) * 3;
        let px = |v: &[f32], i: usize| [v[i], v[i + 1], v[i + 2]];
        let i = at(150, 100);
        let want = g.apply(px(&s.samples, i).map(|v| decode(encode(v))));
        for (a, b) in px(&out, i).iter().zip(want) {
            assert!(
                (a - b).abs() < 1e-6,
                "le visage ne reçoit que l'exposition commune"
            );
        }
        let i = at(10, 10);
        assert!(luminance(px(&out, i)) > luminance(g.apply(px(&s.samples, i))) * 1.5);
    }

    fn adjustments(v: serde_json::Value) -> Adjustments {
        serde_json::from_value(v).unwrap()
    }

    /// Un éclaircissement local qui couvre toute la photo.
    fn lit(ev: f64) -> serde_json::Value {
        json!([{"shape": {"kind": "linear", "from": [0, 1.9], "to": [0, 2]},
            "invert": false, "disabled": false, "adjustments": {"exposure_ev": ev}}])
    }

    fn people() -> Arc<Shade> {
        let zone = serde_json::from_value(json!({
            "shape": {"kind": "radial", "center": [0.45, 0.5], "radius_x": 0.2, "radius_y": 0.25,
                "angle": 0, "feather": 0.3},
            "invert": false, "disabled": false, "adjustments": {}
        }));
        Arc::new(Shade::new(&zone.unwrap(), 300, 200, None))
    }

    /// Sur les personnes, leur recette au bit près ; loin d'elles, celle demandée au bit près.
    #[test]
    fn people_receive_their_own_recipe_and_nothing_else() {
        let mut s = scene(300, 200, 3);
        let shade = people();
        for frame in [
            json!({}),
            json!({"rotation_deg": 90, "flip_horizontal": true}),
            json!({"rotation_deg": 7.5}),
            json!({"denoise_luma": 0.3, "vignette": 0.4}),
        ] {
            let with = |more: serde_json::Value| {
                let mut all = frame.clone();
                let more = more.as_object().unwrap().clone();
                all.as_object_mut().unwrap().extend(more);
                adjustments(all)
            };
            let asked = with(
                json!({"sharpen_amount": 0.2, "deblur": 0.3, "exposure_ev": 0.4,
                "masks": lit(0.5)}),
            );
            let softer = with(json!({"sharpen_amount": 0.1, "exposure_ev": 0.4,
                "masks": lit(0.2)}));
            for held in [None, Some(&softer)] {
                let mut render = |recipe: &Recipe<'_>| {
                    let facts = Arc::new(Facts::default());
                    let d = Developer::new(recipe, (300, 200), &facts, 0).unwrap();
                    let (width, height) = d.size();
                    let whole = Rect {
                        x: 0,
                        y: 0,
                        width,
                        height,
                    };
                    (d.render(&mut s, whole).unwrap(), d)
                };
                let plain = uniform(&asked);
                let alone = render(&Recipe::new(held.unwrap_or(&plain))).0;
                let around = render(&Recipe::new(&asked)).0;
                let mut recipe = Recipe::new(&asked);
                recipe.protect = Some(Arc::clone(&shade));
                recipe.people = held;
                let (both, d) = render(&recipe);
                let channels = d.channels(3) as usize;
                let (mut inside, mut outside) = (0, 0);
                for (n, c) in both.chunks(channels).enumerate() {
                    let (i, j) = (n as u32 % d.size().0, n as u32 / d.size().0);
                    let at = n * channels..(n + 1) * channels;
                    let p = d.geometry().source(f64::from(i) + 0.5, f64::from(j) + 0.5);
                    let far = [-4.0, 0.0, 4.0].iter().all(|x| {
                        let x = ((p[0] + x) / 300.0) as f32;
                        let y = |y: f64| ((p[1] + y) / 200.0) as f32;
                        [-4.0, 0.0, 4.0].iter().all(|k| shade.at(x, y(*k)) == 0.0)
                    });
                    if d.holds(&shade, i, j) {
                        inside += 1;
                        assert_eq!(c, &alone[at], "{frame} : ({i}, {j}) sur une personne");
                    } else if far {
                        outside += 1;
                        assert_eq!(c, &around[at], "{frame} : ({i}, {j}) loin d'elle");
                    }
                }
                assert!(inside > 3000 && outside > 20_000, "{inside} et {outside}");
                assert_ne!(alone, around);
            }
        }
    }

    /// Un fond transparent ou uni ne prend rien à une personne, même en plein sur elle.
    #[test]
    fn a_replaced_background_leaves_people_whole() {
        let mut s = scene(300, 200, 3);
        let (shade, plain) = (people(), s.samples.clone());
        for (fill, wanted) in [
            (json!({"kind": "transparent"}), None),
            (
                json!({"kind": "color", "red": 0.0, "green": 1.0, "blue": 0.0}),
                Some([0.0, 1.0, 0.0]),
            ),
        ] {
            let mut everywhere = lit(0.0);
            everywhere[0]["shape"] =
                json!({"kind": "linear", "from": [0.0, 8.0], "to": [0.0, 9.0]});
            everywhere[0]["fill"] = fill;
            let asked = adjustments(json!({"masks": everywhere}));
            let mut recipe = Recipe::new(&asked);
            let nothing = Adjustments::default();
            (recipe.people, recipe.protect) = (Some(&nothing), Some(Arc::clone(&shade)));
            let d = Developer::new(&recipe, (300, 200), &Arc::new(Facts::default()), 0).unwrap();
            let n = d.channels(3) as usize;
            assert_eq!(n, if wanted.is_some() { 3 } else { 4 });
            let whole = Rect {
                x: 0,
                y: 0,
                width: 300,
                height: 200,
            };
            let made = d.render(&mut s, whole).unwrap();
            let (mut inside, mut outside) = (0, 0);
            for (at, c) in made.chunks(n).enumerate() {
                let (i, j) = (at as u32 % 300, at as u32 / 300);
                let p = [(i as f32 + 0.5) / 300.0, (j as f32 + 0.5) / 200.0];
                if d.holds(&shade, i, j) {
                    inside += 1;
                    assert_eq!(
                        c[..3],
                        plain[at * 3..at * 3 + 3],
                        "({i}, {j}) sur une personne"
                    );
                    assert!(n == 3 || c[3] == 1.0, "({i}, {j}) percée");
                } else if shade.at(p[0], p[1]) == 0.0 {
                    outside += 1;
                    match wanted {
                        Some(w) => assert!(c.iter().zip(w).all(|(a, b)| (a - b).abs() < 1e-4)),
                        None => assert_eq!(c[3], 0.0),
                    }
                }
            }
            assert!(inside > 3000 && outside > 20_000, "{inside} et {outside}");
        }
    }

    #[test]
    fn a_recipe_for_people_only_softens_local_work() {
        let (asked, facts) = (adjustments(json!({"exposure_ev": 1})), Arc::default());
        let try_with = |people: serde_json::Value, protect| {
            let people = adjustments(people);
            let mut recipe = Recipe::new(&asked);
            (recipe.people, recipe.protect) = (Some(&people), protect);
            Developer::new(&recipe, (300, 200), &facts, 0).is_ok()
        };
        let same = json!({"exposure_ev": 1, "deblur": 0.1, "masks": lit(0.2)});
        assert!(try_with(same.clone(), Some(people())));
        assert!(
            !try_with(same, None),
            "sans zones, la recette ne voudrait rien dire"
        );
        for other in [
            json!({}),
            json!({"exposure_ev": 0.5}),
            json!({"exposure_ev": 1, "denoise_luma": 0.1}),
            json!({"exposure_ev": 1, "rotation_deg": 90}),
        ] {
            assert!(!try_with(other, Some(people())));
        }
    }
}
