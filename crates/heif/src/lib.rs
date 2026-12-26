//! Photos HEIC des iPhone (ADR-26).
//!
//! La structure du fichier est lue ici : taille, sens, profil, date, légende et place des
//! tuiles. libde265, dans une DLL séparée, décompresse chaque tuile ; l'assemblage et les
//! couleurs sont faits ici. Tout se passe dans le moteur isolé.

mod container;
mod hevc;
mod pixels;

pub use container::{Coded, Photo, is_heif, read};
pub use hevc::Library;
pub use pixels::Pixels;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Un HEIF que l'application ne sait pas lire juste.
    Unsupported,
    Damaged,
    Memory,
}

pub type Result<T> = std::result::Result<T, Error>;
