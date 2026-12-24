//! Aperçus demandés par la fenêtre. La dernière demande l'emporte.

use std::collections::VecDeque;
use std::fs;
use std::time::{Duration, Instant};

use rusqlite::OptionalExtension;
use tp_protocol::adjustments::Adjustments;
use tp_protocol::commands::{PreviewAccepted, PreviewRequest};
use tp_protocol::common::*;
use tp_protocol::events::{EventBody, PreviewFailed, PreviewReady};
use tp_protocol::worker::*;

use crate::db::{Word, word};
use crate::engine::{Engine, Request};
use crate::fault::{Fault, Result};
use crate::store::{Task, store_name, time_limit};
use crate::{Inner, lock};

/// Pixels d'un aperçu : un écran 4K, avec un peu de marge.
pub const MAX_PREVIEW: u64 = 3840 * 2400;
const IDLE: Duration = Duration::from_secs(120);

pub struct Wanted {
    id: PreviewId,
    request: PreviewRequest,
}

pub type Requests = VecDeque<Wanted>;

impl Inner {
    pub fn request_preview(&self, r: PreviewRequest) -> Result<PreviewAccepted> {
        if r.draft
            .as_ref()
            .is_some_and(|d| *d != Adjustments::default())
        {
            return Err(Fault::invalid("errors.not_delivered"));
        }
        let from = match r.artifact_id {
            None => self.asset_size(r.asset_id)?.0,
            Some(id) => self.result_size(r.asset_id, id)?,
        };
        let v = &r.viewport;
        let inside = v.x + v.size.width <= from.width && v.y + v.size.height <= from.height;
        let shrinks = v.output.width <= v.size.width && v.output.height <= v.size.height;
        let small = crate::size::pixels(v.output) <= MAX_PREVIEW;
        if !(inside && shrinks && small) {
            return Err(Fault::invalid("errors.invalid_request"));
        }
        let accepted = PreviewAccepted {
            preview_id: PreviewId::random(),
            generation: r.generation,
        };
        let mut queue = lock(&self.previews);
        // Une vue dépassée de la même image ne sera pas calculée.
        queue
            .retain(|w| (w.request.asset_id, w.request.artifact_id) != (r.asset_id, r.artifact_id));
        queue.push_back(Wanted {
            id: accepted.preview_id,
            request: r,
        });
        drop(queue);
        self.preview_wake.notify_all();
        Ok(accepted)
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
        lock(&self.previews).retain(|w| w.id != id);
        Empty {}
    }

    pub fn preview_lane(&self) {
        let mut engine = Engine::default();
        let mut last = Instant::now();
        while !self.stopping() {
            let next = lock(&self.previews).pop_front();
            let Some(wanted) = next else {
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
            let started = Instant::now();
            let shown = match self.draw(&mut engine, &wanted.request) {
                // Le moteur a pu tomber sur une autre image : un second essai suffit.
                Err(e) if e.transient() => self.draw(&mut engine, &wanted.request),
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

    fn draw(&self, engine: &mut Engine, r: &PreviewRequest) -> Result<u32> {
        let job = JobId::random();
        let folder = self.folders.job(job);
        fs::create_dir_all(&folder)?;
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
        let _ = fs::remove_dir_all(&folder);
        let image = image?;
        let request = Request {
            job,
            step: Operation::PreviewRender(Box::new(PreviewParams {
                adjustments: Adjustments::default(),
                viewport: r.viewport.clone(),
                generation: r.generation,
            })),
            inputs: vec![(store_name(image.id), image.sha256.clone())],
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

    pub fn compare(
        &self,
        asset: AssetId,
        ids: &[ArtifactId],
    ) -> Result<tp_protocol::commands::CompareResolveResponse> {
        use tp_protocol::commands::{CompareItem, CompareResolveResponse, CompareTransform};
        let (from, _) = self.asset_size(asset)?;
        let sql = "SELECT sha256, revision_id FROM artifacts WHERE id = ?1";
        let items = ids.iter().map(|id| {
            let size = self.result_size(asset, *id)?;
            let (sha, revision) = self.db(|db| {
                let read = |r: &rusqlite::Row<'_>| Ok((r.get(0)?, r.get::<_, Word<_>>(1)?.0));
                Ok(db.query_row(sql, [word(id)], read)?)
            })?;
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
