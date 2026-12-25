//! Copies exactes, photos ressemblantes, rafales. Des propositions, jamais une décision.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use rusqlite::Connection;
use tp_protocol::common::*;
use tp_protocol::library::*;

use crate::db::{Word, word};
use crate::fault::Result;
use crate::library::summaries;
use crate::{Inner, lock};

/// Bits différents admis sur 64. Mesuré : au plus 6 entre une photo et ses versions
/// réduites, floues, éclaircies ou recompressées ; au moins 20 entre deux photos.
const NEAR: u32 = 7;
/// Écart moyen de couleur admis, sur 255.
const COLOUR: u32 = 40;
/// Deux photos d'une rafale se suivent d'aussi près.
const BURST_MS: i64 = 3000;
/// Dans une rafale, le sujet bouge : l'image change davantage.
const BURST_NEAR: u32 = 20;
const LARGEST: usize = 100;

struct Photo {
    id: AssetId,
    print: u64,
    colours: [u8; 48],
    width: u32,
    height: u32,
    bytes: u64,
    sharpness: f64,
    camera: Option<String>,
    taken: Option<i64>,
}

#[derive(Clone)]
pub struct Group {
    pub kind: DuplicateKind,
    /// La meilleure d'abord : la plus grande, puis la plus nette, puis la moins compressée.
    pub assets: Vec<AssetId>,
}

/// Dernier calcul, valable tant que le catalogue ne change pas.
pub type Cache = Vec<(u64, Option<ProjectId>, Arc<Vec<Group>>)>;

fn colour(a: &Photo, b: &Photo) -> u32 {
    let far = a
        .colours
        .iter()
        .zip(&b.colours)
        .map(|(a, b)| u32::from(a.abs_diff(*b)));
    far.sum::<u32>() / 48
}

/// Même appareil, même format, à quelques secondes : une rafale.
fn burst(a: &Photo, b: &Photo) -> bool {
    let close =
        matches!((a.taken, b.taken), (Some(a), Some(b)) if a.abs_diff(b) <= BURST_MS as u64);
    close
        && a.camera.is_some()
        && a.camera == b.camera
        && (a.width, a.height) == (b.width, b.height)
        && colour(a, b) <= COLOUR
        && ((a.print ^ b.print).count_ones() <= BURST_NEAR || colour(a, b) <= COLOUR / 2)
}

fn similar(a: &Photo, b: &Photo) -> bool {
    let shape = |p: &Photo| f64::from(p.width) / f64::from(p.height);
    (a.print ^ b.print).count_ones() <= NEAR
        && (shape(a) / shape(b) - 1.0).abs() < 0.03
        && colour(a, b) <= COLOUR
}

/// Deux empreintes à 7 bits près ont au moins un octet identique sur huit.
fn bands(print: u64) -> impl Iterator<Item = (u8, u8)> {
    (0u8..).zip(print.to_le_bytes())
}

/// Première photo de la famille de `i`.
fn root(owner: &mut [usize], mut i: usize) -> usize {
    while owner[i] != i {
        owner[i] = owner[owner[i]];
        i = owner[i];
    }
    i
}

fn group(mut photos: Vec<Photo>, apart: &dyn Fn(AssetId, AssetId) -> bool) -> Vec<Group> {
    let mut out = Vec::new();
    // Rafales : chaque photo est rattachée à toutes celles des trois secondes d'avant qui
    // lui ressemblent. Beaucoup d'appareils n'écrivent pas les fractions de seconde : l'ordre
    // exact est inconnu, le résultat ne doit donc pas en dépendre.
    photos.sort_by(|a, b| {
        (&a.camera, a.taken, a.print, a.id).cmp(&(&b.camera, b.taken, b.print, b.id))
    });
    let mut owner: Vec<usize> = (0..photos.len()).collect();
    for (i, p) in photos.iter().enumerate() {
        for j in (i.saturating_sub(LARGEST)..i).rev() {
            let before = &photos[j];
            let near = matches!((before.taken, p.taken), (Some(a), Some(b)) if b - a <= BURST_MS);
            if !near || before.camera != p.camera {
                break;
            }
            if burst(before, p) && !apart(before.id, p.id) {
                let (a, b) = (root(&mut owner, i), root(&mut owner, j));
                owner[a.max(b)] = a.min(b);
            }
        }
    }
    let mut series: BTreeMap<usize, Vec<&Photo>> = BTreeMap::new();
    let mut family: HashMap<AssetId, usize> = HashMap::new();
    for (i, p) in photos.iter().enumerate() {
        let first = root(&mut owner, i);
        family.insert(p.id, first);
        series.entry(first).or_default().push(p);
    }
    for mut s in series.into_values().filter(|s| s.len() > 1) {
        s.sort_by(|a, b| b.sharpness.total_cmp(&a.sharpness));
        out.extend(s.chunks(LARGEST).filter(|s| s.len() > 1).map(|s| Group {
            kind: DuplicateKind::Series,
            assets: s.iter().map(|p| p.id).collect(),
        }));
    }

    let area = |p: &Photo| u64::from(p.width) * u64::from(p.height);
    photos.sort_by(|a, b| {
        let sharper = b.sharpness.total_cmp(&a.sharpness);
        area(b)
            .cmp(&area(a))
            .then(sharper)
            .then(b.bytes.cmp(&a.bytes))
            .then(a.id.cmp(&b.id))
    });
    let mut index: HashMap<(u8, u8), Vec<usize>> = HashMap::new();
    for (i, p) in photos.iter().enumerate() {
        for band in bands(p.print) {
            index.entry(band).or_default().push(i);
        }
    }
    let mut taken = vec![false; photos.len()];
    for (i, best) in photos.iter().enumerate() {
        if taken[i] {
            continue;
        }
        let mut near: Vec<usize> = bands(best.print)
            .filter_map(|band| index.get(&band))
            .flatten()
            .copied()
            .filter(|j| *j > i && !taken[*j] && similar(best, &photos[*j]))
            // Les photos d'une même rafale sont déjà proposées ensemble.
            .filter(|j| family.get(&best.id) != family.get(&photos[*j].id))
            .filter(|j| !apart(best.id, photos[*j].id))
            .collect();
        near.sort_unstable();
        near.dedup();
        near.truncate(LARGEST - 1);
        if near.is_empty() {
            continue;
        }
        let mut assets = vec![best.id];
        for j in near {
            taken[j] = true;
            assets.push(photos[j].id);
        }
        out.push(Group {
            kind: DuplicateKind::Similar,
            assets,
        });
    }
    out
}

const INSIDE: &str = "a.removed_at IS NULL AND (?1 IS NULL OR EXISTS (SELECT 1
    FROM project_assets p WHERE p.asset_id = a.id AND p.project_id = ?1))";

fn read(db: &Connection, project: Option<ProjectId>) -> Result<Vec<Group>> {
    let key = project.map(|p| word(&p));
    let sql = format!(
        "SELECT a.id FROM assets a WHERE {INSIDE} AND (SELECT count(*) FROM asset_locations l
         WHERE l.asset_id = a.id AND l.present) > 1 ORDER BY a.seq DESC"
    );
    let mut q = db.prepare_cached(&sql)?;
    let rows = q.query_map([&key], |r| Ok(r.get::<_, Word<_>>(0)?.0))?;
    let mut out = Vec::new();
    for id in rows {
        out.push(Group {
            kind: DuplicateKind::Copies,
            assets: vec![id?],
        });
    }
    let sql = format!(
        "SELECT a.id, d.fingerprint, d.colours, a.width, a.height, a.size_bytes,
         coalesce(d.sharpness, 0), a.camera, a.taken_ms FROM assets a
         JOIN diagnostics d ON d.asset_id = a.id WHERE {INSIDE} AND d.fingerprint IS NOT NULL"
    );
    let mut q = db.prepare_cached(&sql)?;
    let rows = q.query_map([&key], |r| {
        let (print, text): (String, String) = (r.get(1)?, r.get(2)?);
        let mut colours = [0; 48];
        for (i, c) in colours.iter_mut().enumerate() {
            let pair = text.get(i * 2..i * 2 + 2).unwrap_or("00");
            *c = u8::from_str_radix(pair, 16).unwrap_or(0);
        }
        Ok(Photo {
            id: r.get::<_, Word<_>>(0)?.0,
            print: u64::from_str_radix(&print, 16).unwrap_or(0),
            colours,
            width: r.get(3)?,
            height: r.get(4)?,
            bytes: r.get(5)?,
            sharpness: r.get(6)?,
            camera: r.get(7)?,
            taken: r.get(8)?,
        })
    })?;
    let photos = rows.collect::<rusqlite::Result<_>>()?;
    let mut q = db.prepare_cached("SELECT members FROM dismissed")?;
    let rows = q.query_map([], |r| r.get::<_, String>(0))?;
    let mut different: HashMap<AssetId, HashSet<usize>> = HashMap::new();
    for (n, members) in rows.enumerate() {
        let members: Vec<AssetId> = serde_json::from_str(&members?).unwrap_or_default();
        for id in members {
            different.entry(id).or_default().insert(n);
        }
    }
    let apart = |a, b| match (different.get(&a), different.get(&b)) {
        (Some(a), Some(b)) => !a.is_disjoint(b),
        _ => false,
    };
    out.extend(group(photos, &apart));
    Ok(out)
}

impl Inner {
    pub fn duplicates(&self, project: Option<ProjectId>) -> Result<Arc<Vec<Group>>> {
        let now = self.revision();
        let known = |c: &Cache| c.iter().find(|c| (c.0, c.1) == (now, project)).cloned();
        if let Some(found) = known(&lock(&self.groups)) {
            return Ok(found.2);
        }
        let groups = Arc::new(self.db(|db| read(db, project))?);
        let mut cache = lock(&self.groups);
        cache.retain(|c| c.0 == now);
        cache.push((now, project, Arc::clone(&groups)));
        Ok(groups)
    }

    pub fn list_duplicates(&self, r: &DuplicatesListRequest) -> Result<DuplicatesListResponse> {
        let groups = self.duplicates(r.project_id)?;
        let wanted: Vec<_> = groups.iter().filter(|g| g.kind == r.kind).collect();
        let page = wanted.iter().skip(r.offset as usize).take(r.limit as usize);
        let mut items = Vec::new();
        for g in page {
            let assets = self.db(|db| summaries(db, &g.assets))?;
            let places = match (g.kind, assets.first()) {
                (DuplicateKind::Copies, Some(a)) => self.shown_places(a.asset_id)?,
                _ => Vec::new(),
            };
            // Effacée entre-temps.
            if assets.is_empty() {
                continue;
            }
            items.push(DuplicateGroup {
                kind: g.kind,
                assets,
                places,
            });
        }
        Ok(DuplicatesListResponse {
            items,
            total: wanted.len() as u32,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(print: u64, width: u32, taken: Option<i64>) -> Photo {
        Photo {
            id: AssetId::random(),
            print,
            colours: [120; 48],
            width,
            height: width / 4 * 3,
            bytes: 1000,
            sharpness: 0.5,
            camera: taken.map(|_| "Appareil fictif".into()),
            taken,
        }
    }

    fn kinds(groups: &[Group]) -> Vec<(DuplicateKind, usize)> {
        groups.iter().map(|g| (g.kind, g.assets.len())).collect()
    }

    #[test]
    fn copies_of_a_photo_gather_around_the_largest() {
        let small = photo(0b111_1111, 800, None);
        let large = photo(0, 4000, None);
        let other = photo(u64::MAX, 4000, None);
        let far = photo(0xff00, 4000, None);
        let mut red = photo(0, 4000, None);
        red.colours = [200; 48];
        let best = large.id;
        let groups = group(vec![small, large, other, far, red], &|_, _| false);
        assert_eq!(kinds(&groups), [(DuplicateKind::Similar, 2)]);
        assert_eq!(groups[0].assets[0], best);
    }

    #[test]
    fn a_burst_is_not_a_pile_of_copies() {
        let burst: Vec<_> = (0..5)
            .map(|i| photo(i, 4000, Some(i as i64 * 1000)))
            .collect();
        let mut sharp = photo(9, 4000, Some(5000));
        sharp.sharpness = 0.9;
        let later = photo(9, 4000, Some(60_000));
        let (best, later) = (sharp.id, (later.id, later));
        let mut all = burst;
        all.extend([sharp, later.1]);
        let groups = group(all, &|_, _| false);
        assert_eq!(kinds(&groups)[0], (DuplicateKind::Series, 6));
        assert_eq!(groups[0].assets[0], best);
        assert!(!groups[0].assets.contains(&later.0));
    }

    #[test]
    fn the_order_within_a_second_changes_nothing() {
        // Vingt photos par seconde, deux sujets mêlés, et des numéros tirés au hasard.
        for _ in 0..50 {
            let mixed = (0..40).map(|i| {
                let subject = if i % 2 == 0 { 0 } else { u64::MAX << 32 };
                let mut p = photo(
                    subject | (1 << (i / 2)),
                    4000,
                    Some(i64::from(i / 20) * 1000),
                );
                p.colours = [if i % 2 == 0 { 60 } else { 200 }; 48];
                p
            });
            let groups = group(mixed.collect(), &|_, _| false);
            let series = (DuplicateKind::Series, 20);
            assert_eq!(kinds(&groups), [series, series]);
        }
    }

    #[test]
    fn what_the_user_separated_stays_apart() {
        let (a, b, c) = (
            photo(0, 4000, None),
            photo(1, 800, None),
            photo(2, 900, None),
        );
        let pair = [a.id, b.id];
        let apart = |x, y| pair.contains(&x) && pair.contains(&y);
        let groups = group(vec![a, b, c], &apart);
        assert_eq!(kinds(&groups), [(DuplicateKind::Similar, 2)]);
        assert!(!groups[0].assets.contains(&pair[1]));
    }
}
