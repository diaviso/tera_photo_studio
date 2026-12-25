//! Le vrai programme, sans aucun modèle : il doute, il refuse, mais il répond toujours.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;

use common::{MODELS, Worker, load_params, sha256};
use tp_image_core::raster::{Info, Space, Writer};
use tp_protocol::ai_worker::*;
use tp_protocol::common::*;
use tp_protocol::worker::*;

const SIZE: (u32, u32) = (640, 480);

fn grey((width, height): (u32, u32)) -> Vec<u8> {
    vec![120; (width * height * 3) as usize]
}

const UNAVAILABLE: [&str; 2] = ["coverage.faces_unavailable", "coverage.persons_unavailable"];
const FAILED: [&str; 2] = ["coverage.faces_failed", "coverage.persons_failed"];

#[test]
fn says_hello_and_checks_itself() {
    let mut w = Worker::new("hello");
    let (jsonrpc, id) = (JsonRpc2, RequestId::random());
    w.write(&AiCommand::Hello {
        jsonrpc,
        id,
        params: HelloParams {
            protocol_version: ProtocolV1,
            build_hash: Sha256Hex("0".repeat(64)),
        },
    });
    let Ok(AiResult::Hello {
        build_hash,
        operations,
        ..
    }) = w.answer()
    else {
        panic!("pas de présentation");
    };
    let known = [AiOperationName::PeopleDetect, AiOperationName::ImageEnlarge];
    assert_eq!(operations, known);
    let program = fs::read(common::PROGRAM).unwrap();
    assert_eq!(build_hash.0, sha256(&program));
    w.write(&AiCommand::SelfTest {
        jsonrpc,
        id,
        params: Empty {},
    });
    let passed = AiResult::SelfTest {
        passed: true,
        failed_checks: Vec::new(),
    };
    assert_eq!(w.answer(), Ok(passed));
    assert!(w.shut_down());
}

#[test]
fn without_models_every_photo_stays_protected() {
    let mut w = Worker::new("empty");
    w.put("photo.tpr", SIZE, &grey(SIZE));
    let out = w.run("photo.tpr", SIZE).unwrap();
    assert_eq!(out.state, CoverageState::Uncertain);
    assert_eq!(out.reasons, UNAVAILABLE);
    assert!(out.models.is_empty() && out.faces.is_empty() && out.persons.is_empty());
    assert!(!out.shield.is_complete());
    // L'étape finale a été annoncée, ou l'analyse a duré moins d'un dixième de seconde.
    assert!(w.progress.iter().all(|p| p.done <= p.total));
    assert!(w.shut_down());
}

#[test]
fn missing_foreign_and_broken_files_are_told_apart() {
    const OTHER: &[u8] = b"pas le bon fichier";
    let roles = MODELS.map(|m| m.0);
    let tried = |name: &str, change: &dyn Fn(&mut LoadParams), present: bool, state| {
        let mut w = Worker::new(name);
        if present {
            for file in MODELS.map(|m| m.1).into_iter().chain(["onnxruntime.dll"]) {
                let path = w.dir.join(file);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, OTHER).unwrap();
            }
        }
        let mut params = load_params(&w.dir.join("onnxruntime.dll"), &w.dir, &roles);
        change(&mut params);
        let models = roles.map(|role| ModelStatus { role, state });
        assert_eq!(w.load(params), (state, models.to_vec()), "{name}");
        w.put("photo.tpr", SIZE, &grey(SIZE));
        let out = w.run("photo.tpr", SIZE).unwrap();
        assert_eq!(out.state, CoverageState::Uncertain);
        let failed = state == LoadState::Failed;
        assert_eq!(out.reasons, if failed { FAILED } else { UNAVAILABLE });
        assert_eq!(out.models, models);
        assert!(w.shut_down());
    };
    tried("missing", &|_| (), false, LoadState::Missing);
    // Des fichiers étrangers sous les bons noms : jamais ouverts comme programme ou modèle.
    tried("foreign", &|_| (), true, LoadState::Refused);
    // Le cœur demande ces faux fichiers : la bibliothèque est ouverte, en vain.
    let broken = |p: &mut LoadParams| {
        let other = Sha256Hex(sha256(OTHER));
        p.runtime.sha256 = other.clone();
        p.models.iter_mut().for_each(|m| m.sha256 = other.clone());
    };
    tried("broken", &broken, true, LoadState::Failed);
}

#[test]
fn hostile_photos_are_refused_and_the_engine_goes_on() {
    let mut w = Worker::new("hostile");
    w.put("good.tpr", SIZE, &grey(SIZE));
    let good = fs::read(w.dir.join("good.tpr")).unwrap();
    let file = |name: &str, bytes: &[u8]| fs::write(w.dir.join(name), bytes).unwrap();
    file("empty.tpr", b"");
    file("text.tpr", b"bonjour");
    file("short.tpr", &good[..good.len() - 4]);
    file("long.tpr", &[&good[..], &[0; 4]].concat());
    for (at, value) in [
        (8, 9u32),
        (12, 0),
        (12, 5000),
        (16, u32::MAX),
        (20, 1),
        (24, 7),
    ] {
        let mut bad = good.clone();
        bad[at..at + 4].copy_from_slice(&value.to_le_bytes());
        file(&format!("header-{at}-{value}.tpr"), &bad);
    }
    let info = Info::new(4097, 2, 3, Space::LinearSrgb).unwrap();
    let mut large = Writer::create(&w.dir.join("large.tpr"), info).unwrap();
    large.write(&vec![0.5; 4097 * 2 * 3]).unwrap();
    large.finish().unwrap();
    for entry in fs::read_dir(&w.dir).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if name != "good.tpr" {
            assert_eq!(w.run(&name, SIZE), Err(ErrorCode::InvalidInput), "{name}");
            assert!(
                !w.dir.join("people.mask").exists(),
                "{name} : reste un fichier"
            );
        }
    }
    assert_eq!(w.run("absent.tpr", SIZE), Err(ErrorCode::NotFound));

    // Des valeurs insensées sont des pixels comme les autres.
    let info = Info::new(SIZE.0, SIZE.1, 4, Space::LinearSrgb).unwrap();
    let strange = [f32::NAN, f32::INFINITY, -f32::INFINITY, 1e30];
    let samples: Vec<f32> = strange
        .into_iter()
        .cycle()
        .take(info.row_len() * 480)
        .collect();
    let mut file = Writer::create(&w.dir.join("strange.tpr"), info).unwrap();
    file.write(&samples).unwrap();
    file.finish().unwrap();
    for name in ["strange.tpr", "good.tpr"] {
        assert_eq!(w.run(name, SIZE).unwrap().state, CoverageState::Uncertain);
    }
}

#[test]
fn an_existing_file_is_never_replaced() {
    let mut w = Worker::new("existing");
    w.put("photo.tpr", SIZE, &grey(SIZE));
    fs::write(w.dir.join("mine.txt"), b"important").unwrap();
    w.write(&Worker::command("photo.tpr", "mine.txt").1);
    assert_eq!(w.answer(), Err(ErrorCode::InvalidInput));
    assert_eq!(fs::read(w.dir.join("mine.txt")).unwrap(), b"important");
    // Un dossier absent : l'erreur est rendue, rien n'est créé.
    w.write(&Worker::command("photo.tpr", "absent/people.mask").1);
    assert_eq!(w.answer(), Err(ErrorCode::NotFound));
    assert!(!w.dir.join("absent").exists());
}

#[test]
fn a_cancelled_or_late_photo_leaves_nothing() {
    let mut w = Worker::new("cancel");
    w.put("photo.tpr", SIZE, &grey(SIZE));
    let (request_id, run) = Worker::command("photo.tpr", "people.mask");
    w.write(&AiCommand::Cancel {
        jsonrpc: JsonRpc2,
        params: CancelParams { request_id },
    });
    w.write(&run);
    assert_eq!(w.answer(), Err(ErrorCode::Cancelled));
    assert!(!w.dir.join("people.mask").exists());
    // La même demande, refaite, aboutit : une annulation ne sert qu'une fois.
    w.write(&run);
    assert!(matches!(w.answer(), Ok(AiResult::People { .. })));
}

#[test]
fn models_are_loaded_only_once() {
    let mut w = Worker::new("twice");
    let missing = w.dir.join("onnxruntime.dll");
    let params = load_params(&missing, &w.dir, &[ModelRole::Persons]);
    let command = |params| AiCommand::Load {
        jsonrpc: JsonRpc2,
        id: RequestId::random(),
        params: Box::new(params),
    };
    w.write(&command(params.clone()));
    assert!(matches!(w.answer(), Ok(AiResult::Loaded { .. })));
    w.write(&command(params));
    assert_eq!(w.answer(), Err(ErrorCode::InvalidInput));
}

#[test]
fn a_heart_that_speaks_badly_is_not_ours() {
    let good = serde_json::to_string(&Worker::command("photo.tpr", "people.mask").1).unwrap();
    for bad in [
        "bonjour".to_owned(),
        "{}".to_owned(),
        good.replace("\"margin\":0.12", "\"margin\":0.05"),
        good.replace("people.mask", "../people.mask"),
        good.replace("people.mask", "photo.tpr"),
        good.replace("people.detect", "people.identify"),
    ] {
        assert_ne!(bad, good);
        let mut w = Worker::new("badly");
        w.put("photo.tpr", SIZE, &grey(SIZE));
        w.write_line(&bad);
        assert!(w.ends(), "{bad}");
        assert_eq!(fs::read_dir(&w.dir).unwrap().count(), 1);
    }
}
