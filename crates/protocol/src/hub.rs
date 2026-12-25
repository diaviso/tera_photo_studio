//! Modèles d'IA : catalogue signé, installation, import (docs 06 et 11, ADR-18).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::*;
use crate::decode::{Contract, Problem};
use crate::model::*;

words! {
    /// Où en est un modèle (doc 06).
    ModelState {
        NotInstalled,
        /// Attend son tour.
        Queued,
        Downloading,
        /// Coupure ou pause : ce qui est déjà reçu est gardé.
        Paused,
        /// Taille, empreinte et contenu.
        Verifying,
        /// Fichier complet et conforme, pas encore essayé.
        Staged,
        SelfTesting,
        Ready,
        Failed,
        /// Essai manqué : gardé à part, jamais utilisé.
        Quarantined,
        /// Cet ordinateur ne peut pas s'en servir.
        Incompatible,
        /// Retiré du catalogue ou refusé par ses droits.
        Blocked,
    }

    ModelSource { Catalog, Import }

    /// Étiquette de droits (ADR-11).
    LicenseLabel {
        /// Usage commercial permis.
        Free,
        NonCommercial,
        Uncertain,
    }
}

/// Une version précise d'un modèle.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelRef {
    pub model_id: Slug,
    pub release: ModelRelease,
}

/// Événement `model.state`. Des octets comptés, jamais un pourcentage estimé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelStateChanged {
    pub model: ModelRef,
    /// `null` hors installation.
    pub task_id: Option<ModelTaskId>,
    pub state: ModelState,
    #[schemars(range(max = MAX_SAFE_INTEGER))]
    pub bytes_done: u64,
    #[schemars(range(max = MAX_SAFE_INTEGER))]
    pub bytes_total: u64,
    pub error_key: Option<MessageKey>,
}

dto! {
    LocalText { fr: DisplayText, en: DisplayText }

    /// Texte de licence ou d'attribution, à montrer en entier.
    LicenseText { id: Slug, title: DisplayText, body: LongText }

    CatalogModel {
        manifest: ModelManifest,
        name: LocalText,
        summary: LocalText,
        #[schemars(length(max = 16))]
        credits: Vec<DisplayText>,
        /// Textes de licence de ce modèle.
        #[schemars(length(min = 1, max = 8))]
        texts: Vec<Slug>,
    }

    /// Catalogue signé par l'éditeur de l'application.
    ModelCatalog {
        schema_version: SchemaV1,
        /// Augmente à chaque publication : un catalogue plus ancien est refusé.
        #[schemars(range(min = 1))]
        sequence: u32,
        issued_at: Timestamp,
        #[schemars(length(max = 100))]
        texts: Vec<LicenseText>,
        #[schemars(length(max = 200))]
        models: Vec<CatalogModel>,
    }

    ModelTask {
        task_id: ModelTaskId,
        model: ModelRef,
        state: ModelState,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        bytes_done: u64,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        bytes_total: u64,
        /// Pourquoi il s'est arrêté.
        error_key: Option<MessageKey>,
        updated_at: Timestamp,
    }

    ModelView {
        model: ModelRef,
        source: ModelSource,
        name: LocalText,
        summary: LocalText,
        kind: ModelKind,
        /// C ou D (doc 19) ; `null` pour une analyse. Un fichier importé est toujours D.
        operation_class: Option<OperationClass>,
        #[schemars(length(max = 8))]
        scales: Vec<u32>,
        publisher: DisplayText,
        license_label: LicenseLabel,
        /// `null` pour un fichier importé : l'application ne connaît pas ses droits.
        licenses: Option<ModelLicenses>,
        #[schemars(length(max = 16))]
        credits: Vec<DisplayText>,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        size_bytes: u64,
        state: ModelState,
        reason_key: Option<MessageKey>,
        /// Version dont les travaux se servent.
        active: bool,
        /// Un travail s'en sert en ce moment.
        in_use: bool,
        installed_at: Option<Timestamp>,
        task: Option<ModelTask>,
    }

    ModelCatalogResponse {
        /// Faux : le catalogue manque ou a été refusé, et `reasonKey` dit pourquoi.
        available: bool,
        reason_key: Option<MessageKey>,
        sequence: Option<u32>,
        issued_at: Option<Timestamp>,
        #[schemars(length(max = 200))]
        items: Vec<ModelView>,
    }

    ModelInstalledResponse {
        #[schemars(length(max = 500))]
        items: Vec<ModelView>,
        /// Place prise sur le disque.
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        bytes: u64,
    }

    /// Tout ce qu'il faut lire avant d'installer. Rien n'est encore demandé à Internet.
    ModelPlan {
        model: ModelView,
        /// Site contacté.
        host: DisplayText,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        download_bytes: u64,
        /// Place à garder libre pendant l'installation.
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        required_bytes: u64,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        free_bytes: u64,
        #[schemars(length(max = 8))]
        texts: Vec<LicenseText>,
        /// Ce qui empêche l'installation.
        #[schemars(length(max = 16))]
        blockers: Vec<MessageKey>,
        plan_hash: Sha256Hex,
    }

    ModelInstallRequest { model: ModelRef, plan_hash: Sha256Hex }
    ModelImportRequest { grant_id: GrantId }
    ModelTaskRequest { task_id: ModelTaskId }

    /// `accepted` est faux si l'utilisateur a refusé dans la boîte de Windows.
    ModelInstallResponse { accepted: bool, task: Option<ModelTask> }

    ModelSelfTestResponse {
        passed: bool,
        reason_key: Option<MessageKey>,
        /// Durée d'un passage sur un petit carré, au processeur.
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        elapsed_us: u64,
        model: ModelView,
    }
}

impl ModelTask {
    pub fn problems(&self, at: &str) -> Vec<Problem> {
        if self.bytes_done > self.bytes_total {
            vec![Problem::new(format!("{at}/bytesDone"), "dépasse le total")]
        } else {
            Vec::new()
        }
    }
}

fn accepted(r: &ModelInstallResponse) -> Vec<Problem> {
    if r.accepted == r.task.is_some() {
        Vec::new()
    } else {
        let m = "une demande acceptée a une tâche, une demande refusée n'en a pas";
        vec![Problem::new("/task", m)]
    }
}

impl Contract for ModelRef {}
impl Contract for ModelPlan {}
impl Contract for ModelInstalledResponse {}
impl Contract for ModelInstallRequest {}
impl Contract for ModelImportRequest {}
impl Contract for ModelTaskRequest {}

impl Contract for ModelTask {
    fn problems(&self) -> Vec<Problem> {
        self.problems("")
    }
}

impl Contract for ModelInstallResponse {
    fn problems(&self) -> Vec<Problem> {
        let mut out = accepted(self);
        if let Some(task) = &self.task {
            out.extend(task.problems("/task"));
        }
        out
    }
}

impl Contract for ModelCatalogResponse {
    fn problems(&self) -> Vec<Problem> {
        if self.available == self.reason_key.is_none() {
            Vec::new()
        } else {
            let m = "un catalogue absent dit pourquoi, et lui seul";
            vec![Problem::new("/reasonKey", m)]
        }
    }
}

impl Contract for ModelSelfTestResponse {
    fn problems(&self) -> Vec<Problem> {
        if self.passed == self.reason_key.is_none() {
            Vec::new()
        } else {
            let m = "un essai manqué dit pourquoi, et lui seul";
            vec![Problem::new("/reasonKey", m)]
        }
    }
}

impl Contract for ModelCatalog {
    fn problems(&self) -> Vec<Problem> {
        let mut out = Vec::new();
        let mut names = std::collections::HashSet::new();
        for (i, m) in self.models.iter().enumerate() {
            let at = format!("/models/{i}");
            let known = m.manifest.problems().into_iter();
            out.extend(known.map(|p| Problem::new(format!("{at}/manifest{}", p.at), p.message)));
            // Windows ne distingue pas les majuscules dans un nom de dossier.
            let release = m.manifest.release.0.to_ascii_lowercase();
            if !names.insert((&m.manifest.model_id, release)) {
                out.push(Problem::new(
                    format!("{at}/manifest"),
                    "version citée deux fois",
                ));
            }
            for text in &m.texts {
                if !self.texts.iter().any(|t| t.id == *text) {
                    out.push(Problem::new(
                        format!("{at}/texts"),
                        "texte absent du catalogue",
                    ));
                }
            }
        }
        out
    }
}
