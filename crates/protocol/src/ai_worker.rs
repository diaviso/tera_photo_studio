//! Protocole avec le moteur d'analyse isolé, `tp-ai-engine` : JSON-RPC 2.0, une ligne par
//! message, comme [`crate::worker`].
//!
//! Le cœur ne croit pas ce moteur : il recalcule l'empreinte du masque, le relit, et refait
//! la décision à partir des zones rendues (`tp_people::check`).
//!
//! Les zones rendues sont éphémères : ni catalogue, ni journal (doc 05).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::*;
use crate::decode::{Contract, Problem};
use crate::worker::{
    Budget, CancelParams, HelloParams, WorkerFailure, WorkerInput, WorkerMetrics,
    WorkerNotification,
};

/// Marge ajoutée autour d'une tête, en part de sa taille : jamais moins.
pub const MIN_MARGIN: f64 = 0.12;
/// Zones rendues au plus. Bien au-delà, la photo est de toute façon incertaine.
pub const MAX_ZONES: usize = 500;

/// Chemin absolu sur un disque de l'ordinateur, donné par le cœur : `C:\…`. Sans
/// préfixe `\\?\`, ni partage réseau.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct LocalPath(
    #[schemars(
        length(min = 4, max = 1024),
        regex(pattern = r#"^[A-Za-z]:\\[^\u0000-\u001f"*/:<>?|]+$"#)
    )]
    pub String,
);

impl LocalPath {
    /// Chaque dossier du chemin a un vrai nom : pas de retour en arrière.
    fn is_plain(&self) -> bool {
        let mut parts = self.0.split('\\').skip(1);
        parts.all(|p| !p.is_empty() && !p.ends_with(['.', ' ']))
    }
}

words! {
    /// Ce qu'un modèle cherche. Chaque rôle a un seul modèle connu et un seul décodeur.
    ModelRole {
        /// Visages, par YuNet.
        FacesYunet,
        /// Visages, par BlazeFace pleine portée.
        FacesBlazeface,
        /// Personnes entières, par YOLOX.
        Persons,
        /// Cheveux, peau et vêtements autour d'une tête, par MediaPipe.
        HeadParts,
    }

    /// Où en est un fichier que le moteur devait charger.
    LoadState {
        Ready,
        /// Fichier absent ou illisible.
        Missing,
        /// Empreinte ou forme différente de celle attendue : jamais chargé.
        Refused,
        /// Le chargement a échoué.
        Failed,
    }

    /// Où l'utilisateur veut que le modèle calcule.
    ChipChoice {
        /// La puce graphique la plus rapide, sinon le processeur.
        Auto,
        Processor,
    }

    ChipKind {
        Graphics,
        Processor,
    }
}

dto! {
    /// Bibliothèque de calcul. Jamais celle du système : seulement ce fichier.
    RuntimeFile {
        path: LocalPath,
        sha256: Sha256Hex,
    }

    ModelFile {
        role: ModelRole,
        /// Dans le dossier des modèles.
        path: RelativePath,
        sha256: Sha256Hex,
    }

    /// Prépare les modèles, une seule fois par moteur. Tout modèle nommé ici compte : s'il
    /// manque ou tombe en panne, aucune photo n'est `RELIABLE`.
    LoadParams {
        runtime: RuntimeFile,
        /// Dossier lu, jamais écrit.
        folder: LocalPath,
        #[schemars(length(min = 1, max = 4))]
        models: Vec<ModelFile>,
        /// Fils de calcul du processeur.
        #[schemars(range(min = 1, max = 16))]
        threads: u32,
    }

    /// Essaie un modèle qui rend une image, avant de le déclarer prêt : un carré connu, deux
    /// fois, au processeur. Rien n'en reste chargé.
    TryParams {
        runtime: RuntimeFile,
        /// Dossier lu, jamais écrit.
        folder: LocalPath,
        path: RelativePath,
        sha256: Sha256Hex,
        /// Côté du carré d'essai, en pixels.
        #[schemars(range(min = 16, max = 1024))]
        side: u32,
        #[schemars(range(min = 1, max = 16))]
        threads: u32,
    }

    ModelStatus {
        role: ModelRole,
        state: LoadState,
    }

    /// Modèle d'agrandissement, contrôlé par le cœur et de nouveau par le moteur.
    UpscalerFile {
        path: LocalPath,
        sha256: Sha256Hex,
        /// Pixels rendus pour un pixel lu, de chaque côté.
        #[schemars(range(min = 1, max = 8))]
        scale: u32,
        /// Pixels que le modèle regarde autour d'un point.
        #[schemars(range(min = 0, max = 128))]
        look: u32,
        /// Côté imposé par le modèle ; `null` : il accepte toutes les tailles.
        #[schemars(range(min = 64, max = 1024))]
        side: Option<u32>,
    }

    /// Prépare un modèle d'agrandissement, une seule fois par moteur. Un moteur ainsi préparé
    /// ne cherche pas de personnes.
    PrepareParams {
        runtime: RuntimeFile,
        model: UpscalerFile,
        chip: ChipChoice,
        /// Fils de calcul du processeur.
        #[schemars(range(min = 1, max = 16))]
        threads: u32,
    }

    /// Puce qui a réellement calculé.
    Chip {
        kind: ChipKind,
        /// Fabricant, tel que Windows le donne.
        maker: Option<DisplayText>,
    }

    /// Agrandit une photo d'où les personnes ont déjà été retirées.
    EnlargeParams {
        /// Taille exacte du résultat, calculée par le cœur.
        target: PixelSize,
    }

    PeopleParams {
        /// Marge autour des têtes, en part de leur taille.
        #[schemars(range(min = 0.12, max = 2.0))]
        margin: f64,
    }

    AiRunParams {
        protocol_version: ProtocolV1,
        job_id: JobId,
        step: AiOperation,
        /// Recherche des personnes : photo entière, redressée, non recadrée, au format de
        /// travail, réduite à 4096 pixels au plus. Agrandissement : photo développée, sans les
        /// personnes, préparée par le moteur photo.
        input: WorkerInput,
        /// Masque ou image à écrire.
        output: RelativePath,
        budget: Budget,
    }

    /// Visage ou personne trouvés, en fractions de la photo entière. Peut dépasser du cadre.
    FoundZone {
        #[schemars(range(min = -2.0, max = 3.0))]
        x: f64,
        #[schemars(range(min = -2.0, max = 3.0))]
        y: f64,
        #[schemars(range(min = 0.000_001, max = 4.0))]
        width: f64,
        #[schemars(range(min = 0.000_001, max = 4.0))]
        height: f64,
        /// Confiance du détecteur.
        #[schemars(range(min = 0.0, max = 1.0))]
        score: f64,
    }

    /// Masque écrit par le moteur, au format `TPSHIELD`.
    MaskFile {
        path: RelativePath,
        /// Déclarée par le moteur, recalculée par le cœur.
        sha256: Sha256Hex,
        /// Cellules de la carte.
        size: PixelSize,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum AiOperationName {
    #[serde(rename = "people.detect")]
    PeopleDetect,
    #[serde(rename = "image.enlarge")]
    ImageEnlarge,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "operation", content = "params", deny_unknown_fields)]
pub enum AiOperation {
    #[serde(rename = "people.detect")]
    PeopleDetect(PeopleParams),
    #[serde(rename = "image.enlarge")]
    ImageEnlarge(EnlargeParams),
}

/// Du cœur vers le moteur.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "method", deny_unknown_fields)]
pub enum AiCommand {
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
    #[serde(rename = "load")]
    Load {
        jsonrpc: JsonRpc2,
        id: RequestId,
        params: Box<LoadParams>,
    },
    #[serde(rename = "try")]
    Try {
        jsonrpc: JsonRpc2,
        id: RequestId,
        params: Box<TryParams>,
    },
    #[serde(rename = "prepare")]
    Prepare {
        jsonrpc: JsonRpc2,
        id: RequestId,
        params: Box<PrepareParams>,
    },
    #[serde(rename = "run")]
    Run {
        jsonrpc: JsonRpc2,
        id: RequestId,
        params: Box<AiRunParams>,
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum AiResult {
    Hello {
        protocol_version: ProtocolV1,
        build_hash: Sha256Hex,
        runtime_id: Slug,
        #[schemars(length(min = 1, max = 16))]
        operations: Vec<AiOperationName>,
    },
    /// Sans modèle : le moteur sait décoder, décider et dessiner un masque.
    SelfTest {
        passed: bool,
        #[schemars(length(max = 64))]
        failed_checks: Vec<Slug>,
    },
    /// Un fichier absent n'est pas une erreur : les photos seront seulement incertaines.
    Loaded {
        runtime: LoadState,
        #[schemars(length(min = 1, max = 4))]
        models: Vec<ModelStatus>,
    },
    /// Ce que l'essai a donné. Le cœur juge.
    Tried {
        runtime: LoadState,
        model: LoadState,
        /// Taille rendue ; `null` si le modèle n'a pas répondu par une image.
        output: Option<PixelSize>,
        /// Aucune valeur infinie ou absente.
        finite: bool,
        /// Deux passages rendent exactement les mêmes valeurs.
        repeatable: bool,
        /// Écart moyen avec le carré donné, une fois ramené à sa taille : 0 pour la même
        /// image. `null` s'il ne se mesure pas.
        #[schemars(range(min = 0.0, max = 1_000_000.0))]
        drift: Option<f64>,
        /// Durée du second passage.
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        elapsed_us: u64,
    },
    /// Le modèle est prêt sur cette puce, ou ne l'est pas du tout.
    Prepared {
        runtime: LoadState,
        model: LoadState,
        chip: Option<Chip>,
        /// Pourquoi le processeur remplace la puce graphique, en clé de texte.
        fallback: Option<MessageKey>,
    },
    /// Image apprise écrite, jamais à moitié.
    Enlarged {
        path: RelativePath,
        /// Déclarée par le moteur, recalculée par le cœur.
        sha256: Sha256Hex,
        size: PixelSize,
        /// Puce qui a calculé toute l'image.
        chip: Chip,
        fallback: Option<MessageKey>,
        #[schemars(range(min = 1))]
        tiles: u32,
        metrics: WorkerMetrics,
    },
    People {
        /// Jamais `CONFIRMED` : seul l'utilisateur confirme.
        state: CoverageState,
        /// Pourquoi la photo est incertaine, en clés de texte.
        #[schemars(length(max = 16))]
        reasons: Vec<MessageKey>,
        /// Du plus sûr au moins sûr.
        #[schemars(length(max = 500))]
        faces: Vec<FoundZone>,
        #[schemars(length(max = 500))]
        persons: Vec<FoundZone>,
        /// État de chaque modèle après cette photo.
        #[schemars(length(max = 4))]
        models: Vec<ModelStatus>,
        mask: MaskFile,
        metrics: WorkerMetrics,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AiSuccess {
    pub jsonrpc: JsonRpc2,
    pub id: RequestId,
    pub result: AiResult,
}

/// Du moteur vers le cœur.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum AiMessage {
    Success(AiSuccess),
    Failure(WorkerFailure),
    Notification(WorkerNotification),
}

/// Les deux sens, pour le fichier de schéma.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum AiExchange {
    Command(AiCommand),
    Message(AiMessage),
}

/// Un rôle ne figure qu'une fois.
fn repeated(mut roles: impl Iterator<Item = ModelRole>) -> bool {
    let mut seen = std::collections::HashSet::new();
    !roles.all(|r| seen.insert(r))
}

impl Contract for AiCommand {
    fn problems(&self) -> Vec<Problem> {
        let mut out = Vec::new();
        match self {
            Self::Load { params, .. } => {
                for (at, path) in [
                    ("/params/runtime/path", &params.runtime.path),
                    ("/params/folder", &params.folder),
                ] {
                    if !path.is_plain() {
                        out.push(Problem::new(at, "chemin détourné"));
                    }
                }
                if repeated(params.models.iter().map(|m| m.role)) {
                    out.push(Problem::new("/params/models", "rôle nommé deux fois"));
                }
            }
            Self::Try { params, .. } => {
                for (at, path) in [
                    ("/params/runtime/path", &params.runtime.path),
                    ("/params/folder", &params.folder),
                ] {
                    if !path.is_plain() {
                        out.push(Problem::new(at, "chemin détourné"));
                    }
                }
            }
            Self::Prepare { params, .. } => {
                for (at, path) in [
                    ("/params/runtime/path", &params.runtime.path),
                    ("/params/model/path", &params.model.path),
                ] {
                    if !path.is_plain() {
                        out.push(Problem::new(at, "chemin détourné"));
                    }
                }
            }
            Self::Run { params, .. } if params.output == params.input.path => {
                let m = "un moteur ne réécrit pas son entrée";
                out.push(Problem::new("/params/output", m));
            }
            _ => {}
        }
        out
    }
}

impl Contract for AiMessage {
    fn problems(&self) -> Vec<Problem> {
        let mut out = Vec::new();
        match self {
            Self::Success(AiSuccess {
                result:
                    AiResult::People {
                        state,
                        reasons,
                        faces,
                        persons,
                        models,
                        ..
                    },
                ..
            }) => {
                let nothing = faces.is_empty() && persons.is_empty();
                let coherent = match state {
                    CoverageState::Confirmed => false,
                    CoverageState::Reliable => reasons.is_empty() && !faces.is_empty(),
                    CoverageState::NoneFound => reasons.is_empty() && nothing,
                    CoverageState::Uncertain => !reasons.is_empty(),
                };
                if !coherent {
                    let m = "état contredit par les zones ou les raisons";
                    out.push(Problem::new("/result/state", m));
                }
                if repeated(models.iter().map(|m| m.role)) {
                    out.push(Problem::new("/result/models", "rôle nommé deux fois"));
                }
            }
            Self::Success(AiSuccess {
                result: AiResult::Loaded { models, .. },
                ..
            }) if repeated(models.iter().map(|m| m.role)) => {
                out.push(Problem::new("/result/models", "rôle nommé deux fois"));
            }
            Self::Success(AiSuccess {
                result: AiResult::Prepared { model, chip, .. },
                ..
            }) if (*model == LoadState::Ready) != chip.is_some() => {
                out.push(Problem::new(
                    "/result/chip",
                    "puce sans modèle prêt, ou l'inverse",
                ));
            }
            Self::Notification(WorkerNotification::Progress { params, .. })
                if params.done > params.total =>
            {
                out.push(Problem::new("/params/done", "dépasse le total"));
            }
            _ => {}
        }
        out
    }
}
