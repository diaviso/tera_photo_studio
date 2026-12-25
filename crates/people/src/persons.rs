//! Détecteur de personnes : YOLOX, sur la photo entière.
//!
//! Il est le second avis de l'ADR-12 : une personne vue de dos n'a pas de visage, mais il
//! faut la voir pour ne pas déclarer la photo sans danger.

use tp_protocol::ai_worker::ModelRole;

use crate::faces::{Abnormal, Tensor, output, placed, share};
use crate::found::Found;
use crate::picture::{Feed, Picture, Window, windows};

/// Confiance à partir de laquelle une personne compte.
pub const SEEN: f64 = 0.25;
/// Ressemblance à partir de laquelle deux détections sont la même personne : la valeur des
/// auteurs du modèle. Plus basse, elle confondrait deux personnes enlacées.
pub const SAME: f64 = 0.65;

pub const ROLE: ModelRole = ModelRole::Persons;
const SIDE: u32 = 640;
const STRIDES: [usize; 3] = [8, 16, 32];
const CELLS: usize = 80 * 80 + 40 * 40 + 20 * 20;
/// Quatre côtés, la présence, puis 80 sortes d'objets. La première : une personne.
const COLUMNS: usize = 85;

/// Parties à regarder : la photo entière et, si elle est très allongée, des carrés le long
/// de son grand côté. Une personne y garde une taille ordinaire.
pub fn views(width: u32, height: u32) -> Vec<Window> {
    let mut all = windows(width, height, width.max(height), 0);
    let short = width.min(height);
    if width.max(height) >= 2 * short {
        all.extend(windows(width, height, short, short / 2));
    }
    all
}

/// Ordres des couleurs essayés. Les sources du modèle se contredisent : les deux comptent.
pub const ORDERS: [bool; 2] = [true, false];

/// Taille de la vue, réduite ou agrandie, dans l'entrée du modèle.
fn fitted(from: Window) -> (u32, u32) {
    let long = f64::from(from.width.max(from.height));
    let side = |n: u32| (f64::from(n) * f64::from(SIDE) / long).round().max(1.0) as u32;
    (side(from.width), side(from.height))
}

pub fn input(photo: &Picture, from: Window, bgr: bool) -> Tensor {
    let (width, height) = fitted(from);
    let area = [from.x, from.y, from.width, from.height].map(f64::from);
    let small = photo.sampled(area, width, height);
    let how = Feed {
        planes: true,
        bgr,
        signed: false,
        edge: 114,
    };
    Tensor {
        name: "images".into(),
        shape: vec![1, 3, SIDE as usize, SIDE as usize],
        values: small.feed(small.whole(), SIDE, SIDE, how),
    }
}

/// Personnes d'une vue, en fractions de la photo, doublons compris.
pub fn read(photo: (u32, u32), from: Window, outputs: &[Tensor]) -> Result<Vec<Found>, Abnormal> {
    let rows = output(outputs, "output", &[1, CELLS, COLUMNS])?;
    // En pixels de l'entrée ; la vue y occupe `width` × `height`.
    let (width, height) = fitted(from);
    let scale = [
        f64::from(from.width) / f64::from(width),
        f64::from(from.height) / f64::from(height),
    ];
    let cells = STRIDES.iter().flat_map(|s| {
        let n = SIDE as usize / s;
        (0..n * n).map(move |i| (*s as f64, i % n, i / n))
    });
    let mut found = Vec::new();
    for ((stride, column, line), row) in cells.zip(rows.chunks_exact(COLUMNS)) {
        let score = share(row[4])? * share(row[5])?;
        if score < SEEN {
            continue;
        }
        let place = |cell: usize, v: f32| (cell as f64 + f64::from(v)) * stride;
        let size = |v: f32| f64::from(v).exp() * stride;
        let zone = [
            place(column, row[0]) * scale[0],
            place(line, row[1]) * scale[1],
            size(row[2]) * scale[0],
            size(row[3]) * scale[1],
        ];
        found.push(placed(photo, from, zone, score)?);
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet() -> Vec<Tensor> {
        vec![Tensor {
            name: "output".into(),
            shape: vec![1, CELLS, COLUMNS],
            values: vec![0.0; CELLS * COLUMNS],
        }]
    }

    #[test]
    fn boxes_land_where_the_sheet_says() {
        let whole = views(2000, 1000)[0];
        assert_eq!((whole.width, whole.height), (2000, 1000));
        assert_eq!(fitted(whole), (640, 320));
        let mut out = quiet();
        // Pas de 32, colonne 4, ligne 6, soit la case 6400 + 1600 + 6 × 20 + 4.
        let row = &mut out[0].values[(8000 + 124) * COLUMNS..][..COLUMNS];
        row[..6].copy_from_slice(&[0.5, -0.25, 1.0, 0.0, 0.9, 0.8]);
        // Un chien très net dans la même case ne change rien.
        row[5 + 16] = 1.0;
        let found = read((2000, 1000), whole, &out).unwrap();
        assert_eq!(found.len(), 1);
        let k = 2000.0 / 640.0;
        let [cx, cy] = found[0].center();
        assert!((cx * 2000.0 - 4.5 * 32.0 * k).abs() < 1e-2);
        assert!((cy * 1000.0 - 5.75 * 32.0 * k).abs() < 1e-2);
        assert!((found[0].width * 2000.0 - 1f64.exp() * 32.0 * k).abs() < 1e-2);
        assert!((found[0].height * 1000.0 - 32.0 * k).abs() < 1e-2);
        assert!((found[0].score - 0.72).abs() < 1e-3);
    }

    #[test]
    fn only_very_long_photos_are_cut() {
        assert_eq!(views(3000, 2000).len(), 1);
        assert_eq!(views(2000, 3500).len(), 1);
        let long = views(4000, 1000);
        assert_eq!(long[0].width, 4000);
        assert_eq!(long.len(), 1 + 7);
        assert!(
            long[1..]
                .iter()
                .all(|w| (w.width, w.height) == (1000, 1000))
        );
        assert_eq!(long[7].x, 3000);
        assert_eq!(views(1, 1).len(), 1);
        let photo = Picture::new(400, 100, vec![7; 120_000]).unwrap();
        for w in views(400, 100) {
            let t = input(&photo, w, true);
            assert_eq!(t.values.len(), 3 * 640 * 640);
            assert_eq!(t.values[0], 7.0);
            // Bord gris sous la vue allongée, pas sous un carré.
            let last = t.values[640 * 640 - 1];
            assert_eq!(last, if w.width == 400 { 114.0 } else { 7.0 });
        }
    }

    #[test]
    fn a_corrupted_output_is_a_failure_not_an_empty_photo() {
        let whole = views(640, 480)[0];
        let read = |change: &dyn Fn(&mut Tensor)| {
            let mut out = quiet();
            change(&mut out[0]);
            read((640, 480), whole, &out)
        };
        assert_eq!(read(&|_| ()), Ok(Vec::new()));
        assert_eq!(read(&|t| t.name = "autre".into()), Err(Abnormal));
        assert_eq!(read(&|t| t.shape = vec![1, COLUMNS, CELLS]), Err(Abnormal));
        assert_eq!(read(&|t| t.values.truncate(850)), Err(Abnormal));
        for (at, v) in [(4, f32::NAN), (5, 2.0), (4, -1.0), (60, f32::INFINITY)] {
            assert_eq!(read(&|t| t.values[at] = v), Err(Abnormal));
        }
        let sure = |t: &mut Tensor, side: f32| {
            t.values[..6].copy_from_slice(&[0.0, 0.0, side, 1.0, 1.0, 1.0]);
        };
        assert_eq!(read(&|t| sure(t, 60.0)), Err(Abnormal));
        assert_eq!(read(&|t| sure(t, 3.0)).unwrap().len(), 1);
    }
}
