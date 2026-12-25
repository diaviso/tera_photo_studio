//! Calculs normatifs sur les images. Le moteur isolé les exécute, le contrôle
//! d'export les refait dans un autre processus : une seule écriture des règles.

pub mod color;
pub mod develop;
pub mod geometry;
pub mod lut;
pub mod mask;
pub mod pick;
pub mod raster;
pub mod repair;
pub mod resample;
pub mod shield;
pub mod spatial;
pub mod stamp;
pub mod tone;
pub mod view;
pub mod white;

use std::{fmt, io};

/// Rend `true` pour continuer, `false` pour arrêter. Reçoit les lignes faites et le total.
pub type Progress<'a> = &'a mut dyn FnMut(u32, u32) -> bool;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// Donnée incohérente ; le texte est fixe, sans valeur reçue.
    Invalid(&'static str),
    Cancelled,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "lecture ou écriture impossible : {}", e.kind()),
            Self::Invalid(m) => f.write_str(m),
            Self::Cancelled => f.write_str("annulé"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
