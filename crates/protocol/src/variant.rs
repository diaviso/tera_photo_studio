//! Variantes d'une photo et étapes nommées (F24, docs 08 et 11).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::*;
use crate::decode::Contract;
use crate::recipe::{RecipeChange, RecipeState};

/// Variantes d'une photo, au plus.
pub const MAX_VARIANTS: u32 = 20;

dto! {
    /// Une retouche du même original. Elle garde son mode de protection et son historique ;
    /// les zones protégées et les confirmations sont celles de la photo.
    Variant {
        variant_id: VariantId,
        /// `null` : la retouche d'origine, que l'écran nomme dans sa langue.
        name: Option<ShortName>,
        created_at: Timestamp,
        /// Celle que l'on voit, que l'on exporte et que les lots prennent.
        open: bool,
        identity_mode: IdentityMode,
    }
    VariantListRequest { asset_id: AssetId }
    /// Vide : la photo n'a qu'une retouche.
    VariantListResponse { #[schemars(length(max = 100))] items: Vec<Variant> }
    /// Commence une variante avec la retouche courante, et l'ouvre.
    VariantCreateRequest {
        asset_id: AssetId,
        name: ShortName,
        expected_revision_id: RevisionId,
    }
    /// Ouvre une variante, dans son mode. Un mode moins protecteur que celui de la retouche
    /// que l'on quitte demande la même confirmation que `identity.setMode`.
    VariantSelectRequest {
        asset_id: AssetId,
        variant_id: VariantId,
        expected_revision_id: RevisionId,
    }
    VariantChangeResponse {
        /// Faux si l'utilisateur a refusé : rien n'a changé.
        applied: bool,
        state: RecipeState,
        /// Réglages ramenés aux bornes d'aujourd'hui.
        #[schemars(length(max = 64))]
        changes: Vec<RecipeChange>,
    }
    VariantRenameRequest { asset_id: AssetId, variant_id: VariantId, name: ShortName }
    /// La variante ouverte ne se supprime pas. Une suppression s'annule par `library.undo`.
    VariantRemoveRequest { asset_id: AssetId, variant_id: VariantId }
    /// Donne un nom à une étape de l'historique ; `null` le retire.
    RecipeLabelRequest {
        asset_id: AssetId,
        revision_id: RevisionId,
        name: Option<ShortName>,
    }
}

contracts! {
    VariantListRequest, VariantListResponse, VariantCreateRequest, VariantSelectRequest,
    VariantChangeResponse, VariantRenameRequest, VariantRemoveRequest, RecipeLabelRequest,
}
