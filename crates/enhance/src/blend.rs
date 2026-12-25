//! Le résultat : la référence classique, plus une part mesurée du détail appris (ADR-06).
//!
//! `O = B + α·r·(C - B) + r·g`, en lumière linéaire. `r` vaut zéro sur les personnes et autour
//! d'elles : `B` y est recopié, sans aucun calcul. `α` baisse tant que le décor, près d'une
//! personne, n'a pas une netteté comparable à la sienne ; à zéro, le résultat est `B`.

use rayon::prelude::*;
use tp_image_core::color::{decode, encode};
use tp_image_core::raster::{Info, Rows};
use tp_image_core::resample::{Plan, Scratch};
use tp_image_core::tone::luminance;
use tp_image_core::{Error, Progress, Result};

use crate::crown::{FAR, NEAR, Scene, ramp};
use crate::{ALPHA_ALONE, ALPHA_NEAR_PEOPLE};

/// Netteté admise juste autour d'une personne, rapportée à la référence classique.
pub const TARGET: std::ops::RangeInclusive<f32> = 0.80..=1.25;
/// Le dosage se règle par vingtièmes de son maximum.
pub const STEPS: u32 = 20;
/// Le détail est ce qui dépasse d'un flou de deux pixels, au plus six de chaque côté.
const BLUR: f32 = 2.0;
const REACH: usize = 6;
/// Grain un peu adouci, comme celui d'un capteur agrandi.
const GRAIN_BLUR: f32 = 1.3;
const GRAIN_REACH: usize = 4;
/// En dessous de ce nombre de pixels, une mesure ne dit rien.
const LEAST: u64 = 500;
/// Détail invisible (un huitième de niveau sur 256) : un ciel uni ne divise pas par zéro.
const FLOOR: f64 = 0.0005 * 0.0005;
const BINS: usize = 4096;
/// Largeur d'une case : le quart de l'échelle en 4096 parts.
const PER_BIN: f32 = BINS as f32 * 4.0;

/// Référence classique, calculée à mesure qu'on la lit.
pub struct Classic<'a> {
    source: &'a mut dyn Rows,
    plan: Plan,
    scratch: Scratch,
}

impl<'a> Classic<'a> {
    pub fn new(source: &'a mut dyn Rows, width: u32, height: u32) -> Result<Self> {
        Ok(Self {
            plan: Plan::new(source.info(), width, height)?,
            source,
            scratch: Scratch::default(),
        })
    }
}

impl Rows for Classic<'_> {
    fn info(&self) -> Info {
        self.plan.to
    }

    fn read(&mut self, y: u32, out: &mut [f32]) -> Result<()> {
        let rows = (out.len() / self.plan.to.row_len()) as u32;
        self.plan
            .rows(&mut *self.source, y..y + rows, &mut self.scratch, out)
    }
}

/// Dosage retenu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    /// Dosage le plus fort admis ici, curseur compris.
    pub most: f32,
    /// Vingtièmes de `most` retenus.
    pub step: u32,
    /// Écart type du grain ajouté au décor, en valeurs perçues.
    pub grain: f32,
}

impl Choice {
    pub fn alpha(&self) -> f32 {
        self.most * self.step as f32 / STEPS as f32
    }

    /// Un cran plus bas. À zéro, il ne reste que la référence classique.
    pub fn lower(self) -> Self {
        let step = self.step.saturating_sub(1);
        let grain = if step == 0 { 0.0 } else { self.grain };
        Self {
            step,
            grain,
            ..self
        }
    }
}

/// Dosage le plus fort : 0,7 dès qu'une personne est protégée. `strength` : le curseur.
pub fn most(people: bool, strength: f32) -> f32 {
    let base = if people {
        ALPHA_NEAR_PEOPLE
    } else {
        ALPHA_ALONE
    };
    base * strength.clamp(0.0, 1.0)
}

/// Lignes traitées ensemble, avec de quoi mesurer le détail au-dessus et en dessous.
struct Band {
    /// Lignes utiles, dans les tampons.
    kept: std::ops::Range<usize>,
    top: u32,
    classic: Vec<f32>,
    learnt: Vec<f32>,
    /// Part du détail appris, et distance, de chaque pixel.
    share: Vec<f32>,
    away: Vec<f32>,
}

fn check(scene: &Scene<'_>, classic: Info, learnt: Info) -> Result<()> {
    let fits = classic == scene.to
        && (learnt.width, learnt.height) == (classic.width, classic.height)
        && learnt.channels == 3
        && learnt.space == classic.space;
    if fits {
        Ok(())
    } else {
        Err(Error::Invalid("les deux images n'ont pas la même forme"))
    }
}

/// Parcourt les deux images par bandes. `each` rend ce qu'il faut écrire ou compter.
fn bands(
    scene: &Scene<'_>,
    classic: &mut dyn Rows,
    learnt: &mut dyn Rows,
    progress: Progress<'_>,
    each: &mut dyn FnMut(&Band) -> Result<()>,
) -> Result<()> {
    let info = scene.to;
    check(scene, classic.info(), learnt.info())?;
    let row = info.row_len();
    let tall = ((12 << 20) / row).clamp(32, 256) as u32;
    let margin = if scene.crown.is_some() {
        REACH as u32
    } else {
        0
    };
    let n = info.channels as usize;
    for y in (0..info.height).step_by(tall as usize) {
        if !progress(y, info.height) {
            return Err(Error::Cancelled);
        }
        let top = y.saturating_sub(margin);
        let end = (y + tall).min(info.height);
        let rows = (end + margin).min(info.height) - top;
        let mut band = Band {
            kept: (y - top) as usize..(end - top) as usize,
            top,
            classic: vec![0.0; rows as usize * row],
            learnt: vec![0.0; rows as usize * info.width as usize * 3],
            share: Vec::new(),
            away: scene.away(top, rows),
        };
        classic.read(top, &mut band.classic)?;
        learnt.read(top, &mut band.learnt)?;
        if !band.learnt.par_iter().all(|v| v.is_finite()) {
            return Err(Error::Invalid("valeur impossible dans l'image apprise"));
        }
        // Un pixel à moitié transparent ne reçoit que la moitié du détail.
        band.share = band
            .away
            .par_iter()
            .zip(band.classic.par_chunks_exact(n))
            .map(|(away, p)| ramp(*away) * p.get(3).map_or(1.0, |a| a.clamp(0.0, 1.0)))
            .collect();
        each(&band)?;
    }
    progress(info.height, info.height);
    Ok(())
}

fn perceived(p: &[f32]) -> f32 {
    encode(luminance([p[0], p[1], p[2]]))
}

fn gauss<const N: usize>(sigma: f32) -> [f32; N] {
    let reach = (N / 2) as f64;
    let sigma = f64::from(sigma);
    let raw: [f64; N] =
        std::array::from_fn(|i| (-(i as f64 - reach).powi(2) / (2.0 * sigma * sigma)).exp());
    let sum: f64 = raw.iter().sum();
    raw.map(|v| (v / sum) as f32)
}

/// Une ligne de `plane` moins son flou : ce qui y est net.
fn detail(plane: &[f32], width: usize, y: usize) -> Vec<f32> {
    let kernel: [f32; 2 * REACH + 1] = gauss(BLUR);
    let height = plane.len() / width;
    let mut soft = vec![0.0f32; width + 2 * REACH];
    for (k, w) in kernel.iter().enumerate() {
        let at = (y + k).saturating_sub(REACH).min(height - 1);
        let line = &plane[at * width..][..width];
        for (s, v) in soft[REACH..].iter_mut().zip(line) {
            *s += w * v;
        }
    }
    let (first, last) = (soft[REACH], soft[REACH + width - 1]);
    soft[..REACH].fill(first);
    soft[REACH + width..].fill(last);
    let line = &plane[y * width..][..width];
    let blurred = soft.windows(kernel.len()).map(|s| {
        let parts = s.iter().zip(&kernel).map(|(v, w)| v * w);
        parts.sum::<f32>()
    });
    line.iter().zip(blurred).map(|(v, s)| v - s).collect()
}

fn near(away: f32) -> bool {
    away > 0.0 && away < NEAR
}

/// Décor où le grain se compare : hors de la transition, sans aller trop loin.
fn beside(away: f32) -> bool {
    (crate::crown::BAND..FAR).contains(&away)
}

/// Énergie du détail autour des personnes : référence, croisée, écart, et nombre de pixels.
#[derive(Clone, Copy, Default)]
struct Energy {
    classic: f64,
    cross: f64,
    change: f64,
    grain: f64,
    pixels: u64,
}

impl Energy {
    fn add(mut self, o: Self) -> Self {
        self.classic += o.classic;
        self.cross += o.cross;
        self.change += o.change;
        self.grain += o.grain;
        self.pixels += o.pixels;
        self
    }

    /// Netteté autour des personnes, rapportée à la référence. `None` : trop peu de décor.
    fn seam(&self, alpha: f32, grain: f32) -> Option<f32> {
        let (a, g) = (f64::from(alpha), f64::from(grain));
        let floor = FLOOR * self.pixels as f64;
        let mixed = self.classic + 2.0 * a * self.cross + a * a * self.change + g * g * self.grain;
        (self.pixels >= LEAST)
            .then(|| ((mixed.max(0.0) + floor) / (self.classic + floor)).sqrt() as f32)
    }
}

/// Bruit robuste : l'écart type d'un grain qui aurait cette médiane.
fn spread(bins: &[u32]) -> Option<f32> {
    let total: u64 = bins.iter().map(|b| u64::from(*b)).sum();
    let mut left = total / 2;
    let middle = bins.iter().position(|b| {
        let here = u64::from(*b);
        let found = left < here;
        left = left.saturating_sub(here);
        found
    })?;
    (total >= LEAST).then(|| 1.4826 * (middle as f32 + 0.5) / PER_BIN)
}

/// Choisit le dosage : le plus fort dont le raccord reste dans la cible, et le grain qui rend
/// au décor le bruit que le modèle a retiré.
pub fn choose(
    scene: &Scene<'_>,
    classic: &mut dyn Rows,
    learnt: &mut dyn Rows,
    strength: f32,
    progress: Progress<'_>,
) -> Result<Choice> {
    let most = most(scene.crown.is_some(), strength);
    let whole = Choice {
        most,
        step: STEPS,
        grain: 0.0,
    };
    if scene.crown.is_none() || most == 0.0 {
        check(scene, classic.info(), learnt.info())?;
        return Ok(if most == 0.0 {
            Choice { step: 0, ..whole }
        } else {
            whole
        });
    }
    let alpha = |step: u32| Choice { step, ..whole }.alpha();
    let (width, n) = (scene.to.width as usize, scene.to.channels as usize);
    let levels = STEPS as usize + 1;
    let mut energy = Energy::default();
    let mut bins = vec![0u32; levels * BINS];
    bands(scene, classic, learnt, progress, &mut |band| {
        if !band.away.iter().any(|a| near(*a) || beside(*a)) {
            return Ok(());
        }
        let before: Vec<f32> = band.classic.par_chunks_exact(n).map(perceived).collect();
        let change: Vec<f32> = before
            .par_iter()
            .zip(band.learnt.par_chunks_exact(3))
            .zip(&band.share)
            .map(|((b, c), r)| (perceived(c) - b) * r)
            .collect();
        let line = |y: usize| {
            let away = &band.away[y * width..][..width];
            let mut sum = Energy::default();
            let mut found: Vec<(f32, f32)> = Vec::new();
            if !away.iter().any(|a| near(*a) || beside(*a)) {
                return (sum, found);
            }
            let (b, d) = (detail(&before, width, y), detail(&change, width, y));
            let sampled = (band.top as usize + y).is_multiple_of(4);
            for (x, a) in away.iter().enumerate() {
                if near(*a) {
                    let (b, d, r) = (f64::from(b[x]), f64::from(d[x]), f64::from(ramp(*a)));
                    sum.classic += b * b;
                    sum.cross += b * d;
                    sum.change += d * d;
                    sum.grain += r * r;
                    sum.pixels += 1;
                } else if sampled && x.is_multiple_of(4) && beside(*a) {
                    found.push((b[x], d[x]));
                }
            }
            (sum, found)
        };
        let lines: Vec<_> = band.kept.clone().into_par_iter().map(line).collect();
        // Les lignes s'additionnent dans l'ordre : le même total à chaque calcul.
        energy = lines.iter().fold(energy, |e, l| e.add(l.0));
        bins.par_chunks_exact_mut(BINS)
            .zip(0..STEPS + 1)
            .for_each(|(bins, step)| {
                let a = alpha(step);
                for (b, d) in lines.iter().flat_map(|l| &l.1) {
                    let at = ((b + a * d).abs() * PER_BIN) as usize;
                    bins[at.min(BINS - 1)] += 1;
                }
            });
        Ok(())
    })?;
    let noise = |step: u32| spread(&bins[step as usize * BINS..][..BINS]);
    let steps = (0..=STEPS).rev().map(|step| {
        let lost = match (noise(0), noise(step)) {
            (Some(b), Some(o)) => (b * b - o * o).max(0.0).sqrt(),
            _ => 0.0,
        };
        let grain = if step == 0 { 0.0 } else { lost };
        Choice { most, step, grain }
    });
    let kept = steps.into_iter().find(|c| {
        let seam = energy.seam(c.alpha(), c.grain);
        c.step == 0 || seam.is_none_or(|s| TARGET.contains(&s))
    });
    Ok(kept.unwrap_or(Choice { step: 0, ..whole }))
}

/// Grain sans couleur, toujours le même à la même place, d'écart type 1 une fois mesuré comme
/// un détail.
struct Grain {
    kernel: [f32; 2 * GRAIN_REACH + 1],
}

impl Grain {
    fn new() -> Self {
        let kernel: [f32; 2 * GRAIN_REACH + 1] = gauss(GRAIN_BLUR);
        // Ce que devient un point isolé : adouci, puis moins son propre flou.
        let blur: [f32; 2 * REACH + 1] = gauss(BLUR);
        let size = kernel.len() + blur.len() - 1;
        let twice: Vec<f32> = (0..size)
            .map(|i| {
                let parts = kernel.iter().enumerate();
                parts
                    .filter_map(|(k, v)| Some(v * blur.get(i.checked_sub(k)?)?))
                    .sum()
            })
            .collect();
        let soft = |i: usize| i.checked_sub(REACH).and_then(|k| kernel.get(k)).copied();
        let mut power = 0.0f32;
        for j in 0..size {
            for i in 0..size {
                let near = soft(i).unwrap_or(0.0) * soft(j).unwrap_or(0.0);
                power += (near - twice[i] * twice[j]).powi(2);
            }
        }
        // Le noyau s'applique dans les deux sens : chacun prend la racine de la correction.
        let gain = power.powf(-0.25);
        Self {
            kernel: kernel.map(|k| k * gain),
        }
    }

    /// Tirage uniforme de moyenne nulle et d'écart type 1.
    fn white(x: u32, y: u32) -> f32 {
        let mut h = 0x5445_5241 ^ x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
        h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
        h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
        ((h ^ (h >> 15)) >> 8) as f32 / 8_388_607.5 * 1.732_050_8 - 1.732_050_8
    }

    fn line(&self, y: u32, width: usize) -> Vec<f32> {
        let mut tall = vec![0.0f32; width + 2 * GRAIN_REACH];
        for (j, w) in (0u32..).zip(&self.kernel) {
            for (i, v) in (0u32..).zip(tall.iter_mut()) {
                *v += w * Self::white(i, y + j);
            }
        }
        let wide = tall.windows(self.kernel.len());
        wide.map(|s| s.iter().zip(&self.kernel).map(|(v, w)| v * w).sum())
            .collect()
    }
}

/// Compose le résultat, et mesure son raccord et la dérive de l'image apprise. `sink` reçoit les lignes dans l'ordre. Un pixel
/// dont la part vaut zéro est recopié de la référence, au bit près.
pub fn compose(
    scene: &Scene<'_>,
    classic: &mut dyn Rows,
    learnt: &mut dyn Rows,
    choice: Choice,
    progress: Progress<'_>,
    sink: &mut dyn FnMut(&[f32]) -> Result<()>,
) -> Result<Measured> {
    let (width, n) = (scene.to.width as usize, scene.to.channels as usize);
    let alpha = choice.alpha();
    let grain = (choice.grain > 0.0).then(Grain::new);
    let (mut energy, mut drifting) = (Energy::default(), Drifting::new(scene));
    bands(scene, classic, learnt, progress, &mut |band| {
        drifting.add(band, width, n);
        let mut out = band.classic.clone();
        let line = |(y, out): (usize, &mut [f32])| {
            let share = &band.share[y * width..][..width];
            if alpha == 0.0 || share.iter().all(|r| *r <= 0.0) {
                return;
            }
            let extra = grain.as_ref().map(|g| g.line(band.top + y as u32, width));
            let learnt = band.learnt[y * width * 3..].as_chunks::<3>().0.iter();
            for (x, ((o, c), r)) in out.chunks_exact_mut(n).zip(learnt).zip(share).enumerate() {
                if *r <= 0.0 {
                    continue;
                }
                (0..3).for_each(|i| o[i] += alpha * r * (c[i] - o[i]));
                if let Some(g) = &extra {
                    let light = luminance([o[0], o[1], o[2]]);
                    let lift = decode(encode(light) + g[x] * choice.grain * r) - light;
                    o[..3].iter_mut().for_each(|v| *v += lift);
                }
            }
        };
        out.par_chunks_exact_mut(width * n)
            .enumerate()
            .for_each(line);
        if band.away.iter().any(|a| near(*a)) {
            let plane = |p: &[f32]| p.par_chunks_exact(n).map(perceived).collect::<Vec<f32>>();
            let (before, after) = (plane(&band.classic), plane(&out));
            let line = |y: usize| {
                let away = &band.away[y * width..][..width];
                let mut sum = Energy::default();
                if !away.iter().any(|a| near(*a)) {
                    return sum;
                }
                let (b, o) = (detail(&before, width, y), detail(&after, width, y));
                for x in (0..width).filter(|x| near(away[*x])) {
                    sum.classic += f64::from(b[x]).powi(2);
                    sum.change += f64::from(o[x]).powi(2);
                    sum.pixels += 1;
                }
                sum
            };
            let lines: Vec<_> = band.kept.clone().into_par_iter().map(line).collect();
            energy = lines.into_iter().fold(energy, Energy::add);
        }
        let row = width * n;
        sink(&out[band.kept.start * row..band.kept.end * row])
    })?;
    // Ici `change` est l'énergie du résultat lui-même.
    let floor = FLOOR * energy.pixels as f64;
    let seam = ((energy.change + floor) / (energy.classic + floor)).sqrt() as f32;
    Ok(Measured {
        seam: (energy.pixels >= LEAST).then_some(seam),
        drift: drifting.finish(),
    })
}

/// Écart de ton entre l'image apprise et la référence, loin des personnes : une image déplacée,
/// recadrée ou recolorée s'y voit. En valeurs perçues, par carrés.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drift {
    pub worst: f32,
    pub mean: f32,
}

/// Côté d'un carré, en pixels de la photo.
const SQUARE: f64 = 16.0;

/// Mesure la dérive ligne après ligne.
struct Drifting {
    side: usize,
    /// Écarts des carrés en cours, et leurs pixels.
    squares: Vec<([f64; 3], u32)>,
    worst: f64,
    total: f64,
    count: u64,
}

impl Drifting {
    fn new(scene: &Scene<'_>) -> Self {
        let side = (SQUARE * scene.zoom()).round().max(1.0) as usize;
        Self {
            side,
            squares: vec![([0.0; 3], 0); (scene.to.width as usize).div_ceil(side)],
            worst: 0.0,
            total: 0.0,
            count: 0,
        }
    }

    fn close(&mut self) {
        // Un carré entamé n'a pas assez de pixels pour en parler.
        let half = (self.side * self.side / 2).max(1) as u32;
        for (sum, n) in self.squares.iter().filter(|s| s.1 >= half) {
            let gaps = sum.iter().map(|v| (v / f64::from(*n)).abs());
            let far = gaps.fold(0.0, f64::max);
            self.worst = self.worst.max(far);
            self.total += far;
            self.count += 1;
        }
        self.squares.fill(([0.0; 3], 0));
    }

    fn add(&mut self, band: &Band, width: usize, n: usize) {
        let side = self.side;
        for y in band.kept.clone() {
            if (band.top as usize + y).is_multiple_of(side) {
                self.close();
            }
            let share = &band.share[y * width..][..width];
            let b = &band.classic[y * width * n..][..width * n];
            let c = &band.learnt[y * width * 3..][..width * 3];
            let squares = self.squares.par_iter_mut().enumerate();
            squares.for_each(|(i, (sum, count))| {
                let across = i * side..((i + 1) * side).min(width);
                for x in across.filter(|x| share[*x] >= 1.0) {
                    let (b, c) = (&b[x * n..], &c[x * 3..]);
                    (0..3).for_each(|k| sum[k] += f64::from(encode(c[k]) - encode(b[k])));
                    *count += 1;
                }
            });
        }
    }

    fn finish(mut self) -> Drift {
        self.close();
        Drift {
            worst: self.worst as f32,
            mean: (self.total / self.count.max(1) as f64) as f32,
        }
    }
}

/// Ce qui se mesure en composant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    /// Netteté du décor autour des personnes, rapportée à la référence. `None` : personne, ou
    /// trop peu de décor.
    pub seam: Option<f32>,
    pub drift: Drift,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grain_has_the_asked_strength_and_no_mean() {
        let grain = Grain::new();
        let (w, h) = (400usize, 300usize);
        let plane: Vec<f32> = (0..h as u32).flat_map(|y| grain.line(y, w)).collect();
        let again: Vec<f32> = grain.line(17, w);
        assert_eq!(plane[17 * w..18 * w], again[..]);
        let mut sum = 0.0;
        for y in 10..h - 10 {
            let line = detail(&plane, w, y);
            sum += line[10..w - 10].iter().map(|v| v * v).sum::<f32>();
        }
        let deviation = (sum / ((h - 20) * (w - 20)) as f32).sqrt();
        assert!((deviation - 1.0).abs() < 0.02, "{deviation}");
        let mean = plane.iter().sum::<f32>() / plane.len() as f32;
        assert!(mean.abs() < 0.03, "{mean}");
    }

    #[test]
    fn a_flat_plane_has_no_detail() {
        let line = detail(&vec![0.4; 50 * 20], 50, 3);
        assert!(line.iter().all(|v| v.abs() < 1e-6));
    }

    #[test]
    fn the_noise_reading_is_robust() {
        let mut bins = vec![0u32; BINS];
        bins[100] = 600;
        bins[BINS - 1] = 90;
        let read = spread(&bins).unwrap();
        assert!((read - 1.4826 * 100.5 / PER_BIN).abs() < 1e-7);
        assert_eq!(spread(&[3; 4]), None);
    }

    #[test]
    fn the_strength_multiplies_the_dose() {
        assert_eq!(most(true, 1.0), 0.7);
        assert_eq!(most(true, 0.5), 0.35);
        assert_eq!(most(false, 3.0), 1.0);
        assert_eq!(most(false, -1.0), 0.0);
        let c = Choice {
            most: 0.7,
            step: 1,
            grain: 0.1,
        };
        assert_eq!(
            c.lower(),
            Choice {
                most: 0.7,
                step: 0,
                grain: 0.0
            }
        );
        assert_eq!(c.lower().lower().alpha(), 0.0);
    }
}
