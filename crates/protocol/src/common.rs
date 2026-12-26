//! Types partagés par tous les contrats.

use std::collections::BTreeMap;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use uuid::Uuid;

use crate::decode::Problem;

const UUID: &str = "^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$";
/// Plus grand entier que JavaScript représente exactement.
pub const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

macro_rules! ids {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
        #[serde(transparent)]
        pub struct $name(#[schemars(with = "String", regex(pattern = UUID))] pub Uuid);

        impl $name {
            /// Nouvel identifiant aléatoire.
            pub fn random() -> Self {
                Self(Uuid::new_v4())
            }
        }
    )*};
}

ids! {
    /// Photo du catalogue.
    AssetId,
    /// Projet.
    ProjectId,
    /// Version immuable d'une recette.
    RevisionId,
    /// Variante d'une photo.
    VariantId,
    /// Image produite : référence, candidat, maître ou rendu.
    ArtifactId,
    /// Travail de la file.
    JobId,
    /// Lot.
    BatchId,
    /// Plan figé, de lot ou d'export.
    PlanId,
    /// Fichier exporté.
    ExportId,
    /// Accès accordé par une boîte de choix de Windows.
    GrantId,
    /// Consentement accordé.
    ConsentId,
    /// Verdict d'un contrôle.
    GuardId,
    /// Aperçu demandé.
    PreviewId,
    /// Profil ICC ou LUT importé.
    ColorProfileId,
    /// Filigrane enregistré.
    WatermarkId,
    /// Suit une action de bout en bout.
    CorrelationId,
    /// Requête envoyée à un worker.
    RequestId,
    /// Album.
    CollectionId,
    CohortId,
    /// Étiquette.
    TagId,
    /// Dossier contenant des originaux.
    FolderId,
    /// Rangement que l'on peut annuler.
    ChangeId,
    /// Copie de sûreté du catalogue.
    BackupId,
    /// Installation d'un modèle.
    ModelTaskId,
    /// Envoi d'une image à un service externe.
    RemoteTaskId,
    /// Serveur d'outils externe.
    McpServerId,
}

macro_rules! texts {
    ($($(#[$doc:meta])* $name:ident($min:literal..=$max:literal, $pattern:expr)),* $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
        #[serde(transparent)]
        pub struct $name(#[schemars(length(min = $min, max = $max), regex(pattern = $pattern))] pub String);
    )*};
}

texts! {
    /// Empreinte SHA-256, en hexadécimal minuscule.
    Sha256Hex(64..=64, "^[0-9a-f]{64}$"),
    /// Nom technique court : preset, workflow, profil, politique.
    Slug(1..=64, r"^[a-z0-9]+(?:[._-][a-z0-9]+)*$"),
    /// Clé d'un texte traduit par l'interface.
    MessageKey(1..=96, r"^[a-z0-9_]+(?:\.[a-z0-9_]+)*$"),
    /// Date et heure UTC.
    Timestamp(20..=24, r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{3})?Z$"),
    /// Adresse HTTPS.
    HttpsUrl(12..=2048, r"^https://[A-Za-z0-9.-]+\.[A-Za-z]{2,}(?:[/?#][!-~]*)?$"),
    /// Texte affiché, sans caractère de contrôle.
    DisplayText(1..=500, r"^[^\u0000-\u001f\u007f]*$"),
    /// Description facultative, sur une ligne. Peut être vide.
    BlurbText(0..=500, r"^[^\u0000-\u001f\u007f]*$"),
    /// Nom donné par l'utilisateur : ni vide, ni bordé d'espaces.
    ShortName(1..=120, r"^[^\s\u0000-\u001f\u007f](?:[^\u0000-\u001f\u007f]*[^\s\u0000-\u001f\u007f])?$"),
    /// Texte libre, sur plusieurs lignes. Peut être vide.
    NoteText(0..=4000, r"^[^\u0000-\u0008\u000b-\u001f\u007f]*$"),
    /// Texte de licence complet.
    LongText(1..=40_000, r"^[^\u0000-\u0008\u000b-\u001f\u007f]*$"),
    /// Version d'un modèle : aussi un nom de dossier.
    ModelRelease(1..=64, "^[0-9A-Za-z](?:[0-9A-Za-z._-]*[0-9A-Za-z])?$"),
    /// Date de prise de vue, à l'heure de l'appareil.
    PhotoDate(19..=19, r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}$"),
    /// Position de lecture d'une liste, opaque pour l'interface.
    Cursor(1..=256, "^[A-Za-z0-9_-]+$"),
    /// Mois du calendrier, en temps universel.
    CalendarMonth(7..=7, r"^\d{4}-(?:0[1-9]|1[0-2])$"),
    /// Version de l'application : trois nombres.
    AppVersion(5..=20, r"^(?:0|[1-9]\d{0,4})\.(?:0|[1-9]\d{0,4})\.(?:0|[1-9]\d{0,4})$"),
    /// Nom de fichier simple, sans dossier.
    PlainFile(1..=100, r"^[0-9A-Za-z][0-9A-Za-z_-]*(?:\.[0-9A-Za-z_-]+)*$"),
    /// Type de média.
    MediaType(3..=64, "^[a-z]+/[a-z0-9.+-]+$"),
}

/// Chemin relatif au dossier de travail d'un worker, séparé par `/`.
///
/// Le type refuse lui-même tout ce qui permettrait de sortir du dossier.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RelativePath(String);

impl JsonSchema for RelativePath {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "RelativePath".into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "minLength": 1,
            "maxLength": 200,
            "pattern": r"^[A-Za-z0-9_][A-Za-z0-9_.-]*(?:/[A-Za-z0-9_][A-Za-z0-9_.-]*)*$",
            "description": "Chemin relatif au dossier de travail d'un worker, séparé par `/`."
        })
    }
}

impl RelativePath {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<RelativePath> for String {
    fn from(p: RelativePath) -> Self {
        p.0
    }
}

impl TryFrom<String> for RelativePath {
    type Error = &'static str;

    fn try_from(path: String) -> Result<Self, Self::Error> {
        let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-');
        if path.is_empty() || path.len() > 200 {
            return Err("longueur de chemin refusée");
        }
        for part in path.split('/') {
            // Exclut `..`, les noms cachés, les segments vides, les lecteurs et les flux NTFS.
            if !part.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
                || !part.chars().all(allowed)
                || part.ends_with('.')
            {
                return Err("segment de chemin refusé");
            }
            if is_reserved_windows_name(part) {
                return Err("nom réservé par Windows");
            }
        }
        Ok(Self(path))
    }
}

/// `CON`, `NUL`, `COM1`… avec ou sans extension.
pub fn is_reserved_windows_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let stem = stem.to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    let mut chars = stem.chars();
    let port: String = chars.by_ref().take(3).collect();
    let digit = chars.next();
    (port == "COM" || port == "LPT")
        && chars.next().is_none()
        && matches!(digit, Some('0'..='9' | '¹' | '²' | '³'))
}

macro_rules! constants {
    ($($(#[$doc:meta])* $name:ident = $value:expr, $ty:ty),* $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct $name;

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                let v: $ty = $value;
                v.serialize(s)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let v = serde_json::Value::deserialize(d)?;
                if v == serde_json::json!($value) {
                    Ok(Self)
                } else {
                    Err(de::Error::custom("valeur constante attendue"))
                }
            }
        }

        impl JsonSchema for $name {
            fn inline_schema() -> bool {
                true
            }
            fn schema_name() -> std::borrow::Cow<'static, str> {
                stringify!($name).into()
            }
            fn json_schema(_: &mut SchemaGenerator) -> Schema {
                json_schema!({ "const": $value })
            }
        }
    )*};
}

constants! {
    /// Version du protocole : 1.
    ProtocolV1 = 1, u32,
    /// Version de schéma d'un fichier durable : 1.
    SchemaV1 = 1, u32,
    /// `true`.
    True = true, bool,
    /// `false`.
    False = false, bool,
    /// Version de JSON-RPC.
    JsonRpc2 = "2.0", &str,
    /// Un preset hérite toujours du mode de la photo.
    Inherit = "inherit", &str,
    /// Espace de travail (ADR-02).
    LinearSrgbUnbounded = "linear-srgb-unbounded", &str,
    /// Reconnaît un rapport de provenance.
    ProvenanceFormat = "teraphoto-provenance", &str,
}

/// Objet vide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Empty {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidInput,
    NotFound,
    PermissionDenied,
    SourceChanged,
    FormatUnsupported,
    ModelUnavailable,
    EngineUnavailable,
    LicenseBlocked,
    GpuOom,
    OutOfSpace,
    GuardRejected,
    ReviewRequired,
    ConsentRequired,
    BudgetExceeded,
    Network,
    RateLimit,
    RemoteUnknown,
    Cancelled,
    Timeout,
    ProtocolMismatch,
    Internal,
}

/// Valeur simple, sans chemin ni donnée personnelle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum SafeValue {
    Flag(bool),
    Number(f64),
    Text(#[schemars(length(max = 200))] String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ApiError {
    pub code: ErrorCode,
    pub message_key: MessageKey,
    pub retryable: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[schemars(extend("maxProperties" = 16))]
    pub safe_details: BTreeMap<String, SafeValue>,
}

/// Réponse en échec à une commande.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ApiFailure {
    pub protocol_version: ProtocolV1,
    pub correlation_id: CorrelationId,
    pub ok: False,
    pub error: ApiError,
}

/// Réponse réussie à une commande.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ApiSuccess<T> {
    pub protocol_version: ProtocolV1,
    pub correlation_id: CorrelationId,
    pub ok: True,
    pub data: T,
}

/// Mode de protection (doc 05). Jamais fourni par un preset ou un workflow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum IdentityMode {
    #[default]
    Strict,
    Pro,
    Restoration,
    Documentary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GuardVerdict {
    Pass,
    Review,
    Reject,
}

/// État de couverture des personnes (ADR-12).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CoverageState {
    Confirmed,
    Reliable,
    NoneFound,
    Uncertain,
}

/// Classe d'une opération (doc 19).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum OperationClass {
    A,
    B,
    C,
    D,
    E,
}

/// Facteur d'agrandissement proposé : 2, 3, 4 ou 8.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub enum ScaleFactor {
    X2,
    X3,
    X4,
    X8,
}

impl From<ScaleFactor> for u32 {
    fn from(f: ScaleFactor) -> Self {
        match f {
            ScaleFactor::X2 => 2,
            ScaleFactor::X3 => 3,
            ScaleFactor::X4 => 4,
            ScaleFactor::X8 => 8,
        }
    }
}

impl TryFrom<u32> for ScaleFactor {
    type Error = &'static str;

    fn try_from(v: u32) -> Result<Self, Self::Error> {
        match v {
            2 => Ok(Self::X2),
            3 => Ok(Self::X3),
            4 => Ok(Self::X4),
            8 => Ok(Self::X8),
            _ => Err("facteur non proposé"),
        }
    }
}

impl JsonSchema for ScaleFactor {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "ScaleFactor".into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "enum": [2, 3, 4, 8], "description": "Facteur d'agrandissement proposé." })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Image entière dans le cadre.
    Contain,
    /// Cadre rempli, recadrage affiché.
    Cover,
    /// Image entière, bandes ajoutées.
    Pad,
}

/// Taille demandée.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum DimensionSpec {
    Scale {
        factor: ScaleFactor,
    },
    LongEdge {
        #[schemars(range(min = 16, max = 65535))]
        pixels: u32,
    },
    Box {
        #[schemars(range(min = 16, max = 65535))]
        width: u32,
        #[schemars(range(min = 16, max = 65535))]
        height: u32,
        fit: Fit,
        /// Couleur des bandes, avec `pad`. Absente : blanc.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        paper: Option<Paper>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    White,
    Black,
}

/// Dimensions d'une image, en pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PixelSize {
    #[schemars(range(min = 1, max = 1_000_000))]
    pub width: u32,
    #[schemars(range(min = 1, max = 1_000_000))]
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArtifactRef {
    pub artifact_id: ArtifactId,
    pub sha256: Sha256Hex,
    pub size: PixelSize,
    pub revision_id: RevisionId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    Jpeg,
    Png,
    Tiff,
    Webp,
}

/// Bits par canal : 8 ou 16.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub enum BitDepth {
    Eight,
    Sixteen,
}

impl From<BitDepth> for u32 {
    fn from(d: BitDepth) -> Self {
        match d {
            BitDepth::Eight => 8,
            BitDepth::Sixteen => 16,
        }
    }
}

impl TryFrom<u32> for BitDepth {
    type Error = &'static str;

    fn try_from(v: u32) -> Result<Self, Self::Error> {
        match v {
            8 => Ok(Self::Eight),
            16 => Ok(Self::Sixteen),
            _ => Err("profondeur non prise en charge"),
        }
    }
}

impl JsonSchema for BitDepth {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "BitDepth".into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "enum": [8, 16], "description": "Bits par canal." })
    }
}

/// Espace couleur du fichier exporté.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum OutputColor {
    Srgb,
    DisplayP3,
    AdobeRgb,
    Prophoto,
    /// Profil importé par l'utilisateur.
    #[serde(rename_all = "camelCase")]
    Custom {
        profile_id: ColorProfileId,
    },
}

/// Informations de prise de vue conservées dans le fichier exporté.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MetadataPolicy {
    /// Tout sauf la position GPS.
    #[default]
    WithoutGps,
    All,
    None,
}

/// Un rendu demandé. Chaque rendu reçoit son propre contrôle (doc 05).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RenditionSpec {
    /// `null` : taille du maître.
    pub dimension: Option<DimensionSpec>,
    pub upscale_only: bool,
    pub format: OutputFormat,
    pub bit_depth: BitDepth,
    /// JPEG et WebP seulement. WebP sans qualité : sans perte.
    #[schemars(range(min = 1, max = 100))]
    pub quality: Option<u32>,
    pub color: OutputColor,
    pub metadata: MetadataPolicy,
    pub watermark_id: Option<WatermarkId>,
}

impl RenditionSpec {
    pub fn problems(&self, at: &str) -> Vec<Problem> {
        let mut out = Vec::new();
        let lossy = matches!(self.format, OutputFormat::Jpeg | OutputFormat::Webp);
        let optional = self.format == OutputFormat::Webp;
        if lossy && self.bit_depth == BitDepth::Sixteen {
            let m = "JPEG et WebP n'existent qu'en 8 bits";
            out.push(Problem::new(format!("{at}/bitDepth"), m));
        }
        if self.color == OutputColor::Prophoto && self.bit_depth == BitDepth::Eight {
            let m = "ProPhoto demande 16 bits";
            out.push(Problem::new(format!("{at}/bitDepth"), m));
        }
        if lossy != self.quality.is_some() && !optional {
            let m = "la qualité est obligatoire en JPEG, interdite en PNG et TIFF";
            out.push(Problem::new(format!("{at}/quality"), m));
        }
        out
    }
}

/// Fraction entre 0 et 1.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Unit(#[schemars(range(min = 0.0, max = 1.0))] pub f64);
