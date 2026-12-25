//! Provenance d'un résultat : ce qu'elle dit, ce qu'elle tait, où elle s'écrit (T23 ; doc 05).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use rusqlite::Connection;
use serde_json::{Value, json};
use tp_protocol::decode;
use tp_protocol::provenance::ProvenanceReport;

const REPORT: &str = ".provenance.json";

fn plan(app: &App, result: &Value, to: &Path, report: bool) -> Value {
    let grant = app.grant(vec![to.to_owned()]).remove(0);
    let png = rendition("png", Value::Null, "srgb", "none");
    let request = json!({"artifactIds": [result], "renditions": [png],
        "destinationGrantId": grant, "nameTemplate": "{stem}_{width}x{height}",
        "provenance": report});
    app.ok("export.plan", request)
}

/// Exporte, avec ou sans rapport, et rend le travail terminé.
fn export(app: &App, result: &Value, to: &Path, collision: &str, report: bool) -> Value {
    let plan = plan(app, result, to, report);
    let start = json!({"planId": plan["planId"], "planHash": plan["planHash"],
        "collision": collision});
    app.wait(&app.ok("export.start", start)["jobId"])
}

fn provenance(artifact: &Value, export: &Value) -> Value {
    json!({"artifactId": artifact, "exportId": export})
}

/// Remarques du bilan d'un travail : fichier, raison.
fn remarks(job: &Value) -> Vec<(String, String)> {
    let word = |v: &Value| v.as_str().unwrap().to_owned();
    let items = job["report"]["items"].as_array().unwrap().iter();
    items
        .map(|i| (word(&i["name"]), word(&i["reasonKey"])))
        .collect()
}

#[test]
fn a_report_tells_what_was_done_and_nothing_of_the_owner() {
    let photo = "Anniversaire de Mamie.png";
    let (room, app, id, _) = portrait("provenance", photo);
    let zone = json!({"shape": {"kind": "radial", "center": [0.4321, 0.6789], "radius_x": 0.2,
        "radius_y": 0.3, "angle": 0, "feather": 0.5}, "invert": false, "disabled": false,
        "adjustments": {"exposure_ev": 1.5}});
    app.edit(
        &id,
        json!({"exposure_ev": 0.5, "sharpen_amount": 0.2, "masks": [zone],
            "crop": {"x": 0, "y": 0, "width": 0.75, "height": 1}}),
    );
    let result = app.enlarge(&app.assets()[0], 2);
    let report = app.ok("provenance.get", provenance(&result, &Value::Null));

    let size = |w: u32, h: u32| json!({"width": w, "height": h});
    assert_eq!(report["originalSize"], size(480, 320));
    assert_eq!(report["finalSize"], size(720, 640));
    let line = |o: &Value| json!([o["key"], o["class"], o["zone"], o["value"], o["onPeople"]]);
    let lines = report["operations"].as_array().unwrap().iter().map(line);
    assert_eq!(
        Value::Array(lines.collect()),
        json!([
            ["recipe.crop.height", null, null, 1.0, null],
            ["recipe.crop.width", null, null, 0.75, null],
            ["recipe.exposure_ev", "A", null, 0.5, null],
            ["recipe.masks.exposure_ev", "A", 1, 1.5, 0.0],
            ["recipe.sharpen_amount", "B", null, 0.2, 0.0],
            ["provenance.enlarged", "B", null, 2.0, null]
        ])
    );
    assert_eq!(report["engine"]["name"], "tp-photo-engine");
    assert_eq!(report["engine"]["sha256"], worker().1);
    let guard = app.guard(&result);
    for field in [
        "identityMode",
        "coverage",
        "verdict",
        "action",
        "reasonKeys",
        "review",
    ] {
        assert_eq!(report["guard"][field], guard[field], "{field}");
    }
    assert_eq!(
        (
            &report["guard"]["identityMode"],
            &report["guard"]["verdict"]
        ),
        (&json!("STRICT"), &json!("PASS"))
    );
    assert_eq!(report["inventedDetails"], false);
    let sentence = report["statement"]["fr"].as_str().unwrap();
    assert!(
        sentence.contains("aucun détail n'a été inventé"),
        "{sentence}"
    );
    assert_eq!(report["file"], Value::Null);

    // L'option est éteinte : le fichier sort seul.
    let out = room.join("sorties");
    let file = "Anniversaire de Mamie_720x640.png";
    app.export(
        std::slice::from_ref(&result),
        json!([rendition("png", Value::Null, "srgb", "none")]),
        &out,
        "rename",
    );
    assert_eq!(names(&out), [file]);

    // Allumée : le rapport est à côté, lisible par le contrat, et décrit ce fichier-là.
    let with = out.join("avec");
    fs::create_dir(&with).unwrap();
    let job = export(&app, &result, &with, "rename", true);
    assert_eq!(job["state"], "completed", "{job}");
    assert_eq!(names(&with), [file.to_owned(), format!("{file}{REPORT}")]);
    let text = fs::read_to_string(with.join(format!("{file}{REPORT}"))).unwrap();
    let told: ProvenanceReport = decode(&text).unwrap();
    let mut told = serde_json::to_value(&told).unwrap();
    let list = json!({"jobId": job["jobId"], "cursor": null, "limit": 10});
    let sent = app.ok("export.list", list)["items"][0]["exportId"].clone();
    let asked = app.ok("provenance.get", provenance(&Value::Null, &sent));
    assert_eq!(told, asked);
    assert_eq!(told["file"]["sha256"], sha(&with.join(file)));
    assert_eq!(told["file"]["verdict"], "PASS");
    told["file"] = Value::Null;
    assert_eq!(told, report);

    // Ni la photo, ni son propriétaire, ni la place d'une personne.
    let mask = guard["maskSha256"].as_str().unwrap();
    let original = sha(&room.join("photos").join(photo));
    let user = std::env::var("USERNAME").unwrap_or_default();
    let private = [
        "Mamie",
        "core-provenance",
        "0.4321",
        "0.6789",
        mask,
        &original,
    ];
    for word in private {
        assert!(!text.contains(word), "le rapport contient {word}");
    }
    assert!(!text.contains('\\'), "le rapport contient un chemin");
    assert!(user.len() < 4 || !text.contains(&user), "nom d'utilisateur");

    let ghost = json!("00000000-0000-4000-8000-000000000001");
    for (request, refused) in [
        (provenance(&ghost, &Value::Null), "errors.result_unknown"),
        (provenance(&Value::Null, &ghost), "errors.export_unknown"),
        (provenance(&result, &sent), "errors.invalid_request"),
        (
            provenance(&Value::Null, &Value::Null),
            "errors.invalid_request",
        ),
    ] {
        assert_eq!(app.call("provenance.get", request).unwrap_err(), refused);
    }
}

/// Une photo agrandie, et le dossier où l'exporter.
fn enlarged(name: &str) -> (PathBuf, App, Value, PathBuf) {
    let (room, app, _) = one(name);
    let result = app.enlarge(&app.assets()[0], 2);
    let out = room.join("sorties");
    (room, app, result, out)
}

#[test]
fn a_report_never_takes_the_place_of_another() {
    let (_, app, result, out) = enlarged("provenance-noms");
    let file = "décor_640x480.png";
    let other = format!("{file}{REPORT}");
    fs::write(out.join(&other), "à moi").unwrap();

    // Le plan le sait déjà ; sans l'option, ce fichier ne gêne personne.
    let known = |report| plan(&app, &result, &out, report)["items"][0]["alreadyExists"].clone();
    assert_eq!((known(false), known(true)), (json!(false), json!(true)));

    // « Ignorer » n'écrit pas une image dont le rapport serait celui d'une autre.
    let job = export(&app, &result, &out, "skip", true);
    assert_eq!(
        (&job["state"], &job["errorCode"]),
        (&json!("failed"), &json!("INVALID_INPUT"))
    );
    assert_eq!(
        remarks(&job),
        [(file.into(), "errors.report_exists".into())]
    );
    assert_eq!(names(&out), [other.as_str()]);

    // « Renommer » donne le même numéro aux deux.
    let job = export(&app, &result, &out, "rename", true);
    assert_eq!(job["state"], "completed", "{job}");
    let second = "décor_640x480 (2).png";
    let mut expected = vec![
        second.to_owned(),
        format!("{second}{REPORT}"),
        other.clone(),
    ];
    expected.sort();
    let mut found = names(&out);
    found.sort();
    assert_eq!(found, expected);
    assert_eq!(fs::read_to_string(out.join(&other)).unwrap(), "à moi");

    export(&app, &result, &out, "rename", false);
    assert!(out.join(file).exists());
    assert_eq!(names(&out).len(), 4);
}

#[test]
fn a_cut_between_a_photo_and_its_report_is_made_good() {
    let (room, app, result, out) = enlarged("provenance-coupure");
    let job = export(&app, &result, &out, "rename", true)["jobId"].clone();
    let file = "décor_640x480.png";
    let report = out.join(format!("{file}{REPORT}"));
    let (photo, text) = (sha(&out.join(file)), fs::read(&report).unwrap());
    drop(app);

    // Le courant se coupe après la sortie de l'image : rien n'est noté comme publié.
    let cut = |spoil: &dyn Fn()| {
        let db = Connection::open(room.join("data/catalog/catalog.sqlite")).unwrap();
        let sql = "UPDATE exports SET state = 'verifying', published_at = NULL;
                   UPDATE jobs SET state = 'running', attempt = 1 WHERE kind = 'export';";
        db.execute_batch(sql).unwrap();
        drop(db);
        spoil();
        let app = open(&room);
        let job = app.wait(&job);
        assert_eq!(job["state"], "completed", "{job}");
        assert_eq!(sha(&out.join(file)), photo);
        assert_eq!(names(&out).len(), 2, "{:?}", names(&out));
        job
    };
    // Le rapport n'était pas encore sorti, ou l'était déjà.
    let done = cut(&|| fs::remove_file(&report).unwrap());
    assert_eq!(fs::read(&report).unwrap(), text);
    assert!(remarks(&done).is_empty());
    let done = cut(&|| ());
    assert_eq!(fs::read(&report).unwrap(), text);
    assert!(remarks(&done).is_empty());
    // Entre-temps, un autre fichier a pris son nom : l'image reste, et le bilan le dit.
    let done = cut(&|| fs::write(&report, "à moi").unwrap());
    assert_eq!(fs::read_to_string(&report).unwrap(), "à moi");
    let name = format!("{file}{REPORT}");
    assert_eq!(remarks(&done), [(name, "errors.report_exists".into())]);
}
