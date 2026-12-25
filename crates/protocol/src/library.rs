//! Photothèque (P2) : listes, rangement, recherche, tri, projets, albums.
//!
//! Aucun type de ce module ne contient le chemin d'un original : l'interface
//! reçoit des noms et des identifiants.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::commands::{AssetSummary, unique};
use crate::common::*;
use crate::decode::{Contract, Problem};

words! {
    /// Choix de l'utilisateur pendant le tri.
    AssetFlag { Unmarked, Picked, Rejected }
    /// Remarque de l'analyse : une suggestion, jamais une décision.
    PhotoSignal { Blurry, Dark, Bright }
    LibraryView {
        All, LastImport, Picked, Rejected,
        /// Signalées par l'analyse et pas encore décidées.
        ToCheck,
        /// L'application n'y a vu personne, et l'utilisateur ne l'a pas encore confirmé.
        NobodySeen,
        Enlarged,
        /// L'original n'est plus à sa place, ou a changé.
        Missing,
        /// Retirées de la bibliothèque, sans rien effacer.
        Removed,
    }
    AssetSort { Imported, Taken, Name, Rating, Sharpness, Format, Camera, Pixels }
    CollectionKind { Manual, Smart }
    DuplicateKind {
        /// Même contenu, à plusieurs endroits.
        Copies,
        /// Presque la même image : autre taille, autre compression, légère retouche.
        Similar,
        /// Photos prises à la suite, de la même scène.
        Series,
    }
}

dto! {
    /// Critères réunis par « et ». Un album dynamique est une demande enregistrée.
    AssetQuery {
        view: LibraryView,
        project_id: Option<ProjectId>,
        collection_id: Option<CollectionId>,
        /// Ce dossier et ses sous-dossiers.
        folder_id: Option<FolderId>,
        /// Mots cherchés dans le nom, les dossiers, les étiquettes, la note et l'appareil.
        #[schemars(length(max = 200))]
        text: String,
        /// La photo porte toutes ces étiquettes.
        #[schemars(length(max = 16))]
        tag_ids: Vec<TagId>,
        #[schemars(range(max = 5))]
        min_rating: u32,
        /// Vide : tous les choix.
        #[schemars(length(max = 3))]
        flags: Vec<AssetFlag>,
        /// Vide : sans condition ; sinon, au moins une de ces remarques.
        #[schemars(length(max = 3))]
        signals: Vec<PhotoSignal>,
        media_type: Option<MediaType>,
    }
    AssetListRequest {
        query: AssetQuery,
        sort: AssetSort,
        descending: bool,
        /// Rang de la première photo voulue.
        #[schemars(range(max = 10_000_000))]
        offset: u32,
        #[schemars(range(min = 1, max = 200))]
        limit: u32,
    }
    AssetListResponse {
        #[schemars(length(max = 200))]
        items: Vec<AssetSummary>,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        total: u64,
    }
    /// Identifiants seuls : « Tout sélectionner », ou une plage de la grille.
    AssetSelectRequest {
        query: AssetQuery,
        sort: AssetSort,
        descending: bool,
        #[schemars(range(max = 10_000_000))]
        offset: u32,
        #[schemars(range(min = 1, max = 10_000))]
        limit: u32,
    }
    AssetSelectResponse {
        #[schemars(length(max = 10_000))]
        asset_ids: Vec<AssetId>,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        total: u64,
    }
    AssetIdsRequest {
        #[schemars(length(min = 1, max = 10_000))]
        asset_ids: Vec<AssetId>,
    }

    /// Emplacement d'un original, sans son chemin.
    AssetPlace { folder_name: DisplayText, file_name: DisplayText, available: bool }
    PhotoAnalysis {
        /// `null` si l'image n'a aucun détail à juger.
        sharpness: Option<Unit>,
        brightness: Unit,
        black: Unit,
        white: Unit,
    }

    TagCount {
        tag_id: TagId,
        name: ShortName,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        count: u64,
    }
    CollectionCount { collection_id: CollectionId, count: u32 }
    ProjectCount { project_id: ProjectId, count: u32 }
    /// Ce que les photos choisies ont en commun.
    SelectionDetail {
        count: u32,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        total_bytes: u64,
        /// `null` si les photos ont des étoiles différentes.
        #[schemars(range(max = 5))]
        rating: Option<u32>,
        flag: Option<AssetFlag>,
        note: Option<NoteText>,
        #[schemars(length(max = 1000))]
        tags: Vec<TagCount>,
        #[schemars(length(max = 1000))]
        collections: Vec<CollectionCount>,
        #[schemars(length(max = 1000))]
        projects: Vec<ProjectCount>,
    }

    /// Un champ `null` reste comme il est.
    AssetAnnotateRequest {
        #[schemars(length(min = 1, max = 10_000))]
        asset_ids: Vec<AssetId>,
        #[schemars(range(max = 5))]
        rating: Option<u32>,
        flag: Option<AssetFlag>,
        note: Option<NoteText>,
    }
    AssetTagsRequest {
        #[schemars(length(min = 1, max = 10_000))]
        asset_ids: Vec<AssetId>,
        /// Créées si elles n'existent pas.
        #[schemars(length(max = 32))]
        add: Vec<ShortName>,
        #[schemars(length(max = 32))]
        remove: Vec<TagId>,
    }
    AssetCollectionsRequest {
        #[schemars(length(min = 1, max = 10_000))]
        asset_ids: Vec<AssetId>,
        collection_id: CollectionId,
        /// Dedans ou dehors.
        member: bool,
    }
    AssetProjectsRequest {
        #[schemars(length(min = 1, max = 10_000))]
        asset_ids: Vec<AssetId>,
        project_id: ProjectId,
        member: bool,
    }
    /// Résultat d'un rangement.
    ChangeReceipt {
        /// À rendre à `library.undo` ; `null` si rien n'a changé ou si c'est définitif.
        change_id: Option<ChangeId>,
        /// Photos réellement modifiées.
        changed: u32,
    }
    LibraryUndoRequest { change_id: ChangeId }

    /// Cherche les originaux déplacés dans les dossiers choisis, par leur contenu.
    AssetRelinkRequest {
        #[schemars(length(min = 1, max = 100))]
        grant_ids: Vec<GrantId>,
        /// Vide : toutes les photos introuvables.
        #[schemars(length(max = 10_000))]
        asset_ids: Vec<AssetId>,
    }
    AssetAnalyzeRequest {
        /// Vide : toutes les photos pas encore analysées.
        #[schemars(length(max = 10_000))]
        asset_ids: Vec<AssetId>,
    }

    Project {
        project_id: ProjectId,
        name: ShortName,
        note: NoteText,
        /// Croît à chaque changement ; exigée pour modifier.
        version: u32,
        archived: bool,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        photo_count: u64,
        created_at: Timestamp,
        updated_at: Timestamp,
    }
    ProjectCreateRequest { name: ShortName, note: NoteText }
    ProjectListRequest { archived: bool }
    ProjectListResponse { #[schemars(length(max = 1000))] items: Vec<Project> }
    ProjectUpdateRequest {
        project_id: ProjectId,
        expected_version: u32,
        name: ShortName,
        note: NoteText,
    }
    /// Un projet archivé disparaît des listes. Ses photos restent.
    ProjectArchiveRequest { project_id: ProjectId, expected_version: u32, archived: bool }

    Collection {
        collection_id: CollectionId,
        /// `null` : visible dans tous les projets.
        project_id: Option<ProjectId>,
        name: ShortName,
        kind: CollectionKind,
        /// Critères d'un album dynamique.
        query: Option<AssetQuery>,
        version: u32,
        #[schemars(range(max = MAX_SAFE_INTEGER))]
        photo_count: u64,
    }
    CollectionCreateRequest {
        name: ShortName,
        project_id: Option<ProjectId>,
        /// `null` : album rempli à la main.
        query: Option<AssetQuery>,
    }
    CollectionUpdateRequest {
        collection_id: CollectionId,
        expected_version: u32,
        name: ShortName,
        /// Remplace les critères d'un album dynamique ; `null` les garde.
        query: Option<AssetQuery>,
    }
    CollectionRemoveRequest { collection_id: CollectionId, expected_version: u32 }

    LibraryOverviewRequest { project_id: Option<ProjectId> }
    /// Nombre de photos de chaque vue, et de groupes de doublons.
    LibraryCounts {
        all: u32,
        last_import: u32,
        picked: u32,
        rejected: u32,
        to_check: u32,
        nobody_seen: u32,
        enlarged: u32,
        missing: u32,
        removed: u32,
        /// Photos pas encore analysées, original présent.
        unanalyzed: u32,
        copies: u32,
        similar: u32,
        series: u32,
    }
    FolderNode {
        folder_id: FolderId,
        parent_id: Option<FolderId>,
        name: DisplayText,
        /// Photos de ce dossier et de ses sous-dossiers.
        count: u32,
    }
    LibraryOverview {
        counts: LibraryCounts,
        #[schemars(length(max = 5000))]
        folders: Vec<FolderNode>,
        #[schemars(length(max = 1000))]
        collections: Vec<Collection>,
        #[schemars(length(max = 1000))]
        tags: Vec<TagCount>,
    }

    DuplicatesListRequest {
        project_id: Option<ProjectId>,
        kind: DuplicateKind,
        #[schemars(range(max = 10_000_000))]
        offset: u32,
        #[schemars(range(min = 1, max = 50))]
        limit: u32,
    }
    DuplicateGroup {
        kind: DuplicateKind,
        /// Une seule photo pour des copies exactes. La première est la meilleure.
        #[schemars(length(min = 1, max = 100))]
        assets: Vec<AssetSummary>,
        /// Endroits d'une copie exacte ; vide sinon.
        #[schemars(length(max = 100))]
        places: Vec<AssetPlace>,
    }
    DuplicatesListResponse {
        #[schemars(length(max = 50))]
        items: Vec<DuplicateGroup>,
        /// Nombre de groupes.
        total: u32,
    }
}

contracts! {
    AssetListResponse, AssetSelectResponse, SelectionDetail, ChangeReceipt, LibraryUndoRequest,
    Project, ProjectCreateRequest, ProjectListRequest, ProjectListResponse, ProjectUpdateRequest,
    ProjectArchiveRequest, Collection, CollectionRemoveRequest, LibraryOverviewRequest,
    LibraryOverview, DuplicatesListRequest, DuplicatesListResponse,
}

impl AssetQuery {
    fn problems(&self, at: &str) -> Vec<Problem> {
        let mut out = unique(&self.tag_ids, &format!("{at}/tagIds"));
        out.extend(unique(&self.flags, &format!("{at}/flags")));
        out.extend(unique(&self.signals, &format!("{at}/signals")));
        out
    }

    /// Un album ne peut pas dépendre d'un autre album ni d'un tri passager.
    fn saved_problems(&self, at: &str) -> Vec<Problem> {
        let mut out = self.problems(at);
        if self.collection_id.is_some() {
            let m = "un album dynamique ne se fonde pas sur un autre album";
            out.push(Problem::new(format!("{at}/collectionId"), m));
        }
        if self.view == LibraryView::Removed {
            let m = "un album ne montre pas les photos retirées";
            out.push(Problem::new(format!("{at}/view"), m));
        }
        out
    }
}

impl Contract for AssetListRequest {
    fn problems(&self) -> Vec<Problem> {
        self.query.problems("/query")
    }
}

impl Contract for AssetSelectRequest {
    fn problems(&self) -> Vec<Problem> {
        self.query.problems("/query")
    }
}

impl Contract for AssetIdsRequest {
    fn problems(&self) -> Vec<Problem> {
        unique(&self.asset_ids, "/assetIds")
    }
}

impl Contract for AssetAnnotateRequest {
    fn problems(&self) -> Vec<Problem> {
        let mut out = unique(&self.asset_ids, "/assetIds");
        if self.rating.is_none() && self.flag.is_none() && self.note.is_none() {
            out.push(Problem::new("/rating", "aucun changement demandé"));
        }
        out
    }
}

impl Contract for AssetTagsRequest {
    fn problems(&self) -> Vec<Problem> {
        let mut out = unique(&self.asset_ids, "/assetIds");
        out.extend(unique(&self.add, "/add"));
        out.extend(unique(&self.remove, "/remove"));
        if self.add.is_empty() && self.remove.is_empty() {
            out.push(Problem::new("/add", "aucun changement demandé"));
        }
        out
    }
}

impl Contract for AssetCollectionsRequest {
    fn problems(&self) -> Vec<Problem> {
        unique(&self.asset_ids, "/assetIds")
    }
}

impl Contract for AssetProjectsRequest {
    fn problems(&self) -> Vec<Problem> {
        unique(&self.asset_ids, "/assetIds")
    }
}

impl Contract for AssetRelinkRequest {
    fn problems(&self) -> Vec<Problem> {
        let mut out = unique(&self.grant_ids, "/grantIds");
        out.extend(unique(&self.asset_ids, "/assetIds"));
        out
    }
}

impl Contract for AssetAnalyzeRequest {
    fn problems(&self) -> Vec<Problem> {
        unique(&self.asset_ids, "/assetIds")
    }
}

impl Contract for CollectionCreateRequest {
    fn problems(&self) -> Vec<Problem> {
        let query = self.query.as_ref();
        query.map_or_else(Vec::new, |q| q.saved_problems("/query"))
    }
}

impl Contract for CollectionUpdateRequest {
    fn problems(&self) -> Vec<Problem> {
        let query = self.query.as_ref();
        query.map_or_else(Vec::new, |q| q.saved_problems("/query"))
    }
}
