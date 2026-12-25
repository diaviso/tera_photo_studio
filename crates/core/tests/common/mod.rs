//! Le cœur et son vrai moteur isolé, pilotés comme par la fenêtre.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tp_core::{Config, Core, Host, StartError};
use tp_protocol::commands::PickerPurpose;
use tp_protocol::events::EventMessage;

pub fn root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.parent().unwrap().parent().unwrap().to_owned()
}

pub fn fixture(name: &str) -> PathBuf {
    root().join("fixtures/images").join(name)
}

pub fn sha(path: &Path) -> String {
    let hash = Sha256::digest(fs::read(path).unwrap());
    tp_image_core::raster::hex(&hash)
}

/// Construit le moteur une fois, et rend son chemin et son empreinte.
pub fn worker() -> &'static (PathBuf, String) {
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
pub struct Screen {
    pub picks: Mutex<Vec<PathBuf>>,
    pub events: Mutex<Vec<Value>>,
    pub pixels: Mutex<Vec<Vec<u8>>>,
    pub revealed: Mutex<Vec<PathBuf>>,
}

pub struct Window(Arc<Screen>);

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

pub struct App {
    pub core: Core,
    pub screen: Arc<Screen>,
}

pub fn room(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("core-{name}"));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("photos")).unwrap();
    fs::create_dir_all(folder.join("sorties")).unwrap();
    fs::canonicalize(folder).unwrap()
}

pub fn config(room: &Path) -> Config {
    let (path, sha) = worker().clone();
    Config {
        data: room.join("data"),
        worker: path,
        worker_sha256: sha,
        version: "0.1.0".into(),
        store_limit: None,
    }
}

pub fn try_open(config: Config) -> Result<App, StartError> {
    let screen = Arc::new(Screen::default());
    let core = Core::start(config, Box::new(Window(Arc::clone(&screen))))?;
    Ok(App { core, screen })
}

pub fn open(room: &Path) -> App {
    try_open(config(room)).unwrap()
}

impl App {
    pub fn call(&self, name: &str, request: Value) -> Result<Value, String> {
        let reply = self.core.call(name, &request.to_string());
        let mut reply: Value = serde_json::from_str(&reply).unwrap();
        if reply["ok"] == true {
            Ok(reply["data"].take())
        } else {
            Err(reply["error"]["messageKey"].as_str().unwrap().to_owned())
        }
    }

    pub fn ok(&self, name: &str, request: Value) -> Value {
        let reply = self.call(name, request);
        reply.unwrap_or_else(|e| panic!("{name} : {e}"))
    }

    pub fn grant(&self, paths: Vec<PathBuf>) -> Vec<Value> {
        *self.screen.picks.lock().unwrap() = paths;
        let request = json!({"purpose": "import_files", "multiple": true});
        let grants = self.ok("picker.open", request);
        let grants = grants["grants"].as_array().unwrap().iter();
        grants.map(|g| g["grantId"].clone()).collect()
    }

    pub fn import(&self, paths: Vec<PathBuf>) -> Value {
        let grants = self.grant(paths);
        let request = json!({"grantIds": grants, "projectId": null, "recursive": true});
        let job = self.ok("asset.import", request);
        self.wait(&job["jobId"])
    }

    pub fn job(&self, id: &Value) -> Value {
        self.ok("queue.get", json!({"jobId": id}))
    }

    pub fn wait(&self, id: &Value) -> Value {
        self.wait_for(id, &["completed", "failed", "cancelled"])
    }

    pub fn wait_for(&self, id: &Value, states: &[&str]) -> Value {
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

    pub fn assets(&self) -> Vec<Value> {
        self.list(json!({}), "imported", 0, 200).0
    }

    /// Photos qui répondent à ces critères ; les autres critères restent vides.
    pub fn list(&self, query: Value, sort: &str, offset: u32, limit: u32) -> (Vec<Value>, u64) {
        let descending = ["imported", "rating", "taken"].contains(&sort);
        let request = json!({"query": criteria(query), "sort": sort, "descending": descending,
            "offset": offset, "limit": limit});
        let list = self.ok("asset.list", request);
        let items = list["items"].as_array().unwrap().clone();
        (items, list["total"].as_u64().unwrap())
    }

    /// Noms des photos trouvées, dans l'ordre alphabétique.
    pub fn found(&self, query: Value) -> Vec<String> {
        let name = |a: &Value| a["fileName"].as_str().unwrap().to_owned();
        self.list(query, "name", 0, 200)
            .0
            .iter()
            .map(name)
            .collect()
    }

    /// Attend que la première photo ait cet état : il est vérifié en arrière-plan.
    pub fn wait_status(&self, status: &str) {
        let started = Instant::now();
        while self.assets()[0]["status"] != status {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "jamais {status}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn plan(&self, assets: &[Value], dimension: Value) -> Result<Value, String> {
        let ids: Vec<_> = assets.iter().map(|a| a["assetId"].clone()).collect();
        let workflow = json!({"workflowId": "classic-upscale", "version": 1});
        let request = json!({"assetIds": ids, "workflow": workflow,
            "dimension": dimension, "upscaleOnly": true});
        self.call("batch.plan", request)
    }

    pub fn start(&self, plan: &Value) -> Vec<Value> {
        let request = json!({"planId": plan["planId"], "planHash": plan["planHash"],
            "consentIds": []});
        let batch = self.ok("batch.start", request);
        batch["jobIds"].as_array().unwrap().clone()
    }

    pub fn enlarge(&self, asset: &Value, factor: u32) -> Value {
        let size = json!({"mode": "scale", "factor": factor});
        let plan = self.plan(std::slice::from_ref(asset), size).unwrap();
        let job = self.wait(&self.start(&plan)[0]);
        assert_eq!(job["state"], "completed", "{job}");
        job["artifact"]["artifactId"].clone()
    }

    pub fn plan_export(
        &self,
        ids: &[Value],
        renditions: Value,
        to: &Path,
    ) -> Result<Value, String> {
        let grant = self.grant(vec![to.to_owned()]).remove(0);
        let request = json!({"artifactIds": ids, "renditions": renditions,
            "destinationGrantId": grant, "nameTemplate": "{stem}_{width}x{height}"});
        self.call("export.plan", request)
    }

    pub fn export(&self, ids: &[Value], renditions: Value, to: &Path, collision: &str) -> Value {
        let plan = self.plan_export(ids, renditions, to).unwrap();
        let request = json!({"planId": plan["planId"], "planHash": plan["planHash"],
            "collision": collision});
        let job = self.ok("export.start", request.clone());
        // Un double clic ne lance pas deux exports.
        assert_eq!(self.ok("export.start", request), job);
        self.wait(&job["jobId"])
    }

    pub fn preview(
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

/// Critères complets d'une recherche.
pub fn criteria(changes: Value) -> Value {
    let mut query = json!({"view": "all", "projectId": null, "collectionId": null,
        "folderId": null, "text": "", "tagIds": [], "minRating": 0, "flags": [],
        "signals": [], "mediaType": null});
    for (key, value) in changes.as_object().unwrap() {
        query[key] = value.clone();
    }
    query
}

pub fn rendition(format: &str, quality: Value, color: &str, metadata: &str) -> Value {
    json!({"dimension": null, "upscaleOnly": true, "format": format, "bitDepth": 8,
        "quality": quality, "color": {"kind": color}, "metadata": metadata, "watermarkId": null})
}

pub fn names(folder: &Path) -> Vec<String> {
    let names = fs::read_dir(folder).unwrap();
    let mut names: Vec<_> = names
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// Image de synthèse sans personne, différente pour chaque graine.
pub fn picture(path: &Path, width: u32, height: u32, seed: u32) {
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

pub fn stamp(path: &Path) -> (String, SystemTime) {
    (sha(path), fs::metadata(path).unwrap().modified().unwrap())
}

impl App {
    pub fn jobs(&self) -> Vec<Value> {
        let request = json!({"batchId": null, "assetId": null, "states": [],
            "cursor": null, "limit": 100});
        let jobs = self.ok("queue.list", request);
        jobs["items"].as_array().unwrap().clone()
    }

    pub fn result(&self, job: &Value) -> Value {
        self.wait(job)["artifact"]["artifactId"].clone()
    }

    /// Relance l'export s'il a été coupé trois fois sans avancer.
    pub fn resume(&self) -> Value {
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
