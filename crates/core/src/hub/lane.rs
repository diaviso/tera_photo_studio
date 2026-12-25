//! Une installation à la fois, dans son propre fil : recevoir ou copier, vérifier, essayer,
//! mettre en place.

use std::cell::Cell;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tp_image_core::raster::hex;
use tp_protocol::hub::*;
use tp_protocol::model::ModelKind;

use super::fetch::{Fetch, NETWORK, WRONG};
use super::shelf::{self, FILE, STAGING, TaskRow};
use super::{Known, Wish, onnx, trial};
use crate::db::word;
use crate::fault::{Fault, Result};
use crate::link::{SHARE_READ, hash_file};
use crate::time::now_ms;
use crate::{Inner, lock};

const TELL_EVERY: Duration = Duration::from_millis(250);

/// Fin normale d'une installation.
enum End {
    /// En service.
    Ready,
    /// Essai manqué : gardée à part.
    Aside(&'static str),
}

impl Inner {
    pub fn model_lane(&self) {
        while !self.stopping() {
            let seen = *lock(&self.hub.count);
            match self.next_model() {
                Ok(Some(row)) => self.install(row),
                other => {
                    if let Err(e) = other {
                        self.write_log("models.queue", e.key);
                    }
                    let count = lock(&self.hub.count);
                    if *count == seen {
                        let _ = self.hub.wake.wait_timeout(count, Duration::from_secs(1));
                    }
                }
            }
        }
    }

    /// Prend la plus ancienne en attente. Une pause demandée au même instant la trouvera.
    fn next_model(&self) -> Result<Option<TaskRow>> {
        let mut current = lock(&self.hub.current);
        let all = self.db(shelf::tasks)?;
        let next = all.into_iter().find(|t| t.task.state == ModelState::Queued);
        *current = next.as_ref().map(|t| (t.task.task_id, Wish::Go));
        Ok(next)
    }

    fn wish(&self) -> Wish {
        lock(&self.hub.current).map_or(Wish::Go, |(_, wish)| wish)
    }

    fn halted(&self) -> bool {
        self.stopping() || self.wish() != Wish::Go
    }

    fn install(&self, mut row: TaskRow) {
        let done = self.install_steps(&mut row);
        // Gardé jusqu'à l'enregistrement : une demande de pause n'arrive pas entre les deux.
        let mut current = lock(&self.hub.current);
        let wish = current.take().map_or(Wish::Go, |(_, wish)| wish);
        let task = &row.task;
        let noted = match done {
            Ok(End::Ready) => {
                self.tell_shelf(&task.model, ModelState::Ready, None);
                self.clear_old(&task.model.model_id)
            }
            Ok(End::Aside(why)) => {
                self.write_log("models.quarantine", why);
                self.tell_shelf(&task.model, ModelState::Quarantined, Some(why));
                Ok(())
            }
            Err(_) if wish == Wish::Cancel => self.forget_task(task).map(|_| ()),
            // La fermeture ne décide de rien : tout se règle à la prochaine ouverture.
            Err(_) if self.stopping() => Ok(()),
            Err(e) => {
                let (state, why) = if wish == Wish::Pause && e == Fault::CANCELLED {
                    (ModelState::Paused, None)
                } else if e == NETWORK {
                    (ModelState::Paused, Some(e.key))
                } else {
                    (ModelState::Failed, Some(e.key))
                };
                if let Some(why) = why {
                    self.write_log("models.install", why);
                }
                if row.known.source == ModelSource::Import && state == ModelState::Failed {
                    // Rien à garder : le fichier est toujours chez l'utilisateur.
                    let _ = fs::remove_dir_all(self.staging(task.task_id));
                }
                self.move_task(task.task_id, state, why).map(|_| ())
            }
        };
        if let Err(e) = noted {
            self.write_log("models.finish", e.key);
        }
    }

    fn install_steps(&self, row: &mut TaskRow) -> Result<End> {
        let id = row.task.task_id;
        let folder = self.staging(id);
        fs::create_dir_all(&folder)?;
        let part = folder.join(FILE);
        match row.known.source {
            ModelSource::Catalog => self.receive_model(row, &part)?,
            ModelSource::Import => self.copy_model(row, &part)?,
        }
        self.move_task(id, ModelState::SelfTesting, None)?;
        // Personne ne change le fichier entre son essai et sa mise en place.
        let mut held = hold(&part)?;
        if hash_file(&mut held)? != row.known.sha256 {
            return Err(WRONG);
        }
        let place = [folder.as_path(), Path::new(FILE)];
        let tried = self.try_model(&row.known, place, held, &|| self.halted())?;
        if self.halted() {
            return Err(Fault::CANCELLED);
        }
        if let (Ok(passed), ModelSource::Import) = (&tried, row.known.source) {
            learn(&mut row.known, passed);
        }
        self.put_away(row, tried.err())
    }

    /// Reçoit le fichier du catalogue, puis vérifie sa taille, son empreinte et son contenu.
    fn receive_model(&self, row: &mut TaskRow, part: &Path) -> Result<()> {
        let id = row.task.task_id;
        let mut fresh = false;
        loop {
            let have = fs::metadata(part).map_or(0, |m| m.len());
            if have != row.known.size {
                // Personne ne l'a redemandé depuis l'ouverture : Internet reste fermé.
                if !lock(&self.hub.online).contains(&id) {
                    return Err(NETWORK);
                }
                fresh = have == 0;
                self.download(row, part)?;
            }
            self.move_task(id, ModelState::Verifying, None)?;
            let print = self.hash_model(part)?;
            if print == row.known.sha256 {
                break;
            }
            // Un début abîmé par une coupure se rattrape une fois, en reprenant tout.
            fs::remove_file(part)?;
            self.db(|db| {
                let sql = "UPDATE install_tasks SET etag = NULL, bytes_done = 0 WHERE id = ?1";
                Ok(db.execute(sql, [word(&id)])?)
            })?;
            row.etag = None;
            if fresh {
                return Err(WRONG);
            }
        }
        let sheet = onnx::read(File::open(part)?).map_err(Fault::invalid)?;
        let caps = &row.known.capabilities;
        let imposed = (caps.tile_multiple == caps.max_tile).then_some(caps.max_tile);
        if sheet.side.is_some() && sheet.side != imposed {
            return Err(Fault::invalid("models.shape_unknown"));
        }
        self.move_task(id, ModelState::Staged, None)?;
        Ok(())
    }

    fn download(&self, row: &mut TaskRow, part: &Path) -> Result<()> {
        let (id, size) = (row.task.task_id, row.known.size);
        self.move_task(id, ModelState::Downloading, None)?;
        let hub = self.config.hub.as_ref().ok_or(NETWORK)?;
        let url = row.known.url.clone().ok_or(NETWORK)?;
        let got = Cell::new(fs::metadata(part).map_or(0, |m| m.len()));
        let mut told: Option<Instant> = None;
        let model = row.task.model.clone();
        let done = Fetch {
            web: &hub.web,
            url: &url.0,
            size,
            part,
            etag: row.etag.take(),
            stopped: &|| self.halted(),
            mark: &mut |etag| {
                self.db(|db| {
                    let sql = "UPDATE install_tasks SET etag = ?2 WHERE id = ?1";
                    db.execute(sql, (word(&id), etag))?;
                    Ok(())
                })
            },
            progress: &mut |bytes| {
                got.set(bytes);
                if told.is_none_or(|t| t.elapsed() >= TELL_EVERY) || bytes == size {
                    told = Some(Instant::now());
                    self.tell_bytes(id, &model, bytes, size);
                }
            },
        }
        .run();
        if done == Err(WRONG) {
            let _ = fs::remove_file(part);
            got.set(0);
        }
        self.db(|db| {
            let sql = "UPDATE install_tasks SET bytes_done = ?2, updated_at = ?3 WHERE id = ?1";
            Ok(db.execute(sql, (word(&id), got.get(), now_ms()))?)
        })?;
        done
    }

    fn tell_bytes(&self, id: tp_protocol::common::ModelTaskId, m: &ModelRef, done: u64, of: u64) {
        self.emit(tp_protocol::events::EventBody::ModelState(
            ModelStateChanged {
                model: m.clone(),
                task_id: Some(id),
                state: ModelState::Downloading,
                bytes_done: done,
                bytes_total: of,
                error_key: None,
            },
        ));
    }

    fn hash_model(&self, part: &Path) -> Result<String> {
        let mut file = File::open(part)?;
        let (mut hash, mut buffer) = (Sha256::new(), vec![0; 1 << 20]);
        loop {
            if self.halted() {
                return Err(Fault::CANCELLED);
            }
            match file.read(&mut buffer)? {
                0 => return Ok(hex(&hash.finalize())),
                n => hash.update(&buffer[..n]),
            }
        }
    }

    /// Copie le fichier choisi par l'utilisateur, sans jamais y toucher, puis lit de quoi il est
    /// fait.
    fn copy_model(&self, row: &mut TaskRow, part: &Path) -> Result<()> {
        let id = row.task.task_id;
        self.move_task(id, ModelState::Verifying, None)?;
        let have = fs::metadata(part).map_or(0, |m| m.len());
        // Déjà copié et lu avant une fermeture.
        if row.known.sha256.is_empty() || have != row.known.size {
            let gone = Fault::missing("errors.file_missing");
            let source = lock(&self.hub.files).get(&id).cloned().ok_or(gone)?;
            let mut from = File::open(source)?.take(row.known.size + 1);
            let mut to = File::create(part)?;
            let (mut hash, mut buffer) = (Sha256::new(), vec![0; 1 << 20]);
            let mut total = 0;
            loop {
                if self.halted() {
                    return Err(Fault::CANCELLED);
                }
                let n = from.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                hash.update(&buffer[..n]);
                to.write_all(&buffer[..n])?;
                total += n as u64;
            }
            to.sync_all()?;
            // Il a changé depuis que l'utilisateur l'a choisi.
            if total != row.known.size {
                return Err(Fault::invalid("errors.changed_meanwhile"));
            }
            row.known.sha256 = hex(&hash.finalize());
        }
        let sheet = onnx::read(File::open(part)?).map_err(Fault::invalid)?;
        if let Some(side) = sheet.side {
            let caps = &mut row.known.capabilities;
            (caps.max_tile, caps.tile_multiple) = (side, side);
            caps.overlap = 32.min(side / 4);
        }
        let print = row.known.sha256.clone();
        let twice = self.db(|db| {
            let mut q = db.prepare("SELECT 1 FROM models WHERE sha256 = ?1")?;
            Ok(q.exists([print])?)
        })?;
        if twice {
            return Err(Fault::invalid("models.already_installed"));
        }
        let body = serde_json::to_string(&row.known)?;
        self.db(|db| {
            let sql = "UPDATE install_tasks SET body = ?2, bytes_done = bytes_total WHERE id = ?1";
            Ok(db.execute(sql, (word(&id), body))?)
        })?;
        self.move_task(id, ModelState::Staged, None)?;
        Ok(())
    }

    /// Donne au dossier sa place définitive, d'un seul geste, puis l'inscrit. Coupé entre les
    /// deux, il est repris à la prochaine ouverture ; la version d'avant sert jusque-là.
    fn put_away(&self, row: &TaskRow, aside: Option<&'static str>) -> Result<End> {
        let (task, known) = (&row.task, &row.known);
        let shelf = self.shelf(&task.model)?;
        if shelf.exists() {
            // Sans propriétaire : une version connue n'aurait pas pu être réinstallée.
            fs::remove_dir_all(&shelf)?;
        }
        if let Some(parent) = shelf.parent() {
            fs::create_dir_all(parent)?;
        }
        tp_platform::files::publish(&self.staging(task.task_id), &shelf)?;
        let body = serde_json::to_string(known)?;
        let (model, now) = (&task.model, now_ms());
        self.transaction(|db| {
            if aside.is_none() {
                let sql = "UPDATE models SET active = 0 WHERE id = ?1";
                db.execute(sql, [&model.model_id.0])?;
            }
            db.execute(
                "INSERT INTO models(id, release, source, sha256, size_bytes, body, state, reason,
                   active, installed_at, tested_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, iif(?7 IS NULL, 'ready', 'quarantined'), ?7,
                   ?7 IS NULL, ?8, ?8)",
                (
                    &model.model_id.0,
                    &model.release.0,
                    word(&known.source),
                    &known.sha256,
                    known.size,
                    body,
                    aside,
                    now,
                ),
            )?;
            let sql = "DELETE FROM install_tasks WHERE id = ?1";
            db.execute(sql, [word(&task.task_id)])?;
            Ok(())
        })?;
        lock(&self.hub.online).remove(&task.task_id);
        lock(&self.hub.files).remove(&task.task_id);
        Ok(aside.map_or(End::Ready, End::Aside))
    }

    /// Un modèle à l'écart vient de réussir son essai : il peut servir, s'il est le seul.
    pub(super) fn back_in_service(&self, model: &ModelRef) -> Result<()> {
        self.transaction(|db| {
            let sql = "UPDATE models SET state = 'ready', reason = NULL, tested_at = ?3
                       WHERE id = ?1 AND release = ?2";
            db.execute(sql, (&model.model_id.0, &model.release.0, now_ms()))?;
            shelf::promote(db, &model.model_id)
        })?;
        self.tell_shelf(model, ModelState::Ready, None);
        Ok(())
    }

    /// Dossier des modèles et de ce qui n'est pas encore admis.
    pub fn prepare_models(&self) -> Result<()> {
        fs::create_dir_all(self.folders.models.join(STAGING))?;
        Ok(())
    }
}

/// Ce que l'essai apprend d'un fichier importé : son facteur, donc son usage.
fn learn(known: &mut Known, passed: &trial::Passed) {
    if passed.scale > 1 {
        known.kind = ModelKind::SuperResolution;
        known.capabilities.scales = vec![passed.scale];
    }
}

/// Ouvre un fichier que personne ne peut plus modifier.
fn hold(path: &Path) -> Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    let mut options = File::options();
    Ok(options.read(true).share_mode(SHARE_READ).open(path)?)
}
