//! Épreuve à l'écran et profils d'écran ou d'imprimante importés (doc 10).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::commands::unique;
use crate::common::*;
use crate::decode::{Contract, Problem};

words! {
    /// Ce que devient une couleur que l'appareil ne sait pas rendre.
    ProofIntent {
        /// Les autres couleurs ne bougent pas ; elle prend la plus proche.
        Relative,
        /// Toutes se resserrent un peu, si le profil le prévoit.
        Perceptual,
    }
    DeviceKind { Screen, Printer }
    DeviceInks { Rgb, Cmyk }
}

/// Montre la photo comme la rendrait un autre espace de couleur. Une estimation : l'écran
/// n'est pas étalonné, ni le papier ni l'encre ne sont imités.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Proof {
    pub color: OutputColor,
    /// Sans effet pour les quatre espaces de l'application, qui coupent ce qui dépasse.
    pub intent: ProofIntent,
    /// Peint en magenta les couleurs perdues.
    pub alert: bool,
}

dto! {
    IccProfile {
        profile_id: ColorProfileId,
        name: ShortName,
        device: DeviceKind,
        inks: DeviceInks,
        imported_at: Timestamp,
    }
    IccListResponse { #[schemars(length(max = 500))] items: Vec<IccProfile> }
    IccImportRequest {
        #[schemars(length(min = 1, max = 20))]
        grant_ids: Vec<GrantId>,
    }
    IccImportResponse {
        /// Profils ajoutés par cette demande.
        #[schemars(length(max = 20))]
        items: Vec<IccProfile>,
        #[schemars(length(max = 20))]
        refused: Vec<crate::commands::JobReportItem>,
    }
    IccRemoveRequest { profile_id: ColorProfileId }
}

contracts! { IccListResponse, IccImportResponse, IccRemoveRequest }

impl Contract for IccImportRequest {
    fn problems(&self) -> Vec<Problem> {
        unique(&self.grant_ids, "/grantIds")
    }
}
