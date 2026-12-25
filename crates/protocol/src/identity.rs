//! Protection des personnes : décision de la politique (doc 05 et doc 19).
//!
//! Le cœur décide ; l'interface ne fait que montrer ce qu'il a décidé, et pourquoi.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::MessageKey;

words! {
    /// `use_conservative` : appliqué, mais plus doucement que demandé.
    PolicyAction { Allow, Deny, RequireReview, UseConservative }
    /// Pixels protégés : toute la photo, les personnes délimitées par un masque vérifié, ou
    /// aucun parce que l'utilisateur a confirmé qu'il n'y a personne.
    ProtectedZone { Whole, People, Nobody }
}

dto! {
    PolicyDecision {
        action: PolicyAction,
        #[schemars(length(max = 32))]
        reason_keys: Vec<MessageKey>,
    }
}
