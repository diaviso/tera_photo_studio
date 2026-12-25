//! Événements du cœur vers la fenêtre.
//!
//! Tauri refuse le point dans un nom d'événement : tous passent par un canal
//! unique, [`CHANNEL`], et portent leur nom dans le champ `event`. Un événement
//! ne fait pas foi : la fenêtre relit l'état après une reconnexion.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::commands::{ExportState, JobState};
use crate::common::*;
use crate::decode::{Contract, Problem};
use crate::hub::ModelStateChanged;

/// Canal Tauri unique.
pub const CHANNEL: &str = "tp:event";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JobPhase {
    Prepare,
    /// Vers un service externe, chez lui, puis de retour.
    Send,
    Wait,
    Receive,
    Decode,
    Process,
    Compose,
    Check,
    Encode,
    Publish,
}

/// Compteurs exacts, ou `null`. Jamais de pourcentage estimé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JobProgress {
    pub job_id: JobId,
    pub phase: JobPhase,
    pub done: Option<u32>,
    pub total: Option<u32>,
    #[schemars(range(max = MAX_SAFE_INTEGER))]
    pub eta_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JobStateChanged {
    pub job_id: JobId,
    pub state: JobState,
    pub version: u32,
    pub error_code: Option<ErrorCode>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BatchStateChanged {
    pub batch_id: BatchId,
    pub total: u32,
    pub completed: u32,
    pub failed: u32,
    pub cancelled: u32,
    pub needs_review: u32,
}

/// En-tête seulement : les pixels sont dans la mémoire partagée (ADR-01).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreviewReady {
    pub preview_id: PreviewId,
    pub generation: u32,
    pub size: PixelSize,
    /// Début des pixels dans la mémoire partagée : 4 octets par pixel, sRGB.
    pub buffer_offset: u32,
    pub elapsed_us: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreviewFailed {
    pub preview_id: PreviewId,
    pub generation: u32,
    pub error_code: ErrorCode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CatalogScope {
    Assets,
    Projects,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CatalogChanged {
    pub scope: CatalogScope,
    #[schemars(range(max = MAX_SAFE_INTEGER))]
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewRequired {
    pub job_id: JobId,
    pub artifact_id: ArtifactId,
    pub reason_key: MessageKey,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportStateChanged {
    pub export_id: ExportId,
    pub state: ExportState,
    pub error_code: Option<ErrorCode>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StorageWarning {
    #[schemars(range(max = MAX_SAFE_INTEGER))]
    pub free_bytes: u64,
    #[schemars(range(max = MAX_SAFE_INTEGER))]
    pub required_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "event", content = "payload", deny_unknown_fields)]
pub enum EventBody {
    #[serde(rename = "job.progress")]
    JobProgress(JobProgress),
    #[serde(rename = "job.state")]
    JobState(JobStateChanged),
    #[serde(rename = "batch.state")]
    BatchState(BatchStateChanged),
    #[serde(rename = "preview.ready")]
    PreviewReady(PreviewReady),
    #[serde(rename = "preview.error")]
    PreviewError(PreviewFailed),
    #[serde(rename = "catalog.changed")]
    CatalogChanged(CatalogChanged),
    #[serde(rename = "guard.reviewRequired")]
    GuardReviewRequired(ReviewRequired),
    #[serde(rename = "export.state")]
    ExportState(ExportStateChanged),
    #[serde(rename = "model.state")]
    ModelState(ModelStateChanged),
    #[serde(rename = "storage.warning")]
    StorageWarning(StorageWarning),
}

/// Événement et son enveloppe. `seq` croît sans trou : un saut impose une relecture.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EventMessage {
    pub protocol_version: ProtocolV1,
    #[schemars(range(min = 1, max = MAX_SAFE_INTEGER))]
    pub seq: u64,
    pub correlation_id: CorrelationId,
    pub body: EventBody,
}

impl Contract for EventMessage {
    fn problems(&self) -> Vec<Problem> {
        match &self.body {
            EventBody::JobProgress(p) => match (p.done, p.total) {
                (Some(d), Some(t)) if d > t => {
                    vec![Problem::new("/body/payload/done", "dépasse le total")]
                }
                _ => Vec::new(),
            },
            EventBody::ModelState(m) if m.bytes_done > m.bytes_total => {
                vec![Problem::new("/body/payload/bytesDone", "dépasse le total")]
            }
            _ => Vec::new(),
        }
    }
}
