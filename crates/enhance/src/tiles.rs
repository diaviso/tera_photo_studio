//! La photo passe par le modèle tuile après tuile, et en ressort à la taille demandée.
//!
//! Chaque tuile déborde de ce que le modèle regarde autour d'un point : son bord est jeté, et
//! le découpage ne se voit pas. Une seule rangée de tuiles tient en mémoire.

use rayon::prelude::*;
use tp_image_core::color::{decode, encode};
use tp_image_core::raster::{Info, Rows, Space};
use tp_image_core::resample::Plan;
use tp_image_core::{Error, Result};

/// Ce qui exécute le modèle : le moteur isolé, ou un faux dans les essais.
pub trait Network {
    /// Pixels rendus pour un pixel lu, de chaque côté.
    fn scale(&self) -> u32;
    /// `input` : plans rouge, vert et bleu, de 0 à 1. La réponse a la même forme, `scale` fois
    /// plus grande. `None` : le modèle ou la puce est en panne.
    fn run(&mut self, input: Vec<f32>, width: usize, height: usize) -> Option<Vec<f32>>;
}

/// Taille d'une tuile, débord compris.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cut {
    pub width: u32,
    pub height: u32,
    /// Pixels jetés de chaque côté : au moins ce que le modèle regarde autour d'un point.
    pub margin: u32,
}

/// Mémoire admise pour une rangée de tuiles rendues.
const BAND_BYTES: u64 = 256 << 20;
/// Lignes gardées de la rangée précédente : le changement de taille y revient.
const TAIL: u32 = 8;

impl Cut {
    /// Tuiles de `side` pixels, moins hautes si la photo est très large.
    pub fn new(photo: u32, scale: u32, side: u32, margin: u32) -> Self {
        let least = 2 * margin + 32;
        let width = side.max(least);
        let row = u64::from(photo) * u64::from(scale) * 12;
        let bytes = |height: u32| row * u64::from((height - 2 * margin) * scale);
        let mut height = width;
        while bytes(height) > BAND_BYTES && height / 2 >= least {
            height /= 2;
        }
        Self {
            width,
            height,
            margin,
        }
    }

    /// Tuiles carrées, pour une puce qui n'accepte qu'une taille. Une photo de 20 000 pixels de
    /// large agrandie quatre fois demande alors près de 2 Go.
    pub fn square(side: u32, margin: u32) -> Self {
        let width = side.max(2 * margin + 32);
        Self {
            width,
            height: width,
            margin,
        }
    }

    fn step(&self) -> (u32, u32) {
        (self.width - 2 * self.margin, self.height - 2 * self.margin)
    }
}

/// Pourquoi le calcul s'est arrêté.
#[derive(Debug)]
pub enum Stop {
    /// Le modèle ou la puce n'a pas répondu, ou a rendu autre chose que des nombres.
    Network,
    Work(Error),
}

impl From<Error> for Stop {
    fn from(e: Error) -> Self {
        Self::Work(e)
    }
}

/// Position lue pour `at`, qui peut sortir de l'image : elle s'y reflète, bord compris.
fn mirrored(at: i64, len: u32) -> usize {
    let len = i64::from(len);
    let at = at.rem_euclid(2 * len);
    (if at < len { at } else { 2 * len - 1 - at }) as usize
}

/// Photo agrandie par le modèle, calculée à mesure qu'on la lit.
struct Learnt<'a> {
    source: &'a mut dyn Rows,
    network: &'a mut dyn Network,
    cut: Cut,
    scale: u32,
    info: Info,
    /// Rangée de tuiles prête, et la fin de la précédente.
    ready: Option<(u32, Vec<f32>)>,
    tail: Option<(u32, Vec<f32>)>,
    tick: &'a mut dyn FnMut(u32, u32) -> bool,
    done: u32,
    failed: bool,
}

/// Tuiles d'une photo de cette taille.
pub fn count(from: Info, cut: Cut) -> u32 {
    let (across, down) = cut.step();
    from.width.div_ceil(across) * from.height.div_ceil(down)
}

impl Learnt<'_> {
    /// Calcule la rangée de tuiles `band`.
    fn load(&mut self, band: u32) -> Result<()> {
        let from = self.source.info();
        let (across, down) = self.cut.step();
        let (margin, scale) = (self.cut.margin, self.scale as usize);
        let (top, bottom) = (band * down, ((band + 1) * down).min(from.height));
        // Lignes de la photo dont ces tuiles ont besoin. Ce qui sort de la photo s'y reflète :
        // une photo plus petite que le débord est lue en entier.
        let reach = |y: i64| mirrored(y, from.height) as u32;
        let wanted = i64::from(top) - i64::from(margin)
            ..i64::from(top) + i64::from(self.cut.height - margin);
        let first = wanted.clone().map(reach).min().unwrap_or(0);
        let last = wanted.map(reach).max().unwrap_or(0);
        let row = from.row_len();
        let mut rows = vec![0.0f32; (last - first + 1) as usize * row];
        self.source.read(first, &mut rows)?;
        // Ce que le modèle lit : courbe perçue, de 0 à 1.
        rows.par_iter_mut()
            .for_each(|v| *v = encode(v.clamp(0.0, 1.0)));

        let wide = self.info.row_len();
        let mut out = vec![0.0f32; (bottom - top) as usize * scale * wide];
        let (tw, th) = (self.cut.width as usize, self.cut.height as usize);
        let channels = from.channels as usize;
        for left in (0..from.width).step_by(across as usize) {
            if !(self.tick)(self.done, count(from, self.cut)) {
                return Err(Error::Cancelled);
            }
            let columns: Vec<usize> = (0..tw as i64)
                .map(|x| mirrored(i64::from(left) - i64::from(margin) + x, from.width) * channels)
                .collect();
            let mut input = vec![0.0f32; 3 * tw * th];
            input
                .par_chunks_exact_mut(tw)
                .enumerate()
                .for_each(|(i, line)| {
                    let (c, y) = (i / th, (i % th) as i64);
                    let y = reach(i64::from(top) - i64::from(margin) + y) - first;
                    let from = &rows[y as usize * row..][..row];
                    for (v, x) in line.iter_mut().zip(&columns) {
                        *v = from[x + c];
                    }
                });
            let answer = self.network.run(input, tw, th);
            let plane = tw * th * scale * scale;
            let whole = |a: &Vec<f32>| a.len() == 3 * plane && a.par_iter().all(|v| v.is_finite());
            let Some(answer) = answer.filter(whole) else {
                self.failed = true;
                return Err(Error::Invalid("le modèle n'a pas répondu"));
            };
            let kept = across.min(from.width - left) as usize * scale;
            let edge = margin as usize * scale;
            out.par_chunks_exact_mut(wide)
                .enumerate()
                .for_each(|(y, line)| {
                    let at = (edge + y) * tw * scale + edge;
                    let line = &mut line[left as usize * scale * 3..][..kept * 3];
                    for (x, p) in line.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                        *p = std::array::from_fn(|c| {
                            decode(answer[c * plane + at + x].clamp(0.0, 1.0))
                        });
                    }
                });
            self.done += 1;
        }
        if let Some((start, rows)) = self.ready.take() {
            let skip = rows.len().saturating_sub(TAIL as usize * wide);
            self.tail = Some((start + (skip / wide) as u32, rows[skip..].to_vec()));
        }
        self.ready = Some((top * self.scale, out));
        Ok(())
    }
}

impl Rows for Learnt<'_> {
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
        let held = |kept: &Option<(u32, Vec<f32>)>, line: u32, out: &mut [f32]| {
            let Some((start, rows)) = kept else {
                return false;
            };
            let at = line.checked_sub(*start).map(|l| l as usize * row);
            let found = at.and_then(|at| rows.get(at..at + row));
            found.is_some_and(|f| {
                out.copy_from_slice(f);
                true
            })
        };
        for (line, out) in (y..y + rows).zip(out.chunks_exact_mut(row)) {
            if held(&self.ready, line, out) || held(&self.tail, line, out) {
                continue;
            }
            self.load(line / (self.cut.step().1 * self.scale))?;
            if !held(&self.ready, line, out) {
                return Err(Error::Invalid("lignes hors de l'image"));
            }
        }
        Ok(())
    }
}

/// Lumière qui dépasse ce que le modèle sait lire : sous le noir ou au-delà du blanc.
struct Beyond<'a>(&'a mut dyn Rows, Info);

fn beyond(v: f32) -> f32 {
    v - v.clamp(0.0, 1.0)
}

impl Rows for Beyond<'_> {
    fn info(&self) -> Info {
        self.1
    }

    fn read(&mut self, y: u32, out: &mut [f32]) -> Result<()> {
        let from = self.0.info();
        if from.channels == 3 {
            self.0.read(y, out)?;
        } else {
            let mut rows = vec![0.0; out.len() / 3 * from.channels as usize];
            self.0.read(y, &mut rows)?;
            let pixels = rows.chunks_exact(from.channels as usize);
            for (o, p) in out.as_chunks_mut::<3>().0.iter_mut().zip(pixels) {
                o.copy_from_slice(&p[..3]);
            }
        }
        out.par_iter_mut().for_each(|v| *v = beyond(*v));
        Ok(())
    }
}

/// Vrai si la photo sort de l'intervalle que le modèle sait lire. Refuse ce qui n'est pas un
/// nombre.
fn exceeds(source: &mut dyn Rows) -> Result<bool> {
    let info = source.info();
    let row = info.row_len();
    let band = ((8 << 20) / row).clamp(1, 512) as u32;
    let mut rows = Vec::new();
    let mut found = false;
    for y in (0..info.height).step_by(band as usize) {
        rows.resize(band.min(info.height - y) as usize * row, 0.0);
        source.read(y, &mut rows)?;
        let pixels = rows.par_chunks(row).map(|line| {
            let colours = line
                .chunks_exact(info.channels as usize)
                .flat_map(|p| &p[..3]);
            colours.fold((true, false), |(sane, out), v| {
                (sane && v.is_finite(), out || beyond(*v) != 0.0)
            })
        });
        let (sane, out) = pixels.reduce(|| (true, false), |a, b| (a.0 && b.0, a.1 || b.1));
        if !sane {
            return Err(Error::Invalid("valeur impossible dans la photo"));
        }
        found |= out;
    }
    Ok(found)
}

/// Agrandit `source` par le modèle, puis l'amène à `width` × `height` par la méthode
/// classique. `sink` reçoit des lignes de trois couleurs, dans l'ordre. `tick` est appelé
/// avant chaque tuile, avec le nombre de tuiles faites et leur total.
pub fn enlarge(
    source: &mut dyn Rows,
    network: &mut dyn Network,
    cut: Cut,
    (width, height): (u32, u32),
    tick: &mut dyn FnMut(u32, u32) -> bool,
    sink: &mut dyn FnMut(&[f32]) -> Result<()>,
) -> std::result::Result<(), Stop> {
    let from = source.info();
    let scale = network.scale();
    if from.space != Space::LinearSrgb || !(1..=8).contains(&scale) || cut.step().1 == 0 {
        return Err(Error::Invalid("agrandissement refusé").into());
    }
    let wide = Info::new(from.width * scale, from.height * scale, 3, from.space)?;
    let plan = Plan::new(wide, width, height)?;
    let total = count(from, cut);
    // Le modèle ne voit que de 0 à 1 : le reste est agrandi à part, puis rajouté.
    let rest = exceeds(source)?;
    let mut rest = if rest {
        let narrow = Info::new(from.width, from.height, 3, from.space)?;
        Some(Plan::new(narrow, width, height)?)
    } else {
        None
    };
    let mut extra: Vec<f32> = Vec::new();
    let mut scratch = [(); 2].map(|()| tp_image_core::resample::Scratch::default());
    let mut out = vec![0.0f32; plan.band() as usize * plan.to.row_len()];
    let mut kept = (None, None, 0);
    let mut y = 0;
    while y < height {
        let end = (y + plan.band()).min(height);
        let out = &mut out[..(end - y) as usize * plan.to.row_len()];
        let mut learnt = Learnt {
            source: &mut *source,
            network: &mut *network,
            cut,
            scale,
            info: wide,
            ready: kept.0.take(),
            tail: kept.1.take(),
            tick: &mut *tick,
            done: kept.2,
            failed: false,
        };
        let done = plan.rows(&mut learnt, y..end, &mut scratch[0], out);
        let failed = learnt.failed;
        kept = (learnt.ready.take(), learnt.tail.take(), learnt.done);
        if failed {
            return Err(Stop::Network);
        }
        done?;
        if let Some(rest) = &mut rest {
            extra.resize(out.len(), 0.0);
            let info = rest.from;
            rest.rows(
                &mut Beyond(&mut *source, info),
                y..end,
                &mut scratch[1],
                &mut extra,
            )?;
            out.par_iter_mut().zip(&extra).for_each(|(o, e)| *o += e);
        }
        sink(out)?;
        y = end;
    }
    if !tick(total, total) {
        return Err(Error::Cancelled.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_outside_are_reflected() {
        let at = |v| mirrored(v, 3);
        assert_eq!(
            [-4, -3, -2, -1, 0, 2, 3, 5, 6, 7].map(at),
            [2, 2, 1, 0, 0, 2, 2, 0, 0, 1]
        );
        assert_eq!(mirrored(-9, 1), 0);
    }

    #[test]
    fn a_wide_photo_gets_lower_tiles() {
        let height = |photo, scale| Cut::new(photo, scale, 512, 20).height;
        assert_eq!(height(4000, 2), 512);
        assert_eq!(height(6000, 4), 256);
        assert_eq!(height(60_000, 4), 128);
        assert_eq!(Cut::new(10, 4, 1, 20).width, 72);
    }
}
