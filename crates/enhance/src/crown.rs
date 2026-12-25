//! Autour de chaque personne : jusqu'où rien ne change, puis où le détail appris revient.
//!
//! La distance à une zone se compte en hauteurs de cette zone : un visage au loin a une
//! couronne étroite, un portrait une large.

use rayon::prelude::*;
use tp_image_core::geometry::Geometry;
use tp_image_core::mask::{Shade, sample};
use tp_image_core::raster::Info;
use tp_image_core::shield::Shield;

/// Le détail revient peu à peu sur la moitié de la hauteur de la zone (ADR-06).
pub const BAND: f32 = 0.5;
/// Le raccord se mesure sur ce tiers, au plus près de la zone.
pub const NEAR: f32 = 0.35;
/// Au-delà, le décor n'a plus rien à voir avec la zone.
pub const FAR: f32 = 2.5;

/// Zones protégées d'une photo et leur couronne, en cellules de la carte des personnes.
pub struct Crown {
    shade: Shade,
    /// Distance à la zone la plus proche, en hauteurs de zone ; négative ou nulle là où rien
    /// ne change.
    away: Vec<f32>,
    width: usize,
    height: usize,
}

/// Rectangle de cellules : gauche, haut, droite, bas ; les deux derniers exclus.
type Area = [usize; 4];

impl Crown {
    /// `shield` déborde déjà de ce qu'un développement mélange (`mask::widened`).
    /// `reach` : pixels de la photo, autour d'une zone, où le modèle a pu voir ce qui la
    /// remplace. `None` : la carte ne délimite personne, toute la photo est protégée.
    pub fn new(shield: &Shield, photo: (u32, u32), reach: f32) -> Option<Self> {
        let (width, height) = shield.size();
        let (width, height) = (width as usize, height as usize);
        if !shield.is_complete() || !shield.cells().contains(&Shield::FULL) {
            return None;
        }
        let cell = photo.0.max(photo.1) as f32 / Shield::EDGE as f32;
        // Une valeur se lit entre quatre cellules : deux de plus ne laissent rien passer.
        let still = (reach / cell).ceil() + 2.0;
        let zones = zones(shield.cells(), width);
        let parts: Vec<(Area, Vec<f32>)> = zones
            .par_iter()
            .map(|(area, cells)| around(area, cells, (width, height), still))
            .collect();
        let mut away = vec![FAR; width * height];
        for ([left, top, right, bottom], part) in parts {
            let lines = part.chunks_exact(right - left);
            for (y, line) in (top..bottom).zip(lines) {
                for (a, v) in away[y * width + left..y * width + right]
                    .iter_mut()
                    .zip(line)
                {
                    *a = a.min(*v);
                }
            }
        }
        Some(Self {
            shade: Shade::guard(shield),
            away,
            width,
            height,
        })
    }

    /// Ce point de la photo appartient à une zone, bord adouci compris. C'est aussi ce
    /// qui est caché au modèle.
    pub fn covers(&self, [x, y]: [f32; 2]) -> bool {
        self.shade.at(x, y) > 0.0
    }

    /// Distance à la zone la plus proche, en hauteurs de zone.
    pub fn away(&self, [x, y]: [f32; 2]) -> f32 {
        sample(&self.away, self.width, self.height, x, y)
    }
}

/// Part du détail appris à cette distance.
pub fn ramp(away: f32) -> f32 {
    (away / BAND).clamp(0.0, 1.0)
}

/// Groupes de cellules non vides qui se touchent, coins compris : rectangle et cellules.
fn zones(cells: &[u8], width: usize) -> Vec<(Area, Vec<usize>)> {
    let height = cells.len() / width;
    let mut seen = vec![false; cells.len()];
    let mut out = Vec::new();
    for start in 0..cells.len() {
        if cells[start] == 0 || seen[start] {
            continue;
        }
        seen[start] = true;
        let mut found = vec![start];
        let mut area = [width, height, 0, 0];
        let mut next = 0;
        while next < found.len() {
            let (x, y) = (found[next] % width, found[next] / width);
            next += 1;
            area = [
                area[0].min(x),
                area[1].min(y),
                area[2].max(x + 1),
                area[3].max(y + 1),
            ];
            for j in y.saturating_sub(1)..(y + 2).min(height) {
                for i in x.saturating_sub(1)..(x + 2).min(width) {
                    let at = j * width + i;
                    if cells[at] > 0 && !seen[at] {
                        seen[at] = true;
                        found.push(at);
                    }
                }
            }
        }
        out.push((area, found));
    }
    out
}

/// Distance à une zone, dans le rectangle où elle compte.
fn around(
    area: &Area,
    cells: &[usize],
    (width, height): (usize, usize),
    still: f32,
) -> (Area, Vec<f32>) {
    let tall = (area[3] - area[1]) as f32;
    let grow = (tall * FAR + still).ceil() as usize;
    let wider = [
        area[0].saturating_sub(grow),
        area[1].saturating_sub(grow),
        (area[2] + grow).min(width),
        (area[3] + grow).min(height),
    ];
    let (w, h) = (wider[2] - wider[0], wider[3] - wider[1]);
    let mut far = vec![f32::INFINITY; w * h];
    for at in cells {
        far[(at / width - wider[1]) * w + at % width - wider[0]] = 0.0;
    }
    squared(&mut far, w);
    let share = |d: f32| ((d.sqrt() - still) / tall).min(FAR);
    far.iter_mut().for_each(|d| *d = share(*d));
    (wider, far)
}

/// Carré de la distance à la cellule nulle la plus proche. Exact : une passe par colonne,
/// une par ligne (Felzenszwalb et Huttenlocher).
fn squared(cells: &mut [f32], width: usize) {
    let height = cells.len() / width;
    let mut line = vec![0.0f32; height];
    for x in 0..width {
        for (y, v) in line.iter_mut().enumerate() {
            *v = cells[y * width + x];
        }
        for (y, v) in envelope(&line).into_iter().enumerate() {
            cells[y * width + x] = v;
        }
    }
    for row in cells.chunks_exact_mut(width) {
        let done = envelope(row);
        row.copy_from_slice(&done);
    }
}

/// Pour chaque position, le plus petit de `f(q) + (p - q)²`.
fn envelope(f: &[f32]) -> Vec<f32> {
    // Paraboles qui comptent, et où chacune commence.
    let mut kept: Vec<(usize, f64)> = Vec::new();
    for (q, v) in f.iter().enumerate().filter(|(_, v)| v.is_finite()) {
        let top = f64::from(*v) + (q * q) as f64;
        let mut from = f64::NEG_INFINITY;
        while let Some(&(p, start)) = kept.last() {
            let other = f64::from(f[p]) + (p * p) as f64;
            from = (top - other) / (2 * (q - p)) as f64;
            if from > start {
                break;
            }
            kept.pop();
            from = f64::NEG_INFINITY;
        }
        kept.push((q, from));
    }
    let mut at = 0;
    (0..f.len())
        .map(|p| {
            while kept.get(at + 1).is_some_and(|k| k.1 < p as f64) {
                at += 1;
            }
            kept.get(at).map_or(f32::INFINITY, |(q, _)| {
                let d = p.abs_diff(*q) as f32;
                f[*q] + d * d
            })
        })
        .collect()
}

/// Où tombe chaque pixel du résultat dans la photo.
pub struct Scene<'a> {
    pub geometry: &'a Geometry,
    /// Taille de la photo redressée.
    pub photo: (u32, u32),
    /// Le résultat.
    pub to: Info,
    /// `None` : l'utilisateur a confirmé qu'il n'y a personne.
    pub crown: Option<&'a Crown>,
}

impl Scene<'_> {
    /// Pixels du résultat pour un pixel de la photo développée.
    pub fn zoom(&self) -> f64 {
        f64::from(self.to.width) / f64::from(self.geometry.size().width)
    }

    fn place(&self, x: u32, y: u32) -> [f32; 2] {
        let from = self.geometry.size();
        let along =
            |v: u32, from: u32, to: u32| (f64::from(v) + 0.5) * f64::from(from) / f64::from(to);
        let [x, y] = self.geometry.source(
            along(x, from.width, self.to.width),
            along(y, from.height, self.to.height),
        );
        [
            (x / f64::from(self.photo.0)) as f32,
            (y / f64::from(self.photo.1)) as f32,
        ]
    }

    /// Distance de chaque pixel de ces lignes à la zone la plus proche. Sans personne, tout
    /// est loin.
    pub fn away(&self, y: u32, rows: u32) -> Vec<f32> {
        let width = self.to.width as usize;
        let mut out = vec![FAR; rows as usize * width];
        if let Some(crown) = self.crown {
            out.par_chunks_exact_mut(width)
                .zip(y..y + rows)
                .for_each(|(line, y)| {
                    for (v, x) in line.iter_mut().zip(0..) {
                        *v = crown.away(self.place(x, y));
                    }
                });
        }
        out
    }

    /// Ce pixel du résultat montre une personne.
    pub fn covers(&self, x: u32, y: u32) -> bool {
        self.crown.is_some_and(|c| c.covers(self.place(x, y)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une tête de 20 cellules de haut au milieu, une de 4 en haut à gauche.
    fn heads() -> Shield {
        let (w, h) = (1024usize, 683);
        let mut cells = vec![0u8; w * h];
        for (x, y, tall) in [(500, 300, 20), (40, 40, 4)] {
            for j in y..y + tall {
                cells[j * w + x..j * w + x + tall].fill(255);
            }
        }
        Shield::new(w as u32, h as u32, cells).unwrap().completed()
    }

    #[test]
    fn the_crown_follows_the_height_of_each_zone() {
        // Une cellule vaut quatre pixels de photo ; vingt pixels font cinq cellules, plus deux.
        let crown = Crown::new(&heads(), (4096, 2732), 20.0).unwrap();
        let at = |x: usize, y: usize| crown.away[y * 1024 + x];
        assert!(at(510, 310) < 0.0, "dans la zone");
        assert!(
            at(519 + 7, 310).abs() < 1e-6,
            "rien ne change avant sept cellules"
        );
        assert!((at(519 + 7 + 5, 310) - 0.25).abs() < 1e-6);
        assert!(
            (at(43 + 7 + 1, 41) - 0.25).abs() < 1e-6,
            "quatre fois plus vite"
        );
        assert_eq!(at(1000, 600), FAR);
        assert_eq!(
            [-1.0, 0.0, 0.25, 0.5, 2.0].map(ramp),
            [0.0, 0.0, 0.5, 1.0, 1.0]
        );
    }

    #[test]
    fn whatever_a_zone_touches_does_not_move() {
        let crown = Crown::new(&heads(), (4096, 2732), 20.0).unwrap();
        for i in 0..40_000u32 {
            let p = [(i % 200) as f32 / 200.0, (i / 200) as f32 / 200.0];
            assert!(!crown.covers(p) || ramp(crown.away(p)) == 0.0, "{p:?}");
        }
        assert!(crown.covers([510.0 / 1024.0, 310.0 / 683.0]));
    }

    #[test]
    fn a_map_that_delimits_nobody_frees_nothing() {
        let empty = Shield::new(1024, 683, vec![0; 1024 * 683]).unwrap();
        assert!(Crown::new(&empty.clone().completed(), (4096, 2732), 20.0).is_none());
        let incomplete = Shield::new(1024, 683, heads().cells().to_vec()).unwrap();
        assert!(Crown::new(&incomplete, (4096, 2732), 20.0).is_none());
    }

    #[test]
    fn distances_are_exact() {
        let (w, h) = (37usize, 23usize);
        let zero = |x: usize, y: usize| (x * 7 + y * 13).is_multiple_of(41);
        let mut cells: Vec<f32> = (0..w * h)
            .map(|i| {
                if zero(i % w, i / w) {
                    0.0
                } else {
                    f32::INFINITY
                }
            })
            .collect();
        squared(&mut cells, w);
        for (i, found) in cells.iter().enumerate() {
            let (x, y) = (i % w, i / w);
            let all = (0..w * h).filter(|j| zero(j % w, j / w));
            let best = all.map(|j| (j % w).abs_diff(x).pow(2) + (j / w).abs_diff(y).pow(2));
            assert_eq!(*found, best.min().unwrap() as f32, "{x} {y}");
        }
    }
}
