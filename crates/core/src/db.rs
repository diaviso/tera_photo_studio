//! Catalogue SQLite. Seul le cœur l'ouvre ; un seul accès à la fois.

use std::path::Path;
use std::time::Duration;

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use tp_image_core::raster::hex;

use crate::StartError;
use crate::time::now_ms;

/// Une migration livrée ne change plus jamais : la suivante s'ajoute à la fin.
const MIGRATIONS: &[&str] = &[include_str!("schema_1.sql")];

pub fn open(path: &Path) -> std::result::Result<Connection, StartError> {
    let damaged = |_| StartError::CatalogDamaged;
    let mut db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(damaged)?;
    db.busy_timeout(Duration::from_secs(5)).map_err(damaged)?;
    let version: usize = db
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(damaged)?;
    if version > MIGRATIONS.len() {
        return Err(StartError::CatalogTooRecent);
    }
    let health: String = db
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
        .map_err(damaged)?;
    if health != "ok" {
        return Err(StartError::CatalogDamaged);
    }
    db.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON;",
    )
    .map_err(damaged)?;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(version) {
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Exclusive)
            .map_err(damaged)?;
        tx.execute_batch(sql).map_err(damaged)?;
        let sum = hex(&Sha256::digest(sql));
        tx.execute(
            "INSERT INTO migrations(version, applied_at, checksum) VALUES (?1, ?2, ?3)",
            (i as i64 + 1, now_ms(), sum),
        )
        .map_err(damaged)?;
        tx.pragma_update(None, "user_version", i as i64 + 1)
            .map_err(damaged)?;
        tx.commit().map_err(damaged)?;
    }
    Ok(db)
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
