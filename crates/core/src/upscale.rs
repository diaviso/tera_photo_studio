//! Agrandissement : plan figé, calcul, contrôle.

use std::sync::Arc;

use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use tp_export_guard::{check_master, compare};
use tp_image_core::develop::{Developed, Developer, Facts, Recipe, uniform};
use tp_image_core::geometry::Geometry;
use tp_image_core::lut::Lut;
use tp_image_core::raster::{Reader, Rows, hex};
use tp_protocol::adjustments::Adjustments;
use tp_protocol::commands::*;
use tp_protocol::common::*;
use tp_protocol::events::JobPhase;
use tp_protocol::identity::ProtectedZone;
use tp_protocol::provenance::ProvenanceEngine;
use tp_protocol::worker::*;

use crate::Inner;
use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::guard::Judged;
use crate::jobs::{Job, Outcome, insert};
use crate::people::Allowed;
use crate::recipe::{current_revision, recipe_of};
use crate::size::{pixels, target, work_bytes};
use crate::store::{Pin, Task, open_locked, store_name};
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
    pub fn expected_duration(&self, pixels: u64) -> Result<Option<u64>> {
        let sql = "SELECT sum(ms), sum(px) FROM (
            SELECT j.elapsed_ms AS ms, a.width * a.height AS px FROM jobs j
            JOIN artifacts a ON a.id = j.artifact_id
            WHERE j.kind = 'upscale' AND j.state IN ('completed', 'needs_review')
            ORDER BY j.seq DESC LIMIT 20)";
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
        let mut entered = false;
        let made = {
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
                Ok(())
            })?
        };
        self.transaction(|db| {
            // Ce que le rapport de provenance dira : noté maintenant, jamais redéduit.
            let sql = "UPDATE artifacts SET engine = ?2, people_json = ?3 WHERE id = ?1";
            let engine = made
                .engine
                .as_ref()
                .map(serde_json::to_string)
                .transpose()?;
            let people = made
                .people
                .as_ref()
                .map(serde_json::to_string)
                .transpose()?;
            db.execute(sql, (word(&s.artifact), engine, people))?;
            let (result, base) = (&made.pin.sha256, &made.base);
            self.record_guard(db, (s.artifact, None), result, base, &made.judged)
        })?;
        Ok(Outcome {
            artifact: Some(s.artifact),
            review: made.judged.doubt(),
        })
    }

    /// Taille de la photo retouchée par cette recette, et ses canaux.
    pub fn developed_size(&self, asset: AssetId, revision: RevisionId) -> Result<(PixelSize, u64)> {
        let (size, channels) = self.asset_size(asset)?;
        let recipe = self.db(|db| recipe_of(db, asset, revision))?;
        let shown = Geometry::new(&recipe, size.width, size.height)?;
        Ok((shown.size(), channels))
    }

    /// Développe et agrandit, contrôle, puis range.
    pub fn enlarge(
        &self,
        task: &mut Task<'_>,
        (asset, revision): (AssetId, RevisionId),
        size: PixelSize,
        id: ArtifactId,
        record: impl FnOnce(&Connection, &str, u64) -> Result<()>,
    ) -> Result<Enlarged<'_>> {
        let allowed = self.db(|db| self.permitted(db, asset, revision))?;
        let look = self.prepare(&allowed)?;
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
        let inputs = look.inputs((store_name(base.id), base.sha256.clone()));
        let output = Some("master.tpr");
        let result = task.run_in(look.mode, self, step, inputs, output, pixels(size))?;
        let engine = task.engine.identity(&self.launcher);

        let (mut made, sha256) = self.receive(task, "master.tpr", &result, size)?;
        let table = self.trusted_table(&look)?;
        let judged = self.judge(task, &allowed, table, &base, &mut made)?;
        if let Some(reason) = judged.refusal() {
            self.write_log("guard", reason);
            return Err(REFUSED);
        }
        drop(made);
        Ok(Enlarged {
            pin: self.keep(task, "master.tpr", id, sha256, record)?,
            base: base.sha256.clone(),
            people: allowed.people,
            judged,
            engine,
        })
    }

    /// Contrôle indépendant : le cœur refait tout le calcul, avec ses propres exemplaires du
    /// masque et de la table de couleurs (doc 05).
    fn judge(
        &self,
        task: &mut Task<'_>,
        a: &Allowed,
        table: Option<Lut>,
        base: &Pin<'_>,
        made: &mut Reader,
    ) -> Result<Judged> {
        let mut source = self.open_image(base)?;
        let native = (source.info().width, source.info().height);
        let mut facts = Facts::default();
        facts.complete(&mut source, &a.adjustments)?;
        let facts = Arc::new(facts);
        let recipe = Recipe {
            kelvin: a.rules.shot_kelvin,
            lut: table.clone(),
            protect: a.used_mask().map(|m| Arc::clone(&m.shade)),
            people: a.people.as_ref(),
            ..Recipe::new(&a.adjustments)
        };
        let developer = Developer::new(&recipe, native, &facts, 0)?;
        let mut developed = Developed::new(&mut source, &developer)?;

        // Une retouche locale demande une seconde comparaison, là où quelqu'un est protégé.
        let look_closer = a.is_local() && a.rules.zone() != ProtectedZone::Nobody;
        let rows = made.info().height;
        let more = if look_closer { developer.size().1 } else { 0 };
        let (progress, cancelled) = (&mut *task.progress, task.cancelled);
        let mut tick = |done| {
            progress(JobPhase::Check, done, rows + more);
            !cancelled()
        };
        let exact = check_master(&mut developed, made, &mut |done, _| tick(done))?;
        if exact.is_some() || !look_closer {
            return Ok(Judged::new(a, exact, None));
        }
        let plain = uniform(&a.adjustments);
        let recipe = Recipe {
            kelvin: a.rules.shot_kelvin,
            lut: table,
            ..Recipe::new(&plain)
        };
        let reference = Developer::new(&recipe, native, &facts, 0)?;
        // `source` retient le fichier : c'est bien l'image dont l'empreinte vient d'être vérifiée.
        let mut again = Reader::from_file(open_locked(&self.store_file(base.id))?)?;
        let mut untouched = Developed::new(&mut again, &reference)?;
        let held = |i, j| match &a.mask {
            Some(m) => developer.holds(&m.shade, i, j),
            None => true,
        };
        let mut tick = |done, _| tick(rows + done);
        let shift = compare(&mut untouched, &mut developed, &held, &mut tick)?;
        let exact = shift.is_none().then_some("guard.wrong_shape");
        Ok(Judged::new(a, exact, shift.as_ref()))
    }
}

/// Résultat contrôlé et rangé.
pub struct Enlarged<'a> {
    pub pin: Pin<'a>,
    /// Empreinte de la photo décodée dont il vient.
    pub base: String,
    /// Recette plus douce suivie sur les personnes.
    pub people: Option<Adjustments>,
    pub judged: Judged,
    pub engine: Option<ProvenanceEngine>,
}

pub const REFUSED: Fault = Fault::new(ErrorCode::GuardRejected, "errors.guard_rejected");
