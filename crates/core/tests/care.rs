//! Restauration, mises à jour signées, diagnostic : ce qui se passe quand tout va bien, quand on
//! refuse, et quand l'ordinateur s'arrête au milieu.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::fs;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tp_core::update_notice::{SignedNotice, signed_message};
use tp_core::{Config, Core, Reply, SCHEMA, StartError, Updates, Web};
use tp_image_core::raster::hex;

fn catalog(room: &Path) -> PathBuf {
    room.join("data/catalog/catalog.sqlite")
}

/// Trois photos rangées, et l'application ouverte.
fn library(name: &str) -> (PathBuf, App) {
    let room = room(name);
    for i in 0..3 {
        scene(&room.join(format!("photos/Awa {i}.png")), 320, 240, i, 0.0);
    }
    let app = open(&room);
    let done = app.import(vec![room.join("photos")]);
    assert_eq!(done["report"]["succeeded"], 3, "{done}");
    app.settle();
    (room, app)
}

fn id(app: &App, name: &str) -> Value {
    let all = app.assets();
    let found = all.iter().find(|a| a["fileName"] == name);
    found.unwrap_or_else(|| panic!("{name} absente"))["assetId"].clone()
}

fn rate(app: &App, name: &str, rating: u32) {
    let request =
        json!({"assetIds": [id(app, name)], "rating": rating, "flag": null, "note": null});
    app.ok("asset.annotate", request);
}

fn answer(app: &App, yes: bool) {
    app.screen.answers.lock().unwrap().push(yes);
}

fn asked(app: &App) -> Vec<String> {
    std::mem::take(&mut *app.screen.questions.lock().unwrap())
}

fn copies(app: &App) -> Vec<Value> {
    let list = app.ok("backup.list", json!({}));
    list["items"].as_array().unwrap().clone()
}

fn of_kind(app: &App, kind: &str) -> Vec<Value> {
    let all = copies(app).into_iter();
    all.filter(|b| b["kind"] == kind).collect()
}

/// Demande la restauration de cette copie et l'accepte.
fn put_back(app: &App, copy: &Value) {
    answer(app, true);
    let request = json!({"backupId": copy["backupId"], "grantId": null});
    assert_eq!(app.ok("backup.restore", request)["accepted"], true);
}

fn names(folder: &Path) -> Vec<String> {
    let all = fs::read_dir(folder).unwrap().flatten();
    all.map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

/// Dossier de cette copie : son nom finit par le début de son numéro.
fn place(room: &Path, copy: &Value) -> PathBuf {
    let folder = room.join("data/backups");
    let end = &copy["backupId"].as_str().unwrap()[..8];
    let name = names(&folder).into_iter().find(|n| n.ends_with(end));
    folder.join(name.unwrap())
}

#[test]
fn a_backup_comes_back_whole_and_the_other_one_is_kept() {
    let (room, app) = library("retour");
    let originals: Vec<String> = (0..3)
        .map(|i| sha(&room.join(format!("photos/Awa {i}.png"))))
        .collect();
    rate(&app, "Awa 0.png", 4);
    let copy = app.ok("backup.create", json!({"destinationGrantId": null}));
    rate(&app, "Awa 0.png", 1);
    let one = json!({"assetIds": [id(&app, "Awa 1.png")]});
    app.ok("asset.remove", one.clone());
    app.ok("asset.purge", one);

    // Refusée : rien n'est préparé.
    let request = json!({"backupId": copy["backupId"], "grantId": null});
    assert_eq!(app.ok("backup.restore", request)["accepted"], false);
    assert_eq!(
        asked(&app),
        ["remettre 3 photos à la place de 2, 0 de moins, 0 travaux"]
    );
    assert!(!room.join("data/catalog/restore.sqlite").exists());

    // Acceptée : elle attend la réouverture, et l'application continue jusque-là.
    put_back(&app, &copy);
    assert!(room.join("data/catalog/restore.sqlite").exists());
    assert_eq!(app.found(json!({"minRating": 4})), [""; 0]);
    rate(&app, "Awa 2.png", 5);
    drop(app);

    let app = open(&room);
    assert_eq!(app.assets().len(), 3);
    assert_eq!(app.found(json!({"minRating": 1})), ["Awa 0.png"]);
    assert_eq!(app.found(json!({"minRating": 4})), ["Awa 0.png"]);
    let left = names(&room.join("data/catalog"));
    assert!(
        left.iter()
            .all(|n| !n.contains("restore") && !n.contains(".old")),
        "{left:?}"
    );

    // Le catalogue remplacé est une sauvegarde, jusqu'à sa dernière modification.
    let replaced = of_kind(&app, "before_restore");
    assert_eq!(replaced.len(), 1);
    assert_eq!(replaced[0]["photoCount"], 2);
    put_back(&app, &replaced[0]);
    drop(app);
    let app = open(&room);
    assert_eq!(app.found(json!({"minRating": 5})), ["Awa 2.png"]);
    assert_eq!(app.assets().len(), 2);
    for (i, sha256) in originals.iter().enumerate() {
        assert_eq!(&sha(&room.join(format!("photos/Awa {i}.png"))), sha256);
    }
}

/// Interrupteur des services externes, tel que la 0.8 l'écrit.
fn switch(room: &Path, on: Option<bool>) -> Option<String> {
    let db = Connection::open(catalog(room)).unwrap();
    if let Some(on) = on {
        db.execute(
            "INSERT INTO settings(key, value_json, schema_version, updated_at)
             VALUES ('services.online', ?1, 1, 0)
             ON CONFLICT(key) DO UPDATE SET value_json = ?1",
            [on.to_string()],
        )
        .unwrap();
    }
    let sql = "SELECT value_json FROM settings WHERE key = 'services.online'";
    db.query_row(sql, [], |r| r.get(0)).ok()
}

#[test]
fn a_backup_never_opens_the_network_again() {
    let (room, app) = library("retour-reseau");
    drop(app);
    switch(&room, Some(true));
    let app = open(&room);
    let copy = app.ok("backup.create", json!({"destinationGrantId": null}));
    drop(app);
    switch(&room, Some(false));
    let app = open(&room);
    put_back(&app, &copy);
    drop(app);
    drop(open(&room));
    assert_eq!(switch(&room, None).as_deref(), Some("false"));

    // Catalogue illisible : on ne sait plus ce que l'utilisateur voulait, c'est donc fermé.
    fs::write(catalog(&room), "abîmé".repeat(5000)).unwrap();
    let data = room.join("data");
    let copy = Core::rescue(&data).unwrap();
    Core::put_back(&data, &copy).unwrap();
    drop(open(&room));
    assert_eq!(switch(&room, None), None);
}

/// Les soins de l'ouverture retirent les copies inachevées : jamais celle qu'on est en train
/// d'écrire.
#[test]
fn a_backup_asked_at_opening_is_never_swept_away() {
    let (room, app) = library("copie-ouverture");
    drop(app);
    for _ in 0..40 {
        let app = open(&room);
        app.ok("backup.create", json!({"destinationGrantId": null}));
    }
    let app = open(&room);
    assert_eq!(of_kind(&app, "manual").len(), 40);
}

#[test]
fn unfinished_work_of_the_past_never_starts_again() {
    let (room, app) = library("passé");
    let copy = app.ok("backup.create", json!({"destinationGrantId": null}));
    drop(app);
    // La même copie, prise pendant un agrandissement.
    let folder = place(&room, &copy);
    let file = folder.join("catalog.sqlite");
    let db = Connection::open(&file).unwrap();
    db.execute(
        "INSERT INTO jobs(id, kind, state, body, created_at, updated_at)
         VALUES ('00000000-0000-4000-8000-0000000000aa', 'import', 'running', '{}', 0, 0)",
        [],
    )
    .unwrap();
    db.close().unwrap();
    sign_again(&folder, |_| {});
    let app = open(&room);
    put_back(&app, &copy);
    drop(app);
    let app = open(&room);
    let job = app.job(&json!("00000000-0000-4000-8000-0000000000aa"));
    assert_eq!(job["state"], "cancelled");
}

/// Remet dans la fiche d'une copie l'empreinte et la taille de son catalogue.
fn sign_again(folder: &Path, change: impl Fn(&mut Value)) {
    let path = folder.join("manifest.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let file = folder.join("catalog.sqlite");
    manifest["backup"]["sha256"] = json!(sha(&file));
    manifest["backup"]["sizeBytes"] = json!(fs::metadata(&file).unwrap().len());
    change(&mut manifest["backup"]);
    fs::write(path, manifest.to_string()).unwrap();
}

#[test]
fn a_wrong_copy_changes_nothing() {
    let (room, app) = library("refus");
    let to = room.join("clé USB");
    fs::create_dir_all(&to).unwrap();
    let make = || {
        let grant = app.grant(vec![to.clone()]).remove(0);
        let before = names(&to);
        app.ok("backup.create", json!({"destinationGrantId": grant}));
        let new = names(&to).into_iter().find(|n| !before.contains(n));
        to.join(new.unwrap())
    };
    let refused = |folder: &Path| {
        answer(&app, true);
        let grant = app.grant(vec![folder.to_owned()]).remove(0);
        let done = app.call(
            "backup.restore",
            json!({"backupId": null, "grantId": grant}),
        );
        app.screen.answers.lock().unwrap().clear();
        done.unwrap_err()
    };
    let damaged = make();
    let mut bytes = fs::read(damaged.join("catalog.sqlite")).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    fs::write(damaged.join("catalog.sqlite"), bytes).unwrap();
    assert_eq!(refused(&damaged), "backup.damaged");

    let recent = make();
    sign_again(&recent, |b| b["schemaVersion"] = json!(SCHEMA + 1));
    assert_eq!(refused(&recent), "backup.too_recent");

    // Un catalogue venu d'ailleurs, qui agirait tout seul.
    let trapped = make();
    let db = Connection::open(trapped.join("catalog.sqlite")).unwrap();
    db.execute_batch("CREATE TRIGGER x AFTER INSERT ON jobs BEGIN DELETE FROM assets; END;")
        .unwrap();
    db.close().unwrap();
    sign_again(&trapped, |_| {});
    assert_eq!(refused(&trapped), "backup.damaged");
    assert_eq!(refused(&room.join("photos")), "backup.no_manifest");

    let left = names(&room.join("data/catalog"));
    assert!(left.iter().all(|n| !n.contains("restore")), "{left:?}");
    drop(app);
    assert_eq!(open(&room).assets().len(), 3);
}

/// Catalogue de la version 0.1, avec une photo absente du disque.
fn first_version(room: &Path) {
    fs::create_dir_all(room.join("data/catalog/thumbs")).unwrap();
    let db = Connection::open(catalog(room)).unwrap();
    let schema = include_str!("../src/schema_1.sql");
    db.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
    db.execute_batch(schema).unwrap();
    let sum = hex(&Sha256::digest(schema));
    let neutral = hex(&Sha256::digest("{}"));
    let (asset, revision) = (
        "00000001-0000-4000-8000-000000000001",
        "00000002-0000-4000-8000-000000000001",
    );
    db.execute("INSERT INTO migrations VALUES (1, 0, ?1)", [sum])
        .unwrap();
    db.execute(
        "INSERT INTO assets VALUES (NULL, ?1, ?2, 1000, 'image/png', 320, 240, 1, 8, 0, 0, NULL,
         ?3, 0)",
        (asset, "0".repeat(64), revision),
    )
    .unwrap();
    db.execute(
        "INSERT INTO revisions VALUES (?1, ?2, NULL, '{}', ?3, 'STRICT', 0)",
        (revision, asset, neutral),
    )
    .unwrap();
    let path = r"\\?\C:\Absent\Tabaski\IMG_1.jpg";
    db.execute(
        "INSERT INTO asset_locations VALUES (NULL, ?1, ?2, ?3, 'IMG_1.jpg', 'x', 1000, 0, 0)",
        (asset, path, path.to_lowercase()),
    )
    .unwrap();
    db.pragma_update(None, "user_version", 1).unwrap();
}

#[test]
fn a_copy_of_the_first_version_is_brought_up_to_date() {
    let room = room("retour-ancien");
    first_version(&room);
    let app = open(&room);
    let old = of_kind(&app, "migration").remove(0);
    assert_eq!(old["schemaVersion"], 1);
    scene(&room.join("photos/a.png"), 320, 240, 1, 0.0);
    app.import(vec![room.join("photos/a.png")]);
    assert_eq!(app.assets().len(), 2);
    put_back(&app, &old);
    drop(app);
    let app = open(&room);
    let names: Vec<_> = app.assets().iter().map(|a| a["fileName"].clone()).collect();
    assert_eq!(names, ["IMG_1.jpg"]);
    let kept = of_kind(&app, "before_restore").remove(0);
    assert_eq!(
        (&kept["schemaVersion"], &kept["photoCount"]),
        (&json!(SCHEMA), &json!(2))
    );
}

/// Ouvre l'application, puis se fait tuer : rejoué par `killed_while_restoring`.
#[test]
#[ignore = "lancé par killed_while_restoring"]
fn child_opens_until_killed() {
    let Some(room) = std::env::var_os("TP_ROOM").map(PathBuf::from) else {
        return;
    };
    let _app = open(&room);
    std::thread::sleep(Duration::from_secs(30));
}

/// L'ancien catalogue a encore des modifications dans son journal, et l'application est tuée de
/// plus en plus tard pendant qu'elle met la copie en place.
#[test]
fn killed_while_restoring() {
    let (room, app) = library("coupure-retour");
    rate(&app, "Awa 0.png", 4);
    let copy = app.ok("backup.create", json!({"destinationGrantId": null}));
    rate(&app, "Awa 0.png", 2);
    drop(app);
    let journal = room.join("data/catalog/catalog.sqlite-wal");
    // De plus en plus tard, jusqu'à traverser toute la mise en place, puis l'ouverture.
    let (mut wait, mut after) = (60u64, 0);
    while after < 4 {
        let app = open(&room);
        put_back(&app, &copy);
        drop(app);
        // Une fermeture brutale aurait laissé ce journal.
        let db = Connection::open(catalog(&room)).unwrap();
        db.execute_batch("PRAGMA wal_autocheckpoint = 0;").unwrap();
        db.execute("UPDATE assets SET rating = 3 WHERE rating < 3", [])
            .unwrap();
        let (base, left) = (
            fs::read(catalog(&room)).unwrap(),
            fs::read(&journal).unwrap(),
        );
        drop(db);
        fs::write(catalog(&room), base).unwrap();
        fs::write(&journal, left).unwrap();

        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "child_opens_until_killed", "--ignored"])
            .env("TP_ROOM", &room)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(wait));
        child.kill().unwrap();
        child.wait().unwrap();
        after += u32::from(!room.join("data/catalog/restore.sqlite").exists());
        let app = loop {
            match try_open(config(&room)) {
                Ok(app) => break app,
                Err(StartError::AlreadyOpen) => std::thread::sleep(Duration::from_millis(50)),
                Err(e) => panic!("coupure à {wait} ms : {e}"),
            }
        };
        assert_eq!(
            app.found(json!({"minRating": 4})),
            ["Awa 0.png"],
            "{wait} ms"
        );
        assert_eq!(app.assets().len(), 3);
        // Le catalogue remplacé est gardé avec ce que son journal contenait.
        let kept = of_kind(&app, "before_restore").remove(0);
        let request = json!({"backupId": kept["backupId"], "grantId": null});
        assert_eq!(
            app.ok("backup.verify", request)["intact"],
            true,
            "{wait} ms"
        );
        drop(app);
        let file = place(&room, &kept).join("catalog.sqlite");
        let db = Connection::open(file).unwrap();
        let sql = "SELECT count(*) FROM assets WHERE rating = 3";
        let marked: u32 = db.query_row(sql, [], |r| r.get(0)).unwrap();
        assert!(marked >= 2, "{wait} ms : journal perdu");
        wait += 60;
    }
}

#[test]
fn an_unreadable_catalogue_can_be_replaced_at_start() {
    let (room, app) = library("secours");
    app.ok("backup.create", json!({"destinationGrantId": null}));
    drop(app);
    let data = room.join("data");
    fs::write(catalog(&room), "abîmé".repeat(5000)).unwrap();
    let failed = |room: &Path| try_open(config(room)).err();
    assert_eq!(failed(&room), Some(StartError::CatalogDamaged));
    let copy = Core::rescue(&data).unwrap();
    assert_eq!(copy.photos(), 3);
    Core::put_back(&data, &copy).unwrap();
    let app = open(&room);
    assert_eq!(app.assets().len(), 3);
    drop(app);
    // Le fichier abîmé n'est pas effacé : quelqu'un pourra peut-être le lire.
    let left = names(&data.join("catalog"));
    assert!(
        left.iter().any(|n| n.starts_with("catalog.damaged-")),
        "{left:?}"
    );

    // Retour à une version plus ancienne : son catalogue d'alors revient, l'autre est gardé.
    let db = Connection::open(catalog(&room)).unwrap();
    db.pragma_update(None, "user_version", SCHEMA + 1).unwrap();
    drop(db);
    assert_eq!(failed(&room), Some(StartError::CatalogTooRecent));
    let copy = Core::rescue(&data).unwrap();
    Core::put_back(&data, &copy).unwrap();
    let app = open(&room);
    assert_eq!(app.assets().len(), 3);
    assert_eq!(
        of_kind(&app, "before_restore")[0]["schemaVersion"],
        SCHEMA + 1
    );
}

// Mises à jour.

/// Un site d'essai : des fichiers par adresse, et la liste de ce qui a été demandé.
#[derive(Default)]
struct Shelf {
    files: Mutex<HashMap<String, Vec<u8>>>,
    asked: Mutex<Vec<String>>,
}

struct Door(Arc<Shelf>);

impl Web for Door {
    fn get(&self, host: &str, target: &str, _: u64, _: Option<&str>) -> io::Result<Reply> {
        let at = format!("{host}{target}");
        self.0.asked.lock().unwrap().push(at.clone());
        let found = self.0.files.lock().unwrap().get(&at).cloned();
        Ok(Reply {
            status: if found.is_some() { 200 } else { 404 },
            location: None,
            etag: None,
            length: None,
            range: None,
            body: Box::new(Cursor::new(found.unwrap_or_default())),
        })
    }
}

fn pair() -> Ed25519KeyPair {
    let secret = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    Ed25519KeyPair::from_pkcs8(secret.as_ref()).unwrap()
}

/// Annonce signée d'un installateur qui n'en est pas un.
fn notice(
    pair: &Ed25519KeyPair,
    version: &str,
    sequence: u32,
    schema: u32,
    body: &[u8],
) -> Vec<u8> {
    let manifest = json!({"schemaVersion": 1, "sequence": sequence, "version": version,
        "dbSchema": schema, "publishedAt": "2026-12-25T08:00:00Z",
        "fileName": format!("TeraPhoto-{version}.exe"), "sizeBytes": body.len(),
        "sha256": hex(&Sha256::digest(body)), "notes": {"fr": "Essai.", "en": "Test."}})
    .to_string();
    let signature = hex(pair.sign(&signed_message(&manifest)).as_ref());
    serde_json::to_vec(&SignedNotice {
        manifest,
        signature,
    })
    .unwrap()
}

fn with(
    room: &Path,
    version: &str,
    pair: &Ed25519KeyPair,
    url: Option<&str>,
    web: &Arc<Shelf>,
) -> App {
    let config = Config {
        version: version.into(),
        updates: Some(Updates {
            keys: vec![hex(pair.public_key().as_ref())],
            url: url.map(str::to_owned),
            web: Arc::new(Door(Arc::clone(web))),
        }),
        ..config(room)
    };
    try_open(config).unwrap()
}

fn deliver(
    room: &Path,
    pair: &Ed25519KeyPair,
    version: &str,
    sequence: u32,
    schema: u32,
) -> PathBuf {
    let folder = room.join("téléchargements");
    fs::create_dir_all(&folder).unwrap();
    let body = format!("installateur {version}").into_bytes();
    fs::write(folder.join(format!("TeraPhoto-{version}.exe")), &body).unwrap();
    let file = folder.join(format!("{version}.teramaj"));
    fs::write(&file, notice(pair, version, sequence, schema, &body)).unwrap();
    file
}

fn check(app: &App, file: &Path) -> Result<Value, String> {
    let grant = app.grant(vec![file.to_owned()]).remove(0);
    app.call("updater.check", json!({"grantId": grant}))
}

#[test]
fn without_a_key_nothing_is_accepted() {
    let (room, app) = library("maj-sans-clé");
    let status = app.ok("updater.status", json!({}));
    assert_eq!(
        (&status["ready"], &status["online"]),
        (&json!(false), &json!(false))
    );
    let file = deliver(&room, &pair(), "0.2.0", 1, SCHEMA);
    assert_eq!(check(&app, &file).unwrap_err(), "updates.no_key");
    let online = app.call("updater.check", json!({"grantId": null}));
    assert_eq!(online.unwrap_err(), "updates.no_key");
}

#[test]
fn a_signed_version_is_installed_and_can_be_left() {
    let room = room("maj");
    scene(&room.join("photos/Awa.png"), 320, 240, 1, 0.0);
    let (keys, web) = (pair(), Arc::new(Shelf::default()));
    let app = with(&room, "0.1.0", &keys, None, &web);
    app.import(vec![room.join("photos")]);
    app.settle();

    // L'installateur de la version en service, gardé pour pouvoir y revenir.
    let first = deliver(&room, &keys, "0.1.0", 1, SCHEMA);
    assert_eq!(check(&app, &first).unwrap()["kept"], true);

    let second = deliver(&room, &keys, "0.2.0", 5, SCHEMA);
    let status = check(&app, &second).unwrap();
    assert_eq!(status["found"]["version"], "0.2.0");
    let install =
        |app: &App, version: &str| app.call("updater.install", json!({"version": version}));
    assert_eq!(install(&app, "0.2.0").unwrap()["started"], false);
    assert!(app.screen.installed.lock().unwrap().is_empty());
    answer(&app, true);
    assert_eq!(install(&app, "0.2.0").unwrap()["started"], true);
    assert_eq!(
        asked(&app).pop().unwrap(),
        "de 0.1.0 à 0.2.0, None, 0 travaux"
    );
    let launched = app.screen.installed.lock().unwrap().pop().unwrap();
    assert_eq!(fs::read(launched).unwrap(), b"installateur 0.2.0");
    assert_eq!(
        of_kind(&app, "migration").len(),
        1,
        "catalogue sauvegardé avant"
    );
    assert_eq!(install(&app, "0.3.0").unwrap_err(), "updates.unknown");
    drop(app);

    // Après l'installation : la version d'avant reste à portée.
    let app = with(&room, "0.2.0", &keys, None, &web);
    let status = app.ok("updater.status", json!({}));
    assert_eq!(status["previous"]["version"], "0.1.0");
    assert_eq!(
        (&status["found"], &status["kept"]),
        (&Value::Null, &json!(true))
    );
    // Une version plus ancienne ne s'installe pas comme une mise à jour, même signée.
    assert_eq!(check(&app, &first).unwrap_err(), "updates.not_newer");
    // Une annonce plus ancienne que la dernière acceptée non plus.
    let replayed = deliver(&room, &keys, "0.3.0", 4, SCHEMA);
    assert_eq!(check(&app, &replayed).unwrap_err(), "updates.outdated");
    answer(&app, true);
    assert_eq!(install(&app, "0.1.0").unwrap()["started"], true);
    assert_eq!(
        asked(&app).pop().unwrap(),
        "de 0.2.0 vers 0.1.0, copie : false"
    );
    assert!(web.asked.lock().unwrap().is_empty(), "aucune connexion");
}

#[test]
fn going_back_needs_a_catalogue_the_old_version_can_read() {
    let room = room("maj-retour");
    let (keys, web) = (pair(), Arc::new(Shelf::default()));
    let app = with(&room, "0.1.0", &keys, None, &web);
    check(&app, &deliver(&room, &keys, "0.1.0", 1, SCHEMA - 1)).unwrap();
    drop(app);
    let app = with(&room, "0.2.0", &keys, None, &web);
    let back = app.call("updater.install", json!({"version": "0.1.0"}));
    assert_eq!(back.unwrap_err(), "updates.no_copy");
}

#[test]
fn a_false_notice_or_installer_is_refused() {
    let room = room("maj-fausse");
    let (keys, web) = (pair(), Arc::new(Shelf::default()));
    let app = with(&room, "0.1.0", &keys, None, &web);
    // Signée par quelqu'un d'autre.
    let other = deliver(&room, &pair(), "0.2.0", 1, SCHEMA);
    assert_eq!(check(&app, &other).unwrap_err(), "updates.altered");
    // Un mot changé après la signature.
    let file = deliver(&room, &keys, "0.2.0", 1, SCHEMA);
    let text = fs::read_to_string(&file).unwrap().replace("0.2.0", "0.9.0");
    fs::write(&file, text).unwrap();
    assert_eq!(check(&app, &file).unwrap_err(), "updates.altered");
    // L'installateur absent, puis remplacé par un autre de même taille.
    let file = deliver(&room, &keys, "0.2.0", 1, SCHEMA);
    let installer = room.join("téléchargements/TeraPhoto-0.2.0.exe");
    let body = fs::read(&installer).unwrap();
    fs::remove_file(&installer).unwrap();
    assert_eq!(check(&app, &file).unwrap_err(), "updates.installer_missing");
    fs::write(&installer, vec![b'x'; body.len()]).unwrap();
    check(&app, &file).unwrap();
    answer(&app, true);
    let done = app.call("updater.install", json!({"version": "0.2.0"}));
    assert_eq!(done.unwrap_err(), "updates.altered");
    assert!(app.screen.installed.lock().unwrap().is_empty());
    assert!(names(&room.join("data/updates")).is_empty());
}

#[test]
fn the_site_is_asked_only_on_demand() {
    let room = room("maj-site");
    let (keys, web) = (pair(), Arc::new(Shelf::default()));
    let url = "https://essai.example.com/stable/annonce.teramaj";
    let app = with(&room, "0.1.0", &keys, Some(url), &web);
    assert!(web.asked.lock().unwrap().is_empty());
    let online = |app: &App| app.call("updater.check", json!({"grantId": null}));
    assert_eq!(online(&app).unwrap_err(), "updates.network");
    let body = b"installateur du site".to_vec();
    let put = |name: &str, bytes: Vec<u8>| {
        let at = format!("essai.example.com/stable/{name}");
        web.files.lock().unwrap().insert(at, bytes);
    };
    // La même version, ou une plus ancienne : rien à installer, et ce n'est pas une erreur.
    put("annonce.teramaj", notice(&keys, "0.1.0", 1, SCHEMA, &body));
    assert_eq!(online(&app).unwrap()["found"], Value::Null);
    put("annonce.teramaj", notice(&keys, "0.2.0", 2, SCHEMA, &body));
    put("TeraPhoto-0.2.0.exe", body[1..].to_vec());
    assert_eq!(online(&app).unwrap()["found"]["version"], "0.2.0");
    let install = |app: &App| {
        answer(app, true);
        app.call("updater.install", json!({"version": "0.2.0"}))
    };
    assert_eq!(install(&app).unwrap_err(), "updates.network");
    put("TeraPhoto-0.2.0.exe", body.clone());
    assert_eq!(install(&app).unwrap()["started"], true);
    assert_eq!(
        asked(&app).pop().unwrap(),
        "de 0.1.0 à 0.2.0, Some(\"essai.example.com\"), 0 travaux"
    );
    let launched = app.screen.installed.lock().unwrap().pop().unwrap();
    assert_eq!(fs::read(launched).unwrap(), body);
}

// Diagnostic.

#[test]
fn the_diagnostic_names_nothing_and_is_saved_as_read() {
    let (room, app) = library("diagnostic");
    let work = room.join("Disque de Fatou");
    fs::create_dir_all(&work).unwrap();
    let grant = app.grant(vec![work]).remove(0);
    app.ok("storage.move", json!({"grantId": grant}));
    rate(&app, "Awa 0.png", 4);
    let log = room.join("data/logs/app.log");
    let mut lines = fs::read_to_string(&log).unwrap();
    lines.push_str("2026-12-25T10:00:00.000Z asset.import C:\\Users\\quelqu-un\\Awa 0.png\n");
    lines.push_str("Moussa Ndiaye a ouvert Awa 0.png\n");
    lines.push_str("2026-12-25T10:00:01.000Z export.file errors.disk\n");
    fs::write(&log, lines).unwrap();
    app.ok(
        "project.create",
        json!({"name": "Mariage de Coumba", "note": ""}),
    );

    // Rien à enregistrer tant que rien n'est relu.
    let to = room.join("sorties");
    let grant = app.grant(vec![to.clone()]).remove(0);
    let early = app.call("diagnostics.export", json!({"grantId": grant}));
    assert_eq!(early.unwrap_err(), "errors.not_possible_now");

    let read = app.ok("diagnostics.export", json!({"grantId": null}))["text"].clone();
    let text = read.as_str().unwrap();
    assert!(text.contains("export.file errors.disk") && text.contains("photos image/png : 3"));
    let whole = text.to_lowercase();
    let account = std::env::var("USERNAME").unwrap_or_default().to_lowercase();
    let machine = std::env::var("COMPUTERNAME")
        .unwrap_or_default()
        .to_lowercase();
    let mut private = vec![
        "awa", "moussa", "fatou", "coumba", "mariage", ".png", "c:\\", "\\users",
    ];
    private.extend(
        [account.as_str(), machine.as_str()]
            .iter()
            .filter(|w| w.len() > 2),
    );
    for word in private {
        assert!(!whole.contains(word), "le diagnostic contient « {word} »");
    }
    // Aucune empreinte ni clé : jamais 32 chiffres hexadécimaux de suite.
    let secret = |w: &str| w.len() >= 32 && w.bytes().all(|b| b.is_ascii_hexdigit());
    assert!(
        !whole
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(secret)
    );

    // Le fichier est exactement ce qui vient d'être relu, même si tout a changé depuis.
    rate(&app, "Awa 1.png", 2);
    let saved = app.ok("diagnostics.export", json!({"grantId": grant}));
    assert_eq!(saved["fileName"], "Diagnostic TeraPhoto Studio.txt");
    let file = fs::read_to_string(to.join("Diagnostic TeraPhoto Studio.txt")).unwrap();
    assert_eq!(file.replace("\r\n", "\n"), text);

    app.ok("diagnostics.clear", json!({}));
    let read = app.ok("diagnostics.export", json!({"grantId": null}))["text"].clone();
    assert!(!read.as_str().unwrap().contains("errors.disk"));
}

#[test]
fn leaving_for_good_empties_only_what_is_ours() {
    let (room, app) = library("effacer");
    drop(app);
    let work = room.join("ailleurs");
    for ours in ["store/a.tpr", "jobs/essai/a.tiles", "masks/a.bin"] {
        fs::create_dir_all(work.join(ours).parent().unwrap()).unwrap();
        fs::write(work.join(ours), b"image").unwrap();
    }
    fs::write(work.join("store/notes.txt"), b"mon texte").unwrap();
    let before = fs::read(room.join("photos/Awa 0.png")).unwrap();
    let db = Connection::open(catalog(&room)).unwrap();
    let place = serde_json::to_string(work.to_str().unwrap()).unwrap();
    db.execute(
        "INSERT INTO settings(key, value_json, schema_version, updated_at)
         VALUES ('work_folder', ?1, 1, 0)",
        [place],
    )
    .unwrap();
    drop(db);

    Core::forget(&room.join("data"));
    assert_eq!(names(&work), ["store"]);
    assert_eq!(names(&work.join("store")), ["notes.txt"]);
    assert_eq!(fs::read(room.join("photos/Awa 0.png")).unwrap(), before);
}
