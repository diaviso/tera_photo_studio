//! Variantes et étapes nommées, à travers le vrai cœur (F24).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use serde_json::{Value, json};

fn now(app: &App, id: &Value) -> Value {
    app.recipe(id)["snapshot"].clone()
}

fn list(app: &App, id: &Value) -> Vec<Value> {
    let all = app.ok("variant.list", json!({"assetId": id}));
    all["items"].as_array().unwrap().clone()
}

/// Nom de chaque variante, `null` pour la retouche d'origine, et laquelle est ouverte.
fn shape(items: &[Value]) -> Vec<(Value, bool)> {
    let one = |v: &Value| (v["name"].clone(), v["open"].as_bool().unwrap());
    items.iter().map(one).collect()
}

fn create(app: &App, id: &Value, name: &str) -> Result<Value, String> {
    let current = now(app, id)["revisionId"].clone();
    let request = json!({"assetId": id, "name": name, "expectedRevisionId": current});
    app.call("variant.create", request)
}

fn select(app: &App, id: &Value, variant: &Value) -> Result<Value, String> {
    let current = now(app, id)["revisionId"].clone();
    let request = json!({"assetId": id, "variantId": variant["variantId"],
        "expectedRevisionId": current});
    app.call("variant.select", request)
}

#[test]
fn a_variant_is_another_recipe_of_the_same_file() {
    let (room, app, id) = one("variantes");
    let original = stamp(&room.join("photos/décor.png"));
    assert!(list(&app, &id).is_empty());
    app.edit(&id, json!({"exposure_ev": 0.5}));
    let first = now(&app, &id);

    let made = create(&app, &id, "Contrastée").unwrap();
    assert_eq!(
        (&made["applied"], &made["changes"]),
        (&json!(true), &json!([]))
    );
    assert_eq!(
        made["state"]["snapshot"]["adjustments"],
        first["adjustments"]
    );
    app.edit(&id, json!({"exposure_ev": 0.5, "contrast": 10}));
    let second = now(&app, &id);
    let both = list(&app, &id);
    assert_eq!(
        shape(&both),
        [(Value::Null, false), (json!("Contrastée"), true)]
    );
    assert_eq!(app.assets().len(), 1, "aucune photo de plus");

    // De l'une à l'autre : chacune se retrouve où on l'a laissée, sans étape de plus.
    let back = select(&app, &id, &both[0]).unwrap();
    assert_eq!(back["state"]["snapshot"], first);
    let forth = select(&app, &id, &both[1]).unwrap();
    assert_eq!(forth["state"]["snapshot"], second);
    assert_eq!(
        select(&app, &id, &both[1]).unwrap()["state"]["snapshot"],
        second
    );
    assert!(app.asked().is_empty());

    // Ce que l'on fabrique et ce que l'on exporte est la variante ouverte.
    let asset = app.assets().remove(0);
    let result = app.enlarge(&asset, 2);
    let request = json!({"assetId": id, "artifactIds": [result]});
    let made = app.ok("compare.resolve", request);
    assert_eq!(
        made["items"][0]["artifact"]["revisionId"],
        second["revisionId"]
    );

    let rename = |variant: &Value, name: &str| {
        let r = json!({"assetId": id, "variantId": variant["variantId"], "name": name});
        app.call("variant.rename", r)
    };
    let named = rename(&both[0], "Claire").unwrap();
    assert_eq!(named["items"][0]["name"], "Claire");
    assert_eq!(rename(&both[0], " ").unwrap_err(), "errors.invalid_request");

    // La variante ouverte ne se supprime pas ; une autre, si, et cela s'annule.
    let remove = |variant: &Value| {
        let r = json!({"assetId": id, "variantId": variant["variantId"]});
        app.call("variant.remove", r)
    };
    assert_eq!(remove(&both[1]).unwrap_err(), "errors.variant_open");
    let gone = remove(&both[0]).unwrap();
    assert_eq!(gone["changed"], 1);
    assert_eq!(shape(&list(&app, &id)), [(json!("Contrastée"), true)]);
    assert_eq!(
        select(&app, &id, &both[0]).unwrap_err(),
        "errors.variant_unknown"
    );
    assert_eq!(remove(&both[0]).unwrap_err(), "errors.variant_unknown");
    app.ok("library.undo", json!({"changeId": gone["changeId"]}));
    assert_eq!(list(&app, &id).len(), 2);

    // Une demande fondée sur un état dépassé.
    let old = json!({"assetId": id, "variantId": both[0]["variantId"],
        "expectedRevisionId": first["revisionId"]});
    let old = app.call("variant.select", old).unwrap_err();
    assert_eq!(old, "errors.changed_meanwhile");

    for n in 3..=20 {
        create(&app, &id, &format!("Essai {n}")).unwrap();
    }
    let much = create(&app, &id, "De trop").unwrap_err();
    assert_eq!(much, "errors.too_many_variants");
    assert_eq!(list(&app, &id).len(), 20);
    assert_eq!(stamp(&room.join("photos/décor.png")), original);

    // Effacer la photo du catalogue emporte ses variantes, et rien d'autre.
    app.ok("asset.remove", json!({"assetIds": [id]}));
    app.ok("asset.purge", json!({"assetIds": [id]}));
    assert!(app.assets().is_empty());
    assert_eq!(stamp(&room.join("photos/décor.png")), original);
}

#[test]
fn a_variant_keeps_its_mode_and_never_weakens_it_in_silence() {
    let (_room, app, id) = one("variantes-mode");
    app.edit(&id, json!({"exposure_ev": 0.5}));
    create(&app, &id, "Libre").unwrap();
    app.pro(&id);
    app.edit(&id, json!({"exposure_ev": 3}));
    let free = now(&app, &id);
    let both = list(&app, &id);
    assert_eq!(both[1]["identityMode"], "PRO");

    // Vers plus de protection : aucune question.
    let strict = select(&app, &id, &both[0]).unwrap();
    assert_eq!(strict["state"]["snapshot"]["identityMode"], "STRICT");
    assert!(app.asked().is_empty());
    app.try_mode(&id, "DOCUMENTARY").unwrap();
    let locked = now(&app, &id);
    assert_eq!(list(&app, &id)[0]["identityMode"], "DOCUMENTARY");

    // Quitter Documentaire par une variante : la même question, et un refus ne change rien.
    let refused = select(&app, &id, &both[1]).unwrap();
    assert_eq!(refused["applied"], false);
    assert_eq!(refused["state"]["snapshot"], locked);
    assert_eq!(now(&app, &id), locked);
    assert!(list(&app, &id)[0]["open"].as_bool().unwrap());
    assert_eq!(app.asked(), ["décor.png : Documentary vers Pro"]);

    app.answer(true);
    let agreed = select(&app, &id, &both[1]).unwrap();
    assert_eq!(
        (&agreed["applied"], &agreed["state"]["snapshot"]),
        (&json!(true), &free)
    );
    assert_eq!(app.asked().len(), 1);
    // L'autre reste telle quelle, dans son mode.
    let again = select(&app, &id, &both[0]).unwrap();
    assert_eq!(again["state"]["snapshot"], locked);
    let forbidden = app.try_edit(&id, json!({"sharpen_amount": 0.1}));
    assert_eq!(forbidden.unwrap_err(), "errors.documentary_forbidden");
    // Une variante créée ici naît dans le même mode.
    let made = create(&app, &id, "Autre").unwrap();
    assert_eq!(made["state"]["snapshot"]["identityMode"], "DOCUMENTARY");

    let current = now(&app, &id)["revisionId"].clone();
    for extra in ["mode", "identityMode", "confirmed", "force"] {
        let mut r = json!({"assetId": id, "variantId": both[1]["variantId"],
            "expectedRevisionId": current});
        r[extra] = json!("PRO");
        let forged = app.call("variant.select", r).unwrap_err();
        assert_eq!(forged, "errors.invalid_request", "{extra}");
    }
    assert!(app.asked().is_empty());
}

#[test]
fn a_sleeping_variant_comes_back_inside_todays_limits() {
    let (_room, app, id) = one("variantes-bornes");
    app.nobody(&id, true);
    app.edit(&id, json!({"exposure_ev": 0.5, "sharpen_amount": 0.4}));
    create(&app, &id, "Douce").unwrap();
    app.edit(&id, json!({"exposure_ev": 0.5}));
    // Quelqu'un peut être sur la photo, finalement.
    app.nobody(&id, false);
    let both = list(&app, &id);
    let back = select(&app, &id, &both[0]).unwrap();
    let changes = back["changes"].as_array().unwrap();
    assert!(
        changes.iter().any(|c| c["key"] == "recipe.sharpen_amount"),
        "{changes:?}"
    );
    let kept = &back["state"]["snapshot"];
    assert_eq!(kept["adjustments"], json!({"exposure_ev": 0.5}));
    assert_eq!(now(&app, &id), *kept);
}

#[test]
fn a_step_can_be_named_and_found_again() {
    let (_room, app, id) = one("étapes");
    app.edit(&id, json!({"exposure_ev": 0.5}));
    let good = now(&app, &id);
    app.edit(&id, json!({"exposure_ev": 1}));
    let label = |revision: &Value, name: Value| {
        let r = json!({"assetId": id, "revisionId": revision, "name": name});
        app.call("recipe.label", r)
    };
    label(&good["revisionId"], json!("Envoyée au client")).unwrap();
    let history = |named: bool| {
        let r = json!({"assetId": id, "cursor": null, "limit": 50, "named": named});
        let all = app.ok("recipe.history", r)["items"].clone();
        all.as_array().unwrap().clone()
    };
    assert_eq!(history(false).len(), 3);
    let found = history(true);
    assert_eq!(found.len(), 1);
    assert_eq!(
        (&found[0]["revisionId"], &found[0]["name"]),
        (&good["revisionId"], &json!("Envoyée au client"))
    );
    // Le nom ne change ni la recette, ni la retouche courante ; y revenir marche comme avant.
    let current = now(&app, &id);
    assert_eq!(current["adjustments"]["exposure_ev"], 1.0);
    let back = json!({"assetId": id, "revisionId": good["revisionId"],
        "expectedRevisionId": current["revisionId"]});
    let back = app.ok("recipe.restore", back);
    assert_eq!(back["snapshot"]["recipeHash"], good["recipeHash"]);

    label(&good["revisionId"], Value::Null).unwrap();
    assert!(history(true).is_empty());
    let ghost = json!("00000000-0000-4000-8000-00000000000f");
    assert_eq!(
        label(&ghost, json!("Rien")).unwrap_err(),
        "errors.revision_unknown"
    );
}
