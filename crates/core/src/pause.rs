//! Suspendre, reprendre, passer devant. Un lot suspendu le reste après une fermeture.

use std::sync::atomic::Ordering;

use rusqlite::Connection;
use tp_protocol::commands::{
    JobKind, JobState, QueuePriorityRequest, QueueScopeRequest, QueueScopeResponse,
};
use tp_protocol::common::JobId;
use tp_protocol::marks::QueueScope;

use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::jobs::read;
use crate::time::now_ms;
use crate::{Inner, lock};

/// Travaux que l'utilisateur a demandés. L'analyse se règle seule.
const MINE: &str = "kind NOT IN ('analyze', 'people')";

/// Travaux visés par une demande, dans l'ordre de la file.
fn aimed(db: &Connection, scope: &QueueScope, states: &str) -> Result<Vec<JobId>> {
    let (job, batch) = match scope {
        QueueScope::Job {
            job_id,
            expected_version,
        } => {
            if read(db, *job_id)?.version != *expected_version {
                return Err(Fault::invalid("errors.changed_meanwhile"));
            }
            (Some(word(job_id)), None)
        }
        QueueScope::Batch { batch_id } => (None, Some(word(batch_id))),
        QueueScope::All {} => (None, None),
    };
    let sql = format!(
        "SELECT id FROM jobs WHERE (?1 IS NULL OR id = ?1) AND (?2 IS NULL OR batch_id = ?2)
         AND {MINE} AND state IN {states} ORDER BY seq"
    );
    let mut q = db.prepare(&sql)?;
    let ids = q.query_map((job, batch), |r| Ok(r.get::<_, Word<_>>(0)?.0))?;
    Ok(ids.collect::<rusqlite::Result<_>>()?)
}

impl Inner {
    /// Rien de nouveau ne démarre. Un export ou un import en cours s'arrête entre deux fichiers ;
    /// une photo en cours se termine, sauf si c'est elle seule que l'on suspend : elle sera
    /// alors reprise du début.
    pub fn pause(&self, r: &QueueScopeRequest) -> Result<QueueScopeResponse> {
        let alone = matches!(r.scope, QueueScope::Job { .. });
        let changed = self.transaction(|db| {
            let mut changed = Vec::new();
            for id in aimed(db, &r.scope, "('queued', 'retry_wait', 'running', 'qc')")? {
                let job = read(db, id)?;
                let runs = matches!(job.state, JobState::Running | JobState::Qc);
                let between_files = matches!(
                    job.kind,
                    JobKind::Export | JobKind::Import | JobKind::Relink | JobKind::Sheet
                );
                if runs && !between_files && !alone {
                    continue;
                }
                let state = if runs {
                    JobState::PauseRequested
                } else {
                    JobState::Paused
                };
                db.execute(
                    "UPDATE jobs SET state = ?2, version = version + 1, updated_at = ?3
                     WHERE id = ?1",
                    (word(&id), word(&state), now_ms()),
                )?;
                changed.push((read(db, id)?, runs && !between_files));
            }
            Ok(changed)
        })?;
        let none = changed.is_empty();
        for (job, stop) in &changed {
            if let Some(flag) = lock(&self.running).get(&job.job_id).filter(|_| *stop) {
                flag.store(true, Ordering::SeqCst);
            }
        }
        self.told(changed.into_iter().map(|c| c.0).collect(), none && alone)
    }

    pub fn resume(&self, r: &QueueScopeRequest) -> Result<QueueScopeResponse> {
        let changed = self.transaction(|db| {
            // Une pause pas encore prise est retirée, si le calcul n'est pas interrompu.
            let mut changed = Vec::new();
            for id in aimed(db, &r.scope, "('paused', 'pause_requested')")? {
                let job = read(db, id)?;
                let stopping =
                    (lock(&self.running).get(&id)).is_some_and(|flag| flag.load(Ordering::SeqCst));
                let state = match job.state {
                    JobState::Paused => JobState::Queued,
                    _ if stopping => continue,
                    _ => JobState::Running,
                };
                db.execute(
                    "UPDATE jobs SET state = ?2, version = version + 1, not_before = 0,
                       updated_at = ?3 WHERE id = ?1",
                    (word(&id), word(&state), now_ms()),
                )?;
                changed.push(read(db, id)?);
            }
            Ok(changed)
        })?;
        let refused = changed.is_empty() && matches!(r.scope, QueueScope::Job { .. });
        self.told(changed, refused)
    }

    /// Passe devant les autres travaux en attente, ou derrière.
    pub fn reprioritize(&self, r: &QueuePriorityRequest) -> Result<QueueScopeResponse> {
        let changed = self.transaction(|db| {
            let end = if r.first {
                "SELECT coalesce(max(rank), 0) + 1 FROM jobs"
            } else {
                "SELECT coalesce(min(rank), 0) - 1 FROM jobs"
            };
            let rank: i64 = db.query_row(end, [], |r| r.get(0))?;
            let mut changed = Vec::new();
            for id in aimed(db, &r.scope, "('queued', 'retry_wait', 'paused')")? {
                db.execute(
                    "UPDATE jobs SET rank = ?2, version = version + 1 WHERE id = ?1",
                    (word(&id), rank),
                )?;
                changed.push(read(db, id)?);
            }
            Ok(changed)
        })?;
        let refused = changed.is_empty() && matches!(r.scope, QueueScope::Job { .. });
        self.told(changed, refused)
    }

    fn told(
        &self,
        changed: Vec<tp_protocol::commands::JobSummary>,
        refused: bool,
    ) -> Result<QueueScopeResponse> {
        if refused {
            return Err(Fault::invalid("errors.not_possible_now"));
        }
        for job in &changed {
            self.announce(job.job_id, job.state, job.version, None);
        }
        let mut batches: Vec<_> = changed.iter().filter_map(|j| j.batch_id).collect();
        batches.dedup();
        for batch in batches {
            self.announce_batch(Some(batch));
        }
        self.wake();
        Ok(QueueScopeResponse {
            changed: changed.len() as u32,
        })
    }

    /// Entre deux fichiers : une pause demandée se prend ici.
    pub fn pause_point(&self, id: JobId) -> Result<()> {
        let sql = "SELECT state = 'pause_requested' FROM jobs WHERE id = ?1";
        let wanted: bool = self.db(|db| Ok(db.query_row(sql, [word(&id)], |r| r.get(0))?))?;
        if wanted { Err(Fault::PAUSED) } else { Ok(()) }
    }
}
