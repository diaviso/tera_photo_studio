//! Modèles d'IA : catalogue signé, installation, import, prêt. Le « site » est un petit serveur
//! de cet ordinateur ; aucun essai n'utilise Internet. Sans les fichiers de
//! `scripts/modeles.ps1`, ceux qui demandent le vrai moteur ne s'exécutent pas et le disent.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/onnx.rs"]
#[allow(dead_code)]
mod onnx;

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use common::*;
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tp_core::catalogue::{SignedCatalog, open as open_catalog, read, signed_message};
use tp_core::{Config, Detector, Hub, Reply, Shipped, Web};
use tp_image_core::raster::hex;

// Le site d'essai.

#[derive(Clone, Debug, Default, PartialEq)]
struct Asked {
    host: String,
    target: String,
    range: Option<String>,
    if_range: Option<String>,
}

#[derive(Clone, Default)]
struct Answer {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
    /// Coupe la liaison après tant d'octets.
    cut: Option<usize>,
    /// Garde la liaison ouverte et muette au lieu de la couper.
    hang: bool,
    /// N'annonce pas la longueur.
    silent: bool,
}

type Rule = Box<dyn Fn(&Asked, usize) -> Answer + Send + Sync>;

struct Site {
    port: u16,
    asked: Mutex<Vec<Asked>>,
    rule: Mutex<Rule>,
    closed: AtomicBool,
}

impl Site {
    /// `rule` reçoit la demande et le nombre de demandes déjà reçues.
    fn new(rule: impl Fn(&Asked, usize) -> Answer + Send + Sync + 'static) -> Arc<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let site = Arc::new(Self {
            port: listener.local_addr().unwrap().port(),
            asked: Mutex::default(),
            rule: Mutex::new(Box::new(rule)),
            closed: AtomicBool::new(false),
        });
        let mine = Arc::clone(&site);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let site = Arc::clone(&mine);
                std::thread::spawn(move || site.serve(stream));
            }
        });
        site
    }

    fn becomes(&self, rule: impl Fn(&Asked, usize) -> Answer + Send + Sync + 'static) {
        *self.rule.lock().unwrap() = Box::new(rule);
    }

    fn asked(&self) -> Vec<Asked> {
        self.asked.lock().unwrap().clone()
    }

    fn serve(&self, mut stream: TcpStream) -> Option<()> {
        let mut lines = BufReader::new(stream.try_clone().ok()?).lines();
        let first = lines.next()?.ok()?;
        let mut asked = Asked {
            target: first.split(' ').nth(1)?.to_owned(),
            ..Asked::default()
        };
        for line in lines.map_while(Result::ok).take_while(|l| !l.is_empty()) {
            let (name, value) = line.split_once(": ")?;
            let value = value.to_owned();
            match name {
                "Host" => asked.host = value,
                "Range" => asked.range = Some(value),
                "If-Range" => asked.if_range = Some(value),
                other => panic!("en-tête inattendu : {other}"),
            }
        }
        let count = {
            let mut all = self.asked.lock().unwrap();
            all.push(asked.clone());
            all.len() - 1
        };
        let a = (self.rule.lock().unwrap())(&asked, count);
        write!(stream, "HTTP/1.1 {} X\r\n", a.status).ok()?;
        for (name, value) in &a.headers {
            write!(stream, "{name}: {value}\r\n").ok()?;
        }
        if !a.silent {
            write!(stream, "content-length: {}\r\n", a.body.len()).ok()?;
        }
        write!(stream, "\r\n").ok()?;
        stream
            .write_all(&a.body[..a.cut.unwrap_or(a.body.len())])
            .ok()?;
        while a.hang && !self.closed.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(10));
        }
        Some(())
    }
}

/// Fait comme la bibliothèque de Windows, vers le site d'essai.
struct Line(Arc<Site>);

struct Counted {
    stream: BufReader<TcpStream>,
    left: Option<u64>,
}

impl Read for Counted {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = self.stream.read(out)?;
        match &mut self.left {
            Some(left) if n == 0 && *left > 0 => Err(io::ErrorKind::UnexpectedEof.into()),
            Some(left) => {
                *left = left.saturating_sub(n as u64);
                Ok(n)
            }
            None => Ok(n),
        }
    }
}

impl Web for Line {
    fn get(&self, host: &str, target: &str, from: u64, etag: Option<&str>) -> io::Result<Reply> {
        let mut stream = TcpStream::connect(("127.0.0.1", self.0.port))?;
        write!(stream, "GET {target} HTTP/1.1\r\nHost: {host}\r\n")?;
        if from > 0 {
            write!(
                stream,
                "Range: bytes={from}-\r\nIf-Range: {}\r\n",
                etag.unwrap()
            )?;
        }
        write!(stream, "\r\n")?;
        let mut stream = BufReader::new(stream);
        let mut line = String::new();
        stream.read_line(&mut line)?;
        let status = line.split(' ').nth(1).and_then(|s| s.parse().ok());
        let mut headers = HashMap::new();
        loop {
            line.clear();
            stream.read_line(&mut line)?;
            let Some((name, value)) = line.trim_end().split_once(": ") else {
                break;
            };
            headers.insert(name.to_owned(), value.to_owned());
        }
        let left = headers.get("content-length").and_then(|l| l.parse().ok());
        Ok(Reply {
            status: status.ok_or(io::ErrorKind::ConnectionAborted)?,
            location: headers.remove("location"),
            etag: headers.remove("etag"),
            length: left,
            range: headers.remove("content-range"),
            body: Box::new(Counted { stream, left }),
        })
    }
}

fn status(status: u16) -> Answer {
    Answer {
        status,
        ..Answer::default()
    }
}

fn sent_to(location: &str) -> Answer {
    Answer {
        headers: vec![("location", location.into())],
        ..status(302)
    }
}

const TAG: &str = "\"v1\"";

/// Sert ce fichier, en entier ou à partir de l'octet demandé.
fn file(asked: &Asked, bytes: &[u8]) -> Answer {
    let tag = ("etag", TAG.to_owned());
    let from = asked.range.as_ref().map(|r| {
        let from = r.strip_prefix("bytes=").unwrap().strip_suffix('-').unwrap();
        from.parse::<usize>().unwrap()
    });
    match from {
        Some(from) if asked.if_range.as_deref() == Some(TAG) => {
            let range = format!("bytes {from}-{}/{}", bytes.len() - 1, bytes.len());
            Answer {
                headers: vec![tag, ("content-range", range)],
                body: bytes[from..].to_vec(),
                ..status(206)
            }
        }
        _ => Answer {
            headers: vec![tag],
            body: bytes.to_vec(),
            ..status(200)
        },
    }
}

/// Comme le vrai site : l'adresse du catalogue renvoie vers un serveur de fichiers.
fn served(bytes: Vec<u8>) -> impl Fn(&Asked, usize) -> Answer + Send + Sync + 'static {
    move |asked, _| match asked.host.as_str() {
        "huggingface.co" => sent_to("https://us.aws.cdn.hf.co/f?signature=abc"),
        "us.aws.cdn.hf.co" => file(asked, &bytes),
        other => panic!("site interdit contacté : {other}"),
    }
}

// Le catalogue d'essai, signé par une clé qui n'existe que pendant l'essai.

fn keys() -> &'static Ed25519KeyPair {
    static KEYS: OnceLock<Ed25519KeyPair> = OnceLock::new();
    KEYS.get_or_init(|| {
        let secret = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        Ed25519KeyPair::from_pkcs8(secret.as_ref()).unwrap()
    })
}

fn public() -> String {
    hex(keys().public_key().as_ref())
}

fn entry(id: &str, release: &str, bytes: &[u8]) -> Value {
    json!({
        "manifest": {
            "schemaVersion": 1, "modelId": id, "release": release, "kind": "denoise",
            "artifact": {
                "sourceUrl": "https://huggingface.co/essai/modele/resolve/0123456/m.onnx",
                "sizeBytes": bytes.len(), "sha256": hex(&Sha256::digest(bytes)), "format": "onnx"
            },
            "licenses": {
                "code": "MIT", "weights": "MIT", "redistribution": "yes",
                "commercialUse": "yes", "source": "https://example.com/licence"
            },
            "compatibility": {
                "os": ["windows-x64"], "runtimePack": "onnxruntime-directml@1.24.4",
                "providers": ["cpu"], "minVramMb": null, "minRamMb": null
            },
            "capabilities": {
                "scales": [], "channels": [3], "inputColor": "srgb", "inputRange": "0..1",
                "maxTile": 512, "tileMultiple": 16, "overlap": 32, "operationClass": "C",
                "identityModes": ["outside_protected_only"]
            },
            "selfTest": {"fixtureId": "gradient-v1", "toleranceProfile": "keeps-picture-v1"},
            "origin": {"publisher": "Auteur d'essai", "revision": "0123456", "signature": null}
        },
        "name": {"fr": "Modèle d'essai", "en": "Test model"},
        "summary": {"fr": "Ne change rien.", "en": "Changes nothing."},
        "credits": ["Auteur d'essai"],
        "texts": ["mit-essai"]
    })
}

fn catalog(sequence: u32, models: &[Value]) -> Vec<u8> {
    let text = json!({"id": "mit-essai", "title": "Licence MIT", "body": "MIT License\n"});
    let all = json!({"schemaVersion": 1, "sequence": sequence,
        "issuedAt": "2026-12-25T00:00:00Z", "texts": [text], "models": models});
    all.to_string().into_bytes()
}

fn signed(bytes: Vec<u8>) -> SignedCatalog {
    let signature = hex(keys().sign(&signed_message(&bytes)).as_ref());
    SignedCatalog { bytes, signature }
}

fn hub(site: &Arc<Site>, sequence: u32, models: &[Value]) -> Hub {
    Hub {
        catalog: signed(catalog(sequence, models)),
        keys: vec![public()],
        web: Arc::new(Line(Arc::clone(site))),
        limit: None,
    }
}

// L'application.

/// Un moteur introuvable : tout se passe jusqu'à l'essai du modèle, et l'essai le dit.
fn no_engine() -> Detector {
    let nowhere = |name: &str| Shipped {
        path: Path::new(env!("CARGO_TARGET_TMPDIR")).join(name),
        sha256: String::new(),
    };
    Detector {
        program: nowhere("absent.exe"),
        runtime: nowhere("absent.dll"),
        libraries: Vec::new(),
        folder: PathBuf::new(),
        models: Vec::new(),
    }
}

/// Le vrai moteur isolé, et la bibliothèque de calcul de cet ordinateur.
fn engine() -> Option<Detector> {
    static BUILT: OnceLock<Shipped> = OnceLock::new();
    let runtime = root().join(".local/modeles/onnxruntime.dll");
    if !runtime.is_file() {
        println!("moteur absent (scripts/modeles.ps1) : essai non exécuté");
        return None;
    }
    let program = BUILT.get_or_init(|| {
        let built = Command::new(env!("CARGO"))
            .args(["build", "--quiet", "-p", "tp-ai-worker"])
            .current_dir(root())
            .status()
            .unwrap();
        assert!(built.success());
        let target = Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap();
        let path = target.join("debug/tp-ai-engine.exe");
        Shipped {
            sha256: sha(&path),
            path,
        }
    });
    Some(Detector {
        program: program.clone(),
        runtime: Shipped {
            sha256: sha(&runtime),
            path: runtime,
        },
        ..no_engine()
    })
}

fn start(room: &Path, detector: Detector, hub: Hub) -> App {
    try_open(Config {
        detector: Some(detector),
        hub: Some(hub),
        ..config(room)
    })
    .unwrap()
}

fn which(id: &str, release: &str) -> Value {
    json!({"modelId": id, "release": release})
}

impl App {
    fn try_install(&self, model: &Value, yes: bool) -> Result<Value, String> {
        let plan = self.call("model.probe", model.clone())?;
        self.answer(yes);
        let request = json!({"model": model, "planHash": plan["planHash"]});
        self.call("model.install", request)
    }

    fn install(&self, model: &Value) -> Value {
        let done = self.try_install(model, true).unwrap();
        assert_eq!(done["accepted"], true);
        done["task"]["taskId"].clone()
    }

    /// Cette version, telle que montrée dans le catalogue.
    fn listed(&self, model: &Value) -> Value {
        let mut all = self.ok("model.catalog", json!({}))["items"].take();
        let mut all = all.as_array_mut().unwrap().iter_mut();
        all.find(|m| m["model"] == *model).unwrap().take()
    }

    fn installed(&self) -> Vec<Value> {
        let all = self.ok("model.installed", json!({}))["items"].take();
        all.as_array().unwrap().clone()
    }

    fn until(&self, model: &Value, states: &[&str]) -> Value {
        let started = Instant::now();
        loop {
            let seen = self.listed(model);
            if states.contains(&seen["state"].as_str().unwrap()) {
                return seen;
            }
            assert!(started.elapsed() < Duration::from_secs(60), "{seen}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Attend la fin de cet import, et rend le modèle ou la raison du refus.
    fn import_model(&self, path: &Path) -> Result<Value, String> {
        let grant = self.grant(vec![path.to_owned()]).remove(0);
        self.answer(true);
        let task = self.call("model.import", json!({"grantId": grant}))?["task"].take();
        let started = Instant::now();
        loop {
            let mine = |m: &&Value| m["model"] == task["model"];
            let all = self.installed();
            let seen = all.iter().find(mine).unwrap();
            match seen["state"].as_str().unwrap() {
                "ready" | "quarantined" => return Ok(seen.clone()),
                "failed" => {
                    let gone = self.ok("model.cancel", json!({"taskId": task["taskId"]}));
                    assert_eq!(gone["state"], "not_installed");
                    return Err(seen["reasonKey"].as_str().unwrap().to_owned());
                }
                _ => assert!(started.elapsed() < Duration::from_secs(60), "{seen}"),
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Fichiers présents dans le dossier des modèles.
fn kept(room: &Path) -> Vec<String> {
    fn walk(at: &Path, out: &mut Vec<PathBuf>) {
        for e in fs::read_dir(at).unwrap().map(|e| e.unwrap().path()) {
            if e.is_dir() {
                walk(&e, out);
            } else {
                out.push(e);
            }
        }
    }
    let (base, mut all) = (room.join("data/models"), Vec::new());
    walk(&base, &mut all);
    let name = |p: &PathBuf| {
        let name = p.strip_prefix(&base).unwrap().to_string_lossy();
        name.replace('\\', "/")
    };
    let mut names: Vec<_> = all.iter().map(name).collect();
    names.sort();
    names
}

fn database(room: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(room.join("data/catalog/catalog.sqlite")).unwrap()
}

// Les essais.

#[test]
fn a_catalogue_is_refused_for_every_doubt() {
    let good = entry("essai.un", "1.0", b"abc");
    let bytes = catalog(1, std::slice::from_ref(&good));
    assert_eq!(
        open_catalog(&signed(bytes.clone()), &[public()])
            .unwrap()
            .models
            .len(),
        1
    );

    let key = |c: &SignedCatalog, keys: &[String]| open_catalog(c, keys).unwrap_err().key;
    let mut altered = signed(bytes.clone());
    let at = altered
        .bytes
        .windows(6)
        .position(|w| w == b"\"abc\"," || w == b"m.onnx");
    altered.bytes[at.unwrap()] ^= 1;
    assert_eq!(key(&altered, &[public()]), "models.catalog_altered");
    let mut unsigned = signed(bytes.clone());
    unsigned.signature.clear();
    assert_eq!(key(&unsigned, &[public()]), "models.catalog_unsigned");
    assert_eq!(key(&signed(bytes.clone()), &[]), "models.catalog_unsigned");
    let other = "11".repeat(32);
    assert_eq!(
        key(&signed(bytes.clone()), &[other]),
        "models.catalog_altered"
    );
    // Une signature faite avec la bonne clé, mais pour autre chose qu'un catalogue.
    let elsewhere = SignedCatalog {
        signature: hex(keys().sign(&bytes).as_ref()),
        bytes,
    };
    assert_eq!(key(&elsewhere, &[public()]), "models.catalog_altered");

    for (place, value, why) in [
        (
            "/manifest/licenses/commercialUse",
            json!("no"),
            "models.license_not_commercial",
        ),
        (
            "/manifest/licenses/commercialUse",
            json!("unknown"),
            "models.license_unknown",
        ),
        (
            "/manifest/licenses/redistribution",
            json!("no"),
            "models.license_unknown",
        ),
        (
            "/manifest/licenses/weights",
            json!("CC-BY-NC-4.0"),
            "models.license_unknown",
        ),
        (
            "/manifest/licenses/code",
            json!("MIT AND GPL-3.0"),
            "models.license_unknown",
        ),
        (
            "/manifest/artifact/sourceUrl",
            json!("https://example.com/m.onnx"),
            "models.address_refused",
        ),
        (
            "/manifest/artifact/sourceUrl",
            json!("https://us.aws.cdn.hf.co/m.onnx"),
            "models.address_refused",
        ),
        (
            "/manifest/artifact/sourceUrl",
            json!("http://huggingface.co/m.onnx"),
            "models.catalog_invalid",
        ),
        (
            "/manifest/artifact/sha256",
            json!("abc"),
            "models.catalog_invalid",
        ),
        (
            "/manifest/artifact/sha256",
            json!("0".repeat(64)),
            "models.manifest_invalid",
        ),
        (
            "/manifest/artifact/sizeBytes",
            json!(600 << 20),
            "models.manifest_invalid",
        ),
        (
            "/manifest/artifact/format",
            json!("pickle"),
            "models.catalog_invalid",
        ),
        (
            "/manifest/capabilities/identityModes",
            json!(["restoration_with_consent"]),
            "models.manifest_invalid",
        ),
        (
            "/manifest/capabilities/channels",
            json!([1]),
            "models.manifest_invalid",
        ),
        (
            "/manifest/selfTest/fixtureId",
            json!("autre"),
            "models.manifest_invalid",
        ),
        ("/manifest/release", json!("../1"), "models.catalog_invalid"),
        ("/manifest/modelId", json!("con"), "models.manifest_invalid"),
        ("/texts/0", json!("absent"), "models.catalog_invalid"),
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(place).unwrap() = value.clone();
        // Bien signé, et refusé quand même.
        let found = open_catalog(&signed(catalog(1, &[bad])), &[public()]);
        assert_eq!(found.unwrap_err().key, why, "{place} = {value}");
    }
    for missing in ["licenses", "artifact", "origin", "selfTest"] {
        let mut bad = good.clone();
        bad["manifest"].as_object_mut().unwrap().remove(missing);
        assert_eq!(
            read(&catalog(1, &[bad])).unwrap_err().key,
            "models.catalog_invalid"
        );
    }
}

#[test]
fn the_real_catalogue_follows_every_rule() {
    let bytes = fs::read(root().join("models/catalogue.json")).unwrap();
    let found = read(&bytes).unwrap();
    let ids: Vec<_> = found
        .models
        .iter()
        .map(|m| m.manifest.model_id.0.as_str())
        .collect();
    assert_eq!(ids, ["pulse-2x", "pulse-4x", "nafnet-sidd-w32"]);
}

#[test]
fn an_older_or_unsigned_catalogue_installs_nothing() {
    let room = room("models-old");
    let site = Site::new(|_, _| panic!("aucune connexion attendue"));
    let model = entry("essai.un", "1.0", &onnx::same(0));
    let models = std::slice::from_ref(&model);
    let seen = |hub: Hub| {
        let app = start(&room, no_engine(), hub);
        let list = app.ok("model.catalog", json!({}));
        assert_eq!(list["available"], list["reasonKey"].is_null());
        if list["available"] == false {
            assert_eq!(list["items"], json!([]));
            assert_eq!(
                app.try_install(&which("essai.un", "1.0"), true),
                Err(list["reasonKey"].as_str().unwrap().to_owned())
            );
        }
        list["reasonKey"].clone()
    };
    assert_eq!(seen(hub(&site, 5, models)), Value::Null);
    assert_eq!(seen(hub(&site, 5, models)), Value::Null);
    assert_eq!(seen(hub(&site, 4, models)), "models.catalog_old");
    // Même numéro, autre contenu.
    assert_eq!(seen(hub(&site, 5, &[])), "models.catalog_old");
    let mut unsigned = hub(&site, 6, models);
    unsigned.catalog.signature.clear();
    assert_eq!(seen(unsigned), "models.catalog_unsigned");
    assert_eq!(seen(hub(&site, 6, models)), Value::Null);
    assert!(site.asked().is_empty());
}

#[test]
fn nothing_leaves_before_the_yes() {
    let room = room("models-consent");
    let bytes = onnx::same(1000);
    let site = Site::new(served(bytes.clone()));
    let (one, two) = (which("essai.un", "1.0"), which("essai.deux", "1.0"));
    let models = [
        entry("essai.un", "1.0", &bytes),
        entry("essai.deux", "1.0", &bytes),
    ];
    let mut full = hub(&site, 1, &models);
    full.limit = Some(bytes.len() as u64 * 2);
    let app = start(&room, no_engine(), full);

    let plan = app.ok("model.probe", one.clone());
    assert_eq!(plan["host"], "huggingface.co");
    assert_eq!(plan["downloadBytes"], bytes.len());
    assert_eq!(plan["blockers"], json!([]));
    assert_eq!(plan["texts"][0]["body"], "MIT License\n");
    assert_eq!(
        app.try_install(&one, false).unwrap(),
        json!({"accepted": false, "task": null})
    );
    let question = format!(
        "Modèle d'essai de Auteur d'essai, MIT, huggingface.co, {}",
        bytes.len()
    );
    assert_eq!(app.asked(), [question]);
    let stale = json!({"model": one, "planHash": "0".repeat(64)});
    assert_eq!(
        app.call("model.install", stale),
        Err("errors.changed_meanwhile".into())
    );
    let unknown = app.call("model.probe", which("essai.un", "9"));
    assert_eq!(unknown, Err("models.unknown".into()));
    assert_eq!(app.listed(&one)["state"], "not_installed");
    std::thread::sleep(Duration::from_millis(100));
    assert!(site.asked().is_empty() && app.asked().is_empty());

    // Accepté : le fichier arrive, est vérifié, et sans moteur ne va pas plus loin.
    let task = app.install(&one);
    let seen = app.until(&one, &["failed"]);
    assert_eq!(seen["reasonKey"], "models.no_engine");
    assert_eq!(site.asked().len(), 2);
    assert!(app.core.lend_model("essai.un").is_err());
    assert_eq!(
        app.try_install(&one, true),
        Err("models.already_started".into())
    );
    // Plus assez de place pour l'autre : refusé avant toute question.
    app.asked();
    let plan = app.ok("model.probe", two.clone());
    assert_eq!(plan["blockers"], json!(["errors.out_of_space"]));
    assert_eq!(
        app.try_install(&two, true),
        Err("errors.out_of_space".into())
    );
    assert!(app.asked().is_empty());
    // Abandonné : plus rien sur le disque.
    app.ok("model.cancel", json!({"taskId": task}));
    assert_eq!(app.listed(&one)["state"], "not_installed");
    assert_eq!(kept(&room), Vec::<String>::new());
    assert_eq!(site.asked().len(), 2);
}

#[test]
fn a_cut_line_loses_nothing() {
    let room = room("models-cut");
    let bytes = onnx::same(3_000_000);
    let half = 1_300_000;
    let good = served(bytes.clone());
    let site = Site::new(move |asked, n| {
        let mut answer = good(asked, n);
        // La première liaison vers le fichier est coupée au milieu.
        if n == 1 {
            answer.cut = Some(half);
        }
        answer
    });
    let one = which("essai.un", "1.0");
    let models = [entry("essai.un", "1.0", &bytes)];
    let app = start(&room, no_engine(), hub(&site, 1, &models));
    app.install(&one);
    let seen = app.until(&one, &["failed"]);
    assert_eq!(seen["reasonKey"], "models.no_engine");
    let asked = site.asked();
    assert_eq!(asked.len(), 4);
    // Repris là où il s'était arrêté, avec la marque du même fichier.
    let range = asked[3].range.clone().unwrap();
    let from: usize = range[6..range.len() - 1].parse().unwrap();
    assert!(from > 0 && from <= half, "{range}");
    assert_eq!(asked[3].if_range.as_deref(), Some(TAG));
    assert_eq!(kept(&room).len(), 1);
}

#[test]
fn a_pause_survives_the_end_of_the_application() {
    let room = room("models-pause");
    let bytes = onnx::same(3_000_000);
    let good = served(bytes.clone());
    let slow = move |asked: &Asked, n: usize| {
        let mut answer = good(asked, n);
        if answer.status != 302 {
            (answer.cut, answer.hang) = (Some(1_000_000), true);
        }
        answer
    };
    let site = Site::new(slow);
    let one = which("essai.un", "1.0");
    let models = [entry("essai.un", "1.0", &bytes)];
    let some = |b: &Value| b["payload"]["bytesDone"].as_u64().is_some_and(|n| n > 0);
    {
        let app = start(&room, no_engine(), hub(&site, 1, &models));
        let task = app.install(&one);
        app.event(|b| b["event"] == "model.state" && some(b));
        // Le site se tait : la pause agit quand même.
        app.ok("model.pause", json!({"taskId": task}));
        let seen = app.until(&one, &["paused"]);
        assert!(seen["task"]["bytesDone"].as_u64().unwrap() > 0 && seen["reasonKey"].is_null());
        app.ok("model.resume", json!({"taskId": task}));
        app.until(&one, &["downloading"]);
        // Fermeture en plein téléchargement.
    }
    let count = site.asked().len();
    let app = start(&room, no_engine(), hub(&site, 1, &models));
    let seen = app.listed(&one);
    assert_eq!(seen["state"], "paused");
    std::thread::sleep(Duration::from_millis(300));
    // Rouvrir l'application ne rouvre pas Internet.
    assert_eq!(site.asked().len(), count);
    site.becomes(served(bytes.clone()));
    app.ok("model.resume", json!({"taskId": seen["task"]["taskId"]}));
    assert_eq!(
        app.until(&one, &["failed"])["reasonKey"],
        "models.no_engine"
    );
    let asked = site.asked();
    assert!(asked.last().unwrap().range.is_some());
    site.closed.store(true, Ordering::SeqCst);
}

#[test]
fn a_damaged_beginning_is_fetched_again() {
    let room = room("models-zeros");
    let bytes = onnx::same(600_000);
    let site = Site::new(served(bytes.clone()));
    let one = which("essai.un", "1.0");
    let models = [entry("essai.un", "1.0", &bytes)];
    let task = {
        let app = start(&room, no_engine(), hub(&site, 1, &models));
        let task = app.install(&one);
        app.until(&one, &["failed"]);
        task
    };
    // Comme après une coupure de courant : un début de fichier rempli de zéros.
    let part = room
        .join("data/models/.staging")
        .join(task.as_str().unwrap())
        .join("model.onnx");
    fs::write(&part, vec![0; 200_000]).unwrap();
    let app = start(&room, no_engine(), hub(&site, 1, &models));
    app.ok("model.resume", json!({"taskId": task}));
    assert_eq!(
        app.until(&one, &["failed"])["reasonKey"],
        "models.no_engine"
    );
    assert_eq!(fs::read(part).unwrap(), bytes);
    let ranges: Vec<_> = site.asked().iter().map(|a| a.range.is_some()).collect();
    assert_eq!(ranges, [false, false, true, true, false, false]);
}

#[test]
fn a_hostile_site_gives_nothing() {
    let room = room("models-hostile");
    let bytes = onnx::same(500_000);
    let site = Site::new(|_, _| status(500));
    let one = which("essai.un", "1.0");
    let models = [entry("essai.un", "1.0", &bytes)];
    let app = start(&room, no_engine(), hub(&site, 1, &models));

    let mut wrong = bytes.clone();
    wrong[300_000] ^= 1;
    let longer = [bytes.clone(), vec![0; 1000]].concat();
    let trapped = |to: &'static str| -> Rule { Box::new(move |_, _| sent_to(to)) };
    let silent = longer.clone();
    let rules: Vec<(&str, &str, Rule)> = vec![
        (
            "autre contenu",
            "models.wrong_content",
            Box::new(served(wrong)),
        ),
        (
            "page web",
            "models.wrong_content",
            Box::new(served(b"<html></html>".to_vec())),
        ),
        (
            "trop gros",
            "models.wrong_content",
            Box::new(served(longer)),
        ),
        (
            "trop gros sans le dire",
            "models.wrong_content",
            Box::new(move |_, _| Answer {
                body: silent.clone(),
                silent: true,
                ..status(200)
            }),
        ),
        (
            "autre site",
            "models.address_refused",
            trapped("https://example.com/m.onnx"),
        ),
        (
            "faux ami",
            "models.address_refused",
            trapped("https://us.aws.cdn.hf.co.example.com/m"),
        ),
        (
            "sans chiffrement",
            "models.address_refused",
            trapped("http://us.aws.cdn.hf.co/m"),
        ),
        (
            "cet ordinateur",
            "models.address_refused",
            trapped("https://127.0.0.1/m"),
        ),
        (
            "un fichier",
            "models.address_refused",
            trapped("file:///C:/Windows/win.ini"),
        ),
        ("en rond", "models.address_refused", trapped("/encore")),
        ("introuvable", "models.gone", Box::new(|_, _| status(404))),
        (
            "interdit",
            "models.site_refused",
            Box::new(|_, _| status(403)),
        ),
        (
            "réponse absurde",
            "models.site_answer",
            Box::new(|_, _| status(206)),
        ),
    ];
    for (what, why, rule) in rules {
        *site.rule.lock().unwrap() = rule;
        let task = app.install(&one);
        let seen = app.until(&one, &["failed", "paused"]);
        assert_eq!(seen["state"], "failed", "{what}");
        assert_eq!(seen["reasonKey"], why, "{what}");
        assert_eq!(kept(&room), Vec::<String>::new(), "{what}");
        app.ok("model.cancel", json!({"taskId": task}));
    }
    // Un site en panne : on pourra reprendre.
    site.becomes(|_, _| status(503));
    app.install(&one);
    assert_eq!(app.until(&one, &["paused"])["reasonKey"], "models.network");
    let asked = site.asked();
    let ours = ["huggingface.co", "us.aws.cdn.hf.co"];
    assert!(
        asked.iter().all(|a| ours.contains(&a.host.as_str())),
        "{asked:?}"
    );
}

#[test]
fn a_model_is_tried_then_lent_and_kept() {
    let Some(engine) = engine() else { return };
    let room = room("models-ready");
    let bytes = onnx::same(400_000);
    let site = Site::new(served(bytes.clone()));
    let one = which("essai.un", "1.0");
    let models = [entry("essai.un", "1.0", &bytes)];
    let app = start(&room, engine.clone(), hub(&site, 1, &models));
    app.install(&one);
    let seen = app.until(&one, &["ready", "quarantined", "failed"]);
    assert_eq!(seen["state"], "ready", "{seen}");
    assert_eq!(
        (&seen["active"], &seen["licenseLabel"]),
        (&json!(true), &json!("free"))
    );
    let state = |wanted: &'static str| {
        move |b: &Value| b["event"] == "model.state" && b["payload"]["state"] == wanted
    };
    for step in [
        "queued",
        "downloading",
        "verifying",
        "staged",
        "self_testing",
        "ready",
    ] {
        app.event(state(step));
    }
    assert_eq!(kept(&room), ["essai.un/1.0/model.onnx"]);

    let lent = app.core.lend_model("essai.un").unwrap();
    let path = lent.folder.join(lent.name.as_str());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(lent.known.capabilities.tile_multiple, 16);
    // Prêté : ni modifiable, ni effaçable, par nous ou par un autre programme.
    assert!(fs::write(&path, b"x").is_err() && fs::remove_file(&path).is_err());
    assert_eq!(app.listed(&one)["inUse"], true);
    assert_eq!(
        app.call("model.remove", one.clone()),
        Err("models.in_use".into())
    );
    let again = app.ok("model.selfTest", one.clone());
    assert_eq!(
        (&again["passed"], &again["model"]["state"]),
        (&json!(true), &json!("ready"))
    );
    drop(lent);
    drop(app);

    // Encore là après une réouverture ; abîmé, il est mis à l'écart.
    let app = start(&room, engine, hub(&site, 1, &models));
    assert_eq!(app.installed().len(), 1);
    assert!(app.core.lend_model("essai.un").is_ok());
    let held = File::options()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();
    assert_eq!(app.core.lend_model("essai.un").err(), Some("models.busy"));
    drop(held);
    assert!(app.core.lend_model("essai.un").is_ok());
    fs::write(&path, vec![0; bytes.len()]).unwrap();
    assert_eq!(
        app.core.lend_model("essai.un").err(),
        Some("models.damaged")
    );
    let seen = app.listed(&one);
    assert_eq!(
        (&seen["state"], &seen["active"]),
        (&json!("quarantined"), &json!(false))
    );
    assert_eq!(
        app.core.lend_model("essai.un").err(),
        Some("models.unknown")
    );
    let left = app.ok("model.remove", one.clone());
    assert_eq!((&left["items"], &left["bytes"]), (&json!([]), &json!(0)));
    assert_eq!(kept(&room), Vec::<String>::new());
    assert_eq!(site.asked().len(), 2);
}

/// Les vrais fichiers de notre catalogue, s'ils ont été posés dans `.local/modeles/catalogue`
/// sous leur nom d'origine : mêmes contrôles et même essai que chez l'utilisateur.
#[test]
fn the_real_models_pass_when_they_are_here() {
    let Some(engine) = engine() else { return };
    let folder = root().join(".local/modeles/catalogue");
    let room = room("models-real");
    let site = Site::new(move |asked, _| match asked.target.rsplit_once('/') {
        Some((_, name)) if asked.host == "huggingface.co" => {
            sent_to(&format!("https://us.aws.cdn.hf.co/f/{name}"))
        }
        Some((_, name)) => file(asked, &fs::read(folder.join(name)).unwrap()),
        None => status(404),
    });
    let bytes = fs::read(root().join("models/catalogue.json")).unwrap();
    let real = Hub {
        catalog: signed(bytes.clone()),
        ..hub(&site, 1, &[])
    };
    let app = start(&room, engine, real);
    let folder = root().join(".local/modeles/catalogue");
    for model in read(&bytes).unwrap().models {
        let m = &model.manifest;
        let name = m.artifact.source_url.0.rsplit_once('/').unwrap().1;
        if !folder.join(name).is_file() {
            println!("{name} absent : non essayé");
            continue;
        }
        let one = which(&m.model_id.0, &m.release.0);
        app.install(&one);
        let seen = app.until(&one, &["ready", "quarantined", "failed"]);
        assert_eq!(seen["state"], "ready", "{name} : {seen}");
        let tried = app.ok("model.selfTest", one);
        println!(
            "{name} : prêt, {} µs pour un petit carré",
            tried["elapsedUs"]
        );
    }
}

#[test]
fn a_stop_while_putting_away_is_repaired_without_internet() {
    let Some(engine) = engine() else { return };
    let room = room("models-crash");
    let bytes = onnx::same(1000);
    let site = Site::new(served(bytes.clone()));
    let one = which("essai.un", "1.0");
    let models = [entry("essai.un", "1.0", &bytes)];
    let task = {
        let app = start(&room, engine.clone(), hub(&site, 1, &models));
        let task = app.install(&one);
        app.until(&one, &["ready"]);
        task
    };
    // Coupé entre la mise en place du dossier et son inscription.
    let db = database(&room);
    db.execute(
        "INSERT INTO install_tasks(id, target_kind, target_id, release, state, body, bytes_done,
           bytes_total, created_at, updated_at)
         SELECT ?1, 'model', id, release, 'self_testing', body, size_bytes, size_bytes, 1, 1
         FROM models",
        [task.as_str().unwrap()],
    )
    .unwrap();
    db.execute("DELETE FROM models", []).unwrap();
    drop(db);
    // Et des restes que plus rien ne réclame.
    let data = room.join("data/models");
    for lost in ["perdu/1", ".staging/perdu"] {
        fs::create_dir_all(data.join(lost)).unwrap();
        fs::write(data.join(lost).join("model.onnx"), b"reste").unwrap();
    }
    let app = start(&room, engine, hub(&site, 1, &models));
    app.until(&one, &["ready"]);
    assert_eq!(kept(&room), ["essai.un/1.0/model.onnx"]);
    assert!(app.core.lend_model("essai.un").is_ok());
    assert_eq!(site.asked().len(), 2);
}

#[test]
fn a_bad_update_leaves_the_previous_version_in_service() {
    let Some(engine) = engine() else { return };
    let room = room("models-update");
    let site = Site::new(|_, _| status(404));
    let (first, bad, last) = (onnx::same(10), onnx::negative(), onnx::same(20));
    let models = [
        entry("essai.un", "1.0", &first),
        entry("essai.un", "2.0", &bad),
        entry("essai.un", "3.0", &last),
    ];
    let app = start(&room, engine, hub(&site, 1, &models));
    let get = |release: &str, bytes: &[u8]| {
        site.becomes(served(bytes.to_vec()));
        app.install(&which("essai.un", release));
        app.until(
            &which("essai.un", release),
            &["ready", "quarantined", "failed"],
        )
    };
    let serves = || {
        let lent = app.core.lend_model("essai.un").unwrap();
        lent.model.release.0.clone()
    };
    assert_eq!(get("1.0", &first)["state"], "ready");
    let aside = get("2.0", &bad);
    assert_eq!(aside["state"], "quarantined");
    assert_eq!(aside["reasonKey"], "models.strange_output");
    assert_eq!(serves(), "1.0");
    let again = app.ok("model.selfTest", which("essai.un", "2.0"));
    assert_eq!(
        (&again["passed"], serves().as_str()),
        (&json!(false), "1.0")
    );
    assert_eq!(get("3.0", &last)["active"], true);
    assert_eq!(serves(), "3.0");
    // Revenir en arrière : enlever la version en service remet la précédente.
    app.ok("model.remove", which("essai.un", "3.0"));
    assert_eq!(serves(), "1.0");
    assert_eq!(app.listed(&which("essai.un", "1.0"))["active"], true);
}

#[test]
fn an_imported_file_is_checked_and_never_trusted() {
    let Some(engine) = engine() else { return };
    let room = room("models-import");
    let site = Site::new(|_, _| panic!("aucune connexion attendue"));
    let app = start(&room, engine, hub(&site, 1, &[]));
    let place = |name: &str, bytes: Vec<u8>| {
        let path = room.join("photos").join(name);
        fs::write(&path, bytes).unwrap();
        path
    };
    let good = place("Mon modèle.onnx", onnx::twice());
    let before = stamp(&good);
    let seen = app.import_model(&good).unwrap();
    assert_eq!(
        app.asked(),
        [format!(
            "Mon modèle.onnx : importer, {}",
            onnx::twice().len()
        )]
    );
    assert_eq!(
        (&seen["state"], &seen["source"]),
        (&json!("ready"), &json!("import"))
    );
    assert_eq!(seen["operationClass"], "D");
    assert_eq!(
        (&seen["licenseLabel"], &seen["licenses"]),
        (&json!("uncertain"), &Value::Null)
    );
    assert_eq!(
        (&seen["scales"], &seen["kind"]),
        (&json!([2]), &json!("super_resolution"))
    );
    assert_eq!(seen["name"]["fr"], "Mon modèle");
    assert_eq!(stamp(&good), before);
    let id = seen["model"]["modelId"].as_str().unwrap();
    assert!(app.core.lend_model(id).is_ok());
    assert_eq!(
        app.import_model(&good),
        Err("models.already_installed".into())
    );

    let relu = || onnx::node("Relu", "x", "y");
    let free = [None; 2];
    let outside = [onnx::number(1, 1), onnx::number(2, 1), onnx::number(14, 1)].concat();
    for (name, bytes, why) in [
        ("poids.pth", onnx::same(0), "models.not_onnx"),
        ("vide.onnx", Vec::new(), "models.too_large"),
        (
            "pickle.onnx",
            b"\x80\x04\x95\x10\x00\x00\x00\x00".to_vec(),
            "models.not_onnx",
        ),
        (
            "operateur.onnx",
            onnx::model(17, &[onnx::node("PyOp", "x", "y")], &[], free, free),
            "models.operator_unknown",
        ),
        (
            "dehors.onnx",
            onnx::model(17, &[relu()], &[outside], free, free),
            "models.external_data",
        ),
        (
            "rectangle.onnx",
            onnx::model(17, &[relu()], &[], [Some(64), Some(128)], free),
            "models.shape_unknown",
        ),
    ] {
        assert_eq!(
            app.import_model(&place(name, bytes)),
            Err(why.into()),
            "{name}"
        );
    }
    // Lisible, mais il ne s'ouvre pas ou ne rend pas la même image : à l'écart.
    let broken = onnx::model(13, &[onnx::node("Conv", "x", "y")], &[], free, free);
    for (name, bytes, why) in [
        ("negatif.onnx", onnx::negative(), "models.strange_output"),
        ("casse.onnx", broken, "models.does_not_open"),
    ] {
        let seen = app.import_model(&place(name, bytes)).unwrap();
        assert_eq!(
            (&seen["state"], &seen["reasonKey"]),
            (&json!("quarantined"), &json!(why))
        );
        assert!(
            app.core
                .lend_model(seen["model"]["modelId"].as_str().unwrap())
                .is_err()
        );
    }
    // Le nom du dossier de l'utilisateur ne va ni dans le catalogue, ni dans le journal.
    let written = fs::read(room.join("data/catalog/catalog.sqlite")).unwrap();
    let wal = fs::read(room.join("data/catalog/catalog.sqlite-wal")).unwrap_or_default();
    let all = String::from_utf8_lossy(&[written, wal].concat()).into_owned();
    assert!(!all.contains("photos\\\\Mon") && !all.contains("photos\\Mon"));
    assert!(site.asked().is_empty());
}
