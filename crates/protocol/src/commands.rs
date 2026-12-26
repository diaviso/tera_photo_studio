//! Commandes de la fenêtre vers le cœur : import, agrandissement, export (P1).
//! La photothèque est dans [`crate::library`], les réglages dans [`crate::settings`].
//!
//! Les autres commandes du doc 11 sont dans [`crate::catalog`] : leur contrat
//! s'écrit au début de la phase qui les livre. Une commande non définie est
//! refusée.

use schemars::{JsonSchema, SchemaGenerator};
use serde::{Deserialize, Serialize};

use crate::adjustments::Adjustments;
use crate::care::*;
use crate::cohort::*;
use crate::common::*;
use crate::decode::{Contract, ContractError, Problem, decode};
use crate::extension::*;
use crate::flow::*;
use crate::hub::*;
use crate::identity::*;
use crate::legend::*;
use crate::library::*;
use crate::marks::*;
use crate::mcp::*;
use crate::preset::*;
use crate::proof::*;
use crate::provenance::*;
use crate::recipe::*;
use crate::services::*;
use crate::settings::*;
use crate::suggest::*;
use crate::variant::*;
use crate::workflow::WorkflowRef;

words! {
    PickerPurpose {
        ImportFiles, ImportFolder, ExportFolder, SearchFolder, WorkFolder, BackupFolder, ColourTables,
        ColourProfiles,
        Styles, Workflows,
        ModelFile, UpdateFile, Watermark, Extension,
    }
    GrantKind { File, Folder }
    AssetStatus { Available, Missing, Changed }
    /// État d'un travail (doc 09).
    JobState {
        Queued, Planning, Running, Qc, NeedsReview, ReadyExport, Exporting, Completed,
        PauseRequested, Paused, CancelRequested, Cancelled, RetryWait, NeedsReconciliation,
        Failed, Blocked,
    }
    ExportState { Pending, Writing, Verifying, Published, Skipped, Cancelled, Failed }
    /// Fichier déjà présent à destination. Un original n'est jamais remplacé.
    CollisionPolicy { Rename, Skip, Replace }
    GpuVendor { Nvidia, Intel, Amd, Other }
    /// `develop` : la photo retouchée, à sa taille. `remote` : une photo confiée à un service
    /// externe.
    JobKind { Import, Upscale, Develop, Export, Analyze, Relink, People, Sheet, Remote, Benchmark }
}

dto! {
    Gpu {
        name: DisplayText,
        vendor: GpuVendor,
        /// `null` si Windows ne le dit pas.
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        vram_bytes: Option<u64>,
    }
    FormatSupport {
        media_type: MediaType,
        read: bool,
        write: bool,
        /// Raison affichée si la lecture est impossible.
        reason_key: Option<MessageKey>,
    }
    Capabilities {
        app_version: DisplayText,
        protocol_version: ProtocolV1,
        os_name: DisplayText,
        os_build: DisplayText,
        /// `fr` ou `en`.
        #[schemars(regex(pattern = "^(?:fr|en)$"))]
        locale: String,
        cpu_name: DisplayText,
        #[schemars(range(min = 1, max = 4096))]
        cpu_threads: u32,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        ram_bytes: u64,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        free_disk_bytes: u64,
        #[schemars(length(max = 16))]
        gpus: Vec<Gpu>,
        #[schemars(length(max = 64))]
        formats: Vec<FormatSupport>,
    }

    PickerOpenRequest { purpose: PickerPurpose, multiple: bool }
    /// Accès accordé par l'utilisateur. L'interface ne reçoit jamais le chemin complet.
    Grant {
        grant_id: GrantId,
        kind: GrantKind,
        display_name: DisplayText,
        expires_at: Timestamp,
    }
    /// Liste vide si l'utilisateur annule.
    PickerOpenResponse { #[schemars(length(max = 10_000))] grants: Vec<Grant> }

    AssetImportRequest {
        #[schemars(length(min = 1, max = 10_000))]
        grant_ids: Vec<GrantId>,
        /// Projet qui reçoit les photos, déjà connues ou nouvelles.
        project_id: Option<ProjectId>,
        recursive: bool,
    }
    JobAccepted { job_id: JobId }

    AssetSummary {
        asset_id: AssetId,
        file_name: DisplayText,
        media_type: MediaType,
        /// Taille redressée selon l'orientation EXIF.
        size: PixelSize,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        file_bytes: u64,
        imported_at: Timestamp,
        status: AssetStatus,
        coverage: CoverageState,
        /// Vrai si la photo a une retouche.
        edited: bool,
        /// Change avec la vignette.
        thumb_version: u32,
        /// Taille du dernier agrandissement réussi.
        enlarged_to: Option<PixelSize>,
        #[schemars(range(max = 5))]
        rating: u32,
        flag: AssetFlag,
        /// Heure de l'appareil, sans fuseau.
        taken_at: Option<PhotoDate>,
        camera: Option<DisplayText>,
        /// Remarques de l'analyse. Vide si rien à signaler ou pas encore analysée.
        #[schemars(length(max = 3))]
        signals: Vec<PhotoSignal>,
    }
    AssetGetRequest { asset_id: AssetId }
    AssetDetail {
        summary: AssetSummary,
        sha256: Sha256Hex,
        /// Orientation EXIF d'origine, de 1 à 8.
        #[schemars(range(min = 1, max = 8))]
        exif_orientation: u32,
        bit_depth: BitDepth,
        /// `null` : aucun profil, sRGB supposé et annoncé.
        icc_name: Option<DisplayText>,
        has_alpha: bool,
        has_gps: bool,
        current_revision_id: Option<RevisionId>,
        identity_mode: IdentityMode,
        /// Un même contenu peut exister à plusieurs endroits.
        #[schemars(length(max = 100))]
        places: Vec<AssetPlace>,
        /// `null` tant que la photo n'est pas analysée.
        analysis: Option<PhotoAnalysis>,
    }

    CoverageGetRequest { #[schemars(length(min = 1, max = 200))] asset_ids: Vec<AssetId> }
    CoverageItem {
        asset_id: AssetId,
        state: CoverageState,
        confirmed_at: Option<Timestamp>,
        /// Faux tant que l'application n'a pas regardé la photo.
        searched: bool,
        /// Pourquoi la photo est incertaine, en clés de texte.
        #[schemars(length(max = 16))]
        reason_keys: Vec<MessageKey>,
    }
    CoverageGetResponse { #[schemars(length(max = 200))] items: Vec<CoverageItem> }

    /// Vide : toutes les photos qui n'ont pas encore été regardées. Sinon, celles-ci le sont
    /// de nouveau.
    CoverageSearchRequest { #[schemars(length(max = 10_000))] asset_ids: Vec<AssetId> }
    /// `null` : il ne reste rien à regarder.
    CoverageSearchResponse { job_id: Option<JobId> }

    /// Le mode de protection n'est pas un paramètre : il est hérité, et ne change
    /// que par `identity.setMode`.
    RecipeCommitRequest {
        asset_id: AssetId,
        /// Révision modifiée ; `null` pour la première.
        expected_revision_id: Option<RevisionId>,
        adjustments: Adjustments,
    }
    RecipeSnapshot {
        revision_id: RevisionId,
        parent_revision_id: Option<RevisionId>,
        asset_id: AssetId,
        recipe_hash: Sha256Hex,
        identity_mode: IdentityMode,
        policy_version: Slug,
        working_space: LinearSrgbUnbounded,
        adjustments: Adjustments,
        created_at: Timestamp,
    }

    /// Partie visible, en pixels de l'image montrée.
    Viewport {
        #[schemars(range(max = 1_000_000))]
        x: u32,
        #[schemars(range(max = 1_000_000))]
        y: u32,
        size: PixelSize,
        /// Taille de l'image à produire.
        output: PixelSize,
    }
    PreviewRequest {
        asset_id: AssetId,
        /// Une seule source : révision, résultat ou brouillon. Aucune : image d'origine.
        revision_id: Option<RevisionId>,
        artifact_id: Option<ArtifactId>,
        /// Recette pas encore enregistrée.
        draft: Option<Adjustments>,
        viewport: Viewport,
        /// Montre toute la photo tournée, sans la recadrer ; le vide est transparent.
        uncropped: bool,
        /// Garde le cadrage, sans aucune retouche : la photo « avant ».
        untouched: bool,
        /// Zone du brouillon à montrer en couleur vive, par son rang.
        #[schemars(range(max = 15))]
        mark: Option<u32>,
        /// Volet qui demande : sa nouvelle demande remplace la précédente.
        #[schemars(range(max = 7))]
        pane: u32,
        /// Croît à chaque demande : un résultat plus ancien est ignoré.
        generation: u32,
        /// Montre la photo comme la rendrait un autre espace de couleur.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proof: Option<Proof>,
    }
    PreviewAccepted { preview_id: PreviewId, generation: u32 }
    PreviewCancelRequest { preview_id: PreviewId }

    CompareResolveRequest {
        asset_id: AssetId,
        #[schemars(length(min = 1, max = 4))]
        artifact_ids: Vec<ArtifactId>,
    }
    /// Passage des pixels de la photo, cadrée comme le résultat, à ceux du résultat.
    CompareTransform {
        #[schemars(range(min = 0.001, max = 1000.0))]
        scale_x: f64,
        #[schemars(range(min = 0.001, max = 1000.0))]
        scale_y: f64,
        #[schemars(range(min = -1_000_000.0, max = 1_000_000.0))]
        offset_x: f64,
        #[schemars(range(min = -1_000_000.0, max = 1_000_000.0))]
        offset_y: f64,
    }
    CompareItem { artifact: ArtifactRef, transform: CompareTransform }
    CompareResolveResponse { #[schemars(length(max = 4))] items: Vec<CompareItem> }

    /// Détail ajouté par un modèle appris, loin des personnes seulement (ADR-06). Le cœur
    /// décide photo par photo : sans certitude sur les personnes, il garde la méthode
    /// classique et dit pourquoi.
    EnhanceRequest {
        /// 1 : dosage normal ; 0 : méthode classique.
        strength: Unit,
        /// Se passe de la puce graphique, plus lentement.
        processor_only: bool,
        /// Modèle ajouté par l'utilisateur ; `null` : celui de l'application.
        model: Option<Slug>,
    }
    BatchPlanRequest {
        #[schemars(length(min = 1, max = 10_000))]
        asset_ids: Vec<AssetId>,
        workflow: WorkflowRef,
        /// Taille du maître ; `null` : taille d'origine.
        dimension: Option<DimensionSpec>,
        upscale_only: bool,
        /// `null` : méthode classique seule.
        enhance: Option<EnhanceRequest>,
        /// Dossier des fichiers d'un enchaînement ; `null` pour un agrandissement seul.
        folder_grant_id: Option<GrantId>,
    }
    PlanWarning {
        message_key: MessageKey,
        #[schemars(range(min = 1))]
        count: u32,
    }
    BatchPlanResponse {
        plan_id: PlanId,
        plan_hash: Sha256Hex,
        #[schemars(range(min = 1, max = 10_000))]
        job_count: u32,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        disk_bytes: u64,
        /// Taille exacte du résultat, s'il n'y a qu'une photo.
        output_size: Option<PixelSize>,
        /// `null` tant qu'aucun travail comparable n'a été mesuré.
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        duration_ms: Option<u64>,
        #[schemars(length(max = 64))]
        warnings: Vec<PlanWarning>,
    }
    BatchStartRequest {
        plan_id: PlanId,
        plan_hash: Sha256Hex,
        #[schemars(length(max = 16))]
        consent_ids: Vec<ConsentId>,
    }
    BatchStartResponse {
        batch_id: BatchId,
        #[schemars(length(min = 1, max = 10_000))]
        job_ids: Vec<JobId>,
        /// Pour annuler d'un coup les retouches d'un enchaînement.
        change_id: Option<ChangeId>,
    }

    QueueListRequest {
        batch_id: Option<BatchId>,
        asset_id: Option<AssetId>,
        /// Vide : tous les états.
        #[schemars(length(max = 16))]
        states: Vec<JobState>,
        cursor: Option<Cursor>,
        #[schemars(range(min = 1, max = 200))]
        limit: u32,
    }
    /// Fichier écarté, et pourquoi.
    JobReportItem { name: DisplayText, reason_key: MessageKey }
    /// Bilan d'un import ou d'un export.
    JobReport {
        succeeded: u32,
        /// Déjà présents.
        skipped: u32,
        failed: u32,
        /// Premiers fichiers écartés ; les compteurs restent exacts.
        #[schemars(length(max = 200))]
        items: Vec<JobReportItem>,
    }
    JobSummary {
        job_id: JobId,
        kind: JobKind,
        batch_id: Option<BatchId>,
        asset_id: Option<AssetId>,
        state: JobState,
        /// Croît à chaque changement ; exigée pour annuler ou relancer.
        version: u32,
        attempt: u32,
        error_code: Option<ErrorCode>,
        artifact: Option<ArtifactRef>,
        report: Option<JobReport>,
        created_at: Timestamp,
        updated_at: Timestamp,
    }
    QueueListResponse {
        #[schemars(length(max = 200))]
        items: Vec<JobSummary>,
        next_cursor: Option<Cursor>,
    }
    QueueGetRequest { job_id: JobId }
    QueueChangeRequest { job_id: JobId, expected_version: u32 }
    QueueScopeRequest { scope: QueueScope }
    QueuePriorityRequest { scope: QueueScope, first: bool }
    QueueScopeResponse { changed: u32 }

    /// Bilan d'un lot. `work_ms` additionne le temps de chaque photo.
    BatchReportRequest { batch_id: BatchId }
    BatchReport {
        batch_id: BatchId,
        created_at: Timestamp,
        updated_at: Timestamp,
        total: u32,
        completed: u32,
        failed: u32,
        cancelled: u32,
        needs_review: u32,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        work_ms: u64,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        pixels: u64,
        /// Photos agrandies avec un détail appris.
        enhanced: u32,
        files: u32,
    }
    BatchSaveReportRequest {
        batch_id: BatchId,
        format: ReportFormat,
        language: Language,
        destination_grant_id: GrantId,
    }
    BatchSaveReportResponse { file_name: DisplayText }

    ExportPlanRequest {
        #[schemars(length(min = 1, max = 10_000))]
        artifact_ids: Vec<ArtifactId>,
        #[schemars(length(min = 1, max = 16))]
        renditions: Vec<RenditionSpec>,
        destination_grant_id: GrantId,
        name_template: NameTemplate,
        /// Écrit aussi, à côté de chaque fichier, son rapport de provenance en JSON.
        #[serde(default)]
        provenance: bool,
    }
    ExportPlanItem {
        artifact_id: ArtifactId,
        /// Rang du rendu dans la demande.
        #[schemars(range(max = 15))]
        rendition: u32,
        file_name: DisplayText,
        size: PixelSize,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        estimated_bytes: Option<u64>,
        already_exists: bool,
        /// Renseigné si ce rendu ne sera pas produit.
        refused_key: Option<MessageKey>,
    }
    ExportPlanResponse {
        plan_id: PlanId,
        plan_hash: Sha256Hex,
        /// Premiers fichiers du plan ; `total` donne le nombre exact.
        #[schemars(length(max = 200))]
        /// Les rendus refusés viennent en tête.
        items: Vec<ExportPlanItem>,
        #[schemars(range(max = 160_000))]
        total: u32,
        /// Rendus qui ne seront pas produits, parmi `total`.
        #[schemars(range(max = 160_000))]
        refused: u32,
    }
    ExportStartRequest {
        plan_id: PlanId,
        plan_hash: Sha256Hex,
        collision: CollisionPolicy,
    }
    ExportStartResponse { job_id: JobId, #[schemars(range(max = 160_000))] total: u32 }
    ExportCancelRequest { export_id: ExportId }
    /// Montre un fichier exporté dans l'Explorateur de Windows.
    ExportRevealRequest { export_id: ExportId }
    ExportListRequest {
        job_id: Option<JobId>,
        cursor: Option<Cursor>,
        #[schemars(range(min = 1, max = 200))]
        limit: u32,
    }
    ExportSummary {
        export_id: ExportId,
        job_id: JobId,
        artifact_id: ArtifactId,
        guard_id: Option<GuardId>,
        state: ExportState,
        file_name: DisplayText,
        size: PixelSize,
        sha256: Option<Sha256Hex>,
        error_code: Option<ErrorCode>,
        published_at: Option<Timestamp>,
    }
    ExportListResponse {
        #[schemars(length(max = 200))]
        items: Vec<ExportSummary>,
        next_cursor: Option<Cursor>,
    }
}

/// Modèle de nom : texte et jetons `{stem}`, `{preset}`, `{width}`, `{height}`, `{index}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct NameTemplate(
    #[schemars(
        length(min = 1, max = 120),
        regex(
            pattern = r#"^(?:[^{}<>:"/\\|?*\u0000-\u001f]|\{(?:stem|preset|width|height|index)\})+$"#
        )
    )]
    pub String,
);

pub(crate) fn unique<T: Eq + std::hash::Hash>(items: &[T], at: &str) -> Vec<Problem> {
    let mut seen = std::collections::HashSet::new();
    let repeated = items.iter().enumerate().filter(|(_, x)| !seen.insert(*x));
    repeated
        .map(|(i, _)| Problem::new(format!("{at}/{i}"), "élément répété"))
        .collect()
}

contracts! {
    Empty, Capabilities, PickerOpenRequest, PickerOpenResponse, JobAccepted, AssetGetRequest, AssetDetail, CoverageGetRequest, CoverageGetResponse,
    CoverageSearchResponse,
    PreviewAccepted, PreviewCancelRequest, CompareResolveRequest, CompareResolveResponse,
    BatchPlanResponse, BatchStartRequest, BatchStartResponse, QueueListRequest, QueueListResponse,
    QueueGetRequest, QueueChangeRequest, JobSummary,
    ExportPlanResponse, ExportStartRequest, ExportStartResponse, ExportCancelRequest, ExportRevealRequest,
    ExportListRequest, ExportListResponse, ExportSummary, ApiFailure,
    QueueScopeRequest, QueueScopeResponse, QueuePriorityRequest,
    BatchReportRequest, BatchReport, BatchSaveReportRequest, BatchSaveReportResponse,
}

impl Contract for AssetImportRequest {
    fn problems(&self) -> Vec<Problem> {
        unique(&self.grant_ids, "/grantIds")
    }
}

impl Contract for CoverageSearchRequest {
    fn problems(&self) -> Vec<Problem> {
        unique(&self.asset_ids, "/assetIds")
    }
}

impl Contract for BatchPlanRequest {
    fn problems(&self) -> Vec<Problem> {
        unique(&self.asset_ids, "/assetIds")
    }
}

impl Contract for RecipeCommitRequest {
    fn problems(&self) -> Vec<Problem> {
        self.adjustments.problems("/adjustments")
    }
}

impl Contract for RecipeSnapshot {
    fn problems(&self) -> Vec<Problem> {
        self.adjustments.problems("/adjustments")
    }
}

impl Contract for PreviewRequest {
    fn problems(&self) -> Vec<Problem> {
        let mut out = self
            .draft
            .as_ref()
            .map_or_else(Vec::new, |d| d.problems("/draft"));
        let asked = [
            self.artifact_id.is_some(),
            self.revision_id.is_some(),
            self.draft.is_some(),
        ];
        if asked.iter().filter(|a| **a).count() > 1 {
            let m = "résultat, révision et brouillon s'excluent";
            out.push(Problem::new("/artifactId", m));
        }
        if self.mark.is_some() && (self.draft.is_none() || self.untouched) {
            let m = "une zone se montre sur un brouillon";
            out.push(Problem::new("/mark", m));
        }
        if (self.uncropped || self.untouched) && self.artifact_id.is_some() {
            let m = "un résultat est déjà recadré et retouché";
            out.push(Problem::new("/uncropped", m));
        }
        out
    }
}

impl Contract for ExportPlanRequest {
    fn problems(&self) -> Vec<Problem> {
        let mut out = unique(&self.artifact_ids, "/artifactIds");
        for (i, r) in self.renditions.iter().enumerate() {
            out.extend(r.problems(&format!("/renditions/{i}")));
        }
        // Deux rendus du même maître ne doivent pas viser le même nom.
        let name = &self.name_template.0;
        let several = self.artifact_ids.len() > 1 || self.renditions.len() > 1;
        if several && !["{stem}", "{index}"].iter().any(|t| name.contains(t)) {
            let m = "plusieurs fichiers : le nom doit contenir {stem} ou {index}";
            out.push(Problem::new("/nameTemplate", m));
        }
        out
    }
}

/// Une commande définie, et le nom de ses types dans les schémas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandContract {
    pub name: &'static str,
    pub request: String,
    pub response: String,
}

macro_rules! commands {
    ($($name:literal: $req:ty => $res:ty;)*) => {
        /// Commandes définies à ce jour.
        pub const DEFINED: &[&str] = &[$($name),*];

        /// Contrôle une demande sans l'exécuter.
        pub fn check_request(name: &str, text: &str) -> Result<(), ContractError> {
            match name {
                $($name => decode::<$req>(text).map(|_| ()),)*
                _ => Err(unknown(name)),
            }
        }

        /// Contrôle une réponse réussie, sans son enveloppe.
        pub fn check_response(name: &str, text: &str) -> Result<(), ContractError> {
            match name {
                $($name => decode::<$res>(text).map(|_| ()),)*
                _ => Err(unknown(name)),
            }
        }

        pub(crate) fn describe(generator: &mut SchemaGenerator) -> Vec<CommandContract> {
            $(
                generator.subschema_for::<$req>();
                generator.subschema_for::<$res>();
            )*
            vec![$(CommandContract {
                name: $name,
                request: <$req>::schema_name().into_owned(),
                response: <$res>::schema_name().into_owned(),
            }),*]
        }
    };
}

fn unknown(_name: &str) -> ContractError {
    ContractError::Rule(vec![Problem::new("", "commande inconnue ou non livrée")])
}

commands! {
    "system.capabilities": Empty => Capabilities;
    "picker.open": PickerOpenRequest => PickerOpenResponse;
    "asset.import": AssetImportRequest => JobAccepted;
    "asset.list": AssetListRequest => AssetListResponse;
    "asset.get": AssetGetRequest => AssetDetail;
    "asset.legend": AssetGetRequest => Legend;
    "coverage.get": CoverageGetRequest => CoverageGetResponse;
    "coverage.search": CoverageSearchRequest => CoverageSearchResponse;
    "coverage.zones": AssetGetRequest => CoverageZonesResponse;
    "coverage.confirm": CoverageConfirmRequest => CoverageConfirmResponse;
    "recipe.get": RecipeGetRequest => RecipeState;
    "recipe.validate": RecipeValidateRequest => RecipeCheck;
    "recipe.pickWhite": RecipePickWhiteRequest => RecipePickWhiteResponse;
    "recipe.commit": RecipeCommitRequest => RecipeState;
    "recipe.history": RecipeHistoryRequest => RecipeHistoryResponse;
    "recipe.restore": RecipeRestoreRequest => RecipeState;
    "recipe.label": RecipeLabelRequest => Empty;
    "variant.list": VariantListRequest => VariantListResponse;
    "variant.create": VariantCreateRequest => VariantChangeResponse;
    "variant.select": VariantSelectRequest => VariantChangeResponse;
    "variant.rename": VariantRenameRequest => VariantListResponse;
    "variant.remove": VariantRemoveRequest => ChangeReceipt;
    "profile.list": Empty => ProfileListResponse;
    "profile.import": ProfileImportRequest => ProfileImportResponse;
    "profile.remove": ProfileRemoveRequest => ProfileListResponse;
    "icc.list": Empty => IccListResponse;
    "icc.import": IccImportRequest => IccImportResponse;
    "icc.remove": IccRemoveRequest => IccListResponse;
    "workflow.list": Empty => WorkflowListResponse;
    "workflow.validate": WorkflowValidateRequest => WorkflowValidateResponse;
    "workflow.simulate": WorkflowSimulateRequest => WorkflowSimulateResponse;
    "workflow.save": WorkflowSaveRequest => WorkflowSaveResponse;
    "workflow.delete": WorkflowDeleteRequest => Empty;
    "workflow.import": WorkflowImportRequest => WorkflowImportResponse;
    "workflow.export": WorkflowExportRequest => WorkflowExportResponse;
    "cohort.list": CohortListRequest => CohortListResponse;
    "cohort.split": CohortSplitRequest => ChangeReceipt;
    "cohort.merge": CohortMergeRequest => ChangeReceipt;
    "cohort.setReference": CohortReferenceRequest => ChangeReceipt;
    "recipe.suggest": RecipeSuggestRequest => RecipeSuggestResponse;
    "recipe.spread": RecipeSpreadRequest => RecipeSpreadResponse;
    "preset.list": Empty => PresetListResponse;
    "preset.apply": PresetApplyRequest => PresetApplyResponse;
    "preset.save": PresetSaveRequest => PresetListResponse;
    "preset.favorite": PresetFavoriteRequest => PresetListResponse;
    "preset.delete": PresetDeleteRequest => PresetListResponse;
    "preset.import": PresetImportRequest => PresetImportResponse;
    "preset.export": PresetExportRequest => PresetExportResponse;
    "preview.request": PreviewRequest => PreviewAccepted;
    "preview.cancel": PreviewCancelRequest => Empty;
    "compare.resolve": CompareResolveRequest => CompareResolveResponse;
    "batch.plan": BatchPlanRequest => BatchPlanResponse;
    "batch.start": BatchStartRequest => BatchStartResponse;
    "queue.list": QueueListRequest => QueueListResponse;
    "queue.get": QueueGetRequest => JobSummary;
    "queue.pause": QueueScopeRequest => QueueScopeResponse;
    "queue.resume": QueueScopeRequest => QueueScopeResponse;
    "queue.reprioritize": QueuePriorityRequest => QueueScopeResponse;
    "queue.cancel": QueueChangeRequest => JobSummary;
    "queue.retry": QueueChangeRequest => JobSummary;
    "identity.setMode": IdentitySetModeRequest => IdentitySetModeResponse;
    "guard.get": GuardGetRequest => GuardReport;
    "guard.review": GuardReviewRequest => GuardReviewResponse;
    "provenance.get": ProvenanceGetRequest => ProvenanceReport;
    "batch.report": BatchReportRequest => BatchReport;
    "batch.saveReport": BatchSaveReportRequest => BatchSaveReportResponse;
    "watermark.list": Empty => WatermarkListResponse;
    "watermark.save": WatermarkSaveRequest => Watermark;
    "watermark.import": WatermarkImportRequest => Watermark;
    "watermark.remove": WatermarkRemoveRequest => Empty;
    "sheet.start": SheetStartRequest => SheetStartResponse;
    "export.plan": ExportPlanRequest => ExportPlanResponse;
    "export.start": ExportStartRequest => ExportStartResponse;
    "export.cancel": ExportCancelRequest => ExportSummary;
    "export.list": ExportListRequest => ExportListResponse;
    "export.reveal": ExportRevealRequest => Empty;

    "asset.select": AssetSelectRequest => AssetSelectResponse;
    "asset.describe": AssetIdsRequest => SelectionDetail;
    "asset.annotate": AssetAnnotateRequest => ChangeReceipt;
    "asset.tags": AssetTagsRequest => ChangeReceipt;
    "asset.collections": AssetCollectionsRequest => ChangeReceipt;
    "asset.projects": AssetProjectsRequest => ChangeReceipt;
    "asset.remove": AssetIdsRequest => ChangeReceipt;
    "asset.restore": AssetIdsRequest => ChangeReceipt;
    "asset.purge": AssetIdsRequest => ChangeReceipt;
    "asset.relink": AssetRelinkRequest => JobAccepted;
    "asset.analyze": AssetAnalyzeRequest => JobAccepted;
    "asset.reveal": AssetGetRequest => Empty;
    "library.overview": LibraryOverviewRequest => LibraryOverview;
    "library.undo": LibraryUndoRequest => Empty;
    "project.create": ProjectCreateRequest => Project;
    "project.list": ProjectListRequest => ProjectListResponse;
    "project.update": ProjectUpdateRequest => Project;
    "project.archive": ProjectArchiveRequest => Project;
    "collection.create": CollectionCreateRequest => Collection;
    "collection.update": CollectionUpdateRequest => Collection;
    "collection.remove": CollectionRemoveRequest => ChangeReceipt;
    "duplicates.list": DuplicatesListRequest => DuplicatesListResponse;
    "duplicates.dismiss": AssetIdsRequest => ChangeReceipt;
    "settings.get": Empty => Settings;
    "settings.update": SettingsUpdateRequest => Settings;
    "settings.reset": SettingsResetRequest => Settings;
    "storage.get": Empty => StorageInfo;
    "storage.move": StorageMoveRequest => Empty;
    "storage.clear": Empty => StorageInfo;
    "backup.create": BackupCreateRequest => Backup;
    "backup.list": Empty => BackupListResponse;
    "backup.verify": BackupVerifyRequest => BackupVerifyResponse;
    "backup.reveal": BackupRevealRequest => Empty;
    "backup.restore": BackupRestoreRequest => BackupRestoreResponse;
    "diagnostics.export": DiagnosticsExportRequest => DiagnosticsExportResponse;
    "diagnostics.clear": Empty => Empty;
    "updater.status": Empty => UpdaterStatus;
    "updater.check": UpdaterCheckRequest => UpdaterStatus;
    "updater.install": UpdaterInstallRequest => UpdaterInstallResponse;

    "model.catalog": Empty => ModelCatalogResponse;
    "model.installed": Empty => ModelInstalledResponse;
    "model.probe": ModelRef => ModelPlan;
    "model.install": ModelInstallRequest => ModelInstallResponse;
    "model.import": ModelImportRequest => ModelInstallResponse;
    "model.pause": ModelTaskRequest => ModelTask;
    "model.resume": ModelTaskRequest => ModelTask;
    "model.cancel": ModelTaskRequest => ModelTask;
    "model.remove": ModelRef => ModelInstalledResponse;
    "model.selfTest": ModelRef => ModelSelfTestResponse;
    "system.benchmark": BenchmarkRequest => BenchmarkResponse;
    "provider.list": Empty => ProviderListResponse;
    "provider.configure": ProviderConfigureRequest => ProviderConfigureResponse;
    "provider.test": ProviderTestRequest => ProviderListResponse;
    "provider.estimate": ProviderEstimateRequest => ProviderEstimateResponse;
    "provider.submit": ProviderSubmitRequest => ProviderSubmitResponse;
    "provider.tasks": ProviderTasksRequest => ProviderTasksResponse;
    "provider.reconcile": ProviderReconcileRequest => RemoteTask;
    "provider.revoke": ProviderRevokeRequest => ProviderListResponse;
    "provider.log": Empty => ProviderLogResponse;
    "consent.create": ConsentCreateRequest => ConsentCreateResponse;
    "consent.revoke": ConsentRevokeRequest => ConsentListResponse;
    "consent.list": Empty => ConsentListResponse;
    "cost.list": CostListRequest => CostListResponse;
    "extension.list": Empty => ExtensionListResponse;
    "extension.inspect": ExtensionInspectRequest => ExtensionReport;
    "extension.install": ExtensionInstallRequest => ExtensionListResponse;
    "extension.disable": ExtensionDisableRequest => ExtensionListResponse;
    "extension.remove": ExtensionRemoveRequest => ExtensionListResponse;
    "mcp.list": Empty => McpListResponse;
    "mcp.register": McpRegisterRequest => McpRegisterResponse;
    "mcp.unregister": McpServerRequest => McpListResponse;
    "mcp.discover": McpServerRequest => McpDiscoverResponse;
    "mcp.call": McpCallRequest => McpCallResponse;
    "mcp.cancel": McpCancelRequest => McpCancelResponse;
}
