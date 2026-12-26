//! Détail appris autour des personnes : ce qui est permis, ce qui sort, ce qui se refait
//! (ADR-06 et ADR-12).
//!
//! Les essais avec le vrai modèle demandent deux dossiers, `TP_PULSE` et `TP_AI_RUNTIME` ; sans
//! eux, ils ne s'exécutent pas et le disent.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use common::*;
use serde_json::{Value, json};
use tp_core::{Config, Detector, Shipped};

fn build(package: &str, example: Option<&str>, file: &str) -> Shipped {
    let mut cargo = Command::new(env!("CARGO"));
    cargo.args(["build", "--quiet", "-p", package]);
    cargo.args(example.iter().flat_map(|e| ["--example", e]));
    assert!(cargo.current_dir(root()).status().unwrap().success());
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap();
    let path = target.join("debug").join(file);
    Shipped {
        sha256: sha(&path),
        path,
    }
}

fn engine() -> Shipped {
    static BUILT: OnceLock<Shipped> = OnceLock::new();
    let built = BUILT.get_or_init(|| build("tp-ai-worker", None, "tp-ai-engine.exe"));
    built.clone()
}

/// Un seul essai à la fois se sert de la puce graphique, et l'un d'eux arrête tous les moteurs.
fn real(room: &Path) -> Option<(Config, MutexGuard<'static, ()>)> {
    static ALONE: Mutex<()> = Mutex::new(());
    let config = with_model(room)?;
    Some((config, ALONE.lock().unwrap_or_else(PoisonError::into_inner)))
}

/// Le vrai moteur d'analyse, et le dossier du vrai modèle.
fn with_model(room: &Path) -> Option<Config> {
    let place = |name| std::env::var_os(name).map(PathBuf::from);
    let (Some(models), Some(runtime)) = (place("TP_PULSE"), place("TP_AI_RUNTIME")) else {
        println!("TP_PULSE ou TP_AI_RUNTIME absent : essai non exécuté");
        return None;
    };
    let shipped = |name: &str| {
        let path = runtime.join(name);
        Shipped {
            sha256: sha(&path),
            path,
        }
    };
    Some(Config {
        detector: Some(Detector {
            program: engine(),
            runtime: shipped("onnxruntime.dll"),
            libraries: vec![shipped("DirectML.dll")],
            folder: runtime.clone(),
            models: Vec::new(),
        }),
        upscalers: Some(models),
        ..config(room)
    })
}

/// La scène au visage dessiné, ouverte avec cette configuration.
fn open_scene(room: &Path, config: Config) -> (App, Value) {
    let photo = room.join("photos/portrait.png");
    fs::copy(fixture("protection/scene.png"), &photo).unwrap();
    let app = try_open(config).unwrap();
    app.import(vec![photo]);
    app.settle();
    let asset = app.assets().remove(0);
    (app, asset)
}

/// Délimite la personne ; rend les pixels qu'elle occupe.
fn someone(app: &App, asset: &Value) -> Vec<bool> {
    let (size, cells) = grey(&fixture("protection/mask.png"));
    app.detected(&asset["assetId"], &shield(size, &cells));
    cells.iter().map(|c| *c == 255).collect()
}

impl App {
    fn learnt_plan(&self, asset: &Value, width: u32, how: &Value) -> Result<Value, String> {
        let request = json!({"assetIds": [asset["assetId"]],
            "workflow": {"workflowId": "classic-upscale", "version": 1},
            "dimension": {"mode": "long_edge", "pixels": width}, "upscaleOnly": true,
            "enhance": how});
        self.call("batch.plan", request)
    }

    /// Attend que le modèle ait commencé sans avoir fini. Un ordinateur chargé peut mettre
    /// longtemps à préparer la puce.
    fn half_way(&self, job: &Value) {
        let half = |b: &Value| {
            let p = &b["payload"];
            b["event"] == "job.progress"
                && p["jobId"] == *job
                && p["phase"] == "process"
                && p["total"].as_u64().is_some_and(|t| t < 100)
                && p["done"].as_u64().is_some_and(|d| d > 0)
        };
        let events = &self.screen.events;
        let started = Instant::now();
        while !events.lock().unwrap().iter().any(|e| half(&e["body"])) {
            assert!(started.elapsed() < Duration::from_secs(120), "aucune tuile");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Travail fini, et avertissements de son plan.
    fn learn(&self, asset: &Value, width: u32, how: Value) -> (Value, Vec<String>) {
        let plan = self.learnt_plan(asset, width, &how).unwrap();
        let warnings = plan["warnings"].as_array().unwrap().iter();
        let warnings = warnings.map(|w| w["messageKey"].as_str().unwrap().to_owned());
        let warnings = warnings.collect();
        (self.wait(&self.start(&plan)[0]), warnings)
    }

    fn report(&self, result: &Value) -> Value {
        self.ok(
            "provenance.get",
            json!({"artifactId": result, "exportId": null}),
        )
    }
}

fn full() -> Value {
    json!({"strength": 1, "processorOnly": false})
}

fn id(job: &Value) -> Value {
    assert_eq!(job["state"], "completed", "{job}");
    job["artifact"]["artifactId"].clone()
}

fn says(list: &Value, key: &str) -> bool {
    list.as_array().unwrap().iter().any(|k| k == key)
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

#[test]
fn a_doubt_keeps_the_classic_method_and_says_why() {
    let room = room("appris-doute");
    let (app, asset) = open_scene(&room, config(&room));
    let classic = app.enlarge(&asset, 2);
    let hash = |r: &Value| app.guard(r)["artifactSha256"].clone();
    let same = |job: &Value, reason: &str| {
        let result = id(job);
        assert_eq!(hash(&result), hash(&classic), "{reason}");
        let guard = app.guard(&result);
        assert_eq!(
            (&guard["verdict"], &guard["classicOnly"]),
            (&json!("PASS"), &json!(true))
        );
        assert!(says(&guard["reasonKeys"], reason), "{guard}");
        let report = app.report(&result);
        assert_eq!(report["classicBecause"], reason);
        assert_eq!(
            (&report["learnt"], &report["inventedDetails"]),
            (&Value::Null, &json!(false))
        );
        assert!(
            report["statement"]["fr"]
                .as_str()
                .unwrap()
                .contains("sans intelligence")
        );
    };

    // Personne n'a encore regardé cette photo : tout y est protégé.
    let (job, warnings) = app.learn(&asset, 960, full());
    assert_eq!(warnings, ["enhance.people_unknown"]);
    same(&job, "enhance.people_unknown");

    // La personne est connue, mais aucun modèle n'est là.
    someone(&app, &asset);
    let (job, warnings) = app.learn(&asset, 960, full());
    assert_eq!(warnings, ["enhance.no_model"]);
    same(&job, "enhance.no_model");

    // Curseur à zéro : la méthode classique, sans rien à expliquer.
    let (job, warnings) = app.learn(&asset, 960, json!({"strength": 0, "processorOnly": false}));
    assert!(warnings.is_empty());
    assert_eq!(app.report(&id(&job))["classicBecause"], Value::Null);

    // Documentaire : refusé, au plan comme au calcul.
    let late = app.learnt_plan(&asset, 960, &full()).unwrap();
    assert_eq!(
        app.try_mode(&asset["assetId"], "DOCUMENTARY").unwrap()["applied"],
        true
    );
    let refused = app.learnt_plan(&asset, 960, &full());
    assert_eq!(refused.unwrap_err(), "enhance.documentary");
    let job = app.wait(&app.start(&late)[0]);
    assert_eq!(
        (&job["state"], &job["errorCode"]),
        (&json!("failed"), &json!("GUARD_REJECTED"))
    );
}

#[test]
fn a_file_that_is_not_the_model_is_never_loaded() {
    let room = room("appris-faux");
    let models = room.join("modeles");
    fs::create_dir_all(&models).unwrap();
    fs::write(models.join("2x_pulse.onnx"), b"autre chose").unwrap();
    let runtime = Shipped {
        path: models.join("onnxruntime.dll"),
        sha256: "0".repeat(64),
    };
    let config = Config {
        detector: Some(Detector {
            program: engine(),
            runtime,
            libraries: Vec::new(),
            folder: models.clone(),
            models: Vec::new(),
        }),
        upscalers: Some(models),
        ..config(&room)
    };
    let (app, asset) = open_scene(&room, config);
    app.nobody(&asset["assetId"], true);
    let (job, warnings) = app.learn(&asset, 960, full());
    // L'empreinte se contrôle au moment du calcul : le plan ne peut pas encore le savoir.
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(app.report(&id(&job))["classicBecause"], "enhance.no_model");
}

#[test]
fn learnt_detail_stops_at_people_and_can_be_made_again() {
    let room = room("appris-personne");
    let Some((config, _alone)) = real(&room) else {
        return;
    };
    let (app, asset) = open_scene(&room, config);
    let person = someone(&app, &asset);
    // Une retouche plus douce sur la personne : les deux protections s'ajoutent.
    app.edit(
        &asset["assetId"],
        json!({"exposure_ev": 0.3, "sharpen_amount": 0.2}),
    );
    let classic = app.enlarge(&asset, 2);
    let (job, warnings) = app.learn(&asset, 960, full());
    assert!(warnings.is_empty(), "{warnings:?}");
    let learnt = id(&job);
    let guard = app.guard(&learnt);
    println!("{guard}");
    assert_eq!(
        (&guard["verdict"], &guard["classicOnly"]),
        (&json!("PASS"), &json!(false))
    );
    assert!(!says(&guard["reasonKeys"], "guard.full_protection"));
    for reason in [
        "guard.blend_checked",
        "guard.learnt_around",
        "guard.people_spared",
    ] {
        assert!(says(&guard["reasonKeys"], reason), "{reason}");
    }
    for m in guard["measures"].as_array().unwrap() {
        let of = |k: &str| m[k].as_f64().unwrap();
        assert!(of("min") <= of("value") && of("value") <= of("max"), "{m}");
    }

    let report = app.report(&learnt);
    println!("{}", report["learnt"]);
    assert_eq!(report["inventedDetails"], true);
    assert_eq!(report["learnt"]["model"], "pulse-2x");
    assert_eq!(report["learnt"]["class"], "D");
    let alpha = report["learnt"]["alpha"].as_f64().unwrap();
    assert!(alpha > 0.0 && alpha <= 0.7 + 1e-6, "{alpha}");
    let list = report["operations"].as_array().unwrap();
    let added = list
        .iter()
        .find(|o| o["key"] == "provenance.enhanced")
        .unwrap();
    assert_eq!(added["class"], "D");
    assert!(
        report["statement"]["fr"]
            .as_str()
            .unwrap()
            .contains("PULSE 2x")
    );

    // Dans le fichier sorti, la personne est celle de la méthode classique, au bit près.
    let files = [&learnt, &classic].map(|r| exported(&room, &app, r, r.as_str().unwrap()));
    let (mut inside, mut moved) = (0, 0);
    for (n, (a, b)) in files[0].chunks(3).zip(files[1].chunks(3)).enumerate() {
        let (x, y) = (n % 960, n / 960);
        if person[y / 2 * 480 + x / 2] {
            inside += 1;
            assert_eq!(a, b, "({x}, {y}) : la personne a changé");
        } else {
            moved += u32::from(a != b);
        }
    }
    println!("{inside} pixels de personne identiques, {moved} pixels de décor changés");
    assert!(inside > 70_000 && moved > 50_000, "{inside} et {moved}");

    // Effacé pour gagner de la place, il se refait à l'identique.
    let store = room.join("data/work/store");
    let kept = store.join(format!("{}.tpr", learnt.as_str().unwrap()));
    let before = sha(&kept);
    fs::remove_file(&kept).unwrap();
    assert_eq!(exported(&room, &app, &learnt, "encore"), files[0]);
    assert_eq!(sha(&kept), before);

    // Zones dessinées à la main depuis : ce résultat ne vaut plus.
    app.nobody(&asset["assetId"], false);
    app.detected(
        &asset["assetId"],
        &shield((480, 320), &vec![255; 480 * 320]),
    );
    let blocked = app.guard(&learnt)["blockedKey"].clone();
    assert_eq!(blocked, "errors.people_changed");
}

#[test]
fn nobody_confirmed_lets_the_model_work_everywhere() {
    let room = room("appris-personne-la");
    let Some((config, _alone)) = real(&room) else {
        return;
    };
    let (app, asset) = open_scene(&room, config);
    app.nobody(&asset["assetId"], true);
    // Un facteur qui n'est pas celui d'un modèle, puis un plus grand que le plus grand.
    for (width, model) in [(700, "pulse-2x"), (1250, "pulse-4x"), (2100, "pulse-4x")] {
        let how = json!({"strength": 0.5, "processorOnly": width == 700});
        let result = id(&app.learn(&asset, width, how).0);
        let report = app.report(&result);
        let l = &report["learnt"];
        println!("{width} : {l}");
        assert_eq!(l["model"], model);
        assert_eq!((&l["alpha"], &l["seam"]), (&json!(0.5), &Value::Null));
        if width == 700 {
            assert_eq!(l["chip"]["kind"], "processor");
        }
        assert!(says(
            &app.guard(&result)["reasonKeys"],
            "guard.learnt_everywhere"
        ));
    }
}

/// Le moteur photo compose ; ce n'est pas lui qui valide.
#[test]
fn a_composition_that_lies_never_gets_out() {
    let room = room("appris-hostile");
    let Some((config, _alone)) = real(&room) else {
        return;
    };
    let worker = build("tp-image-worker", Some("hostile"), "examples/hostile.exe");
    let config = Config {
        worker,
        raw: None,
        heic: None,
        ..config
    };
    let (app, asset) = open_scene(&room, config);
    someone(&app, &asset);
    let lies = [
        ("visage", "GUARD_REJECTED"),
        ("peau", "GUARD_REJECTED"),
        ("pixel", "GUARD_REJECTED"),
        ("dosage", "GUARD_REJECTED"),
        ("empreinte", "INTERNAL"),
        ("rognée", "INTERNAL"),
    ];
    let mut orders = String::new();
    for (i, (lie, _)) in lies.iter().enumerate() {
        orders += &format!("{} master.tpr {lie}\n", 700 + 8 * i);
    }
    fs::write(room.join("data/work/hostile.txt"), orders).unwrap();
    for (i, (lie, code)) in lies.iter().enumerate() {
        let (job, _) = app.learn(&asset, 700 + 8 * i as u32, full());
        assert_eq!(
            (&job["state"], &job["errorCode"], &job["artifact"]),
            (&json!("failed"), &json!(code), &Value::Null),
            "{lie}"
        );
    }
    let log = fs::read_to_string(room.join("data/logs/teraphoto.log")).unwrap_or_default();
    println!(
        "{}",
        log.lines()
            .filter(|l| l.contains("guard"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let (job, _) = app.learn(&asset, 960, full());
    id(&job);
}

/// Le moteur d'analyse disparaît en route : le processeur refait tout, et le rapport le dit.
#[test]
fn a_lost_engine_never_leaves_half_an_image() {
    let room = room("appris-perdu");
    let Some((config, _alone)) = real(&room) else {
        return;
    };
    let photo = room.join("photos/grande.png");
    picture(&photo, 2400, 1600, 3);
    let app = try_open(config).unwrap();
    app.import(vec![photo]);
    app.settle();
    let asset = app.assets().remove(0);
    app.nobody(&asset["assetId"], true);
    // Prêt d'avance : lancer PowerShell prend plus de temps que le modèle.
    let ours = engine().path.display().to_string().replace('/', "\\");
    let stop = format!(
        "$null = [Console]::In.ReadLine(); \
         Get-Process tp-ai-engine | Where-Object Path -eq '{ours}' | Stop-Process -Force"
    );
    let mut stop = Command::new("powershell.exe")
        .args(["-NoProfile", "-Command", &stop])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let plan = app.learnt_plan(&asset, 4800, &full()).unwrap();
    let job = app.start(&plan).remove(0);
    app.half_way(&job);
    stop.stdin.take().unwrap().write_all(b"\n").unwrap();
    assert!(stop.wait().unwrap().success());
    let learnt = app.report(&id(&app.wait(&job)))["learnt"].clone();
    println!("{learnt}");
    assert_eq!(learnt["chip"]["kind"], "processor");
    assert_eq!(learnt["chipFallback"], "enhance.chip_lost");
}

#[test]
fn closing_the_window_half_way_resumes_with_the_model() {
    let room = room("appris-reprise");
    let Some((config, _alone)) = real(&room) else {
        return;
    };
    let photo = room.join("photos/grande.png");
    picture(&photo, 1500, 1000, 3);
    let app = try_open(config).unwrap();
    app.import(vec![photo]);
    app.settle();
    let asset = app.assets().remove(0);
    app.nobody(&asset["assetId"], true);
    let plan = app.learnt_plan(&asset, 3000, &full()).unwrap();
    let job = app.start(&plan).remove(0);
    app.half_way(&job);
    let asked = Instant::now();
    drop(app);
    println!("fermée en {:?}", asked.elapsed());
    assert!(asked.elapsed() < Duration::from_secs(5));
    let app = try_open(with_model(&room).unwrap()).unwrap();
    let learnt = app.report(&id(&app.wait(&job)))["learnt"].clone();
    assert_eq!(learnt["model"], "pulse-2x");
}

/// Écart entre l'image du modèle et la photo, sur les scènes dessinées.
#[test]
#[ignore = "mesure"]
fn how_far_the_model_goes() {
    let room = room("appris-ecart");
    let Some((config, _alone)) = real(&room) else {
        return;
    };
    let app = try_open(config).unwrap();
    let names = [
        "protection/scene.png",
        "quality/truth.png",
        "quality/noisy.png",
        "quality/jpeg-10.jpg",
        "quality/jpeg-50.jpg",
        "quality/hot-pixels.png",
        "geometry/zoneplate.png",
        "geometry/lines.png",
        "geometry/checker.png",
        "tonal/ramp16.png",
    ];
    for name in names {
        let photo = room.join("photos").join(name.replace('/', "-"));
        fs::copy(fixture(name), &photo).unwrap();
        app.import(vec![photo]);
        app.settle();
        let asset = app.assets().remove(0);
        app.nobody(&asset["assetId"], true);
        for scale in [2, 4] {
            let from = &asset["size"];
            let side = |k: &str| from[k].as_u64().unwrap() as u32;
            let width = side("width").max(side("height")) * scale;
            let result = id(&app.learn(&asset, width, full()).0);
            let (guard, report) = (app.guard(&result), app.report(&result));
            println!(
                "{name} ×{scale} : {} {}",
                guard["measures"], report["classicBecause"]
            );
        }
    }
}

/// Durée de toute la chaîne, contrôle compris, à côté de la méthode classique.
#[test]
#[ignore = "mesure"]
fn time_of_the_whole_way() {
    let room = room("appris-duree");
    let Some((config, _alone)) = real(&room) else {
        return;
    };
    let photo = room.join("photos/grande.png");
    picture(&photo, 4242, 2828, 3);
    let app = try_open(config).unwrap();
    app.import(vec![photo]);
    app.settle();
    let asset = app.assets().remove(0);
    app.nobody(&asset["assetId"], true);
    let started = Instant::now();
    app.enlarge(&asset, 2);
    let classic = started.elapsed();
    let started = Instant::now();
    let result = id(&app.learn(&asset, 8484, full()).0);
    println!(
        "MESURE 12 Mpx ×2 : classique {classic:?}, avec le modèle {:?}, {}",
        started.elapsed(),
        app.report(&result)["learnt"]["chip"]
    );
}
