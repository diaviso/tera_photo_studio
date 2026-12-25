//! Recette d'une photo : bornes, contrôle, historique, présence de personnes,
//! profils de couleur importés (P3).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::adjustments::{Adjustments, CropRect, Kelvin, Percent};
use crate::commands::{CoverageItem, JobReportItem, RecipeSnapshot, unique};
use crate::common::*;
use crate::decode::{Contract, Problem};
use crate::identity::{PolicyDecision, ProtectedZone};

words! {
    /// Raison d'une étape. `variant` : née en quittant le mode Documentaire, dont l'étape
    /// reste telle quelle dans l'historique.
    RecipeStepKind { Edit, Mode, Variant }
}

dto! {
    /// Domaine permis à un réglage. Deux zéros : réglage indisponible.
    RecipeLimit { key: MessageKey, min: f64, max: f64 }
    RecipeLimits {
        identity_mode: IdentityMode,
        coverage: CoverageState,
        /// Vrai si l'utilisateur a confirmé qu'il n'y a personne sur la photo.
        nobody: bool,
        zone: ProtectedZone,
        /// Réglages bornés (doc 19). Les autres gardent tout leur domaine.
        #[schemars(length(max = 64))]
        limits: Vec<RecipeLimit>,
        /// Bornes plus serrées qui restent celles des personnes, quand un masque les délimite.
        #[schemars(length(max = 64))]
        people: Vec<RecipeLimit>,
    }
    RecipeGetRequest { asset_id: AssetId }
    RecipeState {
        snapshot: RecipeSnapshot,
        check: RecipeCheck,
        limits: RecipeLimits,
        /// Lumière notée par l'appareil, en kelvins ; fichiers RAW seulement.
        #[schemars(range(min = 1000.0, max = 40_000.0))]
        shot_kelvin: Option<f64>,
    }
    RecipeValidateRequest { asset_id: AssetId, adjustments: Adjustments }
    /// Réglage ramené à la borne permise.
    RecipeChange { key: MessageKey, asked: f64, kept: f64 }
    /// Recette telle qu'elle peut être appliquée. Rien n'est réduit en silence.
    RecipeCheck {
        decision: PolicyDecision,
        adjustments: Adjustments,
        #[schemars(length(max = 64))]
        changes: Vec<RecipeChange>,
        /// Taille de la photo retouchée.
        size: PixelSize,
        /// Taille de la photo tournée, avant recadrage.
        frame: PixelSize,
        /// Cadre retenu, en fractions de `frame`.
        crop: CropRect,
    }
    /// Endroit de l'image montrée que l'utilisateur désigne.
    PointedAt {
        /// En fractions de l'image montrée.
        x: Unit,
        y: Unit,
        /// Rayon regardé, en fraction du grand côté.
        #[schemars(range(min = 0.0, max = 0.1))]
        radius: f64,
        /// L'image montrée est toute la photo tournée, sans recadrage.
        uncropped: bool,
    }
    /// Règle la balance des blancs pour que cet endroit devienne gris.
    RecipePickWhiteRequest { asset_id: AssetId, adjustments: Adjustments, point: PointedAt }
    RecipePickWhiteResponse {
        /// Fichiers RAW : lumière à choisir. Sinon `null`.
        temperature_kelvin: Option<Kelvin>,
        /// Photos déjà développées : écart de température. Sinon `null`.
        temperature_shift: Option<Percent>,
        tint: Percent,
        /// Faux si les réglages ne vont pas assez loin pour rendre l'endroit tout à fait gris.
        complete: bool,
    }
    RecipeHistoryRequest {
        asset_id: AssetId,
        cursor: Option<Cursor>,
        #[schemars(range(min = 1, max = 100))]
        limit: u32,
    }
    /// Réglage modifié par une étape. `null` : neutre, ou valeur qui n'est pas un nombre.
    RecipeEdit { key: MessageKey, before: Option<f64>, after: Option<f64> }
    RecipeStep {
        revision_id: RevisionId,
        created_at: Timestamp,
        current: bool,
        kind: RecipeStepKind,
        identity_mode: IdentityMode,
        #[schemars(length(max = 12))]
        edits: Vec<RecipeEdit>,
        /// Nombre exact de réglages modifiés.
        edit_count: u32,
    }
    RecipeHistoryResponse {
        #[schemars(length(max = 100))]
        items: Vec<RecipeStep>,
        next_cursor: Option<Cursor>,
    }
    RecipeRestoreRequest {
        asset_id: AssetId,
        revision_id: RevisionId,
        expected_revision_id: RevisionId,
    }

    /// `nobody` : l'utilisateur confirme qu'aucune personne n'est sur ces photos.
    CoverageConfirmRequest {
        #[schemars(length(min = 1, max = 10_000))]
        asset_ids: Vec<AssetId>,
        nobody: bool,
    }
    CoverageConfirmResponse {
        /// Premières photos seulement ; `count` est exact.
        #[schemars(length(max = 200))]
        items: Vec<CoverageItem>,
        count: u32,
        /// Photos dont la retouche a dû être ramenée aux bornes.
        limited: u32,
        /// Réglages ramenés, quand la demande ne porte que sur une photo.
        #[schemars(length(max = 64))]
        changes: Vec<RecipeChange>,
    }

    /// Table de couleurs importée (`.cube`).
    Profile {
        profile_id: ColorProfileId,
        name: ShortName,
        /// Écart moyen sur des teintes de peau de référence, en ΔE (OKLab × 100).
        #[schemars(range(min = 0.0, max = 1000.0))]
        skin_shift: f64,
        imported_at: Timestamp,
    }
    ProfileListResponse { #[schemars(length(max = 500))] items: Vec<Profile> }
    ProfileImportRequest {
        #[schemars(length(min = 1, max = 100))]
        grant_ids: Vec<GrantId>,
    }
    ProfileImportResponse {
        #[schemars(length(max = 100))]
        items: Vec<Profile>,
        #[schemars(length(max = 100))]
        refused: Vec<JobReportItem>,
    }
    ProfileRemoveRequest { profile_id: ColorProfileId }
}

contracts! {
    RecipeGetRequest, RecipeState, RecipeCheck, RecipePickWhiteResponse,
    RecipeHistoryRequest, RecipeHistoryResponse,
    RecipeRestoreRequest, CoverageConfirmResponse, ProfileListResponse, ProfileImportResponse,
    ProfileRemoveRequest,
}

impl Contract for RecipeValidateRequest {
    fn problems(&self) -> Vec<Problem> {
        self.adjustments.problems("/adjustments")
    }
}

impl Contract for RecipePickWhiteRequest {
    fn problems(&self) -> Vec<Problem> {
        self.adjustments.problems("/adjustments")
    }
}

impl Contract for CoverageConfirmRequest {
    fn problems(&self) -> Vec<Problem> {
        unique(&self.asset_ids, "/assetIds")
    }
}

impl Contract for ProfileImportRequest {
    fn problems(&self) -> Vec<Problem> {
        unique(&self.grant_ids, "/grantIds")
    }
}
