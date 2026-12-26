//! Dialogue avec le cœur : une ligne JSON par message (doc 11).

use std::collections::HashSet;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use tp_protocol::common::*;
use tp_protocol::events::JobPhase;
use tp_protocol::proof::Proof;
use tp_protocol::worker::*;
use tp_protocol::{MAX_MESSAGE_BYTES, decode};

use crate::ops::{self, Extras, Named, Produced, Viewer};
use crate::{Result, damaged};

const PROGRESS_EVERY: Duration = Duration::from_millis(100);

type Cancelled = Arc<Mutex<HashSet<RequestId>>>;

struct Service<W> {
    out: W,
    cancelled: Cancelled,
    viewer: Viewer,
}

/// Répond aux demandes jusqu'à `shutdown` ou la fermeture du tube.
pub fn serve(input: impl Read + Send + 'static, output: impl Write) -> io::Result<()> {
    let cancelled = Cancelled::default();
    let (send, receive) = mpsc::channel();
    let flags = Arc::clone(&cancelled);
    // Un fil lit sans cesse : une annulation arrive pendant un calcul.
    thread::spawn(move || {
        let mut input = BufReader::new(input);
        loop {
            let mut line = Vec::new();
            let mut limited = (&mut input).take(MAX_MESSAGE_BYTES as u64 + 2);
            match limited.read_until(b'\n', &mut line) {
                Ok(n) if n > 0 && line.ends_with(b"\n") => {}
                _ => return,
            }
            let Ok(text) = str::from_utf8(&line) else {
                return;
            };
            match decode::<WorkerCommand>(text.trim_end()) {
                Ok(WorkerCommand::Cancel { params, .. }) => {
                    let mut set = flags.lock().unwrap_or_else(PoisonError::into_inner);
                    set.insert(params.request_id);
                }
                // Un cœur qui parle mal n'est pas le nôtre.
                Err(_) => return,
                Ok(command) => {
                    if send.send(command).is_err() {
                        return;
                    }
                }
            }
        }
    });
    let mut service = Service {
        out: output,
        cancelled,
        viewer: Viewer::default(),
    };
    for command in receive {
        match command {
            WorkerCommand::Hello { id, .. } => {
                let result = hello();
                service.answer(id, result, &[])?;
            }
            WorkerCommand::SelfTest { id, .. } => {
                let failed: Vec<Slug> = ops::self_test()
                    .into_iter()
                    .map(|s| Slug(s.into()))
                    .collect();
                let result = WorkerResult::SelfTest {
                    passed: failed.is_empty(),
                    failed_checks: failed,
                };
                service.answer(id, Ok(result), &[])?;
            }
            WorkerCommand::Run { id, params, .. } => {
                let mut pixels = Vec::new();
                let result = service.run(id, &params, &mut pixels);
                service.answer(id, result, &pixels)?;
            }
            WorkerCommand::Cancel { .. } => {}
            WorkerCommand::Shutdown { .. } => return Ok(()),
        }
    }
    Ok(())
}

fn hello() -> Result<WorkerResult> {
    Ok(WorkerResult::Hello {
        protocol_version: ProtocolV1,
        build_hash: Sha256Hex(ops::hash(&std::env::current_exe()?)?),
        runtime_id: Slug("image-core-7".into()),
        operations: vec![
            OperationName::ImageProbe,
            OperationName::ImageDecode,
            OperationName::ImageThumbnail,
            OperationName::ImageReduce,
            OperationName::DevelopThumbnail,
            OperationName::ClassicResample,
            OperationName::EnhanceHide,
            OperationName::EnhanceBlend,
            OperationName::PreviewRender,
            OperationName::ImageSample,
            OperationName::ImageEncode,
            OperationName::ImageProfile,
        ],
    })
}

fn named(input: &WorkerInput) -> Named<'_> {
    (input.sha256.0.as_str(), Path::new(input.path.as_str()))
}

/// Fichiers d'une recette, dans l'ordre du contrat. Aucun ne manque, aucun n'est en trop.
/// `guarded` : le masque est demandé même si la recette vaut partout.
fn extras<'a>(
    d: &Development,
    guarded: bool,
    inputs: &'a [WorkerInput],
) -> Result<Extras<Named<'a>>> {
    let mut rest = inputs.iter().skip(1).map(named);
    let mut next = |wanted: bool| match wanted {
        true => rest.next().map(Some).ok_or(damaged("entrée absente")),
        false => Ok(None),
    };
    let found = Extras {
        lut: next(d.adjustments.lut.is_some())?,
        mask: next(guarded || d.people.is_some())?,
    };
    if rest.next().is_some() {
        return Err(damaged("entrée en trop"));
    }
    Ok(found)
}

fn paths<'a>(
    d: &Development,
    guarded: bool,
    inputs: &'a [WorkerInput],
) -> Result<Extras<&'a Path>> {
    let found = extras(d, guarded, inputs)?;
    Ok(Extras {
        lut: found.lut.map(|n| n.1),
        mask: found.mask.map(|n| n.1),
    })
}

impl<W: Write> Service<W> {
    fn send(&mut self, message: &WorkerMessage, pixels: &[u8]) -> io::Result<()> {
        let mut line = serde_json::to_vec(message)?;
        line.push(b'\n');
        self.out.write_all(&line)?;
        self.out.write_all(pixels)?;
        self.out.flush()
    }

    fn answer(
        &mut self,
        id: RequestId,
        result: Result<WorkerResult>,
        pixels: &[u8],
    ) -> io::Result<()> {
        let jsonrpc = JsonRpc2;
        let message = match result {
            Ok(result) => WorkerMessage::Success(WorkerSuccess {
                jsonrpc,
                id,
                result,
            }),
            Err(e) => WorkerMessage::Failure(WorkerFailure {
                jsonrpc,
                id,
                error: WorkerError {
                    code: -32_000,
                    message: DisplayText(e.message.into()),
                    data: WorkerErrorData {
                        code: e.code,
                        retryable: matches!(e.code, ErrorCode::OutOfSpace | ErrorCode::Internal),
                        reason: e.reason.map(|r| MessageKey(r.into())),
                    },
                },
            }),
        };
        let mut set = self
            .cancelled
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        set.remove(&id);
        drop(set);
        let ok = matches!(message, WorkerMessage::Success(_));
        self.send(&message, if ok { pixels } else { &[] })
    }

    fn run(&mut self, id: RequestId, p: &RunParams, pixels: &mut Vec<u8>) -> Result<WorkerResult> {
        let started = Instant::now();
        let phase = match p.step {
            Operation::ImageProbe(_)
            | Operation::ImageProfile(_)
            | Operation::ImageDecode(_)
            | Operation::ImageThumbnail(_)
            | Operation::ImageReduce(_) => JobPhase::Decode,
            Operation::EnhanceBlend(_) => JobPhase::Compose,
            Operation::ClassicResample(_)
            | Operation::EnhanceHide(_)
            | Operation::DevelopThumbnail(_)
            | Operation::PreviewRender(_)
            | Operation::ImageSample(_) => JobPhase::Process,
            Operation::ImageEncode(_) => JobPhase::Encode,
        };
        let cancelled = Arc::clone(&self.cancelled);
        let deadline = started + Duration::from_millis(p.budget.timeout_ms.into());
        let mut last = started;
        let out = &mut self.out;
        let mut tick = |done: u32, total: u32| {
            if last.elapsed() >= PROGRESS_EVERY {
                last = Instant::now();
                let message = WorkerMessage::Notification(WorkerNotification::Progress {
                    jsonrpc: JsonRpc2,
                    params: WorkerProgress {
                        request_id: id,
                        phase,
                        done,
                        total: total.max(1),
                    },
                });
                let line = serde_json::to_string(&message).unwrap_or_default();
                if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
                    return false;
                }
            }
            let set = cancelled.lock().unwrap_or_else(PoisonError::into_inner);
            !set.contains(&id) && Instant::now() < deadline
        };
        // Les chemins sont relatifs au dossier de travail, contrôlés par leur type.
        let input = Path::new(
            p.inputs
                .first()
                .ok_or(damaged("aucune entrée"))?
                .path
                .as_str(),
        );
        let second = p.inputs.get(1).map(|i| Path::new(i.path.as_str()));
        let output = p.output.as_ref().map(|o| Path::new(o.as_str()));
        // Vérifié ici : après un échec, le nettoyage n'efface que notre propre fichier.
        if output.is_some_and(Path::exists) {
            return Err(damaged("la sortie existe déjà"));
        }
        let metrics = || WorkerMetrics {
            wall_us: started.elapsed().as_micros() as u64,
            peak_ram_bytes: None,
        };
        let (mut measured, mut dosed) = (None, None);
        let produced = match (&p.step, output) {
            (Operation::ImageProbe(_), _) => {
                return Ok(WorkerResult::Probe {
                    info: ops::probe(input)?,
                    metrics: metrics(),
                });
            }
            (Operation::ImageProfile(_), _) => {
                let name = ops::profile(input)?;
                return Ok(WorkerResult::Profile {
                    name: name.map(DisplayText),
                    metrics: metrics(),
                });
            }
            (Operation::PreviewRender(v), _) => {
                let image = p.inputs.first().map(named);
                let image = image.ok_or(damaged("aucune entrée"))?;
                // Le profil d'un appareil vient en dernier.
                let named_one = |p: &Proof| matches!(p.color, OutputColor::Custom { .. });
                let (profile, rest) = match p.inputs.split_last() {
                    Some((last, rest)) if v.proof.as_ref().is_some_and(named_one) => {
                        (Some(named(last)), rest)
                    }
                    _ => (None, p.inputs.as_slice()),
                };
                let extras = extras(&v.development, false, rest)?;
                let viewer = &mut self.viewer;
                *pixels = viewer.render(image, extras, profile, v, &mut tick)?;
                return Ok(WorkerResult::PreviewFrame {
                    generation: v.generation,
                    size: v.viewport.output,
                    format: PixelFormat::Rgba8Srgb,
                    payload_bytes: pixels.len() as u32,
                    metrics: metrics(),
                });
            }
            (Operation::ImageSample(s), _) => {
                let name = p.inputs.first().ok_or(damaged("aucune entrée"))?;
                let image = (name.sha256.0.as_str(), input);
                let spot = self.viewer.sample(image, s, &mut tick)?;
                return Ok(WorkerResult::Sample {
                    colour: spot.colour.map(f64::from),
                    burnt: Unit(spot.burnt.into()),
                    covered: Unit(spot.covered.into()),
                    metrics: metrics(),
                });
            }
            (_, None) => return Err(damaged("sortie absente")),
            (Operation::ImageDecode(d), Some(o)) => {
                let r = ops::decode(input, o, d.max_pixels, d.keep_encoded, &mut tick);
                ops::cleaned(o, r)?
            }
            (Operation::ImageThumbnail(t), Some(o)) => {
                let (r, m) = ops::cleaned(o, ops::thumbnail(input, o, *t, &mut tick))?;
                measured = Some(m);
                r
            }
            (Operation::ImageReduce(r), Some(o)) => {
                ops::cleaned(o, ops::reduce(input, o, *r, &mut tick))?
            }
            (Operation::ClassicResample(r), Some(o)) => {
                let extras = paths(&r.development, false, &p.inputs)?;
                ops::cleaned(o, ops::resample(input, extras, o, r, &mut tick))?
            }
            (Operation::EnhanceHide(h), Some(o)) => {
                let extras = paths(&h.development, h.guarded, &p.inputs)?;
                ops::cleaned(o, ops::hide_people(input, extras, o, h, &mut tick))?
            }
            (Operation::EnhanceBlend(b), Some(o)) => {
                let (learnt, rest) = p.inputs.split_last().ok_or(damaged("aucune entrée"))?;
                let extras = paths(&b.development, b.guarded, rest)?;
                let learnt = Path::new(learnt.path.as_str());
                let made = ops::blend(input, extras, learnt, o, b, &mut tick);
                let (r, dose) = ops::cleaned(o, made)?;
                dosed = Some(dose);
                r
            }
            (Operation::DevelopThumbnail(t), Some(o)) => {
                let extras = paths(&t.development, false, &p.inputs)?;
                ops::cleaned(o, ops::develop_thumbnail(input, extras, o, t, &mut tick))?
            }
            (Operation::ImageEncode(e), Some(o)) => {
                ops::cleaned(o, ops::encode(input, second, o, &e.rendition, &mut tick))?
            }
        };
        let Produced {
            sha256,
            size,
            warnings,
        } = produced;
        if p.expected.is_some_and(|e| e != size) {
            return Err(damaged("taille inattendue"));
        }
        let path = p.output.clone().ok_or(damaged("sortie absente"))?;
        let sha256 = Sha256Hex(sha256);
        if let Some(dose) = dosed {
            return Ok(WorkerResult::Blended {
                path,
                sha256,
                size,
                dose,
                metrics: metrics(),
            });
        }
        let warning_keys = warnings.into_iter().map(|w| MessageKey(w.into())).collect();
        Ok(match measured {
            Some(measured) => WorkerResult::Thumbnail {
                path,
                sha256,
                size,
                measured,
                metrics: metrics(),
                warning_keys,
            },
            None => WorkerResult::File {
                path,
                sha256,
                size,
                metrics: metrics(),
                warning_keys,
            },
        })
    }
}
