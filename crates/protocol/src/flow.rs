//! Enchaînements à l'écran : la galerie, l'essai sans rien lancer, les fichiers
//! `.teraflow`. Le graphe lui-même est décrit dans [`crate::workflow`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::commands::{JobReportItem, unique};
use crate::common::*;
use crate::decode::{Contract, Problem};
use crate::recipe::RecipeCheck;
use crate::workflow::{GraphFault, MAX_NODES, MetricName, NodeId, Workflow};

words! {
    StepState {
        /// L'étape agira.
        Runs,
        /// Une condition ne l'active pas sur cette photo.
        Skipped,
        /// Elle demande un modèle absent, ou la photo n'y a pas droit.
        Unavailable,
        /// Elle attend l'avis de l'utilisateur, si le contrôle a un doute.
        MayWait,
    }
}

dto! {
    /// Fichier `.teraflow`. Des étapes connues, jamais du code ni une adresse.
    WorkflowFile {
        schema_version: SchemaV1,
        name: DisplayText,
        description: BlurbText,
        #[schemars(range(min = 1))]
        compatible_app_version: u32,
        workflow: Workflow,
    }
    WorkflowEntry {
        workflow: Workflow,
        name: DisplayText,
        description: BlurbText,
        /// Livré avec l'application : il se copie, il ne se change pas.
        shipped: bool,
        /// Commande rapide, sans sa barre.
        command: Option<Slug>,
    }
    WorkflowListResponse {
        #[schemars(length(max = 300))]
        items: Vec<WorkflowEntry>,
    }
    /// Contrôle un brouillon. Un graphe fautif est ici une réponse, pas une erreur.
    WorkflowValidateRequest { workflow: Workflow }
    GraphIssue {
        fault: GraphFault,
        node: Option<NodeId>,
        #[schemars(range(max = 399))]
        edge: Option<u32>,
        /// Entrée concernée.
        port: Option<Slug>,
    }
    WorkflowValidateResponse {
        #[schemars(length(max = 100))]
        issues: Vec<GraphIssue>,
        /// Ordre d'exécution ; vide si le graphe est refusé.
        #[schemars(length(max = MAX_NODES))]
        order: Vec<NodeId>,
    }
    /// Dit ce que ferait l'enchaînement sur ces photos. Rien n'est lancé ni envoyé.
    WorkflowSimulateRequest {
        workflow: Workflow,
        #[schemars(length(min = 1, max = 50))]
        asset_ids: Vec<AssetId>,
    }
    SimulatedStep {
        node: NodeId,
        state: StepState,
        reason: Option<MessageKey>,
        /// Mesure lue par une condition ; `null` : inconnue.
        metric: Option<MetricName>,
        value: Option<f64>,
    }
    SimulatedPhoto {
        asset_id: AssetId,
        #[schemars(length(max = MAX_NODES))]
        steps: Vec<SimulatedStep>,
        /// Retouche obtenue, une fois passée par la protection.
        check: RecipeCheck,
        size: Option<PixelSize>,
        /// Renseigné si la photo ne peut pas passer.
        refused: Option<MessageKey>,
    }
    WorkflowSimulateResponse {
        #[schemars(length(max = 50))]
        photos: Vec<SimulatedPhoto>,
        /// Place de travail nécessaire au plus fort.
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        disk_bytes: u64,
        /// D'après les agrandissements déjà mesurés sur cet ordinateur.
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        duration_ms: Option<u64>,
    }
    WorkflowSaveRequest {
        name: ShortName,
        description: BlurbText,
        /// Un identifiant déjà connu crée une version de plus. Les anciennes restent.
        workflow: Workflow,
    }
    WorkflowSaveResponse { workflow_id: Slug, version: u32 }
    WorkflowDeleteRequest { workflow_id: Slug }
    WorkflowImportRequest {
        #[schemars(length(min = 1, max = 100))]
        grant_ids: Vec<GrantId>,
    }
    WorkflowImportResponse {
        #[schemars(length(max = 100))]
        added: Vec<Slug>,
        #[schemars(length(max = 100))]
        refused: Vec<JobReportItem>,
    }
    WorkflowExportRequest { workflow_id: Slug, folder_grant_id: GrantId }
    WorkflowExportResponse { file_name: DisplayText }
}

contracts!(
    WorkflowListResponse,
    WorkflowValidateRequest,
    WorkflowValidateResponse,
    WorkflowSimulateResponse,
    WorkflowSaveResponse,
    WorkflowDeleteRequest,
    WorkflowImportRequest,
    WorkflowImportResponse,
    WorkflowExportRequest,
    WorkflowExportResponse,
);

fn inside(w: &Workflow) -> Vec<Problem> {
    let place = |p: Problem| Problem::new(format!("/workflow{}", p.at), p.message);
    w.problems().into_iter().map(place).collect()
}

impl Contract for WorkflowFile {
    fn problems(&self) -> Vec<Problem> {
        inside(&self.workflow)
    }
}

impl Contract for WorkflowSaveRequest {
    fn problems(&self) -> Vec<Problem> {
        inside(&self.workflow)
    }
}

impl Contract for WorkflowSimulateRequest {
    fn problems(&self) -> Vec<Problem> {
        let mut out = inside(&self.workflow);
        out.extend(unique(&self.asset_ids, "/assetIds"));
        out
    }
}
