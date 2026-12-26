//! Lots : pause, priorité, bilan, filigrane et planche-contact (docs 03 et 19).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::Path;

use common::*;
use serde_json::{Value, json};

fn photos(app: &App, room: &Path, count: u32) -> Vec<Value> {
    let paths = (1..=count).map(|n| {
        let path = room.join(format!("photos/{n}.png"));
        picture(&path, 160, 120, n);
        path
    });
    app.import(paths.collect());
    app.settle();
    app.assets()
}

fn double(app: &App, assets: &[Value]) -> (Vec<Value>, Value) {
    let plan = app.plan(assets, json!({"mode": "scale", "factor": 2}));
    let jobs = app.start(&plan.unwrap());
    let batch = app.job(&jobs[0])["batchId"].clone();
    (jobs, json!({"kind": "batch", "batchId": batch}))
}

fn all() -> Value {
    json!({"kind": "all"})
}

/// Rien ne tourne pendant que l'on prépare la file.
fn hold(app: &App, scope: &Value) {
    app.ok("queue.pause", json!({"scope": scope}));
}

fn is_over(state: &Value) -> bool {
    ["completed", "needs_review", "failed", "cancelled"].contains(&state.as_str().unwrap())
}

#[test]
fn a_paused_batch_stays_paused_after_closing_and_then_finishes() {
    let room = room("lot-pause");
    let app = open(&room);
    let assets = photos(&app, &room, 6);
    let (jobs, scope) = double(&app, &assets);
    hold(&app, &scope);
    // La photo en cours se termine ; aucune autre ne commence.
    let held: Vec<_> = jobs
        .iter()
        .filter(|j| app.wait_for(j, &["paused", "completed"])["state"] == "paused")
        .cloned()
        .collect();
    assert!(!held.is_empty(), "tout était déjà fini");
    drop(app);

    let app = open(&room);
    std::thread::sleep(std::time::Duration::from_millis(1000));
    for job in &held {
        assert_eq!(app.job(job)["state"], "paused");
    }
    let changed = app.ok("queue.resume", json!({"scope": scope}));
    assert_eq!(changed["changed"], held.len());
    for job in &jobs {
        assert_eq!(app.wait(job)["state"], "completed");
    }
    // Plus rien à suspendre : un lot fini n'est pas une erreur, un travail fini en est une.
    assert_eq!(app.ok("queue.pause", json!({"scope": scope}))["changed"], 0);
    let done = app.job(&jobs[0]);
    let one = json!({"kind": "job", "jobId": done["jobId"], "expectedVersion": done["version"]});
    let refused = app.call("queue.pause", json!({"scope": one})).unwrap_err();
    assert_eq!(refused, "errors.not_possible_now");
    let old = json!({"kind": "job", "jobId": done["jobId"], "expectedVersion": 1});
    let refused = app.call("queue.pause", json!({"scope": old})).unwrap_err();
    assert_eq!(refused, "errors.changed_meanwhile");
}

#[test]
fn a_batch_put_first_runs_before_the_others() {
    let room = room("lot-priorite");
    let app = open(&room);
    let assets = photos(&app, &room, 6);
    let (early, one) = double(&app, &assets[..3]);
    hold(&app, &one);
    for job in &early {
        app.wait_for(job, &["paused", "completed"]);
    }
    let (late, two) = double(&app, &assets[3..]);
    hold(&app, &two);
    for job in &late {
        app.wait_for(job, &["paused", "completed"]);
    }
    let left = |jobs: &[Value]| -> Vec<Value> {
        let waits = |j: &&Value| app.job(j)["state"] == "paused";
        jobs.iter().filter(waits).cloned().collect()
    };
    let (early, late) = (left(&early), left(&late));
    assert!(!early.is_empty() && !late.is_empty(), "file déjà vide");
    app.ok("queue.reprioritize", json!({"scope": two, "first": true}));
    app.ok("queue.resume", json!({"scope": all()}));
    // Au moment où le lot passé devant se termine, l'autre n'est pas fini.
    for job in &late {
        app.wait(job);
    }
    for job in &early {
        app.wait(job);
    }
    let ended = |job: &Value| {
        let events = app.screen.events.lock().unwrap();
        events
            .iter()
            .position(|e| e["body"]["payload"]["jobId"] == *job && is_over_event(&e["body"]))
            .unwrap()
    };
    let last_late = late.iter().map(ended).max().unwrap();
    let first_early = early.iter().map(ended).min().unwrap();
    assert!(last_late < first_early, "{last_late} puis {first_early}");
}

fn is_over_event(event: &Value) -> bool {
    event["payload"]["state"].is_string() && is_over(&event["payload"]["state"])
}

#[test]
fn a_report_counts_every_photo_and_is_safe_to_open() {
    let room = room("lot-bilan");
    let app = open(&room);
    // Un nom qui serait une formule dans un tableur.
    let odd = room.join("photos/=1+1.png");
    picture(&odd, 160, 120, 9);
    app.import(vec![odd]);
    let assets = photos(&app, &room, 2);
    let (jobs, scope) = double(&app, &assets);
    for job in &jobs {
        app.wait(job);
    }
    let batch = &scope["batchId"];
    let report = app.ok("batch.report", json!({"batchId": batch}));
    assert_eq!(
        (&report["total"], &report["completed"]),
        (&json!(3), &json!(3))
    );
    assert_eq!(report["pixels"], 3 * 320 * 240);
    assert_eq!(report["enhanced"], 0);

    let to = room.join("sorties");
    let save = |format: &str, language: &str| {
        let grant = app.grant(vec![to.clone()]).remove(0);
        let request = json!({"batchId": batch, "format": format, "language": language,
            "destinationGrantId": grant});
        let name = app.ok("batch.saveReport", request)["fileName"].clone();
        fs::read_to_string(to.join(name.as_str().unwrap())).unwrap()
    };
    let table = save("csv", "fr");
    assert!(table.starts_with('\u{feff}'));
    assert_eq!(table.lines().count(), 4);
    assert!(table.contains("\"'=1+1.png\";Terminée;"), "{table}");
    // Ni dossier, ni nom de session.
    assert!(
        !table.contains(":\\") && !table.contains("photos"),
        "{table}"
    );
    assert!(save("csv", "en").contains(";Done;"));
    // Rien n'est remplacé.
    save("csv", "fr");
    assert_eq!(names(&to).len(), 3);
    let whole: Value = serde_json::from_str(&save("json", "fr")).unwrap();
    assert!(!whole.to_string().contains("photos\\"), "{whole}");
    let nowhere = json!({"batchId": "00000000-0000-4000-8000-000000000001"});
    let refused = app.call("batch.report", nowhere).unwrap_err();
    assert_eq!(refused, "errors.batch_unknown");
}

fn mark(app: &App, text: &str, anchor: &str, elsewhere: bool, scale: f64) -> Value {
    let content = json!({"kind": "text", "text": text, "light": true, "bold": true});
    let spec = json!({"content": content, "anchor": anchor, "elsewhere": elsewhere,
        "scale": scale, "opacity": 1.0});
    app.ok("watermark.save", json!({"watermarkId": null, "spec": spec}))["watermarkId"].clone()
}

fn marked(id: &Value) -> Value {
    let mut r = rendition("png", Value::Null, "srgb", "none");
    r["watermarkId"] = id.clone();
    json!([r])
}

fn rgb(path: &Path) -> (u32, Vec<u8>) {
    let file = std::io::BufReader::new(fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut out = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut out).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    out.truncate(info.buffer_size());
    (info.width, out)
}

#[test]
fn a_watermark_is_written_and_never_over_somebody() {
    let (room, app, id, _) = portrait("lot-filigrane", "p.png");
    let whole = app.assets()[0].clone();
    assert_eq!(whole["assetId"], id);
    let made = app.enlarge(&whole, 2);
    let to = room.join("sorties");
    let plain = json!([rendition("png", Value::Null, "srgb", "none")]);
    app.export(std::slice::from_ref(&made), plain, &to, "rename");
    let (width, before) = rgb(&to.join(&names(&to)[0]));
    fs::remove_file(to.join(&names(&to)[0])).unwrap();

    // Dans un coin : écrit, et rien d'autre ne change.
    let corner = mark(&app, "Essai", "bottom_right", false, 0.04);
    let done = app.export(std::slice::from_ref(&made), marked(&corner), &to, "rename");
    assert_eq!(done["report"]["succeeded"], 1, "{done}");
    let (_, after) = rgb(&to.join(&names(&to)[0]));
    assert_eq!(before.len(), after.len());
    let height = before.len() as u32 / 3 / width;
    let moved: Vec<(u32, u32)> = (0..width * height)
        .filter(|i| {
            let at = *i as usize * 3;
            before[at..at + 3] != after[at..at + 3]
        })
        .map(|i| (i % width, i / width))
        .collect();
    assert!(moved.len() > 20, "{}", moved.len());
    assert!(
        moved
            .iter()
            .all(|(x, y)| *x > width / 2 && *y > height * 3 / 4)
    );

    // Sur la personne, sans autre place permise : refusé avant de commencer.
    let centre = mark(&app, "Essai", "center", false, 0.3);
    let plan = app.plan_export(std::slice::from_ref(&made), marked(&centre), &to);
    let refused = match plan {
        Err(key) => key,
        Ok(plan) => plan["items"][0]["refusedKey"].as_str().unwrap().to_owned(),
    };
    assert_eq!(refused, "export.mark_on_person");

    // Personne n'a dit s'il y a quelqu'un : la raison le dit, au lieu de proposer une autre place.
    let unsure_room = common::room("lot-filigrane-doute");
    let unsure = open(&unsure_room);
    let landscapes = photos(&unsure, &unsure_room, 2);
    let made_unsure = unsure.enlarge(&landscapes[0], 2);
    let anywhere = mark(&unsure, "Essai", "bottom_right", true, 0.04);
    let plan = unsure.plan_export(
        std::slice::from_ref(&made_unsure),
        marked(&anywhere),
        &unsure_room.join("sorties"),
    );
    let refused = match plan {
        Err(key) => key,
        Ok(plan) => plan["items"][0]["refusedKey"].as_str().unwrap().to_owned(),
    };
    assert_eq!(refused, "export.mark_people_unknown");

    // Une photo sur deux a sa réponse : l'autre est comptée, nommée en tête, et n'arrête rien.
    let sure = &landscapes[1]["assetId"];
    let answer = json!({"assetIds": [sure], "answer": "nobody", "added": []});
    assert_eq!(unsure.ok("coverage.confirm", answer)["count"], 1);
    let both = [unsure.enlarge(&landscapes[1], 2), made_unsure];
    let out = unsure_room.join("sorties");
    let plan = unsure.plan_export(&both, marked(&anywhere), &out).unwrap();
    assert_eq!((&plan["total"], &plan["refused"]), (&json!(2), &json!(1)));
    assert_eq!(plan["items"][0]["artifactId"], both[1]);
    assert_eq!(plan["items"][0]["refusedKey"], "export.mark_people_unknown");
    let done = unsure.export(&both, marked(&anywhere), &out, "rename");
    assert_eq!(done["report"]["succeeded"], 1, "{done}");
    assert_eq!(names(&out).len(), 1);

    // Retiré de la liste, il ne peut plus servir.
    app.ok("watermark.remove", json!({"watermarkId": corner}));
    let left = app.ok("watermark.list", json!({}));
    assert_eq!(left["items"].as_array().unwrap().len(), 1);
    let gone = app.plan_export(&[made], marked(&corner), &to);
    assert_eq!(gone.unwrap_err(), "errors.watermark_unknown");
}

#[test]
fn a_contact_sheet_fills_pages_and_changes_no_photo() {
    let room = room("lot-planche");
    let app = open(&room);
    let assets = photos(&app, &room, 5);
    let before: Vec<_> = (1..=5)
        .map(|n| stamp(&room.join(format!("photos/{n}.png"))))
        .collect();
    let to = room.join("sorties");
    let ids: Vec<_> = assets.iter().map(|a| a["assetId"].clone()).collect();
    let ask = |ids: &[Value], to: &Path| {
        let spec = json!({"title": "Essai", "landscape": false, "columns": 2, "rows": 2,
            "names": true});
        let grant = app.grant(vec![to.to_owned()]).remove(0);
        app.call(
            "sheet.start",
            json!({"assetIds": ids, "spec": spec, "destinationGrantId": grant}),
        )
    };
    let started = ask(&ids, &to).unwrap();
    assert_eq!(started["pages"], 2);
    let done = app.wait(&started["jobId"]);
    assert_eq!(done["state"], "completed", "{done}");
    let pages = names(&to);
    assert_eq!(pages.len(), 2, "{pages:?}");
    assert!(pages.iter().all(|p| p.ends_with(".jpg")), "{pages:?}");
    let after: Vec<_> = (1..=5)
        .map(|n| stamp(&room.join(format!("photos/{n}.png"))))
        .collect();
    assert_eq!(before, after);

    let unknown = json!("00000000-0000-4000-8000-000000000001");
    assert!(ask(&[unknown], &to).is_err());
    let own = ask(&ids, &room.join("data")).unwrap_err();
    assert_eq!(own, "errors.own_folder");
    assert_eq!(names(&to).len(), 2);
}
