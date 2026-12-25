//! Import : les photos restent où elles sont, le catalogue retient leur empreinte.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};
use tp_image_core::raster::hex;
use tp_platform::files::FileId;
use tp_protocol::adjustments::Adjustments;
use tp_protocol::commands::{GrantKind, JobAccepted, JobKind};
use tp_protocol::common::*;
use tp_protocol::events::JobPhase;
use tp_protocol::recipe::RecipeStepKind;

use crate::analyze::{inspect, record};
use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::jobs::{Job, Outcome, insert, note, reject};
use crate::organize::{add_to_project, read_project};
use crate::places::{Found, locate, modified, name, path_key};
use crate::recipe::{Revision, insert_revision, neutral_hash};
use crate::store::Task;
use crate::time::{now_ms, photo_ms};
use crate::{Inner, lock};

const OPENED: &[&str] = &["jpg", "jpeg", "jpe", "jfif", "png", "tif", "tiff", "webp"];
/// Ouverts si le lecteur RAW est là.
const RAW: &[&str] = &[
    "3fr", "arw", "cr2", "cr3", "crw", "dcr", "dng", "erf", "iiq", "kdc", "mef", "mos", "mrw",
    "nef", "nrw", "orf", "pef", "raf", "rw2", "rwl", "sr2", "srf", "srw", "x3f",
];
/// Photos que l'on sait reconnaître mais pas encore ouvrir : signalées dans le bilan.
const LATER: &[&str] = &["avif", "bmp", "gif", "heic", "heif", "hif", "jxl", "psd"];
/// Extensions proposées dans la boîte de choix.
pub fn photo_extensions() -> Vec<&'static str> {
    OPENED.iter().chain(RAW).copied().collect()
}

const MAX_FILE: u64 = 1 << 30;
const MAX_FILES: usize = 100_000;
const MAX_DEPTH: u32 = 32;
pub const THUMB_EDGE: u32 = 512;
/// Un long import prévient l'interface à ce rythme.
const TELL_EVERY: Duration = Duration::from_millis(250);

#[derive(serde::Serialize, serde::Deserialize)]
struct Body {
    /// Fichiers et dossiers choisis, puis la liste des fichiers trouvés.
    paths: Vec<String>,
    recursive: bool,
    listed: bool,
    #[serde(default)]
    project: Option<ProjectId>,
}

enum Imported {
    /// Avec les remarques à montrer : profil de couleur illisible, par exemple.
    New(Vec<MessageKey>),
    /// Même contenu qu'une photo du catalogue.
    Known,
}

/// Copie d'une source, lue une seule fois.
struct Copied {
    sha256: String,
    bytes: u64,
    identity: String,
    modified_ms: i64,
}

fn extension(path: &Path) -> String {
    let e = path.extension().unwrap_or_default();
    e.to_string_lossy().to_lowercase()
}

impl Copied {
    fn found<'a>(&'a self, path: &'a str) -> Found<'a> {
        Found {
            path,
            identity: &self.identity,
            bytes: self.bytes,
            modified_ms: self.modified_ms,
        }
    }
}

/// Lit une source sans jamais y écrire.
fn copy_in(from: &Path, to: &Path) -> Result<Copied> {
    let mut source = File::open(from)?;
    let meta = source.metadata()?;
    if !meta.is_file() {
        return Err(Fault::invalid("files.unreadable"));
    }
    if meta.len() > MAX_FILE {
        return Err(Fault::invalid("files.too_large"));
    }
    let _ = fs::remove_file(to);
    let mut target = File::options().write(true).create_new(true).open(to)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut bytes = 0u64;
    loop {
        let n = source.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if bytes > MAX_FILE {
            return Err(Fault::invalid("files.too_large"));
        }
        hash.update(&buffer[..n]);
        target.write_all(&buffer[..n])?;
    }
    Ok(Copied {
        sha256: hex(&hash.finalize()),
        bytes,
        identity: FileId::of(&source)?.text(),
        modified_ms: modified(&meta),
    })
}

impl Inner {
    /// Chemins choisis, hors du dossier de l'application : il contient des copies.
    pub fn outside(&self, paths: Vec<PathBuf>) -> Result<Vec<String>> {
        let data = fs::canonicalize(&self.folders.data)?;
        let mut kept = Vec::new();
        for p in paths {
            let p = fs::canonicalize(p)?;
            if p.starts_with(&data) {
                return Err(Fault::invalid("errors.own_folder"));
            }
            let text = p.to_str().ok_or(Fault::invalid("files.unreadable"))?;
            kept.push(text.to_owned());
        }
        Ok(kept)
    }

    pub fn plan_import(
        &self,
        paths: Vec<PathBuf>,
        recursive: bool,
        project: Option<ProjectId>,
    ) -> Result<JobAccepted> {
        if let Some(p) = project {
            self.db(|db| read_project(db, p))?;
        }
        let body = serde_json::to_string(&Body {
            paths: self.outside(paths)?,
            recursive,
            listed: false,
            project,
        })?;
        let job_id = self.db(|db| insert(db, JobKind::Import, None, None, &body))?;
        self.wake();
        Ok(JobAccepted { job_id })
    }

    pub fn import_dropped(&self, paths: Vec<PathBuf>) -> Result<()> {
        if !paths.is_empty() {
            let subfolders = lock(&self.settings).library.subfolders;
            self.plan_import(paths, subfolders, None)?;
        }
        Ok(())
    }

    /// Accès correspondant à un choix de l'utilisateur.
    pub fn grant_choice(&self, path: PathBuf) -> (GrantId, i64, GrantKind) {
        let kind = if path.is_dir() {
            GrantKind::Folder
        } else {
            GrantKind::File
        };
        let (id, expires) = self.grant(path, kind);
        (id, expires, kind)
    }

    pub fn import(&self, task: &mut Task<'_>, job: &Job) -> Result<Outcome> {
        let mut body: Body = serde_json::from_str(&job.body)?;
        let (mut report, start) = self.saved_report(job.id)?;
        if !body.listed {
            let mut files = Vec::new();
            for p in &body.paths {
                task.check()?;
                let path = Path::new(p);
                if path.is_dir() {
                    let depth = if body.recursive { MAX_DEPTH } else { 0 };
                    let mut skipped = |name: &str, key| reject(&mut report, name, key);
                    walk(path, depth, &mut files, &mut skipped, task.cancelled)?;
                } else {
                    files.push(p.clone());
                }
            }
            let mut seen = HashSet::new();
            files.retain(|f| seen.insert(path_key(f)));
            body.paths = files;
            body.listed = true;
            self.save_body(job.id, &body)?;
            self.save_report(job.id, &report, 0)?;
        }
        let total = body.paths.len();
        let mut told: Option<Instant> = None;
        for (i, path) in body.paths.iter().enumerate().skip(start) {
            task.check()?;
            (task.progress)(JobPhase::Decode, i as u32, total as u32);
            match self.import_file(task, &body, path) {
                Ok(Imported::New(warnings)) => {
                    report.succeeded += 1;
                    for key in warnings {
                        note(&mut report, name(path), key);
                    }
                    // La première photo se montre tout de suite.
                    if told.is_none_or(|t| t.elapsed() > TELL_EVERY) {
                        told = Some(Instant::now());
                        self.touch();
                    }
                }
                Ok(Imported::Known) => report.skipped += 1,
                Err(e) if e == Fault::CANCELLED => return Err(e),
                // Sans place, les fichiers suivants échoueraient aussi.
                Err(e) if e == Fault::SPACE => return Err(e),
                Err(e) => {
                    let key = match e.key {
                        "errors.file_missing" => "files.missing",
                        "errors.access_denied" => "files.denied",
                        k if k.starts_with("files.") => k,
                        _ => "files.unreadable",
                    };
                    self.write_log("import.file", e.key);
                    reject(&mut report, name(path), key);
                }
            }
            self.save_report(job.id, &report, i + 1)?;
        }
        (task.progress)(JobPhase::Decode, total as u32, total as u32);
        self.touch();
        // Aucune photo lue alors qu'il y en avait : ce n'est pas une réussite.
        if report.succeeded + report.skipped == 0 && report.failed > 0 {
            return Err(Fault::invalid("errors.nothing_imported"));
        }
        // Terminé : le catalogue ne garde pas une seconde liste des chemins.
        body.paths.clear();
        self.save_body(job.id, &body)?;
        Ok(Outcome::default())
    }

    fn import_file(&self, task: &mut Task<'_>, body: &Body, path: &str) -> Result<Imported> {
        let folder = self.folders.job(task.job);
        let copied = copy_in(Path::new(path), &folder.join("in.bin"))?;
        let found = copied.found(path);
        let sql = "SELECT id, removed_at IS NOT NULL FROM assets WHERE content_sha256 = ?1";
        let known: Option<(Word<AssetId>, bool)> = self.db(|db| {
            let row = db.query_row(sql, [&copied.sha256], |r| Ok((r.get(0)?, r.get(1)?)));
            Ok(row.optional()?)
        })?;
        if let Some((Word(id), removed)) = known {
            // Les emplacements disparus seront oubliés au profit de celui-ci.
            self.check_sources(&[id])?;
            self.transaction(|db| {
                locate(db, id, &found)?;
                if removed {
                    let sql = "UPDATE assets SET removed_at = NULL, import_id = ?2 WHERE id = ?1";
                    db.execute(sql, (word(&id), word(&task.job)))?;
                }
                body.project.map_or(Ok(()), |p| add_to_project(db, p, id))
            })?;
            return Ok(if removed {
                Imported::New(Vec::new())
            } else {
                Imported::Known
            });
        }
        let seen = inspect(self, task, &copied.sha256)?;
        let info = seen.info;
        let id = AssetId::random();
        self.folders.write_thumb(id, &seen.thumb)?;
        let turned = info.exif_orientation > 4;
        let (w, h) = if turned {
            (info.size.height, info.size.width)
        } else {
            (info.size.width, info.size.height)
        };
        self.transaction(|db| {
            let revision = RevisionId::random();
            db.execute(
                "INSERT INTO assets(id, content_sha256, size_bytes, media_type, width, height,
                   orientation, bit_depth, has_alpha, has_gps, icc_name, current_revision_id,
                   imported_at, camera, taken_ms, import_id, shot_kelvin, thumb_hash)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                   ?17, ?18)",
                rusqlite::params![
                    word(&id),
                    copied.sha256,
                    copied.bytes,
                    info.media_type.0,
                    w,
                    h,
                    info.exif_orientation,
                    u32::from(info.bit_depth),
                    info.has_alpha,
                    info.has_gps,
                    info.icc_name.map(|n| n.0),
                    word(&revision),
                    now_ms(),
                    info.camera.map(|c| c.0),
                    info.taken_at.as_ref().and_then(photo_ms),
                    word(&task.job),
                    info.shot_kelvin,
                    neutral_hash(),
                ],
            )?;
            // Toute nouvelle photo est protégée au plus fort, d'où qu'elle vienne.
            let first = Revision {
                asset: id,
                parent: None,
                mode: IdentityMode::Strict,
                kind: RecipeStepKind::Edit,
            };
            insert_revision(db, revision, &first, &Adjustments::default())?;
            record(db, id, Some(&seen.measured))?;
            body.project.map_or(Ok(()), |p| add_to_project(db, p, id))?;
            locate(db, id, &found)
        })?;
        Ok(Imported::New(seen.warnings))
    }

    /// Copie l'original dans le dossier du travail. Refuse un contenu qui a changé.
    pub fn copy_source(&self, task: &Task<'_>, asset: AssetId, to: &str) -> Result<String> {
        let sql = "SELECT content_sha256 FROM assets WHERE id = ?1";
        let wanted: String = self.db(|db| {
            let row = db.query_row(sql, [word(&asset)], |r| r.get(0)).optional()?;
            row.ok_or(Fault::missing("errors.photo_unknown"))
        })?;
        let to = self.folders.job(task.job).join(to);
        let mut fault = Fault::missing("errors.source_missing");
        for place in self.places(asset)? {
            match copy_in(Path::new(&place.path), &to) {
                Ok(c) if c.sha256 == wanted => return Ok(wanted),
                Ok(_) => fault = Fault::new(ErrorCode::SourceChanged, "errors.source_changed"),
                Err(e) if e == Fault::SPACE => return Err(e),
                Err(_) => {}
            }
        }
        Err(fault)
    }
}

/// Parcourt un dossier. Les liens et les jonctions ne sont pas suivis : ils peuvent
/// mener ailleurs que dans le dossier choisi, ou tourner en rond.
pub fn walk(
    folder: &Path,
    depth: u32,
    files: &mut Vec<String>,
    skipped: &mut dyn FnMut(&str, &'static str),
    cancelled: &dyn Fn() -> bool,
) -> Result<()> {
    if cancelled() {
        return Err(Fault::CANCELLED);
    }
    let shown = folder.file_name().unwrap_or_default().to_string_lossy();
    let Ok(entries) = fs::read_dir(folder) else {
        skipped(&shown, "files.denied");
        return Ok(());
    };
    let mut entries: Vec<_> = entries.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let (path, shown) = (entry.path(), entry.file_name());
        let shown = shown.to_string_lossy();
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            if depth > 0 {
                walk(&path, depth - 1, files, skipped, cancelled)?;
            }
            continue;
        }
        let extension = extension(&path);
        if LATER.contains(&extension.as_str()) {
            let phone = ["heic", "heif", "hif"].contains(&extension.as_str());
            let key = ["files.unsupported", "files.heic"][usize::from(phone)];
            skipped(&shown, key);
        } else if OPENED.contains(&extension.as_str()) || RAW.contains(&extension.as_str()) {
            match path.to_str() {
                Some(p) if files.len() < MAX_FILES => files.push(p.to_owned()),
                Some(_) => skipped(&shown, "files.too_many"),
                None => skipped(&shown, "files.unreadable"),
            }
        }
    }
    Ok(())
}
