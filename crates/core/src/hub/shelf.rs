//! Modèles installés et installations en cours : ce qu'en dit le catalogue de l'application, et
//! le prêt d'un fichier vérifié à un moteur.

use std::collections::HashMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rusqlite::{Connection, OptionalExtension};
use tp_platform::sandbox::Access;
use tp_protocol::common::*;
use tp_protocol::hub::*;

use super::{Known, UNKNOWN, catalog, key};
use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::link::{Shipped, hash_file};
use crate::time::{now_ms, text};
use crate::{Inner, lock};

/// Nom du fichier dans le dossier de sa version.
pub const FILE: &str = "model.onnx";
/// Dossier des fichiers pas encore admis, sur le même disque que les autres.
pub const STAGING: &str = ".staging";

const DAMAGED: Fault = Fault::new(ErrorCode::ModelUnavailable, "models.damaged");
const BUSY: Fault = Fault::new(ErrorCode::ModelUnavailable, "models.busy");
const IN_USE: Fault = Fault::invalid("models.in_use");
const STARTED: Fault = Fault::invalid("models.already_started");

pub struct Row {
    pub model: ModelRef,
    pub known: Known,
    pub state: ModelState,
    pub reason: Option<String>,
    pub active: bool,
    pub installed_at: i64,
}

pub struct TaskRow {
    pub task: ModelTask,
    pub known: Known,
    pub etag: Option<String>,
}

type Raw<T> = rusqlite::Result<(T, String)>;

fn row_of(r: &rusqlite::Row<'_>) -> Raw<impl FnOnce(Known) -> Row + use<>> {
    let model = ModelRef {
        model_id: Slug(r.get(0)?),
        release: ModelRelease(r.get(1)?),
    };
    let (state, reason) = (r.get::<_, Word<_>>(3)?.0, r.get(4)?);
    let (active, installed_at) = (r.get(5)?, r.get(6)?);
    let build = move |known| Row {
        model,
        known,
        state,
        reason,
        active,
        installed_at,
    };
    Ok((build, r.get(2)?))
}

const ROWS: &str = "SELECT id, release, body, state, reason, active, installed_at FROM models";

pub fn rows(db: &Connection) -> Result<Vec<Row>> {
    let sql = format!("{ROWS} ORDER BY id, installed_at DESC");
    let mut q = db.prepare(&sql)?;
    let found = q
        .query_map([], row_of)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let read = found
        .into_iter()
        .map(|(build, body)| Ok(build(serde_json::from_str(&body)?)));
    read.collect()
}

pub fn row(db: &Connection, model: &ModelRef) -> Result<Option<Row>> {
    let sql = format!("{ROWS} WHERE id = ?1 AND release = ?2");
    let found = db.query_row(&sql, (&model.model_id.0, &model.release.0), row_of);
    let Some((build, body)) = found.optional()? else {
        return Ok(None);
    };
    Ok(Some(build(serde_json::from_str(&body)?)))
}

const TASKS: &str = "SELECT id, target_id, release, state, bytes_done, bytes_total, error_key,
    updated_at, etag, body FROM install_tasks WHERE target_kind = 'model'";

fn task_row(r: &rusqlite::Row<'_>) -> Raw<(ModelTask, Option<String>)> {
    let error: Option<String> = r.get(6)?;
    let task = ModelTask {
        task_id: r.get::<_, Word<_>>(0)?.0,
        model: ModelRef {
            model_id: Slug(r.get(1)?),
            release: ModelRelease(r.get(2)?),
        },
        state: r.get::<_, Word<_>>(3)?.0,
        bytes_done: r.get(4)?,
        bytes_total: r.get(5)?,
        error_key: error.as_deref().map(key),
        updated_at: text(r.get(7)?),
    };
    Ok(((task, r.get(8)?), r.get(9)?))
}

fn full(((task, etag), body): ((ModelTask, Option<String>), String)) -> Result<TaskRow> {
    let known = serde_json::from_str(&body)?;
    Ok(TaskRow { task, known, etag })
}

pub fn tasks(db: &Connection) -> Result<Vec<TaskRow>> {
    let mut q = db.prepare(&format!("{TASKS} ORDER BY created_at, id"))?;
    let found = q
        .query_map([], task_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    found.into_iter().map(full).collect()
}

pub fn task(db: &Connection, id: ModelTaskId) -> Result<TaskRow> {
    let found = db.query_row(&format!("{TASKS} AND id = ?1"), [word(&id)], task_row);
    full(
        found
            .optional()?
            .ok_or(Fault::missing("models.task_unknown"))?,
    )
}

pub fn task_of(db: &Connection, model: &ModelRef) -> Result<Option<TaskRow>> {
    let sql = format!("{TASKS} AND target_id = ?1 AND release = ?2");
    let found = db.query_row(&sql, (&model.model_id.0, &model.release.0), task_row);
    found.optional()?.map(full).transpose()
}

/// Commence une installation. Une seule à la fois par version.
pub fn begin(db: &Connection, model: &ModelRef, known: &Known) -> Result<ModelTask> {
    let (id, now) = (ModelTaskId::random(), now_ms());
    let added = db.execute(
        "INSERT INTO install_tasks(id, target_kind, target_id, release, state, body, bytes_total,
           created_at, updated_at) VALUES (?1, 'model', ?2, ?3, 'queued', ?4, ?5, ?6, ?6)
         ON CONFLICT DO NOTHING",
        (
            word(&id),
            &model.model_id.0,
            &model.release.0,
            serde_json::to_string(known)?,
            known.size,
            now,
        ),
    )?;
    if added == 0 {
        return Err(STARTED);
    }
    Ok(task(db, id)?.task)
}

/// Octets pris par ce dossier.
pub fn weight(folder: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    let size = |e: fs::DirEntry| match e.metadata() {
        Ok(m) if m.is_dir() => weight(&e.path()),
        Ok(m) => m.len(),
        Err(_) => 0,
    };
    entries.flatten().map(size).sum()
}

/// Modèles dont un travail se sert en ce moment.
#[derive(Default)]
pub struct Leases(Mutex<HashMap<ModelRef, u32>>);

impl Leases {
    pub fn count(&self, model: &ModelRef) -> u32 {
        lock(&self.0).get(model).copied().unwrap_or(0)
    }
}

struct Lease {
    all: Arc<Leases>,
    model: ModelRef,
}

impl Lease {
    fn new(all: &Arc<Leases>, model: &ModelRef) -> Self {
        *lock(&all.0).entry(model.clone()).or_default() += 1;
        Self {
            all: Arc::clone(all),
            model: model.clone(),
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        let mut all = lock(&self.all.0);
        if let Some(n) = all.get_mut(&self.model) {
            *n -= 1;
            if *n == 0 {
                all.remove(&self.model);
            }
        }
    }
}

/// Fichier vérifié et prêté. Tant que cette valeur existe, il ne peut être ni modifié, ni
/// remplacé, ni supprimé, et le moteur isolé peut le lire.
pub struct Lent {
    pub model: ModelRef,
    /// Ce que le moteur doit savoir : facteurs, tuiles, valeurs attendues, classe.
    pub known: Known,
    /// Dossier et nom, séparés comme les demande le moteur.
    pub folder: PathBuf,
    pub name: RelativePath,
    pub sha256: Sha256Hex,
    _file: File,
    _lease: Lease,
}

impl Inner {
    pub(super) fn shelf(&self, model: &ModelRef) -> Result<PathBuf> {
        let folder = catalog::folder(&model.model_id.0, &model.release.0).ok_or(UNKNOWN)?;
        Ok(self.folders.models.join(folder.as_str()))
    }

    /// Prête à un travail la version en service de ce modèle, après avoir vérifié son empreinte.
    /// À garder jusqu'à la fin du travail.
    pub fn lend_model(&self, id: &Slug) -> Result<Lent> {
        let all = self.db(rows)?;
        let row = all
            .into_iter()
            .find(|r| r.active && r.model.model_id == *id);
        self.lend(&row.ok_or(UNKNOWN)?.model)
    }

    /// Ce modèle ajouté est-il en service, et agrandit-il ?
    pub fn can_enlarge(&self, id: &Slug) -> bool {
        self.db(rows).is_ok_and(|all| {
            let wanted = |r: &Row| r.active && r.model.model_id == *id;
            let grows = |r: &Row| r.known.capabilities.scales.first().is_some_and(|s| *s > 1);
            all.iter().any(|r| wanted(r) && grows(r))
        })
    }

    pub(super) fn lend(&self, model: &ModelRef) -> Result<Lent> {
        // Pris avant de lire le catalogue : une suppression au même instant attend ou échoue.
        let lease = Lease::new(&self.hub.leases, model);
        let row = self.db(|db| row(db, model))?.ok_or(UNKNOWN)?;
        let (folder, name) = (self.shelf(model)?, FILE.to_owned());
        let file = Shipped {
            path: folder.join(FILE),
            sha256: row.known.sha256.clone(),
        };
        let Some(held) = file.hold() else {
            // Tenu par un autre programme, un antivirus par exemple : rien ne dit qu'il est abîmé.
            let read = File::open(&file.path).and_then(|mut f| hash_file(&mut f));
            let sound = match read {
                Ok(print) => print == file.sha256,
                Err(e) => e.kind() != std::io::ErrorKind::NotFound,
            };
            if sound {
                return Err(BUSY);
            }
            // Un disque abîmé ou un fichier touché : la version d'avant reprend sa place.
            self.quarantine(model, DAMAGED.key)?;
            return Err(DAMAGED);
        };
        let _ = self.launcher.sandbox.grant(&file.path, Access::RunFile);
        Ok(Lent {
            model: row.model,
            sha256: Sha256Hex(row.known.sha256.clone()),
            known: row.known,
            folder,
            name: name.try_into().map_err(|_| UNKNOWN)?,
            _file: held,
            _lease: lease,
        })
    }

    /// Met une version à l'écart. La plus récente des autres reprend du service.
    pub(super) fn quarantine(&self, model: &ModelRef, why: &'static str) -> Result<()> {
        self.transaction(|db| {
            let sql = "UPDATE models SET state = 'quarantined', reason = ?3, active = 0
                       WHERE id = ?1 AND release = ?2";
            db.execute(sql, (&model.model_id.0, &model.release.0, why))?;
            promote(db, &model.model_id)
        })?;
        self.write_log("models.quarantine", why);
        self.tell_shelf(model, ModelState::Quarantined, Some(why));
        Ok(())
    }

    /// Efface une version. Impossible tant qu'un travail s'en sert. Si elle était en service, la
    /// plus récente des autres la remplace : c'est ainsi que l'on revient en arrière.
    pub fn remove_model(&self, model: &ModelRef) -> Result<ModelInstalledResponse> {
        // Un moteur au repos garde le dernier modèle ouvert.
        self.rest_enhancer(true);
        self.take_off(model)?;
        self.tell_shelf(model, ModelState::NotInstalled, None);
        self.list_installed()
    }

    pub(super) fn take_off(&self, model: &ModelRef) -> Result<()> {
        let folder = self.shelf(model)?;
        // Tenu jusqu'au bout : aucun prêt ne commence pendant la suppression.
        let leases = lock(&self.hub.leases.0);
        if leases.get(model).is_some_and(|n| *n > 0) {
            return Err(IN_USE);
        }
        self.transaction(|db| {
            let sql = "DELETE FROM models WHERE id = ?1 AND release = ?2";
            if db.execute(sql, (&model.model_id.0, &model.release.0))? == 0 {
                return Err(UNKNOWN);
            }
            promote(db, &model.model_id)
        })?;
        // Un reste éventuel sera balayé à la prochaine ouverture.
        let _ = fs::remove_dir_all(&folder);
        if let Some(parent) = folder.parent() {
            // Refusé par Windows s'il reste une autre version : c'est voulu.
            let _ = fs::remove_dir(parent);
        }
        Ok(())
    }

    pub(super) fn drop_quarantined(&self, model: &ModelRef) -> Result<()> {
        let row = self.db(|db| row(db, model))?;
        match row {
            Some(r) if r.state == ModelState::Quarantined => self.take_off(model),
            _ => Ok(()),
        }
    }

    /// Une version vient d'entrer en service : la précédente est gardée, les plus vieilles
    /// partent, sauf si un travail s'en sert.
    pub(super) fn clear_old(&self, id: &Slug) -> Result<()> {
        let all = self.db(rows)?;
        let ready = |r: &Row| r.model.model_id == *id && r.state == ModelState::Ready && !r.active;
        for old in all.into_iter().filter(ready).skip(1) {
            match self.take_off(&old.model) {
                Err(e) if e != IN_USE => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }

    /// Change l'état d'une installation et prévient la fenêtre.
    pub(super) fn move_task(
        &self,
        id: ModelTaskId,
        state: ModelState,
        why: Option<&str>,
    ) -> Result<ModelTask> {
        let row = self.db(|db| {
            let sql = "UPDATE install_tasks SET state = ?2, error_key = ?3, updated_at = ?4
                       WHERE id = ?1";
            db.execute(sql, (word(&id), word(&state), why, now_ms()))?;
            task(db, id)
        })?;
        self.tell_model(&row.task);
        Ok(row.task)
    }

    /// Oublie une installation et tout ce qui en est arrivé.
    pub(super) fn forget_task(&self, task: &ModelTask) -> Result<ModelTask> {
        self.db(|db| {
            let sql = "DELETE FROM install_tasks WHERE id = ?1";
            Ok(db.execute(sql, [word(&task.task_id)])?)
        })?;
        lock(&self.hub.online).remove(&task.task_id);
        lock(&self.hub.files).remove(&task.task_id);
        let _ = fs::remove_dir_all(self.staging(task.task_id));
        let gone = ModelTask {
            state: ModelState::NotInstalled,
            bytes_done: 0,
            error_key: None,
            updated_at: text(now_ms()),
            ..task.clone()
        };
        self.tell_model(&gone);
        Ok(gone)
    }

    pub(super) fn staging(&self, id: ModelTaskId) -> PathBuf {
        self.folders.models.join(STAGING).join(word(&id))
    }

    /// Après une fermeture ou une panne : ce qui était complet reprend sans Internet, le reste
    /// attend l'utilisateur, et les fichiers sans propriétaire partent.
    pub fn recover_models(&self) -> Result<()> {
        let (rows, tasks) = self.db(|db| Ok((rows(db)?, tasks(db)?)))?;
        for TaskRow { task, known, .. } in &tasks {
            let (folder, shelf) = (self.staging(task.task_id), self.shelf(&task.model)?);
            // Coupé entre la mise en place du dossier et son inscription.
            if !folder.exists() && shelf.exists() && !rows.iter().any(|r| r.model == task.model) {
                fs::create_dir_all(self.folders.models.join(STAGING))?;
                fs::rename(&shelf, &folder)?;
            }
            let have = fs::metadata(folder.join(FILE)).map_or(0, |m| m.len());
            let whole = have == known.size && !known.sha256.is_empty();
            let moving = !matches!(
                task.state,
                ModelState::Paused | ModelState::Failed | ModelState::Blocked
            );
            let state = match known.source {
                _ if moving && whole => ModelState::Queued,
                ModelSource::Catalog if moving => ModelState::Paused,
                ModelSource::Catalog => task.state,
                // Le fichier choisi n'est plus connu : il faut le choisir de nouveau.
                ModelSource::Import => {
                    self.db(|db| {
                        let sql = "DELETE FROM install_tasks WHERE id = ?1";
                        Ok(db.execute(sql, [word(&task.task_id)])?)
                    })?;
                    continue;
                }
            };
            self.db(|db| {
                let sql = "UPDATE install_tasks SET state = ?2, bytes_done = ?3 WHERE id = ?1";
                let have = have.min(known.size);
                Ok(db.execute(sql, (word(&task.task_id), word(&state), have))?)
            })?;
        }
        self.sweep_models(&rows)
    }

    /// Efface les dossiers que le catalogue ne connaît pas. Ce dossier est à nous seuls.
    fn sweep_models(&self, rows: &[Row]) -> Result<()> {
        let tasks = self.db(tasks)?;
        let folders = |at: &Path| -> Vec<PathBuf> {
            let entries = fs::read_dir(at).into_iter().flatten().flatten();
            // Un renvoi vers un autre dossier n'est jamais suivi.
            let real = |e: &fs::DirEntry| e.file_type().is_ok_and(|t| t.is_dir());
            entries.filter(real).map(|e| e.path()).collect()
        };
        for folder in folders(&self.folders.models.join(STAGING)) {
            if !tasks.iter().any(|t| self.staging(t.task.task_id) == folder) {
                let _ = fs::remove_dir_all(folder);
            }
        }
        let kept: Vec<PathBuf> = rows
            .iter()
            .filter_map(|r| self.shelf(&r.model).ok())
            .collect();
        for id in folders(&self.folders.models) {
            if id.file_name().is_some_and(|n| n == STAGING) {
                continue;
            }
            for release in folders(&id) {
                if !kept.contains(&release) {
                    let _ = fs::remove_dir_all(release);
                }
            }
            let _ = fs::remove_dir(id);
        }
        Ok(())
    }
}

/// Sans version en service, la plus récente des bonnes la remplace.
pub fn promote(db: &Connection, id: &Slug) -> Result<()> {
    db.execute(
        "UPDATE models SET active = 1 WHERE id = ?1
           AND NOT EXISTS (SELECT 1 FROM models WHERE id = ?1 AND active = 1)
           AND release = (SELECT release FROM models WHERE id = ?1 AND state = 'ready'
                          ORDER BY installed_at DESC, rowid DESC LIMIT 1)",
        [&id.0],
    )?;
    Ok(())
}
