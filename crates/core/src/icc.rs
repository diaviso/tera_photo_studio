//! Profils d'écran et d'imprimante importés, pour l'épreuve (doc 10).
//!
//! Le cœur contrôle l'en-tête et la table des balises, sans rien interpréter. Seul le moteur
//! isolé ouvre le profil. Ils sont rangés avec les tables `.cube` : un fichier ICC commence par
//! sa taille, donc par un octet nul en dessous de 16 Mo, ce qu'une table, qui est du texte, ne
//! fait jamais.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};
use tp_image_core::raster::hex;
use tp_protocol::common::*;
use tp_protocol::proof::*;
use tp_protocol::worker::{Operation, WorkerResult};

use crate::Inner;
use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::jobs::{empty_report, reject};
use crate::profiles::title;
use crate::reading::Subject;
use crate::time::{now_ms, text};

/// Juste sous 16 Mo : le premier octet reste nul.
const MAX_BYTES: usize = (16 << 20) - 1;
const MAX_TAGS: usize = 200;

type Kind = (DeviceKind, DeviceInks);

fn kind(class: &[u8], space: &[u8]) -> Option<Kind> {
    Some(match (class, space) {
        (b"mntr", b"RGB ") => (DeviceKind::Screen, DeviceInks::Rgb),
        (b"prtr", b"RGB ") => (DeviceKind::Printer, DeviceInks::Rgb),
        (b"prtr", b"CMYK") => (DeviceKind::Printer, DeviceInks::Cmyk),
        _ => return None,
    })
}

/// Un profil d'écran ou d'imprimante, de version 2 ou 4, qui se lit dans les deux sens.
fn check(b: &[u8]) -> Option<Kind> {
    let name = |at: usize| b.get(at..at + 4);
    let number = |at: usize| {
        let bytes = name(at)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes) as usize)
    };
    let sound = number(0)? == b.len()
        && name(36)? == b"acsp"
        && matches!(b.get(8)?, 2 | 4)
        && matches!(name(20)?, b"XYZ " | b"Lab ");
    let count = number(128)?;
    if !sound || !(1..=MAX_TAGS).contains(&count) {
        return None;
    }
    let data = 132 + 12 * count;
    let mut tags = Vec::new();
    for at in (132..data).step_by(12) {
        let (from, len) = (number(at + 4)?, number(at + 8)?);
        if from < data || from.checked_add(len)? > b.len() {
            return None;
        }
        tags.push(name(at)?);
    }
    let all = |wanted: &[&[u8; 4]]| wanted.iter().all(|w| tags.contains(&w.as_slice()));
    let kind = kind(name(12)?, name(16)?)?;
    let curves = [b"rXYZ", b"gXYZ", b"bXYZ", b"rTRC", b"gTRC", b"bTRC"];
    let matrix = kind.1 == DeviceInks::Rgb && all(&curves);
    (matrix || all(&[b"A2B0", b"B2A0"])).then_some(kind)
}

/// Seulement les profils ICC de la table commune.
const PROFILE: &str = "SELECT id, name, substr(data, 13, 4), substr(data, 17, 4), imported_at
    FROM profiles WHERE substr(data, 1, 1) = x'00'";

fn profile(r: &rusqlite::Row<'_>) -> rusqlite::Result<IccProfile> {
    let (class, space): (Vec<u8>, Vec<u8>) = (r.get(2)?, r.get(3)?);
    let (device, inks) = kind(&class, &space).ok_or(rusqlite::Error::InvalidQuery)?;
    Ok(IccProfile {
        profile_id: r.get::<_, Word<_>>(0)?.0,
        name: ShortName(r.get(1)?),
        device,
        inks,
        imported_at: text(r.get(4)?),
    })
}

impl Inner {
    pub fn list_icc(&self) -> Result<IccListResponse> {
        let sql = format!("{PROFILE} ORDER BY name, seq LIMIT 500");
        self.db(|db| {
            let mut q = db.prepare(&sql)?;
            let rows = q.query_map([], profile)?;
            Ok(IccListResponse {
                items: rows.collect::<rusqlite::Result<_>>()?,
            })
        })
    }

    pub fn import_icc(&self, r: &IccImportRequest) -> Result<IccImportResponse> {
        let paths = r.grant_ids.iter().map(|g| self.granted(*g, None));
        let paths = paths.collect::<Result<Vec<_>>>()?;
        let (mut items, mut refused) = (Vec::new(), empty_report());
        for path in paths {
            match self.import_one_icc(&path) {
                Ok(p) => items.push(p),
                Err(e) if e.stops_all() => return Err(e),
                Err(e) => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let key = match e.key {
                        "files.not_a_profile" | "files.too_large" => e.key,
                        _ => "files.unreadable",
                    };
                    reject(&mut refused, &name, key);
                }
            }
        }
        let refused = refused.items;
        Ok(IccImportResponse { items, refused })
    }

    fn import_one_icc(&self, path: &Path) -> Result<IccProfile> {
        let mut data = Vec::new();
        let limit = MAX_BYTES as u64 + 1;
        File::open(path)?.take(limit).read_to_end(&mut data)?;
        if data.len() > MAX_BYTES {
            return Err(Fault::invalid("files.too_large"));
        }
        check(&data).ok_or(Fault::invalid("files.not_a_profile"))?;
        let sha = hex(&Sha256::digest(&data));
        let lent = self.place(sha.clone(), "icc", Some(&data))?;
        let file = self.folders.work.join(&lent.0);
        let subject = Subject::Lent(lent.0, lent.1);
        let name = match self.read_apart(subject, Operation::ImageProfile(Empty {})) {
            Ok(WorkerResult::Profile { name, .. }) => name,
            other => {
                // Refusé : il ne reste pas chez nous.
                let _ = fs::remove_file(&file);
                return Err(other.err().unwrap_or(Fault::ENGINE));
            }
        };
        let name = name.map(|n| n.0.chars().take(120).collect::<String>());
        let name = name.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty());
        self.transaction(|db| {
            // Le même profil importé deux fois reste un seul.
            db.execute(
                "INSERT INTO profiles(id, name, sha256, skin_shift, data, imported_at)
                 VALUES (?1, ?2, ?3, 0, ?4, ?5)
                 ON CONFLICT(sha256) DO UPDATE SET name = ?2",
                rusqlite::params![
                    word(&ColorProfileId::random()),
                    name.unwrap_or_else(|| title(path)),
                    sha,
                    data,
                    now_ms(),
                ],
            )?;
            let sql = format!("{PROFILE} AND sha256 = ?1");
            Ok(db.query_row(&sql, [&sha], profile)?)
        })
    }

    pub fn remove_icc(&self, r: &IccRemoveRequest) -> Result<IccListResponse> {
        // Aucune recette ne dépend d'un profil d'épreuve : il part vraiment.
        let sha = self.icc_sha(r.profile_id)?;
        self.transaction(|db| {
            db.execute("DELETE FROM profiles WHERE sha256 = ?1", [&sha])?;
            Ok(())
        })?;
        let _ = fs::remove_file(self.folders.work.join(format!("luts/{sha}.icc")));
        self.list_icc()
    }

    fn icc_sha(&self, id: ColorProfileId) -> Result<String> {
        let sql = "SELECT sha256 FROM profiles WHERE id = ?1 AND substr(data, 1, 1) = x'00'";
        self.db(|db| {
            let row = db.query_row(sql, [word(&id)], |r| r.get(0)).optional()?;
            row.ok_or(Fault::missing("errors.icc_unknown"))
        })
    }

    /// Fichier dont le moteur a besoin pour cette épreuve. Rien pour les espaces intégrés.
    pub fn proof_file(&self, p: &Proof) -> Result<Option<(String, String)>> {
        let OutputColor::Custom { profile_id } = p.color else {
            return Ok(None);
        };
        self.place(self.icc_sha(profile_id)?, "icc", None).map(Some)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn made(class: &[u8; 4], space: &[u8; 4], tags: &[&[u8; 4]]) -> Vec<u8> {
        let size = 132 + 12 * tags.len() + 8;
        let mut b = vec![0u8; size];
        b[..4].copy_from_slice(&(size as u32).to_be_bytes());
        b[8] = 4;
        b[12..16].copy_from_slice(class);
        b[16..20].copy_from_slice(space);
        b[20..24].copy_from_slice(b"XYZ ");
        b[36..40].copy_from_slice(b"acsp");
        b[128..132].copy_from_slice(&(tags.len() as u32).to_be_bytes());
        for (i, tag) in tags.iter().enumerate() {
            let at = 132 + 12 * i;
            b[at..at + 4].copy_from_slice(*tag);
            b[at + 4..at + 8].copy_from_slice(&((size - 8) as u32).to_be_bytes());
            b[at + 8..at + 12].copy_from_slice(&8u32.to_be_bytes());
        }
        b
    }

    #[test]
    fn only_a_sound_screen_or_printer_profile_passes() {
        let curves = [b"rXYZ", b"gXYZ", b"bXYZ", b"rTRC", b"gTRC", b"bTRC"];
        let tables = [b"A2B0", b"B2A0"];
        let screen = made(b"mntr", b"RGB ", &curves);
        assert_eq!(check(&screen), Some((DeviceKind::Screen, DeviceInks::Rgb)));
        let press = made(b"prtr", b"CMYK", &tables);
        assert_eq!(check(&press), Some((DeviceKind::Printer, DeviceInks::Cmyk)));
        for bad in [
            made(b"scnr", b"RGB ", &curves),
            made(b"link", b"CMYK", &tables),
            made(b"mntr", b"CMYK", &tables),
            made(b"prtr", b"6CLR", &tables),
            made(b"prtr", b"CMYK", &curves),
            made(b"prtr", b"CMYK", &tables[..1]),
            made(b"mntr", b"RGB ", &[]),
        ] {
            assert_eq!(check(&bad), None);
        }
        // Tailles mensongères, une par une, puis fichier coupé partout.
        for (at, lie) in [
            (0, 0xff),
            (3, 1),
            (8, 5),
            (20, 0),
            (36, 0),
            (128, 1),
            (136, 0xff),
            (140, 0xff),
        ] {
            let mut b = screen.clone();
            b[at] = lie;
            assert_eq!(check(&b), None, "{at}");
        }
        for cut in 0..screen.len() {
            assert_eq!(check(&screen[..cut]), None);
        }
    }
}
