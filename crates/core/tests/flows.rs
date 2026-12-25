//! Un enchaînement lancé pour de vrai : retouche, calcul, contrôle, fichiers (F17, ADR-20).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::*;
use rusqlite::Connection;
use serde_json::{Value, json};

fn photos(app: &App, room: &Path, count: u32) -> Vec<Value> {
    let paths: Vec<PathBuf> = (1..=count)
        .map(|n| {
            let path = room.join(format!("photos/{n}.png"));
            picture(&path, 64, 48, n);
            path
        })
        .collect();
    app.import(paths);
    app.settle();
    let ids = app.assets().into_iter();
    ids.map(|a| a["assetId"].clone()).collect()
}

fn adjustments(app: &App, id: &Value) -> Value {
    app.recipe(id)["snapshot"]["adjustments"].clone()
}

fn plan(app: &App, flow: &str, ids: &[Value], to: Option<&Path>) -> Result<Value, String> {
    let grant = to.map(|to| app.grant(vec![to.to_owned()]).remove(0));
    let request = json!({"assetIds": ids, "workflow": {"workflowId": flow, "version": 1},
        "dimension": null, "upscaleOnly": true, "folderGrantId": grant});
    app.call("batch.plan", request)
}

fn files(folder: &Path, count: usize) -> Vec<String> {
    let started = Instant::now();
    loop {
        let names = fs::read_dir(folder).unwrap();
        let mut names: Vec<String> = names
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .filter(|n| !n.contains(".partial"))
            .collect();
        names.sort();
        if names.len() >= count {
            return names;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "{names:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_flow_dresses_checks_and_writes_then_everything_is_undone() {
    let room = room("enchainement");
    let app = open(&room);
    let out = room.join("sorties");
    fs::create_dir_all(&out).unwrap();
    let ids = photos(&app, &room, 2);
    let originals = |n: u32| fs::read(room.join(format!("photos/{n}.png"))).unwrap();
    let kept = [originals(1), originals(2)];

    // Sans dossier, rien n'est promis ; un enchaînement inconnu n'existe pas.
    assert!(plan(&app, "jamais-vu", &ids, Some(&out)).is_err());

    // Le plan ne touche à rien.
    let made = plan(&app, "institutional-photography", &ids, Some(&out)).unwrap();
    assert_eq!(made["jobCount"], 2);
    assert_eq!(adjustments(&app, &ids[0]), json!({}));

    let request = json!({"planId": made["planId"], "planHash": made["planHash"], "consentIds": []});
    let batch = app.ok("batch.start", request.clone());
    for job in batch["jobIds"].as_array().unwrap() {
        assert_eq!(app.wait(job)["state"], "completed");
    }
    // Chaque photo a sa retouche, et ses deux fichiers.
    assert_ne!(adjustments(&app, &ids[1]), json!({}));
    let names = files(&out, 4);
    for n in ["1_64x48.jpg", "1_64x48.tif", "2_64x48.jpg", "2_64x48.tif"] {
        assert!(names.iter().any(|f| f == n), "{n} dans {names:?}");
    }
    // Un double clic ne refait rien.
    assert_eq!(app.ok("batch.start", request)["jobIds"], batch["jobIds"]);
    app.settle();
    assert_eq!(files(&out, 4).len(), 4);
    app.ok("library.undo", json!({"changeId": batch["changeId"]}));
    assert_eq!(adjustments(&app, &ids[0]), json!({}));
    assert_eq!(kept, [originals(1), originals(2)]);
}

#[test]
fn a_photo_edited_after_the_plan_stops_the_flow() {
    let room = room("enchainement-perime");
    let app = open(&room);
    let out = room.join("sorties");
    fs::create_dir_all(&out).unwrap();
    let ids = photos(&app, &room, 2);
    let made = plan(&app, "institutional-photography", &ids, Some(&out)).unwrap();
    app.try_edit(&ids[1], json!({"contrast": 1.0})).unwrap();
    let request = json!({"planId": made["planId"], "planHash": made["planHash"], "consentIds": []});
    let refused = app.call("batch.start", request).unwrap_err();
    assert!(refused.contains("errors.changed_meanwhile"), "{refused}");
    // Ni l'une ni l'autre n'a changé.
    assert_eq!(adjustments(&app, &ids[0]), json!({}));
    assert_eq!(adjustments(&app, &ids[1]), json!({"contrast": 1.0}));
}

#[test]
fn a_lost_folder_is_a_failure_that_can_be_tried_again() {
    let room = room("enchainement-dossier");
    let app = open(&room);
    let out = room.join("sorties");
    fs::create_dir_all(&out).unwrap();
    let ids = photos(&app, &room, 1);
    let made = plan(&app, "identity-lock", &ids, Some(&out)).unwrap();
    fs::remove_dir(&out).unwrap();
    let job = app.start(&made).remove(0);
    let started = Instant::now();
    let state = |job: &Value| app.ok("queue.get", json!({"jobId": job}));
    while state(&job)["state"] != "failed" {
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "{}",
            state(&job)
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    fs::create_dir_all(&out).unwrap();
    let now = state(&job);
    app.ok(
        "queue.retry",
        json!({"jobId": job, "expectedVersion": now["version"]}),
    );
    assert_eq!(files(&out, 1), ["1_64x48.jpg"]);
}

/// L'application s'arrête entre « terminé » et le départ des fichiers : ils partent à la
/// réouverture, une seule fois, sans recalculer la photo.
#[test]
fn files_not_sent_before_a_crash_leave_at_the_next_start() {
    let room = room("enchainement-coupure");
    let app = open(&room);
    let out = room.join("sorties");
    fs::create_dir_all(&out).unwrap();
    let ids = photos(&app, &room, 1);
    let made = plan(&app, "identity-lock", &ids, Some(&out)).unwrap();
    let job = app.start(&made).remove(0);
    assert_eq!(app.wait(&job)["state"], "completed");
    files(&out, 1);
    app.settle();
    drop(app);

    let catalog = Connection::open(room.join("data/catalog/catalog.sqlite")).unwrap();
    let forget = "UPDATE exports SET guard_id = NULL;
                  DELETE FROM guards WHERE export_id IS NOT NULL;
                  DELETE FROM exports;
                  DELETE FROM jobs WHERE kind = 'export';
                  UPDATE jobs SET body = json_set(body, '$.sent', NULL) WHERE kind = 'develop';";
    catalog.execute_batch(forget).unwrap();
    drop(catalog);
    fs::remove_file(out.join("1_64x48.jpg")).unwrap();

    let app = open(&room);
    assert_eq!(files(&out, 1), ["1_64x48.jpg"]);
    app.settle();
    drop(app);
    let app = open(&room);
    app.settle();
    assert_eq!(files(&out, 1).len(), 1);
}

/// Un essai calcule et contrôle ses photos, et n'écrit aucun fichier.
#[test]
fn a_sample_writes_no_file() {
    let room = room("enchainement-essai");
    let app = open(&room);
    let ids = photos(&app, &room, 2);
    let made = plan(&app, "identity-lock", &ids, None).unwrap();
    for job in app.start(&made) {
        let job = app.wait(&job);
        assert_eq!(job["state"], "completed");
        assert!(job["artifact"].is_object(), "{job}");
    }
    app.settle();
    let db = Connection::open(room.join("data/catalog/catalog.sqlite")).unwrap();
    let sent = db.query_row("SELECT count(*) FROM exports", [], |r| r.get(0));
    assert_eq!(sent, Ok(0));
}
