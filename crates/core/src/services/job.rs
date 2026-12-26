//! Un envoi, du départ au résultat rangé.
//!
//! Chaque état est écrit avant l'action qui le suit. Coupé pendant le départ, l'envoi devient
//! « incertain » et ne repart jamais seul : il pourrait être payé deux fois.

use std::fs;
use std::path::PathBuf;
use std::thread::sleep;
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use tp_image_core::raster::{Rows as _, hex};
use tp_protocol::adjustments::Adjustments;
use tp_protocol::commands::{EnhanceRequest, JobState};
use tp_protocol::common::*;
use tp_protocol::events::JobPhase;
use tp_protocol::provenance::ProvenanceService;
use tp_protocol::services::*;
use tp_protocol::worker::*;

use super::adapter::*;
use super::*;
use crate::enhance::{HIDDEN, LEARNT, Learnt};
use crate::jobs::{Job, Outcome};

use crate::size::work_bytes;
use crate::store::{Task, as_told, store_name};
use crate::upscale::{Enlarged, Record};

/// Plus grande image envoyée, en octets de PNG.
const MOST_SENT: usize = 40 << 20;
/// Départs au plus, quand le service dit qu'il est occupé et n'a rien accepté.
const DEPARTURES: u32 = 3;
const LONGEST_WAIT: u64 = 120;
/// Au-delà, l'envoi attend une décision ; le résultat reste demandable.
const PATIENCE: Duration = Duration::from_secs(30 * 60);

const TOO_HEAVY: Fault = Fault::invalid("remote.too_heavy");
const LEFT_BEHIND: Fault = Fault::new(ErrorCode::RemoteUnknown, "remote.cut");
const SPENT: Fault = Fault::new(ErrorCode::BudgetExceeded, "remote.over_budget");
const RESULT_GONE: Fault = Fault::missing("remote.result_gone");

struct Going {
    id: String,
    state: RemoteState,
    plan: RemotePlan,
    request: Option<String>,
    sent_at: i64,
}

fn read_going(db: &Connection, column: &str, value: &str) -> Result<Going> {
    let sql = format!(
        "SELECT id, state, body, request_id, sent_at FROM provider_tasks
         WHERE {column} = ?1"
    );
    let row = db.query_row(&sql, [value], |r| {
        Ok((
            r.get(0)?,
            r.get::<_, Word<_>>(1)?.0,
            r.get::<_, String>(2)?,
            r.get(3)?,
            r.get::<_, Option<i64>>(4)?.unwrap_or(0),
        ))
    });
    let (id, state, body, request, sent_at) = row.optional()?.ok_or(NO_TASK)?;
    Ok(Going {
        id,
        state,
        plan: serde_json::from_str(&body)?,
        request,
        sent_at,
    })
}

/// Un PNG ne garde que l'image et sa couleur : ni date, ni lieu, ni texte, ni appareil.
fn only_pixels(png: &[u8]) -> bool {
    let Some(mut rest) = png.strip_prefix(b"\x89PNG\r\n\x1a\n") else {
        return false;
    };
    loop {
        let Some((length, more)) = rest.split_first_chunk::<4>() else {
            return false;
        };
        let Some((name, more)) = more.split_first_chunk::<4>() else {
            return false;
        };
        // La densité est toujours la même : elle ne dit rien de la photo.
        let known: [&[u8; 4]; 9] = [
            b"IHDR", b"IDAT", b"IEND", b"sRGB", b"iCCP", b"cICP", b"gAMA", b"cHRM", b"pHYs",
        ];
        if !known.contains(&name) {
            return false;
        }
        // La somme de contrôle suit le contenu.
        let whole = (u32::from_be_bytes(*length) as usize).saturating_add(4);
        let Some(after) = more.get(whole..) else {
            return false;
        };
        if name == b"IEND" {
            return after.is_empty();
        }
        rest = after;
    }
}

impl Inner {
    fn received_file(&self, task: &str) -> PathBuf {
        let folder = self.folders.data.join("remote");
        folder.join(format!("{task}.bin"))
    }

    /// Efface ce qui a été reçu pour ces photos : elles quittent le catalogue pour de bon.
    pub fn forget_received(&self, tasks: Vec<String>) {
        for id in tasks {
            let _ = fs::remove_file(self.received_file(&id));
        }
    }

    /// Au démarrage, avant tout le reste : ce qui partait est « incertain ».
    pub fn recover_remote(db: &Connection) -> Result<()> {
        for sql in [
            "UPDATE costs SET state = 'unknown' WHERE state = 'reserved' AND task_id IN
               (SELECT t.id FROM provider_tasks t JOIN jobs j ON j.id = t.job_id
                WHERE t.state = 'sending' OR (t.state = 'sent' AND j.state = 'cancel_requested'))",
            "UPDATE jobs SET state = 'needs_reconciliation', version = version + 1,
               error_code = 'REMOTE_UNKNOWN'
             WHERE id IN (SELECT job_id FROM provider_tasks WHERE state = 'sending')",
            "UPDATE provider_tasks SET state = 'unknown', reason = 'remote.unsure'
             WHERE state = 'sending'",
            "UPDATE provider_tasks SET state = 'cancelled' WHERE state = 'sent' AND job_id IN
               (SELECT id FROM jobs WHERE state = 'cancel_requested')",
        ] {
            db.execute(sql, [])?;
        }
        Ok(())
    }

    pub fn remote(&self, task: &mut Task<'_>, job: &Job) -> Result<Outcome> {
        loop {
            let g = self.db(|db| read_going(db, "job_id", &word(&job.id)))?;
            match g.state {
                RemoteState::Ready => self.depart(task, &g)?,
                RemoteState::Sent => self.wait_there(task, &g)?,
                RemoteState::Fetched => return self.land(task, &g),
                RemoteState::Done => {
                    return Ok(Outcome {
                        artifact: Some(g.plan.artifact),
                        review: None,
                        kept: true,
                    });
                }
                RemoteState::Sending | RemoteState::Unknown => {
                    self.close(&g, RemoteState::Unknown, Some(UNSURE), Some("unknown"))?;
                    return Err(UNSURE);
                }
                // L'accord a servi : recommencer en demande un autre.
                RemoteState::Failed | RemoteState::Cancelled => return Err(EXPIRED),
            }
        }
    }

    /// Change l'état d'un envoi, et celui de sa dépense.
    fn close(
        &self,
        g: &Going,
        state: RemoteState,
        reason: Option<Fault>,
        cost: Option<&str>,
    ) -> Result<()> {
        self.transaction(|db| {
            db.execute(
                "UPDATE provider_tasks SET state = ?2, reason = ?3 WHERE id = ?1",
                (&g.id, word(&state), reason.map(|f| f.key)),
            )?;
            if let Some(cost) = cost {
                let sql = "UPDATE costs SET state = ?2 WHERE task_id = ?1 AND state <> 'actual'";
                db.execute(sql, (&g.id, cost))?;
            }
            Ok(())
        })
    }

    /// Attend sans bloquer l'annulation.
    fn pause_for(&self, task: &Task<'_>, wait: Duration) -> Result<()> {
        let end = Instant::now() + wait;
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            task.check()?;
            sleep(left.min(Duration::from_millis(100)));
        }
        task.check()
    }

    /// Dernier contrôle, dans la même transaction que la réserve : interrupteur, accord, photo,
    /// protection et budget. Après elle, l'envoi est considéré comme parti.
    fn commit_departure(&self, g: &Going) -> Result<()> {
        let p = &g.plan;
        self.transaction(|db| {
            if !online(db) {
                return Err(super::wire::LOCAL_ONLY);
            }
            let sql = "SELECT EXISTS (SELECT 1 FROM consents c JOIN provider_tasks t
                         ON t.consent_id = c.id
                       WHERE t.id = ?1 AND c.revoked_at IS NULL AND c.expires_at > ?2
                         AND c.max_micros = ?3)";
            if !db.query_row(sql, (&g.id, now_ms(), p.most), |r| r.get::<_, bool>(0))? {
                return Err(EXPIRED);
            }
            if current_revision(db, p.asset)? != p.revision {
                return Err(CHANGED);
            }
            may_leave(&self.permitted(db, p.asset, p.revision)?)?;
            if p.most > left(db)? {
                return Err(SPENT);
            }
            let changed = db.execute(
                "UPDATE provider_tasks SET state = 'sending', sent_at = ?2, reason = NULL
                 WHERE id = ?1 AND state = 'ready'",
                (&g.id, now_ms()),
            )?;
            if changed != 1 {
                return Err(UNSURE);
            }
            db.execute(
                "INSERT INTO costs(task_id, provider, month, state, estimate_micros,
                   reserved_micros, at) VALUES (?1, ?2, ?3, 'reserved', ?4, ?5, ?6)
                 ON CONFLICT(task_id) DO UPDATE SET month = ?3, state = 'reserved', at = ?6",
                (
                    &g.id,
                    &p.provider.0,
                    month(now_ms()).0,
                    p.estimate,
                    p.most,
                    now_ms(),
                ),
            )?;
            Ok(())
        })
    }

    fn depart(&self, task: &mut Task<'_>, g: &Going) -> Result<()> {
        let a = adapter(&g.plan.provider)?;
        let png = self.cleaned_photo(task, &g.plan)?;
        // Une demande partie va au bout : seule la fermeture de l'application la lâche.
        let stopped = || self.stopping();
        let link = self.link(a, &stopped)?;
        let parcel = Parcel {
            png: &png,
            factor: factor(g.plan.from, g.plan.size),
        };
        for turn in 1.. {
            task.check()?;
            self.commit_departure(g)?;
            (task.progress)(JobPhase::Send, 0, 1);
            match a.submit(&link, &parcel) {
                Sent::Accepted(request) => {
                    self.db(|db| {
                        db.execute(
                            "UPDATE provider_tasks SET state = 'sent', request_id = ?2
                             WHERE id = ?1",
                            (&g.id, &request),
                        )?;
                        Ok(())
                    })?;
                    (task.progress)(JobPhase::Send, 1, 1);
                    return Ok(());
                }
                Sent::Busy(wait) => {
                    let busy = Fault::new(ErrorCode::RateLimit, "services.busy");
                    self.close(g, RemoteState::Ready, Some(busy.clone()), Some("released"))?;
                    let wait = wait.unwrap_or(5);
                    if turn >= DEPARTURES || wait > LONGEST_WAIT {
                        return Err(busy);
                    }
                    self.pause_for(task, Duration::from_secs(wait))?;
                }
                Sent::Refused(why) => {
                    self.close(g, RemoteState::Failed, Some(why.clone()), Some("released"))?;
                    return Err(why);
                }
                Sent::Not(why) => {
                    self.close(g, RemoteState::Ready, Some(why.clone()), Some("released"))?;
                    return Err(why);
                }
                Sent::Unsure => {
                    self.close(g, RemoteState::Unknown, Some(UNSURE), Some("unknown"))?;
                    return Err(UNSURE);
                }
            }
        }
        Err(UNSURE)
    }

    /// L'utilisateur annule-t-il, ou l'application s'arrête-t-elle seulement ?
    fn given_up(&self, job: JobId) -> Result<bool> {
        let state = self.db(|db| Ok(crate::jobs::read(db, job)?.state))?;
        Ok(state == JobState::CancelRequested)
    }

    fn wait_there(&self, task: &mut Task<'_>, g: &Going) -> Result<()> {
        let a = adapter(&g.plan.provider)?;
        let request = g.request.as_deref().ok_or(UNSURE)?;
        let stopped = || self.stopping();
        let link = match self.link(a, &stopped) {
            Ok(link) => link,
            // Clé retirée ou service coupé : le résultat existe peut-être, il attend là-bas.
            Err(_) => return self.leave_there(g),
        };
        let pace = self.config.outside.as_ref().map_or(PATIENCE, |o| o.pace);
        let started = Instant::now();
        let bytes = loop {
            if let Err(e) = self.pause_for(task, pace) {
                if self.given_up(task.job)? {
                    // Sans certitude d'être entendu : la somme reste comptée.
                    let _ = a.cancel(&link, request);
                    self.close(g, RemoteState::Cancelled, None, Some("unknown"))?;
                }
                return Err(e);
            }
            (task.progress)(JobPhase::Wait, 0, 1);
            let said = a.poll(&link, request);
            let got = match said {
                Ok(Progress::Ready) => {
                    (task.progress)(JobPhase::Receive, 0, 1);
                    a.fetch_output(&link, request).map(Some)
                }
                Ok(Progress::Failed) => Err(FAILED_THERE),
                Ok(Progress::Waiting | Progress::Unclear) => Ok(None),
                Err(e) => Err(e),
            };
            match got {
                Ok(Some(bytes)) => break bytes,
                Ok(None) => {}
                Err(e) if e == super::wire::LOCAL_ONLY => return self.leave_there(g),
                Err(e) if e == Fault::CANCELLED => return Err(e),
                // Réseau coupé, service débordé : le résultat attend, la question se répète.
                Err(e) if passing(&e) => self.write_log("remote.wait", e.key),
                Err(e) => {
                    let cost = self.settle_cost(a, &link, g, request);
                    self.close(g, RemoteState::Failed, Some(e.clone()), Some(cost))?;
                    return Err(e);
                }
            }
            if started.elapsed() > PATIENCE {
                return self.leave_there(g);
            }
        };
        let file = self.received_file(&g.id);
        fs::create_dir_all(self.folders.data.join("remote"))?;
        fs::write(&file, &bytes)?;
        let cost = self.settle_cost(a, &link, g, request);
        self.close(g, RemoteState::Fetched, None, Some(cost))
    }

    /// Le service garde l'envoi ; l'utilisateur décidera d'aller le chercher ou non.
    fn leave_there(&self, g: &Going) -> Result<()> {
        self.close(g, RemoteState::Unknown, Some(LEFT_BEHIND), Some("unknown"))?;
        Err(LEFT_BEHIND)
    }

    /// Montant donné par le service. Sans lui, l'estimation reste une estimation.
    fn settle_cost(
        &self,
        a: &dyn Adapter,
        link: &Link<'_>,
        g: &Going,
        request: &str,
    ) -> &'static str {
        if let Ok(Some(micros)) = a.cost(link, request)
            && self.db(|db| paid_for(db, &g.id, micros)).is_ok()
        {
            return "actual";
        }
        if g.plan.estimate.is_some() {
            "estimate"
        } else {
            "unknown"
        }
    }

    fn land(&self, task: &mut Task<'_>, g: &Going) -> Result<Outcome> {
        let made = self.rebuild_received(task, g, |db, sha, bytes| {
            Record(g.plan.artifact, g.plan.asset, g.plan.revision, g.plan.size)
                .write(db, sha, bytes)
        });
        let made = match made {
            Ok(made) => made,
            Err(e) => {
                // Une panne d'ici se rattrape sans rien renvoyer ; un refus est définitif.
                if [ErrorCode::GuardRejected, ErrorCode::Network].contains(&e.code) {
                    self.close(g, RemoteState::Failed, Some(e.clone()), None)?;
                    let _ = fs::remove_file(self.received_file(&g.id));
                }
                return Err(e);
            }
        };
        self.note_made(g.plan.artifact, &made)?;
        self.close(g, RemoteState::Done, None, None)?;
        Ok(Outcome {
            artifact: Some(g.plan.artifact),
            review: made.judged.doubt(),
            kept: false,
        })
    }

    /// Refait un résultat à partir de ce qui a été reçu, sans jamais rien redemander.
    pub fn again_received(
        &self,
        task: &mut Task<'_>,
        artifact: ArtifactId,
        record: impl FnOnce(&Connection, &str, u64) -> Result<()>,
    ) -> Result<Enlarged<'_>> {
        let g = self.db(|db| read_going(db, "artifact_id", &word(&artifact)))?;
        self.rebuild_received(task, &g, record)
    }

    /// La photo développée, en PNG sans aucune information. C'est tout ce qui part.
    fn cleaned_photo(&self, task: &mut Task<'_>, p: &RemotePlan) -> Result<Vec<u8>> {
        const FILE: &str = "sent.png";
        let allowed = self.db(|db| self.permitted(db, p.asset, p.revision))?;
        may_leave(&allowed)?;
        let look = self.prepare(&allowed)?;
        let base = self.base(task, p.asset)?;
        self.make_room(2 * work_bytes(p.from, 3))?;
        let step = Operation::EnhanceHide(Box::new(HideParams {
            development: look.development.clone(),
            guarded: false,
        }));
        let inputs = look.inputs((store_name(base.id), base.sha256.clone()));
        let made = task.run_in(look.mode, self, step, inputs, Some(HIDDEN), pixels(p.from))?;
        let (held, sha) = self.receive(task, HIDDEN, &made, p.from)?;
        let encode = Operation::ImageEncode(EncodeParams {
            stars: 0,
            rendition: RenditionSpec {
                dimension: None,
                upscale_only: false,
                format: OutputFormat::Png,
                bit_depth: BitDepth::Eight,
                quality: None,
                color: OutputColor::Srgb,
                metadata: MetadataPolicy::None,
                watermark_id: None,
            },
        });
        let inputs = vec![(task.path(HIDDEN), sha)];
        let told = task.run(self, encode, inputs, Some(FILE), pixels(p.from))?;
        drop(held);
        let path = self.folders.job(task.job).join(FILE);
        if fs::metadata(&path)?.len() > MOST_SENT as u64 {
            return Err(TOO_HEAVY);
        }
        let png = fs::read(&path)?;
        as_told(&told, &hex(&Sha256::digest(&png)), p.from)?;
        if !only_pixels(&png) {
            self.write_log("remote", "image à envoyer pas assez nue");
            return Err(Fault::ENGINE);
        }
        Ok(png)
    }

    /// L'image reçue passe par le moteur isolé, puis par la même composition et le même
    /// contrôle que celle d'un modèle local.
    fn rebuild_received(
        &self,
        task: &mut Task<'_>,
        g: &Going,
        record: impl FnOnce(&Connection, &str, u64) -> Result<()>,
    ) -> Result<Enlarged<'_>> {
        let p = &g.plan;
        let allowed = self.db(|db| self.permitted(db, p.asset, p.revision))?;
        may_leave(&allowed)?;
        let look = self.prepare(&allowed)?;
        let base = self.base(task, p.asset)?;
        let learnt = self.opened_result(task, g)?;
        let ask = EnhanceRequest {
            strength: p.strength,
            processor_only: false,
            model: None,
        };
        let table = self.trusted_table(&look)?;
        let look = (&look, false, table);
        let made = self.settle_learnt(task, &allowed, look, &base, learnt, (p.size, &ask))?;
        match made {
            Ok(kept) => self.keep_enlarged(task, p.artifact, &base, allowed, kept, record),
            // Le mélange n'apporte rien : le résultat classique se demande à part, ici rien
            // n'est rendu à la place de ce qui a été commandé.
            Err(reason) => Err(Fault::new(ErrorCode::GuardRejected, reason)),
        }
    }

    /// Décode l'image reçue et l'amène à la taille exacte.
    fn opened_result(&self, task: &mut Task<'_>, g: &Going) -> Result<Learnt> {
        const FILE: &str = "received.bin";
        const OPENED: &str = "received.tpr";
        let p = &g.plan;
        let bytes = fs::read(self.received_file(&g.id)).map_err(|_| RESULT_GONE)?;
        // Seul format demandé ; le reste n'arrive pas jusqu'au décodeur.
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(NOT_AN_IMAGE);
        }
        let folder = self.folders.job(task.job);
        fs::create_dir_all(&folder)?;
        fs::write(folder.join(FILE), &bytes)?;
        let sha = hex(&Sha256::digest(&bytes));
        drop(bytes);
        self.make_room(3 * work_bytes(p.size, 4))?;
        let most = pixels(p.size) / 4 * 5 + 1_000_000;
        let decode = Operation::ImageDecode(DecodeParams {
            max_pixels: u32::try_from(most).unwrap_or(crate::size::MAX_PIXELS),
            keep_encoded: false,
        });
        let input = vec![(task.path(FILE), sha)];
        let told = match task.run(self, decode, input, Some(OPENED), most) {
            Err(e) if [ErrorCode::FormatUnsupported, ErrorCode::InvalidInput].contains(&e.code) => {
                return Err(NOT_AN_IMAGE);
            }
            told => told?,
        };
        let WorkerResult::File { size, .. } = &told else {
            return Err(Fault::ENGINE);
        };
        let size = *size;
        let (opened, sha) = self.receive(task, OPENED, &told, size)?;
        if opened.info().channels != 3 || !fits(size, p.size) {
            return Err(Fault::new(ErrorCode::Network, "remote.wrong_size"));
        }
        let kernel = if size.width >= p.size.width && size.height >= p.size.height {
            ResampleKernel::Area
        } else {
            ResampleKernel::Lanczos3Clamped
        };
        let step = Operation::ClassicResample(Box::new(ResampleParams {
            development: Development {
                adjustments: Adjustments::default(),
                people: None,
                shot_kelvin: None,
            },
            target: p.size,
            kernel,
        }));
        let input = vec![(task.path(OPENED), sha)];
        let told = task.run(self, step, input, Some(LEARNT), pixels(p.size))?;
        drop(opened);
        let (reader, sha256) = self.receive(task, LEARNT, &told, p.size)?;
        let card = adapter(&p.provider)?.card();
        Ok(Learnt::received(
            (reader, sha256),
            &p.provider,
            (card.model, card.version.unwrap_or("-")),
            factor(p.from, p.size),
            ProvenanceService {
                name: DisplayText(card.name.into()),
                endpoint: DisplayText(p.endpoint.clone()),
                sent_at: text(g.sent_at),
            },
        ))
    }
}

/// Une nouvelle question peut avoir une autre réponse.
fn passing(e: &Fault) -> bool {
    matches!(e.code, ErrorCode::RateLimit | ErrorCode::Timeout)
        || [
            "services.no_answer",
            "services.unreachable",
            "services.answer_unreadable",
        ]
        .contains(&e.key)
}

/// La taille reçue est, à peu près, celle demandée, et toute dans le même sens.
fn fits(got: PixelSize, wanted: PixelSize) -> bool {
    let across = f64::from(got.width) / f64::from(wanted.width);
    let down = f64::from(got.height) / f64::from(wanted.height);
    let near = |r: f64| (0.95..=1.10).contains(&r);
    let one_way = (across >= 1.0 && down >= 1.0) || (across <= 1.0 && down <= 1.0);
    near(across) && near(down) && one_way && (across - down).abs() < 0.02
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        for (name, data) in chunks {
            out.extend((data.len() as u32).to_be_bytes());
            out.extend(*name);
            out.extend(*data);
            out.extend([0; 4]);
        }
        out
    }

    #[test]
    fn an_image_that_says_more_than_its_pixels_never_leaves() {
        let clean = png(&[
            (b"IHDR", b"x"),
            (b"sRGB", b""),
            (b"IDAT", b"yy"),
            (b"IEND", b""),
        ]);
        assert!(only_pixels(&clean));
        for extra in [b"eXIf", b"tEXt", b"iTXt", b"zTXt", b"tIME", b"teRa"] {
            assert!(!only_pixels(&png(&[(extra, b"Paris"), (b"IEND", b"")])));
        }
        let mut longer = clean.clone();
        longer.extend(b"suite");
        assert!(!only_pixels(&longer));
        assert!(!only_pixels(&clean[..clean.len() - 5]));
        assert!(!only_pixels(b"GIF89a"));
    }

    #[test]
    fn a_result_must_have_the_asked_shape() {
        let size = |width, height| PixelSize { width, height };
        assert!(fits(size(602, 402), size(600, 400)));
        assert!(fits(size(600, 400), size(600, 400)));
        assert!(!fits(size(300, 200), size(600, 400)));
        assert!(!fits(size(610, 395), size(600, 400)));
        assert!(!fits(size(400, 600), size(600, 400)));
    }
}
