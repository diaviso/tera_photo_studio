//! Provenance d'un résultat : ce qui lui a été fait, et par quoi (docs 05 et 19).
//!
//! Des opérations et des nombres, rien d'autre : ni chemin, ni nom de fichier, ni date ou
//! lieu de prise de vue, ni empreinte de la photo d'origine, ni place d'une zone, ni masque.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::adjustments::Curve;
use crate::ai_worker::Chip;
use crate::common::*;
use crate::decode::{Contract, Problem};
use crate::identity::{GuardMeasure, GuardReview, PolicyAction, ProtectedZone};

dto! {
    /// Un résultat, ou un fichier déjà exporté : un seul des deux.
    ProvenanceGetRequest {
        artifact_id: Option<ArtifactId>,
        export_id: Option<ExportId>,
    }
    /// Programme qui a calculé l'image. Le contrôle a ensuite refait tout le calcul.
    ProvenanceEngine { name: Slug, version: DisplayText, sha256: Sha256Hex }
    ProvenanceOperation {
        /// Réglage, nommé comme dans la recette ; `provenance.raw_developed` : lecture d'un
        /// RAW ; `provenance.enlarged` ou `provenance.reduced` : changement de taille, dont la
        /// valeur est le rapport des largeurs ; `provenance.enhanced` : détail appris, dont la
        /// valeur est la part ajoutée.
        key: MessageKey,
        /// Classe du doc 19 ; `null` pour le cadrage, commun à toute l'image.
        class: Option<OperationClass>,
        /// Rang d'une zone dessinée à la main ; `null` : toute la photo.
        #[schemars(range(min = 1, max = 16))]
        zone: Option<u32>,
        /// `null` : réglage mis en marche, ou décrit par sa courbe.
        value: Option<f64>,
        /// Valeur appliquée sur les personnes délimitées, quand elle est plus douce.
        on_people: Option<f64>,
        curve: Option<Curve>,
        /// Table de couleurs utilisée.
        table_sha256: Option<Sha256Hex>,
    }
    /// Modèle appris qui a ajouté du détail loin des personnes, et comment il a été dosé.
    ProvenanceLearnt {
        model: Slug,
        name: DisplayText,
        version: DisplayText,
        /// `null` : modèle d'un service externe, qui ne donne pas son empreinte.
        sha256: Option<Sha256Hex>,
        /// Classe du doc 19.
        class: OperationClass,
        /// Facteur propre du modèle ; la méthode classique amène ensuite à la taille voulue.
        #[schemars(range(min = 1, max = 8))]
        scale: u32,
        /// Puce de cet ordinateur qui a calculé toute l'image ; `null` : service externe.
        chip: Option<Chip>,
        /// Service externe qui a reçu une copie de l'image, sans ses informations.
        service: Option<ProvenanceService>,
        /// Pourquoi le processeur a remplacé la puce graphique.
        chip_fallback: Option<MessageKey>,
        /// Curseur de l'utilisateur.
        strength: Unit,
        /// Part du détail appris réellement ajoutée.
        alpha: Unit,
        /// Netteté du décor juste autour des personnes, rapportée à la méthode classique ;
        /// `null` : personne, ou trop peu de décor pour la mesurer.
        seam: Option<f64>,
        /// Écart type du grain ajouté au décor, en valeurs perçues.
        grain: f64,
    }
    ProvenanceService { name: DisplayText, endpoint: DisplayText, sent_at: Timestamp }
    ProvenanceGuard {
        policy_version: Slug,
        identity_mode: IdentityMode,
        coverage: CoverageState,
        zone: ProtectedZone,
        verdict: GuardVerdict,
        action: PolicyAction,
        #[schemars(length(max = 32))]
        reason_keys: Vec<MessageKey>,
        #[schemars(length(max = 16))]
        measures: Vec<GuardMeasure>,
        review: Option<GuardReview>,
        checked_at: Timestamp,
    }
    /// Fichier exporté, relu et comparé au résultat.
    ProvenanceFile {
        sha256: Sha256Hex,
        format: OutputFormat,
        bit_depth: BitDepth,
        /// JPEG seulement.
        #[schemars(range(min = 1, max = 100))]
        quality: Option<u32>,
        color: OutputColor,
        /// Taille du fichier, marges comprises.
        size: PixelSize,
        /// Bords coupés ou marges ajoutées pour tenir dans un format exact ; `null` : aucun.
        frame: Option<Fit>,
        /// Vrai si un filigrane a été posé, jamais sur une personne protégée.
        watermark: bool,
        verdict: GuardVerdict,
    }
    /// La même phrase, pour qui lit le fichier sans l'application.
    ProvenanceStatement { fr: DisplayText, en: DisplayText }
    ProvenanceReport {
        format: ProvenanceFormat,
        schema_version: SchemaV1,
        application: DisplayText,
        /// Date du calcul du résultat.
        created_at: Timestamp,
        /// Taille de la photo redressée.
        original_size: PixelSize,
        final_size: PixelSize,
        /// Lecture du RAW, puis réglages dans l'ordre alphabétique, puis changement de taille.
        #[schemars(length(max = 512))]
        operations: Vec<ProvenanceOperation>,
        /// `null` : résultat fait avant la 0.4, qui ne le notait pas.
        engine: Option<ProvenanceEngine>,
        guard: ProvenanceGuard,
        /// `null` : aucun modèle appris n'a touché l'image.
        learnt: Option<ProvenanceLearnt>,
        /// Un modèle appris était demandé, et la méthode classique l'a remplacé : pourquoi.
        classic_because: Option<MessageKey>,
        /// Vrai si une IA a pu inventer un détail.
        invented_details: bool,
        statement: ProvenanceStatement,
        file: Option<ProvenanceFile>,
    }
}

contracts! { ProvenanceReport }

impl Contract for ProvenanceGetRequest {
    fn problems(&self) -> Vec<Problem> {
        if self.artifact_id.is_some() == self.export_id.is_some() {
            let m = "un résultat ou un fichier exporté, pas les deux";
            return vec![Problem::new("/exportId", m)];
        }
        Vec::new()
    }
}
