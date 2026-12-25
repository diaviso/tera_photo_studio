//! Les vrais modèles, sur des gens dessinés. Leurs fichiers ne sont pas dans le projet : ces
//! essais se lancent à la main, un par un, avec `--ignored --nocapture --test-threads=1` et
//! deux variables.
//!
//! - `TP_AI_MODELS` : dossier des modèles, rangés comme dans `common::MODELS` ;
//! - `TP_AI_RUNTIME` : dossier d'`onnxruntime.dll` ;
//! - `TP_AI_PHOTOS` : vraies photos sans personne, au format de travail, pour un seul essai.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/paint.rs"]
mod paint;

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use common::{MODELS, People, Worker, folder, load_params, local};
use paint::{Portrait, face, scene};
use tp_ai_worker::Engine;
use tp_image_core::mask::Shade;
use tp_image_core::raster::{Reader, Rows};
use tp_people::confirmed;
use tp_people::found::Found;
use tp_people::outline::Look;
use tp_people::persons;
use tp_people::picture::{Feed, Picture};
use tp_people::search::{Networks, fingerprint};
use tp_protocol::ai_worker::ModelRole::{FacesBlazeface, FacesYunet, HeadParts, Persons};
use tp_protocol::ai_worker::*;
use tp_protocol::common::*;
use tp_protocol::worker::*;

const ALL: [ModelRole; 4] = [FacesYunet, FacesBlazeface, Persons, HeadParts];
const YUNET: [ModelRole; 3] = [FacesYunet, Persons, HeadParts];
const BLAZEFACE: [ModelRole; 3] = [FacesBlazeface, Persons, HeadParts];

fn place(name: &str) -> PathBuf {
    std::env::var_os(name)
        .unwrap_or_else(|| panic!("variable {name} absente"))
        .into()
}

fn params(roles: &[ModelRole]) -> LoadParams {
    let runtime = place("TP_AI_RUNTIME").join("onnxruntime.dll");
    load_params(&runtime, &place("TP_AI_MODELS"), roles)
}

fn ready(roles: &[ModelRole]) -> Vec<ModelStatus> {
    let state = LoadState::Ready;
    let status = |role: &ModelRole| ModelStatus { role: *role, state };
    roles.iter().map(status).collect()
}

fn engine(name: &str, roles: &[ModelRole]) -> Worker {
    let mut w = Worker::new(name);
    let mut params = params(roles);
    // Dans l'ordre demandé.
    let rank = |m: &ModelFile| roles.iter().position(|r| *r == m.role);
    params.models.sort_by_key(rank);
    assert_eq!(w.load(params), (LoadState::Ready, ready(roles)));
    w
}

fn look(w: &mut Worker, size: (u32, u32), people: &[Portrait]) -> People {
    let name = "photo.tpr";
    let _ = fs::remove_file(w.dir.join(name));
    w.put(name, size, &scene(size, people));
    w.run(name, size).unwrap()
}

/// Part de la tête exactement protégée.
fn covered(out: &People, person: &Portrait, size: (u32, u32)) -> f64 {
    let shade = Shade::guard(&out.shield);
    let points = person.head(size);
    let kept = points
        .iter()
        .filter(|(u, v)| shade.at(*u as f32, *v as f32) == 1.0);
    kept.count() as f64 / points.len() as f64
}

fn family() -> Vec<Portrait> {
    let turned = Portrait {
        turn: 0.6,
        ..face(1330.0, 400.0, 170.0, 1)
    };
    vec![
        face(300.0, 420.0, 230.0, 0),
        face(830.0, 450.0, 200.0, 2),
        turned,
        face(1750.0, 430.0, 210.0, 3),
    ]
}

const FAMILY: (u32, u32) = (2048, 1365);

#[test]
#[ignore = "demande les vrais modèles"]
fn drawn_people_are_found_and_whole_heads_are_protected() {
    for (name, roles) in [("yunet", &YUNET[..]), ("blaze", &BLAZEFACE), ("both", &ALL)] {
        let mut w = engine(&format!("family-{name}"), roles);
        let mut out = look(&mut w, FAMILY, &family());
        println!(
            "{name} : {:?} {:?}, {} ms",
            out.state, out.reasons, w.wall_ms
        );
        println!(
            "  visages {:?}",
            out.faces.iter().map(|f| f.score).collect::<Vec<_>>()
        );
        println!(
            "  personnes {:?}",
            out.persons.iter().map(|f| f.score).collect::<Vec<_>>()
        );
        // Quatre visages nets. Une main peut passer pour un visage douteux.
        let clear = out.faces.iter().filter(|f| f.score >= 0.8).count();
        assert_eq!((out.persons.len(), clear), (4, 4), "{name}");
        // À plusieurs, l'utilisateur regarde ; les zones l'attendent.
        assert_eq!(
            out.reasons,
            ["coverage.several_people".to_owned()],
            "{name}"
        );
        out.shield = confirmed(&out.shield, FAMILY, &[], MIN_MARGIN).unwrap();
        for person in family() {
            assert_eq!(
                covered(&out, &person, FAMILY),
                1.0,
                "{name}, peau {}",
                person.skin
            );
        }
    }
}

/// Ce que chaque modèle attend vraiment. Leurs sources se contredisent : l'essai tranche.
#[test]
#[ignore = "demande les vrais modèles"]
fn each_model_is_fed_the_way_it_learned() {
    let mut engine = Engine::default();
    let state = engine.load(&params(&[Persons, HeadParts]));
    assert_eq!(state, LoadState::Ready);
    persons_want_blue_first(&mut engine);
    head_parts_want_signed_values(&mut engine);
}

const DESK: (u32, u32) = (1024, 768);

fn drawn(person: Portrait) -> Picture {
    Picture::new(DESK.0, DESK.1, scene(DESK, &[person])).unwrap()
}

/// Zone en pixels, amenée en fractions de la photo.
fn zone([x, y, w, h]: [f64; 4]) -> Found {
    let (width, height) = (f64::from(DESK.0), f64::from(DESK.1));
    Found::new(x / width, y / height, w / width, h / height, 1.0).unwrap()
}

fn persons_want_blue_first(engine: &mut Engine) {
    let ways = [
        ("BGR de 0 à 255", true, 1.0),
        ("RVB de 0 à 255", false, 1.0),
        ("BGR de 0 à 1", true, 1.0 / 255.0),
        ("RVB de 0 à 1", false, 1.0 / 255.0),
    ];
    let mut sums = [0.0; 4];
    let mut seen = [0; 4];
    let mut drawn_people = 0;
    for (y, height) in [(150.0, 30.0), (150.0, 45.0), (160.0, 60.0), (110.0, 76.0)] {
        for skin in 0..4 {
            for back in [false, true] {
                let person = Portrait {
                    back,
                    ..face(512.0, y, height, skin)
                };
                let (photo, truth) = (drawn(person), zone(person.body(DESK)));
                drawn_people += 1;
                for (i, (_, bgr, scale)) in ways.into_iter().enumerate() {
                    let mut input = persons::input(&photo, photo.whole());
                    if !bgr {
                        let (blue, rest) = input.values.split_at_mut(640 * 640);
                        blue.swap_with_slice(&mut rest[640 * 640..]);
                    }
                    input.values.iter_mut().for_each(|v| *v *= scale);
                    let out = engine.run(Persons, input).unwrap();
                    let found = persons::read(DESK, photo.whole(), &out).unwrap();
                    let own = found.iter().filter(|f| f.likeness(&truth) >= 0.4);
                    let best = own.map(|f| f.score).fold(0.0, f64::max);
                    sums[i] += best;
                    seen[i] += usize::from(best > 0.0);
                }
            }
        }
    }
    for (i, (name, ..)) in ways.iter().enumerate() {
        println!(
            "personnes, {name} : {} vues sur {drawn_people}, confiance moyenne {:.3}",
            seen[i],
            sums[i] / f64::from(drawn_people)
        );
    }
    assert!(sums[1..].iter().all(|other| sums[0] > *other));
}

fn head_parts_want_signed_values(engine: &mut Engine) {
    // Depuis des valeurs de −1 à 1 : (facteur, ajout).
    let ways = [
        ("de −1 à 1", 1.0, 0.0),
        ("de 0 à 1", 0.5, 0.5),
        ("de 0 à 255", 127.5, 127.5),
    ];
    let mut right = [0.0; 3];
    for (light, dim) in [("éclairée", 1.0), ("sombre", 0.35), ("presque noire", 0.12)] {
        for skin in 0..4 {
            let person = face(512.0, 380.0, 200.0, skin);
            let mut rgb = scene(DESK, &[person]);
            rgb.iter_mut()
                .for_each(|v| *v = (f64::from(*v) * dim) as u8);
            let photo = Picture::new(DESK.0, DESK.1, rgb).unwrap();
            // Carré de 600 pixels, centré 20 pixels au-dessus du milieu du visage.
            let look = Look::new(zone([432.0, 280.0, 160.0, 200.0]), DESK, 1.0);
            let place = |i: usize, from: f64| from + (i as f64 + 0.5) * 600.0 / 256.0;
            for (way, (name, scale, shift)) in ways.into_iter().enumerate() {
                let mut input = look.input(&photo);
                for v in &mut input.values {
                    *v = *v * scale + shift;
                }
                let Ok(out) = engine.run(HeadParts, input) else {
                    println!("parties, {name}, photo {light}, peau {skin} : en panne");
                    continue;
                };
                // (bonnes cases, confiance, cases) de la tête, puis du décor à côté d'elle.
                let (mut head, mut decor) = ([0.0; 3], [0.0; 3]);
                for (i, p) in out[0].values.as_chunks::<6>().0.iter().enumerate() {
                    let (x, y) = (place(i % 256, 212.0), place(i / 256, 60.0));
                    let top = p.iter().copied().fold(f32::MIN, f32::max);
                    let parts = p.map(|v| f64::from((v - top).exp()));
                    let sum: f64 = parts.iter().sum();
                    let count = |to: &mut [f64; 3], share: f64| {
                        to[0] += f64::from(u8::from(share > 0.5));
                        to[1] += share;
                        to[2] += 1.0;
                    };
                    if person.away(x, y) < 0.92 {
                        count(&mut head, (parts[1] + parts[3]) / sum);
                    } else if person.away(x, y) > 1.12 && y < person.y + 0.3 * person.height {
                        count(&mut decor, parts[0] / sum);
                    }
                }
                let part = |v: [f64; 3]| [v[0], v[1]].map(|n| 100.0 * n / v[2]);
                let (head, decor) = (part(head), part(decor));
                let outline = look.read(&out).is_ok_and(|(o, _)| o.is_some());
                println!(
                    "parties, {name}, photo {light}, peau {skin} : tête {:.1} % (confiance \
                     {:.1}), décor {:.1} % ({:.1}), contour {}",
                    head[0],
                    head[1],
                    decor[0],
                    decor[1],
                    if outline { "gardé" } else { "refusé" }
                );
                // Une réponse illisible vaut zéro.
                right[way] += head[1].min(decor[1]).max(0.0) / 12.0;
            }
        }
    }
    println!("parties, moyenne de la plus faible confiance : {right:.1?}");
    assert!(right[0] >= right[1] && right[0] >= right[2]);
}

/// Combien de visages dessinés chaque détecteur voit, selon leur taille.
#[test]
#[ignore = "demande les vrais modèles"]
fn detectors_compared_by_face_size() {
    let size = (1536, 1024);
    let engines = [("YuNet", &YUNET[..]), ("BlazeFace", &BLAZEFACE)];
    let mut engines = engines.map(|(name, roles)| (name, engine(name, roles)));
    for height in [
        10.0, 14.0, 20.0, 28.0, 40.0, 60.0, 90.0, 140.0, 220.0, 350.0,
    ] {
        let (across, down) = (2.7 * height, 3.7 * height);
        let columns = ((1536.0 / across) as usize).clamp(1, 8);
        let rows = ((1024.0 / down) as usize).clamp(1, 3);
        let somebody = |i: usize| Portrait {
            turn: [0.0, -0.7, 0.7][i % 3],
            ..face(
                (i % columns) as f64 * across + across / 2.0,
                (i / columns) as f64 * down + 0.9 * height,
                height,
                i % 4,
            )
        };
        let people: Vec<Portrait> = (0..rows * columns).map(somebody).collect();
        for (name, w) in &mut engines {
            let out = look(w, size, &people);
            let best = |p: &Portrait| {
                let near = |f: &&FoundZone| {
                    let x = (f.x + f.width / 2.0) * 1536.0 - p.x;
                    let y = (f.y + f.height / 2.0) * 1024.0 - p.y;
                    x.hypot(y) < 0.4 * height
                };
                let scores = out.faces.iter().filter(near).map(|f| f.score);
                scores.fold(0.0, f64::max)
            };
            let scores: Vec<f64> = people.iter().map(best).collect();
            let seen = scores.iter().filter(|s| **s > 0.0).count();
            println!(
                "{name} : {} visages de {height} pixels, {seen} vus, {} nets, {} en trop, \
                 {} personnes",
                people.len(),
                scores.iter().filter(|s| **s >= 0.8).count(),
                out.faces.len().saturating_sub(seen),
                out.persons.len()
            );
        }
    }
}

/// Les mêmes visages, dans des conditions de plus en plus dures.
#[test]
#[ignore = "demande les vrais modèles"]
fn detectors_compared_in_hard_conditions() {
    let size = (1536, 1024);
    type Change = fn(&mut Portrait);
    let conditions: [(&str, Change, f64, u32); 13] = [
        ("de face", |_| (), 1.0, 1),
        ("de trois quarts", |p| p.turn = 1.4, 1.0, 1),
        ("penchés de 20°", |p| p.tilt = 20.0, 1.0, 1),
        ("penchés de 45°", |p| p.tilt = 45.0, 1.0, 1),
        ("couchés", |p| p.tilt = 90.0, 1.0, 1),
        ("à l'envers", |p| p.tilt = 180.0, 1.0, 1),
        ("lunettes noires", |p| p.glasses = true, 1.0, 1),
        ("bas du visage caché", |p| p.covered = true, 1.0, 1),
        (
            "lunettes et masque",
            |p| (p.glasses, p.covered) = (true, true),
            1.0,
            1,
        ),
        ("photo sombre", |_| (), 0.3, 1),
        ("photo presque noire", |_| (), 0.1, 1),
        ("flous", |_| (), 1.0, 6),
        ("très flous", |_| (), 1.0, 12),
    ];
    let engines = [("YuNet", &YUNET[..]), ("BlazeFace", &BLAZEFACE)];
    let mut engines = engines.map(|(name, roles)| (name, engine(name, roles)));
    for height in [40.0, 100.0] {
        for (name, change, light, blur) in conditions {
            let across = 1536.0 / 6.0;
            let somebody = |i: usize| {
                let (x, y) = ((i % 6) as f64 + 0.5, (i / 6) as f64 * 2.0 + 1.0);
                let mut p = face(x * across, y * 256.0, height, i % 4);
                change(&mut p);
                p
            };
            let people: Vec<Portrait> = (0..12).map(somebody).collect();
            // Une seule personne par photo, pour que les corps ne cachent aucun visage.
            let mut line = format!("{height} pixels, {name} :");
            for (detector, w) in &mut engines {
                let (mut seen, mut clear, mut kept) = (0, 0, 0);
                for p in &people {
                    let mut rgb = scene(size, &[*p]);
                    blurred(&mut rgb, size.0 as usize, blur as usize);
                    rgb.iter_mut()
                        .for_each(|v| *v = (f64::from(*v) * light) as u8);
                    let _ = fs::remove_file(w.dir.join("photo.tpr"));
                    w.put("photo.tpr", size, &rgb);
                    let out = w.run("photo.tpr", size).unwrap();
                    let near = |f: &&FoundZone| {
                        let x = (f.x + f.width / 2.0) * 1536.0 - p.x;
                        let y = (f.y + f.height / 2.0) * 1024.0 - p.y;
                        x.hypot(y) < 0.4 * height
                    };
                    let scores = out.faces.iter().filter(near).map(|f| f.score);
                    let best = scores.fold(0.0, f64::max);
                    seen += usize::from(best > 0.0);
                    clear += usize::from(best >= 0.8);
                    // Protégée, ou photo entière gardée tant que l'utilisateur n'a rien dit.
                    let safe = out.state != CoverageState::Reliable;
                    kept += usize::from(safe || covered(&out, p, size) == 1.0);
                }
                line += &format!(" {detector} {seen} vus, {clear} nets, {kept} à l'abri ;");
            }
            println!("{line} sur 12");
        }
    }
}

/// Flou de `n` pixels de côté, dans les deux sens.
fn blurred(rgb: &mut [u8], width: usize, n: usize) {
    if n < 2 {
        return;
    }
    let height = rgb.len() / (3 * width);
    for (count, length, stride, next) in
        [(height, width, 3, 3 * width), (width, height, 3 * width, 3)]
    {
        for line in 0..count {
            for c in 0..3 {
                let at = |i: usize| line * next + i * stride + c;
                let before: Vec<u32> = (0..length).map(|i| rgb[at(i)].into()).collect();
                for i in 0..length {
                    let part = &before[i.saturating_sub(n / 2)..(i + n / 2 + 1).min(length)];
                    rgb[at(i)] = (part.iter().sum::<u32>() / part.len() as u32) as u8;
                }
            }
        }
    }
}

#[test]
#[ignore = "demande les vrais modèles"]
fn an_empty_landscape_has_nobody() {
    let mut w = engine("landscape", &ALL);
    let out = look(&mut w, (1500, 1000), &[]);
    assert_eq!(
        (out.state, out.reasons.len()),
        (CoverageState::NoneFound, 0)
    );
}

/// De vraies photos où il n'y a personne : combien sont dites incertaines pour rien ?
#[test]
#[ignore = "demande les vrais modèles"]
fn real_photos_without_anybody() {
    for (name, roles) in [("yunet", &YUNET[..]), ("blaze", &BLAZEFACE)] {
        let mut w = engine(&format!("nobody-{name}"), roles);
        let mut nobody = 0;
        let files = fs::read_dir(place("TP_AI_PHOTOS")).unwrap();
        let mut files: Vec<PathBuf> = files.map(|e| e.unwrap().path()).collect();
        files.sort();
        for (i, path) in files.iter().enumerate() {
            fs::copy(path, w.dir.join("photo.tpr")).unwrap();
            let size = Reader::open(path).unwrap().info();
            let out = w.run("photo.tpr", (size.width, size.height)).unwrap();
            let clear = out.faces.iter().filter(|f| f.score >= 0.8).count();
            println!(
                "{name}, photo {i} : {:?}, {clear} nets, {} douteux, {} personnes, {:?}, {} ms",
                out.state,
                out.faces.len() - clear,
                out.persons.len(),
                out.reasons,
                w.wall_ms
            );
            nobody += usize::from(out.state == CoverageState::NoneFound);
        }
        println!("{name} : {nobody} sur {} sans personne", files.len());
        // YuNet, qui n'est pas livré, se trompe encore plus souvent.
        assert!(name == "yunet" || nobody * 2 > files.len());
    }
}

/// Photo dessinée sans aucune zone, alors qu'il y a une tête ; ou tête hors du masque.
fn is_lost(w: &mut Worker, size: (u32, u32), rgb: &[u8], person: &Portrait) -> [bool; 2] {
    let _ = fs::remove_file(w.dir.join("photo.tpr"));
    w.put("photo.tpr", size, rgb);
    let mut out = w.run("photo.tpr", size).unwrap();
    out.shield = confirmed(&out.shield, size, &[], MIN_MARGIN).unwrap();
    let nobody = out.state == CoverageState::NoneFound;
    [nobody, !nobody && covered(&out, person, size) < 0.99]
}

/// Une tête seule : petite et mal éclairée, puis posée sur chacune des vraies photos.
#[test]
#[ignore = "demande les vrais modèles"]
fn a_single_head_is_not_lost() {
    let mut w = engine("single", &BLAZEFACE);
    let mut dice = Dice(11);
    let mut lost = [0; 2];
    let mut add = |[a, b]: [bool; 2]| {
        lost = [lost[0] + usize::from(a), lost[1] + usize::from(b)];
        a
    };
    let size = (1536, 1024);
    let mut heights = Vec::new();
    for n in 0..126 {
        let height = [10.0, 14.0, 20.0, 28.0, 40.0, 60.0, 100.0][n % 7];
        let (x, y) = (dice.between(100.0, 1400.0), dice.between(120.0, 600.0));
        let mut p = face(x, y, height, dice.below(4));
        p.clothes = dice.below(4);
        match n % 9 {
            0 => p.turn = 1.4,
            1 => p.tilt = 45.0,
            2 => p.tilt = 90.0,
            3 => p.tilt = 180.0,
            4 => p.glasses = true,
            5 => p.covered = true,
            6 => (p.glasses, p.covered) = (true, true),
            _ => p.turn = dice.between(-0.7, 0.7),
        }
        let mut rgb = scene(size, std::slice::from_ref(&p));
        let light = [1.0, 0.6, 0.2][dice.below(3)];
        for v in &mut rgb {
            *v = (f64::from(*v) * light) as u8;
        }
        if add(is_lost(&mut w, size, &rgb, &p)) {
            heights.push(height);
        }
    }
    println!("petites têtes : {lost:?} perdues ou à nu sur 126, hauteurs {heights:?}");
    // Celles-là, renversées, sombres et de 20 pixels au plus, ne sont vues par aucun modèle.
    assert!(lost[0] <= 4 && lost[1] == 0);

    let mut lost = [0; 2];
    let mut files: Vec<PathBuf> = fs::read_dir(place("TP_AI_PHOTOS"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    for n in 0..60 {
        let photo = Picture::read(&mut Reader::open(&files[n % files.len()]).unwrap()).unwrap();
        let size = photo.size();
        let (width, height) = (f64::from(size.0), f64::from(size.1));
        let tall = 18.0 * 25f64.powf(dice.between(0.0, 1.0));
        let x = dice.between(0.08, 0.92) * width;
        let y = dice.between(0.15, 0.7) * height;
        let mut p = face(x, y, tall, dice.below(4));
        (p.clothes, p.turn) = (dice.below(4), dice.between(-1.4, 1.4));
        match dice.below(8) {
            0 => p.tilt = 45.0,
            1 => p.tilt = 90.0,
            2 => p.glasses = true,
            3 => p.covered = true,
            _ => {}
        }
        let how = Feed {
            planes: false,
            bgr: false,
            signed: false,
            edge: 0,
        };
        let pixels = photo.feed(photo.whole(), size.0, size.1, how);
        let mut rgb: Vec<u8> = pixels.into_iter().map(|v| v as u8).collect();
        let (empty, full) = (scene(size, &[]), scene(size, std::slice::from_ref(&p)));
        let light = [1.0, 0.8, 0.5, 0.3][dice.below(4)];
        let drawn = empty.chunks(3).zip(full.chunks(3));
        for (out, (_, new)) in rgb.chunks_mut(3).zip(drawn).filter(|(_, (a, b))| a != b) {
            for (o, v) in out.iter_mut().zip(new) {
                *o = (f64::from(*v) * light) as u8;
            }
        }
        let [a, b] = is_lost(&mut w, size, &rgb, &p);
        lost = [lost[0] + usize::from(a), lost[1] + usize::from(b)];
    }
    println!("têtes posées sur de vraies photos : {lost:?} perdues ou à nu sur 60");
    assert_eq!(lost, [0, 0]);
}

/// Quelqu'un de dos parmi des gens de face : la photo est incertaine, et sa tête est dans les
/// zones proposées à l'utilisateur.
#[test]
#[ignore = "demande les vrais modèles"]
fn somebody_seen_from_behind_is_never_forgotten() {
    for (name, roles) in [("yunet", &YUNET[..]), ("blaze", &BLAZEFACE)] {
        let mut w = engine(&format!("behind-{name}"), roles);
        for who in 0..4 {
            let mut people = family();
            people[who].back = true;
            let mut out = look(&mut w, FAMILY, &people);
            println!(
                "{name}, de dos : le {who} ; {:?} {:?}",
                out.state, out.reasons
            );
            assert_eq!(out.state, CoverageState::Uncertain);
            let reason = "coverage.person_without_clear_face".to_owned();
            assert!(out.reasons.contains(&reason));
            // Une fois ces zones confirmées par l'utilisateur, toutes les têtes y sont.
            out.shield = confirmed(&out.shield, FAMILY, &[], MIN_MARGIN).unwrap();
            for person in people {
                assert_eq!(covered(&out, &person, FAMILY), 1.0, "peau {}", person.skin);
            }
        }
    }
}

/// Cent familles au hasard : aucune photo n'est déclarée fiable quand quelqu'un est de dos.
#[test]
#[ignore = "demande les vrais modèles"]
fn how_often_somebody_from_behind_is_forgotten() {
    let relatives = |dice: &mut Dice| {
        let mut people = family();
        for p in &mut people {
            p.x += dice.between(-40.0, 40.0);
            p.y += dice.between(-30.0, 30.0);
            p.height *= dice.between(0.85, 1.15);
        }
        people
    };
    for (name, roles) in [("yunet", &YUNET[..]), ("blaze", &BLAZEFACE)] {
        assert_eq!(mistakes(name, roles, &relatives), [0, 0]);
    }
}

/// Des groupes serrés, où les corps se cachent l'un l'autre. YOLOX en confond parfois deux :
/// quelqu'un de dos passe alors pour son voisin. C'est pourquoi un groupe reste incertain.
#[test]
#[ignore = "demande les vrais modèles"]
fn how_often_two_bodies_are_taken_for_one() {
    let packed = |dice: &mut Dice| {
        let size = 45.0 * 6f64.powf(dice.between(0.0, 1.0));
        let low = if size < 110.0 { 0.55 } else { 0.38 };
        let mut people: Vec<Portrait> = (0..2 + dice.below(5))
            .map(|_| {
                let x = dice.between(0.06, 0.94) * f64::from(FAMILY.0);
                let y = dice.between(0.17, low) * f64::from(FAMILY.1);
                face(x, y, size * dice.between(0.75, 1.25), 0)
            })
            .collect();
        // Les plus loin d'abord.
        people.sort_by(|a, b| a.height.total_cmp(&b.height));
        people
    };
    for (name, roles) in [("yunet", &YUNET[..]), ("blaze", &BLAZEFACE)] {
        assert_eq!(mistakes(name, roles, &packed)[0], 0);
    }
}

/// Sur cent photos avec quelqu'un de dos : celles déclarées fiables à tort, et les têtes hors
/// des zones proposées à l'utilisateur. Affiche aussi, tous de face, les refus pour rien.
fn mistakes(
    name: &str,
    roles: &[ModelRole],
    draw: &dyn Fn(&mut Dice) -> Vec<Portrait>,
) -> [usize; 2] {
    // Deux essais lancés ensemble ne partagent pas leur dossier.
    let test = std::thread::current().name().unwrap_or("seul").to_owned();
    let mut w = engine(&format!("{test}-{name}"), roles);
    let mut dice = Dice(1);
    let (mut behind, mut forgotten, mut heads, mut bare) = (0, 0, 0, 0);
    let (mut facing, mut useless) = (0, 0);
    for _ in 0..100 {
        let mut people = draw(&mut dice);
        for p in &mut people {
            p.turn = dice.between(-0.8, 0.8);
            (p.skin, p.clothes) = (dice.below(4), dice.below(4));
        }
        if (0..people.len()).all(|i| visible(&people, i) >= 0.95) {
            facing += 1;
            let out = look(&mut w, FAMILY, &people);
            useless += usize::from(out.state != CoverageState::Reliable);
        }
        let who = dice.below(people.len());
        people[who].back = true;
        if visible(&people, who) < 0.6 {
            continue;
        }
        behind += 1;
        let mut out = look(&mut w, FAMILY, &people);
        if out.state == CoverageState::Reliable {
            forgotten += 1;
            continue;
        }
        out.shield = confirmed(&out.shield, FAMILY, &[], MIN_MARGIN).unwrap();
        for (i, p) in people.iter().enumerate() {
            let seen = visible(&people, i) >= 0.6;
            heads += usize::from(seen);
            bare += usize::from(seen && covered(&out, p, FAMILY) < 0.99);
        }
    }
    println!(
        "{name} : quelqu'un de dos sur {behind} photos, {forgotten} fiables à tort ; {bare} têtes \
         sur {heads} hors des zones proposées ; tous de face sur {facing} photos, {useless} \
         refusées pour rien"
    );
    [forgotten, bare]
}

/// Part de la tête que personne, devant, ne cache.
fn visible(people: &[Portrait], who: usize) -> f64 {
    let points = people[who].head(FAMILY);
    let hidden = |(u, v): &&(f64, f64)| {
        let (x, y) = (u * f64::from(FAMILY.0), v * f64::from(FAMILY.1));
        people[who + 1..].iter().any(|p| {
            let (u, v) = ((x - p.x).abs() / p.height, (y - p.y) / p.height);
            p.away(x, y) < 1.0 || (u < 1.05 && (0.75..8.3).contains(&v))
        })
    };
    1.0 - points.iter().filter(hidden).count() as f64 / points.len().max(1) as f64
}

/// Des nombres au hasard, toujours les mêmes.
struct Dice(u64);

impl Dice {
    fn between(&mut self, from: f64, to: f64) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = self.0.wrapping_add(1_442_695_040_888_963_407);
        from + (to - from) * (self.0 >> 33) as f64 / f64::from(1u32 << 31)
    }

    fn below(&mut self, n: usize) -> usize {
        self.between(0.0, n as f64) as usize
    }
}

/// Une foule de seize personnes : trop pour être sûr de n'oublier personne.
#[test]
#[ignore = "demande les vrais modèles"]
fn a_crowd_is_uncertain_and_every_head_has_its_zone() {
    let size = (2400, 1600);
    let somebody = |i: usize| {
        let (column, row) = ((i % 6) as f64, (i / 6) as f64);
        let x = 220.0 + column * 390.0 + 60.0 * row;
        face(x, 260.0 + row * 420.0, 110.0 + 15.0 * row, i % 4)
    };
    let people: Vec<Portrait> = (0..16).map(somebody).collect();
    for (name, roles) in [("yunet", &YUNET[..]), ("blaze", &BLAZEFACE)] {
        let mut w = engine(&format!("crowd-{name}"), roles);
        let mut out = look(&mut w, size, &people);
        println!(
            "{name}, foule : {} visages, {} personnes, {:?}, {} ms",
            out.faces.len(),
            out.persons.len(),
            out.reasons,
            w.wall_ms
        );
        assert_eq!(out.state, CoverageState::Uncertain);
        assert!(out.reasons.contains(&"coverage.crowd".to_owned()));
        out.shield = confirmed(&out.shield, size, &[], MIN_MARGIN).unwrap();
        for person in &people {
            assert_eq!(covered(&out, person, size), 1.0);
        }
    }
}

#[test]
#[ignore = "demande les vrais modèles"]
fn every_size_of_face_is_seen() {
    let size = (4096, 2731);
    for (name, roles) in [("yunet", &YUNET[..]), ("blaze", &BLAZEFACE)] {
        let mut w = engine(&format!("sizes-{name}"), roles);
        for height in [20.0, 28.0, 40.0, 60.0, 100.0, 180.0, 350.0, 700.0, 1300.0] {
            // Posé là où quatre fenêtres se touchent, puis ailleurs.
            for (x, y) in [(2080.0, 1120.0), (1500.0, 1400.0)] {
                let person = face(x, y, height, 1);
                let out = look(&mut w, size, &[person]);
                let best = out.faces.iter().map(|f| f.score).fold(0.0, f64::max);
                let kept = covered(&out, &person, size);
                println!(
                    "{name} : visage de {height} pixels, {} trouvé(s), confiance {best:.3}, \
                     tête protégée à {:.0} %, {:?}, {} ms",
                    out.faces.len(),
                    kept * 100.0,
                    out.state,
                    w.wall_ms
                );
                assert_eq!(kept, 1.0);
            }
        }
    }
}

#[test]
#[ignore = "demande les vrais modèles"]
fn the_same_photo_gives_the_same_bytes() {
    let mut first: Option<People> = None;
    for (turn, threads) in [6, 6, 4, 1].into_iter().enumerate() {
        let mut w = Worker::new(&format!("same-{turn}"));
        let mut params = params(&ALL);
        params.threads = threads;
        w.load(params);
        for _ in 0..2 {
            let out = look(&mut w, FAMILY, &family());
            let same = first.get_or_insert_with(|| out.clone()) == &out;
            println!(
                "{threads} fils : {}",
                if same { "identique" } else { "différent" }
            );
            // Garanti avec le même nombre de fils ; constaté, sans être promis, sinon.
            assert!(same || threads != 6);
        }
    }
}

#[test]
#[ignore = "demande les vrais modèles"]
fn a_model_in_the_wrong_place_is_never_used() {
    let mut w = Worker::new("wrong");
    let mut params = params(&[FacesYunet, Persons]);
    // YuNet présenté comme un détecteur de personnes, avec sa bonne empreinte.
    let (path, sha256) = (
        params.models[0].path.clone(),
        params.models[0].sha256.clone(),
    );
    (params.models[1].path, params.models[1].sha256) = (path, sha256);
    let (runtime, models) = w.load(params);
    let states: Vec<_> = models.iter().map(|m| m.state).collect();
    assert_eq!(runtime, LoadState::Ready);
    assert_eq!(states, [LoadState::Ready, LoadState::Failed]);
    let out = look(&mut w, (800, 600), &[face(400.0, 280.0, 180.0, 0)]);
    assert_eq!(out.state, CoverageState::Uncertain);
    assert!(out.reasons.contains(&"coverage.persons_failed".to_owned()));
    // Un fichier qui n'est pas un modèle, avec l'empreinte demandée.
    let mut w = Worker::new("text");
    let mut params = load_params(
        &place("TP_AI_RUNTIME").join("onnxruntime.dll"),
        &w.dir,
        &[Persons],
    );
    fs::write(w.dir.join("model.onnx"), b"bonjour").unwrap();
    params.models[0].path = common::relative("model.onnx");
    params.models[0].sha256 = Sha256Hex(common::sha256(b"bonjour"));
    let (runtime, models) = w.load(params);
    assert_eq!(
        (runtime, models[0].state),
        (LoadState::Ready, LoadState::Failed)
    );
}

#[test]
#[ignore = "demande les vrais modèles"]
fn cancelling_a_large_photo_is_quick() {
    let mut w = engine("cancel-large", &ALL);
    let size = (4096, 2731);
    w.put("photo.tpr", size, &scene(size, &family()));
    let (request_id, run) = Worker::command("photo.tpr", "people.mask");
    w.write(&run);
    // La première nouvelle prouve que l'analyse est en route.
    assert!(matches!(w.message(), Some(AiMessage::Notification(_))));
    let asked = Instant::now();
    w.write(&AiCommand::Cancel {
        jsonrpc: JsonRpc2,
        params: CancelParams { request_id },
    });
    assert_eq!(w.answer(), Err(ErrorCode::Cancelled));
    println!("annulé en {} ms", asked.elapsed().as_millis());
    assert!(asked.elapsed() < Duration::from_secs(2));
    assert!(!w.dir.join("people.mask").exists());
}

/// Même résultat sans aucun droit : ni réseau, ni autre fichier que ceux accordés. Le nom du
/// dossier a une espace et un accent, comme chez beaucoup de gens.
#[test]
#[ignore = "demande les vrais modèles"]
fn the_isolated_engine_gives_the_same_answer() {
    let copies = folder("copies d'été");
    let dll = copies.join("onnxruntime.dll");
    fs::copy(place("TP_AI_RUNTIME").join("onnxruntime.dll"), &dll).unwrap();
    let mut files = vec![dll.clone()];
    for (_, name) in MODELS {
        let path = copies.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(place("TP_AI_MODELS").join(name), &path).unwrap();
        files.push(path);
    }
    let mut w = Worker::isolated("isolated", &files, 2 << 30);
    let mut wanted = load_params(&dll, &copies, &ALL);
    wanted.runtime.path = local(&dll);
    let started = Instant::now();
    assert_eq!(
        w.load(wanted),
        (LoadState::Ready, ready(&MODELS.map(|m| m.0)))
    );
    println!("chargement isolé : {} ms", started.elapsed().as_millis());
    let out = look(&mut w, FAMILY, &family());
    println!(
        "isolé : {:?}, {} ms, mémoire {:?} Mio",
        out.state,
        w.wall_ms,
        w.peak_memory()
    );
    drop(w);
    let mut free = engine("free", &MODELS.map(|m| m.0));
    assert_eq!(look(&mut free, FAMILY, &family()), out);
    let _ = fs::remove_dir_all(copies);
}

/// Seule la bibliothèque demandée est ouverte : ni celle de Windows, ni la carte graphique.
#[test]
#[ignore = "demande les vrais modèles"]
fn only_our_library_is_opened() {
    let mut w = engine("modules", &ALL);
    look(&mut w, FAMILY, &family());
    let opened = w.modules();
    let ours = place("TP_AI_RUNTIME").join("onnxruntime.dll");
    let ours = ours.display().to_string().to_lowercase();
    let runtimes: Vec<_> = opened
        .iter()
        .filter(|m| m.contains("onnxruntime"))
        .collect();
    assert_eq!(runtimes, [&ours]);
    for other in [
        "directml", "d3d12", "dxgi", "nvcuda", "ws2_32", "winhttp", "wininet",
    ] {
        let found: Vec<_> = opened.iter().filter(|m| m.contains(other)).collect();
        println!("{other} : {found:?}");
    }
    assert!(
        !opened
            .iter()
            .any(|m| m.contains("directml") || m.contains("d3d12"))
    );
}

/// Durées et mémoire, à recopier dans le compte rendu.
#[test]
#[ignore = "demande les vrais modèles"]
fn measures() {
    let photos = [(1024, 683), (2048, 1365), (4096, 2731)];
    for (name, roles) in [
        ("YuNet", &YUNET[..]),
        ("BlazeFace", &BLAZEFACE),
        ("les deux", &ALL),
    ] {
        let mut w = Worker::new("measures");
        let started = Instant::now();
        w.load(params(roles));
        let loading = started.elapsed().as_millis();
        for size in photos {
            let k = f64::from(size.0) / f64::from(FAMILY.0);
            let grown = |p: &Portrait| Portrait {
                x: p.x * k,
                y: p.y * k,
                height: p.height * k,
                ..*p
            };
            let people: Vec<Portrait> = family().iter().map(grown).collect();
            let mut times: Vec<u64> = (0..4)
                .map(|_| {
                    look(&mut w, size, &people);
                    w.wall_ms
                })
                .collect();
            times.remove(0);
            times.sort_unstable();
            let (used, reserved) = w.peak_memory();
            println!(
                "{name}, {} × {} : {} ms (de {} à {}) ; mémoire au plus fort {used} Mio, \
                 réservée {reserved} Mio ; chargement {loading} ms",
                size.0, size.1, times[1], times[0], times[2]
            );
        }
    }
    for role in ALL {
        println!("{role:?} {}", fingerprint(role));
    }
}
