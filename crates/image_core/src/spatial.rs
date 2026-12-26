//! Traitements classiques qui regardent les pixels voisins (classe B du doc 19).
//!
//! Aucun poids appris. Chaque pixel de sortie dépend d'un voisinage fini, de
//! rayon [`Detail::margin`] : calculer l'image entière ou par morceaux donne
//! exactement les mêmes valeurs.

use std::sync::Arc;

use tp_protocol::adjustments::Adjustments;

use crate::color::{decode, encode};
use crate::develop::Facts;
use crate::mask::{Shade, mixed, sample};
use crate::tone::{Rgb, luminance};

/// Morceau de photo en mémoire. `x`, `y` : sa place dans l'image entière.
pub struct Tile {
    pub x: u32,
    pub y: u32,
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<Rgb>,
}

impl Tile {
    fn plane(&self, f: impl Fn(Rgb) -> f32) -> Vec<f32> {
        self.rgb.iter().map(|c| f(*c)).collect()
    }
}

/// Luminance d'une couleur déjà encodée.
pub fn luma(c: Rgb) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Clone, Copy, PartialEq)]
struct Sharpen {
    amount: f32,
    sigma: f32,
    threshold: f32,
}

/// Netteté et défloutage : les seuls détails qui changent d'un endroit à l'autre (doc 19).
#[derive(Clone, Copy, Default, PartialEq)]
struct Crisp {
    /// Force, et flou supposé.
    deblur: Option<(f32, f32)>,
    sharpen: Option<Sharpen>,
}

impl Crisp {
    fn new(a: &Adjustments, level: f32) -> Self {
        let unit = |u: Option<tp_protocol::common::Unit>| u.map_or(0.0, |v| v.0 as f32);
        let deblur = unit(a.deblur);
        let blur = (0.6 + 0.9 * deblur) * level;
        let sharpen = Sharpen {
            amount: unit(a.sharpen_amount),
            sigma: a.sharpen_radius_px.map_or(1.0, |r| r.0 as f32) * 0.7 * level,
            threshold: a.sharpen_threshold.map_or(0.1, |t| t.0 as f32),
        };
        Self {
            deblur: (deblur > 0.0 && blur >= 0.35).then_some((deblur, blur)),
            sharpen: (sharpen.amount > 0.0 && sharpen.sigma >= 0.25).then_some(sharpen),
        }
    }

    fn is_neutral(&self) -> bool {
        self.deblur.is_none() && self.sharpen.is_none()
    }

    fn margin(&self) -> u32 {
        let deblur = self.deblur.map_or(0, |(_, sigma)| {
            2 * DEBLUR_STEPS as u32 * reach(sigma) as u32 + 1
        });
        deblur + self.sharpen.map_or(0, |s| reach(s.sigma) as u32 + 1)
    }

    fn apply(&self, t: &mut Tile) {
        if let Some((amount, sigma)) = self.deblur {
            deblur(t, amount, sigma);
        }
        if let Some(s) = self.sharpen {
            sharpen(t, s);
        }
    }
}

/// Réglages de détail, à l'échelle de l'image traitée.
#[derive(Default)]
pub struct Detail {
    hot: bool,
    aberration: Option<[f32; 2]>,
    dehaze: f32,
    deblock: Option<(f32, [u32; 2])>,
    denoise: [f32; 2],
    moire: f32,
    local: f32,
    around: Crisp,
    /// Ce que reçoivent les personnes protégées.
    held: Crisp,
    facts: Option<Arc<Facts>>,
    /// Nombre de réductions de moitié déjà faites.
    depth: u32,
}

/// Moiré : les vagues de couleur de moins de 16 pixels environ.
const WAVES: u32 = 4;
/// Écart de couleur au-delà duquel un changement est un vrai contour.
const EDGE: f32 = 0.06;
/// Échelles du débruitage : 2, 4, 8, 16 et 32 pixels.
const SCALES: u32 = 5;
/// Bruit attendu à chaque échelle, pour un bruit de 1 par pixel. Un bruit passé
/// par un JPEG est plus étalé qu'un bruit pur : les grandes échelles sont relevées.
const NOISE: [f32; SCALES as usize] = [0.889, 0.30, 0.16, 0.09, 0.05];
const DEBLUR_STEPS: usize = 6;

impl Detail {
    /// `people` : recette des personnes protégées, dont seuls netteté et défloutage servent ici.
    pub fn new(
        a: &Adjustments,
        people: Option<&Adjustments>,
        facts: &Arc<Facts>,
        depth: u32,
    ) -> Self {
        let unit = |u: Option<tp_protocol::common::Unit>| u.map_or(0.0, |v| v.0 as f32);
        let level = 0.5f32.powi(depth as i32);
        let wide = facts.aberration.filter(|k| k.iter().any(|k| *k != 1.0));
        Self {
            // Un pixel isolé disparaît dans une image réduite.
            hot: a.hot_pixels == Some(true) && depth == 0,
            aberration: wide.filter(|_| a.chromatic_aberration == Some(true)),
            dehaze: unit(a.dehaze),
            deblock: facts
                .grid
                .filter(|_| unit(a.deblock) > 0.0 && depth == 0)
                .map(|g| (unit(a.deblock), g)),
            denoise: [unit(a.denoise_luma), unit(a.denoise_chroma)],
            moire: if depth < WAVES { unit(a.moire) } else { 0.0 },
            local: a.local_contrast.map_or(0.0, |p| p.0 as f32 / 100.0),
            around: Crisp::new(a, level),
            held: people.map_or(Crisp::default(), |p| Crisp::new(p, level)),
            facts: Some(Arc::clone(facts)),
            depth,
        }
    }

    pub fn is_neutral(&self) -> bool {
        !self.hot
            && self.aberration.is_none()
            && self.dehaze == 0.0
            && self.deblock.is_none()
            && self.denoise == [0.0; 2]
            && self.moire == 0.0
            && self.local == 0.0
            && self.around.is_neutral()
            && self.held.is_neutral()
    }

    /// Voisinage nécessaire autour d'un pixel. `long` : grand côté de l'image traitée.
    pub fn margin(&self, long: u32) -> u32 {
        let mut m = 0;
        if self.hot {
            m += 2;
        }
        if let Some(k) = self.aberration {
            let shift = k.iter().map(|k| (k - 1.0).abs()).fold(0.0, f32::max);
            m += (shift * long as f32 * 0.75).ceil() as u32 + 3;
        }
        if self.deblock.is_some() {
            m += 8;
        }
        if self.denoise != [0.0; 2] {
            let n = SCALES.saturating_sub(self.depth);
            m += 2 * ((1 << n) - 1);
        }
        if self.moire > 0.0 {
            let n = WAVES - self.depth;
            m += 2 * ((1 << n) - 1) + (1 << (n - 1));
        }
        m + self.around.margin().max(self.held.margin())
    }

    /// `protect` : dans ces zones, la netteté et le défloutage des personnes (doc 19).
    /// `size` : taille de l'image entière dont vient le morceau.
    pub fn apply(&self, t: &mut Tile, size: (u32, u32), protect: Option<&Shade>) {
        if self.is_neutral() {
            return;
        }
        if self.hot {
            hot_pixels(t);
        }
        if let Some(k) = self.aberration {
            aberration(t, size, k);
        }
        let place = |i: usize, t: &Tile| {
            let (x, y) = (i % t.width, i / t.width);
            let at = |v: usize, from: u32, n: u32| ((v as u32 + from) as f32 + 0.5) / n as f32;
            (at(x, t.x, size.0), at(y, t.y, size.1))
        };
        if let Some(m) = self.maps().filter(|_| self.dehaze > 0.0) {
            for i in 0..t.rgb.len() {
                let (x, y) = place(i, t);
                let c = t.rgb[i];
                let y_ = encode(luminance(c));
                let haze = sample(&m.haze_a, m.width, m.height, x, y) * y_
                    + sample(&m.haze_b, m.width, m.height, x, y);
                let clear = (1.0 - 0.9 * self.dehaze * haze.clamp(0.0, 1.0)).max(0.1);
                t.rgb[i] = std::array::from_fn(|k| (c[k] - m.air[k]) / clear + m.air[k]);
            }
        }
        let coloured = self.denoise != [0.0; 2] || self.moire > 0.0;
        let shaped = self.deblock.is_some() || coloured || self.local != 0.0;
        if shaped {
            for c in &mut t.rgb {
                *c = c.map(encode);
            }
        }
        if let Some((amount, grid)) = self.deblock {
            deblock(t, amount, grid);
        }
        if self.denoise != [0.0; 2] {
            denoise(
                t,
                self.denoise,
                SCALES.saturating_sub(self.depth),
                self.depth,
            );
        }
        if self.moire > 0.0 {
            moire(t, self.moire, WAVES - self.depth);
        }
        if let Some(m) = self.maps().filter(|_| self.local != 0.0) {
            for i in 0..t.rgb.len() {
                let (x, y) = place(i, t);
                let c = t.rgb[i];
                let y_ = luma(c);
                let base = sample(&m.base_a, m.width, m.height, x, y) * y_
                    + sample(&m.base_b, m.width, m.height, x, y);
                let more = (y_ - base) * self.local;
                t.rgb[i] = c.map(|v| v + more);
            }
        }
        // Rend plus net puis revient à la lumière. Sans rien à faire, pas un bit ne change.
        let finish = |t: &mut Tile, crisp: &Crisp| {
            if !shaped {
                if crisp.is_neutral() {
                    return;
                }
                for c in &mut t.rgb {
                    *c = c.map(encode);
                }
            }
            crisp.apply(t);
            for c in &mut t.rgb {
                *c = c.map(decode);
            }
        };
        let held = protect.filter(|_| self.around != self.held);
        let held: Vec<f32> = held.map_or(Vec::new(), |p| {
            let at = |i| {
                let (x, y) = place(i, t);
                p.at(x, y)
            };
            (0..t.rgb.len()).map(at).collect()
        });
        if held.iter().all(|p| *p <= 0.0) {
            finish(t, &self.around);
            return;
        }
        let mut people = Tile {
            rgb: t.rgb.clone(),
            ..*t
        };
        finish(&mut people, &self.held);
        if held.iter().any(|p| *p < 1.0) {
            finish(t, &self.around);
        }
        for ((c, people), held) in t.rgb.iter_mut().zip(&people.rgb).zip(&held) {
            *c = mixed(*held, || *c, || *people);
        }
    }

    fn maps(&self) -> Option<&Maps> {
        self.facts.as_ref()?.maps.as_ref()
    }
}

/// Cartes réduites de la photo entière, pour les effets qui regardent loin.
#[derive(Clone, Debug)]
pub struct Maps {
    pub width: usize,
    pub height: usize,
    base_a: Vec<f32>,
    base_b: Vec<f32>,
    haze_a: Vec<f32>,
    haze_b: Vec<f32>,
    air: Rgb,
}

impl Maps {
    /// `pixels` : la photo entière, réduite, en lumière linéaire.
    pub fn new(pixels: &[Rgb], width: usize, height: usize) -> Self {
        let y: Vec<f32> = pixels.iter().map(|c| encode(luminance(*c))).collect();
        let long = width.max(height) as f32;
        let wide = ((long * 0.03) as usize).max(2);
        let (base_a, base_b) = guided(&y, &y, width, height, wide, 0.01);
        // Voile : part de lumière blanche présente même dans la couleur la plus sombre.
        let darkest: Vec<f32> = pixels
            .iter()
            .map(|c| c[0].min(c[1]).min(c[2]).max(0.0))
            .collect();
        let near = ((long * 0.008) as usize).max(1);
        let dark = lowest(&darkest, width, height, near);
        let mut order: Vec<usize> = (0..dark.len()).collect();
        order.sort_by(|a, b| dark[*b].total_cmp(&dark[*a]).then(a.cmp(b)));
        let top = &order[..(dark.len() / 1000).max(1)];
        let mean = |c: usize| top.iter().map(|i| pixels[*i][c]).sum::<f32>() / top.len() as f32;
        let air = [mean(0), mean(1), mean(2)].map(|v| v.clamp(0.05, 1.5));
        let part: Vec<f32> = pixels
            .iter()
            .map(|c| (0..3).map(|k| c[k] / air[k]).fold(f32::MAX, f32::min))
            .map(|v| v.clamp(0.0, 1.0))
            .collect();
        let haze = lowest(&part, width, height, near);
        let (haze_a, haze_b) = guided(&y, &haze, width, height, wide, 0.001);
        Self {
            width,
            height,
            base_a,
            base_b,
            haze_a,
            haze_b,
            air,
        }
    }
}

/// Moyenne sur un carré de côté 2r+1, borné à l'image.
fn mean(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let line = |get: &dyn Fn(usize) -> f32, n: usize, put: &mut dyn FnMut(usize, f32)| {
        let mut sums = Vec::with_capacity(n + 1);
        let mut s = 0.0f64;
        sums.push(s);
        for i in 0..n {
            s += f64::from(get(i));
            sums.push(s);
        }
        for i in 0..n {
            let (a, b) = (i.saturating_sub(r), (i + r + 1).min(n));
            put(i, ((sums[b] - sums[a]) / (b - a) as f64) as f32);
        }
    };
    let mut across = vec![0.0f32; v.len()];
    for y in 0..h {
        line(&|x| v[y * w + x], w, &mut |x, m| across[y * w + x] = m);
    }
    let mut out = vec![0.0f32; v.len()];
    for x in 0..w {
        line(&|y| across[y * w + x], h, &mut |y, m| out[y * w + x] = m);
    }
    out
}

/// Plus petite valeur sur un carré de côté 2r+1.
fn lowest(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut across = vec![0.0f32; v.len()];
    for y in 0..h {
        for x in 0..w {
            let row = &v[y * w + x.saturating_sub(r)..y * w + (x + r + 1).min(w)];
            across[y * w + x] = row.iter().copied().fold(f32::MAX, f32::min);
        }
    }
    let mut out = vec![0.0f32; v.len()];
    for y in 0..h {
        for x in 0..w {
            let rows = y.saturating_sub(r)..(y + r + 1).min(h);
            out[y * w + x] = rows.map(|y| across[y * w + x]).fold(f32::MAX, f32::min);
        }
    }
    out
}

/// Filtre guidé (He, Sun et Tang) : lisse `p` en suivant les contours de `guide`.
fn guided(
    guide: &[f32],
    p: &[f32],
    w: usize,
    h: usize,
    r: usize,
    eps: f32,
) -> (Vec<f32>, Vec<f32>) {
    let times =
        |a: &[f32], b: &[f32]| -> Vec<f32> { a.iter().zip(b).map(|(a, b)| a * b).collect() };
    let (mi, mp) = (mean(guide, w, h, r), mean(p, w, h, r));
    let (mii, mip) = (
        mean(&times(guide, guide), w, h, r),
        mean(&times(guide, p), w, h, r),
    );
    let mut a = vec![0.0f32; p.len()];
    let mut b = vec![0.0f32; p.len()];
    for i in 0..p.len() {
        let spread = (mii[i] - mi[i] * mi[i]).max(0.0);
        a[i] = (mip[i] - mi[i] * mp[i]) / (spread + eps);
        b[i] = mp[i] - a[i] * mi[i];
    }
    (mean(&a, w, h, r), mean(&b, w, h, r))
}

/// Remplace un pixel très différent de ses huit voisins par leur valeur médiane.
fn hot_pixels(t: &mut Tile) {
    let (w, h) = (t.width, t.height);
    if w < 3 || h < 3 {
        return;
    }
    let from = t.rgb.clone();
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            for c in 0..3 {
                let v = from[y * w + x][c];
                let mut near = [0.0f32; 8];
                let around = [
                    (-1, -1),
                    (0, -1),
                    (1, -1),
                    (-1, 0),
                    (1, 0),
                    (-1, 1),
                    (0, 1),
                    (1, 1),
                ];
                for (n, (dx, dy)) in near.iter_mut().zip(around) {
                    let (x, y) = (x as i32 + dx, y as i32 + dy);
                    *n = from[y as usize * w + x as usize][c];
                }
                near.sort_by(f32::total_cmp);
                let (low, high) = (near[0], near[7]);
                let room = 0.02 + 2.0 * (near[6] - near[1]);
                if v > high + room || v < low - room {
                    t.rgb[y * w + x][c] = (near[3] + near[4]) / 2.0;
                }
            }
        }
    }
}

/// Quatre pixels voisins et leurs poids (Catmull-Rom) sur un axe d'un morceau.
///
/// `at` : position dans l'image entière. Les poids viennent d'elle seule, pour ne
/// pas dépendre du découpage. `from`, `n` : début et longueur du morceau.
pub fn near(at: f64, from: u32, n: usize) -> ([usize; 4], [f32; 4]) {
    let p = at - 0.5;
    let first = p.floor();
    let f = (p - first) as f32;
    let index = |i: i64| (first as i64 - i64::from(from) + i).clamp(0, n as i64 - 1) as usize;
    (
        [index(-1), index(0), index(1), index(2)],
        [
            ((-0.5 * f + 1.0) * f - 0.5) * f,
            (1.5 * f - 2.5) * f * f + 1.0,
            ((-1.5 * f + 2.0) * f + 0.5) * f,
            (0.5 * f - 0.5) * f * f,
        ],
    )
}

type Taps = ([usize; 4], [f32; 4]);

pub fn cubic(get: impl Fn(usize, usize) -> f32, x: &Taps, y: &Taps) -> f32 {
    let mut sum = 0.0;
    for (&row, wy) in y.0.iter().zip(&y.1) {
        let mut line = 0.0;
        for (&column, wx) in x.0.iter().zip(&x.1) {
            line += get(column, row) * wx;
        }
        sum += line * wy;
    }
    sum
}

/// Le rouge et le bleu, un peu plus grands ou plus petits que le vert, sont remis à sa taille.
fn aberration(t: &mut Tile, size: (u32, u32), k: [f32; 2]) {
    let from = t.rgb.clone();
    let (w, h) = (t.width, t.height);
    for (c, k) in [(0, k[0]), (2, k[1])] {
        if k == 1.0 {
            continue;
        }
        let taps = |start: u32, n: usize, size: u32| -> Vec<Taps> {
            let center = f64::from(size) / 2.0;
            (0..n as u32)
                .map(|i| {
                    let p = f64::from(start + i) + 0.5;
                    near(center + (p - center) * f64::from(k), start, n)
                })
                .collect()
        };
        let (across, down) = (taps(t.x, w, size.0), taps(t.y, h, size.1));
        for (y, ty) in down.iter().enumerate() {
            for (x, tx) in across.iter().enumerate() {
                t.rgb[y * w + x][c] = cubic(|x, y| from[y * w + x][c], tx, ty);
            }
        }
    }
}

/// Efface la marche entre deux carrés de compression, si elle ressemble à une marche.
fn deblock(t: &mut Tile, amount: f32, grid: [u32; 2]) {
    let (w, h) = (t.width, t.height);
    let limit = 0.12 * amount;
    let mut fix = |at: &dyn Fn(usize) -> usize| {
        for c in 0..3 {
            let v: [f32; 8] = std::array::from_fn(|i| t.rgb[at(i)][c]);
            let step = v[4] - v[3];
            let inner = (v[3] - v[2]).abs().max((v[5] - v[4]).abs());
            if step.abs() < limit && inner < limit * 0.4 {
                for (i, part) in [(1, 0.125), (2, 0.25), (3, 0.375)] {
                    t.rgb[at(i)][c] += step * part;
                    t.rgb[at(7 - i)][c] -= step * part;
                }
            }
        }
    };
    let edges = |from: u32, n: usize, grid: u32| {
        (4..n.saturating_sub(3)).filter(move |i| (from + *i as u32) % 8 == grid)
    };
    let (columns, rows): (Vec<_>, Vec<_>) = (
        edges(t.x, w, grid[0]).collect(),
        edges(t.y, h, grid[1]).collect(),
    );
    for y in 0..h {
        for &x in &columns {
            fix(&|i| y * w + x + i - 4);
        }
    }
    for &y in &rows {
        for x in 0..w {
            fix(&|i| (y + i - 4) * w + x);
        }
    }
}

/// Moyenne pondérée 1-4-6-4-1 dans les deux sens, en sautant `step` pixels.
fn spread(v: &[f32], w: usize, h: usize, step: usize) -> Vec<f32> {
    const WEIGHTS: [f32; 5] = [0.0625, 0.25, 0.375, 0.25, 0.0625];
    let at = |i: usize, k: usize, n: usize| {
        (i as i64 + (k as i64 - 2) * step as i64).clamp(0, n as i64 - 1) as usize
    };
    let mut across = vec![0.0f32; v.len()];
    for (out, row) in across.chunks_exact_mut(w).zip(v.chunks_exact(w)) {
        for (x, o) in out.iter_mut().enumerate() {
            for (k, weight) in WEIGHTS.iter().enumerate() {
                *o += row[at(x, k, w)] * weight;
            }
        }
    }
    let mut out = vec![0.0f32; v.len()];
    for (y, o) in out.chunks_exact_mut(w).enumerate() {
        for (k, weight) in WEIGHTS.iter().enumerate() {
            let row = &across[at(y, k, h) * w..][..w];
            for (o, v) in o.iter_mut().zip(row) {
                *o += v * weight;
            }
        }
    }
    out
}

/// Efface les vagues de couleur d'un tissu ou d'un écran photographiés. Seule la couleur
/// change, jamais la lumière. Là où la couleur moyenne change franchement, c'est un contour :
/// il reste tel quel.
fn moire(t: &mut Tile, amount: f32, scales: u32) {
    let (w, h) = (t.width, t.height);
    let parts = [t.plane(|c| c[2] - luma(c)), t.plane(|c| c[0] - luma(c))];
    let calm = parts.each_ref().map(|part| {
        let first = spread(part, w, h, 1);
        (1..scales).fold(first, |v, j| spread(&v, w, h, 1 << j))
    });
    let reach = 1usize << (scales - 1);
    let mut edge = vec![0.0f32; w * h];
    for v in &calm {
        for (i, e) in edge.iter_mut().enumerate() {
            let (x, y) = (i % w, i / w);
            let across = v[y * w + (x + reach).min(w - 1)] - v[y * w + x.saturating_sub(reach)];
            let down = v[(y + reach).min(h - 1) * w + x] - v[y.saturating_sub(reach) * w + x];
            *e = e.max(across.abs()).max(down.abs());
        }
    }
    for (i, c) in t.rgb.iter_mut().enumerate() {
        let keep = amount * (1.0 - smooth(edge[i] / EDGE));
        if keep > 0.0 {
            let y = luma(*c);
            let at = |k: usize| y + parts[k][i] + (calm[k][i] - parts[k][i]) * keep;
            let (b, r) = (at(0), at(1));
            *c = [r, (y - 0.299 * r - 0.114 * b) / 0.587, b];
        }
    }
}

/// Débruitage par échelles : à chacune, une variation trop faible pour être un détail s'efface.
fn denoise(t: &mut Tile, [light, color]: [f32; 2], scales: u32, depth: u32) {
    let (w, h) = (t.width, t.height);
    let clean = |mut v: Vec<f32>, noise: f32| -> Vec<f32> {
        let mut kept = vec![0.0f32; v.len()];
        for j in 0..scales {
            let low = spread(&v, w, h, 1 << j);
            let limit = 3.0 * noise * NOISE[(j + depth) as usize];
            for ((k, v), low) in kept.iter_mut().zip(&v).zip(&low) {
                let d = v - low;
                // Seuil progressif : un vrai contour reste presque intact.
                if d.abs() > limit {
                    *k += d - limit * limit / d;
                }
            }
            v = low;
        }
        kept.iter().zip(&v).map(|(k, v)| k + v).collect()
    };
    let y = t.plane(luma);
    let blue = t.plane(|c| c[2] - luma(c));
    let red = t.plane(|c| c[0] - luma(c));
    let y = if light > 0.0 {
        clean(y, 0.05 * light)
    } else {
        y
    };
    let (blue, red) = if color > 0.0 {
        (clean(blue, 0.09 * color), clean(red, 0.09 * color))
    } else {
        (blue, red)
    };
    for (i, c) in t.rgb.iter_mut().enumerate() {
        let (r, b) = (y[i] + red[i], y[i] + blue[i]);
        *c = [r, (y[i] - 0.299 * r - 0.114 * b) / 0.587, b];
    }
}

fn reach(sigma: f32) -> usize {
    (sigma * 3.0).ceil() as usize
}

fn gaussian(v: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let r = reach(sigma);
    let mut weights: Vec<f32> = (0..=2 * r)
        .map(|i| (-(i as f32 - r as f32).powi(2) / (2.0 * sigma * sigma)).exp())
        .collect();
    let sum: f32 = weights.iter().sum();
    weights.iter_mut().for_each(|w| *w /= sum);
    let at = |i: usize, k: usize, n: usize| (i + k).saturating_sub(r).min(n - 1);
    let mut across = vec![0.0f32; v.len()];
    for (out, row) in across.chunks_exact_mut(w).zip(v.chunks_exact(w)) {
        for (x, o) in out.iter_mut().enumerate() {
            for (k, weight) in weights.iter().enumerate() {
                *o += row[at(x, k, w)] * weight;
            }
        }
    }
    let mut out = vec![0.0f32; v.len()];
    for (y, o) in out.chunks_exact_mut(w).enumerate() {
        for (k, weight) in weights.iter().enumerate() {
            let row = &across[at(y, k, h) * w..][..w];
            for (o, v) in o.iter_mut().zip(row) {
                *o += v * weight;
            }
        }
    }
    out
}

/// Ajoute `more` à la luminosité, sans dépasser de plus d'un quart l'écart local.
fn add_limited(t: &mut Tile, y: &[f32], wanted: &[f32]) {
    let (w, h) = (t.width, t.height);
    for i in 0..y.len() {
        let (x, r) = (i % w, i / w);
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        for j in r.saturating_sub(1)..(r + 2).min(h) {
            for v in &y[j * w + x.saturating_sub(1)..j * w + (x + 2).min(w)] {
                (low, high) = (low.min(*v), high.max(*v));
            }
        }
        let room = (high - low) * 0.25;
        let more = wanted[i].clamp(low - room, high + room) - y[i];
        t.rgb[i] = t.rgb[i].map(|v| v + more);
    }
}

/// Défloutage de Richardson et Lucy, sur la luminosité, pour un flou régulier.
fn deblur(t: &mut Tile, amount: f32, sigma: f32) {
    let (w, h) = (t.width, t.height);
    let y = t.plane(luma);
    let seen: Vec<f32> = y.iter().map(|v| v.max(1e-3)).collect();
    let mut guess = seen.clone();
    for _ in 0..DEBLUR_STEPS {
        let again = gaussian(&guess, w, h, sigma);
        let ratio: Vec<f32> = seen
            .iter()
            .zip(&again)
            .map(|(s, a)| s / a.max(1e-4))
            .collect();
        let back = gaussian(&ratio, w, h, sigma);
        for (g, b) in guess.iter_mut().zip(&back) {
            *g *= b;
        }
    }
    let wanted: Vec<f32> = (0..y.len())
        .map(|i| y[i] + (guess[i] - seen[i]) * amount)
        .collect();
    add_limited(t, &y, &wanted);
}

/// Masque flou sur la luminosité. Sous le seuil, une variation est tenue pour du bruit.
fn sharpen(t: &mut Tile, s: Sharpen) {
    let y = t.plane(luma);
    let soft = gaussian(&y, t.width, t.height, s.sigma);
    let limit = s.threshold * 0.08;
    let wanted: Vec<f32> = y
        .iter()
        .zip(&soft)
        .map(|(y, soft)| {
            let d = y - soft;
            let part = if limit > 0.0 {
                smooth(d.abs() / limit)
            } else {
                1.0
            };
            y + d * part * s.amount * 3.0
        })
        .collect();
    add_limited(t, &y, &wanted);
}
