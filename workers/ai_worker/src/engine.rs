//! Bibliothèque de calcul et modèles : contrôlés, chargés une seule fois, puis exécutés sur
//! le processeur.
//!
//! Rien n'est chargé sans avoir l'empreinte que le cœur demande. Un fichier absent, étranger
//! ou en panne n'arrête pas le moteur : les photos seront seulement incertaines.

use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::windows::fs::OpenOptionsExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;

use ort::environment::Environment;
use ort::logging::LogLevel;
use ort::session::Session;
use ort::session::builder::{AutoDevicePolicy, GraphOptimizationLevel};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use tp_image_core::raster::hex;
use tp_people::faces::{Abnormal, Tensor};
use tp_people::search::{Answer, Networks, outputs, responds};
use tp_protocol::ai_worker::{LoadParams, LoadState, ModelRole, ModelStatus};

/// Aucun de nos fichiers n'est aussi gros.
const MAX_FILE: u64 = 512 << 20;

struct Model {
    role: ModelRole,
    state: LoadState,
    /// Vide si le modèle n'est pas prêt.
    sessions: Vec<Session>,
}

/// Combien de fois un modèle est ouvert, et avec combien de fils. BlazeFace regarde des
/// centaines de petites fenêtres : chaque fil a la sienne. Les autres modèles sont assez
/// lourds pour occuper tous les fils à la fois.
fn shared(role: ModelRole, threads: u32) -> (u32, u32) {
    match role {
        ModelRole::FacesBlazeface => (threads, 1),
        _ => (1, threads),
    }
}

/// Ce que le moteur sait exécuter. Vide, il répond quand même : tout est alors incertain.
#[derive(Default)]
pub struct Engine {
    models: Vec<Model>,
}

/// Lit un fichier que personne ne peut modifier ni remplacer tant qu'il reste ouvert, et
/// compare son empreinte.
pub(crate) fn checked(path: &Path, sha256: &str) -> Result<(File, Vec<u8>), LoadState> {
    let read = || -> io::Result<(File, Vec<u8>)> {
        // 1 : les autres programmes peuvent seulement le lire.
        let file = OpenOptions::new().read(true).share_mode(1).open(path)?;
        let mut bytes = Vec::new();
        (&file).take(MAX_FILE + 1).read_to_end(&mut bytes)?;
        Ok((file, bytes))
    };
    let (file, bytes) = read().map_err(|_| LoadState::Missing)?;
    if hex(&Sha256::digest(&bytes)) == sha256 {
        Ok((file, bytes))
    } else {
        Err(LoadState::Refused)
    }
}

/// La bibliothèque de calcul peut paniquer : c'est alors une panne comme une autre.
pub(crate) fn calm<T>(work: impl FnOnce() -> Option<T>) -> Option<T> {
    catch_unwind(AssertUnwindSafe(work)).ok().flatten()
}

/// Ouvre la bibliothèque de calcul à cet endroit précis, jamais ailleurs.
pub(crate) fn open_runtime(path: &Path) -> Option<Environment> {
    // Ses messages peuvent contenir des chemins : ils ne vont nulle part.
    let silent = |_: LogLevel, _: &str, _: &str, _: &str, _: &str| {};
    calm(|| {
        let runtime = ort::init_from(path).ok()?;
        let runtime = runtime.with_name("tp-ai-engine").with_telemetry(false);
        runtime.with_logger(Arc::new(silent)).build().ok()
    })
}

pub(crate) fn open_model(runtime: &Environment, bytes: &[u8], threads: u32) -> Option<Session> {
    calm(|| {
        let builder = Session::builder(runtime).ok()?;
        // Le processeur seulement, et de quoi rendre toujours les mêmes valeurs.
        let builder = builder.with_auto_device(AutoDevicePolicy::PreferCPU).ok()?;
        let builder = builder.with_deterministic_compute(true).ok()?;
        let builder = builder.with_optimization_level(GraphOptimizationLevel::All);
        let builder = builder.ok()?.with_intra_threads(threads as usize).ok()?;
        let builder = builder.with_inter_threads(1).ok()?;
        // Les fenêtres n'ont pas toutes la même taille.
        let mut builder = builder.with_memory_pattern(false).ok()?;
        builder.commit_from_memory(bytes).ok()
    })
}

/// Une exécution. Les autres sorties du modèle ne sont pas même demandées.
fn answer(session: &mut Session, input: Tensor, wanted: &[&str]) -> Option<Vec<Tensor>> {
    let value = ort::value::Tensor::from_array((input.shape, input.values)).ok()?;
    let found = session.run(vec![(input.name, value)]).ok()?;
    let read = |name: &&str| {
        let (shape, values) = found.get(name)?.try_extract_tensor::<f32>().ok()?;
        let side = |n: &i64| usize::try_from(*n).ok();
        Some(Tensor {
            name: (*name).to_owned(),
            shape: shape.iter().map(side).collect::<Option<_>>()?,
            values: values.to_vec(),
        })
    };
    wanted.iter().map(read).collect()
}

impl Engine {
    /// Contrôle et charge la bibliothèque puis chaque modèle, et essaie ceux-ci une fois.
    /// Rend l'état de la bibliothèque ; celui des modèles se lit par [`Networks::models`].
    pub fn load(&mut self, p: &LoadParams) -> LoadState {
        // La préparation des images suit la même limite que les modèles.
        let threads = rayon::ThreadPoolBuilder::new().num_threads(p.threads as usize);
        let _ = threads.build_global();

        let path = Path::new(&p.runtime.path.0);
        let (state, runtime) = match checked(path, &p.runtime.sha256.0) {
            // Le fichier reste ouvert jusqu'à son chargement : c'est bien lui qui est chargé.
            Ok(held) => {
                let runtime = open_runtime(path);
                drop(held);
                (loaded(runtime.is_some()), runtime)
            }
            Err(state) => (state, None),
        };
        for model in &p.models {
            let path = Path::new(&p.folder.0).join(model.path.as_str());
            let role = model.role;
            let (state, sessions) = match checked(&path, &model.sha256.0) {
                Ok((_, bytes)) => {
                    let (copies, threads) = shared(role, p.threads);
                    let open = |_| open_model(runtime.as_ref()?, &bytes, threads);
                    let sessions: Option<Vec<Session>> = (0..copies).map(open).collect();
                    (loaded(sessions.is_some()), sessions.unwrap_or_default())
                }
                Err(state) => (state, Vec::new()),
            };
            self.models.push(Model {
                role,
                state,
                sessions,
            });
            if state == LoadState::Ready && !responds(role, self) {
                for model in self.models.iter_mut().filter(|m| m.role == role) {
                    (model.state, model.sessions) = (LoadState::Failed, Vec::new());
                }
            }
        }
        state
    }
}

pub(crate) fn loaded(done: bool) -> LoadState {
    if done {
        LoadState::Ready
    } else {
        LoadState::Failed
    }
}

impl Networks for Engine {
    fn models(&self) -> Vec<ModelStatus> {
        let status = |m: &Model| ModelStatus {
            role: m.role,
            state: m.state,
        };
        self.models.iter().map(status).collect()
    }

    fn run(&mut self, role: ModelRole, input: Tensor) -> Answer {
        let answer = self.run_all(role, vec![input]).pop();
        answer.unwrap_or(Err(Abnormal))
    }

    fn run_all(&mut self, role: ModelRole, inputs: Vec<Tensor>) -> Vec<Answer> {
        let ready = |m: &&mut Model| m.role == role && !m.sessions.is_empty();
        let Some(model) = self.models.iter_mut().find(ready) else {
            return vec![Err(Abnormal); inputs.len()];
        };
        // Des parts qui se suivent : les réponses gardent l'ordre des demandes.
        let each = inputs.len().div_ceil(model.sessions.len()).max(1);
        let mut inputs = inputs.into_iter();
        let part = |_: &Session| inputs.by_ref().take(each).collect::<Vec<Tensor>>();
        let parts: Vec<_> = model.sessions.iter().map(part).collect();
        let one = |(session, part): (&mut Session, Vec<Tensor>)| {
            let run = |input| calm(|| answer(session, input, outputs(role))).ok_or(Abnormal);
            part.into_iter().map(run).collect::<Vec<Answer>>()
        };
        let sessions = model.sessions.par_iter_mut().zip(parts);
        sessions.flat_map_iter(one).collect()
    }
}
