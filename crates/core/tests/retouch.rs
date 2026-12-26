//! Retouche, de la recette au fichier exporté.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::time::Duration;

use common::*;
use rusqlite::Connection;
use serde_json::{Value, json};
use tp_core::Shipped;

#[test]
fn a_photo_is_edited_enlarged_and_exported() {
    let (room, app, id) = one("retouche");
    let original = app.core.thumbnail(id.as_str().unwrap()).unwrap();
    let start = app.recipe(&id);
    assert_eq!(start["snapshot"]["adjustments"], json!({}));
    assert_eq!(start["check"]["size"], json!({"width": 320, "height": 240}));

    let version = app.version();
    let first = app.edit(
        &id,
        json!({"exposure_ev": 0.8, "hsl": {"green": {"saturation": 20}}, "vignette": 0.4,
            "curve_luma": [[0, 0.02], [0.5, 0.55], [1, 1]],
            "rotation_deg": 90, "crop": {"x": 0.25, "y": 0, "width": 0.5, "height": 0.5}}),
    );
    assert_eq!(first["check"]["changes"], json!([]));
    assert_eq!(first["check"]["size"], json!({"width": 120, "height": 160}));
    assert_eq!(app.assets()[0]["edited"], true);
    let edited = app.redrawn(&id, version);
    assert_ne!(edited, original);

    // Même recette : rien de nouveau. Une recette fondée sur une vieille : refusée.
    let same = app.edit(&id, first["snapshot"]["adjustments"].clone());
    assert_eq!(same["snapshot"], first["snapshot"]);
    let stale = json!({"assetId": id, "adjustments": {},
        "expectedRevisionId": start["snapshot"]["revisionId"]});
    let stale = app.call("recipe.commit", stale).unwrap_err();
    assert_eq!(stale, "errors.changed_meanwhile");

    // L'aperçu de la révision, du brouillon et du résultat à la même taille : une seule image.
    let revision = first["snapshot"]["revisionId"].clone();
    let shown = app.view(&id, (120, 160), json!({"revisionId": revision}));
    let draft = json!({"draft": first["snapshot"]["adjustments"]});
    assert_eq!(app.view(&id, (120, 160), draft), shown);
    let before = json!({"revisionId": revision, "untouched": true});
    assert_ne!(app.view(&id, (120, 160), before), shown);
    let frame = json!({"revisionId": revision, "uncropped": true});
    assert_eq!(app.view(&id, (240, 320), frame).len(), 240 * 320 * 4);

    let asset = app.assets().remove(0);
    let result = app.enlarge(&asset, 3);
    let guard = app.ok("guard.get", json!({"artifactId": result}));
    assert_eq!(guard["verdict"], "PASS");
    assert_eq!(
        guard["reasonKeys"],
        json!(["guard.full_protection", "guard.within_limits"])
    );
    let compared = app.ok(
        "compare.resolve",
        json!({"assetId": id, "artifactIds": [result]}),
    );
    let item = &compared["items"][0];
    assert_eq!(
        item["artifact"]["size"],
        json!({"width": 360, "height": 480})
    );
    assert_eq!(item["transform"]["scaleX"], 3.0);

    // Tous les formats de sortie, relus et contrôlés.
    let deep = |format: &str, color: &str| {
        let mut r = rendition(format, Value::Null, color, "all");
        r["bitDepth"] = json!(16);
        r
    };
    let all = json!([
        deep("tiff", "prophoto"),
        deep("png", "adobe_rgb"),
        rendition("webp", Value::Null, "display_p3", "without_gps"),
        rendition("jpeg", json!(92), "adobe_rgb", "none"),
    ]);
    let out = room.join("sorties");
    let done = app.export(&[result], all, &out, "rename");
    assert_eq!(done["report"]["succeeded"], 4, "{done}");
    let ends = ["jpg", "png", "tif", "webp"].map(|e| format!("décor_360x480.{e}"));
    assert_eq!(names(&out), ends);
    let tiff = fs::read(out.join(&ends[2])).unwrap();
    assert!(tiff.starts_with(b"II*\0") || tiff.starts_with(b"MM\0*"));

    // Sans agrandir : la photo retouchée, à sa taille, sort aussi.
    let plan = app.plan(std::slice::from_ref(&asset), Value::Null).unwrap();
    assert_eq!(plan["outputSize"], json!({"width": 120, "height": 160}));
    let job = app.wait(&app.start(&plan)[0]);
    assert_eq!(
        (&job["kind"], &job["state"]),
        (&json!("develop"), &json!("completed"))
    );
    let own = job["artifact"]["artifactId"].clone();
    let png = json!([rendition("png", Value::Null, "srgb", "none")]);
    let done = app.export(&[own], png, &out, "rename");
    assert_eq!(done["report"]["succeeded"], 1, "{done}");
    assert!(names(&out).contains(&"décor_120x160.png".to_owned()));
    let enlarged = &app.assets()[0]["enlargedTo"];
    assert_eq!(*enlarged, json!({"width": 360, "height": 480}));

    // L'historique nomme ce qui a changé ; revenir en arrière ajoute une étape.
    let list = json!({"assetId": id, "cursor": null, "limit": 10});
    let steps = app.ok("recipe.history", list.clone())["items"].clone();
    assert_eq!(steps.as_array().unwrap().len(), 2);
    assert_eq!(
        (&steps[0]["current"], &steps[1]["edits"]),
        (&json!(true), &json!([]))
    );
    let keys = steps[0]["edits"].as_array().unwrap().iter();
    let keys: Vec<_> = keys.map(|e| e["key"].as_str().unwrap()).collect();
    assert_eq!(
        keys,
        [
            "recipe.crop",
            "recipe.curve_luma",
            "recipe.exposure_ev",
            "recipe.hsl.green.saturation",
            "recipe.rotation_deg",
            "recipe.vignette"
        ]
    );
    let back = json!({"assetId": id, "revisionId": steps[1]["revisionId"],
        "expectedRevisionId": steps[0]["revisionId"]});
    let version = app.version();
    let back = app.ok("recipe.restore", back);
    assert_eq!(back["snapshot"]["adjustments"], json!({}));
    assert_eq!(app.assets()[0]["edited"], false);
    app.redrawn(&id, version);
    let steps = app.ok("recipe.history", list)["items"].clone();
    assert_eq!(steps.as_array().unwrap().len(), 3);
    assert_eq!(steps[0]["editCount"], 6);
}

#[test]
fn the_core_holds_the_limits_whoever_asks() {
    let (room, app, id) = one("bornes");
    let hard = json!({"exposure_ev": 4, "sharpen_amount": 0.8, "saturation": 60});
    let check = json!({"assetId": id, "adjustments": hard});
    let check = app.ok("recipe.validate", check);
    assert_eq!(check["changes"].as_array().unwrap().len(), 3);
    let kept = app.edit(&id, hard.clone());
    let limited = json!({"exposure_ev": 2.0, "saturation": 25.0});
    assert_eq!(kept["snapshot"]["adjustments"], limited);

    // Personne sur la photo, et l'utilisateur le confirme : tout le domaine s'ouvre.
    app.nobody(&id, true);
    assert_eq!(app.assets()[0]["coverage"], "CONFIRMED");
    let free = app.edit(&id, hard);
    assert_eq!(
        (&free["check"]["changes"], &free["limits"]["limits"]),
        (&json!([]), &json!([]))
    );
    assert_eq!(free["snapshot"]["adjustments"]["exposure_ev"], 4.0);
    let asset = app.assets().remove(0);
    let result = app.enlarge(&asset, 2);
    let guard = app.ok("guard.get", json!({"artifactId": result}));
    assert_eq!(
        (&guard["coverage"], &guard["reasonKeys"][1]),
        (&json!("CONFIRMED"), &json!("guard.nobody"))
    );

    // Il se dédit : la retouche revient aux bornes, et l'ancien résultat ne sort plus.
    assert_eq!(app.nobody(&id, false)["limited"], 1);
    assert_eq!(app.recipe(&id)["snapshot"]["adjustments"], limited);
    let png = json!([rendition("png", Value::Null, "srgb", "none")]);
    let refused = app.plan_export(&[result], png, &room.join("sorties"));
    assert_eq!(refused.unwrap_err(), "errors.outside_limits");

    // Une recette glissée dans la base par un autre programme ne passe pas non plus.
    let plan = app.plan(&[asset], json!({"mode": "scale", "factor": 2}));
    let db = Connection::open(room.join("data/catalog/catalog.sqlite")).unwrap();
    db.busy_timeout(Duration::from_secs(5)).unwrap();
    let revision = app.recipe(&id)["snapshot"]["revisionId"].clone();
    db.execute(
        "UPDATE revisions SET recipe_json = '{\"deblur\":1.0}' WHERE id = ?1",
        [revision.as_str().unwrap()],
    )
    .unwrap();
    let job = app.wait(&app.start(&plan.unwrap())[0]);
    assert_eq!(
        (&job["state"], &job["errorCode"]),
        (&json!("failed"), &json!("GUARD_REJECTED"))
    );
}

/// Table qui échange le rouge et le bleu.
fn swapped() -> String {
    let corner = |i: u32| format!("{} {} {}\n", i >> 2 & 1, i >> 1 & 1, i & 1);
    let table: String = (0..8).map(corner).collect();
    format!("TITLE \"Échange\"\nLUT_3D_SIZE 2\n{table}")
}

#[test]
fn a_colour_table_is_imported_used_and_removed() {
    let (room, app, id) = one("tables");
    let good = room.join("photos/Film chaud.cube");
    fs::write(&good, swapped()).unwrap();
    let bad = room.join("photos/abîmée.cube");
    fs::write(&bad, "LUT_3D_SIZE 2\n0 0 0\n").unwrap();
    let grants = app.grant(vec![good.clone(), bad]);
    let got = app.ok("profile.import", json!({"grantIds": grants}));
    assert_eq!(got["items"][0]["name"], "Film chaud");
    assert!(got["items"][0]["skinShift"].as_f64().unwrap() > 5.0);
    assert_eq!(got["refused"][0]["reasonKey"], "files.not_a_lut");
    let again = app.grant(vec![good]);
    app.ok("profile.import", json!({"grantIds": again}));
    let list = app.ok("profile.list", json!({}));
    assert_eq!(list["items"].as_array().unwrap().len(), 1);

    let table = got["items"][0]["profileId"].clone();
    let with = |amount: f64| json!({"lut": {"profile_id": table, "amount": amount}});
    let half = app.view(&id, (320, 240), json!({"draft": with(0.5)}));
    let full = app.view(&id, (320, 240), json!({"draft": with(1.0)}));
    let none = app.view(&id, (320, 240), json!({}));
    assert!(full != half && half != none);
    let turned = full.chunks(4).zip(none.chunks(4));
    assert!(turned.clone().all(|(a, b)| a[0].abs_diff(b[2]) <= 1));

    app.edit(&id, with(1.0));
    let list = app.ok("profile.remove", json!({"profileId": table}));
    assert_eq!(list["items"], json!([]));
    // Retirée de la liste, elle reste là pour la photo qui s'en sert.
    app.enlarge(&app.assets()[0], 2);
    let ghost = json!({"lut": {"amount": 1,
        "profile_id": "00000000-0000-4000-8000-00000000000f"}});
    assert_eq!(
        app.try_edit(&id, ghost).unwrap_err(),
        "errors.profile_unknown"
    );
}

/// Trois bandes : un gris sous une lumière chaude, du blanc brûlé, du noir.
fn bands(path: &std::path::Path) {
    let (width, height) = (300u32, 200u32);
    let colour = |x: u32| match x / 100 {
        0 => [200, 182, 158],
        1 => [255; 3],
        _ => [2u8; 3],
    };
    let pixels: Vec<u8> = (0..width * height)
        .flat_map(|i| colour(i % width))
        .collect();
    let mut encoder = png::Encoder::new(fs::File::create(path).unwrap(), width, height);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
}

#[test]
fn the_picker_turns_a_warm_grey_into_a_real_one() {
    let room = room("pipette");
    let photo = room.join("photos/bandes.png");
    bands(&photo);
    let app = open(&room);
    app.import(vec![photo]);
    app.settle();
    let id = app.assets()[0]["assetId"].clone();
    let pick = |a: Value, x: f64, y: f64| {
        let point = json!({"x": x, "y": y, "radius": 0.02, "uncropped": false});
        let request = json!({"assetId": id, "adjustments": a, "point": point});
        app.call("recipe.pickWhite", request)
    };
    let found = pick(json!({}), 0.16, 0.5).unwrap();
    assert_eq!(
        (&found["complete"], &found["temperatureKelvin"]),
        (&json!(true), &Value::Null)
    );
    assert!(
        found["temperatureShift"].as_f64().unwrap() < -10.0,
        "{found}"
    );
    let refusal = |x| pick(json!({}), x, 0.5).unwrap_err();
    assert_eq!(refusal(0.5), "errors.white_burnt");
    assert_eq!(refusal(0.9), "errors.white_dark");
    // Même endroit dans la photo tournée d'un quart de tour, puis dans un cadre serré.
    assert_eq!(pick(json!({"rotation_deg": 90}), 0.5, 0.16).unwrap(), found);
    let crop = json!({"crop": {"x": 0.1, "y": 0.2, "width": 0.2, "height": 0.5}});
    assert_eq!(pick(crop, 0.5, 0.5).unwrap(), found);

    app.nobody(&id, true);
    let chosen = json!({"temperature_shift": found["temperatureShift"], "tint": found["tint"]});
    app.edit(&id, chosen);
    let shown = app.view(
        &id,
        (300, 200),
        json!({"draft": app.recipe(&id)["snapshot"]["adjustments"]}),
    );
    let p = &shown[(100 * 300 + 50) * 4..][..3];
    assert!(
        p.iter().max().unwrap() - p.iter().min().unwrap() <= 1,
        "{p:?}"
    );
}

#[test]
fn a_raw_photo_goes_all_the_way() {
    let raw = root().join(".local/raw/Olympus_SP550UZ.orf");
    if raw_reader().is_none() || !raw.is_file() {
        println!("NON CONTRÔLÉ : LibRaw ou la photo RAW manque");
        return;
    }
    let room = room("raw");
    let photo = room.join("photos/vacances.orf");
    fs::copy(raw, &photo).unwrap();
    let newer = root().join(".local/raw/Fujifilm_X_T30_III.raf");
    fs::copy(newer, room.join("photos/trop récent.raf")).unwrap();
    let app = open(&room);
    let report = app.import(vec![room.join("photos")])["report"].clone();
    assert_eq!(
        (&report["succeeded"], &report["items"][0]["reasonKey"]),
        (&json!(1), &json!("files.raw_unknown"))
    );
    let asset = app.assets().remove(0);
    assert_eq!(asset["mediaType"], "image/x-raw");
    let id = asset["assetId"].clone();
    let state = app.recipe(&id);
    let shot = state["shotKelvin"].as_f64().unwrap();
    let limits = state["limits"]["limits"].as_array().unwrap().clone();
    let light = limits
        .iter()
        .find(|l| l["key"] == "recipe.temperature_kelvin");
    assert_eq!(light.unwrap()["max"], json!(shot + 1500.0));
    let point = json!({"x": 0.5, "y": 0.5, "radius": 0.01, "uncropped": false});
    let picked = json!({"assetId": id, "adjustments": {}, "point": point});
    let picked = app.ok("recipe.pickWhite", picked);
    assert!(
        picked["temperatureKelvin"].as_f64().unwrap() >= 2000.0,
        "{picked}"
    );
    assert_eq!(picked["temperatureShift"], Value::Null);
    app.edit(
        &id,
        json!({"temperature_kelvin": shot + 800.0, "highlights": -40,
        "crop": {"x": 0.4, "y": 0.4, "width": 0.1, "height": 0.1}}),
    );
    let result = app.enlarge(&asset, 2);
    let out = room.join("sorties");
    let r = json!([rendition("jpeg", json!(90), "srgb", "without_gps")]);
    let done = app.export(&[result], r, &out, "rename");
    assert_eq!(done["report"]["succeeded"], 1, "{done}");
    let formats = app.ok("system.capabilities", json!({}))["formats"].clone();
    let formats = formats.as_array().unwrap().iter();
    let mut raw = formats.filter(|f| f["mediaType"] == "image/x-raw");
    assert_eq!(raw.next().unwrap()["read"], true);
}

#[test]
fn a_replaced_raw_reader_is_never_loaded() {
    let room = room("faux-lecteur");
    let fake = room.join("tp-raw.dll");
    fs::write(&fake, b"MZ pas un lecteur").unwrap();
    let mut config = config(&room);
    config.raw = Some(Shipped {
        path: fake,
        sha256: "0".repeat(64),
    });
    let app = try_open(config).unwrap();
    let formats = app.ok("system.capabilities", json!({}))["formats"].clone();
    let raw = formats.as_array().unwrap().iter();
    let raw = raw.clone().find(|f| f["mediaType"] == "image/x-raw");
    assert_eq!(raw.unwrap()["reasonKey"], "files.raw_absent");
    let photo = room.join("photos/a.png");
    picture(&photo, 40, 30, 1);
    assert_eq!(app.import(vec![photo])["report"]["succeeded"], 1);
}

/// La licence du lecteur HEIC permet de le remplacer. Un fichier qui n'est pas ce lecteur ne
/// doit pourtant rien casser.
#[test]
fn a_false_heic_reader_is_harmless() {
    let room = room("faux-heic");
    let engine = worker().0.with_file_name("faux-heic");
    fs::create_dir_all(&engine).unwrap();
    let mut config = config(&room);
    let program = engine.join("tp-photo-engine.exe");
    fs::copy(&config.worker.path, &program).unwrap();
    config.worker.path = program;
    let fake = engine.join("tp-heic.dll");
    fs::write(&fake, b"pas une bibliotheque").unwrap();
    config.heic = Some(Shipped {
        path: fake,
        sha256: "0".repeat(64),
    });
    config.raw = None;
    let app = try_open(config).unwrap();
    let photo = room.join("photos/a.png");
    picture(&photo, 40, 30, 1);
    let iphone = room.join("photos/b.heic");
    fs::copy(root().join("fixtures/images/heic/turn-6.heic"), &iphone).unwrap();
    let report = app.import(vec![photo, iphone])["report"].clone();
    assert_eq!(report["succeeded"], 1);
    assert_eq!(report["items"][0]["reasonKey"], "files.heic_absent");
}

/// Le moteur isolé lit la photo d'iPhone. Sans son lecteur, l'import donne la même raison que
/// les réglages.
#[test]
fn an_iphone_photo_opens_or_the_import_says_why() {
    let room = room("heic");
    for name in ["turn-6", "hdr", "avif"] {
        let from = root().join(format!("fixtures/images/heic/{name}.heic"));
        fs::copy(from, room.join(format!("photos/{name}.heic"))).unwrap();
    }
    let app = open(&room);
    let formats = app.ok("system.capabilities", json!({}))["formats"].clone();
    let formats = formats.as_array().unwrap().iter();
    let mut heic = formats.filter(|f| f["mediaType"] == "image/heic");
    let heic = heic.next().unwrap().clone();
    let report = app.import(vec![room.join("photos")])["report"].clone();
    let items = report["items"].as_array().unwrap();
    let why = |name: &str| {
        let item = items.iter().find(|i| i["name"] == name);
        item.map(|i| i["reasonKey"].clone())
    };
    assert_eq!(why("avif.heic"), Some(json!("files.unsupported")));
    assert_eq!(why("hdr.heic"), Some(json!("files.heic_unusual")));
    if heic["read"] == false {
        println!(
            "NON CONTRÔLÉ : la lecture d'une photo HEIC, {}",
            heic["reasonKey"]
        );
        assert_eq!(why("turn-6.heic"), Some(heic["reasonKey"].clone()));
        assert!(app.assets().is_empty());
        return;
    }
    assert_eq!(why("turn-6.heic"), None);
    let asset = app.assets().remove(0);
    assert_eq!(asset["mediaType"], "image/heic");
    let result = app.enlarge(&asset, 2);
    let r = json!([rendition("jpeg", json!(90), "srgb", "without_gps")]);
    let done = app.export(&[result], r, &room.join("sorties"), "rename");
    assert_eq!(done["report"]["succeeded"], 1, "{done}");
}
