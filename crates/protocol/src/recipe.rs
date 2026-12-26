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
    /// Raison d'une étape. `variant` : première étape d'une variante, ou de ce qui suit le mode
    /// Documentaire, dont l'étape reste telle quelle dans l'historique.
    RecipeStepKind { Edit, Mode, Variant }
    /// Ce que l'utilisateur dit d'une photo : personne n'y est, les zones montrées couvrent
    /// tout le monde, ou rien, et l'avis de l'application revient.
    CoverageAnswer { Nobody, Zones, Forget }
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
        /// D'un point de `frame` vers le même point de la photo, tous deux en fractions :
        /// trois lignes de trois nombres, la dernière donnant le diviseur. Les zones sont
        /// attachées à la photo, l'écran les dessine sur `frame`.
        #[schemars(length(min = 9, max = 9))]
        to_photo: Vec<f64>,
        /// Un bord du cadre traverse une zone où quelqu'un a été vu.
        cuts_people: bool,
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
        /// Seulement les étapes qui ont un nom.
        #[serde(default)]
        named: bool,
    }
    /// Réglage modifié par une étape. `null` : neutre, ou valeur qui n'est pas un nombre.
    RecipeEdit { key: MessageKey, before: Option<f64>, after: Option<f64> }
    RecipeStep {
        revision_id: RevisionId,
        created_at: Timestamp,
        current: bool,
        kind: RecipeStepKind,
        /// Donné par l'utilisateur, avec `recipe.label`.
        name: Option<ShortName>,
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

    /// Tête montrée à la main : une ellipse, en fractions de la photo entière et redressée.
    HeadZone {
        #[schemars(range(min = 0.0, max = 1.0))]
        x: f64,
        #[schemars(range(min = 0.0, max = 1.0))]
        y: f64,
        /// Demi-largeur et demi-hauteur, en part du grand côté de la photo.
        #[schemars(range(min = 0.002, max = 1.0))]
        half_width: f64,
        #[schemars(range(min = 0.002, max = 1.0))]
        half_height: f64,
    }
    /// Carte de ce qui est protégé, une valeur de 0 à 255 par cellule, ligne par ligne.
    ZoneMap {
        #[schemars(range(min = 1, max = 512))]
        width: u32,
        #[schemars(range(min = 1, max = 512))]
        height: u32,
        /// En base 64.
        #[schemars(length(max = 349_528), regex(pattern = "^[A-Za-z0-9+/]*={0,2}$"))]
        cells: String,
    }
    CoverageZonesResponse {
        /// Zones trouvées ou confirmées. `null` : rien n'a été trouvé.
        map: Option<ZoneMap>,
        #[schemars(length(max = 100))]
        added: Vec<HeadZone>,
    }
    CoverageConfirmRequest {
        #[schemars(length(min = 1, max = 10_000))]
        asset_ids: Vec<AssetId>,
        answer: CoverageAnswer,
        /// Zones ajoutées à celles de l'application. Avec `zones`, et pour une seule photo.
        #[schemars(length(max = 100))]
        added: Vec<HeadZone>,
    }
    CoverageConfirmResponse {
        /// Premières photos seulement ; `count` est exact.
        #[schemars(length(max = 200))]
        items: Vec<CoverageItem>,
        count: u32,
        /// Photos laissées telles quelles : l'application y a vu quelqu'un, ou n'a aucune
        /// zone à confirmer. Elles se règlent une par une.
        skipped: u32,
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
    RecipeRestoreRequest, CoverageConfirmResponse, CoverageZonesResponse, ProfileListResponse, ProfileImportResponse,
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
        let mut out = unique(&self.asset_ids, "/assetIds");
        let alone = self.answer == CoverageAnswer::Zones && self.asset_ids.len() == 1;
        if !self.added.is_empty() && !alone {
            let m = "zones ajoutées sans confirmation d'une seule photo";
            out.push(Problem::new("/added", m));
        }
        out
    }
}

impl Contract for ProfileImportRequest {
    fn problems(&self) -> Vec<Problem> {
        unique(&self.grant_ids, "/grantIds")
    }
}
