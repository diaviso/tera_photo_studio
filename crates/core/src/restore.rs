//! Remettre une sauvegarde en place (ADR-22).
//!
//! La copie est préparée à côté du catalogue : mise à niveau, contrôlée, débarrassée des travaux
//! du passé. Elle prend alors le nom `restore.sqlite` : ce fichier est la seule trace de la
//! demande. À l'ouverture suivante, avant toute lecture, l'ancien catalogue et son journal
//! changent de nom, puis la copie prend leur place. Chaque étape est un changement de nom, que
//! Windows fait en entier ou pas du tout ; une coupure se rattrape à l'ouverture d'après.
//! L'ancien catalogue devient ensuite une sauvegarde : rien n'est perdu.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use tp_protocol::care::{BackupRestoreRequest, BackupRestoreResponse};
use tp_protocol::settings::{Backup, BackupKind};

use crate::db::{connect, healthy, migrate, reader};
use crate::export::copy_out;
use crate::fault::{Fault, Result};
use crate::mode::Question;
use crate::time::now_ms;
use crate::{Core, Inner, StartError, backup, hold, lock};

const DRAFT: &str = "restore.part.sqlite";
const READY: &str = "restore.sqlite";
const OLD: &str = "catalog.old.sqlite";
/// Le catalogue et ses journaux, dans l'ordre où ils changent de nom.
const PARTS: [&str; 3] = ["", "-wal", "-journal"];

/// Travaux que la copie croit inachevés : ils ont eu lieu, ou l'utilisateur les relancera. Aucun
/// fichier ne doit sortir sans qu'il le demande.
const NOTHING_LEFT: &str = "
UPDATE exports SET state = 'cancelled' WHERE state = 'pending';
UPDATE jobs SET state = 'cancelled', version = version + 1, error_code = NULL
  WHERE state NOT IN ('completed', 'needs_review', 'cancelled', 'failed')
    AND kind NOT IN ('analyze', 'people');
UPDATE jobs SET body = json_remove(body, '$.files')
  WHERE state = 'completed' AND kind IN ('upscale', 'develop')
    AND json_extract(body, '$.files') IS NOT NULL AND json_extract(body, '$.sent') IS NULL;";

/// Tables reprises du catalogue actuel, si elles existent : modèles présents sur le disque,
/// accords donnés ou retirés, envois et dépenses, extensions, serveurs, mesures. Une copie ne
/// doit ni rétablir un accord retiré, ni oublier une dépense.
const TABLES_OF_TODAY: [&str; 12] = [
    "models",
    "install_tasks",
    "providers",
    "consents",
    "provider_tasks",
    "costs",
    "network_uses",
    "extensions",
    "extension_items",
    "mcp_servers",
    "mcp_tools",
    "benchmarks",
];

/// Le reste de ce qui décrit cet ordinateur aujourd'hui, et non les photos : dossiers de travail,
/// connexion aux services externes et budget, plus récentes annonces acceptées. Une vignette déjà refaite depuis est à refaire.
const OF_TODAY: &str = "
INSERT INTO main.catalog_seen SELECT * FROM today.catalog_seen WHERE true
  ON CONFLICT(kind) DO UPDATE
  SET sequence = excluded.sequence, sha256 = excluded.sha256, seen_at = excluded.seen_at
  WHERE excluded.sequence > sequence;
DELETE FROM main.settings
  WHERE key IN ('work_folder', 'old_work_folders') OR key LIKE 'services.%';
INSERT INTO main.settings SELECT * FROM today.settings
  WHERE key IN ('work_folder', 'old_work_folders') OR key LIKE 'services.%';
UPDATE main.assets AS a
  SET thumb_hash = '', thumb_version = max(a.thumb_version, t.thumb_version) + 1
  FROM today.assets AS t WHERE t.id = a.id AND t.thumb_hash <> a.thumb_hash;
UPDATE main.assets SET thumb_hash = '' WHERE id NOT IN (SELECT id FROM today.assets);";

fn part(file: &Path, suffix: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn remove(file: &Path) -> io::Result<()> {
    for suffix in PARTS.into_iter().chain(["-shm"]) {
        match fs::remove_file(part(file, suffix)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

fn rename(from: &Path, to: &Path) -> io::Result<()> {
    for suffix in PARTS {
        let from = part(from, suffix);
        if from.exists() {
            fs::rename(from, part(to, suffix))?;
        }
    }
    // Index du journal : SQLite le refait.
    let _ = fs::remove_file(part(from, "-shm"));
    Ok(())
}

/// Range à part un catalogue illisible : il pourra encore servir à quelqu'un.
fn keep_aside(old: &Path) -> io::Result<()> {
    rename(
        old,
        &old.with_file_name(format!("catalog.damaged-{}.sqlite", now_ms())),
    )
}

/// Prépare `from`, dont l'empreinte est connue, pour prendre la place de `catalog`. `readable` :
/// le catalogue actuel s'ouvre, et la copie en reprend ce qui décrit cet ordinateur.
fn prepare(from: &Path, sha256: &str, catalog: &Path, readable: bool) -> Result<()> {
    let (draft, ready) = (catalog.with_file_name(DRAFT), catalog.with_file_name(READY));
    remove(&draft)?;
    let fill = || -> Result<()> {
        copy_out(from, &draft, sha256).map_err(backup::refusal)?;
        let mut db = connect(&draft)?;
        db.execute_batch("PRAGMA trusted_schema = OFF; PRAGMA journal_mode = DELETE;")?;
        // Nos catalogues n'en ont pas : celui-ci viendrait d'ailleurs.
        let foreign = "SELECT count(*) FROM sqlite_master WHERE type IN ('trigger', 'view')";
        if db.query_row(foreign, [], |r| r.get::<_, u32>(0))? != 0 {
            return Err(backup::DAMAGED);
        }
        migrate(&mut db)?;
        // Des tables liées changent ensemble ; `healthy` vérifie tous les liens à la fin.
        db.execute_batch("PRAGMA foreign_keys = OFF;")?;
        if readable {
            let today = catalog.to_str().ok_or(backup::DAMAGED)?;
            db.execute("ATTACH DATABASE ?1 AS today", [today])?;
        }
        let tx = db.transaction()?;
        tx.execute_batch(NOTHING_LEFT)?;
        if readable {
            for table in TABLES_OF_TODAY {
                let sql = "SELECT count(*) FROM today.sqlite_master WHERE name = ?1";
                if tx.query_row(sql, [table], |r| r.get::<_, u32>(0))? != 0 {
                    tx.execute_batch(&format!(
                        "DELETE FROM main.{table};
                         INSERT INTO main.{table} SELECT * FROM today.{table};"
                    ))?;
                }
            }
            tx.execute_batch(OF_TODAY)?;
        } else {
            // Rien ne dit ce que montrent les vignettes présentes, ni si l'utilisateur acceptait
            // encore les services externes : ils se referment.
            tx.execute_batch(
                "UPDATE assets SET thumb_hash = '';
                 DELETE FROM settings WHERE key LIKE 'services.%';",
            )?;
        }
        tx.commit()?;
        if readable {
            db.execute_batch("DETACH DATABASE today;")?;
        }
        if !healthy(&db)? {
            return Err(backup::DAMAGED);
        }
        db.close().map_err(|(_, e)| e)?;
        File::options().write(true).open(&draft)?.sync_all()?;
        Ok(fs::rename(&draft, &ready)?)
    };
    fill().inspect_err(|_| {
        let _ = remove(&draft);
    })
}

/// Avant d'ouvrir le catalogue : met en place la copie qui attend, ou finit de le faire.
pub fn apply(catalog: &Path) -> io::Result<()> {
    let old = catalog.with_file_name(OLD);
    remove(&catalog.with_file_name(DRAFT))?;
    let ready = catalog.with_file_name(READY);
    if !ready.exists() {
        return Ok(());
    }
    if catalog.exists() && old.exists() {
        // Reste d'une autre restauration, jamais rangé : il ne doit pas être écrasé.
        keep_aside(&old)?;
    }
    rename(catalog, &old)?;
    fs::rename(ready, catalog)
}

/// Une fois le nouveau catalogue ouvert : l'ancien devient une sauvegarde. S'il manque de la
/// place, il reste où il est et l'on réessaiera.
pub fn settle(catalog: &Path, backups: &Path, app_version: &str) -> Result<()> {
    let old = catalog.with_file_name(OLD);
    if !old.exists() {
        return Ok(());
    }
    let saved = reader(&old)
        .map_err(Fault::from)
        .and_then(|db| backup::write(&db, backups, BackupKind::BeforeRestore, app_version));
    match saved {
        Ok(_) => Ok(remove(&old)?),
        // Illisible : mis à part, tel quel.
        Err(e) if [backup::DAMAGED.key, "errors.catalog"].contains(&e.key) => Ok(keep_aside(&old)?),
        Err(e) => Err(e),
    }
}

impl Inner {
    /// Remplace le catalogue par une copie, après l'accord de l'utilisateur. Elle prend sa place
    /// quand la fenêtre rouvre le cœur.
    pub fn restore_backup(&self, r: &BackupRestoreRequest) -> Result<BackupRestoreResponse> {
        let folder = self.chosen_backup(r.backup_id, r.grant_id)?;
        let (saved, photos) = backup::examine(&folder).map_err(backup::refusal)?;
        let now = self.db(backup::photos)?;
        let accepted = self.ask(&Question::RestoreBackup {
            created_at: &saved.created_at.0,
            photos: saved.photo_count,
            now: now.len() as u32,
            lost: now.difference(&photos).count() as u32,
            jobs: self.requested()?,
        })?;
        if accepted {
            let _one = lock(&self.saving);
            let file = folder.join(backup::CATALOG);
            prepare(&file, &saved.sha256.0, &self.folders.catalog(), true)?;
            self.write_log("backup.restore", "");
        }
        Ok(BackupRestoreResponse { accepted })
    }
}

/// Copie qui peut remplacer un catalogue que l'application n'ouvre pas.
pub struct Rescue {
    folder: PathBuf,
    backup: Backup,
}

impl Rescue {
    pub fn created_at(&self) -> &str {
        &self.backup.created_at.0
    }

    pub fn photos(&self) -> u32 {
        self.backup.photo_count
    }
}

impl Core {
    /// La plus récente copie saine que cette version sait lire. Rien n'est changé.
    pub fn rescue(data: &Path) -> Option<Rescue> {
        let all = backup::list(&data.join("backups")).into_iter();
        let mut sound = all.filter_map(|(_, folder)| {
            let (backup, _) = backup::examine(&folder).ok()?;
            Some(Rescue { folder, backup })
        });
        sound.next()
    }

    /// Prépare cette copie : la prochaine ouverture la met en place et garde l'autre à part.
    pub fn put_back(data: &Path, copy: &Rescue) -> std::result::Result<(), StartError> {
        let _held = hold(data)?;
        let file = copy.folder.join(backup::CATALOG);
        let catalog = data.join("catalog").join(backup::CATALOG);
        let done = prepare(&file, &copy.backup.sha256.0, &catalog, false);
        done.map_err(|_| StartError::Folder)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("tp-restore-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// Coupure après chaque changement de nom : la suite se fait à l'ouverture d'après.
    #[test]
    fn every_cut_is_resumed() {
        let steps = ["catalog.sqlite", "catalog.sqlite-wal"];
        for cut in 0..=steps.len() + 1 {
            let folder = folder(&format!("cut{cut}"));
            let at = |name: &str| folder.join(name);
            fs::write(at("catalog.sqlite"), "ancien").unwrap();
            fs::write(at("catalog.sqlite-wal"), "journal ancien").unwrap();
            fs::write(at("catalog.sqlite-shm"), "index").unwrap();
            fs::write(at(READY), "nouveau").unwrap();
            fs::write(at(DRAFT), "brouillon").unwrap();
            for name in steps.iter().take(cut) {
                let to = name.replace("catalog.sqlite", OLD);
                fs::rename(at(name), at(&to)).unwrap();
            }
            if cut > steps.len() {
                fs::rename(at(READY), at("catalog.sqlite")).unwrap();
            }
            for _ in 0..2 {
                apply(&at("catalog.sqlite")).unwrap();
                let read = |name: &str| fs::read_to_string(at(name)).unwrap_or_default();
                assert_eq!(read("catalog.sqlite"), "nouveau", "coupure {cut}");
                assert_eq!(read(OLD), "ancien", "coupure {cut}");
                assert_eq!(read("catalog.old.sqlite-wal"), "journal ancien");
                for gone in ["catalog.sqlite-wal", READY, DRAFT] {
                    assert!(!at(gone).exists(), "coupure {cut} : {gone}");
                }
            }
            fs::remove_dir_all(folder).unwrap();
        }
    }

    #[test]
    fn an_unreadable_catalogue_is_kept_aside() {
        let folder = folder("aside");
        let catalog = folder.join("catalog.sqlite");
        fs::write(folder.join(OLD), "ceci n'est pas une base").unwrap();
        settle(&catalog, &folder.join("backups"), "0.9.0").unwrap();
        let names: Vec<String> = fs::read_dir(&folder)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            names.iter().any(|n| n.starts_with("catalog.damaged-")),
            "{names:?}"
        );
        assert!(!folder.join(OLD).exists());
        fs::remove_dir_all(folder).unwrap();
    }
}
