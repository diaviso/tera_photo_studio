//! Fichier `.terapreset` (doc 10).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::adjustments::Adjustments;
use crate::common::{DisplayText, Inherit, SchemaV1, Slug, Timestamp};
use crate::decode::{Contract, Problem};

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
    pub description: DisplayText,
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
