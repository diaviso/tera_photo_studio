//! Ce que l'on sait des personnes d'une photo (ADR-12) : ce que l'application a vu, et ce que
//! l'utilisateur en dit, qui l'emporte.

use rusqlite::{Connection, OptionalExtension};
use tp_image_core::shield::Shield;
use tp_people::cover::Ellipse;
use tp_protocol::ai_worker::MIN_MARGIN;
use tp_protocol::commands::CoverageItem;
use tp_protocol::common::*;
use tp_protocol::recipe::*;

use crate::db::{Word, list, word};
use crate::fault::{Fault, Result};
use crate::mode::Question;
use crate::time::{now_ms, text};
use crate::{Inner, library};

/// Grand côté de la carte montrée à l'écran, en cellules.
const SHOWN: u32 = 512;

/// Avis de l'utilisateur sur les zones d'une photo.
struct Confirmed {
    mask: Option<String>,
    added: Vec<HeadZone>,
}

fn confirmed(db: &Connection, asset: AssetId) -> Result<Option<Confirmed>> {
    let sql = "SELECT mask_sha256, added FROM coverage WHERE asset_id = ?1 AND nobody = 0";
    let row = db.query_row(sql, [word(&asset)], |r| {
        let added: Option<String> = r.get(1)?;
        Ok(Confirmed {
            mask: r.get(0)?,
            added: added
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default(),
        })
    });
    Ok(row.optional()?)
}

/// Empreinte du masque que l'application a trouvé.
fn seen(db: &Connection, asset: AssetId) -> Result<Option<String>> {
    let sql = "SELECT mask_sha256 FROM people WHERE asset_id = ?1";
    let row = db.query_row(sql, [word(&asset)], |r| r.get(0));
    Ok(row.optional()?.flatten())
}

/// Zones de l'application, plus celles de l'utilisateur. Rien si personne n'y est.
fn joined(
    found: Option<Shield>,
    photo: PixelSize,
    added: &[HeadZone],
    before: Option<Shield>,
) -> Result<Option<Shield>> {
    if found.is_none() && added.is_empty() && before.is_none() {
        return Ok(None);
    }
    // Toutes les cartes d'une photo prennent la forme de la première.
    let shape = found.as_ref().or(before.as_ref()).map(Shield::size);
    let shape = shape.or(Shield::size_for(photo.width, photo.height));
    let (width, height) = shape.ok_or(Fault::invalid("errors.invalid_request"))?;
    let cells = vec![0; width as usize * height as usize];
    let mut all = Shield::new(width, height, cells)?;
    for part in [found, before].into_iter().flatten() {
        // Une carte d'une autre forme ne se superpose pas : mieux vaut tout protéger.
        all.join(&part)?;
    }
    let added: Vec<Ellipse> = added
        .iter()
        .map(|z| Ellipse {
            center: [z.x, z.y],
            radius: [z.half_width, z.half_height],
            angle: 0.0,
        })
        .collect();
    let all = tp_people::confirmed(&all, (width, height), &added, MIN_MARGIN)?;
    Ok(all.cells().contains(&Shield::FULL).then_some(all))
}

pub fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let at = |i: usize| u32::from(three.get(i).copied().unwrap_or(0));
        let all = at(0) << 16 | at(1) << 8 | at(2);
        for i in 0..4 {
            let letter = LETTERS[(all >> (18 - 6 * i)) as usize & 63];
            out.push(if i <= three.len() { letter.into() } else { '=' });
        }
    }
    out
}

/// Carte réduite pour l'écran. Une cellule montre la plus forte de celles qu'elle remplace.
fn smaller(shield: &Shield) -> (u32, u32, Vec<u8>) {
    let (w, h) = shield.size();
    let step = w.max(h).div_ceil(SHOWN);
    let (width, height) = (w.div_ceil(step), h.div_ceil(step));
    let mut cells = vec![0u8; width as usize * height as usize];
    for (i, v) in shield.cells().iter().enumerate() {
        let (x, y) = (i as u32 % w / step, i as u32 / w / step);
        let to = &mut cells[(y * width + x) as usize];
        *to = (*to).max(*v);
    }
    (width, height, cells)
}

fn shown(shield: &Shield) -> ZoneMap {
    let (width, height, cells) = smaller(shield);
    ZoneMap {
        width,
        height,
        cells: base64(&cells),
    }
}

/// Ce qu'une réponse a changé.
#[derive(Default)]
struct Answered {
    count: u32,
    /// Photos dont la retouche a été ramenée aux bornes.
    limited: u32,
    /// Ce qui a changé sur la dernière d'entre elles.
    changes: Vec<RecipeChange>,
    /// Masques qui ne servent peut-être plus.
    old: Vec<String>,
}

impl Inner {
    pub fn coverage(&self, ids: &[AssetId]) -> Result<Vec<CoverageItem>> {
        let sql = "SELECT a.id, coalesce(c.state, p.state), c.confirmed_at, p.reasons
                   FROM assets a LEFT JOIN coverage c ON c.asset_id = a.id
                   LEFT JOIN people p ON p.asset_id = a.id
                   WHERE a.id IN (SELECT value FROM json_each(?1))";
        self.db(|db| {
            library::known(db, ids)?;
            let mut q = db.prepare(sql)?;
            let rows = q.query_map([list(ids)], |r| {
                let state = r.get::<_, Option<Word<_>>>(1)?;
                let state = state.map_or(CoverageState::Uncertain, |w| w.0);
                let reasons: Option<String> = r.get(3)?;
                let doubt = state == CoverageState::Uncertain;
                Ok(CoverageItem {
                    asset_id: r.get::<_, Word<_>>(0)?.0,
                    state,
                    confirmed_at: r.get::<_, Option<i64>>(2)?.map(text),
                    searched: reasons.is_some(),
                    reason_keys: reasons
                        .filter(|_| doubt)
                        .and_then(|t| serde_json::from_str(&t).ok())
                        .unwrap_or_default(),
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// Zones à montrer sur la photo : ce que l'utilisateur a dit, « personne » compris, sinon
    /// ce que l'application a trouvé.
    pub fn coverage_zones(&self, asset: AssetId) -> Result<CoverageZonesResponse> {
        let photo = self.asset_size(asset)?.0;
        let (nobody, answer, found) = self.db(|db| {
            let sql = "SELECT EXISTS (SELECT 1 FROM coverage WHERE asset_id = ?1 AND nobody = 1)";
            let nobody: bool = db.query_row(sql, [word(&asset)], |r| r.get(0))?;
            Ok((nobody, confirmed(db, asset)?, seen(db, asset)?))
        })?;
        if nobody {
            return Ok(CoverageZonesResponse {
                map: None,
                added: Vec::new(),
            });
        }
        let mask = answer.as_ref().map_or(found, |a| a.mask.clone());
        let shield = mask.and_then(|sha256| self.stored_mask(&sha256, photo));
        Ok(CoverageZonesResponse {
            map: shield.as_ref().map(shown),
            added: answer.map(|a| a.added).unwrap_or_default(),
        })
    }

    /// Un nouveau regard sur la photo : les zones confirmées restent, et celles qu'il ajoute
    /// les rejoignent. Jamais moins protégé qu'avant.
    pub fn renew_zones(&self, db: &Connection, asset: AssetId, photo: PixelSize) -> Result<()> {
        let Some(answer) = confirmed(db, asset)? else {
            return Ok(());
        };
        let load = |sha256: Option<String>| sha256.and_then(|s| self.stored_mask(&s, photo));
        let (found, before) = (load(seen(db, asset)?), load(answer.mask));
        let mask = joined(found, photo, &answer.added, before).unwrap_or(None);
        let sha256 = mask.map(|m| self.write_mask(&m)).transpose()?;
        let sql = "UPDATE coverage SET mask_sha256 = ?2 WHERE asset_id = ?1";
        db.execute(sql, (word(&asset), sha256))?;
        Ok(())
    }

    /// L'utilisateur dit s'il y a des personnes, et si les zones les couvrent toutes. Se
    /// dédire ramène la retouche aux bornes.
    ///
    /// En groupe, une photo où l'application a vu quelqu'un ne devient pas « sans personne » :
    /// cela se dit photo par photo, dans une boîte de Windows.
    pub fn confirm_coverage(&self, r: &CoverageConfirmRequest) -> Result<CoverageConfirmResponse> {
        let alone = r.asset_ids.len() == 1;
        self.db(|db| library::known(db, &r.asset_ids))?;
        let mut kept = r.asset_ids.clone();
        if r.answer == CoverageAnswer::Nobody {
            let someone = self.db(|db| {
                let sql = "SELECT a.id, a.name FROM assets a JOIN people p ON p.asset_id = a.id
                           WHERE p.mask_sha256 IS NOT NULL
                           AND a.id IN (SELECT value FROM json_each(?1))
                           AND NOT EXISTS (SELECT 1 FROM coverage c
                             WHERE c.asset_id = a.id AND c.nobody = 1)";
                let mut q = db.prepare(sql)?;
                let rows = q.query_map([list(&r.asset_ids)], |r| {
                    Ok((r.get::<_, Word<AssetId>>(0)?.0, r.get::<_, String>(1)?))
                })?;
                Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
            })?;
            let agreed = match someone.first() {
                Some((_, photo)) if alone => self.ask(&Question::NobodyThere { photo })?,
                _ => false,
            };
            if !agreed {
                kept.retain(|id| !someone.iter().any(|(s, _)| s == id));
            }
        }
        let done = self.transaction(|db| self.record_answer(db, &kept, r.answer, &r.added))?;
        self.forget_masks(done.old)?;
        if done.count > 0 {
            self.redraw_thumbs();
            self.touch();
        }
        let first = &r.asset_ids[..r.asset_ids.len().min(200)];
        Ok(CoverageConfirmResponse {
            items: self.coverage(first)?,
            count: done.count,
            skipped: r.asset_ids.len() as u32 - done.count,
            limited: done.limited,
            // Plusieurs photos : la liste d'une seule d'entre elles tromperait.
            changes: if alone { done.changes } else { Vec::new() },
        })
    }

    fn record_answer(
        &self,
        db: &Connection,
        ids: &[AssetId],
        answer: CoverageAnswer,
        added: &[HeadZone],
    ) -> Result<Answered> {
        let mut done = Answered::default();
        for asset in ids {
            let id = word(asset);
            let before = confirmed(db, *asset)?.and_then(|c| c.mask);
            match answer {
                CoverageAnswer::Nobody => {
                    db.execute(
                        "INSERT INTO coverage(asset_id, state, nobody, confirmed_at)
                         VALUES (?1, ?2, 1, ?3)
                         ON CONFLICT(asset_id) DO UPDATE SET state = ?2, nobody = 1,
                           mask_sha256 = NULL, added = NULL, confirmed_at = ?3 WHERE nobody = 0",
                        (&id, word(&CoverageState::Confirmed), now_ms()),
                    )?;
                }
                CoverageAnswer::Zones => {
                    let photo = crate::store::asset_size(db, *asset)?.0;
                    let found = seen(db, *asset)?.and_then(|s| self.stored_mask(&s, photo));
                    let Some(mask) = joined(found, photo, added, None)? else {
                        if ids.len() == 1 {
                            return Err(Fault::invalid("errors.no_zone"));
                        }
                        continue;
                    };
                    db.execute(
                        "INSERT INTO coverage(asset_id, state, nobody, confirmed_at, mask_sha256,
                           added) VALUES (?1, ?2, 0, ?3, ?4, ?5)
                         ON CONFLICT(asset_id) DO UPDATE SET state = ?2, nobody = 0,
                           confirmed_at = ?3, mask_sha256 = ?4, added = ?5",
                        (
                            &id,
                            word(&CoverageState::Confirmed),
                            now_ms(),
                            self.write_mask(&mask)?,
                            serde_json::to_string(added)?,
                        ),
                    )?;
                }
                CoverageAnswer::Forget => {
                    db.execute("DELETE FROM coverage WHERE asset_id = ?1", [&id])?;
                }
            }
            done.count += 1;
            done.old.extend(before);
            // Avec un autre masque ou un autre état, la même recette rend une autre image.
            let sql = "UPDATE assets SET thumb_hash = '' WHERE id = ?1 AND edited = 1";
            if db.execute(sql, [&id])? > 0 {
                done.changes = self.tighten(db, *asset)?;
                done.limited += u32::from(!done.changes.is_empty());
            }
        }
        Ok(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_travels_as_text_and_shrinks_without_losing_a_zone() {
        for (bytes, text) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foobar", "Zm9vYmFy"),
            (&[0xff, 0xef, 0xbe], "/+++"),
        ] {
            assert_eq!(base64(bytes), text);
        }
        let mut cells = vec![0u8; 1024 * 683];
        (cells[1024 * 682 + 1023], cells[3]) = (200, 9);
        let (width, height, cells) = smaller(&Shield::new(1024, 683, cells).unwrap());
        assert_eq!((width, height, cells.len()), (512, 342, 512 * 342));
        assert_eq!((cells.last(), cells[1]), (Some(&200), 9));
        assert_eq!(cells.iter().filter(|c| **c > 0).count(), 2);
    }

    #[test]
    fn zones_only_grow() {
        let photo = PixelSize {
            width: 3000,
            height: 2000,
        };
        assert!(joined(None, photo, &[], None).unwrap().is_none());
        let head = |x: f64| HeadZone {
            x,
            y: 0.5,
            half_width: 0.05,
            half_height: 0.08,
        };
        let one = joined(None, photo, &[head(0.2)], None).unwrap().unwrap();
        let two = joined(Some(one.clone()), photo, &[head(0.7)], None).unwrap();
        let two = two.unwrap();
        assert!(one.is_complete() && two.is_complete());
        let covers = |a: &Shield, b: &Shield| a.cells().iter().zip(b.cells()).all(|(a, b)| a >= b);
        assert!(covers(&two, &one) && !covers(&one, &two));
    }
}
