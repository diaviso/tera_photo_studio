//! Variantes d'une photo (F24) : plusieurs retouches du même original, sans copie de fichier.
//! Une seule est ouverte : c'est la recette courante, celle des lots et de l'export. Chacune
//! garde son mode ; en ouvrir une moins protégée pose la même question que `identity.setMode`.

use rusqlite::{Connection, OptionalExtension};
use tp_protocol::common::*;
use tp_protocol::library::ChangeReceipt;
use tp_protocol::recipe::RecipeStepKind;
use tp_protocol::variant::*;

use crate::Inner;
use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::mode::{Question, strength};
use crate::recipe::{Revision, current_revision, make_current, neutral_hash, recipe_of};
use crate::time::{now_ms, text};

const UNKNOWN: Fault = Fault::missing("errors.variant_unknown");

/// Refuse une demande fondée sur un état dépassé.
fn unchanged(db: &Connection, asset: AssetId, expected: RevisionId) -> Result<()> {
    if current_revision(db, asset)? != expected {
        return Err(Fault::invalid("errors.changed_meanwhile"));
    }
    Ok(())
}

fn list(db: &Connection, asset: AssetId) -> Result<VariantListResponse> {
    let sql = "SELECT v.id, v.name, v.created_at, v.open, r.policy_mode
               FROM variants v JOIN assets a ON a.id = v.asset_id
               JOIN revisions r ON r.id = iif(v.open, a.current_revision_id, v.revision_id)
               WHERE v.asset_id = ?1 AND v.removed_at IS NULL ORDER BY v.seq LIMIT 100";
    let mut q = db.prepare_cached(sql)?;
    let rows = q.query_map([word(&asset)], |r| {
        Ok(Variant {
            variant_id: r.get::<_, Word<_>>(0)?.0,
            name: r.get::<_, Option<String>>(1)?.map(ShortName),
            created_at: text(r.get(2)?),
            open: r.get(3)?,
            identity_mode: r.get::<_, Word<_>>(4)?.0,
        })
    })?;
    let items = rows.collect::<rusqlite::Result<_>>()?;
    Ok(VariantListResponse { items })
}

/// Ajoute une variante, ouverte, à cette étape.
fn insert(db: &Connection, asset: AssetId, name: Option<&str>, at: RevisionId) -> Result<()> {
    db.execute(
        "INSERT INTO variants(id, asset_id, name, revision_id, open, created_at)
         VALUES (?1, ?2, ?3, ?4, 1, ?5)",
        (
            word(&VariantId::random()),
            word(&asset),
            name,
            word(&at),
            now_ms(),
        ),
    )?;
    Ok(())
}

/// Referme la variante ouverte, en notant où elle en est.
fn park(db: &Connection, asset: AssetId, at: RevisionId) -> Result<()> {
    let sql = "UPDATE variants SET open = 0, revision_id = ?2 WHERE asset_id = ?1 AND open = 1";
    db.execute(sql, (word(&asset), word(&at)))?;
    Ok(())
}

/// Variante demandée, et retouche que l'on quitterait pour elle.
#[derive(PartialEq)]
struct Target {
    tip: RevisionId,
    open: bool,
    from: IdentityMode,
    to: IdentityMode,
    photo: String,
}

fn target(db: &Connection, r: &VariantSelectRequest) -> Result<Target> {
    unchanged(db, r.asset_id, r.expected_revision_id)?;
    let sql = "SELECT v.revision_id, v.open, c.policy_mode, t.policy_mode, a.name
               FROM variants v JOIN assets a ON a.id = v.asset_id
               JOIN revisions c ON c.id = a.current_revision_id
               JOIN revisions t ON t.id = v.revision_id
               WHERE v.id = ?1 AND v.asset_id = ?2 AND v.removed_at IS NULL";
    let row = db.query_row(sql, (word(&r.variant_id), word(&r.asset_id)), |r| {
        Ok(Target {
            tip: r.get::<_, Word<_>>(0)?.0,
            open: r.get(1)?,
            from: r.get::<_, Word<_>>(2)?.0,
            to: r.get::<_, Word<_>>(3)?.0,
            photo: r.get(4)?,
        })
    });
    row.optional()?.ok_or(UNKNOWN)
}

impl Inner {
    pub fn list_variants(&self, r: &VariantListRequest) -> Result<VariantListResponse> {
        self.db(|db| {
            current_revision(db, r.asset_id)?;
            list(db, r.asset_id)
        })
    }

    pub fn create_variant(&self, r: &VariantCreateRequest) -> Result<VariantChangeResponse> {
        let state = self.transaction(|db| {
            unchanged(db, r.asset_id, r.expected_revision_id)?;
            let known = list(db, r.asset_id)?.items.len();
            if known >= MAX_VARIANTS as usize {
                return Err(Fault::invalid("errors.too_many_variants"));
            }
            // La retouche faite jusqu'ici devient la première variante.
            if known == 0 {
                insert(db, r.asset_id, None, r.expected_revision_id)?;
            }
            park(db, r.asset_id, r.expected_revision_id)?;
            let step = Revision {
                asset: r.asset_id,
                parent: Some(r.expected_revision_id),
                mode: self.rules(db, r.asset_id)?.mode,
                kind: RecipeStepKind::Variant,
            };
            let recipe = recipe_of(db, r.asset_id, r.expected_revision_id)?;
            let new = make_current(db, &step, &recipe)?;
            insert(db, r.asset_id, Some(r.name.0.trim()), new)?;
            self.state(db, r.asset_id)
        })?;
        self.touch();
        Ok(VariantChangeResponse {
            applied: true,
            state,
            changes: Vec::new(),
        })
    }

    pub fn select_variant(&self, r: &VariantSelectRequest) -> Result<VariantChangeResponse> {
        let asked = self.db(|db| target(db, r))?;
        let agreed = asked.open
            || strength(asked.to) >= strength(asked.from)
            || self.ask(&Question::WeakerMode {
                photo: &asked.photo,
                from: asked.from,
                to: asked.to,
            })?;
        if !agreed || asked.open {
            return Ok(VariantChangeResponse {
                applied: agreed,
                state: self.db(|db| self.state(db, r.asset_id))?,
                changes: Vec::new(),
            });
        }
        let response = self.transaction(|db| {
            // Tout a pu changer pendant que la question était affichée.
            if target(db, r)? != asked {
                return Err(Fault::invalid("errors.changed_meanwhile"));
            }
            park(db, r.asset_id, r.expected_revision_id)?;
            let sql = "UPDATE variants SET open = 1 WHERE id = ?1";
            db.execute(sql, [word(&r.variant_id)])?;
            // Les personnes ont pu être trouvées depuis : ses réglages repassent les bornes.
            let mut rules = self.rules(db, r.asset_id)?;
            rules.mode = asked.to;
            let recipe = recipe_of(db, r.asset_id, asked.tip)?;
            let checked = rules.check(&recipe)?;
            if checked.adjustments == recipe {
                let sql = "UPDATE assets SET current_revision_id = ?2, edited =
                             (SELECT recipe_hash <> ?3 FROM revisions WHERE id = ?2)
                           WHERE id = ?1";
                let at = (word(&r.asset_id), word(&asked.tip), neutral_hash());
                db.execute(sql, at)?;
            } else {
                let step = Revision {
                    asset: r.asset_id,
                    parent: Some(asked.tip),
                    mode: asked.to,
                    kind: RecipeStepKind::Variant,
                };
                make_current(db, &step, &checked.adjustments)?;
            }
            // Autour des personnes et sur elles, un autre mode rend une autre image.
            let sql = "UPDATE assets SET thumb_hash = '' WHERE id = ?1 AND edited = 1";
            db.execute(sql, [word(&r.asset_id)])?;
            Ok(VariantChangeResponse {
                applied: true,
                state: self.state(db, r.asset_id)?,
                changes: checked.changes,
            })
        })?;
        self.redraw_thumbs();
        self.touch();
        Ok(response)
    }

    pub fn rename_variant(&self, r: &VariantRenameRequest) -> Result<VariantListResponse> {
        let items = self.transaction(|db| {
            let sql = "UPDATE variants SET name = ?3
                       WHERE id = ?1 AND asset_id = ?2 AND removed_at IS NULL";
            let at = (word(&r.variant_id), word(&r.asset_id), r.name.0.trim());
            match db.execute(sql, at)? {
                0 => Err(UNKNOWN),
                _ => list(db, r.asset_id),
            }
        })?;
        self.touch();
        Ok(items)
    }

    /// Ses étapes restent dans l'historique : seul son nom quitte la liste.
    pub fn remove_variant(&self, r: &VariantRemoveRequest) -> Result<ChangeReceipt> {
        self.arrange(|db, undo| {
            let items = list(db, r.asset_id)?.items;
            let known = items.iter().find(|v| v.variant_id == r.variant_id);
            if known.ok_or(UNKNOWN)?.open {
                return Err(Fault::invalid("errors.variant_open"));
            }
            let id = word(&r.variant_id);
            let sql = "UPDATE variants SET removed_at = ?2 WHERE id = ?1";
            db.execute(sql, (&id, now_ms()))?;
            let back = "UPDATE variants SET removed_at = NULL WHERE id = ?1";
            undo.push(word(&r.asset_id), back, vec![id.into()]);
            Ok(())
        })
    }

    pub fn label_step(&self, r: &RecipeLabelRequest) -> Result<Empty> {
        self.db(|db| {
            let sql = "UPDATE revisions SET name = ?3 WHERE id = ?1 AND asset_id = ?2";
            let name = r.name.as_ref().map(|n| n.0.trim());
            match db.execute(sql, (word(&r.revision_id), word(&r.asset_id), name))? {
                0 => Err(Fault::missing("errors.revision_unknown")),
                _ => Ok(Empty {}),
            }
        })
    }
}
