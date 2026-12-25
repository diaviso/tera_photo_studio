//! Lecture de la photothèque : critères, listes, compteurs.

use std::collections::HashMap;

use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Row, params_from_iter};
use tp_protocol::commands::*;
use tp_protocol::common::*;
use tp_protocol::library::*;
use tp_protocol::worker::MEASURE_VERSION;

use crate::db::{Word, list, word};
use crate::fault::{Fault, Result};
use crate::time::{photo_date, text};
use crate::words::fold;
use crate::{Inner, organize, places};

/// Conditions réunies par « et ». Tout ce qui vient de l'utilisateur est lié, jamais écrit.
#[derive(Default)]
pub struct Filter {
    parts: Vec<String>,
    values: Vec<Value>,
}

impl Filter {
    fn bind(&mut self, value: impl Into<Value>) -> String {
        self.values.push(value.into());
        format!("?{}", self.values.len())
    }

    fn and(&mut self, part: impl Into<String>) {
        self.parts.push(part.into());
    }

    pub fn new(db: &Connection, q: &AssetQuery) -> Result<Self> {
        let mut out = Self::default();
        out.add(db, q)?;
        Ok(out)
    }

    fn add(&mut self, db: &Connection, q: &AssetQuery) -> Result<()> {
        self.and(if q.view == LibraryView::Removed {
            "a.removed_at IS NOT NULL"
        } else {
            "a.removed_at IS NULL"
        });
        match q.view {
            LibraryView::All | LibraryView::Removed => {}
            LibraryView::LastImport => self.and(
                "a.import_id = (SELECT j.id FROM jobs j WHERE j.kind = 'import' AND EXISTS
                 (SELECT 1 FROM assets x WHERE x.import_id = j.id AND x.removed_at IS NULL)
                 ORDER BY j.seq DESC LIMIT 1)",
            ),
            LibraryView::Picked => self.and("a.flag = 'picked'"),
            LibraryView::Rejected => self.and("a.flag = 'rejected'"),
            LibraryView::ToCheck => {
                self.and("a.flag = 'unmarked' AND (d.blurry OR d.dark OR d.bright)");
            }
            LibraryView::NobodySeen => self.and(
                "EXISTS (SELECT 1 FROM people p WHERE p.asset_id = a.id
                 AND p.state = 'NONE_FOUND')
                 AND NOT EXISTS (SELECT 1 FROM coverage c WHERE c.asset_id = a.id)",
            ),
            LibraryView::Enlarged => self.and(
                "EXISTS (SELECT 1 FROM jobs j WHERE j.asset_id = a.id
                 AND j.kind IN ('upscale', 'remote') AND j.state = 'completed' AND j.artifact_id IS NOT NULL)",
            ),
            LibraryView::Missing => self.and("a.source <> 'available'"),
        }
        if let Some(id) = q.project_id {
            let p = self.bind(word(&id));
            self.and(format!(
                "EXISTS (SELECT 1 FROM project_assets p WHERE p.project_id = {p}
                 AND p.asset_id = a.id)"
            ));
        }
        if let Some(id) = q.collection_id {
            match organize::collection_query(db, id)? {
                Some(mut saved) => {
                    saved.collection_id = None;
                    self.add(db, &saved)?;
                }
                None => {
                    let c = self.bind(word(&id));
                    self.and(format!(
                        "EXISTS (SELECT 1 FROM collection_assets c WHERE c.collection_id = {c}
                         AND c.asset_id = a.id)"
                    ));
                }
            }
        }
        if let Some(id) = q.folder_id {
            let f = self.bind(word(&id));
            self.and(format!(
                "EXISTS (SELECT 1 FROM asset_locations l WHERE l.asset_id = a.id AND l.folder IN (
                   WITH RECURSIVE inside(seq) AS (SELECT seq FROM folders WHERE id = {f}
                   UNION ALL SELECT f.seq FROM folders f JOIN inside i ON f.parent = i.seq)
                   SELECT seq FROM inside))"
            ));
        }
        for part in fold(&q.text).split_whitespace() {
            let t = self.bind(part.to_owned());
            self.and(format!("instr(a.search, {t}) > 0"));
        }
        for tag in &q.tag_ids {
            let t = self.bind(word(tag));
            self.and(format!(
                "EXISTS (SELECT 1 FROM asset_tags t WHERE t.asset_id = a.id AND t.tag_id = {t})"
            ));
        }
        if q.min_rating > 0 {
            let r = self.bind(i64::from(q.min_rating));
            self.and(format!("a.rating >= {r}"));
        }
        if !q.flags.is_empty() {
            let f = self.bind(list(&q.flags));
            self.and(format!("a.flag IN (SELECT value FROM json_each({f}))"));
        }
        if !q.signals.is_empty() {
            // Des mots du contrat : un nom de colonne ne vient jamais d'un texte libre.
            let names = q.signals.iter().map(|s| match s {
                PhotoSignal::Blurry => "d.blurry",
                PhotoSignal::Dark => "d.dark",
                PhotoSignal::Bright => "d.bright",
            });
            let any = names.collect::<Vec<_>>().join(" OR ");
            self.and(format!("({any})"));
        }
        if let Some(media) = &q.media_type {
            let m = self.bind(media.0.clone());
            self.and(format!("a.media_type = {m}"));
        }
        Ok(())
    }

    fn from(&self) -> String {
        let sql = "FROM assets a LEFT JOIN diagnostics d ON d.asset_id = a.id WHERE";
        format!("{sql} {}", self.parts.join(" AND "))
    }

    pub fn count(&self, db: &Connection) -> Result<u64> {
        let sql = format!("SELECT count(*) {}", self.from());
        let mut q = db.prepare_cached(&sql)?;
        Ok(q.query_row(params_from_iter(&self.values), |r| r.get(0))?)
    }

    fn ids(
        mut self,
        db: &Connection,
        (sort, descending): (AssetSort, bool),
        (offset, limit): (u32, u32),
    ) -> Result<Vec<AssetId>> {
        let way = if descending { "DESC" } else { "ASC" };
        // Ce qui manque reste à la fin, quel que soit le sens.
        let order = match sort {
            AssetSort::Imported => format!("a.imported_at {way}"),
            AssetSort::Taken => format!("a.taken_ms IS NULL, a.taken_ms {way}"),
            AssetSort::Name => format!("a.name_key {way}"),
            AssetSort::Rating => format!("a.rating {way}, a.name_key"),
            AssetSort::Sharpness => format!("d.sharpness IS NULL, d.sharpness {way}"),
            AssetSort::Format => format!("a.media_type {way}, a.name_key"),
            AssetSort::Camera => format!("a.camera IS NULL, a.camera {way}, a.name_key"),
            AssetSort::Pixels => format!("a.width * a.height {way}"),
        };
        let from = self.from();
        let (l, o) = (self.bind(i64::from(limit)), self.bind(i64::from(offset)));
        let sql = format!("SELECT a.id {from} ORDER BY {order}, a.seq {way} LIMIT {l} OFFSET {o}");
        let mut q = db.prepare_cached(&sql)?;
        let rows = q.query_map(params_from_iter(&self.values), |r| {
            Ok(r.get::<_, Word<_>>(0)?.0)
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

const ASSET: &str = "SELECT a.id, a.name, a.media_type, a.width, a.height, a.size_bytes,
    a.imported_at, a.source, a.rating, a.flag, a.taken_ms, a.camera, a.content_sha256,
    a.orientation, a.bit_depth, a.icc_name, a.has_alpha, a.has_gps, a.current_revision_id,
    d.blurry, d.dark, d.bright, d.sharpness, d.brightness, d.black, d.white,
    m.width, m.height, a.edited, a.thumb_version, coalesce(c.state, p.state), v.policy_mode
    FROM assets a JOIN revisions v ON v.id = a.current_revision_id
    LEFT JOIN diagnostics d ON d.asset_id = a.id LEFT JOIN coverage c ON c.asset_id = a.id
    LEFT JOIN people p ON p.asset_id = a.id
    LEFT JOIN artifacts m ON m.id = (SELECT j.artifact_id
    FROM jobs j WHERE j.asset_id = a.id AND j.kind IN ('upscale', 'remote') AND j.state = 'completed'
    AND j.artifact_id IS NOT NULL
    ORDER BY j.seq DESC LIMIT 1)";

fn detail(r: &Row<'_>) -> rusqlite::Result<AssetDetail> {
    let depth: u32 = r.get("bit_depth")?;
    let marks = [
        (PhotoSignal::Blurry, "blurry"),
        (PhotoSignal::Dark, "dark"),
        (PhotoSignal::Bright, "bright"),
    ];
    let mut signals = Vec::new();
    for (signal, column) in marks {
        if r.get::<_, Option<bool>>(column)? == Some(true) {
            signals.push(signal);
        }
    }
    let unit = |column: &str| Ok::<_, rusqlite::Error>(r.get::<_, Option<f64>>(column)?.map(Unit));
    let analysis = match (unit("brightness")?, unit("black")?, unit("white")?) {
        (Some(brightness), Some(black), Some(white)) => Some(PhotoAnalysis {
            sharpness: unit("sharpness")?,
            brightness,
            black,
            white,
        }),
        _ => None,
    };
    let summary = AssetSummary {
        asset_id: r.get::<_, Word<_>>("id")?.0,
        file_name: DisplayText(r.get("name")?),
        media_type: MediaType(r.get("media_type")?),
        size: PixelSize {
            width: r.get(3)?,
            height: r.get(4)?,
        },
        file_bytes: r.get("size_bytes")?,
        imported_at: text(r.get("imported_at")?),
        status: r.get::<_, Word<_>>("source")?.0,
        coverage: r
            .get::<_, Option<Word<_>>>(30)?
            .map_or(CoverageState::Uncertain, |w| w.0),
        edited: r.get(28)?,
        thumb_version: r.get(29)?,
        enlarged_to: match (r.get(26)?, r.get(27)?) {
            (Some(width), Some(height)) => Some(PixelSize { width, height }),
            _ => None,
        },
        rating: r.get("rating")?,
        flag: r.get::<_, Word<_>>("flag")?.0,
        taken_at: r.get::<_, Option<i64>>("taken_ms")?.map(photo_date),
        camera: r.get::<_, Option<String>>("camera")?.map(DisplayText),
        signals,
    };
    Ok(AssetDetail {
        summary,
        sha256: Sha256Hex(r.get("content_sha256")?),
        exif_orientation: r.get("orientation")?,
        bit_depth: BitDepth::try_from(depth).unwrap_or(BitDepth::Eight),
        icc_name: r.get::<_, Option<String>>("icc_name")?.map(DisplayText),
        has_alpha: r.get("has_alpha")?,
        has_gps: r.get("has_gps")?,
        current_revision_id: Some(r.get::<_, Word<_>>("current_revision_id")?.0),
        identity_mode: r.get::<_, Word<_>>("policy_mode")?.0,
        places: Vec::new(),
        analysis,
    })
}

/// Fiches de ces photos, dans l'ordre demandé.
pub fn summaries(db: &Connection, ids: &[AssetId]) -> Result<Vec<AssetSummary>> {
    let sql = format!("{ASSET} WHERE a.id IN (SELECT value FROM json_each(?1))");
    let mut q = db.prepare_cached(&sql)?;
    let rows = q.query_map([list(ids)], |r| {
        let s = detail(r)?.summary;
        Ok((s.asset_id, s))
    })?;
    let mut found: HashMap<AssetId, AssetSummary> = rows.collect::<rusqlite::Result<_>>()?;
    Ok(ids.iter().filter_map(|id| found.remove(id)).collect())
}

/// Vérifie que toutes ces photos existent.
pub fn known(db: &Connection, ids: &[AssetId]) -> Result<()> {
    let sql = "SELECT count(*) FROM assets WHERE id IN (SELECT value FROM json_each(?1))";
    let found: usize = db.query_row(sql, [list(ids)], |r| r.get(0))?;
    if found < ids.len() {
        return Err(Fault::missing("errors.photo_unknown"));
    }
    Ok(())
}

/// Toutes les photos, dans un projet ou non.
pub fn everything(project_id: Option<ProjectId>, view: LibraryView) -> AssetQuery {
    AssetQuery {
        view,
        project_id,
        collection_id: None,
        folder_id: None,
        text: String::new(),
        tag_ids: Vec::new(),
        min_rating: 0,
        flags: Vec::new(),
        signals: Vec::new(),
        media_type: None,
    }
}

impl Inner {
    pub fn list_assets(&self, r: &AssetListRequest) -> Result<AssetListResponse> {
        let (ids, items, total) = self.db(|db| {
            let filter = Filter::new(db, &r.query)?;
            let total = filter.count(db)?;
            let ids = filter.ids(db, (r.sort, r.descending), (r.offset, r.limit))?;
            let items = summaries(db, &ids)?;
            Ok((ids, items, total))
        })?;
        // Un disque lent ne retarde pas la liste : un événement suivra si un état change.
        self.look(ids);
        Ok(AssetListResponse { items, total })
    }

    pub fn select_assets(&self, r: &AssetSelectRequest) -> Result<AssetSelectResponse> {
        self.db(|db| {
            let filter = Filter::new(db, &r.query)?;
            let total = filter.count(db)?;
            let asset_ids = filter.ids(db, (r.sort, r.descending), (r.offset, r.limit))?;
            Ok(AssetSelectResponse { asset_ids, total })
        })
    }

    pub fn asset(&self, r: &AssetGetRequest) -> Result<AssetDetail> {
        self.check_sources(&[r.asset_id])?;
        let sql = format!("{ASSET} WHERE a.id = ?1");
        let mut found = self.db(|db| {
            let row = db.query_row(&sql, [word(&r.asset_id)], detail).optional()?;
            row.ok_or(Fault::missing("errors.photo_unknown"))
        })?;
        found.places = self.shown_places(r.asset_id)?;
        Ok(found)
    }

    /// Ce que des photos ont en commun.
    pub fn describe(&self, r: &AssetIdsRequest) -> Result<SelectionDetail> {
        let ids = list(&r.asset_ids);
        self.db(|db| {
            known(db, &r.asset_ids)?;
            let sql = "SELECT sum(size_bytes), min(rating), max(rating), min(flag), max(flag),
                         min(note), max(note) FROM assets
                       WHERE id IN (SELECT value FROM json_each(?1))";
            let mut out = db.query_row(sql, [&ids], |r| {
                let (low, high): (u32, u32) = (r.get(1)?, r.get(2)?);
                let flags = (r.get::<_, Word<AssetFlag>>(3)?, r.get::<_, Word<_>>(4)?);
                let notes: (String, String) = (r.get(5)?, r.get(6)?);
                Ok(SelectionDetail {
                    count: 0,
                    total_bytes: r.get(0)?,
                    rating: (low == high).then_some(low),
                    flag: (flags.0.0 == flags.1.0).then_some(flags.0.0),
                    note: (notes.0 == notes.1).then_some(NoteText(notes.0)),
                    tags: Vec::new(),
                    collections: Vec::new(),
                    projects: Vec::new(),
                })
            })?;
            out.count = r.asset_ids.len() as u32;
            let sql =
                "SELECT t.id, t.name, count(*) FROM asset_tags x JOIN tags t ON t.id = x.tag_id
                       WHERE x.asset_id IN (SELECT value FROM json_each(?1))
                       GROUP BY t.id ORDER BY t.name_key LIMIT 1000";
            let mut q = db.prepare(sql)?;
            let rows = q.query_map([&ids], tag)?;
            out.tags = rows.collect::<rusqlite::Result<_>>()?;
            let sql = "SELECT collection_id, count(*) FROM collection_assets
                       WHERE asset_id IN (SELECT value FROM json_each(?1))
                       GROUP BY collection_id LIMIT 1000";
            let mut q = db.prepare(sql)?;
            let rows = q.query_map([&ids], |r| {
                Ok(CollectionCount {
                    collection_id: r.get::<_, Word<_>>(0)?.0,
                    count: r.get(1)?,
                })
            })?;
            out.collections = rows.collect::<rusqlite::Result<_>>()?;
            let sql = "SELECT project_id, count(*) FROM project_assets
                       WHERE asset_id IN (SELECT value FROM json_each(?1))
                       GROUP BY project_id LIMIT 1000";
            let mut q = db.prepare(sql)?;
            let rows = q.query_map([&ids], |r| {
                Ok(ProjectCount {
                    project_id: r.get::<_, Word<_>>(0)?.0,
                    count: r.get(1)?,
                })
            })?;
            out.projects = rows.collect::<rusqlite::Result<_>>()?;
            Ok(out)
        })
    }

    pub fn overview(&self, r: &LibraryOverviewRequest) -> Result<LibraryOverview> {
        let project = r.project_id;
        let groups = self.duplicates(project)?;
        self.db(|db| {
            let count = |view| -> Result<u32> {
                let filter = Filter::new(db, &everything(project, view))?;
                Ok(filter.count(db)? as u32)
            };
            let key = project.map(|p| word(&p));
            let sql = "SELECT count(*) FROM assets a WHERE a.removed_at IS NULL
                       AND a.source = 'available' AND NOT EXISTS (SELECT 1 FROM diagnostics d
                       WHERE d.asset_id = a.id AND d.version >= ?1) AND (?2 IS NULL OR EXISTS
                       (SELECT 1 FROM project_assets p WHERE p.asset_id = a.id
                       AND p.project_id = ?2))";
            let unanalyzed = db.query_row(sql, (MEASURE_VERSION, &key), |r| r.get(0))?;
            let number = |kind| groups.iter().filter(|g| g.kind == kind).count() as u32;
            let counts = LibraryCounts {
                all: count(LibraryView::All)?,
                last_import: count(LibraryView::LastImport)?,
                picked: count(LibraryView::Picked)?,
                rejected: count(LibraryView::Rejected)?,
                to_check: count(LibraryView::ToCheck)?,
                nobody_seen: count(LibraryView::NobodySeen)?,
                enlarged: count(LibraryView::Enlarged)?,
                missing: count(LibraryView::Missing)?,
                removed: count(LibraryView::Removed)?,
                unanalyzed,
                copies: number(DuplicateKind::Copies),
                similar: number(DuplicateKind::Similar),
                series: number(DuplicateKind::Series),
            };
            let sql = "SELECT t.id, t.name, count(*) FROM asset_tags x
                       JOIN tags t ON t.id = x.tag_id JOIN assets a ON a.id = x.asset_id
                       WHERE a.removed_at IS NULL AND (?1 IS NULL OR EXISTS
                       (SELECT 1 FROM project_assets p WHERE p.asset_id = a.id
                       AND p.project_id = ?1)) GROUP BY t.id ORDER BY t.name_key LIMIT 1000";
            let mut q = db.prepare_cached(sql)?;
            let tags = q.query_map([&key], tag)?;
            Ok(LibraryOverview {
                counts,
                folders: places::tree(db, project)?,
                collections: organize::collections(db, project)?,
                tags: tags.collect::<rusqlite::Result<_>>()?,
            })
        })
    }
}

fn tag(r: &Row<'_>) -> rusqlite::Result<TagCount> {
    Ok(TagCount {
        tag_id: r.get::<_, Word<_>>(0)?.0,
        name: ShortName(r.get(1)?),
        count: r.get(2)?,
    })
}
