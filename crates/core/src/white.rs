//! Pipette : règle la balance des blancs sur un endroit que l'utilisateur dit gris.

use std::fs;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::{Duration, Instant};

use tp_image_core::white::neutral;
use tp_protocol::adjustments::{Adjustments, Kelvin, Percent};
use tp_protocol::common::*;
use tp_protocol::recipe::*;
use tp_protocol::worker::*;

use crate::engine::{Engine, Request};
use crate::fault::{Fault, Result};
use crate::preview::Wanted;
use crate::store::{Task, store_name, time_limit};
use crate::{Inner, lock};

/// Au-delà, la photo ne s'ouvre pas : mieux vaut le dire que d'attendre encore.
const PATIENCE: Duration = Duration::from_secs(30);
/// Part de pixels brûlés à partir de laquelle la teinte ne veut plus rien dire.
const BURNT: f64 = 0.1;
/// Plus sombre, la couleur n'est que du bruit : environ 5 sur 255.
const DARK: f64 = 0.0015;

/// Demande déposée dans la file des aperçus : la photo y est déjà ouverte.
pub struct Asked {
    asset: AssetId,
    adjustments: Adjustments,
    point: PointedAt,
    reply: SyncSender<Result<Spot>>,
}

#[derive(Clone, Copy)]
pub struct Spot {
    colour: [f64; 3],
    burnt: f64,
    covered: f64,
}

impl Inner {
    pub fn pick_white(&self, r: &RecipePickWhiteRequest) -> Result<RecipePickWhiteResponse> {
        let rules = self.db(|db| self.rules(db, r.asset_id))?;
        let (reply, answer) = sync_channel(1);
        let asked = Asked {
            asset: r.asset_id,
            adjustments: rules.check(&r.adjustments)?.adjustments,
            point: r.point.clone(),
            reply,
        };
        let mut queue = lock(&self.previews);
        // Un nouveau clic remplace le précédent.
        queue.retain(|w| !matches!(w, Wanted::Sample(_)));
        queue.push_front(Wanted::Sample(Box::new(asked)));
        drop(queue);
        self.preview_wake.notify_all();
        let spot = self.wait(&answer)?;
        if spot.covered < 0.5 {
            return Err(Fault::invalid("errors.white_outside"));
        }
        if spot.burnt > BURNT {
            return Err(Fault::invalid("errors.white_burnt"));
        }
        let [red, green, blue] = spot.colour;
        if 0.2126 * red + 0.7152 * green + 0.0722 * blue < DARK {
            return Err(Fault::invalid("errors.white_dark"));
        }
        let found = neutral(spot.colour.map(|v| v as f32), rules.shot_kelvin);
        let found = found.ok_or(Fault::invalid("errors.white_dark"))?;
        Ok(RecipePickWhiteResponse {
            temperature_kelvin: found.kelvin.map(Kelvin),
            temperature_shift: found.shift.map(Percent),
            tint: Percent(found.tint),
            complete: found.complete,
        })
    }

    /// Attend la réponse de la file des aperçus.
    pub fn wait<T>(&self, answer: &Receiver<Result<T>>) -> Result<T> {
        let begun = Instant::now();
        loop {
            match answer.recv_timeout(Duration::from_millis(100)) {
                Ok(found) => return found,
                // Remplacée par une demande plus récente.
                Err(RecvTimeoutError::Disconnected) => return Err(Fault::CANCELLED),
                Err(RecvTimeoutError::Timeout) => {
                    if self.stopping() {
                        return Err(Fault::CANCELLED);
                    }
                    if begun.elapsed() > PATIENCE {
                        return Err(Fault::ENGINE);
                    }
                }
            }
        }
    }

    /// Appelée par la file des aperçus.
    pub fn answer(&self, engine: &mut Engine, asked: &Asked) {
        let found = match self.look_at(engine, asked) {
            // Le moteur a pu tomber sur une autre image : un second essai suffit.
            Err(e) if e.transient() => self.look_at(engine, asked),
            other => other,
        };
        // Personne n'attend plus si la demande a été remplacée.
        let _ = asked.reply.send(found);
    }

    fn look_at(&self, engine: &mut Engine, asked: &Asked) -> Result<Spot> {
        let job = JobId::random();
        let cancelled = || self.stopping();
        let base = {
            let mut task = Task {
                engine: &mut *engine,
                job,
                cancelled: &cancelled,
                progress: &mut |_, _, _| {},
            };
            self.base(&mut task, asked.asset)
        };
        // Ce dossier n'existe que s'il a fallu refaire l'image.
        let _ = fs::remove_dir_all(self.folders.job(job));
        let base = base?;
        let request = Request {
            job,
            // Rien n'est retouché : seul le cadrage sert.
            mode: IdentityMode::Strict,
            step: Operation::ImageSample(Box::new(SampleParams {
                adjustments: asked.adjustments.clone(),
                point: asked.point.clone(),
            })),
            inputs: vec![(store_name(base.id), base.sha256.clone())],
            output: None,
            limit: time_limit(1_000_000),
            cancelled: &cancelled,
        };
        let (result, _) = engine.run(&self.launcher, request, &mut |_, _, _| {})?;
        match result {
            WorkerResult::Sample {
                colour,
                burnt,
                covered,
                ..
            } => Ok(Spot {
                colour,
                burnt: burnt.0,
                covered: covered.0,
            }),
            _ => Err(Fault::ENGINE),
        }
    }
}
