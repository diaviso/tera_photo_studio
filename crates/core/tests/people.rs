//! La recherche des personnes, avec le vrai moteur d'analyse et ses vrais modèles, sur des gens
//! dessinés. Sans les fichiers de `scripts/modeles.ps1`, ces essais ne s'exécutent pas et le
//! disent.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "../../../workers/ai_worker/tests/common/paint.rs"]
#[allow(dead_code)]
mod paint;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use common::*;
use paint::{Portrait, face, scene};
use serde_json::{Value, json};
use tp_core::{Config, Detector, Shipped, shipped_models};

const SIZE: (u32, u32) = (1600, 1066);

/// Le moteur d'analyse construit ici, et les fichiers de cet ordinateur.
fn detector() -> Option<Detector> {
    static BUILT: OnceLock<Shipped> = OnceLock::new();
    let folder = root().join(".local/modeles");
    let runtime = folder.join("onnxruntime.dll");
    let present = |(_, name): &(_, String)| folder.join(name).is_file();
    if !runtime.is_file() || !shipped_models().iter().all(present) {
        println!("modèles absents (scripts/modeles.ps1) : essai non exécuté");
        return None;
    }
    let program = BUILT.get_or_init(|| {
        let built = Command::new(env!("CARGO"))
            .args(["build", "--quiet", "-p", "tp-ai-worker"])
            .current_dir(root())
            .status()
            .unwrap();
        assert!(built.success());
        let target = Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap();
        let path = target.join("debug/tp-ai-engine.exe");
        Shipped {
            sha256: sha(&path),
            path,
        }
    });
    Some(Detector {
        program: program.clone(),
        runtime: Shipped {
            sha256: sha(&runtime),
            path: runtime,
        },
        libraries: Vec::new(),
        folder,
        models: shipped_models(),
    })
}

fn with(room: &Path, detector: &Detector) -> Config {
    Config {
        detector: Some(detector.clone()),
        ..config(room)
    }
}

fn draw(path: &Path, size: (u32, u32), people: &[Portrait]) {
    let file = fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(file, size.0, size.1);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&scene(size, people)).unwrap();
}

fn couple() -> [Portrait; 2] {
    [face(480.0, 380.0, 190.0, 0), face(1050.0, 400.0, 180.0, 3)]
}

impl App {
    fn searches(&self) -> Vec<Value> {
        let jobs = self.jobs().into_iter();
        jobs.filter(|j| j["kind"] == "people").collect()
    }

    /// Attend que toutes les photos aient été regardées.
    fn searched(&self) {
        let limit = Instant::now() + Duration::from_secs(60);
        loop {
            let request = json!({"assetIds": self.ids()});
            let items = self.ok("coverage.get", request)["items"].take();
            let left = items.as_array().unwrap().iter();
            if left.filter(|i| i["searched"] == false).count() == 0 {
                return;
            }
            assert!(Instant::now() < limit, "{items}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn ids(&self) -> Vec<Value> {
        let assets = self.assets().into_iter();
        assets.map(|a| a["assetId"].clone()).collect()
    }

    fn coverage(&self, id: &Value) -> Value {
        self.ok("coverage.get", json!({"assetIds": [id]}))["items"][0].take()
    }

    fn named(&self, name: &str) -> Value {
        let assets = self.assets().into_iter();
        let mut found = assets.filter(|a| a["fileName"].as_str().unwrap().starts_with(name));
        found.next().unwrap()["assetId"].clone()
    }
}

#[test]
fn imported_photos_are_searched_and_only_the_background_opens() {
    let Some(detector) = detector() else { return };
    let room = room("personnes");
    draw(&room.join("photos/famille.png"), SIZE, &couple()[..1]);
    draw(&room.join("photos/deux.png"), SIZE, &couple());
    draw(&room.join("photos/salon.png"), SIZE, &[]);
    let before: Vec<_> = names(&room.join("photos"))
        .iter()
        .map(|n| stamp(&room.join("photos").join(n)))
        .collect();
    let app = try_open(with(&room, &detector)).unwrap();
    app.import(vec![room.join("photos")]);
    app.searched();

    // Une personne seule : fiable, le décor s'ouvre, les têtes gardent leurs bornes.
    let family = app.named("famille");
    let seen = app.coverage(&family);
    assert_eq!(
        (&seen["state"], &seen["reasonKeys"]),
        (&json!("RELIABLE"), &json!([]))
    );
    let limits = app.recipe(&family)["limits"].clone();
    assert_eq!(limits["zone"], "people");
    let map = app.ok("coverage.zones", json!({"assetId": family}))["map"].take();
    assert_eq!((&map["width"], &map["height"]), (&json!(512), &json!(341)));

    // Dès deux personnes, l'utilisateur vérifie : tout reste fermé.
    let two = app.named("deux");
    assert_eq!(app.coverage(&two)["state"], "UNCERTAIN");
    assert_eq!(app.recipe(&two)["limits"]["zone"], "whole");

    // La pièce vide : rien trouvé n'est pas la preuve qu'il n'y a personne (ADR-12).
    let empty = app.named("salon");
    assert_eq!(app.coverage(&empty)["state"], "NONE_FOUND");
    assert_eq!(app.recipe(&empty)["limits"]["zone"], "whole");
    let map = app.ok("coverage.zones", json!({"assetId": empty}))["map"].take();
    assert_eq!(map, Value::Null);

    // Une seule recherche pour les trois photos ; rien d'écrit à côté des originaux.
    app.settle();
    let jobs = app.searches();
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    assert_eq!(jobs[0]["state"], "completed");
    let after: Vec<_> = names(&room.join("photos"))
        .iter()
        .map(|n| stamp(&room.join("photos").join(n)))
        .collect();
    assert_eq!(before, after);
    // Ni copie de la photo ni visage ne restent dans le dossier de travail.
    let left = fs::read_dir(room.join("data/work/jobs")).unwrap().count();
    assert_eq!(left, 0);

    // Une photo déjà regardée ne l'est pas deux fois.
    drop(app);
    let app = try_open(with(&room, &detector)).unwrap();
    app.settle();
    assert_eq!(app.searches().len(), 1);
    // Sauf si l'utilisateur le demande.
    let asked = app.ok("coverage.search", json!({"assetIds": [family]}));
    assert_eq!(app.wait(&asked["jobId"])["state"], "completed");
    assert_eq!(app.coverage(&family)["state"], "RELIABLE");

    // « Il n'y a personne », refusé puis confirmé : plus de zone à l'écran non plus.
    let zones = || app.ok("coverage.zones", json!({"assetId": family}))["map"].take();
    assert_eq!(app.nobody(&family, true)["count"], 0);
    assert_ne!(zones(), Value::Null);
    app.screen.answers.lock().unwrap().push(true);
    assert_eq!(app.nobody(&family, true)["count"], 1);
    assert_eq!(zones(), Value::Null);
    app.nobody(&family, false);
    assert_ne!(zones(), Value::Null);
}

#[test]
fn a_missing_or_damaged_file_leaves_every_photo_protected() {
    let Some(good) = detector() else { return };
    let copy = |room: &Path| {
        let folder = room.join("modeles");
        fs::create_dir_all(&folder).unwrap();
        for (_, name) in shipped_models() {
            fs::copy(good.folder.join(&name), folder.join(&name)).unwrap();
        }
        folder
    };
    let last = |folder: &Path| -> PathBuf { folder.join(&shipped_models()[0].1) };
    for case in ["absent", "changé", "programme"] {
        let room = room(&format!("moteur-{case}"));
        draw(&room.join("photos/famille.png"), SIZE, &couple()[..1]);
        let mut broken = good.clone();
        broken.folder = copy(&room);
        match case {
            "absent" => fs::remove_file(last(&broken.folder)).unwrap(),
            "changé" => {
                let file = last(&broken.folder);
                let mut bytes = fs::read(&file).unwrap();
                let middle = bytes.len() / 2;
                bytes[middle] ^= 1;
                fs::write(&file, bytes).unwrap();
            }
            _ => broken.program.sha256 = "0".repeat(64),
        }
        let app = try_open(with(&room, &broken)).unwrap();
        app.import(vec![room.join("photos")]);
        // La recherche suit l'import : elle peut n'être pas encore inscrite.
        let limit = Instant::now() + Duration::from_secs(60);
        while app.searches().is_empty() {
            assert!(Instant::now() < limit, "{case} : recherche jamais lancée");
            std::thread::sleep(Duration::from_millis(10));
        }
        let job = app.wait(&app.searches().remove(0)["jobId"]);
        app.settle();
        let id = app.named("famille");
        assert_eq!(app.coverage(&id)["searched"], false, "{case}");
        assert_eq!(app.recipe(&id)["limits"]["zone"], "whole");
        assert_eq!(
            (&job["state"], &job["errorCode"]),
            (&json!("failed"), &json!("MODEL_UNAVAILABLE")),
            "{case}"
        );
        // Le fichier revenu, la recherche reprend d'elle-même à l'ouverture suivante.
        drop(app);
        let app = try_open(with(&room, &good)).unwrap();
        app.searched();
        assert_eq!(app.coverage(&id)["state"], "RELIABLE", "{case}");
    }
}

#[test]
fn a_search_cut_short_starts_again_where_it_was() {
    let Some(detector) = detector() else { return };
    let room = room("coupure-recherche");
    for n in 0..6 {
        let who = face(400.0 + 100.0 * f64::from(n), 400.0, 170.0, n as usize % 4);
        draw(&room.join(format!("photos/{n}.png")), SIZE, &[who]);
    }
    let app = try_open(with(&room, &detector)).unwrap();
    app.import(vec![room.join("photos")]);
    let ids = app.ids();
    let looked = |app: &App| {
        let items = app.ok("coverage.get", json!({"assetIds": ids}))["items"].take();
        let items = items.as_array().unwrap().iter();
        items.filter(|i| i["searched"] == true).count()
    };
    let limit = Instant::now() + Duration::from_secs(60);
    while looked(&app) < 2 {
        assert!(Instant::now() < limit);
        std::thread::sleep(Duration::from_millis(5));
    }
    // L'application se ferme en pleine recherche.
    app.core.stop();
    drop(app);
    let app = try_open(with(&room, &detector)).unwrap();
    assert!((2..6).contains(&looked(&app)));
    app.searched();
    for id in &ids {
        assert_eq!(app.coverage(id)["state"], "RELIABLE");
    }
}
