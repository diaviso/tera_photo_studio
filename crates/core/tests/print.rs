//! Légende, image d'imprimerie et profils d'épreuve, de la fenêtre au moteur.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "../../../workers/image_worker/tests/common/press.rs"]
mod press;

use std::fs;

use common::*;
use serde_json::{Value, json};

const XMP: &str = "<r:RDF xmlns:r='http://www.w3.org/1999/02/22-rdf-syntax-ns#' \
xmlns:dc='http://purl.org/dc/elements/1.1/'><r:Description dc:rights='© essai'>\
<dc:title>Affiche</dc:title><dc:subject><r:Bag><r:li>port</r:li></r:Bag></dc:subject>\
</r:Description></r:RDF>";

#[test]
fn a_printing_photo_comes_with_its_legend() {
    let room = room("affiche");
    let photo = room.join("photos/affiche.tif");
    let pixels: Vec<[u8; 4]> = (0..64 * 48u32)
        .map(|i| [(i % 64 * 4) as u8, (i / 64 * 5) as u8, 90, 0])
        .collect();
    let profile = press::press();
    let more: [(u16, &[u8]); 2] = [(700, XMP.as_bytes()), (34675, &profile)];
    fs::write(&photo, press::tiff(&pixels, 64, 1, &more)).unwrap();
    let before = stamp(&photo);
    let app = open(&room);
    app.import(vec![photo.clone()]);
    app.settle();
    let id = app.assets()[0]["assetId"].clone();
    let detail = app.ok("asset.get", json!({"assetId": id}));
    assert_eq!(detail["iccName"], "Papier d'essai");
    assert_eq!(detail["hasAlpha"], false);
    let legend = app.ok("asset.legend", json!({"assetId": id}));
    let want = json!({"title": "Affiche", "caption": null, "creators": [],
        "rights": "© essai", "keywords": ["port"]});
    assert_eq!(legend, want);
    // Rien n'est devenu une étiquette sans qu'on le demande, et l'original n'a pas bougé.
    let library = app.ok("library.overview", json!({"projectId": null}));
    assert_eq!(library["tags"], json!([]));
    assert_eq!(stamp(&photo), before);

    // Sans ses informations, le fichier exporté n'a plus de légende ; avec, il en a une propre.
    // Les étoiles partent avec elle, là où les autres logiciels les lisent.
    let stars = json!({"assetIds": [id], "rating": 4, "flag": null, "note": null});
    app.ok("asset.annotate", stars);
    let result = app.enlarge(&app.assets()[0], 2);
    for (metadata, kept) in [("none", false), ("without_gps", true)] {
        let to = room.join(metadata);
        fs::create_dir_all(&to).unwrap();
        let files = json!([rendition("jpeg", json!(95), "srgb", metadata)]);
        app.export(std::slice::from_ref(&result), files, &to, "rename");
        let name = names(&to).remove(0);
        let bytes = fs::read(to.join(name)).unwrap();
        let has = |w: &str| bytes.windows(w.len()).any(|b| b == w.as_bytes());
        assert_eq!((has("xmpmeta"), has("Affiche")), (kept, kept), "{metadata}");
        assert_eq!(has("xmp:Rating=\"4\""), kept, "{metadata}");
    }
    // L'original parti, la légende le dit au lieu d'inventer.
    fs::remove_file(&photo).unwrap();
    let gone = app.call("asset.legend", json!({"assetId": id}));
    assert_eq!(gone.unwrap_err(), "errors.source_missing");
}

#[test]
fn a_device_profile_is_imported_used_for_a_proof_and_removed() {
    let (room, app, id) = one("epreuve");
    let good = room.join("photos/papier.icc");
    fs::write(&good, press::press()).unwrap();
    let mut cut = press::press();
    cut.truncate(5000);
    // Une taille juste, mais aucune table : le moteur le refuserait aussi.
    let empty = press::icc(b"prtr", b"CMYK", Vec::new());
    let mut paths = vec![good.clone()];
    for (name, bytes) in [("coupé.icc", cut), ("vide.icc", empty)] {
        paths.push(room.join("photos").join(name));
        fs::write(paths.last().unwrap(), bytes).unwrap();
    }
    let got = app.ok("icc.import", json!({"grantIds": app.grant(paths)}));
    let found = &got["items"][0];
    let kind = (&found["name"], &found["device"], &found["inks"]);
    let want = (&json!("Papier d'essai"), &json!("printer"), &json!("cmyk"));
    assert_eq!(kind, want);
    let refused = got["refused"].as_array().unwrap();
    assert_eq!(refused.len(), 2);
    assert!(
        refused
            .iter()
            .all(|r| r["reasonKey"] == "files.not_a_profile")
    );
    let again = app.grant(vec![good]);
    app.ok("icc.import", json!({"grantIds": again}));
    let count = |command: &str| {
        let list = app.ok(command, json!({}));
        list["items"].as_array().unwrap().len()
    };
    // Une seule fois, et jamais parmi les tables de couleurs.
    assert_eq!((count("icc.list"), count("profile.list")), (1, 0));
    let profile = found["profileId"].clone();
    let table = json!({"lut": {"profile_id": profile, "amount": 1}});
    assert_eq!(
        app.try_edit(&id, table).unwrap_err(),
        "errors.profile_unknown"
    );
    let wrong = app.call("profile.remove", json!({"profileId": profile}));
    assert_eq!(wrong.unwrap_err(), "errors.profile_unknown");

    let seen = |proof: Value| app.view(&id, (320, 240), json!({ "proof": proof }));
    let plain = seen(json!(null));
    let proof =
        |color: Value, alert: bool| json!({"color": color, "intent": "relative", "alert": alert});
    let custom = json!({"kind": "custom", "profileId": profile});
    let printed = seen(proof(custom.clone(), false));
    assert_ne!(printed, plain);
    assert_eq!(printed.len(), plain.len());
    // Une photo en sRGB ne perd rien dans un fichier sRGB.
    assert_eq!(seen(proof(json!({"kind": "srgb"}), true)), plain);

    assert_eq!(
        app.ok("icc.remove", json!({"profileId": profile}))["items"],
        json!([])
    );
    let size = json!({"width": 320, "height": 240});
    let request = json!({"assetId": id, "revisionId": null, "artifactId": null, "draft": null,
        "viewport": {"x": 0, "y": 0, "size": size, "output": size}, "uncropped": false,
        "untouched": false, "pane": 0, "generation": 1, "proof": proof(custom, true)});
    let gone = app.call("preview.request", request);
    assert_eq!(gone.unwrap_err(), "errors.icc_unknown");
}
