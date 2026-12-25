//! Personnes trouvées sur une photo : état de couverture, détecteur, masque de protection.
//!
//! Le masque est un fichier privé, nommé d'après son empreinte et vérifié avant de servir.
//! Absent, abîmé ou d'une autre forme que la photo, il ne sert plus : toute la photo
//! redevient protégée (ADR-12). Il se recalcule, et n'est donc pas dans les sauvegardes.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use tp_image_core::mask::{Cover, MAX_COVER, Shade};
use tp_image_core::raster::hex;
use tp_protocol::common::*;
use tp_protocol::identity::ProtectedZone;

use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::policy::Rules;
use crate::time::now_ms;
use crate::{Core, Inner, lock};

/// Ce qu'un détecteur a trouvé sur une photo.
pub struct People {
    /// `RELIABLE`, `NONE_FOUND` ou `UNCERTAIN` : seul l'utilisateur confirme.
    pub state: CoverageState,
    /// Nom et version du détecteur.
    pub detector: Slug,
    pub mask: Option<Cover>,
}

/// Masque vérifié, prêt à servir.
pub struct Mask {
    pub sha256: String,
    pub shade: Arc<Shade>,
    cover: Cover,
}

/// Dernier masque vérifié : la même photo est demandée sans cesse pendant une retouche.
#[derive(Default)]
pub struct Masks(Mutex<Option<Arc<Mask>>>);

fn file(folder: &Path, sha256: &str) -> PathBuf {
    folder.join(format!("{sha256}.mask"))
}

impl Masks {
    fn load(&self, folder: &Path, sha256: &str) -> Option<Arc<Mask>> {
        if let Some(m) = lock(&self.0).as_ref().filter(|m| m.sha256 == sha256) {
            return Some(Arc::clone(m));
        }
        let mut bytes = Vec::new();
        let opened = File::open(file(folder, sha256)).ok()?;
        opened.take(MAX_COVER + 1).read_to_end(&mut bytes).ok()?;
        if hex(&Sha256::digest(&bytes)) != sha256 {
            return None;
        }
        let cover = Cover::from_bytes(&bytes).ok()?;
        let mask = Arc::new(Mask {
            sha256: sha256.to_owned(),
            shade: Arc::new(cover.shade()),
            cover,
        });
        *lock(&self.0) = Some(Arc::clone(&mask));
        Some(mask)
    }
}

/// Écrit un fichier sous son nom définitif, d'un seul coup.
fn publish(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let draft = path.with_extension(word(&JobId::random()));
    fs::write(&draft, bytes)?;
    Ok(fs::rename(&draft, path)?)
}

const SUBJECT: &str = "SELECT a.width, a.height, a.shot_kelvin, r.policy_mode,
      coalesce(c.state, p.state), c.nobody, p.mask_sha256
    FROM assets a JOIN revisions r ON r.id = coalesce(?2, a.current_revision_id)
      AND r.asset_id = a.id
    LEFT JOIN coverage c ON c.asset_id = a.id LEFT JOIN people p ON p.asset_id = a.id
    WHERE a.id = ?1";

impl Inner {
    /// Ce que la politique sait de la photo maintenant, et le masque à utiliser. Le mode est
    /// celui de `revision`, ou de la recette courante.
    pub fn subject(
        &self,
        db: &Connection,
        asset: AssetId,
        revision: Option<RevisionId>,
    ) -> Result<(Rules, Option<Arc<Mask>>)> {
        let row = db.query_row(SUBJECT, (word(&asset), revision.map(|r| word(&r))), |r| {
            let rules = Rules {
                mode: r.get::<_, Word<_>>(3)?.0,
                coverage: r
                    .get::<_, Option<Word<_>>>(4)?
                    .map_or(CoverageState::Uncertain, |w| w.0),
                nobody: r.get::<_, Option<bool>>(5)?.unwrap_or(false),
                mask: false,
                shot_kelvin: r.get(2)?,
                size: PixelSize {
                    width: r.get(0)?,
                    height: r.get(1)?,
                },
            };
            Ok((rules, r.get::<_, Option<String>>(6)?))
        });
        let unknown = match revision {
            Some(_) => "errors.revision_unknown",
            None => "errors.photo_unknown",
        };
        let (mut rules, sha256) = row.optional()?.ok_or(Fault::missing(unknown))?;
        let mask = sha256
            .and_then(|sha256| self.masks.load(&self.folders.masks, &sha256))
            .filter(|m| m.cover.fits(rules.size.width, rules.size.height));
        rules.mask = mask.is_some();
        Ok((
            rules,
            mask.filter(|_| rules.zone() == ProtectedZone::People),
        ))
    }

    pub fn rules(&self, db: &Connection, asset: AssetId) -> Result<Rules> {
        Ok(self.subject(db, asset, None)?.0)
    }

    /// Copie du masque là où le moteur peut le lire ; il vérifie son empreinte.
    pub fn lend_mask(&self, mask: &Mask) -> Result<(String, String)> {
        let name = format!("masks/{}.mask", mask.sha256);
        let path = self.folders.work.join(&name);
        if !path.is_file() {
            publish(&path, &mask.cover.to_bytes())?;
        }
        Ok((name, mask.sha256.clone()))
    }

    fn store_people(&self, asset: AssetId, found: &People) -> Result<()> {
        let refused = || Fault::invalid("errors.invalid_request");
        let size = self.asset_size(asset)?.0;
        let wrong = |m: &Cover| !m.fits(size.width, size.height);
        let empty = !found.mask.as_ref().is_some_and(Cover::protects);
        if found.state == CoverageState::Confirmed
            || found.mask.as_ref().is_some_and(wrong)
            || (found.state == CoverageState::Reliable && empty)
        {
            return Err(refused());
        }
        let bytes = found.mask.as_ref().map(Cover::to_bytes);
        let sha256 = bytes.as_ref().map(|b| hex(&Sha256::digest(b)));
        let before = self.transaction(|db| {
            // Écrit pendant que le catalogue est tenu : personne ne l'effacera entre-temps.
            if let (Some(bytes), Some(sha256)) = (&bytes, &sha256) {
                publish(&file(&self.folders.masks, sha256), bytes)?;
            }
            let id = word(&asset);
            let sql = "SELECT mask_sha256 FROM people WHERE asset_id = ?1";
            let before: Option<String> =
                db.query_row(sql, [&id], |r| r.get(0)).optional()?.flatten();
            db.execute(
                "INSERT INTO people(asset_id, state, detector, mask_sha256, found_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(asset_id) DO UPDATE SET state = ?2, detector = ?3, mask_sha256 = ?4,
                   found_at = ?5",
                (
                    &id,
                    word(&found.state),
                    &found.detector.0,
                    &sha256,
                    now_ms(),
                ),
            )?;
            if before != sha256 {
                // Des zones confirmées sur un autre masque sont à confirmer de nouveau.
                db.execute(
                    "DELETE FROM coverage WHERE asset_id = ?1 AND nobody = 0",
                    [&id],
                )?;
                let sql = "UPDATE assets SET thumb_hash = '' WHERE id = ?1 AND edited = 1";
                db.execute(sql, [&id])?;
            }
            self.tighten(db, asset)?;
            Ok(before)
        })?;
        if before != sha256 {
            self.forget_masks(before.into_iter().collect())?;
            self.redraw_thumbs();
        }
        self.touch();
        Ok(())
    }

    /// Efface ces masques, sauf ceux qui servent encore à une photo.
    pub fn forget_masks(&self, hashes: Vec<String>) -> Result<()> {
        let sql = "SELECT 1 FROM people WHERE mask_sha256 = ?1";
        self.db(|db| {
            for sha256 in hashes {
                if !db.prepare_cached(sql)?.exists([&sha256])? {
                    let _ = fs::remove_file(file(&self.folders.masks, &sha256));
                    let _ = fs::remove_file(file(&self.folders.work.join("masks"), &sha256));
                }
            }
            Ok(())
        })
    }

    /// Au démarrage : efface les masques qu'une coupure a laissés sans photo.
    pub fn sweep_masks(&self) -> Result<()> {
        let _ = fs::remove_dir_all(self.folders.work.join("masks"));
        let found = fs::read_dir(&self.folders.masks)?.flatten();
        let names = found.map(|f| f.file_name().to_string_lossy().into_owned());
        // Brouillons compris : leur nom ne cite aucun masque connu.
        let hashes = names.map(|n| n.trim_end_matches(".mask").to_owned());
        self.forget_masks(hashes.collect())
    }
}

impl Core {
    /// Range ce qu'un détecteur a trouvé, et ramène la retouche aux bornes qui en découlent.
    pub fn store_people(&self, asset: AssetId, found: &People) -> std::result::Result<(), String> {
        self.inner
            .store_people(asset, found)
            .map_err(|e| e.key.to_owned())
    }
}
