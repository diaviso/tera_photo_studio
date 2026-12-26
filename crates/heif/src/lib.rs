//! Photos HEIC des iPhone (ADR-03, ADR-26).
//!
//! La structure du fichier est lue ici : taille, sens, profil, date et légende. Les pixels sont
//! lus par Windows, si ses deux extensions sont installées ; aucun décodeur HEVC n'est livré.
//! Tout se passe dans le moteur isolé.

mod container;
mod windows;

pub use container::{Photo, is_heif, read};
pub use windows::{Pixels, decode, support};

/// Ce qui manque à Windows pour lire une photo HEIC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// Les fonctions multimédias, absentes des éditions « N » de Windows.
    Media,
    /// L'extension « HEIF Image Extension ».
    Image,
    /// L'extension « HEVC Video Extensions ».
    Video,
    /// Les deux extensions : dites ensemble, pour ne pas découvrir la seconde après la première.
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Un HEIF que l'application ne sait pas lire juste.
    Unsupported,
    Damaged,
    Memory,
    Missing(Missing),
}

pub type Result<T> = std::result::Result<T, Error>;
