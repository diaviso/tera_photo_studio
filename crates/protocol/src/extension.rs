//! Extensions `.teraplug` (doc 07) : des styles, des enchaînements, des tables de couleurs.
//! Jamais de programme, d'adresse, de clé ni de permission.

use std::collections::HashSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::*;
use crate::decode::{Contract, Problem};

/// Plus grand nombre de fichiers dans une extension, sans son manifeste.
pub const MAX_PARTS: usize = 100;

words! {
    ExtensionPartKind { Style, Workflow, Table }
}

dto! {
    /// Un fichier de l'extension, tel que son manifeste l'annonce.
    ExtensionPart {
        path: RelativePath,
        kind: ExtensionPartKind,
        sha256: Sha256Hex,
        #[schemars(range(min = 1, max = 33_554_432))]
        size_bytes: u64,
    }
    /// `manifest.json`, à la racine de l'archive. Un champ de plus, même « permissions », et le
    /// fichier est refusé.
    ExtensionManifest {
        schema_version: SchemaV1,
        extension_id: Slug,
        #[schemars(range(min = 1, max = 1_000_000))]
        version: u32,
        name: ShortName,
        /// Déclaré par l'auteur ; rien ne le prouve.
        author: ShortName,
        license: ShortName,
        description: BlurbText,
        #[schemars(range(min = 1))]
        compatible_app_version: u32,
        #[schemars(length(min = 1, max = 100))]
        parts: Vec<ExtensionPart>,
    }
    ExtensionInspectRequest { grant_id: GrantId }
    ExtensionReport {
        /// Empreinte du fichier entier : l'installation n'accepte que celui-là.
        sha256: Sha256Hex,
        manifest: ExtensionManifest,
        /// Version déjà installée.
        installed_version: Option<u32>,
    }
    ExtensionInstallRequest { grant_id: GrantId, sha256: Sha256Hex }
    Extension {
        extension_id: Slug,
        version: u32,
        name: ShortName,
        author: ShortName,
        license: ShortName,
        description: BlurbText,
        sha256: Sha256Hex,
        styles: u32,
        workflows: u32,
        tables: u32,
        disabled: bool,
        installed_at: Timestamp,
    }
    ExtensionListResponse {
        #[schemars(length(max = 100))]
        items: Vec<Extension>,
    }
    ExtensionDisableRequest { extension_id: Slug, disabled: bool }
    ExtensionRemoveRequest { extension_id: Slug }
}

contracts!(
    ExtensionInspectRequest,
    ExtensionReport,
    ExtensionInstallRequest,
    ExtensionListResponse,
    ExtensionDisableRequest,
    ExtensionRemoveRequest,
);

impl Contract for ExtensionManifest {
    fn problems(&self) -> Vec<Problem> {
        let mut seen = HashSet::new();
        let twice = |p: &&ExtensionPart| !seen.insert(p.path.as_str().to_ascii_lowercase());
        if self
            .parts
            .iter()
            .any(|p| p.path.as_str() == "manifest.json")
        {
            return vec![Problem::new("/parts", "le manifeste ne se cite pas")];
        }
        if self.parts.iter().filter(twice).count() > 0 {
            return vec![Problem::new("/parts", "fichier cité deux fois")];
        }
        Vec::new()
    }
}
