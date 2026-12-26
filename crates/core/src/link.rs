//! Dialogue avec un moteur isolé, quel qu'il soit : le lancer, le contrôler, l'interroger,
//! l'arrêter. Le cœur ne croit pas ce qu'il annonce.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use tp_image_core::raster::hex;
use tp_platform::sandbox::{Access, Pipes, Sandbox, Worker};
use tp_protocol::common::*;
use tp_protocol::events::JobPhase;
use tp_protocol::worker::*;
use tp_protocol::{Contract, MAX_MESSAGE_BYTES, decode};

use crate::fault::{Fault, Result};

/// Lecture seule pour tous tant que le fichier est ouvert : personne ne l'échange.
pub const SHARE_READ: u32 = 1;

pub const START_LIMIT: Duration = Duration::from_secs(20);
const CANCEL_LIMIT: Duration = Duration::from_secs(5);

const TIMEOUT: Fault = Fault::new(ErrorCode::Timeout, "errors.engine_timeout");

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

/// Fichier livré avec l'application : programme, bibliothèque ou modèle.
#[derive(Clone, Debug)]
pub struct Shipped {
    pub path: PathBuf,
    /// Empreinte fixée à la construction de l'application.
    pub sha256: String,
}

impl Shipped {
    /// L'ouvre s'il est exactement celui attendu. Tant qu'il reste ouvert, personne ne
    /// peut le modifier ni le remplacer.
    pub fn hold(&self) -> Option<File> {
        let mut file = self.hold_any()?;
        (hash_file(&mut file).ok()? == self.sha256).then_some(file)
    }

    /// L'ouvre même s'il a été remplacé. Réservé au lecteur HEIC, enfermé dans le moteur isolé :
    /// sa licence, la LGPL, donne à chacun le droit de mettre la sienne à la place (ADR-26).
    pub fn hold_any(&self) -> Option<File> {
        let mut options = File::options();
        let options = options.read(true).share_mode(SHARE_READ);
        options.open(&self.path).ok()
    }
}

/// Ce que dit un message.
pub enum Said<R> {
    Done(RequestId, R),
    Failed(RequestId, WorkerErrorData),
    Progress(WorkerProgress),
    Alive,
}

/// Langue d'un moteur. Les demandes communes s'écrivent pareil pour tous.
pub trait Answers: DeserializeOwned + Contract + Send + 'static {
    type Result;

    fn read(self) -> Said<Self::Result>;

    /// Octets bruts qui suivent ce message.
    fn tail(&self) -> usize {
        0
    }

    /// Empreinte et version que le moteur annonce de lui-même.
    fn hello(result: Self::Result) -> Option<(Sha256Hex, Slug)>;

    /// Le moteur a réussi ses propres essais.
    fn passed(result: &Self::Result) -> bool;
}

/// Lit les messages, et les pixels qui suivent un aperçu. S'arrête au premier écart.
fn listen<M: Answers>(pipe: File, send: Sender<(M, Vec<u8>)>) {
    let mut pipe = BufReader::with_capacity(1 << 20, pipe);
    loop {
        let mut line = Vec::new();
        let mut limited = (&mut pipe).take(MAX_MESSAGE_BYTES as u64 + 1);
        if limited.read_until(b'\n', &mut line).is_err() || line.pop() != Some(b'\n') {
            return;
        }
        let Some(message) = str::from_utf8(&line).ok().and_then(|t| decode::<M>(t).ok()) else {
            return;
        };
        let mut tail = vec![0; message.tail()];
        if pipe.read_exact(&mut tail).is_err() || send.send((message, tail)).is_err() {
            return;
        }
    }
}

/// De quoi lancer un moteur.
pub struct Start<'a> {
    pub program: &'a Shipped,
    pub arguments: &'a [&'a str],
    /// Fichiers déjà contrôlés, gardés ouverts aussi longtemps que le moteur.
    pub held: Vec<File>,
    pub sandbox: &'a Sandbox,
    pub folder: &'a Path,
    pub max_memory: u64,
    /// Travail de fond : le reste de l'ordinateur passe avant.
    pub quiet: bool,
}

/// Réponse, et octets bruts qui la suivent.
pub type Reply<R> = Result<(R, Vec<u8>)>;

/// Jusqu'où attendre une réponse.
pub struct Wait<'a> {
    pub limit: Duration,
    pub cancelled: &'a dyn Fn() -> bool,
}

/// Un moteur en marche.
pub struct Live<M> {
    worker: Worker,
    send: File,
    receive: Receiver<(M, Vec<u8>)>,
    /// Version annoncée.
    pub runtime: Slug,
    _held: Vec<File>,
}

impl<M> Drop for Live<M> {
    fn drop(&mut self) {
        self.worker.kill();
    }
}

impl<M: Answers> Live<M> {
    /// Lance le moteur et vérifie que c'est bien lui, en état de marche.
    pub fn start(s: Start<'_>) -> Result<Self> {
        let mut held = s.held;
        held.push(s.program.hold().ok_or(Fault::REPLACED)?);
        // Une autre copie de l'application peut préparer l'isolation au même moment et
        // défaire ce droit : le redonner à chaque essai, et insister un peu avant de renoncer.
        // Dans Program Files, il existe déjà.
        let program = &s.program.path;
        let mut tries = 0;
        let (worker, pipes) = loop {
            let _ = s.sandbox.grant(program, Access::RunFile);
            let started = s
                .sandbox
                .spawn(program, s.arguments, s.folder, s.max_memory, s.quiet);
            match started {
                Ok(started) => break started,
                Err(_) if tries < 20 => tries += 1,
                Err(_) => return Err(Fault::BLOCKED),
            }
            thread::sleep(Duration::from_millis(100));
            if tries == 10 {
                let _ = s.sandbox.repair();
            }
        };
        let Pipes {
            to_worker,
            from_worker,
        } = pipes;
        let (send, receive) = channel();
        thread::spawn(move || listen(from_worker, send));
        let mut live = Self {
            worker,
            send: to_worker,
            receive,
            runtime: Slug(String::new()),
            _held: held,
        };
        let id = RequestId::random();
        let hello = WorkerCommand::Hello {
            jsonrpc: JsonRpc2,
            id,
            params: HelloParams {
                protocol_version: ProtocolV1,
                build_hash: Sha256Hex(s.program.sha256.clone()),
            },
        };
        let result = live.short(id, &hello, START_LIMIT)?.ok_or(Fault::BLOCKED)?;
        live.runtime = match M::hello(result) {
            Some((hash, runtime)) if hash.0 == s.program.sha256 => runtime,
            _ => {
                return Err(Fault::REPLACED);
            }
        };
        let id = RequestId::random();
        let test = WorkerCommand::SelfTest {
            jsonrpc: JsonRpc2,
            id,
            params: Empty {},
        };
        match live.short(id, &test, START_LIMIT)? {
            Some(result) if M::passed(&result) => Ok(live),
            _ => Err(Fault::new(ErrorCode::Internal, "errors.engine_failed")),
        }
    }

    fn write(&mut self, command: &impl Serialize) -> Result<()> {
        let mut line = serde_json::to_vec(command)?;
        line.push(b'\n');
        self.send.write_all(&line).map_err(|_| Fault::ENGINE)
    }

    /// Demande de préparation : la réponse doit être la suivante. Rien si elle ne l'est pas.
    pub fn short(
        &mut self,
        id: RequestId,
        command: &impl Serialize,
        limit: Duration,
    ) -> Result<Option<M::Result>> {
        self.write(command)?;
        let reply = self.receive.recv_timeout(limit).ok();
        Ok(reply.and_then(|(message, _)| match message.read() {
            Said::Done(done, result) if done == id => Some(result),
            _ => None,
        }))
    }

    /// Un travail. Rend aussi le moteur, s'il est encore bon à servir : sinon il s'arrête.
    pub fn ask(
        mut self,
        id: RequestId,
        command: &impl Serialize,
        wait: &Wait<'_>,
        progress: &mut dyn FnMut(JobPhase, u32, u32),
    ) -> (Option<Self>, Reply<M::Result>) {
        if let Err(e) = self.write(command) {
            return (None, Err(e));
        }
        let started = Instant::now();
        let mut cancelled: Option<Instant> = None;
        loop {
            let heard = self.receive.recv_timeout(Duration::from_millis(50));
            match heard.map(|(message, tail)| (message.read(), tail)) {
                Ok((Said::Done(done, result), tail)) if done == id => {
                    return (Some(self), Ok((result, tail)));
                }
                Ok((Said::Failed(failed, data), _)) if failed == id => {
                    let fault = Fault::from_worker(&data);
                    // Un dépassement de durée s'annonce comme une annulation.
                    let late = fault == Fault::CANCELLED && cancelled.is_none();
                    return (Some(self), Err(if late { TIMEOUT } else { fault }));
                }
                Ok((Said::Progress(p), _)) if p.request_id == id => {
                    progress(p.phase, p.done, p.total);
                }
                Ok((Said::Alive, _)) | Err(RecvTimeoutError::Timeout) => {}
                Ok(_) | Err(RecvTimeoutError::Disconnected) => return (None, Err(Fault::ENGINE)),
            }
            if cancelled.is_none() && (wait.cancelled)() {
                cancelled = Some(Instant::now());
                let cancel = WorkerCommand::Cancel {
                    jsonrpc: JsonRpc2,
                    params: CancelParams { request_id: id },
                };
                if let Err(e) = self.write(&cancel) {
                    return (None, Err(e));
                }
            }
            if cancelled.is_some_and(|c| c.elapsed() > CANCEL_LIMIT) {
                return (None, Err(Fault::CANCELLED));
            }
            if started.elapsed() > wait.limit + CANCEL_LIMIT {
                return (None, Err(TIMEOUT));
            }
        }
    }
}
