//! Retouche d'une photo : recette courante, historique, présence de personnes.
//! Une recette enregistrée ne change plus ; chaque modification en crée une autre.

use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension};
use tp_protocol::adjustments::Adjustments;
use tp_protocol::commands::*;
use tp_protocol::common::*;
use tp_protocol::identity::PolicyAction;
use tp_protocol::recipe::*;

use crate::Inner;
use crate::commands::{next, position};
use crate::db::{Word, list, word};
use crate::fault::{Fault, Result};
use crate::policy::{Checked, MAX_RECIPE, Rules, key, settings};
use crate::time::{now_ms, text};
use crate::upscale::digest;

/// Réglages cités pour une étape de l'historique.
const SHOWN: usize = 12;

/// Recette vide : son empreinte est celle d'une photo jamais retouchée.
pub fn neutral_hash() -> String {
    digest("{}")
}

/// Remplit les colonnes du schéma 3 : jusque-là, aucune photo n'était retouchée.
pub fn fill(db: &Connection) -> rusqlite::Result<()> {
    db.execute("UPDATE assets SET thumb_hash = ?1", [neutral_hash()])?;
    Ok(())
}

/// Recette d'une révision de cette photo.
pub fn recipe_of(db: &Connection, asset: AssetId, id: RevisionId) -> Result<Adjustments> {
    let sql = "SELECT recipe_json FROM revisions WHERE id = ?1 AND asset_id = ?2";
    let row: Option<String> = db
        .query_row(sql, (word(&id), word(&asset)), |r| r.get(0))
        .optional()?;
    let recipe = row.ok_or(Fault::missing("errors.revision_unknown"))?;
    Ok(serde_json::from_str(&recipe)?)
}

pub fn current_revision(db: &Connection, asset: AssetId) -> Result<RevisionId> {
    let sql = "SELECT current_revision_id FROM assets WHERE id = ?1";
    let row: Option<Word<RevisionId>> =
        db.query_row(sql, [word(&asset)], |r| r.get(0)).optional()?;
    row.map(|w| w.0)
        .ok_or(Fault::missing("errors.photo_unknown"))
}

/// Une étape de l'historique, avant sa recette.
pub struct Revision {
    pub asset: AssetId,
    pub parent: Option<RevisionId>,
    pub mode: IdentityMode,
    pub kind: RecipeStepKind,
}

/// Enregistre une recette, sans en faire la recette courante.
pub fn insert_revision(
    db: &Connection,
    id: RevisionId,
    step: &Revision,
    adjustments: &Adjustments,
) -> Result<String> {
    let recipe = serde_json::to_string(adjustments)?;
    if recipe.len() > MAX_RECIPE {
        return Err(Fault::invalid("errors.recipe_too_large"));
    }
    let hash = digest(&recipe);
    db.execute(
        "INSERT INTO revisions(id, asset_id, parent_id, recipe_json, recipe_hash, policy_mode,
           created_at, kind) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        (
            word(&id),
            word(&step.asset),
            step.parent.map(|p| word(&p)),
            &recipe,
            &hash,
            word(&step.mode),
            now_ms(),
            word(&step.kind),
        ),
    )?;
    Ok(hash)
}

/// Enregistre une recette et la donne à la photo.
pub fn make_current(db: &Connection, step: &Revision, adjustments: &Adjustments) -> Result<()> {
    let id = RevisionId::random();
    let hash = insert_revision(db, id, step, adjustments)?;
    db.execute(
        "UPDATE assets SET current_revision_id = ?2, edited = ?3 WHERE id = ?1",
        (word(&step.asset), word(&id), hash != neutral_hash()),
    )?;
    Ok(())
}

/// Donne cette recette à la photo, dans le même mode. Une recette identique ne crée rien.
fn change(
    db: &Connection,
    asset: AssetId,
    current: RevisionId,
    adjustments: &Adjustments,
) -> Result<bool> {
    let recipe = serde_json::to_string(adjustments)?;
    let sql = "SELECT recipe_hash, policy_mode FROM revisions WHERE id = ?1";
    let read = |r: &rusqlite::Row<'_>| Ok((r.get(0)?, r.get::<_, Word<_>>(1)?.0));
    let (known, mode): (String, _) = db.query_row(sql, [word(&current)], read)?;
    if known == digest(&recipe) {
        return Ok(false);
    }
    let step = Revision {
        asset,
        parent: Some(current),
        mode,
        kind: RecipeStepKind::Edit,
    };
    make_current(db, &step, adjustments)?;
    Ok(true)
}

fn snapshot(db: &Connection, asset: AssetId) -> Result<RecipeSnapshot> {
    let sql = "SELECT r.id, r.parent_id, r.recipe_json, r.recipe_hash, r.policy_mode, r.created_at
               FROM assets a JOIN revisions r ON r.id = a.current_revision_id WHERE a.id = ?1";
    let row = db.query_row(sql, [word(&asset)], |r| {
        Ok((
            r.get::<_, String>(2)?,
            RecipeSnapshot {
                revision_id: r.get::<_, Word<_>>(0)?.0,
                parent_revision_id: r.get::<_, Option<Word<_>>>(1)?.map(|w| w.0),
                asset_id: asset,
                recipe_hash: Sha256Hex(r.get(3)?),
                identity_mode: r.get::<_, Word<_>>(4)?.0,
                policy_version: Slug(tp_export_guard::POLICY.into()),
                working_space: LinearSrgbUnbounded,
                adjustments: Adjustments::default(),
                created_at: text(r.get(5)?),
            },
        ))
    });
    let (recipe, mut s) = row
        .optional()?
        .ok_or(Fault::missing("errors.photo_unknown"))?;
    s.adjustments = serde_json::from_str(&recipe)?;
    Ok(s)
}

fn shown(c: Checked) -> RecipeCheck {
    let [x, y, width, height] = c.geometry.crop().map(Unit);
    RecipeCheck {
        size: c.geometry.size(),
        frame: c.geometry.frame(),
        crop: tp_protocol::adjustments::CropRect {
            x,
            y,
            width,
            height,
        },
        decision: c.decision,
        adjustments: c.adjustments,
        changes: c.changes,
    }
}

/// `checked` : contrôle de la recette demandée, qui dit ce qui a été ramené aux bornes.
fn told(snapshot: RecipeSnapshot, rules: &Rules, checked: Checked) -> RecipeState {
    RecipeState {
        check: shown(checked),
        limits: rules.limits(),
        shot_kelvin: rules.shot_kelvin,
        snapshot,
    }
}

/// Différences entre deux recettes, dans l'ordre alphabétique.
fn edits(before: &Adjustments, after: &Adjustments) -> Result<Vec<RecipeEdit>> {
    let (old, new) = (settings(before)?, settings(after)?);
    let mut paths: BTreeMap<&String, ()> = BTreeMap::new();
    paths.extend(old.keys().chain(new.keys()).map(|k| (k, ())));
    let changed = paths.into_keys().filter(|p| old.get(*p) != new.get(*p));
    let value = |of: &BTreeMap<String, (Option<f64>, String)>, p| of.get(p).and_then(|v| v.0);
    Ok(changed
        .map(|p| RecipeEdit {
            key: key(p),
            before: value(&old, p),
            after: value(&new, p),
        })
        .collect())
}

impl Inner {
    pub fn state(&self, db: &Connection, asset: AssetId) -> Result<RecipeState> {
        let (snapshot, rules) = (snapshot(db, asset)?, self.rules(db, asset)?);
        let checked = rules.check(&snapshot.adjustments)?;
        Ok(told(snapshot, &rules, checked))
    }

    /// Ramène la retouche courante aux bornes d'aujourd'hui, et rend ce qui a changé.
    pub fn tighten(&self, db: &Connection, asset: AssetId) -> Result<Vec<RecipeChange>> {
        let current = current_revision(db, asset)?;
        let recipe = recipe_of(db, asset, current)?;
        let checked = self.rules(db, asset)?.check(&recipe)?;
        let held = !checked.changes.is_empty();
        if held && change(db, asset, current, &checked.adjustments)? {
            return Ok(checked.changes);
        }
        Ok(Vec::new())
    }

    pub fn recipe(&self, r: &RecipeGetRequest) -> Result<RecipeState> {
        self.db(|db| self.state(db, r.asset_id))
    }

    pub fn validate_recipe(&self, r: &RecipeValidateRequest) -> Result<RecipeCheck> {
        self.db(|db| Ok(shown(self.rules(db, r.asset_id)?.check(&r.adjustments)?)))
    }

    pub fn commit_recipe(&self, r: &RecipeCommitRequest) -> Result<RecipeState> {
        let (state, changed) = self.transaction(|db| {
            let current = current_revision(db, r.asset_id)?;
            if r.expected_revision_id != Some(current) {
                return Err(Fault::invalid("errors.changed_meanwhile"));
            }
            crate::profiles::known(db, &r.adjustments)?;
            let rules = self.rules(db, r.asset_id)?;
            let checked = rules.check(&r.adjustments)?;
            // En Documentaire, une opération interdite ne s'enregistre pas, même en partie.
            if checked.decision.action == PolicyAction::Deny {
                let code = ErrorCode::GuardRejected;
                return Err(Fault::new(code, "errors.documentary_forbidden"));
            }
            let changed = change(db, r.asset_id, current, &checked.adjustments)?;
            Ok((told(snapshot(db, r.asset_id)?, &rules, checked), changed))
        })?;
        if changed {
            self.redraw_thumbs();
        }
        Ok(state)
    }

    /// Reprend une recette passée, ramenée aux bornes d'aujourd'hui. Le mode ne revient pas
    /// avec elle : seule `identity.setMode` le change.
    pub fn restore_recipe(&self, r: &RecipeRestoreRequest) -> Result<RecipeState> {
        let adjustments = self.db(|db| recipe_of(db, r.asset_id, r.revision_id))?;
        self.commit_recipe(&RecipeCommitRequest {
            asset_id: r.asset_id,
            expected_revision_id: Some(r.expected_revision_id),
            adjustments,
        })
    }

    pub fn recipe_history(&self, r: &RecipeHistoryRequest) -> Result<RecipeHistoryResponse> {
        let before = position(r.cursor.as_ref())?;
        let sql = "SELECT r.rowid, r.id, r.created_at, r.recipe_json, p.recipe_json, r.kind,
                     r.policy_mode
                   FROM revisions r LEFT JOIN revisions p ON p.id = r.parent_id
                   WHERE r.asset_id = ?1 AND r.rowid < ?2 ORDER BY r.rowid DESC LIMIT ?3";
        type Read = (
            (i64, RevisionId, i64),
            (String, Option<String>),
            (RecipeStepKind, IdentityMode),
        );
        let (current, rows) = self.db(|db| {
            let current = current_revision(db, r.asset_id)?;
            let mut q = db.prepare(sql)?;
            let rows = q.query_map((word(&r.asset_id), before, r.limit), |r| {
                let id = r.get::<_, Word<_>>(1)?.0;
                let (kind, mode) = (r.get::<_, Word<_>>(5)?.0, r.get::<_, Word<_>>(6)?.0);
                let recipes = (r.get(3)?, r.get(4)?);
                Ok(((r.get(0)?, id, r.get(2)?), recipes, (kind, mode)))
            })?;
            Ok((current, rows.collect::<rusqlite::Result<Vec<Read>>>()?))
        })?;
        let mut items = Vec::new();
        for ((rank, revision_id, created_at), (recipe, parent), (kind, identity_mode)) in rows {
            let parent = parent.as_deref().unwrap_or("{}");
            let mut edits = edits(
                &serde_json::from_str(parent)?,
                &serde_json::from_str(&recipe)?,
            )?;
            let edit_count = edits.len() as u32;
            edits.truncate(SHOWN);
            let step = RecipeStep {
                revision_id,
                created_at: text(created_at),
                current: revision_id == current,
                kind,
                identity_mode,
                edits,
                edit_count,
            };
            items.push((rank, step));
        }
        Ok(RecipeHistoryResponse {
            next_cursor: next(&items, r.limit),
            items: items.into_iter().map(|i| i.1).collect(),
        })
    }

    pub fn coverage(&self, ids: &[AssetId]) -> Result<Vec<CoverageItem>> {
        let sql = "SELECT a.id, coalesce(c.state, p.state), c.confirmed_at FROM assets a
                   LEFT JOIN coverage c ON c.asset_id = a.id
                   LEFT JOIN people p ON p.asset_id = a.id
                   WHERE a.id IN (SELECT value FROM json_each(?1))";
        self.db(|db| {
            crate::library::known(db, ids)?;
            let mut q = db.prepare(sql)?;
            let rows = q.query_map([list(ids)], |r| {
                Ok(CoverageItem {
                    asset_id: r.get::<_, Word<_>>(0)?.0,
                    state: r
                        .get::<_, Option<Word<_>>>(1)?
                        .map_or(CoverageState::Uncertain, |w| w.0),
                    confirmed_at: r.get::<_, Option<i64>>(2)?.map(text),
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// L'utilisateur dit s'il y a des personnes. Se dédire ramène la retouche aux bornes.
    pub fn confirm_coverage(&self, r: &CoverageConfirmRequest) -> Result<CoverageConfirmResponse> {
        let ids = list(&r.asset_ids);
        let (limited, changes) = self.transaction(|db| {
            crate::library::known(db, &r.asset_ids)?;
            // Avec un masque, la même recette ne rend plus la même image.
            let sql = "UPDATE assets SET thumb_hash = '' WHERE edited = 1
                       AND id IN (SELECT value FROM json_each(?1))
                       AND id IN (SELECT asset_id FROM people WHERE mask_sha256 IS NOT NULL)";
            db.execute(sql, [&ids])?;
            if r.nobody {
                db.execute(
                    "INSERT INTO coverage(asset_id, state, nobody, confirmed_at)
                     SELECT value, ?2, 1, ?3 FROM json_each(?1) WHERE true
                     ON CONFLICT(asset_id) DO UPDATE SET state = ?2, nobody = 1,
                       confirmed_at = ?3 WHERE nobody = 0",
                    (&ids, word(&CoverageState::Confirmed), now_ms()),
                )?;
                return Ok((0, Vec::new()));
            }
            let drop = "DELETE FROM coverage WHERE asset_id IN (SELECT value FROM json_each(?1))";
            db.execute(drop, [&ids])?;
            let sql = "SELECT id FROM assets WHERE edited = 1
                       AND id IN (SELECT value FROM json_each(?1))";
            let edited: Vec<AssetId> = {
                let mut q = db.prepare(sql)?;
                let rows = q.query_map([&ids], |r| Ok(r.get::<_, Word<_>>(0)?.0))?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            let (mut limited, mut changes) = (0, Vec::new());
            for asset in edited {
                changes = self.tighten(db, asset)?;
                limited += u32::from(!changes.is_empty());
            }
            if r.asset_ids.len() > 1 {
                // Plusieurs photos : la liste d'une seule d'entre elles tromperait.
                changes = Vec::new();
            }
            Ok((limited, changes))
        })?;
        self.redraw_thumbs();
        self.touch();
        let first = &r.asset_ids[..r.asset_ids.len().min(200)];
        Ok(CoverageConfirmResponse {
            items: self.coverage(first)?,
            count: r.asset_ids.len() as u32,
            limited,
            changes,
        })
    }
}
