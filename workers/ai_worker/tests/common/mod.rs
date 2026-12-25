//! Le vrai programme, lancé dans un dossier vide, et contrôlé comme le fera le cœur.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use sha2::{Digest, Sha256};
use tp_image_core::color::decode as linear;
use tp_image_core::raster::{Info, Space, Writer, hex};
use tp_image_core::shield::Shield;
use tp_people::check;
use tp_people::coverage::Evidence;
use tp_people::found::Found;
use tp_people::search::fingerprint;
use tp_platform::sandbox::{self, Access, Sandbox};
use tp_protocol::ai_worker::*;
use tp_protocol::common::*;
use tp_protocol::worker::*;

/// Rôle et fichier de chaque modèle.
pub const MODELS: [(ModelRole, &str); 4] = [
    (
        ModelRole::FacesYunet,
        "yunet/face_detection_yunet_2026may.onnx",
    ),
    (ModelRole::FacesBlazeface, "blazeface-onnx/model.onnx"),
    (
        ModelRole::Persons,
        "yolox/object_detection_yolox_2022nov.onnx",
    ),
    (ModelRole::HeadParts, "multiclasse-onnx/model.onnx"),
];
/// ONNX Runtime 1.24.4, variante DirectML.
pub const RUNTIME: &str = "e7eedec6a6f26dc39dc948276a75ef6d2bee3fff944d874ceed0bbd3b97bff40";

pub const PROGRAM: &str = env!("CARGO_BIN_EXE_tp-ai-engine");

pub fn relative(name: &str) -> RelativePath {
    name.to_owned().try_into().unwrap()
}

pub fn local(path: &Path) -> LocalPath {
    LocalPath(path.display().to_string())
}

/// Demande de chargement des modèles de ces rôles.
pub fn load_params(runtime: &Path, folder: &Path, roles: &[ModelRole]) -> LoadParams {
    let model = |(role, path): &(ModelRole, &str)| ModelFile {
        role: *role,
        path: relative(path),
        sha256: Sha256Hex(fingerprint(*role).into()),
    };
    let wanted = MODELS.iter().filter(|m| roles.contains(&m.0));
    LoadParams {
        runtime: RuntimeFile {
            path: local(runtime),
            sha256: Sha256Hex(RUNTIME.into()),
        },
        folder: local(folder),
        models: wanted.map(model).collect(),
        threads: 6,
    }
}

pub fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("ai-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// Ce que rend une analyse, une fois accepté par le contrôle du cœur.
#[derive(Clone, Debug, PartialEq)]
pub struct People {
    pub state: CoverageState,
    pub reasons: Vec<String>,
    pub faces: Vec<FoundZone>,
    pub persons: Vec<FoundZone>,
    pub models: Vec<ModelStatus>,
    /// Masque à garder.
    pub shield: Shield,
}

pub struct Worker {
    child: Option<Child>,
    isolated: Option<sandbox::Worker>,
    send: Box<dyn Write>,
    receive: BufReader<Box<dyn Read>>,
    pub dir: PathBuf,
    pub progress: Vec<WorkerProgress>,
    pub wall_ms: u64,
}

impl Worker {
    pub fn new(name: &str) -> Self {
        let dir = folder(name);
        let mut child = Command::new(PROGRAM)
            .current_dir(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            send: Box::new(child.stdin.take().unwrap()),
            receive: BufReader::new(Box::new(child.stdout.take().unwrap())),
            child: Some(child),
            isolated: None,
            dir,
            progress: Vec::new(),
            wall_ms: 0,
        }
    }

    /// Le même, sans droits : il ne lit que `files` et n'écrit que dans son dossier.
    pub fn isolated(name: &str, files: &[PathBuf], max_memory: u64) -> Self {
        let dir = folder(name);
        let program = folder(&format!("{name}-bin")).join("tp-ai-engine.exe");
        fs::copy(PROGRAM, &program).unwrap();
        let sandbox = Sandbox::open("TeraPhoto.Studio.Test").unwrap();
        for file in files.iter().chain([&program]) {
            sandbox.grant(file, Access::RunFile).unwrap();
        }
        sandbox.grant(&dir, Access::WriteFolder).unwrap();
        let (worker, pipes) = sandbox
            .spawn(&program, &[], &dir, max_memory, true)
            .unwrap();
        Self {
            send: Box::new(pipes.to_worker),
            receive: BufReader::new(Box::new(pipes.from_worker)),
            child: None,
            isolated: Some(worker),
            dir,
            progress: Vec::new(),
            wall_ms: 0,
        }
    }

    pub fn id(&self) -> u32 {
        let child = self.child.as_ref().map(Child::id);
        child.or(self.isolated.as_ref().map(|w| w.id)).unwrap()
    }

    pub fn write_line(&mut self, line: &str) {
        writeln!(self.send, "{line}").unwrap();
    }

    pub fn write(&mut self, command: &AiCommand) {
        self.write_line(&serde_json::to_string(command).unwrap());
    }

    /// Message suivant ; `None` si le moteur s'est arrêté.
    pub fn message(&mut self) -> Option<AiMessage> {
        let mut line = String::new();
        self.receive.read_line(&mut line).unwrap();
        (!line.is_empty()).then(|| tp_protocol::decode(line.trim_end()).unwrap())
    }

    pub fn answer(&mut self) -> Result<AiResult, ErrorCode> {
        self.progress.clear();
        loop {
            match self.message().expect("le moteur s'est arrêté") {
                AiMessage::Success(s) => return Ok(s.result),
                AiMessage::Failure(f) => return Err(f.error.data.code),
                AiMessage::Notification(WorkerNotification::Progress { params, .. }) => {
                    self.progress.push(params);
                }
                AiMessage::Notification(_) => {}
            }
        }
    }

    /// `(état de la bibliothèque, état des modèles)`.
    pub fn load(&mut self, params: LoadParams) -> (LoadState, Vec<ModelStatus>) {
        self.write(&AiCommand::Load {
            jsonrpc: JsonRpc2,
            id: RequestId::random(),
            params: Box::new(params),
        });
        match self.answer() {
            Ok(AiResult::Loaded { runtime, models }) => (runtime, models),
            r => panic!("{r:?}"),
        }
    }

    /// `(état du modèle, puce, raison du repli)`.
    pub fn prepare(&mut self, params: PrepareParams) -> (LoadState, Option<Chip>, Option<String>) {
        self.write(&AiCommand::Prepare {
            jsonrpc: JsonRpc2,
            id: RequestId::random(),
            params: Box::new(params),
        });
        match self.answer() {
            Ok(AiResult::Prepared {
                model,
                chip,
                fallback,
                ..
            }) => (model, chip, fallback.map(|f| f.0)),
            r => panic!("{r:?}"),
        }
    }

    pub fn command(input: &str, output: &str) -> (RequestId, AiCommand) {
        let step = AiOperation::PeopleDetect(PeopleParams { margin: MIN_MARGIN });
        Self::order(step, input, output)
    }

    /// Demande d'agrandissement.
    pub fn enlarge(
        input: &str,
        output: &str,
        (width, height): (u32, u32),
    ) -> (RequestId, AiCommand) {
        let target = PixelSize { width, height };
        let step = AiOperation::ImageEnlarge(EnlargeParams { target });
        Self::order(step, input, output)
    }

    fn order(step: AiOperation, input: &str, output: &str) -> (RequestId, AiCommand) {
        let id = RequestId::random();
        let params = AiRunParams {
            protocol_version: ProtocolV1,
            job_id: JobId::random(),
            step,
            input: WorkerInput {
                path: relative(input),
                sha256: Sha256Hex("0".repeat(64)),
            },
            output: relative(output),
            budget: Budget {
                max_ram_bytes: 2 << 30,
                timeout_ms: 600_000,
            },
        };
        let command = AiCommand::Run {
            jsonrpc: JsonRpc2,
            id,
            params: Box::new(params),
        };
        (id, command)
    }

    /// Analyse une photo de ce dossier et contrôle la réponse comme le fera le cœur.
    pub fn run(&mut self, input: &str, size: (u32, u32)) -> Result<People, ErrorCode> {
        let mask = "people.mask";
        let _ = fs::remove_file(self.dir.join(mask));
        self.write(&Self::command(input, mask).1);
        let AiResult::People {
            state,
            reasons,
            faces,
            persons,
            models,
            mask: file,
            metrics,
        } = self.answer()?
        else {
            panic!("réponse inattendue");
        };
        self.wall_ms = metrics.wall_us / 1000;
        let bytes = fs::read(self.dir.join(file.path.as_str())).unwrap();
        assert_eq!(sha256(&bytes), file.sha256.0);
        let shield = Shield::decode(&bytes).unwrap();
        assert_eq!(shield.size(), (file.size.width, file.size.height));
        let found = |zones: &[FoundZone]| zones.iter().map(Found::from).collect::<Vec<_>>();
        let evidence = Evidence {
            size,
            faces: &found(&faces),
            persons: &found(&persons),
            models: &models,
        };
        let (verdict, shield) = check(&evidence, MIN_MARGIN, state, shield).unwrap();
        let reasons: Vec<String> = reasons.into_iter().map(|r| r.0).collect();
        assert_eq!(verdict.reasons, reasons);
        assert_eq!(shield.is_complete(), state == CoverageState::Reliable);
        Ok(People {
            state,
            reasons,
            faces,
            persons,
            models,
            shield,
        })
    }

    /// Écrit une photo au format de travail, à partir de pixels ordinaires.
    pub fn put(&self, name: &str, (width, height): (u32, u32), rgb: &[u8]) {
        put(&self.dir.join(name), (width, height), rgb);
    }

    /// Ce que Windows sait du programme.
    fn known(&self, what: &str) -> String {
        let ask = format!("$p = Get-Process -Id {}; {what}", self.id());
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", &ask])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Bibliothèques ouvertes, en minuscules.
    pub fn modules(&self) -> Vec<String> {
        let text = self.known("$p.Modules | ForEach-Object { $_.FileName }");
        text.lines().map(|m| m.trim().to_lowercase()).collect()
    }

    /// Mémoire au plus fort depuis le lancement, en mébioctets : (occupée, réservée).
    pub fn peak_memory(&self) -> (u64, u64) {
        let text = self.known("\"$($p.PeakWorkingSet64) $($p.PeakPagedMemorySize64)\"");
        let mut numbers = text
            .split_whitespace()
            .map(|n| n.parse::<u64>().unwrap() >> 20);
        (numbers.next().unwrap(), numbers.next().unwrap())
    }

    /// Demande l'arrêt et attend la fin. Rend `true` si le programme finit sans erreur.
    pub fn shut_down(mut self) -> bool {
        self.write(&AiCommand::Shutdown {
            jsonrpc: JsonRpc2,
            params: Empty {},
        });
        self.ends()
    }

    /// Attend la fin du programme.
    pub fn ends(&mut self) -> bool {
        assert!(self.message().is_none());
        self.child.as_mut().unwrap().wait().unwrap().success()
    }
}

pub fn put(path: &Path, (width, height): (u32, u32), rgb: &[u8]) {
    let info = Info::new(width, height, 3, Space::LinearSrgb).unwrap();
    let table: Vec<f32> = (0..=255u8).map(|v| linear(f32::from(v) / 255.0)).collect();
    let samples: Vec<f32> = rgb.iter().map(|v| table[usize::from(*v)]).collect();
    let mut file = Writer::create(path, info).unwrap();
    file.write(&samples).unwrap();
    file.finish().unwrap();
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(worker) = &self.isolated {
            worker.kill();
            worker.wait(std::time::Duration::from_secs(5));
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}
