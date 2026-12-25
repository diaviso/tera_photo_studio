//! Les vrais modèles, sur des gens dessinés. Leurs fichiers ne sont pas dans le projet : ces
//! essais se lancent à la main, avec `--ignored --nocapture` et deux variables.
//!
//! - `TP_AI_MODELS` : dossier des modèles, rangés comme dans `common::MODELS` ;
//! - `TP_AI_RUNTIME` : dossier d'`onnxruntime.dll`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/paint.rs"]
mod paint;

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use common::{MODELS, People, Worker, folder, load_params, local};
use paint::{Portrait, face, scene};
use tp_image_core::mask::Shade;
use tp_people::search::fingerprint;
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
        let out = look(&mut w, FAMILY, &family());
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
        assert_eq!(out.faces.len(), 4);
        for person in family() {
            assert_eq!(
                covered(&out, &person, FAMILY),
                1.0,
                "{name}, peau {}",
                person.skin
            );
        }
        assert!(out.faces.iter().all(|f| f.score >= 0.8), "{name}");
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
                    let out = look(&mut w, size, &people);
                    assert_eq!(out.faces.len(), 4);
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
