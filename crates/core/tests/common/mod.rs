//! Le cœur et son vrai moteur isolé, pilotés comme par la fenêtre.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tp_core::{Config, Core, Host, People, Question, Secret, Shipped, StartError};
use tp_image_core::shield::Shield;
use tp_protocol::commands::PickerPurpose;
use tp_protocol::common::{CoverageState, Slug};
use tp_protocol::events::EventMessage;
use tp_protocol::settings::Language;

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

/// Lecteur construit sur cet ordinateur, posé à côté du moteur.
fn reader(folder: &str, name: &str) -> Option<(PathBuf, String)> {
    let built = root().join(".local").join(folder).join(name);
    let sha = built.is_file().then(|| sha(&built))?;
    let path = worker().0.with_file_name(name);
    if !path.is_file() || self::sha(&path) != sha {
        fs::copy(built, &path).unwrap();
    }
    Some((path, sha))
}

/// Lecteur RAW (`scripts/libraw.ps1`).
pub fn raw_reader() -> Option<(PathBuf, String)> {
    static READER: OnceLock<Option<(PathBuf, String)>> = OnceLock::new();
    let find = || reader("libraw", "tp-raw.dll");
    READER.get_or_init(find).clone()
}

/// Lecteur HEIC (`scripts/heic.ps1`).
pub fn heic_reader() -> Option<(PathBuf, String)> {
    static READER: OnceLock<Option<(PathBuf, String)>> = OnceLock::new();
    let find = || reader("libde265", "tp-heic.dll");
    READER.get_or_init(find).clone()
}

#[derive(Default)]
pub struct Screen {
    pub picks: Mutex<Vec<PathBuf>>,
    pub events: Mutex<Vec<Value>>,
    pub pixels: Mutex<Vec<Vec<u8>>>,
    pub revealed: Mutex<Vec<PathBuf>>,
    /// Installateurs que la fenêtre aurait lancés.
    pub installed: Mutex<Vec<PathBuf>>,
    /// Boîtes de Windows affichées, et réponses à leur donner, dans l'ordre.
    pub questions: Mutex<Vec<String>>,
    pub answers: Mutex<Vec<bool>>,
    /// Clés à coller dans la boîte de Windows, dans l'ordre.
    pub secrets: Mutex<Vec<String>>,
    /// Tenu par un essai : la boîte reste affichée.
    pub hold: Mutex<()>,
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
    fn install(&self, installer: &Path) -> std::io::Result<()> {
        self.0.installed.lock().unwrap().push(installer.to_owned());
        Ok(())
    }
    fn confirm(&self, question: &Question<'_>, _: Language) -> bool {
        self.0.questions.lock().unwrap().push(match question {
            Question::WeakerMode { photo, from, to } => format!("{photo} : {from:?} vers {to:?}"),
            Question::AcceptResult { photo } => format!("{photo} : accepter"),
            Question::NobodyThere { photo } => format!("{photo} : personne"),
            Question::InstallModel {
                name,
                publisher,
                license,
                host,
                bytes,
            } => format!("{} de {publisher}, {license}, {host}, {bytes}", name.fr.0),
            Question::ImportModel { file, bytes } => format!("{file} : importer, {bytes}"),
            Question::RestoreBackup {
                photos,
                now,
                lost,
                jobs,
                ..
            } => format!(
                "remettre {photos} photos à la place de {now}, {lost} de moins, {jobs} travaux"
            ),
            Question::Rescue { photos, .. } => format!("secours : {photos}"),
            Question::InstallUpdate {
                version,
                from,
                host,
                jobs,
                ..
            } => format!("de {from} à {version}, {host:?}, {jobs} travaux"),
            Question::GoBack {
                version,
                from,
                copy,
                ..
            } => format!("de {from} vers {version}, copie : {}", copy.is_some()),
            Question::AllowServices => "autoriser les services".to_owned(),
            Question::Budget { micros } => format!("budget : {micros}"),
            Question::SendPhoto {
                photo,
                service,
                model,
                sent,
                made,
                most,
                ..
            } => format!(
                "{photo} : {service}, {model}, {} vers {}, {most}",
                sent.width, made.width
            ),
            Question::RegisterServer {
                name,
                address,
                token,
            } => format!("{name} : ajouter {address}, {token}"),
            Question::CallTool {
                server,
                tool,
                arguments,
            } => format!("{server} : {tool}, {arguments}"),
        });
        let _shown = self.0.hold.lock().unwrap();
        // Sans réponse prévue, la boîte est fermée.
        let mut answers = self.0.answers.lock().unwrap();
        !answers.is_empty() && answers.remove(0)
    }
    fn secret(&self, _: &str, _: Language) -> std::io::Result<Option<Secret>> {
        let mut keys = self.0.secrets.lock().unwrap();
        if keys.is_empty() {
            return Ok(None);
        }
        Ok(Secret::new(&keys.remove(0)))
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
        worker: Shipped { path, sha256: sha },
        raw: raw_reader().map(|(path, sha256)| Shipped { path, sha256 }),
        heic: heic_reader().map(|(path, sha256)| Shipped { path, sha256 }),
        detector: None,
        hub: None,
        updates: None,
        upscalers: None,
        outside: None,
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
        self.wait_for(id, &["completed", "needs_review", "failed", "cancelled"])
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
        self.preview_of(asset, size, out, json!({"artifactId": artifact}))
    }

    /// Attend la fin des travaux de fond lancés au démarrage.
    pub fn settle(&self) {
        let started = Instant::now();
        let left = || {
            let r = json!({"projectId": null});
            self.ok("library.overview", r)["counts"]["unanalyzed"] != 0
        };
        while self.core.unfinished() > 0 || left() {
            assert!(started.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Aperçu complet ; `what` précise la révision, le brouillon ou la façon de montrer.
    pub fn preview_of(
        &self,
        asset: &Value,
        size: (u32, u32),
        out: (u32, u32),
        what: Value,
    ) -> Vec<u8> {
        static GENERATION: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        let generation = GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let viewport = json!({"x": 0, "y": 0, "size": {"width": size.0, "height": size.1},
            "output": {"width": out.0, "height": out.1}});
        let mut request = json!({"assetId": asset, "revisionId": null, "artifactId": null,
            "draft": null, "viewport": viewport, "uncropped": false, "untouched": false,
            "pane": 0, "generation": generation});
        for (key, value) in what.as_object().unwrap() {
            request[key] = value.clone();
        }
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

/// Paysage de synthèse : des taches de couleur, très différentes d'une graine à l'autre.
pub fn scene(path: &Path, width: u32, height: u32, seed: u32, blur: f32) {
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
    pub fn recipe(&self, id: &Value) -> Value {
        self.ok("recipe.get", json!({"assetId": id}))
    }

    pub fn try_edit(&self, id: &Value, adjustments: Value) -> Result<Value, String> {
        let current = self.recipe(id)["snapshot"]["revisionId"].clone();
        let request = json!({"assetId": id, "expectedRevisionId": current,
            "adjustments": adjustments});
        self.call("recipe.commit", request)
    }

    pub fn edit(&self, id: &Value, adjustments: Value) -> Value {
        self.try_edit(id, adjustments).unwrap()
    }

    pub fn nobody(&self, id: &Value, nobody: bool) -> Value {
        let answer = if nobody { "nobody" } else { "forget" };
        let request = json!({"assetIds": [id], "answer": answer, "added": []});
        self.ok("coverage.confirm", request)
    }

    pub fn version(&self) -> u64 {
        self.assets()[0]["thumbVersion"].as_u64().unwrap()
    }

    /// Attend une vignette plus récente que celle-ci.
    pub fn redrawn(&self, id: &Value, than: u64) -> Vec<u8> {
        let started = Instant::now();
        while self.version() <= than {
            assert!(started.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(20));
        }
        self.core.thumbnail(id.as_str().unwrap()).unwrap()
    }

    pub fn view(&self, id: &Value, size: (u32, u32), what: Value) -> Vec<u8> {
        self.preview_of(id, size, size, what)
    }
}

/// Dossier neuf, application ouverte, et une photo importée sans personne dessus.
pub fn one(name: &str) -> (PathBuf, App, Value) {
    let room = room(name);
    let photo = room.join("photos/décor.png");
    scene(&photo, 320, 240, 1, 0.0);
    let app = open(&room);
    app.import(vec![photo]);
    app.settle();
    let id = app.assets()[0]["assetId"].clone();
    (room, app, id)
}

impl App {
    pub fn answer(&self, yes: bool) {
        self.screen.answers.lock().unwrap().push(yes);
    }

    /// Questions posées depuis la dernière fois.
    pub fn asked(&self) -> Vec<String> {
        std::mem::take(&mut *self.screen.questions.lock().unwrap())
    }

    pub fn try_mode(&self, id: &Value, mode: &str) -> Result<Value, String> {
        let current = self.recipe(id)["snapshot"]["revisionId"].clone();
        let request = json!({"assetId": id, "mode": mode, "expectedRevisionId": current});
        self.call("identity.setMode", request)
    }

    /// Passe en Pro, en le confirmant.
    pub fn pro(&self, id: &Value) {
        self.answer(true);
        assert_eq!(self.try_mode(id, "PRO").unwrap()["applied"], true);
        self.asked();
    }

    pub fn guard(&self, result: &Value) -> Value {
        self.ok("guard.get", json!({"artifactId": result}))
    }

    /// Attend cet événement : il suit de peu l'état lu dans le catalogue.
    pub fn event(&self, wanted: impl Fn(&Value) -> bool) -> Value {
        let started = Instant::now();
        loop {
            let events = self.screen.events.lock().unwrap().clone();
            if let Some(found) = events.iter().map(|e| &e["body"]).find(|b| wanted(b)) {
                return found.clone();
            }
            assert!(started.elapsed() < Duration::from_secs(10), "événement");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Ce qu'un détecteur fiable aurait trouvé.
    pub fn detected(&self, id: &Value, mask: &Shield) {
        let found = People {
            state: CoverageState::Reliable,
            reasons: Vec::new(),
            detector: Slug("essai-1".into()),
            mask: Some(mask.clone()),
        };
        let id = serde_json::from_value(id.clone()).unwrap();
        self.core.store_people(id, &found).unwrap();
    }
}

/// Image grise de huit bits : sa taille et ses valeurs.
pub fn grey(path: &Path) -> ((u32, u32), Vec<u8>) {
    let file = std::io::BufReader::new(fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    let step = info.buffer_size() / (info.width * info.height) as usize;
    let values = pixels.chunks_exact(step).map(|p| p[0]).collect();
    ((info.width, info.height), values)
}

pub fn write_grey(path: &Path, (width, height): (u32, u32), pixels: &[u8]) {
    let file = fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Grayscale);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(pixels).unwrap();
}

/// Carte d'une photo dont la protection est connue pixel par pixel. Jamais moins protégée :
/// une cellule prend la plus forte des valeurs qu'elle touche.
pub fn shield((width, height): (u32, u32), pixels: &[u8]) -> Shield {
    let (w, h) = Shield::size_for(width, height).unwrap();
    let span = |i: u32, n: u32, of: u32| {
        let at = |i: u32| f64::from(i) * f64::from(of) / f64::from(n);
        at(i) as u32..(at(i + 1).ceil() as u32).min(of)
    };
    let cell = |i: u32| {
        let touched = |y| span(i % w, w, width).map(move |x| (y * width + x) as usize);
        let rows = span(i / w, h, height);
        rows.flat_map(touched).map(|n| pixels[n]).max().unwrap()
    };
    Shield::new(w, h, (0..w * h).map(cell).collect()).unwrap()
}

/// Scène de synthèse : un ovale de la couleur et du grain d'une peau, et son masque.
pub fn portrait(name: &str, photo: &str) -> (PathBuf, App, Value, Vec<bool>) {
    let room = room(name);
    let photo = room.join("photos").join(photo);
    fs::copy(fixture("protection/scene.png"), &photo).unwrap();
    let app = open(&room);
    app.import(vec![photo]);
    app.settle();
    let id = app.assets()[0]["assetId"].clone();
    let (size, cells) = grey(&fixture("protection/mask.png"));
    app.detected(&id, &shield(size, &cells));
    (room, app, id, cells.iter().map(|c| *c == 255).collect())
}
