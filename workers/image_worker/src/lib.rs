//! Moteur photo isolé. Il ouvre des fichiers venus de n'importe où : il tourne
//! donc sans réseau, sans accès aux originaux ni au catalogue (ADR-04).

mod codec;
mod exif;
mod icc;
mod measure;
mod ops;
mod serve;

pub use ops::measure_file;
pub use serve::serve;

use std::fmt;

use tp_protocol::common::ErrorCode;

/// Erreur rendue au cœur. Le texte est fixe : ni chemin, ni contenu de fichier.
#[derive(Debug)]
pub struct Failure {
    pub code: ErrorCode,
    pub message: &'static str,
}

pub type Result<T> = std::result::Result<T, Failure>;

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message)
    }
}

pub(crate) fn unsupported(message: &'static str) -> Failure {
    let code = ErrorCode::FormatUnsupported;
    Failure { code, message }
}

pub(crate) fn damaged(message: &'static str) -> Failure {
    let code = ErrorCode::InvalidInput;
    Failure { code, message }
}

pub(crate) fn internal(message: &'static str) -> Failure {
    let code = ErrorCode::Internal;
    Failure { code, message }
}

impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        let (code, message) = match e.kind() {
            std::io::ErrorKind::StorageFull => (ErrorCode::OutOfSpace, "disque plein"),
            std::io::ErrorKind::NotFound => (ErrorCode::NotFound, "fichier de travail absent"),
            std::io::ErrorKind::PermissionDenied => (ErrorCode::PermissionDenied, "accès refusé"),
            _ => (ErrorCode::Internal, "lecture ou écriture impossible"),
        };
        Self { code, message }
    }
}

impl From<tp_image_core::Error> for Failure {
    fn from(e: tp_image_core::Error) -> Self {
        match e {
            tp_image_core::Error::Io(e) => e.into(),
            tp_image_core::Error::Invalid(m) => damaged(m),
            tp_image_core::Error::Cancelled => Self {
                code: ErrorCode::Cancelled,
                message: "annulé",
            },
        }
    }
}
