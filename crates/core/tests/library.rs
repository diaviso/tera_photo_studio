//! Photothèque : rangement, recherche, originaux déplacés, doublons, réglages, sauvegardes.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use common::*;
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tp_core::StartError;

/// Paysage de synthèse : des taches de couleur, très différentes d'une graine à l'autre.
fn scene(path: &Path, width: u32, height: u32, seed: u32, blur: f32) {
    let mut state = u64::from(seed) * 7919 + 17;
    let mut next = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (state >> 40) as f32 / (1u64 << 24) as f32
    };
    let spots: Vec<[f32; 6]> = (0..14).map(|_| std::array::from_fn(|_| next())).collect();
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            let (u, v) = (x as f32 / width as f32, y as f32 / height as f32);
            let mut rgb = [0.35f32; 3];
            for s in &spots {
                let far = ((u - s[0]).powi(2) + (v - s[1]).powi(2)).sqrt();
                // Bord net, ou étalé sur `blur` pixels d'une image de 1000 de large.
                let edge = (0.05 + s[2] * 0.15 - far) * 1000.0 / blur.max(0.5) + 0.5;
                let cover = edge.clamp(0.0, 1.0);
                for c in 0..3 {
                    rgb[c] += (s[3 + c] - rgb[c]) * cover;
                }
            }
            pixels.extend(rgb.map(|c| (c * 255.0) as u8));
        }
    }
    let file = fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
}

impl App {
    fn named(&self, name: &str) -> Value {
        let all = self.assets();
        let found = all.into_iter().find(|a| a["fileName"] == name);
        found.unwrap_or_else(|| panic!("{name} absente"))
    }

    fn ids(&self, names: &[&str]) -> Vec<Value> {
        let id = |n: &&str| self.named(n)["assetId"].clone();
        names.iter().map(id).collect()
    }

    fn overview(&self, project: Value) -> Value {
        self.ok("library.overview", json!({"projectId": project}))
    }

    fn undo(&self, receipt: &Value) {
        self.ok("library.undo", json!({"changeId": receipt["changeId"]}));
    }

    fn rate(&self, names: &[&str], rating: Value, flag: Value) -> Value {
        let request = json!({"assetIds": self.ids(names), "rating": rating, "flag": flag,
            "note": null});
        self.ok("asset.annotate", request)
    }

    fn groups(&self, kind: &str) -> Vec<Value> {
        let request = json!({"projectId": null, "kind": kind, "offset": 0, "limit": 50});
        let list = self.ok("duplicates.list", request);
        assert_eq!(list["total"], list["items"].as_array().unwrap().len());
        list["items"].as_array().unwrap().clone()
    }

    /// Attend la fin des travaux de fond lancés au démarrage.
    fn settle(&self) {
        let started = Instant::now();
        while self.core.unfinished() > 0 || self.overview(Value::Null)["counts"]["unanalyzed"] != 0
        {
            assert!(started.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn library(name: &str) -> (PathBuf, App) {
    let room = room(name);
    let folder = room.join("photos/Été à Dakar/Plage");
    fs::create_dir_all(&folder).unwrap();
    for (i, name) in ["photo 1.png", "photo 2.png", "photo 10.png"]
        .iter()
        .enumerate()
    {
        scene(&room.join("photos").join(name), 320, 240, i as u32, 0.0);
    }
    scene(&folder.join("Cœur d'Awa.png"), 320, 240, 8, 0.0);
    scene(&folder.join("東京.png"), 320, 240, 9, 0.0);
    let app = open(&room);
    let done = app.import(vec![room.join("photos")]);
    assert_eq!(done["report"]["succeeded"], 5, "{done}");
    (room, app)
}

#[test]
fn everything_can_be_arranged_found_and_undone() {
    let (room, app) = library("rangement");
    let all = json!({});
    let sorted = [
        "Cœur d'Awa.png",
        "photo 1.png",
        "photo 2.png",
        "photo 10.png",
        "東京.png",
    ];
    assert_eq!(app.found(all.clone()), sorted);
    let before = app.assets();

    // Recherche sans accent ni majuscule, dans le nom comme dans le dossier.
    assert_eq!(app.found(json!({"text": "COEUR awa"})), ["Cœur d'Awa.png"]);
    assert_eq!(app.found(json!({"text": "ete dakar"})).len(), 2);
    assert_eq!(app.found(json!({"text": "京"})), ["東京.png"]);
    assert!(app.found(json!({"text": "100% _"})).is_empty());

    // Étoiles et choix.
    let stars = app.rate(&["photo 1.png", "photo 2.png"], json!(4), json!("picked"));
    assert_eq!(stars["changed"], 2);
    assert_eq!(
        app.rate(&["photo 1.png"], json!(4), Value::Null)["changeId"],
        Value::Null
    );
    let five = app.rate(&["photo 1.png"], json!(5), Value::Null);
    assert_eq!(app.found(json!({"minRating": 5})), ["photo 1.png"]);
    assert_eq!(app.found(json!({"view": "picked"})).len(), 2);
    assert_eq!(app.found(json!({"flags": ["unmarked"]})).len(), 3);
    // Annuler dans le désordre ne défait pas un changement plus récent.
    app.undo(&stars);
    assert_eq!(app.named("photo 1.png")["rating"], 5);
    assert_eq!(app.named("photo 2.png")["rating"], 0);
    app.undo(&five);
    app.rate(&["photo 1.png"], json!(0), Value::Null);

    // Étiquettes : une seule pour « Plage » et « plage », cherchable.
    let ids = app.ids(&["photo 1.png", "東京.png"]);
    let tag = |add: Value| {
        app.ok(
            "asset.tags",
            json!({"assetIds": ids, "add": add, "remove": []}),
        )
    };
    let tagged = tag(json!(["Marché"]));
    assert_eq!(
        (&tagged["changed"], &tag(json!(["marche"]))["changed"]),
        (&json!(2), &json!(0))
    );
    assert_eq!(
        app.found(json!({"text": "marche"})),
        ["photo 1.png", "東京.png"]
    );
    let tags = app.overview(Value::Null)["tags"].clone();
    assert_eq!(
        (&tags[0]["name"], &tags[0]["count"]),
        (&json!("Marché"), &json!(2))
    );
    assert_eq!(app.found(json!({"tagIds": [tags[0]["tagId"]]})).len(), 2);
    app.undo(&tagged);
    assert!(app.found(json!({"text": "marche"})).is_empty());
    assert_eq!(app.overview(Value::Null)["tags"], json!([]));
    app.ok(
        "asset.tags",
        json!({"assetIds": ids, "add": ["Marché"], "remove": []}),
    );

    // Note, cherchable aussi.
    let note = json!({"assetIds": ids, "rating": null, "flag": null, "note": "À imprimer\nvite"});
    let noted = app.ok("asset.annotate", note);
    assert_eq!(app.found(json!({"text": "imprimer"})).len(), 2);
    app.undo(&noted);

    // Dossiers : la racine commune, puis « Plage » ; aucun chemin.
    let folders = app.overview(Value::Null)["folders"].clone();
    let names: Vec<_> = folders
        .as_array()
        .unwrap()
        .iter()
        .map(|f| &f["name"])
        .collect();
    assert_eq!(names, ["photos", "Plage"]);
    assert_eq!(
        (&folders[0]["count"], &folders[1]["count"]),
        (&json!(5), &json!(2))
    );
    assert_eq!(folders[1]["parentId"], folders[0]["folderId"]);
    assert_eq!(
        app.found(json!({"folderId": folders[1]["folderId"]})).len(),
        2
    );
    assert_eq!(
        app.found(json!({"folderId": folders[0]["folderId"]})).len(),
        5
    );

    // Projet, album rempli à la main, album dynamique.
    let project = app.ok("project.create", json!({"name": "Mariage", "note": ""}));
    let project = project["projectId"].clone();
    let album = json!({"name": "À imprimer", "projectId": project, "query": null});
    let album = app.ok("collection.create", album)["collectionId"].clone();
    let put = |member: bool| {
        let request = json!({"assetIds": ids, "collectionId": album, "member": member});
        app.ok("asset.collections", request)
    };
    let inside = put(true);
    // Ranger dans l'album d'un projet range aussi dans le projet.
    let query = json!({"projectId": project, "collectionId": album});
    assert_eq!(app.found(query.clone()).len(), 2);
    app.undo(&inside);
    assert!(app.found(json!({"projectId": project})).is_empty());
    put(true);
    assert_eq!(put(false)["changed"], 2);
    assert_eq!(app.found(json!({"projectId": project})).len(), 2);
    let smart = json!({"name": "Meilleures", "projectId": null,
        "query": criteria(json!({"minRating": 3}))});
    let smart = app.ok("collection.create", smart);
    assert_eq!(
        (&smart["kind"], &smart["photoCount"]),
        (&json!("smart"), &json!(0))
    );
    app.rate(&["photo 10.png"], json!(3), Value::Null);
    assert_eq!(
        app.found(json!({"collectionId": smart["collectionId"]})),
        ["photo 10.png"]
    );
    let request = json!({"assetIds": ids, "collectionId": smart["collectionId"], "member": true});
    assert_eq!(
        app.call("asset.collections", request).unwrap_err(),
        "errors.smart_album"
    );
    let request = json!({"collectionId": smart["collectionId"], "expectedVersion": 1});
    let gone = app.ok("collection.remove", request);
    assert_eq!(app.overview(Value::Null)["collections"], json!([]));
    app.undo(&gone);
    let kept = app.overview(project.clone())["collections"].clone();
    assert_eq!(kept.as_array().unwrap().len(), 2);

    // Points communs d'une sélection.
    let detail = app.ok(
        "asset.describe",
        json!({"assetIds": app.ids(&["photo 1.png", "photo 10.png"])}),
    );
    assert_eq!(
        (&detail["rating"], &detail["flag"]),
        (&Value::Null, &json!("unmarked"))
    );
    assert_eq!(detail["tags"][0]["count"], 1);
    assert_eq!(detail["projects"][0]["count"], 1);

    // Retrait réversible, puis effacement définitif, réservé aux photos retirées.
    let one = json!({"assetIds": app.ids(&["photo 1.png"])});
    assert_eq!(
        app.call("asset.purge", one.clone()).unwrap_err(),
        "errors.not_removed"
    );
    let removed = app.ok("asset.remove", one.clone());
    assert_eq!(app.found(all.clone()).len(), 4);
    assert_eq!(app.found(json!({"view": "removed"})), ["photo 1.png"]);
    app.undo(&removed);
    assert_eq!(app.found(all.clone()).len(), 5);
    app.ok("asset.remove", one.clone());

    // Tout se retrouve à l'ouverture suivante, sauf l'annulation.
    drop(app);
    let app = open(&room);
    assert_eq!(
        app.found(json!({"view": "removed", "text": "marche"})),
        ["photo 1.png"]
    );
    assert_eq!(app.found(json!({"minRating": 3})), ["photo 10.png"]);
    let old = json!({"changeId": removed["changeId"]});
    assert_eq!(
        app.call("library.undo", old).unwrap_err(),
        "errors.undo_expired"
    );

    // La réimporter la remet, avec ses étiquettes.
    let again = app.import(vec![room.join("photos/photo 1.png")]);
    assert_eq!(again["report"]["succeeded"], 1);
    assert_eq!(app.found(json!({"text": "marche"})).len(), 2);
    assert_eq!(app.found(json!({"view": "last_import"})), ["photo 1.png"]);
    app.enlarge(&app.named("photo 1.png"), 2);
    app.ok("asset.remove", one.clone());
    app.ok("asset.purge", one.clone());
    assert!(app.found(json!({"view": "removed"})).is_empty());
    assert_eq!(
        app.call("asset.describe", one).unwrap_err(),
        "errors.photo_unknown"
    );
    // Aucun original n'a bougé ni changé.
    for a in before {
        let detail = app.call("asset.get", json!({"assetId": a["assetId"]}));
        let name = a["fileName"].as_str().unwrap();
        let folder = room.join("photos");
        let file = if folder.join(name).exists() {
            folder.join(name)
        } else {
            folder.join("Été à Dakar/Plage").join(name)
        };
        if let Ok(d) = detail {
            assert_eq!(d["sha256"], sha(&file));
        }
        assert!(file.exists());
    }
}

#[test]
fn moved_originals_are_found_by_content_only() {
    let (room, app) = library("deplaces");
    let target = room.join("disque");
    fs::create_dir_all(target.join("rangées")).unwrap();
    let from = room.join("photos/photo 1.png");
    let bytes = fs::read(&from).unwrap();
    // Même nom, même taille, un seul octet différent.
    let mut decoy = bytes.clone();
    *decoy.last_mut().unwrap() ^= 1;
    fs::write(target.join("photo 1.png"), decoy).unwrap();
    fs::rename(&from, target.join("rangées/autre nom.png")).unwrap();
    fs::rename(room.join("photos/photo 2.png"), room.join("perdue.dat")).unwrap();
    let id = app.named("photo 1.png")["assetId"].clone();
    app.rate(&["photo 1.png"], json!(5), Value::Null);
    let started = Instant::now();
    while app.found(json!({"view": "missing"})).len() < 2 {
        app.assets();
        assert!(started.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(5));
    }
    let request = json!({"grantIds": app.grant(vec![target.clone()]), "assetIds": []});
    let job = app.ok("asset.relink", request);
    let done = app.wait(&job["jobId"]);
    assert_eq!(done["state"], "completed");
    assert_eq!(
        (&done["report"]["succeeded"], &done["report"]["failed"]),
        (&json!(1), &json!(1))
    );
    let lost = &done["report"]["items"][0];
    assert_eq!(
        (&lost["name"], &lost["reasonKey"]),
        (&json!("photo 2.png"), &json!("files.not_found_there"))
    );
    // Même photo, mêmes étoiles, nouveau nom et nouveau dossier.
    let found = app.ok("asset.get", json!({"assetId": id}));
    assert_eq!(found["summary"]["status"], "available");
    assert_eq!(
        (&found["summary"]["fileName"], &found["summary"]["rating"]),
        (&json!("autre nom.png"), &json!(5))
    );
    let places = json!([{"folderName": "rangées", "fileName": "autre nom.png", "available": true}]);
    assert_eq!(found["places"], places);
    assert_eq!(app.found(json!({"text": "rangees"})), ["autre nom.png"]);
    app.ok("asset.reveal", json!({"assetId": id}));
    let shown = app.screen.revealed.lock().unwrap().pop().unwrap();
    assert!(shown.ends_with("autre nom.png"));
}

#[test]
fn alike_photos_are_proposed_never_decided() {
    let room = room("doublons");
    let photos = room.join("photos");
    fs::create_dir_all(photos.join("copie")).unwrap();
    scene(&photos.join("grande.png"), 1200, 900, 1, 0.0);
    scene(&photos.join("petite.png"), 600, 450, 1, 0.0);
    scene(&photos.join("floue.png"), 1200, 900, 2, 14.0);
    scene(&photos.join("autre.png"), 1200, 900, 3, 0.0);
    fs::copy(photos.join("autre.png"), photos.join("copie/autre (2).png")).unwrap();
    let app = open(&room);
    let done = app.import(vec![photos]);
    assert_eq!(
        (&done["report"]["succeeded"], &done["report"]["skipped"]),
        (&json!(4), &json!(1))
    );
    let copies = app.groups("copies");
    assert_eq!(
        (copies.len(), copies[0]["places"].as_array().unwrap().len()),
        (1, 2)
    );
    let similar = app.groups("similar");
    assert_eq!(similar.len(), 1, "{similar:?}");
    let names: Vec<_> = similar[0]["assets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| &a["fileName"])
        .collect();
    assert_eq!(names, ["grande.png", "petite.png"]);
    assert!(app.groups("series").is_empty());
    assert_eq!(app.found(json!({"signals": ["blurry"]})), ["floue.png"]);
    assert_eq!(app.found(json!({"view": "to_check"})), ["floue.png"]);
    app.rate(&["floue.png"], Value::Null, json!("picked"));
    assert!(app.found(json!({"view": "to_check"})).is_empty());
    let counts = app.overview(Value::Null)["counts"].clone();
    assert_eq!(
        (&counts["copies"], &counts["similar"]),
        (&json!(1), &json!(1))
    );

    let ids = app.ids(&["petite.png", "grande.png"]);
    let request = json!({"assetIds": ids});
    let said = app.ok("duplicates.dismiss", request.clone());
    assert!(app.groups("similar").is_empty());
    assert_eq!(
        app.ok("duplicates.dismiss", request)["changeId"],
        Value::Null
    );
    app.undo(&said);
    assert_eq!(app.groups("similar").len(), 1);
}

fn catalog(room: &Path) -> PathBuf {
    room.join("data/catalog/catalog.sqlite")
}

#[test]
fn settings_last_and_come_back_one_by_one() {
    let room = room("reglages");
    let app = open(&room);
    let origin = app.ok("settings.get", json!({}));
    assert_eq!(origin["welcomed"], false);
    let none = json!({"welcomed": null, "display": null, "library": null, "resources": null,
        "export": null, "backup": null});
    let change = |app: &App, section: &str, value: Value| {
        let mut request = none.clone();
        request[section] = value;
        app.ok("settings.update", request)
    };
    let mut display = origin["display"].clone();
    display["theme"] = json!("light");
    let mut export = origin["export"].clone();
    export["quality"] = json!(75);
    change(&app, "display", display);
    change(&app, "export", export);
    change(&app, "welcomed", json!(true));
    let limit = change(&app, "resources", json!({"storeLimitBytes": 3u64 << 30}));
    assert_eq!(
        app.ok("storage.get", json!({}))["workLimitBytes"],
        3u64 << 30
    );
    drop(app);
    let app = open(&room);
    assert_eq!(app.ok("settings.get", json!({})), limit);
    let reset = app.ok("settings.reset", json!({"sections": ["export"]}));
    assert_eq!(
        (&reset["export"], &reset["display"]["theme"]),
        (&origin["export"], &json!("light"))
    );
    drop(app);

    // Une ligne abîmée ne fait perdre que sa section.
    let db = Connection::open(catalog(&room)).unwrap();
    let sql = "UPDATE settings SET value_json = '{\"theme\": 3}' WHERE key = 'display'";
    assert_eq!(db.execute(sql, []).unwrap(), 1);
    drop(db);
    let app = open(&room);
    let now = app.ok("settings.get", json!({}));
    assert_eq!(
        (&now["display"], &now["welcomed"]),
        (&origin["display"], &json!(true))
    );
}

#[test]
fn work_images_move_and_empty() {
    let (room, app) = library("stockage");
    let asset = app.named("photo 1.png");
    let id = app.enlarge(&asset, 2);
    let used = |app: &App| {
        app.ok("storage.get", json!({}))["workBytes"]
            .as_u64()
            .unwrap()
    };
    assert!(used(&app) > 0);
    let own = app.grant(vec![room.join("data")]).remove(0);
    let refused = app.call("storage.move", json!({"grantId": own}));
    assert_eq!(refused.unwrap_err(), "errors.own_folder");
    let other = room.join("autre disque");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("à moi.txt"), "intact").unwrap();
    let grant = app.grant(vec![other.clone()]).remove(0);
    app.ok("storage.move", json!({"grantId": grant}));
    drop(app);

    let app = open(&room);
    let info = app.ok("storage.get", json!({}));
    assert_eq!(
        (&info["workFolder"], &info["workFolderMissing"]),
        (&json!("autre disque"), &json!(false))
    );
    // L'ancien dossier est vidé ; le résultat se recalcule à l'identique dans le nouveau.
    assert!(!room.join("data/work").exists());
    let png = json!([rendition("png", Value::Null, "srgb", "none")]);
    let done = app.export(&[id], png, &room.join("sorties"), "rename");
    assert_eq!(done["state"], "completed", "{done}");
    assert!(used(&app) > 0);
    let info = app.ok("storage.clear", json!({}));
    assert_eq!(info["workBytes"], 0);
    drop(app);

    // Disque débranché : l'application s'ouvre et le dit.
    let away = room.join("débranché");
    fs::rename(&other, &away).unwrap();
    let app = open(&room);
    assert_eq!(app.ok("storage.get", json!({}))["workFolderMissing"], true);
    app.enlarge(&asset, 3);
    drop(app);
    fs::rename(&away, &other).unwrap();
    let app = open(&room);
    assert_eq!(app.ok("storage.get", json!({}))["workFolderMissing"], false);
    app.ok("storage.move", json!({"grantId": null}));
    drop(app);
    let app = open(&room);
    assert_eq!(app.ok("storage.get", json!({}))["workFolder"], Value::Null);
    // Rien d'autre que nos fichiers n'est parti.
    assert_eq!(names(&other), ["à moi.txt"]);
}

/// Sauvegarde remise en place à la main, comme l'explique le guide : tout revient, vignettes comprises.
#[test]
fn a_backup_put_back_by_hand_finds_its_thumbnails() {
    let (room, app) = library("remise");
    app.settle();
    let photo = json!({"assetIds": app.ids(&["photo 1.png"])});
    app.ok(
        "asset.annotate",
        json!({"assetIds": photo["assetIds"], "rating": 4, "flag": null, "note": null}),
    );
    app.ok("backup.create", json!({"destinationGrantId": null}));
    let id = photo["assetIds"][0].as_str().unwrap().to_owned();
    let thumb = app.core.thumbnail(&id).unwrap();
    drop(app);

    let copies = room.join("data/backups");
    let copy = copies.join(&names(&copies)[0]).join("catalog.sqlite");
    fs::rename(room.join("data/catalog"), room.join("data/catalog ancien")).unwrap();
    fs::create_dir(room.join("data/catalog")).unwrap();
    fs::copy(copy, catalog(&room)).unwrap();

    let app = open(&room);
    let started = Instant::now();
    while app.core.thumbnail(&id).is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "vignette perdue"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    app.settle();
    assert_eq!(app.core.thumbnail(&id).unwrap(), thumb);
    assert_eq!(app.found(json!({"minRating": 4})), ["photo 1.png"]);
    assert_eq!(app.assets().len(), 5);
}

#[test]
fn backups_are_checked_and_compared() {
    let (room, app) = library("sauvegardes");
    let to = room.join("clé USB");
    fs::create_dir_all(&to).unwrap();
    let make =
        |app: &App, grant: Value| app.ok("backup.create", json!({"destinationGrantId": grant}));
    let first = make(&app, Value::Null);
    assert_eq!(
        (&first["photoCount"], &first["schemaVersion"]),
        (&json!(5), &json!(2))
    );
    make(&app, app.grant(vec![to.clone()]).remove(0));
    let list = app.ok("backup.list", json!({}))["items"].clone();
    assert!(list.as_array().unwrap().contains(&first));

    // Une photo de plus, une de moins.
    scene(&room.join("photos/nouvelle.png"), 320, 240, 77, 0.0);
    app.import(vec![room.join("photos/nouvelle.png")]);
    let one = json!({"assetIds": app.ids(&["photo 1.png"])});
    app.ok("asset.remove", one.clone());
    app.ok("asset.purge", one);
    let verify = |id: Value, grant: Value| {
        app.ok("backup.verify", json!({"backupId": id, "grantId": grant}))
    };
    let same = |v: &Value| {
        (
            v["intact"].clone(),
            v["onlyInBackup"].clone(),
            v["onlyNow"].clone(),
        )
    };
    let known = verify(first["backupId"].clone(), Value::Null);
    assert_eq!(same(&known), (json!(true), json!(1), json!(1)));
    let copy = to.join(&names(&to)[0]);
    let chosen = verify(Value::Null, app.grant(vec![copy.clone()]).remove(0));
    assert_eq!(same(&chosen), (json!(true), json!(1), json!(1)));

    // Abîmée, ou d'un autre dossier : refusée, et l'application le dit.
    let file = copy.join("catalog.sqlite");
    let mut bytes = fs::read(&file).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    fs::write(&file, bytes).unwrap();
    let bad = verify(Value::Null, app.grant(vec![copy]).remove(0));
    assert_eq!(
        (&bad["intact"], &bad["reasonKey"]),
        (&json!(false), &json!("backup.damaged"))
    );
    let none = verify(Value::Null, app.grant(vec![room.join("photos")]).remove(0));
    assert_eq!(none["reasonKey"], "backup.no_manifest");
    app.ok("backup.reveal", json!({"backupId": first["backupId"]}));
    drop(app);

    // Copie inachevée : ignorée, puis effacée. Une seule copie par jour.
    let folder = room.join("data/backups");
    fs::create_dir_all(folder.join("TeraPhoto Studio x.partial")).unwrap();
    let app = open(&room);
    let started = Instant::now();
    loop {
        let list = app.ok("backup.list", json!({}))["items"].clone();
        let daily = list
            .as_array()
            .unwrap()
            .iter()
            .filter(|b| b["kind"] == "daily")
            .count();
        if names(&folder).iter().all(|n| !n.ends_with(".partial")) {
            assert_eq!(daily, 0, "une copie demandée le même jour suffit");
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Catalogue tel que la version 0.1 le laissait : `real` existe, les autres photos non.
fn old_catalog(room: &Path, real: &[PathBuf], ghosts: usize) {
    fs::create_dir_all(room.join("data/catalog/thumbs")).unwrap();
    let mut db = Connection::open(catalog(room)).unwrap();
    db.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")
        .unwrap();
    let tx = db.transaction().unwrap();
    let schema = include_str!("../src/schema_1.sql");
    tx.execute_batch(schema).unwrap();
    let sum = tp_image_core::raster::hex(&Sha256::digest(schema));
    tx.execute("INSERT INTO migrations VALUES (1, 0, ?1)", [sum])
        .unwrap();
    let uuid = |kind: u32, i: usize| format!("{kind:08x}-0000-4000-8000-{i:012x}");
    let ghost = |i: usize| {
        let folder = ["Mariage d'Awa", "Été 2026", "Tabaski", "Bureau"][i % 4];
        PathBuf::from(format!(
            r"\\?\C:\Absent\{folder}\{}\IMG_{i:05}.jpg",
            i / 500
        ))
    };
    let paths = real.iter().map(|p| (p.clone(), true));
    let paths = paths.chain((0..ghosts).map(|i| (ghost(i), false)));
    for (i, (path, exists)) in paths.enumerate() {
        let (sha, bytes, modified) = if exists {
            let meta = fs::metadata(&path).unwrap();
            let at = meta.modified().unwrap();
            let at = at.duration_since(std::time::UNIX_EPOCH).unwrap();
            (sha(&path), meta.len(), at.as_millis() as i64)
        } else {
            (format!("{i:064x}"), 1000 + i as u64, 0)
        };
        let (asset, revision) = (uuid(1, i), uuid(2, i));
        tx.prepare_cached(
            "INSERT INTO assets VALUES (NULL, ?1, ?2, ?3, 'image/png', 320, 240, 1, 8, 0, 0,
             NULL, ?4, ?5)",
        )
        .unwrap()
        .execute((
            &asset,
            sha,
            bytes,
            &revision,
            1_700_000_000_000i64 + i as i64,
        ))
        .unwrap();
        tx.prepare_cached("INSERT INTO revisions VALUES (?1, ?2, NULL, '{}', '', 'STRICT', 0)")
            .unwrap()
            .execute((&revision, &asset))
            .unwrap();
        let path = path.to_str().unwrap();
        let name = path.rsplit('\\').next().unwrap();
        tx.prepare_cached(
            "INSERT INTO asset_locations VALUES (NULL, ?1, ?2, ?3, ?4, 'x', ?5, ?6, 0)",
        )
        .unwrap()
        .execute((&asset, path, path.to_lowercase(), name, bytes, modified))
        .unwrap();
    }
    tx.pragma_update(None, "user_version", 1).unwrap();
    tx.commit().unwrap();
}

#[test]
fn a_catalogue_of_ten_thousand_from_the_first_version() {
    let room = room("ancien");
    let real: Vec<_> = (0..3)
        .map(|i| room.join(format!("photos/réelle {i}.png")))
        .collect();
    for (i, path) in real.iter().enumerate() {
        scene(path, 320, 240, i as u32, 0.0);
    }
    old_catalog(&room, &real, 10_000);
    let before = fs::read(catalog(&room)).unwrap();
    let started = Instant::now();
    let app = open(&room);
    println!("mise à niveau de 10 003 photos : {:?}", started.elapsed());
    // L'ancien catalogue est gardé tel quel dans une copie, qui dit d'où elle vient.
    let copies = app.ok("backup.list", json!({}))["items"].clone();
    let copy = &copies[0];
    assert_eq!(
        (&copy["kind"], &copy["schemaVersion"], &copy["photoCount"]),
        (&json!("migration"), &json!(1), &json!(10_003))
    );
    let check = app.ok(
        "backup.verify",
        json!({"backupId": copy["backupId"], "grantId": null}),
    );
    assert_eq!(
        (&check["intact"], &check["onlyNow"]),
        (&json!(true), &json!(0))
    );
    assert!(before.len() > 1 << 20 && !room.join("data/catalog/catalog.next.sqlite").exists());

    // Les photos présentes sont analysées toutes seules, vignette comprise.
    app.settle();
    let request = json!({"assetId": "00000001-0000-4000-8000-000000000000"});
    let detail = app.ok("asset.get", request);
    assert!(
        detail["analysis"]["brightness"].as_f64().unwrap() > 0.1,
        "{detail}"
    );
    assert!(
        app.core
            .thumbnail("00000001-0000-4000-8000-000000000000")
            .is_some()
    );

    // Dix mille photos : chaque réponse reste sous 300 ms (doc 13).
    let timed = |what: &str, run: &dyn Fn() -> usize, want: usize| {
        let mut slowest = Duration::ZERO;
        for _ in 0..5 {
            let started = Instant::now();
            assert_eq!(run(), want, "{what}");
            slowest = slowest.max(started.elapsed());
        }
        println!("{what} : {slowest:?}");
        assert!(slowest < Duration::from_millis(300), "{what} : {slowest:?}");
    };
    let total =
        |query: Value, sort: &str, offset: u32| app.list(query, sort, offset, 200).1 as usize;
    timed("fin de liste", &|| total(json!({}), "name", 9_900), 10_003);
    timed(
        "recherche",
        &|| total(json!({"text": "tabaski 00042"}), "name", 0),
        1,
    );
    timed(
        "recherche large",
        &|| total(json!({"text": "mariage"}), "taken", 0),
        2_500,
    );
    timed(
        "introuvables",
        &|| total(json!({"view": "missing"}), "imported", 5_000),
        10_000,
    );
    let folders = app.overview(Value::Null)["folders"].clone();
    let deep = folders
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "Tabaski")
        .unwrap();
    timed(
        "dossier",
        &|| total(json!({"folderId": deep["folderId"]}), "name", 0),
        2_500,
    );
    timed(
        "vue d'ensemble",
        &|| app.overview(Value::Null)["counts"]["all"].as_u64().unwrap() as usize,
        10_003,
    );
    let select = json!({"query": criteria(json!({})), "sort": "name", "descending": false,
        "offset": 0, "limit": 10_000});
    let ids = app.ok("asset.select", select)["assetIds"].clone();
    let started = Instant::now();
    let request = json!({"assetIds": ids, "rating": 3, "flag": "picked", "note": null});
    let receipt = app.ok("asset.annotate", request);
    let request = json!({"assetIds": ids, "add": ["Tout"], "remove": []});
    let tagged = app.ok("asset.tags", request);
    println!(
        "10 000 photos notées et étiquetées : {:?}",
        started.elapsed()
    );
    assert_eq!(
        (&receipt["changed"], &tagged["changed"]),
        (&json!(10_000), &json!(10_000))
    );
    let started = Instant::now();
    app.undo(&tagged);
    app.undo(&receipt);
    println!("annulé : {:?}", started.elapsed());
    assert_eq!(total(json!({"minRating": 1}), "name", 0), 0);
}

/// Processus tué pendant une mise à niveau ou une copie : rejoué par `killed_while_saving`.
#[test]
#[ignore = "lancé par killed_while_saving"]
fn child_saves_until_killed() {
    let Some(room) = std::env::var_os("TP_ROOM").map(PathBuf::from) else {
        return;
    };
    let app = open(&room);
    loop {
        app.ok("backup.create", json!({"destinationGrantId": null}));
    }
}

#[test]
fn killed_while_saving() {
    let room = room("coupure-copie");
    worker();
    let kill_after = |ms: u64| {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "child_saves_until_killed", "--ignored"])
            .env("TP_ROOM", &room)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(ms));
        child.kill().unwrap();
        child.wait().unwrap();
    };
    old_catalog(&room, &[], 6_000);
    let read = |sql: &str| -> String {
        let db = Connection::open(catalog(&room)).unwrap();
        db.query_row(sql, [], |r| r.get::<_, rusqlite::types::Value>(0))
            .map(|v| format!("{v:?}"))
            .unwrap()
    };
    // De plus en plus tard, jusqu'à traverser toute la mise à niveau, puis les copies.
    let mut seen = std::collections::BTreeSet::new();
    let mut wait = 60;
    let mut after = 0;
    while after < 4 {
        kill_after(wait);
        let version = read("PRAGMA user_version");
        seen.insert(version.clone());
        assert_eq!(read("PRAGMA integrity_check"), "Text(\"ok\")");
        assert_eq!(read("SELECT count(*) FROM assets"), "Integer(6000)");
        if version == "Integer(2)" {
            after += 1;
        }
        wait += 70;
        assert!(wait < 8_000, "la mise à niveau n'aboutit jamais");
    }
    assert_eq!(
        seen.len(),
        2,
        "aucune coupure avant la mise à niveau : {seen:?}"
    );
    let started = Instant::now();
    let app = loop {
        match try_open(config(&room)) {
            Ok(app) => break app,
            Err(StartError::AlreadyOpen) if started.elapsed() < Duration::from_secs(5) => {}
            Err(e) => panic!("{e}"),
        }
    };
    let copies = app.ok("backup.list", json!({}))["items"].clone();
    for copy in copies.as_array().unwrap() {
        let request = json!({"backupId": copy["backupId"], "grantId": null});
        let check = app.ok("backup.verify", request);
        assert_eq!(
            (&check["intact"], &copy["photoCount"]),
            (&json!(true), &json!(6_000))
        );
    }
    println!("{} copies, toutes saines", copies.as_array().unwrap().len());
}
