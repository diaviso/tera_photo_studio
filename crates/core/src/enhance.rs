//! Détail ajouté par un modèle appris (ADR-06 et ADR-12) : quand il est permis, quel modèle
//! sert, et le moteur isolé qui calcule.
//!
//! Il ne remplace jamais la méthode classique, il s'y ajoute. Une photo dont les personnes ne
//! sont pas connues avec certitude, un modèle absent, une panne ou une image qui ne ressemble
//! pas à la photo : tout revient à la méthode classique, et le résultat dit pourquoi.

use std::fs;
use std::time::{Duration, Instant};

use tp_enhance::blend::{Choice, most};
use tp_image_core::raster::Reader;
use tp_platform::sandbox::Access;
use tp_protocol::ai_worker::*;
use tp_protocol::commands::EnhanceRequest;
use tp_protocol::common::*;
use tp_protocol::identity::ProtectedZone;
use tp_protocol::provenance::{ProvenanceEngine, ProvenanceLearnt};
use tp_protocol::worker::*;

use crate::Inner;
use crate::engine::relative;
use crate::fault::{Fault, Result};
use crate::finder::local;
use crate::link::{Live, Shipped, Start, Wait};
use crate::lock;
use crate::policy::Rules;
use crate::profiles::Look;
use crate::size::{pixels, work_bytes};
use crate::store::{Pin, Task, store_name};

/// Un modèle d'agrandissement connu. Aucun autre fichier n'est jamais chargé.
pub struct Model {
    id: &'static str,
    name: &'static str,
    /// Version publiée par son auteur.
    version: &'static str,
    file: &'static str,
    sha256: &'static str,
    /// Classe du doc 19 : son entraînement n'est publié qu'en partie, il compte donc parmi
    /// ceux qui peuvent inventer.
    class: OperationClass,
    scale: u32,
    /// Pixels regardés autour d'un point, mesurés sur le modèle.
    look: u32,
}

/// Du plus petit facteur au plus grand.
const MODELS: [Model; 2] = [
    Model {
        id: "pulse-2x",
        name: "PULSE 2x",
        version: "2a9a259",
        file: "2x_pulse.onnx",
        sha256: "baeeb9f310aa4dfad5f3a5f7961254270ba09256d6fb49fbcb4b2b5e63c34251",
        class: OperationClass::D,
        scale: 2,
        look: 18,
    },
    Model {
        id: "pulse-4x",
        name: "PULSE 4x",
        version: "2a9a259",
        file: "4x_pulse.onnx",
        sha256: "c616de7389281ad0a5cb9fa09c5ca13b4786f72a33ddf1535c0abefb6893a766",
        class: OperationClass::D,
        scale: 4,
        look: 18,
    },
];

/// Le plus petit facteur qui suffit ; au-delà de quatre, la méthode classique finit.
fn model_for(from: PixelSize, to: PixelSize) -> &'static Model {
    let [two, four] = &MODELS;
    let twice =
        to.width <= from.width.saturating_mul(2) && to.height <= from.height.saturating_mul(2);
    if twice { two } else { four }
}

const MEMORY: u64 = 8 << 30;
/// Chaque puce graphique est essayée avant de servir.
const PREPARE_LIMIT: Duration = Duration::from_secs(120);
/// Sans aucune tuile finie pendant ce temps, le moteur est bloqué.
const STALL: Duration = Duration::from_secs(120);
/// Le moteur rend sa mémoire après ce repos.
const REST: Duration = Duration::from_secs(60);

pub const HIDDEN: &str = "hidden.tpr";
pub const LEARNT: &str = "learnt.tpr";

/// Raisons de garder la méthode classique, en clés de texte.
const WHOLE: &str = "enhance.people_unknown";
const NOT_LARGER: &str = "enhance.not_larger";
const NO_MODEL: &str = "enhance.no_model";
const FAILED: &str = "enhance.failed";
const CHIP_LOST: &str = "enhance.chip_lost";
pub const DRIFTED: &str = "enhance.drifted";
/// Le raccord ne tient dans la cible à aucun dosage.
pub const NO_DOSE: &str = "enhance.no_dose";
pub const DOCUMENTARY: Fault = Fault::new(ErrorCode::GuardRejected, "enhance.documentary");

/// Ce qui est noté avec un résultat, pour le rapport de provenance et pour le refaire.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Noted {
    pub engine: Option<ProvenanceEngine>,
    pub learnt: Option<ProvenanceLearnt>,
    /// Pourquoi la méthode classique a remplacé un modèle demandé.
    pub because: Option<MessageKey>,
}

impl Noted {
    /// Avant la 0.5, seul le moteur était noté.
    pub fn read(text: &str) -> Option<Self> {
        let old = || {
            let engine = serde_json::from_str(text).ok()?;
            Some(Self {
                engine: Some(engine),
                ..Self::default()
            })
        };
        let value: serde_json::Value = serde_json::from_str(text).ok()?;
        if value.get("engine").is_some() {
            serde_json::from_value(value).ok()
        } else {
            old()
        }
    }

    /// De quoi refaire exactement la même image.
    pub fn again(&self) -> Option<EnhanceRequest> {
        self.learnt.as_ref().map(|l| EnhanceRequest {
            strength: l.strength,
            processor_only: l.chip.kind == ChipKind::Processor,
        })
    }
}

/// Moteur d'analyse qui tient un modèle d'agrandissement prêt.
struct Ready {
    live: Live<AiMessage>,
    model: &'static str,
    /// La puce graphique avait été écartée d'avance.
    processor_only: bool,
}

/// Un seul pour toute l'application : la puce graphique ne sert qu'à un calcul à la fois.
#[derive(Default)]
pub struct Enhancer {
    ready: Option<Ready>,
    used: Option<Instant>,
    /// La puce graphique a déjà bloqué ou arrêté le moteur : plus d'essai avant le prochain
    /// démarrage de l'application.
    avoid_graphics: bool,
}

/// Image rendue par le modèle, tenue ouverte : plus personne ne peut la changer.
pub struct Learnt {
    pub reader: Reader,
    sha256: String,
    model: &'static Model,
    chip: Chip,
    fallback: Option<MessageKey>,
}

impl Learnt {
    pub fn noted(
        &self,
        ask: &EnhanceRequest,
        choice: Choice,
        seam: Option<f32>,
    ) -> ProvenanceLearnt {
        ProvenanceLearnt {
            model: Slug(self.model.id.into()),
            name: DisplayText(self.model.name.into()),
            version: DisplayText(self.model.version.into()),
            sha256: Sha256Hex(self.model.sha256.into()),
            class: self.model.class,
            scale: self.model.scale,
            chip: self.chip.clone(),
            chip_fallback: self.fallback.clone(),
            strength: ask.strength,
            alpha: Unit(choice.alpha().into()),
            seam: seam.map(f64::from),
            grain: choice.grain.into(),
        }
    }
}

struct Reply {
    sha256: String,
    chip: Chip,
    fallback: Option<MessageKey>,
}

impl Inner {
    /// Fichier vérifié d'un modèle. Seul point d'accroche du gestionnaire de modèles : il
    /// suffira qu'il réponde à cette question.
    fn model_file(&self, model: &Model) -> Option<Shipped> {
        let folder = self.config.upscalers.as_ref()?;
        let file = Shipped {
            path: folder.join(model.file),
            sha256: model.sha256.into(),
        };
        file.hold().map(|_| file)
    }

    /// Pourquoi cette photo garde la méthode classique, si l'on peut le savoir d'avance.
    pub fn unfit(&self, rules: &Rules, from: PixelSize, to: PixelSize) -> Option<&'static str> {
        if rules.zone() == ProtectedZone::Whole {
            return Some(WHOLE);
        }
        if to.width <= from.width || to.height <= from.height {
            return Some(NOT_LARGER);
        }
        let ready =
            self.config.detector.is_some() && self.model_file(model_for(from, to)).is_some();
        (!ready).then_some(NO_MODEL)
    }

    fn prepare_model(&self, model: &'static Model, processor_only: bool) -> Result<Ready> {
        const ABSENT: Fault = Fault::new(ErrorCode::ModelUnavailable, NO_MODEL);
        let engine = self.config.detector.as_ref().ok_or(ABSENT)?;
        let file = self.model_file(model).ok_or(ABSENT)?;
        let sandbox = &self.launcher.sandbox;
        let mut held = Vec::new();
        for file in engine.libraries.iter().chain([&engine.runtime, &file]) {
            held.push(file.hold().ok_or(ABSENT)?);
            let _ = sandbox.grant(&file.path, Access::RunFile);
        }
        let mut live = Live::start(Start {
            program: &engine.program,
            arguments: &[],
            held,
            sandbox,
            folder: &self.folders.work,
            max_memory: MEMORY,
            quiet: false,
        })?;
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get() as u32);
        let id = RequestId::random();
        let command = AiCommand::Prepare {
            jsonrpc: JsonRpc2,
            id,
            params: Box::new(PrepareParams {
                runtime: RuntimeFile {
                    path: local(&engine.runtime.path),
                    sha256: Sha256Hex(engine.runtime.sha256.clone()),
                },
                model: UpscalerFile {
                    path: local(&file.path),
                    sha256: Sha256Hex(file.sha256),
                    scale: model.scale,
                    look: model.look,
                },
                chip: if processor_only {
                    ChipChoice::Processor
                } else {
                    ChipChoice::Auto
                },
                // Un long calcul laisse de quoi se servir de l'ordinateur.
                threads: (threads * 3 / 4).clamp(1, 16),
            }),
        };
        match live.short(id, &command, PREPARE_LIMIT)? {
            Some(AiResult::Prepared {
                runtime: LoadState::Ready,
                model: LoadState::Ready,
                chip: Some(_),
                ..
            }) => Ok(Ready {
                live,
                model: model.id,
                processor_only,
            }),
            Some(AiResult::Prepared { runtime, model, .. }) => {
                self.write_log(
                    "enhance.prepare",
                    &format!("moteur {runtime:?}, modèle {model:?}"),
                );
                Err(ABSENT)
            }
            _ => Err(Fault::ENGINE),
        }
    }

    /// Une demande au moteur qui tient ce modèle.
    fn ask_model(
        &self,
        enhancer: &mut Enhancer,
        task: &mut Task<'_>,
        model: &'static Model,
        processor_only: bool,
        input: &str,
        size: PixelSize,
    ) -> Result<Reply> {
        let same = |r: &Ready| r.model == model.id && r.processor_only == processor_only;
        // L'ancien moteur s'arrête avant que le nouveau ne prenne la mémoire de la puce.
        let kept = enhancer.ready.take().filter(same);
        let ready = match kept {
            Some(ready) => ready,
            None => self.prepare_model(model, processor_only)?,
        };
        task.check()?;
        let id = RequestId::random();
        let output = relative(task.path(LEARNT))?;
        let limit = Duration::from_secs(24 * 3600);
        let command = AiCommand::Run {
            jsonrpc: JsonRpc2,
            id,
            params: Box::new(AiRunParams {
                protocol_version: ProtocolV1,
                job_id: task.job,
                step: AiOperation::ImageEnlarge(EnlargeParams { target: size }),
                input: WorkerInput {
                    path: relative(task.path(HIDDEN))?,
                    sha256: Sha256Hex(input.into()),
                },
                output: output.clone(),
                budget: Budget {
                    max_ram_bytes: MEMORY,
                    timeout_ms: limit.as_millis() as u32,
                },
            }),
        };
        let moved = std::cell::Cell::new(Instant::now());
        let cancelled = task.cancelled;
        let stalled = || moved.get().elapsed() > STALL;
        let stop = || cancelled() || stalled();
        let wait = Wait {
            limit,
            cancelled: &stop,
        };
        let progress = &mut *task.progress;
        let Ready { live, .. } = ready;
        let (live, reply) = live.ask(id, &command, &wait, &mut |phase, done, total| {
            moved.set(Instant::now());
            progress(phase, done, total);
        });
        enhancer.ready = live.map(|live| Ready {
            live,
            model: model.id,
            processor_only,
        });
        let answer = match reply {
            Ok((answer, _)) => answer,
            Err(_) if cancelled() => return Err(Fault::CANCELLED),
            Err(e) if e == Fault::CANCELLED => return Err(Fault::ENGINE),
            Err(e) => return Err(e),
        };
        match answer {
            AiResult::Enlarged {
                path,
                sha256,
                size: made,
                chip,
                fallback,
                ..
            } if path == output && made == size => Ok(Reply {
                sha256: sha256.0,
                chip,
                fallback,
            }),
            _ => Err(Fault::ENGINE),
        }
    }

    /// Fait agrandir la photo par le modèle, sans lui montrer les personnes. Rend la raison de
    /// s'en passer quand il ne peut pas ; une annulation ou un disque plein restent des erreurs.
    pub fn learn(
        &self,
        task: &mut Task<'_>,
        (look, guarded): (&Look, bool),
        base: &Pin<'_>,
        (from, size): (PixelSize, PixelSize),
        ask: &EnhanceRequest,
    ) -> Result<std::result::Result<Learnt, &'static str>> {
        let model = model_for(from, size);
        self.make_room(work_bytes(from, 3) + 2 * work_bytes(size, 4))?;
        let step = Operation::EnhanceHide(Box::new(HideParams {
            development: look.development.clone(),
            guarded,
        }));
        let inputs = look.inputs((store_name(base.id), base.sha256.clone()));
        let made = task.run_in(look.mode, self, step, inputs, Some(HIDDEN), pixels(from))?;
        let (hidden, input) = self.receive(task, HIDDEN, &made, from)?;

        let mut enhancer = lock(&self.enhancer);
        let mut lost = false;
        let reply = loop {
            let processor_only = ask.processor_only || enhancer.avoid_graphics;
            let reply = self.ask_model(&mut enhancer, task, model, processor_only, &input, size);
            enhancer.used = Some(Instant::now());
            match reply {
                Ok(reply) => break Some(reply),
                Err(e) if [Fault::CANCELLED, Fault::SPACE].contains(&e) => return Err(e),
                Err(e) => {
                    self.write_log("enhance", e.key);
                    enhancer.ready = None;
                    let _ = fs::remove_file(self.folders.job(task.job).join(LEARNT));
                    if processor_only || e.code == ErrorCode::ModelUnavailable {
                        break None;
                    }
                    // Le moteur entier s'est arrêté : tout reprend sur le processeur.
                    (enhancer.avoid_graphics, lost) = (true, true);
                }
            }
        };
        drop(enhancer);
        drop(hidden);
        let _ = fs::remove_file(self.folders.job(task.job).join(HIDDEN));
        let Some(reply) = reply else {
            return Ok(Err(FAILED));
        };
        let (reader, sha256) = self.reread(task, LEARNT, size)?;
        if sha256 != reply.sha256 {
            self.write_log("enhance", "empreinte annoncée fausse");
            return Ok(Err(FAILED));
        }
        let lost = lost.then(|| MessageKey(CHIP_LOST.into()));
        Ok(Ok(Learnt {
            reader,
            sha256,
            model,
            chip: reply.chip,
            fallback: lost.or(reply.fallback),
        }))
    }

    /// Fait composer le résultat par le moteur photo. Rien n'en est encore accepté.
    pub fn compose(
        &self,
        task: &mut Task<'_>,
        (look, guarded): (&Look, bool),
        base: &Pin<'_>,
        learnt: &Learnt,
        (size, ask): (PixelSize, &EnhanceRequest),
        output: &str,
    ) -> Result<(WorkerResult, Choice)> {
        let step = Operation::EnhanceBlend(Box::new(BlendParams {
            development: look.development.clone(),
            guarded,
            target: size,
            strength: ask.strength,
        }));
        let mut inputs = look.inputs((store_name(base.id), base.sha256.clone()));
        inputs.push((task.path(LEARNT), learnt.sha256.clone()));
        // Deux passages au moins : le dosage, puis l'écriture.
        let made = task.run_in(
            look.mode,
            self,
            step,
            inputs,
            Some(output),
            4 * pixels(size),
        )?;
        let WorkerResult::Blended { dose, .. } = &made else {
            return Err(Fault::ENGINE);
        };
        let choice = Choice {
            // Refait ici : le moteur ne choisit que le cran.
            most: most(guarded, ask.strength.0 as f32),
            step: dose.step,
            grain: dose.grain as f32,
        };
        Ok((made, choice))
    }

    /// Rend la mémoire du modèle s'il ne sert plus.
    pub fn rest_enhancer(&self, now: bool) {
        // Occupé : il sert.
        if let Ok(mut e) = self.enhancer.try_lock()
            && (now || e.used.is_none_or(|u| u.elapsed() > REST))
        {
            e.ready = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smallest_factor_that_is_enough_is_used() {
        let size = |width, height| PixelSize { width, height };
        let scale = |w, h| model_for(size(300, 200), size(w, h)).scale;
        assert_eq!(
            [scale(301, 201), scale(600, 400), scale(601, 401)],
            [2, 2, 4]
        );
        assert_eq!(scale(2400, 1600), 4);
    }

    #[test]
    fn notes_from_before_are_still_read() {
        let engine = r#"{"name":"tp-photo-engine","version":"image-core-5","sha256":"ab"}"#;
        let old = Noted::read(engine).unwrap();
        assert!(old.engine.is_some() && old.learnt.is_none() && old.again().is_none());
        let new = serde_json::to_string(&old).unwrap();
        assert!(Noted::read(&new).unwrap().engine.is_some());
        assert!(Noted::read("{}").is_none());
    }
}
