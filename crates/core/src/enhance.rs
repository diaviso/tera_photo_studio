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
use tp_protocol::provenance::{ProvenanceEngine, ProvenanceLearnt, ProvenanceService};
use tp_protocol::worker::*;

use crate::Inner;
use crate::engine::relative;
use crate::fault::{Fault, Result};
use crate::finder::local;
use crate::hub::Lent;
use crate::link::{Live, Shipped, Start, Wait};
use crate::lock;
use crate::policy::Rules;
use crate::profiles::Look;
use crate::size::{pixels, work_bytes};
use crate::store::{Pin, Task, store_name};

/// Un modèle livré avec l'application, à empreinte fixée.
struct Own {
    id: &'static str,
    name: &'static str,
    file: &'static str,
    sha256: &'static str,
    scale: u32,
}

/// Version publiée par son auteur.
const VERSION: &str = "2a9a259";
/// Pixels regardés autour d'un point, mesurés sur ces modèles.
const LOOK: u32 = 18;

/// Du plus petit facteur au plus grand.
const OWN: [Own; 2] = [
    Own {
        id: "pulse-2x",
        name: "PULSE 2x",
        file: "2x_pulse.onnx",
        sha256: "baeeb9f310aa4dfad5f3a5f7961254270ba09256d6fb49fbcb4b2b5e63c34251",
        scale: 2,
    },
    Own {
        id: "pulse-4x",
        name: "PULSE 4x",
        file: "4x_pulse.onnx",
        sha256: "c616de7389281ad0a5cb9fa09c5ca13b4786f72a33ddf1535c0abefb6893a766",
        scale: 4,
    },
];

/// Le plus petit facteur qui suffit ; au-delà de quatre, la méthode classique finit.
fn own_for(from: PixelSize, to: PixelSize) -> &'static Own {
    let [two, four] = &OWN;
    let twice =
        to.width <= from.width.saturating_mul(2) && to.height <= from.height.saturating_mul(2);
    if twice { two } else { four }
}

/// Modèle vérifié, prêt à être confié au moteur isolé : l'un des nôtres, ou un modèle ajouté par
/// l'utilisateur. Tous comptent parmi ceux qui peuvent inventer (doc 19).
struct Model {
    id: Slug,
    name: DisplayText,
    version: DisplayText,
    file: Shipped,
    scale: u32,
    look: u32,
    side: Option<u32>,
    /// Tant qu'il est là, l'utilisateur ne peut pas supprimer ce modèle.
    _lent: Option<Lent>,
}

/// Ce qui en est noté avec le résultat.
struct Used {
    id: Slug,
    name: DisplayText,
    version: DisplayText,
    /// `None` : le service externe ne la donne pas.
    sha256: Option<String>,
    scale: u32,
}

impl Model {
    fn used(&self) -> Used {
        Used {
            id: self.id.clone(),
            name: self.name.clone(),
            version: self.version.clone(),
            sha256: Some(self.file.sha256.clone()),
            scale: self.scale,
        }
    }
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

    /// De quoi refaire exactement la même image, sur cet ordinateur.
    pub fn again(&self) -> Option<EnhanceRequest> {
        let l = self.learnt.as_ref()?;
        Some(EnhanceRequest {
            strength: l.strength,
            processor_only: l.chip.as_ref()?.kind == ChipKind::Processor,
            model: (!OWN.iter().any(|m| m.id == l.model.0)).then(|| l.model.clone()),
        })
    }

    /// L'image vient d'un service externe : elle se refait à partir de ce qui a été reçu.
    pub fn is_remote(&self) -> bool {
        self.learnt.as_ref().is_some_and(|l| l.service.is_some())
    }
}

/// Moteur d'analyse qui tient un modèle d'agrandissement prêt.
struct Ready {
    live: Live<AiMessage>,
    model: Model,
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
    model: Used,
    /// `None` : calculée ailleurs.
    chip: Option<Chip>,
    fallback: Option<MessageKey>,
    service: Option<ProvenanceService>,
}

impl Learnt {
    /// Image rendue par un service externe, décodée et mise à la taille ici.
    pub fn received(
        (reader, sha256): (Reader, String),
        id: &Slug,
        (name, version): (&str, &str),
        scale: f64,
        service: ProvenanceService,
    ) -> Self {
        Self {
            reader,
            sha256,
            model: Used {
                id: id.clone(),
                name: DisplayText(name.into()),
                version: DisplayText(version.into()),
                sha256: None,
                scale: (scale.round() as u32).max(1),
            },
            chip: None,
            fallback: None,
            service: Some(service),
        }
    }

    /// Puce qui l'a calculée.
    pub fn chip(&self) -> Option<&Chip> {
        self.chip.as_ref()
    }

    pub fn noted(
        &self,
        ask: &EnhanceRequest,
        choice: Choice,
        seam: Option<f32>,
    ) -> ProvenanceLearnt {
        ProvenanceLearnt {
            model: self.model.id.clone(),
            name: self.model.name.clone(),
            version: self.model.version.clone(),
            sha256: self.model.sha256.clone().map(Sha256Hex),
            class: OperationClass::D,
            scale: self.model.scale,
            chip: self.chip.clone(),
            chip_fallback: self.fallback.clone(),
            service: self.service.clone(),
            strength: ask.strength,
            alpha: Unit(choice.alpha().into()),
            seam: seam.map(f64::from),
            grain: choice.grain.into(),
        }
    }
}

struct Reply {
    model: Used,
    sha256: String,
    chip: Chip,
    fallback: Option<MessageKey>,
}

impl Inner {
    /// Le modèle demandé, vérifié. `None` : il manque, ou n'agrandit pas.
    fn model(&self, ask: &EnhanceRequest, from: PixelSize, to: PixelSize) -> Option<Model> {
        if let Some(id) = &ask.model {
            let lent = match self.lend_model(id) {
                Ok(lent) => lent,
                Err(e) => {
                    self.write_log("enhance.model", e.key);
                    return None;
                }
            };
            let caps = &lent.known.capabilities;
            return Some(Model {
                id: id.clone(),
                name: lent.known.name.fr.clone(),
                version: DisplayText(lent.model.release.0.clone()),
                file: Shipped {
                    path: lent.folder.join(lent.name.as_str()),
                    sha256: lent.sha256.0.clone(),
                },
                scale: *caps.scales.first().filter(|s| **s > 1)?,
                look: caps.overlap,
                side: (caps.tile_multiple == caps.max_tile).then_some(caps.max_tile),
                _lent: Some(lent),
            });
        }
        let own = own_for(from, to);
        let file = Shipped {
            path: self.config.upscalers.as_ref()?.join(own.file),
            sha256: own.sha256.into(),
        };
        file.hold()?;
        Some(Model {
            id: Slug(own.id.into()),
            name: DisplayText(own.name.into()),
            version: DisplayText(VERSION.into()),
            file,
            scale: own.scale,
            look: LOOK,
            side: None,
            _lent: None,
        })
    }

    /// Ce modèle a-t-il l'air prêt ? Son empreinte n'est contrôlée qu'au moment de s'en servir.
    pub fn has_model(&self, ask: &EnhanceRequest, from: PixelSize, to: PixelSize) -> bool {
        match &ask.model {
            Some(id) => self.can_enlarge(id),
            None => {
                let file = own_for(from, to).file;
                let folder = self.config.upscalers.as_ref();
                folder.is_some_and(|f| f.join(file).is_file())
            }
        }
    }

    /// Pourquoi cette photo garde la méthode classique, si l'on peut le savoir d'avance.
    pub fn unfit(
        &self,
        rules: &Rules,
        (from, to): (PixelSize, PixelSize),
        ask: &EnhanceRequest,
    ) -> Option<&'static str> {
        if rules.zone() == ProtectedZone::Whole {
            return Some(WHOLE);
        }
        if to.width <= from.width || to.height <= from.height {
            return Some(NOT_LARGER);
        }
        let ready = self.config.detector.is_some() && self.has_model(ask, from, to);
        (!ready).then_some(NO_MODEL)
    }

    fn prepare_model(&self, model: Model, processor_only: bool) -> Result<Ready> {
        const ABSENT: Fault = Fault::new(ErrorCode::ModelUnavailable, NO_MODEL);
        let engine = self.config.detector.as_ref().ok_or(ABSENT)?;
        let sandbox = &self.launcher.sandbox;
        let mut held = Vec::new();
        for file in engine
            .libraries
            .iter()
            .chain([&engine.runtime, &model.file])
        {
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
                    path: local(&model.file.path),
                    sha256: Sha256Hex(model.file.sha256.clone()),
                    scale: model.scale,
                    look: model.look,
                    side: model.side,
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
                model,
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
        (ask, from, size): (&EnhanceRequest, PixelSize, PixelSize),
        processor_only: bool,
        input: &str,
    ) -> Result<Reply> {
        let wanted = ask.model.as_ref().map_or(own_for(from, size).id, |m| &m.0);
        let same = |r: &Ready| r.model.id.0 == wanted && r.processor_only == processor_only;
        // L'ancien moteur s'arrête avant que le nouveau ne prenne la mémoire de la puce.
        let kept = enhancer.ready.take().filter(same);
        let ready = match kept {
            Some(ready) => ready,
            None => {
                const ABSENT: Fault = Fault::new(ErrorCode::ModelUnavailable, NO_MODEL);
                let model = self.model(ask, from, size).ok_or(ABSENT)?;
                self.prepare_model(model, processor_only)?
            }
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
        let Ready { live, model, .. } = ready;
        let used = model.used();
        let (live, reply) = live.ask(id, &command, &wait, &mut |phase, done, total| {
            moved.set(Instant::now());
            progress(phase, done, total);
        });
        enhancer.ready = live.map(|live| Ready {
            live,
            model,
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
                model: used,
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
        self.make_room(work_bytes(from, 3) + 2 * work_bytes(size, 4))?;
        let step = Operation::EnhanceHide(Box::new(HideParams {
            development: look.development.clone(),
            guarded,
        }));
        let inputs = look.inputs((store_name(base.id), base.sha256.clone()));
        let made = task.run_in(look.mode, self, step, inputs, Some(HIDDEN), pixels(from))?;
        let (hidden, input) = self.receive(task, HIDDEN, &made, from)?;

        // Réglage de l'utilisateur, pour tout l'ordinateur.
        let never = lock(&self.settings).resources.processor_only;
        let mut enhancer = lock(&self.enhancer);
        let mut lost = false;
        let reply = loop {
            let processor_only = ask.processor_only || enhancer.avoid_graphics || never;
            let reply = self.ask_model(
                &mut enhancer,
                task,
                (ask, from, size),
                processor_only,
                &input,
            );
            enhancer.used = Some(Instant::now());
            match reply {
                Ok(reply) => break Ok(reply),
                Err(e) if [Fault::CANCELLED, Fault::SPACE].contains(&e) => return Err(e),
                Err(e) => {
                    self.write_log("enhance", e.key);
                    enhancer.ready = None;
                    let _ = fs::remove_file(self.folders.job(task.job).join(LEARNT));
                    if e.code == ErrorCode::ModelUnavailable {
                        break Err(NO_MODEL);
                    }
                    if processor_only {
                        break Err(FAILED);
                    }
                    // Le moteur entier s'est arrêté : tout reprend sur le processeur.
                    (enhancer.avoid_graphics, lost) = (true, true);
                }
            }
        };
        drop(enhancer);
        drop(hidden);
        let _ = fs::remove_file(self.folders.job(task.job).join(HIDDEN));
        let reply = match reply {
            Ok(reply) => reply,
            Err(why) => return Ok(Err(why)),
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
            model: reply.model,
            chip: Some(reply.chip),
            fallback: lost.or(reply.fallback),
            service: None,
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
        let scale = |w, h| own_for(size(300, 200), size(w, h)).scale;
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
