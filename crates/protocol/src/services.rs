//! Services externes : clés, accords, dépenses, envois et mesures de vitesse (docs 07 et 11).
//!
//! Aucun secret ne passe par ces messages. Les sommes sont des millionièmes de dollar, entières.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::*;
use crate::decode::{Contract, Problem};

/// Plus grand budget mensuel que l'application accepte : mille dollars.
pub const MAX_BUDGET: u64 = 1_000_000_000;

words! {
    /// Unité facturée par le service. `other` : l'application ne sait pas en déduire un coût.
    PriceUnit { Megapixel, Image, Other }
    /// Où en est un envoi. `sending` : la demande part ; coupée là, elle devient `unknown`.
    RemoteState { Ready, Sending, Sent, Fetched, Done, Unknown, Failed, Cancelled }
    /// `reserved` : envoi en cours. `estimate` : fini, au prix annoncé. `actual` : montant donné
    /// par le service. `unknown` : personne ne sait encore ; compté au maximum.
    CostState { Reserved, Estimate, Actual, Unknown, Released }
    /// `check` : demander au service ce qu'il a reçu. `abandon` : ne plus chercher.
    ReconcileAction { Check, Abandon }
    /// Pourquoi l'application s'est connectée.
    NetworkPurpose { Price, Send, Follow, Receive, Cancel, Search, Cost, Tools, Call }
    BenchmarkTask { Develop, Enlarge, LearntProcessor, LearntGraphics }
}

dto! {
    ProviderPrice {
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        unit_micros: u64,
        unit: PriceUnit,
        /// Unité, dans les mots du service.
        unit_name: DisplayText,
        /// Adresse d'où vient ce prix, et quand il a été lu.
        source: HttpsUrl,
        read_at: Timestamp,
    }
    Provider {
        provider_id: Slug,
        name: DisplayText,
        /// Modèle appelé, dans les mots du service.
        endpoint: DisplayText,
        /// Sites contactés, et aucun autre.
        #[schemars(length(max = 8))]
        hosts: Vec<DisplayText>,
        documentation: HttpsUrl,
        /// Une clé est gardée par Windows. Sa valeur ne se relit jamais ici.
        has_key: bool,
        /// Dernier essai réussi de la clé.
        checked_at: Option<Timestamp>,
        price: Option<ProviderPrice>,
        /// Vrai seulement après un premier résultat reçu et accepté sur cet ordinateur.
        qualified: bool,
    }
    ProviderListResponse {
        /// « Local uniquement » : aucun service externe ne peut être joint.
        local_only: bool,
        #[schemars(range(max = 1_000_000_000))]
        monthly_budget_micros: u64,
        /// Dépensé, réservé ou incertain ce mois-ci.
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        month_used_micros: u64,
        #[schemars(length(max = 16))]
        items: Vec<Provider>,
    }
    ProviderConfigureRequest { change: ProviderChange }
    ProviderConfigureResponse {
        /// Faux : l'utilisateur a refusé dans la boîte de Windows.
        applied: bool,
        services: ProviderListResponse,
    }
    ProviderTestRequest { provider_id: Slug }
    ProviderRevokeRequest { provider_id: Slug }
    /// Une photo à la fois : il n'existe pas d'envoi par lot.
    ProviderEstimateRequest {
        provider_id: Slug,
        asset_id: AssetId,
        dimension: DimensionSpec,
        strength: Unit,
    }
    ProviderEstimateResponse {
        plan_id: PlanId,
        plan_hash: Sha256Hex,
        /// Taille de l'image qui partirait, et de celle qui reviendrait.
        sent_size: PixelSize,
        output_size: PixelSize,
        price: Option<ProviderPrice>,
        /// `null` : coût inconnu. Tout le budget restant est alors réservé.
        estimate_micros: Option<u64>,
        /// Somme réservée, jamais dépassée dans nos comptes.
        max_micros: u64,
        left_micros: u64,
        expires_at: Timestamp,
    }
    ConsentCreateRequest { plan_id: PlanId, plan_hash: Sha256Hex }
    ConsentCreateResponse {
        /// `null` : l'utilisateur a refusé.
        consent: Option<Consent>,
    }
    Consent {
        consent_id: ConsentId,
        plan_hash: Sha256Hex,
        provider_id: Slug,
        endpoint: DisplayText,
        asset_id: AssetId,
        /// Empreinte de la photo d'origine et de sa retouche.
        photo_sha256: Sha256Hex,
        recipe_sha256: Sha256Hex,
        max_micros: u64,
        created_at: Timestamp,
        expires_at: Timestamp,
        used_at: Option<Timestamp>,
        revoked_at: Option<Timestamp>,
    }
    ConsentListResponse {
        #[schemars(length(max = 200))]
        items: Vec<Consent>,
    }
    ConsentRevokeRequest { consent_id: ConsentId }
    ProviderSubmitRequest { plan_id: PlanId, plan_hash: Sha256Hex, consent_id: ConsentId }
    ProviderSubmitResponse { task_id: RemoteTaskId, job_id: JobId }
    ProviderTasksRequest {
        /// `null` : tous les envois.
        asset_id: Option<AssetId>,
    }
    RemoteTask {
        task_id: RemoteTaskId,
        job_id: JobId,
        provider_id: Slug,
        endpoint: DisplayText,
        asset_id: AssetId,
        state: RemoteState,
        /// Pourquoi il s'est arrêté.
        reason_key: Option<MessageKey>,
        cost: CostState,
        cost_micros: u64,
        artifact: Option<ArtifactRef>,
        created_at: Timestamp,
        sent_at: Option<Timestamp>,
    }
    ProviderTasksResponse {
        #[schemars(length(max = 200))]
        items: Vec<RemoteTask>,
    }
    ProviderReconcileRequest { task_id: RemoteTaskId, action: ReconcileAction }
    CostListRequest {
        /// `null` : le mois en cours.
        month: Option<CalendarMonth>,
        cursor: Option<Cursor>,
        #[schemars(range(min = 1, max = 200))]
        limit: u32,
    }
    CostLine {
        task_id: RemoteTaskId,
        provider_id: Slug,
        state: CostState,
        estimate_micros: Option<u64>,
        reserved_micros: u64,
        actual_micros: Option<u64>,
        at: Timestamp,
    }
    CostListResponse {
        month: CalendarMonth,
        estimated_micros: u64,
        reserved_micros: u64,
        actual_micros: u64,
        unknown_micros: u64,
        #[schemars(length(max = 200))]
        items: Vec<CostLine>,
        next_cursor: Option<Cursor>,
    }
    /// Une connexion faite par l'application : jamais son contenu.
    NetworkUse {
        at: Timestamp,
        host: DisplayText,
        purpose: NetworkPurpose,
        /// Réponse du site ; `null` : aucune.
        #[schemars(range(min = 100, max = 999))]
        status: Option<u32>,
        sent_bytes: u64,
        received_bytes: u64,
        elapsed_ms: u64,
    }
    ProviderLogResponse {
        #[schemars(length(max = 200))]
        items: Vec<NetworkUse>,
    }
    BenchmarkRequest {
        /// Faux : relire seulement les mesures déjà faites.
        run: bool,
    }
    BenchmarkPart {
        task: BenchmarkTask,
        size: PixelSize,
        /// `null` : non mesuré, et `reasonKey` dit pourquoi.
        elapsed_ms: Option<u64>,
        chip: Option<DisplayText>,
        reason_key: Option<MessageKey>,
    }
    BenchmarkRun {
        at: Timestamp,
        app_version: DisplayText,
        cpu_name: DisplayText,
        #[schemars(length(max = 8))]
        parts: Vec<BenchmarkPart>,
    }
    BenchmarkResponse {
        /// Mesure lancée ou en cours.
        job_id: Option<JobId>,
        #[schemars(length(max = 20))]
        runs: Vec<BenchmarkRun>,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ProviderChange {
    /// Autoriser les services externes demande une confirmation ; les couper, jamais.
    Online { allowed: bool },
    Budget {
        #[schemars(range(max = 1_000_000_000))]
        monthly_micros: u64,
    },
    /// Ouvre la boîte de Windows où la clé se colle. Elle ne passe pas par cette page.
    Key { provider_id: Slug },
}

contracts!(
    ProviderListResponse,
    ProviderConfigureRequest,
    ProviderConfigureResponse,
    ProviderTestRequest,
    ProviderRevokeRequest,
    ProviderEstimateResponse,
    ConsentCreateRequest,
    ConsentCreateResponse,
    Consent,
    ConsentListResponse,
    ConsentRevokeRequest,
    ProviderSubmitRequest,
    ProviderSubmitResponse,
    ProviderTasksRequest,
    ProviderTasksResponse,
    ProviderReconcileRequest,
    RemoteTask,
    CostListRequest,
    CostListResponse,
    ProviderLogResponse,
    BenchmarkRequest,
    BenchmarkResponse,
);

impl Contract for ProviderEstimateRequest {
    fn problems(&self) -> Vec<Problem> {
        if self.strength.0 <= 0.0 {
            return vec![Problem::new(
                "/strength",
                "un dosage nul ne demande aucun service",
            )];
        }
        Vec::new()
    }
}
