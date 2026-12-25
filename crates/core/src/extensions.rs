//! Extensions `.teraplug` (doc 07, ADR-21) : une archive de styles, d'enchaînements et de tables
//! de couleurs. Rien ne s'exécute, rien ne s'écrit sur le disque, et le fichier ne peut se donner
//! aucun droit : son contenu passe par les mêmes contrôles qu'un import à la main.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;

use miniz_oxide::inflate::decompress_to_vec_with_limit;
use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use tp_image_core::raster::hex;
use tp_protocol::commands::GrantKind;
use tp_protocol::common::*;
use tp_protocol::decode;
use tp_protocol::extension::*;

use crate::Inner;
use crate::db::word;
use crate::fault::{Fault, Result};
use crate::time::{now_ms, text};
use crate::{flows, presets, profiles};

const MOST_FILE: usize = 64 << 20;
const MOST_MANIFEST: usize = 256 << 10;
const MOST_INSTALLED: u32 = 100;
/// Version du format que cette application sait lire.
const READS_UP_TO: u32 = 1;
const MANIFEST: &str = "manifest.json";

const DAMAGED: Fault = Fault::invalid("extension.damaged");
const UNLISTED: Fault = Fault::invalid("extension.unlisted");
const TOO_LARGE: Fault = Fault::invalid("files.too_large");
const UNKNOWN: Fault = Fault::missing("extension.unknown");

/// Un fichier de l'archive, encore compressé.
struct Packed<'a> {
    bytes: &'a [u8],
    deflated: bool,
    size: usize,
}

impl Packed<'_> {
    /// Décompresse sans jamais dépasser la taille annoncée.
    fn open(&self, most: usize) -> Result<Vec<u8>> {
        if self.size > most {
            return Err(TOO_LARGE);
        }
        let out = if self.deflated {
            decompress_to_vec_with_limit(self.bytes, self.size).map_err(|_| DAMAGED)?
        } else {
            self.bytes.to_vec()
        };
        if out.len() == self.size {
            Ok(out)
        } else {
            Err(DAMAGED)
        }
    }
}

fn short(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(*b.get(at..)?.first_chunk()?).into())
}

fn long(b: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32::from_le_bytes(*b.get(at..)?.first_chunk()?)).ok()
}

/// Sommaire d'une archive ZIP simple : ni chiffrée, ni en plusieurs volumes, ni géante, ni avec
/// un nom ambigu. `None` : ce n'en est pas une.
fn unpack(zip: &[u8]) -> Option<HashMap<&str, Packed<'_>>> {
    const END: usize = 22;
    let end = zip.get(zip.len().checked_sub(END)?..)?;
    let sound = end.starts_with(b"PK\x05\x06")
        && [4, 6, 20].iter().all(|at| short(end, *at) == Some(0))
        && short(end, 8) == short(end, 10);
    let count = short(end, 10).filter(|n| sound && *n <= 2 * MAX_PARTS)?;
    let (length, start) = (long(end, 12)?, long(end, 16)?);
    let mut listing = zip.get(start..start.checked_add(length)?)?;
    if start + length + END != zip.len() {
        return None;
    }
    let (mut files, mut seen) = (HashMap::new(), HashSet::new());
    for _ in 0..count {
        if !listing.starts_with(b"PK\x01\x02") {
            return None;
        }
        let (flags, method) = (short(listing, 8)?, short(listing, 10)?);
        let (packed, size) = (long(listing, 20)?, long(listing, 24)?);
        let (name_length, extra, comment) = (
            short(listing, 28)?,
            short(listing, 30)?,
            short(listing, 32)?,
        );
        let name = std::str::from_utf8(listing.get(46..46 + name_length)?).ok()?;
        let at = long(listing, 42)?;
        listing = listing.get(46 + name_length + extra + comment..)?;
        // Un dossier n'apporte rien : seuls les noms de fichiers comptent.
        if name.ends_with('/') && size == 0 {
            continue;
        }
        // Chiffré, ou d'une méthode inconnue.
        if flags & 1 != 0 || !matches!(method, 0 | 8) || (method == 0 && packed != size) {
            return None;
        }
        let local = zip.get(at..start)?;
        let same = local.starts_with(b"PK\x03\x04")
            && short(local, 26)? == name_length
            && local.get(30..30 + name_length)? == name.as_bytes()
            && short(local, 8)? == method;
        let data = 30 + name_length + short(local, 28)?;
        // Deux noms que Windows confond ne passent pas.
        if !same || !seen.insert(name.to_ascii_lowercase()) {
            return None;
        }
        let bytes = local.get(data..data.checked_add(packed)?)?;
        let deflated = method == 8;
        files.insert(
            name,
            Packed {
                bytes,
                deflated,
                size,
            },
        );
    }
    listing.is_empty().then_some(files)
}

struct Opened {
    sha256: String,
    manifest: ExtensionManifest,
    /// Fichiers vérifiés, dans l'ordre du manifeste.
    parts: Vec<(ExtensionPartKind, String, Vec<u8>)>,
}

/// Ouvre et contrôle tout : chaque fichier est annoncé, chaque annonce a son fichier, et chaque
/// empreinte est la bonne.
fn open(data: &[u8]) -> Result<Opened> {
    let files = unpack(data).ok_or(DAMAGED)?;
    let manifest = files.get(MANIFEST).ok_or(DAMAGED)?.open(MOST_MANIFEST)?;
    let manifest = String::from_utf8(manifest).map_err(|_| DAMAGED)?;
    let manifest: ExtensionManifest = decode(&manifest).map_err(|_| DAMAGED)?;
    if manifest.compatible_app_version > READS_UP_TO {
        return Err(Fault::invalid("files.preset_too_new"));
    }
    if files.len() != manifest.parts.len() + 1 {
        return Err(UNLISTED);
    }
    let mut left = MOST_FILE;
    let mut parts = Vec::new();
    for p in &manifest.parts {
        let packed = files.get(p.path.as_str()).ok_or(UNLISTED)?;
        let most = match p.kind {
            ExtensionPartKind::Style => presets::MAX_FILE,
            ExtensionPartKind::Workflow => flows::MAX_FILE,
            ExtensionPartKind::Table => tp_image_core::lut::MAX_BYTES,
        };
        let bytes = packed.open(most.min(left))?;
        left -= bytes.len();
        if bytes.len() as u64 != p.size_bytes || hex(&Sha256::digest(&bytes)) != p.sha256.0 {
            return Err(Fault::invalid("extension.wrong_hash"));
        }
        let name = p.path.as_str().rsplit('/').next().unwrap_or_default();
        let stem = name.rsplit_once('.').map_or(name, |n| n.0);
        parts.push((p.kind, stem.to_owned(), bytes));
    }
    Ok(Opened {
        sha256: hex(&Sha256::digest(data)),
        manifest,
        parts,
    })
}

/// Écrit un élément par le même chemin qu'un import à la main, et rend son numéro. `None` : la
/// table existait déjà, elle reste à l'utilisateur.
fn add(
    db: &Connection,
    (kind, name, bytes): &(ExtensionPartKind, String, Vec<u8>),
) -> Result<Option<String>> {
    let words = || std::str::from_utf8(bytes).map_err(|_| DAMAGED);
    Ok(match kind {
        ExtensionPartKind::Style => {
            let preset = presets::parse(words()?)?;
            // Une table reçoit un numéro à l'installation : un style n'en cite pas.
            if preset.parameters.lut.is_some() {
                return Err(Fault::invalid("extension.style_with_table"));
            }
            if presets::find(db, &preset.id).is_ok() {
                return Err(Fault::invalid("extension.style_taken"));
            }
            presets::store(db, &preset)?;
            Some(preset.id.0)
        }
        ExtensionPartKind::Workflow => Some(flows::add_file(db, words()?)?.0),
        ExtensionPartKind::Table => {
            let (profile, new) = profiles::add_table(db, name, bytes)?;
            new.then(|| word(&profile.profile_id))
        }
    })
}

/// Retire ce que l'extension avait ajouté. Ce dont une photo a besoin pour être refaite reste
/// gardé, sans plus être proposé.
fn drop_items(db: &Connection, id: &Slug) -> Result<()> {
    let mut q = db.prepare("SELECT kind, item_id FROM extension_items WHERE extension_id = ?1")?;
    let items = q.query_map([&id.0], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let items = items.collect::<rusqlite::Result<Vec<(String, String)>>>()?;
    for (kind, item) in &items {
        match kind.as_str() {
            "style" => {
                db.execute("DELETE FROM presets WHERE id = ?1", [item])?;
                db.execute("DELETE FROM preset_favorites WHERE id = ?1", [item])?;
            }
            "workflow" => {
                let sql =
                    "UPDATE workflows SET removed_at = coalesce(removed_at, ?2) WHERE id = ?1";
                db.execute(sql, (item, now_ms()))?;
            }
            _ => {
                profiles::drop_table(db, item)?;
            }
        }
    }
    db.execute(
        "DELETE FROM extension_items WHERE extension_id = ?1",
        [&id.0],
    )?;
    Ok(())
}

fn list(db: &Connection) -> Result<ExtensionListResponse> {
    let mut q = db.prepare(
        "SELECT manifest, sha256, disabled, installed_at FROM extensions
         ORDER BY installed_at, id",
    )?;
    let rows = q.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get(1)?,
            r.get(2)?,
            r.get::<_, i64>(3)?,
        ))
    })?;
    let mut items = Vec::new();
    for row in rows {
        let (manifest, sha256, disabled, at) = row?;
        let m: ExtensionManifest = serde_json::from_str(&manifest)?;
        let count = |kind| m.parts.iter().filter(|p| p.kind == kind).count() as u32;
        items.push(Extension {
            styles: count(ExtensionPartKind::Style),
            workflows: count(ExtensionPartKind::Workflow),
            tables: count(ExtensionPartKind::Table),
            extension_id: m.extension_id,
            version: m.version,
            name: m.name,
            author: m.author,
            license: m.license,
            description: m.description,
            sha256: Sha256Hex(sha256),
            disabled,
            installed_at: text(at),
        });
    }
    Ok(ExtensionListResponse { items })
}

fn installed(db: &Connection, id: &Slug) -> Result<Option<(u32, String)>> {
    let sql = "SELECT json_extract(manifest, '$.version'), sha256 FROM extensions WHERE id = ?1";
    let row = db.query_row(sql, [&id.0], |r| Ok((r.get(0)?, r.get(1)?)));
    Ok(row.optional()?)
}

impl Inner {
    pub fn list_extensions(&self) -> Result<ExtensionListResponse> {
        self.db(list)
    }

    fn read_extension(&self, grant: GrantId) -> Result<Opened> {
        let path = self.granted(grant, Some(GrantKind::File))?;
        let mut data = Vec::new();
        let limit = MOST_FILE as u64 + 1;
        File::open(path)?.take(limit).read_to_end(&mut data)?;
        if data.len() > MOST_FILE {
            return Err(TOO_LARGE);
        }
        open(&data)
    }

    /// Dit ce qu'il y a dedans, sans rien installer.
    pub fn inspect_extension(&self, r: &ExtensionInspectRequest) -> Result<ExtensionReport> {
        let opened = self.read_extension(r.grant_id)?;
        let known = self.db(|db| installed(db, &opened.manifest.extension_id))?;
        Ok(ExtensionReport {
            sha256: Sha256Hex(opened.sha256),
            manifest: opened.manifest,
            installed_version: known.map(|k| k.0),
        })
    }

    /// Installe tout, ou rien.
    pub fn install_extension(&self, r: &ExtensionInstallRequest) -> Result<ExtensionListResponse> {
        // Relu maintenant : ce doit être exactement le fichier montré.
        let opened = self.read_extension(r.grant_id)?;
        if opened.sha256 != r.sha256.0 {
            return Err(Fault::invalid("extension.changed"));
        }
        let m = &opened.manifest;
        self.transaction(|db| {
            match installed(db, &m.extension_id)? {
                Some((_, sha)) if sha == opened.sha256 => return list(db),
                Some((version, _)) if version >= m.version => {
                    return Err(Fault::invalid("extension.older"));
                }
                Some(_) => drop_items(db, &m.extension_id)?,
                None => {
                    let count: u32 =
                        db.query_row("SELECT count(*) FROM extensions", [], |r| r.get(0))?;
                    if count >= MOST_INSTALLED {
                        return Err(Fault::invalid("files.too_many"));
                    }
                }
            }
            db.execute(
                "INSERT INTO extensions(id, sha256, manifest, installed_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(id) DO UPDATE SET sha256 = ?2, manifest = ?3, disabled = 0,
                   installed_at = ?4",
                (
                    &m.extension_id.0,
                    &opened.sha256,
                    serde_json::to_string(m)?,
                    now_ms(),
                ),
            )?;
            for part in &opened.parts {
                if let Some(item) = add(db, part)? {
                    let sql = "INSERT OR IGNORE INTO extension_items(extension_id, kind, item_id)
                               VALUES (?1, ?2, ?3)";
                    db.execute(sql, (&m.extension_id.0, word(&part.0), item))?;
                }
            }
            list(db)
        })
    }

    /// En sommeil, rien n'est perdu : ce qu'elle a ajouté n'est plus proposé.
    pub fn disable_extension(&self, r: &ExtensionDisableRequest) -> Result<ExtensionListResponse> {
        let id = &r.extension_id.0;
        self.transaction(|db| {
            let sql = "UPDATE extensions SET disabled = ?2 WHERE id = ?1";
            if db.execute(sql, (id, r.disabled))? == 0 {
                return Err(UNKNOWN);
            }
            let removed = r.disabled.then(now_ms);
            let of = |kind| {
                format!(
                    "(SELECT item_id FROM extension_items WHERE extension_id = ?1 AND kind = '{kind}')"
                )
            };
            let sql = format!("UPDATE presets SET hidden = ?2 WHERE id IN {}", of("style"));
            db.execute(&sql, (id, r.disabled))?;
            for (table, kind) in [("workflows", "workflow"), ("profiles", "table")] {
                let sql = format!("UPDATE {table} SET removed_at = ?2 WHERE id IN {}", of(kind));
                db.execute(&sql, (id, removed))?;
            }
            list(db)
        })
    }

    pub fn remove_extension(&self, r: &ExtensionRemoveRequest) -> Result<ExtensionListResponse> {
        self.transaction(|db| {
            if installed(db, &r.extension_id)?.is_none() {
                return Err(UNKNOWN);
            }
            drop_items(db, &r.extension_id)?;
            db.execute("DELETE FROM extensions WHERE id = ?1", [&r.extension_id.0])?;
            list(db)
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// Archive ZIP minimale, sans compression.
    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut out, mut listing) = (Vec::new(), Vec::new());
        for (name, data) in files {
            let at = out.len() as u32;
            let size = (data.len() as u32).to_le_bytes();
            let length = (name.len() as u16).to_le_bytes();
            out.extend(b"PK\x03\x04\x14\0\0\0\0\0\0\0\0\0\0\0\0\0");
            out.extend([size, size].concat());
            out.extend([length, [0, 0]].concat());
            out.extend(name.as_bytes());
            out.extend(*data);
            listing.extend(b"PK\x01\x02\x14\0\x14\0\0\0\0\0\0\0\0\0\0\0\0\0");
            listing.extend([size, size].concat());
            listing.extend(length);
            listing.extend([0; 12]);
            listing.extend(at.to_le_bytes());
            listing.extend(name.as_bytes());
        }
        let count = (files.len() as u16).to_le_bytes();
        let start = (out.len() as u32).to_le_bytes();
        let length = (listing.len() as u32).to_le_bytes();
        out.extend(listing);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend([count, count].concat());
        out.extend([length, start].concat());
        out.extend([0, 0]);
        out
    }

    #[test]
    fn a_plain_archive_is_read_and_a_cut_one_is_not() {
        let made = zip(&[("a.txt", b"un"), ("d/b.txt", b"deux")]);
        let files = unpack(&made).unwrap();
        assert_eq!(files["d/b.txt"].open(10).unwrap(), b"deux");
        assert!(files["d/b.txt"].open(3).is_err());
        for cut in 0..made.len() {
            assert!(unpack(&made[..cut]).is_none(), "{cut}");
        }
        assert!(unpack(&zip(&[("a", b"1"), ("A", b"2")])).is_none());
        let mut locked = made.clone();
        let listing = made.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        locked[listing + 8] = 1;
        assert!(unpack(&locked).is_none(), "chiffrée");
    }

    #[test]
    fn a_small_archive_cannot_become_huge() {
        let zeros = vec![0; 1 << 20];
        let packed = miniz_oxide::deflate::compress_to_vec(&zeros, 6);
        let lying = Packed {
            bytes: &packed,
            deflated: true,
            size: 1000,
        };
        assert_eq!(lying.open(1 << 20), Err(DAMAGED));
        let honest = Packed {
            size: 1 << 20,
            ..lying
        };
        assert_eq!(honest.open(1000), Err(TOO_LARGE));
        assert_eq!(honest.open(1 << 20), Ok(zeros));
    }
}
