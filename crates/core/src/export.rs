//! Export : un fichier écrit, relu, contrôlé, puis publié sans rien remplacer.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, Row};
use sha2::{Digest, Sha256};
use tp_image_core::color::{Gamut, Output};
use tp_image_core::raster::{Rows, hex};
use tp_platform::files::{free_space, publish};
use tp_protocol::commands::*;
use tp_protocol::common::*;
use tp_protocol::events::{EventBody, ExportStateChanged, JobPhase};
use tp_protocol::worker::*;

use crate::Inner;
use crate::db::{Word, word};
use crate::engine::hash_file;
use crate::fault::{Fault, Result};
use crate::jobs::{Job, Outcome, insert, reject};
use crate::names;
use crate::size::pixels;
use crate::store::{Task, open_locked, store_name};
use crate::time::{now_ms, text};
use crate::upscale::{REFUSED, open_plan, record_guard, save_plan};

const MAX_NUMBER: u32 = 10_000;

#[derive(serde::Serialize, serde::Deserialize)]
struct Item {
    artifact: ArtifactId,
    rendition: RenditionSpec,
    /// Nom sans extension.
    stem: String,
    size: PixelSize,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Plan {
    folder: String,
    items: Vec<Item>,
}

fn extension(format: OutputFormat) -> &'static str {
    match format {
        OutputFormat::Jpeg => "jpg",
        OutputFormat::Png => "png",
        OutputFormat::Tiff => "tif",
        OutputFormat::Webp => "webp",
    }
}

/// Plus grand côté accepté par le format.
fn longest(format: OutputFormat) -> u32 {
    match format {
        OutputFormat::Jpeg => 65_535,
        OutputFormat::Webp => 16_383,
        _ => u32::MAX,
    }
}

fn too_large(format: OutputFormat) -> &'static str {
    if format == OutputFormat::Webp {
        "export.too_large_for_webp"
    } else {
        "export.too_large_for_jpeg"
    }
}

/// Ce que cette version sait écrire.
fn delivered(r: &RenditionSpec) -> bool {
    let quality = r
        .quality
        .is_none_or(|q| q >= tp_export_guard::MIN_JPEG_QUALITY);
    // Le WebP est écrit sans perte : un réglage de qualité n'y aurait pas de sens.
    !(r.format == OutputFormat::Webp && r.quality.is_some())
        && !matches!(r.color, OutputColor::Custom { .. })
        && r.dimension.is_none()
        && r.watermark_id.is_none()
        && quality
}

const SUMMARY: &str = "SELECT seq, id, job_id, artifact_id, guard_id, state, file_name, width,
    height, sha256, error_code, published_at FROM exports";

fn summary(r: &Row<'_>) -> rusqlite::Result<(i64, ExportSummary)> {
    let guard: Option<Word<GuardId>> = r.get(4)?;
    let error: Option<Word<ErrorCode>> = r.get(10)?;
    let state: ExportState = r.get::<_, Word<_>>(5)?.0;
    let sha: Option<String> = r.get(9)?;
    let export = ExportSummary {
        export_id: r.get::<_, Word<_>>(1)?.0,
        job_id: r.get::<_, Word<_>>(2)?.0,
        artifact_id: r.get::<_, Word<_>>(3)?.0,
        guard_id: guard.map(|g| g.0),
        state,
        file_name: DisplayText(r.get(6)?),
        size: PixelSize {
            width: r.get(7)?,
            height: r.get(8)?,
        },
        sha256: sha
            .filter(|_| state == ExportState::Published)
            .map(Sha256Hex),
        error_code: error.map(|e| e.0),
        published_at: r.get::<_, Option<i64>>(11)?.map(text),
    };
    Ok((r.get(0)?, export))
}

/// Une ligne de la table `exports`, au moment de la produire.
struct Pending {
    id: ExportId,
    artifact: ArtifactId,
    rendition: RenditionSpec,
    folder: PathBuf,
    file_name: String,
    size: PixelSize,
    state: ExportState,
    sha256: Option<String>,
}

enum Done {
    Published,
    Skipped,
}

impl Inner {
    pub fn plan_export(&self, r: &ExportPlanRequest) -> Result<ExportPlanResponse> {
        if !r.renditions.iter().all(delivered) {
            return Err(Fault::invalid("errors.not_delivered"));
        }
        let folder = self.granted(r.destination_grant_id, Some(GrantKind::Folder))?;
        let folder = fs::canonicalize(folder)?;
        if folder.starts_with(fs::canonicalize(&self.folders.data)?) {
            return Err(Fault::invalid("errors.own_folder"));
        }
        let (mut plan, mut shown) = (Vec::new(), Vec::new());
        let mut taken = HashSet::new();
        let mut index = 0;
        for artifact in &r.artifact_ids {
            let (source, size) = self.exportable(*artifact)?;
            for (rank, rendition) in r.renditions.iter().enumerate() {
                index += 1;
                let e = extension(rendition.format);
                let base = names::from_template(&r.name_template.0, &source, size, index);
                // Deux photos de même nom, venues de deux dossiers.
                let mut n = 1;
                let mut stem = base.clone();
                while !taken.insert(format!("{stem}.{e}").to_lowercase()) {
                    n += 1;
                    stem = format!("{base} ({n})");
                }
                let file_name = format!("{stem}.{e}");
                let refused = size.width.max(size.height) > longest(rendition.format);
                shown.push(ExportPlanItem {
                    artifact_id: *artifact,
                    rendition: rank as u32,
                    already_exists: folder.join(&file_name).exists(),
                    file_name: DisplayText(file_name),
                    size,
                    estimated_bytes: None,
                    refused_key: refused.then(|| MessageKey(too_large(rendition.format).into())),
                });
                if !refused {
                    plan.push(Item {
                        artifact: *artifact,
                        rendition: rendition.clone(),
                        stem,
                        size,
                    });
                }
            }
        }
        if plan.is_empty() {
            let format = r
                .renditions
                .first()
                .map_or(OutputFormat::Jpeg, |r| r.format);
            return Err(Fault::invalid(too_large(format)));
        }
        let total = shown.len() as u32;
        shown.truncate(200);
        let folder = folder.to_str().ok_or(Fault::invalid("files.unreadable"))?;
        let body = serde_json::to_string(&Plan {
            folder: folder.to_owned(),
            items: plan,
        })?;
        let (plan_id, plan_hash) = self.db(|db| save_plan(db, "export", &body))?;
        Ok(ExportPlanResponse {
            plan_id,
            plan_hash,
            items: shown,
            total,
        })
    }

    /// Nom de la photo et taille du résultat, s'il a passé le contrôle.
    fn exportable(&self, id: ArtifactId) -> Result<(String, PixelSize)> {
        let sql = "SELECT a.width, a.height,
            (SELECT name FROM assets p WHERE p.id = a.asset_id),
            (SELECT verdict FROM guards g WHERE g.artifact_id = a.id AND g.export_id IS NULL
             AND g.artifact_hash = a.sha256 ORDER BY seq DESC LIMIT 1),
            a.asset_id, a.revision_id
            FROM artifacts a WHERE a.id = ?1 AND a.kind = 'master'";
        let row = self.db(|db| {
            let row = db.query_row(sql, [word(&id)], |r| {
                let size = PixelSize {
                    width: r.get(0)?,
                    height: r.get(1)?,
                };
                let (name, verdict) = (r.get::<_, Option<String>>(2)?, r.get(3)?);
                let photo = (r.get::<_, Word<_>>(4)?.0, r.get::<_, Word<_>>(5)?.0);
                Ok((name.unwrap_or_default(), size, verdict, photo))
            });
            row.optional()?
                .ok_or(Fault::missing("errors.result_unknown"))
        })?;
        let (name, size, verdict, (asset, revision)): (_, _, Option<Word<GuardVerdict>>, _) = row;
        if !verdict.is_some_and(|v| v.0 == GuardVerdict::Pass) {
            return Err(REFUSED);
        }
        // Une personne a pu être signalée depuis.
        self.permitted(asset, revision)?;
        Ok((name, size))
    }

    pub fn start_export(&self, r: &ExportStartRequest) -> Result<ExportStartResponse> {
        let skip = match r.collision {
            CollisionPolicy::Rename => false,
            CollisionPolicy::Skip => true,
            // Remplacer un fichier demandera une confirmation de Windows : pas en 0.1.
            CollisionPolicy::Replace => return Err(Fault::invalid("errors.not_delivered")),
        };
        let response = self.transaction(|db| {
            let (body, started) = open_plan(db, "export", r.plan_id, &r.plan_hash)?;
            let plan: Plan = serde_json::from_str(&body)?;
            let total = plan.items.len() as u32;
            if let Some(job) = started {
                let job_id = serde_json::from_value(job.into())?;
                return Ok(ExportStartResponse { job_id, total });
            }
            let job_id = insert(
                db,
                JobKind::Export,
                None,
                None,
                if skip { "skip" } else { "rename" },
            )?;
            for i in &plan.items {
                let e = extension(i.rendition.format);
                db.execute(
                    "INSERT INTO exports(id, job_id, artifact_id, rendition, folder, file_name,
                       width, height, state, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'pending', ?9)",
                    (
                        word(&ExportId::random()),
                        word(&job_id),
                        word(&i.artifact),
                        serde_json::to_string(&i.rendition)?,
                        &plan.folder,
                        format!("{}.{e}", i.stem),
                        i.size.width,
                        i.size.height,
                        now_ms(),
                    ),
                )?;
            }
            db.execute(
                "UPDATE plans SET started_as = ?2 WHERE id = ?1",
                (word(&r.plan_id), word(&job_id)),
            )?;
            Ok(ExportStartResponse { job_id, total })
        })?;
        self.wake();
        Ok(response)
    }

    fn set_export(&self, id: ExportId, state: ExportState, error: Option<ErrorCode>) -> Result<()> {
        self.db(|db| {
            db.execute(
                "UPDATE exports SET state = ?2, error_code = ?3 WHERE id = ?1",
                (word(&id), word(&state), error.map(|e| word(&e))),
            )?;
            Ok(())
        })?;
        self.announce_export(id, state, error);
        Ok(())
    }

    fn announce_export(&self, export_id: ExportId, state: ExportState, error: Option<ErrorCode>) {
        self.emit(EventBody::ExportState(ExportStateChanged {
            export_id,
            state,
            error_code: error,
        }));
    }

    /// Marque annulés les fichiers pas encore produits.
    pub fn close_exports(&self, job: JobId, only: Option<ExportId>) -> Result<()> {
        let sql = "UPDATE exports SET state = 'cancelled'
                   WHERE job_id = ?1 AND state = 'pending' AND (?2 IS NULL OR id = ?2)";
        self.db(|db| {
            db.execute(sql, (word(&job), only.map(|e| word(&e))))?;
            Ok(())
        })
    }

    pub fn reopen_exports(&self, job: JobId) -> Result<()> {
        let sql = "UPDATE exports SET state = 'pending', error_code = NULL
                   WHERE job_id = ?1 AND state IN ('cancelled', 'failed')";
        self.db(|db| {
            db.execute(sql, [word(&job)])?;
            Ok(())
        })
    }

    pub fn cancel_export(&self, id: ExportId) -> Result<ExportSummary> {
        let export = self.read_export(id)?;
        if export.state != ExportState::Pending {
            return Err(Fault::invalid("errors.not_possible_now"));
        }
        self.close_exports(export.job_id, Some(id))?;
        let export = self.read_export(id)?;
        self.announce_export(id, export.state, None);
        Ok(export)
    }

    fn read_export(&self, id: ExportId) -> Result<ExportSummary> {
        let sql = format!("{SUMMARY} WHERE id = ?1");
        self.db(|db| {
            let row = db.query_row(&sql, [word(&id)], summary).optional()?;
            Ok(row.ok_or(Fault::missing("errors.export_unknown"))?.1)
        })
    }

    pub fn list_exports(&self, r: &ExportListRequest) -> Result<ExportListResponse> {
        let before = crate::commands::position(r.cursor.as_ref())?;
        let sql = format!(
            "{SUMMARY} WHERE seq < ?1 AND (?2 IS NULL OR job_id = ?2) ORDER BY seq DESC LIMIT ?3"
        );
        let rows = self.db(|db| {
            let mut q = db.prepare(&sql)?;
            let job = r.job_id.map(|j| word(&j));
            let rows = q.query_map((before, job, r.limit), summary)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })?;
        Ok(ExportListResponse {
            next_cursor: crate::commands::next(&rows, r.limit),
            items: rows.into_iter().map(|r| r.1).collect(),
        })
    }

    pub fn reveal_export(&self, id: ExportId) -> Result<Empty> {
        let sql = "SELECT folder, file_name FROM exports WHERE id = ?1 AND state = 'published'";
        let row: Option<(String, String)> = self.db(|db| {
            let row = db.query_row(sql, [word(&id)], |r| Ok((r.get(0)?, r.get(1)?)));
            Ok(row.optional()?)
        })?;
        let (folder, name) = row.ok_or(Fault::missing("errors.export_unknown"))?;
        let file = Path::new(&folder).join(name);
        if !file.is_file() {
            return Err(Fault::missing("errors.file_missing"));
        }
        self.host.reveal(&file);
        Ok(Empty {})
    }

    pub fn export(&self, task: &mut Task<'_>, job: &Job) -> Result<Outcome> {
        let skip = job.body == "skip";
        let rows = self.db(|db| pending(db, job.id))?;
        let mut failure = None;
        for e in rows {
            if (task.cancelled)() {
                if !self.stopping() {
                    self.close_exports(job.id, None)?;
                }
                return Err(Fault::CANCELLED);
            }
            let done = self.export_one(task, &e, skip);
            // Après un échec, rien ne doit rester à côté des photos de l'utilisateur.
            if done.is_err() {
                let _ = fs::remove_file(partial(&e));
            }
            match done {
                Ok(Done::Published) => self.announce_export(e.id, ExportState::Published, None),
                Ok(Done::Skipped) => self.set_export(e.id, ExportState::Skipped, None)?,
                Err(f) if f == Fault::CANCELLED => {
                    let state = if self.stopping() {
                        ExportState::Pending
                    } else {
                        ExportState::Cancelled
                    };
                    self.set_export(e.id, state, None)?;
                    if !self.stopping() {
                        self.close_exports(job.id, None)?;
                    }
                    return Err(f);
                }
                Err(f) => {
                    self.write_log("export.file", f.key);
                    self.set_export(e.id, ExportState::Failed, Some(f.code))?;
                    failure = Some((f, e.file_name.clone()));
                }
            }
            self.export_report(job.id, failure.as_ref())?;
        }
        let (report, _) = self.saved_report(job.id)?;
        match failure {
            // Tout a échoué : le travail porte la raison du dernier fichier.
            Some((f, _)) if report.succeeded + report.skipped == 0 => Err(f),
            _ => Ok(Outcome::default()),
        }
    }

    /// Bilan recalculé depuis la table : exact même après une interruption.
    fn export_report(&self, job: JobId, last: Option<&(Fault, String)>) -> Result<()> {
        let (mut report, _) = self.saved_report(job)?;
        let sql = "SELECT sum(state = 'published'), sum(state = 'skipped'), sum(state = 'failed')
                   FROM exports WHERE job_id = ?1";
        let (published, skipped, failed): (u32, u32, u32) = self.db(|db| {
            let row = |r: &Row<'_>| Ok((r.get(0)?, r.get(1)?, r.get(2)?));
            Ok(db.query_row(sql, [word(&job)], row)?)
        })?;
        if let Some((fault, name)) = last.filter(|_| failed > report.failed) {
            reject(&mut report, name, fault.key);
        }
        (report.succeeded, report.skipped, report.failed) = (published, skipped, failed);
        self.save_report(job, &report, 0)
    }

    fn export_one(&self, task: &mut Task<'_>, e: &Pending, skip: bool) -> Result<Done> {
        if e.state == ExportState::Verifying && self.already_published(e)? {
            return Ok(Done::Published);
        }
        let _ = fs::remove_file(partial(e));
        if skip && e.folder.join(&e.file_name).exists() {
            return Ok(Done::Skipped);
        }
        if !e.folder.is_dir() {
            return Err(Fault::missing("errors.folder_missing"));
        }
        self.set_export(e.id, ExportState::Writing, None)?;
        let made = self.write_and_check(task, e)?;

        let folder = self.folders.job(task.job);
        let source = folder.join(&made.name);
        let bytes = fs::metadata(&source)?.len();
        if free_space(&e.folder)? < bytes + (1 << 20) {
            return Err(Fault::SPACE);
        }
        (task.progress)(JobPhase::Publish, 0, 1);
        copy_out(&source, &partial(e), &made.sha256)?;
        let stem = names::stem(&e.file_name);
        for n in 1..=MAX_NUMBER {
            let name = names::numbered(stem, extension(e.rendition.format), n);
            // Noté avant d'agir : après une coupure, on saura si le fichier est sorti.
            self.db(|db| {
                db.execute(
                    "UPDATE exports SET file_name = ?2, sha256 = ?3, guard_id = ?4,
                       state = 'verifying' WHERE id = ?1",
                    (word(&e.id), &name, &made.sha256, word(&made.guard)),
                )?;
                Ok(())
            })?;
            match publish(&partial(e), &e.folder.join(&name)) {
                Ok(()) => {
                    self.mark_published(e.id)?;
                    (task.progress)(JobPhase::Publish, 1, 1);
                    return Ok(Done::Published);
                }
                Err(x) if x.kind() == ErrorKind::AlreadyExists && skip => {
                    let _ = fs::remove_file(partial(e));
                    return Ok(Done::Skipped);
                }
                Err(x) if x.kind() == ErrorKind::AlreadyExists => {}
                Err(x) => return Err(x.into()),
            }
        }
        Err(Fault::invalid("errors.too_many_copies"))
    }

    fn mark_published(&self, id: ExportId) -> Result<()> {
        self.db(|db| {
            db.execute(
                "UPDATE exports SET state = 'published', published_at = ?2, error_code = NULL
                 WHERE id = ?1",
                (word(&id), now_ms()),
            )?;
            Ok(())
        })
    }

    /// Coupure entre le dernier renommage et l'écriture au catalogue.
    fn already_published(&self, e: &Pending) -> Result<bool> {
        let Some(sha) = &e.sha256 else {
            return Ok(false);
        };
        if partial(e).exists() {
            return Ok(false);
        }
        let same = File::open(e.folder.join(&e.file_name))
            .and_then(|mut f| hash_file(&mut f))
            .is_ok_and(|found| found == *sha);
        if same {
            self.mark_published(e.id)?;
        }
        Ok(same)
    }

    /// Écrit le fichier dans le dossier de travail, le relit et le contrôle.
    fn write_and_check(&self, task: &mut Task<'_>, e: &Pending) -> Result<Made> {
        let count = pixels(e.size);
        self.exportable(e.artifact)?;
        let master = self.master(task, e.artifact)?;
        let mut reference = self.open_image(&master)?;
        let sql = "SELECT asset_id FROM artifacts WHERE id = ?1";
        let asset = self.db(|db| {
            let id = db.query_row(sql, [word(&e.artifact)], |r| r.get::<_, Word<_>>(0))?;
            Ok(id.0)
        })?;
        let folder = self.folders.job(task.job);
        let name = format!("out.{}", extension(e.rendition.format));
        for old in [name.as_str(), "read.tpr", "source.bin"] {
            let _ = fs::remove_file(folder.join(old));
        }
        self.make_room(count * 16)?;
        let mut inputs = vec![(store_name(master.id), master.sha256.clone())];
        if e.rendition.metadata != MetadataPolicy::None {
            let sha = self.copy_source(task, asset, "source.bin")?;
            inputs.push((task.path("source.bin"), sha));
        }
        let encode = Operation::ImageEncode(EncodeParams {
            rendition: e.rendition.clone(),
        });
        task.run(self, encode, inputs, Some(&name), count)?;

        // À partir d'ici, le moteur ne peut plus modifier ce fichier.
        let mut written = open_locked(&folder.join(&name))?;
        let sha256 = hash_file(&mut written)?;
        let decode = Operation::ImageDecode(DecodeParams {
            max_pixels: crate::size::MAX_PIXELS,
            keep_encoded: true,
        });
        let input = vec![(task.path(&name), sha256.clone())];
        let result = task.run(self, decode, input, Some("read.tpr"), count)?;
        let (mut back, _) = self.receive(task, "read.tpr", &result, e.size)?;
        let out = Output {
            gamut: match e.rendition.color {
                OutputColor::Srgb | OutputColor::Custom { .. } => Gamut::Srgb,
                OutputColor::DisplayP3 => Gamut::DisplayP3,
                OutputColor::AdobeRgb => Gamut::AdobeRgb,
                OutputColor::Prophoto => Gamut::Prophoto,
            },
            sixteen_bits: e.rendition.bit_depth == BitDepth::Sixteen,
            alpha: e.rendition.format != OutputFormat::Jpeg && reference.info().channels == 4,
        };
        let verdict = {
            let (progress, cancelled) = (&mut *task.progress, task.cancelled);
            let mut tick = |done, total| {
                progress(JobPhase::Check, done, total);
                !cancelled()
            };
            let quality = e.rendition.quality;
            tp_export_guard::check_file(&mut reference, &mut back, out, quality, &mut tick)?
        };
        let guard = self.db(|db| {
            record_guard(
                db,
                (e.artifact, Some(e.id)),
                &sha256,
                &master.sha256,
                verdict,
            )
        })?;
        drop(back);
        let _ = fs::remove_file(folder.join("read.tpr"));
        if let Some(reason) = verdict {
            self.write_log("guard", reason);
            return Err(REFUSED);
        }
        Ok(Made {
            name,
            sha256,
            guard,
        })
    }

    pub fn guard_report(&self, r: &GuardGetRequest) -> Result<GuardReport> {
        let sql = "SELECT id, policy_version, mode, coverage, verdict, reasons, checked_at
                   FROM guards WHERE artifact_id = ?1 AND export_id IS NULL
                   ORDER BY seq DESC LIMIT 1";
        self.db(|db| {
            let row = db.query_row(sql, [word(&r.artifact_id)], |row| {
                let reasons: String = row.get(5)?;
                Ok(GuardReport {
                    guard_id: row.get::<_, Word<_>>(0)?.0,
                    artifact_id: r.artifact_id,
                    policy_version: Slug(row.get(1)?),
                    identity_mode: row.get::<_, Word<_>>(2)?.0,
                    coverage: row.get::<_, Word<_>>(3)?.0,
                    classic_only: true,
                    verdict: row.get::<_, Word<_>>(4)?.0,
                    reason_keys: serde_json::from_str(&reasons).unwrap_or_default(),
                    checked_at: text(row.get(6)?),
                })
            });
            row.optional()?
                .ok_or(Fault::missing("errors.result_unknown"))
        })
    }
}

struct Made {
    name: String,
    sha256: String,
    guard: GuardId,
}

fn partial(e: &Pending) -> PathBuf {
    e.folder.join(format!(".teraphoto-{}.partial", e.id.0))
}

fn pending(db: &Connection, job: JobId) -> Result<Vec<Pending>> {
    let sql = "SELECT id, artifact_id, rendition, folder, file_name, width, height, state, sha256
               FROM exports WHERE job_id = ?1 AND state IN ('pending', 'writing', 'verifying')
               ORDER BY seq";
    let mut q = db.prepare(sql)?;
    let rows = q.query_map([word(&job)], |r| {
        let rendition: String = r.get(2)?;
        let row = Pending {
            id: r.get::<_, Word<_>>(0)?.0,
            artifact: r.get::<_, Word<_>>(1)?.0,
            rendition: serde_json::from_str(&rendition)
                .map_err(|_| rusqlite::Error::InvalidQuery)?,
            folder: PathBuf::from(r.get::<_, String>(3)?),
            file_name: r.get(4)?,
            size: PixelSize {
                width: r.get(5)?,
                height: r.get(6)?,
            },
            state: r.get::<_, Word<_>>(7)?.0,
            sha256: r.get(8)?,
        };
        Ok(row)
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Copie vers le dossier choisi, et vérifie que c'est bien le fichier contrôlé.
fn copy_out(from: &Path, to: &Path, sha256: &str) -> Result<()> {
    let mut source = open_locked(from)?;
    let mut target = File::options().write(true).create_new(true).open(to)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let n = source.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        target.write_all(&buffer[..n])?;
    }
    target.sync_all()?;
    if hex(&hash.finalize()) != sha256 {
        return Err(Fault::new(ErrorCode::Internal, "errors.work_file"));
    }
    Ok(())
}
