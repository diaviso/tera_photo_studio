//! Tables de couleurs importées (`.cube`) et développement d'une photo selon sa recette.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use tp_image_core::lut::{Lut, MAX_BYTES};
use tp_image_core::raster::hex;
use tp_image_core::tone::to_oklab;
use tp_protocol::adjustments::Adjustments;
use tp_protocol::commands::JobReportItem;
use tp_protocol::common::*;
use tp_protocol::recipe::*;
use tp_protocol::worker::Development;

use crate::Inner;
use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::jobs::{empty_report, reject};
use crate::people::Allowed;
use crate::time::{now_ms, text};

/// Dix teintes de peau de référence, de la plus claire à la plus foncée
/// (échelle Monk, publiée par Google sous licence ouverte).
const SKIN: [[u8; 3]; 10] = [
    [0xf6, 0xed, 0xe4],
    [0xf3, 0xe7, 0xdb],
    [0xf7, 0xea, 0xd0],
    [0xea, 0xda, 0xba],
    [0xd7, 0xbd, 0x96],
    [0xa0, 0x7e, 0x56],
    [0x82, 0x5c, 0x43],
    [0x60, 0x41, 0x34],
    [0x3a, 0x31, 0x2a],
    [0x29, 0x24, 0x20],
];

/// Recette prête à être envoyée au moteur, avec les fichiers qui l'accompagnent : leur nom et
/// leur empreinte, vus du moteur.
#[derive(Clone)]
pub struct Look {
    pub development: Development,
    pub mode: IdentityMode,
    table: Option<(String, String)>,
    mask: Option<(String, String)>,
}

impl Look {
    /// Développement sans table ni masque : une image de mesure.
    pub fn plain(development: Development) -> Self {
        Self {
            development,
            mode: IdentityMode::Strict,
            table: None,
            mask: None,
        }
    }

    /// Ajoute le masque des personnes, même quand la recette vaut partout.
    pub fn with_mask(mut self, mask: (String, String)) -> Self {
        self.mask = Some(mask);
        self
    }

    /// Entrées du moteur pour cette photo, dans l'ordre du contrat.
    pub fn inputs(&self, photo: (String, String)) -> Vec<(String, String)> {
        let files = [Some(photo), self.table.clone(), self.mask.clone()];
        files.into_iter().flatten().collect()
    }
}

/// Écart moyen de la table sur ces teintes, en ΔE (OKLab × 100).
fn skin_shift(lut: &Lut) -> f64 {
    let gap = |c: &[u8; 3]| {
        let from = c.map(|v| f32::from(v) / 255.0);
        let lab = |c: [f32; 3]| to_oklab(c.map(tp_image_core::color::decode));
        let (a, b) = (lab(from), lab(lut.at(from)));
        let sum: f32 = a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum();
        f64::from(sum.sqrt()) * 100.0
    };
    let mean = SKIN.iter().map(gap).sum::<f64>() / SKIN.len() as f64;
    (mean.min(1000.0) * 100.0).round() / 100.0
}

const PROFILE: &str = "SELECT id, name, skin_shift, imported_at FROM profiles";
/// Écarte les profils ICC, rangés dans la même table (voir `icc.rs`).
const CUBE: &str = "substr(data, 1, 1) <> x'00'";

fn profile(r: &rusqlite::Row<'_>) -> rusqlite::Result<Profile> {
    Ok(Profile {
        profile_id: r.get::<_, Word<_>>(0)?.0,
        name: ShortName(r.get(1)?),
        skin_shift: r.get(2)?,
        imported_at: text(r.get(3)?),
    })
}

/// La table de couleurs citée par la recette existe.
pub fn known(db: &Connection, a: &Adjustments) -> Result<()> {
    let Some(used) = &a.lut else { return Ok(()) };
    listed(db, &word(&used.profile_id))
}

fn listed(db: &Connection, id: &str) -> Result<()> {
    let sql = format!("SELECT 1 FROM profiles WHERE id = ?1 AND {CUBE}");
    if db.prepare(&sql)?.exists([id])? {
        Ok(())
    } else {
        Err(Fault::missing("errors.profile_unknown"))
    }
}

/// Range une table lue dans un fichier ou une extension. Vrai : elle n'était pas proposée avant.
pub fn add_table(db: &Connection, name: &str, data: &[u8]) -> Result<(Profile, bool)> {
    if data.len() > MAX_BYTES {
        return Err(Fault::invalid("files.too_large"));
    }
    let refused = Fault::invalid("files.not_a_lut");
    let table = std::str::from_utf8(data).map_err(|_| refused.clone())?;
    let lut = Lut::parse(table).map_err(|_| refused)?;
    let sha = hex(&Sha256::digest(data));
    let known = "SELECT 1 FROM profiles WHERE sha256 = ?1 AND removed_at IS NULL";
    let new = !db.prepare(known)?.exists([&sha])?;
    // La même table, importée deux fois ou retirée puis reprise, reste une seule.
    db.execute(
        "INSERT INTO profiles(id, name, sha256, skin_shift, data, imported_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(sha256) DO UPDATE SET removed_at = NULL, name = ?2",
        rusqlite::params![
            word(&ColorProfileId::random()),
            name,
            sha,
            skin_shift(&lut),
            data,
            now_ms(),
        ],
    )?;
    let sql = format!("{PROFILE} WHERE sha256 = ?1");
    Ok((db.query_row(&sql, [&sha], profile)?, new))
}

/// Retire une table. Zéro : elle est inconnue.
pub fn drop_table(db: &Connection, id: &str) -> Result<usize> {
    let mut used = db.prepare("SELECT 1 FROM revisions WHERE instr(recipe_json, ?1) > 0")?;
    // Une photo déjà retouchée avec elle doit pouvoir être refaite, un style resservir.
    let sql = if used.exists([id])? || crate::presets::uses_table(db, id)? {
        "UPDATE profiles SET removed_at = coalesce(removed_at, ?2) WHERE id = ?1"
    } else {
        "DELETE FROM profiles WHERE id = ?1 AND ?2 > 0"
    };
    Ok(db.execute(sql, (id, now_ms()))?)
}

/// Nom donné à un profil : celui de son fichier.
pub fn title(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let clean: String = stem.chars().filter(|c| !c.is_control()).take(120).collect();
    match clean.trim() {
        "" => "LUT".into(),
        s => s.to_owned(),
    }
}

impl Inner {
    pub fn list_profiles(&self) -> Result<ProfileListResponse> {
        let sql = format!("{PROFILE} WHERE removed_at IS NULL AND {CUBE} ORDER BY name LIMIT 500");
        self.db(|db| {
            let mut q = db.prepare(&sql)?;
            let rows = q.query_map([], profile)?;
            Ok(ProfileListResponse {
                items: rows.collect::<rusqlite::Result<_>>()?,
            })
        })
    }

    pub fn import_profiles(&self, r: &ProfileImportRequest) -> Result<ProfileImportResponse> {
        let paths = r.grant_ids.iter().map(|g| self.granted(*g, None));
        let paths = paths.collect::<Result<Vec<_>>>()?;
        let (mut items, mut refused) = (Vec::new(), empty_report());
        for path in paths {
            match self.import_profile(&path) {
                Ok(p) => items.push(p),
                Err(e) => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let key = match e.key {
                        "files.not_a_lut" | "files.too_large" => e.key,
                        _ => "files.unreadable",
                    };
                    reject(&mut refused, &name, key);
                }
            }
        }
        let refused: Vec<JobReportItem> = refused.items;
        Ok(ProfileImportResponse { items, refused })
    }

    fn import_profile(&self, path: &Path) -> Result<Profile> {
        let mut data = Vec::new();
        let limit = MAX_BYTES as u64 + 1;
        File::open(path)?.take(limit).read_to_end(&mut data)?;
        self.transaction(|db| Ok(add_table(db, &title(path), &data)?.0))
    }

    pub fn remove_profile(&self, r: &ProfileRemoveRequest) -> Result<ProfileListResponse> {
        let id = word(&r.profile_id);
        self.db(|db| listed(db, &id))?;
        if self.transaction(|db| drop_table(db, &id))? == 0 {
            return Err(Fault::missing("errors.profile_unknown"));
        }
        self.list_profiles()
    }

    /// Prépare une retouche pour le moteur : table de couleurs et masque sont copiés là où il
    /// peut les lire.
    pub fn prepare(&self, a: &Allowed) -> Result<Look> {
        let table = match &a.adjustments.lut {
            None => None,
            Some(used) => Some(self.table(used.profile_id)?),
        };
        let mask = a.used_mask().map(|m| self.lend_mask(m)).transpose()?;
        Ok(Look {
            development: Development {
                adjustments: a.adjustments.clone(),
                people: a.people.clone(),
                shot_kelvin: a.rules.shot_kelvin,
            },
            mode: a.rules.mode,
            table,
            mask,
        })
    }

    fn table(&self, id: ColorProfileId) -> Result<(String, String)> {
        let unknown = || Fault::missing("errors.profile_unknown");
        let sql = format!("SELECT sha256 FROM profiles WHERE id = ?1 AND {CUBE}");
        let sha: String = self.db(|db| {
            let row = db.query_row(&sql, [word(&id)], |r| r.get(0)).optional()?;
            row.ok_or_else(unknown)
        })?;
        self.place(sha, "cube", None)
    }

    /// Pose un profil là où le moteur peut le lire. Rend son nom et son empreinte. Sans `data`,
    /// il vient du catalogue.
    pub fn place(&self, sha: String, kind: &str, data: Option<&[u8]>) -> Result<(String, String)> {
        let name = format!("luts/{sha}.{kind}");
        let path = self.folders.work.join(&name);
        if !path.is_file() {
            let data = data.map_or_else(|| self.table_data(&sha), |d| Ok(d.to_vec()))?;
            fs::create_dir_all(self.folders.work.join("luts"))?;
            // Un autre travail peut écrire la même : chacun son brouillon, puis le bon nom.
            let draft = path.with_extension(word(&JobId::random()));
            fs::write(&draft, data)?;
            fs::rename(&draft, &path)?;
        }
        Ok((name, sha))
    }

    fn table_data(&self, sha: &str) -> Result<Vec<u8>> {
        let sql = "SELECT data FROM profiles WHERE sha256 = ?1";
        self.db(|db| {
            let row = db.query_row(sql, [sha], |r| r.get(0)).optional()?;
            row.ok_or(Fault::missing("errors.profile_unknown"))
        })
    }

    /// Table lue par le cœur lui-même, depuis le catalogue, pour le contrôle.
    pub fn trusted_table(&self, look: &Look) -> Result<Option<Lut>> {
        let Some((_, sha)) = &look.table else {
            return Ok(None);
        };
        let damaged = || Fault::new(ErrorCode::Internal, "errors.catalog");
        let data = self.table_data(sha)?;
        if hex(&Sha256::digest(&data)) != *sha {
            return Err(damaged());
        }
        let table = std::str::from_utf8(&data).map_err(|_| damaged())?;
        Ok(Some(Lut::parse(table)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_neutral_table_leaves_skin_alone() {
        let corner = |i: u32| format!("{} {} {}\n", i & 1, i >> 1 & 1, i >> 2 & 1);
        let table: String = (0..8).map(corner).collect();
        let lut = Lut::parse(&format!("LUT_3D_SIZE 2\n{table}")).unwrap();
        assert!(skin_shift(&lut) < 0.02);
        let grey: String = (0..8).map(|_| "0.5 0.5 0.5\n").collect();
        let lut = Lut::parse(&format!("LUT_3D_SIZE 2\n{grey}")).unwrap();
        assert!(skin_shift(&lut) > 15.0);
    }
}
