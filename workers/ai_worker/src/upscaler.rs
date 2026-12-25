//! Agrandissement par un modèle appris : sur la puce graphique la plus rapide, sinon sur le
//! processeur. Une image vient toute entière d'une seule puce, ou n'existe pas.
//!
//! DirectML demande une taille fixe, une exécution à la fois et aucune réutilisation de
//! mémoire prévue d'avance (documentation d'ONNX Runtime) : une seule tuile est en calcul.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use ort::environment::Environment;
use ort::memory::DeviceType;
use ort::session::Session;
use ort::session::builder::{AutoDevicePolicy, GraphOptimizationLevel};
use tp_enhance::hide::shape;
use tp_enhance::tiles::{Cut, Network, Stop, count, enlarge};
use tp_image_core::raster::{Info, Rows, Writer};
use tp_protocol::ai_worker::{Chip, ChipChoice, ChipKind, LoadState, PrepareParams};
use tp_protocol::common::{DisplayText, PixelSize};

use crate::engine::{calm, checked, loaded, open_runtime};
use crate::{Result, refused};

const DIRECTML: &str = "DmlExecutionProvider";
/// Côté d'une tuile, débord compris.
const GRAPHICS_SIDE: u32 = 512;
const PROCESSOR_SIDE: u32 = 256;
/// Écart admis entre une puce et le processeur sur la tuile d'essai, en valeurs perçues.
const AGREES: f32 = 0.02;
/// Une puce qui démarre met une à deux secondes ; au-delà, son pilote est bloqué.
const TRIAL: Duration = Duration::from_secs(15);
/// Une puce tant de fois plus rapide que le processeur suffit : aucune autre n'est essayée.
const ENOUGH: u32 = 8;
/// Le débord dépasse de peu ce que le modèle regarde.
const MORE: u32 = 2;

/// Un modèle ouvert sur une puce.
struct Opened {
    session: Session,
    input: String,
    output: String,
    scale: u32,
}

impl Opened {
    fn new(session: Session, scale: u32) -> Option<Self> {
        let [input] = session.inputs() else {
            return None;
        };
        let [output] = session.outputs() else {
            return None;
        };
        let (input, output) = (input.name().to_owned(), output.name().to_owned());
        Some(Self {
            session,
            input,
            output,
            scale,
        })
    }
}

impl Network for Opened {
    fn scale(&self) -> u32 {
        self.scale
    }

    fn run(&mut self, input: Vec<f32>, width: usize, height: usize) -> Option<Vec<f32>> {
        calm(|| {
            let shape = [1, 3, height, width];
            let value = ort::value::Tensor::from_array((shape, input)).ok()?;
            let found = self.session.run(vec![(self.input.as_str(), value)]).ok()?;
            let (shape, values) = found.get(&self.output)?.try_extract_tensor::<f32>().ok()?;
            let side = |n: usize| (n * self.scale as usize) as i64;
            (**shape == [1, 3, side(height), side(width)]).then(|| values.to_vec())
        })
    }
}

/// Une puce prête à calculer.
pub struct Device {
    pub network: Box<dyn Network>,
    pub chip: Chip,
    /// Côté de ses tuiles.
    pub side: u32,
}

/// Ce que devient une demande.
pub struct Made {
    pub sha256: String,
    pub chip: Chip,
    pub fallback: Option<&'static str>,
    pub tiles: u32,
}

/// Modèle d'agrandissement prêt, et ce qu'il faut pour se passer d'une puce graphique.
pub struct Upscaler {
    /// Par ordre de préférence. La dernière est le processeur.
    devices: Vec<Device>,
    margin: u32,
    fallback: Option<&'static str>,
}

/// Réglages communs. Le premier choix de puce est fait par `choose`.
fn session(
    runtime: &Environment,
    bytes: &[u8],
    threads: u32,
    graphics: Option<(ort::device::Device<'_>, u32)>,
) -> Option<Session> {
    calm(|| {
        let builder = Session::builder(runtime).ok()?;
        let builder = match graphics {
            Some((device, side)) => {
                let builder = builder.with_devices([device], None).ok()?;
                // Avec la fusion, le pilote Intel de cet ordinateur ne rend jamais la main ;
                // sans elle, rien de plus lent sur NVIDIA (ADR-19).
                let builder = builder.with_config_entry("ep.dml.disable_graph_fusion", "1");
                let builder = builder.ok()?;
                let side = i64::from(side);
                let builder = builder.with_dimension_override("height", side).ok()?;
                builder.with_dimension_override("width", side).ok()?
            }
            None => builder.with_auto_device(AutoDevicePolicy::PreferCPU).ok()?,
        };
        let builder = builder.with_deterministic_compute(true).ok()?;
        let builder = builder.with_optimization_level(GraphOptimizationLevel::All);
        let builder = builder.ok()?.with_intra_threads(threads as usize).ok()?;
        let builder = builder.with_inter_threads(1).ok()?;
        let builder = builder.with_parallel_execution(false).ok()?;
        let mut builder = builder.with_memory_pattern(false).ok()?;
        builder.commit_from_memory(bytes).ok()
    })
}

/// Tuile d'essai : dégradés, traits fins et un peu de bruit.
fn sample(side: usize) -> Vec<f32> {
    let one = |i: usize| {
        let (x, y, c) = (i % side, i / side % side, i / side / side);
        let wave = (x as f32 * 0.13 + c as f32).sin() * (y as f32 * 0.07).cos();
        let line = f32::from(u8::from((x + 2 * y).is_multiple_of(37)));
        let grain = (i.wrapping_mul(7919) % 101) as f32 / 101.0;
        (0.5 + 0.35 * wave + 0.1 * line + 0.02 * grain).clamp(0.0, 1.0)
    };
    (0..3 * side * side).map(one).collect()
}

fn worst(a: &[f32], b: &[f32]) -> f32 {
    let gaps = a.iter().zip(b).map(|(a, b)| (a - b).abs());
    // Une valeur impossible est le pire des écarts.
    gaps.fold(
        0.0,
        |m, g| if g.is_nan() { f32::INFINITY } else { m.max(g) },
    )
}

/// État de la bibliothèque, état du modèle, et le modèle s'il est prêt.
type Prepared = (LoadState, LoadState, Option<Upscaler>);

impl Upscaler {
    pub fn prepare(p: &PrepareParams) -> Prepared {
        let threads = rayon::ThreadPoolBuilder::new().num_threads(p.threads as usize);
        let _ = threads.build_global();
        let path = Path::new(&p.runtime.path.0);
        let runtime = match checked(path, &p.runtime.sha256.0) {
            // Le fichier reste ouvert jusqu'à son chargement : c'est bien lui qui est chargé.
            Ok(held) => {
                let runtime = open_runtime(path);
                drop(held);
                runtime
            }
            Err(state) => return (state, LoadState::Failed, None),
        };
        let Some(runtime) = runtime else {
            return (LoadState::Failed, LoadState::Failed, None);
        };
        // Un seul par programme, gardé jusqu'à la fin : un fil abandonné peut encore s'en servir.
        let runtime: &'static Environment = Box::leak(Box::new(runtime));
        let model = match checked(Path::new(&p.model.path.0), &p.model.sha256.0) {
            Ok((_, bytes)) => Self::open(runtime, &bytes.into(), p),
            Err(state) => return (LoadState::Ready, state, None),
        };
        (LoadState::Ready, loaded(model.is_some()), model)
    }

    fn open(runtime: &'static Environment, bytes: &Arc<[u8]>, p: &PrepareParams) -> Option<Self> {
        let scale = p.model.scale;
        let open = |device| Opened::new(session(runtime, bytes, p.threads, device)?, scale);
        let mut processor = open(None)?;
        let (graphics, fallback) = match p.chip {
            ChipChoice::Processor => (None, None),
            ChipChoice::Auto => fastest(runtime, bytes, p, &mut processor)?,
        };
        let processor = Device {
            network: Box::new(processor),
            chip: Chip {
                kind: ChipKind::Processor,
                maker: None,
            },
            side: p.model.side.unwrap_or(PROCESSOR_SIDE),
        };
        Some(Self {
            devices: graphics.into_iter().chain([processor]).collect(),
            margin: p.model.look + MORE,
            fallback,
        })
    }

    /// Prépare des puces déjà ouvertes, pour les essais.
    pub fn with(devices: Vec<Device>, margin: u32) -> Self {
        Self {
            devices,
            margin,
            fallback: None,
        }
    }

    /// Puce qui servira en premier.
    pub fn chip(&self) -> Option<Chip> {
        self.devices.first().map(|d| d.chip.clone())
    }

    pub fn fallback(&self) -> Option<&'static str> {
        self.fallback
    }

    /// Agrandit toute l'image. Si la puce graphique tombe en panne, tout est refait par le
    /// processeur : aucune image ne vient de deux puces.
    pub fn enlarge(
        &mut self,
        source: &mut dyn Rows,
        output: &Path,
        target: PixelSize,
        tick: &mut dyn FnMut(u32, u32) -> bool,
    ) -> Result<Made> {
        let from = source.info();
        let to = Info::new(target.width, target.height, 3, from.space)?;
        while let Some(device) = self.devices.first_mut() {
            let scale = device.network.scale();
            let cut = match device.chip.kind {
                ChipKind::Processor => Cut::new(from.width, scale, device.side, self.margin),
                // Son modèle est ouvert pour cette taille seulement.
                _ => Cut::square(device.side, self.margin),
            };
            let mut writer = Writer::create(output, shape(to)?)?;
            let done = enlarge(
                source,
                device.network.as_mut(),
                cut,
                (to.width, to.height),
                tick,
                &mut |rows| writer.write(rows),
            );
            match done {
                Ok(()) => {
                    return Ok(Made {
                        sha256: writer.finish()?,
                        chip: device.chip.clone(),
                        fallback: self.fallback,
                        tiles: count(from, cut),
                    });
                }
                Err(Stop::Work(e)) => {
                    drop(writer);
                    let _ = fs::remove_file(output);
                    return Err(e.into());
                }
                Err(Stop::Network) => {
                    drop(writer);
                    let _ = fs::remove_file(output);
                    self.devices.remove(0);
                    self.fallback = Some("enhance.chip_lost");
                }
            }
        }
        Err(refused("le modèle ne répond plus"))
    }
}

/// La puce graphique la plus rapide, ou la raison de s'en passer. `None` : le processeur
/// lui-même ne répond pas.
fn fastest(
    runtime: &'static Environment,
    bytes: &Arc<[u8]>,
    p: &PrepareParams,
    processor: &mut Opened,
) -> Option<(Option<Device>, Option<&'static str>)> {
    let tile = p.model.side.unwrap_or(GRAPHICS_SIDE);
    let side = tile as usize;
    let started = Instant::now();
    let expected: Arc<[f32]> = processor.run(sample(side), side, side)?.into();
    let slow = started.elapsed();
    let mut best: Option<(Duration, Device)> = None;
    let mut found = false;
    for (rank, device) in graphics(runtime).enumerate() {
        found = true;
        let maker = device.hardware_device().vendor().ok();
        let maker = maker.filter(|m| !m.is_empty() && m.len() <= 64);
        let maker = maker.map(|m| DisplayText(m.to_owned()));
        let Some((took, opened)) = attempt(runtime, (rank, tile), bytes, p, &expected) else {
            continue;
        };
        if best.as_ref().is_none_or(|b| took < b.0) {
            let device = Device {
                network: Box::new(opened),
                chip: Chip {
                    kind: ChipKind::Graphics,
                    maker,
                },
                side: tile,
            };
            best = Some((took, device));
        }
        if took * ENOUGH < slow {
            break;
        }
    }
    let reason = match (&best, found) {
        (Some(_), _) => None,
        (None, true) => Some("enhance.chip_refused"),
        (None, false) => Some("enhance.no_chip"),
    };
    Some((best.map(|b| b.1), reason))
}

/// Ouvre le modèle sur cette puce et l'essaie, sans l'attendre plus que [`TRIAL`] : un pilote
/// peut rester bloqué, et rien ne sait l'interrompre. Son fil est alors abandonné ; il finira
/// avec le programme.
fn attempt(
    runtime: &'static Environment,
    (rank, side): (usize, u32),
    bytes: &Arc<[u8]>,
    p: &PrepareParams,
    expected: &Arc<[f32]>,
) -> Option<(Duration, Opened)> {
    let (send, receive) = channel();
    let (bytes, expected) = (Arc::clone(bytes), Arc::clone(expected));
    let (threads, scale) = (p.threads, p.model.scale);
    let work = move || {
        let device = graphics(runtime).nth(rank)?;
        let mut opened = Opened::new(
            session(runtime, &bytes, threads, Some((device, side)))?,
            scale,
        )?;
        let took = trial(&mut opened, side as usize, &expected)?;
        Some((took, opened))
    };
    let named = thread::Builder::new().name("tp-chip".into());
    let started = named.spawn(move || {
        let _ = send.send(work());
    });
    started.ok()?;
    receive.recv_timeout(TRIAL).ok().flatten()
}

/// Puces graphiques que DirectML sait utiliser.
fn graphics(runtime: &Environment) -> impl Iterator<Item = ort::device::Device<'_>> {
    runtime.devices().filter(|d| {
        d.ep().is_ok_and(|ep| ep == DIRECTML) && d.hardware_device().ty() == DeviceType::GPU
    })
}

/// Durée d'une tuile une fois la puce lancée. `None` : elle est en panne, ou ne rend pas la
/// même image que le processeur.
fn trial(opened: &mut Opened, side: usize, expected: &[f32]) -> Option<Duration> {
    let first = opened.run(sample(side), side, side)?;
    if first.len() != expected.len() || worst(&first, expected) > AGREES {
        return None;
    }
    let started = Instant::now();
    opened.run(sample(side), side, side)?;
    Some(started.elapsed())
}
