//! Images de travail sur disque : photos décodées et résultats.
//!
//! Elles se recalculent à l'identique. On peut donc effacer les plus anciennes
//! pour garder de la place, sans rien perdre.

use std::fs::{self, File};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension};
use tp_image_core::raster::{Reader, Rows};
use tp_protocol::common::*;
use tp_protocol::events::{EventBody, JobPhase, StorageWarning};
use tp_protocol::worker::*;

use crate::db::{Word, word};
use crate::engine::{Engine, Request, SHARE_READ};
use crate::enhance::Noted;
use crate::fault::{Fault, Result};
use crate::size::{MAX_PIXELS, pixels, work_bytes};
use crate::time::now_ms;
use crate::{Inner, lock};

/// Place toujours laissée libre sur le disque.
const RESERVE: u64 = 512 << 20;

/// Travail en cours, vu par les étapes qui le composent.
pub struct Task<'a> {
    pub engine: &'a mut Engine,
    pub job: JobId,
    pub cancelled: &'a dyn Fn() -> bool,
    pub progress: &'a mut dyn FnMut(JobPhase, u32, u32),
}

/// Tant qu'elle existe, l'image n'est pas effacée du disque.
pub struct Pin<'a> {
    inner: &'a Inner,
    pub id: ArtifactId,
    pub sha256: String,
}

impl Drop for Pin<'_> {
    fn drop(&mut self) {
        let mut pinned = lock(&self.inner.pinned);
        if let Some(n) = pinned.get_mut(&self.id) {
            *n -= 1;
            if *n == 0 {
                pinned.remove(&self.id);
            }
        }
    }
}

struct Decoding<'a>(&'a Inner, AssetId);

impl Drop for Decoding<'_> {
    fn drop(&mut self) {
        lock(&self.0.decoding).remove(&self.1);
        self.0.decoded.notify_all();
    }
}

/// Taille d'une photo redressée, et nombre de ses canaux.
pub fn asset_size(db: &Connection, asset: AssetId) -> Result<(PixelSize, u64)> {
    let sql = "SELECT width, height, has_alpha FROM assets WHERE id = ?1";
    let row = db.query_row(sql, [word(&asset)], |r| {
        let size = PixelSize {
            width: r.get(0)?,
            height: r.get(1)?,
        };
        Ok((size, 3 + r.get::<_, u64>(2)?))
    });
    row.optional()?
        .ok_or(Fault::missing("errors.photo_unknown"))
}

/// Durée admise pour une opération sur tant de pixels : très large, sert de filet.
pub fn time_limit(pixels: u64) -> Duration {
    Duration::from_secs(120 + pixels / 1_000_000 * 4)
}

impl Task<'_> {
    /// Opération sans recette : lire, mesurer, écrire.
    pub fn run(
        &mut self,
        inner: &Inner,
        step: Operation,
        inputs: Vec<(String, String)>,
        output: Option<&str>,
        pixels: u64,
    ) -> Result<WorkerResult> {
        self.run_in(IdentityMode::Strict, inner, step, inputs, output, pixels)
    }

    /// Opération qui suit la recette d'une photo, dans son mode.
    pub fn run_in(
        &mut self,
        mode: IdentityMode,
        inner: &Inner,
        step: Operation,
        inputs: Vec<(String, String)>,
        output: Option<&str>,
        pixels: u64,
    ) -> Result<WorkerResult> {
        let request = Request {
            job: self.job,
            mode,
            step,
            inputs,
            output: output.map(|o| self.path(o)),
            limit: time_limit(pixels),
            cancelled: self.cancelled,
        };
        Ok(self.engine.run(&inner.launcher, request, self.progress)?.0)
    }

    /// Chemin d'un fichier du travail, vu du moteur.
    pub fn path(&self, name: &str) -> String {
        format!("jobs/{}/{name}", self.job.0)
    }

    pub fn check(&self) -> Result<()> {
        if (self.cancelled)() {
            Err(Fault::CANCELLED)
        } else {
            Ok(())
        }
    }
}

/// Fichier que personne, moteur compris, ne peut modifier tant qu'il est ouvert.
pub fn open_locked(path: &std::path::Path) -> Result<File> {
    let options = File::options().read(true).share_mode(SHARE_READ).open(path);
    options.map_err(|_| Fault::new(ErrorCode::Internal, "errors.work_file"))
}

/// La réponse du moteur doit décrire le fichier que le cœur a lu lui-même.
pub fn as_told(result: &WorkerResult, sha256: &str, size: PixelSize) -> Result<()> {
    let honest = matches!(result, WorkerResult::File { sha256: s, size: z, .. }
        | WorkerResult::Blended { sha256: s, size: z, .. } if s.0 == sha256 && *z == size);
    if honest { Ok(()) } else { Err(Fault::ENGINE) }
}

impl Inner {
    pub fn store_file(&self, id: ArtifactId) -> PathBuf {
        self.folders.work.join(store_name(id))
    }

    /// Ouvre une image de travail et vérifie son empreinte.
    pub fn open_image(&self, pin: &Pin<'_>) -> Result<Reader> {
        let mut reader = Reader::from_file(open_locked(&self.store_file(pin.id))?)?;
        if reader.sha256()? != pin.sha256 {
            return Err(Fault::new(ErrorCode::Internal, "errors.work_file"));
        }
        Ok(reader)
    }

    pub fn pin(&self, id: ArtifactId, sha256: String) -> Pin<'_> {
        *lock(&self.pinned).entry(id).or_default() += 1;
        Pin {
            inner: self,
            id,
            sha256,
        }
    }

    /// Empreinte de l'image si elle est encore sur le disque.
    fn stored(&self, id: ArtifactId) -> Result<Option<Pin<'_>>> {
        // Retenue d'abord : elle ne peut plus disparaître pendant la vérification.
        let mut pin = self.pin(id, String::new());
        let row: Option<(String, u64)> = self.db(|db| {
            // À la minute près : un aperçu n'attend pas une écriture sur le disque.
            db.execute(
                "UPDATE artifacts SET last_used = ?2 WHERE id = ?1 AND last_used < ?2 - 60000",
                (word(&id), now_ms()),
            )?;
            let sql = "SELECT sha256, size_bytes FROM artifacts WHERE id = ?1 AND stored = 1";
            Ok(db
                .query_row(sql, [word(&id)], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?)
        })?;
        let Some((sha256, bytes)) = row else {
            return Ok(None);
        };
        let whole = fs::metadata(self.store_file(id)).is_ok_and(|m| m.len() == bytes);
        pin.sha256 = sha256;
        Ok(whole.then_some(pin))
    }

    /// Photo décodée et redressée. Décodée maintenant si elle ne l'est plus.
    pub fn base(&self, task: &mut Task<'_>, asset: AssetId) -> Result<Pin<'_>> {
        let mut busy = lock(&self.decoding);
        while !busy.insert(asset) {
            busy = self
                .decoded
                .wait_timeout(busy, Duration::from_millis(100))
                .map_or_else(|e| e.into_inner().0, |r| r.0);
            task.check()?;
        }
        drop(busy);
        let _turn = Decoding(self, asset);

        let sql = "SELECT id FROM artifacts WHERE asset_id = ?1 AND kind = 'base'";
        let known: Option<ArtifactId> = self.db(|db| {
            let id = db.query_row(sql, [word(&asset)], |r| r.get::<_, Word<_>>(0));
            Ok(id.optional()?.map(|w| w.0))
        })?;
        if let Some(id) = known
            && let Some(pin) = self.stored(id)?
        {
            return Ok(pin);
        }
        fs::create_dir_all(self.folders.job(task.job))?;
        let (size, channels) = self.asset_size(asset)?;
        self.make_room(work_bytes(size, channels) * 2)?;
        let source = self.copy_source(task, asset, "source.bin")?;
        let step = Operation::ImageDecode(DecodeParams {
            max_pixels: MAX_PIXELS,
            keep_encoded: false,
        });
        let input = vec![(task.path("source.bin"), source)];
        let result = task.run(self, step, input, Some("base.tpr"), pixels(size))?;
        let id = known.unwrap_or_else(ArtifactId::random);
        let (reader, sha256) = self.receive(task, "base.tpr", &result, size)?;
        drop(reader);
        self.keep(task, "base.tpr", id, sha256, |db, sha, bytes| {
            db.execute(
                "INSERT INTO artifacts(id, asset_id, kind, sha256, width, height, size_bytes,
                   stored, last_used, created_at) VALUES (?1, ?2, 'base', ?3, ?4, ?5, ?6, 1, ?7, ?7)
                 ON CONFLICT(id) DO UPDATE SET sha256 = ?3, size_bytes = ?6, stored = 1",
                (
                    word(&id),
                    word(&asset),
                    sha,
                    size.width,
                    size.height,
                    bytes,
                    now_ms(),
                ),
            )?;
            Ok(())
        })
    }

    /// Ouvre un fichier que le moteur vient d'écrire et refait son empreinte.
    /// Tant que le lecteur existe, le moteur ne peut plus y toucher.
    pub fn receive(
        &self,
        task: &Task<'_>,
        name: &str,
        result: &WorkerResult,
        size: PixelSize,
    ) -> Result<(Reader, String)> {
        let (reader, sha256) = self.reread(task, name, size)?;
        as_told(result, &sha256, size)?;
        Ok((reader, sha256))
    }

    /// Ouvre une image du travail, de cette taille, et calcule son empreinte.
    pub fn reread(&self, task: &Task<'_>, name: &str, size: PixelSize) -> Result<(Reader, String)> {
        let path = self.folders.job(task.job).join(name);
        let mut reader = Reader::from_file(open_locked(&path)?)?;
        let (sha256, info) = (reader.sha256()?, reader.info());
        if (info.width, info.height) != (size.width, size.height) {
            return Err(Fault::ENGINE);
        }
        Ok((reader, sha256))
    }

    /// Range une image reçue. Son empreinte est vérifiée à chaque usage : un échange
    /// de fichier entre-temps serait refusé.
    pub fn keep(
        &self,
        task: &Task<'_>,
        name: &str,
        id: ArtifactId,
        sha256: String,
        record: impl FnOnce(&Connection, &str, u64) -> Result<()>,
    ) -> Result<Pin<'_>> {
        let from = self.folders.job(task.job).join(name);
        let bytes = fs::metadata(&from)?.len();
        let pin = self.pin(id, sha256);
        let to = self.store_file(id);
        let _ = fs::remove_file(&to);
        fs::rename(&from, &to)?;
        self.transaction(|db| record(db, &pin.sha256, bytes))?;
        Ok(pin)
    }

    pub fn asset_size(&self, asset: AssetId) -> Result<(PixelSize, u64)> {
        self.db(|db| asset_size(db, asset))
    }

    /// Place que les images de travail peuvent prendre en tout.
    pub fn store_budget(&self) -> Result<u64> {
        let free = tp_platform::files::free_space(&self.folders.work)?;
        let sql = "SELECT coalesce(sum(size_bytes), 0) FROM artifacts WHERE stored = 1";
        let used = self.db(|db| Ok(db.query_row(sql, [], |r| r.get(0))?))?;
        Ok(self.store_limit(used, free))
    }

    pub fn store_limit(&self, used: u64, free: u64) -> u64 {
        let share = (used + free) / 10 * 3;
        let automatic = share.clamp(2 << 30, 60 << 30);
        let chosen = lock(&self.settings).resources.store_limit_bytes;
        self.config.store_limit.or(chosen).unwrap_or(automatic)
    }

    /// Efface les images de travail les plus anciennes jusqu'à pouvoir écrire `bytes`.
    pub fn make_room(&self, bytes: u64) -> Result<()> {
        loop {
            let free = tp_platform::files::free_space(&self.folders.work)?;
            let sql = "SELECT id, size_bytes FROM artifacts WHERE stored = 1 ORDER BY last_used";
            let rows: Vec<(ArtifactId, u64)> = self.db(|db| {
                let mut q = db.prepare(sql)?;
                let rows = q.query_map([], |r| Ok((r.get::<_, Word<_>>(0)?.0, r.get(1)?)))?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            })?;
            let used: u64 = rows.iter().map(|r| r.1).sum();
            let fits = free >= bytes + RESERVE;
            if fits && used + bytes <= self.store_limit(used, free) {
                return Ok(());
            }
            let pinned = lock(&self.pinned);
            let Some((id, _)) = rows.iter().find(|r| !pinned.contains_key(&r.0)) else {
                drop(pinned);
                if fits {
                    return Ok(());
                }
                self.emit(EventBody::StorageWarning(StorageWarning {
                    free_bytes: free,
                    required_bytes: bytes + RESERVE,
                }));
                return Err(Fault::SPACE);
            };
            // Le verrou est gardé : personne ne peut la retenir entre-temps.
            self.db(|db| {
                db.execute("UPDATE artifacts SET stored = 0 WHERE id = ?1", [word(id)])?;
                Ok(())
            })?;
            let _ = fs::remove_file(self.store_file(*id));
        }
    }

    /// Au démarrage : le disque et le catalogue se remettent d'accord.
    pub fn clean_work_folder(&self) -> Result<()> {
        let jobs = self.folders.work.join("jobs");
        if jobs.exists() {
            fs::remove_dir_all(&jobs)?;
        }
        fs::create_dir_all(&jobs)?;
        // Réécrites à la demande depuis le catalogue.
        let _ = fs::remove_dir_all(self.folders.work.join("luts"));
        self.sweep_masks()?;
        let store = self.folders.work.join("store");
        fs::create_dir_all(&store)?;
        let sql = "SELECT id, size_bytes FROM artifacts WHERE stored = 1";
        let mut known: std::collections::HashMap<String, (ArtifactId, u64)> = self.db(|db| {
            let mut q = db.prepare(sql)?;
            let rows = q.query_map([], |r| {
                let id: ArtifactId = r.get::<_, Word<_>>(0)?.0;
                Ok((format!("{}.tpr", id.0), (id, r.get(1)?)))
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })?;
        for entry in fs::read_dir(&store)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let expected = known.get(&name).map(|k| k.1);
            if entry.metadata().is_ok_and(|m| Some(m.len()) == expected) {
                known.remove(&name);
            } else {
                let _ = fs::remove_file(entry.path());
            }
        }
        self.transaction(|db| {
            for (id, _) in known.values() {
                db.execute("UPDATE artifacts SET stored = 0 WHERE id = ?1", [word(id)])?;
            }
            Ok(())
        })
    }

    /// Résultat contrôlé. Recalculé s'il a été effacé pour gagner de la place.
    pub fn master(&self, task: &mut Task<'_>, id: ArtifactId) -> Result<Pin<'_>> {
        if let Some(pin) = self.stored(id)? {
            return Ok(pin);
        }
        let sql = "SELECT asset_id, sha256, width, height, revision_id, engine FROM artifacts
                   WHERE id = ?1 AND kind = 'master'";
        let row = self.db(|db| {
            let row = db.query_row(sql, [word(&id)], |r| {
                let size = PixelSize {
                    width: r.get(2)?,
                    height: r.get(3)?,
                };
                Ok((
                    r.get::<_, Word<AssetId>>(0)?.0,
                    r.get::<_, String>(1)?,
                    size,
                    r.get::<_, Word<RevisionId>>(4)?.0,
                    r.get::<_, Option<String>>(5)?,
                ))
            });
            row.optional()?
                .ok_or(Fault::missing("errors.result_unknown"))
        })?;
        fs::create_dir_all(self.folders.job(task.job))?;
        let (asset, sha256, size, revision, noted) = row;
        let record = |db: &Connection, new: &str, _| {
            if new != sha256 {
                // Le moteur a changé depuis : ce n'est plus la même image.
                return Err(Fault::new(
                    ErrorCode::SourceChanged,
                    "errors.result_outdated",
                ));
            }
            db.execute("UPDATE artifacts SET stored = 1 WHERE id = ?1", [word(&id)])?;
            Ok(())
        };
        let noted = noted.and_then(|n| Noted::read(&n));
        if noted.as_ref().is_some_and(Noted::is_remote) {
            // Refaite à partir de l'image reçue, gardée ici : rien ne repart.
            return Ok(self.again_received(task, id, record)?.pin);
        }
        // La même méthode, avec le même modèle et la même sorte de puce.
        let ask = noted.and_then(|n| n.again());
        let photo = (asset, revision);
        let made = self.enlarge(task, photo, (size, ask.as_ref(), false), id, record)?;
        // La même image, au bit près : le contrôle et l'avis déjà notés valent toujours.
        Ok(made.pin)
    }
}

pub fn store_name(id: ArtifactId) -> String {
    format!("store/{}.tpr", id.0)
}
