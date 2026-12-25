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
use tp_image_core::geometry::Geometry;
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
    /// Pourquoi la photo est incertaine, en clés de texte.
    pub reasons: Vec<&'static str>,
    /// Nom et version du détecteur.
    pub detector: Slug,
    pub mask: Option<Shield>,
}

impl People {
    /// La photo n'a pas pu être regardée : elle reste entièrement protégée.
    pub fn unseen() -> Self {
        Self {
            state: CoverageState::Uncertain,
            reasons: vec!["coverage.search_failed"],
            detector: Slug(tp_people::VERSION.into()),
            mask: None,
        }
    }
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
    /// Zones telles que trouvées ou montrées, sans débord.
    seen: Shield,
    photo: PixelSize,
}

/// Règles d'une photo, et son masque.
pub type Known = (Rules, Option<Arc<Mask>>);

impl Mask {
    /// Zones prêtées au moteur, débord compris : le contrôle se sert des mêmes.
    pub fn guarded(&self) -> Option<Shield> {
        Shield::decode(&self.lent).ok()
    }

    /// Une cellule entièrement protégée se trouve à cet endroit de la photo.
    fn holds(&self, [x, y]: [f64; 2]) -> bool {
        let (width, height) = self.seen.size();
        let at = |v: f64, photo: u32, cells: u32| {
            let cell = (v / f64::from(photo) * f64::from(cells)).floor();
            (cell >= 0.0 && cell < f64::from(cells)).then_some(cell as usize)
        };
        let (Some(i), Some(j)) = (
            at(x, self.photo.width, width),
            at(y, self.photo.height, height),
        ) else {
            return false;
        };
        self.seen.cells()[j * width as usize + i] == Shield::FULL
    }

    /// Un bord du cadre passe au travers d'une zone : elle continue des deux côtés.
    pub fn is_cut_by(&self, cut: &Geometry) -> bool {
        if !cut.warps() && cut.crop() == [0.0, 0.0, 1.0, 1.0] {
            return false;
        }
        let PixelSize { width, height } = cut.size();
        let (w, h) = (f64::from(width), f64::from(height));
        // Deux cellules de chaque côté : le débord d'une tête entière peut être rogné.
        let step = f64::from(self.photo.width.max(self.photo.height)) / f64::from(Shield::EDGE);
        let near = 2.0 * step;
        let across = |inner: [f64; 2], outer: [f64; 2]| {
            self.holds(cut.source(inner[0], inner[1])) && self.holds(cut.source(outer[0], outer[1]))
        };
        let along = |long: f64| (0..=(long / step) as u32).map(move |i| f64::from(i) * step);
        along(w).any(|x| across([x, near], [x, -near]) || across([x, h - near], [x, h + near]))
            || along(h)
                .any(|y| across([near, y], [-near, y]) || across([w - near, y], [w + near, y]))
    }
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

/// Masque rangé au catalogue, tel que gardé. Rien s'il est absent, abîmé, vide ou d'une autre
/// forme que la photo.
fn read(folder: &Path, sha256: &str, photo: PixelSize) -> Option<Shield> {
    let mut bytes = Vec::new();
    let opened = File::open(file(folder, sha256)).ok()?;
    opened.take(MAX_MASK + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_MASK || hex(&Sha256::digest(&bytes)) != sha256 {
        return None;
    }
    let fits = |s: &Shield| s.fits(photo.width, photo.height) && protects(s);
    Shield::decode(&bytes).ok().filter(fits)
}

impl Masks {
    fn load(&self, folder: &Path, sha256: &str, photo: PixelSize) -> Option<Arc<Mask>> {
        let same = |m: &&Arc<Mask>| m.stored == sha256 && m.photo == photo;
        if let Some(m) = lock(&self.0).as_ref().filter(same) {
            return Some(Arc::clone(m));
        }
        let seen = read(folder, sha256, photo)?;
        let shield = widened(&seen, photo.width, photo.height).ok()?.completed();
        let lent = shield.encode();
        let mask = Arc::new(Mask {
            stored: sha256.to_owned(),
            sha256: hex(&Sha256::digest(&lent)),
            lent,
            shade: Arc::new(Shade::guard(&shield)),
            seen,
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

/// Le masque confirmé par l'utilisateur passe avant celui de l'application.
const SUBJECT: &str = "SELECT a.width, a.height, a.shot_kelvin, r.policy_mode,
      coalesce(c.state, p.state), c.nobody, iif(c.nobody = 0, c.mask_sha256, p.mask_sha256)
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
    ) -> Result<Known> {
        let (rules, mask) = self.known(db, asset, revision)?;
        Ok((
            rules,
            mask.filter(|_| rules.zone() == ProtectedZone::People),
        ))
    }

    /// Comme `subject`, avec les zones où quelqu'un a été vu, même si elles ne suffisent pas.
    pub fn known(
        &self,
        db: &Connection,
        asset: AssetId,
        revision: Option<RevisionId>,
    ) -> Result<Known> {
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
        Ok((rules, mask.filter(|_| !rules.nobody)))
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

    /// Masque rangé au catalogue, tel que gardé.
    pub fn stored_mask(&self, sha256: &str, photo: PixelSize) -> Option<Shield> {
        read(&self.folders.masks, sha256, photo)
    }

    /// Range un masque et rend son empreinte. À appeler pendant que le catalogue est tenu :
    /// personne ne l'effacera avant qu'une photo le cite.
    pub fn write_mask(&self, mask: &Shield) -> Result<String> {
        let bytes = mask.encode();
        let sha256 = hex(&Sha256::digest(&bytes));
        publish(&file(&self.folders.masks, &sha256), &bytes)?;
        Ok(sha256)
    }

    pub fn store_people(&self, asset: AssetId, found: &People) -> Result<()> {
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
        let (before, edited) = self.transaction(|db| {
            // Gardé tel quel : le cœur, pas ce fichier, dit si les zones suffisent.
            let mask = found.mask.as_ref().filter(|m| protects(m));
            let sha256 = mask.map(|m| self.write_mask(m)).transpose()?;
            let id = word(&asset);
            let before = cited(db, &id)?;
            db.execute(
                "INSERT INTO people(asset_id, state, reasons, detector, mask_sha256, found_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(asset_id) DO UPDATE SET state = ?2, reasons = ?3, detector = ?4,
                   mask_sha256 = ?5, found_at = ?6",
                (
                    &id,
                    word(&found.state),
                    serde_json::to_string(&found.reasons)?,
                    &found.detector.0,
                    &sha256,
                    now_ms(),
                ),
            )?;
            self.renew_zones(db, asset, size)?;
            // Avec un autre masque ou un autre état, la même recette rend une autre image.
            let sql = "UPDATE assets SET thumb_hash = '' WHERE id = ?1 AND edited = 1";
            let edited = db.execute(sql, [&id])? > 0;
            self.tighten(db, asset)?;
            Ok((before, edited))
        })?;
        self.forget_masks(before)?;
        if edited {
            self.redraw_thumbs();
        }
        Ok(())
    }

    /// Efface ces masques et leurs copies, sauf ceux qui servent encore à une photo.
    pub fn forget_masks(&self, hashes: Vec<String>) -> Result<()> {
        let sql = "SELECT 1 FROM people WHERE mask_sha256 = ?1
                   UNION ALL SELECT 1 FROM coverage WHERE mask_sha256 = ?1";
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
        let sql = "SELECT mask_sha256 FROM people WHERE mask_sha256 IS NOT NULL
                   UNION SELECT mask_sha256 FROM coverage WHERE mask_sha256 IS NOT NULL";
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
                // La photo sera regardée de nouveau ; les zones ajoutées à la main sont dans
                // le catalogue et reviendront avec elle.
                db.execute(
                    "DELETE FROM people WHERE mask_sha256 = ?1 OR asset_id IN
                       (SELECT asset_id FROM coverage WHERE mask_sha256 = ?1)",
                    [lost],
                )?;
            }
            Ok(())
        })
    }
}

/// Masques que cette photo utilise.
fn cited(db: &Connection, asset: &str) -> Result<Vec<String>> {
    let sql = "SELECT mask_sha256 FROM people WHERE asset_id = ?1 AND mask_sha256 IS NOT NULL
               UNION SELECT mask_sha256 FROM coverage
               WHERE asset_id = ?1 AND mask_sha256 IS NOT NULL";
    let mut q = db.prepare_cached(sql)?;
    let rows = q.query_map([asset], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

impl Core {
    /// Range ce qu'un détecteur a trouvé, et ramène la retouche aux bornes qui en découlent.
    pub fn store_people(&self, asset: AssetId, found: &People) -> std::result::Result<(), String> {
        let stored = self.inner.store_people(asset, found);
        stored.map_err(|e| e.key.to_owned())?;
        self.inner.touch();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use tp_protocol::adjustments::{CropRect, Degrees};

    use super::*;

    /// Photo de 4000 sur 3000, avec une tête au milieu : de 40 à 60 % en largeur comme en hauteur.
    fn mask() -> Mask {
        let photo = PixelSize {
            width: 4000,
            height: 3000,
        };
        let (w, h) = Shield::size_for(photo.width, photo.height).unwrap();
        let inside = |v: u32, n: u32| (v * 10 >= n * 4) && (v * 10 < n * 6);
        let cells = (0..w * h).map(|i| {
            let held = inside(i % w, w) && inside(i / w, h);
            if held { Shield::FULL } else { 0 }
        });
        let seen = Shield::new(w, h, cells.collect()).unwrap();
        Mask {
            stored: String::new(),
            lent: Vec::new(),
            sha256: String::new(),
            shade: Arc::new(Shade::guard(&seen)),
            seen,
            photo,
        }
    }

    fn cut(change: impl FnOnce(&mut Adjustments)) -> bool {
        let mut a = Adjustments::default();
        change(&mut a);
        mask().is_cut_by(&Geometry::fitted(&a, 4000, 3000))
    }

    fn frame(x: f64, y: f64, width: f64, height: f64) -> Option<CropRect> {
        let [x, y, width, height] = [x, y, width, height].map(Unit);
        Some(CropRect {
            x,
            y,
            width,
            height,
        })
    }

    #[test]
    fn a_frame_through_a_head_is_noticed_on_every_side() {
        for (x, y, w, h) in [
            (0.5, 0.0, 0.5, 1.0),
            (0.0, 0.0, 0.5, 1.0),
            (0.0, 0.5, 1.0, 0.5),
            (0.0, 0.0, 1.0, 0.5),
            // Tout entier dans la tête.
            (0.45, 0.45, 0.05, 0.05),
        ] {
            assert!(cut(|a| a.crop = frame(x, y, w, h)), "{x} {y} {w} {h}");
        }
        // Tournée d'un quart de tour, la même tête est toujours au milieu.
        assert!(cut(|a| {
            a.rotation_deg = Some(Degrees(90.0));
            a.crop = frame(0.0, 0.0, 0.5, 1.0);
        }));
    }

    #[test]
    fn a_frame_around_or_away_from_a_head_is_not() {
        assert!(!cut(|_| {}));
        assert!(!cut(|a| a.rotation_deg = Some(Degrees(180.0))));
        // Redressée, la photo perd ses bords, pas son milieu.
        assert!(!cut(|a| a.rotation_deg = Some(Degrees(5.0))));
        assert!(!cut(|a| a.crop = frame(0.3, 0.3, 0.4, 0.4)));
        assert!(!cut(|a| a.crop = frame(0.0, 0.0, 0.3, 0.3)));
    }
}
