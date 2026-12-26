//! Modes de protection : qui les change, ce qu'ils permettent, ce qui sort (docs 05 et 19).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::*;
use rusqlite::Connection;
use serde_json::{Value, json};

fn png() -> Value {
    json!([rendition("png", Value::Null, "srgb", "none")])
}

/// Mode, parenté et contenu de chaque étape, de la plus récente à la plus ancienne.
fn steps(app: &App, id: &Value) -> Vec<(String, String)> {
    let list = json!({"assetId": id, "cursor": null, "limit": 50});
    let list = app.ok("recipe.history", list)["items"].clone();
    let word = |v: &Value| v.as_str().unwrap().to_owned();
    let items = list.as_array().unwrap().iter();
    items
        .map(|s| (word(&s["kind"]), word(&s["identityMode"])))
        .collect()
}

fn keys(list: &Value) -> Vec<String> {
    let items = list.as_array().unwrap().iter();
    items.map(|c| c["key"].as_str().unwrap().into()).collect()
}

#[test]
fn a_weaker_mode_asks_and_a_stronger_one_brings_back() {
    let (room, app, id) = one("modes");
    assert_eq!(app.recipe(&id)["snapshot"]["identityMode"], "STRICT");

    // Boîte fermée ou refusée : rien n'a changé.
    let before = app.recipe(&id);
    let refused = app.try_mode(&id, "PRO").unwrap();
    assert_eq!(refused["applied"], false);
    assert_eq!(refused["state"], before);
    assert_eq!(app.recipe(&id), before);
    assert_eq!(app.asked(), ["décor.png : Strict vers Pro"]);

    app.answer(true);
    let pro = app.try_mode(&id, "PRO").unwrap();
    assert_eq!(
        (&pro["applied"], &pro["changes"]),
        (&json!(true), &json!([]))
    );
    assert_eq!(pro["state"]["snapshot"]["identityMode"], "PRO");
    assert_eq!(
        app.ok("asset.get", json!({"assetId": id}))["identityMode"],
        "PRO"
    );
    assert_eq!(app.asked().len(), 1);
    // Le mode déjà choisi ne demande rien et n'ajoute rien.
    assert_eq!(app.try_mode(&id, "PRO").unwrap()["applied"], true);
    assert_eq!(
        steps(&app, &id),
        pairs(&[("mode", "PRO"), ("edit", "STRICT")])
    );

    // Ce que Strict refuse.
    let bold = json!({"exposure_ev": 3, "saturation": 60, "sharpen_amount": 0.15,
        "denoise_luma": 0.5, "crop": {"x": 0, "y": 0, "width": 0.5, "height": 1}});
    let kept = app.edit(&id, bold.clone());
    assert_eq!(kept["check"]["changes"], json!([]));
    let pro_step = kept["snapshot"]["revisionId"].clone();

    // Renforcer : sans question, et l'écran sait ce qui a été réduit.
    let strict = app.try_mode(&id, "STRICT").unwrap();
    assert!(app.asked().is_empty());
    let found = keys(&strict["changes"]);
    for name in [
        "exposure_ev",
        "saturation",
        "sharpen_amount",
        "denoise_luma",
    ] {
        assert!(
            found.contains(&format!("recipe.{name}")),
            "{name} : {found:?}"
        );
    }
    let exposure = strict["changes"].as_array().unwrap().iter();
    let mut exposure = exposure.filter(|c| c["key"] == "recipe.exposure_ev");
    let exposure = exposure.next().unwrap();
    assert_eq!(
        (&exposure["asked"], &exposure["kept"]),
        (&json!(3.0), &json!(2.0))
    );
    let limited = strict["state"]["snapshot"]["adjustments"].clone();
    assert_eq!(limited["crop"]["width"], 0.5);
    assert_eq!(limited.get("sharpen_amount"), None);

    // L'étape Pro reste dans l'historique. La reprendre ne ramène ni son mode, ni ses excès.
    let now = strict["state"]["snapshot"]["revisionId"].clone();
    let back = json!({"assetId": id, "revisionId": pro_step, "expectedRevisionId": now});
    let back = app.ok("recipe.restore", back);
    assert_eq!(back["snapshot"]["identityMode"], "STRICT");
    assert_eq!(back["snapshot"]["adjustments"], limited);

    // Une demande fondée sur un état dépassé, un mode sans moteur, une demande forgée.
    let old = json!({"assetId": id, "mode": "PRO", "expectedRevisionId": pro_step});
    let old = app.call("identity.setMode", old).unwrap_err();
    assert_eq!(old, "errors.changed_meanwhile");
    let ghost = app.try_mode(&id, "RESTORATION").unwrap_err();
    assert_eq!(ghost, "errors.restoration_unavailable");
    for extra in ["confirmed", "force", "token"] {
        let current = app.recipe(&id)["snapshot"]["revisionId"].clone();
        let mut r = json!({"assetId": id, "mode": "PRO", "expectedRevisionId": current});
        r[extra] = json!(true);
        let refused = app.call("identity.setMode", r).unwrap_err();
        assert_eq!(refused, "errors.invalid_request", "{extra}");
    }
    assert!(
        app.asked().is_empty(),
        "aucune boîte pour une demande refusée"
    );

    // Ni une recette, ni un import, ni un lot ne portent un mode.
    let current = app.recipe(&id)["snapshot"]["revisionId"].clone();
    for field in ["identityMode", "mode", "policyMode"] {
        let mut r = json!({"assetId": id, "expectedRevisionId": current, "adjustments": {}});
        r[field] = json!("PRO");
        assert_eq!(
            app.call("recipe.commit", r).unwrap_err(),
            "errors.invalid_request"
        );
        let r = app.try_edit(&id, json!({field: "PRO"}));
        assert_eq!(r.unwrap_err(), "errors.invalid_request");
        let mut r = json!({"assetIds": [id], "dimension": {"mode": "scale", "factor": 2},
            "workflow": {"workflowId": "classic-upscale", "version": 1}, "upscaleOnly": true});
        r[field] = json!("PRO");
        assert_eq!(
            app.call("batch.plan", r).unwrap_err(),
            "errors.invalid_request"
        );
    }
    let photo = room.join("photos/autre.png");
    scene(&photo, 64, 48, 7, 0.0);
    app.import(vec![photo]);
    let mode = |a: &Value| app.recipe(&a["assetId"])["snapshot"]["identityMode"].clone();
    assert!(app.assets().iter().all(|a| mode(a) == "STRICT"));
}

#[test]
fn a_question_stands_alone_and_an_old_answer_changes_nothing() {
    let (_room, app, id) = one("question");
    app.answer(true);
    let held = app.screen.hold.lock().unwrap();
    std::thread::scope(|s| {
        let first = s.spawn(|| app.try_mode(&id, "PRO"));
        while app.screen.questions.lock().unwrap().is_empty() {
            std::thread::sleep(Duration::from_millis(2));
        }
        // Une page pressée n'empile pas les boîtes ; le reste de l'application répond.
        let again = app.try_mode(&id, "PRO").unwrap_err();
        assert_eq!(again, "errors.question_open");
        app.edit(&id, json!({"exposure_ev": 0.5}));
        drop(held);
        // La photo a changé pendant que la question était affichée.
        let first = first.join().unwrap().unwrap_err();
        assert_eq!(first, "errors.changed_meanwhile");
    });
    assert_eq!(app.recipe(&id)["snapshot"]["identityMode"], "STRICT");
    assert_eq!(app.asked().len(), 1);
}

#[test]
fn a_documentary_photo_refuses_what_is_forged_and_leaves_by_a_variant() {
    let (room, app, id) = one("documentaire");
    app.edit(
        &id,
        json!({"exposure_ev": 1.5, "hsl": {"green": {"saturation": 20}},
        "crop": {"x": 0, "y": 0, "width": 0.5, "height": 1}}),
    );
    // Plus protecteur que Strict : pas de question, mais la liste de ce qui a été réduit.
    let doc = app.try_mode(&id, "DOCUMENTARY").unwrap();
    assert!(app.asked().is_empty());
    assert_eq!(
        keys(&doc["changes"]),
        ["recipe.exposure_ev", "recipe.hsl.green.saturation"]
    );
    let kept = doc["state"]["snapshot"].clone();
    assert_eq!(kept["adjustments"]["exposure_ev"], 1.0);

    // Personne sur la photo : le verrou tient quand même.
    app.nobody(&id, true);
    let zone = json!([{"shape": {"kind": "linear", "from": [0, 0], "to": [0, 1]},
        "invert": false, "disabled": false, "adjustments": {"exposure_ev": 0.1}}]);
    let table = "00000000-0000-4000-8000-00000000000f";
    for forged in [
        json!({"sharpen_amount": 0.01}),
        json!({"deblur": 0.01}),
        json!({"local_contrast": 5}),
        json!({"dehaze": 0.1}),
        json!({"moire": 0.1}),
        json!({"grain": {"amount": 0.1, "seed": 1}}),
        json!({"hsl": {"red": {"hue": 1}}}),
        json!({"masks": zone}),
        json!({"exposure_ev": 0.1, "vignette": 0.1}),
        json!({"split_tone": {"shadows": {"hue": 30, "saturation": 5},
            "highlights": {"hue": 30, "saturation": 0}, "balance": 0}}),
        json!({"denoise_luma": 0.1}),
        json!({"perspective": {"vertical": 5, "horizontal": 0}}),
    ] {
        let refused = app.try_edit(&id, forged.clone()).unwrap_err();
        assert!(
            ["errors.documentary_forbidden", "errors.invalid_request"].contains(&&*refused),
            "{forged} : {refused}"
        );
        let r = json!({"assetId": id, "adjustments": forged});
        if let Ok(check) = app.call("recipe.validate", r) {
            assert_eq!(check["decision"]["action"], "deny", "{forged}");
            assert_eq!(
                check["decision"]["reasonKeys"][0],
                "guard.documentary_forbids"
            );
        }
        assert_eq!(app.recipe(&id)["snapshot"], kept, "rien n'est enregistré");
    }
    // Ce qui n'existe pas dans le contrat ne s'invente pas.
    for ghost in [
        "inpaint",
        "remove_object",
        "face_restore",
        "relight",
        "expand",
    ] {
        let refused = app
            .try_edit(&id, json!({ghost: {"strength": 1}}))
            .unwrap_err();
        assert_eq!(refused, "errors.invalid_request", "{ghost}");
    }
    let refused = app.try_edit(&id, json!({"lut": {"profile_id": table, "amount": 1}}));
    assert!(refused.is_err());

    // Une recette glissée dans le catalogue par un autre programme ne se calcule pas.
    let asset = app.assets().remove(0);
    let result = app.enlarge(&asset, 2);
    let db = Connection::open(room.join("data/catalog/catalog.sqlite")).unwrap();
    db.busy_timeout(Duration::from_secs(5)).unwrap();
    let revision = kept["revisionId"].as_str().unwrap();
    let slip = |recipe: &str| {
        let sql = "UPDATE revisions SET recipe_json = ?2 WHERE id = ?1";
        db.execute(sql, (revision, recipe)).unwrap();
    };
    let good: String = db
        .query_row(
            "SELECT recipe_json FROM revisions WHERE id = ?1",
            [revision],
            |r| r.get(0),
        )
        .unwrap();
    slip("{\"deblur\":0.2}");
    let plan = app
        .plan(&[asset], json!({"mode": "scale", "factor": 2}))
        .unwrap();
    let job = app.wait(&app.start(&plan)[0]);
    assert_eq!(
        (&job["state"], &job["errorCode"]),
        (&json!("failed"), &json!("GUARD_REJECTED"))
    );
    let out = room.join("sorties");
    let result = std::slice::from_ref(&result);
    let refused = app.plan_export(result, png(), &out).unwrap_err();
    assert_eq!(refused, "errors.outside_limits");
    slip(&good);
    app.plan_export(result, png(), &out).unwrap();

    // En sortir : une question, et une variante. L'étape documentaire reste telle quelle.
    assert_eq!(app.try_mode(&id, "STRICT").unwrap()["applied"], false);
    app.answer(true);
    let out = app.try_mode(&id, "STRICT").unwrap();
    assert_eq!(out["applied"], true);
    assert_eq!(app.asked().len(), 2);
    let list = steps(&app, &id);
    assert_eq!(
        list[..2],
        pairs(&[("variant", "STRICT"), ("mode", "DOCUMENTARY")])
    );
    let again: String = db
        .query_row(
            "SELECT recipe_json FROM revisions WHERE id = ?1",
            [revision],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(again, good);
}

#[test]
fn a_result_of_a_weaker_mode_does_not_leave() {
    let (room, app, id) = one("plus-faible");
    let out = room.join("sorties");
    app.pro(&id);
    app.edit(&id, json!({"exposure_ev": 1}));
    let asset = app.assets().remove(0);
    let result = app.enlarge(&asset, 2);
    let guard = app.guard(&result);
    assert_eq!(
        (
            &guard["identityMode"],
            &guard["verdict"],
            &guard["blockedKey"]
        ),
        (&json!("PRO"), &json!("PASS"), &Value::Null)
    );
    let queued = app.plan(
        std::slice::from_ref(&asset),
        json!({"mode": "scale", "factor": 2}),
    );
    let export = app
        .plan_export(std::slice::from_ref(&result), png(), &out)
        .unwrap();

    app.try_mode(&id, "STRICT").unwrap();
    assert_eq!(app.guard(&result)["blockedKey"], "errors.weaker_mode");
    let refused = app.plan_export(std::slice::from_ref(&result), png(), &out);
    assert_eq!(refused.unwrap_err(), "errors.weaker_mode");
    // Un export préparé avant le changement ne passe pas non plus.
    let start = json!({"planId": export["planId"], "planHash": export["planHash"],
        "collision": "rename"});
    let job = app.wait(&app.ok("export.start", start)["jobId"]);
    assert_eq!(
        (&job["state"], &job["errorCode"]),
        (&json!("failed"), &json!("GUARD_REJECTED"))
    );
    let job = app.wait(&app.start(&queued.unwrap())[0]);
    assert_eq!(job["errorCode"], "GUARD_REJECTED", "{job}");
    assert!(names(&out).is_empty());

    // Revenir en Pro, en le confirmant, le rend de nouveau exportable.
    app.pro(&id);
    assert_eq!(app.guard(&result)["blockedKey"], Value::Null);
    app.export(&[result], png(), &out, "rename");
    assert_eq!(names(&out).len(), 1);
}

/// Fichier de seize bits d'un résultat, lu sans l'application.
fn exported(room: &Path, app: &App, result: &Value, name: &str) -> Vec<u16> {
    let out = room.join("sorties").join(name);
    fs::create_dir_all(&out).unwrap();
    let mut deep = rendition("png", Value::Null, "prophoto", "none");
    deep["bitDepth"] = json!(16);
    app.export(std::slice::from_ref(result), json!([deep]), &out, "rename");
    let file = out.join(&names(&out)[0]);
    let decoder = png::Decoder::new(std::io::BufReader::new(fs::File::open(file).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut bytes).unwrap();
    let (pairs, _) = bytes.as_chunks();
    pairs.iter().map(|b| u16::from_be_bytes(*b)).collect()
}

/// Un dégradé qui couvre toute la photo.
fn everywhere(adjustments: Value) -> Value {
    json!([{"shape": {"kind": "linear", "from": [0, 1.9], "to": [0, 2]},
        "invert": false, "disabled": false, "adjustments": adjustments}])
}

#[test]
fn in_strict_a_person_keeps_every_bit_down_to_the_file() {
    let (room, app, id, person) = portrait("strict-personne", "portrait.png");
    let common = json!({"exposure_ev": 0.4, "contrast": 12, "denoise_luma": 0.2});
    let mut local = common.clone();
    local["sharpen_amount"] = json!(0.2);
    local["deblur"] = json!(0.3);
    local["masks"] = everywhere(json!({"exposure_ev": 1.5, "saturation": 30}));

    let state = app.edit(&id, local.clone());
    assert_eq!(state["check"]["changes"], json!([]));
    let decision = json!({"action": "use_conservative", "reasonKeys": ["guard.people_spared"]});
    assert_eq!(state["check"]["decision"], decision);
    let asset = app.assets().remove(0);
    let with = app.enlarge(&asset, 2);
    let guard = app.guard(&with);
    assert_eq!(
        (
            &guard["verdict"],
            &guard["action"],
            &guard["zone"],
            &guard["measures"]
        ),
        (
            &json!("PASS"),
            &json!("use_conservative"),
            &json!("people"),
            &json!([])
        )
    );
    assert_eq!(
        guard["reasonKeys"],
        json!([
            "guard.full_protection",
            "guard.within_limits",
            "guard.people_spared"
        ])
    );
    let masks = names(&room.join("data/catalog/masks"));
    let stored = masks[0].strip_suffix(".mask").unwrap();
    assert_eq!(guard["maskSha256"], stored);

    app.edit(&id, common);
    let without = app.enlarge(&asset, 2);
    assert_eq!(app.guard(&without)["action"], "allow");
    let (with, without) = (
        exported(&room, &app, &with, "avec"),
        exported(&room, &app, &without, "sans"),
    );
    let (mut inside, mut moved) = (0, 0);
    for (n, (a, b)) in with.chunks(3).zip(without.chunks(3)).enumerate() {
        let (x, y) = (n % 960, n / 960);
        if person[y / 2 * 480 + x / 2] {
            inside += 1;
            assert_eq!(a, b, "({x}, {y}) : la personne a changé");
        } else {
            moved += u32::from(a != b);
        }
    }
    assert!(inside > 70_000 && moved > 400_000, "{inside} et {moved}");

    // L'aperçu suit la même règle.
    let size = (480, 320);
    let shown = |a: &Value| app.view(&id, size, json!({"draft": a}));
    let (with, without) = (
        shown(&local),
        shown(&app.recipe(&id)["snapshot"]["adjustments"]),
    );
    let differ = |n: usize| with[n * 4..n * 4 + 4] != without[n * 4..n * 4 + 4];
    assert!((0..480 * 320).all(|n| !person[n] || !differ(n)));
    assert!((0..480 * 320).filter(|n| differ(*n)).count() > 100_000);
}

/// La protection suit la photo tournée, retournée, recadrée, agrandie ou réduite (I07).
#[test]
fn a_person_is_followed_when_the_photo_is_turned_or_resized() {
    let (room, app, id, person) = portrait("strict-geometrie", "portrait.png");
    // La carte, traitée comme une photo, montre où la personne se retrouve.
    let shape = room.join("photos/carte.png");
    let white: Vec<u8> = person.iter().map(|p| 255 * u8::from(*p)).collect();
    write_grey(&shape, (480, 320), &white);
    app.import(vec![shape]);
    app.settle();
    let assets = app.assets();
    let shape = assets
        .iter()
        .find(|a| a["fileName"] == "carte.png")
        .unwrap();
    let common = json!({"exposure_ev": 0.4});
    let local = json!({"exposure_ev": 0.4, "sharpen_amount": 0.2, "deblur": 0.3,
        "masks": everywhere(json!({"exposure_ev": 1.5}))});

    for (n, (frame, edge)) in [
        (json!({"rotation_deg": 7.3}), 900),
        (json!({"rotation_deg": 97.5, "flip_horizontal": true}), 640),
        (
            json!({"crop": {"x": 0.21, "y": 0.13, "width": 0.61, "height": 0.7}}),
            1000,
        ),
        (
            json!({"rotation_deg": -2, "perspective": {"vertical": 3, "horizontal": 1}}),
            480,
        ),
        (json!({}), 240),
    ]
    .iter()
    .enumerate()
    {
        let make = |id: &Value, recipe: &Value, name: &str| {
            let mut recipe = recipe.clone();
            for (key, value) in frame.as_object().unwrap() {
                recipe[key] = value.clone();
            }
            app.edit(id, recipe);
            let request = json!({"assetIds": [id], "upscaleOnly": false,
                "dimension": {"mode": "long_edge", "pixels": edge},
                "workflow": {"workflowId": "classic-upscale", "version": 1}});
            let plan = app.ok("batch.plan", request);
            let result = app.result(&app.start(&plan)[0]);
            exported(&room, &app, &result, &format!("{n}-{name}"))
        };
        let with = make(&id, &local, "avec");
        let without = make(&id, &common, "sans");
        let shape = make(&shape["assetId"], &json!({}), "carte");
        assert_eq!((with.len(), shape.len()), (without.len(), without.len()));
        let (mut inside, mut moved) = (0, 0);
        let pixels = with.chunks(3).zip(without.chunks(3)).zip(shape.chunks(3));
        for ((a, b), held) in pixels {
            if held[0] >= u16::MAX / 2 {
                inside += 1;
                assert_eq!(a, b, "{frame} : la personne a changé");
            } else {
                moved += usize::from(a != b);
            }
        }
        let total = with.len() / 3;
        assert!(
            inside > total / 10 && moved > total / 3,
            "{frame} : {inside} et {moved}"
        );
    }
}

#[test]
fn a_pro_result_far_from_the_photo_waits_for_the_user() {
    let (room, app, id, _) = portrait("pro-avis", "portrait.png");
    let out = room.join("sorties");
    app.pro(&id);
    let asset = app.assets().remove(0);
    let scale = json!({"mode": "scale", "factor": 2});
    let make = |a: Value| {
        app.edit(&id, a);
        let plan = app
            .plan(std::slice::from_ref(&asset), scale.clone())
            .unwrap();
        app.wait(&app.start(&plan)[0])
    };

    // Une retouche légère : mesurée, et rien à demander.
    let job = make(json!({"sharpen_amount": 0.05,
        "masks": everywhere(json!({"exposure_ev": 0.1}))}));
    assert_eq!(job["state"], "completed", "{job}");
    let calm = app.guard(&job["artifact"]["artifactId"]);
    assert_eq!(
        (&calm["verdict"], &calm["action"]),
        (&json!("PASS"), &json!("allow"))
    );
    let last = calm["reasonKeys"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(last, "guard.within_measure");
    let measures = calm["measures"].as_array().unwrap();
    assert_eq!(
        keys(&calm["measures"]),
        ["guard.colour_mean", "guard.colour_max", "guard.detail_kept"]
    );
    for m in measures {
        let of = |k: &str| m[k].as_f64().unwrap();
        assert!((of("min")..=of("max")).contains(&of("value")), "{m}");
    }
    let review = |guard: &Value, decision: &str| {
        let r = json!({"guardId": guard["guardId"], "artifactSha256": guard["artifactSha256"],
            "decision": decision});
        app.call("guard.review", r)
    };
    assert_eq!(review(&calm, "accept").unwrap_err(), "errors.no_review");

    // Une personne nettement éclaircie : le résultat attend.
    let job = make(json!({"masks": everywhere(json!({"exposure_ev": 0.5}))}));
    assert_eq!(job["state"], "needs_review", "{job}");
    let result = job["artifact"]["artifactId"].clone();
    let batch = app.event(|b| {
        b["event"] == "batch.state"
            && b["payload"]["batchId"] == job["batchId"]
            && b["payload"]["needsReview"] == 1
    });
    assert_eq!(batch["payload"]["completed"], 0);
    let asked = app.event(|b| b["event"] == "guard.reviewRequired");
    assert_eq!(
        asked["payload"],
        json!({"jobId": job["jobId"], "artifactId": result, "reasonKey": "guard.colour_moved"})
    );
    assert_eq!(
        app.core.unfinished(),
        0,
        "il attend l'utilisateur, pas l'ordinateur"
    );
    let guard = app.guard(&result);
    assert_eq!(
        (
            &guard["verdict"],
            &guard["action"],
            &guard["blockedKey"],
            &guard["review"]
        ),
        (
            &json!("REVIEW"),
            &json!("require_review"),
            &json!("errors.review_required"),
            &Value::Null
        )
    );
    let export = || app.plan_export(std::slice::from_ref(&result), png(), &out);
    assert_eq!(export().unwrap_err(), "errors.review_required");

    // Un avis porte sur ce résultat exact, et sur le dernier contrôle.
    let other = json!({"guardId": guard["guardId"], "artifactSha256": calm["artifactSha256"],
        "decision": "accept"});
    assert_eq!(
        app.call("guard.review", other).unwrap_err(),
        "errors.changed_meanwhile"
    );
    let ghost = json!({"guardId": "00000000-0000-4000-8000-00000000000f",
        "artifactSha256": guard["artifactSha256"], "decision": "accept"});
    assert_eq!(
        app.call("guard.review", ghost).unwrap_err(),
        "errors.guard_unknown"
    );
    assert!(app.asked().is_empty());

    // Refuser ne demande pas de confirmation ; fermer la boîte n'accepte rien.
    let refused = review(&guard, "refuse").unwrap();
    assert_eq!(
        (&refused["applied"], &refused["report"]["blockedKey"]),
        (&json!(true), &json!("errors.review_refused"))
    );
    assert_eq!(app.job(&job["jobId"])["state"], "cancelled");
    assert_eq!(export().unwrap_err(), "errors.review_refused");
    let closed = review(&guard, "accept").unwrap();
    assert_eq!(closed["applied"], false);
    assert_eq!(closed["report"], refused["report"]);
    assert_eq!(app.asked(), ["portrait.png : accepter"]);

    app.answer(true);
    let accepted = review(&guard, "accept").unwrap();
    assert_eq!(
        (
            &accepted["applied"],
            &accepted["report"]["review"]["decision"]
        ),
        (&json!(true), &json!("accept"))
    );
    assert_eq!(accepted["report"]["blockedKey"], Value::Null);
    // Le verdict du contrôle ne change pas : c'est l'avis qui le complète.
    assert_eq!(accepted["report"]["verdict"], "REVIEW");
    assert_eq!(app.job(&job["jobId"])["state"], "completed");
    app.asked();
    app.export(std::slice::from_ref(&result), png(), &out, "rename");
    assert_eq!(names(&out).len(), 1);

    // D'autres personnes que celles du contrôle : il faut recommencer.
    let (size, mut cells) = grey(&fixture("protection/mask.png"));
    cells[..480 * 40].fill(255);
    app.detected(&id, &shield(size, &cells));
    assert_eq!(export().unwrap_err(), "errors.people_changed");
    assert_eq!(
        review(&guard, "accept").unwrap_err(),
        "errors.people_changed"
    );
    assert!(app.asked().is_empty());
}

#[test]
fn a_stronger_mode_stops_the_files_still_to_come() {
    let (room, app, id) = one("pendant");
    let out = room.join("sorties");
    app.pro(&id);
    app.edit(&id, json!({"exposure_ev": 1}));
    let result = app.enlarge(&app.assets()[0], 4);
    let mut files = Vec::new();
    for format in ["png", "tiff"] {
        for colour in ["srgb", "display_p3", "adobe_rgb"] {
            for depth in [8, 16] {
                let mut r = rendition(format, Value::Null, colour, "none");
                r["bitDepth"] = json!(depth);
                files.push(r);
            }
        }
    }
    let total = files.len();
    let plan = app
        .plan_export(std::slice::from_ref(&result), json!(files), &out)
        .unwrap();
    let start = json!({"planId": plan["planId"], "planHash": plan["planHash"],
        "collision": "rename"});
    let job = app.ok("export.start", start)["jobId"].clone();
    let published = || {
        let events = app.screen.events.lock().unwrap();
        let sent = events.iter().map(|e| &e["body"]);
        sent.filter(|b| b["event"] == "export.state" && b["payload"]["state"] == "published")
            .count()
    };
    while published() == 0 {
        std::thread::sleep(Duration::from_millis(1));
    }
    app.try_mode(&id, "STRICT").unwrap();
    let already = published();

    // Au plus, le fichier qui venait de passer son dernier contrôle.
    let job = app.wait(&job);
    let sent = names(&out).len();
    assert_eq!(sent, published());
    assert!(sent <= already + 1 && sent < total, "{sent} sur {total}");
    assert_eq!(job["report"]["succeeded"], sent);
    assert_eq!(job["report"]["failed"], total - sent);
    let items = job["report"]["items"].as_array().unwrap();
    assert!(items.iter().all(|i| i["reasonKey"] == "errors.weaker_mode"));
}

#[test]
fn a_photo_can_be_erased_while_a_result_waits() {
    let (room, app, id, _) = portrait("attente", "portrait.png");
    app.pro(&id);
    app.edit(
        &id,
        json!({"masks": everywhere(json!({"exposure_ev": 0.5}))}),
    );
    let asset = app.assets().remove(0);
    let plan = app.plan(&[asset], json!({"mode": "scale", "factor": 2}));
    let job = app.wait(&app.start(&plan.unwrap())[0]);
    assert_eq!(job["state"], "needs_review", "{job}");
    let result = &job["artifact"]["artifactId"];
    let guard = app.guard(result);
    assert_eq!(names(&room.join("data/catalog/masks")).len(), 1);

    let photo = json!({"assetIds": [id]});
    app.ok("asset.remove", photo.clone());
    app.ok("asset.purge", photo);
    // Ni résultat, ni avis à donner, ni rapport, ni carte de ses personnes.
    let review = json!({"guardId": guard["guardId"], "artifactSha256": guard["artifactSha256"],
        "decision": "accept"});
    let report = json!({"artifactId": result, "exportId": null});
    for (command, request, refused) in [
        ("guard.review", review, "errors.guard_unknown"),
        ("provenance.get", report, "errors.result_unknown"),
        (
            "guard.get",
            json!({"artifactId": result}),
            "errors.result_unknown",
        ),
    ] {
        assert_eq!(
            app.call(command, request).unwrap_err(),
            refused,
            "{command}"
        );
    }
    assert!(app.asked().is_empty());
    assert!(names(&room.join("data/catalog/masks")).is_empty());
    assert!(names(&room.join("data/work/store")).is_empty());
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    let own = |(a, b): &(&str, &str)| ((*a).to_owned(), (*b).to_owned());
    list.iter().map(own).collect()
}

/// Écart que chaque réglage du mode Pro donne à une personne : pour régler les seuils de
/// `tp-export-guard`. Sur les photos livrées avec Windows et des images de synthèse.
/// `cargo test -p tp-core --test modes -- --ignored --nocapture` ; un quart de minute par
/// réglage. `TP_REGLAGE=netteté` ne mesure que ceux dont le nom commence ainsi.
#[test]
#[ignore = "mesure, pas un contrôle"]
fn measure_what_pro_does_to_a_person() {
    let web = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("Web");
    let mut folders = vec![web];
    let mut photos: Vec<PathBuf> = [
        "protection/scene.png",
        "quality/truth.png",
        "quality/noisy.png",
        "quality/half-2.png",
        "quality/jpeg-50.jpg",
    ]
    .map(fixture)
    .into();
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "jpg") {
                photos.push(path);
            }
        }
    }
    let room = room("mesure");
    let app = open(&room);
    app.import(photos);
    app.settle();
    let assets = app.assets();
    for asset in &assets {
        app.pro(&asset["assetId"]);
    }
    let zone = |name: &str, v: f64| json!({"masks": everywhere(json!({name: v}))});
    let mut recipes: Vec<(String, Value)> = Vec::new();
    for v in [0.05, 0.10, 0.15] {
        recipes.push((format!("netteté {v}"), json!({"sharpen_amount": v})));
    }
    for (v, px) in [(0.15, 0.5), (0.15, 3.0)] {
        let a = json!({"sharpen_amount": v, "sharpen_radius_px": px});
        recipes.push((format!("netteté {v}, rayon {px}"), a));
    }
    for v in [0.05, 0.10, 0.20] {
        recipes.push((format!("défloutage {v}"), json!({"deblur": v})));
    }
    let both = json!({"sharpen_amount": 0.15, "deblur": 0.2});
    recipes.push(("les deux au plus fort".into(), both));
    for (name, values) in [
        ("exposure_ev", &[-0.5, -0.2, 0.1, 0.2, 0.25, 0.3, 0.5][..]),
        ("contrast", &[-15.0, 15.0]),
        ("highlights", &[-30.0, 30.0]),
        ("shadows", &[-30.0, 30.0]),
        ("temperature_shift", &[-10.0, 10.0]),
        ("tint", &[-10.0, 10.0]),
        ("saturation", &[-10.0, 10.0]),
    ] {
        for v in values {
            recipes.push((format!("zone {name} {v}"), zone(name, *v)));
        }
    }
    let only = std::env::var("TP_REGLAGE").unwrap_or_default();
    recipes.retain(|r| r.0.starts_with(&only));
    let part = json!({"x": 0.3, "y": 0.3, "width": 0.4, "height": 0.4});
    println!("{} photos", assets.len());
    println!("réglage | couleur moyenne | couleur max | détails | avis demandés");
    for (name, recipe) in recipes {
        let mut found = [Vec::new(), Vec::new(), Vec::new()];
        let mut asked = 0;
        for asset in &assets {
            let mut recipe = recipe.clone();
            // Un morceau des grandes photos, sans les réduire : les détails restent les leurs.
            if asset["size"]["width"].as_u64().unwrap() > 1000 {
                recipe["crop"] = part.clone();
            }
            app.edit(&asset["assetId"], recipe);
            let plan = app.plan(std::slice::from_ref(asset), Value::Null).unwrap();
            let job = app.wait(&app.start(&plan)[0]);
            asked += u32::from(job["state"] == "needs_review");
            let guard = app.guard(&job["artifact"]["artifactId"]);
            for (list, m) in found.iter_mut().zip(guard["measures"].as_array().unwrap()) {
                list.push(m["value"].as_f64().unwrap());
            }
        }
        let show = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            let at = |k: f64| v[((v.len() - 1) as f64 * k) as usize];
            format!("{:.2} {:.2} {:.2}", at(0.0), at(0.5), at(1.0))
        };
        let [mean, max, detail] = found.each_mut().map(show);
        println!("{name} | {mean} | {max} | {detail} | {asked}");
    }
}
