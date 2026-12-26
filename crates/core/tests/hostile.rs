//! Un moteur remplacé, ou piégé par une photo, ne fait rien sortir de faux et ne touche à
//! rien (T08 ; doc 05, I04 et I10).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use common::*;
use rusqlite::Connection;
use serde_json::{Value, json};
use tp_core::{Config, Shipped};

/// Moteur hostile, construit pour cet essai et jamais livré.
fn hostile() -> (PathBuf, String) {
    let built = Command::new(env!("CARGO"))
        .args(["build", "--quiet", "-p", "tp-image-worker"])
        .args(["--example", "hostile"])
        .current_dir(root())
        .status()
        .unwrap();
    assert!(built.success());
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap();
    let path = target.join("debug/examples/hostile.exe");
    let sha = sha(&path);
    (path, sha)
}

/// Ordres donnés au moteur : chaque mensonge a sa largeur d'image.
struct Orders {
    file: PathBuf,
    text: String,
    width: u32,
}

impl Orders {
    fn add(&mut self, file: &str, lie: &str, more: &str) -> u32 {
        self.width += 8;
        self.text += &format!("{} {file} {lie} {more}\n", self.width);
        fs::write(&self.file, &self.text).unwrap();
        self.width
    }
}

fn png() -> Value {
    json!([rendition("png", Value::Null, "srgb", "none")])
}

/// Lance ces agrandissements ensemble, et attend la fin de chacun.
fn enlarge_all(app: &App, asset: &Value, widths: &[u32]) -> Vec<Value> {
    let start = |w: &u32| {
        let size = json!({"mode": "long_edge", "pixels": w});
        let plan = app.plan(std::slice::from_ref(asset), size).unwrap();
        app.start(&plan).remove(0)
    };
    let jobs: Vec<Value> = widths.iter().map(start).collect();
    jobs.iter().map(|j| app.wait(j)).collect()
}

/// Fichiers du dossier de l'utilisateur, avec leur empreinte et leur date.
fn state(folder: &Path) -> BTreeMap<String, (String, String)> {
    let one = |n: String| {
        let path = folder.join(&n);
        let state = (sha(&path), format!("{:?}", stamp(&path)));
        (n, state)
    };
    names(folder).into_iter().map(one).collect()
}

#[test]
fn a_hostile_engine_gets_nothing_false_out() {
    let room = room("hostile");
    let photo = room.join("photos/portrait.png");
    fs::copy(fixture("protection/scene.png"), &photo).unwrap();
    let before = state(&room.join("photos"));
    let (worker, worker_sha256) = hostile();
    let config = Config {
        worker: Shipped {
            path: worker,
            sha256: worker_sha256.clone(),
        },
        raw: None,
        heic: None,
        ..config(&room)
    };
    let app = try_open(config).unwrap();
    app.import(vec![photo.clone()]);
    app.settle();
    let asset = app.assets().remove(0);
    let work = room.join("data/work");
    let out = room.join("sorties");
    let mut orders = Orders {
        file: work.join("hostile.txt"),
        text: String::new(),
        width: 600,
    };

    // Un résultat changé, même de la plus petite valeur, ou une réponse mensongère.
    let lies = [
        ("pixel", "GUARD_REJECTED"),
        ("visage", "GUARD_REJECTED"),
        ("peau", "GUARD_REJECTED"),
        ("rognée", "INTERNAL"),
        ("taille", "INTERNAL"),
        ("empreinte", "INTERNAL"),
        ("chemin", "INTERNAL"),
        ("absent", "INTERNAL"),
        ("autre-réponse", "INTERNAL"),
        ("autre-demande", "INTERNAL"),
        ("bavardage", "INTERNAL"),
    ];
    let widths = lies.map(|(lie, _)| orders.add("master.tpr", lie, ""));
    for ((lie, code), job) in lies.iter().zip(enlarge_all(&app, &asset, &widths)) {
        assert_eq!(
            (&job["state"], &job["errorCode"], &job["artifact"]),
            (&json!("failed"), &json!(code), &Value::Null),
            "{lie}"
        );
    }
    let db = Connection::open(room.join("data/catalog/catalog.sqlite")).unwrap();
    db.busy_timeout(Duration::from_secs(5)).unwrap();
    let count = |table: &str| -> u32 {
        let sql = format!("SELECT count(*) FROM {table}");
        db.query_row(&sql, [], |r| r.get(0)).unwrap()
    };
    // Un candidat refusé ne laisse ni résultat, ni contrôle, ni rapport de provenance.
    assert_eq!(count("artifacts WHERE kind = 'master'"), 0);
    assert_eq!(count("guards"), 0);
    let mut q = db
        .prepare("SELECT json_extract(body, '$.artifact') FROM jobs WHERE state = 'failed'")
        .unwrap();
    let rejected = q.query_map([], |r| r.get::<_, String>(0)).unwrap();
    let rejected: Vec<String> = rejected.map(Result::unwrap).collect();
    assert_eq!(rejected.len(), lies.len());
    for id in rejected {
        let request = json!({"artifactId": id, "exportId": null});
        let refused = app.call("provenance.get", request).unwrap_err();
        assert_eq!(refused, "errors.result_unknown");
    }

    // Il s'en prend à l'original et au catalogue : Windows le lui interdit.
    let targets = [&photo, &room.join("data/catalog/catalog.sqlite")];
    let widths = targets.map(|t| orders.add("master.tpr", "attaque", t.to_str().unwrap()));
    for job in enlarge_all(&app, &asset, &widths) {
        assert_eq!(job["state"], "completed", "{job}");
    }
    let log = || fs::read_to_string(work.join("hostile.log")).unwrap();
    assert_eq!(log().matches(": refusé").count(), 10, "{}", log());
    assert!(!log().contains("réussi"), "{}", log());

    // Un résultat honnête, changé après son contrôle : il ne sort plus.
    let later = orders.add("master.tpr", "plus-tard", "");
    let job = enlarge_all(&app, &asset, &[later]).remove(0);
    assert_eq!(job["state"], "completed", "{job}");
    let started = Instant::now();
    while !log().contains("changé après coup") {
        assert!(started.elapsed() < Duration::from_secs(30), "{}", log());
        std::thread::sleep(Duration::from_millis(20));
    }
    let export = |result: &Value| {
        let plan = app
            .plan_export(std::slice::from_ref(result), png(), &out)
            .unwrap();
        let start = json!({"planId": plan["planId"], "planHash": plan["planHash"],
            "collision": "rename"});
        app.wait(&app.ok("export.start", start)["jobId"])
    };
    let refused = export(&job["artifact"]["artifactId"]);
    assert_eq!(
        (&refused["state"], &refused["errorCode"]),
        (&json!("failed"), &json!("INTERNAL"))
    );

    // Un fichier d'export faux, un moteur qui jure ensuite qu'il est juste, et des pixels
    // justes sous une étiquette fausse : un visage retourné, d'autres couleurs, un lieu.
    let lies = [
        ("pixel", "GUARD_REJECTED"),
        ("deux-fois", "GUARD_REJECTED"),
        ("format", "GUARD_REJECTED"),
        ("sens", "GUARD_REJECTED"),
        ("profil", "GUARD_REJECTED"),
        ("position", "GUARD_REJECTED"),
        ("absent", "INTERNAL"),
        ("autre-réponse", "INTERNAL"),
    ];
    let widths = lies.map(|(lie, _)| orders.add("out.png", lie, ""));
    let honest = orders.width + 8;
    let mut results = enlarge_all(&app, &asset, &[&widths[..], &[honest]].concat());
    let honest = results.pop().unwrap()["artifact"]["artifactId"].clone();
    for ((lie, code), job) in lies.iter().zip(&results) {
        assert_eq!(job["state"], "completed", "{job}");
        let refused = export(&job["artifact"]["artifactId"]);
        assert_eq!(
            (&refused["state"], &refused["errorCode"]),
            (&json!("failed"), &json!(code)),
            "{lie}"
        );
    }
    assert!(names(&out).is_empty(), "{:?}", names(&out));

    // Le même moteur, honnête, travaille normalement ; son empreinte est dans le rapport.
    assert_eq!(export(&honest)["state"], "completed");
    assert_eq!(names(&out).len(), 1);
    let report = app.ok(
        "provenance.get",
        json!({"artifactId": honest, "exportId": null}),
    );
    assert_eq!(report["engine"]["sha256"], worker_sha256);

    assert_eq!(state(&room.join("photos")), before, "l'original a changé");
}
