//! Réglages, place occupée et sauvegardes (P2).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::commands::{CollisionPolicy, unique};
use crate::common::*;
use crate::decode::{Contract, Problem};
use crate::library::AssetSort;

words! {
    Theme { Auto, Dark, Light }
    /// `auto` : la langue de Windows.
    Language { Auto, Fr, En }
    Motion { Full, Less }
    /// Fond derrière la photo : toujours neutre, pour ne pas fausser les couleurs.
    Backdrop { Black, Grey, White }
    /// `expert` montre les mesures, empreintes et options avancées.
    DetailLevel { Simple, Expert }
    LibraryLayout { Grid, List }
    TileSize { Small, Medium, Large }
    SettingsSection { Display, Library, Resources, Export, Backup }
    /// Pourquoi la copie a été faite. `before_restore` : le catalogue qu'une sauvegarde a remplacé.
    BackupKind { Daily, Migration, Manual, BeforeRestore }
    /// Taille du texte et des boutons, en plus de l'échelle de Windows.
    TextSize { Usual, Large, Larger, Largest }
}

/// Plus petite place acceptée pour les images de travail : une grande photo et son résultat.
pub const MIN_STORE: u64 = 2 << 30;
/// Plus petite mémoire où le moteur photo sait encore travailler.
pub const MIN_MEMORY: u64 = 2 << 30;

fn usual() -> TextSize {
    TextSize::Usual
}

fn yes() -> bool {
    true
}

dto! {
    DisplaySettings {
        theme: Theme,
        language: Language,
        motion: Motion,
        backdrop: Backdrop,
        detail: DetailLevel,
        #[serde(default = "usual")]
        text_size: TextSize,
        /// Raccourcis d'une seule touche. Faux : les lettres et les chiffres ne font rien hors d'un champ.
        #[serde(default = "yes")]
        letters: bool,
    }
    LibrarySettings {
        layout: LibraryLayout,
        tile_size: TileSize,
        sort: AssetSort,
        descending: bool,
        /// Importer un dossier prend aussi ses sous-dossiers.
        subfolders: bool,
    }
    ResourceSettings {
        /// Place des images de travail ; `null` : selon le disque.
        #[schemars(range(min = 2_147_483_648u64, max = MAX_SAFE_INTEGER))]
        store_limit_bytes: Option<u64>,
        /// Mémoire accordée au moteur photo ; `null` : les trois quarts de celle de l'ordinateur.
        #[serde(default)]
        #[schemars(range(min = 2_147_483_648u64, max = MAX_SAFE_INTEGER))]
        engine_memory_bytes: Option<u64>,
        /// L'IA n'utilise jamais la puce graphique.
        #[serde(default)]
        processor_only: bool,
    }
    /// Choix proposés à l'ouverture du panneau d'export.
    ExportSettings {
        format: OutputFormat,
        #[schemars(range(min = 60, max = 100))]
        quality: u32,
        color: OutputColor,
        /// PNG seulement ; un JPEG reste en 8 bits.
        bit_depth: BitDepth,
        metadata: MetadataPolicy,
        collision: CollisionPolicy,
        /// Un rapport de provenance accompagne chaque fichier.
        #[serde(default)]
        provenance: bool,
    }
    BackupSettings {
        /// Une copie par jour d'utilisation.
        daily: bool,
        /// Copies automatiques gardées.
        #[schemars(range(min = 3, max = 30))]
        keep: u32,
    }
    Settings {
        /// Faux jusqu'à la fin de l'accueil.
        welcomed: bool,
        display: DisplaySettings,
        library: LibrarySettings,
        resources: ResourceSettings,
        export: ExportSettings,
        backup: BackupSettings,
    }
    /// Une section est remplacée en entier ; `null` la laisse comme elle est.
    SettingsUpdateRequest {
        welcomed: Option<bool>,
        display: Option<DisplaySettings>,
        library: Option<LibrarySettings>,
        resources: Option<ResourceSettings>,
        export: Option<ExportSettings>,
        backup: Option<BackupSettings>,
    }
    /// Remet les valeurs d'origine de ces sections, et d'elles seules.
    SettingsResetRequest {
        #[schemars(length(min = 1, max = 5))]
        sections: Vec<SettingsSection>,
    }

    StorageInfo {
        /// Images de travail : elles se recalculent.
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        work_bytes: u64,
        /// Place accordée en ce moment, réglée ou automatique.
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        work_limit_bytes: u64,
        /// Place libre sur le disque des images de travail.
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        free_bytes: u64,
        /// `null` : dossier d'origine, dans le profil Windows.
        work_folder: Option<DisplayText>,
        /// Le dossier choisi est absent : celui d'origine sert à sa place.
        work_folder_missing: bool,
        /// Catalogue et vignettes.
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        catalog_bytes: u64,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        backup_bytes: u64,
    }
    /// `null` : dossier d'origine. Le cœur est à rouvrir ensuite.
    StorageMoveRequest { grant_id: Option<GrantId> }

    Backup {
        backup_id: BackupId,
        kind: BackupKind,
        created_at: Timestamp,
        app_version: DisplayText,
        #[schemars(range(min = 1))]
        schema_version: u32,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        size_bytes: u64,
        photo_count: u32,
        project_count: u32,
        sha256: Sha256Hex,
    }
    BackupCreateRequest {
        /// `null` : à côté du catalogue.
        destination_grant_id: Option<GrantId>,
    }
    BackupListResponse { #[schemars(length(max = 200))] items: Vec<Backup> }
    /// Une copie de la liste, ou le dossier d'une copie choisi par l'utilisateur.
    BackupVerifyRequest { backup_id: Option<BackupId>, grant_id: Option<GrantId> }
    /// Simulation : rien n'est restauré.
    BackupVerifyResponse {
        backup: Option<Backup>,
        intact: bool,
        /// Pourquoi la copie est refusée.
        reason_key: Option<MessageKey>,
        /// Photos de la copie absentes du catalogue actuel.
        only_in_backup: u32,
        /// Photos du catalogue actuel absentes de la copie.
        only_now: u32,
    }
    BackupRevealRequest { backup_id: BackupId }
}

contracts! {
    DisplaySettings, LibrarySettings, ResourceSettings, ExportSettings, BackupSettings,
    Settings, StorageInfo, StorageMoveRequest, Backup, BackupCreateRequest, BackupListResponse,
    BackupVerifyResponse, BackupRevealRequest,
}

impl Contract for SettingsUpdateRequest {
    fn problems(&self) -> Vec<Problem> {
        let empty = self.welcomed.is_none()
            && self.display.is_none()
            && self.library.is_none()
            && self.resources.is_none()
            && self.export.is_none()
            && self.backup.is_none();
        if empty {
            vec![Problem::new("/welcomed", "aucun changement demandé")]
        } else {
            Vec::new()
        }
    }
}

impl Contract for SettingsResetRequest {
    fn problems(&self) -> Vec<Problem> {
        unique(&self.sections, "/sections")
    }
}

impl Contract for BackupVerifyRequest {
    fn problems(&self) -> Vec<Problem> {
        if self.backup_id.is_some() == self.grant_id.is_some() {
            let m = "une copie de la liste ou un dossier choisi, pas les deux";
            return vec![Problem::new("/backupId", m)];
        }
        Vec::new()
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            welcomed: false,
            display: DisplaySettings {
                theme: Theme::Dark,
                language: Language::Auto,
                motion: Motion::Full,
                backdrop: Backdrop::Black,
                detail: DetailLevel::Simple,
                text_size: TextSize::Usual,
                letters: true,
            },
            library: LibrarySettings {
                layout: LibraryLayout::Grid,
                tile_size: TileSize::Medium,
                sort: AssetSort::Imported,
                descending: true,
                subfolders: true,
            },
            resources: ResourceSettings {
                store_limit_bytes: None,
                engine_memory_bytes: None,
                processor_only: false,
            },
            export: ExportSettings {
                format: OutputFormat::Jpeg,
                quality: 92,
                color: OutputColor::Srgb,
                bit_depth: BitDepth::Eight,
                metadata: MetadataPolicy::WithoutGps,
                collision: CollisionPolicy::Rename,
                provenance: false,
            },
            backup: BackupSettings {
                daily: true,
                keep: 7,
            },
        }
    }
}
