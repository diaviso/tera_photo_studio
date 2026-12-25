//! Moteur photo isolé : décoder, retoucher, agrandir, encoder.

use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tp_platform::sandbox::{Access, Sandbox};
use tp_protocol::common::*;
use tp_protocol::events::JobPhase;
use tp_protocol::provenance::ProvenanceEngine;
use tp_protocol::worker::*;

use crate::fault::{Fault, Result};
use crate::link::{Answers, Live, Said, Shipped, Start, Wait};
pub use crate::link::{SHARE_READ, hash_file};

/// Nom du moteur dans les rapports.
const NAME: &str = "tp-photo-engine";

/// Ce qu'il faut pour lancer un moteur.
pub struct Launcher {
    pub program: Shipped,
    /// Absent : l'application ne lit pas les RAW.
    pub raw: Option<Shipped>,
    pub sandbox: Arc<Sandbox>,
    pub folder: PathBuf,
    pub max_memory: u64,
}

/// Un moteur, lancé au premier besoin et relancé après une panne.
#[derive(Default)]
pub struct Engine {
    live: Option<Live<WorkerMessage>>,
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

impl Answers for WorkerMessage {
    type Result = WorkerResult;

    fn read(self) -> Said<WorkerResult> {
        match self {
            Self::Success(s) => Said::Done(s.id, s.result),
            Self::Failure(f) => Said::Failed(f.id, f.error.data),
            Self::Notification(WorkerNotification::Progress { params, .. }) => {
                Said::Progress(params)
            }
            Self::Notification(WorkerNotification::Heartbeat { .. }) => Said::Alive,
        }
    }

    fn tail(&self) -> usize {
        match self {
            Self::Success(WorkerSuccess {
                result: WorkerResult::PreviewFrame { payload_bytes, .. },
                ..
            }) => *payload_bytes as usize,
            _ => 0,
        }
    }

    fn hello(result: WorkerResult) -> Option<(Sha256Hex, Slug)> {
        match result {
            WorkerResult::Hello {
                build_hash,
                runtime_id,
                ..
            } => Some((build_hash, runtime_id)),
            _ => None,
        }
    }

    fn passed(result: &WorkerResult) -> bool {
        matches!(result, WorkerResult::SelfTest { passed: true, .. })
    }
}

pub fn relative(path: String) -> Result<RelativePath> {
    path.try_into()
        .map_err(|_| Fault::new(ErrorCode::Internal, "errors.work_file"))
}

impl Launcher {
    /// Lecteur RAW, à côté du moteur, seulement s'il est exactement celui attendu.
    fn open_raw(&self) -> Option<File> {
        let raw = self.raw.as_ref()?;
        let file = raw.hold()?;
        let _ = self.sandbox.grant(&raw.path, Access::RunFile);
        Some(file)
    }

    pub fn reads_raw(&self) -> bool {
        self.open_raw().is_some()
    }

    fn start(&self) -> Result<Live<WorkerMessage>> {
        let raw = self.open_raw();
        let arguments: &[&str] = if raw.is_some() { &["--raw"] } else { &[] };
        Live::start(Start {
            program: &self.program,
            arguments,
            held: raw.into_iter().collect(),
            sandbox: &self.sandbox,
            folder: &self.folder,
            max_memory: self.max_memory,
            quiet: false,
        })
    }
}

impl Engine {
    /// Moteur qui vient de travailler, à noter avec son résultat.
    pub fn identity(&self, launcher: &Launcher) -> Option<ProvenanceEngine> {
        let live = self.live.as_ref()?;
        Some(ProvenanceEngine {
            name: Slug(NAME.into()),
            version: DisplayText(live.runtime.0.clone()),
            sha256: Sha256Hex(launcher.program.sha256.clone()),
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
        let live = match self.live.take() {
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
        let command = WorkerCommand::Run {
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
        };
        let wait = Wait {
            limit: request.limit,
            cancelled: request.cancelled,
        };
        let (live, reply) = live.ask(id, &command, &wait, progress);
        let (result, pixels) = match reply {
            Ok(done) => done,
            Err(e) => {
                self.live = live;
                return Err(e);
            }
        };
        if let WorkerResult::File { path, .. }
        | WorkerResult::Blended { path, .. }
        | WorkerResult::Thumbnail { path, .. } = &result
            && Some(path) != output.as_ref()
        {
            return Err(Fault::ENGINE);
        }
        self.live = live;
        Ok((result, pixels))
    }
}
