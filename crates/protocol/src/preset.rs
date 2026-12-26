//! Fichier `.terapreset` (doc 10).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::adjustments::Adjustments;
use crate::commands::{JobReportItem, unique};
use crate::common::*;
use crate::decode::{Contract, Problem};
use crate::recipe::RecipeCheck;

/// Preset : des réglages, jamais du code, une adresse ou un mode de protection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preset {
    pub schema_version: SchemaV1,
    pub id: Slug,
    #[schemars(range(min = 1))]
    pub version: u32,
    pub name: DisplayText,
    pub author: DisplayText,
    pub description: BlurbText,
    pub license: DisplayText,
    pub intent: Slug,
    #[schemars(range(min = 1))]
    pub compatible_app_version: u32,
    pub parameters: Adjustments,
    #[schemars(length(max = 64))]
    pub intensity_interpolatable_keys: Vec<Slug>,
    #[schemars(length(max = 32))]
    pub required_capabilities: Vec<Slug>,
    pub policy: Inherit,
    pub created_at: Timestamp,
}

words! {
    PresetOrigin { Builtin, User }
    /// Partie d'une retouche à reporter sur d'autres photos.
    RecipePart { Light, Color, Curves, Detail, Effects, Frame, Masks, Repairs }
}

dto! {
    PresetItem { preset: Box<Preset>, origin: PresetOrigin, favorite: bool }
    PresetListResponse {
        #[schemars(length(max = 1000))]
        items: Vec<PresetItem>,
    }
    /// Essaie un style sur une photo, sans rien enregistrer.
    PresetApplyRequest {
        asset_id: AssetId,
        /// Réglages de la photo avant le style.
        adjustments: Box<Adjustments>,
        preset_id: Slug,
        intensity: Unit,
    }
    PresetApplyResponse {
        check: RecipeCheck,
        /// Réglages du style qui ne vont pas à cette photo, laissés de côté.
        #[schemars(length(max = 64))]
        skipped: Vec<MessageKey>,
    }
    /// Garde la retouche d'une photo comme style. Ni le cadre ni les zones n'en font partie.
    PresetSaveRequest {
        /// Style personnel à remplacer. `null` : en créer un.
        preset_id: Option<Slug>,
        name: ShortName,
        description: BlurbText,
        adjustments: Box<Adjustments>,
    }
    PresetFavoriteRequest { preset_id: Slug, favorite: bool }
    PresetDeleteRequest { preset_id: Slug }
    PresetImportRequest {
        #[schemars(length(min = 1, max = 100))]
        grant_ids: Vec<GrantId>,
    }
    PresetImportResponse {
        #[schemars(length(max = 100))]
        items: Vec<PresetItem>,
        #[schemars(length(max = 100))]
        refused: Vec<JobReportItem>,
    }
    PresetExportRequest { preset_id: Slug, folder_grant_id: GrantId }
    PresetExportResponse {
        file_name: DisplayText,
        /// Le style se servait d'une table de couleurs importée : elle ne voyage pas avec lui.
        without_table: bool,
    }
    /// Reporte la retouche enregistrée d'une photo, ou un style, sur d'autres photos.
    RecipeSpreadRequest {
        source: SpreadSource,
        #[schemars(length(min = 1, max = 10_000))]
        asset_ids: Vec<AssetId>,
    }
    RecipeSpreadResponse {
        /// Pour revenir en arrière. `null` : rien n'a changé.
        change_id: Option<ChangeId>,
        changed: u32,
        /// Photos dont un réglage au moins a été ramené à sa borne.
        limited: u32,
        /// Réglages ramenés à leur borne, sur une photo au moins.
        #[schemars(length(max = 64))]
        reduced: Vec<MessageKey>,
        /// Photos laissées telles quelles : le mode Documentaire refuse cette retouche.
        refused: u32,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SpreadSource {
    Preset {
        preset_id: Slug,
        intensity: Unit,
    },
    Photo {
        asset_id: AssetId,
        /// Étape copiée. `null` : la retouche courante.
        revision_id: Option<RevisionId>,
        #[schemars(length(min = 1, max = 8))]
        parts: Vec<RecipePart>,
    },
    /// Réglages venus d'ailleurs, d'un serveur d'outils par exemple : contrôlés comme les autres.
    Settings {
        adjustments: Box<Adjustments>,
        #[schemars(length(min = 1, max = 8))]
        parts: Vec<RecipePart>,
    },
    /// Chaque photo reçoit ce que l'assistant propose pour elle.
    Suggestions {},
    /// Chaque photo se rapproche de celle-ci : même retouche, corrigée de l'écart mesuré.
    Match {
        asset_id: AssetId,
    },
}

contracts!(
    PresetListResponse,
    PresetApplyResponse,
    PresetFavoriteRequest,
    PresetDeleteRequest,
    PresetImportRequest,
    PresetImportResponse,
    PresetExportRequest,
    PresetExportResponse,
    RecipeSpreadResponse,
);

impl Contract for PresetApplyRequest {
    fn problems(&self) -> Vec<Problem> {
        self.adjustments.problems("/adjustments")
    }
}

impl Contract for PresetSaveRequest {
    fn problems(&self) -> Vec<Problem> {
        self.adjustments.problems("/adjustments")
    }
}

impl Contract for RecipeSpreadRequest {
    fn problems(&self) -> Vec<Problem> {
        let mut out = unique(&self.asset_ids, "/assetIds");
        if let SpreadSource::Settings { adjustments, .. } = &self.source {
            out.extend(adjustments.problems("/source/adjustments"));
        }
        out
    }
}

impl Contract for Preset {
    fn problems(&self) -> Vec<Problem> {
        let mut out = self.parameters.problems("/parameters");
        let params = serde_json::to_value(&self.parameters).unwrap_or_default();
        for (i, key) in self.intensity_interpolatable_keys.iter().enumerate() {
            if !params.get(&key.0).is_some_and(|v| v.is_number()) {
                let at = format!("/intensityInterpolatableKeys/{i}");
                out.push(Problem::new(at, "réglage absent ou non interpolable"));
            }
        }
        out
    }
}
