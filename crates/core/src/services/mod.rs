//! Services externes (docs 07 et 11, ADR-21) : interrupteur, clés, accords, dépenses.
//!
//! Tout est coupé tant que l'utilisateur ne l'a pas autorisé. Une photo part seule, jamais en
//! lot, jamais après une panne locale, et jamais si quelqu'un peut s'y trouver.

mod adapter;
mod fal;
mod job;
mod wire;

use std::sync::{Arc, TryLockError};

use rusqlite::{Connection, OptionalExtension, Row};
use tp_protocol::commands::{JobKind, JobState};
use tp_protocol::common::*;
use tp_protocol::identity::ProtectedZone;
use tp_protocol::services::*;

use adapter::{Adapter, Link};
use fal::Fal;
pub use wire::{Ask, Got, Limits, Lost, Outside, Secret, Told, Vault, Wire};

use crate::commands::{next, position};
use crate::db::{Word, word};
use crate::enhance::DOCUMENTARY;
use crate::fault::{Fault, Result};
use crate::jobs::insert;
use crate::mode::Question;
use crate::people::Allowed;
use crate::recipe::current_revision;
use crate::settings::{read, write};
use crate::size::{pixels, target};
use crate::time::{now_ms, text};
use crate::upscale::{open_plan, save_plan};
use crate::{Inner, lock};

const ONLINE: &str = "services.online";
const BUDGET: &str = "services.budget";
/// Un accord se donne et se consomme dans la foulée.
const CONSENT_MS: i64 = 15 * 60_000;
/// Un prix plus vieux est relu avant d'estimer.
const PRICE_MS: i64 = 24 * 3_600_000;
/// Plus grande image demandée à un service, et plus grand facteur du modèle.
const MOST_PIXELS: u64 = 24_000_000;
const MOST_FACTOR: f64 = 10.0;

pub const UNSURE: Fault = Fault::new(ErrorCode::RemoteUnknown, "remote.unsure");
const EXPIRED: Fault = Fault::new(ErrorCode::ConsentRequired, "remote.consent_expired");
const PEOPLE: Fault = Fault::new(ErrorCode::GuardRejected, "remote.people");
const CHANGED: Fault = Fault::new(ErrorCode::SourceChanged, "remote.changed");
const NO_KEY: Fault = Fault::new(ErrorCode::ConsentRequired, "services.no_key");
const VAULT: Fault = Fault::new(ErrorCode::EngineUnavailable, "services.vault");
const NO_TASK: Fault = Fault::missing("remote.unknown_task");

static ADAPTERS: [&dyn Adapter; 1] = [&Fal];

/// Ce que l'utilisateur accepte, tel quel. Son empreinte est celle de l'accord.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct RemotePlan {
    provider: Slug,
    endpoint: String,
    asset: AssetId,
    revision: RevisionId,
    photo_sha256: String,
    recipe_sha256: String,
    from: PixelSize,
    size: PixelSize,
    strength: Unit,
    price: ProviderPrice,
    estimate: Option<u64>,
    most: u64,
    /// Choisi d'avance : relancer ne crée pas un second résultat.
    artifact: ArtifactId,
    expires: i64,
}

fn adapter(id: &Slug) -> Result<&'static dyn Adapter> {
    let found = ADAPTERS.iter().find(|a| a.card().id == id.0);
    (found.copied()).ok_or(Fault::missing("services.unknown"))
}

fn vault_name(id: &str) -> String {
    format!("service/{id}")
}

/// Seule une photo sans personne, vérifiée ou confirmée, peut sortir (docs 05 et 19).
fn may_leave(a: &Allowed) -> Result<()> {
    if a.rules.mode == IdentityMode::Documentary {
        return Err(DOCUMENTARY);
    }
    if a.rules.zone() != ProtectedZone::Nobody || a.mask.is_some() {
        return Err(PEOPLE);
    }
    Ok(())
}

fn month(ms: i64) -> CalendarMonth {
    CalendarMonth(text(ms).0.chars().take(7).collect())
}

/// Ce qui compte dans le budget du mois. Un montant pas encore confirmé compte au maximum.
fn used(db: &Connection, month: &CalendarMonth) -> Result<u64> {
    let sql =
        "SELECT coalesce(sum(CASE state WHEN 'released' THEN 0 WHEN 'actual' THEN actual_micros
               ELSE reserved_micros END), 0) FROM costs WHERE month = ?1";
    Ok(db.query_row(sql, [&month.0], |r| r.get(0))?)
}

fn budget(db: &Connection) -> u64 {
    read::<u64>(db, BUDGET).unwrap_or(0).min(MAX_BUDGET)
}

fn left(db: &Connection) -> Result<u64> {
    Ok(budget(db).saturating_sub(used(db, &month(now_ms()))?))
}

fn online(db: &Connection) -> bool {
    read(db, ONLINE).unwrap_or(false)
}

/// Plus petit facteur dont le résultat couvre la taille voulue.
fn factor(from: PixelSize, to: PixelSize) -> f64 {
    let across = f64::from(to.width) / f64::from(from.width);
    let down = f64::from(to.height) / f64::from(from.height);
    ((across.max(down) * 1000.0).ceil() + 1.0) / 1000.0
}

const CONSENT: &str = "SELECT seq, id, plan_hash, provider, endpoint, asset_id, photo_sha256,
    recipe_sha256, max_micros, created_at, expires_at, used_at, revoked_at FROM consents";

fn consent(r: &Row<'_>) -> rusqlite::Result<Consent> {
    let date = |i| Ok::<_, rusqlite::Error>(r.get::<_, Option<i64>>(i)?.map(text));
    Ok(Consent {
        consent_id: r.get::<_, Word<_>>(1)?.0,
        plan_hash: Sha256Hex(r.get(2)?),
        provider_id: Slug(r.get(3)?),
        endpoint: DisplayText(r.get(4)?),
        asset_id: r.get::<_, Word<_>>(5)?.0,
        photo_sha256: Sha256Hex(r.get(6)?),
        recipe_sha256: Sha256Hex(r.get(7)?),
        max_micros: r.get(8)?,
        created_at: text(r.get(9)?),
        expires_at: text(r.get(10)?),
        used_at: date(11)?,
        revoked_at: date(12)?,
    })
}

const TASK: &str = "SELECT t.seq, t.id, t.job_id, t.provider, t.endpoint, t.asset_id, t.state,
    t.reason, t.created_at, t.sent_at, c.state, c.reserved_micros, c.estimate_micros,
    c.actual_micros, a.id, a.sha256, a.width, a.height, a.revision_id
    FROM provider_tasks t LEFT JOIN costs c ON c.task_id = t.id
    LEFT JOIN artifacts a ON a.id = t.artifact_id";

fn remote_task(r: &Row<'_>) -> rusqlite::Result<RemoteTask> {
    let cost = r.get::<_, Option<Word<CostState>>>(10)?;
    let cost = cost.map_or(CostState::Released, |w| w.0);
    let amount = |i| Ok::<_, rusqlite::Error>(r.get::<_, Option<u64>>(i)?.unwrap_or(0));
    let artifact = r.get::<_, Option<Word<ArtifactId>>>(14)?;
    let revision = r.get::<_, Option<Word<RevisionId>>>(18)?;
    let artifact = match (artifact, revision) {
        (Some(a), Some(v)) => Some(ArtifactRef {
            artifact_id: a.0,
            sha256: Sha256Hex(r.get(15)?),
            size: PixelSize {
                width: r.get(16)?,
                height: r.get(17)?,
            },
            revision_id: v.0,
        }),
        _ => None,
    };
    Ok(RemoteTask {
        task_id: r.get::<_, Word<_>>(1)?.0,
        job_id: r.get::<_, Word<_>>(2)?.0,
        provider_id: Slug(r.get(3)?),
        endpoint: DisplayText(r.get(4)?),
        asset_id: r.get::<_, Word<_>>(5)?.0,
        state: r.get::<_, Word<_>>(6)?.0,
        reason_key: r.get::<_, Option<String>>(7)?.map(MessageKey),
        cost,
        cost_micros: match cost {
            CostState::Released => 0,
            CostState::Actual => amount(13)?,
            CostState::Estimate => amount(12)?,
            CostState::Reserved | CostState::Unknown => amount(11)?,
        },
        artifact,
        created_at: text(r.get(8)?),
        sent_at: r.get::<_, Option<i64>>(9)?.map(text),
    })
}

fn one_task(db: &Connection, id: RemoteTaskId) -> Result<RemoteTask> {
    let sql = format!("{TASK} WHERE t.id = ?1");
    let row = db.query_row(&sql, [word(&id)], remote_task).optional()?;
    row.ok_or(NO_TASK)
}

impl Inner {
    /// Faux, tant que l'utilisateur n'a rien autorisé : l'application est « local uniquement ».
    pub fn online(&self) -> bool {
        self.db(|db| Ok(online(db))).unwrap_or(false)
    }

    fn key_of(&self, id: &str) -> Result<Option<Secret>> {
        let Some(outside) = &self.config.outside else {
            return Ok(None);
        };
        (outside.vault.load(&vault_name(id))).map_err(|_| VAULT)
    }

    fn link<'a>(
        &'a self,
        adapter: &dyn Adapter,
        stopped: &'a dyn Fn() -> bool,
    ) -> Result<Link<'a>> {
        self.reach_out()?;
        let card = adapter.card();
        Ok(Link {
            inner: self,
            hosts: card.hosts,
            key: Arc::new(self.key_of(card.id)?.ok_or(NO_KEY)?),
            stopped,
        })
    }

    /// Ouvre la boîte de Windows où l'utilisateur colle une clé. La page web n'en voit rien.
    pub fn ask_secret(&self, service: &str) -> Result<Option<Secret>> {
        let _one = match self.asking.try_lock() {
            Ok(one) => one,
            Err(TryLockError::Poisoned(one)) => one.into_inner(),
            Err(TryLockError::WouldBlock) => return Err(Fault::invalid("errors.question_open")),
        };
        let language = lock(&self.settings).display.language;
        (self.host.secret(service, language)).map_err(|_| Fault::invalid("services.bad_key"))
    }

    pub fn list_providers(&self) -> Result<ProviderListResponse> {
        let mut items = Vec::new();
        for a in ADAPTERS {
            let card = a.card();
            let has_key = self.key_of(card.id)?.is_some();
            let (price, checked, qualified) = self.db(|db| {
                let sql = "SELECT price, checked_at FROM providers WHERE id = ?1";
                let row: Option<(Option<String>, Option<i64>)> = db
                    .query_row(sql, [card.id], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()?;
                let sql = "SELECT EXISTS (SELECT 1 FROM provider_tasks
                           WHERE provider = ?1 AND state = 'done')";
                let done: bool = db.query_row(sql, [card.id], |r| r.get(0))?;
                let (price, checked) = row.unwrap_or_default();
                let price = price.and_then(|p| serde_json::from_str::<ProviderPrice>(&p).ok());
                Ok((price, checked, done))
            })?;
            items.push(Provider {
                provider_id: Slug(card.id.into()),
                name: DisplayText(card.name.into()),
                endpoint: DisplayText(card.endpoint.into()),
                hosts: (card.hosts.iter())
                    .map(|h| {
                        let any = if h.starts_with('.') { "*" } else { "" };
                        DisplayText(format!("{any}{h}"))
                    })
                    .collect(),
                documentation: HttpsUrl(card.documentation.into()),
                has_key,
                checked_at: checked.map(text),
                price,
                qualified,
            });
        }
        self.db(|db| {
            Ok(ProviderListResponse {
                local_only: !online(db),
                monthly_budget_micros: budget(db),
                month_used_micros: used(db, &month(now_ms()))?,
                items,
            })
        })
    }

    pub fn configure_provider(
        &self,
        r: &ProviderConfigureRequest,
    ) -> Result<ProviderConfigureResponse> {
        let applied = match &r.change {
            ProviderChange::Online { allowed } => {
                let agreed = !allowed || self.online() || self.ask(&Question::AllowServices)?;
                if agreed {
                    self.db(|db| write(db, ONLINE, allowed))?;
                }
                agreed
            }
            ProviderChange::Budget { monthly_micros } => {
                let more = *monthly_micros > self.db(|db| Ok(budget(db)))?;
                let agreed = !more
                    || self.ask(&Question::Budget {
                        micros: *monthly_micros,
                    })?;
                if agreed {
                    self.db(|db| write(db, BUDGET, monthly_micros))?;
                }
                agreed
            }
            ProviderChange::Key { provider_id } => {
                let card = adapter(provider_id)?.card();
                let absent = Fault::new(ErrorCode::EngineUnavailable, "services.unavailable");
                let outside = self.config.outside.as_ref().ok_or(absent)?;
                match self.ask_secret(card.name)? {
                    Some(key) => {
                        let saved = outside.vault.save(&vault_name(card.id), &key);
                        saved.map_err(|_| VAULT)?;
                        // Le prix et l'essai appartenaient peut-être à un autre compte.
                        self.db(|db| {
                            db.execute("DELETE FROM providers WHERE id = ?1", [card.id])?;
                            Ok(())
                        })?;
                        true
                    }
                    None => false,
                }
            }
        };
        Ok(ProviderConfigureResponse {
            applied,
            services: self.list_providers()?,
        })
    }

    /// Oublie la clé et retire les accords pas encore utilisés.
    pub fn revoke_provider(&self, r: &ProviderRevokeRequest) -> Result<ProviderListResponse> {
        let card = adapter(&r.provider_id)?.card();
        if let Some(outside) = &self.config.outside {
            (outside.vault.forget(&vault_name(card.id))).map_err(|_| VAULT)?;
        }
        self.transaction(|db| {
            db.execute(
                "UPDATE consents SET revoked_at = ?2 WHERE provider = ?1 AND revoked_at IS NULL
                   AND id NOT IN (SELECT consent_id FROM provider_tasks WHERE state <> 'ready')",
                (card.id, now_ms()),
            )?;
            db.execute("DELETE FROM providers WHERE id = ?1", [card.id])?;
            Ok(())
        })?;
        self.list_providers()
    }

    fn read_price(&self, a: &dyn Adapter) -> Result<ProviderPrice> {
        let stopped = || self.stopping();
        let price = a.probe(&self.link(a, &stopped)?)?;
        self.db(|db| {
            db.execute(
                "INSERT INTO providers(id, price, checked_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET price = ?2, checked_at = ?3",
                (a.card().id, serde_json::to_string(&price)?, now_ms()),
            )?;
            Ok(())
        })?;
        Ok(price)
    }

    pub fn test_provider(&self, r: &ProviderTestRequest) -> Result<ProviderListResponse> {
        self.read_price(adapter(&r.provider_id)?)?;
        self.list_providers()
    }

    /// Prépare un envoi sans rien envoyer : taille, prix, somme à réserver.
    pub fn estimate_provider(
        &self,
        r: &ProviderEstimateRequest,
    ) -> Result<ProviderEstimateResponse> {
        self.reach_out()?;
        let a = adapter(&r.provider_id)?;
        let card = a.card();
        if self.key_of(card.id)?.is_none() {
            return Err(NO_KEY);
        }
        let (revision, allowed) = self.db(|db| {
            let revision = current_revision(db, r.asset_id)?;
            Ok((revision, self.permitted(db, r.asset_id, revision)?))
        })?;
        may_leave(&allowed)?;
        let (from, _) = self.developed_size(r.asset_id, revision)?;
        let size = target(from, Some(r.dimension), true)?;
        if pixels(size) > MOST_PIXELS || factor(from, size) > MOST_FACTOR {
            return Err(Fault::invalid("remote.too_large"));
        }
        let kept: Option<String> = self.db(|db| {
            let sql = "SELECT price FROM providers WHERE id = ?1 AND checked_at > ?2";
            let row = db.query_row(sql, (card.id, now_ms() - PRICE_MS), |r| r.get(0));
            Ok(row.optional()?.flatten())
        })?;
        let kept = kept.and_then(|p| serde_json::from_str::<ProviderPrice>(&p).ok());
        let price = kept.map_or_else(|| self.read_price(a), Ok)?;
        let quote = a.estimate(&price, size);
        self.db(|db| {
            let left = left(db)?;
            let most = quote.as_ref().map_or(left, |q| q.most);
            if left == 0 || most > left {
                return Err(Fault::new(ErrorCode::BudgetExceeded, "remote.over_budget"));
            }
            let sql = "SELECT a.content_sha256, r.recipe_hash FROM assets a
                       JOIN revisions r ON r.id = ?2 WHERE a.id = ?1";
            let (photo_sha256, recipe_sha256) =
                db.query_row(sql, (word(&r.asset_id), word(&revision)), |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?;
            let plan = RemotePlan {
                provider: r.provider_id.clone(),
                endpoint: card.endpoint.into(),
                asset: r.asset_id,
                revision,
                photo_sha256,
                recipe_sha256,
                from,
                size,
                strength: r.strength,
                price: price.clone(),
                estimate: quote.as_ref().map(|q| q.estimate),
                most,
                artifact: ArtifactId::random(),
                expires: now_ms() + CONSENT_MS,
            };
            let (plan_id, plan_hash) = save_plan(db, "remote", &serde_json::to_string(&plan)?)?;
            Ok(ProviderEstimateResponse {
                plan_id,
                plan_hash,
                sent_size: from,
                output_size: size,
                price: Some(price),
                estimate_micros: plan.estimate,
                max_micros: most,
                left_micros: left,
                expires_at: text(plan.expires),
            })
        })
    }

    /// Demande l'accord dans une boîte de Windows. Il ne vaut que pour ce plan, une fois.
    pub fn create_consent(&self, r: &ConsentCreateRequest) -> Result<ConsentCreateResponse> {
        self.reach_out()?;
        let (plan, photo) = self.db(|db| {
            let (body, started) = open_plan(db, "remote", r.plan_id, &r.plan_hash)?;
            let plan: RemotePlan = serde_json::from_str(&body)?;
            if started.is_some() || plan.expires < now_ms() {
                return Err(EXPIRED);
            }
            let sql = "SELECT name FROM assets WHERE id = ?1";
            let photo: Option<String> =
                (db.query_row(sql, [word(&plan.asset)], |r| r.get(0))).optional()?;
            Ok((plan, photo.ok_or(CHANGED)?))
        })?;
        let card = adapter(&plan.provider)?.card();
        let agreed = self.ask(&Question::SendPhoto {
            photo: &photo,
            service: card.name,
            model: card.model,
            version: card.version,
            sent: plan.from,
            made: plan.size,
            estimate: plan.estimate,
            most: plan.most,
            minutes: (CONSENT_MS / 60_000) as u32,
        })?;
        if !agreed {
            return Ok(ConsentCreateResponse { consent: None });
        }
        let id = ConsentId::random();
        self.db(|db| {
            db.execute(
                "INSERT INTO consents(id, plan_id, plan_hash, provider, endpoint, asset_id,
                   photo_sha256, recipe_sha256, max_micros, created_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                (
                    word(&id),
                    word(&r.plan_id),
                    &r.plan_hash.0,
                    &plan.provider.0,
                    &plan.endpoint,
                    word(&plan.asset),
                    &plan.photo_sha256,
                    &plan.recipe_sha256,
                    plan.most,
                    now_ms(),
                    now_ms() + CONSENT_MS,
                ),
            )?;
            let sql = format!("{CONSENT} WHERE id = ?1");
            Ok(ConsentCreateResponse {
                consent: Some(db.query_row(&sql, [word(&id)], consent)?),
            })
        })
    }

    pub fn list_consents(&self) -> Result<ConsentListResponse> {
        self.db(|db| {
            let mut q = db.prepare(&format!("{CONSENT} ORDER BY seq DESC LIMIT 200"))?;
            let items = q.query_map([], consent)?;
            Ok(ConsentListResponse {
                items: items.collect::<rusqlite::Result<_>>()?,
            })
        })
    }

    /// Un envoi déjà parti ne se rappelle pas : seul un accord pas encore utilisé se retire.
    pub fn revoke_consent(&self, r: &ConsentRevokeRequest) -> Result<ConsentListResponse> {
        let changed = self.db(|db| {
            Ok(db.execute(
                "UPDATE consents SET revoked_at = ?2 WHERE id = ?1 AND revoked_at IS NULL
                   AND id NOT IN (SELECT consent_id FROM provider_tasks WHERE state <> 'ready')",
                (word(&r.consent_id), now_ms()),
            )?)
        })?;
        if changed == 0 {
            return Err(Fault::invalid("errors.not_possible_now"));
        }
        self.list_consents()
    }

    /// Lance l'envoi accepté. La même demande, répétée, rend le même travail.
    pub fn submit_provider(&self, r: &ProviderSubmitRequest) -> Result<ProviderSubmitResponse> {
        self.reach_out()?;
        let made = self.transaction(|db| {
            let (body, started) = open_plan(db, "remote", r.plan_id, &r.plan_hash)?;
            if started.is_some() {
                let sql = "SELECT id, job_id FROM provider_tasks WHERE consent_id = ?1";
                let row = db.query_row(sql, [word(&r.consent_id)], |r| {
                    Ok(ProviderSubmitResponse {
                        task_id: r.get::<_, Word<_>>(0)?.0,
                        job_id: r.get::<_, Word<_>>(1)?.0,
                    })
                });
                return row.optional()?.ok_or(EXPIRED);
            }
            let agreed = db.execute(
                "UPDATE consents SET used_at = ?4 WHERE id = ?1 AND plan_id = ?2 AND plan_hash = ?3
                   AND used_at IS NULL AND revoked_at IS NULL AND expires_at > ?4",
                (
                    word(&r.consent_id),
                    word(&r.plan_id),
                    &r.plan_hash.0,
                    now_ms(),
                ),
            )?;
            if agreed != 1 {
                return Err(EXPIRED);
            }
            let plan: RemotePlan = serde_json::from_str(&body)?;
            let task_id = RemoteTaskId::random();
            let job_id = insert(
                db,
                JobKind::Remote,
                None,
                Some(plan.asset),
                &format!("\"{}\"", word(&task_id)),
            )?;
            db.execute(
                "INSERT INTO provider_tasks(id, job_id, consent_id, provider, endpoint, asset_id,
                   artifact_id, body, state, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'ready', ?9)",
                (
                    word(&task_id),
                    word(&job_id),
                    word(&r.consent_id),
                    &plan.provider.0,
                    &plan.endpoint,
                    word(&plan.asset),
                    word(&plan.artifact),
                    &body,
                    now_ms(),
                ),
            )?;
            db.execute(
                "UPDATE plans SET started_as = ?2 WHERE id = ?1",
                (word(&r.plan_id), word(&job_id)),
            )?;
            Ok(ProviderSubmitResponse { task_id, job_id })
        })?;
        self.wake();
        Ok(made)
    }

    pub fn list_remote(&self, r: &ProviderTasksRequest) -> Result<ProviderTasksResponse> {
        let sql =
            format!("{TASK} WHERE ?1 IS NULL OR t.asset_id = ?1 ORDER BY t.seq DESC LIMIT 200");
        self.db(|db| {
            let mut q = db.prepare(&sql)?;
            let items = q.query_map([r.asset_id.map(|a| word(&a))], remote_task)?;
            Ok(ProviderTasksResponse {
                items: items.collect::<rusqlite::Result<_>>()?,
            })
        })
    }

    /// Éclaircit un envoi dont on ne sait pas s'il est arrivé. Ne renvoie jamais l'image.
    pub fn reconcile(&self, r: &ProviderReconcileRequest) -> Result<RemoteTask> {
        let id = word(&r.task_id);
        let (known, provider, request, sent) = self.db(|db| {
            let known = one_task(db, r.task_id)?;
            let sql = "SELECT provider, request_id, sent_at FROM provider_tasks WHERE id = ?1";
            let row = db.query_row(sql, [&id], |r| {
                Ok((
                    Slug(r.get(0)?),
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                ))
            })?;
            Ok((known, row.0, row.1, row.2))
        })?;
        let refused = Fault::invalid("errors.not_possible_now");
        let a = adapter(&provider)?;
        match (r.action, known.state) {
            (ReconcileAction::Abandon, RemoteState::Unknown) => {
                self.transaction(|db| {
                    // La somme reste comptée au maximum : personne ne sait ce qui sera facturé.
                    db.execute(
                        "UPDATE provider_tasks SET state = 'failed', reason = 'remote.abandoned'
                         WHERE id = ?1 AND state = 'unknown'",
                        [&id],
                    )?;
                    self.move_job(db, known.job_id, JobState::Cancelled)
                })?;
            }
            (ReconcileAction::Check, RemoteState::Unknown) => {
                let request = match request {
                    Some(id) => id,
                    None => {
                        let stopped = || self.stopping();
                        // Une minute de marge : les deux horloges ne sont pas les mêmes.
                        let found = a.reconcile(&self.link(a, &stopped)?, sent - 60_000)?;
                        self.only_new(&provider, found)?
                    }
                };
                self.transaction(|db| {
                    db.execute(
                        "UPDATE provider_tasks SET state = 'sent', request_id = ?2, reason = NULL
                         WHERE id = ?1 AND state = 'unknown'",
                        (&id, &request),
                    )?;
                    self.move_job(db, known.job_id, JobState::Queued)
                })?;
                self.wake();
            }
            (ReconcileAction::Check, RemoteState::Done | RemoteState::Failed)
                if matches!(known.cost, CostState::Estimate | CostState::Unknown) =>
            {
                let request = request.ok_or(refused)?;
                let stopped = || self.stopping();
                let paid = a.cost(&self.link(a, &stopped)?, &request)?;
                let paid = paid.ok_or(Fault::missing("remote.cost_unknown"))?;
                self.db(|db| paid_for(db, &id, paid))?;
            }
            _ => return Err(refused),
        }
        let (task, job) = self.db(|db| {
            let task = one_task(db, r.task_id)?;
            let job = crate::jobs::read(db, task.job_id).ok();
            Ok((task, job))
        })?;
        if let Some(job) = job {
            self.announce(job.job_id, job.state, job.version, job.error_code);
        }
        Ok(task)
    }

    fn move_job(&self, db: &Connection, job: JobId, to: JobState) -> Result<()> {
        db.execute(
            "UPDATE jobs SET state = ?2, version = version + 1, attempt = 0, not_before = 0,
               error_code = NULL, updated_at = ?3
             WHERE id = ?1 AND state IN ('needs_reconciliation', 'failed')",
            (word(&job), word(&to), now_ms()),
        )?;
        Ok(())
    }

    /// Parmi les demandes connues du service, la seule que nous n'avions pas notée.
    fn only_new(&self, provider: &Slug, found: Vec<String>) -> Result<String> {
        let mut new = self.db(|db| {
            let mut q =
                db.prepare("SELECT 1 FROM provider_tasks WHERE provider = ?1 AND request_id = ?2")?;
            let mut new = Vec::new();
            for id in found {
                if !q.exists((&provider.0, &id))? {
                    new.push(id);
                }
            }
            Ok(new)
        })?;
        match (new.pop(), new.is_empty()) {
            (Some(id), true) => Ok(id),
            (Some(_), false) => Err(Fault::invalid("remote.several_found")),
            (None, _) => Err(Fault::missing("remote.nothing_found")),
        }
    }

    pub fn list_costs(&self, r: &CostListRequest) -> Result<CostListResponse> {
        let month = r.month.clone().unwrap_or_else(|| month(now_ms()));
        let before = position(r.cursor.as_ref())?;
        self.db(|db| {
            let sum = |state: &str, column: &str| -> Result<u64> {
                let sql = format!(
                    "SELECT coalesce(sum({column}), 0) FROM costs WHERE month = ?1 AND state = ?2"
                );
                Ok(db.query_row(&sql, (&month.0, state), |r| r.get(0))?)
            };
            let mut q = db.prepare(
                "SELECT seq, task_id, provider, state, estimate_micros, reserved_micros,
                   actual_micros, at FROM costs WHERE month = ?1 AND seq < ?2
                 ORDER BY seq DESC LIMIT ?3",
            )?;
            let rows = q.query_map((&month.0, before, r.limit), |r| {
                let line = CostLine {
                    task_id: r.get::<_, Word<_>>(1)?.0,
                    provider_id: Slug(r.get(2)?),
                    state: r.get::<_, Word<_>>(3)?.0,
                    estimate_micros: r.get(4)?,
                    reserved_micros: r.get(5)?,
                    actual_micros: r.get(6)?,
                    at: text(r.get(7)?),
                };
                Ok((r.get(0)?, line))
            })?;
            let rows = rows.collect::<rusqlite::Result<Vec<(i64, CostLine)>>>()?;
            Ok(CostListResponse {
                estimated_micros: sum("estimate", "estimate_micros")?,
                reserved_micros: sum("reserved", "reserved_micros")?,
                actual_micros: sum("actual", "actual_micros")?,
                unknown_micros: sum("unknown", "reserved_micros")?,
                next_cursor: next(&rows, r.limit),
                items: rows.into_iter().map(|r| r.1).collect(),
                month: month.clone(),
            })
        })
    }

    /// Tout ce que l'application a demandé à l'extérieur, le plus récent d'abord.
    pub fn network_log(&self) -> Result<ProviderLogResponse> {
        self.db(|db| {
            let mut q = db.prepare(
                "SELECT at, host, purpose, status, sent_bytes, received_bytes, elapsed_ms
                 FROM network_uses ORDER BY seq DESC LIMIT 200",
            )?;
            let items = q.query_map([], |r| {
                Ok(NetworkUse {
                    at: text(r.get(0)?),
                    host: DisplayText(r.get(1)?),
                    purpose: r.get::<_, Word<_>>(2)?.0,
                    status: r.get(3)?,
                    sent_bytes: r.get(4)?,
                    received_bytes: r.get(5)?,
                    elapsed_ms: r.get(6)?,
                })
            })?;
            Ok(ProviderLogResponse {
                items: items.collect::<rusqlite::Result<_>>()?,
            })
        })
    }
}

fn paid_for(db: &Connection, task: &str, micros: u64) -> Result<()> {
    db.execute(
        "UPDATE costs SET state = 'actual', actual_micros = ?2 WHERE task_id = ?1",
        (task, micros),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_asked_factor_always_covers_the_wanted_size() {
        let size = |width, height| PixelSize { width, height };
        for (from, to) in [
            (size(300, 200), size(600, 400)),
            (size(3000, 1999), size(3840, 2559)),
            (size(7, 5), size(50, 36)),
        ] {
            let f = factor(from, to);
            assert!((f64::from(from.width) * f).floor() >= f64::from(to.width));
            assert!((f64::from(from.height) * f).floor() >= f64::from(to.height));
            assert!(f < f64::from(to.width) / f64::from(from.width) * 1.02);
        }
    }

    #[test]
    fn a_month_is_read_from_the_date() {
        assert_eq!(month(0).0, "1970-01");
    }
}
