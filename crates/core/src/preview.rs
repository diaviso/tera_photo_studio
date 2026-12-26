//! Aperçus demandés par la fenêtre. La dernière demande l'emporte.

use std::collections::VecDeque;
use std::fs;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension};
use tp_image_core::geometry::Geometry;
use tp_protocol::adjustments::{Adjustments, ExposureEv, Fill, LocalAdjustments};
use tp_protocol::commands::{PreviewAccepted, PreviewRequest};
use tp_protocol::common::*;
use tp_protocol::events::{EventBody, PreviewFailed, PreviewReady};
use tp_protocol::worker::*;

use crate::db::{Word, word};
use crate::engine::{Engine, Request};
use crate::fault::{Fault, Result};
use crate::import::THUMB_EDGE;
use crate::people::Allowed;
use crate::policy::framing;
use crate::store::{Task, store_name, time_limit};
use crate::{Inner, lock};

/// Pixels d'un aperçu : un écran 4K, avec un peu de marge.
pub const MAX_PREVIEW: u64 = 3840 * 2400;
/// Couleur d'une zone que l'on montre : aucune photo n'en a beaucoup.
const VIVID: Fill = Fill::Color {
    red: Unit(1.0),
    green: Unit(0.16),
    blue: Unit(0.55),
};
const IDLE: Duration = Duration::from_secs(120);

/// Sans demande depuis ce temps, les vignettes en retard se refont.
const CALM: Duration = Duration::from_millis(1500);

pub struct Shown {
    id: PreviewId,
    request: PreviewRequest,
    /// Retouche à montrer ; rien pour un résultat déjà fait.
    photo: Option<Allowed>,
}

pub enum Wanted {
    Show(Box<Shown>),
    /// Couleur d'un endroit, attendue par une commande.
    Sample(Box<crate::white::Asked>),
    /// Lecture à part, attendue par une commande.
    Read(Box<crate::reading::Reading>),
}

pub type Requests = VecDeque<Wanted>;

impl Inner {
    pub fn request_preview(&self, r: PreviewRequest) -> Result<PreviewAccepted> {
        let (from, photo) = match r.artifact_id {
            None => {
                let (size, a) = self.photo_view(&r)?;
                (size, Some(a))
            }
            Some(id) => (self.result_size(r.asset_id, id)?, None),
        };
        let v = &r.viewport;
        let inside = v.x + v.size.width <= from.width && v.y + v.size.height <= from.height;
        let shrinks = v.output.width <= v.size.width && v.output.height <= v.size.height;
        let small = crate::size::pixels(v.output) <= MAX_PREVIEW;
        if !(inside && shrinks && small) {
            return Err(Fault::invalid("errors.invalid_request"));
        }
        if let Some(p) = &r.proof {
            // Un profil retiré entre-temps se dit tout de suite.
            self.proof_file(p)?;
        }
        let accepted = PreviewAccepted {
            preview_id: PreviewId::random(),
            generation: r.generation,
        };
        let mut queue = lock(&self.previews);
        // Une vue dépassée du même volet ne sera pas calculée.
        queue.retain(|w| !matches!(w, Wanted::Show(s) if s.request.pane == r.pane));
        queue.push_back(Wanted::Show(Box::new(Shown {
            id: accepted.preview_id,
            request: r,
            photo,
        })));
        drop(queue);
        self.preview_wake.notify_all();
        Ok(accepted)
    }

    /// Retouche demandée et taille de la photo qu'elle donne.
    fn photo_view(&self, r: &PreviewRequest) -> Result<(PixelSize, Allowed)> {
        self.db(|db| {
            let mut a = match (&r.revision_id, &r.draft) {
                (Some(id), _) => self.step(db, r.asset_id, *id)?.0,
                (None, Some(draft)) => {
                    crate::profiles::known(db, draft)?;
                    match r.mark {
                        Some(rank) => self.lit(db, r.asset_id, draft, rank as usize)?,
                        None => self.draft(db, r.asset_id, draft)?,
                    }
                }
                (None, None) => self.draft(db, r.asset_id, &Adjustments::default())?,
            };
            if r.untouched {
                a.adjustments = framing(&a.adjustments);
                a.people = None;
            }
            let whole = a.rules.size;
            let shown = Geometry::fitted(&a.adjustments, whole.width, whole.height);
            let size = if r.uncropped {
                shown.frame()
            } else {
                shown.size()
            };
            Ok((size, a))
        })
    }

    /// Brouillon où une zone se voit en couleur vive, là seulement où elle a le droit d'agir.
    /// L'aperçu seul le montre : rien ne s'enregistre.
    fn lit(
        &self,
        db: &Connection,
        asset: AssetId,
        draft: &Adjustments,
        rank: usize,
    ) -> Result<Allowed> {
        let mut asked = draft.clone();
        let Some(zone) = asked.masks.as_mut().and_then(|m| m.0.get_mut(rank)) else {
            return self.draft(db, asset, draft);
        };
        // La politique juge une vraie retouche : une zone sans effet n'épargnerait personne.
        zone.disabled = false;
        zone.fill = None;
        zone.adjustments = LocalAdjustments {
            exposure_ev: Some(ExposureEv(0.1)),
            ..LocalAdjustments::default()
        };
        let (shape, invert) = (zone.shape.clone(), zone.invert);
        let mut a = self.draft(db, asset, &asked)?;
        for recipe in [Some(&mut a.adjustments), a.people.as_mut()] {
            let zones = recipe.and_then(|r| r.masks.as_mut()).into_iter();
            for zone in zones.flat_map(|m| m.0.iter_mut()) {
                if zone.invert == invert && zone.shape == shape {
                    zone.fill = Some(VIVID);
                }
            }
        }
        Ok(a)
    }

    fn result_size(&self, asset: AssetId, id: ArtifactId) -> Result<PixelSize> {
        let sql = "SELECT width, height FROM artifacts
                   WHERE id = ?1 AND asset_id = ?2 AND kind = 'master'";
        self.db(|db| {
            let row = db.query_row(sql, [word(&id), word(&asset)], |r| {
                Ok(PixelSize {
                    width: r.get(0)?,
                    height: r.get(1)?,
                })
            });
            row.optional()?
                .ok_or(Fault::missing("errors.result_unknown"))
        })
    }

    pub fn cancel_preview(&self, id: PreviewId) -> Empty {
        lock(&self.previews).retain(|w| !matches!(w, Wanted::Show(s) if s.id == id));
        Empty {}
    }

    pub fn preview_lane(&self) {
        let mut engine = Engine::default();
        let mut last = Instant::now();
        while !self.stopping() {
            let next = lock(&self.previews).pop_front();
            let Some(wanted) = next else {
                if last.elapsed() > CALM && self.thumbs_due.load(Ordering::SeqCst) {
                    self.redraw_one(&mut engine);
                    continue;
                }
                if last.elapsed() > IDLE {
                    engine.stop();
                }
                let queue = lock(&self.previews);
                if queue.is_empty() {
                    let _ = self
                        .preview_wake
                        .wait_timeout(queue, Duration::from_secs(1));
                }
                continue;
            };
            let wanted = match wanted {
                Wanted::Show(s) => s,
                Wanted::Sample(asked) => {
                    self.answer(&mut engine, &asked);
                    last = Instant::now();
                    continue;
                }
                Wanted::Read(reading) => {
                    self.read_for(&mut engine, &reading);
                    last = Instant::now();
                    continue;
                }
            };
            let started = Instant::now();
            let shown = match self.draw(&mut engine, &wanted) {
                // Le moteur a pu tomber sur une autre image : un second essai suffit.
                Err(e) if e.transient() => self.draw(&mut engine, &wanted),
                other => other,
            };
            let generation = wanted.request.generation;
            last = Instant::now();
            self.emit(match shown {
                Ok(buffer_offset) => EventBody::PreviewReady(PreviewReady {
                    preview_id: wanted.id,
                    generation,
                    size: wanted.request.viewport.output,
                    buffer_offset,
                    elapsed_us: u32::try_from(started.elapsed().as_micros()).unwrap_or(u32::MAX),
                }),
                Err(e) if self.stopping() && e == Fault::CANCELLED => return,
                Err(e) => {
                    self.write_log("preview", e.key);
                    EventBody::PreviewError(PreviewFailed {
                        preview_id: wanted.id,
                        generation,
                        error_code: e.code,
                    })
                }
            });
        }
    }

    fn draw(&self, engine: &mut Engine, w: &Shown) -> Result<u32> {
        let r = &w.request;
        let look = w.photo.as_ref().map(|a| self.prepare(a)).transpose()?;
        let job = JobId::random();
        let cancelled = || self.stopping();
        let image = {
            let mut task = Task {
                engine: &mut *engine,
                job,
                cancelled: &cancelled,
                progress: &mut |_, _, _| {},
            };
            match r.artifact_id {
                None => self.base(&mut task, r.asset_id),
                Some(id) => self.master(&mut task, id),
            }
        };
        // Ce dossier n'existe que s'il a fallu refaire l'image.
        let _ = fs::remove_dir_all(self.folders.job(job));
        let image = image?;
        let image = (store_name(image.id), image.sha256.clone());
        let (mode, mut inputs, development) = match look {
            Some(l) => (l.mode, l.inputs(image), l.development),
            None => (IdentityMode::Strict, vec![image], Development::default()),
        };
        if let Some(p) = &r.proof {
            inputs.extend(self.proof_file(p)?);
        }
        let request = Request {
            job,
            mode,
            step: Operation::PreviewRender(Box::new(PreviewParams {
                development,
                uncropped: r.uncropped,
                viewport: r.viewport.clone(),
                generation: r.generation,
                proof: r.proof,
            })),
            inputs,
            output: None,
            limit: time_limit(crate::size::pixels(r.viewport.size)),
            cancelled: &cancelled,
        };
        let (result, pixels) = engine.run(&self.launcher, request, &mut |_, _, _| {})?;
        match result {
            WorkerResult::PreviewFrame { size, .. } if size == r.viewport.output => {
                let lost = Fault::new(ErrorCode::Internal, "errors.display");
                self.host.show(r.generation, &pixels).ok_or(lost)
            }
            _ => Err(Fault::ENGINE),
        }
    }

    /// Des vignettes sont à refaire : quand l'utilisateur ne bouge plus.
    pub fn redraw_thumbs(&self) {
        self.thumbs_due.store(true, Ordering::SeqCst);
        self.preview_wake.notify_all();
    }

    /// Refait une vignette qui ne montre plus la recette courante.
    fn redraw_one(&self, engine: &mut Engine) {
        self.thumbs_due.store(false, Ordering::SeqCst);
        let sql = "SELECT a.id, r.id, r.recipe_hash FROM assets a
                   JOIN revisions r ON r.id = a.current_revision_id
                   WHERE a.thumb_hash <> r.recipe_hash AND a.removed_at IS NULL
                   ORDER BY a.seq DESC LIMIT 1";
        type Late = (AssetId, RevisionId, String);
        let late: Result<Option<Late>> = self.db(|db| {
            let row = db.query_row(sql, [], |r| {
                let (asset, revision) = (r.get::<_, Word<_>>(0)?, r.get::<_, Word<_>>(1)?);
                Ok((asset.0, revision.0, r.get(2)?))
            });
            Ok(row.optional()?)
        });
        let Ok(Some((asset, revision, hash))) = late else {
            return;
        };
        let done = self.redraw(engine, asset, revision);
        if self.stopping() {
            return;
        }
        if let Err(e) = &done {
            // Original absent, par exemple : ne pas recommencer sans fin.
            self.write_log("thumbnail", e.key);
        }
        let noted = self.db(|db| {
            let sql = "UPDATE assets SET thumb_hash = ?2, thumb_version = thumb_version + ?3
                       WHERE id = ?1";
            db.execute(sql, (word(&asset), &hash, done.is_ok()))?;
            Ok(())
        });
        if noted.is_ok() {
            // Il y en a peut-être d'autres.
            self.thumbs_due.store(true, Ordering::SeqCst);
            self.touch();
        }
    }

    fn redraw(&self, engine: &mut Engine, asset: AssetId, revision: RevisionId) -> Result<()> {
        let look = self.prepare(&self.db(|db| self.step(db, asset, revision))?.0)?;
        let job = JobId::random();
        let folder = self.folders.job(job);
        fs::create_dir_all(&folder)?;
        let cancelled = || self.stopping();
        let mut task = Task {
            engine,
            job,
            cancelled: &cancelled,
            progress: &mut |_, _, _| {},
        };
        let made = self.base(&mut task, asset).and_then(|base| {
            let inputs = look.inputs((store_name(base.id), base.sha256.clone()));
            let step = Operation::DevelopThumbnail(Box::new(DevelopThumbnailParams {
                development: look.development,
                long_edge: THUMB_EDGE,
            }));
            task.run_in(look.mode, self, step, inputs, Some("thumb.jpg"), 0)?;
            let thumb = fs::read(folder.join("thumb.jpg"))?;
            if !thumb.starts_with(&[0xff, 0xd8]) || thumb.len() > 2 << 20 {
                return Err(Fault::ENGINE);
            }
            self.folders.write_thumb(asset, &thumb)
        });
        let _ = fs::remove_dir_all(&folder);
        made
    }

    pub fn compare(
        &self,
        asset: AssetId,
        ids: &[ArtifactId],
    ) -> Result<tp_protocol::commands::CompareResolveResponse> {
        use tp_protocol::commands::{CompareItem, CompareResolveResponse, CompareTransform};
        let sql = "SELECT sha256, revision_id FROM artifacts WHERE id = ?1";
        let items = ids.iter().map(|id| {
            let size = self.result_size(asset, *id)?;
            let (sha, revision) = self.db(|db| {
                let read = |r: &rusqlite::Row<'_>| Ok((r.get(0)?, r.get::<_, Word<_>>(1)?.0));
                Ok(db.query_row(sql, [word(id)], read)?)
            })?;
            let from = self.developed_size(asset, revision)?.0;
            Ok(CompareItem {
                artifact: ArtifactRef {
                    artifact_id: *id,
                    sha256: Sha256Hex(sha),
                    size,
                    revision_id: revision,
                },
                transform: CompareTransform {
                    scale_x: f64::from(size.width) / f64::from(from.width),
                    scale_y: f64::from(size.height) / f64::from(from.height),
                    offset_x: 0.0,
                    offset_y: 0.0,
                },
            })
        });
        Ok(CompareResolveResponse {
            items: items.collect::<Result<_>>()?,
        })
    }
}
