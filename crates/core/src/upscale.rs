//! Agrandissement : plan figé, calcul, contrôle.

use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use tp_image_core::raster::{Rows, hex};
use tp_protocol::adjustments::Adjustments;
use tp_protocol::commands::*;
use tp_protocol::common::*;
use tp_protocol::events::JobPhase;
use tp_protocol::worker::*;

use crate::Inner;
use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::jobs::{Job, Outcome, insert};
use crate::size::{pixels, target, work_bytes};
use crate::store::{Pin, Task};
use crate::time::{now_ms, text};

/// Seul parcours livré en 0.1.
const WORKFLOW: (&str, u32) = ("classic-upscale", 1);

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Step {
    asset: AssetId,
    revision: RevisionId,
    size: PixelSize,
    /// Choisi à l'avance : relancer le travail ne crée pas un second résultat.
    artifact: ArtifactId,
}

pub fn digest(text: &str) -> String {
    hex(&Sha256::digest(text))
}

/// Enregistre une recette. En 0.1, elle est toujours neutre.
pub fn insert_revision(
    db: &Connection,
    id: RevisionId,
    asset: AssetId,
    parent: Option<RevisionId>,
) -> Result<RecipeSnapshot> {
    let recipe = serde_json::to_string(&Adjustments::default())?;
    let snapshot = RecipeSnapshot {
        revision_id: id,
        parent_revision_id: parent,
        asset_id: asset,
        recipe_hash: Sha256Hex(digest(&recipe)),
        identity_mode: IdentityMode::Strict,
        policy_version: Slug(tp_export_guard::POLICY.into()),
        working_space: LinearSrgbUnbounded,
        adjustments: Adjustments::default(),
        created_at: text(now_ms()),
    };
    db.execute(
        "INSERT INTO revisions(id, asset_id, parent_id, recipe_json, recipe_hash, policy_mode,
           created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        (
            word(&id),
            word(&asset),
            parent.map(|p| word(&p)),
            &recipe,
            &snapshot.recipe_hash.0,
            word(&IdentityMode::Strict),
            now_ms(),
        ),
    )?;
    Ok(snapshot)
}

/// Plan enregistré, ou identifiant du travail qu'il a déjà lancé.
pub fn open_plan(
    db: &Connection,
    kind: &str,
    id: PlanId,
    hash: &Sha256Hex,
) -> Result<(String, Option<String>)> {
    let sql = "SELECT body, hash, started_as FROM plans WHERE id = ?1 AND kind = ?2";
    let row: Option<(String, String, Option<String>)> = db
        .query_row(sql, (word(&id), kind), |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .optional()?;
    let (body, expected, started) = row.ok_or(Fault::missing("errors.plan_unknown"))?;
    if expected != hash.0 {
        return Err(Fault::invalid("errors.plan_unknown"));
    }
    Ok((body, started))
}

pub fn save_plan(db: &Connection, kind: &str, body: &str) -> Result<(PlanId, Sha256Hex)> {
    let (id, hash) = (PlanId::random(), digest(body));
    // Chaque réglage essayé crée un plan : ceux qui n'ont jamais servi s'effacent.
    db.execute(
        "DELETE FROM plans WHERE started_as IS NULL AND created_at < ?1",
        [now_ms() - 86_400_000],
    )?;
    db.execute(
        "INSERT INTO plans(id, kind, body, hash, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        (word(&id), kind, body, &hash, now_ms()),
    )?;
    Ok((id, Sha256Hex(hash)))
}

impl Inner {
    pub fn commit_recipe(&self, r: &RecipeCommitRequest) -> Result<RecipeSnapshot> {
        if r.adjustments != Adjustments::default() {
            return Err(Fault::invalid("errors.not_delivered"));
        }
        self.transaction(|db| {
            let current = current_revision(db, r.asset_id)?;
            if r.expected_revision_id != Some(current) {
                return Err(Fault::invalid("errors.changed_meanwhile"));
            }
            let id = RevisionId::random();
            let snapshot = insert_revision(db, id, r.asset_id, Some(current))?;
            db.execute(
                "UPDATE assets SET current_revision_id = ?2 WHERE id = ?1",
                (word(&r.asset_id), word(&id)),
            )?;
            Ok(snapshot)
        })
    }

    pub fn plan_batch(&self, r: &BatchPlanRequest) -> Result<BatchPlanResponse> {
        if (r.workflow.workflow_id.0.as_str(), r.workflow.version) != WORKFLOW {
            return Err(Fault::invalid("errors.not_delivered"));
        }
        let (mut steps, mut bytes, mut heaviest) = (Vec::new(), 0u64, 0u64);
        let mut refused: Vec<(&'static str, u32)> = Vec::new();
        let mut refuse = |key| match refused.iter_mut().find(|r| r.0 == key) {
            Some(r) => r.1 += 1,
            None => refused.push((key, 1)),
        };
        let sources = self.check_sources(&r.asset_ids)?;
        for asset in &r.asset_ids {
            let (from, channels) = self.asset_size(*asset)?;
            let source = sources.get(asset).copied();
            if source.unwrap_or(AssetStatus::Missing) == AssetStatus::Missing {
                refuse("plan.source_missing");
                continue;
            }
            match target(from, r.dimension, r.upscale_only) {
                Ok(size) => {
                    let needed = work_bytes(from, channels) + work_bytes(size, channels);
                    (bytes, heaviest) = (bytes + needed, heaviest.max(needed));
                    steps.push(Step {
                        asset: *asset,
                        revision: self.db(|db| current_revision(db, *asset))?,
                        size,
                        artifact: ArtifactId::random(),
                    });
                }
                Err(e) if e.key.starts_with("plan.") => refuse(e.key),
                Err(e) => return Err(e),
            }
        }
        let Some(first) = steps.first() else {
            return Err(Fault::invalid(
                refused.first().map_or("errors.invalid_request", |r| r.0),
            ));
        };
        let output_size = (r.asset_ids.len() == 1).then_some(first.size);
        let free = tp_platform::files::free_space(&self.folders.work)?;
        if heaviest > free {
            refuse("plan.low_disk");
        }
        let total = steps.iter().map(|s| pixels(s.size)).sum();
        let body = serde_json::to_string(&steps)?;
        let (plan_id, plan_hash) = self.db(|db| save_plan(db, "batch", &body))?;
        let warning = |(key, count): (&str, u32)| PlanWarning {
            message_key: MessageKey(key.into()),
            count,
        };
        Ok(BatchPlanResponse {
            plan_id,
            plan_hash,
            job_count: steps.len() as u32,
            // Les plus anciennes images de travail s'effacent au fur et à mesure.
            disk_bytes: bytes.min(self.store_budget()?).max(heaviest),
            output_size,
            duration_ms: self.expected_duration(total)?,
            warnings: refused.into_iter().map(warning).collect(),
        })
    }

    /// Durée tirée des vingt derniers agrandissements réellement mesurés.
    fn expected_duration(&self, pixels: u64) -> Result<Option<u64>> {
        let sql = "SELECT sum(ms), sum(px) FROM (
            SELECT j.elapsed_ms AS ms, a.width * a.height AS px FROM jobs j
            JOIN artifacts a ON a.id = j.artifact_id
            WHERE j.kind = 'upscale' AND j.state = 'completed' ORDER BY j.seq DESC LIMIT 20)";
        let (ms, px): (Option<u64>, Option<u64>) =
            self.db(|db| Ok(db.query_row(sql, [], |r| Ok((r.get(0)?, r.get(1)?)))?))?;
        let rate = ms.zip(px).filter(|(_, px)| *px > 0);
        Ok(rate.map(|(ms, px)| (ms as f64 / px as f64 * pixels as f64) as u64))
    }

    pub fn start_batch(&self, r: &BatchStartRequest) -> Result<BatchStartResponse> {
        let response = self.transaction(|db| {
            let (body, started) = open_plan(db, "batch", r.plan_id, &r.plan_hash)?;
            if let Some(batch) = started {
                let mut q = db.prepare("SELECT id FROM jobs WHERE batch_id = ?1 ORDER BY seq")?;
                let ids = q.query_map([&batch], |r| Ok(r.get::<_, Word<_>>(0)?.0))?;
                return Ok(BatchStartResponse {
                    batch_id: serde_json::from_value(batch.clone().into())?,
                    job_ids: ids.collect::<rusqlite::Result<_>>()?,
                });
            }
            let batch = BatchId::random();
            db.execute(
                "INSERT INTO batches(id, plan_id, created_at) VALUES (?1, ?2, ?3)",
                (word(&batch), word(&r.plan_id), now_ms()),
            )?;
            db.execute(
                "UPDATE plans SET started_as = ?2 WHERE id = ?1",
                (word(&r.plan_id), word(&batch)),
            )?;
            let steps: Vec<Step> = serde_json::from_str(&body)?;
            let mut job_ids = Vec::new();
            for s in steps {
                let body = serde_json::to_string(&s)?;
                let (kind, asset) = (JobKind::Upscale, Some(s.asset));
                job_ids.push(insert(db, kind, Some(batch), asset, &body)?);
            }
            Ok(BatchStartResponse {
                batch_id: batch,
                job_ids,
            })
        })?;
        self.wake();
        Ok(response)
    }

    pub fn upscale(&self, task: &mut Task<'_>, job: &Job) -> Result<Outcome> {
        let s: Step = serde_json::from_str(&job.body)?;
        let mut baseline = None;
        let mut entered = false;
        let (_, base) = {
            // L'interface voit le passage au contrôle au moment où il commence.
            let progress = &mut *task.progress;
            let mut watch = |phase, done, total| {
                if phase == JobPhase::Check && !entered {
                    entered = true;
                    let _ = self.enter_check(job.id);
                }
                progress(phase, done, total);
            };
            let mut task = Task {
                engine: &mut *task.engine,
                job: task.job,
                cancelled: task.cancelled,
                progress: &mut watch,
            };
            self.enlarge(&mut task, s.asset, s.size, s.artifact, |db, sha, bytes| {
                db.execute(
                    "INSERT INTO artifacts(id, asset_id, revision_id, kind, sha256, width, height,
                       size_bytes, stored, last_used, created_at)
                     VALUES (?1, ?2, ?3, 'master', ?4, ?5, ?6, ?7, 1, ?8, ?8)
                     ON CONFLICT(id) DO UPDATE SET stored = 1",
                    (
                        word(&s.artifact),
                        word(&s.asset),
                        word(&s.revision),
                        sha,
                        s.size.width,
                        s.size.height,
                        bytes,
                        now_ms(),
                    ),
                )?;
                baseline = Some(sha.to_owned());
                Ok(())
            })?
        };
        let sha = baseline.unwrap_or_default();
        self.db(|db| record_guard(db, s.artifact, None, &sha, &base, None))?;
        Ok(Outcome {
            artifact: Some(s.artifact),
        })
    }

    /// Agrandit, contrôle, puis range. Rend le résultat et l'empreinte de sa référence.
    pub fn enlarge(
        &self,
        task: &mut Task<'_>,
        asset: AssetId,
        size: PixelSize,
        id: ArtifactId,
        record: impl FnOnce(&Connection, &str, u64) -> Result<()>,
    ) -> Result<(Pin<'_>, String)> {
        let base = self.base(task, asset)?;
        let (from, channels) = self.asset_size(asset)?;
        self.make_room(work_bytes(size, channels))?;
        let kernel = if size.width >= from.width && size.height >= from.height {
            ResampleKernel::Lanczos3Clamped
        } else {
            ResampleKernel::Area
        };
        let step = Operation::ClassicResample(ResampleParams {
            target: size,
            kernel,
        });
        let input = vec![(crate::store::store_name(base.id), base.sha256.clone())];
        let result = task.run(self, step, input, Some("master.tpr"), pixels(size))?;

        // Contrôle indépendant : le cœur refait tout le calcul (doc 05).
        let mut reference = self.open_image(&base)?;
        let (mut made, sha256) = self.receive(task, "master.tpr", &result, size)?;
        if made.info().channels != reference.info().channels {
            return Err(Fault::ENGINE);
        }
        let verdict = {
            let (progress, cancelled) = (&mut *task.progress, task.cancelled);
            let mut tick = |done, total| {
                progress(JobPhase::Check, done, total);
                !cancelled()
            };
            tp_export_guard::check_master(&mut reference, &mut made, &mut tick)?
        };
        if let Some(reason) = verdict {
            self.write_log("guard", reason);
            return Err(Fault::new(
                ErrorCode::GuardRejected,
                "errors.guard_rejected",
            ));
        }
        drop((made, reference));
        let pin = self.keep(task, "master.tpr", id, sha256, record)?;
        Ok((pin, base.sha256.clone()))
    }
}

pub fn current_revision(db: &Connection, asset: AssetId) -> Result<RevisionId> {
    let sql = "SELECT current_revision_id FROM assets WHERE id = ?1";
    let row: Option<Word<RevisionId>> =
        db.query_row(sql, [word(&asset)], |r| r.get(0)).optional()?;
    row.map(|w| w.0)
        .ok_or(Fault::missing("errors.photo_unknown"))
}

/// Un verdict par image produite, lié à son empreinte exacte.
pub fn record_guard(
    db: &Connection,
    artifact: ArtifactId,
    export: Option<ExportId>,
    hash: &str,
    baseline: &str,
    refusal: Option<&str>,
) -> Result<GuardId> {
    let id = GuardId::random();
    let (verdict, reason) = match refusal {
        None => (GuardVerdict::Pass, "guard.full_protection"),
        Some(reason) => (GuardVerdict::Reject, reason),
    };
    db.execute(
        "INSERT INTO guards(id, artifact_id, export_id, artifact_hash, baseline_hash,
           policy_version, mode, coverage, verdict, reasons, checked_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        rusqlite::params![
            word(&id),
            word(&artifact),
            export.map(|e| word(&e)),
            hash,
            baseline,
            tp_export_guard::POLICY,
            word(&IdentityMode::Strict),
            // Aucun détecteur en 0.1 : la présence d'une personne reste inconnue.
            word(&CoverageState::Uncertain),
            word(&verdict),
            serde_json::to_string(&[reason])?,
            now_ms(),
        ],
    )?;
    Ok(id)
}
