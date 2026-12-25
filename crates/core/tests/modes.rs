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
        json!({"grain": {"amount": 0.1, "seed": 1}}),
        json!({"hsl": {"red": {"hue": 1}}}),
        json!({"masks": zone}),
        json!({"exposure_ev": 0.1, "vignette": 0.1, "black_white": true}),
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

/// Scène de synthèse : un ovale de la couleur et du grain d'une peau, et son masque.
fn portrait(name: &str) -> (PathBuf, App, Value, Vec<bool>) {
    let room = room(name);
    let photo = room.join("photos/portrait.png");
    fs::copy(fixture("protection/scene.png"), &photo).unwrap();
    let app = open(&room);
    app.import(vec![photo]);
    app.settle();
    let id = app.assets()[0]["assetId"].clone();
    let (size, cells) = grey(&fixture("protection/mask.png"));
    app.detected(&id, &shield(size, &cells));
    (room, app, id, cells.iter().map(|c| *c == 255).collect())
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
    let (room, app, id, person) = portrait("strict-personne");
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

#[test]
fn a_pro_result_far_from_the_photo_waits_for_the_user() {
    let (room, app, id, _) = portrait("pro-avis");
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
    let events = app.screen.events.lock().unwrap().clone();
    let bodies = || events.iter().map(|e| &e["body"]);
    let asked = bodies()
        .find(|b| b["event"] == "guard.reviewRequired")
        .unwrap();
    assert_eq!(
        asked["payload"],
        json!({"jobId": job["jobId"], "artifactId": result, "reasonKey": "guard.colour_moved"})
    );
    let batch = bodies().rfind(|b| b["event"] == "batch.state").unwrap();
    assert_eq!(
        (
            &batch["payload"]["needsReview"],
            &batch["payload"]["completed"]
        ),
        (&json!(1), &json!(0))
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

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    let own = |(a, b): &(&str, &str)| ((*a).to_owned(), (*b).to_owned());
    list.iter().map(own).collect()
}
