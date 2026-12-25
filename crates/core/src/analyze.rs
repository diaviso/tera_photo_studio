//! Mesures de tri et recherche des originaux déplacés : deux travaux de fond.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rusqlite::Connection;
use sha2::{Digest, Sha256};
use tp_image_core::raster::hex;
use tp_platform::files::FileId;
use tp_protocol::commands::{JobAccepted, JobKind};
use tp_protocol::common::*;
use tp_protocol::events::JobPhase;
use tp_protocol::worker::*;

use crate::Inner;
use crate::db::{Word, list, word};
use crate::fault::{Fault, Result};
use crate::import::{THUMB_EDGE, walk};
use crate::jobs::{Job, OVER, Outcome, insert, reject};
use crate::places::{self, Found, locate, modified};
use crate::size::MAX_PIXELS;
use crate::store::Task;
use crate::time::{now_ms, photo_ms};

/// Sous cette netteté, le flou se voit sans zoomer. Étalonné sur 26 photos : nettes
/// au-dessus de 0,43 ; floues de 2 pixels sur 1536, au plus 0,26.
pub const BLURRY: f64 = 0.27;
const DARK: f64 = 0.13;
/// Part de l'image sans aucun détail dans les blancs.
const BURNT: f64 = 0.25;
/// Une longue analyse prévient l'interface à ce rythme.
const TELL_EVERY: Duration = Duration::from_secs(1);

/// Ce que le moteur dit d'une photo, vignette comprise.
pub struct Inspected {
    pub info: ProbeInfo,
    pub measured: PhotoMetrics,
    pub warnings: Vec<MessageKey>,
    pub thumb: Vec<u8>,
}

/// Lit toute l'image `in.bin` du travail : une photo abîmée est reconnue ici.
pub fn inspect(inner: &Inner, task: &mut Task<'_>, sha256: &str) -> Result<Inspected> {
    let input = vec![(task.path("in.bin"), sha256.to_owned())];
    let step = Operation::ImageProbe(Empty {});
    let WorkerResult::Probe { info, .. } = task.run(inner, step, input.clone(), None, 0)? else {
        return Err(Fault::ENGINE);
    };
    let path = inner.folders.job(task.job).join("thumb.jpg");
    let _ = fs::remove_file(&path);
    let step = Operation::ImageThumbnail(ThumbnailParams {
        max_pixels: MAX_PIXELS,
        long_edge: THUMB_EDGE,
    });
    let pixels = u64::from(info.size.width) * u64::from(info.size.height);
    let WorkerResult::Thumbnail {
        measured,
        warning_keys: warnings,
        ..
    } = task.run(inner, step, input, Some("thumb.jpg"), pixels)?
    else {
        return Err(Fault::ENGINE);
    };
    let thumb = fs::read(path)?;
    if !thumb.starts_with(&[0xff, 0xd8]) || thumb.len() > 2 << 20 {
        return Err(Fault::ENGINE);
    }
    Ok(Inspected {
        info,
        measured,
        warnings,
        thumb,
    })
}

/// Retient les mesures. `None` : la photo n'a pas pu être mesurée, on n'insiste pas.
pub fn record(db: &Connection, asset: AssetId, m: Option<&PhotoMetrics>) -> Result<()> {
    let blurry = m.and_then(|m| m.sharpness).is_some_and(|s| s.0 < BLURRY);
    db.execute(
        "INSERT OR REPLACE INTO diagnostics(asset_id, version, sharpness, brightness, black, white,
           fingerprint, colours, blurry, dark, bright, created_at,
           low, high, noise, light_red, light_blue)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
        rusqlite::params![
            word(&asset),
            m.map_or(MEASURE_VERSION, |m| m.version),
            m.and_then(|m| m.sharpness).map(|s| s.0),
            m.map(|m| m.brightness.0),
            m.map(|m| m.black.0),
            m.map(|m| m.white.0),
            m.map(|m| &m.fingerprint),
            m.map(|m| &m.colours),
            blurry,
            m.is_some_and(|m| m.brightness.0 < DARK),
            m.is_some_and(|m| m.white.0 >= BURNT),
            now_ms(),
            m.map(|m| m.low.0),
            m.map(|m| m.high.0),
            m.and_then(|m| m.noise).map(|n| n.0),
            m.and_then(|m| m.light).map(|l| l.red),
            m.and_then(|m| m.light).map(|l| l.blue),
        ],
    )?;
    Ok(())
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Listed {
    assets: Vec<AssetId>,
    listed: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Search {
    folders: Vec<String>,
    assets: Vec<AssetId>,
}

fn sha256(file: &mut File, cancelled: &dyn Fn() -> bool) -> Result<String> {
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        if cancelled() {
            return Err(Fault::CANCELLED);
        }
        match file.read(&mut buffer)? {
            0 => return Ok(hex(&hash.finalize())),
            n => hash.update(&buffer[..n]),
        }
    }
}

impl Inner {
    pub fn plan_analysis(&self, assets: Vec<AssetId>) -> Result<JobAccepted> {
        self.db(|db| crate::library::known(db, &assets))?;
        let body = serde_json::to_string(&Listed {
            listed: !assets.is_empty(),
            assets,
        })?;
        let job_id = self.db(|db| insert(db, JobKind::Analyze, None, None, &body))?;
        self.wake();
        Ok(JobAccepted { job_id })
    }

    /// Photos dont l'original est là et que cette version ne sait pas encore trier.
    fn unanalyzed(&self) -> Result<Vec<AssetId>> {
        let sql = "SELECT a.id FROM assets a WHERE a.removed_at IS NULL AND a.source = 'available'
                   AND NOT EXISTS (SELECT 1 FROM diagnostics d WHERE d.asset_id = a.id
                   AND d.version >= ?1) ORDER BY a.seq DESC LIMIT 100000";
        self.db(|db| {
            let mut q = db.prepare(sql)?;
            let rows = q.query_map([MEASURE_VERSION], |r| Ok(r.get::<_, Word<_>>(0)?.0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// Une sauvegarde remise en place ne contient pas les vignettes : ces photos seront
    /// mesurées de nouveau, vignette comprise. Celles qui n'ont pas pu l'être restent ainsi.
    fn forget_lost_thumbs(&self) -> Result<()> {
        let sql = "SELECT a.id FROM assets a JOIN diagnostics d ON d.asset_id = a.id
                   WHERE a.removed_at IS NULL AND a.source = 'available'
                   AND d.brightness IS NOT NULL";
        // Le catalogue d'abord : une photo importée entre-temps a déjà écrit sa vignette.
        let mut lost: Vec<AssetId> = self.db(|db| {
            let mut q = db.prepare(sql)?;
            let rows = q.query_map([], |r| Ok(r.get::<_, Word<_>>(0)?.0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })?;
        let there: HashSet<PathBuf> = fs::read_dir(&self.folders.thumbs)?
            .filter_map(|e| Some(e.ok()?.path()))
            .collect();
        lost.retain(|id| !there.contains(&self.folders.thumb(*id)));
        if lost.is_empty() {
            return Ok(());
        }
        self.transaction(|db| {
            let sql = "DELETE FROM diagnostics
                       WHERE asset_id IN (SELECT value FROM json_each(?1))";
            db.execute(sql, [list(&lost)])?;
            Ok(())
        })
    }

    /// Au démarrage : mesure ce qui ne l'est pas, sans retarder le reste.
    pub fn analyze_leftovers(&self) -> Result<()> {
        self.forget_lost_thumbs()?;
        let sql =
            format!("SELECT count(*) FROM jobs WHERE kind = 'analyze' AND state NOT IN {OVER}");
        let planned: u32 = self.db(|db| Ok(db.query_row(&sql, [], |r| r.get(0))?))?;
        if planned == 0 && !self.unanalyzed()?.is_empty() {
            self.plan_analysis(Vec::new())?;
        }
        Ok(())
    }

    pub fn analyze(&self, task: &mut Task<'_>, job: &Job) -> Result<Outcome> {
        let mut body: Listed = serde_json::from_str(&job.body)?;
        let (mut report, start) = self.saved_report(job.id)?;
        if !body.listed {
            body = Listed {
                assets: self.unanalyzed()?,
                listed: true,
            };
            self.save_body(job.id, &body)?;
        }
        let total = body.assets.len();
        let mut told = Instant::now();
        for (i, asset) in body.assets.iter().enumerate().skip(start) {
            task.check()?;
            // Un import demandé entre-temps passe devant ; l'analyse reprendra ici.
            if self.import_waiting()? {
                return Err(Fault::LATER);
            }
            (task.progress)(JobPhase::Decode, i as u32, total as u32);
            match self.measure_again(task, *asset) {
                Ok(()) => report.succeeded += 1,
                Err(e) if e.stops_all() => return Err(e),
                Err(e) => {
                    self.write_log("analyze.photo", e.key);
                    let sql = "SELECT name FROM assets WHERE id = ?1";
                    let name: Result<String> =
                        self.db(|db| Ok(db.query_row(sql, [word(asset)], |r| r.get(0))?));
                    let gone = e.key.starts_with("errors.source");
                    let key = if gone { "files.missing" } else { e.key };
                    // Effacée du catalogue entre-temps : rien à signaler.
                    if let Ok(name) = name {
                        reject(&mut report, &name, key);
                        if !gone {
                            self.db(|db| record(db, *asset, None))?;
                        }
                    }
                }
            }
            self.save_report(job.id, &report, i + 1)?;
            if told.elapsed() > TELL_EVERY {
                told = Instant::now();
                self.touch();
            }
        }
        (task.progress)(JobPhase::Decode, total as u32, total as u32);
        self.touch();
        Ok(Outcome::default())
    }

    fn measure_again(&self, task: &mut Task<'_>, asset: AssetId) -> Result<()> {
        let sha256 = self.copy_source(task, asset, "in.bin")?;
        let found = inspect(self, task, &sha256)?;
        self.folders.write_thumb(asset, &found.thumb)?;
        self.transaction(|db| {
            db.execute(
                "UPDATE assets SET camera = ?2, taken_ms = ?3, thumb_hash = ?4,
                   thumb_version = thumb_version + 1 WHERE id = ?1",
                (
                    word(&asset),
                    found.info.camera.map(|c| c.0),
                    found.info.taken_at.as_ref().and_then(photo_ms),
                    crate::recipe::neutral_hash(),
                ),
            )?;
            record(db, asset, Some(&found.measured))?;
            Ok(places::index(db, &word(&asset))?)
        })?;
        // Elle montre l'original : une photo retouchée attend la sienne.
        self.redraw_thumbs();
        Ok(())
    }

    pub fn plan_relink(&self, folders: Vec<PathBuf>, assets: Vec<AssetId>) -> Result<JobAccepted> {
        self.db(|db| crate::library::known(db, &assets))?;
        let folders = self.outside(folders)?;
        let body = serde_json::to_string(&Search { folders, assets })?;
        let job_id = self.db(|db| insert(db, JobKind::Relink, None, None, &body))?;
        self.wake();
        Ok(JobAccepted { job_id })
    }

    /// Cherche les originaux déplacés. Seul un contenu identique est accepté.
    pub fn relink(&self, task: &mut Task<'_>, job: &Job) -> Result<Outcome> {
        let body: Search = serde_json::from_str(&job.body)?;
        let sql = "SELECT id, size_bytes, content_sha256, name FROM assets
                   WHERE removed_at IS NULL AND source <> 'available'
                   AND (?1 = '[]' OR id IN (SELECT value FROM json_each(?1)))";
        type Lost = (AssetId, u64, String, String);
        let lost: Vec<Lost> = self.db(|db| {
            let mut q = db.prepare(sql)?;
            let rows = q.query_map([list(&body.assets)], |r| {
                Ok((r.get::<_, Word<_>>(0)?.0, r.get(1)?, r.get(2)?, r.get(3)?))
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })?;
        let mut wanted: HashMap<(u64, String), (AssetId, String)> = HashMap::new();
        for (id, bytes, sha, name) in lost {
            wanted.insert((bytes, sha), (id, name));
        }
        let sizes: Vec<u64> = wanted.keys().map(|k| k.0).collect();
        (task.progress)(JobPhase::Prepare, 0, 0);
        let mut files = Vec::new();
        for f in &body.folders {
            walk(Path::new(f), 32, &mut files, &mut |_, _| {}, task.cancelled)?;
        }
        // La taille suffit à écarter presque tout, sans rien lire.
        files.retain(|f| fs::metadata(f).is_ok_and(|m| sizes.contains(&m.len())));
        let (mut report, _) = self.saved_report(job.id)?;
        let total = files.len();
        for (i, path) in files.iter().enumerate() {
            task.check()?;
            if wanted.is_empty() {
                break;
            }
            (task.progress)(JobPhase::Check, i as u32, total as u32);
            let Ok(mut file) = File::open(path) else {
                continue;
            };
            let (meta, identity) = (file.metadata()?, FileId::of(&file)?.text());
            let sha = match sha256(&mut file, task.cancelled) {
                Ok(sha) => sha,
                Err(e) if e == Fault::CANCELLED => return Err(e),
                Err(_) => continue,
            };
            let Some((asset, _)) = wanted.remove(&(meta.len(), sha)) else {
                continue;
            };
            let found = Found {
                path,
                identity: &identity,
                bytes: meta.len(),
                modified_ms: modified(&meta),
            };
            self.transaction(|db| {
                locate(db, asset, &found)?;
                places::prune_folders(db)?;
                Ok(())
            })?;
            report.succeeded += 1;
            self.save_report(job.id, &report, 0)?;
        }
        (task.progress)(JobPhase::Check, total as u32, total as u32);
        let mut names: Vec<String> = wanted.into_values().map(|w| w.1).collect();
        names.sort();
        for name in names {
            reject(&mut report, &name, "files.not_found_there");
        }
        self.save_report(job.id, &report, 0)?;
        self.touch();
        Ok(Outcome::default())
    }
}
