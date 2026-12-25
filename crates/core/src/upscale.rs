//! Agrandissement : plan figé, calcul, contrôle.

use std::sync::Arc;

use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use tp_image_core::develop::{Developed, Developer, Facts, Recipe};
use tp_image_core::geometry::Geometry;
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
use crate::recipe::{current_revision, neutral_hash, recipe_of, rules};
use crate::size::{pixels, target, work_bytes};
use crate::store::{Pin, Task};
use crate::time::now_ms;

/// Seul parcours livré en 0.1.
const WORKFLOW: (&str, u32) = ("classic-upscale", 1);

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Step {
    asset: AssetId,
    revision: RevisionId,
    size: PixelSize,
    /// Choisi à l'avance : relancer le travail ne crée pas un second résultat.
    artifact: ArtifactId,
    /// Photo rendue à sa taille, sans agrandissement.
    #[serde(default)]
    develop: bool,
}

pub fn digest(text: &str) -> String {
    hex(&Sha256::digest(text))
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
            let revision = self.db(|db| current_revision(db, *asset))?;
            let (from, channels) = self.developed_size(*asset, revision)?;
            let source = sources.get(asset).copied();
            if source.unwrap_or(AssetStatus::Missing) == AssetStatus::Missing {
                refuse("plan.source_missing");
                continue;
            }
            match target(from, r.dimension, r.upscale_only) {
                Ok(size) => {
                    let whole = self.asset_size(*asset)?.0;
                    let needed = work_bytes(whole, channels) + work_bytes(size, channels);
                    (bytes, heaviest) = (bytes + needed, heaviest.max(needed));
                    steps.push(Step {
                        asset: *asset,
                        revision,
                        size,
                        artifact: ArtifactId::random(),
                        develop: r.dimension.is_none(),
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
                let kind = if s.develop {
                    JobKind::Develop
                } else {
                    JobKind::Upscale
                };
                job_ids.push(insert(db, kind, Some(batch), Some(s.asset), &body)?);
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
            let photo = (s.asset, s.revision);
            self.enlarge(&mut task, photo, s.size, s.artifact, |db, sha, bytes| {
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
        self.db(|db| record_guard(db, (s.artifact, None), &sha, &base, None))?;
        Ok(Outcome {
            artifact: Some(s.artifact),
        })
    }

    /// Taille de la photo retouchée par cette recette, et ses canaux.
    pub fn developed_size(&self, asset: AssetId, revision: RevisionId) -> Result<(PixelSize, u64)> {
        let (size, channels) = self.asset_size(asset)?;
        let recipe = self.db(|db| recipe_of(db, asset, revision))?;
        let shown = Geometry::new(&recipe, size.width, size.height)?;
        Ok((shown.size(), channels))
    }

    /// Développe et agrandit, contrôle, puis range. Rend le résultat et l'empreinte de
    /// sa référence.
    pub fn enlarge(
        &self,
        task: &mut Task<'_>,
        (asset, revision): (AssetId, RevisionId),
        size: PixelSize,
        id: ArtifactId,
        record: impl FnOnce(&Connection, &str, u64) -> Result<()>,
    ) -> Result<(Pin<'_>, String)> {
        let recipe = self.permitted(asset, revision)?;
        let look = self.prepare(asset, recipe)?;
        let base = self.base(task, asset)?;
        let (from, channels) = self.developed_size(asset, revision)?;
        self.make_room(work_bytes(size, channels))?;
        let kernel = if size.width >= from.width && size.height >= from.height {
            ResampleKernel::Lanczos3Clamped
        } else {
            ResampleKernel::Area
        };
        let step = Operation::ClassicResample(Box::new(ResampleParams {
            development: look.development.clone(),
            target: size,
            kernel,
        }));
        let mut inputs = vec![(crate::store::store_name(base.id), base.sha256.clone())];
        inputs.extend(look.table.clone());
        let result = task.run(self, step, inputs, Some("master.tpr"), pixels(size))?;

        // Contrôle indépendant : le cœur refait tout le calcul (doc 05).
        let mut reference = self.open_image(&base)?;
        let (mut made, sha256) = self.receive(task, "master.tpr", &result, size)?;
        let verdict = {
            let adjustments = &look.development.adjustments;
            let native = (reference.info().width, reference.info().height);
            let mut facts = Facts::default();
            facts.complete(&mut reference, adjustments)?;
            let recipe = Recipe {
                kelvin: look.development.shot_kelvin,
                lut: self.trusted_table(&look)?,
                ..Recipe::new(adjustments)
            };
            let developer = Developer::new(&recipe, native, &Arc::new(facts), 0)?;
            let mut developed = Developed::new(&mut reference, &developer)?;
            let (progress, cancelled) = (&mut *task.progress, task.cancelled);
            let mut tick = |done, total| {
                progress(JobPhase::Check, done, total);
                !cancelled()
            };
            tp_export_guard::check_master(&mut developed, &mut made, &mut tick)?
        };
        if let Some(reason) = verdict {
            self.write_log("guard", reason);
            return Err(REFUSED);
        }
        drop((made, reference));
        let pin = self.keep(task, "master.tpr", id, sha256, record)?;
        Ok((pin, base.sha256.clone()))
    }

    /// Recette de cette révision, si les bornes d'aujourd'hui la permettent encore.
    pub fn permitted(&self, asset: AssetId, revision: RevisionId) -> Result<Adjustments> {
        let (recipe, allowed) = self.db(|db| {
            let recipe = recipe_of(db, asset, revision)?;
            let allowed = rules(db, asset)?.allows(&recipe)?;
            Ok((recipe, allowed))
        })?;
        if allowed {
            Ok(recipe)
        } else {
            self.write_log("guard", "guard.outside_limits");
            Err(Fault::new(
                ErrorCode::GuardRejected,
                "errors.outside_limits",
            ))
        }
    }
}

pub const REFUSED: Fault = Fault::new(ErrorCode::GuardRejected, "errors.guard_rejected");

/// Un verdict par image produite, lié à son empreinte exacte.
pub fn record_guard(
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
    let rules = rules(db, asset)?;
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
            word(&rules.coverage),
            word(&verdict),
            serde_json::to_string(&reasons)?,
            now_ms(),
        ],
    )?;
    Ok(id)
}
