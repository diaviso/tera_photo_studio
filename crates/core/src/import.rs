//! Import : les photos restent où elles sont, le catalogue retient leur empreinte.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use tp_image_core::raster::hex;
use tp_platform::files::FileId;
use tp_protocol::commands::{AssetStatus, GrantKind, JobAccepted, JobKind};
use tp_protocol::common::*;
use tp_protocol::events::{CatalogChanged, CatalogScope, EventBody, JobPhase};
use tp_protocol::worker::*;

use crate::Inner;
use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::jobs::{Job, Outcome, insert, note, reject};
use crate::size::MAX_PIXELS;
use crate::store::Task;
use crate::time::now_ms;

const OPENED: &[&str] = &["jpg", "jpeg", "jpe", "jfif", "png"];
/// Photos que l'on sait reconnaître mais pas encore ouvrir : signalées dans le bilan.
const LATER: &[&str] = &[
    "tif", "tiff", "webp", "heic", "heif", "avif", "bmp", "gif", "psd", "cr2", "cr3", "crw", "nef",
    "nrw", "arw", "srf", "sr2", "dng", "raf", "orf", "rw2", "pef", "srw", "x3f", "3fr", "iiq",
];
const MAX_FILE: u64 = 1 << 30;
const MAX_FILES: usize = 100_000;
const MAX_DEPTH: u32 = 32;
const THUMB_EDGE: u32 = 512;

#[derive(serde::Serialize, serde::Deserialize)]
struct Body {
    /// Fichiers et dossiers choisis, puis la liste des fichiers trouvés.
    paths: Vec<String>,
    recursive: bool,
    listed: bool,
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

fn modified(meta: &fs::Metadata) -> i64 {
    let since = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    since.map_or(0, |d| d.as_millis() as i64)
}

fn extension(path: &Path) -> String {
    let e = path.extension().unwrap_or_default();
    e.to_string_lossy().to_lowercase()
}

fn name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Windows ne distingue pas les majuscules dans un chemin.
fn path_key(path: &str) -> String {
    path.to_lowercase()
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

fn locate(db: &Connection, asset: AssetId, path: &str, c: &Copied) -> Result<()> {
    db.execute(
        "INSERT INTO asset_locations(asset_id, path, path_key, file_name, file_identity,
           size_bytes, modified_ms, last_verified) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(path_key) DO UPDATE SET asset_id = ?1, path = ?2, file_name = ?4,
           file_identity = ?5, size_bytes = ?6, modified_ms = ?7, last_verified = ?8",
        (
            word(&asset),
            path,
            path_key(path),
            crate::names::display(name(path)).0,
            &c.identity,
            c.bytes,
            c.modified_ms,
            now_ms(),
        ),
    )?;
    Ok(())
}

impl Inner {
    pub fn plan_import(&self, paths: Vec<PathBuf>, recursive: bool) -> Result<JobAccepted> {
        let data = fs::canonicalize(&self.folders.data)?;
        let mut kept = Vec::new();
        for p in paths {
            let p = fs::canonicalize(p)?;
            // Le dossier de l'application contient des copies, pas des photos.
            if p.starts_with(&data) {
                return Err(Fault::invalid("errors.own_folder"));
            }
            let text = p.to_str().ok_or(Fault::invalid("files.unreadable"))?;
            kept.push(text.to_owned());
        }
        let body = serde_json::to_string(&Body {
            paths: kept,
            recursive,
            listed: false,
        })?;
        let job_id = self.db(|db| insert(db, JobKind::Import, None, None, &body))?;
        self.wake();
        Ok(JobAccepted { job_id })
    }

    pub fn import_dropped(&self, paths: Vec<PathBuf>) -> Result<()> {
        if !paths.is_empty() {
            self.plan_import(paths, true)?;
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
            let text = serde_json::to_string(&body)?;
            self.db(|db| {
                db.execute(
                    "UPDATE jobs SET body = ?2 WHERE id = ?1",
                    (word(&job.id), text),
                )?;
                Ok(())
            })?;
            self.save_report(job.id, &report, 0)?;
        }
        let total = body.paths.len();
        for (i, path) in body.paths.iter().enumerate().skip(start) {
            task.check()?;
            (task.progress)(JobPhase::Decode, i as u32, total as u32);
            match self.import_file(task, path) {
                Ok(Imported::New(warnings)) => {
                    report.succeeded += 1;
                    for key in warnings {
                        note(&mut report, name(path), key);
                    }
                    self.catalog_changed();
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
        // Aucune photo lue alors qu'il y en avait : ce n'est pas une réussite.
        if report.succeeded + report.skipped == 0 && report.failed > 0 {
            return Err(Fault::invalid("errors.nothing_imported"));
        }
        Ok(Outcome::default())
    }

    fn catalog_changed(&self) {
        let sql = "SELECT coalesce(max(seq), 0) FROM assets";
        if let Ok(revision) = self.db(|db| Ok(db.query_row(sql, [], |r| r.get(0))?)) {
            self.emit(EventBody::CatalogChanged(CatalogChanged {
                scope: CatalogScope::Assets,
                revision,
            }));
        }
    }

    fn import_file(&self, task: &mut Task<'_>, path: &str) -> Result<Imported> {
        let folder = self.folders.job(task.job);
        let copied = copy_in(Path::new(path), &folder.join("in.bin"))?;
        let known = self.transaction(|db| {
            let sql = "SELECT id FROM assets WHERE content_sha256 = ?1";
            let id: Option<Word<AssetId>> = db
                .query_row(sql, [&copied.sha256], |r| r.get(0))
                .optional()?;
            if let Some(Word(id)) = id {
                locate(db, id, path, &copied)?;
                return Ok(true);
            }
            Ok(false)
        })?;
        if known {
            return Ok(Imported::Known);
        }
        let input = vec![(task_path(task.job), copied.sha256.clone())];
        let probe = task.run(
            self,
            Operation::ImageProbe(Empty {}),
            input.clone(),
            None,
            0,
        )?;
        let WorkerResult::Probe { info, .. } = probe else {
            return Err(Fault::ENGINE);
        };
        // Lit toute l'image : une photo abîmée est écartée dès l'import.
        let _ = fs::remove_file(folder.join("thumb.jpg"));
        let step = Operation::ImageThumbnail(ThumbnailParams {
            max_pixels: MAX_PIXELS,
            long_edge: THUMB_EDGE,
        });
        let pixels = u64::from(info.size.width) * u64::from(info.size.height);
        let WorkerResult::File {
            warning_keys: warnings,
            ..
        } = task.run(self, step, input, Some("thumb.jpg"), pixels)?
        else {
            return Err(Fault::ENGINE);
        };
        let thumb = fs::read(folder.join("thumb.jpg"))?;
        if !thumb.starts_with(&[0xff, 0xd8]) || thumb.len() > 2 << 20 {
            return Err(Fault::ENGINE);
        }
        let id = AssetId::random();
        fs::write(self.folders.thumb(id), thumb)?;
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
                   imported_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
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
                ],
            )?;
            crate::upscale::insert_revision(db, revision, id, None)?;
            locate(db, id, path, &copied)
        })?;
        Ok(Imported::New(warnings))
    }

    /// État de la photo d'origine, sans la relire en entier.
    pub fn source_status(&self, asset: AssetId) -> Result<AssetStatus> {
        let mut status = AssetStatus::Missing;
        for (path, bytes, modified_ms) in self.locations(asset)? {
            match fs::metadata(&path) {
                Ok(m) if m.len() == bytes && modified(&m) == modified_ms => {
                    return Ok(AssetStatus::Available);
                }
                Ok(_) => status = AssetStatus::Changed,
                Err(_) => {}
            }
        }
        Ok(status)
    }

    fn locations(&self, asset: AssetId) -> Result<Vec<(String, u64, i64)>> {
        let sql = "SELECT path, size_bytes, modified_ms FROM asset_locations
                   WHERE asset_id = ?1 ORDER BY seq";
        self.db(|db| {
            let mut q = db.prepare(sql)?;
            let rows = q.query_map([word(&asset)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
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
        for (path, ..) in self.locations(asset)? {
            match copy_in(Path::new(&path), &to) {
                Ok(c) if c.sha256 == wanted => return Ok(wanted),
                Ok(_) => fault = Fault::new(ErrorCode::SourceChanged, "errors.source_changed"),
                Err(e) if e == Fault::SPACE => return Err(e),
                Err(_) => {}
            }
        }
        Err(fault)
    }
}

fn task_path(job: JobId) -> String {
    format!("jobs/{}/in.bin", job.0)
}

/// Parcourt un dossier. Les liens et les jonctions ne sont pas suivis : ils peuvent
/// mener ailleurs que dans le dossier choisi, ou tourner en rond.
fn walk(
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
            skipped(&shown, "files.unsupported");
        } else if OPENED.contains(&extension.as_str()) {
            match path.to_str() {
                Some(p) if files.len() < MAX_FILES => files.push(p.to_owned()),
                Some(_) => skipped(&shown, "files.too_many"),
                None => skipped(&shown, "files.unreadable"),
            }
        }
    }
    Ok(())
}
