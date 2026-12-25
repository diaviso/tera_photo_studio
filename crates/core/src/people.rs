//! Personnes trouvées sur une photo : état de couverture, détecteur, masque de protection.
//!
//! Le masque est un fichier privé, gardé tel que le détecteur l'a rendu, nommé d'après son
//! empreinte et vérifié avant de servir. Absent, abîmé, vide ou d'une autre forme que la
//! photo, il ne sert plus : toute la photo redevient protégée (ADR-12). Il se recalcule, et
//! n'est donc pas dans les sauvegardes.
//!
//! Ce fichier ne dit jamais lui-même qu'il suffit : seul le cœur en décide, d'après la
//! couverture, au moment de servir.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use tp_image_core::develop::uniform;
use tp_image_core::mask::{Shade, widened};
use tp_image_core::raster::hex;
use tp_image_core::shield::Shield;
use tp_protocol::adjustments::Adjustments;
use tp_protocol::common::*;
use tp_protocol::identity::ProtectedZone;

use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::mode::strength;
use crate::policy::{Rules, softened};
use crate::recipe::recipe_of;
use crate::time::now_ms;
use crate::{Core, Inner, lock};

/// Ce qu'un détecteur a trouvé sur une photo.
pub struct People {
    /// `RELIABLE`, `NONE_FOUND` ou `UNCERTAIN` : seul l'utilisateur confirme.
    pub state: CoverageState,
    /// Nom et version du détecteur.
    pub detector: Slug,
    pub mask: Option<Shield>,
}

/// Plus grand fichier de masque : une carte de 1024 sur 1024 sans rien qui se répète, et de
/// la marge.
const MAX_MASK: u64 = 2 << 20;

/// Retouche permise d'une photo.
#[derive(Clone)]
pub struct Allowed {
    pub rules: Rules,
    pub adjustments: Adjustments,
    /// Ce que les personnes reçoivent à la place, quand c'est plus doux.
    pub people: Option<Adjustments>,
    /// Masque qui les délimite : présent si et seulement si elles seules sont protégées.
    pub mask: Option<Arc<Mask>>,
}

impl Allowed {
    /// Masque dont le calcul a besoin. S'il manquait à une recette qui en demande un, le
    /// moteur et le contrôle la refuseraient : rien ne se calcule sans protection.
    pub fn used_mask(&self) -> Option<&Arc<Mask>> {
        self.people.as_ref().and(self.mask.as_ref())
    }

    /// Une partie de la retouche change d'un endroit à l'autre de la photo.
    pub fn is_local(&self) -> bool {
        uniform(&self.adjustments) != self.adjustments
    }
}

/// Masque vérifié, prêt à servir : ses zones suffisent, le reste de la photo est libre.
pub struct Mask {
    /// Empreinte du fichier rangé au catalogue.
    pub stored: String,
    /// Copie prêtée au moteur, et son empreinte. Ses zones débordent un peu, pour qu'un
    /// agrandissement ne mêle rien du décor à une personne.
    lent: Vec<u8>,
    sha256: String,
    pub shade: Arc<Shade>,
    photo: PixelSize,
}

/// Une seule cellule entièrement protégée suffit. Sans aucune, la carte ne garde personne.
fn protects(shield: &Shield) -> bool {
    shield.cells().contains(&Shield::FULL)
}

/// Dernier masque vérifié : la même photo est demandée sans cesse pendant une retouche.
#[derive(Default)]
pub struct Masks(Mutex<Option<Arc<Mask>>>);

fn file(folder: &Path, sha256: &str) -> PathBuf {
    folder.join(format!("{sha256}.mask"))
}

impl Masks {
    fn load(&self, folder: &Path, sha256: &str, photo: PixelSize) -> Option<Arc<Mask>> {
        let same = |m: &&Arc<Mask>| m.stored == sha256 && m.photo == photo;
        if let Some(m) = lock(&self.0).as_ref().filter(same) {
            return Some(Arc::clone(m));
        }
        let mut bytes = Vec::new();
        let opened = File::open(file(folder, sha256)).ok()?;
        opened.take(MAX_MASK + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 > MAX_MASK || hex(&Sha256::digest(&bytes)) != sha256 {
            return None;
        }
        let fits = |s: &Shield| s.fits(photo.width, photo.height) && protects(s);
        let shield = Shield::decode(&bytes).ok().filter(fits)?;
        let shield = widened(&shield, photo.width, photo.height)
            .ok()?
            .completed();
        let lent = shield.encode();
        let mask = Arc::new(Mask {
            stored: sha256.to_owned(),
            sha256: hex(&Sha256::digest(&lent)),
            lent,
            shade: Arc::new(Shade::guard(&shield)),
            photo,
        });
        *lock(&self.0) = Some(Arc::clone(&mask));
        Some(mask)
    }

    fn forget(&self, sha256: &str) {
        lock(&self.0).take_if(|m| m.stored == sha256);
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
        let folder = &self.folders.masks;
        let mask = sha256.and_then(|sha256| self.masks.load(folder, &sha256, rules.size));
        rules.mask = mask.is_some();
        Ok((
            rules,
            mask.filter(|_| rules.zone() == ProtectedZone::People),
        ))
    }

    pub fn rules(&self, db: &Connection, asset: AssetId) -> Result<Rules> {
        Ok(self.subject(db, asset, None)?.0)
    }

    /// Retouche demandée, ramenée à ce qui est permis aujourd'hui.
    pub fn draft(&self, db: &Connection, asset: AssetId, asked: &Adjustments) -> Result<Allowed> {
        let (rules, mask) = self.subject(db, asset, None)?;
        let checked = rules.check(asked)?;
        Ok(Allowed {
            rules,
            adjustments: checked.adjustments,
            people: checked.people,
            mask,
        })
    }

    /// Retouche d'une étape, telle qu'elle a été enregistrée. Faux : elle dépasse les bornes
    /// d'aujourd'hui, et ne peut plus que se regarder.
    pub fn step(
        &self,
        db: &Connection,
        asset: AssetId,
        revision: RevisionId,
    ) -> Result<(Allowed, bool)> {
        let (rules, mask) = self.subject(db, asset, Some(revision))?;
        let adjustments = recipe_of(db, asset, revision)?;
        let checked = rules.check(&adjustments)?;
        let within = checked.changes.is_empty();
        let people = checked.people.filter(|_| within);
        let allowed = Allowed {
            rules,
            people: people.map(|held| softened(&adjustments, held)),
            adjustments,
            mask,
        };
        Ok((allowed, within))
    }

    /// Retouche d'une étape, si le mode et les bornes d'aujourd'hui la permettent encore.
    pub fn permitted(
        &self,
        db: &Connection,
        asset: AssetId,
        revision: RevisionId,
    ) -> Result<Allowed> {
        let (allowed, within) = self.step(db, asset, revision)?;
        let now = self.rules(db, asset)?.mode;
        let refused = |key| Err(Fault::new(ErrorCode::GuardRejected, key));
        if strength(allowed.rules.mode) < strength(now) {
            return refused("errors.weaker_mode");
        }
        if !within {
            return refused("errors.outside_limits");
        }
        Ok(allowed)
    }

    /// Copie du masque là où le moteur peut la lire, et son empreinte. Le contrôle, lui, ne se
    /// sert que de l'exemplaire vérifié ici.
    pub fn lend_mask(&self, mask: &Mask) -> Result<(String, String)> {
        let PixelSize { width, height } = mask.photo;
        let name = format!("masks/{}-{width}x{height}.mask", mask.stored);
        let path = self.folders.work.join(&name);
        if !path.is_file() {
            publish(&path, &mask.lent)?;
        }
        Ok((name, mask.sha256.clone()))
    }

    fn store_people(&self, asset: AssetId, found: &People) -> Result<()> {
        let refused = || Fault::invalid("errors.invalid_request");
        let size = self.asset_size(asset)?.0;
        let wrong = |m: &Shield| !m.fits(size.width, size.height);
        let empty = !found.mask.as_ref().is_some_and(protects);
        if found.state == CoverageState::Confirmed
            || found.mask.as_ref().is_some_and(wrong)
            || (found.state == CoverageState::Reliable && empty)
        {
            return Err(refused());
        }
        // Gardé tel quel : le cœur, pas ce fichier, dit si les zones suffisent.
        let bytes = found.mask.as_ref().map(Shield::encode);
        let sha256 = bytes.as_ref().map(|b| hex(&Sha256::digest(b)));
        let (before, edited) = self.transaction(|db| {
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
            }
            // Avec un autre masque ou un autre état, la même recette rend une autre image.
            let sql = "UPDATE assets SET thumb_hash = '' WHERE id = ?1 AND edited = 1";
            let edited = db.execute(sql, [&id])? > 0;
            self.tighten(db, asset)?;
            Ok((before, edited))
        })?;
        if before != sha256 {
            self.forget_masks(before.into_iter().collect())?;
        }
        if edited {
            self.redraw_thumbs();
        }
        self.touch();
        Ok(())
    }

    /// Efface ces masques et leurs copies, sauf ceux qui servent encore à une photo.
    pub fn forget_masks(&self, hashes: Vec<String>) -> Result<()> {
        let sql = "SELECT 1 FROM people WHERE mask_sha256 = ?1";
        self.db(|db| {
            for sha256 in hashes {
                if db.prepare_cached(sql)?.exists([&sha256])? {
                    continue;
                }
                self.masks.forget(&sha256);
                let _ = fs::remove_file(file(&self.folders.masks, &sha256));
                let copies = fs::read_dir(self.folders.work.join("masks"));
                for f in copies.into_iter().flatten().flatten() {
                    if f.file_name().to_string_lossy().starts_with(&sha256) {
                        let _ = fs::remove_file(f.path());
                    }
                }
            }
            Ok(())
        })
    }

    /// Au démarrage : efface les masques qu'une coupure a laissés sans photo, et oublie une
    /// détection dont le masque a disparu, après la reprise d'une sauvegarde : elle est à
    /// refaire.
    pub fn sweep_masks(&self) -> Result<()> {
        let _ = fs::remove_dir_all(self.folders.work.join("masks"));
        let sql = "SELECT DISTINCT mask_sha256 FROM people WHERE mask_sha256 IS NOT NULL";
        self.transaction(|db| {
            let mut q = db.prepare(sql)?;
            let cited = q.query_map([], |r| r.get(0))?;
            let mut cited: HashSet<String> = cited.collect::<rusqlite::Result<_>>()?;
            for f in fs::read_dir(&self.folders.masks)?.flatten() {
                let name = f.file_name().to_string_lossy().into_owned();
                // Un brouillon interrompu n'a pas ce nom : il s'efface aussi.
                let used = name.strip_suffix(".mask").is_some_and(|n| cited.remove(n));
                if !used {
                    let _ = fs::remove_file(f.path());
                }
            }
            for lost in cited {
                db.execute("DELETE FROM people WHERE mask_sha256 = ?1", [lost])?;
            }
            Ok(())
        })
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
