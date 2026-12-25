//! Modes de protection, contrôle, revue et provenance.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tp_core::People;
use tp_image_core::shield::Shield;
use tp_protocol::common::{CoverageState, Slug};

fn catalog(room: &Path) -> PathBuf {
    room.join("data/catalog/catalog.sqlite")
}

/// Remplace le catalogue par le même, tel que la version 0.3 l'aurait écrit.
fn as_version_three(room: &Path) {
    let old = room.join("data/catalog/ancien.sqlite");
    let mut db = Connection::open(&old).unwrap();
    let path = catalog(room).to_str().unwrap().to_owned();
    db.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
    db.execute("ATTACH ?1 AS now", [path]).unwrap();
    let tx = db.transaction().unwrap();
    let schemas = [
        include_str!("../src/schema_1.sql"),
        include_str!("../src/schema_2.sql"),
        include_str!("../src/schema_3.sql"),
    ];
    for (i, sql) in schemas.iter().enumerate() {
        tx.execute_batch(sql).unwrap();
        let sum = tp_image_core::raster::hex(&Sha256::digest(sql));
        tx.execute(
            "INSERT INTO migrations VALUES (?1, 0, ?2)",
            (i as i64 + 1, sum),
        )
        .unwrap();
    }
    let list = |sql: &str| -> Vec<String> {
        let mut q = tx.prepare(sql).unwrap();
        let rows = q.query_map([], |r| r.get(0)).unwrap();
        rows.collect::<rusqlite::Result<_>>().unwrap()
    };
    let tables = list("SELECT name FROM main.sqlite_master WHERE type = 'table'");
    for table in tables.iter().filter(|t| *t != "migrations") {
        let columns = list(&format!(
            "SELECT name FROM pragma_table_info('{table}', 'main')"
        ));
        let columns = columns.join(", ");
        let copy = format!("INSERT INTO main.{table}({columns}) SELECT {columns} FROM now.{table}");
        tx.execute(&copy, []).unwrap();
    }
    tx.pragma_update(None, "user_version", 3).unwrap();
    tx.commit().unwrap();
    db.execute_batch("DETACH now").unwrap();
    drop(db);
    for end in ["sqlite", "sqlite-wal", "sqlite-shm"] {
        let _ = fs::remove_file(catalog(room).with_extension(end));
    }
    fs::rename(old, catalog(room)).unwrap();
}

#[test]
fn a_catalogue_of_version_three_keeps_everything() {
    let (room, app, id) = one("schéma-3");
    app.edit(&id, json!({"exposure_ev": 0.5}));
    app.nobody(&id, true);
    app.edit(&id, json!({"exposure_ev": 0.5, "sharpen_amount": 0.4}));
    let asset = app.assets().remove(0);
    let result = app.enlarge(&asset, 2);
    let png = json!([rendition("png", Value::Null, "srgb", "none")]);
    let out = room.join("sorties");
    app.export(std::slice::from_ref(&result), png.clone(), &out, "rename");
    let read = |app: &App| {
        let artifact = json!({"artifactId": result});
        let history = json!({"assetId": id, "cursor": null, "limit": 50});
        let exports = json!({"jobId": null, "cursor": null, "limit": 50});
        [
            app.recipe(&id),
            app.ok("recipe.history", history),
            app.ok("guard.get", artifact),
            app.ok("export.list", exports),
            app.ok("coverage.get", json!({"assetIds": [id]})),
        ]
    };
    let before = read(&app);
    let photo = app.ok("asset.get", json!({"assetId": id}));
    drop(app);
    as_version_three(&room);

    let app = open(&room);
    let copy = app.ok("backup.list", json!({}))["items"][0].clone();
    assert_eq!(
        (&copy["kind"], &copy["schemaVersion"], &copy["photoCount"]),
        (&json!("migration"), &json!(3), &json!(1))
    );
    assert_eq!(read(&app), before);
    let same = app.ok("asset.get", json!({"assetId": id}));
    assert_eq!(same, photo);
    assert_eq!(same["identityMode"], "STRICT");

    // Un résultat fait avant se recalcule et s'exporte encore à l'identique.
    app.export(&[result], png, &out, "rename");
    let files = names(&out);
    assert_eq!(files.len(), 2, "{files:?}");
    assert_eq!(sha(&out.join(&files[0])), sha(&out.join(&files[1])));
    drop(app);
    let db = Connection::open(catalog(&room)).unwrap();
    let zones = "SELECT count(*) FROM guards WHERE zone = 'nobody' AND coverage = 'CONFIRMED'";
    let zones: u32 = db.query_row(zones, [], |r| r.get(0)).unwrap();
    assert_eq!(zones, 3, "un résultat et deux fichiers");
}

/// Un disque entièrement protégé au milieu, puis une pente jusqu'au décor.
fn disc(width: u32, height: u32) -> Shield {
    let (w, h) = Shield::size_for(width, height).unwrap();
    let radius = w.min(h) as f32 * 0.2;
    let cells = (0..w * h).map(|i| {
        let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
        let far = (x - w as f32 / 2.0).hypot(y - h as f32 / 2.0) / radius;
        ((2.0 - far).clamp(0.0, 1.0) * 255.0) as u8
    });
    Shield::new(w, h, cells.collect()).unwrap()
}

impl App {
    fn people(&self, id: &Value, state: CoverageState, mask: Option<Shield>) -> Result<(), String> {
        let id = serde_json::from_value(id.clone()).unwrap();
        let detector = Slug("essai-1".into());
        let found = People {
            state,
            detector,
            mask,
        };
        self.core.store_people(id, &found)
    }

    fn zone(&self, id: &Value) -> Value {
        self.recipe(id)["limits"]["zone"].clone()
    }

    fn checked(&self, id: &Value, adjustments: Value) -> Value {
        let request = json!({"assetId": id, "adjustments": adjustments});
        self.ok("recipe.validate", request)
    }
}

#[test]
fn a_mask_frees_nothing_until_the_coverage_allows_it() {
    use CoverageState::*;
    let (room, app, id) = one("masque");
    let masks = room.join("data/catalog/masks");
    let map = disc(320, 240);
    // Une retouche réservée au décor, demandée de force.
    let sky = json!([{"shape": {"kind": "linear", "from": [0.5, 0.2], "to": [0.5, 0.6]},
        "invert": false, "disabled": false, "adjustments": {"exposure_ev": 1.0}}]);
    let wanted = json!({"sharpen_amount": 0.2, "masks": sky});
    let held = |app: &App| {
        assert_eq!(app.zone(&id), "whole");
        let check = app.checked(&id, wanted.clone());
        assert_eq!(check["adjustments"], json!({}), "{check}");
    };
    held(&app);
    // Même une carte qui se dit complète : la couverture décide, pas le fichier.
    for state in [Uncertain, NoneFound] {
        for map in [map.clone(), map.clone().completed()] {
            app.people(&id, state, Some(map)).unwrap();
            held(&app);
        }
        app.people(&id, state, None).unwrap();
        held(&app);
    }
    assert!(names(&masks).is_empty(), "un masque remplacé s'efface");

    // Fiable sans masque, avec une carte vide, couchée, ou confirmé par un programme : refusé.
    let empty = Shield::new(1024, 768, vec![254; 1024 * 768]).unwrap();
    for (state, mask) in [
        (Reliable, None),
        (Reliable, Some(empty.clone())),
        (Reliable, Some(disc(240, 320))),
        (Confirmed, Some(map.clone())),
    ] {
        assert!(app.people(&id, state, mask).is_err());
        held(&app);
    }

    // Fiable : le décor s'ouvre, les personnes gardent leurs bornes.
    app.people(&id, Reliable, Some(map.clone())).unwrap();
    let limits = app.recipe(&id)["limits"].clone();
    assert_eq!(
        (&limits["zone"], &limits["coverage"]),
        (&json!("people"), &json!("RELIABLE"))
    );
    let check = app.checked(&id, wanted.clone());
    assert_eq!(check["changes"], json!([]));
    assert_eq!(check["adjustments"]["sharpen_amount"], 0.2);
    // Rangé tel que reçu : le fichier ne dit pas que ses zones suffisent.
    let file = masks.join(&names(&masks)[0]);
    assert!(
        !Shield::decode(&fs::read(&file).unwrap())
            .unwrap()
            .is_complete()
    );
    app.edit(&id, wanted.clone());

    // Le détecteur se ravise : la retouche revient dans les bornes, l'historique la garde.
    app.people(&id, Uncertain, Some(map.clone())).unwrap();
    held(&app);
    assert_eq!(app.recipe(&id)["snapshot"]["adjustments"], json!({}));
    app.people(&id, Reliable, Some(map.clone())).unwrap();
    app.edit(&id, wanted.clone());
    drop(app);

    // Un masque abîmé ne sert pas ; perdu, il est à refaire. Rien n'est effacé en silence.
    let good = fs::read(&file).unwrap();
    let mut bad = good.clone();
    *bad.last_mut().unwrap() ^= 1;
    fs::write(&file, bad).unwrap();
    let app = open(&room);
    held(&app);
    assert_eq!(
        app.recipe(&id)["snapshot"]["adjustments"]["sharpen_amount"],
        0.2
    );
    drop(app);
    fs::remove_file(&file).unwrap();
    fs::write(masks.join("reste-d-une-coupure"), b"x").unwrap();
    let app = open(&room);
    held(&app);
    assert_eq!(app.recipe(&id)["limits"]["coverage"], "UNCERTAIN");
    assert!(names(&masks).is_empty());

    // Personne, dit l'utilisateur : tout s'ouvre. Il se dédit : les zones reviennent.
    app.people(&id, Reliable, Some(map)).unwrap();
    app.nobody(&id, true);
    assert_eq!(app.zone(&id), "nobody");
    app.nobody(&id, false);
    assert_eq!(app.zone(&id), "people");

    // Effacée du catalogue, la photo n'y laisse aucun masque.
    let ids = json!({"assetIds": [id]});
    app.ok("asset.remove", ids.clone());
    app.ok("asset.purge", ids);
    assert!(names(&masks).is_empty());
}
