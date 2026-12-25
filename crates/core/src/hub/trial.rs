//! Essai d'un modèle dans le moteur isolé, avant qu'il serve et chaque fois qu'on le demande.

use std::fs::File;
use std::path::Path;
use std::time::Duration;

use tp_platform::sandbox::Access;
use tp_protocol::ai_worker::*;
use tp_protocol::common::*;
use tp_protocol::hub::*;

use super::{Known, NO_ENGINE};
use crate::Inner;
use crate::fault::{Fault, Result};
use crate::finder::local;
use crate::link::Wait;

const LIMIT: Duration = Duration::from_secs(180);
/// Côté du carré d'essai d'un modèle qui accepte toutes les tailles.
const SIDE: u32 = 64;
/// Écart moyen accepté avec le carré donné, de 0 à 1 : un modèle honnête rend la même image.
const MAX_DRIFT: f64 = 0.1;

/// Un modèle qui a réussi.
pub struct Passed {
    pub scale: u32,
    pub elapsed_us: u64,
}

/// Ce que le cœur conclut des mesures du moteur. L'erreur est la raison de la mise à l'écart.
fn judge(known: &Known, side: u32, tried: &AiResult) -> std::result::Result<Passed, &'static str> {
    let AiResult::Tried {
        model,
        output,
        finite,
        repeatable,
        drift,
        elapsed_us,
        ..
    } = tried
    else {
        return Err("models.does_not_open");
    };
    match model {
        LoadState::Ready => {}
        LoadState::Missing | LoadState::Refused => return Err("models.damaged"),
        LoadState::Failed => return Err("models.does_not_open"),
    }
    let size = output.ok_or("models.shape_unknown")?;
    let scale = size.width / side;
    if size.width != size.height || scale * side != size.width {
        return Err("models.scale_unknown");
    }
    let wanted = &known.capabilities.scales;
    let expected = match known.source {
        ModelSource::Import => [1, 2, 3, 4, 8].contains(&scale),
        ModelSource::Catalog if wanted.is_empty() => scale == 1,
        ModelSource::Catalog => wanted == &[scale],
    };
    if !expected {
        return Err("models.scale_unknown");
    }
    if !finite || drift.is_none_or(|d| d > MAX_DRIFT) {
        return Err("models.strange_output");
    }
    if !repeatable {
        return Err("models.not_repeatable");
    }
    Ok(Passed {
        scale,
        elapsed_us: *elapsed_us,
    })
}

impl Inner {
    /// Essaie ce fichier, déjà vérifié et tenu ouvert. Une panne du moteur n'accuse pas le
    /// modèle : c'est alors une erreur, pas un refus.
    pub(super) fn try_model(
        &self,
        known: &Known,
        [folder, name]: [&Path; 2],
        held: File,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<std::result::Result<Passed, &'static str>> {
        let detector = self.config.detector.as_ref().ok_or(NO_ENGINE)?;
        let caps = &known.capabilities;
        // Un modèle à taille imposée n'accepte que la sienne.
        let side = if caps.tile_multiple == caps.max_tile {
            caps.max_tile
        } else {
            SIDE.next_multiple_of(caps.tile_multiple)
        };
        let _ = self
            .launcher
            .sandbox
            .grant(&folder.join(name), Access::RunFile);
        let live = detector.bare(self, vec![held]).map_err(|e| {
            self.write_log("models.engine", e.key);
            NO_ENGINE
        })?;
        let id = RequestId::random();
        let name = name.to_string_lossy().into_owned();
        let command = AiCommand::Try {
            jsonrpc: JsonRpc2,
            id,
            params: Box::new(TryParams {
                runtime: detector.runtime_file(),
                folder: local(folder),
                path: name.try_into().map_err(|_| Fault::ENGINE)?,
                sha256: Sha256Hex(known.sha256.clone()),
                side,
                threads: detector.threads(),
            }),
        };
        let wait = Wait {
            limit: LIMIT,
            cancelled,
        };
        let (_, reply) = live.ask(id, &command, &wait, &mut |_, _, _| {});
        let tried = match reply {
            Ok((tried, _)) => tried,
            Err(e) if e == Fault::CANCELLED => return Err(e),
            // Le moteur est tombé sur ce fichier, ou n'en finit pas : il ne servira pas.
            Err(e) if e.code == ErrorCode::Timeout => return Ok(Err("models.too_slow")),
            Err(_) => return Ok(Err("models.does_not_open")),
        };
        if let AiResult::Tried { runtime, .. } = &tried
            && *runtime != LoadState::Ready
        {
            return Err(NO_ENGINE);
        }
        Ok(judge(known, side, &tried))
    }

    /// Refait l'essai d'un modèle installé. Manqué, il est mis à l'écart ; réussi, il en sort.
    pub fn self_test_model(&self, model: &ModelRef) -> Result<ModelSelfTestResponse> {
        let lent = self.lend(model)?;
        let file = File::open(lent.folder.join(lent.name.as_str()))?;
        let place = [lent.folder.as_path(), Path::new(lent.name.as_str())];
        let tried = self.try_model(&lent.known, place, file, &|| self.stopping())?;
        drop(lent);
        let (reason, elapsed_us) = match tried {
            Ok(passed) => {
                self.back_in_service(model)?;
                (None, passed.elapsed_us)
            }
            Err(why) => {
                self.quarantine(model, why)?;
                (Some(super::key(why)), 0)
            }
        };
        let row = self.db(|db| super::shelf::row(db, model))?;
        Ok(ModelSelfTestResponse {
            passed: reason.is_none(),
            reason_key: reason,
            elapsed_us,
            model: self.shown(&row.ok_or(super::UNKNOWN)?),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn tried(size: Option<(u32, u32)>, finite: bool, repeatable: bool, drift: f64) -> AiResult {
        AiResult::Tried {
            runtime: LoadState::Ready,
            model: LoadState::Ready,
            output: size.map(|(width, height)| PixelSize { width, height }),
            finite,
            repeatable,
            drift: Some(drift),
            elapsed_us: 1,
        }
    }

    #[test]
    fn only_a_model_that_gives_the_picture_back_passes() {
        let mut known = Known::import("a.onnx", 1);
        let good = tried(Some((256, 256)), true, true, 0.02);
        assert_eq!(judge(&known, 64, &good).unwrap().scale, 4);
        for (bad, why) in [
            (tried(None, true, true, 0.0), "models.shape_unknown"),
            (
                tried(Some((256, 128)), true, true, 0.0),
                "models.scale_unknown",
            ),
            (
                tried(Some((100, 100)), true, true, 0.0),
                "models.scale_unknown",
            ),
            (
                tried(Some((320, 320)), true, true, 0.0),
                "models.scale_unknown",
            ),
            (
                tried(Some((64, 64)), false, true, 0.0),
                "models.strange_output",
            ),
            (
                tried(Some((64, 64)), true, true, 0.3),
                "models.strange_output",
            ),
            (
                tried(Some((64, 64)), true, false, 0.0),
                "models.not_repeatable",
            ),
        ] {
            assert_eq!(judge(&known, 64, &bad).err(), Some(why));
        }
        known.source = ModelSource::Catalog;
        assert_eq!(judge(&known, 64, &good).err(), Some("models.scale_unknown"));
        known.capabilities.scales = vec![4];
        assert!(judge(&known, 64, &good).is_ok());
    }
}
