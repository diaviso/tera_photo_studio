//! Où sont les originaux : dossiers, emplacements, présence sur le disque.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use rusqlite::{Connection, OptionalExtension};
use tp_protocol::commands::AssetStatus;
use tp_protocol::common::*;
use tp_protocol::library::{AssetPlace, FolderNode};

use crate::Inner;
use crate::db::{Word, list, word};
use crate::fault::{Fault, Result};
use crate::time::now_ms;
use crate::words::{fold, sort_key};

/// Dossiers dont le nom sert à la recherche, en partant de la photo.
const SEARCHED: usize = 3;

pub fn modified(meta: &fs::Metadata) -> i64 {
    let since = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    since.map_or(0, |d| d.as_millis() as i64)
}

/// Nom d'un fichier dans un chemin.
pub fn name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Windows ne distingue pas les majuscules dans un chemin.
pub fn path_key(path: &str) -> String {
    path.to_lowercase()
}

/// Nom d'un dossier. Pour une racine : « D: » ou « \\serveur\partage ».
fn folder_name(path: &Path) -> String {
    if let Some(name) = path.file_name() {
        return crate::names::display(&name.to_string_lossy()).0;
    }
    let text = path.to_string_lossy();
    let short = match text.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned(),
    };
    crate::names::display(short.trim_end_matches('\\')).0
}

/// Rang du dossier d'une photo. Le crée avec ses parents s'il est nouveau.
fn folder(db: &Connection, path: &Path) -> rusqlite::Result<i64> {
    let text = path.to_string_lossy();
    let key = path_key(&text);
    let sql = "SELECT seq FROM folders WHERE path_key = ?1";
    let known = db.prepare_cached(sql)?.query_row([&key], |r| r.get(0));
    if let Some(seq) = known.optional()? {
        return Ok(seq);
    }
    let parent = path.parent().map(|p| folder(db, p)).transpose()?;
    db.execute(
        "INSERT INTO folders(id, parent, path, path_key, name) VALUES (?1, ?2, ?3, ?4, ?5)",
        (
            word(&FolderId::random()),
            parent,
            text,
            key,
            folder_name(path),
        ),
    )?;
    Ok(db.last_insert_rowid())
}

/// Ce que l'on sait d'un fichier lu en entier.
pub struct Found<'a> {
    pub path: &'a str,
    pub identity: &'a str,
    pub bytes: u64,
    pub modified_ms: i64,
}

/// Note qu'une photo se trouve à cet endroit.
pub fn locate(db: &Connection, asset: AssetId, f: &Found<'_>) -> Result<()> {
    let folder = Path::new(f.path)
        .parent()
        .map(|p| folder(db, p))
        .transpose()?;
    let key = path_key(f.path);
    let sql = "SELECT asset_id FROM asset_locations WHERE path_key = ?1 AND asset_id <> ?2";
    let before: Option<String> = db
        .query_row(sql, (&key, word(&asset)), |r| r.get(0))
        .optional()?;
    db.execute(
        "INSERT INTO asset_locations(asset_id, path, path_key, file_name, file_identity,
           size_bytes, modified_ms, last_verified, folder)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(path_key) DO UPDATE SET asset_id = ?1, path = ?2, file_name = ?4,
           file_identity = ?5, size_bytes = ?6, modified_ms = ?7, last_verified = ?8,
           folder = ?9, present = 1",
        (
            word(&asset),
            f.path,
            &key,
            crate::names::display(name(f.path)).0,
            f.identity,
            f.bytes,
            f.modified_ms,
            now_ms(),
            folder,
        ),
    )?;
    // Un fichier d'un autre contenu a pris la place d'une photo connue.
    if let Some(id) = before {
        let sql = "UPDATE assets SET source = 'missing' WHERE id = ?1
                   AND NOT EXISTS (SELECT 1 FROM asset_locations WHERE asset_id = ?1)";
        db.execute(sql, [&id])?;
        index(db, &id)?;
    }
    // La photo a été retrouvée ici : on oublie les endroits où elle n'est plus.
    let sql = "DELETE FROM asset_locations WHERE asset_id = ?1 AND NOT present";
    db.execute(sql, [word(&asset)])?;
    let sql = "UPDATE assets SET source = 'available' WHERE id = ?1";
    db.execute(sql, [word(&asset)])?;
    index(db, &word(&asset))?;
    Ok(())
}

/// Refait le nom montré et les mots cherchés d'une photo.
pub fn index(db: &Connection, asset: &str) -> rusqlite::Result<()> {
    let sql = "SELECT l.file_name, l.path FROM asset_locations l
               WHERE l.asset_id = ?1 ORDER BY l.present DESC, l.seq";
    let mut query = db.prepare_cached(sql)?;
    let places = query.query_map([asset], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let places: Vec<(String, String)> = places.collect::<rusqlite::Result<_>>()?;
    let Some((shown, _)) = places.first().cloned() else {
        return Ok(());
    };
    let sql = "SELECT t.name FROM asset_tags x JOIN tags t ON t.id = x.tag_id
               WHERE x.asset_id = ?1 ORDER BY t.name_key";
    let mut query = db.prepare_cached(sql)?;
    let tags = query.query_map([asset], |r| r.get::<_, String>(0))?;
    let mut words: Vec<String> = tags.collect::<rusqlite::Result<_>>()?;
    for (name, path) in places {
        let parents = Path::new(&path).ancestors().skip(1).take(SEARCHED);
        words.extend(parents.filter_map(|p| Some(p.file_name()?.to_string_lossy().into_owned())));
        words.push(name);
    }
    let sql = "SELECT note, coalesce(camera, '') FROM assets WHERE id = ?1";
    let (note, camera): (String, String) = db
        .prepare_cached(sql)?
        .query_row([asset], |r| Ok((r.get(0)?, r.get(1)?)))?;
    words.extend([note, camera]);
    // Un séparateur qu'on ne peut pas saisir : un mot ne déborde pas sur le suivant.
    let search = fold(&words.join("\n"));
    db.prepare_cached("UPDATE assets SET name = ?2, name_key = ?3, search = ?4 WHERE id = ?1")?
        .execute((asset, &shown, sort_key(&shown), search))?;
    Ok(())
}

/// Migration 2 : range les photos de la version 0.1 dans leurs dossiers.
pub fn fill(db: &Connection) -> rusqlite::Result<()> {
    let mut query = db.prepare("SELECT seq, path FROM asset_locations")?;
    let rows = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let rows: Vec<(i64, String)> = rows.collect::<rusqlite::Result<_>>()?;
    for (seq, path) in rows {
        if let Some(parent) = Path::new(&path).parent() {
            let folder = folder(db, parent)?;
            let sql = "UPDATE asset_locations SET folder = ?2 WHERE seq = ?1";
            db.execute(sql, (seq, folder))?;
        }
    }
    let mut query = db.prepare("SELECT id FROM assets")?;
    let ids = query.query_map([], |r| r.get::<_, String>(0))?;
    let ids: Vec<String> = ids.collect::<rusqlite::Result<_>>()?;
    ids.iter().try_for_each(|id| index(db, id))
}

/// Retire les dossiers qui ne contiennent plus aucune photo connue.
pub fn prune_folders(db: &Connection) -> rusqlite::Result<()> {
    let sql = "DELETE FROM folders WHERE seq NOT IN (SELECT folder FROM asset_locations
               WHERE folder IS NOT NULL) AND seq NOT IN (SELECT parent FROM folders
               WHERE parent IS NOT NULL)";
    while db.execute(sql, [])? > 0 {}
    Ok(())
}

/// Arborescence des dossiers utiles : ceux qui contiennent des photos ou se divisent.
pub fn tree(db: &Connection, project: Option<ProjectId>) -> Result<Vec<FolderNode>> {
    struct Node {
        id: FolderId,
        parent: Option<i64>,
        name: String,
        photos: HashSet<i64>,
        direct: bool,
        children: u32,
    }
    let mut query = db.prepare("SELECT seq, id, parent, name FROM folders")?;
    let rows = query.query_map([], |r| {
        let node = Node {
            id: r.get::<_, Word<_>>(1)?.0,
            parent: r.get(2)?,
            name: r.get(3)?,
            photos: HashSet::new(),
            direct: false,
            children: 0,
        };
        Ok((r.get::<_, i64>(0)?, node))
    })?;
    let mut nodes: HashMap<i64, Node> = rows.collect::<rusqlite::Result<_>>()?;
    let sql = "SELECT l.folder, a.seq FROM asset_locations l JOIN assets a ON a.id = l.asset_id
               WHERE l.folder IS NOT NULL AND a.removed_at IS NULL AND (?1 IS NULL OR EXISTS
               (SELECT 1 FROM project_assets p WHERE p.asset_id = a.id AND p.project_id = ?1))";
    let mut query = db.prepare(sql)?;
    let mut rows = query.query([project.map(|p| word(&p))])?;
    while let Some(row) = rows.next()? {
        let (folder, photo): (i64, i64) = (row.get(0)?, row.get(1)?);
        let mut at = Some(folder);
        while let Some(node) = at.and_then(|seq| nodes.get_mut(&seq)) {
            node.direct |= at == Some(folder);
            node.photos.insert(photo);
            at = node.parent;
        }
    }
    nodes.retain(|_, n| !n.photos.is_empty());
    let parents: Vec<i64> = nodes.values().filter_map(|n| n.parent).collect();
    for seq in parents {
        if let Some(parent) = nodes.get_mut(&seq) {
            parent.children += 1;
        }
    }
    // Un dossier qui n'a qu'un sous-dossier et aucune photo n'apprend rien : on le saute.
    let useful = |n: &Node| n.direct || n.children > 1;
    let shown_parent = |n: &Node| {
        let mut at = n.parent;
        while let Some(node) = at.and_then(|seq| nodes.get(&seq)) {
            if useful(node) {
                return Some(node.id);
            }
            at = node.parent;
        }
        None
    };
    let mut out: BTreeMap<(String, i64), FolderNode> = BTreeMap::new();
    for (seq, n) in nodes.iter().filter(|(_, n)| useful(n)) {
        out.insert(
            (sort_key(&n.name), *seq),
            FolderNode {
                folder_id: n.id,
                parent_id: shown_parent(n),
                name: DisplayText(n.name.clone()),
                count: n.photos.len() as u32,
            },
        );
    }
    Ok(out.into_values().take(5000).collect())
}

pub struct Place {
    pub path: String,
    pub bytes: u64,
    pub modified_ms: i64,
}

impl Inner {
    /// Emplacements d'une photo, ceux où elle a été vue en dernier d'abord.
    pub fn places(&self, asset: AssetId) -> Result<Vec<Place>> {
        let sql = "SELECT path, size_bytes, modified_ms FROM asset_locations
                   WHERE asset_id = ?1 ORDER BY present DESC, seq";
        self.db(|db| {
            let mut q = db.prepare_cached(sql)?;
            let rows = q.query_map([word(&asset)], |r| {
                Ok(Place {
                    path: r.get(0)?,
                    bytes: r.get(1)?,
                    modified_ms: r.get(2)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// Emplacements montrés à l'utilisateur, sans leur chemin.
    pub fn shown_places(&self, asset: AssetId) -> Result<Vec<AssetPlace>> {
        let show = |p: Place| AssetPlace {
            folder_name: DisplayText(Path::new(&p.path).parent().map_or("?".into(), folder_name)),
            file_name: crate::names::display(name(&p.path)),
            available: status(&p) == AssetStatus::Available,
        };
        Ok(self
            .places(asset)?
            .into_iter()
            .take(100)
            .map(show)
            .collect())
    }

    /// Regarde si les originaux sont encore là, sans les lire. Le catalogue retient la réponse.
    pub fn check_sources(&self, assets: &[AssetId]) -> Result<HashMap<AssetId, AssetStatus>> {
        let sql = "SELECT l.seq, l.asset_id, l.path, l.size_bytes, l.modified_ms, l.present,
                     a.source FROM asset_locations l JOIN assets a ON a.id = l.asset_id
                   WHERE l.asset_id IN (SELECT value FROM json_each(?1)) ORDER BY l.seq";
        // Une photo sans aucun emplacement connu est introuvable : l'import l'a déjà noté.
        type Row = (i64, AssetId, Place, bool, AssetStatus);
        let rows: Vec<Row> = self.db(|db| {
            let mut q = db.prepare_cached(sql)?;
            let rows = q.query_map([list(assets)], |r| {
                let place = Place {
                    path: r.get(2)?,
                    bytes: r.get(3)?,
                    modified_ms: r.get(4)?,
                };
                let asset = r.get::<_, Word<_>>(1)?.0;
                Ok((
                    r.get(0)?,
                    asset,
                    place,
                    r.get(5)?,
                    r.get::<_, Word<_>>(6)?.0,
                ))
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })?;
        let mut before = HashMap::new();
        let mut now: HashMap<AssetId, AssetStatus> = HashMap::new();
        let mut moved = Vec::new();
        for (seq, asset, place, present, source) in rows {
            before.insert(asset, source);
            let found = status(&place);
            if (found == AssetStatus::Available) != present {
                moved.push((seq, !present));
            }
            let best = now.entry(asset).or_insert(AssetStatus::Missing);
            if found == AssetStatus::Available || *best == AssetStatus::Missing {
                *best = found;
            }
        }
        let changed: Vec<_> = now
            .iter()
            .filter(|(a, s)| before.get(a) != Some(s))
            .collect();
        if !changed.is_empty() || !moved.is_empty() {
            self.transaction(|db| {
                for (seq, present) in &moved {
                    let sql = "UPDATE asset_locations SET present = ?2 WHERE seq = ?1";
                    db.execute(sql, (seq, present))?;
                }
                for (asset, status) in &changed {
                    let sql = "UPDATE assets SET source = ?2 WHERE id = ?1";
                    db.execute(sql, (word(asset), word(status)))?;
                }
                Ok(())
            })?;
            self.touch();
        }
        Ok(now)
    }

    /// Tous les originaux, par paquets.
    pub fn check_all_sources(&self) -> Result<()> {
        let ids: Vec<AssetId> = self.db(|db| {
            let mut q = db.prepare("SELECT id FROM assets ORDER BY seq DESC")?;
            let rows = q.query_map([], |r| Ok(r.get::<_, Word<_>>(0)?.0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })?;
        for some in ids.chunks(500) {
            if self.stopping() {
                break;
            }
            self.check_sources(some)?;
        }
        Ok(())
    }

    /// Montre l'original dans l'Explorateur.
    pub fn reveal_asset(&self, asset: AssetId) -> Result<Empty> {
        let places = self.places(asset)?;
        if places.is_empty() {
            return Err(Fault::missing("errors.photo_unknown"));
        }
        let found = places.iter().find(|p| Path::new(&p.path).exists());
        let found = found.ok_or(Fault::missing("errors.source_missing"))?;
        self.host.reveal(Path::new(&found.path));
        Ok(Empty {})
    }
}

fn status(p: &Place) -> AssetStatus {
    match fs::metadata(&p.path) {
        Ok(m) if m.len() == p.bytes && modified(&m) == p.modified_ms => AssetStatus::Available,
        Ok(_) => AssetStatus::Changed,
        Err(_) => AssetStatus::Missing,
    }
}
