//! Rangement : étoiles, choix, étiquettes, albums, projets, retrait. Tout s'annule,
//! sauf l'effacement définitif du catalogue. Aucun fichier de l'utilisateur n'est touché.

use std::collections::BTreeSet;
use std::fs;

use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Row, params_from_iter};
use tp_protocol::common::*;
use tp_protocol::library::*;

use crate::db::{Word, list, word};
use crate::fault::{Fault, Result};
use crate::jobs::OVER;
use crate::library::{Filter, everything, known};
use crate::time::{now_ms, text};
use crate::words::fold;
use crate::{Inner, lock, places};

/// Derniers rangements que l'on peut encore annuler.
const REMEMBERED: usize = 50;

/// Instructions qui remettent l'état d'avant.
#[derive(Default)]
pub struct Undo {
    id: Option<ChangeId>,
    steps: Vec<(String, Vec<Value>)>,
    /// Photos dont les mots cherchés sont à refaire.
    words: BTreeSet<String>,
    /// Photos modifiées, chacune comptée une fois.
    changed: BTreeSet<String>,
}

impl Undo {
    pub fn push(&mut self, changed: String, sql: &str, values: Vec<Value>) {
        self.steps.push((sql.to_owned(), values));
        self.changed.insert(changed);
    }
}

const IDS: &str = "(SELECT value FROM json_each(?1))";

fn ids(db: &Connection, sql: &str, values: &[Value]) -> Result<Vec<String>> {
    let mut q = db.prepare_cached(sql)?;
    let rows = q.query_map(params_from_iter(values), |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Donne une valeur à une colonne. L'annulation ne touche que ce qui n'a pas rechangé depuis.
fn set(
    db: &Connection,
    undo: &mut Undo,
    assets: &str,
    column: &str,
    new: Value,
    only: &str,
) -> Result<()> {
    let sql = format!(
        "SELECT id, {column} FROM assets WHERE id IN {IDS} AND {column} IS NOT ?2 AND {only}"
    );
    let mut q = db.prepare_cached(&sql)?;
    let rows = q.query_map((assets, &new), |r| Ok((r.get(0)?, r.get(1)?)))?;
    let mut before: Vec<(Value, Vec<String>)> = Vec::new();
    for row in rows {
        let (id, old): (String, Value) = row?;
        match before.iter_mut().find(|b| b.0 == old) {
            Some(b) => b.1.push(id),
            None => before.push((old, vec![id])),
        }
    }
    for (old, ids) in before {
        let sql = format!("UPDATE assets SET {column} = ?2 WHERE id IN {IDS} AND {column} IS ?3");
        db.execute(&sql, (list(&ids), &new, &old))?;
        undo.steps
            .push((sql, vec![list(&ids).into(), old, new.clone()]));
        undo.changed.extend(ids);
    }
    Ok(())
}

/// Range des photos dans un album, un projet ou une étiquette, ou les en sort.
fn member(
    db: &Connection,
    undo: &mut Undo,
    (table, column): (&str, &str),
    owner: String,
    assets: &str,
    inside: bool,
) -> Result<Vec<String>> {
    let present = format!("SELECT asset_id FROM {table} WHERE {column} = ?2");
    let not = if inside { "NOT" } else { "" };
    let sql = format!("SELECT value FROM json_each(?1) WHERE value {not} IN ({present})");
    let moved = ids(db, &sql, &[assets.to_owned().into(), owner.clone().into()])?;
    let dated = table != "asset_tags";
    let (date, now) = if dated {
        (", added_at", ", ?3")
    } else {
        ("", "")
    };
    let add = format!(
        "INSERT OR IGNORE INTO {table}({column}, asset_id{date})
         SELECT ?2, value{now} FROM json_each(?1)"
    );
    let drop = format!("DELETE FROM {table} WHERE {column} = ?2 AND asset_id IN {IDS}");
    let mut with_date: Vec<Value> = vec![list(&moved).into(), owner.clone().into()];
    let without = with_date.clone();
    if dated {
        with_date.push(now_ms().into());
    }
    let (run, back) = if inside {
        ((&add, with_date), (&drop, without))
    } else {
        ((&drop, without), (&add, with_date))
    };
    if !moved.is_empty() {
        db.execute(run.0, params_from_iter(&run.1))?;
        undo.steps.push((back.0.clone(), back.1));
        undo.changed.extend(moved.iter().cloned());
    }
    Ok(moved)
}

/// Critères d'un album dynamique ; `None` pour un album rempli à la main.
pub fn collection_query(db: &Connection, id: CollectionId) -> Result<Option<AssetQuery>> {
    let sql = "SELECT query_json FROM collections WHERE id = ?1 AND removed_at IS NULL";
    let row: Option<Option<String>> = db.query_row(sql, [word(&id)], |r| r.get(0)).optional()?;
    let saved = row.ok_or(Fault::missing("errors.album_unknown"))?;
    Ok(saved.map(|t| serde_json::from_str(&t)).transpose()?)
}

const COLLECTION: &str = "SELECT id, project_id, name, kind, query_json, version
    FROM collections WHERE removed_at IS NULL";

fn collection(r: &Row<'_>) -> rusqlite::Result<Collection> {
    let saved: Option<String> = r.get(4)?;
    Ok(Collection {
        collection_id: r.get::<_, Word<_>>(0)?.0,
        project_id: r.get::<_, Option<Word<_>>>(1)?.map(|w| w.0),
        name: ShortName(r.get(2)?),
        kind: r.get::<_, Word<_>>(3)?.0,
        query: saved.and_then(|t| serde_json::from_str(&t).ok()),
        version: r.get(5)?,
        photo_count: 0,
    })
}

fn counted(db: &Connection, mut c: Collection, project: Option<ProjectId>) -> Result<Collection> {
    let mut q = everything(project, LibraryView::All);
    q.collection_id = Some(c.collection_id);
    c.photo_count = Filter::new(db, &q)?.count(db)?;
    Ok(c)
}

/// Albums visibles : ceux de toute la bibliothèque, et ceux du projet ouvert.
pub fn collections(db: &Connection, project: Option<ProjectId>) -> Result<Vec<Collection>> {
    let sql = format!("{COLLECTION} AND (project_id IS NULL OR project_id = ?1) LIMIT 1000");
    let mut q = db.prepare_cached(&sql)?;
    let rows = q.query_map([project.map(|p| word(&p))], collection)?;
    let all: Vec<_> = rows.collect::<rusqlite::Result<_>>()?;
    let mut all: Vec<Collection> = all
        .into_iter()
        .map(|c| counted(db, c, project))
        .collect::<Result<_>>()?;
    all.sort_by_cached_key(|c| crate::words::sort_key(&c.name.0));
    Ok(all)
}

const PROJECT: &str = "SELECT p.id, p.name, p.note, p.version, p.archived_at IS NOT NULL,
    (SELECT count(*) FROM project_assets x JOIN assets a ON a.id = x.asset_id
     WHERE x.project_id = p.id AND a.removed_at IS NULL), p.created_at, p.updated_at
    FROM projects p";

fn project(r: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        project_id: r.get::<_, Word<_>>(0)?.0,
        name: ShortName(r.get(1)?),
        note: NoteText(r.get(2)?),
        version: r.get(3)?,
        archived: r.get(4)?,
        photo_count: r.get(5)?,
        created_at: text(r.get(6)?),
        updated_at: text(r.get(7)?),
    })
}

pub fn read_project(db: &Connection, id: ProjectId) -> Result<Project> {
    let sql = format!("{PROJECT} WHERE p.id = ?1");
    let row = db.query_row(&sql, [word(&id)], project).optional()?;
    row.ok_or(Fault::missing("errors.project_unknown"))
}

pub fn add_to_project(db: &Connection, project: ProjectId, asset: AssetId) -> Result<()> {
    db.execute(
        "INSERT OR IGNORE INTO project_assets(project_id, asset_id, added_at) VALUES (?1, ?2, ?3)",
        (word(&project), word(&asset), now_ms()),
    )?;
    Ok(())
}

impl Inner {
    /// Fait un rangement en une fois, et retient comment l'annuler.
    pub fn arrange(
        &self,
        run: impl FnOnce(&Connection, &mut Undo) -> Result<()>,
    ) -> Result<ChangeReceipt> {
        let mut undo = Undo::default();
        self.transaction(|db| {
            run(db, &mut undo)?;
            for id in &undo.words {
                places::index(db, id)?;
            }
            Ok(())
        })?;
        let changed = undo.changed.len() as u32;
        if undo.steps.is_empty() {
            return Ok(ChangeReceipt {
                change_id: None,
                changed,
            });
        }
        let id = ChangeId::random();
        undo.id = Some(id);
        let mut all = lock(&self.undo);
        all.push(undo);
        let extra = all.len().saturating_sub(REMEMBERED);
        all.drain(..extra);
        drop(all);
        self.touch();
        Ok(ChangeReceipt {
            change_id: Some(id),
            changed,
        })
    }

    pub fn undo_change(&self, r: &LibraryUndoRequest) -> Result<Empty> {
        let mut all = lock(&self.undo);
        let at = all.iter().position(|u| u.id == Some(r.change_id));
        let undo = at.map(|i| all.remove(i));
        let undo = undo.ok_or(Fault::missing("errors.undo_expired"))?;
        drop(all);
        self.transaction(|db| {
            for (sql, values) in undo.steps.iter().rev() {
                db.execute(sql, params_from_iter(values))?;
            }
            for id in &undo.words {
                places::index(db, id)?;
            }
            Ok(())
        })?;
        self.touch();
        self.redraw_thumbs();
        Ok(Empty {})
    }

    pub fn annotate(&self, r: &AssetAnnotateRequest) -> Result<ChangeReceipt> {
        let assets = list(&r.asset_ids);
        self.arrange(|db, undo| {
            known(db, &r.asset_ids)?;
            if let Some(rating) = r.rating {
                set(db, undo, &assets, "rating", i64::from(rating).into(), "1")?;
            }
            if let Some(flag) = r.flag {
                set(db, undo, &assets, "flag", word(&flag).into(), "1")?;
            }
            if let Some(note) = &r.note {
                set(db, undo, &assets, "note", note.0.clone().into(), "1")?;
                undo.words = undo.changed.clone();
            }
            Ok(())
        })
    }

    pub fn tag_assets(&self, r: &AssetTagsRequest) -> Result<ChangeReceipt> {
        let assets = list(&r.asset_ids);
        self.arrange(|db, undo| {
            known(db, &r.asset_ids)?;
            let mut tags = Vec::new();
            for name in &r.add {
                let name = name.0.trim();
                let sql = "INSERT OR IGNORE INTO tags(id, name, name_key) VALUES (?1, ?2, ?3)";
                db.execute(sql, (word(&TagId::random()), name, fold(name)))?;
                let sql = "SELECT id FROM tags WHERE name_key = ?1";
                let id: String = db.query_row(sql, [fold(name)], |r| r.get(0))?;
                tags.push((id, true));
            }
            tags.extend(r.remove.iter().map(|t| (word(t), false)));
            for (tag, inside) in tags {
                let table = ("asset_tags", "tag_id");
                member(db, undo, table, tag, &assets, inside)?;
            }
            undo.words = undo.changed.clone();
            Ok(())
        })
    }

    pub fn put_in_collection(&self, r: &AssetCollectionsRequest) -> Result<ChangeReceipt> {
        let assets = list(&r.asset_ids);
        self.arrange(|db, undo| {
            known(db, &r.asset_ids)?;
            if collection_query(db, r.collection_id)?.is_some() {
                return Err(Fault::invalid("errors.smart_album"));
            }
            let sql = "SELECT project_id FROM collections WHERE id = ?1";
            let owner: Option<String> =
                db.query_row(sql, [word(&r.collection_id)], |r| r.get(0))?;
            let table = ("collection_assets", "collection_id");
            member(db, undo, table, word(&r.collection_id), &assets, r.member)?;
            // Un album de projet ne montre que des photos de ce projet.
            if let (Some(project), true) = (owner, r.member) {
                let table = ("project_assets", "project_id");
                member(db, undo, table, project, &assets, true)?;
            }
            Ok(())
        })
    }

    pub fn put_in_project(&self, r: &AssetProjectsRequest) -> Result<ChangeReceipt> {
        let assets = list(&r.asset_ids);
        self.arrange(|db, undo| {
            known(db, &r.asset_ids)?;
            read_project(db, r.project_id)?;
            let table = ("project_assets", "project_id");
            member(db, undo, table, word(&r.project_id), &assets, r.member)?;
            Ok(())
        })
    }

    /// Masque des photos, ou les remet. Leur note et leurs résultats restent.
    pub fn remove_assets(&self, r: &AssetIdsRequest, removed: bool) -> Result<ChangeReceipt> {
        let assets = list(&r.asset_ids);
        self.arrange(|db, undo| {
            known(db, &r.asset_ids)?;
            let (value, only) = if removed {
                (now_ms().into(), "removed_at IS NULL")
            } else {
                (Value::Null, "1")
            };
            set(db, undo, &assets, "removed_at", value, only)
        })
    }

    /// Efface du catalogue des photos déjà retirées. Définitif ; l'original n'est pas touché.
    pub fn purge_assets(&self, r: &AssetIdsRequest) -> Result<ChangeReceipt> {
        let assets = list(&r.asset_ids);
        let artifacts = format!("(SELECT id FROM artifacts WHERE asset_id IN {IDS})");
        let (files, masks, received) = self.transaction(|db| {
            known(db, &r.asset_ids)?;
            let count = |sql: &str| -> Result<u32> {
                let sql = format!("SELECT count(*) FROM {sql}");
                Ok(db.query_row(&sql, [&assets], |r| r.get(0))?)
            };
            if count(&format!("assets WHERE id IN {IDS} AND removed_at IS NULL"))? > 0 {
                return Err(Fault::invalid("errors.not_removed"));
            }
            let busy = format!(
                "jobs WHERE state NOT IN {OVER} AND (asset_id IN {IDS} OR id IN
                 (SELECT job_id FROM exports WHERE artifact_id IN {artifacts}))"
            );
            if count(&busy)? > 0 {
                return Err(Fault::invalid("errors.photo_busy"));
            }
            let list = |sql: &str| ids(db, &format!("{sql} IN {IDS}"), &[assets.clone().into()]);
            let files = list("SELECT id FROM artifacts WHERE asset_id")?;
            let mut masks =
                list("SELECT mask_sha256 FROM people WHERE mask_sha256 IS NOT NULL AND asset_id")?;
            masks.extend(list(
                "SELECT mask_sha256 FROM coverage WHERE mask_sha256 IS NOT NULL AND asset_id",
            )?);
            // Les dépenses restent au registre ; l'image reçue et le plan s'en vont.
            let received = list("SELECT id FROM provider_tasks WHERE asset_id")?;
            for sql in [
                format!("UPDATE provider_tasks SET body = '{{}}' WHERE asset_id IN {IDS}"),
                format!("UPDATE exports SET guard_id = NULL WHERE artifact_id IN {artifacts}"),
                format!(
                    "DELETE FROM reviews WHERE guard_id IN
                     (SELECT id FROM guards WHERE artifact_id IN {artifacts})"
                ),
                format!("DELETE FROM guards WHERE artifact_id IN {artifacts}"),
                format!("DELETE FROM exports WHERE artifact_id IN {artifacts}"),
                format!("DELETE FROM jobs WHERE asset_id IN {IDS}"),
                format!("UPDATE jobs SET artifact_id = NULL WHERE artifact_id IN {artifacts}"),
                format!("DELETE FROM artifacts WHERE asset_id IN {IDS}"),
                format!("DELETE FROM asset_tags WHERE asset_id IN {IDS}"),
                format!("DELETE FROM collection_assets WHERE asset_id IN {IDS}"),
                format!("DELETE FROM project_assets WHERE asset_id IN {IDS}"),
                format!("DELETE FROM diagnostics WHERE asset_id IN {IDS}"),
                format!("DELETE FROM cohort_members WHERE asset_id IN {IDS}"),
                format!("DELETE FROM coverage WHERE asset_id IN {IDS}"),
                format!("DELETE FROM people WHERE asset_id IN {IDS}"),
                format!("DELETE FROM asset_locations WHERE asset_id IN {IDS}"),
                format!("DELETE FROM variants WHERE asset_id IN {IDS}"),
                format!("UPDATE revisions SET parent_id = NULL WHERE asset_id IN {IDS}"),
                format!("DELETE FROM revisions WHERE asset_id IN {IDS}"),
                format!("DELETE FROM assets WHERE id IN {IDS}"),
            ] {
                db.execute(&sql, [&assets])?;
            }
            db.execute(
                "DELETE FROM tags WHERE id NOT IN (SELECT tag_id FROM asset_tags)",
                [],
            )?;
            places::prune_folders(db)?;
            Ok((files, masks, received))
        })?;
        self.forget_masks(masks)?;
        self.forget_received(received);
        // Une annulation pourrait citer des photos qui n'existent plus.
        lock(&self.undo).clear();
        for id in &r.asset_ids {
            let _ = fs::remove_file(self.folders.thumb(*id));
        }
        for id in files {
            let _ = fs::remove_file(self.folders.work.join("store").join(format!("{id}.tpr")));
        }
        self.touch();
        Ok(ChangeReceipt {
            change_id: None,
            changed: r.asset_ids.len() as u32,
        })
    }

    /// Retient que ces photos ne sont pas des doublons.
    pub fn dismiss_duplicates(&self, r: &AssetIdsRequest) -> Result<ChangeReceipt> {
        let mut all = r.asset_ids.clone();
        all.sort();
        let members = list(&all);
        self.arrange(|db, undo| {
            known(db, &all)?;
            let sql = "SELECT count(*) FROM dismissed WHERE members = ?1";
            if db.query_row(sql, [&members], |r| r.get::<_, u32>(0))? == 0 {
                let sql = "INSERT INTO dismissed(members, created_at) VALUES (?1, ?2)";
                db.execute(sql, (&members, now_ms()))?;
                let back = "DELETE FROM dismissed WHERE members = ?1";
                undo.steps.push((back.into(), vec![members.clone().into()]));
                undo.changed.extend(all.iter().map(word));
            }
            Ok(())
        })
    }

    pub fn create_project(&self, r: &ProjectCreateRequest) -> Result<Project> {
        let id = ProjectId::random();
        let made = self.db(|db| {
            db.execute(
                "INSERT INTO projects(id, name, note, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?4)",
                (word(&id), r.name.0.trim(), &r.note.0, now_ms()),
            )?;
            read_project(db, id)
        })?;
        self.touch_projects();
        Ok(made)
    }

    pub fn list_projects(&self, r: &ProjectListRequest) -> Result<ProjectListResponse> {
        let sql = format!(
            "{PROJECT} WHERE (p.archived_at IS NOT NULL) = ?1
             ORDER BY p.updated_at DESC, p.seq DESC LIMIT 1000"
        );
        self.db(|db| {
            let mut q = db.prepare(&sql)?;
            let rows = q.query_map([r.archived], project)?;
            Ok(ProjectListResponse {
                items: rows.collect::<rusqlite::Result<_>>()?,
            })
        })
    }

    /// Refuse une demande fondée sur un état dépassé.
    fn change_project(
        &self,
        id: ProjectId,
        version: u32,
        set: &str,
        v: &[Value],
    ) -> Result<Project> {
        let sql = format!(
            "UPDATE projects SET {set}, version = version + 1, updated_at = ?2 WHERE id = ?1"
        );
        let mut values: Vec<Value> = vec![word(&id).into(), now_ms().into()];
        values.extend_from_slice(v);
        let changed = self.transaction(|db| {
            if read_project(db, id)?.version != version {
                return Err(Fault::invalid("errors.changed_meanwhile"));
            }
            db.execute(&sql, params_from_iter(&values))?;
            read_project(db, id)
        })?;
        self.touch_projects();
        Ok(changed)
    }

    pub fn update_project(&self, r: &ProjectUpdateRequest) -> Result<Project> {
        let values = [r.name.0.trim().to_owned().into(), r.note.0.clone().into()];
        let set = "name = ?3, note = ?4";
        self.change_project(r.project_id, r.expected_version, set, &values)
    }

    pub fn archive_project(&self, r: &ProjectArchiveRequest) -> Result<Project> {
        let at = if r.archived {
            now_ms().into()
        } else {
            Value::Null
        };
        let set = "archived_at = ?3";
        self.change_project(r.project_id, r.expected_version, set, &[at])
    }

    pub fn create_collection(&self, r: &CollectionCreateRequest) -> Result<Collection> {
        let id = CollectionId::random();
        let kind = if r.query.is_some() { "smart" } else { "manual" };
        let saved = r.query.as_ref().map(serde_json::to_string).transpose()?;
        let made = self.transaction(|db| {
            if let Some(p) = r.project_id {
                read_project(db, p)?;
            }
            db.execute(
                "INSERT INTO collections(id, project_id, name, kind, query_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                (
                    word(&id),
                    r.project_id.map(|p| word(&p)),
                    r.name.0.trim(),
                    kind,
                    saved,
                    now_ms(),
                ),
            )?;
            read_collection(db, id, 1)
        })?;
        self.touch();
        Ok(made)
    }

    pub fn update_collection(&self, r: &CollectionUpdateRequest) -> Result<Collection> {
        let changed = self.transaction(|db| {
            let now = read_collection(db, r.collection_id, r.expected_version)?;
            if r.query.is_some() && now.kind == CollectionKind::Manual {
                return Err(Fault::invalid("errors.manual_album"));
            }
            let saved = r.query.as_ref().map(serde_json::to_string).transpose()?;
            db.execute(
                "UPDATE collections SET name = ?2, query_json = coalesce(?3, query_json),
                   version = version + 1 WHERE id = ?1",
                (word(&r.collection_id), r.name.0.trim(), saved),
            )?;
            read_collection(db, r.collection_id, r.expected_version + 1)
        })?;
        self.touch();
        Ok(changed)
    }

    pub fn remove_collection(&self, r: &CollectionRemoveRequest) -> Result<ChangeReceipt> {
        let id = word(&r.collection_id);
        self.arrange(|db, undo| {
            read_collection(db, r.collection_id, r.expected_version)?;
            let sql = "UPDATE collections SET removed_at = ?2 WHERE id = ?1";
            db.execute(sql, (&id, now_ms()))?;
            undo.steps
                .push((sql.into(), vec![id.clone().into(), Value::Null]));
            Ok(())
        })
    }
}

fn read_collection(db: &Connection, id: CollectionId, version: u32) -> Result<Collection> {
    let sql = format!("{COLLECTION} AND id = ?1");
    let row = db.query_row(&sql, [word(&id)], collection).optional()?;
    let found = row.ok_or(Fault::missing("errors.album_unknown"))?;
    if found.version != version {
        return Err(Fault::invalid("errors.changed_meanwhile"));
    }
    let project = found.project_id;
    counted(db, found, project)
}
