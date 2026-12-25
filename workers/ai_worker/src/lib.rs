//! Moteur d'analyse isolé : il cherche les personnes d'une photo et dessine ce qu'il faut
//! protéger. Il exécute une bibliothèque et des modèles écrits par d'autres : il tourne donc
//! sans réseau, sans accès aux originaux ni au catalogue (ADR-04).

mod engine;
mod probe;
mod serve;
pub mod upscaler;

pub use engine::Engine;
pub use serve::serve;

use std::fmt;
use std::io::{self, ErrorKind};

use tp_protocol::common::ErrorCode;

/// Erreur rendue au cœur. Le texte est fixe : ni chemin, ni contenu de fichier.
#[derive(Clone, Copy, Debug)]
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

pub(crate) fn refused(message: &'static str) -> Failure {
    let code = ErrorCode::InvalidInput;
    Failure { code, message }
}

impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Self {
        let (code, message) = match e.kind() {
            ErrorKind::StorageFull => (ErrorCode::OutOfSpace, "disque plein"),
            ErrorKind::NotFound => (ErrorCode::NotFound, "fichier de travail absent"),
            ErrorKind::PermissionDenied => (ErrorCode::PermissionDenied, "accès refusé"),
            ErrorKind::AlreadyExists => (ErrorCode::InvalidInput, "la sortie existe déjà"),
            ErrorKind::UnexpectedEof => (ErrorCode::InvalidInput, "image de travail incomplète"),
            _ => (ErrorCode::Internal, "lecture ou écriture impossible"),
        };
        Self { code, message }
    }
}

impl From<tp_image_core::Error> for Failure {
    fn from(e: tp_image_core::Error) -> Self {
        match e {
            tp_image_core::Error::Io(e) => e.into(),
            tp_image_core::Error::Invalid(m) => refused(m),
            tp_image_core::Error::Cancelled => Self {
                code: ErrorCode::Cancelled,
                message: "annulé",
            },
        }
    }
}
