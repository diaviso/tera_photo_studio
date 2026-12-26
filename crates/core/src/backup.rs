//! Copies du catalogue : contrôlées, puis publiées d'un seul geste.
//!
//! Une copie contient le catalogue, pas les photos ni les vignettes.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::backup::StepResult;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tp_image_core::raster::hex;
use tp_protocol::commands::GrantKind;
use tp_protocol::common::*;
use tp_protocol::settings::*;

use crate::db::{SCHEMA, connect, healthy, word};
use crate::fault::{Fault, Result};
use crate::time::{now_ms, text};
use crate::{Inner, lock};

pub const CATALOG: &str = "catalog.sqlite";
const MANIFEST: &str = "manifest.json";
const PREFIX: &str = "TeraPhoto Studio ";
/// Copie inachevée : jamais lue, effacée au démarrage suivant.
const PARTIAL: &str = ".partial";
pub const DAMAGED: Fault = Fault::new(ErrorCode::Internal, "backup.damaged");

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    format: u32,
    backup: Backup,
}

/// Copie cohérente d'une base ouverte, même en cours d'usage.
pub fn copy(from: &Connection, to: &mut Connection) -> Result<()> {
    let copy = rusqlite::backup::Backup::new(from, to)?;
    // D'un seul trait : un import en cours ne peut pas la faire recommencer.
    for _ in 0..50 {
        match copy.step(-1)? {
            StepResult::Done => return Ok(()),
            _ => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    Err(Fault::new(ErrorCode::Timeout, "errors.catalog"))
}

fn sha256(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hex(&hash.finalize())),
            n => hash.update(&buffer[..n]),
        }
    }
}

fn count(db: &Connection, table: &str) -> Result<u32> {
    let sql = "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1";
    if db.query_row(sql, [table], |r| r.get::<_, u32>(0))? == 0 {
        return Ok(0);
    }
    let sql = format!("SELECT count(*) FROM {table}");
    Ok(db.query_row(&sql, [], |r| r.get(0))?)
}

/// Écrit une copie dans un nouveau dossier de `parent`.
pub fn write(
    db: &Connection,
    parent: &Path,
    kind: BackupKind,
    app_version: &str,
) -> Result<(Backup, PathBuf)> {
    fs::create_dir_all(parent)?;
    let (backup_id, created_at) = (BackupId::random(), text(now_ms()));
    let stamp: String = created_at.0.chars().take(19).collect();
    let stamp = stamp.replace('T', " ").replace(':', "-");
    let short: String = word(&backup_id).chars().take(8).collect();
    let name = format!("{PREFIX}{stamp} {short}");
    let partial = parent.join(format!("{name}{PARTIAL}"));
    fs::create_dir(&partial)?;
    let fill = || {
        let file = partial.join(CATALOG);
        let mut out = connect(&file)?;
        copy(db, &mut out)?;
        out.execute_batch("PRAGMA journal_mode = DELETE;")?;
        if !healthy(&out)? {
            return Err(DAMAGED);
        }
        let (photo_count, project_count) = (count(&out, "assets")?, count(&out, "projects")?);
        let schema_version = out.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        out.close().map_err(|(_, e)| e)?;
        File::options().write(true).open(&file)?.sync_all()?;
        let backup = Backup {
            backup_id,
            kind,
            created_at,
            app_version: DisplayText(app_version.to_owned()),
            schema_version,
            size_bytes: fs::metadata(&file)?.len(),
            photo_count,
            project_count,
            sha256: Sha256Hex(sha256(&file)?),
        };
        let manifest = Manifest { format: 1, backup };
        let mut file = File::create_new(partial.join(MANIFEST))?;
        file.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
        file.sync_all()?;
        drop(file);
        let folder = parent.join(&name);
        fs::rename(&partial, &folder)?;
        Ok((manifest.backup, folder))
    };
    fill().inspect_err(|_| {
        let _ = fs::remove_dir_all(&partial);
    })
}

fn manifest(folder: &Path) -> Option<Backup> {
    let mut text = String::new();
    let file = File::open(folder.join(MANIFEST)).ok()?;
    file.take(1 << 16).read_to_string(&mut text).ok()?;
    let found: Manifest = serde_json::from_str(&text).ok()?;
    let valid = tp_protocol::decode::<Backup>(&serde_json::to_string(&found.backup).ok()?);
    valid.ok().filter(|_| found.format == 1)
}

/// Copies terminées, la plus récente d'abord.
pub fn list(parent: &Path) -> Vec<(Backup, PathBuf)> {
    let entries = fs::read_dir(parent).into_iter().flatten().flatten();
    let folders = entries.map(|e| e.path());
    let finished = folders.filter(|p| !p.to_string_lossy().ends_with(PARTIAL));
    let mut all: Vec<_> = finished.filter_map(|p| Some((manifest(&p)?, p))).collect();
    all.sort_by(|a, b| b.0.created_at.0.cmp(&a.0.created_at.0));
    all
}

/// Empreintes des photos d'un catalogue.
pub fn photos(db: &Connection) -> Result<HashSet<String>> {
    let mut q = db.prepare("SELECT content_sha256 FROM assets")?;
    let rows = q.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Relit toute une copie sans rien changer. Rend sa description et les empreintes de ses photos.
pub fn examine(folder: &Path) -> Result<(Backup, HashSet<String>)> {
    let backup = manifest(folder).ok_or(Fault::invalid("backup.no_manifest"))?;
    if backup.schema_version > SCHEMA {
        return Err(Fault::invalid("backup.too_recent"));
    }
    let file = folder.join(CATALOG);
    if sha256(&file)? != backup.sha256.0 {
        return Err(DAMAGED);
    }
    // Un fichier choisi par l'utilisateur peut venir d'ailleurs : lecture seule, et aucune
    // fonction appelée par son schéma.
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let db = Connection::open_with_flags(&file, flags)?;
    db.execute_batch("PRAGMA trusted_schema = OFF;")?;
    if !healthy(&db)? {
        return Err(DAMAGED);
    }
    let found = photos(&db)?;
    Ok((backup, found))
}

/// Dit pourquoi une copie ne convient pas, avec un texte que l'écran connaît.
pub fn refusal(e: Fault) -> Fault {
    if e.key.starts_with("backup.") || e == Fault::SPACE {
        e
    } else {
        DAMAGED
    }
}

impl Inner {
    /// Copie du jour, si elle n'est pas faite. Les copies demandées ne s'effacent pas seules.
    pub fn daily_backup(&self) -> Result<()> {
        let settings = lock(&self.settings).backup.clone();
        let folder = &self.folders.backups;
        // Tenu jusqu'au bout : une copie en cours d'écriture ressemble à une copie inachevée.
        let _one = lock(&self.saving);
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        for left in entries.map(|e| e.path()) {
            let name = left.file_name().unwrap_or_default().to_string_lossy();
            if name.starts_with(PREFIX) && name.ends_with(PARTIAL) {
                fs::remove_dir_all(&left)?;
            }
        }
        if !settings.daily {
            return Ok(());
        }
        let day = |t: &Timestamp| t.0.chars().take(10).collect::<String>();
        let (all, today) = (list(folder), day(&text(now_ms())));
        // Un catalogue vide n'a rien à sauver.
        let empty = self.db(|db| count(db, "assets"))? == 0;
        if !empty && !all.iter().any(|b| day(&b.0.created_at) == today) {
            let db = self.reader()?;
            write(&db, folder, BackupKind::Daily, &self.config.version)?;
        }
        let all = list(folder).into_iter();
        let ours = [BackupKind::Daily, BackupKind::Migration];
        let automatic = all.filter(|b| ours.contains(&b.0.kind));
        // La dernière copie d'une version plus ancienne permet d'y revenir : elle reste aussi.
        let mut before = false;
        for (i, (b, old)) in automatic.enumerate() {
            let last_before = b.schema_version < SCHEMA && !std::mem::replace(&mut before, true);
            if i >= settings.keep as usize && !last_before {
                fs::remove_dir_all(old)?;
            }
        }
        Ok(())
    }

    pub fn create_backup(&self, r: &BackupCreateRequest) -> Result<Backup> {
        let folder = match r.destination_grant_id {
            Some(id) => self.granted(id, Some(GrantKind::Folder))?,
            None => self.folders.backups.clone(),
        };
        let _one = lock(&self.saving);
        let db = self.reader()?;
        Ok(write(&db, &folder, BackupKind::Manual, &self.config.version)?.0)
    }

    pub fn list_backups(&self) -> BackupListResponse {
        let all = list(&self.folders.backups).into_iter().take(200);
        BackupListResponse {
            items: all.map(|b| b.0).collect(),
        }
    }

    fn backup_folder(&self, id: BackupId) -> Result<PathBuf> {
        let all = list(&self.folders.backups);
        let found = all.into_iter().find(|b| b.0.backup_id == id);
        found
            .map(|b| b.1)
            .ok_or(Fault::missing("errors.backup_unknown"))
    }

    pub fn reveal_backup(&self, r: &BackupRevealRequest) -> Result<Empty> {
        let folder = self.backup_folder(r.backup_id)?;
        self.host.reveal(&folder.join(CATALOG));
        Ok(Empty {})
    }

    /// Dossier d'une copie de la liste, ou choisi par l'utilisateur.
    pub fn chosen_backup(&self, id: Option<BackupId>, grant: Option<GrantId>) -> Result<PathBuf> {
        match (id, grant) {
            (Some(id), _) => self.backup_folder(id),
            (_, Some(id)) => self.granted(id, Some(GrantKind::Folder)),
            _ => Err(Fault::invalid("errors.invalid_request")),
        }
    }

    /// Simulation de restauration : tout est lu, rien n'est changé.
    pub fn verify_backup(&self, r: &BackupVerifyRequest) -> Result<BackupVerifyResponse> {
        let folder = self.chosen_backup(r.backup_id, r.grant_id)?;
        let backup = manifest(&folder);
        Ok(match examine(&folder) {
            Ok((_, saved)) => {
                let now = self.db(photos)?;
                BackupVerifyResponse {
                    backup,
                    intact: true,
                    reason_key: None,
                    only_in_backup: saved.difference(&now).count() as u32,
                    only_now: now.difference(&saved).count() as u32,
                }
            }
            Err(e) => BackupVerifyResponse {
                backup,
                intact: false,
                reason_key: Some(MessageKey(refusal(e).key.into())),
                only_in_backup: 0,
                only_now: 0,
            },
        })
    }
}
