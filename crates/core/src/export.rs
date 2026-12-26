//! Export : un fichier écrit, relu, contrôlé, puis publié sans rien remplacer.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, Row};
use sha2::{Digest, Sha256};
use tp_enhance::blend::Classic;
use tp_image_core::color::{Gamut, Output};
use tp_image_core::raster::{Reader, Rows, Writer, hex};
use tp_image_core::stamp::{Ink, Mounted, Place, Stamped};
use tp_platform::files::{free_space, publish};
use tp_protocol::commands::*;
use tp_protocol::common::*;
use tp_protocol::events::{EventBody, ExportStateChanged, JobPhase};
use tp_protocol::worker::*;

use crate::Inner;
use crate::db::{Word, word};
use crate::engine::{Engine, hash_file};
use crate::fault::{Fault, Result};
use crate::guard::{Exportable, Judged};
use crate::jobs::{Job, Outcome, insert, note, reject};
use crate::marks::offered;
use crate::names;
use crate::size::{Framing, framing, pixels};
use crate::store::{Task, as_told, open_locked, store_name};
use crate::time::{now_ms, text};
use crate::upscale::{REFUSED, open_plan, save_plan};

const MAX_NUMBER: u32 = 10_000;
/// Fin du nom d'un rapport : `photo.jpg` s'accompagne de `photo.jpg.provenance.json`.
const BESIDE: &str = ".provenance.json";
const REPORT_EXISTS: Fault = Fault::new(ErrorCode::InvalidInput, "errors.report_exists");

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
    /// Un rapport de provenance accompagne chaque fichier.
    #[serde(default)]
    provenance: bool,
}

fn extension(format: OutputFormat) -> &'static str {
    match format {
        OutputFormat::Jpeg => "jpg",
        OutputFormat::Png => "png",
        OutputFormat::Tiff => "tif",
        OutputFormat::Webp => "webp",
    }
}

fn media_type(format: OutputFormat) -> &'static str {
    match format {
        OutputFormat::Jpeg => "image/jpeg",
        OutputFormat::Png => "image/png",
        OutputFormat::Tiff => "image/tiff",
        OutputFormat::Webp => "image/webp",
    }
}

/// Ce que le fichier annonce à qui l'ouvre est ce qui a été demandé : format, sens, couleurs,
/// et rien de la prise de vue qui devait être retiré. Les pixels ne le diraient pas.
fn as_asked(info: &ProbeInfo, read: &WorkerResult, e: &Pending, out: Output) -> bool {
    let r = &e.rendition;
    // Une remarque du moteur : profil étranger, ou autres images dans le même fichier.
    matches!(read, WorkerResult::File { warning_keys, .. } if warning_keys.is_empty())
        && info.media_type.0 == media_type(r.format)
        && info.size == e.size
        && info.exif_orientation == 1
        && info.bit_depth == r.bit_depth
        && info.has_alpha == out.alpha
        && (info.icc_name.as_ref()).is_some_and(|n| n.0 == out.gamut.profile())
        && match r.metadata {
            MetadataPolicy::All => true,
            MetadataPolicy::WithoutGps => !info.has_gps,
            MetadataPolicy::None => {
                let told = info.camera.is_some() || info.taken_at.is_some();
                !info.has_gps && !told && info.legend.is_none()
            }
        }
}

/// Plus grand côté accepté par le format.
pub fn longest(format: OutputFormat) -> u32 {
    match format {
        OutputFormat::Jpeg => 65_535,
        OutputFormat::Webp => 16_383,
        _ => u32::MAX,
    }
}

pub fn too_large(format: OutputFormat) -> &'static str {
    if format == OutputFormat::Webp {
        "export.too_large_for_webp"
    } else {
        "export.too_large_for_jpeg"
    }
}

/// Ce que cette version sait écrire.
pub fn delivered(r: &RenditionSpec) -> bool {
    let quality = r
        .quality
        .is_none_or(|q| q >= tp_export_guard::MIN_JPEG_QUALITY);
    // Le WebP est écrit sans perte : un réglage de qualité n'y aurait pas de sens.
    !(r.format == OutputFormat::Webp && r.quality.is_some())
        && !matches!(r.color, OutputColor::Custom { .. })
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
    provenance: bool,
}

impl Pending {
    /// Un rapport porte déjà le nom qu'il faudrait au nôtre.
    fn report_exists(&self, name: &str) -> bool {
        self.provenance && beside(&self.folder, name).exists()
    }
}

enum Done {
    Published,
    Skipped,
}

/// Met un export en file. Le même plan ne se lance pas deux fois.
pub fn queue_export(db: &Connection, r: &ExportStartRequest) -> Result<ExportStartResponse> {
    let skip = match r.collision {
        CollisionPolicy::Rename => false,
        CollisionPolicy::Skip => true,
        // Remplacer un fichier demandera une confirmation de Windows : pas en 0.1.
        CollisionPolicy::Replace => return Err(Fault::invalid("errors.not_delivered")),
    };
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
               width, height, state, created_at, provenance)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'pending', ?9, ?10)",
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
                plan.provenance,
            ),
        )?;
    }
    db.execute(
        "UPDATE plans SET started_as = ?2 WHERE id = ?1",
        (word(&r.plan_id), word(&job_id)),
    )?;
    Ok(ExportStartResponse { job_id, total })
}

impl Inner {
    pub fn plan_export(&self, r: &ExportPlanRequest) -> Result<ExportPlanResponse> {
        if !r.renditions.iter().all(delivered) {
            return Err(Fault::invalid("errors.not_delivered"));
        }
        let folder = self.export_folder(r.destination_grant_id)?;
        for id in r.renditions.iter().filter_map(|r| r.watermark_id) {
            self.db(|db| offered(db, id))?;
        }
        let naming = (r.name_template.0.as_str(), r.provenance);
        self.plan_files(folder, &r.artifact_ids, &r.renditions, naming)
    }

    /// Dossier choisi par l'utilisateur, jamais celui de l'application.
    pub fn export_folder(&self, grant: GrantId) -> Result<PathBuf> {
        let folder = self.granted(grant, Some(GrantKind::Folder))?;
        let folder = fs::canonicalize(folder)?;
        if folder.starts_with(fs::canonicalize(&self.folders.data)?) {
            return Err(Fault::invalid("errors.own_folder"));
        }
        Ok(folder)
    }

    pub fn plan_files(
        &self,
        folder: PathBuf,
        artifacts: &[ArtifactId],
        renditions: &[RenditionSpec],
        (template, provenance): (&str, bool),
    ) -> Result<ExportPlanResponse> {
        let (mut plan, mut shown) = (Vec::new(), Vec::new());
        let mut taken = HashSet::new();
        let mut index = 0;
        let mut first_refusal = None;
        for artifact in artifacts {
            let Exportable {
                name,
                size: whole,
                allowed,
            } = self.db(|db| self.exportable(db, *artifact))?;
            let photo = self.photo_size(*artifact)?;
            for (rank, rendition) in renditions.iter().enumerate() {
                index += 1;
                let e = extension(rendition.format);
                // « Seulement si c'est plus grand » : sinon, la taille du résultat est gardée.
                let sized = framing(whole, rendition);
                let size = sized.as_ref().map_or(whole, |f| f.out);
                let mark = match (rendition.watermark_id, &sized) {
                    (Some(id), Ok(f)) => self.place_watermark(id, &allowed, photo, f)?.err(),
                    _ => None,
                };
                let base = names::from_template(template, &name, size, index);
                // Deux photos de même nom, venues de deux dossiers.
                let mut n = 1;
                let mut stem = base.clone();
                while !taken.insert(format!("{stem}.{e}").to_lowercase()) {
                    n += 1;
                    stem = format!("{base} ({n})");
                }
                let file_name = format!("{stem}.{e}");
                let refused = match &sized {
                    Err(f) => Some(f.key),
                    Ok(_) if size.width.max(size.height) > longest(rendition.format) => {
                        Some(too_large(rendition.format))
                    }
                    Ok(_) => mark,
                };
                first_refusal = first_refusal.or(refused);
                shown.push(ExportPlanItem {
                    artifact_id: *artifact,
                    rendition: rank as u32,
                    already_exists: folder.join(&file_name).exists()
                        || (provenance && beside(&folder, &file_name).exists()),
                    file_name: DisplayText(file_name),
                    size,
                    estimated_bytes: None,
                    refused_key: refused.map(|key| MessageKey(key.into())),
                });
                if refused.is_none() {
                    plan.push(Item {
                        artifact: *artifact,
                        rendition: rendition.clone(),
                        stem,
                        size,
                    });
                }
            }
        }
        // Rien ne sortirait : la raison du premier refus vaut réponse.
        if plan.is_empty() {
            return Err(Fault::invalid(
                first_refusal.unwrap_or("errors.not_delivered"),
            ));
        }
        let total = shown.len() as u32;
        let refused = shown.iter().filter(|i| i.refused_key.is_some()).count() as u32;
        // L'écran doit pouvoir nommer ce qui manquera, même dans un grand lot.
        shown.sort_by_key(|i| i.refused_key.is_none());
        shown.truncate(200);
        let folder = folder.to_str().ok_or(Fault::invalid("files.unreadable"))?;
        let body = serde_json::to_string(&Plan {
            folder: folder.to_owned(),
            items: plan,
            provenance,
        })?;
        let (plan_id, plan_hash) = self.db(|db| save_plan(db, "export", &body))?;
        Ok(ExportPlanResponse {
            plan_id,
            plan_hash,
            items: shown,
            total,
            refused,
        })
    }

    pub fn start_export(&self, r: &ExportStartRequest) -> Result<ExportStartResponse> {
        let response = self.transaction(|db| queue_export(db, r))?;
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
        // Un second moteur, qui ne voit jamais une photo d'origine, relit ce que le premier
        // écrit : piégé par une photo, le premier ne peut pas mentir aussi à la relecture.
        let mut second = Engine::default();
        let mut failure = None;
        for e in rows {
            if (task.cancelled)() {
                if !self.stopping() {
                    self.close_exports(job.id, None)?;
                }
                return Err(Fault::CANCELLED);
            }
            self.pause_point(job.id)?;
            let done = self.export_one(task, &mut second, &e, skip);
            // Après un échec, rien ne doit rester à côté des photos de l'utilisateur.
            if done.is_err() {
                clean(&e);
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

    fn export_one(
        &self,
        task: &mut Task<'_>,
        second: &mut Engine,
        e: &Pending,
        skip: bool,
    ) -> Result<Done> {
        if e.state == ExportState::Verifying && self.already_published(task.job, e)? {
            return Ok(Done::Published);
        }
        clean(e);
        if skip && e.folder.join(&e.file_name).exists() {
            return Ok(Done::Skipped);
        }
        // Le rapport d'une autre image ne doit pas passer pour celui de cette image.
        if skip && e.report_exists(&e.file_name) {
            return Err(REPORT_EXISTS);
        }
        if !e.folder.is_dir() {
            return Err(Fault::missing("errors.folder_missing"));
        }
        self.set_export(e.id, ExportState::Writing, None)?;
        let made = self.write_and_check(task, second, e)?;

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
            if e.report_exists(&name) {
                if skip {
                    return Err(REPORT_EXISTS);
                }
                continue;
            }
            // Noté avant d'agir : après une coupure, on saura si le fichier est sorti.
            self.db(|db| {
                // Le mode, les personnes ou l'avis ont pu changer pendant le calcul.
                self.exportable(db, e.artifact)?;
                db.execute(
                    "UPDATE exports SET file_name = ?2, sha256 = ?3, guard_id = ?4,
                       state = 'verifying' WHERE id = ?1",
                    (word(&e.id), &name, &made.sha256, word(&made.guard)),
                )?;
                Ok(())
            })?;
            // Écrit d'abord sous un nom provisoire : s'il manque de la place, rien ne sort.
            if e.provenance {
                self.draft_report(e)?;
            }
            match publish(&partial(e), &e.folder.join(&name)) {
                Ok(()) => {
                    self.put_report(task.job, e, &name)?;
                    self.mark_published(e.id)?;
                    (task.progress)(JobPhase::Publish, 1, 1);
                    return Ok(Done::Published);
                }
                Err(x) if x.kind() == ErrorKind::AlreadyExists && skip => {
                    clean(e);
                    return Ok(Done::Skipped);
                }
                Err(x) if x.kind() == ErrorKind::AlreadyExists => {}
                Err(x) => return Err(x.into()),
            }
        }
        Err(Fault::invalid("errors.too_many_copies"))
    }

    /// Rapport de provenance de ce fichier, sous un nom provisoire, dans son dossier.
    fn draft_report(&self, e: &Pending) -> Result<()> {
        let report = self.db(|db| self.file_report(db, e.id))?;
        let text = serde_json::to_string_pretty(&report)? + "\n";
        let mut file = File::create(draft(e))?;
        file.write_all(text.as_bytes())?;
        Ok(file.sync_all()?)
    }

    /// Pose le rapport à côté de l'image, qui vient de sortir. S'il ne peut plus l'être, elle
    /// reste, et le bilan le dit.
    fn put_report(&self, job: JobId, e: &Pending, name: &str) -> Result<()> {
        if !e.provenance {
            return Ok(());
        }
        let Err(refused) = publish(&draft(e), &beside(&e.folder, name)) else {
            return Ok(());
        };
        let _ = fs::remove_file(draft(e));
        let fault = match refused.kind() {
            ErrorKind::AlreadyExists => REPORT_EXISTS,
            _ => refused.into(),
        };
        self.write_log("export.file", fault.key);
        let (mut report, _) = self.saved_report(job)?;
        let missing = format!("{name}{BESIDE}");
        note(&mut report, &missing, MessageKey(fault.key.into()));
        self.save_report(job, &report, 0)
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
    fn already_published(&self, job: JobId, e: &Pending) -> Result<bool> {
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
            // Le rapport a pu manquer de peu sa sortie.
            if e.provenance {
                self.draft_report(e)?;
                let ours =
                    fs::read(beside(&e.folder, &e.file_name)).ok() == fs::read(draft(e)).ok();
                if ours {
                    let _ = fs::remove_file(draft(e));
                } else {
                    self.put_report(job, e, &e.file_name)?;
                }
            }
            self.mark_published(e.id)?;
        }
        Ok(same)
    }

    /// Taille de la photo d'origine de ce résultat, redressée.
    fn photo_size(&self, artifact: ArtifactId) -> Result<PixelSize> {
        let sql = "SELECT asset_id FROM artifacts WHERE id = ?1";
        let asset = self.db(|db| {
            let id = db.query_row(sql, [word(&artifact)], |r| r.get::<_, Word<_>>(0))?;
            Ok(id.0)
        })?;
        Ok(self.asset_size(asset)?.0)
    }

    /// Écrit le fichier dans le dossier de travail, le fait relire par l'autre moteur, et le
    /// contrôle.
    fn write_and_check(
        &self,
        task: &mut Task<'_>,
        second: &mut Engine,
        e: &Pending,
    ) -> Result<Made> {
        let count = pixels(e.size);
        let allowed = self.db(|db| self.exportable(db, e.artifact))?.allowed;
        let master = self.master(task, e.artifact)?;
        let whole = self.open_image(&master)?;
        let sql = "SELECT asset_id FROM artifacts WHERE id = ?1";
        let asset = self.db(|db| {
            let id = db.query_row(sql, [word(&e.artifact)], |r| r.get::<_, Word<_>>(0))?;
            Ok(id.0)
        })?;
        let folder = self.folders.job(task.job);
        let name = format!("out.{}", extension(e.rendition.format));
        for old in [name.as_str(), "read.tpr", "source.bin", "render.tpr"] {
            let _ = fs::remove_file(folder.join(old));
        }
        self.make_room(count * 16)?;
        let mut whole = whole;
        let from = whole.info();
        let result = PixelSize {
            width: from.width,
            height: from.height,
        };
        let frame = framing(result, &e.rendition)?;
        if frame.out != e.size {
            return Err(Fault::invalid("errors.changed_meanwhile"));
        }
        // Les personnes ont pu changer depuis la demande : la place se décide maintenant.
        let mark = match e.rendition.watermark_id {
            Some(id) => {
                let photo = self.photo_size(e.artifact)?;
                let placed = self.place_watermark(id, &allowed, photo, &frame)?;
                Some(placed.map_err(|key| Fault::new(ErrorCode::GuardRejected, key))?)
            }
            None => None,
        };
        let own = Own {
            frame,
            mark: mark.as_ref(),
        };
        let mut inputs = if frame.untouched(result) && mark.is_none() {
            vec![(store_name(master.id), master.sha256.clone())]
        } else {
            // Taille et filigrane sont calculés ici, sans aucun modèle, puis recalculés par le
            // contrôle : le moteur ne fait qu'écrire le fichier.
            let sha = own.write(&mut whole, &folder.join("render.tpr"), task)?;
            vec![(task.path("render.tpr"), sha)]
        };
        if e.rendition.metadata != MetadataPolicy::None {
            let sha = self.copy_source(task, asset, "source.bin")?;
            inputs.push((task.path("source.bin"), sha));
        }
        let sql = "SELECT rating FROM assets WHERE id = ?1";
        let stars = self.db(|db| Ok(db.query_row(sql, [word(&asset)], |r| r.get(0))?))?;
        let encode = Operation::ImageEncode(EncodeParams {
            stars,
            rendition: e.rendition.clone(),
        });
        let told = task.run(self, encode, inputs, Some(&name), count)?;

        // À partir d'ici, le moteur ne peut plus modifier ce fichier.
        let mut written = open_locked(&folder.join(&name))?;
        let sha256 = hash_file(&mut written)?;
        as_told(&told, &sha256, e.size)?;
        let decode = Operation::ImageDecode(DecodeParams {
            max_pixels: crate::size::MAX_PIXELS,
            keep_encoded: true,
        });
        let input = vec![(task.path(&name), sha256.clone())];
        let mut again = Task {
            engine: second,
            job: task.job,
            cancelled: task.cancelled,
            progress: &mut *task.progress,
        };
        // La lecture d'abord : elle refuse un RAW, que la sonde ouvrirait.
        let result = again.run(self, decode, input.clone(), Some("read.tpr"), count)?;
        let probe = Operation::ImageProbe(Empty {});
        let WorkerResult::Probe { info, .. } = again.run(self, probe, input, None, 0)? else {
            return Err(Fault::ENGINE);
        };
        let (mut back, _) = self.receive(task, "read.tpr", &result, e.size)?;
        let out = Output {
            gamut: match e.rendition.color {
                OutputColor::Srgb | OutputColor::Custom { .. } => Gamut::Srgb,
                OutputColor::DisplayP3 => Gamut::DisplayP3,
                OutputColor::AdobeRgb => Gamut::AdobeRgb,
                OutputColor::Prophoto => Gamut::Prophoto,
            },
            sixteen_bits: e.rendition.bit_depth == BitDepth::Sixteen,
            alpha: e.rendition.format != OutputFormat::Jpeg && from.channels == 4,
        };
        let verdict = if as_asked(&info, &result, e, out) {
            let (progress, cancelled) = (&mut *task.progress, task.cancelled);
            let mut tick = |done, total| {
                progress(JobPhase::Check, done, total);
                !cancelled()
            };
            let quality = e.rendition.quality;
            own.with(&mut whole, |reference| {
                tp_export_guard::check_file(reference, &mut back, out, quality, &mut tick)
            })?
        } else {
            Some("guard.file_differs")
        };
        let judged = Judged::new(&allowed, verdict, None);
        let guard = self.db(|db| {
            let image = (e.artifact, Some(e.id));
            self.record_guard(db, image, &sha256, &master.sha256, &judged)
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
}

/// Ce qu'un rendu a de propre : sa taille, son cadre, et son filigrane.
struct Own<'a> {
    frame: Framing,
    mark: Option<&'a (Ink, Place)>,
}

impl Own<'_> {
    /// Lit le résultat tel que ce rendu doit le montrer.
    fn with<T>(
        &self,
        whole: &mut Reader,
        then: impl FnOnce(&mut dyn Rows) -> tp_image_core::Result<T>,
    ) -> tp_image_core::Result<T> {
        let info = whole.info();
        let Framing { inner, out, .. } = self.frame;
        let mut sized;
        let mut rows: &mut dyn Rows = if (info.width, info.height) == (inner.width, inner.height) {
            whole
        } else {
            sized = Classic::new(whole, inner.width, inner.height)?;
            &mut sized
        };
        let mut mounted;
        if inner != out {
            mounted = Mounted::new(rows, self.frame.mount())?;
            rows = &mut mounted;
        }
        match self.mark {
            Some((ink, at)) => then(&mut Stamped {
                under: rows,
                ink,
                at: *at,
            }),
            None => then(rows),
        }
    }

    fn write(&self, whole: &mut Reader, to: &Path, task: &mut Task<'_>) -> Result<String> {
        let (progress, cancelled) = (&mut *task.progress, task.cancelled);
        let sha = self.with(whole, |rows| {
            let info = rows.info();
            let mut out = Writer::create(to, info)?;
            let band = ((8 << 20) / info.row_len()).clamp(1, 256) as u32;
            let mut buffer = Vec::new();
            for y in (0..info.height).step_by(band as usize) {
                if cancelled() {
                    return Err(tp_image_core::Error::Cancelled);
                }
                progress(JobPhase::Process, y, info.height);
                let n = band.min(info.height - y) as usize;
                buffer.resize(n * info.row_len(), 0.0);
                rows.read(y, &mut buffer)?;
                out.write(&buffer)?;
            }
            out.finish()
        })?;
        Ok(sha)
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

/// Rapport en attente de son nom.
fn draft(e: &Pending) -> PathBuf {
    partial(e).with_extension("json")
}

/// Rapport d'un fichier : à côté de lui, sous le même nom.
fn beside(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{name}{BESIDE}"))
}

/// Efface ce qui n'a pas trouvé sa place dans le dossier de l'utilisateur.
fn clean(e: &Pending) {
    let _ = fs::remove_file(partial(e));
    let _ = fs::remove_file(draft(e));
}

fn pending(db: &Connection, job: JobId) -> Result<Vec<Pending>> {
    let sql = "SELECT id, artifact_id, rendition, folder, file_name, width, height, state, sha256,
                 provenance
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
            provenance: r.get(9)?,
        };
        Ok(row)
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Copie vers le dossier choisi, et vérifie que c'est bien le fichier contrôlé.
pub fn copy_out(from: &Path, to: &Path, sha256: &str) -> Result<()> {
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
