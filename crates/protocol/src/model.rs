//! Manifeste d'un modèle d'IA (doc 06, ADR-11).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{
    DisplayText, HttpsUrl, MAX_SAFE_INTEGER, ModelRelease, OperationClass, SchemaV1, Sha256Hex,
    Slug,
};
use crate::decode::{Contract, Problem};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModelKind {
    SuperResolution,
    Denoise,
    Restoration,
    Inpainting,
    FaceDetection,
    PersonDetection,
    Segmentation,
}

impl ModelKind {
    /// Un modèle d'analyse ne produit aucun pixel de l'image finale.
    pub fn is_analysis(self) -> bool {
        matches!(
            self,
            Self::FaceDetection | Self::PersonDetection | Self::Segmentation
        )
    }
}

/// Seul format accepté : aucun fichier capable d'exécuter du code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ModelFormat {
    Onnx,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelArtifact {
    pub source_url: HttpsUrl,
    #[schemars(range(min = 1, max = MAX_SAFE_INTEGER))]
    pub size_bytes: u64,
    pub sha256: Sha256Hex,
    pub format: ModelFormat,
}

/// Droit établi par une preuve, ou inconnu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Right {
    Yes,
    No,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelLicenses {
    pub code: DisplayText,
    pub weights: DisplayText,
    pub redistribution: Right,
    pub commercial_use: Right,
    pub source: HttpsUrl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum TargetOs {
    #[serde(rename = "windows-x64")]
    WindowsX64,
}

/// Moteur de calcul (ADR-05).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Cpu,
    Directml,
    Openvino,
    TensorrtRtx,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelCompatibility {
    #[schemars(length(min = 1, max = 4))]
    pub os: Vec<TargetOs>,
    #[schemars(
        length(max = 96),
        regex(pattern = r"^[a-z0-9]+(?:[._-][a-z0-9]+)*@[0-9A-Za-z.+-]+$")
    )]
    pub runtime_pack: String,
    #[schemars(length(min = 1, max = 8))]
    pub providers: Vec<Provider>,
    #[schemars(range(min = 1, max = 1_048_576))]
    pub min_vram_mb: Option<u32>,
    #[schemars(range(min = 1, max = 1_048_576))]
    pub min_ram_mb: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum InputColor {
    #[serde(rename = "srgb")]
    Srgb,
    #[serde(rename = "linear-srgb")]
    LinearSrgb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum InputRange {
    #[serde(rename = "0..1")]
    ZeroOne,
    #[serde(rename = "0..255")]
    ZeroMax8,
}

/// Où le modèle peut agir.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AllowedZone {
    AnalysisOnly,
    OutsideProtectedOnly,
    RestorationWithConsent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelCapabilities {
    /// Facteurs d'agrandissement ; vide si sans objet.
    #[schemars(length(max = 8), inner(range(min = 1, max = 16)))]
    pub scales: Vec<u32>,
    #[schemars(length(min = 1, max = 4), inner(range(min = 1, max = 4)))]
    pub channels: Vec<u32>,
    pub input_color: InputColor,
    pub input_range: InputRange,
    #[schemars(range(min = 16, max = 8192))]
    pub max_tile: u32,
    /// Largeur et hauteur d'une tuile en sont des multiples. Égal à `maxTile` : le modèle
    /// n'accepte que cette taille.
    #[schemars(range(min = 1, max = 8192))]
    pub tile_multiple: u32,
    #[schemars(range(min = 0, max = 1024))]
    pub overlap: u32,
    /// C ou D (doc 19) ; `null` pour un modèle d'analyse.
    pub operation_class: Option<OperationClass>,
    #[schemars(length(min = 1, max = 3))]
    pub identity_modes: Vec<AllowedZone>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelSelfTest {
    pub fixture_id: Slug,
    pub tolerance_profile: Slug,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelOrigin {
    pub publisher: DisplayText,
    #[schemars(length(min = 7, max = 64), regex(pattern = "^[0-9A-Za-z._-]+$"))]
    pub revision: String,
    /// Signature détachée du catalogue ; `null` avant signature.
    pub signature: Option<DisplayText>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelManifest {
    pub schema_version: SchemaV1,
    pub model_id: Slug,
    pub release: ModelRelease,
    pub kind: ModelKind,
    pub artifact: ModelArtifact,
    pub licenses: ModelLicenses,
    pub compatibility: ModelCompatibility,
    pub capabilities: ModelCapabilities,
    pub self_test: ModelSelfTest,
    pub origin: ModelOrigin,
}

impl Contract for ModelManifest {
    fn problems(&self) -> Vec<Problem> {
        let mut out = Vec::new();
        let caps = &self.capabilities;
        let class_ok = match caps.operation_class {
            None => self.kind.is_analysis(),
            Some(OperationClass::C | OperationClass::D) => !self.kind.is_analysis(),
            Some(_) => false,
        };
        if !class_ok {
            let m = "classe C ou D pour un modèle qui produit des pixels, null pour une analyse";
            out.push(Problem::new("/capabilities/operationClass", m));
        }
        let analysis_only = caps.identity_modes == [AllowedZone::AnalysisOnly];
        let has_analysis = caps.identity_modes.contains(&AllowedZone::AnalysisOnly);
        if self.kind.is_analysis() != analysis_only || has_analysis != analysis_only {
            let m = "`analysis_only` va seul, et seulement avec un modèle d'analyse";
            out.push(Problem::new("/capabilities/identityModes", m));
        }
        if self.kind == ModelKind::SuperResolution && caps.scales.is_empty() {
            let m = "un modèle d'agrandissement déclare au moins un facteur";
            out.push(Problem::new("/capabilities/scales", m));
        }
        if !caps.max_tile.is_multiple_of(caps.tile_multiple) {
            let m = "la plus grande tuile est un multiple de la taille demandée";
            out.push(Problem::new("/capabilities/tileMultiple", m));
        }
        if caps.overlap * 2 >= caps.max_tile {
            let m = "le recouvrement doit rester inférieur à une demi-tuile";
            out.push(Problem::new("/capabilities/overlap", m));
        }
        out
    }
}

impl ModelManifest {
    /// Ce qui empêche de livrer ce modèle avec l'application (ADR-11).
    pub fn bundling_problems(&self) -> Vec<Problem> {
        let mut out = Vec::new();
        for (at, right) in [
            ("/licenses/redistribution", self.licenses.redistribution),
            ("/licenses/commercialUse", self.licenses.commercial_use),
        ] {
            if right != Right::Yes {
                out.push(Problem::new(at, "droit non établi : livraison interdite"));
            }
        }
        if self.origin.signature.is_none() {
            out.push(Problem::new("/origin/signature", "signature absente"));
        }
        out
    }
}
