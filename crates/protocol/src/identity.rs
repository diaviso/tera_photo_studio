//! Protection des personnes : mode, décision, contrôle et avis de l'utilisateur (docs 05
//! et 19).
//!
//! Le cœur décide ; l'interface ne fait que montrer ce qu'il a décidé, et pourquoi. Aucune
//! demande ne porte de confirmation : quand il en faut une, le cœur la pose lui-même.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::adjustments::CropRect;
use crate::common::*;
use crate::decode::Contract;
use crate::recipe::{RecipeChange, RecipeState};

words! {
    /// `use_conservative` : appliqué, mais plus doucement que demandé.
    PolicyAction { Allow, Deny, RequireReview, UseConservative }
    /// Pixels protégés : toute la photo, les personnes délimitées par un masque vérifié, ou
    /// aucun parce que l'utilisateur a confirmé qu'il n'y a personne.
    ProtectedZone { Whole, People, Nobody }
    ReviewDecision { Accept, Refuse }
}

dto! {
    PolicyDecision {
        action: PolicyAction,
        #[schemars(length(max = 32))]
        reason_keys: Vec<MessageKey>,
    }

    /// Seule commande qui change le mode d'une retouche ; `variant.select` rend à une variante
    /// celui qu'elle avait, avec la même confirmation. Un mode moins protecteur demande une
    /// confirmation, dans une boîte affichée par le cœur.
    IdentitySetModeRequest {
        asset_id: AssetId,
        mode: IdentityMode,
        expected_revision_id: RevisionId,
    }
    IdentitySetModeResponse {
        /// Faux si l'utilisateur a refusé : rien n'a changé.
        applied: bool,
        state: RecipeState,
        /// Réglages ramenés aux bornes du nouveau mode.
        #[schemars(length(max = 64))]
        changes: Vec<RecipeChange>,
    }

    GuardGetRequest { artifact_id: ArtifactId }
    /// Écart avec la même photo sans ses retouches locales, et ce qui passe sans avis.
    GuardMeasure {
        key: MessageKey,
        value: f64,
        min: f64,
        max: f64,
        /// Endroit le plus touché, en parts de la photo cadrée. Absent d'un rapport de
        /// provenance : il dirait où est une personne.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<CropRect>,
    }
    /// Avis de l'utilisateur sur ce résultat exact.
    GuardReview { decision: ReviewDecision, reviewed_at: Timestamp }
    GuardReport {
        guard_id: GuardId,
        artifact_id: ArtifactId,
        /// Empreinte de l'image contrôlée : tout avis porte sur elle.
        artifact_sha256: Sha256Hex,
        policy_version: Slug,
        identity_mode: IdentityMode,
        coverage: CoverageState,
        zone: ProtectedZone,
        /// Carte des personnes telle que le détecteur l'a rendue, si elle a servi.
        mask_sha256: Option<Sha256Hex>,
        /// Aucune IA n'a touché l'image. Sinon, elle n'a touché que ce qui entoure les personnes
        /// (ADR-06 et ADR-12).
        classic_only: bool,
        verdict: GuardVerdict,
        action: PolicyAction,
        #[schemars(length(max = 32))]
        reason_keys: Vec<MessageKey>,
        /// Vide si rien n'était à mesurer.
        #[schemars(length(max = 16))]
        measures: Vec<GuardMeasure>,
        review: Option<GuardReview>,
        /// Ce qui empêche d'exporter ce résultat aujourd'hui. `null` : il peut l'être.
        blocked_key: Option<MessageKey>,
        checked_at: Timestamp,
    }
    /// Accepter demande une confirmation, dans une boîte affichée par le cœur. Un résultat
    /// rejeté ne se rattrape pas.
    GuardReviewRequest {
        guard_id: GuardId,
        /// Empreinte du résultat montré à l'utilisateur.
        artifact_sha256: Sha256Hex,
        decision: ReviewDecision,
    }
    GuardReviewResponse {
        /// Faux si l'utilisateur n'a pas confirmé : rien n'a changé.
        applied: bool,
        report: GuardReport,
    }
}

contracts! {
    IdentitySetModeRequest, IdentitySetModeResponse, GuardGetRequest, GuardReport,
    GuardReviewRequest, GuardReviewResponse,
}
