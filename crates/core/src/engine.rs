//! Dialogue avec le moteur photo isolé. Le cœur ne croit pas ce qu'il annonce.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tp_image_core::raster::hex;
use tp_platform::sandbox::{Access, Pipes, Sandbox, Worker};
use tp_protocol::common::*;
use tp_protocol::events::JobPhase;
use tp_protocol::provenance::ProvenanceEngine;
use tp_protocol::worker::*;
use tp_protocol::{MAX_MESSAGE_BYTES, decode};

use crate::fault::{Fault, Result};

/// Lecture seule pour tous tant que le fichier est ouvert : personne ne l'échange.
pub const SHARE_READ: u32 = 1;

/// Nom du moteur dans les rapports.
const NAME: &str = "tp-photo-engine";
const START_LIMIT: Duration = Duration::from_secs(20);
const CANCEL_LIMIT: Duration = Duration::from_secs(5);

/// Ce qu'il faut pour lancer un moteur.
pub struct Launcher {
    pub program: PathBuf,
    /// Empreinte fixée à la construction de l'application.
    pub sha256: String,
    /// Lecteur RAW et son empreinte. Absent : l'application ne lit pas les RAW.
    pub raw: Option<(PathBuf, String)>,
    pub sandbox: Sandbox,
    pub folder: PathBuf,
    pub max_memory: u64,
}

struct Live {
    worker: Worker,
    send: File,
    receive: Receiver<(WorkerMessage, Vec<u8>)>,
    /// Version annoncée.
    runtime: Slug,
    _program: File,
    _raw: Option<File>,
}

/// Un moteur, lancé au premier besoin et relancé après une panne.
#[derive(Default)]
pub struct Engine {
    live: Option<Live>,
}

pub struct Request<'a> {
    pub job: JobId,
    /// Mode de la photo ; Strict quand il n'y a pas de recette à suivre.
    pub mode: IdentityMode,
    pub step: Operation,
    /// (chemin dans le dossier de travail, empreinte attendue)
    pub inputs: Vec<(String, String)>,
    pub output: Option<String>,
    pub limit: Duration,
    pub cancelled: &'a dyn Fn() -> bool,
}

pub fn hash_file(file: &mut File) -> std::io::Result<String> {
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hex(&hash.finalize())),
            n => hash.update(&buffer[..n]),
        }
    }
}

fn relative(path: String) -> Result<RelativePath> {
    path.try_into()
        .map_err(|_| Fault::new(ErrorCode::Internal, "errors.work_file"))
}

/// Lit les messages, et les pixels qui suivent un aperçu. S'arrête au premier écart.
fn listen(pipe: File, send: std::sync::mpsc::Sender<(WorkerMessage, Vec<u8>)>) {
    let mut pipe = BufReader::with_capacity(1 << 20, pipe);
    loop {
        let mut line = Vec::new();
        let mut limited = (&mut pipe).take(MAX_MESSAGE_BYTES as u64 + 1);
        if limited.read_until(b'\n', &mut line).is_err() || line.pop() != Some(b'\n') {
            return;
        }
        let Some(message) = str::from_utf8(&line)
            .ok()
            .and_then(|t| decode::<WorkerMessage>(t).ok())
        else {
            return;
        };
        let mut pixels = Vec::new();
        if let WorkerMessage::Success(WorkerSuccess {
            result: WorkerResult::PreviewFrame { payload_bytes, .. },
            ..
        }) = &message
        {
            pixels.resize(*payload_bytes as usize, 0);
            if pipe.read_exact(&mut pixels).is_err() {
                return;
            }
        }
        if send.send((message, pixels)).is_err() {
            return;
        }
    }
}

impl Launcher {
    /// Lecteur RAW, à côté du moteur, seulement s'il est exactement celui attendu.
    fn open_raw(&self) -> Option<File> {
        let (path, sha256) = self.raw.as_ref()?;
        let mut file = File::options()
            .read(true)
            .share_mode(SHARE_READ)
            .open(path)
            .ok()?;
        if hash_file(&mut file).ok()? != *sha256 {
            return None;
        }
        let _ = self.sandbox.grant(path, Access::RunFile);
        Some(file)
    }

    pub fn reads_raw(&self) -> bool {
        self.open_raw().is_some()
    }

    fn start(&self) -> Result<Live> {
        let damaged = Fault::new(ErrorCode::Internal, "errors.engine_replaced");
        let mut program = File::options()
            .read(true)
            .share_mode(SHARE_READ)
            .open(&self.program)
            .map_err(|_| damaged.clone())?;
        if hash_file(&mut program)? != self.sha256 {
            return Err(damaged);
        }
        let raw = self.open_raw();
        let arguments: &[&str] = if raw.is_some() { &["--raw"] } else { &[] };
        // Une autre copie de l'application peut préparer l'isolation au même moment et
        // défaire ce droit : le redonner à chaque essai, et insister un peu avant de renoncer.
        // Dans Program Files, il existe déjà.
        let mut tries = 0;
        let (worker, pipes) = loop {
            let _ = self.sandbox.grant(&self.program, Access::RunFile);
            let limit = self.max_memory;
            match self
                .sandbox
                .spawn(&self.program, arguments, &self.folder, limit)
            {
                Ok(started) => break started,
                Err(_) if tries < 10 => tries += 1,
                Err(_) => return Err(Fault::new(ErrorCode::Internal, "errors.engine_blocked")),
            }
            thread::sleep(Duration::from_millis(100));
        };
        let Pipes {
            to_worker,
            from_worker,
        } = pipes;
        let (send, receive) = channel();
        thread::spawn(move || listen(from_worker, send));
        let mut live = Live {
            worker,
            send: to_worker,
            receive,
            runtime: Slug(String::new()),
            _program: program,
            _raw: raw,
        };
        let id = RequestId::random();
        live.write(&WorkerCommand::Hello {
            jsonrpc: JsonRpc2,
            id,
            params: HelloParams {
                protocol_version: ProtocolV1,
                build_hash: Sha256Hex(self.sha256.clone()),
            },
        })?;
        match live.receive.recv_timeout(START_LIMIT) {
            Ok((WorkerMessage::Success(s), _)) if s.id == id => match s.result {
                WorkerResult::Hello {
                    build_hash,
                    runtime_id,
                    ..
                } if build_hash.0 == self.sha256 => live.runtime = runtime_id,
                _ => {
                    return Err(Fault::new(
                        ErrorCode::ProtocolMismatch,
                        "errors.engine_replaced",
                    ));
                }
            },
            _ => return Err(Fault::new(ErrorCode::Internal, "errors.engine_blocked")),
        }
        let id = RequestId::random();
        live.write(&WorkerCommand::SelfTest {
            jsonrpc: JsonRpc2,
            id,
            params: Empty {},
        })?;
        match live.receive.recv_timeout(START_LIMIT) {
            Ok((WorkerMessage::Success(s), _))
                if s.id == id
                    && matches!(s.result, WorkerResult::SelfTest { passed: true, .. }) =>
            {
                Ok(live)
            }
            _ => Err(Fault::new(ErrorCode::Internal, "errors.engine_failed")),
        }
    }
}

impl Live {
    fn write(&mut self, command: &WorkerCommand) -> Result<()> {
        let mut line = serde_json::to_vec(command)?;
        line.push(b'\n');
        self.send.write_all(&line).map_err(|_| Fault::ENGINE)
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.worker.kill();
    }
}

impl Engine {
    /// Moteur qui vient de travailler, à noter avec son résultat.
    pub fn identity(&self, launcher: &Launcher) -> Option<ProvenanceEngine> {
        let live = self.live.as_ref()?;
        Some(ProvenanceEngine {
            name: Slug(NAME.into()),
            version: DisplayText(live.runtime.0.clone()),
            sha256: Sha256Hex(launcher.sha256.clone()),
        })
    }

    /// Arrête le moteur et rend sa mémoire. Il repartira au prochain besoin.
    pub fn stop(&mut self) {
        self.live = None;
    }

    pub fn run(
        &mut self,
        launcher: &Launcher,
        request: Request<'_>,
        progress: &mut dyn FnMut(JobPhase, u32, u32),
    ) -> Result<(WorkerResult, Vec<u8>)> {
        let mut live = match self.live.take() {
            Some(live) => live,
            None => launcher.start()?,
        };
        let id = RequestId::random();
        let inputs = request.inputs.into_iter().map(|(path, sha)| {
            Ok(WorkerInput {
                path: relative(path)?,
                sha256: Sha256Hex(sha),
            })
        });
        let output = request.output.map(relative).transpose()?;
        let limit = u32::try_from(request.limit.as_millis()).unwrap_or(86_400_000);
        live.write(&WorkerCommand::Run {
            jsonrpc: JsonRpc2,
            id,
            params: Box::new(RunParams {
                protocol_version: ProtocolV1,
                job_id: request.job,
                step: request.step,
                inputs: inputs.collect::<Result<_>>()?,
                output: output.clone(),
                expected: None,
                budget: Budget {
                    max_ram_bytes: launcher.max_memory,
                    timeout_ms: limit.clamp(100, 86_400_000),
                },
                policy: WorkerPolicy {
                    mode: request.mode,
                    deny_generative: true,
                },
            }),
        })?;
        let started = Instant::now();
        let mut cancelled: Option<Instant> = None;
        loop {
            // Sortir d'ici sans remettre `live` en place arrête le moteur.
            match live.receive.recv_timeout(Duration::from_millis(50)) {
                Ok((WorkerMessage::Success(s), pixels)) if s.id == id => {
                    if let WorkerResult::File { path, .. } | WorkerResult::Thumbnail { path, .. } =
                        &s.result
                        && Some(path) != output.as_ref()
                    {
                        return Err(Fault::ENGINE);
                    }
                    self.live = Some(live);
                    return Ok((s.result, pixels));
                }
                Ok((WorkerMessage::Failure(f), _)) if f.id == id => {
                    self.live = Some(live);
                    let stopped = cancelled.is_some();
                    let fault = Fault::from_worker(&f.error.data);
                    // Un dépassement de durée s'annonce comme une annulation.
                    let late = fault == Fault::CANCELLED && !stopped;
                    return Err(if late { TIMEOUT } else { fault });
                }
                Ok((
                    WorkerMessage::Notification(WorkerNotification::Progress { params, .. }),
                    _,
                )) if params.request_id == id => {
                    progress(params.phase, params.done, params.total);
                }
                Ok((WorkerMessage::Notification(WorkerNotification::Heartbeat { .. }), _))
                | Err(RecvTimeoutError::Timeout) => {}
                Ok(_) | Err(RecvTimeoutError::Disconnected) => return Err(Fault::ENGINE),
            }
            if cancelled.is_none() && (request.cancelled)() {
                cancelled = Some(Instant::now());
                live.write(&WorkerCommand::Cancel {
                    jsonrpc: JsonRpc2,
                    params: CancelParams { request_id: id },
                })?;
            }
            if cancelled.is_some_and(|c| c.elapsed() > CANCEL_LIMIT) {
                return Err(Fault::CANCELLED);
            }
            if started.elapsed() > request.limit + CANCEL_LIMIT {
                return Err(TIMEOUT);
            }
        }
    }
}

const TIMEOUT: Fault = Fault::new(ErrorCode::Timeout, "errors.engine_timeout");
