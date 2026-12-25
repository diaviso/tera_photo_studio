//! Personnes d'une photo : où elles sont, à quel point on en est sûr, et ce qu'il faut
//! protéger (docs 05 et 06, ADR-12). Tout doute mène à plus de protection, jamais à moins.
//!
//! Aucun modèle ne tourne ici : le moteur isolé les exécute et passe leurs sorties, que
//! cette bibliothèque traite en données non fiables. Le cœur s'en sert aussi, pour refaire
//! la décision et contrôler le masque.
//!
//! Rien n'est enregistré ni journalisé : ni visage, ni repère, ni empreinte.

pub mod again;
pub mod cover;
pub mod coverage;
pub mod faces;
pub mod found;
pub mod outline;
pub mod persons;
pub mod picture;
pub mod search;

pub use search::{analyse, check, confirmed, nobody};

/// Cette façon de chercher : modèles, lecture et décision. À changer avec l'une d'elles :
/// toutes les photos seront alors regardées de nouveau.
pub const VERSION: &str = "people-2";
