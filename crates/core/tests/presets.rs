//! Styles et report d'une retouche, à travers le vrai cœur (F16, T12).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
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

fn preset(list: &Value, id: &str) -> Value {
    let items = list["items"].as_array().unwrap();
    let found = items.iter().find(|i| i["preset"]["id"] == id);
    found.cloned().unwrap_or(Value::Null)
}

#[test]
fn a_preset_is_tried_kept_and_undone_everywhere() {
    let room = room("styles");
    let app = open(&room);
    let ids = photos(&app, &room, 3);
    app.try_edit(&ids[0], json!({"tint": 4.0, "rotation_deg": 2.0}))
        .unwrap();
    let before: Vec<Value> = ids.iter().map(|i| adjustments(&app, i)).collect();

    // Essayer n'enregistre rien.
    let request = json!({"assetId": ids[0], "adjustments": before[0],
        "presetId": "natural-01", "intensity": 0.5});
    let tried = app.ok("preset.apply", request);
    assert_eq!(tried["check"]["adjustments"]["highlights"], -4.0);
    assert_eq!(tried["check"]["adjustments"]["rotation_deg"], 2.0);
    assert_eq!(adjustments(&app, &ids[0]), before[0]);

    // Tous les styles livrés s'appliquent à une photo protégée, dans ses bornes.
    let shipped = app.ok("preset.list", json!({}));
    let shipped = shipped["items"].as_array().unwrap();
    assert_eq!(shipped.len(), 16);
    for item in shipped {
        let request = json!({"assetId": ids[1], "adjustments": {},
            "presetId": item["preset"]["id"], "intensity": 1});
        let check = app.ok("preset.apply", request)["check"].clone();
        assert_ne!(check["decision"]["action"], "deny", "{item}");
        assert_ne!(check["adjustments"], json!({}), "{item}");
    }

    let source = json!({"kind": "preset", "presetId": "natural-01", "intensity": 1});
    let done = app.ok("recipe.spread", json!({"source": source, "assetIds": ids}));
    assert_eq!(done["changed"], 3);
    assert_eq!(adjustments(&app, &ids[2])["highlights"], -8.0);
    // Une photo retouchée depuis garde sa nouvelle retouche.
    app.try_edit(&ids[2], json!({"contrast": 1.0})).unwrap();
    app.ok("library.undo", json!({"changeId": done["changeId"]}));
    assert_eq!(adjustments(&app, &ids[0]), before[0]);
    assert_eq!(adjustments(&app, &ids[1]), before[1]);
    assert_eq!(adjustments(&app, &ids[2])["contrast"], 1.0);

    // D'une photo aux autres : seulement les parties choisies.
    let source = json!({"kind": "photo", "assetId": ids[0], "parts": ["color"]});
    let done = app.ok("recipe.spread", json!({"source": source, "assetIds": ids}));
    assert_eq!(done["changed"], 2);
    assert_eq!(adjustments(&app, &ids[1]), json!({"tint": 4.0}));
}

#[test]
fn personal_presets_travel_as_files() {
    let room = room("styles-fichiers");
    let app = open(&room);
    let save = json!({"presetId": null, "name": "Mariages : été", "description": "",
        "adjustments": {"contrast": 6.0, "rotation_deg": 3.0}});
    let mut save = save;
    save["description"] = json!("Doux");
    let list = app.ok("preset.save", save.clone());
    let own = list["items"].as_array().unwrap().last().unwrap().clone();
    let id = own["preset"]["id"].clone();
    assert_eq!(own["preset"]["parameters"], json!({"contrast": 6.0}));

    let list = app.ok("preset.favorite", json!({"presetId": id, "favorite": true}));
    assert_eq!(preset(&list, id.as_str().unwrap())["favorite"], true);

    let to = room.join("sorties");
    fs::create_dir_all(&to).unwrap();
    let folder = |app: &App| {
        *app.screen.picks.lock().unwrap() = vec![to.clone()];
        let asked = json!({"purpose": "export_folder", "multiple": false});
        app.ok("picker.open", asked)["grants"][0]["grantId"].clone()
    };
    for name in ["Mariages _ été.terapreset", "Mariages _ été (2).terapreset"] {
        let request = json!({"presetId": id, "folderGrantId": folder(&app)});
        assert_eq!(app.ok("preset.export", request)["fileName"], name);
    }
    assert_eq!(names(&to).len(), 2, "rien d'autre dans le dossier");

    // Modifié ici depuis : le fichier revient à côté, sans rien remplacer.
    save["presetId"] = id.clone();
    save["adjustments"] = json!({"contrast": 9.0});
    app.ok("preset.save", save);
    fs::write(to.join("faux.terapreset"), "{}").unwrap();
    let files = vec![
        to.join("Mariages _ été.terapreset"),
        to.join("faux.terapreset"),
    ];
    let grants = app.grant(files);
    let done = app.ok("preset.import", json!({"grantIds": grants}));
    assert_eq!(done["refused"][0]["reasonKey"], "files.not_a_preset");
    assert_ne!(done["items"][0]["preset"]["id"], id);
    let list = app.ok("preset.list", json!({}));
    assert_eq!(list["items"].as_array().unwrap().len(), 18);
    assert_eq!(
        preset(&list, id.as_str().unwrap())["preset"]["parameters"]["contrast"],
        9.0
    );

    let list = app.ok("preset.delete", json!({"presetId": id}));
    assert_eq!(preset(&list, id.as_str().unwrap()), Value::Null);
    let refused = app.call("preset.delete", json!({"presetId": "natural-01"}));
    assert_eq!(refused.unwrap_err(), "errors.preset_unknown");
}
