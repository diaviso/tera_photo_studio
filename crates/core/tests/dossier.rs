//! Toute la chaîne sur un dossier de photos : import, recherche des personnes, agrandissement
//! par l'IA. Seulement des nombres : ni nom, ni place, ni image. Les copies de travail sont
//! effacées à la fin.
//!
//! `TP_PHOTOS=<dossier> cargo test -p tp-core --test dossier -- --ignored --nocapture`
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use common::*;
use serde_json::json;
use tp_core::{Config, Detector, Shipped, shipped_models};

/// Au-delà, le processeur mettrait trop longtemps pour un essai.
const MOST: u64 = 3_000_000;

fn shipped(path: PathBuf) -> Shipped {
    Shipped {
        sha256: sha(&path),
        path,
    }
}

fn whole(room: &Path) -> Config {
    let folder = root().join(".local/modeles");
    let cargo = Command::new(env!("CARGO"))
        .args(["build", "--quiet", "-p", "tp-ai-worker"])
        .current_dir(root())
        .status();
    assert!(cargo.unwrap().success());
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap();
    Config {
        detector: Some(Detector {
            program: shipped(target.join("debug/tp-ai-engine.exe")),
            runtime: shipped(folder.join("onnxruntime.dll")),
            libraries: vec![shipped(folder.join("DirectML.dll"))],
            folder: folder.clone(),
            models: shipped_models(),
        }),
        upscalers: Some(folder),
        ..config(room)
    }
}

type Tally = BTreeMap<String, u32>;

fn add(tally: &mut Tally, key: &str) {
    *tally.entry(key.to_owned()).or_default() += 1;
}

#[test]
#[ignore = "demande un dossier de photos"]
fn a_folder_of_photos_goes_through_the_whole_chain() {
    let Some(photos) = std::env::var_os("TP_PHOTOS") else {
        println!("TP_PHOTOS absent : essai non exécuté");
        return;
    };
    let room = room("dossier");
    let app = try_open(whole(&room)).unwrap();
    let started = Instant::now();
    let import = app.import(vec![PathBuf::from(photos)]);
    println!("import : {} s", started.elapsed().as_secs());
    println!("bilan : {} lues", import["report"]["succeeded"]);

    let assets = app.assets();
    let ids: Vec<_> = assets.iter().map(|a| a["assetId"].clone()).collect();
    let coverage = loop {
        let mut found = Vec::new();
        for part in ids.chunks(100) {
            let items = app.ok("coverage.get", json!({"assetIds": part}));
            found.extend(items["items"].as_array().unwrap().iter().cloned());
        }
        if found.iter().all(|i| i["searched"] == true) {
            break found;
        }
        assert!(started.elapsed() < Duration::from_secs(1200), "recherche");
        std::thread::sleep(Duration::from_millis(500));
    };
    println!("recherche finie : {} s", started.elapsed().as_secs());
    let (mut states, mut reasons) = (Tally::new(), Tally::new());
    for i in &coverage {
        add(&mut states, i["state"].as_str().unwrap());
        for r in i["reasonKeys"].as_array().unwrap() {
            add(&mut reasons, r.as_str().unwrap());
        }
    }
    println!("états : {states:?}\nraisons : {reasons:?}");

    let (mut outcomes, mut seams, mut doses) = (Tally::new(), Vec::new(), Vec::new());
    let working = Instant::now();
    for asset in &assets {
        let same = |i: &&serde_json::Value| i["assetId"] == asset["assetId"];
        let seen = coverage.iter().find(same).unwrap();
        let side = |k: &str| asset["size"][k].as_u64().unwrap();
        if side("width") * side("height") > MOST {
            add(&mut outcomes, "trop grande pour cet essai");
            continue;
        }
        if seen["state"] == "NONE_FOUND" {
            app.nobody(&asset["assetId"], true);
        }
        let request = json!({"assetIds": [asset["assetId"]],
            "workflow": {"workflowId": "classic-upscale", "version": 1},
            "dimension": {"mode": "scale", "factor": 2}, "upscaleOnly": true,
            "enhance": {"strength": 0.8, "processorOnly": true}});
        let plan = app.ok("batch.plan", request);
        let job = app.wait(&app.start(&plan)[0]);
        if job["state"] != "completed" {
            add(
                &mut outcomes,
                &format!("{} {}", job["state"], job["errorCode"]),
            );
            continue;
        }
        let request = json!({"artifactId": job["artifact"]["artifactId"], "exportId": null});
        let told = app.ok("provenance.get", request);
        let state = seen["state"].as_str().unwrap();
        if let Some(learnt) = told["learnt"].as_object() {
            add(&mut outcomes, &format!("{state} : IA"));
            seams.extend(learnt["seam"].as_f64());
            doses.extend(learnt["alpha"].as_f64());
        } else {
            add(
                &mut outcomes,
                &format!("{state} : {}", told["classicBecause"]),
            );
        }
    }
    println!("agrandissements : {} s", working.elapsed().as_secs());
    println!("{outcomes:#?}");
    for (name, mut v) in [("raccord", seams), ("part du détail", doses)] {
        v.sort_by(f64::total_cmp);
        if let (Some(low), Some(high)) = (v.first(), v.last()) {
            println!(
                "{name} : {low:.3} à {high:.3}, milieu {:.3}",
                v[v.len() / 2]
            );
        }
    }
    let log = fs::read_dir(room.join("data")).unwrap();
    for entry in log.flat_map(|e| fs::read_dir(e.unwrap().path())).flatten() {
        let path = entry.unwrap().path();
        if path.ends_with("app.log") {
            let text: String = fs::read_to_string(path).unwrap();
            for line in text.lines().filter(|l| l.contains(" enhance ")) {
                println!("{}", line.split_once(" enhance ").unwrap().1);
            }
        }
    }
    drop(app);
    fs::remove_dir_all(room).unwrap();
}
