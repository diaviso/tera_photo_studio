//! Agrandissement par un modèle appris, sans jamais toucher à une personne (docs 05 et 06,
//! ADR-06). Aucun modèle n'est exécuté ici : seulement ce qui l'entoure, en calcul pur.
//!
//! 1. [`hide`] : les personnes sont remplacées par une couleur tirée du décor. Le modèle ne
//!    les voit pas.
//! 2. [`tiles`] : la photo passe par le modèle, tuile après tuile, dans le moteur isolé.
//! 3. [`blend`] : le résultat est dosé et ajouté à la référence classique, loin des personnes.
//!
//! Le moteur photo compose avec ce code ; le contrôle, dans le cœur, refait le calcul avec le
//! même et y ajoute ses propres comparaisons.

pub mod blend;
pub mod crown;
pub mod hide;
pub mod tiles;

/// Change avec tout calcul de ce crate qui change une image.
pub const VERSION: &str = "enhance-1";

/// Dosage du détail appris dès qu'une zone est protégée, et sans personne (ADR-06).
pub const ALPHA_NEAR_PEOPLE: f32 = 0.7;
pub const ALPHA_ALONE: f32 = 1.0;

/// Pixels de la photo, autour d'une zone cachée, où le modèle a pu en voir le remplissage. Il
/// regarde 18 pixels de chaque côté (mesuré) ; deux de plus pour l'image agrandie.
pub const REACH: f32 = 20.0;
