//! Réglages gardés dans le catalogue, et place occupée sur le disque.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tp_protocol::commands::GrantKind;
use tp_protocol::common::*;
use tp_protocol::settings::*;

use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::time::now_ms;
use crate::{Inner, lock};

const VERSION: u32 = 1;
/// Dossier choisi pour les images de travail, et anciens dossiers à vider.
const WORK_FOLDER: &str = "work_folder";
const OLD_FOLDERS: &str = "old_work_folders";

pub fn read<T: DeserializeOwned>(db: &Connection, key: &str) -> Option<T> {
    let sql = "SELECT value_json FROM settings WHERE key = ?1 AND schema_version = ?2";
    let row = db.query_row(sql, (key, VERSION), |r| r.get::<_, String>(0));
    serde_json::from_str(&row.optional().ok()??).ok()
}

pub fn write<T: Serialize>(db: &Connection, key: &str, value: &T) -> Result<()> {
    db.execute(
        "INSERT INTO settings(key, value_json, schema_version, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(key) DO UPDATE SET value_json = ?2, schema_version = ?3, updated_at = ?4
         WHERE value_json <> ?2 OR schema_version <> ?3",
        (key, serde_json::to_string(value)?, VERSION, now_ms()),
    )?;
    Ok(())
}

/// Une ligne illisible redonne la valeur d'origine de sa section, sans toucher aux autres.
pub fn load(db: &Connection) -> Settings {
    let mut s = Settings::default();
    let limits = |r: &ResourceSettings| {
        r.store_limit_bytes.is_none_or(|b| b >= MIN_STORE)
            && r.engine_memory_bytes.is_none_or(|b| b >= MIN_MEMORY)
    };
    let quality = |e: &ExportSettings| (60..=100).contains(&e.quality);
    s.welcomed = read(db, "welcomed").unwrap_or(s.welcomed);
    s.display = read(db, "display").unwrap_or(s.display);
    s.library = read(db, "library").unwrap_or(s.library);
    s.resources = read(db, "resources").filter(limits).unwrap_or(s.resources);
    s.export = read(db, "export").filter(quality).unwrap_or(s.export);
    s.backup = read(db, "backup")
        .filter(|b: &BackupSettings| (3..=30).contains(&b.keep))
        .unwrap_or(s.backup);
    s
}

/// Dossier des images de travail choisi par l'utilisateur.
pub fn work_folder(db: &Connection) -> Option<PathBuf> {
    read::<String>(db, WORK_FOLDER).map(PathBuf::from)
}

/// Vide les anciens dossiers de travail. N'y efface que des fichiers écrits par l'application.
pub fn clear_old_folders(db: &Connection, current: &Path) -> Result<()> {
    let old: Vec<String> = read(db, OLD_FOLDERS).unwrap_or_default();
    let mut left = Vec::new();
    for path in old {
        let folder = Path::new(&path);
        if folder == current {
            continue;
        }
        if !folder.is_dir() {
            // Disque débranché : on réessaiera.
            left.push(path);
            continue;
        }
        let store = folder.join("store");
        for entry in fs::read_dir(&store).into_iter().flatten().flatten() {
            if entry.path().extension().is_some_and(|e| e == "tpr") {
                let _ = fs::remove_file(entry.path());
            }
        }
        // Écrits par l'application seule ; les masques décrivent des personnes.
        for ours in ["jobs", "masks", "luts"] {
            let _ = fs::remove_dir_all(folder.join(ours));
        }
        // Refusé par Windows si un autre fichier s'y trouve : il reste donc intact.
        let _ = fs::remove_dir(store);
        let _ = fs::remove_dir(folder);
    }
    left.truncate(20);
    write(db, OLD_FOLDERS, &left)
}

/// À la désinstallation, si l'utilisateur efface ses données : vide aussi le dossier de travail
/// qu'il avait choisi ailleurs. N'y efface que nos fichiers.
pub fn leave(db: &Connection) -> Result<()> {
    let mut old: Vec<String> = read(db, OLD_FOLDERS).unwrap_or_default();
    old.extend(read::<String>(db, WORK_FOLDER));
    write(db, OLD_FOLDERS, &old)?;
    clear_old_folders(db, Path::new(""))
}

/// Taille des fichiers d'un dossier.
fn weight(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => weight(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

impl Inner {
    pub fn update_settings(&self, r: SettingsUpdateRequest) -> Result<Settings> {
        let mut s = lock(&self.settings);
        let mut next = s.clone();
        self.transaction(|db| {
            if let Some(v) = r.welcomed {
                write(db, "welcomed", &v)?;
                next.welcomed = v;
            }
            if let Some(v) = r.display {
                write(db, "display", &v)?;
                next.display = v;
            }
            if let Some(v) = r.library {
                write(db, "library", &v)?;
                next.library = v;
            }
            if let Some(v) = r.resources {
                write(db, "resources", &v)?;
                next.resources = v;
            }
            if let Some(v) = r.export {
                write(db, "export", &v)?;
                next.export = v;
            }
            if let Some(v) = r.backup {
                write(db, "backup", &v)?;
                next.backup = v;
            }
            Ok(())
        })?;
        *s = next;
        Ok(s.clone())
    }

    pub fn reset_settings(&self, r: &SettingsResetRequest) -> Result<Settings> {
        let mut s = lock(&self.settings);
        let mut next = s.clone();
        let origin = Settings::default();
        self.transaction(|db| {
            for section in &r.sections {
                db.execute("DELETE FROM settings WHERE key = ?1", [word(section)])?;
            }
            Ok(())
        })?;
        for section in &r.sections {
            match section {
                SettingsSection::Display => next.display = origin.display.clone(),
                SettingsSection::Library => next.library = origin.library.clone(),
                SettingsSection::Resources => next.resources = origin.resources.clone(),
                SettingsSection::Export => next.export = origin.export.clone(),
                SettingsSection::Backup => next.backup = origin.backup.clone(),
            }
        }
        *s = next;
        Ok(s.clone())
    }

    pub fn storage(&self) -> Result<StorageInfo> {
        let free = tp_platform::files::free_space(&self.folders.work)?;
        let sql = "SELECT coalesce(sum(size_bytes), 0) FROM artifacts WHERE stored = 1";
        let used = self.db(|db| Ok(db.query_row(sql, [], |r| r.get(0))?))?;
        let chosen = self.db(|db| Ok(work_folder(db)))?;
        // Le nom du dossier choisi, pas celui du sous-dossier créé dedans.
        let shown = chosen.as_deref().and_then(Path::parent).map(|p| {
            let name = p.file_name().unwrap_or(p.as_os_str());
            let name = name.to_string_lossy();
            crate::names::display(name.strip_prefix(r"\\?\").unwrap_or(&name))
        });
        Ok(StorageInfo {
            work_bytes: used,
            work_limit_bytes: self.store_limit(used, free),
            free_bytes: free,
            work_folder: shown,
            work_folder_missing: chosen.is_some_and(|c| c != self.folders.work),
            catalog_bytes: weight(&self.folders.data.join("catalog")),
            backup_bytes: weight(&self.folders.backups),
        })
    }

    /// Choisit un autre dossier. Il sert à la prochaine ouverture du cœur.
    pub fn move_storage(&self, r: &StorageMoveRequest) -> Result<Empty> {
        let chosen = match r.grant_id {
            None => None,
            Some(id) => {
                let parent = fs::canonicalize(self.granted(id, Some(GrantKind::Folder))?)?;
                if parent.starts_with(fs::canonicalize(&self.folders.data)?) {
                    return Err(Fault::invalid("errors.own_folder"));
                }
                let unsuitable = Fault::invalid("errors.folder_unsuitable");
                if !tp_platform::files::keeps_permissions(&parent).unwrap_or(false) {
                    return Err(unsuitable);
                }
                if tp_platform::files::free_space(&parent)? < MIN_STORE {
                    return Err(Fault::SPACE);
                }
                let short: String = word(&BackupId::random()).chars().take(8).collect();
                let folder = parent.join(format!("TeraPhoto Studio travail {short}"));
                fs::create_dir(&folder)?;
                let Some(path) = folder.to_str().map(str::to_owned) else {
                    let _ = fs::remove_dir(&folder);
                    return Err(unsuitable);
                };
                Some(path)
            }
        };
        self.transaction(|db| {
            let mut old: Vec<String> = read(db, OLD_FOLDERS).unwrap_or_default();
            old.extend(read::<String>(db, WORK_FOLDER));
            old.extend(self.folders.work.to_str().map(str::to_owned));
            old.sort();
            old.dedup();
            write(db, OLD_FOLDERS, &old)?;
            match &chosen {
                Some(path) => write(db, WORK_FOLDER, path)?,
                None => {
                    db.execute("DELETE FROM settings WHERE key = ?1", [WORK_FOLDER])?;
                }
            }
            Ok(())
        })?;
        Ok(Empty {})
    }

    /// Efface les images de travail qui ne servent pas en ce moment.
    pub fn clear_storage(&self) -> Result<StorageInfo> {
        let sql = "SELECT id FROM artifacts WHERE stored = 1";
        let ids: Vec<ArtifactId> = self.db(|db| {
            let mut q = db.prepare(sql)?;
            let rows = q.query_map([], |r| Ok(r.get::<_, Word<_>>(0)?.0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })?;
        for id in ids {
            // Le verrou est gardé : personne ne peut la retenir entre-temps.
            let pinned = lock(&self.pinned);
            if pinned.contains_key(&id) {
                continue;
            }
            self.db(|db| {
                db.execute("UPDATE artifacts SET stored = 0 WHERE id = ?1", [word(&id)])?;
                Ok(())
            })?;
            let _ = fs::remove_file(self.store_file(id));
        }
        self.storage()
    }
}
