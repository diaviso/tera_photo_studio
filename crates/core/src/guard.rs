//! Verdicts du contrôle : un par image produite, lié à son empreinte exacte.

use rusqlite::{Connection, OptionalExtension};
use tp_protocol::commands::*;
use tp_protocol::common::*;

use crate::Inner;
use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::recipe::neutral_hash;
use crate::time::{now_ms, text};

impl Inner {
    pub fn record_guard(
        &self,
        db: &Connection,
        (artifact, export): (ArtifactId, Option<ExportId>),
        hash: &str,
        baseline: &str,
        refusal: Option<&str>,
    ) -> Result<GuardId> {
        let id = GuardId::random();
        let sql = "SELECT a.asset_id, r.recipe_hash FROM artifacts a
                   JOIN revisions r ON r.id = a.revision_id WHERE a.id = ?1";
        let (asset, recipe): (AssetId, String) = db.query_row(sql, [word(&artifact)], |r| {
            Ok((r.get::<_, Word<_>>(0)?.0, r.get(1)?))
        })?;
        let rules = self.rules(db, asset)?;
        let (verdict, reasons) = match refusal {
            None => {
                let mut reasons = vec!["guard.full_protection"];
                if recipe != neutral_hash() {
                    reasons.push(if rules.nobody {
                        "guard.nobody"
                    } else {
                        "guard.within_limits"
                    });
                }
                (GuardVerdict::Pass, reasons)
            }
            Some(reason) => (GuardVerdict::Reject, vec![reason]),
        };
        db.execute(
            "INSERT INTO guards(id, artifact_id, export_id, artifact_hash, baseline_hash,
               policy_version, mode, coverage, verdict, reasons, checked_at, zone)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            rusqlite::params![
                word(&id),
                word(&artifact),
                export.map(|e| word(&e)),
                hash,
                baseline,
                tp_export_guard::POLICY,
                word(&rules.mode),
                word(&rules.coverage),
                word(&verdict),
                serde_json::to_string(&reasons)?,
                now_ms(),
                word(&rules.zone()),
            ],
        )?;
        Ok(id)
    }

    pub fn guard_report(&self, r: &GuardGetRequest) -> Result<GuardReport> {
        let sql = "SELECT id, policy_version, mode, coverage, verdict, reasons, checked_at
                   FROM guards WHERE artifact_id = ?1 AND export_id IS NULL
                   ORDER BY seq DESC LIMIT 1";
        self.db(|db| {
            let row = db.query_row(sql, [word(&r.artifact_id)], |row| {
                let reasons: String = row.get(5)?;
                Ok(GuardReport {
                    guard_id: row.get::<_, Word<_>>(0)?.0,
                    artifact_id: r.artifact_id,
                    policy_version: Slug(row.get(1)?),
                    identity_mode: row.get::<_, Word<_>>(2)?.0,
                    coverage: row.get::<_, Word<_>>(3)?.0,
                    classic_only: true,
                    verdict: row.get::<_, Word<_>>(4)?.0,
                    reason_keys: serde_json::from_str(&reasons).unwrap_or_default(),
                    checked_at: text(row.get(6)?),
                })
            });
            row.optional()?
                .ok_or(Fault::missing("errors.result_unknown"))
        })
    }
}
