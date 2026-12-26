//! Protocole avec les workers isolés : JSON-RPC 2.0, une ligne par message.
//!
//! Le cœur ne croit pas un worker : il recalcule l'empreinte et les dimensions
//! de tout fichier annoncé. Seule exception au texte : la réponse
//! `preview_frame` est suivie d'exactement `payloadBytes` octets de pixels.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::adjustments::Adjustments;
use crate::commands::Viewport;
use crate::common::*;
use crate::decode::{Contract, Problem};
use crate::events::JobPhase;
use crate::legend::Legend;
use crate::proof::Proof;
use crate::recipe::PointedAt;

/// Opérations du moteur photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum OperationName {
    #[serde(rename = "image.probe")]
    ImageProbe,
    #[serde(rename = "image.decode")]
    ImageDecode,
    #[serde(rename = "image.thumbnail")]
    ImageThumbnail,
    #[serde(rename = "image.reduce")]
    ImageReduce,
    #[serde(rename = "develop.thumbnail")]
    DevelopThumbnail,
    #[serde(rename = "classic.resample")]
    ClassicResample,
    #[serde(rename = "enhance.hide")]
    EnhanceHide,
    #[serde(rename = "enhance.blend")]
    EnhanceBlend,
    #[serde(rename = "preview.render")]
    PreviewRender,
    #[serde(rename = "image.sample")]
    ImageSample,
    #[serde(rename = "image.encode")]
    ImageEncode,
    #[serde(rename = "image.profile")]
    ImageProfile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ResampleKernel {
    /// Lanczos 3 avec limitation des halos, pour agrandir.
    Lanczos3Clamped,
    /// Moyenne exacte, pour réduire.
    Area,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "operation", content = "params", deny_unknown_fields)]
pub enum Operation {
    #[serde(rename = "image.probe")]
    ImageProbe(Empty),
    #[serde(rename = "image.decode")]
    ImageDecode(DecodeParams),
    #[serde(rename = "image.thumbnail")]
    ImageThumbnail(ThumbnailParams),
    #[serde(rename = "image.reduce")]
    ImageReduce(ReduceParams),
    #[serde(rename = "develop.thumbnail")]
    DevelopThumbnail(Box<DevelopThumbnailParams>),
    #[serde(rename = "classic.resample")]
    ClassicResample(Box<ResampleParams>),
    #[serde(rename = "enhance.hide")]
    EnhanceHide(Box<HideParams>),
    #[serde(rename = "enhance.blend")]
    EnhanceBlend(Box<BlendParams>),
    #[serde(rename = "preview.render")]
    PreviewRender(Box<PreviewParams>),
    #[serde(rename = "image.sample")]
    ImageSample(Box<SampleParams>),
    #[serde(rename = "image.encode")]
    ImageEncode(EncodeParams),
    /// Ouvre un profil d'écran ou d'imprimante et vérifie qu'il sert dans les deux sens.
    #[serde(rename = "image.profile")]
    ImageProfile(Empty),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DecodeParams {
    /// Au-delà, l'image est refusée avant toute allocation.
    #[schemars(range(min = 1, max = 4_000_000_000u32))]
    pub max_pixels: u32,
    /// Garde les valeurs du fichier, sans orientation ni couleur : relecture d'un export.
    pub keep_encoded: bool,
}

/// Lit toute l'image, en fait une vignette JPEG redressée et mesure la photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThumbnailParams {
    #[schemars(range(min = 1, max = 4_000_000_000u32))]
    pub max_pixels: u32,
    #[schemars(range(min = 16, max = 1024))]
    pub long_edge: u32,
}

/// Lit toute l'image et l'écrit redressée au format de travail, réduite si elle dépasse
/// `longEdge` : de quoi y chercher des personnes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReduceParams {
    #[schemars(range(min = 1, max = 4_000_000_000u32))]
    pub max_pixels: u32,
    #[schemars(range(min = 16, max = 4096))]
    pub long_edge: u32,
}

/// Recette à appliquer à la photo décodée, première entrée. Suivent, dans cet ordre, la
/// table de couleurs `.cube` si la recette en utilise une, et le masque des personnes si
/// `people` est présent.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Development {
    pub adjustments: Adjustments,
    /// Recette des personnes délimitées par le masque : la même, avec moins de netteté, de
    /// défloutage et de retouche locale. `null` : la recette vaut partout.
    pub people: Option<Adjustments>,
    /// Lumière notée par l'appareil ; RAW seulement.
    #[schemars(range(min = 1000.0, max = 40_000.0))]
    pub shot_kelvin: Option<f64>,
}

/// Développe la photo, puis l'amène à la taille demandée.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResampleParams {
    pub development: Development,
    /// Taille exacte, calculée par le cœur.
    pub target: PixelSize,
    pub kernel: ResampleKernel,
}

/// Développe la photo à sa taille, sans les personnes : ce que le moteur d'analyse a le droit
/// de voir avant d'agrandir. Entrées : celles d'une recette ; le masque en fait partie si
/// `guarded` ou `development.people` est présent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HideParams {
    pub development: Development,
    /// Le masque délimite des personnes à protéger. Faux : l'utilisateur a confirmé qu'il n'y
    /// a personne.
    pub guarded: bool,
}

/// Agrandit la photo par la méthode classique, puis y ajoute, loin des personnes, le détail de
/// l'image apprise. Mêmes entrées que [`HideParams`], suivies de cette image.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BlendParams {
    pub development: Development,
    pub guarded: bool,
    pub target: PixelSize,
    /// Curseur de l'utilisateur : multiplie le dosage.
    pub strength: Unit,
}

/// Dosage retenu par le moteur photo. Le cœur le rejoue avant de l'accepter.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Dose {
    /// Vingtièmes du dosage le plus fort admis. Zéro : le résultat est la référence classique.
    #[schemars(range(max = 20))]
    pub step: u32,
    /// Écart type du grain ajouté au décor, en valeurs perçues.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub grain: f64,
    /// Netteté du décor juste autour des personnes, rapportée à la référence. `null` : personne,
    /// ou trop peu de décor pour la mesurer.
    #[schemars(range(min = 0.0, max = 1_000_000.0))]
    pub seam: Option<f64>,
}

/// Vignette JPEG de la photo retouchée, à partir de la photo décodée.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DevelopThumbnailParams {
    pub development: Development,
    #[schemars(range(min = 16, max = 1024))]
    pub long_edge: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreviewParams {
    pub development: Development,
    /// Montre toute la photo tournée ; le vide est transparent.
    pub uncropped: bool,
    pub viewport: Viewport,
    pub generation: u32,
    /// Épreuve de sortie. Pour un profil importé, son fichier est la dernière entrée.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<Proof>,
}

/// Lit la couleur de la photo autour d'un point, avant tout réglage de couleur.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SampleParams {
    /// Seul le cadrage compte : il dit où tombe le point dans la photo.
    pub adjustments: Adjustments,
    pub point: PointedAt,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EncodeParams {
    pub rendition: RenditionSpec,
    /// Étoiles données dans la bibliothèque, écrites avec la légende. 0 : rien n'est écrit.
    #[serde(default)]
    #[schemars(range(max = 5))]
    pub stars: u8,
}

/// Fichier que le worker a le droit de lire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkerInput {
    pub path: RelativePath,
    pub sha256: Sha256Hex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Budget {
    #[schemars(range(min = 67_108_864, max = MAX_SAFE_INTEGER))]
    pub max_ram_bytes: u64,
    #[schemars(range(min = 100, max = 86_400_000))]
    pub timeout_ms: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkerPolicy {
    pub mode: IdentityMode,
    pub deny_generative: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunParams {
    pub protocol_version: ProtocolV1,
    pub job_id: JobId,
    pub step: Operation,
    #[schemars(length(min = 1, max = 8))]
    pub inputs: Vec<WorkerInput>,
    /// `null` pour un aperçu ou une lecture d'informations.
    pub output: Option<RelativePath>,
    /// Taille attendue du résultat, si elle est connue.
    pub expected: Option<PixelSize>,
    pub budget: Budget,
    pub policy: WorkerPolicy,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HelloParams {
    pub protocol_version: ProtocolV1,
    /// Empreinte du programme que le cœur vient de lancer.
    pub build_hash: Sha256Hex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CancelParams {
    pub request_id: RequestId,
}

/// Du cœur vers le worker.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "method", deny_unknown_fields)]
pub enum WorkerCommand {
    #[serde(rename = "hello")]
    Hello {
        jsonrpc: JsonRpc2,
        id: RequestId,
        params: HelloParams,
    },
    #[serde(rename = "selfTest")]
    SelfTest {
        jsonrpc: JsonRpc2,
        id: RequestId,
        params: Empty,
    },
    #[serde(rename = "run")]
    Run {
        jsonrpc: JsonRpc2,
        id: RequestId,
        params: Box<RunParams>,
    },
    /// Sans réponse : l'arrêt est confirmé par l'erreur `CANCELLED` de la requête visée.
    #[serde(rename = "cancel")]
    Cancel {
        jsonrpc: JsonRpc2,
        params: CancelParams,
    },
    #[serde(rename = "shutdown")]
    Shutdown { jsonrpc: JsonRpc2, params: Empty },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PixelFormat {
    /// Rouge, vert, bleu, opacité, 8 bits chacun, sRGB.
    #[serde(rename = "rgba8-srgb")]
    Rgba8Srgb,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkerMetrics {
    #[schemars(range(max = MAX_SAFE_INTEGER))]
    pub wall_us: u64,
    #[schemars(range(max = MAX_SAFE_INTEGER))]
    pub peak_ram_bytes: Option<u64>,
}

/// Informations lues dans un fichier, avant tout décodage complet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProbeInfo {
    pub media_type: MediaType,
    /// Taille stockée, avant orientation.
    pub size: PixelSize,
    #[schemars(range(min = 1, max = 8))]
    pub exif_orientation: u32,
    pub bit_depth: BitDepth,
    pub has_alpha: bool,
    pub has_gps: bool,
    pub icc_name: Option<DisplayText>,
    /// Marque et modèle de l'appareil.
    pub camera: Option<DisplayText>,
    pub taken_at: Option<PhotoDate>,
    /// Lumière notée par l'appareil ; RAW seulement.
    #[schemars(range(min = 1000.0, max = 40_000.0))]
    pub shot_kelvin: Option<f64>,
    /// Titre, texte, auteur, droits et mots-clés écrits dans le fichier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legend: Option<Box<Legend>>,
}

/// Méthode de mesure en cours : à augmenter dès qu'une mesure change de sens.
pub const MEASURE_VERSION: u32 = 2;

/// Couleur d'une lumière, en part de son vert (sRGB linéaire).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LightColour {
    #[schemars(range(min = 0.01, max = 100.0))]
    pub red: f64,
    #[schemars(range(min = 0.01, max = 100.0))]
    pub blue: f64,
}

/// Mesures d'une photo entière, faites par calcul. Aucune personne n'est cherchée.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PhotoMetrics {
    /// Méthode de mesure. Un autre numéro : la photo se mesure de nouveau.
    #[schemars(range(min = 1))]
    pub version: u32,
    /// Netteté de la zone la plus nette, de 0 à 1 ; `null` si l'image n'a aucun détail.
    pub sharpness: Option<Unit>,
    /// Lumière moyenne perçue.
    pub brightness: Unit,
    /// Part de l'image entièrement noire.
    pub black: Unit,
    /// Part de l'image entièrement blanche.
    pub white: Unit,
    /// Lumière perçue sous laquelle se trouve 1 % de l'image, puis 99 %.
    pub low: Unit,
    pub high: Unit,
    /// Bruit des zones unies, à la taille de l'écran ; `null` s'il n'y en a pas.
    pub noise: Option<Unit>,
    /// Couleur de la lumière ; `null` si deux façons de l'estimer se contredisent.
    pub light: Option<LightColour>,
    /// Empreinte visuelle : deux photos semblables ont presque les mêmes bits.
    #[schemars(regex(pattern = "^[0-9a-f]{16}$"))]
    pub fingerprint: String,
    /// Couleur moyenne de 16 zones.
    #[schemars(regex(pattern = "^[0-9a-f]{96}$"))]
    pub colours: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum WorkerResult {
    Hello {
        protocol_version: ProtocolV1,
        build_hash: Sha256Hex,
        runtime_id: Slug,
        #[schemars(length(min = 1, max = 64))]
        operations: Vec<OperationName>,
    },
    SelfTest {
        passed: bool,
        #[schemars(length(max = 64))]
        failed_checks: Vec<Slug>,
    },
    Probe {
        info: ProbeInfo,
        metrics: WorkerMetrics,
    },
    File {
        path: RelativePath,
        /// Déclarée par le worker, recalculée par le cœur.
        sha256: Sha256Hex,
        size: PixelSize,
        metrics: WorkerMetrics,
        #[schemars(length(max = 32))]
        warning_keys: Vec<MessageKey>,
    },
    /// Agrandissement composé, avec son dosage.
    Blended {
        path: RelativePath,
        sha256: Sha256Hex,
        size: PixelSize,
        dose: Dose,
        metrics: WorkerMetrics,
    },
    /// Vignette écrite, et mesures faites pendant la même lecture.
    Thumbnail {
        path: RelativePath,
        sha256: Sha256Hex,
        size: PixelSize,
        measured: PhotoMetrics,
        metrics: WorkerMetrics,
        #[schemars(length(max = 32))]
        warning_keys: Vec<MessageKey>,
    },
    /// Profil utilisable, et le nom qu'il porte.
    Profile {
        name: Option<DisplayText>,
        metrics: WorkerMetrics,
    },
    /// Couleur moyenne d'un endroit de la photo, en sRGB linéaire.
    Sample {
        colour: [f64; 3],
        /// Part des pixels au maximum : leur teinte est perdue.
        burnt: Unit,
        /// Part de l'endroit qui montre la photo.
        covered: Unit,
        metrics: WorkerMetrics,
    },
    /// Suivi, après la fin de ligne, de `payloadBytes` octets.
    PreviewFrame {
        generation: u32,
        size: PixelSize,
        format: PixelFormat,
        #[schemars(range(min = 4, max = 268_435_456))]
        payload_bytes: u32,
        metrics: WorkerMetrics,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkerErrorData {
    pub code: ErrorCode,
    pub retryable: bool,
    /// Texte plus précis que celui du code.
    pub reason: Option<MessageKey>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerError {
    /// Plage réservée aux erreurs par JSON-RPC 2.0.
    #[schemars(range(min = -32_768, max = -32_000))]
    pub code: i32,
    /// Pour les journaux ; jamais affiché, et sans chemin.
    pub message: DisplayText,
    pub data: WorkerErrorData,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkerProgress {
    pub request_id: RequestId,
    pub phase: JobPhase,
    pub done: u32,
    #[schemars(range(min = 1))]
    pub total: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkerHeartbeat {
    pub request_id: Option<RequestId>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerSuccess {
    pub jsonrpc: JsonRpc2,
    pub id: RequestId,
    pub result: WorkerResult,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerFailure {
    pub jsonrpc: JsonRpc2,
    pub id: RequestId,
    pub error: WorkerError,
}

/// Message sans réponse attendue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "method", deny_unknown_fields)]
pub enum WorkerNotification {
    #[serde(rename = "progress")]
    Progress {
        jsonrpc: JsonRpc2,
        params: WorkerProgress,
    },
    #[serde(rename = "heartbeat")]
    Heartbeat {
        jsonrpc: JsonRpc2,
        params: WorkerHeartbeat,
    },
}

/// Du worker vers le cœur.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum WorkerMessage {
    Success(WorkerSuccess),
    Failure(WorkerFailure),
    Notification(WorkerNotification),
}

impl Development {
    fn problems(&self) -> Vec<Problem> {
        let at = |field: &str| format!("/params/step/params/development/{field}");
        let mut out = self.adjustments.problems(&at("adjustments"));
        if let Some(people) = &self.people {
            out.extend(people.problems(&at("people")));
        }
        out
    }
}

impl Contract for WorkerCommand {
    fn problems(&self) -> Vec<Problem> {
        let Self::Run { params, .. } = self else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let writes = match &params.step {
            Operation::ImageProbe(_) | Operation::ImageProfile(_) => false,
            Operation::ImageSample(p) => {
                let at = "/params/step/params/adjustments";
                out.extend(p.adjustments.problems(at));
                false
            }
            Operation::PreviewRender(p) => {
                out.extend(p.development.problems());
                false
            }
            Operation::DevelopThumbnail(p) => {
                out.extend(p.development.problems());
                true
            }
            Operation::ClassicResample(p) => {
                out.extend(p.development.problems());
                true
            }
            Operation::EnhanceHide(p) => {
                out.extend(p.development.problems());
                true
            }
            Operation::EnhanceBlend(p) => {
                out.extend(p.development.problems());
                true
            }
            Operation::ImageEncode(p) => {
                out.extend(p.rendition.problems("/params/step/params/rendition"));
                if p.stars > 5 {
                    let m = "cinq étoiles au plus";
                    out.push(Problem::new("/params/step/params/stars", m));
                }
                true
            }
            Operation::ImageDecode(_)
            | Operation::ImageThumbnail(_)
            | Operation::ImageReduce(_) => true,
        };
        if writes != params.output.is_some() {
            let m = "sortie obligatoire pour une opération qui écrit, interdite sinon";
            out.push(Problem::new("/params/output", m));
        }
        if let Some(o) = &params.output
            && params.inputs.iter().any(|i| i.path == *o)
        {
            let m = "un worker ne réécrit pas son entrée";
            out.push(Problem::new("/params/output", m));
        }
        if params.policy.mode != IdentityMode::Restoration && !params.policy.deny_generative {
            let m = "seule la Restauration peut lever l'interdiction du génératif";
            out.push(Problem::new("/params/policy/denyGenerative", m));
        }
        out
    }
}

impl Contract for WorkerMessage {
    fn problems(&self) -> Vec<Problem> {
        match self {
            Self::Success(WorkerSuccess {
                result:
                    WorkerResult::PreviewFrame {
                        size,
                        payload_bytes,
                        ..
                    },
                ..
            }) if u64::from(size.width) * u64::from(size.height) * 4
                != u64::from(*payload_bytes) =>
            {
                let m = "ne correspond pas aux dimensions annoncées";
                vec![Problem::new("/result/payloadBytes", m)]
            }
            Self::Notification(WorkerNotification::Progress { params, .. })
                if params.done > params.total =>
            {
                vec![Problem::new("/params/done", "dépasse le total")]
            }
            _ => Vec::new(),
        }
    }
}
