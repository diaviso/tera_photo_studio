//! Scènes : photos prises à la suite, dans la même lumière. L'accord d'une scène donne à
//! chaque photo la retouche de la référence, corrigée de l'écart mesuré entre les deux.

use std::collections::BTreeMap;

use rusqlite::Connection;
use rusqlite::types::Value;
use tp_image_core::color::decode;
use tp_image_core::white::neutral;
use tp_protocol::adjustments::{Adjustments, ExposureEv, Kelvin, Percent};
use tp_protocol::cohort::*;
use tp_protocol::common::*;
use tp_protocol::library::ChangeReceipt;
use tp_protocol::preset::RecipePart;

use crate::Inner;
use crate::db::{Word, list, word};
use crate::fault::{Fault, Result};
use crate::library::summaries;
use crate::organize::Undo;
use crate::presets::copy;
use crate::suggest::stops;

/// Deux photos qui se suivent d'aussi près sont de la même scène, sauf couleurs opposées.
const CLOSE_MS: i64 = 2 * 60_000;
/// Au-delà, c'est une autre scène.
const FAR_MS: i64 = 10 * 60_000;
/// Écart de couleur admis par zone, sur 255, à lumière égale.
const ALIKE: f64 = 26.0;
const OPPOSITE: f64 = 60.0;
/// Part de l'écart que l'accord corrige : le sujet compte aussi dans une moyenne.
const EXPOSURE_SHARE: f64 = 0.8;
const COLOUR_SHARE: f64 = 0.7;
/// Correction la plus forte : au-delà, les deux scènes n'ont pas la même lumière.
const MOST_EV: f64 = 1.5;
const MOST_SHIFT: f64 = 40.0;

/// Mesures d'une photo, telles qu'il les faut pour la comparer à une autre.
#[derive(Clone)]
pub struct Look {
    brightness: f64,
    zones: [f64; 48],
    sharpness: f64,
    /// Photo nette, ni bouchée ni brûlée.
    sound: bool,
}

struct Photo {
    id: AssetId,
    taken: Option<i64>,
    camera: Option<String>,
    look: Option<Look>,
    /// Scène choisie à la main, et si cette photo en est la référence.
    chosen: Option<(String, bool)>,
}

pub struct Scene {
    id: CohortId,
    manual: bool,
    reference: AssetId,
    members: Vec<AssetId>,
    /// Date de la première photo.
    from: i64,
}

impl Scene {
    /// Empreinte de la composition : elle change dès qu'une photo ou la référence change.
    fn version(&self) -> u32 {
        let mut hash = 0x811c_9dc5u32;
        for id in std::iter::once(&self.reference).chain(&self.members) {
            for b in word(id).bytes() {
                hash = (hash ^ u32::from(b)).wrapping_mul(0x0100_0193);
            }
        }
        hash
    }
}

const LOOK: &str = "d.brightness, d.colours, coalesce(d.sharpness, 0), d.blurry, d.black, d.white";

fn look(r: &rusqlite::Row<'_>, from: usize) -> rusqlite::Result<Option<Look>> {
    let (brightness, text): (Option<f64>, Option<String>) = (r.get(from)?, r.get(from + 1)?);
    let Some((brightness, text)) = brightness.zip(text) else {
        return Ok(None);
    };
    let mut zones = [0.0; 48];
    for (i, z) in zones.iter_mut().enumerate() {
        let pair = text.get(i * 2..i * 2 + 2).unwrap_or("00");
        *z = f64::from(u8::from_str_radix(pair, 16).unwrap_or(0));
    }
    let clipped: f64 = r.get::<_, f64>(from + 4)? + r.get::<_, f64>(from + 5)?;
    Ok(Some(Look {
        brightness,
        zones,
        sharpness: r.get(from + 2)?,
        sound: !r.get::<_, bool>(from + 3)? && clipped < 0.05,
    }))
}

/// Écart moyen de couleur, une fois les deux photos ramenées à la même lumière.
fn apart(a: &Look, b: &Look) -> f64 {
    let mean = |l: &Look| l.zones.iter().sum::<f64>().max(1.0) / 48.0;
    let scale = mean(a) / mean(b);
    let far = a.zones.iter().zip(&b.zones);
    far.map(|(a, b)| (a - b * scale).abs()).sum::<f64>() / 48.0
}

fn together(a: &Photo, b: &Photo) -> bool {
    let (Some(from), Some(to), Some(x), Some(y)) = (a.taken, b.taken, &a.look, &b.look) else {
        return false;
    };
    let gap = to - from;
    a.camera == b.camera
        && gap <= FAR_MS
        && apart(x, y) <= if gap <= CLOSE_MS { OPPOSITE } else { ALIKE }
}

/// La plus sûre à imiter : saine d'abord, puis nette, puis de lumière moyenne.
fn best(members: &[&Photo]) -> Option<AssetId> {
    let score = |p: &Photo| {
        p.look.as_ref().map_or(-1.0, |l| {
            let middle = 1.0 - (l.brightness - 0.45).abs();
            f64::from(u8::from(l.sound)) * 2.0 + l.sharpness + middle
        })
    };
    let first = members
        .iter()
        .max_by(|a, b| score(a).total_cmp(&score(b)).then(b.id.cmp(&a.id)));
    first.map(|p| p.id)
}

fn scene(id: CohortId, manual: bool, members: &[&Photo]) -> Option<Scene> {
    let chosen = members
        .iter()
        .find(|p| p.chosen.as_ref().is_some_and(|c| c.1));
    Some(Scene {
        id,
        manual,
        reference: chosen.map(|p| p.id).or_else(|| best(members))?,
        members: members.iter().map(|p| p.id).collect(),
        from: members.iter().find_map(|p| p.taken).unwrap_or(0),
    })
}

/// Toutes les scènes, la plus récente d'abord. Les photos doivent être dans l'ordre de prise.
fn scenes(photos: &[Photo]) -> Vec<Scene> {
    let mut out = Vec::new();
    let mut manual: BTreeMap<&str, Vec<&Photo>> = BTreeMap::new();
    let mut run: Vec<&Photo> = Vec::new();
    let mut close = |run: &mut Vec<&Photo>| {
        if let (Some(first), true) = (run.first(), run.len() > 1) {
            // L'identité vient de la première photo : la même à chaque calcul.
            out.extend(scene(CohortId(first.id.0), false, run));
        }
        run.clear();
    };
    for p in photos {
        if let Some((id, _)) = &p.chosen {
            manual.entry(id).or_default().push(p);
            continue;
        }
        let follows = run.last().is_some_and(|last| together(last, p));
        if !follows || run.len() == MAX_MEMBERS {
            close(&mut run);
        }
        run.push(p);
    }
    close(&mut run);
    for (id, members) in manual.iter().filter(|(_, m)| m.len() > 1) {
        if let Ok(id) = serde_json::from_value((*id).into()) {
            out.extend(scene(id, true, members));
        }
    }
    out.sort_by(|a, b| b.from.cmp(&a.from).then(word(&a.id).cmp(&word(&b.id))));
    out
}

fn read(db: &Connection, project: Option<ProjectId>) -> Result<Vec<Photo>> {
    let sql = format!(
        "SELECT a.id, a.taken_ms, a.camera, m.cohort, coalesce(m.leader, 0), {LOOK} FROM assets a
         LEFT JOIN diagnostics d ON d.asset_id = a.id
         LEFT JOIN cohort_members m ON m.asset_id = a.id
         WHERE a.removed_at IS NULL AND (?1 IS NULL OR EXISTS (SELECT 1 FROM project_assets p
           WHERE p.asset_id = a.id AND p.project_id = ?1))
         ORDER BY a.camera, a.taken_ms, a.id"
    );
    let mut q = db.prepare_cached(&sql)?;
    let rows = q.query_map([project.map(|p| word(&p))], |r| {
        let (cohort, leader): (Option<String>, bool) = (r.get(3)?, r.get(4)?);
        Ok(Photo {
            id: r.get::<_, Word<_>>(0)?.0,
            taken: r.get(1)?,
            camera: r.get(2)?,
            chosen: cohort.map(|c| (c, leader)),
            look: look(r, 5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn look_of(db: &Connection, asset: AssetId) -> Result<Option<Look>> {
    let sql = format!("SELECT {LOOK} FROM diagnostics d WHERE d.asset_id = ?1");
    let mut q = db.prepare_cached(&sql)?;
    let mut rows = q.query_map([word(&asset)], |r| look(r, 0))?;
    Ok(rows.next().transpose()?.flatten())
}

/// Couleur moyenne en lumière réelle, en part de son vert.
fn mean(l: &Look) -> [f64; 3] {
    let sum = |c: usize| -> f64 {
        let zones = l.zones.iter().skip(c).step_by(3);
        zones.map(|z| f64::from(decode((z / 255.0) as f32))).sum()
    };
    let green = sum(1).max(1e-6);
    [sum(0) / green, 1.0, sum(2) / green]
}

/// Ce qui sépare une photo de la référence : lumière, puis couleur à rendre neutre.
fn between(photo: &Look, reference: &Look) -> (f64, [f32; 3]) {
    let (a, b) = (mean(photo), mean(reference));
    let ratio = [0, 1, 2].map(|c| (a[c] / b[c].max(1e-6)).clamp(0.2, 5.0) as f32 * 0.3);
    (stops(photo.brightness, reference.brightness), ratio)
}

fn gap(photo: &Look, reference: &Look) -> CohortGap {
    let (lacking, colour) = between(photo, reference);
    let round = |v: f64, n: f64| (v * n).round() / n;
    // Il faudrait refroidir une photo plus chaude : l'écart est l'inverse de la correction.
    let warmth = neutral(colour, None).and_then(|n| n.shift).unwrap_or(0.0);
    CohortGap {
        exposure: round((-lacking).clamp(-20.0, 20.0), 10.0),
        warmth: round((-warmth).clamp(-100.0, 100.0), 1.0),
    }
}

/// Photo de référence, telle que les autres l'imitent.
pub struct Model {
    pub recipe: Adjustments,
    pub shot_kelvin: Option<f64>,
    pub look: Look,
}

/// Retouche qui rapproche une photo de la référence. Son cadre, ses zones, sa netteté et son
/// bruit restent les siens.
pub fn matched(
    model: &Model,
    before: &Adjustments,
    look: &Look,
    shot_kelvin: Option<f64>,
) -> Result<Adjustments> {
    let parts = [RecipePart::Light, RecipePart::Color, RecipePart::Curves];
    let mut out = copy(&model.recipe, before, &parts, false)?;
    let (lacking, colour) = between(look, &model.look);
    let asked = model.recipe.exposure_ev.map_or(0.0, |e| e.0);
    let ev = asked + (lacking * EXPOSURE_SHARE).clamp(-MOST_EV, MOST_EV);
    let ev = (ev.clamp(-5.0, 5.0) * 20.0).round() / 20.0;
    out.exposure_ev = (ev != 0.0).then_some(ExposureEv(ev));
    // Réchauffement demandé sur la référence, dans une échelle commune aux RAW et aux autres.
    let reach = 90.0;
    let wanted = match (model.recipe.temperature_kelvin, model.shot_kelvin) {
        (Some(k), Some(shot)) => (1e6 / shot - 1e6 / k.0) / reach * 100.0,
        _ => model.recipe.temperature_shift.map_or(0.0, |s| s.0),
    };
    let found = neutral(colour, None);
    let (shift, tint) = found.map_or((0.0, 0.0), |n| (n.shift.unwrap_or(0.0), n.tint));
    let shift = wanted + (shift * COLOUR_SHARE).clamp(-MOST_SHIFT, MOST_SHIFT);
    let tint = model.recipe.tint.map_or(0.0, |t| t.0)
        + (tint * COLOUR_SHARE).clamp(-MOST_SHIFT, MOST_SHIFT);
    let percent = |v: f64| {
        let v = v.clamp(-100.0, 100.0).round();
        (v != 0.0).then_some(Percent(v))
    };
    out.tint = percent(tint);
    (out.temperature_kelvin, out.temperature_shift) = match shot_kelvin {
        Some(shot) if shift.abs() >= 1.0 => {
            let kelvin = 1e6 / (1e6 / shot - shift * reach / 100.0).max(1e6 / 15_000.0);
            (Some(Kelvin(kelvin.clamp(2000.0, 15_000.0).round())), None)
        }
        Some(_) => (None, None),
        None => (None, percent(shift)),
    };
    Ok(out)
}

/// Garde ces photos ensemble. L'annulation rend l'arrangement d'avant.
fn arrange(
    db: &Connection,
    undo: &mut Undo,
    cohort: CohortId,
    members: &[AssetId],
    reference: AssetId,
) -> Result<()> {
    let ids = list(members);
    let sql = "SELECT coalesce(json_group_array(json_array(asset_id, cohort, leader)), '[]')
               FROM cohort_members WHERE asset_id IN (SELECT value FROM json_each(?1))";
    let before: String = db.query_row(sql, [&ids], |r| r.get(0))?;
    db.execute(
        "INSERT OR REPLACE INTO cohort_members(asset_id, cohort, leader)
         SELECT value, ?2, value = ?3 FROM json_each(?1)",
        (&ids, word(&cohort), word(&reference)),
    )?;
    let back = "INSERT OR REPLACE INTO cohort_members(asset_id, cohort, leader)
                SELECT json_extract(value, '$[0]'), json_extract(value, '$[1]'),
                       json_extract(value, '$[2]') FROM json_each(?1)";
    undo.push(word(&reference), back, vec![before.clone().into()]);
    let gone = "DELETE FROM cohort_members WHERE asset_id IN (SELECT value FROM json_each(?1))
                AND asset_id NOT IN (SELECT json_extract(value, '$[0]') FROM json_each(?2))";
    let values: Vec<Value> = vec![ids.into(), before.into()];
    undo.push(word(&reference), gone, values);
    Ok(())
}

fn pick(all: &[Scene], id: CohortId, version: u32) -> Result<&Scene> {
    let found = all.iter().find(|s| s.id == id);
    match found.ok_or(Fault::missing("errors.scene_unknown"))? {
        s if s.version() == version => Ok(s),
        _ => Err(Fault::invalid("errors.changed_meanwhile")),
    }
}

impl Inner {
    pub fn list_cohorts(&self, r: &CohortListRequest) -> Result<CohortListResponse> {
        self.db(|db| {
            let photos = read(db, r.project_id)?;
            let all = scenes(&photos);
            let looks: BTreeMap<_, _> = photos.iter().map(|p| (p.id, &p.look)).collect();
            let look = |id: &AssetId| looks.get(id).and_then(|l| l.as_ref());
            let page = all.iter().skip(r.offset as usize).take(r.limit as usize);
            let items = page.map(|s| {
                let members = summaries(db, &s.members)?.into_iter().map(|photo| {
                    let both = look(&photo.asset_id).zip(look(&s.reference));
                    let gap = both.map(|(a, b)| gap(a, b));
                    CohortMember { photo, gap }
                });
                Ok(Cohort {
                    cohort_id: s.id,
                    version: s.version(),
                    reference_id: s.reference,
                    manual: s.manual,
                    members: members.collect(),
                })
            });
            Ok(CohortListResponse {
                items: items.collect::<Result<_>>()?,
                total: all.len() as u32,
                undated: photos.iter().filter(|p| p.taken.is_none()).count() as u32,
            })
        })
    }

    pub fn split_cohort(&self, r: &CohortSplitRequest) -> Result<ChangeReceipt> {
        self.arrange(|db, undo| {
            let photos = read(db, r.project_id)?;
            let all = scenes(&photos);
            let s = pick(&all, r.cohort_id, r.expected_version)?;
            let (out, stay): (Vec<_>, Vec<_>) =
                s.members.iter().partition(|m| r.asset_ids.contains(m));
            if out.len() != r.asset_ids.len() || stay.is_empty() {
                return Err(Fault::invalid("errors.scene_split"));
            }
            for (id, members) in [(s.id, stay), (CohortId::random(), out)] {
                let these: Vec<_> = photos.iter().filter(|p| members.contains(&p.id)).collect();
                let kept = members.contains(&s.reference).then_some(s.reference);
                let first = kept.or_else(|| best(&these)).unwrap_or(members[0]);
                arrange(db, undo, id, &members, first)?;
            }
            Ok(())
        })
    }

    pub fn merge_cohorts(&self, r: &CohortMergeRequest) -> Result<ChangeReceipt> {
        self.arrange(|db, undo| {
            let all = scenes(&read(db, r.project_id)?);
            let first = pick(&all, r.cohort_id, r.expected_version)?;
            let other = pick(&all, r.other_id, r.other_version)?;
            if first.id == other.id {
                return Err(Fault::invalid("errors.invalid_request"));
            }
            let members = [first.members.as_slice(), &other.members].concat();
            if members.len() > MAX_MEMBERS {
                return Err(Fault::invalid("errors.scene_too_large"));
            }
            arrange(db, undo, first.id, &members, first.reference)
        })
    }

    pub fn set_cohort_reference(&self, r: &CohortReferenceRequest) -> Result<ChangeReceipt> {
        self.arrange(|db, undo| {
            let all = scenes(&read(db, r.project_id)?);
            let s = pick(&all, r.cohort_id, r.expected_version)?;
            if !s.members.contains(&r.asset_id) {
                return Err(Fault::missing("errors.photo_unknown"));
            }
            arrange(db, undo, s.id, &s.members, r.asset_id)
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn lit(brightness: f64, rgb: [f64; 3]) -> Look {
        Look {
            brightness,
            zones: std::array::from_fn(|i| rgb[i % 3]),
            sharpness: 0.5,
            sound: true,
        }
    }

    fn photo(minute: i64, look: Look) -> Photo {
        Photo {
            id: AssetId::random(),
            taken: Some(minute * 60_000),
            camera: Some("Appareil fictif".into()),
            look: Some(look),
            chosen: None,
        }
    }

    #[test]
    fn a_scene_ends_with_time_or_light() {
        let grey = || lit(0.5, [120.0; 3]);
        let sky = || lit(0.5, [20.0, 90.0, 240.0]);
        let mut photos = vec![
            photo(0, grey()),
            photo(1, lit(0.3, [70.0; 3])),
            photo(8, grey()),
            // Autre lumière, dans la minute.
            photo(9, sky()),
            photo(10, sky()),
            // Une demi-heure plus tard.
            photo(40, sky()),
        ];
        let sizes = |p: &[Photo]| {
            scenes(p)
                .iter()
                .map(|s| s.members.len())
                .collect::<Vec<_>>()
        };
        assert_eq!(sizes(&photos), [2, 3]);
        let same = |p: &[Photo]| scenes(p).iter().map(Scene::version).collect::<Vec<_>>();
        assert_eq!(same(&photos), same(&photos));
        // Réunies à la main, elles restent ensemble.
        let id = word(&CohortId::random());
        for p in &mut photos {
            p.chosen = Some((id.clone(), false));
        }
        photos[5].chosen = Some((id, true));
        let all = scenes(&photos);
        assert_eq!((all.len(), all[0].reference), (1, photos[5].id));
    }

    #[test]
    fn a_dark_warm_photo_joins_its_reference() {
        let recipe = Adjustments {
            exposure_ev: Some(ExposureEv(0.2)),
            contrast: Some(Percent(6.0)),
            ..Adjustments::default()
        };
        let model = Model {
            recipe,
            shot_kelvin: None,
            look: lit(0.5, [120.0; 3]),
        };
        let own = Adjustments {
            sharpen_amount: Some(Unit(0.3)),
            ..Adjustments::default()
        };
        let odd = lit(0.38, [110.0, 90.0, 60.0]);
        let seen = gap(&odd, &model.look);
        assert!(seen.exposure < -0.5 && seen.warmth > 10.0, "{seen:?}");
        let done = matched(&model, &own, &odd, None).unwrap();
        assert!(done.exposure_ev.unwrap().0 > 0.7, "{done:?}");
        assert!(done.temperature_shift.unwrap().0 < -8.0, "{done:?}");
        assert_eq!(
            (done.contrast.unwrap().0, done.sharpen_amount),
            (6.0, Some(Unit(0.3)))
        );
        let raw = matched(&model, &own, &odd, Some(5000.0)).unwrap();
        assert!(raw.temperature_kelvin.unwrap().0 < 5000.0, "{raw:?}");
        // Pareille à la référence : exactement sa retouche.
        let twin = matched(&model, &own, &model.look, None).unwrap();
        assert_eq!(
            (twin.exposure_ev, twin.temperature_shift),
            (model.recipe.exposure_ev, None)
        );
    }
}
