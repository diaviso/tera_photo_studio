//! Contrôle de chaque image avant qu'elle ne sorte de l'application (doc 05).
//!
//! Cette bibliothèque tourne dans le cœur, pas dans le worker qui a produit
//! l'image. Elle ne lit que le format interne et refait elle-même les calculs.
//!
//! Sans modèle appris, le résultat doit être exactement la photo développée selon sa recette,
//! puis agrandie par la méthode classique. Les bornes de la recette sont contrôlées par le
//! cœur (doc 19).
//!
//! Avec un modèle appris ([`check_learnt`]), chaque pixel d'une personne reste celui de cette
//! méthode classique, au bit près, et le reste est exactement le dosage annoncé.
//!
//! La recette peut en plus traiter un endroit autrement que le reste. Les pixels protégés
//! sont alors comparés à la même photo sans rien de local : identiques en Strict, écart
//! mesuré en Pro.

use std::cell::RefCell;

use rayon::prelude::*;
use tp_enhance::blend::{Choice, Classic, Measured, STEPS, TARGET, compose};
use tp_enhance::crown::Scene;
use tp_image_core::color::Output;
use tp_image_core::raster::{Info, Rows, Space};
use tp_image_core::resample::{Plan, Scratch};
use tp_image_core::tone::{Rgb, luminance, to_oklab};
use tp_image_core::{Error, Progress, Result};

/// Version des règles ci-dessous. Change avec elles.
pub const POLICY: &str = "learnt-around-1";

/// Écart admis pour un JPEG relu, sur 255 : moyenne de chaque carré de 8 × 8
/// pixels, et écart quadratique de toute l'image. Mesuré sur 26 photos et quatre
/// images de synthèse volontairement difficiles : 10,1 en qualité 60, 5,6 en
/// qualité 80, 2,3 en qualité 95. Les limites laissent une marge d'un quart.
fn jpeg_limit(quality: u32) -> f32 {
    let q = quality.clamp(60, 95) as f32;
    if q < 80.0 {
        12.5 - (q - 60.0) * 0.275
    } else {
        7.0 - (q - 80.0) * 0.27
    }
}

/// Qualité minimale proposée : en dessous, le contrôle ne dirait plus rien d'utile.
pub const MIN_JPEG_QUALITY: u32 = 60;
const BLOCK: usize = 8;

/// Raison d'un refus : clé d'un texte de l'interface. `None` : l'image passe.
pub type Refusal = Option<&'static str>;

/// Refait tout l'agrandissement depuis `base`, la photo développée par le cœur, et exige l'égalité exacte.
pub fn check_master(
    base: &mut dyn Rows,
    master: &mut dyn Rows,
    progress: Progress<'_>,
) -> Result<Refusal> {
    let to = master.info();
    if base.info().space != Space::LinearSrgb || to.space != Space::LinearSrgb {
        return Ok(Some("guard.wrong_space"));
    }
    let plan = Plan::new(base.info(), to.width, to.height)?;
    if plan.to != to {
        return Ok(Some("guard.wrong_shape"));
    }
    let row = to.row_len();
    let (mut scratch, mut expected, mut found) = (Scratch::default(), Vec::new(), Vec::new());
    let mut y = 0;
    while y < to.height {
        if !progress(y, to.height) {
            return Err(Error::Cancelled);
        }
        let end = (y + plan.band()).min(to.height);
        let len = (end - y) as usize * row;
        expected.resize(len, 0.0);
        found.resize(len, 0.0);
        plan.rows(base, y..end, &mut scratch, &mut expected)?;
        master.read(y, &mut found)?;
        // Une valeur qui n'est pas un nombre est différente de tout, elle-même comprise.
        let same = expected
            .par_chunks(row)
            .zip(found.par_chunks(row))
            .all(|(a, b)| a == b);
        if !same {
            return Ok(Some("guard.not_classic"));
        }
        y = end;
    }
    progress(to.height, to.height);
    Ok(None)
}

/// Référence classique du cœur. À chaque lecture, les personnes du résultat lui sont comparées :
/// cette comparaison ne passe par aucun calcul de la composition.
struct Watched<'a, 'b> {
    classic: Classic<'a>,
    master: &'a RefCell<&'b mut dyn Rows>,
    scene: &'a Scene<'a>,
    touched: bool,
}

impl Rows for Watched<'_, '_> {
    fn info(&self) -> Info {
        self.classic.info()
    }

    fn read(&mut self, y: u32, out: &mut [f32]) -> Result<()> {
        self.classic.read(y, out)?;
        let (info, scene) = (self.info(), self.scene);
        let mut made = vec![0.0f32; out.len()];
        self.master.borrow_mut().read(y, &mut made)?;
        let (row, n) = (info.row_len(), info.channels as usize);
        let lines = out.par_chunks_exact(row).zip(made.par_chunks_exact(row));
        let same = lines
            .zip(y..y + (out.len() / row) as u32)
            .all(|((a, b), y)| {
                let mut pixels = (0u32..).zip(a.chunks_exact(n).zip(b.chunks_exact(n)));
                let same = |a: &[f32], b: &[f32]| {
                    let mut values = a.iter().zip(b);
                    values.all(|(a, b)| a.to_bits() == b.to_bits())
                };
                pixels.all(|(x, (a, b))| same(a, b) || !scene.covers(x, y))
            });
        self.touched |= !same;
        Ok(())
    }
}

/// Limites de la dérive d'une image apprise, en valeurs perçues : moyenne des carrés de 16
/// pixels de la photo, et le plus écarté. Mesurés sur des scènes dessinées : 0,0065 et 0,018 au
/// plus quand le modèle est fidèle (ADR-19).
pub const DRIFT_MEAN: f32 = 0.01;
pub const DRIFT_WORST: f32 = 0.04;

/// Contrôle d'un résultat qui porte un détail appris.
#[derive(Clone, Copy, Debug)]
pub struct Learnt {
    pub refusal: Refusal,
    pub measured: Measured,
}

/// L'image apprise ressemble à la photo.
pub fn faithful(m: &Measured) -> bool {
    m.drift.mean <= DRIFT_MEAN && m.drift.worst <= DRIFT_WORST
}

/// Refait la référence depuis `base`, puis la composition avec le dosage annoncé. Exige que
/// chaque personne soit celle de la référence, que tout le reste soit exactement le dosage
/// annoncé, et que le raccord mesuré ici tienne dans la cible.
pub fn check_learnt(
    base: &mut dyn Rows,
    learnt: &mut dyn Rows,
    master: &mut dyn Rows,
    scene: &Scene<'_>,
    choice: Choice,
    progress: Progress<'_>,
) -> Result<Learnt> {
    let (info, row) = (master.info(), master.info().row_len());
    let nothing = Measured {
        seam: None,
        drift: Default::default(),
    };
    if info != scene.to || choice.step > STEPS || !(0.0..=1.0).contains(&choice.grain) {
        return Ok(Learnt {
            refusal: Some("guard.wrong_shape"),
            measured: nothing,
        });
    }
    let master = RefCell::new(master);
    let mut watched = Watched {
        classic: Classic::new(base, info.width, info.height)?,
        master: &master,
        scene,
        touched: false,
    };
    let (mut y, mut differs, mut made) = (0, false, Vec::new());
    let mut compare = |rows: &[f32]| {
        made.resize(rows.len(), 0.0f32);
        master.borrow_mut().read(y, &mut made)?;
        y += (rows.len() / row) as u32;
        let lines = rows.par_chunks(row).zip(made.par_chunks(row));
        differs |= !lines.all(|(a, b)| a == b);
        Ok(())
    };
    let measured = compose(scene, &mut watched, learnt, choice, progress, &mut compare)?;
    let refusal = if watched.touched {
        Some("guard.people_touched")
    } else if differs || y != info.height {
        Some("guard.not_as_told")
    } else if measured.seam.is_some_and(|s| !TARGET.contains(&s)) {
        Some("guard.seam_visible")
    } else {
        None
    };
    Ok(Learnt { refusal, measured })
}

/// Écart de couleur (OKLab × 100) à partir duquel un carré compte comme retouché : en
/// dessous, l'œil ne voit rien.
const SEEN: f64 = 1.0;
/// Limites au-delà desquelles un résultat Pro attend l'avis de l'utilisateur : couleur des
/// carrés retouchés en moyenne, couleur du carré le plus touché, énergie des détails fins.
/// Mesuré sur 39 images, sans visage réel : une zone de 0,2 EV passe toujours, une de 0,3 EV
/// une fois sur deux, une de 0,5 EV presque jamais (ADR-17).
pub const COLOUR_MEAN: f64 = 4.0;
pub const COLOUR_MAX: f64 = 8.0;
pub const DETAIL: [f64; 2] = [0.80, 1.25];
/// Énergie d'une surface unie, pour que deux aplats se valent.
const FLAT: f64 = 1e-6;

/// Ce que les retouches locales font aux pixels protégés.
#[derive(Clone, Copy, Debug)]
pub struct Shift {
    /// Pixels protégés comparés.
    pub pixels: u64,
    /// Pas un bit de différence.
    pub same: bool,
    pub colour_mean: f64,
    pub colour_max: f64,
    /// Carré du plus grand écart : gauche, haut, largeur et hauteur, en parts de l'image.
    pub worst: [f64; 4],
    /// 1 : autant de détails fins que sur la photo.
    pub detail: f64,
}

impl Shift {
    /// Ce qui demande l'avis de l'utilisateur. Un nombre impossible le demande aussi.
    pub fn doubts(&self) -> Vec<&'static str> {
        let calm = self.colour_mean <= COLOUR_MEAN && self.colour_max <= COLOUR_MAX;
        let mut out = Vec::new();
        if !calm {
            out.push("guard.colour_moved");
        }
        if !(DETAIL[0]..=DETAIL[1]).contains(&self.detail) {
            out.push("guard.detail_moved");
        }
        out
    }
}

/// Compare `made`, la photo développée selon sa recette, à `plain`, la même qui n'a reçu que
/// les réglages communs à toute l'image. `held` dit si un pixel est protégé.
/// `None` : les deux images n'ont pas la même forme.
pub fn compare(
    plain: &mut dyn Rows,
    made: &mut dyn Rows,
    held: &(dyn Fn(u32, u32) -> bool + Sync),
    progress: Progress<'_>,
) -> Result<Option<Shift>> {
    let info = plain.info();
    if info != made.info() || info.space != Space::LinearSrgb {
        return Ok(None);
    }
    let row = info.row_len();
    let band = ((16 << 20) / (row * BLOCK)).clamp(1, 32) * BLOCK;
    let (mut a, mut b, mut sum) = (Vec::new(), Vec::new(), Total::default());
    let mut y = 0;
    while y < info.height {
        if !progress(y, info.height) {
            return Err(Error::Cancelled);
        }
        let rows = band.min((info.height - y) as usize);
        a.resize(rows * row, 0.0);
        b.resize(rows * row, 0.0);
        plain.read(y, &mut a)?;
        made.read(y, &mut b)?;
        let strips = a.par_chunks(row * BLOCK).zip(b.par_chunks(row * BLOCK));
        let strip = |(top, (a, b)): (u32, (&[f32], &[f32]))| {
            let across = (0..info.width).step_by(BLOCK);
            let square = |x: u32| {
                let keep = |i: usize, j: usize| {
                    let (x, y) = (x + i as u32, top + j as u32);
                    x < info.width && j * row < a.len() && held(x, y)
                };
                let found = square_shift(a, b, (row, x as usize, info.channels as usize), keep);
                Total {
                    worst: [x, top],
                    ..found
                }
            };
            across.map(square).fold(Total::default(), Total::plus)
        };
        let tops = (0..rows.div_ceil(BLOCK) as u32).into_par_iter();
        sum = tops
            .map(|n| y + n * BLOCK as u32)
            .zip(strips)
            .map(strip)
            .reduce(Total::default, Total::plus)
            .plus(sum);
        y += rows as u32;
    }
    progress(info.height, info.height);
    let flat = sum.squares * FLAT;
    let part = |from: u32, whole: u32| {
        let side = (whole - from).min(BLOCK as u32);
        [from, side].map(|v| f64::from(v) / f64::from(whole))
    };
    let ([x, width], [y, height]) = (
        part(sum.worst[0], info.width),
        part(sum.worst[1], info.height),
    );
    Ok(Some(Shift {
        pixels: sum.pixels,
        same: !sum.changed,
        colour_mean: if sum.moved > 0.0 {
            sum.colour / sum.moved
        } else {
            0.0
        },
        colour_max: sum.colour_max,
        worst: [x, y, width, height],
        detail: if sum.squares > 0.0 {
            (sum.detail[1] + flat) / (sum.detail[0] + flat)
        } else {
            1.0
        },
    }))
}

/// Total de plusieurs carrés de 8 × 8 pixels.
#[derive(Clone, Copy, Default)]
struct Total {
    pixels: u64,
    changed: bool,
    squares: f64,
    /// Carrés dont la couleur bouge visiblement, et total de leurs écarts.
    moved: f64,
    colour: f64,
    colour_max: f64,
    /// Coin du carré qui a ce plus grand écart, en pixels.
    worst: [u32; 2],
    /// Énergie des détails fins, dans la photo puis dans le résultat.
    detail: [f64; 2],
}

impl Total {
    fn plus(self, o: Self) -> Self {
        // `f64::max` oublierait un écart qui n'est pas un nombre.
        let more = o.colour_max > self.colour_max || o.colour_max.is_nan();
        Self {
            pixels: self.pixels + o.pixels,
            changed: self.changed || o.changed,
            squares: self.squares + o.squares,
            moved: self.moved + o.moved,
            colour: self.colour + o.colour,
            colour_max: if more { o.colour_max } else { self.colour_max },
            worst: if more { o.worst } else { self.worst },
            detail: [self.detail[0] + o.detail[0], self.detail[1] + o.detail[1]],
        }
    }
}

type Kept = [[bool; BLOCK]; BLOCK];

/// Écart des pixels protégés d'un carré, qui commence à la colonne `left` de la bande.
fn square_shift(
    a: &[f32],
    b: &[f32],
    (row, left, channels): (usize, usize, usize),
    held: impl Fn(usize, usize) -> bool,
) -> Total {
    let kept: Kept = std::array::from_fn(|j| std::array::from_fn(|i| held(i, j)));
    let pixels = kept.iter().flatten().filter(|k| **k).count();
    if pixels == 0 {
        return Total::default();
    }
    let at = |i: usize, j: usize| j * row + (left + i) * channels;
    let differs = |(j, line): (usize, &[bool; BLOCK])| {
        let cells = (0..BLOCK).filter(|i| line[*i]).map(|i| at(i, j));
        // Une valeur qui n'est pas un nombre est différente de tout, elle-même comprise.
        cells.map(|n| n..n + channels).any(|n| a[n.clone()] != b[n])
    };
    let changed = kept.iter().enumerate().any(differs);
    let (from, before) = look(a, &kept, at);
    if !changed {
        return Total {
            pixels: pixels as u64,
            squares: 1.0,
            detail: [before; 2],
            ..Total::default()
        };
    }
    let (to, after) = look(b, &kept, at);
    let (from, to) = (to_oklab(from), to_oklab(to));
    let gaps = from.iter().zip(to).map(|(a, b)| f64::from(a - b).powi(2));
    let gap = gaps.sum::<f64>().sqrt() * 100.0;
    let moved = gap >= SEEN || gap.is_nan();
    Total {
        pixels: pixels as u64,
        changed,
        squares: 1.0,
        moved: f64::from(u8::from(moved)),
        colour: if moved { gap } else { 0.0 },
        colour_max: gap,
        detail: [before, after],
        ..Total::default()
    }
}

/// Couleur moyenne d'un carré, et énergie de ses détails fins : carré des écarts entre
/// voisins, rapporté à sa lumière pour qu'éclaircir ne compte pas.
fn look(v: &[f32], kept: &Kept, at: impl Fn(usize, usize) -> usize) -> (Rgb, f64) {
    let (mut sum, mut count) = ([0.0f32; 3], 0.0f32);
    let mut light = [[0.0f32; BLOCK]; BLOCK];
    for (j, line) in kept.iter().enumerate() {
        for i in (0..BLOCK).filter(|i| line[*i]) {
            let n = at(i, j);
            let c = [v[n], v[n + 1], v[n + 2]];
            sum = std::array::from_fn(|k| sum[k] + c[k]);
            light[j][i] = luminance(c);
            count += 1.0;
        }
    }
    let mean = sum.map(|s| s / count);
    let (mut energy, mut pairs) = (0.0f64, 0.0f64);
    let mut pair = |a: (usize, usize), b: (usize, usize)| {
        if kept[a.1][a.0] && kept[b.1][b.0] {
            energy += f64::from(light[b.1][b.0] - light[a.1][a.0]).powi(2);
            pairs += 1.0;
        }
    };
    for j in 0..BLOCK {
        for i in 1..BLOCK {
            pair((i - 1, j), (i, j));
            pair((j, i - 1), (j, i));
        }
    }
    let scale = f64::from(luminance(mean)) + 0.02;
    (mean, energy / f64::max(pairs, 1.0) / (scale * scale))
}

/// Plus grand écart d'un carré, et écart quadratique moyen, sur 255.
#[derive(Clone, Copy, Debug, Default)]
pub struct Drift {
    pub block: f32,
    pub rms: f32,
}

/// Compare le fichier relu à ce que l'image contrôlée doit donner une fois écrite.
pub fn measure(
    master: &mut dyn Rows,
    file: &mut dyn Rows,
    out: Output,
    progress: Progress<'_>,
) -> Result<Option<Drift>> {
    let (from, to) = (master.info(), file.info());
    let same_shape = (from.width, from.height) == (to.width, to.height)
        && to.channels as usize == out.channels();
    if !same_shape || from.space != Space::LinearSrgb || to.space != Space::Encoded {
        return Ok(None);
    }
    let (row, wide) = (from.row_len(), to.row_len());
    let band = ((16 << 20) / (row * BLOCK)).clamp(1, 64) * BLOCK;
    let (mut a, mut b) = (Vec::new(), Vec::new());
    let (mut worst, mut squares) = (0.0f32, 0.0f64);
    let mut y = 0;
    while y < from.height {
        if !progress(y, from.height) {
            return Err(Error::Cancelled);
        }
        let rows = band.min((from.height - y) as usize);
        a.resize(rows * row, 0.0);
        b.resize(rows * wide, 0.0);
        master.read(y, &mut a)?;
        file.read(y, &mut b)?;
        let strips = a.par_chunks(row * BLOCK).zip(b.par_chunks(wide * BLOCK));
        let strip = |(a, b): (&[f32], &[f32])| {
            strip_drift(a, b, from.channels as usize, out, from.width as usize)
        };
        let (w, s) = strips
            .map(strip)
            .reduce(|| (0.0, 0.0), |x, y| (x.0.max(y.0), x.1 + y.1));
        worst = worst.max(w);
        squares += s;
        y += rows as u32;
    }
    progress(from.height, from.height);
    let count = to.pixels() * u64::from(to.channels);
    Ok(Some(Drift {
        block: worst,
        rms: (squares / count as f64).sqrt() as f32,
    }))
}

/// Pire carré d'une bande de huit lignes, et somme des carrés des écarts.
fn strip_drift(a: &[f32], b: &[f32], from: usize, out: Output, width: usize) -> (f32, f64) {
    let (n, max) = (out.channels(), out.max());
    let blocks = width.div_ceil(BLOCK);
    let mut sums = vec![0.0f32; blocks * n];
    let mut counts = vec![0.0f32; blocks];
    let mut squares = 0.0f64;
    for (a, b) in a.chunks(width * from).zip(b.chunks(width * n)) {
        for (x, (p, q)) in a.chunks_exact(from).zip(b.chunks_exact(n)).enumerate() {
            let want = out.quantize(p);
            counts[x / BLOCK] += 1.0;
            for c in 0..n {
                let gap = ((q[c] * max).round() - f32::from(want[c])) * 255.0 / max;
                sums[x / BLOCK * n + c] += gap;
                squares += f64::from(gap) * f64::from(gap);
            }
        }
    }
    let means = sums.iter().zip(0..).map(|(s, i)| (s / counts[i / n]).abs());
    (means.fold(0.0, f32::max), squares)
}

/// `quality` : celle du JPEG. `None` pour un PNG, qui doit être identique.
pub fn check_file(
    master: &mut dyn Rows,
    file: &mut dyn Rows,
    out: Output,
    quality: Option<u32>,
    progress: Progress<'_>,
) -> Result<Refusal> {
    let Some(drift) = measure(master, file, out, progress)? else {
        return Ok(Some("guard.wrong_shape"));
    };
    // Écrit ainsi, un écart qui n'est pas un nombre est refusé.
    let limit = quality.map_or(0.0, jpeg_limit);
    let close = drift.block <= limit && drift.rms <= limit;
    Ok(if close {
        None
    } else {
        Some("guard.file_differs")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tp_enhance::blend::choose;
    use tp_enhance::crown::Crown;
    use tp_image_core::color::{Gamut, decode};
    use tp_image_core::geometry::Geometry;
    use tp_image_core::raster::{Info, Memory};
    use tp_image_core::shield::Shield;

    fn photo() -> Memory {
        let value = |i: u32| decode(((i * 37) % 200 + 20) as f32 / 255.0);
        Memory {
            info: Info::new(40, 24, 3, Space::LinearSrgb).unwrap(),
            samples: (0..40 * 24 * 3).map(value).collect(),
        }
    }

    fn enlarged(base: &mut Memory) -> Memory {
        let plan = Plan::new(base.info, 80, 48).unwrap();
        let mut samples = Vec::new();
        plan.run(base, &mut |_, _| true, &mut |_, r| {
            samples.extend_from_slice(r);
            Ok(())
        })
        .unwrap();
        Memory {
            info: plan.to,
            samples,
        }
    }

    const PNG: Output = Output {
        gamut: Gamut::Srgb,
        sixteen_bits: false,
        alpha: false,
    };

    fn written(master: &Memory) -> Memory {
        let mut info = master.info;
        info.space = Space::Encoded;
        let pixels = master.samples.chunks(3);
        let samples = pixels.flat_map(|p| PNG.quantize(p).into_iter().take(3));
        Memory {
            info,
            samples: samples.map(|v| f32::from(v) / 255.0).collect(),
        }
    }

    #[test]
    fn learnt_detail_passes_only_as_told_and_never_on_someone() {
        const SIZE: (u32, u32) = (400, 300);
        let value = |i: u32| decode(((i * 37) % 200 + 20) as f32 / 255.0);
        let mut base = Memory {
            info: Info::new(SIZE.0, SIZE.1, 3, Space::LinearSrgb).unwrap(),
            samples: (0..SIZE.0 * SIZE.1 * 3).map(value).collect(),
        };
        let (w, h) = Shield::size_for(SIZE.0, SIZE.1).unwrap();
        let inside = |i: u32| (i % w).abs_diff(w / 2) < w / 10 && (i / w).abs_diff(h / 2) < h / 8;
        let cells = (0..w * h).map(|i| u8::from(inside(i)) * 255).collect();
        let shield = Shield::new(w, h, cells).unwrap().completed();
        let crown = Crown::new(&shield, SIZE, 20.0).unwrap();
        let neutral = serde_json::from_str("{}").unwrap();
        let geometry = Geometry::new(&neutral, SIZE.0, SIZE.1).unwrap();
        let to = Info::new(SIZE.0 * 2, SIZE.1 * 2, 3, Space::LinearSrgb).unwrap();
        let scene = Scene {
            geometry: &geometry,
            photo: SIZE,
            to,
            crown: Some(&crown),
        };
        let mut learnt = Memory {
            info: to,
            samples: vec![0.0; to.row_len() * to.height as usize],
        };
        let mut classic = Classic::new(&mut base, to.width, to.height).unwrap();
        classic.read(0, &mut learnt.samples).unwrap();
        for (i, v) in learnt.samples.iter_mut().enumerate() {
            *v += ((i * 7919) % 13) as f32 * 1e-4;
        }
        let choice = choose(&scene, &mut classic, &mut learnt, 1.0, &mut |_, _| true).unwrap();
        assert!(choice.step > 0);
        let mut made = Vec::new();
        compose(
            &scene,
            &mut classic,
            &mut learnt,
            choice,
            &mut |_, _| true,
            &mut |r| {
                made.extend_from_slice(r);
                Ok(())
            },
        )
        .unwrap();
        drop(classic);
        let mut master = Memory {
            info: to,
            samples: made,
        };
        let mut check = |learnt: &mut Memory, master: &mut Memory, choice| {
            let tick = &mut |_, _| true;
            let found = check_learnt(&mut base, learnt, master, &scene, choice, tick).unwrap();
            (found.refusal, faithful(&found.measured))
        };
        assert_eq!(check(&mut learnt, &mut master, choice), (None, true));

        // Une seule valeur, de la plus petite différence qui existe.
        let at = |x: usize, y: usize| (y * to.width as usize + x) * 3 + 1;
        for (place, reason) in [
            (at(400, 300), "guard.people_touched"),
            (at(5, 5), "guard.not_as_told"),
        ] {
            let before = master.samples[place];
            for changed in [f32::from_bits(before.to_bits() + 1), f32::NAN] {
                master.samples[place] = changed;
                assert_eq!(check(&mut learnt, &mut master, choice).0, Some(reason));
            }
            master.samples[place] = before;
        }
        // Un autre dosage, ou une autre image, que ceux annoncés.
        let told = check(&mut learnt, &mut master, choice.lower()).0;
        assert_eq!(told, Some("guard.not_as_told"));
        learnt.samples[at(5, 5)] *= 1.5;
        let told = check(&mut learnt, &mut master, choice).0;
        assert_eq!(told, Some("guard.not_as_told"));
        let short = Info::new(to.width, to.height - 1, 3, to.space).unwrap();
        master.info = short;
        let told = check(&mut learnt, &mut master, choice).0;
        assert_eq!(told, Some("guard.wrong_shape"));
    }

    #[test]
    fn an_honest_enlargement_passes_and_one_changed_value_does_not() {
        let mut base = photo();
        let mut master = enlarged(&mut base);
        let mut check = |m: &mut Memory| check_master(&mut base, m, &mut |_, _| true).unwrap();
        assert_eq!(check(&mut master), None);
        for changed in [1e-6, f32::NAN, f32::INFINITY] {
            let before = master.samples[5000];
            master.samples[5000] += changed;
            assert_eq!(check(&mut master), Some("guard.not_classic"));
            master.samples[5000] = before;
        }
        master.info.space = Space::Encoded;
        assert_eq!(check(&mut master), Some("guard.wrong_space"));
    }

    #[test]
    fn a_lossless_file_must_be_identical() {
        let mut master = enlarged(&mut photo());
        let mut file = written(&master);
        let mut check = |f: &mut Memory, quality| {
            check_file(&mut master, f, PNG, quality, &mut |_, _| true).unwrap()
        };
        assert_eq!(check(&mut file, None), None);
        file.samples[77] += 1.0 / 255.0;
        assert_eq!(check(&mut file, None), Some("guard.file_differs"));
        assert_eq!(check(&mut file, Some(95)), None);
        // Un carré de 8 × 8 repeint : l'image entière bouge peu, le carré beaucoup.
        for y in 16..24 {
            for x in 32..40 {
                for c in 0..3 {
                    file.samples[(y * 80 + x) * 3 + c] = 1.0;
                }
            }
        }
        assert_eq!(check(&mut file, Some(95)), Some("guard.file_differs"));
        file.info.height -= 1;
        assert_eq!(check(&mut file, Some(95)), Some("guard.wrong_shape"));
    }

    fn shift(plain: &mut Memory, made: &mut Memory, held: fn(u32, u32) -> bool) -> Shift {
        let found = compare(plain, made, &held, &mut |_, _| true).unwrap();
        found.unwrap()
    }

    #[test]
    fn only_protected_pixels_are_compared() {
        let (mut plain, mut made) = (photo(), photo());
        let left = |x: u32, _: u32| x < 20;
        let all = shift(&mut plain, &mut made, |_, _| true);
        assert!(all.same && all.pixels == 40 * 24 && all.detail == 1.0);
        assert_eq!((all.colour_mean, all.colour_max), (0.0, 0.0));
        assert!(all.doubts().is_empty());
        // Tout change à droite : rien à signaler à gauche.
        for (n, v) in made.samples.iter_mut().enumerate() {
            if n / 3 % 40 >= 20 {
                *v = 1.0 - *v;
            }
        }
        let same = shift(&mut plain, &mut made, left);
        assert!(same.same && same.pixels == 20 * 24 && same.doubts().is_empty());
        // Le plus petit écart possible se voit, sans rien peser.
        made.samples[0] = f32::from_bits(made.samples[0].to_bits() + 1);
        let bit = shift(&mut plain, &mut made, left);
        assert!(!bit.same && bit.colour_mean == 0.0 && bit.doubts().is_empty());
        let none = shift(&mut plain, &mut made, |_, _| false);
        assert!(none.same && none.pixels == 0 && none.detail == 1.0 && none.doubts().is_empty());
        made.info.width = 20;
        let found = compare(&mut plain, &mut made, &left, &mut |_, _| true).unwrap();
        assert!(found.is_none());
    }

    /// Une image texturée, multipliée par `gain` dans un disque aux bords doux.
    fn lit(gain: f32) -> Memory {
        let info = Info::new(64, 64, 3, Space::LinearSrgb).unwrap();
        let samples = (0..64 * 64).flat_map(|n| {
            let (x, y) = ((n % 64) as f32, (n / 64) as f32);
            let t = ((28.0 - (x - 32.0).hypot(y - 32.0)) / 16.0).clamp(0.0, 1.0);
            let v = 0.2 + 0.05 * (x * 0.9).sin() + 0.04 * (y * 0.8).cos();
            [1.0, 0.8, 0.7].map(|k| k * v * (1.0 + (gain - 1.0) * t))
        });
        Memory {
            info,
            samples: samples.collect(),
        }
    }

    #[test]
    fn a_light_touch_passes_and_a_strong_one_asks_for_a_review() {
        let measured = |ev: f32| shift(&mut lit(1.0), &mut lit(ev.exp2()), |_, _| true);
        let soft = measured(0.15);
        assert!(!soft.same && soft.colour_mean > SEEN && soft.colour_max < COLOUR_MEAN);
        assert!((0.95..1.1).contains(&soft.detail), "{soft:?}");
        assert!(soft.doubts().is_empty(), "{soft:?}");
        for ev in [0.8, -0.8] {
            let strong = measured(ev);
            assert_eq!(strong.doubts(), ["guard.colour_moved"], "{ev} : {strong:?}");
            assert!(strong.colour_max >= strong.colour_mean);
        }
        // Un nombre impossible n'est jamais un résultat acceptable sans avis.
        let mut broken = lit(1.0);
        broken.samples[3 * (32 * 64 + 32)] = f32::NAN;
        let broken = shift(&mut lit(1.0), &mut broken, |_, _| true);
        assert_eq!(
            broken.doubts(),
            ["guard.colour_moved", "guard.detail_moved"]
        );
    }

    #[test]
    fn the_worst_square_is_where_the_picture_changed_the_most() {
        let mut made = lit(1.05);
        // Un seul carré change nettement ; un autre, hors de ce qui est protégé, change plus.
        for (left, top, force) in [(24, 40, 2.0), (56, 0, 4.0)] {
            for n in (0..64).map(|i| (top + i / 8) * 64 + left + i % 8) {
                made.samples[n * 3..][..3]
                    .iter_mut()
                    .for_each(|v| *v *= force);
            }
        }
        let found = shift(&mut lit(1.0), &mut made, |x, _| x < 48);
        let eighth = 1.0 / 8.0;
        assert_eq!(found.worst, [3.0 * eighth, 5.0 * eighth, eighth, eighth]);
    }

    #[test]
    fn each_limit_is_accepted_and_passing_it_asks_for_a_review() {
        let calm = Shift {
            pixels: 1,
            same: false,
            colour_mean: COLOUR_MEAN,
            colour_max: COLOUR_MAX,
            worst: [0.0; 4],
            detail: DETAIL[1],
        };
        assert!(calm.doubts().is_empty());
        let mut other = calm;
        other.detail = DETAIL[0];
        assert!(other.doubts().is_empty());
        for (colour_mean, colour_max) in [(4.01, 8.0), (4.0, 8.01), (f64::NAN, 0.0)] {
            other = Shift {
                colour_mean,
                colour_max,
                ..calm
            };
            assert_eq!(other.doubts(), ["guard.colour_moved"]);
        }
        for detail in [0.799, 1.251, f64::NAN] {
            assert_eq!(Shift { detail, ..calm }.doubts(), ["guard.detail_moved"]);
        }
    }

    #[test]
    fn smoothing_or_sharpening_a_face_shows_in_its_details() {
        // Un grain d'un pixel, plus ou moins fort, autour de la même couleur.
        let grained = |force: f32| {
            let mut m = lit(1.0);
            for (n, v) in m.samples.iter_mut().enumerate() {
                let up = (n / 3 % 64 + n / 192).is_multiple_of(2);
                *v *= if up { 1.0 + force } else { 1.0 - force };
            }
            m
        };
        let measured = |force: f32| shift(&mut grained(0.1), &mut grained(force), |_, _| true);
        assert!(measured(0.105).doubts().is_empty());
        for force in [0.05, 0.15] {
            assert_eq!(measured(force).doubts(), ["guard.detail_moved"]);
        }
    }
}
