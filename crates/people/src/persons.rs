//! Détecteur de personnes : YOLOX, sur la photo entière puis de plus près.
//!
//! Il est le second avis de l'ADR-12 : une personne vue de dos n'a pas de visage, mais il
//! faut la voir pour ne pas déclarer la photo sans danger.

use tp_protocol::ai_worker::ModelRole;

use crate::coverage::MAX_RATIO;
use crate::faces::{Abnormal, Tensor, output, placed, share};
use crate::found::{Found, distinct};
use crate::picture::{Feed, Picture, Window, windows};

/// Confiance à partir de laquelle une personne compte : basse, car des gens de dos n'ont
/// guère plus.
pub const SEEN: f64 = 0.1;
/// Au-dessous, une zone que d'autres personnes remplissent n'est que leur groupe.
const FAINT: f64 = 0.5;
/// Ressemblance à partir de laquelle deux détections sont la même personne : la valeur des
/// auteurs du modèle. Plus basse, elle confondrait deux personnes enlacées.
pub const SAME: f64 = 0.65;
/// La même, entre un corps coupé par le bord d'une vue et ce qu'on sait déjà de lui.
const SAME_PIECE: f64 = 0.5;

pub const ROLE: ModelRole = ModelRole::Persons;
const SIDE: u32 = 640;
const STRIDES: [usize; 3] = [8, 16, 32];
const CELLS: usize = 80 * 80 + 40 * 40 + 20 * 20;
/// Quatre côtés, la présence, puis 80 sortes d'objets. La première : une personne.
const COLUMNS: usize = 85;

/// Parties à regarder : la photo entière, puis des carrés le long de son grand côté, ou ses
/// quatre coins agrandis si elle est déjà presque carrée. Ce second regard, plus près,
/// retrouve des gens de dos que le premier oublie. Un ruban, toujours incertain, n'est pas
/// découpé : il lui faudrait des milliers de carrés.
pub fn views(width: u32, height: u32) -> Vec<Window> {
    let (long, short) = (width.max(height), width.min(height));
    let mut all = windows(width, height, long, 0);
    if long <= MAX_RATIO * short {
        let side = if 5 * long >= 6 * short {
            short
        } else {
            (3 * long).div_ceil(4)
        };
        all.extend(windows(width, height, side, side / 2));
    }
    all
}

/// Taille de la vue, réduite ou agrandie, dans l'entrée du modèle.
fn fitted(from: Window) -> (u32, u32) {
    let long = f64::from(from.width.max(from.height));
    let side = |n: u32| (f64::from(n) * f64::from(SIDE) / long).round().max(1.0) as u32;
    (side(from.width), side(from.height))
}

pub fn input(photo: &Picture, from: Window) -> Tensor {
    let (width, height) = fitted(from);
    let area = [from.x, from.y, from.width, from.height].map(f64::from);
    let small = photo.sampled(area, width, height);
    // Bleu d'abord, de 0 à 255 : les sources du modèle se contredisent, l'essai a tranché.
    let how = Feed {
        planes: true,
        bgr: true,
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
    for ((stride, column, line), row) in cells.zip(rows.as_chunks::<COLUMNS>().0) {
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

/// Côtés d'une vue, en fractions de la photo : gauche, haut, droite et bas.
fn sides(view: Window, photo: (u32, u32)) -> [f64; 4] {
    let (width, height) = (f64::from(photo.0), f64::from(photo.1));
    [
        f64::from(view.x) / width,
        f64::from(view.y) / height,
        f64::from(view.x + view.width) / width,
        f64::from(view.y + view.height) / height,
    ]
}

/// Ce corps touche-t-il un bord de la vue qui n'est pas un bord de la photo ?
fn is_cut(f: &Found, view: Window, photo: (u32, u32)) -> bool {
    let [left, top, right, bottom] = sides(view, photo);
    let (across, down) = (0.02 * (right - left), 0.02 * (bottom - top));
    (left > 0.0 && f.x <= left + across)
        || (top > 0.0 && f.y <= top + down)
        || (right < 1.0 && f.x + f.width >= right - across)
        || (bottom < 1.0 && f.y + f.height >= bottom - down)
}

/// Ce que la vue montre de ce corps.
fn shown(f: &Found, view: Window, photo: (u32, u32)) -> Option<Found> {
    let [left, top, right, bottom] = sides(view, photo);
    let (x, y) = (f.x.max(left), f.y.max(top));
    let width = (f.x + f.width).min(right) - x;
    let height = (f.y + f.height).min(bottom) - y;
    Found::new(x, y, width, height, f.score)
}

/// Détections d'une vue qui ne sont aucune des personnes connues. Chaque personne n'en
/// explique qu'une, la plus ressemblante d'abord : deux personnes enlacées restent deux.
fn strangers(here: &[Found], known: &[Found], likeness: f64) -> Vec<Found> {
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (i, f) in here.iter().enumerate() {
        let near = |(j, k): (usize, &Found)| (k.likeness(f), i, j);
        pairs.extend(known.iter().enumerate().map(near));
    }
    pairs.retain(|p| p.0 >= likeness);
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let (mut found, mut used) = (vec![false; here.len()], vec![false; known.len()]);
    for (_, i, j) in pairs {
        if !found[i] && !used[j] {
            (found[i], used[j]) = (true, true);
        }
    }
    let all = here.iter().zip(found);
    all.filter_map(|(f, found)| (!found).then_some(*f))
        .collect()
}

/// Un groupe pris pour une personne de plus : une zone peu sûre qui contient au moins deux
/// personnes plus sûres, et que les plus sûres remplissent.
fn is_group(f: &Found, all: &[Found]) -> bool {
    let surer: Vec<&Found> = all.iter().filter(|o| o.score > f.score).collect();
    let held = surer.iter().filter(|o| o.inside(f) >= 0.7).count();
    if f.score >= FAINT || held < 2 {
        return false;
    }
    let at = |from: f64, length: f64, i: usize| from + length * (i as f64 + 0.5) / 16.0;
    let points = (0..256).map(|i| [at(f.x, f.width, i % 16), at(f.y, f.height, i / 16)]);
    let filled = points.filter(|p| surer.iter().any(|o| o.holds(*p)));
    filled.count() >= 230
}

/// Personnes distinctes de toutes les vues : d'abord celles vues entières, puis les corps
/// coupés par le bord d'une vue. Un tel morceau ne compte pas s'il est dans une personne
/// connue, ou s'il ressemble à ce que cette vue en montre.
pub fn gathered(seen: &[(Window, Found)], photo: (u32, u32)) -> Vec<Found> {
    let mut views: Vec<(Window, Vec<Found>)> = Vec::new();
    for (view, f) in seen {
        match views.iter_mut().find(|(v, _)| v == view) {
            Some((_, here)) => here.push(*f),
            None => views.push((*view, vec![*f])),
        }
    }
    for (_, here) in &mut views {
        *here = distinct(here, SAME);
    }
    let mut out: Vec<Found> = Vec::new();
    for (view, here) in &views {
        let mut whole = here.clone();
        whole.retain(|f| !is_cut(f, *view, photo));
        out.extend(strangers(&whole, &out, SAME));
    }
    let mut pieces = Vec::new();
    for (view, here) in &views {
        let parts: Vec<Found> = out.iter().filter_map(|w| shown(w, *view, photo)).collect();
        let mut left = strangers(here, &parts, SAME_PIECE);
        left.retain(|f| is_cut(f, *view, photo) && !out.iter().any(|w| f.inside(w) >= 0.9));
        pieces.extend(left);
    }
    out.extend(distinct(&pieces, SAME));
    let groups: Vec<bool> = out.iter().map(|f| is_group(f, &out)).collect();
    let mut groups = groups.into_iter();
    out.retain(|_| groups.next() != Some(true));
    out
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
    fn every_photo_is_also_seen_from_closer() {
        let place = |v: &[Window]| -> Vec<_> { v.iter().map(|w| (w.x, w.y, w.width)).collect() };
        let usual = views(3000, 2000);
        assert_eq!(place(&usual), [(0, 0, 3000), (0, 0, 2000), (1000, 0, 2000)]);
        let tall = views(2000, 3500);
        assert_eq!(
            place(&tall[1..]),
            [(0, 0, 2000), (0, 1000, 2000), (0, 1500, 2000)]
        );
        // Une photo carrée : ses quatre coins.
        let square = views(1000, 1000);
        assert_eq!(
            place(&square[1..]),
            [(0, 0, 750), (250, 0, 750), (0, 250, 750), (250, 250, 750)]
        );
        let long = views(4000, 1000);
        assert_eq!(long[0].width, 4000);
        assert_eq!(long.len(), 1 + 7);
        assert!(
            long[1..]
                .iter()
                .all(|w| (w.width, w.height) == (1000, 1000))
        );
        assert_eq!(long[7].x, 3000);
        for w in views(1, 1).iter().chain(&views(3, 2)).chain(&views(7, 7)) {
            assert!(w.width > 0 && w.height > 0);
        }
        assert_eq!(views(4096, 1).len(), 1);
        assert_eq!(views(512, 4096).len(), 1 + 15);
        let photo = Picture::new(400, 100, vec![7; 120_000]).unwrap();
        for w in views(400, 100) {
            let t = input(&photo, w);
            assert_eq!(t.values.len(), 3 * 640 * 640);
            assert_eq!(t.values[0], 7.0);
            // Bord gris sous la vue allongée, pas sous un carré.
            let last = t.values[640 * 640 - 1];
            assert_eq!(last, if w.width == 400 { 114.0 } else { 7.0 });
        }
    }

    #[test]
    fn a_faint_group_is_not_another_person() {
        let size = (2000, 1000);
        let whole = views(2000, 1000)[0];
        let count = |all: &[[f64; 5]]| {
            let zone = |[x, y, w, h, s]: [f64; 5]| {
                let [x, w] = [x, w].map(|v| v / 2000.0);
                (whole, Found::new(x, y / 1000.0, w, h / 1000.0, s).unwrap())
            };
            gathered(&all.iter().copied().map(zone).collect::<Vec<_>>(), size).len()
        };
        let (left, right) = (
            [100.0, 200.0, 300.0, 800.0, 0.9],
            [390.0, 220.0, 300.0, 780.0, 0.8],
        );
        let both = |s: f64| [120.0, 190.0, 560.0, 810.0, s];
        assert_eq!(count(&[left, right, both(0.3)]), 2);
        // Vu nettement, ou plus sûr que l'un des deux : quelqu'un d'autre, peut-être de dos.
        assert_eq!(count(&[left, right, both(0.6)]), 3);
        assert_eq!(
            count(&[left, [390.0, 220.0, 300.0, 780.0, 0.2], both(0.3)]),
            3
        );
        // Un adulte derrière deux enfants : sa tête dépasse.
        let (boy, girl) = (
            [150.0, 600.0, 220.0, 400.0, 0.9],
            [380.0, 600.0, 220.0, 400.0, 0.9],
        );
        assert_eq!(count(&[boy, girl, [130.0, 100.0, 480.0, 900.0, 0.3]]), 3);
        // Un enfant devant deux adultes.
        assert_eq!(count(&[left, right, [330.0, 600.0, 130.0, 400.0, 0.12]]), 3);
    }

    #[test]
    fn a_body_cut_by_a_view_is_not_another_person() {
        let size = (4000, 1000);
        let square = |x| Window {
            x,
            y: 0,
            width: 1000,
            height: 1000,
        };
        let body = |x: f64, w: f64| Found::new(x / 4000.0, 0.2, w / 4000.0, 0.7, 0.9).unwrap();
        // Entière dans la vue de 500 à 1500, coupée par celle qui finit à 1000.
        let whole = (square(500), body(900.0, 300.0));
        let piece = (square(0), body(905.0, 95.0));
        assert_eq!(gathered(&[piece, whole], size), [whole.1]);
        // Sans la personne entière, le morceau compte.
        assert_eq!(gathered(&[piece], size), [piece.1]);
        // Une tranche de dix pixels, mal arrondie, reste la même personne.
        let slice = (square(1190), body(1190.0, 12.0));
        assert_eq!(gathered(&[slice, whole], size), [whole.1]);
        // Deux corps coupés au même endroit : une seule personne n'explique pas les deux.
        let other = (square(0), body(850.0, 150.0));
        assert!(other.1.likeness(&piece.1) < SAME);
        for seen in [[piece, other, whole], [other, whole, piece]] {
            assert_eq!(gathered(&seen, size), [whole.1, other.1]);
        }
        // Un enfant devant un adulte n'est pas un morceau d'adulte.
        let child = (square(500), body(1000.0, 100.0));
        assert_eq!(gathered(&[child, whole], size).len(), 2);
        // Coupée par le bord de la photo, pas par celui d'une vue.
        let edge = (square(3000), body(3900.0, 100.0));
        let behind = (square(3000), body(3700.0, 300.0));
        assert_eq!(gathered(&[edge, behind], size).len(), 2);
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
