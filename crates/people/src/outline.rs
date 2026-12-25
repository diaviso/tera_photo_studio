//! Contour d'une tête, lu dans la carte des parties du corps de MediaPipe : 256 × 256 cases
//! et six classes, sur un carré autour du visage.
//!
//! Un contour cohérent remplace l'enveloppe large par ce qu'il a reconnu, ajouté à
//! l'enveloppe minimale. Au moindre doute, il n'y a pas de contour.

use tp_protocol::ai_worker::ModelRole;

use crate::cover::wide;
use crate::faces::{Abnormal, Tensor, output};
use crate::found::Found;
use crate::picture::{Feed, Picture};

pub const ROLE: ModelRole = ModelRole::HeadParts;
/// Au-dessous, en pixels, un visage est trop petit pour chercher son contour.
pub const SMALLEST: f64 = 24.0;
/// Élargissements successifs du carré, tant que les cheveux en touchent le bord.
pub const ZOOMS: [f64; 3] = [1.0, 1.6, 2.56];

const SIDE: usize = 256;
const PARTS: usize = 6;
const BACKGROUND: usize = 0;
const HAIR: usize = 1;
const SKIN: usize = 2;
const FACE: usize = 3;
const OTHER: usize = 5;
/// Part à partir de laquelle une case est de la tête : le doute compte.
const ENOUGH: f32 = 0.35;

/// Carré regardé autour d'un visage.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    face: Found,
    photo: (u32, u32),
    /// Gauche, haut et côté, en pixels de la photo.
    x: f64,
    y: f64,
    side: f64,
}

/// Ce qu'il faut protéger dans ce carré.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    /// Visage qui a servi à le chercher.
    pub face: Found,
    /// Gauche, haut, largeur et hauteur du carré, en fractions de la photo.
    area: [f64; 4],
    cells: Vec<bool>,
}

impl Outline {
    /// Ce visage est-il celui du contour ?
    pub fn speaks_for(&self, face: &Found) -> bool {
        face.likeness(&self.face) >= 0.35 || face.inside(&self.face) >= 0.7
    }

    /// Rectangles à protéger : gauche, haut, droite et bas, en fractions de la photo.
    pub(crate) fn pieces(&self) -> impl Iterator<Item = [f64; 4]> {
        let [x, y, width, height] = self.area;
        let step = [width / SIDE as f64, height / SIDE as f64];
        let across = move |i: usize| x + i as f64 * step[0];
        let down = move |j: usize| y + j as f64 * step[1];
        let rows = self.cells.as_chunks::<SIDE>().0.iter().enumerate();
        rows.flat_map(move |(j, row)| {
            let mut from = 0;
            std::iter::from_fn(move || {
                let first = from + row[from..].iter().position(|c| *c)?;
                from = first + row[first..].iter().take_while(|c| **c).count();
                Some([across(first), down(j), across(from), down(j + 1)])
            })
        })
    }
}

/// Glisse le carré pour qu'il reste dans la photo, s'il y tient.
fn shifted(center: f64, side: f64, length: f64) -> f64 {
    let slack = length - side;
    (center - side / 2.0).clamp(slack.min(0.0), slack.max(0.0))
}

fn softmax(v: &[f32; PARTS]) -> [f32; PARTS] {
    let top = v.iter().copied().fold(f32::MIN, f32::max);
    let mut out = [0.0; PARTS];
    for (out, v) in out.iter_mut().zip(v) {
        *out = (v - top).exp();
    }
    let sum: f32 = out.iter().sum();
    out.map(|v| v / sum)
}

impl Look {
    pub fn new(face: Found, photo: (u32, u32), zoom: f64) -> Self {
        let (width, height) = (f64::from(photo.0), f64::from(photo.1));
        let size = (face.width * width).max(face.height * height);
        let [cx, cy] = face.center();
        let side = 3.0 * size * zoom;
        // Plus de place au-dessus : la coiffure.
        let (cx, cy) = (cx * width, cy * height - 0.1 * size);
        Self {
            face,
            photo,
            x: shifted(cx, side, width),
            y: shifted(cy, side, height),
            side,
        }
    }

    pub fn input(&self, photo: &Picture) -> Tensor {
        let side = SIDE as u32;
        let square = photo.sampled([self.x, self.y, self.side, self.side], side, side);
        let how = Feed {
            planes: false,
            bgr: false,
            signed: true,
            edge: 0,
        };
        Tensor {
            name: "input_29".into(),
            shape: vec![1, SIDE, SIDE, 3],
            values: square.feed(square.whole(), side, side, how),
        }
    }

    /// Contour trouvé, ou `None` s'il est incohérent. Puis : la chevelure sort-elle du carré ?
    pub fn read(&self, outputs: &[Tensor]) -> Result<(Option<Outline>, bool), Abnormal> {
        let values = output(outputs, "Identity", &[1, SIDE, SIDE, PARTS])?;
        let shares: Vec<_> = values.as_chunks().0.iter().map(softmax).collect();
        let (width, height) = (f64::from(self.photo.0), f64::from(self.photo.1));
        // Le visage, en cases du carré.
        let scale = SIDE as f64 / self.side;
        let face = [
            (self.face.x * width - self.x) * scale,
            (self.face.y * height - self.y) * scale,
            self.face.width * width * scale,
            self.face.height * height * scale,
        ];
        let center = |i: usize| [(i % SIDE) as f64 + 0.5, (i / SIDE) as f64 + 0.5];
        let within = |i: usize, part: f64| {
            let [x, y] = center(i);
            (x - face[0] - face[2] / 2.0).abs() <= face[2] * part
                && (y - face[1] - face[3] / 2.0).abs() <= face[3] * part
        };
        let all = 0..SIDE * SIDE;
        let head = |i: &usize| shares[*i][HAIR] + shares[*i][FACE] > ENOUGH;

        // Le milieu du visage doit être de la peau ou des cheveux, pas du décor.
        let core: Vec<usize> = all.clone().filter(|i| within(*i, 0.25)).collect();
        let sure = core.iter().filter(|i| head(i)).count();
        let empty: f32 = core.iter().map(|i| shares[*i][BACKGROUND]).sum();
        if sure * 2 < core.len().max(1) || empty > 0.3 * core.len() as f32 {
            return Ok((None, false));
        }

        // Tout ce qui tient au visage, de proche en proche.
        let mut cells = vec![false; SIDE * SIDE];
        let mut next: Vec<usize> = all.clone().filter(|i| within(*i, 0.5) && head(i)).collect();
        for i in &next {
            cells[*i] = true;
        }
        let mut cut = false;
        while let Some(i) = next.pop() {
            let (x, y) = (i % SIDE, i / SIDE);
            let end = SIDE - 1;
            cut |= (x == 0 && self.x > 0.5) || (x == end && self.x + self.side < width - 0.5);
            cut |= (y == 0 && self.y > 0.5) || (y == end && self.y + self.side < height - 0.5);
            for v in y.saturating_sub(1)..=(y + 1).min(end) {
                for u in x.saturating_sub(1)..=(x + 1).min(end) {
                    let i = v * SIDE + u;
                    if !cells[i] && head(&i) {
                        cells[i] = true;
                        next.push(i);
                    }
                }
            }
        }

        // Autour : chapeau, lunettes, oreilles au-dessus du menton ; cou et barbe dessous.
        // Et tous les cheveux du carré : un voisin de dos n'a pas de visage.
        let around = wide(face);
        let chin = face[1] + face[3];
        for i in all {
            let [x, y] = center(i);
            let u = (x - around.center[0]) / around.radius[0];
            let v = (y - around.center[1]) / around.radius[1];
            let p = &shares[i];
            let kept = if y <= chin {
                p[BACKGROUND] < 0.5
            } else {
                y <= chin + 0.75 * face[3] && p[HAIR] + p[SKIN] + p[FACE] + p[OTHER] > ENOUGH
            };
            cells[i] |= p[HAIR] > 0.5 || kept && u * u + v * v <= 1.0;
        }
        let area = [
            self.x / width,
            self.y / height,
            self.side / width,
            self.side / height,
        ];
        let outline = Outline {
            face: self.face,
            area,
            cells,
        };
        Ok((Some(outline), cut))
    }
}

#[cfg(test)]
mod tests {
    use tp_image_core::mask::Shade;
    use tp_image_core::shield::Shield;

    use super::*;
    use crate::cover::{Zones, draw};

    const PHOTO: (u32, u32) = (1200, 1000);

    fn face() -> Found {
        // 120 × 150 pixels, au centre.
        Found::new(0.45, 0.45, 0.1, 0.15, 0.95).unwrap()
    }

    /// Carte fabriquée : `part` donne la classe d'un point, en pixels depuis le centre du
    /// visage.
    fn map(look: &Look, part: &dyn Fn(f64, f64) -> usize) -> Vec<Tensor> {
        let step = look.side / SIDE as f64;
        let values = (0..SIDE * SIDE).flat_map(|i| {
            let x = look.x + ((i % SIDE) as f64 + 0.5) * step - 600.0;
            let y = look.y + ((i / SIDE) as f64 + 0.5) * step - 525.0;
            let mut row = [0.0f32; PARTS];
            row[part(x, y)] = 6.0;
            row
        });
        vec![Tensor {
            name: "Identity".into(),
            shape: vec![1, SIDE, SIDE, PARTS],
            values: values.collect(),
        }]
    }

    /// Grande coiffure ronde, visage, cou, épaules.
    fn somebody(x: f64, y: f64) -> usize {
        if (x / 60.0).hypot(y / 75.0) < 1.0 {
            FACE
        } else if x.hypot(y + 60.0) < 200.0 && y < 60.0 {
            HAIR
        } else if x.abs() < 40.0 && (0.0..130.0).contains(&y) {
            SKIN
        } else if x.abs() < 250.0 && y > 120.0 {
            4
        } else {
            BACKGROUND
        }
    }

    fn mask(outlines: &[Outline]) -> Shade {
        let zones = Zones {
            faces: &[face()],
            outlines,
            ..Zones::default()
        };
        Shade::guard(&draw(PHOTO, &zones, 0.12).unwrap().completed())
    }

    #[test]
    fn big_hair_is_followed_and_the_background_is_freed() {
        let look = Look::new(face(), PHOTO, 1.0);
        let (outline, cut) = look.read(&map(&look, &somebody)).unwrap();
        // 450 pixels de côté : la coiffure de 400 y tient à peine, en débordant vers le haut.
        assert!(cut);
        let look = Look::new(face(), PHOTO, 1.6);
        let (larger, cut) = look.read(&map(&look, &somebody)).unwrap();
        assert!(!cut);
        let shade = mask(&[outline.unwrap(), larger.unwrap()]);
        let at =
            |x: f64, y: f64| shade.at(((600.0 + x) / 1200.0) as f32, ((525.0 + y) / 1000.0) as f32);
        for turn in 0..60 {
            let t = f64::from(turn) * std::f64::consts::TAU / 60.0;
            let (x, y) = (199.0 * t.cos(), -60.0 + 199.0 * t.sin());
            if y < 60.0 {
                assert_eq!(at(x, y), 1.0, "cheveux en {x}, {y}");
            }
        }
        assert_eq!(at(0.0, 129.0), 1.0, "cou");
        // Sous l'épaule, le décor redevient libre ; sans contour, il ne l'était pas encore.
        assert!(at(170.0, 130.0) < 1.0);
        assert_eq!(mask(&[]).at((770.0 / 1200.0) as f32, 0.55), 1.0);
    }

    #[test]
    fn the_hair_of_somebody_behind_is_kept_too() {
        let look = Look::new(face(), PHOTO, 1.0);
        let shade = |beside: bool| {
            let part = |x: f64, y: f64| {
                if beside && (x - 200.0).hypot(y + 20.0) < 20.0 {
                    HAIR
                } else if (x / 60.0).hypot(y / 75.0) < 1.0 {
                    FACE
                } else {
                    BACKGROUND
                }
            };
            let (outline, _) = look.read(&map(&look, &part)).unwrap();
            mask(&[outline.unwrap()]).at((800.0 / 1200.0) as f32, 0.505)
        };
        assert!(shade(false) < 1.0);
        assert_eq!(shade(true), 1.0);
    }

    #[test]
    fn an_incoherent_map_leaves_the_wide_envelope() {
        let look = Look::new(face(), PHOTO, 1.0);
        for part in [BACKGROUND, SKIN, 4, OTHER] {
            let (outline, cut) = look.read(&map(&look, &|_, _| part)).unwrap();
            assert!(outline.is_none() && !cut, "classe {part}");
        }
        // Trou de décor en plein visage.
        let hole = |x: f64, y: f64| {
            if x.hypot(y) < 35.0 {
                BACKGROUND
            } else {
                somebody(x, y)
            }
        };
        assert!(look.read(&map(&look, &hole)).unwrap().0.is_none());
        // Hésitation partout : 1/6 pour chaque classe, soit un tiers pour la tête.
        let mut flat = map(&look, &somebody);
        flat[0].values.fill(0.0);
        assert!(look.read(&flat).unwrap().0.is_none());
    }

    #[test]
    fn a_corrupted_map_is_a_failure() {
        let look = Look::new(face(), PHOTO, 1.0);
        let read = |change: &dyn Fn(&mut Tensor)| {
            let mut out = map(&look, &somebody);
            change(&mut out[0]);
            look.read(&out).map(|(o, _)| o.is_some())
        };
        assert_eq!(read(&|_| ()), Ok(true));
        assert_eq!(read(&|t| t.values[77] = f32::NAN), Err(Abnormal));
        assert_eq!(read(&|t| t.values[77] = f32::INFINITY), Err(Abnormal));
        assert_eq!(read(&|t| t.values.truncate(600)), Err(Abnormal));
        assert_eq!(
            read(&|t| t.shape = vec![1, PARTS, SIDE, SIDE]),
            Err(Abnormal)
        );
        assert_eq!(read(&|t| t.name.clear()), Err(Abnormal));
        // Des valeurs énormes, mais finies, restent des parts entre 0 et 1.
        assert_eq!(
            read(&|t| t.values.iter_mut().for_each(|v| *v *= 1e30)),
            Ok(true)
        );
    }

    #[test]
    fn the_square_stays_in_the_photo_when_it_can() {
        let corner = Found::new(-0.01, -0.02, 0.1, 0.15, 0.9).unwrap();
        let look = Look::new(corner, PHOTO, 1.0);
        assert_eq!((look.x, look.y, look.side), (0.0, 0.0, 450.0));
        let look = Look::new(face(), PHOTO, 2.56);
        // Plus grand que la photo : il en contient toute la hauteur.
        assert!(look.side > 1000.0 && look.y <= 0.0 && look.y + look.side >= 1000.0);
        let photo = Picture::new(120, 100, vec![255; 36_000]).unwrap();
        let input = Look::new(face(), (120, 100), 2.56).input(&photo);
        assert_eq!(input.values.len(), 256 * 256 * 3);
        assert!(input.values.iter().all(|v| *v == 1.0));
    }

    /// À contours égaux, tout ce qui s'ajoute agrandit le masque ; un contour de plus aussi,
    /// s'il porte sur une tête déjà reconnue.
    #[test]
    fn an_outline_only_adds_to_the_smallest_envelope() {
        let look = |zoom| Look::new(face(), PHOTO, zoom);
        let read = |zoom, part: &dyn Fn(f64, f64) -> usize| {
            let look = look(zoom);
            look.read(&map(&look, part)).unwrap().0.unwrap()
        };
        let bald = |x: f64, y: f64| {
            if (x / 60.0).hypot(y / 75.0) < 1.0 {
                FACE
            } else {
                BACKGROUND
            }
        };
        let draw = |outlines: &[Outline], faces: &[Found]| -> Shield {
            let zones = Zones {
                faces,
                outlines,
                ..Zones::default()
            };
            draw(PHOTO, &zones, 0.12).unwrap()
        };
        let covers = |a: &Shield, b: &Shield| a.cells().iter().zip(b.cells()).all(|(a, b)| a >= b);
        let least = crate::cover::least(PHOTO, &[face()], &[], 0.12).unwrap();
        let small = draw(&[read(1.0, &bald)], &[face()]);
        let large = draw(&[read(1.0, &bald), read(1.6, &somebody)], &[face()]);
        assert!(covers(&small, &least) && covers(&large, &small));
        let other = Found::new(0.5, 0.5, 0.09, 0.14, 0.4).unwrap();
        let more = draw(&[read(1.0, &bald)], &[face(), other]);
        assert!(covers(&more, &small));
        assert!(covers(&draw(&[], &[face()]), &least));
    }
}
