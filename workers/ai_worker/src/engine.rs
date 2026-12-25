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
use sha2::{Digest, Sha256};
use tp_image_core::raster::hex;
use tp_people::faces::{Abnormal, Tensor};
use tp_people::search::{Networks, outputs, responds};
use tp_protocol::ai_worker::{LoadParams, LoadState, ModelRole, ModelStatus};

/// Aucun de nos fichiers n'est aussi gros.
const MAX_FILE: u64 = 512 << 20;

struct Model {
    role: ModelRole,
    state: LoadState,
    session: Option<Session>,
}

/// Ce que le moteur sait exécuter. Vide, il répond quand même : tout est alors incertain.
#[derive(Default)]
pub struct Engine {
    models: Vec<Model>,
}

/// Lit un fichier que personne ne peut modifier ni remplacer tant qu'il reste ouvert, et
/// compare son empreinte.
fn checked(path: &Path, sha256: &str) -> Result<(File, Vec<u8>), LoadState> {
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
fn calm<T>(work: impl FnOnce() -> Option<T>) -> Option<T> {
    catch_unwind(AssertUnwindSafe(work)).ok().flatten()
}

/// Ouvre la bibliothèque de calcul à cet endroit précis, jamais ailleurs.
fn open_runtime(path: &Path) -> Option<Environment> {
    // Ses messages peuvent contenir des chemins : ils ne vont nulle part.
    let silent = |_: LogLevel, _: &str, _: &str, _: &str, _: &str| {};
    calm(|| {
        let runtime = ort::init_from(path).ok()?;
        let runtime = runtime.with_name("tp-ai-engine").with_telemetry(false);
        runtime.with_logger(Arc::new(silent)).build().ok()
    })
}

fn open_model(runtime: &Environment, bytes: &[u8], threads: u32) -> Option<Session> {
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
            let (state, session) = match checked(&path, &model.sha256.0) {
                Ok((_, bytes)) => {
                    let open = |r: &Environment| open_model(r, &bytes, p.threads);
                    let session = runtime.as_ref().and_then(open);
                    (loaded(session.is_some()), session)
                }
                Err(state) => (state, None),
            };
            let role = model.role;
            self.models.push(Model {
                role,
                state,
                session,
            });
            if state == LoadState::Ready && !responds(role, self) {
                for model in self.models.iter_mut().filter(|m| m.role == role) {
                    (model.state, model.session) = (LoadState::Failed, None);
                }
            }
        }
        state
    }
}

fn loaded(done: bool) -> LoadState {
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

    fn run(&mut self, role: ModelRole, input: Tensor) -> Result<Vec<Tensor>, Abnormal> {
        let model = self.models.iter_mut().find(|m| m.role == role);
        let session = model.and_then(|m| m.session.as_mut()).ok_or(Abnormal)?;
        calm(|| answer(session, input, outputs(role))).ok_or(Abnormal)
    }
}
