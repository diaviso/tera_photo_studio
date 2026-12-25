//! Recherche des personnes (docs 05 et 06) : un second moteur isolé regarde chaque photo une
//! fois, en arrière-plan, sur cet ordinateur.
//!
//! Le cœur ne croit pas ce moteur : il refait sa décision et contrôle son masque avant de les
//! garder. Une panne, un fichier absent ou un doute laissent toute la photo protégée.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};
use tp_image_core::raster::hex;
use tp_image_core::shield::Shield;
use tp_people::coverage::Evidence;
use tp_people::found::Found;
use tp_people::search::fingerprint;
use tp_platform::sandbox::Access;
use tp_protocol::ai_worker::*;
use tp_protocol::commands::{CoverageSearchRequest, CoverageSearchResponse, JobKind};
use tp_protocol::common::*;
use tp_protocol::events::JobPhase;
use tp_protocol::worker::*;

use crate::db::{Word, list, word};
use crate::fault::{Fault, Result};
use crate::jobs::{Job, OVER, Outcome, insert, reject};
use crate::link::{Answers, Live, Said, Shipped, Start, Wait};
use crate::people::People;
use crate::size::{MAX_PIXELS, pixels};
use crate::store::Task;
use crate::{Inner, lock};

/// Plus grand côté de la photo regardée.
const EDGE: u32 = 4096;
/// Marge autour des têtes, en part de leur taille.
const MARGIN: f64 = MIN_MARGIN;
const LOAD_LIMIT: Duration = Duration::from_secs(30);
/// Bien au-delà de ce qu'une photo demande, même sur un ordinateur lent.
const PHOTO_LIMIT: Duration = Duration::from_secs(180);
const MEMORY: u64 = 4 << 30;
/// Plus grand masque accepté du moteur.
const MAX_MASK: u64 = 2 << 20;
/// La photothèque se met à jour à ce rythme pendant une longue recherche.
const TELL_EVERY: Duration = Duration::from_secs(1);

/// Un fichier livré est absent ou modifié : chercher de nouveau ne servirait à rien.
const DAMAGED: Fault = Fault::new(ErrorCode::ModelUnavailable, "errors.finder_damaged");

const IN: &str = "in.bin";
const SEEN: &str = "seen.tpr";
const MASK: &str = "people.mask";

/// Moteur d'analyse livré avec l'application.
#[derive(Clone, Debug)]
pub struct Detector {
    pub program: Shipped,
    /// Bibliothèque de calcul.
    pub runtime: Shipped,
    /// Bibliothèques de Microsoft dont elle a besoin, à côté du programme.
    pub libraries: Vec<Shipped>,
    /// Dossier des modèles.
    pub folder: PathBuf,
    /// Rôle et nom de fichier de chaque modèle.
    pub models: Vec<(ModelRole, String)>,
}

/// Le moteur d'analyse, lancé au premier besoin et relancé après une panne.
#[derive(Default)]
pub struct Finder {
    live: Option<Live<AiMessage>>,
}

impl Answers for AiMessage {
    type Result = AiResult;

    fn read(self) -> Said<AiResult> {
        match self {
            Self::Success(s) => Said::Done(s.id, s.result),
            Self::Failure(f) => Said::Failed(f.id, f.error.data),
            Self::Notification(WorkerNotification::Progress { params, .. }) => {
                Said::Progress(params)
            }
            Self::Notification(WorkerNotification::Heartbeat { .. }) => Said::Alive,
        }
    }

    fn hello(result: AiResult) -> Option<(Sha256Hex, Slug)> {
        match result {
            AiResult::Hello {
                build_hash,
                runtime_id,
                ..
            } => Some((build_hash, runtime_id)),
            _ => None,
        }
    }

    fn passed(result: &AiResult) -> bool {
        matches!(result, AiResult::SelfTest { passed: true, .. })
    }
}

/// Modèles livrés avec l'application, sous leur nom d'origine.
pub fn shipped_models() -> Vec<(ModelRole, String)> {
    let all = [
        (ModelRole::FacesBlazeface, "blaze_face_full_range.onnx"),
        (ModelRole::Persons, "object_detection_yolox_2022nov.onnx"),
        (ModelRole::HeadParts, "selfie_multiclass_256x256.onnx"),
    ];
    all.map(|(role, name)| (role, name.into())).into()
}

pub fn local(path: &Path) -> LocalPath {
    let text = path.to_string_lossy();
    LocalPath(text.trim_start_matches(r"\\?\").replace('/', r"\"))
}

impl Detector {
    pub fn runtime_file(&self) -> RuntimeFile {
        RuntimeFile {
            path: local(&self.runtime.path),
            sha256: Sha256Hex(self.runtime.sha256.clone()),
        }
    }

    /// Fils de calcul : un travail de fond ne prend pas tout l'ordinateur.
    pub fn threads(&self) -> u32 {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get() as u32);
        (threads / 2).clamp(1, 6)
    }

    /// Lance le moteur sans rien y charger. Il pourra lire la bibliothèque de calcul et `held`.
    pub(crate) fn bare(&self, inner: &Inner, mut held: Vec<File>) -> Result<Live<AiMessage>> {
        let sandbox = &inner.launcher.sandbox;
        for file in self.libraries.iter().chain([&self.runtime]) {
            held.push(file.hold().ok_or(DAMAGED)?);
            let _ = sandbox.grant(&file.path, Access::RunFile);
        }
        Live::start(Start {
            program: &self.program,
            arguments: &[],
            held,
            sandbox,
            folder: &inner.folders.work,
            max_memory: MEMORY,
            quiet: true,
        })
    }

    fn load(&self) -> Result<LoadParams> {
        let models = self.models.iter().map(|(role, name)| {
            Ok(ModelFile {
                role: *role,
                path: name.clone().try_into().map_err(|_| DAMAGED)?,
                sha256: Sha256Hex(fingerprint(*role).into()),
            })
        });
        Ok(LoadParams {
            runtime: self.runtime_file(),
            folder: local(&self.folder),
            models: models.collect::<Result<_>>()?,
            threads: self.threads(),
        })
    }

    /// Tous les modèles demandés ont répondu, et eux seuls.
    fn all_ready(&self, states: &[ModelStatus]) -> bool {
        states.len() == self.models.len()
            && self.models.iter().all(|(role, ..)| {
                let ready = |s: &ModelStatus| s.role == *role && s.state == LoadState::Ready;
                states.iter().any(ready)
            })
    }

    /// Un moteur qui ne démarre pas arrête toute la recherche : aucune photo n'est en cause.
    fn start(&self, inner: &Inner) -> Result<Live<AiMessage>> {
        self.open(inner).map_err(|e| {
            inner.write_log("people.start", e.key);
            DAMAGED
        })
    }

    fn open(&self, inner: &Inner) -> Result<Live<AiMessage>> {
        let sandbox = &inner.launcher.sandbox;
        let models = self.models.iter().map(|(role, name)| Shipped {
            path: self.folder.join(name),
            sha256: fingerprint(*role).into(),
        });
        let mut held = Vec::new();
        for file in models {
            held.push(file.hold().ok_or(DAMAGED)?);
            let _ = sandbox.grant(&file.path, Access::RunFile);
        }
        let mut live = self.bare(inner, held)?;
        let id = RequestId::random();
        let load = AiCommand::Load {
            jsonrpc: JsonRpc2,
            id,
            params: Box::new(self.load()?),
        };
        match live.short(id, &load, LOAD_LIMIT)? {
            Some(AiResult::Loaded {
                runtime: LoadState::Ready,
                models,
            }) if self.all_ready(&models) => Ok(live),
            Some(AiResult::Loaded { runtime, models }) => {
                // Le journal dit quel fichier est en cause ; rien d'une photo n'y passe.
                let states = models.iter().map(|m| format!("{:?} {:?}", m.role, m.state));
                let states: Vec<_> = states.collect();
                let what = format!("moteur {runtime:?}, {}", states.join(", "));
                inner.write_log("people.load", &what);
                Err(DAMAGED)
            }
            _ => Err(Fault::ENGINE),
        }
    }
}

impl Finder {
    /// Arrête le moteur et rend sa mémoire. Il repartira au prochain besoin.
    pub fn stop(&mut self) {
        self.live = None;
    }

    fn run(
        &mut self,
        inner: &Inner,
        detector: &Detector,
        params: AiRunParams,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<AiResult> {
        let live = match self.live.take() {
            Some(live) => live,
            None => detector.start(inner)?,
        };
        let id = RequestId::random();
        let command = AiCommand::Run {
            jsonrpc: JsonRpc2,
            id,
            params: Box::new(params),
        };
        let wait = Wait {
            limit: PHOTO_LIMIT,
            cancelled,
        };
        let (live, reply) = live.ask(id, &command, &wait, &mut |_, _, _| {});
        self.live = live;
        Ok(reply?.0)
    }
}

fn zones(found: &[FoundZone]) -> Result<Vec<Found>> {
    let read = |z: &FoundZone| Found::new(z.x, z.y, z.width, z.height, z.score);
    let read = found.iter().map(|z| read(z).ok_or(Fault::ENGINE));
    read.collect()
}

impl Inner {
    /// Regarde une photo. Rien n'en est encore gardé.
    fn find_people(
        &self,
        task: &mut Task<'_>,
        finder: &mut Finder,
        detector: &Detector,
        asset: AssetId,
    ) -> Result<People> {
        let folder = self.folders.job(task.job);
        for name in [IN, SEEN, MASK] {
            let _ = fs::remove_file(folder.join(name));
        }
        let size = self.asset_size(asset)?.0;
        let source = vec![(task.path(IN), self.copy_source(task, asset, IN)?)];
        let step = Operation::ImageReduce(ReduceParams {
            max_pixels: MAX_PIXELS,
            long_edge: EDGE,
        });
        let made = task.run(self, step, source, Some(SEEN), pixels(size))?;
        let WorkerResult::File { size: seen, .. } = made else {
            return Err(Fault::ENGINE);
        };
        let (reader, sha256) = self.receive(task, SEEN, &made, seen)?;
        drop(reader);
        let path = |name: &str| crate::engine::relative(task.path(name));
        let params = AiRunParams {
            protocol_version: ProtocolV1,
            job_id: task.job,
            step: AiOperation::PeopleDetect(PeopleParams { margin: MARGIN }),
            input: WorkerInput {
                path: path(SEEN)?,
                sha256: Sha256Hex(sha256),
            },
            output: path(MASK)?,
            budget: Budget {
                max_ram_bytes: MEMORY,
                timeout_ms: PHOTO_LIMIT.as_millis() as u32,
            },
        };
        let AiResult::People {
            state,
            faces,
            persons,
            models,
            mask,
            ..
        } = finder.run(self, detector, params, task.cancelled)?
        else {
            return Err(Fault::ENGINE);
        };

        let mut bytes = Vec::new();
        let file = File::open(folder.join(MASK))?;
        file.take(MAX_MASK + 1).read_to_end(&mut bytes)?;
        if hex(&Sha256::digest(&bytes)) != mask.sha256.0 {
            return Err(Fault::ENGINE);
        }
        let asked = |s: &ModelStatus| detector.models.iter().any(|m| m.0 == s.role);
        if models.len() != detector.models.len() || !models.iter().all(asked) {
            return Err(Fault::ENGINE);
        }
        let (faces, persons) = (zones(&faces)?, zones(&persons)?);
        let evidence = Evidence {
            size: (seen.width, seen.height),
            faces: &faces,
            persons: &persons,
            models: &models,
        };
        let shield = Shield::decode(&bytes)?;
        let checked = tp_people::check(&evidence, MARGIN, state, shield);
        let (verdict, shield) = checked.map_err(|_| Fault::ENGINE)?;
        Ok(People {
            state: verdict.state,
            reasons: verdict.reasons,
            detector: Slug(tp_people::VERSION.into()),
            mask: (!shield.is_empty()).then_some(shield),
        })
    }

    /// Photo à regarder maintenant, et nombre de celles qui restent. La photo ouverte à
    /// l'écran passe devant les autres.
    fn next_to_search(&self, tried: &[AssetId]) -> Result<Option<(AssetId, u32)>> {
        const LEFT: &str = "FROM assets a LEFT JOIN people p ON p.asset_id = a.id
            WHERE a.removed_at IS NULL AND a.source = 'available'
            AND coalesce(p.detector, '') <> ?1
            AND a.id NOT IN (SELECT value FROM json_each(?2))";
        let wanted = lock(&self.wanted).map(|a| word(&a));
        self.db(|db| {
            let args = (tp_people::VERSION, list(tried));
            let count = format!("SELECT count(*) {LEFT}");
            let left: u32 = db.query_row(&count, (args.0, &args.1), |r| r.get(0))?;
            let sql = format!("SELECT a.id {LEFT} ORDER BY a.id = ?3 DESC, a.seq DESC LIMIT 1");
            let next = db.query_row(&sql, (args.0, &args.1, wanted), |r| {
                Ok(r.get::<_, Word<_>>(0)?.0)
            });
            Ok(next.optional()?.map(|asset| (asset, left)))
        })
    }

    /// Prévoit une recherche s'il reste des photos à regarder et si rien n'est déjà prévu.
    pub fn seek_people(&self) -> Result<()> {
        // Levé d'abord : une recherche qui se termine à cet instant le verra.
        self.people_due.store(true, Ordering::SeqCst);
        if self.config.detector.is_none() {
            return Ok(());
        }
        let planned = self.planned_search()?;
        if planned.is_none() && self.next_to_search(&[])?.is_some() {
            self.db(|db| insert(db, JobKind::People, None, None, "{}"))?;
            self.wake();
        }
        Ok(())
    }

    fn planned_search(&self) -> Result<Option<JobId>> {
        let sql = format!(
            "SELECT id FROM jobs WHERE kind = 'people' AND state NOT IN {OVER} ORDER BY seq LIMIT 1"
        );
        self.db(|db| {
            let row = db.query_row(&sql, [], |r| Ok(r.get::<_, Word<_>>(0)?.0));
            Ok(row.optional()?)
        })
    }

    /// Une recherche vient de se terminer : d'autres photos sont peut-être arrivées depuis son
    /// dernier regard.
    pub fn search_again(&self) {
        if self.people_due.load(Ordering::SeqCst)
            && let Err(e) = self.seek_people()
        {
            self.write_log("people", e.key);
        }
    }

    /// Demande de l'utilisateur : regarder de nouveau ces photos, ou toutes celles qui ne
    /// l'ont pas été.
    pub fn search_people(&self, r: &CoverageSearchRequest) -> Result<CoverageSearchResponse> {
        if self.config.detector.is_none() {
            return Err(DAMAGED);
        }
        self.db(|db| {
            crate::library::known(db, &r.asset_ids)?;
            let sql = "UPDATE people SET detector = ''
                       WHERE asset_id IN (SELECT value FROM json_each(?1))";
            db.execute(sql, [list(&r.asset_ids)])?;
            Ok(())
        })?;
        if let Some(first) = r.asset_ids.first() {
            *lock(&self.wanted) = Some(*first);
        }
        self.seek_people()?;
        Ok(CoverageSearchResponse {
            job_id: self.planned_search()?,
        })
    }

    /// Regarde toutes les photos qui ne l'ont pas encore été. Rien à reprendre après une
    /// coupure : le catalogue dit lesquelles restent.
    pub fn search_all(
        &self,
        task: &mut Task<'_>,
        finder: &mut Finder,
        job: &Job,
    ) -> Result<Outcome> {
        let detector = self.config.detector.as_ref().ok_or(DAMAGED)?;
        let (mut report, start) = self.saved_report(job.id)?;
        let (mut done, mut told) = (start as u32, Instant::now());
        // Une photo introuvable n'est pas demandée deux fois.
        let mut tried = Vec::new();
        loop {
            task.check()?;
            self.people_due.store(false, Ordering::SeqCst);
            let Some((asset, left)) = self.next_to_search(&tried)? else {
                break;
            };
            tried.push(asset);
            (task.progress)(JobPhase::Process, done, done + left);
            let cancelled = task.cancelled;
            let mut look = || {
                let mut photo = Task {
                    engine: &mut *task.engine,
                    job: task.job,
                    cancelled,
                    progress: &mut |_, _, _| {},
                };
                self.find_people(&mut photo, finder, detector, asset)
            };
            let found = match look() {
                // Le moteur a pu tomber sur une autre photo : un second essai suffit.
                Err(e) if e.transient() => look(),
                other => other,
            };
            let refused = match found {
                Ok(people) => self.store_people(asset, &people).err(),
                Err(e) => Some(e),
            };
            match refused {
                None => report.succeeded += 1,
                Some(e) if [Fault::CANCELLED, Fault::SPACE, DAMAGED].contains(&e) => {
                    return Err(e);
                }
                Some(e) => {
                    self.write_log("people.photo", e.key);
                    let gone = e.key.starts_with("errors.source");
                    let sql = "SELECT name FROM assets WHERE id = ?1";
                    let name: Result<String> =
                        self.db(|db| Ok(db.query_row(sql, [word(&asset)], |r| r.get(0))?));
                    // Effacée du catalogue entre-temps : rien à signaler.
                    if let Ok(name) = name {
                        reject(
                            &mut report,
                            &name,
                            if gone { "files.missing" } else { e.key },
                        );
                        if !gone {
                            self.store_people(asset, &People::unseen())?;
                        }
                    }
                }
            }
            done += 1;
            self.save_report(job.id, &report, done as usize)?;
            let shown = *lock(&self.wanted) == Some(asset);
            if shown || told.elapsed() > TELL_EVERY {
                told = Instant::now();
                self.touch();
            }
        }
        (task.progress)(JobPhase::Process, done, done);
        self.touch();
        Ok(Outcome::default())
    }
}
