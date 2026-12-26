//! Modèles d'IA : catalogue signé, installation, import, prêt aux moteurs (doc 06, ADR-18).
//!
//! Aucune connexion ne part d'ici sans que l'utilisateur vienne de le demander. Un modèle ne
//! sert qu'après son empreinte, la lecture de son contenu et un essai dans le moteur isolé.

mod address;
mod catalog;
mod fetch;
mod lane;
mod onnx;
mod shelf;
mod trial;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tp_image_core::raster::hex;
use tp_protocol::commands::GrantKind;
use tp_protocol::common::*;
use tp_protocol::events::EventBody;
use tp_protocol::hub::*;
use tp_protocol::model::{
    AllowedZone, InputColor, InputRange, ModelCapabilities, ModelKind, ModelLicenses,
};

pub use address::Address;
pub use catalog::{SignedCatalog, genuine};
/// De quoi préparer et contrôler un catalogue hors de l'application.
pub mod catalogue {
    pub use super::catalog::{Refusal, SignedCatalog, open, read, signed_message};
}
pub use fetch::{Internet, Reply, Web};
pub use shelf::Lent;

use crate::fault::{Fault, Result};
use crate::mode::Question;
use crate::time::{now_ms, text};
use crate::{Inner, lock};
use shelf::{Row, TaskRow};

/// Ce que l'application sait des modèles avant toute action de l'utilisateur.
#[derive(Clone)]
pub struct Hub {
    pub catalog: SignedCatalog,
    /// Clés publiques de l'éditeur, en hexadécimal. Vide : aucun catalogue n'est accepté.
    pub keys: Vec<String>,
    pub web: Arc<dyn Web>,
    /// Place accordée aux modèles. `None` : selon le disque.
    pub limit: Option<u64>,
}

/// Ce que l'on montre d'un modèle et ce que le moteur doit en savoir. Gardé avec lui : il reste
/// complet si le catalogue change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Known {
    pub source: ModelSource,
    pub name: LocalText,
    pub summary: LocalText,
    pub kind: ModelKind,
    pub capabilities: ModelCapabilities,
    pub publisher: DisplayText,
    pub label: LicenseLabel,
    pub licenses: Option<ModelLicenses>,
    pub credits: Vec<DisplayText>,
    pub texts: Vec<LicenseText>,
    pub size: u64,
    /// Vide tant qu'un fichier importé n'est pas lu.
    pub sha256: String,
    pub url: Option<HttpsUrl>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wish {
    Go,
    Pause,
    Cancel,
}

#[derive(Default)]
pub(crate) struct State {
    catalog: OnceLock<std::result::Result<ModelCatalog, &'static str>>,
    /// Installation en cours, et ce que l'utilisateur en veut.
    current: Mutex<Option<(ModelTaskId, Wish)>>,
    /// Installations que l'utilisateur vient de demander ou de reprendre : elles seules peuvent
    /// utiliser Internet. Oublié à la fermeture.
    online: Mutex<HashSet<ModelTaskId>>,
    /// Fichiers à importer. Leur chemin ne va ni dans le catalogue, ni dans le journal.
    files: Mutex<HashMap<ModelTaskId, PathBuf>>,
    leases: Arc<shelf::Leases>,
    count: Mutex<u64>,
    wake: Condvar,
}

impl State {
    pub fn wake(&self) {
        *lock(&self.count) += 1;
        self.wake.notify_all();
    }
}

const NO_ENGINE: Fault = Fault::new(ErrorCode::ModelUnavailable, "models.no_engine");
const UNKNOWN: Fault = Fault::missing("models.unknown");
const NOT_NOW: Fault = Fault::invalid("errors.not_possible_now");

fn key(text: &str) -> MessageKey {
    MessageKey(text.into())
}

/// Version d'un fichier importé : il n'en a qu'une.
fn import_release() -> ModelRelease {
    ModelRelease("1".into())
}

impl Known {
    fn of(model: &CatalogModel, texts: &[LicenseText]) -> Self {
        let m = &model.manifest;
        let wanted = |t: &&LicenseText| model.texts.contains(&t.id);
        Self {
            source: ModelSource::Catalog,
            name: model.name.clone(),
            summary: model.summary.clone(),
            kind: m.kind,
            capabilities: m.capabilities.clone(),
            publisher: m.origin.publisher.clone(),
            label: catalog::label(&m.licenses),
            licenses: Some(m.licenses.clone()),
            credits: model.credits.clone(),
            texts: texts.iter().filter(wanted).cloned().collect(),
            size: m.artifact.size_bytes,
            sha256: m.artifact.sha256.0.clone(),
            url: Some(m.artifact.source_url.clone()),
        }
    }

    /// Un fichier apporté par l'utilisateur : droits inconnus, et classe D quoi qu'il fasse.
    fn import(file: &str, size: u64) -> Self {
        let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
        let name = crate::names::display(stem);
        let same = |t: &DisplayText| LocalText {
            fr: t.clone(),
            en: t.clone(),
        };
        Self {
            source: ModelSource::Import,
            name: same(&name),
            summary: LocalText {
                fr: DisplayText("Fichier importé".into()),
                en: DisplayText("Imported file".into()),
            },
            kind: ModelKind::Restoration,
            capabilities: ModelCapabilities {
                scales: Vec::new(),
                channels: vec![3],
                input_color: InputColor::Srgb,
                input_range: InputRange::ZeroOne,
                max_tile: 256,
                tile_multiple: 64,
                overlap: 32,
                operation_class: Some(OperationClass::D),
                identity_modes: vec![AllowedZone::OutsideProtectedOnly],
            },
            publisher: crate::names::display(file),
            label: LicenseLabel::Uncertain,
            licenses: None,
            credits: Vec::new(),
            texts: Vec::new(),
            size,
            sha256: String::new(),
            url: None,
        }
    }

    /// Même fichier, à la même adresse, sous les mêmes droits.
    fn same_file(&self, other: &Self) -> bool {
        (&self.sha256, &self.url, &self.licenses) == (&other.sha256, &other.url, &other.licenses)
    }

    fn view(&self, model: &ModelRef, state: ModelState, reason: Option<MessageKey>) -> ModelView {
        ModelView {
            model: model.clone(),
            source: self.source,
            name: self.name.clone(),
            summary: self.summary.clone(),
            kind: self.kind,
            operation_class: self.capabilities.operation_class,
            scales: self.capabilities.scales.clone(),
            publisher: self.publisher.clone(),
            license_label: self.label,
            licenses: self.licenses.clone(),
            credits: self.credits.clone(),
            size_bytes: self.size,
            state,
            reason_key: reason,
            active: false,
            in_use: false,
            installed_at: None,
            task: None,
        }
    }

    fn during(&self, task: &ModelTask) -> ModelView {
        let mut view = self.view(&task.model, task.state, task.error_key.clone());
        view.task = Some(task.clone());
        view
    }
}

impl Inner {
    /// Le catalogue, lu et contrôlé une seule fois. Il doit être au moins aussi récent que le
    /// dernier accepté sur cet ordinateur.
    fn catalog(&self) -> std::result::Result<&ModelCatalog, &'static str> {
        let read = || {
            let hub = self.config.hub.as_ref().ok_or("models.catalog_unsigned")?;
            let found = catalog::open(&hub.catalog, &hub.keys).map_err(|r| r.key)?;
            let print = hex(&Sha256::digest(&hub.catalog.bytes));
            let seen = self.transaction(|db| {
                let sql = "SELECT sequence, sha256 FROM catalog_seen WHERE kind = 'model'";
                let last = db.query_row(sql, [], |r| Ok((r.get(0)?, r.get(1)?)));
                let last: Option<(u32, String)> = last.optional()?;
                // Un même numéro ne désigne qu'un seul contenu.
                let fresh = last.is_none_or(|(sequence, sha)| {
                    found.sequence > sequence || (found.sequence == sequence && sha == print)
                });
                if fresh {
                    db.execute(
                        "INSERT INTO catalog_seen(kind, sequence, sha256, seen_at)
                         VALUES ('model', ?1, ?2, ?3) ON CONFLICT(kind) DO UPDATE
                         SET sequence = ?1, sha256 = ?2, seen_at = ?3",
                        (found.sequence, &print, now_ms()),
                    )?;
                }
                Ok(fresh)
            });
            match seen {
                Ok(true) => Ok(found),
                Ok(false) => Err("models.catalog_old"),
                Err(e) => Err(e.key),
            }
        };
        let known = self.hub.catalog.get_or_init(|| {
            read().inspect_err(|key: &&'static str| self.write_log("models.catalog", key))
        });
        known.as_ref().map_err(|key| *key)
    }

    /// Un modèle du catalogue, et ce qui empêche de l'installer ici.
    fn listed(&self, model: &ModelRef) -> Result<(Known, Option<&'static str>)> {
        let catalog = self
            .catalog()
            .map_err(|key| Fault::new(ErrorCode::ModelUnavailable, key))?;
        let is = |m: &&CatalogModel| {
            m.manifest.model_id == model.model_id && m.manifest.release == model.release
        };
        let found = catalog.models.iter().find(is).ok_or(UNKNOWN)?;
        Ok((Known::of(found, &catalog.texts), self.obstacle(found)))
    }

    /// Ce que l'ordinateur ne permet pas.
    fn obstacle(&self, model: &CatalogModel) -> Option<&'static str> {
        let needs = model.manifest.compatibility.min_ram_mb.unwrap_or(0);
        if self.config.detector.is_none() {
            Some(NO_ENGINE.key)
        } else if u64::from(needs) << 20 > tp_platform::system::memory() {
            Some("models.needs_memory")
        } else {
            None
        }
    }

    pub fn list_catalog(&self) -> Result<ModelCatalogResponse> {
        let catalog = match self.catalog() {
            Ok(catalog) => catalog,
            Err(reason) => {
                return Ok(ModelCatalogResponse {
                    available: false,
                    reason_key: Some(key(reason)),
                    sequence: None,
                    issued_at: None,
                    items: Vec::new(),
                });
            }
        };
        let (rows, tasks) = self.db(|db| Ok((shelf::rows(db)?, shelf::tasks(db)?)))?;
        let item = |m: &CatalogModel| {
            let model = ModelRef {
                model_id: m.manifest.model_id.clone(),
                release: m.manifest.release.clone(),
            };
            let known = Known::of(m, &catalog.texts);
            if let Some(t) = tasks.iter().find(|t| t.task.model == model) {
                return known.during(&t.task);
            }
            if let Some(row) = rows.iter().find(|r| r.model == model) {
                return self.shown(row);
            }
            match self.obstacle(m) {
                Some(why) => known.view(&model, ModelState::Incompatible, Some(key(why))),
                None => known.view(&model, ModelState::NotInstalled, None),
            }
        };
        Ok(ModelCatalogResponse {
            available: true,
            reason_key: None,
            sequence: Some(catalog.sequence),
            issued_at: Some(catalog.issued_at.clone()),
            items: catalog.models.iter().map(item).collect(),
        })
    }

    fn shown(&self, row: &Row) -> ModelView {
        let reason = row.reason.as_deref().map(key);
        let mut view = row.known.view(&row.model, row.state, reason);
        view.active = row.active;
        view.in_use = self.hub.leases.count(&row.model) > 0;
        view.installed_at = Some(text(row.installed_at));
        view
    }

    /// Modèles présents, et fichiers en cours d'import.
    pub fn list_installed(&self) -> Result<ModelInstalledResponse> {
        let (rows, tasks) = self.db(|db| Ok((shelf::rows(db)?, shelf::tasks(db)?)))?;
        let mut items: Vec<_> = rows.iter().map(|r| self.shown(r)).collect();
        let mine = |t: &&TaskRow| t.known.source == ModelSource::Import;
        items.extend(tasks.iter().filter(mine).map(|t| t.known.during(&t.task)));
        items.truncate(500);
        Ok(ModelInstalledResponse {
            items,
            bytes: rows.iter().map(|r| r.known.size).sum(),
        })
    }

    /// Place que les modèles peuvent encore prendre.
    fn models_free(&self) -> Result<u64> {
        let disk = tp_platform::files::free_space(&self.folders.models)?;
        let limit = self.config.hub.as_ref().and_then(|h| h.limit);
        Ok(match limit {
            None => disk,
            Some(limit) => disk.min(limit.saturating_sub(shelf::weight(&self.folders.models))),
        })
    }

    /// Tout ce qu'il faut savoir avant d'installer. Ne demande rien à Internet.
    pub fn probe_model(&self, model: &ModelRef) -> Result<ModelPlan> {
        let (known, obstacle) = self.listed(model)?;
        let host = known
            .url
            .as_ref()
            .and_then(|u| address::Address::parse(&u.0));
        let free = self.models_free()?;
        // Le fichier, et autant de marge pour le mettre en place et l'essayer.
        let required = known.size * 2;
        let (row, task) = self.db(|db| Ok((shelf::row(db, model)?, shelf::task_of(db, model)?)))?;
        let mut blockers: Vec<&str> = obstacle.into_iter().collect();
        if free < required {
            blockers.push(Fault::SPACE.key);
        }
        if row.as_ref().is_some_and(|r| r.state == ModelState::Ready) {
            blockers.push("models.already_installed");
        }
        if task.is_some() {
            blockers.push("models.already_started");
        }
        let view = match (&task, &row, obstacle) {
            (Some(t), ..) => known.during(&t.task),
            (_, Some(r), _) => self.shown(r),
            (.., Some(why)) => known.view(model, ModelState::Incompatible, Some(key(why))),
            _ => known.view(model, ModelState::NotInstalled, None),
        };
        // Ce que l'utilisateur accepte : ce fichier, à cette adresse, sous ces droits.
        let agreed = serde_json::to_string(&(model, &known))?;
        Ok(ModelPlan {
            model: view,
            host: DisplayText(host.map(|h| h.host).unwrap_or_default()),
            download_bytes: known.size,
            required_bytes: required,
            free_bytes: free,
            texts: known.texts.clone(),
            blockers: blockers.into_iter().map(key).collect(),
            plan_hash: Sha256Hex(hex(&Sha256::digest(agreed))),
        })
    }

    /// Demande l'accord de l'utilisateur dans une boîte de Windows, puis commence.
    pub fn install_model(&self, r: &ModelInstallRequest) -> Result<ModelInstallResponse> {
        let plan = self.probe_model(&r.model)?;
        if plan.plan_hash != r.plan_hash {
            return Err(Fault::invalid("errors.changed_meanwhile"));
        }
        let (known, obstacle) = self.listed(&r.model)?;
        if let Some(why) = obstacle {
            return Err(Fault::new(ErrorCode::ModelUnavailable, why));
        }
        let refuses = |why: &str| plan.blockers.iter().any(|b| b.0 == why);
        for why in ["models.already_installed", "models.already_started"] {
            if refuses(why) {
                return Err(Fault::invalid(why));
            }
        }
        if refuses(Fault::SPACE.key) {
            return Err(Fault::SPACE);
        }
        let weights = known.licenses.as_ref().map_or("", |l| &l.weights.0);
        let agreed = self.ask(&Question::InstallModel {
            name: &known.name,
            publisher: &known.publisher.0,
            license: weights,
            host: &plan.host.0,
            bytes: known.size,
        })?;
        if !agreed {
            return Ok(refused());
        }
        // Une version mise à l'écart laisse la place à la nouvelle tentative.
        self.drop_quarantined(&r.model)?;
        let task = self.transaction(|db| shelf::begin(db, &r.model, &known))?;
        lock(&self.hub.online).insert(task.task_id);
        self.started(&task);
        Ok(ModelInstallResponse {
            accepted: true,
            task: Some(task),
        })
    }

    /// Fichier choisi par l'utilisateur. Rien n'en est encore ouvert, sauf sa taille.
    pub fn import_model(&self, r: &ModelImportRequest) -> Result<ModelInstallResponse> {
        let path = self.granted(r.grant_id, Some(GrantKind::File))?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if !name.to_ascii_lowercase().ends_with(".onnx") {
            return Err(Fault::invalid("models.not_onnx"));
        }
        let size = std::fs::metadata(&path)?.len();
        if size == 0 || size > catalog::MAX_BYTES {
            return Err(Fault::invalid("models.too_large"));
        }
        if self.config.detector.is_none() {
            return Err(NO_ENGINE);
        }
        if self.models_free()? < size * 2 {
            return Err(Fault::SPACE);
        }
        let agreed = self.ask(&Question::ImportModel {
            file: &name,
            bytes: size,
        })?;
        if !agreed {
            return Ok(refused());
        }
        let id = JobId::random().0.simple().to_string();
        let model = ModelRef {
            model_id: Slug(format!("import.{}", &id[..12])),
            release: import_release(),
        };
        let known = Known::import(&name, size);
        let task = self.transaction(|db| shelf::begin(db, &model, &known))?;
        lock(&self.hub.files).insert(task.task_id, path);
        self.started(&task);
        Ok(ModelInstallResponse {
            accepted: true,
            task: Some(task),
        })
    }

    fn started(&self, task: &ModelTask) {
        self.tell_model(task);
        self.hub.wake();
    }

    /// Garde ce qui est déjà reçu.
    pub fn pause_model(&self, r: &ModelTaskRequest) -> Result<ModelTask> {
        let mut current = lock(&self.hub.current);
        let row = self.db(|db| shelf::task(db, r.task_id))?;
        let waits = matches!(row.task.state, ModelState::Queued | ModelState::Downloading);
        if row.known.source == ModelSource::Import || !waits {
            return Err(NOT_NOW);
        }
        if let Some((id, wish)) = current.as_mut()
            && *id == r.task_id
        {
            *wish = Wish::Pause;
            return Ok(row.task);
        }
        self.move_task(r.task_id, ModelState::Paused, None)
    }

    /// Reprend une installation arrêtée : un geste de l'utilisateur, qui rouvre Internet pour
    /// elle seule.
    pub fn resume_model(&self, r: &ModelTaskRequest) -> Result<ModelTask> {
        let row = self.db(|db| shelf::task(db, r.task_id))?;
        if !matches!(row.task.state, ModelState::Paused | ModelState::Failed) {
            return Err(NOT_NOW);
        }
        if row.known.source == ModelSource::Catalog {
            // Le catalogue a pu changer depuis l'accord : le fichier doit rester le même.
            match self.listed(&row.task.model) {
                Ok((known, _)) if known.same_file(&row.known) => {}
                _ => {
                    let why = "models.withdrawn";
                    self.move_task(r.task_id, ModelState::Blocked, Some(why))?;
                    return Err(Fault::new(ErrorCode::LicenseBlocked, why));
                }
            }
            if self.models_free()? < row.known.size.saturating_sub(row.task.bytes_done) {
                return Err(Fault::SPACE);
            }
            lock(&self.hub.online).insert(r.task_id);
        } else if !lock(&self.hub.files).contains_key(&r.task_id) {
            return Err(Fault::missing("errors.file_missing"));
        }
        let task = self.move_task(r.task_id, ModelState::Queued, None)?;
        self.hub.wake();
        Ok(task)
    }

    /// Abandonne une installation et efface ce qui en est arrivé.
    pub fn cancel_model(&self, r: &ModelTaskRequest) -> Result<ModelTask> {
        let mut current = lock(&self.hub.current);
        let row = self.db(|db| shelf::task(db, r.task_id))?;
        if let Some((id, wish)) = current.as_mut()
            && *id == r.task_id
        {
            *wish = Wish::Cancel;
            return Ok(row.task);
        }
        self.forget_task(&row.task)
    }

    /// Prévient la fenêtre.
    fn tell_model(&self, task: &ModelTask) {
        self.emit(EventBody::ModelState(ModelStateChanged {
            model: task.model.clone(),
            task_id: Some(task.task_id),
            state: task.state,
            bytes_done: task.bytes_done,
            bytes_total: task.bytes_total,
            error_key: task.error_key.clone(),
        }));
    }

    /// Même message, pour un modèle déjà installé.
    fn tell_shelf(&self, model: &ModelRef, state: ModelState, reason: Option<&str>) {
        self.emit(EventBody::ModelState(ModelStateChanged {
            model: model.clone(),
            task_id: None,
            state,
            bytes_done: 0,
            bytes_total: 0,
            error_key: reason.map(key),
        }));
    }
}

fn refused() -> ModelInstallResponse {
    ModelInstallResponse {
        accepted: false,
        task: None,
    }
}
