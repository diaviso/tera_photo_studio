//! File de travaux durable (doc 09). Chaque changement d'état passe par ici.

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension, Row};
use tp_protocol::commands::{JobKind, JobReport, JobReportItem, JobState, JobSummary};
use tp_protocol::common::*;
use tp_protocol::events::{
    BatchStateChanged, EventBody, JobPhase, JobProgress, JobStateChanged, ReviewRequired,
};

use crate::db::{Word, word};
use crate::engine::Engine;
use crate::fault::{Fault, Result};
use crate::finder::Finder;
use crate::store::Task;
use crate::time::{now_ms, text};
use crate::{Inner, lock};

/// Essais automatiques après une panne passagère, le premier compris.
const ATTEMPTS: u32 = 3;
/// Un moteur sans travail est arrêté pour rendre sa mémoire.
const IDLE: Duration = Duration::from_secs(60);
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

pub struct Job {
    pub id: JobId,
    pub kind: JobKind,
    pub batch: Option<BatchId>,
    pub attempt: u32,
    pub body: String,
}

/// Ce qu'un travail terminé laisse au catalogue.
#[derive(Default)]
pub struct Outcome {
    pub artifact: Option<ArtifactId>,
    /// Raison pour laquelle ce résultat attend l'avis de l'utilisateur.
    pub review: Option<&'static str>,
    /// Résultat déjà là, contrôlé et permis : rien n'a été recalculé.
    pub kept: bool,
}

pub const SUMMARY: &str = "SELECT j.seq, j.id, j.kind, j.batch_id, j.asset_id, j.state, j.version,
    j.attempt, j.error_code, j.report, j.created_at, j.updated_at,
    a.id, a.sha256, a.width, a.height, a.revision_id
    FROM jobs j LEFT JOIN artifacts a ON a.id = j.artifact_id";

fn optional<T: serde::de::DeserializeOwned>(r: &Row<'_>, i: usize) -> rusqlite::Result<Option<T>> {
    Ok(r.get::<_, Option<Word<T>>>(i)?.map(|w| w.0))
}

/// Rend aussi le rang du travail, pour la pagination.
pub fn summary(r: &Row<'_>) -> rusqlite::Result<(i64, JobSummary)> {
    let report: Option<String> = r.get(9)?;
    let artifact = match (optional(r, 12)?, optional(r, 16)?) {
        (Some(artifact_id), Some(revision_id)) => Some(ArtifactRef {
            artifact_id,
            sha256: Sha256Hex(r.get(13)?),
            size: PixelSize {
                width: r.get(14)?,
                height: r.get(15)?,
            },
            revision_id,
        }),
        _ => None,
    };
    let job = JobSummary {
        job_id: r.get::<_, Word<_>>(1)?.0,
        kind: r.get::<_, Word<_>>(2)?.0,
        batch_id: optional(r, 3)?,
        asset_id: optional(r, 4)?,
        state: r.get::<_, Word<_>>(5)?.0,
        version: r.get(6)?,
        attempt: r.get(7)?,
        error_code: optional(r, 8)?,
        artifact,
        report: report.and_then(|t| serde_json::from_str(&t).ok()),
        created_at: text(r.get(10)?),
        updated_at: text(r.get(11)?),
    };
    Ok((r.get(0)?, job))
}

pub fn read(db: &Connection, id: JobId) -> Result<JobSummary> {
    let sql = format!("{SUMMARY} WHERE j.id = ?1");
    let row = db.query_row(&sql, [word(&id)], summary).optional()?;
    row.map(|r| r.1).ok_or(Fault::missing("errors.job_unknown"))
}

pub fn insert(
    db: &Connection,
    kind: JobKind,
    batch: Option<BatchId>,
    asset: Option<AssetId>,
    body: &str,
) -> Result<JobId> {
    let id = JobId::random();
    db.execute(
        "INSERT INTO jobs(id, kind, batch_id, asset_id, state, body, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'queued', ?5, ?6, ?6)",
        (
            word(&id),
            word(&kind),
            batch.map(|b| word(&b)),
            asset.map(|a| word(&a)),
            body,
            now_ms(),
        ),
    )?;
    Ok(id)
}

/// États où plus rien ne se calcule. Un résultat à vérifier attend l'utilisateur, pas
/// l'ordinateur.
pub const OVER: &str =
    "('completed', 'needs_review', 'needs_reconciliation', 'cancelled', 'failed')";

impl Inner {
    pub fn wake(&self) {
        *lock(&self.work_count) += 1;
        self.work_wake.notify_all();
    }

    pub fn unfinished(&self) -> Result<u32> {
        let sql = format!("SELECT count(*) FROM jobs WHERE state NOT IN {OVER}");
        self.db(|db| Ok(db.query_row(&sql, [], |r| r.get(0))?))
    }

    /// Travaux demandés par l'utilisateur. L'analyse et la recherche des personnes n'en sont
    /// pas : elles reprennent seules à la prochaine ouverture.
    pub fn requested(&self) -> Result<u32> {
        let sql = format!(
            "SELECT count(*) FROM jobs WHERE state NOT IN {OVER}
             AND state != 'paused' AND kind NOT IN ('analyze', 'people')"
        );
        self.db(|db| Ok(db.query_row(&sql, [], |r| r.get(0))?))
    }

    /// Après une fermeture ou une panne : rien ne reste « en cours ».
    pub fn recover(&self) -> Result<()> {
        self.transaction(|db| {
            Self::recover_remote(db)?;
            db.execute(
                "UPDATE jobs SET state = 'cancelled', version = version + 1
                 WHERE state = 'cancel_requested'",
                [],
            )?;
            db.execute(
                "UPDATE jobs SET state = 'paused', version = version + 1
                 WHERE state = 'pause_requested'",
                [],
            )?;
            // Un travail interrompu trois fois sans avancer attend une décision.
            db.execute(
                "UPDATE jobs SET version = version + 1, error_code = 'INTERNAL',
                   state = iif(attempt >= ?1, 'failed', 'queued')
                 WHERE state IN ('running', 'qc', 'exporting')",
                [ATTEMPTS],
            )?;
            db.execute(
                "UPDATE jobs SET error_code = NULL WHERE state = 'queued'",
                [],
            )?;
            Ok(())
        })?;
        self.clean_work_folder()?;
        self.deliver_late()
    }

    pub fn spawn_threads(self: &Arc<Self>) -> Vec<JoinHandle<()>> {
        // Importer des photos n'attend pas la fin d'un long lot.
        let lanes: [(&str, &'static str); 4] = [
            ("tp-import", "('import', 'relink', 'analyze')"),
            (
                "tp-process",
                "('upscale', 'develop', 'export', 'sheet', 'benchmark')",
            ),
            // Attendre un service externe ne retient pas les calculs d'ici.
            ("tp-remote", "('remote')"),
            ("tp-people", "('people')"),
        ];
        let mut threads: Vec<_> = lanes
            .into_iter()
            .filter_map(|(name, kinds)| {
                let inner = Arc::clone(self);
                let body = move || inner.lane(kinds);
                thread::Builder::new().name(name.into()).spawn(body).ok()
            })
            .collect();
        let inner = Arc::clone(self);
        let previews = thread::Builder::new().name("tp-preview".into());
        threads.extend(previews.spawn(move || inner.preview_lane()).ok());
        let inner = Arc::clone(self);
        let care = thread::Builder::new().name("tp-care".into());
        threads.extend(care.spawn(move || inner.care_lane()).ok());
        let inner = Arc::clone(self);
        let models = thread::Builder::new().name("tp-models".into());
        threads.extend(models.spawn(move || inner.model_lane()).ok());
        threads
    }

    /// Soins de fond : copie du jour, présence des originaux, photos à mesurer et à regarder.
    fn care_lane(&self) {
        const EVERY: Duration = Duration::from_secs(3600);
        let note = |what: &str, done: Result<()>| {
            if let Err(e) = done {
                self.write_log(what, e.key);
            }
        };
        note("backup.daily", self.daily_backup());
        note("sources", self.check_all_sources());
        note("analyze", self.analyze_leftovers());
        note("people", self.seek_people());
        let mut last = Instant::now();
        while !self.stopping() {
            let mut asked = lock(&self.to_look);
            if asked.is_empty() {
                let wait = self.look_wake.wait_timeout(asked, Duration::from_secs(5));
                asked = wait.map_or_else(|e| e.into_inner().0, |r| r.0);
            }
            let ids = std::mem::take(&mut *asked);
            drop(asked);
            if !ids.is_empty() {
                note("sources", self.check_sources(&ids).map(|_| ()));
            }
            // Une fenêtre laissée ouverte plusieurs jours a aussi sa copie.
            if last.elapsed() > EVERY {
                last = Instant::now();
                note("backup.daily", self.daily_backup());
            }
        }
    }

    /// Fait vérifier que ces originaux sont encore là, sans attendre la réponse.
    pub fn look(&self, ids: Vec<AssetId>) {
        *lock(&self.to_look) = ids;
        self.look_wake.notify_all();
    }

    /// Vrai si un import ou une recherche attend que l'analyse lui laisse la place.
    pub fn import_waiting(&self) -> Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM jobs WHERE state IN ('queued', 'retry_wait')
                   AND kind IN ('import', 'relink') AND not_before <= ?1)";
        self.db(|db| Ok(db.query_row(sql, [now_ms()], |r| r.get(0))?))
    }

    pub fn save_body<T: serde::Serialize>(&self, id: JobId, body: &T) -> Result<()> {
        let text = serde_json::to_string(body)?;
        self.db(|db| {
            let sql = "UPDATE jobs SET body = ?2 WHERE id = ?1";
            db.execute(sql, (word(&id), text))?;
            Ok(())
        })
    }

    fn lane(&self, kinds: &str) {
        let (mut engine, mut finder) = (Engine::default(), Finder::default());
        let mut last_work = Instant::now();
        while !self.stopping() {
            let seen = *lock(&self.work_count);
            match self.claim(kinds) {
                Ok(Some(job)) => {
                    self.perform(&mut engine, &mut finder, &job);
                    last_work = Instant::now();
                }
                other => {
                    if let Err(e) = other {
                        self.write_log("queue", e.key);
                    }
                    if last_work.elapsed() > IDLE {
                        engine.stop();
                        finder.stop();
                        self.rest_enhancer(false);
                    }
                    let count = lock(&self.work_count);
                    if *count == seen {
                        // Le délai sert aux essais différés.
                        let _ = self.work_wake.wait_timeout(count, Duration::from_secs(1));
                    }
                }
            }
        }
    }

    fn claim(&self, kinds: &str) -> Result<Option<Job>> {
        let sql = format!(
            "SELECT id, kind, batch_id, attempt, body, version FROM jobs
             WHERE state IN ('queued', 'retry_wait') AND not_before <= ?1 AND kind IN {kinds}
             ORDER BY kind = 'analyze', rank DESC, seq LIMIT 1"
        );
        let found = self.transaction(|db| {
            let row = db
                .query_row(&sql, [now_ms()], |r| {
                    let job = Job {
                        id: r.get::<_, Word<_>>(0)?.0,
                        kind: r.get::<_, Word<_>>(1)?.0,
                        batch: optional(r, 2)?,
                        attempt: r.get::<_, u32>(3)? + 1,
                        body: r.get(4)?,
                    };
                    Ok((job, r.get::<_, u32>(5)?))
                })
                .optional()?;
            let Some((job, version)) = row else {
                return Ok(None);
            };
            db.execute(
                "UPDATE jobs SET state = 'running', version = version + 1, attempt = ?2,
                   error_code = NULL, updated_at = ?3 WHERE id = ?1",
                (word(&job.id), job.attempt, now_ms()),
            )?;
            // Posé avant la fin de la transaction : une annulation le trouvera.
            lock(&self.running).insert(job.id, Arc::new(AtomicBool::new(false)));
            Ok(Some((job, version + 1)))
        })?;
        Ok(found.map(|(job, version)| {
            self.announce(job.id, JobState::Running, version, None);
            job
        }))
    }

    pub fn announce(&self, job_id: JobId, state: JobState, version: u32, error: Option<ErrorCode>) {
        self.emit(EventBody::JobState(JobStateChanged {
            job_id,
            state,
            version,
            error_code: error,
        }));
    }

    fn perform(&self, engine: &mut Engine, finder: &mut Finder, job: &Job) {
        let flag = lock(&self.running)
            .get(&job.id)
            .cloned()
            .unwrap_or_default();
        let cancelled = || flag.load(Ordering::SeqCst) || self.stopping();
        let mut last: Option<(Instant, JobPhase)> = None;
        let mut progress = |phase: JobPhase, done: u32, total: u32| {
            let recent = last.is_some_and(|(at, p)| p == phase && at.elapsed() < PROGRESS_EVERY);
            if recent && done < total {
                return;
            }
            last = Some((Instant::now(), phase));
            self.emit(EventBody::JobProgress(JobProgress {
                job_id: job.id,
                phase,
                done: Some(done.min(total)),
                total: Some(total),
                eta_ms: None,
            }));
        };
        let mut task = Task {
            engine,
            job: job.id,
            cancelled: &cancelled,
            progress: &mut progress,
        };
        let started = Instant::now();
        let folder = self.folders.job(job.id);
        let result = fs::create_dir_all(&folder)
            .map_err(Fault::from)
            .and_then(|()| match job.kind {
                JobKind::Import => self.import(&mut task, job),
                JobKind::Upscale | JobKind::Develop => self.upscale(&mut task, job),
                JobKind::Export => self.export(&mut task, job),
                JobKind::Sheet => self.sheet(&mut task, job),
                JobKind::Remote => self.remote(&mut task, job),
                JobKind::Benchmark => self.benchmark(&mut task, job),
                JobKind::Analyze => self.analyze(&mut task, job),
                JobKind::Relink => self.relink(&mut task, job),
                JobKind::People => self.search_all(&mut task, finder, job),
            });
        let _ = fs::remove_dir_all(&folder);
        if let Err(e) = self.finish(job, result, started.elapsed()) {
            self.write_log("finish", e.key);
        }
        lock(&self.running).remove(&job.id);
        self.announce_batch(job.batch);
        match job.kind {
            JobKind::Import | JobKind::Relink => {
                if let Err(e) = self.seek_people() {
                    self.write_log("people", e.key);
                }
            }
            JobKind::People => self.search_again(),
            _ => {}
        }
    }

    /// Passe au contrôle, sauf si une annulation vient d'être demandée.
    pub fn enter_check(&self, id: JobId) -> Result<()> {
        let version = self.db(|db| {
            let changed = db.execute(
                "UPDATE jobs SET state = 'qc', version = version + 1, updated_at = ?2
                 WHERE id = ?1 AND state = 'running'",
                (word(&id), now_ms()),
            )?;
            Ok((changed == 1).then_some(read(db, id)?.version))
        })?;
        if let Some(version) = version {
            self.announce(id, JobState::Qc, version, None);
        }
        Ok(())
    }

    fn finish(&self, job: &Job, result: Result<Outcome>, elapsed: Duration) -> Result<()> {
        let error = result.as_ref().err().cloned();
        if let Some(e) = &error
            && ![Fault::CANCELLED, Fault::LATER, Fault::PAUSED].contains(e)
        {
            self.write_log(&format!("job.{}", word(&job.kind)), e.key);
        }
        let outcome = result.unwrap_or_default();
        let review = outcome.artifact.zip(outcome.review);
        let sql = "SELECT state = 'pause_requested' FROM jobs WHERE id = ?1";
        let pausing: bool = self.db(|db| Ok(db.query_row(sql, [word(&job.id)], |r| r.get(0))?))?;
        let (state, wait) = match &error {
            None if review.is_some() => (JobState::NeedsReview, 0),
            None => (JobState::Completed, 0),
            // Fermeture de l'application : le travail reprendra, sans compter un essai.
            Some(e) if *e == Fault::PAUSED => (JobState::Paused, 0),
            Some(e) if *e == Fault::CANCELLED && pausing => (JobState::Paused, 0),
            Some(e) if *e == Fault::CANCELLED && self.stopping() => (JobState::Queued, 0),
            Some(e) if *e == Fault::LATER => (JobState::Queued, 0),
            Some(e) if *e == Fault::CANCELLED => (JobState::Cancelled, 0),
            // Un export note l'échec de chaque fichier : le relancer revient à l'utilisateur.
            Some(e) if e.transient() && job.attempt < ATTEMPTS && job.kind != JobKind::Export => {
                (JobState::RetryWait, 1000 << job.attempt)
            }
            Some(e) if e.code == ErrorCode::RemoteUnknown => (JobState::NeedsReconciliation, 0),
            Some(_) => (JobState::Failed, 0),
        };
        let shown = match state {
            JobState::Failed | JobState::RetryWait | JobState::NeedsReconciliation => {
                error.map(|e| e.code)
            }
            _ => None,
        };
        let version = self.db(|db| {
            db.execute(
                "UPDATE jobs SET state = ?2, version = version + 1, error_code = ?3,
                   not_before = ?4, artifact_id = coalesce(?5, artifact_id),
                   elapsed_ms = iif(?9, elapsed_ms, ?6),
                   attempt = attempt - ?7, updated_at = ?8 WHERE id = ?1",
                (
                    word(&job.id),
                    word(&state),
                    shown.map(|c| word(&c)),
                    now_ms() + wait,
                    outcome.artifact.map(|a| word(&a)),
                    elapsed.as_millis() as i64,
                    u32::from(matches!(state, JobState::Queued | JobState::Paused)),
                    now_ms(),
                    outcome.kept,
                ),
            )?;
            Ok(read(db, job.id)?.version)
        })?;
        let (state, version, shown) = (self.hand_over(job.id)?)
            .map_or((state, version, shown), |(version, code)| {
                (JobState::Failed, version, Some(code))
            });
        self.announce(job.id, state, version, shown);
        if let Some((artifact_id, reason)) = review {
            self.emit(EventBody::GuardReviewRequired(ReviewRequired {
                job_id: job.id,
                artifact_id,
                reason_key: MessageKey(reason.into()),
            }));
        }
        // La photo rejoint les « agrandies ».
        if state == JobState::Completed && matches!(job.kind, JobKind::Upscale | JobKind::Remote) {
            self.touch();
        }
        Ok(())
    }

    /// Écrit les fichiers d'un enchaînement. S'ils ne peuvent pas partir, le travail n'est pas
    /// fait : il échoue, et peut se relancer sans rien recalculer.
    pub fn hand_over(&self, job: JobId) -> Result<Option<(u32, ErrorCode)>> {
        let Err(e) = self.deliver(job) else {
            return Ok(None);
        };
        self.write_log("flow.deliver", e.key);
        let version = self.db(|db| {
            db.execute(
                "UPDATE jobs SET state = 'failed', version = version + 1, error_code = ?2,
                   updated_at = ?3 WHERE id = ?1",
                (word(&job), word(&e.code), now_ms()),
            )?;
            Ok(read(db, job)?.version)
        })?;
        Ok(Some((version, e.code)))
    }

    /// L'avis de l'utilisateur termine le travail qui a fait ce résultat. Il peut changer
    /// d'avis : le dernier compte.
    pub fn settle(
        &self,
        db: &Connection,
        artifact: ArtifactId,
        accepted: bool,
    ) -> Result<Option<JobSummary>> {
        let state = if accepted {
            JobState::Completed
        } else {
            JobState::Cancelled
        };
        let sql = "SELECT id FROM jobs WHERE artifact_id = ?1 AND state != ?2
                   AND state IN ('completed', 'needs_review', 'cancelled')";
        let found = db.query_row(sql, (word(&artifact), word(&state)), |r| {
            Ok(r.get::<_, Word<_>>(0)?.0)
        });
        let Some(id) = found.optional()? else {
            return Ok(None);
        };
        db.execute(
            "UPDATE jobs SET state = ?2, version = version + 1, updated_at = ?3 WHERE id = ?1",
            (word(&id), word(&state), now_ms()),
        )?;
        Ok(Some(read(db, id)?))
    }

    pub fn settled(&self, job: &JobSummary) {
        let (state, version, error) = match self.hand_over(job.job_id) {
            Ok(Some((version, code))) => (JobState::Failed, version, Some(code)),
            _ => (job.state, job.version, None),
        };
        self.announce(job.job_id, state, version, error);
        self.announce_batch(job.batch_id);
        self.touch();
    }

    pub fn announce_batch(&self, batch: Option<BatchId>) {
        let Some(batch_id) = batch else { return };
        let sql = "SELECT count(*), sum(state = 'completed'), sum(state = 'failed'),
                   sum(state = 'cancelled'), sum(state = 'needs_review')
                   FROM jobs WHERE batch_id = ?1";
        let counts = self.db(|db| {
            Ok(db.query_row(sql, [word(&batch_id)], |r| {
                Ok(BatchStateChanged {
                    batch_id,
                    total: r.get(0)?,
                    completed: r.get(1)?,
                    failed: r.get(2)?,
                    cancelled: r.get(3)?,
                    needs_review: r.get(4)?,
                })
            })?)
        });
        if let Ok(b) = counts {
            self.emit(EventBody::BatchState(b));
        }
    }

    /// Refuse une demande fondée sur un état dépassé.
    fn change(
        &self,
        id: JobId,
        version: u32,
        decide: impl FnOnce(JobState) -> Option<JobState>,
        set: &str,
    ) -> Result<JobSummary> {
        let job = self.transaction(|db| {
            let job = read(db, id)?;
            if job.version != version {
                return Err(Fault::invalid("errors.changed_meanwhile"));
            }
            let to = decide(job.state).ok_or(Fault::invalid("errors.not_possible_now"))?;
            let sql = format!(
                "UPDATE jobs SET state = ?2, version = version + 1, updated_at = ?3 {set}
                 WHERE id = ?1"
            );
            db.execute(&sql, (word(&id), word(&to), now_ms()))?;
            read(db, id)
        })?;
        self.announce(id, job.state, job.version, None);
        self.announce_batch(job.batch_id);
        Ok(job)
    }

    pub fn cancel(&self, id: JobId, version: u32) -> Result<JobSummary> {
        let decide = |state| match state {
            JobState::Queued | JobState::RetryWait | JobState::Paused => Some(JobState::Cancelled),
            JobState::Running | JobState::Qc | JobState::PauseRequested => {
                Some(JobState::CancelRequested)
            }
            _ => None,
        };
        let job = self.change(id, version, decide, "")?;
        if let Some(flag) = lock(&self.running).get(&id) {
            flag.store(true, Ordering::SeqCst);
        }
        if job.kind == JobKind::Export && job.state == JobState::Cancelled {
            self.close_exports(id, None)?;
        }
        Ok(job)
    }

    pub fn retry(&self, id: JobId, version: u32) -> Result<JobSummary> {
        let decide = |state| match state {
            JobState::Failed | JobState::Cancelled => Some(JobState::Queued),
            _ => None,
        };
        let reset = ", attempt = 0, not_before = 0, error_code = NULL";
        let job = self.change(id, version, decide, reset)?;
        if job.kind == JobKind::Export {
            self.reopen_exports(id)?;
        }
        self.wake();
        Ok(job)
    }

    /// Un fichier de plus est traité. Les essais ne comptent que sans progrès : une
    /// longue liste survit à autant de coupures qu'il faut.
    pub fn save_report(&self, id: JobId, report: &JobReport, position: usize) -> Result<()> {
        let report = serde_json::to_string(report)?;
        self.db(|db| {
            db.execute(
                "UPDATE jobs SET report = ?2, position = ?3, attempt = 1 WHERE id = ?1",
                (word(&id), report, position as i64),
            )?;
            Ok(())
        })
    }

    /// Bilan déjà acquis avant une interruption, et rang du prochain fichier.
    pub fn saved_report(&self, id: JobId) -> Result<(JobReport, usize)> {
        let (report, position): (Option<String>, i64) = self.db(|db| {
            let sql = "SELECT report, position FROM jobs WHERE id = ?1";
            Ok(db.query_row(sql, [word(&id)], |r| Ok((r.get(0)?, r.get(1)?)))?)
        })?;
        let report = report.and_then(|t| serde_json::from_str(&t).ok());
        Ok((report.unwrap_or_else(empty_report), position as usize))
    }
}

pub fn empty_report() -> JobReport {
    JobReport {
        succeeded: 0,
        skipped: 0,
        failed: 0,
        items: Vec::new(),
    }
}

/// Ajoute un fichier écarté au bilan.
pub fn reject(report: &mut JobReport, name: &str, key: &str) {
    report.failed += 1;
    note(report, name, MessageKey(key.into()));
}

/// Ajoute une remarque sur un fichier. Le bilan reste court.
pub fn note(report: &mut JobReport, name: &str, reason_key: MessageKey) {
    if report.items.len() < 200 {
        report.items.push(JobReportItem {
            name: crate::names::display(name),
            reason_key,
        });
    }
}
