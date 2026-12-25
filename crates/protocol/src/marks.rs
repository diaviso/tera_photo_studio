//! Filigranes et planches-contact (docs 03 et 19).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::*;
use crate::decode::Contract;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WatermarkAnchor {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
    Center,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WatermarkContent {
    Text {
        text: ShortName,
        /// Blanc, ou noir.
        light: bool,
        bold: bool,
    },
    /// Image importée d'un fichier. `name` : celui du fichier, sans son dossier.
    Picture { name: DisplayText },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WatermarkSpec {
    pub content: WatermarkContent,
    pub anchor: WatermarkAnchor,
    /// Si une personne est à cet endroit, choisir une autre place. Sinon : ne rien écrire.
    pub elsewhere: bool,
    /// Hauteur, en part du petit côté du rendu.
    #[schemars(range(min = 0.02, max = 0.5))]
    pub scale: Unit,
    #[schemars(range(min = 0.05, max = 1.0))]
    pub opacity: Unit,
}

/// Dessin réduit, tel qu'il sera posé : rouge, vert, bleu, opacité, sur 8 bits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WatermarkThumb {
    #[schemars(range(min = 1, max = 400))]
    pub width: u32,
    #[schemars(range(min = 1, max = 400))]
    pub height: u32,
    #[schemars(length(max = 200_000))]
    pub rgba: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Watermark {
    pub watermark_id: WatermarkId,
    pub spec: WatermarkSpec,
    pub thumb: WatermarkThumb,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WatermarkListResponse {
    #[schemars(length(max = 50))]
    pub items: Vec<Watermark>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WatermarkSaveRequest {
    /// Absent : nouveau filigrane.
    pub watermark_id: Option<WatermarkId>,
    pub spec: WatermarkSpec,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WatermarkImportRequest {
    pub grant_id: GrantId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WatermarkRemoveRequest {
    pub watermark_id: WatermarkId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SheetSpec {
    /// En haut de chaque page, et début du nom des fichiers. Peut être vide.
    pub title: DisplayText,
    pub landscape: bool,
    #[schemars(range(min = 1, max = 10))]
    pub columns: u32,
    #[schemars(range(min = 1, max = 14))]
    pub rows: u32,
    /// Écrit le nom de chaque photo sous elle.
    pub names: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SheetStartRequest {
    #[schemars(length(min = 1, max = 10_000))]
    pub asset_ids: Vec<AssetId>,
    pub spec: SheetSpec,
    pub destination_grant_id: GrantId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SheetStartResponse {
    pub job_id: JobId,
    pub pages: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReportFormat {
    Csv,
    Json,
}

/// Travaux visés par une demande : un seul, tout un lot, ou toute la file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum QueueScope {
    Job {
        job_id: JobId,
        expected_version: u32,
    },
    Batch {
        batch_id: BatchId,
    },
    All {},
}

contracts!(
    Watermark,
    WatermarkListResponse,
    WatermarkSaveRequest,
    WatermarkImportRequest,
    WatermarkRemoveRequest,
    SheetStartRequest,
    SheetStartResponse,
);
