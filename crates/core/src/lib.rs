//! Cœur de l'application : catalogue, travaux, contrôles, exports.
//!
//! Seul le cœur connaît les chemins des photos et décide de ce qui sort. La
//! fenêtre l'interroge par [`Core::call`] ; le moteur photo travaille pour lui
//! dans un dossier isolé.

mod analyze;
mod backup;
mod batch_report;
mod bench;
mod cohorts;
mod commands;
mod coverage;
mod db;
mod duplicates;
mod engine;
mod enhance;
mod export;
mod extensions;
mod fault;
mod finder;
mod flow_run;
mod flows;
mod guard;
mod hub;
mod icc;
mod import;
mod jobs;
mod library;
mod link;
mod marks;
mod mcp;
mod mode;
mod names;
mod organize;
mod pause;
mod people;
mod places;
mod policy;
mod presets;
mod preview;
mod profiles;
mod provenance;
mod reading;
mod recipe;
mod restore;
mod services;
mod settings;
mod sheet;
mod size;
mod store;
mod suggest;
mod support;
mod time;
mod updates;
mod upscale;
mod variants;
mod white;
mod words;

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs::{self, File};
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use rusqlite::Connection;
use tp_platform::sandbox::{Access, Sandbox};
use tp_protocol::commands::{GrantKind, PickerPurpose};
use tp_protocol::common::*;
use tp_protocol::events::{CatalogChanged, CatalogScope, EventBody, EventMessage};
use tp_protocol::settings::{Language, Settings};

use engine::Launcher;
use fault::{Fault, Result};

/// Ce que le cœur demande à la fenêtre qui l'héberge.
pub trait Host: Send + Sync + 'static {
    /// Boîte de choix de Windows. Vide si l'utilisateur annule.
    fn pick(&self, purpose: PickerPurpose, multiple: bool) -> Vec<PathBuf>;
    fn emit(&self, event: &EventMessage);
    /// Copie les pixels d'une demande dans la mémoire partagée ; rend leur position.
    fn show(&self, generation: u32, pixels: &[u8]) -> Option<u32>;
    /// Montre un fichier dans l'Explorateur.
    fn reveal(&self, file: &Path);
    /// Boîte de Windows, jamais la page (ADR-04). Vrai seulement si l'utilisateur accepte ;
    /// fermer la boîte est un refus.
    fn confirm(&self, question: &Question<'_>, language: Language) -> bool;
    /// Lance cet installateur, déjà vérifié et accepté, puis ferme l'application.
    fn install(&self, installer: &Path) -> std::io::Result<()>;
    /// Boîte d'identification de Windows, où l'utilisateur colle la clé de ce service. La page
    /// n'en voit rien. `None` : il a fermé la boîte.
    fn secret(&self, service: &str, language: Language) -> std::io::Result<Option<Secret>>;
}

pub use db::SCHEMA;
pub use finder::{Detector, shipped_models};
pub use hub::{Hub, Internet, Lent, Reply, SignedCatalog, Web, catalogue};
pub use import::photo_extensions;
pub use link::Shipped;
pub use mode::Question;
pub use people::People;
pub use restore::Rescue;
pub use updates::Updates;
/// De quoi signer et lire une annonce de mise à jour hors de l'application.
pub mod update_notice {
    pub use crate::updates::{SignedNotice, open, signed_message};
}
pub use services::{Ask, Got, Lost, Outside, Secret, Vault, Wire};

pub struct Config {
    /// Dossier de données de l'application.
    pub data: PathBuf,
    /// Moteur photo.
    pub worker: Shipped,
    /// Lecteur RAW, à côté du moteur photo.
    pub raw: Option<Shipped>,
    /// Lecteur HEIC, au même endroit.
    pub heic: Option<Shipped>,
    /// Moteur d'analyse. Absent : chaque photo reste entièrement protégée.
    pub detector: Option<Detector>,
    /// Catalogue des modèles à installer. Absent : seul l'import d'un fichier reste possible.
    pub hub: Option<Hub>,
    /// Mises à jour signées. Absent : aucune n'est proposée.
    pub updates: Option<Updates>,
    /// Dossier des modèles d'agrandissement. Absent, ou sans le bon fichier : méthode classique.
    pub upscalers: Option<PathBuf>,
    /// Réseau et coffre des services externes. Absents : ils n'existent pas, réglage ou non.
    pub outside: Option<Outside>,
    pub version: String,
    /// Place accordée aux images de travail. `None` : selon le disque.
    pub store_limit: Option<u64>,
}

/// L'application ne peut pas démarrer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartError {
    AlreadyOpen,
    CatalogDamaged,
    CatalogTooRecent,
    /// La mise à niveau du catalogue a échoué ; l'ancien est intact.
    Upgrade,
    Folder,
    Sandbox,
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl std::error::Error for StartError {}

/// Nom de l'identité isolée, visible dans Windows.
const SANDBOX: &str = "TeraPhoto.Studio.ImageWorker";

struct Granted {
    path: PathBuf,
    kind: GrantKind,
    expires: i64,
}

struct Folders {
    /// Seul dossier ouvert au moteur : `work/jobs` et `work/store`.
    work: PathBuf,
    thumbs: PathBuf,
    /// Masques des personnes : ils ne quittent pas l'ordinateur.
    masks: PathBuf,
    /// Modèles installés, un dossier par version.
    models: PathBuf,
    log: PathBuf,
    data: PathBuf,
    backups: PathBuf,
}

pub(crate) struct Inner {
    config: Config,
    folders: Folders,
    launcher: Launcher,
    host: Box<dyn Host>,
    db: Mutex<Connection>,
    grants: Mutex<HashMap<GrantId, Granted>>,
    /// Drapeau d'annulation de chaque travail en cours.
    running: Mutex<HashMap<JobId, Arc<AtomicBool>>>,
    /// Appels d’outils externes que l’écran peut annuler.
    calls: Mutex<HashMap<CorrelationId, Arc<AtomicBool>>>,
    /// Images de travail utilisées en ce moment : jamais effacées.
    pinned: Mutex<HashMap<ArtifactId, u32>>,
    masks: people::Masks,
    enhancer: Mutex<enhance::Enhancer>,
    /// Photos en cours de décodage : une seule fois à la fois.
    decoding: Mutex<HashSet<AssetId>>,
    decoded: Condvar,
    previews: Mutex<preview::Requests>,
    preview_wake: Condvar,
    /// Des vignettes ne montrent plus la recette courante.
    thumbs_due: AtomicBool,
    /// Compte les réveils de la file, pour n'en manquer aucun.
    work_count: Mutex<u64>,
    work_wake: Condvar,
    settings: Mutex<Settings>,
    /// Rangements que l'on peut encore annuler, du plus ancien au plus récent.
    undo: Mutex<Vec<organize::Undo>>,
    groups: Mutex<duplicates::Cache>,
    /// Une seule copie du catalogue à la fois.
    saving: Mutex<()>,
    /// Une seule question à l'écran à la fois.
    asking: Mutex<()>,
    /// Originaux dont la présence est à vérifier.
    to_look: Mutex<Vec<AssetId>>,
    look_wake: Condvar,
    /// Photo ouverte à l'écran : la recherche des personnes commence par elle.
    wanted: Mutex<Option<AssetId>>,
    /// Des photos sont arrivées depuis le dernier regard de cette recherche.
    people_due: AtomicBool,
    /// Croît à chaque changement du catalogue.
    revision: AtomicU64,
    sequence: Mutex<u64>,
    stopping: AtomicBool,
    hub: hub::State,
    /// Mise à jour trouvée par la dernière vérification.
    update: Mutex<Option<updates::Found>>,
    /// Diagnostic que l'utilisateur vient de relire.
    diagnostic: Mutex<String>,
    log: Mutex<()>,
    _lock: File,
}

pub struct Core {
    inner: Arc<Inner>,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Une seule application à la fois dans ce dossier de données.
fn hold(data: &Path) -> std::result::Result<File, StartError> {
    let mut options = File::options();
    let options = options.write(true).create(true).truncate(false);
    let held = options
        .share_mode(0)
        .open(data.join("catalog").join("lock"));
    held.map_err(|_| StartError::AlreadyOpen)
}

impl Core {
    pub fn start(config: Config, host: Box<dyn Host>) -> std::result::Result<Self, StartError> {
        let folder = |_| StartError::Folder;
        let data = config.data.clone();
        let mut folders = Folders {
            work: data.join("work"),
            thumbs: data.join("catalog").join("thumbs"),
            masks: data.join("catalog").join("masks"),
            models: data.join("models"),
            log: data.join("logs"),
            data: data.clone(),
            backups: data.join("backups"),
        };
        for f in [&folders.thumbs, &folders.masks, &folders.log, &folders.work] {
            fs::create_dir_all(f).map_err(folder)?;
        }
        let held = hold(&data)?;
        restore::apply(&folders.catalog()).map_err(folder)?;
        let files = db::Files {
            catalog: folders.catalog(),
            backups: folders.backups.clone(),
        };
        let connection = db::open(&files, &config.version)?;
        let sandbox = Sandbox::open(SANDBOX).map_err(|_| StartError::Sandbox)?;
        let sandbox = Arc::new(sandbox);
        // Accordé avant de créer les sous-dossiers : ils en héritent.
        sandbox
            .grant(&folders.work, Access::WriteFolder)
            .map_err(|_| StartError::Sandbox)?;
        // Dossier choisi absent ou refusé : celui d'origine sert en attendant.
        if let Some(chosen) = settings::work_folder(&connection)
            && chosen.is_dir()
            && sandbox.grant(&chosen, Access::WriteFolder).is_ok()
        {
            folders.work = chosen;
        }
        let _ = settings::clear_old_folders(&connection, &folders.work);
        let memory = (tp_platform::system::memory() / 4 * 3).max(2 << 30);
        let settings = settings::load(&connection);
        let wanted = settings.resources.engine_memory_bytes;
        let launcher = Launcher {
            program: config.worker.clone(),
            raw: config.raw.clone(),
            heic: config.heic.clone(),
            sandbox,
            folder: folders.work.clone(),
            max_memory: wanted.map_or(memory, |w| w.min(memory)),
        };
        let inner = Arc::new(Inner {
            config,
            folders,
            launcher,
            host,
            settings: Mutex::new(settings),
            undo: Mutex::default(),
            groups: Mutex::default(),
            saving: Mutex::default(),
            asking: Mutex::default(),
            to_look: Mutex::default(),
            look_wake: Condvar::new(),
            wanted: Mutex::default(),
            people_due: AtomicBool::new(false),
            revision: AtomicU64::new(1),
            db: Mutex::new(connection),
            grants: Mutex::default(),
            running: Mutex::default(),
            calls: Mutex::default(),
            pinned: Mutex::default(),
            masks: people::Masks::default(),
            enhancer: Mutex::default(),
            decoding: Mutex::default(),
            decoded: Condvar::new(),
            previews: Mutex::default(),
            preview_wake: Condvar::new(),
            thumbs_due: AtomicBool::new(true),
            work_count: Mutex::default(),
            work_wake: Condvar::new(),
            sequence: Mutex::default(),
            stopping: AtomicBool::new(false),
            hub: hub::State::default(),
            update: Mutex::default(),
            diagnostic: Mutex::default(),
            log: Mutex::default(),
            _lock: held,
        });
        inner.recover().map_err(|_| StartError::CatalogDamaged)?;
        inner.write_log("start", "");
        let (catalog, backups) = (inner.folders.catalog(), &inner.folders.backups);
        if let Err(e) = restore::settle(&catalog, backups, &inner.config.version) {
            inner.write_log("backup.restore", e.key);
        }
        if let Err(e) = inner.sweep_updates() {
            inner.write_log("updates.sweep", e.key);
        }
        let models = inner.prepare_models().and_then(|()| inner.recover_models());
        if let Err(e) = models {
            inner.write_log("models.recover", e.key);
        }
        let threads = Mutex::new(inner.spawn_threads());
        Ok(Self { inner, threads })
    }

    /// Exécute une commande du contrat. Rend toujours une enveloppe JSON.
    pub fn call(&self, name: &str, request: &str) -> String {
        self.inner.call(name, request)
    }

    /// Photos déposées sur la fenêtre : même parcours qu'un choix dans la boîte.
    pub fn drop_files(&self, paths: Vec<PathBuf>) {
        if let Err(e) = self.inner.import_dropped(paths) {
            self.inner.write_log("drop", e.key);
        }
    }

    /// Vignette JPEG d'une photo.
    pub fn thumbnail(&self, asset: &str) -> Option<Vec<u8>> {
        let id: AssetId = serde_json::from_value(asset.into()).ok()?;
        fs::read(self.inner.folders.thumb(id)).ok()
    }

    /// Travaux qui reprendront au prochain démarrage si l'on ferme maintenant.
    pub fn unfinished(&self) -> u32 {
        self.inner.unfinished().unwrap_or(0)
    }

    /// Travaux que l'utilisateur perdrait de vue en fermant l'application.
    pub fn requested(&self) -> u32 {
        self.inner.requested().unwrap_or(0)
    }

    /// Fichier vérifié et prêté de la version en service d'un modèle (`hub::Lent`), ou la clé du
    /// texte qui dit pourquoi il manque.
    pub fn lend_model(&self, id: &str) -> std::result::Result<Lent, &'static str> {
        self.inner.lend_model(&Slug(id.into())).map_err(|e| e.key)
    }

    /// Retire de Windows l'identité isolée, à la désinstallation.
    pub fn uninstall() {
        let _ = Sandbox::remove(SANDBOX);
    }

    /// L'utilisateur efface aussi ses données : vide le dossier de travail choisi ailleurs. Le
    /// désinstallateur efface le reste. Ni les photos ni les exports ne sont touchés.
    pub fn forget(data: &Path) {
        let catalog = data.join("catalog").join("catalog.sqlite");
        if catalog.exists()
            && let Ok(db) = db::connect(&catalog)
        {
            let _ = settings::leave(&db);
        }
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Core {
    /// Arrête les travaux en cours ; ils reprendront au prochain démarrage.
    pub fn stop(&self) {
        let threads = std::mem::take(&mut *lock(&self.threads));
        if threads.is_empty() {
            return;
        }
        self.inner.stopping.store(true, Ordering::SeqCst);
        self.inner.wake();
        self.inner.preview_wake.notify_all();
        self.inner.decoded.notify_all();
        self.inner.look_wake.notify_all();
        self.inner.hub.wake();
        for t in threads {
            let _ = t.join();
        }
        self.inner.write_log("stop", "");
    }
}

impl Folders {
    fn thumb(&self, asset: AssetId) -> PathBuf {
        self.thumbs.join(format!("{}.jpg", asset.0))
    }

    fn catalog(&self) -> PathBuf {
        self.data.join("catalog").join("catalog.sqlite")
    }

    /// Remplace la vignette d'un coup : l'interface peut la lire à tout moment.
    fn write_thumb(&self, asset: AssetId, bytes: &[u8]) -> Result<()> {
        let draft = self.thumbs.join(format!("{}.tmp", asset.0));
        fs::write(&draft, bytes)?;
        Ok(fs::rename(&draft, self.thumb(asset))?)
    }

    fn job(&self, job: JobId) -> PathBuf {
        self.work.join("jobs").join(job.0.to_string())
    }
}

impl Inner {
    fn stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }

    fn emit(&self, body: EventBody) {
        // Le verrou est gardé pendant l'envoi : les numéros partent dans l'ordre.
        let mut seq = lock(&self.sequence);
        *seq += 1;
        self.host.emit(&EventMessage {
            protocol_version: ProtocolV1,
            seq: *seq,
            correlation_id: CorrelationId::random(),
            body,
        });
    }

    fn revision(&self) -> u64 {
        self.revision.load(Ordering::SeqCst)
    }

    /// Le catalogue vient de changer : les écrans qui le montrent se relisent.
    fn touch(&self) {
        self.tell(CatalogScope::Assets);
    }

    fn touch_projects(&self) {
        self.tell(CatalogScope::Projects);
    }

    fn tell(&self, scope: CatalogScope) {
        let revision = self.revision.fetch_add(1, Ordering::SeqCst) + 1;
        self.emit(EventBody::CatalogChanged(CatalogChanged {
            scope,
            revision,
        }));
    }

    /// Second accès au catalogue, en lecture, pour une copie qui dure.
    fn reader(&self) -> Result<Connection> {
        Ok(db::reader(&self.folders.catalog())?)
    }

    /// Accès au catalogue. Ne jamais appeler une autre fonction du cœur dedans.
    fn db<T>(&self, run: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        run(&lock(&self.db))
    }

    /// Tout est enregistré, ou rien.
    fn transaction<T>(&self, run: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let mut db = lock(&self.db);
        let tx = db.transaction()?;
        let out = run(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    /// Journal d'incidents : des mots fixes, jamais un nom de fichier ni un chemin.
    fn write_log(&self, what: &str, detail: &str) {
        let _guard = lock(&self.log);
        let file = self.folders.log.join("app.log");
        if fs::metadata(&file).is_ok_and(|m| m.len() > 1 << 20) {
            let _ = fs::rename(&file, self.folders.log.join("app.old.log"));
        }
        if let Ok(mut f) = File::options().append(true).create(true).open(file) {
            let _ = writeln!(f, "{} {what} {detail}", time::text(time::now_ms()).0);
        }
    }

    fn grant(&self, path: PathBuf, kind: GrantKind) -> (GrantId, i64) {
        let (id, now) = (GrantId::random(), time::now_ms());
        // Durée d'une séance de travail.
        let expires = now + 12 * 3_600_000;
        let mut grants = lock(&self.grants);
        grants.retain(|_, g| g.expires > now);
        grants.insert(
            id,
            Granted {
                path,
                kind,
                expires,
            },
        );
        (id, expires)
    }

    fn granted(&self, id: GrantId, wanted: Option<GrantKind>) -> Result<PathBuf> {
        let grants = lock(&self.grants);
        let grant = grants
            .get(&id)
            .filter(|g| g.expires > time::now_ms() && wanted.is_none_or(|kind| kind == g.kind));
        let refused = Fault::new(ErrorCode::PermissionDenied, "errors.grant_expired");
        grant.map(|g| g.path.clone()).ok_or(refused)
    }
}
