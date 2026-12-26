//! Catalogue SQLite. Seul le cœur l'ouvre ; un seul accès à la fois.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use tp_image_core::raster::hex;
use tp_protocol::settings::BackupKind;

use crate::time::now_ms;
use crate::{StartError, backup, places, recipe};

struct Migration {
    sql: &'static str,
    /// Remplit les nouvelles colonnes à partir des anciennes.
    fill: fn(&Connection) -> rusqlite::Result<()>,
}

/// Une migration livrée ne change plus jamais : la suivante s'ajoute à la fin.
const MIGRATIONS: &[Migration] = &[
    Migration {
        sql: include_str!("schema_1.sql"),
        fill: |_| Ok(()),
    },
    Migration {
        sql: include_str!("schema_2.sql"),
        fill: places::fill,
    },
    Migration {
        sql: include_str!("schema_3.sql"),
        fill: recipe::fill,
    },
    Migration {
        sql: include_str!("schema_4.sql"),
        fill: |_| Ok(()),
    },
    Migration {
        sql: include_str!("schema_5.sql"),
        fill: |_| Ok(()),
    },
    Migration {
        sql: include_str!("schema_6.sql"),
        fill: |_| Ok(()),
    },
    Migration {
        sql: include_str!("schema_7.sql"),
        fill: |_| Ok(()),
    },
    Migration {
        sql: include_str!("schema_8.sql"),
        fill: |_| Ok(()),
    },
    Migration {
        sql: include_str!("schema_10.sql"),
        fill: |_| Ok(()),
    },
];

pub const SCHEMA: u32 = MIGRATIONS.len() as u32;

/// Fichiers du catalogue.
pub struct Files {
    pub catalog: PathBuf,
    pub backups: PathBuf,
}

pub fn connect(path: &Path) -> rusqlite::Result<Connection> {
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    db.busy_timeout(Duration::from_secs(5))?;
    Ok(db)
}

fn version(db: &Connection) -> rusqlite::Result<u32> {
    db.query_row("PRAGMA user_version", [], |r| r.get(0))
}

/// Second accès, pour une longue lecture qui ne bloque pas le reste.
pub fn reader(path: &Path) -> rusqlite::Result<Connection> {
    let db = connect(path)?;
    db.execute_batch("PRAGMA query_only = ON;")?;
    Ok(db)
}

/// Vrai si le fichier est sain et que tous ses renvois existent.
pub fn healthy(db: &Connection) -> rusqlite::Result<bool> {
    let health: String = db.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0))?;
    let mut links = db.prepare("PRAGMA foreign_key_check")?;
    Ok(health == "ok" && !links.exists([])?)
}

pub fn migrate(db: &mut Connection) -> rusqlite::Result<()> {
    let done = version(db)?;
    for (i, step) in MIGRATIONS.iter().enumerate().skip(done as usize) {
        let tx = db.transaction_with_behavior(TransactionBehavior::Exclusive)?;
        tx.execute_batch(step.sql)?;
        (step.fill)(&tx)?;
        let sum = hex(&Sha256::digest(step.sql));
        tx.execute(
            "INSERT INTO migrations(version, applied_at, checksum) VALUES (?1, ?2, ?3)",
            (i as i64 + 1, now_ms(), sum),
        )?;
        tx.pragma_update(None, "user_version", i as i64 + 1)?;
        tx.commit()?;
    }
    Ok(())
}

pub fn open(files: &Files, app_version: &str) -> Result<Connection, StartError> {
    let damaged = |_| StartError::CatalogDamaged;
    let next = files.catalog.with_file_name("catalog.next.sqlite");
    // Reste d'une mise à niveau interrompue : le catalogue d'avant est intact.
    let _ = fs::remove_file(&next);
    let _ = fs::remove_file(next.with_extension("sqlite-journal"));
    let mut db = connect(&files.catalog).map_err(damaged)?;
    let found = version(&db).map_err(damaged)?;
    if found > SCHEMA {
        return Err(StartError::CatalogTooRecent);
    }
    let health: String = db
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
        .map_err(damaged)?;
    if health != "ok" {
        return Err(StartError::CatalogDamaged);
    }
    if found == 0 {
        migrate(&mut db).map_err(damaged)?;
    } else if found < SCHEMA {
        upgrade(db, files, &next, app_version).map_err(|_| StartError::Upgrade)?;
        db = connect(&files.catalog).map_err(damaged)?;
    }
    db.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON;",
    )
    .map_err(damaged)?;
    Ok(db)
}

/// Met à niveau une copie, la contrôle, puis lui donne la place de l'ancien catalogue.
/// À tout instant, un catalogue complet porte le bon nom.
fn upgrade(
    db: Connection,
    files: &Files,
    next: &Path,
    app_version: &str,
) -> crate::fault::Result<()> {
    use crate::fault::Fault;
    backup::write(&db, &files.backups, BackupKind::Migration, app_version)?;
    let mut copy = connect(next)?;
    backup::copy(&db, &mut copy)?;
    copy.execute_batch("PRAGMA journal_mode = DELETE;")?;
    migrate(&mut copy)?;
    if !healthy(&copy)? {
        return Err(Fault::invalid("backup.damaged"));
    }
    copy.close().map_err(|(_, e)| e)?;
    // Vide le journal de l'ancien catalogue : il ne doit pas s'appliquer au nouveau.
    db.execute_batch("PRAGMA journal_mode = DELETE;")?;
    db.close().map_err(|(_, e)| e)?;
    let journal = files.catalog.with_extension("sqlite-wal");
    if fs::metadata(&journal).is_ok_and(|m| m.len() > 0) {
        return Err(Fault::invalid("errors.catalog"));
    }
    File::options().write(true).open(next)?.sync_all()?;
    fs::rename(next, &files.catalog)?;
    Ok(())
}

/// Valeur du contrat enregistrée comme texte : identifiant, état, mode.
pub struct Word<T>(pub T);

impl<T: DeserializeOwned> FromSql for Word<T> {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let text = value.as_str()?.to_owned();
        serde_json::from_value(serde_json::Value::String(text))
            .map(Word)
            .map_err(|_| FromSqlError::InvalidType)
    }
}

/// Texte d'un identifiant ou d'un mot du contrat.
pub fn word<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(s)) => s,
        _ => String::new(),
    }
}

/// Liste d'identifiants pour `IN (SELECT value FROM json_each(?))`.
pub fn list<T: Serialize>(values: &[T]) -> String {
    serde_json::to_string(values).unwrap_or_else(|_| "[]".into())
}
