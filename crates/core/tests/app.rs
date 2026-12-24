//! Le cœur avec son vrai moteur isolé, piloté comme par la fenêtre.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tp_core::{Config, Core, Host, StartError};
use tp_protocol::commands::PickerPurpose;
use tp_protocol::events::EventMessage;

fn root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.parent().unwrap().parent().unwrap().to_owned()
}

fn fixture(name: &str) -> PathBuf {
    root().join("fixtures/images").join(name)
}

fn sha(path: &Path) -> String {
    let hash = Sha256::digest(fs::read(path).unwrap());
    tp_image_core::raster::hex(&hash)
}

/// Construit le moteur une fois, et rend son chemin et son empreinte.
fn worker() -> &'static (PathBuf, String) {
    static WORKER: OnceLock<(PathBuf, String)> = OnceLock::new();
    WORKER.get_or_init(|| {
        let built = Command::new(env!("CARGO"))
            .args(["build", "--quiet", "-p", "tp-image-worker"])
            .current_dir(root())
            .status()
            .unwrap();
        assert!(built.success());
        let target = Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap();
        let path = target.join("debug/tp-image-worker.exe");
        let sha = sha(&path);
        (path, sha)
    })
}

#[derive(Default)]
struct Screen {
    picks: Mutex<Vec<PathBuf>>,
    events: Mutex<Vec<Value>>,
    pixels: Mutex<Vec<Vec<u8>>>,
    revealed: Mutex<Vec<PathBuf>>,
}

struct Window(Arc<Screen>);

impl Host for Window {
    fn pick(&self, _: PickerPurpose, _: bool) -> Vec<PathBuf> {
        std::mem::take(&mut *self.0.picks.lock().unwrap())
    }
    fn emit(&self, event: &EventMessage) {
        let event = serde_json::to_value(event).unwrap();
        self.0.events.lock().unwrap().push(event);
    }
    fn show(&self, _: u32, pixels: &[u8]) -> Option<u32> {
        let mut all = self.0.pixels.lock().unwrap();
        all.push(pixels.to_vec());
        Some(all.len() as u32 - 1)
    }
    fn reveal(&self, file: &Path) {
        self.0.revealed.lock().unwrap().push(file.to_owned());
    }
}

struct App {
    core: Core,
    screen: Arc<Screen>,
}

fn room(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("core-{name}"));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("photos")).unwrap();
    fs::create_dir_all(folder.join("sorties")).unwrap();
    fs::canonicalize(folder).unwrap()
}

fn config(room: &Path) -> Config {
    let (path, sha) = worker().clone();
    Config {
        data: room.join("data"),
        worker: path,
        worker_sha256: sha,
        version: "0.1.0".into(),
        store_limit: None,
    }
}

fn try_open(config: Config) -> Result<App, StartError> {
    let screen = Arc::new(Screen::default());
    let core = Core::start(config, Box::new(Window(Arc::clone(&screen))))?;
    Ok(App { core, screen })
}

fn open(room: &Path) -> App {
    try_open(config(room)).unwrap()
}

impl App {
    fn call(&self, name: &str, request: Value) -> Result<Value, String> {
        let reply = self.core.call(name, &request.to_string());
        let mut reply: Value = serde_json::from_str(&reply).unwrap();
        if reply["ok"] == true {
            Ok(reply["data"].take())
        } else {
            Err(reply["error"]["messageKey"].as_str().unwrap().to_owned())
        }
    }

    fn ok(&self, name: &str, request: Value) -> Value {
        let reply = self.call(name, request);
        reply.unwrap_or_else(|e| panic!("{name} : {e}"))
    }

    fn grant(&self, paths: Vec<PathBuf>) -> Vec<Value> {
        *self.screen.picks.lock().unwrap() = paths;
        let request = json!({"purpose": "import_files", "multiple": true});
        let grants = self.ok("picker.open", request);
        let grants = grants["grants"].as_array().unwrap().iter();
        grants.map(|g| g["grantId"].clone()).collect()
    }

    fn import(&self, paths: Vec<PathBuf>) -> Value {
        let grants = self.grant(paths);
        let request = json!({"grantIds": grants, "projectId": null, "recursive": true});
        let job = self.ok("asset.import", request);
        self.wait(&job["jobId"])
    }

    fn job(&self, id: &Value) -> Value {
        self.ok("queue.get", json!({"jobId": id}))
    }

    fn wait(&self, id: &Value) -> Value {
        self.wait_for(id, &["completed", "failed", "cancelled"])
    }

    fn wait_for(&self, id: &Value, states: &[&str]) -> Value {
        let started = Instant::now();
        loop {
            let job = self.job(id);
            if states.contains(&job["state"].as_str().unwrap()) {
                return job;
            }
            let late = started.elapsed() > Duration::from_secs(100);
            assert!(!late, "toujours {} : {job}", job["state"]);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn assets(&self) -> Vec<Value> {
        let request = json!({"projectId": null, "cursor": null, "limit": 200});
        let list = self.ok("asset.list", request);
        list["items"].as_array().unwrap().clone()
    }

    fn plan(&self, assets: &[Value], dimension: Value) -> Result<Value, String> {
        let ids: Vec<_> = assets.iter().map(|a| a["assetId"].clone()).collect();
        let workflow = json!({"workflowId": "classic-upscale", "version": 1});
        let request = json!({"assetIds": ids, "workflow": workflow,
            "dimension": dimension, "upscaleOnly": true});
        self.call("batch.plan", request)
    }

    fn start(&self, plan: &Value) -> Vec<Value> {
        let request = json!({"planId": plan["planId"], "planHash": plan["planHash"],
            "consentIds": []});
        let batch = self.ok("batch.start", request);
        batch["jobIds"].as_array().unwrap().clone()
    }

    fn enlarge(&self, asset: &Value, factor: u32) -> Value {
        let size = json!({"mode": "scale", "factor": factor});
        let plan = self.plan(std::slice::from_ref(asset), size).unwrap();
        let job = self.wait(&self.start(&plan)[0]);
        assert_eq!(job["state"], "completed", "{job}");
        job["artifact"]["artifactId"].clone()
    }

    fn plan_export(&self, ids: &[Value], renditions: Value, to: &Path) -> Result<Value, String> {
        let grant = self.grant(vec![to.to_owned()]).remove(0);
        let request = json!({"artifactIds": ids, "renditions": renditions,
            "destinationGrantId": grant, "nameTemplate": "{stem}_{width}x{height}"});
        self.call("export.plan", request)
    }

    fn export(&self, ids: &[Value], renditions: Value, to: &Path, collision: &str) -> Value {
        let plan = self.plan_export(ids, renditions, to).unwrap();
        let request = json!({"planId": plan["planId"], "planHash": plan["planHash"],
            "collision": collision});
        let job = self.ok("export.start", request.clone());
        // Un double clic ne lance pas deux exports.
        assert_eq!(self.ok("export.start", request), job);
        self.wait(&job["jobId"])
    }

    fn preview(
        &self,
        asset: &Value,
        artifact: Value,
        size: (u32, u32),
        out: (u32, u32),
    ) -> Vec<u8> {
        static GENERATION: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        let generation = GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let viewport = json!({"x": 0, "y": 0, "size": {"width": size.0, "height": size.1},
            "output": {"width": out.0, "height": out.1}});
        let request = json!({"assetId": asset, "revisionId": null, "artifactId": artifact,
            "draft": null, "viewport": viewport, "generation": generation});
        let id = self.ok("preview.request", request)["previewId"].clone();
        let started = Instant::now();
        loop {
            let events = self.screen.events.lock().unwrap().clone();
            for e in &events {
                if e["body"]["payload"]["previewId"] == id {
                    assert_eq!(e["body"]["event"], "preview.ready", "{e}");
                    let at = e["body"]["payload"]["bufferOffset"].as_u64().unwrap();
                    return self.screen.pixels.lock().unwrap()[at as usize].clone();
                }
            }
            assert!(started.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn rendition(format: &str, quality: Value, color: &str, metadata: &str) -> Value {
    json!({"dimension": null, "upscaleOnly": true, "format": format, "bitDepth": 8,
        "quality": quality, "color": {"kind": color}, "metadata": metadata, "watermarkId": null})
}

fn names(folder: &Path) -> Vec<String> {
    let names = fs::read_dir(folder).unwrap();
    let mut names: Vec<_> = names
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// Image de synthèse sans personne, différente pour chaque graine.
fn picture(path: &Path, width: u32, height: u32, seed: u32) {
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            pixels.extend([
                (x * 255 / width) as u8,
                (y * 255 / height) as u8,
                ((x / 16 + y / 16 + seed) % 7 * 36) as u8,
            ]);
        }
    }
    pixels[..4].copy_from_slice(&seed.to_le_bytes());
    let file = fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
}

fn stamp(path: &Path) -> (String, SystemTime) {
    (sha(path), fs::metadata(path).unwrap().modified().unwrap())
}

#[test]
fn one_photo_from_import_to_export() {
    let room = room("parcours");
    let (photo, out) = (room.join("photos/Été à Dakar.jpg"), room.join("sorties"));
    fs::copy(fixture("orientation/gps.jpg"), &photo).unwrap();
    let before = stamp(&photo);
    let app = open(&room);

    let report = app.import(vec![photo.clone()])["report"].clone();
    assert_eq!(
        (&report["succeeded"], &report["failed"]),
        (&json!(1), &json!(0))
    );
    let asset = app.assets().remove(0);
    let id = asset["assetId"].clone();
    assert_eq!(asset["fileName"], "Été à Dakar.jpg");
    assert_eq!(asset["status"], "available");
    let detail = app.ok("asset.get", json!({"assetId": id}));
    assert_eq!(detail["hasGps"], true);
    let thumb = app.core.thumbnail(id.as_str().unwrap()).unwrap();
    assert!(thumb.starts_with(&[0xff, 0xd8]));

    // Plan : taille exacte annoncée ; le lancer deux fois rend le même travail.
    let (w, h) = (
        asset["size"]["width"].as_u64().unwrap() as u32,
        asset["size"]["height"].as_u64().unwrap() as u32,
    );
    let size = json!({"mode": "scale", "factor": 4});
    let plan = app.plan(std::slice::from_ref(&asset), size).unwrap();
    assert_eq!(plan["outputSize"], json!({"width": w * 4, "height": h * 4}));
    assert_eq!(
        plan["durationMs"],
        Value::Null,
        "rien n'a encore été mesuré"
    );
    let jobs = app.start(&plan);
    assert_eq!(app.start(&plan), jobs);
    let job = app.wait(&jobs[0]);
    assert_eq!(job["state"], "completed", "{job}");
    let result = job["artifact"]["artifactId"].clone();
    let guard = app.ok("guard.get", json!({"artifactId": result}));
    assert_eq!(
        (&guard["verdict"], &guard["classicOnly"]),
        (&json!("PASS"), &json!(true))
    );
    assert_eq!(guard["coverage"], "UNCERTAIN");
    let compared = json!({"assetId": id, "artifactIds": [result]});
    let compared = app.ok("compare.resolve", compared);
    assert_eq!(compared["items"][0]["transform"]["scaleX"], 4.0);

    let shown = app.preview(&id, Value::Null, (w, h), (w, h));
    assert_eq!(shown.len(), (w * h * 4) as usize);
    let shown = app.preview(&id, result.clone(), (w * 4, h * 4), (w, h));
    assert_eq!(shown.len(), (w * h * 4) as usize);

    // Export : sans position GPS, jamais par-dessus un fichier.
    let both = json!([
        rendition("jpeg", json!(90), "srgb", "without_gps"),
        rendition("png", Value::Null, "display_p3", "none")
    ]);
    let name = format!("Été à Dakar_{}x{}", w * 4, h * 4);
    let done = app.export(std::slice::from_ref(&result), both.clone(), &out, "rename");
    assert_eq!(
        (&done["state"], &done["report"]["succeeded"]),
        (&json!("completed"), &json!(2))
    );
    assert_eq!(names(&out), [format!("{name}.jpg"), format!("{name}.png")]);
    let jpeg = fs::read(out.join(format!("{name}.jpg"))).unwrap();
    assert!(!jpeg.windows(3).any(|w| w == b"GPS"));
    let first = stamp(&out.join(format!("{name}.png")));

    app.export(std::slice::from_ref(&result), both.clone(), &out, "rename");
    assert_eq!(names(&out).len(), 4);
    let again = out.join(format!("{name} (2).png"));
    assert_eq!(sha(&again), first.0, "même demande, même fichier");
    let skipped = app.export(std::slice::from_ref(&result), both, &out, "skip");
    assert_eq!(skipped["report"]["skipped"], 2);
    assert_eq!(names(&out).len(), 4);
    assert_eq!(stamp(&out.join(format!("{name}.png"))), first);

    let list = json!({"jobId": done["jobId"], "cursor": null, "limit": 10});
    let list = app.ok("export.list", list);
    for item in list["items"].as_array().unwrap() {
        let file = out.join(item["fileName"].as_str().unwrap());
        assert_eq!(item["sha256"], json!(sha(&file)));
        assert_ne!(item["guardId"], Value::Null);
        app.ok("export.reveal", json!({"exportId": item["exportId"]}));
        assert_eq!(app.screen.revealed.lock().unwrap().pop().unwrap(), file);
    }

    assert_eq!(stamp(&photo), before, "l'original a changé");
    let events = app.screen.events.lock().unwrap();
    for (i, e) in events.iter().enumerate() {
        assert_eq!(e["seq"], json!(i + 1));
    }
    assert!(events.iter().any(|e| e["body"]["payload"]["state"] == "qc"));
    // Le journal ne contient ni nom de fichier ni chemin.
    let log = fs::read_to_string(room.join("data/logs/app.log")).unwrap();
    assert!(!log.contains("Dakar") && !log.contains(":\\"));
}

#[test]
fn hostile_files_never_stop_an_import() {
    let room = room("pieges");
    let app = open(&room);
    let folders = ["hostile", "geometry", "orientation", "tiff"].map(fixture);
    let done = app.import(folders.to_vec());
    let manifest = fs::read_to_string(root().join("fixtures/manifest.json")).unwrap();
    let manifest: Value = serde_json::from_str(&manifest).unwrap();
    let (mut opened, mut contents) = (0, HashSet::new());
    let mut refused = HashSet::new();
    for f in manifest["files"].as_array().unwrap() {
        let path = f["path"].as_str().unwrap();
        let (folder, name) = path.split_once('/').unwrap();
        if !["hostile", "geometry", "orientation", "tiff"].contains(&folder) {
            continue;
        }
        let ours = name.ends_with(".png") || name.ends_with(".jpg");
        if ours && f["expect"] == "open" {
            opened += 1;
            contents.insert(f["sha256"].as_str().unwrap());
        } else if f["expect"] != "data" {
            refused.insert(name.to_owned());
        }
    }
    let report = &done["report"];
    let count = |k: &str| report[k].as_u64().unwrap() as usize;
    assert_eq!(done["state"], "completed");
    assert_eq!(count("succeeded"), contents.len(), "{report}");
    assert_eq!(count("skipped"), opened - contents.len());
    let items = report["items"].as_array().unwrap();
    let listed = |wanted: bool| {
        let note = |i: &&Value| (i["reasonKey"] == "image.icc_ignored") == wanted;
        let name = |i: &Value| i["name"].as_str().unwrap().to_owned();
        items.iter().filter(note).map(name).collect::<HashSet<_>>()
    };
    assert_eq!(listed(false), refused);
    assert_eq!(listed(true), HashSet::from(["bad-icc.png".to_owned()]));
    assert_eq!(app.assets().len(), contents.len());

    // Formes extrêmes : jusqu'au bout, sans fichier faux.
    for a in app.assets() {
        let name = a["fileName"].as_str().unwrap();
        if ["one.png", "tall.png", "wide.png", "alpha16.png"].contains(&name) {
            let id = app.enlarge(&a, 2);
            let png = json!([rendition("png", Value::Null, "srgb", "none")]);
            let done = app.export(&[id], png, &room.join("sorties"), "rename");
            assert_eq!(done["report"]["succeeded"], 1, "{name} : {done}");
        }
    }
    assert_eq!(names(&room.join("sorties")).len(), 4);
    let nothing = app.import(vec![fixture("hostile/empty.jpg")]);
    assert_eq!(nothing["state"], "failed");
}

#[test]
fn moved_changed_and_missing_originals() {
    let room = room("originaux");
    let (a, b) = (
        room.join("photos/a.png"),
        room.join("photos/copie de a.png"),
    );
    picture(&a, 200, 150, 1);
    fs::copy(&a, &b).unwrap();
    let app = open(&room);
    let done = app.import(vec![room.join("photos")]);
    assert_eq!(
        (&done["report"]["succeeded"], &done["report"]["skipped"]),
        (&json!(1), &json!(1))
    );
    let asset = app.assets().remove(0);
    let status = |app: &App| app.assets()[0]["status"].clone();

    // Un exemplaire disparaît : l'autre suffit.
    fs::remove_file(&a).unwrap();
    assert_eq!(status(&app), "available");
    app.enlarge(&asset, 2);

    // Le contenu change : la photo décodée reste juste, l'export avec EXIF refuse.
    picture(&b, 200, 150, 2);
    assert_eq!(status(&app), "changed");
    let id = app.enlarge(&asset, 3);
    let jpeg = json!([rendition("jpeg", json!(90), "srgb", "without_gps")]);
    let done = app.export(&[id], jpeg, &room.join("sorties"), "rename");
    assert_eq!(
        (&done["state"], &done["errorCode"]),
        (&json!("failed"), &json!("SOURCE_CHANGED"))
    );
    assert_eq!(
        done["report"]["items"][0]["reasonKey"],
        "errors.source_changed"
    );
    assert!(names(&room.join("sorties")).is_empty());

    fs::remove_file(&b).unwrap();
    assert_eq!(status(&app), "missing");
    let refused = app.plan(&[asset], json!({"mode": "scale", "factor": 2}));
    assert_eq!(refused.unwrap_err(), "plan.source_missing");
}

#[test]
fn cancel_then_retry() {
    let room = room("annuler");
    for i in 0..3 {
        picture(&room.join(format!("photos/{i}.png")), 1600, 1200, i);
    }
    let app = open(&room);
    app.import(vec![room.join("photos")]);
    let plan = app
        .plan(&app.assets(), json!({"mode": "scale", "factor": 4}))
        .unwrap();
    assert_eq!(
        (&plan["jobCount"], &plan["outputSize"]),
        (&json!(3), &Value::Null)
    );
    let jobs = app.start(&plan);
    let running = app.wait_for(&jobs[0], &["running", "qc"]);
    let queued = app.job(&jobs[2]);
    let change = |job: &Value| json!({"jobId": job["jobId"], "expectedVersion": job["version"]});
    let cancelled = app.ok("queue.cancel", change(&queued));
    assert_eq!(cancelled["state"], "cancelled");
    let stale = app.call("queue.cancel", change(&queued)).unwrap_err();
    assert_eq!(stale, "errors.changed_meanwhile");
    // Le travail en cours s'arrête vite, à toute étape.
    let asked = Instant::now();
    let mut job = running;
    while app.call("queue.cancel", change(&job)).is_err() {
        job = app.job(&jobs[0]);
    }
    let first = app.wait(&jobs[0]);
    assert_eq!(first["state"], "cancelled", "{first}");
    assert!(
        asked.elapsed() < Duration::from_secs(5),
        "{:?}",
        asked.elapsed()
    );
    assert_eq!(first["artifact"], Value::Null);

    assert_eq!(app.ok("queue.retry", change(&first))["state"], "queued");
    for id in &jobs[..2] {
        assert_eq!(app.wait(id)["state"], "completed");
    }
    let last = app.events_of("batch.state").pop().unwrap();
    assert_eq!(
        (&last["completed"], &last["cancelled"]),
        (&json!(2), &json!(1))
    );
    let work = fs::read_dir(room.join("data/work/jobs")).unwrap();
    assert_eq!(work.count(), 0, "fichiers de travail oubliés");
}

impl App {
    fn events_of(&self, name: &str) -> Vec<Value> {
        let events = self.screen.events.lock().unwrap();
        let ours = events.iter().filter(|e| e["body"]["event"] == name);
        ours.map(|e| e["body"]["payload"].clone()).collect()
    }
}

/// Peu de place : les images de travail s'effacent et se recalculent à l'identique.
#[test]
fn evicted_results_are_recomputed_identically() {
    let room = room("place");
    for i in 0..4 {
        picture(&room.join(format!("photos/{i}.png")), 300, 200, i);
    }
    let mut config = config(&room);
    config.store_limit = Some(4_000_000);
    let app = try_open(config).unwrap();
    app.import(vec![room.join("photos")]);
    let ids: Vec<_> = app.assets().iter().map(|a| app.enlarge(a, 2)).collect();
    let stored: u64 = fs::read_dir(room.join("data/work/store"))
        .unwrap()
        .map(|e| e.unwrap().metadata().unwrap().len())
        .sum();
    assert!(stored <= 4_000_000, "{stored}");
    let png = json!([rendition("png", Value::Null, "srgb", "none")]);
    let done = app.export(&ids, png, &room.join("sorties"), "rename");
    assert_eq!(done["report"]["succeeded"], 4, "{done}");
}

#[test]
fn bad_requests_are_refused_and_explained() {
    let room = room("refus");
    let app = open(&room);
    let nobody = "00000000-0000-4000-8000-000000000001";
    let samples = fs::read_to_string(root().join("contracts/samples/commands.json")).unwrap();
    let samples: Value = serde_json::from_str(&samples).unwrap();
    for (name, sample) in samples.as_object().unwrap() {
        for bad in [
            "",
            "null",
            "[]",
            "{\"x\": 1}",
            "\u{0}",
            "{\"assetId\": \"..\\\\..\"}",
        ] {
            let reply: Value = serde_json::from_str(&app.core.call(name, bad)).unwrap();
            assert_eq!(
                reply["error"]["messageKey"], "errors.invalid_request",
                "{name} {bad}"
            );
        }
        // Identifiants inconnus : une erreur claire, jamais une panne.
        for request in sample["request"].as_array().unwrap() {
            if let Err(key) = app.call(name, request.clone()) {
                assert!(key.starts_with("errors."), "{name} : {key}");
                assert!(
                    !["errors.catalog", "errors.disk"].contains(&key.as_str()),
                    "{name}"
                );
            }
        }
    }
    assert_eq!(
        app.call("system.exec", json!({})).unwrap_err(),
        "errors.invalid_request"
    );
    let import = json!({"grantIds": [nobody], "projectId": null, "recursive": false});
    assert_eq!(
        app.call("asset.import", import).unwrap_err(),
        "errors.grant_expired"
    );
    let own = app.grant(vec![room.join("data")]);
    let import = json!({"grantIds": own, "projectId": null, "recursive": true});
    assert_eq!(
        app.call("asset.import", import).unwrap_err(),
        "errors.own_folder"
    );

    picture(&room.join("photos/a.png"), 64, 48, 1);
    app.import(vec![room.join("photos/a.png")]);
    let asset = app.assets().remove(0);
    let edge = json!({"mode": "long_edge", "pixels": 64});
    let refused = app.plan(std::slice::from_ref(&asset), edge).unwrap_err();
    assert_eq!(refused, "plan.already_large_enough");
    let id = app.enlarge(&asset, 2);
    let to = room.join("sorties");
    for (what, value) in [("format", json!("tiff")), ("quality", json!(20))] {
        let mut r = rendition("jpeg", json!(90), "srgb", "none");
        r[what] = value;
        if what == "format" {
            r["quality"] = Value::Null;
        }
        let refused = app.plan_export(std::slice::from_ref(&id), json!([r]), &to);
        assert_eq!(refused.unwrap_err(), "errors.not_delivered", "{what}");
    }
    // Un fichier n'est pas un dossier de destination.
    let png = json!([rendition("png", Value::Null, "srgb", "none")]);
    let file = app.plan_export(&[id], png, &room.join("photos/a.png"));
    assert_eq!(file.unwrap_err(), "errors.grant_expired");
}

#[test]
fn start_refuses_what_it_cannot_trust() {
    let room = room("demarrage");
    let app = open(&room);
    let second = try_open(config(&room)).err();
    assert_eq!(second, Some(StartError::AlreadyOpen));
    drop(app);
    let app = open(&room);

    // Moteur échangé : son empreinte n'est plus celle de l'application.
    drop(app);
    let mut replaced = config(&room);
    replaced.worker_sha256 = "0".repeat(64);
    let app = try_open(replaced).unwrap();
    picture(&room.join("photos/a.png"), 64, 48, 1);
    let grants = app.grant(vec![room.join("photos/a.png")]);
    let request = json!({"grantIds": grants, "projectId": null, "recursive": false});
    let job = app.ok("asset.import", request);
    let job = app.wait(&job["jobId"]);
    assert_eq!((&job["state"], app.assets().len()), (&json!("failed"), 0));
    drop(app);

    // Catalogue abîmé : refus, et le fichier reste tel quel pour être réparé.
    let catalog = room.join("data/catalog/catalog.sqlite");
    let whole = fs::read(&catalog).unwrap();
    let mut broken = whole.clone();
    broken[..64].fill(7);
    fs::write(&catalog, &broken).unwrap();
    assert_eq!(
        try_open(config(&room)).err(),
        Some(StartError::CatalogDamaged)
    );
    assert_eq!(fs::read(&catalog).unwrap(), broken);

    // Catalogue d'une version plus récente (PRAGMA user_version = 99).
    let mut newer = whole.clone();
    newer[60..64].copy_from_slice(&99u32.to_be_bytes());
    fs::write(&catalog, &newer).unwrap();
    assert_eq!(
        try_open(config(&room)).err(),
        Some(StartError::CatalogTooRecent)
    );
    fs::write(&catalog, &whole).unwrap();
    open(&room);
}

/// Processus tué pendant un lot : rejoué par `killed_while_working`.
#[test]
#[ignore = "lancé par killed_while_working"]
fn child_works_until_killed() {
    let Some(room) = std::env::var_os("TP_ROOM").map(PathBuf::from) else {
        return;
    };
    let app = open(&room);
    let say = || {
        println!("\nexport");
        std::io::stdout().flush().unwrap();
    };
    if app.jobs().is_empty() {
        let done = app.import(vec![room.join("photos")]);
        assert_eq!(done["state"], "completed");
        let size = json!({"mode": "scale", "factor": 2});
        let plan = app.plan(&app.assets(), size).unwrap();
        let ids: Vec<_> = app.start(&plan).iter().map(|j| app.result(j)).collect();
        let all = json!([rendition("png", Value::Null, "srgb", "none")]);
        let plan = app.plan_export(&ids, all, &room.join("sorties")).unwrap();
        let request = json!({"planId": plan["planId"], "planHash": plan["planHash"],
            "collision": "rename"});
        app.ok("export.start", request);
    } else {
        app.resume();
    }
    say();
    std::thread::sleep(Duration::from_secs(600));
}

impl App {
    fn jobs(&self) -> Vec<Value> {
        let request = json!({"batchId": null, "assetId": null, "states": [],
            "cursor": null, "limit": 100});
        let jobs = self.ok("queue.list", request);
        jobs["items"].as_array().unwrap().clone()
    }

    fn result(&self, job: &Value) -> Value {
        self.wait(job)["artifact"]["artifactId"].clone()
    }

    /// Relance l'export s'il a été coupé trois fois sans avancer.
    fn resume(&self) -> Value {
        let export = self.jobs().remove(0);
        assert_eq!(export["kind"], "export");
        if export["state"] == "failed" {
            assert_eq!(export["errorCode"], "INTERNAL");
            let version = &export["version"];
            let request = json!({"jobId": export["jobId"], "expectedVersion": version});
            self.ok("queue.retry", request);
        }
        export["jobId"].clone()
    }
}

/// Fermer la fenêtre pendant un lot : il reprend à l'ouverture suivante.
#[test]
fn closing_keeps_the_work() {
    let room = room("fermeture");
    for i in 0..3 {
        picture(&room.join(format!("photos/{i}.png")), 1200, 900, i);
    }
    let app = open(&room);
    app.import(vec![room.join("photos")]);
    let size = json!({"mode": "scale", "factor": 4});
    let jobs = app.start(&app.plan(&app.assets(), size).unwrap());
    app.wait_for(&jobs[0], &["running", "qc"]);
    let asked = Instant::now();
    drop(app);
    assert!(
        asked.elapsed() < Duration::from_secs(5),
        "{:?}",
        asked.elapsed()
    );
    let app = open(&room);
    assert!(app.core.unfinished() > 0);
    for id in &jobs {
        let job = app.wait(id);
        assert_eq!(
            (&job["state"], &job["attempt"]),
            (&json!("completed"), &json!(1))
        );
    }
}

#[test]
fn killed_while_working() {
    let room = room("coupure");
    for i in 0..12 {
        picture(&room.join(format!("photos/{i:02}.png")), 700, 500, i);
    }
    worker();
    // Coupures à des moments différents, puis reprise à chaque fois.
    for wait in [150, 30, 260, 90, 400] {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "child_works_until_killed",
                "--ignored",
                "--nocapture",
            ])
            .env("TP_ROOM", &room)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        assert!(lines.map_while(Result::ok).any(|l| l == "export"));
        std::thread::sleep(Duration::from_millis(wait));
        child.kill().unwrap();
        child.wait().unwrap();
    }
    let started = Instant::now();
    let app = loop {
        match try_open(config(&room)) {
            Ok(app) => break app,
            Err(e) => assert!(started.elapsed() < Duration::from_secs(5), "{e}"),
        }
    };
    let done = app.wait(&app.resume());
    assert_eq!(
        app.jobs().iter().filter(|j| j["kind"] == "export").count(),
        1
    );
    assert_eq!(
        (&done["state"], &done["report"]["succeeded"]),
        (&json!("completed"), &json!(12))
    );
    // Douze fichiers exactement : ni doublon, ni reste provisoire, ni fichier coupé.
    let files = names(&room.join("sorties"));
    let expected: Vec<_> = (0..12).map(|i| format!("{i:02}_1400x1000.png")).collect();
    assert_eq!(files, expected);
    let list = json!({"jobId": done["jobId"], "cursor": null, "limit": 100});
    for item in app.ok("export.list", list)["items"].as_array().unwrap() {
        let file = room
            .join("sorties")
            .join(item["fileName"].as_str().unwrap());
        assert_eq!(item["sha256"], json!(sha(&file)));
    }
}

/// Un lot de 100 photos, dont une abîmée.
#[test]
fn a_hundred_photos() {
    let room = room("cent");
    for i in 0..100 {
        picture(&room.join(format!("photos/{i:03}.png")), 160, 120, i);
    }
    fs::copy(fixture("hostile/truncated.jpg"), room.join("photos/x.jpg")).unwrap();
    let app = open(&room);
    let done = app.import(vec![room.join("photos")]);
    assert_eq!(
        (&done["report"]["succeeded"], &done["report"]["failed"]),
        (&json!(100), &json!(1))
    );
    let assets = app.assets();
    let plan = app
        .plan(&assets, json!({"mode": "long_edge", "pixels": 480}))
        .unwrap();
    let jobs = app.start(&plan);
    let ids: Vec<_> = jobs.iter().map(|j| app.result(j)).collect();
    let jpeg = json!([rendition("jpeg", json!(85), "srgb", "without_gps")]);
    let done = app.export(&ids, jpeg, &room.join("sorties"), "rename");
    assert_eq!(done["report"]["succeeded"], 100);
    assert_eq!(names(&room.join("sorties")).len(), 100);
    // Après une mesure, la durée d'un prochain lot est estimée.
    let plan = app
        .plan(&assets, json!({"mode": "scale", "factor": 2}))
        .unwrap();
    assert_ne!(plan["durationMs"], Value::Null);
}
