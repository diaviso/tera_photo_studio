//! Erreurs du cœur. Chacune porte la clé d'un texte que l'interface sait afficher.

use std::io;

use tp_protocol::common::{ApiError, ErrorCode, MessageKey};
use tp_protocol::worker::WorkerErrorData;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub code: ErrorCode,
    pub key: &'static str,
}

pub type Result<T> = std::result::Result<T, Fault>;

/// Raisons données par le moteur photo, et le texte qui les explique.
const REASONS: &[(&str, &str)] = &[
    ("import.raw_unknown", "files.raw_unknown"),
    ("import.raw_absent", "files.raw_absent"),
    ("import.heic_media", "files.heic_media"),
    ("import.heic_image", "files.heic_image"),
    ("import.heic_video", "files.heic_video"),
    ("import.heic_both", "files.heic_both"),
    ("import.heic_unusual", "files.heic_unusual"),
    ("import.print_colours", "files.print_colours"),
    ("import.separate_planes", "files.separate_planes"),
    ("import.unusual_colours", "files.unusual_colours"),
    ("import.unusual_depth", "files.unusual_depth"),
    ("import.animated", "files.animated"),
    ("import.too_large", "files.too_large"),
    ("import.not_a_profile", "files.not_a_profile"),
];

impl Fault {
    pub const fn new(code: ErrorCode, key: &'static str) -> Self {
        Self { code, key }
    }

    pub const fn invalid(key: &'static str) -> Self {
        Self::new(ErrorCode::InvalidInput, key)
    }

    pub const fn missing(key: &'static str) -> Self {
        Self::new(ErrorCode::NotFound, key)
    }

    pub const CANCELLED: Self = Self::new(ErrorCode::Cancelled, "errors.cancelled");
    /// Un travail plus pressé attend : celui-ci reprendra où il en est.
    pub const LATER: Self = Self::new(ErrorCode::Cancelled, "errors.later");
    /// Pause prise entre deux fichiers.
    pub const PAUSED: Self = Self::new(ErrorCode::Cancelled, "errors.paused");
    pub const ENGINE: Self = Self::new(ErrorCode::Internal, "errors.engine_stopped");
    pub const SPACE: Self = Self::new(ErrorCode::OutOfSpace, "errors.out_of_space");

    /// Le moteur ne démarre pas, quelle que soit la photo.
    pub const BLOCKED: Self = Self::new(ErrorCode::EngineUnavailable, "errors.engine_blocked");
    pub const REPLACED: Self = Self::new(ErrorCode::EngineUnavailable, "errors.engine_replaced");

    /// La photo suivante échouerait aussi, ou l'utilisateur a dit d'arrêter : le travail
    /// s'arrête là, sans accuser les photos.
    pub fn stops_all(&self) -> bool {
        [Self::CANCELLED, Self::SPACE, Self::BLOCKED, Self::REPLACED].contains(self)
    }

    /// Une nouvelle tentative, sans rien changer, peut réussir.
    pub fn transient(&self) -> bool {
        matches!(self.code, ErrorCode::Internal | ErrorCode::Timeout)
    }

    pub fn api(&self) -> ApiError {
        ApiError {
            code: self.code,
            message_key: MessageKey(self.key.into()),
            retryable: self.transient() || self.code == ErrorCode::OutOfSpace,
            safe_details: Default::default(),
        }
    }

    /// Erreur annoncée par le moteur photo.
    pub fn from_worker(e: &WorkerErrorData) -> Self {
        let reason = e.reason.as_ref().map(|r| r.0.as_str());
        // Une raison inconnue ne passe pas : l'écran n'aurait pas de texte pour elle.
        let known = REASONS.iter().find(|(r, _)| Some(*r) == reason);
        let key = known.map_or_else(
            || match e.code {
                ErrorCode::FormatUnsupported => "files.unsupported",
                ErrorCode::InvalidInput => "files.damaged",
                ErrorCode::OutOfSpace => "errors.out_of_space",
                ErrorCode::Cancelled => "errors.cancelled",
                _ => "errors.engine_failed",
            },
            |k| k.1,
        );
        Self::new(e.code, key)
    }
}

impl From<io::Error> for Fault {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::StorageFull => Self::SPACE,
            io::ErrorKind::NotFound => Self::missing("errors.file_missing"),
            io::ErrorKind::PermissionDenied => {
                Self::new(ErrorCode::PermissionDenied, "errors.access_denied")
            }
            _ => Self::new(ErrorCode::Internal, "errors.disk"),
        }
    }
}

impl From<rusqlite::Error> for Fault {
    fn from(e: rusqlite::Error) -> Self {
        match e.sqlite_error_code() {
            Some(rusqlite::ErrorCode::DiskFull) => Self::SPACE,
            _ => Self::new(ErrorCode::Internal, "errors.catalog"),
        }
    }
}

impl From<serde_json::Error> for Fault {
    fn from(_: serde_json::Error) -> Self {
        Self::new(ErrorCode::Internal, "errors.catalog")
    }
}

impl From<tp_image_core::Error> for Fault {
    fn from(e: tp_image_core::Error) -> Self {
        match e {
            tp_image_core::Error::Io(e) => e.into(),
            tp_image_core::Error::Cancelled => Self::CANCELLED,
            tp_image_core::Error::Invalid(_) => Self::new(ErrorCode::Internal, "errors.work_file"),
        }
    }
}
