//! Assistant (doc 09) : ce qu'une photo gagnerait à changer, et pourquoi.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::adjustments::Adjustments;
use crate::common::AssetId;
use crate::decode::{Contract, Problem};

words! {
    /// Ce que l'assistant a vu.
    SuggestionKind {
        Dark, Pale, Burnt, Blocked, Flat, Tinted, Noisy, Soft, Blurry, Small,
    }
    /// `measured` : compté dans l'image. `estimated` : déduit, à vérifier de ses yeux.
    Certainty { Measured, Estimated }
}

dto! {
    RecipeSuggestRequest {
        asset_id: AssetId,
        /// Réglages en cours : ce qui est déjà choisi n'est pas proposé.
        adjustments: Box<Adjustments>,
    }
    Suggestion {
        kind: SuggestionKind,
        certainty: Certainty,
        /// Réglages proposés. Vides : un simple avertissement.
        adjustments: Box<Adjustments>,
    }
    RecipeSuggestResponse {
        /// Faux tant que la photo n'a pas été mesurée.
        measured: bool,
        #[schemars(length(max = 16))]
        items: Vec<Suggestion>,
    }
}

contracts!(RecipeSuggestResponse);

impl Contract for RecipeSuggestRequest {
    fn problems(&self) -> Vec<Problem> {
        self.adjustments.problems("/adjustments")
    }
}
