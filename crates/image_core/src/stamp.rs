//! Filigrane posé sur un rendu, et planche-contact. Calculs simples, refaits à l'identique par
//! le contrôle du fichier.

use rayon::prelude::*;

use crate::color::decode;
use crate::raster::{Info, Rows, Space};
use crate::{Error, Result};

/// Dessin à poser.
#[derive(Clone, Debug, PartialEq)]
pub struct Ink {
    pub width: u32,
    pub height: u32,
    /// Rouge, vert, bleu en lumière linéaire, puis force de 0 à 1.
    pub pixels: Vec<[f32; 4]>,
    /// Opacité de l'ensemble.
    pub opacity: f32,
}

/// Rectangle d'un rendu, en pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Les cinq places d'un filigrane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Center,
}

pub const ANCHORS: [Anchor; 5] = [
    Anchor::BottomRight,
    Anchor::BottomLeft,
    Anchor::TopRight,
    Anchor::TopLeft,
    Anchor::Center,
];

impl Anchor {
    /// Place d'un dessin dans un rendu ; `None` s'il n'y tient pas avec sa marge.
    pub fn place(self, page: (u32, u32), ink: (u32, u32), margin: u32) -> Option<Place> {
        let (x, y) = (
            page.0.checked_sub(ink.0 + 2 * margin)?,
            page.1.checked_sub(ink.1 + 2 * margin)?,
        );
        let (x, y) = match self {
            Self::TopLeft => (0, 0),
            Self::TopRight => (x, 0),
            Self::BottomLeft => (0, y),
            Self::BottomRight => (x, y),
            Self::Center => (x / 2, y / 2),
        };
        Some(Place {
            x: x + margin,
            y: y + margin,
            width: ink.0,
            height: ink.1,
        })
    }
}

/// Un rendu, et le dessin posé dessus.
pub struct Stamped<'a> {
    pub under: &'a mut dyn Rows,
    pub ink: &'a Ink,
    pub at: Place,
}

impl Rows for Stamped<'_> {
    fn info(&self) -> Info {
        self.under.info()
    }

    fn read(&mut self, y: u32, out: &mut [f32]) -> Result<()> {
        self.under.read(y, out)?;
        let info = self.under.info();
        let (row, n) = (info.row_len(), info.channels as usize);
        let (ink, at) = (self.ink, self.at);
        for (line, y) in out.chunks_exact_mut(row).zip(y..) {
            let Some(j) = y.checked_sub(at.y).filter(|j| *j < at.height) else {
                continue;
            };
            let from = (j * ink.width) as usize;
            let drawn = &ink.pixels[from..from + ink.width as usize];
            let start = at.x as usize * n;
            for (p, [r, g, b, force]) in line[start..].chunks_exact_mut(n).zip(drawn) {
                let part = force * ink.opacity;
                if part <= 0.0 {
                    continue;
                }
                for (v, to) in p.iter_mut().zip([r, g, b]) {
                    *v += (to - *v) * part;
                }
                // Sur un fond transparent, le dessin reste visible.
                if n == 4 {
                    p[3] += (1.0 - p[3]) * part;
                }
            }
        }
        Ok(())
    }
}

/// Place d'une image dans un cadre : ce qui dépasse est coupé, ce qui manque prend le papier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mount {
    /// Taille du cadre.
    pub out: (u32, u32),
    /// Coin de l'image dans le cadre ; négatif si elle dépasse.
    pub x: i64,
    pub y: i64,
    /// Couleur du papier, en lumière linéaire.
    pub paper: f32,
}

pub struct Mounted<'a> {
    under: &'a mut dyn Rows,
    mount: Mount,
    info: Info,
    lines: Vec<f32>,
}

impl<'a> Mounted<'a> {
    pub fn new(under: &'a mut dyn Rows, mount: Mount) -> Result<Self> {
        let from = under.info();
        Ok(Self {
            info: Info::new(mount.out.0, mount.out.1, from.channels, from.space)?,
            under,
            mount,
            lines: Vec::new(),
        })
    }
}

impl Rows for Mounted<'_> {
    fn info(&self) -> Info {
        self.info
    }

    fn read(&mut self, y: u32, out: &mut [f32]) -> Result<()> {
        let from = self.under.info();
        let (n, row, wide) = (from.channels as usize, self.info.row_len(), from.row_len());
        for p in out.chunks_exact_mut(n) {
            p.fill(1.0);
            p[..3].fill(self.mount.paper);
        }
        // Lignes et colonnes de l'image que l'on voit ici.
        let asked = i64::from(y)..i64::from(y) + (out.len() / row) as i64;
        let seen = |at: i64, length: u32, low: i64, high: i64| {
            let (start, end) = ((low - at).max(0), (high - at).min(i64::from(length)));
            (start < end).then_some((start as usize, end as usize))
        };
        let (Some((top, bottom)), Some((left, right))) = (
            seen(self.mount.y, from.height, asked.start, asked.end),
            seen(self.mount.x, from.width, 0, i64::from(self.info.width)),
        ) else {
            return Ok(());
        };
        self.lines.resize((bottom - top) * wide, 0.0);
        self.under.read(top as u32, &mut self.lines)?;
        let first = (self.mount.y + top as i64 - asked.start) as usize;
        let start = (self.mount.x + left as i64) as usize * n;
        for (line, to) in (self.lines.chunks_exact(wide)).zip(out.chunks_exact_mut(row).skip(first))
        {
            let part = &line[left * n..right * n];
            to[start..start + part.len()].copy_from_slice(part);
        }
        Ok(())
    }
}

/// Une page de planche-contact, en mémoire.
pub struct Page {
    info: Info,
    pixels: Vec<f32>,
}

impl Page {
    pub fn new(width: u32, height: u32, paper: [f32; 3]) -> Result<Self> {
        let info = Info::new(width, height, 3, Space::LinearSrgb)?;
        let line = paper.map(decode).repeat(width as usize);
        Ok(Self {
            info,
            pixels: line.repeat(height as usize),
        })
    }

    /// Pose une image entière. Ce qui est transparent laisse voir la page.
    pub fn put(&mut self, image: &mut dyn Rows, (x, y): (u32, u32)) -> Result<()> {
        let from = image.info();
        let inside = x + from.width <= self.info.width && y + from.height <= self.info.height;
        if !inside || from.space != Space::LinearSrgb {
            return Err(Error::Invalid("image hors de la page"));
        }
        let (row, n) = (self.info.row_len(), from.channels as usize);
        let mut line = vec![0.0; from.row_len()];
        for j in 0..from.height {
            image.read(j, &mut line)?;
            let start = (y + j) as usize * row + x as usize * 3;
            let to = &mut self.pixels[start..start + from.width as usize * 3];
            for (t, f) in to
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .zip(line.chunks_exact(n))
            {
                let part = f.get(3).copied().unwrap_or(1.0);
                for (t, f) in t.iter_mut().zip(f) {
                    *t += (f - *t) * part;
                }
            }
        }
        Ok(())
    }

    /// Écrit un dessin, coupé au bord de la page.
    pub fn write(&mut self, ink: &Ink, (x, y): (u32, u32)) {
        let row = self.info.row_len();
        let width = ink.width.min(self.info.width.saturating_sub(x)) as usize;
        for (j, drawn) in ink.pixels.chunks_exact(ink.width as usize).enumerate() {
            let start = (y as usize + j) * row + x as usize * 3;
            let Some(to) = self.pixels.get_mut(start..start + width * 3) else {
                return;
            };
            for (t, [r, g, b, force]) in to.as_chunks_mut::<3>().0.iter_mut().zip(drawn) {
                for (t, to) in t.iter_mut().zip([r, g, b]) {
                    *t += (to - *t) * force * ink.opacity;
                }
            }
        }
    }
}

impl Rows for Page {
    fn info(&self) -> Info {
        self.info
    }

    fn read(&mut self, y: u32, out: &mut [f32]) -> Result<()> {
        let row = self.info.row_len();
        let from = self.pixels.par_chunks_exact(row).skip(y as usize);
        out.par_chunks_exact_mut(row)
            .zip(from)
            .for_each(|(o, f)| o.copy_from_slice(f));
        Ok(())
    }
}

/// Disposition d'une planche : cases égales, légende sous chaque photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub page: (u32, u32),
    pub columns: u32,
    pub rows: u32,
    pub margin: u32,
    pub gap: u32,
    pub title: u32,
    pub caption: u32,
}

impl Grid {
    pub fn per_page(&self) -> usize {
        (self.columns * self.rows) as usize
    }

    /// Case du rang `n` d'une page : la photo, sans sa légende.
    pub fn cell(&self, n: usize) -> Place {
        let (column, line) = (n as u32 % self.columns, n as u32 / self.columns);
        let share =
            |total: u32, fixed: u32, n: u32| total.saturating_sub(fixed + (n - 1) * self.gap) / n;
        let width = share(self.page.0, 2 * self.margin, self.columns);
        let tall = share(self.page.1, 2 * self.margin + self.title, self.rows);
        Place {
            x: self.margin + column * (width + self.gap),
            y: self.margin + self.title + line * (tall + self.gap),
            width,
            height: tall.saturating_sub(self.caption),
        }
    }

    /// Taille et coin d'une photo, entière et centrée dans sa case. Jamais agrandie.
    pub fn fit(&self, cell: Place, photo: (u32, u32)) -> ((u32, u32), (u32, u32)) {
        let ratio = (f64::from(cell.width) / f64::from(photo.0))
            .min(f64::from(cell.height) / f64::from(photo.1))
            .min(1.0);
        let one = |v: u32, most: u32| ((f64::from(v) * ratio).round() as u32).clamp(1, most.max(1));
        let size = (one(photo.0, cell.width), one(photo.1, cell.height));
        let at = (
            cell.x + (cell.width.saturating_sub(size.0)) / 2,
            cell.y + (cell.height.saturating_sub(size.1)) / 2,
        );
        (size, at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::Memory;

    fn plain(width: u32, height: u32, v: f32) -> Memory {
        let info = Info::new(width, height, 3, Space::LinearSrgb).unwrap();
        let samples = vec![v; (width * height * 3) as usize];
        Memory { info, samples }
    }

    fn ink() -> Ink {
        Ink {
            width: 10,
            height: 4,
            pixels: vec![[1.0; 4]; 40],
            opacity: 0.5,
        }
    }

    #[test]
    fn a_stamp_touches_its_place_and_nothing_else() {
        let (mut under, ink) = (plain(60, 40, 0.2), ink());
        let at = Anchor::BottomRight.place((60, 40), (10, 4), 3).unwrap();
        assert_eq!((at.x, at.y), (47, 33));
        let mut made = Stamped {
            under: &mut under,
            ink: &ink,
            at,
        };
        let mut out = vec![0.0; 60 * 40 * 3];
        made.read(0, &mut out).unwrap();
        for (i, p) in out.as_chunks::<3>().0.iter().enumerate() {
            let (x, y) = (i as u32 % 60, i as u32 / 60);
            let inside = (47..57).contains(&x) && (33..37).contains(&y);
            let want = if inside { 0.6 } else { 0.2 };
            assert!((p[0] - want).abs() < 1e-6, "{x},{y} {p:?}");
        }
        // Lu par morceaux, le résultat est le même : le contrôle lit autrement que l'écriture.
        let mut again = vec![0.0; 60 * 3 * 7];
        made.read(30, &mut again).unwrap();
        assert_eq!(again, out[30 * 180..37 * 180]);
        assert_eq!(Anchor::Center.place((12, 40), (10, 4), 3), None);
    }

    #[test]
    fn a_frame_cuts_or_adds_paper_and_moves_nothing_else() {
        let info = Info::new(6, 4, 3, Space::LinearSrgb).unwrap();
        let samples: Vec<f32> = (0..24).flat_map(|i| [i as f32; 3]).collect();
        let first = |v: &[f32]| v.chunks(3).map(|p| p[0]).collect::<Vec<_>>();
        let read = |mount: Mount, y: u32, rows: usize| {
            let mut under = Memory {
                info,
                samples: samples.clone(),
            };
            let mut out = vec![-1.0; rows * mount.out.0 as usize * 3];
            let mut made = Mounted::new(&mut under, mount).unwrap();
            made.read(y, &mut out).unwrap();
            first(&out)
        };
        let cut = Mount {
            out: (4, 4),
            x: -1,
            y: 0,
            paper: 0.5,
        };
        assert_eq!(read(cut, 0, 2), [1., 2., 3., 4., 7., 8., 9., 10.]);
        let wide = Mount {
            out: (8, 6),
            x: 1,
            y: 1,
            paper: 0.5,
        };
        assert_eq!(read(wide, 0, 1), [0.5; 8]);
        assert_eq!(
            read(wide, 4, 2)[..8],
            [0.5, 18., 19., 20., 21., 22., 23., 0.5]
        );
        assert_eq!(read(wide, 4, 2)[8..], [0.5; 8]);
    }

    #[test]
    fn a_contact_sheet_holds_every_photo_whole() {
        let grid = Grid {
            page: (1000, 1400),
            columns: 4,
            rows: 5,
            margin: 40,
            gap: 20,
            title: 60,
            caption: 30,
        };
        assert_eq!(grid.per_page(), 20);
        let last = grid.cell(19);
        assert!(last.x + last.width <= 960 && last.y + last.height + 30 <= 1360);
        for photo in [(4000, 100), (100, 4000), (3000, 2000), (20, 10)] {
            let (size, at) = grid.fit(last, photo);
            assert!(size.0 <= last.width && size.1 <= last.height && size.0 <= photo.0);
            assert!(at.0 >= last.x && at.1 >= last.y);
            assert!(at.0 + size.0 <= last.x + last.width);
        }
        let mut page = Page::new(1000, 1400, [1.0; 3]).unwrap();
        page.put(&mut plain(50, 40, 0.0), (100, 200)).unwrap();
        assert!(page.put(&mut plain(50, 40, 0.0), (980, 200)).is_err());
        page.write(&ink(), (995, 1398));
        let mut out = vec![0.0; 3000];
        page.read(210, &mut out).unwrap();
        assert_eq!((out[99 * 3], out[100 * 3], out[150 * 3]), (1.0, 0.0, 1.0));
    }
}
