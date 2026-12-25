//! Mesure de vitesse de cet ordinateur, sur une image inventée (F30). Chaque nombre vient d'un
//! calcul fait ici, par les mêmes moteurs que pour une photo ; ce qui n'a pas pu être mesuré le
//! dit, sans chiffre.

use std::fs;
use std::time::Instant;

use rusqlite::OptionalExtension;
use serde_json::json;
use tp_image_core::raster::{Info, Space, Writer};
use tp_protocol::adjustments::Adjustments;
use tp_protocol::ai_worker::ChipKind;
use tp_protocol::commands::{EnhanceRequest, JobKind};
use tp_protocol::common::*;
use tp_protocol::services::*;
use tp_protocol::worker::*;

use crate::Inner;
use crate::db::Word;
use crate::enhance::LEARNT;
use crate::fault::Result;
use crate::jobs::{Job, OVER, Outcome, insert};
use crate::profiles::Look;
use crate::size::{pixels, work_bytes};
use crate::store::{Pin, Task, store_name};
use crate::time::{now_ms, text};

const PHOTO: PixelSize = PixelSize {
    width: 3000,
    height: 2000,
};
/// Plus petite : un modèle appris, sur le processeur, est cent fois plus lent.
const SMALL: PixelSize = PixelSize {
    width: 960,
    height: 640,
};
const OUT: &str = "mesure.tpr";

fn twice(s: PixelSize) -> PixelSize {
    PixelSize {
        width: s.width * 2,
        height: s.height * 2,
    }
}

/// Image inventée, posée parmi les images de travail le temps de la mesure.
struct Drawn<'a> {
    inner: &'a Inner,
    pin: Pin<'a>,
}

impl Drop for Drawn<'_> {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.inner.store_file(self.pin.id));
    }
}

impl Inner {
    /// Dégradés, bords nets et grain : de quoi occuper chaque étape.
    fn scenery(&self, size: PixelSize) -> Result<Drawn<'_>> {
        self.make_room(work_bytes(size, 3))?;
        let id = ArtifactId::random();
        let mut drawn = Drawn {
            inner: self,
            pin: self.pin(id, String::new()),
        };
        let info = Info::new(size.width, size.height, 3, Space::LinearSrgb)?;
        let mut out = Writer::create(&self.store_file(id), info)?;
        let (mut line, mut noise) = (Vec::new(), 1u32);
        for y in 0..size.height {
            line.clear();
            for x in 0..size.width {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let grain = (noise >> 24) as f32 / 255.0 * 0.02;
                let edge = if (x / 40 + y / 40) % 2 == 0 { 0.3 } else { 0.0 };
                let (u, v) = (x as f32 / size.width as f32, y as f32 / size.height as f32);
                line.extend([u, v, 1.0 - u].map(|c| c * 0.6 + edge + grain));
            }
            out.write(&line)?;
        }
        drawn.pin.sha256 = out.finish()?;
        Ok(drawn)
    }

    pub fn start_benchmark(&self, r: &BenchmarkRequest) -> Result<BenchmarkResponse> {
        let (job_id, new) = self.transaction(|db| {
            let sql = format!(
                "SELECT id FROM jobs WHERE kind = 'benchmark' AND state NOT IN {OVER} LIMIT 1"
            );
            let going = db.query_row(&sql, [], |r| r.get::<_, Word<JobId>>(0));
            Ok(match going.optional()? {
                Some(id) => (Some(id.0), false),
                None if r.run => (
                    Some(insert(db, JobKind::Benchmark, None, None, "{}")?),
                    true,
                ),
                None => (None, false),
            })
        })?;
        if new {
            self.wake();
        }
        self.db(|db| {
            let mut q = db.prepare("SELECT body FROM benchmarks ORDER BY seq DESC LIMIT 20")?;
            let rows = q.query_map([], |r| r.get::<_, String>(0))?;
            let mut runs = Vec::new();
            for row in rows {
                runs.push(serde_json::from_str(&row?)?);
            }
            Ok(BenchmarkResponse { job_id, runs })
        })
    }

    pub fn benchmark(&self, task: &mut Task<'_>, _: &Job) -> Result<Outcome> {
        let mut parts = Vec::new();
        {
            let photo = self.scenery(PHOTO)?;
            let recipe = json!({ "exposure_ev": 0.3, "contrast": 10, "saturation": 5 });
            let recipe: Adjustments = serde_json::from_value(recipe)?;
            for (kind, recipe, size) in [
                (BenchmarkTask::Develop, recipe, PHOTO),
                (BenchmarkTask::Enlarge, Adjustments::default(), twice(PHOTO)),
            ] {
                parts.push(BenchmarkPart {
                    task: kind,
                    size,
                    elapsed_ms: Some(self.time_classic(task, &photo, recipe, size)?),
                    chip: None,
                    reason_key: None,
                });
            }
        }
        let small = self.scenery(SMALL)?;
        for kind in [
            BenchmarkTask::LearntProcessor,
            BenchmarkTask::LearntGraphics,
        ] {
            parts.push(self.time_learnt(task, &small, kind)?);
        }
        let run = BenchmarkRun {
            at: text(now_ms()),
            app_version: DisplayText(self.config.version.clone()),
            cpu_name: DisplayText(tp_platform::system::cpu_name().unwrap_or_else(|| "?".into())),
            parts,
        };
        self.db(|db| {
            let sql = "INSERT INTO benchmarks(at, body) VALUES (?1, ?2)";
            db.execute(sql, (now_ms(), serde_json::to_string(&run)?))?;
            Ok(())
        })?;
        Ok(Outcome::default())
    }

    /// Le second passage compte : le moteur est alors déjà chargé.
    fn time_classic(
        &self,
        task: &mut Task<'_>,
        photo: &Drawn<'_>,
        recipe: Adjustments,
        size: PixelSize,
    ) -> Result<u64> {
        self.make_room(work_bytes(size, 3))?;
        let step = Operation::ClassicResample(Box::new(ResampleParams {
            development: Development {
                adjustments: recipe,
                people: None,
                shot_kelvin: None,
            },
            target: size,
            kernel: ResampleKernel::Lanczos3Clamped,
        }));
        let mut elapsed = 0;
        for _ in 0..2 {
            task.check()?;
            let input = vec![(store_name(photo.pin.id), photo.pin.sha256.clone())];
            let started = Instant::now();
            task.run(self, step.clone(), input, Some(OUT), pixels(size))?;
            elapsed = started.elapsed().as_millis() as u64;
            fs::remove_file(self.folders.job(task.job).join(OUT))?;
        }
        Ok(elapsed)
    }

    fn time_learnt(
        &self,
        task: &mut Task<'_>,
        photo: &Drawn<'_>,
        kind: BenchmarkTask,
    ) -> Result<BenchmarkPart> {
        let size = twice(SMALL);
        let part = |elapsed_ms, chip, reason: Option<&str>| BenchmarkPart {
            task: kind,
            size,
            elapsed_ms,
            chip,
            reason_key: reason.map(|k| MessageKey(k.into())),
        };
        let ask = EnhanceRequest {
            strength: Unit(1.0),
            processor_only: kind == BenchmarkTask::LearntProcessor,
            model: None,
        };
        if self.config.detector.is_none() || !self.has_model(&ask, SMALL, size) {
            return Ok(part(None, None, Some("enhance.no_model")));
        }
        let look = Look::plain(Development {
            adjustments: Adjustments::default(),
            people: None,
            shot_kelvin: None,
        });
        let mut measured = None;
        for _ in 0..2 {
            task.check()?;
            let started = Instant::now();
            let made = self.learn(task, (&look, false), &photo.pin, (SMALL, size), &ask)?;
            let elapsed = started.elapsed().as_millis() as u64;
            let chip = match made {
                Ok(learnt) => learnt.chip().cloned(),
                Err(reason) => return Ok(part(None, None, Some(reason))),
            };
            fs::remove_file(self.folders.job(task.job).join(LEARNT))?;
            // La puce demandée n'a pas servi : ce serait la même mesure sous un autre nom.
            let graphics = chip.as_ref().is_some_and(|c| c.kind != ChipKind::Processor);
            if graphics == ask.processor_only {
                return Ok(part(None, None, Some("bench.no_chip")));
            }
            measured = chip.map(|c| (elapsed, c));
        }
        Ok(match measured {
            Some((elapsed, chip)) => part(Some(elapsed), chip.maker, None),
            None => part(None, None, Some("bench.no_chip")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::word;

    #[test]
    fn a_job_word_is_the_one_the_queue_waits_for() {
        assert_eq!(word(&JobKind::Benchmark), "benchmark");
        assert_eq!(word(&JobKind::Remote), "remote");
    }
}
