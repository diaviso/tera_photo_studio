//! Légende d'une photo : ce que son auteur a écrit dans le fichier, en IPTC ou en XMP (doc 04).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::*;
use crate::decode::Contract;

/// Texte seulement. La position et l'historique de retouche n'en font jamais partie.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Legend {
    pub title: Option<DisplayText>,
    pub caption: Option<NoteText>,
    #[schemars(length(max = 8))]
    pub creators: Vec<DisplayText>,
    pub rights: Option<DisplayText>,
    #[schemars(length(max = 64))]
    pub keywords: Vec<ShortName>,
}

impl Legend {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

contracts! { Legend }
