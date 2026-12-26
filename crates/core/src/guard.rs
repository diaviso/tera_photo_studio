//! Contrôle des images produites (doc 05) : ce que le cœur en conclut, lié à leur empreinte
//! exacte, et l'avis de l'utilisateur quand le mode en demande un.

use rusqlite::{Connection, OptionalExtension};
use tp_enhance::blend::{Measured, TARGET};
use tp_export_guard::{COLOUR_MAX, COLOUR_MEAN, DETAIL, DRIFT_MEAN, Shift};
use tp_protocol::adjustments::{Adjustments, CropRect};
use tp_protocol::common::*;
use tp_protocol::identity::*;

use crate::Inner;
use crate::db::{Word, word};
use crate::enhance::Noted;
use crate::fault::{Fault, Result};
use crate::mode::Question;
use crate::people::Allowed;
use crate::policy::Rules;
use crate::time::{now_ms, text};
use crate::upscale::REFUSED;

/// Conclusion du contrôle d'une image.
pub struct Judged {
    rules: Rules,
    /// Masque qui délimitait les personnes.
    mask: Option<String>,
    verdict: GuardVerdict,
    reasons: Vec<&'static str>,
    measures: Vec<GuardMeasure>,
}

fn measured(s: &Shift) -> Vec<GuardMeasure> {
    let measure = |key: &str, value: f64, [min, max]: [f64; 2]| GuardMeasure {
        key: MessageKey(key.into()),
        // Un nombre impossible a déjà demandé un avis : il ne s'écrit pas.
        value: if value.is_finite() { value } else { 0.0 },
        min,
        max,
        at: None,
    };
    let [x, y, width, height] = s.worst.map(|v| Unit(v.clamp(0.0, 1.0)));
    let place = CropRect {
        x,
        y,
        width,
        height,
    };
    vec![
        measure("guard.colour_mean", s.colour_mean, [0.0, COLOUR_MEAN]),
        GuardMeasure {
            at: (!s.same).then_some(place),
            ..measure("guard.colour_max", s.colour_max, [0.0, COLOUR_MAX])
        },
        measure("guard.detail_kept", s.detail, DETAIL),
    ]
}

impl Judged {
    /// `exact` : écart trouvé en refaisant le calcul au bit près. `shift` : ce que la retouche
    /// locale fait aux pixels protégés, quand il y en a une.
    pub fn new(a: &Allowed, exact: Option<&'static str>, shift: Option<&Shift>) -> Self {
        let pro = a.rules.mode == IdentityMode::Pro;
        // Hors de Pro, une personne protégée garde tous ses bits.
        let moved = shift.filter(|s| !pro && !s.same);
        let shift = shift.filter(|_| pro);
        let doubts = shift.map(Shift::doubts).unwrap_or_default();
        let (verdict, mut reasons) = match exact.or(moved.map(|_| "guard.zone_changed")) {
            Some(reason) => (GuardVerdict::Reject, vec![reason]),
            None if !doubts.is_empty() => (GuardVerdict::Review, doubts),
            None => (GuardVerdict::Pass, Vec::new()),
        };
        if verdict != GuardVerdict::Reject {
            reasons.push("guard.full_protection");
            if a.adjustments != Adjustments::default() {
                reasons.push(match a.rules.zone() {
                    ProtectedZone::Nobody => "guard.nobody",
                    _ => "guard.within_limits",
                });
            }
            if a.people.is_some() {
                reasons.push(a.rules.milder());
            }
            if shift.is_some() && verdict == GuardVerdict::Pass {
                reasons.push("guard.within_measure");
            }
        }
        Self {
            rules: a.rules,
            mask: a.mask.as_ref().map(|m| m.stored.clone()),
            verdict,
            reasons,
            measures: shift.map(measured).unwrap_or_default(),
        }
    }

    /// Un modèle appris a servi : ce qui a été mesuré autour des personnes.
    pub fn with_learnt(mut self, m: &Measured) -> Self {
        if self.verdict != GuardVerdict::Reject {
            // « Aucune IA » serait faux ici : c'est le mélange annoncé qui a été recalculé.
            for reason in &mut self.reasons {
                if *reason == "guard.full_protection" {
                    *reason = "guard.blend_checked";
                }
            }
            self.reasons.push(match self.rules.zone() {
                ProtectedZone::Nobody => "guard.learnt_everywhere",
                _ => "guard.learnt_around",
            });
        }
        let measure = |key: &str, value: f32, [min, max]: [f64; 2]| GuardMeasure {
            key: MessageKey(key.into()),
            value: value.into(),
            min,
            max,
            at: None,
        };
        let (low, high) = (f64::from(*TARGET.start()), f64::from(*TARGET.end()));
        let seam = m.seam.map(|s| measure("guard.seam", s, [low, high]));
        self.measures.extend(seam);
        let limit = [0.0, f64::from(DRIFT_MEAN)];
        self.measures
            .push(measure("guard.learnt_drift", m.drift.mean, limit));
        self
    }

    /// Un modèle appris était demandé, et la méthode classique l'a remplacé.
    pub fn because(mut self, reason: Option<&'static str>) -> Self {
        self.reasons.extend(reason);
        self
    }

    pub fn refusal(&self) -> Option<&'static str> {
        let refused = self.verdict == GuardVerdict::Reject;
        self.reasons.first().copied().filter(|_| refused)
    }

    /// Raison pour laquelle ce résultat attend l'avis de l'utilisateur.
    pub fn doubt(&self) -> Option<&'static str> {
        let doubtful = self.verdict == GuardVerdict::Review;
        self.reasons.first().copied().filter(|_| doubtful)
    }
}

/// Un résultat qui peut sortir aujourd'hui.
pub struct Exportable {
    pub name: String,
    pub size: PixelSize,
    pub allowed: Allowed,
}

const RESULT: &str = "SELECT a.width, a.height, p.name, a.asset_id, a.revision_id,
      g.verdict, g.zone, g.mask_sha256,
      (SELECT accepted FROM reviews WHERE guard_id = g.id AND artifact_hash = a.sha256
       ORDER BY seq DESC LIMIT 1), a.engine
    FROM artifacts a JOIN assets p ON p.id = a.asset_id
    LEFT JOIN guards g ON g.seq = (SELECT max(seq) FROM guards
      WHERE artifact_id = a.id AND export_id IS NULL AND artifact_hash = a.sha256)
    WHERE a.id = ?1 AND a.kind = 'master'";

const REPORT: &str = "SELECT g.id, g.artifact_hash, g.policy_version, g.mode, g.coverage, g.zone,
      g.mask_sha256, g.verdict, g.reasons, g.drift, g.checked_at, v.accepted, v.reviewed_at,
      (SELECT engine FROM artifacts WHERE id = g.artifact_id)
    FROM guards g LEFT JOIN reviews v ON v.seq = (SELECT max(seq) FROM reviews
      WHERE guard_id = g.id AND artifact_hash = g.artifact_hash)
    WHERE g.artifact_id = ?1 AND g.export_id IS NULL ORDER BY g.seq DESC LIMIT 1";

/// Contrôle dont l'avis est demandé. Refuse un contrôle dépassé, ou qui n'attend rien.
struct Reviewed {
    artifact: ArtifactId,
    photo: String,
}

fn reviewed(db: &Connection, r: &GuardReviewRequest) -> Result<Reviewed> {
    let sql = "SELECT g.artifact_id, p.name, g.verdict, g.artifact_hash, a.sha256,
          g.seq = (SELECT max(seq) FROM guards
            WHERE artifact_id = g.artifact_id AND export_id IS NULL)
        FROM guards g JOIN artifacts a ON a.id = g.artifact_id JOIN assets p ON p.id = a.asset_id
        WHERE g.id = ?1 AND g.export_id IS NULL";
    let row = db.query_row(sql, [word(&r.guard_id)], |row| {
        let found = Reviewed {
            artifact: row.get::<_, Word<_>>(0)?.0,
            photo: row.get(1)?,
        };
        let verdict: GuardVerdict = row.get::<_, Word<_>>(2)?.0;
        let hashes: [String; 2] = [row.get(3)?, row.get(4)?];
        Ok((found, verdict, hashes, row.get::<_, bool>(5)?))
    });
    let (found, verdict, hashes, latest) = row
        .optional()?
        .ok_or(Fault::missing("errors.guard_unknown"))?;
    if !latest || hashes.iter().any(|h| *h != r.artifact_sha256.0) {
        return Err(Fault::invalid("errors.changed_meanwhile"));
    }
    if verdict != GuardVerdict::Review {
        return Err(Fault::invalid("errors.no_review"));
    }
    Ok(found)
}

/// Le résultat noté ainsi porte un détail appris.
fn learnt(engine: Option<String>) -> bool {
    engine.is_some_and(|e| Noted::read(&e).is_some_and(|n| n.learnt.is_some()))
}

impl Inner {
    pub fn record_guard(
        &self,
        db: &Connection,
        (artifact, export): (ArtifactId, Option<ExportId>),
        hash: &str,
        baseline: &str,
        judged: &Judged,
    ) -> Result<GuardId> {
        let id = GuardId::random();
        let drift = Some(&judged.measures).filter(|m| !m.is_empty());
        db.execute(
            "INSERT INTO guards(id, artifact_id, export_id, artifact_hash, baseline_hash,
               policy_version, mode, coverage, verdict, reasons, checked_at, zone, mask_sha256,
               drift)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            rusqlite::params![
                word(&id),
                word(&artifact),
                export.map(|e| word(&e)),
                hash,
                baseline,
                tp_export_guard::POLICY,
                word(&judged.rules.mode),
                word(&judged.rules.coverage),
                word(&judged.verdict),
                serde_json::to_string(&judged.reasons)?,
                now_ms(),
                word(&judged.rules.zone()),
                judged.mask,
                drift.map(serde_json::to_string).transpose()?,
            ],
        )?;
        Ok(id)
    }

    /// Dernier contrôle d'un résultat, l'avis donné, et ce qui l'empêche de sortir.
    pub fn guard(&self, db: &Connection, artifact: ArtifactId) -> Result<GuardReport> {
        let row = db.query_row(REPORT, [word(&artifact)], |row| {
            let reasons: String = row.get(8)?;
            let reasons: Vec<MessageKey> = serde_json::from_str(&reasons).unwrap_or_default();
            let drift: Option<String> = row.get(9)?;
            let verdict = row.get::<_, Word<_>>(7)?.0;
            let milder = |k: &MessageKey| {
                ["guard.people_spared", "guard.people_softened"].contains(&k.0.as_str())
            };
            let action = match verdict {
                GuardVerdict::Pass if reasons.iter().any(milder) => PolicyAction::UseConservative,
                GuardVerdict::Pass => PolicyAction::Allow,
                GuardVerdict::Review => PolicyAction::RequireReview,
                GuardVerdict::Reject => PolicyAction::Deny,
            };
            let review = row.get::<_, Option<bool>>(11)?.zip(row.get(12)?);
            Ok(GuardReport {
                guard_id: row.get::<_, Word<_>>(0)?.0,
                artifact_id: artifact,
                artifact_sha256: Sha256Hex(row.get(1)?),
                policy_version: Slug(row.get(2)?),
                identity_mode: row.get::<_, Word<_>>(3)?.0,
                coverage: row.get::<_, Word<_>>(4)?.0,
                zone: row.get::<_, Word<_>>(5)?.0,
                mask_sha256: row.get::<_, Option<_>>(6)?.map(Sha256Hex),
                classic_only: !learnt(row.get(13)?),
                verdict,
                action,
                reason_keys: reasons,
                measures: drift
                    .and_then(|d| serde_json::from_str(&d).ok())
                    .unwrap_or_default(),
                review: review.map(|(accepted, at)| GuardReview {
                    decision: if accepted {
                        ReviewDecision::Accept
                    } else {
                        ReviewDecision::Refuse
                    },
                    reviewed_at: text(at),
                }),
                blocked_key: None,
                checked_at: text(row.get(10)?),
            })
        });
        let mut report = row
            .optional()?
            .ok_or(Fault::missing("errors.result_unknown"))?;
        let blocked = self.exportable(db, artifact).err();
        report.blocked_key = blocked.map(|f| MessageKey(f.key.into()));
        Ok(report)
    }

    pub fn guard_report(&self, r: &GuardGetRequest) -> Result<GuardReport> {
        self.db(|db| self.guard(db, r.artifact_id))
    }

    /// Résultat qui a passé le contrôle, ou que l'utilisateur a accepté, et que le mode, les
    /// bornes et les personnes d'aujourd'hui permettent encore.
    pub fn exportable(&self, db: &Connection, id: ArtifactId) -> Result<Exportable> {
        self.standing(db, id, false)
    }

    /// `ask` : l'avis va être donné, il ne manque donc pas.
    fn standing(&self, db: &Connection, id: ArtifactId, ask: bool) -> Result<Exportable> {
        let row = db.query_row(RESULT, [word(&id)], |r| {
            let size = PixelSize {
                width: r.get(0)?,
                height: r.get(1)?,
            };
            let photo = (r.get::<_, Word<_>>(3)?.0, r.get::<_, Word<_>>(4)?.0);
            let verdict = r.get::<_, Option<Word<GuardVerdict>>>(5)?.map(|w| w.0);
            let zone = r.get::<_, Option<Word<ProtectedZone>>>(6)?.map(|w| w.0);
            let then: (_, Option<String>) = (zone, r.get(7)?);
            let review: Option<bool> = r.get(8)?;
            let learnt = learnt(r.get(9)?);
            Ok((
                r.get::<_, String>(2)?,
                size,
                photo,
                verdict,
                then,
                review,
                learnt,
            ))
        });
        let (name, size, (asset, revision), verdict, then, review, learnt) = row
            .optional()?
            .ok_or(Fault::missing("errors.result_unknown"))?;
        let fault = |code, key| Err(Fault::new(code, key));
        match (verdict, review) {
            (Some(GuardVerdict::Pass), _) | (Some(GuardVerdict::Review), Some(true)) => {}
            (Some(GuardVerdict::Review), _) if ask => {}
            (Some(GuardVerdict::Review), None) => {
                return fault(ErrorCode::ReviewRequired, "errors.review_required");
            }
            (Some(GuardVerdict::Review), Some(false)) => {
                return fault(ErrorCode::GuardRejected, "errors.review_refused");
            }
            _ => return Err(REFUSED),
        }
        let allowed = self.permitted(db, asset, revision)?;
        // Une retouche locale ou un détail appris n'ont été contrôlés que pour les personnes
        // connues ce jour-là.
        let mask = allowed.mask.as_ref().map(|m| m.stored.as_str());
        let covered = match allowed.rules.zone() {
            ProtectedZone::Nobody => true,
            ProtectedZone::Whole => then.0 == Some(ProtectedZone::Whole),
            ProtectedZone::People => {
                let whole = then.0 == Some(ProtectedZone::Whole) && allowed.people.is_none();
                whole || (mask.is_some() && then.1.as_deref() == mask)
            }
        };
        if (allowed.is_local() || learnt) && !covered {
            return fault(ErrorCode::GuardRejected, "errors.people_changed");
        }
        Ok(Exportable {
            name,
            size,
            allowed,
        })
    }

    /// Avis de l'utilisateur sur un résultat à vérifier, lié à son empreinte. Accepter se
    /// confirme dans une boîte de Windows ; un résultat rejeté ne se rattrape pas.
    pub fn review_guard(&self, r: &GuardReviewRequest) -> Result<GuardReviewResponse> {
        let accepted = r.decision == ReviewDecision::Accept;
        let found = self.db(|db| {
            let found = reviewed(db, r)?;
            if accepted {
                // Inutile de demander un accord qui ne ferait pas sortir le résultat.
                self.standing(db, found.artifact, true)?;
            }
            Ok(found)
        })?;
        let photo = &found.photo;
        let agreed = !accepted || self.ask(&Question::AcceptResult { photo })?;
        if !agreed {
            return Ok(GuardReviewResponse {
                applied: false,
                report: self.db(|db| self.guard(db, found.artifact))?,
            });
        }
        let (job, report) = self.transaction(|db| {
            // Un nouveau contrôle a pu remplacer celui-ci pendant la question.
            let artifact = reviewed(db, r)?.artifact;
            db.execute(
                "INSERT INTO reviews(guard_id, artifact_hash, accepted, reviewed_at)
                 VALUES (?1, ?2, ?3, ?4)",
                (word(&r.guard_id), &r.artifact_sha256.0, accepted, now_ms()),
            )?;
            let job = self.settle(db, artifact, accepted)?;
            Ok((job, self.guard(db, artifact)?))
        })?;
        if let Some(job) = job {
            self.settled(&job);
        }
        Ok(GuardReviewResponse {
            applied: true,
            report,
        })
    }
}
