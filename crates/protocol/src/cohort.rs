//! Scènes : photos prises ensemble, à accorder entre elles (doc 09).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::commands::{AssetSummary, unique};
use crate::common::{AssetId, CohortId, ProjectId};
use crate::decode::{Contract, Problem};

/// Photos d'une scène, au plus.
pub const MAX_MEMBERS: usize = 200;

dto! {
    /// Écart d'une photo avec la référence, d'après leurs mesures.
    CohortGap {
        /// En indices de lumination ; négatif : plus sombre.
        #[schemars(range(min = -20.0, max = 20.0))]
        exposure: f64,
        /// De -100, plus froide, à 100, plus chaude.
        #[schemars(range(min = -100.0, max = 100.0))]
        warmth: f64,
    }
    CohortMember {
        photo: AssetSummary,
        /// `null` si l'une des deux photos n'a pas été mesurée.
        gap: Option<CohortGap>,
    }
    Cohort {
        cohort_id: CohortId,
        /// Change dès que la composition ou la référence change.
        version: u32,
        reference_id: AssetId,
        /// Arrangée à la main : le calcul n'y touche plus.
        manual: bool,
        #[schemars(length(min = 2, max = MAX_MEMBERS))]
        members: Vec<CohortMember>,
    }
    CohortListRequest {
        project_id: Option<ProjectId>,
        #[schemars(range(max = 10_000_000))]
        offset: u32,
        #[schemars(range(min = 1, max = 5))]
        limit: u32,
    }
    CohortListResponse {
        #[schemars(length(max = 5))]
        items: Vec<Cohort>,
        /// Nombre de scènes.
        total: u32,
        /// Photos sans date de prise de vue : elles ne se regroupent pas toutes seules.
        undated: u32,
    }
    /// Met ces photos dans une scène à part.
    CohortSplitRequest {
        project_id: Option<ProjectId>,
        cohort_id: CohortId,
        expected_version: u32,
        #[schemars(length(min = 1, max = MAX_MEMBERS))]
        asset_ids: Vec<AssetId>,
    }
    CohortMergeRequest {
        project_id: Option<ProjectId>,
        cohort_id: CohortId,
        expected_version: u32,
        /// Scène qui rejoint la première.
        other_id: CohortId,
        other_version: u32,
    }
    CohortReferenceRequest {
        project_id: Option<ProjectId>,
        cohort_id: CohortId,
        expected_version: u32,
        asset_id: AssetId,
    }
}

contracts!(
    CohortListRequest,
    CohortListResponse,
    CohortMergeRequest,
    CohortReferenceRequest,
);

impl Contract for CohortSplitRequest {
    fn problems(&self) -> Vec<Problem> {
        unique(&self.asset_ids, "/assetIds")
    }
}
