//! Restauration, mises à jour et diagnostic (docs 08, 11 et 15, ADR-22).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::*;
use crate::decode::{Contract, Problem};
use crate::hub::LocalText;

dto! {
    /// Une copie de la liste, ou le dossier d'une copie choisi par l'utilisateur. Une boîte de
    /// Windows demande l'accord.
    BackupRestoreRequest { backup_id: Option<BackupId>, grant_id: Option<GrantId> }
    /// `true` : la copie est prête et prendra la place du catalogue à la prochaine ouverture du
    /// cœur.
    BackupRestoreResponse { accepted: bool }

    /// Ce que l'éditeur signe pour chaque version. Jamais cru sans sa signature.
    UpdateManifest {
        schema_version: SchemaV1,
        /// Croît à chaque publication : une annonce plus ancienne ne se rejoue pas.
        #[schemars(range(min = 1))]
        sequence: u32,
        version: AppVersion,
        /// Version du catalogue que cette application sait ouvrir.
        #[schemars(range(min = 1))]
        db_schema: u32,
        published_at: Timestamp,
        /// À côté de l'annonce, sur le disque comme sur le site.
        file_name: PlainFile,
        #[schemars(range(min = 1, max = 1_073_741_824))]
        size_bytes: u64,
        sha256: Sha256Hex,
        notes: LocalText,
    }

    /// Une version que l'on peut installer.
    UpdateOffer {
        version: AppVersion,
        published_at: Timestamp,
        #[schemars(range(min = 1, max = 1_073_741_824))]
        size_bytes: u64,
        notes: LocalText,
    }
    UpdaterStatus {
        version: AppVersion,
        /// L'application a de quoi vérifier une mise à jour. Faux : aucune n'est acceptée.
        ready: bool,
        /// Une adresse a été fixée à la construction. Faux : seul un fichier signé peut servir.
        online: bool,
        /// Trouvée par la dernière vérification.
        found: Option<UpdateOffer>,
        /// Version d'avant, dont l'installateur a été gardé.
        previous: Option<UpdateOffer>,
        /// L'installateur de la version en service est gardé : on pourra y revenir.
        kept: bool,
    }
    /// Une annonce signée choisie par l'utilisateur ; `null` : l'adresse de l'éditeur. C'est la
    /// seule demande de cette application qui se connecte pour une mise à jour.
    UpdaterCheckRequest { grant_id: Option<GrantId> }
    /// La version trouvée, ou la précédente. Une boîte de Windows demande l'accord.
    UpdaterInstallRequest { version: AppVersion }
    /// `true` : l'installateur est lancé et l'application va se fermer.
    UpdaterInstallResponse { started: bool }

    /// `null` : texte à relire. Un dossier : enregistre exactement le dernier texte relu.
    DiagnosticsExportRequest { grant_id: Option<GrantId> }
    DiagnosticsExportResponse {
        #[schemars(length(max = 100_000))]
        text: String,
        file_name: Option<DisplayText>,
    }
}

contracts! {
    BackupRestoreResponse, UpdateManifest, UpdaterStatus, UpdaterCheckRequest,
    UpdaterInstallRequest, UpdaterInstallResponse, DiagnosticsExportRequest,
    DiagnosticsExportResponse,
}

impl Contract for BackupRestoreRequest {
    fn problems(&self) -> Vec<Problem> {
        if self.backup_id.is_some() == self.grant_id.is_some() {
            let m = "une copie de la liste ou un dossier choisi, pas les deux";
            return vec![Problem::new("/backupId", m)];
        }
        Vec::new()
    }
}
