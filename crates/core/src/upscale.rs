//! Agrandissement : plan figé, calcul, contrôle.

use std::sync::Arc;

use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use tp_enhance::REACH;
use tp_enhance::blend::{Choice, Measured};
use tp_enhance::crown::{Crown, Scene};
use tp_export_guard::{check_learnt, check_master, compare, faithful};
use tp_image_core::develop::{Developed, Developer, Facts, Recipe, uniform};
use tp_image_core::geometry::Geometry;
use tp_image_core::lut::Lut;
use tp_image_core::raster::{Opaque, Reader, Rows, hex};
use tp_protocol::adjustments::Adjustments;
use tp_protocol::commands::*;
use tp_protocol::common::*;
use tp_protocol::events::JobPhase;
use tp_protocol::identity::ProtectedZone;
use tp_protocol::worker::*;

use crate::Inner;
use crate::db::{Word, word};
use crate::enhance::{DOCUMENTARY, DRIFTED, LEARNT, Learnt, NO_DOSE, Noted};
use crate::fault::{Fault, Result};
use crate::guard::Judged;
use crate::jobs::{Job, Outcome, insert};
use crate::people::Allowed;
use crate::profiles::Look;
use crate::recipe::{current_revision, recipe_of};
use crate::size::{pixels, target, work_bytes};
use crate::store::{Pin, Task, open_locked, store_name};
use crate::time::now_ms;

const MASTER: &str = "master.tpr";
/// Agrandissement seul. Tout autre parcours est un enchaînement (ADR-20).
const WORKFLOW: (&str, u32) = ("classic-upscale", 1);

/// Fichiers qu'un enchaînement écrira une fois le résultat permis.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Files {
    pub folder: String,
    pub profiles: Vec<Slug>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Step {
    pub asset: AssetId,
    pub revision: RevisionId,
    pub size: PixelSize,
    /// Choisi à l'avance : relancer le travail ne crée pas un second résultat.
    pub artifact: ArtifactId,
    /// Photo rendue à sa taille, sans agrandissement.
    #[serde(default)]
    pub develop: bool,
    /// Détail appris demandé. Le droit de s'en servir se décide au moment du calcul.
    #[serde(default)]
    pub enhance: Option<EnhanceRequest>,
    /// Retouche que l'enchaînement donne à la photo au lancement.
    #[serde(default)]
    pub recipe: Option<Box<Adjustments>>,
    #[serde(default)]
    pub files: Option<Files>,
    /// Sans détail appris, l'enchaînement préfère s'arrêter.
    #[serde(default)]
    pub strict: bool,
    /// Export déjà lancé pour ces fichiers.
    #[serde(default)]
    pub sent: Option<JobId>,
}

/// Ce qu'un plan contient, et ce qu'il laisse de côté.
#[derive(Default)]
pub struct Tally {
    steps: Vec<Step>,
    bytes: u64,
    heaviest: u64,
    refused: Vec<(&'static str, u32)>,
    pub enhanced: bool,
}

/// Ligne d'un résultat rangé : son numéro, sa photo, sa retouche et sa taille.
pub struct Record(pub ArtifactId, pub AssetId, pub RevisionId, pub PixelSize);

impl Record {
    pub fn write(&self, db: &Connection, sha: &str, bytes: u64) -> Result<()> {
        let Self(id, asset, revision, size) = self;
        db.execute(
            "INSERT INTO artifacts(id, asset_id, revision_id, kind, sha256, width, height,
               size_bytes, stored, last_used, created_at)
             VALUES (?1, ?2, ?3, 'master', ?4, ?5, ?6, ?7, 1, ?8, ?8)
             ON CONFLICT(id) DO UPDATE SET sha256 = ?4, size_bytes = ?7, stored = 1,
               last_used = ?8",
            (
                word(id),
                word(asset),
                word(revision),
                sha,
                size.width,
                size.height,
                bytes,
                now_ms(),
            ),
        )?;
        Ok(())
    }
}

impl Tally {
    pub fn refuse(&mut self, key: &'static str) {
        match self.refused.iter_mut().find(|r| r.0 == key) {
            Some(r) => r.1 += 1,
            None => self.refused.push((key, 1)),
        }
    }

    pub fn add(&mut self, step: Step, needed: u64) {
        self.bytes += needed;
        self.heaviest = self.heaviest.max(needed);
        self.steps.push(step);
    }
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
            return self.plan_flow(r);
        }
        if r.folder_grant_id.is_some() {
            return Err(Fault::invalid("errors.invalid_request"));
        }
        let mut tally = Tally::default();
        // Un dosage nul est la méthode classique.
        let enhance = r.enhance.as_ref().filter(|e| e.strength.0 > 0.0);
        let sources = self.check_sources(&r.asset_ids)?;
        for asset in &r.asset_ids {
            let revision = self.db(|db| current_revision(db, *asset))?;
            let (from, channels) = self.developed_size(*asset, revision)?;
            let source = sources.get(asset).copied();
            if source.unwrap_or(AssetStatus::Missing) == AssetStatus::Missing {
                tally.refuse("plan.source_missing");
                continue;
            }
            let rules = self.db(|db| self.rules(db, *asset))?;
            if enhance.is_some() && rules.mode == IdentityMode::Documentary {
                tally.refuse(DOCUMENTARY.key);
                continue;
            }
            match target(from, r.dimension, r.upscale_only) {
                Ok(size) => {
                    let whole = self.asset_size(*asset)?.0;
                    let mut needed = work_bytes(whole, channels) + work_bytes(size, channels);
                    if let Some(ask) = enhance {
                        match self.unfit(&rules, (from, size), ask) {
                            // La photo se fait quand même, par la méthode classique.
                            Some(reason) => tally.refuse(reason),
                            None => {
                                tally.enhanced = true;
                                needed += work_bytes(from, 3) + work_bytes(size, 3);
                            }
                        }
                    }
                    let step = Step {
                        asset: *asset,
                        revision,
                        size,
                        artifact: ArtifactId::random(),
                        develop: r.dimension.is_none(),
                        enhance: enhance.cloned(),
                        strict: false,
                        sent: None,
                        recipe: None,
                        files: None,
                    };
                    tally.add(step, needed);
                }
                Err(e) if e.key.starts_with("plan.") => tally.refuse(e.key),
                Err(e) => return Err(e),
            }
        }
        self.conclude(tally, r.asset_ids.len())
    }

    /// Fige le plan : ce qui sera fait, la place qu'il faut, ce qui est laissé de côté.
    pub fn conclude(&self, mut tally: Tally, asked: usize) -> Result<BatchPlanResponse> {
        let Some(first) = tally.steps.first() else {
            let why = tally.refused.first();
            return Err(Fault::invalid(
                why.map_or("errors.invalid_request", |r| r.0),
            ));
        };
        let output_size = (asked == 1).then_some(first.size);
        let free = tp_platform::files::free_space(&self.folders.work)?;
        if tally.heaviest > free {
            tally.refuse("plan.low_disk");
        }
        let Tally {
            steps,
            bytes,
            heaviest,
            refused,
            enhanced,
        } = tally;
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
            duration_ms: self.expected_duration(total, enhanced)?,
            warnings: refused.into_iter().map(warning).collect(),
        })
    }

    /// Durée tirée des vingt derniers agrandissements réellement mesurés, avec ou sans détail
    /// appris.
    pub fn expected_duration(&self, pixels: u64, enhanced: bool) -> Result<Option<u64>> {
        let sql = "SELECT sum(ms), sum(px) FROM (
            SELECT j.elapsed_ms AS ms, a.width * a.height AS px FROM jobs j
            JOIN artifacts a ON a.id = j.artifact_id
            WHERE j.kind = 'upscale' AND j.state IN ('completed', 'needs_review')
              AND (json_extract(a.engine, '$.learnt') IS NOT NULL) = ?1
            ORDER BY j.seq DESC LIMIT 20)";
        let (ms, px): (Option<u64>, Option<u64>) =
            self.db(|db| Ok(db.query_row(sql, [enhanced], |r| Ok((r.get(0)?, r.get(1)?)))?))?;
        let rate = ms.zip(px).filter(|(_, px)| *px > 0);
        Ok(rate.map(|(ms, px)| (ms as f64 / px as f64 * pixels as f64) as u64))
    }

    pub fn start_batch(&self, r: &BatchStartRequest) -> Result<BatchStartResponse> {
        let mut response = None;
        let receipt = self.arrange(|db, undo| {
            let (body, started) = open_plan(db, "batch", r.plan_id, &r.plan_hash)?;
            if let Some(batch) = started {
                let mut q = db.prepare("SELECT id FROM jobs WHERE batch_id = ?1 ORDER BY seq")?;
                let ids = q.query_map([&batch], |r| Ok(r.get::<_, Word<_>>(0)?.0))?;
                response = Some(BatchStartResponse {
                    batch_id: serde_json::from_value(batch.clone().into())?,
                    job_ids: ids.collect::<rusqlite::Result<_>>()?,
                    change_id: None,
                });
                return Ok(());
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
            for mut s in steps {
                self.dress(db, undo, &mut s)?;
                let body = serde_json::to_string(&s)?;
                let kind = if s.develop {
                    JobKind::Develop
                } else {
                    JobKind::Upscale
                };
                job_ids.push(insert(db, kind, Some(batch), Some(s.asset), &body)?);
            }
            response = Some(BatchStartResponse {
                batch_id: batch,
                job_ids,
                change_id: None,
            });
            Ok(())
        })?;
        let mut response = response.ok_or(Fault::ENGINE)?;
        response.change_id = receipt.change_id;
        if receipt.changed > 0 {
            self.redraw_thumbs();
        }
        self.wake();
        Ok(response)
    }

    pub fn upscale(&self, task: &mut Task<'_>, job: &Job) -> Result<Outcome> {
        let s: Step = serde_json::from_str(&job.body)?;
        // Seuls les fichiers manquaient : le résultat et l'avis donné restent valables.
        if s.files.is_some() && self.db(|db| Ok(self.exportable(db, s.artifact).is_ok()))? {
            return Ok(Outcome {
                artifact: Some(s.artifact),
                review: None,
                kept: true,
            });
        }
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
            let wanted = (s.size, s.enhance.as_ref(), s.strict);
            self.enlarge(&mut task, photo, wanted, s.artifact, |db, sha, bytes| {
                Record(s.artifact, s.asset, s.revision, s.size).write(db, sha, bytes)
            })?
        };
        self.note_made(s.artifact, &made)?;
        Ok(Outcome {
            artifact: Some(s.artifact),
            review: made.judged.doubt(),
            kept: false,
        })
    }

    /// Note l'avis du contrôle et la manière dont le résultat a été fait.
    pub fn note_made(&self, artifact: ArtifactId, made: &Enlarged<'_>) -> Result<()> {
        self.transaction(|db| {
            // Ce que le rapport de provenance dira : noté maintenant, jamais redéduit.
            let sql = "UPDATE artifacts SET engine = ?2, people_json = ?3 WHERE id = ?1";
            let noted = serde_json::to_string(&made.noted)?;
            let people = made
                .people
                .as_ref()
                .map(serde_json::to_string)
                .transpose()?;
            db.execute(sql, (word(&artifact), noted, people))?;
            let (result, base) = (&made.pin.sha256, &made.base);
            self.record_guard(db, (artifact, None), result, base, &made.judged)
        })?;
        Ok(())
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
        (size, ask, strict): (PixelSize, Option<&EnhanceRequest>, bool),
        id: ArtifactId,
        record: impl FnOnce(&Connection, &str, u64) -> Result<()>,
    ) -> Result<Enlarged<'_>> {
        let allowed = self.db(|db| self.permitted(db, asset, revision))?;
        if ask.is_some() && allowed.rules.mode == IdentityMode::Documentary {
            return Err(DOCUMENTARY);
        }
        let look = self.prepare(&allowed)?;
        let base = self.base(task, asset)?;
        let (from, channels) = self.developed_size(asset, revision)?;
        let mut because = None;
        if let Some(ask) = ask {
            match self.enhance(task, &allowed, (&look, &base), (from, size), ask)? {
                Ok(kept) => return self.keep_enlarged(task, id, &base, allowed, kept, record),
                Err(reason) if strict => {
                    return Err(Fault::new(ErrorCode::ModelUnavailable, reason));
                }
                Err(reason) => because = Some(reason),
            }
        }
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
        let result = task.run_in(look.mode, self, step, inputs, Some(MASTER), pixels(size))?;
        let engine = task.engine.identity(&self.launcher);

        let (mut made, sha256) = self.receive(task, MASTER, &result, size)?;
        let table = self.trusted_table(&look)?;
        let (judged, _) = self.judge(task, &allowed, table, &base, &mut made, None)?;
        self.pass(&judged)?;
        drop(made);
        Ok(Enlarged {
            pin: self.keep(task, MASTER, id, sha256, record)?,
            base: base.sha256.clone(),
            people: allowed.people,
            judged: judged.because(because),
            noted: Noted {
                engine,
                learnt: None,
                because: because.map(|k| MessageKey(k.into())),
            },
        })
    }

    fn pass(&self, judged: &Judged) -> Result<()> {
        let Some(reason) = judged.refusal() else {
            return Ok(());
        };
        self.write_log("guard", reason);
        Err(REFUSED)
    }

    /// Agrandit avec un modèle appris, puis contrôle. Rend la raison de s'en tenir à la méthode
    /// classique s'il n'est pas permis, pas prêt, ou si son image ne convient pas.
    fn enhance(
        &self,
        task: &mut Task<'_>,
        allowed: &Allowed,
        (look, base): (&Look, &Pin<'_>),
        (from, size): (PixelSize, PixelSize),
        ask: &EnhanceRequest,
    ) -> Result<std::result::Result<(Judged, Noted, String), &'static str>> {
        if let Some(reason) = self.unfit(&allowed.rules, (from, size), ask) {
            return Ok(Err(reason));
        }
        let guarded = allowed.mask.is_some();
        // Hors de la zone « personne », le masque est toujours là : sinon, rien d'appris.
        if guarded != (allowed.rules.zone() == ProtectedZone::People) {
            return Err(REFUSED);
        }
        let lent = allowed.mask.as_ref().map(|m| self.lend_mask(m));
        let look = match lent.transpose()? {
            Some(mask) => look.clone().with_mask(mask),
            None => look.clone(),
        };
        let table = self.trusted_table(&look)?;
        match self.learn(task, (&look, guarded), base, (from, size), ask)? {
            Ok(learnt) => {
                let look = (&look, guarded, table);
                self.settle_learnt(task, allowed, look, base, learnt, (size, ask))
            }
            Err(reason) => Ok(Err(reason)),
        }
    }

    /// Range un résultat qui a passé le contrôle.
    pub fn keep_enlarged(
        &self,
        task: &Task<'_>,
        id: ArtifactId,
        base: &Pin<'_>,
        allowed: Allowed,
        (judged, noted, sha256): (Judged, Noted, String),
        record: impl FnOnce(&Connection, &str, u64) -> Result<()>,
    ) -> Result<Enlarged<'_>> {
        Ok(Enlarged {
            pin: self.keep(task, MASTER, id, sha256, record)?,
            base: base.sha256.clone(),
            people: allowed.people,
            judged,
            noted,
        })
    }

    /// Compose et contrôle une image de modèle, calculée ici ou reçue d'un service : la même
    /// composition, la même garde.
    pub fn settle_learnt(
        &self,
        task: &mut Task<'_>,
        allowed: &Allowed,
        (look, guarded, table): (&Look, bool, Option<Lut>),
        base: &Pin<'_>,
        mut learnt: Learnt,
        (size, ask): (PixelSize, &EnhanceRequest),
    ) -> Result<std::result::Result<(Judged, Noted, String), &'static str>> {
        let look = (look, guarded);
        let folder = self.folders.job(task.job);
        let (result, choice) = self.compose(task, look, base, &learnt, (size, ask), MASTER)?;
        let (mut made, sha256) = self.receive(task, MASTER, &result, size)?;
        let engine = task.engine.identity(&self.launcher);
        let told = Some((&mut learnt.reader, choice));
        let (judged, seen) = self.judge(task, allowed, table, base, &mut made, told)?;
        drop(made);
        self.pass(&judged)?;
        let seen = seen.ok_or(REFUSED)?;
        let reason = match choice.step {
            0 => Some(NO_DOSE),
            _ => (!faithful(&seen)).then_some(DRIFTED),
        };
        let noted = learnt.noted(ask, choice, seen.seam);
        drop(learnt);
        std::fs::remove_file(folder.join(LEARNT))?;
        if let Some(reason) = reason {
            let [mean, worst] = [seen.drift.mean, seen.drift.worst];
            self.write_log("enhance", &format!("{reason} : {mean:.4}, {worst:.4}"));
            std::fs::remove_file(folder.join(MASTER))?;
            return Ok(Err(reason));
        }
        let noted = Noted {
            engine,
            learnt: Some(noted),
            because: None,
        };
        Ok(Ok((judged.with_learnt(&seen), noted, sha256)))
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
        learnt: Option<(&mut Reader, Choice)>,
    ) -> Result<(Judged, Option<Measured>)> {
        let mut source = self.open_image(base)?;
        let native = (source.info().width, source.info().height);
        let mut facts = Facts::default();
        facts.complete(&mut source, &a.adjustments)?;
        let recipe = Recipe {
            kelvin: a.rules.shot_kelvin,
            lut: table.clone(),
            protect: a.used_mask().map(|m| Arc::clone(&m.shade)),
            people: a.people.as_ref(),
            ..Recipe::new(&a.adjustments)
        };
        facts.mend(&mut source, &a.adjustments, recipe.protect.as_ref())?;
        let facts = Arc::new(facts);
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
        let (exact, seen) = match learnt {
            None => (
                check_master(&mut developed, made, &mut |done, _| tick(done))?,
                None,
            ),
            Some((learnt, choice)) => {
                let shield = a.mask.as_ref().map(|m| m.guarded().ok_or(REFUSED));
                let shield = shield.transpose()?;
                let crown = shield.map(|s| Crown::new(&s, native, REACH).ok_or(REFUSED));
                let crown = crown.transpose()?;
                let scene = Scene {
                    geometry: developer.geometry(),
                    photo: native,
                    to: made.info(),
                    crown: crown.as_ref(),
                };
                let checked = check_learnt(
                    &mut developed,
                    learnt,
                    made,
                    &scene,
                    choice,
                    &mut |done, _| tick(done),
                )?;
                (checked.refusal, Some(checked.measured))
            }
        };
        if exact.is_some() || !look_closer {
            return Ok((Judged::new(a, exact, None), seen));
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
        // Un fond rendu transparent ajoute une opacité que la référence n'a pas.
        let shift = if developed.info().channels == 4 {
            compare(
                &mut Opaque(&mut untouched),
                &mut developed,
                &held,
                &mut tick,
            )?
        } else {
            compare(&mut untouched, &mut developed, &held, &mut tick)?
        };
        let exact = shift.is_none().then_some("guard.wrong_shape");
        Ok((Judged::new(a, exact, shift.as_ref()), seen))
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
    pub noted: Noted,
}

pub const REFUSED: Fault = Fault::new(ErrorCode::GuardRejected, "errors.guard_rejected");
