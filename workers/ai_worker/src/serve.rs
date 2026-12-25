//! Dialogue avec le cœur : une ligne JSON par message (doc 11), comme le moteur photo.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tp_image_core::raster::{Reader, hex};
use tp_image_core::shield::Shield;
use tp_people::coverage::Evidence;
use tp_people::found::Found;
use tp_people::picture::Picture;
use tp_people::search::Networks;
use tp_people::{analyse, check};
use tp_protocol::ai_worker::*;
use tp_protocol::common::*;
use tp_protocol::events::JobPhase;
use tp_protocol::worker::*;
use tp_protocol::{MAX_MESSAGE_BYTES, decode};

use crate::upscaler::Upscaler;
use crate::{Engine, Result, probe, refused};

const PROGRESS_EVERY: Duration = Duration::from_millis(100);

type Cancelled = Arc<Mutex<HashSet<RequestId>>>;

struct Service<W> {
    out: W,
    cancelled: Cancelled,
    engine: Engine,
    upscaler: Option<Upscaler>,
    loaded: bool,
}

/// Répond aux demandes jusqu'à `shutdown` ou la fermeture du tube.
pub fn serve(input: impl Read + Send + 'static, output: impl Write) -> io::Result<()> {
    let cancelled = Cancelled::default();
    let (send, receive) = mpsc::channel();
    let flags = Arc::clone(&cancelled);
    // Un fil lit sans cesse : une annulation arrive pendant un calcul.
    thread::spawn(move || {
        let mut input = BufReader::new(input);
        loop {
            let mut line = Vec::new();
            let mut limited = (&mut input).take(MAX_MESSAGE_BYTES as u64 + 2);
            match limited.read_until(b'\n', &mut line) {
                Ok(n) if n > 0 && line.ends_with(b"\n") => {}
                _ => return,
            }
            let Ok(text) = str::from_utf8(&line) else {
                return;
            };
            match decode::<AiCommand>(text.trim_end()) {
                Ok(AiCommand::Cancel { params, .. }) => {
                    let mut set = flags.lock().unwrap_or_else(PoisonError::into_inner);
                    set.insert(params.request_id);
                }
                // Un cœur qui parle mal n'est pas le nôtre.
                Err(_) => return,
                Ok(command) => {
                    if send.send(command).is_err() {
                        return;
                    }
                }
            }
        }
    });
    let mut service = Service {
        out: output,
        cancelled,
        engine: Engine::default(),
        upscaler: None,
        loaded: false,
    };
    for command in receive {
        let (id, result) = match command {
            AiCommand::Hello { id, .. } => (id, hello()),
            AiCommand::SelfTest { id, .. } => {
                let failed = self_test();
                let result = AiResult::SelfTest {
                    passed: failed.is_empty(),
                    failed_checks: failed.into_iter().map(|s| Slug(s.into())).collect(),
                };
                (id, Ok(result))
            }
            AiCommand::Load { id, params, .. } => (id, service.load(&params)),
            AiCommand::Try { id, params, .. } => (id, service.try_model(&params)),
            AiCommand::Prepare { id, params, .. } => (id, service.prepare(&params)),
            AiCommand::Run { id, params, .. } => (id, service.run(id, &params)),
            AiCommand::Cancel { .. } => continue,
            AiCommand::Shutdown { .. } => return Ok(()),
        };
        service.answer(id, result)?;
    }
    Ok(())
}

fn hello() -> Result<AiResult> {
    let mut hash = Sha256::new();
    let mut program = File::open(std::env::current_exe()?)?;
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        match program.read(&mut buffer)? {
            0 => break,
            n => hash.update(&buffer[..n]),
        }
    }
    Ok(AiResult::Hello {
        protocol_version: ProtocolV1,
        build_hash: Sha256Hex(hex(&hash.finalize())),
        runtime_id: Slug(tp_people::VERSION.into()),
        operations: vec![AiOperationName::PeopleDetect, AiOperationName::ImageEnlarge],
    })
}

/// Essais courts, sans modèle : le moteur sait douter, dessiner, écrire et relire.
fn self_test() -> Vec<&'static str> {
    let doubts = || {
        let grey = Picture::new(64, 48, vec![128; 64 * 48 * 3]).ok()?;
        let out = analyse(grey, &mut Engine::default(), MIN_MARGIN, &mut |_, _, _| {
            true
        })
        .ok()?;
        Some(out.verdict.state == CoverageState::Uncertain && out.shield.is_empty())
    };
    let draws = || {
        let size = (1200, 800);
        let faces = [Found::new(0.4, 0.3, 0.1, 0.2, 0.95)?];
        let models = [ModelRole::FacesYunet, ModelRole::Persons].map(|role| ModelStatus {
            role,
            state: LoadState::Ready,
        });
        let evidence = Evidence {
            size,
            faces: &faces,
            persons: &[],
            models: &models,
        };
        let zones = tp_people::cover::Zones {
            faces: &faces,
            ..Default::default()
        };
        let drawn = tp_people::cover::draw(size, &zones, MIN_MARGIN).ok()?;
        let read = Shield::decode(&drawn.encode()).ok()?;
        let (width, height) = drawn.size();
        let empty = Shield::new(width, height, vec![0; drawn.cells().len()]).ok()?;
        let accepts = |s: Shield| check(&evidence, MIN_MARGIN, CoverageState::Reliable, s).is_ok();
        Some(read == drawn && accepts(drawn) && !accepts(empty))
    };
    let tests: [(&str, Option<bool>); 2] = [("doubt", doubts()), ("mask", draws())];
    let failed = tests.into_iter().filter(|(_, r)| *r != Some(true));
    failed.map(|(name, _)| name).collect()
}

fn key(text: &str) -> MessageKey {
    MessageKey(text.into())
}

/// Écrit tout le masque, ou rien.
fn publish(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let done = file.write_all(bytes);
    if done.is_err() {
        drop(file);
        let _ = fs::remove_file(path);
    }
    done
}

impl<W: Write> Service<W> {
    fn send(&mut self, message: &AiMessage) -> io::Result<()> {
        let mut line = serde_json::to_vec(message)?;
        line.push(b'\n');
        self.out.write_all(&line)?;
        self.out.flush()
    }

    fn answer(&mut self, id: RequestId, result: Result<AiResult>) -> io::Result<()> {
        let jsonrpc = JsonRpc2;
        let message = match result {
            Ok(result) => AiMessage::Success(AiSuccess {
                jsonrpc,
                id,
                result,
            }),
            Err(e) => AiMessage::Failure(WorkerFailure {
                jsonrpc,
                id,
                error: WorkerError {
                    code: -32_000,
                    message: DisplayText(e.message.into()),
                    data: WorkerErrorData {
                        code: e.code,
                        retryable: matches!(e.code, ErrorCode::OutOfSpace | ErrorCode::Internal),
                        reason: None,
                    },
                },
            }),
        };
        let mut set = self
            .cancelled
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        set.remove(&id);
        drop(set);
        self.send(&message)
    }

    fn load(&mut self, params: &LoadParams) -> Result<AiResult> {
        if std::mem::replace(&mut self.loaded, true) {
            return Err(refused("modèles déjà chargés"));
        }
        Ok(AiResult::Loaded {
            runtime: self.engine.load(params),
            models: self.engine.models(),
        })
    }

    /// Un moteur n'essaie qu'un modèle, et ne sert ensuite à rien d'autre.
    fn try_model(&mut self, params: &TryParams) -> Result<AiResult> {
        if std::mem::replace(&mut self.loaded, true) {
            return Err(refused("moteur déjà occupé"));
        }
        Ok(probe::try_model(params))
    }

    fn prepare(&mut self, params: &PrepareParams) -> Result<AiResult> {
        if std::mem::replace(&mut self.loaded, true) {
            return Err(refused("modèles déjà chargés"));
        }
        let (runtime, model, ready) = Upscaler::prepare(params);
        self.upscaler = ready;
        let ready = self.upscaler.as_ref();
        Ok(AiResult::Prepared {
            runtime,
            model,
            chip: ready.and_then(Upscaler::chip),
            fallback: ready.and_then(Upscaler::fallback).map(key),
        })
    }

    fn run(&mut self, id: RequestId, p: &AiRunParams) -> Result<AiResult> {
        let started = Instant::now();
        // Les chemins sont relatifs au dossier de travail, contrôlés par leur type.
        let (input, output) = (
            Path::new(p.input.path.as_str()),
            Path::new(p.output.as_str()),
        );
        if output.exists() {
            return Err(refused("la sortie existe déjà"));
        }
        let cancelled = Arc::clone(&self.cancelled);
        let deadline = started + Duration::from_millis(p.budget.timeout_ms.into());
        let mut last = started;
        let out = &mut self.out;
        let mut tick = |phase: JobPhase, done: u32, total: u32| {
            if last.elapsed() >= PROGRESS_EVERY {
                last = Instant::now();
                let message = AiMessage::Notification(WorkerNotification::Progress {
                    jsonrpc: JsonRpc2,
                    params: WorkerProgress {
                        request_id: id,
                        phase,
                        done,
                        total: total.max(1),
                    },
                });
                let line = serde_json::to_string(&message).unwrap_or_default();
                if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
                    return false;
                }
            }
            let set = cancelled.lock().unwrap_or_else(PoisonError::into_inner);
            !set.contains(&id) && Instant::now() < deadline
        };
        let metrics = || WorkerMetrics {
            wall_us: started.elapsed().as_micros() as u64,
            peak_ram_bytes: None,
        };
        let step = match &p.step {
            AiOperation::ImageEnlarge(step) => {
                let ready = self.upscaler.as_mut();
                let ready = ready.ok_or(refused("aucun modèle prêt"))?;
                let mut tick = |done, total| tick(JobPhase::Process, done, total);
                let mut photo = Reader::open(input)?;
                let made = ready.enlarge(&mut photo, output, step.target, &mut tick)?;
                return Ok(AiResult::Enlarged {
                    path: p.output.clone(),
                    sha256: Sha256Hex(made.sha256),
                    size: step.target,
                    chip: made.chip,
                    fallback: made.fallback.map(key),
                    tiles: made.tiles,
                    metrics: metrics(),
                });
            }
            AiOperation::PeopleDetect(step) => step,
        };
        let photo = Picture::read(&mut Reader::open(input)?)?;
        let found = analyse(photo, &mut self.engine, step.margin, &mut tick)?;

        let bytes = found.shield.encode();
        publish(output, &bytes)?;
        let (width, height) = found.shield.size();
        Ok(AiResult::People {
            state: found.verdict.state,
            reasons: found.verdict.reasons.iter().copied().map(key).collect(),
            faces: found.faces.iter().map(FoundZone::from).collect(),
            persons: found.persons.iter().map(FoundZone::from).collect(),
            models: found.models,
            mask: MaskFile {
                path: p.output.clone(),
                sha256: Sha256Hex(hex(&Sha256::digest(&bytes))),
                size: PixelSize { width, height },
            },
            metrics: metrics(),
        })
    }
}
