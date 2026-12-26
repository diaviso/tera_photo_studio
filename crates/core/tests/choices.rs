//! Copie choisie, noms exportés, zone montrée, endroit le plus touché (F15, F23, F24, F33).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use serde_json::{Value, json};

fn adjustments(app: &App, id: &Value) -> Value {
    app.recipe(id)["snapshot"]["adjustments"].clone()
}

#[test]
fn only_the_chosen_parts_are_pasted_from_the_copied_step() {
    let (room, app, from) = one("copie-choisie");
    let other = room.join("photos/autre.png");
    scene(&other, 160, 120, 9, 0.0);
    app.import(vec![other]);
    app.settle();
    let all = app.assets().into_iter().map(|a| a["assetId"].clone());
    let to = all.filter(|id| *id != from).collect::<Vec<_>>().remove(0);

    let curve = json!([[0, 0], [0.5, 0.52], [1, 1]]);
    let copied = json!({"exposure_ev": 0.3, "curve_luma": curve, "tint": 4,
        "crop": {"x": 0, "y": 0, "width": 0.5, "height": 1}});
    let copied = app.edit(&from, copied)["snapshot"]["revisionId"].clone();
    // La photo copiée change encore : on colle ce qui a été copié, pas ce qu'elle est devenue.
    app.edit(&from, json!({"exposure_ev": 1.0}));
    app.edit(&to, json!({"contrast": 6, "saturation": 4}));
    let paste = |parts: Value| {
        let source = json!({"kind": "photo", "assetId": from, "revisionId": copied,
            "parts": parts});
        app.call("recipe.spread", json!({"source": source, "assetIds": [to]}))
    };
    let done = paste(json!(["light"])).unwrap();
    assert_eq!((&done["changed"], &done["limited"]), (&json!(1), &json!(0)));
    assert_eq!(
        adjustments(&app, &to),
        json!({"exposure_ev": 0.3, "saturation": 4.0})
    );
    paste(json!(["curves"])).unwrap();
    let now = adjustments(&app, &to);
    assert_eq!(now["curve_luma"][1][1], 0.52);
    assert_eq!(
        (&now["exposure_ev"], &now["tint"]),
        (&json!(0.3), &Value::Null)
    );
    let done = paste(json!(["frame"])).unwrap();
    assert_eq!(adjustments(&app, &to)["crop"]["width"], 0.5);
    app.ok("library.undo", json!({"changeId": done["changeId"]}));
    assert_eq!(adjustments(&app, &to), now);

    // Une étape copiée se recolle aussi sur sa propre photo.
    let source = json!({"kind": "photo", "assetId": from, "revisionId": copied,
        "parts": ["light"]});
    app.ok(
        "recipe.spread",
        json!({"source": source, "assetIds": [from]}),
    );
    assert_eq!(adjustments(&app, &from)["exposure_ev"], 0.3);

    // La politique de la photo d'arrivée passe après : ce qu'elle réduit est compté.
    app.pro(&from);
    let bold = app.edit(&from, json!({"exposure_ev": 3}))["snapshot"]["revisionId"].clone();
    let source = json!({"kind": "photo", "assetId": from, "revisionId": bold,
        "parts": ["light"]});
    let done = app.ok("recipe.spread", json!({"source": source, "assetIds": [to]}));
    assert_eq!((&done["changed"], &done["limited"]), (&json!(1), &json!(1)));
    assert_eq!(done["reduced"], json!(["recipe.exposure_ev"]));
    assert_eq!(adjustments(&app, &to)["exposure_ev"], 2.0);
    assert_eq!(app.recipe(&to)["snapshot"]["identityMode"], "STRICT");

    assert_eq!(paste(json!([])).unwrap_err(), "errors.invalid_request");
    // L'étape copiée doit être une étape de cette photo-là.
    let source = json!({"kind": "photo", "assetId": to, "revisionId": copied,
        "parts": ["light"]});
    let forged = app.call(
        "recipe.spread",
        json!({"source": source, "assetIds": [from]}),
    );
    assert_eq!(forged.unwrap_err(), "errors.revision_unknown");
}

#[test]
fn exported_files_take_the_name_the_user_built() {
    let (room, app, _) = one("noms-choisis");
    let asset = app.assets().remove(0);
    let result = app.enlarge(&asset, 2);
    let out = room.join("sorties");
    std::fs::create_dir_all(&out).unwrap();
    let plan = |template: &str, twice: bool| {
        let png = rendition("png", Value::Null, "srgb", "none");
        let renditions = if twice {
            json!([png, rendition("tiff", Value::Null, "srgb", "none")])
        } else {
            json!([png])
        };
        let grant = app.grant(vec![out.clone()]).remove(0);
        let request = json!({"artifactIds": [result], "renditions": renditions,
            "destinationGrantId": grant, "nameTemplate": template});
        app.call("export.plan", request)
    };
    let made = plan("{index} - {stem} ({width} px)", true).unwrap();
    let items = made["items"].as_array().unwrap().iter();
    let list: Vec<_> = items.map(|i| i["fileName"].as_str().unwrap()).collect();
    assert_eq!(
        list,
        ["001 - décor (640 px).png", "002 - décor (640 px).tif"]
    );

    let made = plan("Tirage {height}", false).unwrap();
    let start = json!({"planId": made["planId"], "planHash": made["planHash"],
        "collision": "rename"});
    let job = app.ok("export.start", start);
    app.wait(&job["jobId"]);
    assert_eq!(names(&out), ["Tirage 480.png"]);

    for bad in ["", "a/b", "..\\{stem}", "{nom}", "{stem", "x:y", "a?"] {
        assert_eq!(
            plan(bad, false).unwrap_err(),
            "errors.invalid_request",
            "{bad}"
        );
    }
    // Deux fichiers ne peuvent pas viser le même nom.
    assert_eq!(plan("Tirage", true).unwrap_err(), "errors.invalid_request");
}

#[test]
fn a_zone_shows_itself_without_touching_the_recipe() {
    let (_room, app, id) = one("zone-montrée");
    app.pro(&id);
    let zone = json!([{"shape": {"kind": "radial", "center": [0.5, 0.5], "radius_x": 0.2,
        "radius_y": 0.2, "angle": 0, "feather": 0.2}, "invert": false, "disabled": true,
        "adjustments": {}}]);
    let draft = json!({"masks": zone});
    let size = (320, 240);
    let before = app.recipe(&id);
    let plain = app.view(&id, size, json!({"draft": draft}));
    let shown = app.view(&id, size, json!({"draft": draft, "mark": 0}));
    let at = |v: &[u8], x: usize, y: usize| -> [u8; 3] {
        let n = (y * 320 + x) * 4;
        [v[n], v[n + 1], v[n + 2]]
    };
    let [r, g, b] = at(&shown, 160, 120);
    assert!(r > 240 && g < 60 && (120..160).contains(&b), "{r} {g} {b}");
    assert_eq!(at(&shown, 4, 4), at(&plain, 4, 4), "hors de la zone");
    assert_ne!(at(&shown, 160, 120), at(&plain, 160, 120));
    assert_eq!(app.recipe(&id), before, "la recette n'en sait rien");

    // Une zone qui n'existe pas ne montre rien ; sans brouillon, la demande n'a pas de sens.
    assert_eq!(
        app.view(&id, size, json!({"draft": draft, "mark": 3})),
        plain
    );
    let request = json!({"assetId": id, "revisionId": null, "artifactId": null, "draft": null,
        "viewport": {"x": 0, "y": 0, "size": {"width": 320, "height": 240},
            "output": {"width": 320, "height": 240}},
        "uncropped": false, "untouched": false, "pane": 0, "generation": 9999, "mark": 0});
    let refused = app.call("preview.request", request).unwrap_err();
    assert_eq!(refused, "errors.invalid_request");
}

#[test]
fn the_check_says_where_a_person_changed_the_most() {
    let (_room, app, id, person) = portrait("endroit", "portrait.png");
    app.pro(&id);
    let everywhere = json!([{"shape": {"kind": "linear", "from": [0, 1.9], "to": [0, 2]},
        "invert": false, "disabled": false, "adjustments": {"exposure_ev": 0.5}}]);
    app.edit(&id, json!({"masks": everywhere}));
    let asset = app.assets().remove(0);
    let plan = app.plan(
        std::slice::from_ref(&asset),
        json!({"mode": "scale", "factor": 2}),
    );
    let job = app.wait(&app.start(&plan.unwrap())[0]);
    assert_eq!(job["state"], "needs_review", "{job}");
    let result = &job["artifact"]["artifactId"];
    let guard = app.guard(result);
    let measures = guard["measures"].as_array().unwrap();
    let worst = measures.iter().find(|m| m["key"] == "guard.colour_max");
    let at = &worst.unwrap()["at"];
    let of = |k: &str| at[k].as_f64().unwrap();
    let (x, y, w, h) = (of("x"), of("y"), of("width"), of("height"));
    assert!(w > 0.0 && h > 0.0 && x + w <= 1.0 + 1e-9 && y + h <= 1.0 + 1e-9);
    // Le carré désigné touche la personne, ou les six pixels protégés autour d'elle, plus une
    // cellule du masque : c'est la marge de `mask::widened`.
    const MARGIN: usize = 7;
    let ((wide, high), _) = grey(&fixture("protection/mask.png"));
    let cells = |from: f64, part: f64, of: u32| {
        let real = f64::from(of);
        let [first, last] = [from * real, ((from + part) * real).ceil()].map(|v| v as usize);
        first.saturating_sub(MARGIN)..(last + MARGIN).min(of as usize)
    };
    let touched = cells(y, h, high)
        .flat_map(|j| cells(x, w, wide).map(move |i| j * wide as usize + i))
        .any(|n| person.get(n) == Some(&true));
    assert!(touched, "{at}");
    for m in measures.iter().filter(|m| m["key"] != "guard.colour_max") {
        assert_eq!(m.get("at"), None, "{m}");
    }
    // Un rapport remis à quelqu'un ne dit pas où est la personne.
    let report = app.ok(
        "provenance.get",
        json!({"artifactId": result, "exportId": null}),
    );
    let told = report["guard"]["measures"].as_array().unwrap();
    assert!(!told.is_empty() && told.iter().all(|m| m.get("at").is_none()));
}
