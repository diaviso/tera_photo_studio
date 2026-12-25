//! Modes de protection, contrôle, revue et provenance.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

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
