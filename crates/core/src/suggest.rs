//! Assistant : des règles simples sur des mesures, chacune avec sa raison (doc 09).
//!
//! Il propose et n'applique rien. Il ne touche pas à ce que l'utilisateur a déjà réglé, et il
//! se tait quand une mesure manque.

use rusqlite::{Connection, OptionalExtension};
use tp_image_core::color::decode;
use tp_image_core::white::neutral;
use tp_protocol::adjustments::{Adjustments, ExposureEv, Kelvin, Percent};
use tp_protocol::common::*;
use tp_protocol::identity::PolicyAction;
use tp_protocol::suggest::*;

use crate::Inner;
use crate::analyze::BLURRY;
use crate::db::word;
use crate::fault::{Fault, Result};

/// Lumière moyenne en dessous de laquelle une photo paraît sombre, et celle visée.
const DARK: f64 = 0.34;
const AIM: f64 = 0.42;
/// Lumière moyenne au-dessus de laquelle une photo paraît trop claire.
const PALE: f64 = 0.68;
/// Part d'image bouchée à partir de laquelle cela se voit.
const BURNT: f64 = 0.02;
const BLOCKED: f64 = 0.05;
/// Étendue de lumière d'une photo terne.
const FLAT: f64 = 0.6;
/// Bruit qui se voit à l'écran.
const NOISY: f64 = 0.012;
/// Netteté sous laquelle un léger renfort aide.
const SOFT: f64 = 0.45;
/// Une correction de couleur plus faible ne se verrait pas.
const TINTED: f64 = 8.0;
const SMALL: u32 = 2000;

/// Mesures gardées dans le catalogue.
pub struct Measured {
    pub brightness: f64,
    pub black: f64,
    pub white: f64,
    low: f64,
    high: f64,
    pub sharpness: Option<f64>,
    pub noise: Option<f64>,
    /// Rouge et bleu de la lumière, en part de son vert.
    light: Option<(f64, f64)>,
}

pub fn measured(db: &Connection, asset: AssetId) -> Result<Option<Measured>> {
    let sql = "SELECT brightness, black, white, low, high, sharpness, noise, light_red, light_blue
               FROM diagnostics WHERE asset_id = ?1 AND low IS NOT NULL";
    let row = db.query_row(sql, [word(&asset)], |r| {
        let (red, blue): (Option<f64>, Option<f64>) = (r.get(7)?, r.get(8)?);
        Ok(Measured {
            brightness: r.get(0)?,
            black: r.get(1)?,
            white: r.get(2)?,
            low: r.get(3)?,
            high: r.get(4)?,
            sharpness: r.get(5)?,
            noise: r.get(6)?,
            light: red.zip(blue),
        })
    });
    Ok(row.optional()?)
}

fn round(v: f64, step: f64) -> f64 {
    let n = 1.0 / step;
    (v * n).round() / n
}

fn percent(v: f64) -> Option<Percent> {
    Some(Percent(v.round()))
}

/// Indices de lumination entre deux lumières perçues.
pub fn stops(from: f64, to: f64) -> f64 {
    let light = |v: f64| f64::from(decode(v as f32)).max(1e-4);
    (light(to) / light(from)).log2()
}

/// Ce que ces mesures suggèrent, du plus visible au moins visible.
fn rules(m: &Measured, shot_kelvin: Option<f64>, size: PixelSize) -> Vec<Suggestion> {
    let mut out = Vec::new();
    let mut say = |kind, certainty, change: &dyn Fn(&mut Adjustments)| {
        let mut adjustments = Adjustments::default();
        change(&mut adjustments);
        out.push(Suggestion {
            kind,
            certainty,
            adjustments: Box::new(adjustments),
        });
    };
    use Certainty::{Estimated, Measured};
    use SuggestionKind::*;

    let mut shadows = m.black >= BLOCKED;
    if m.brightness < DARK {
        // Des zones déjà claires : c'est un contre-jour ou une nuit, pas une photo ratée.
        let room = stops(m.high, 0.95) + 0.2;
        let ev = (stops(m.brightness, AIM) * 0.6).min(room).min(1.0);
        if ev >= 0.15 {
            say(Dark, Measured, &|a| {
                a.exposure_ev = Some(ExposureEv(round(ev, 0.05)))
            });
        } else {
            shadows = true;
        }
    }
    if m.brightness > PALE && m.white >= BURNT {
        let ev = stops(m.brightness, PALE - 0.06).max(-0.6);
        say(Pale, Measured, &|a| {
            a.exposure_ev = Some(ExposureEv(round(ev, 0.05)))
        });
    }
    if m.white >= BURNT {
        let by = -(12.0 + m.white * 120.0).min(35.0);
        say(Burnt, Measured, &|a| a.highlights = percent(by));
    }
    if shadows {
        let by = (10.0 + m.black * 100.0).min(25.0);
        say(Blocked, Measured, &|a| a.shadows = percent(by));
    }
    if m.high - m.low < FLAT {
        let by = ((FLAT - (m.high - m.low)) * 60.0 + 5.0).min(20.0);
        say(Flat, Measured, &|a| a.contrast = percent(by));
    }
    if let Some((red, blue)) = m.light {
        let found = neutral([red as f32 * 0.4, 0.4, blue as f32 * 0.4], shot_kelvin);
        // La moitié du chemin : une ambiance chaude ou froide fait partie de la photo.
        if let Some(n) = found {
            let tint = n.tint / 2.0;
            let shift = n.shift.map(|s| s / 2.0);
            let kelvin = n.kelvin.zip(shot_kelvin);
            let kelvin = kelvin.map(|(k, shot)| 2.0 / (1.0 / k + 1.0 / shot));
            let far = shift.is_some_and(|s| s.abs() >= TINTED)
                || kelvin
                    .zip(shot_kelvin)
                    .is_some_and(|(k, shot)| (1e6 / k - 1e6 / shot).abs() >= TINTED);
            if far || tint.abs() >= TINTED {
                say(Tinted, Estimated, &|a| {
                    a.temperature_kelvin = kelvin.map(|k| Kelvin(round(k, 10.0)));
                    a.temperature_shift = shift.and_then(percent);
                    a.tint = percent(tint);
                });
            }
        }
    }
    if let Some(noise) = m.noise.filter(|n| *n >= NOISY) {
        let luma = round((noise * 10.0).clamp(0.1, 0.35), 0.01);
        say(Noisy, Measured, &|a| {
            a.denoise_luma = Some(Unit(luma));
            a.denoise_chroma = Some(Unit(round(luma + 0.1, 0.01)));
        });
    }
    match m.sharpness {
        // Aucun réglage ne rend un détail absent : on prévient, c'est tout.
        Some(s) if s < BLURRY => say(Blurry, Estimated, &|_| {}),
        // Renforcer la netteté d'une photo bruitée renforcerait le bruit.
        Some(s) if s < SOFT && m.noise.is_none_or(|n| n < NOISY) => {
            say(Soft, Estimated, &|a| a.sharpen_amount = Some(Unit(0.15)));
        }
        _ => {}
    }
    if size.width.max(size.height) < SMALL {
        say(Small, Measured, &|_| {});
    }
    out
}

/// Vrai si l'utilisateur a déjà choisi un de ces réglages.
fn already(now: &Adjustments, wanted: &Adjustments) -> Result<bool> {
    let (now, wanted) = (serde_json::to_value(now)?, serde_json::to_value(wanted)?);
    let names = wanted.as_object().into_iter().flatten();
    Ok(names.into_iter().any(|(name, _)| now.get(name).is_some()))
}

impl Inner {
    fn suggested(
        &self,
        db: &Connection,
        asset: AssetId,
        now: &Adjustments,
    ) -> Result<Option<Vec<Suggestion>>> {
        let Some(found) = measured(db, asset)? else {
            return Ok(None);
        };
        let limits = self.rules(db, asset)?;
        let mut kept = Vec::new();
        for mut s in rules(&found, limits.shot_kelvin, limits.size) {
            if already(now, &s.adjustments)? {
                continue;
            }
            // Seulement ce que la protection laissera faire, à la valeur qu'elle laissera.
            if *s.adjustments != Adjustments::default() {
                let checked = limits.check(&s.adjustments)?;
                if checked.decision.action == PolicyAction::Deny
                    || checked.adjustments == Adjustments::default()
                {
                    continue;
                }
                *s.adjustments = checked.adjustments;
            }
            kept.push(s);
        }
        Ok(Some(kept))
    }

    pub fn suggest(&self, r: &RecipeSuggestRequest) -> Result<RecipeSuggestResponse> {
        let found = self.db(|db| self.suggested(db, r.asset_id, &r.adjustments))?;
        Ok(RecipeSuggestResponse {
            measured: found.is_some(),
            items: found.unwrap_or_default(),
        })
    }

    /// Retouche complétée par toutes les suggestions. Sans mesure, rien ne change.
    pub fn improved(
        &self,
        db: &Connection,
        asset: AssetId,
        now: &Adjustments,
    ) -> Result<Adjustments> {
        let mut out = serde_json::to_value(now)?;
        for s in self.suggested(db, asset, now)?.unwrap_or_default() {
            let part = serde_json::to_value(&s.adjustments)?;
            let (Some(all), Some(part)) = (out.as_object_mut(), part.as_object()) else {
                return Err(Fault::invalid("errors.invalid_request"));
            };
            all.extend(part.clone());
        }
        Ok(serde_json::from_value(out)?)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    const GOOD: Measured = Measured {
        brightness: 0.48,
        black: 0.002,
        white: 0.001,
        low: 0.04,
        high: 0.92,
        sharpness: Some(0.6),
        noise: Some(0.003),
        light: Some((1.02, 0.98)),
    };
    const LARGE: PixelSize = PixelSize {
        width: 6000,
        height: 4000,
    };

    fn seen(m: &Measured, shot: Option<f64>) -> Vec<Suggestion> {
        rules(m, shot, LARGE)
    }

    fn kinds(m: &Measured) -> Vec<SuggestionKind> {
        seen(m, None).iter().map(|s| s.kind).collect()
    }

    #[test]
    fn a_good_photo_needs_nothing() {
        assert_eq!(kinds(&GOOD), vec![]);
        let small = PixelSize {
            width: 800,
            height: 1200,
        };
        let only = rules(&GOOD, None, small);
        assert_eq!(only[0].kind, SuggestionKind::Small);
        assert_eq!(*only[0].adjustments, Adjustments::default());
    }

    #[test]
    fn a_dark_photo_is_lightened_only_if_there_is_room() {
        let dull = Measured {
            brightness: 0.2,
            high: 0.6,
            ..GOOD
        };
        let ev = seen(&dull, None)[0].adjustments.exposure_ev.unwrap().0;
        assert!((0.5..=1.0).contains(&ev), "{ev}");
        // Une nuit avec des lampes : l'exposition ne bouge pas, les ombres s'ouvrent.
        let night = Measured {
            brightness: 0.2,
            high: 0.99,
            ..GOOD
        };
        assert_eq!(kinds(&night), vec![SuggestionKind::Blocked]);
    }

    #[test]
    fn a_warm_light_is_cooled_halfway() {
        let lamp = Measured {
            light: Some((1.35, 0.6)),
            ..GOOD
        };
        let jpeg = &seen(&lamp, None)[0];
        assert_eq!(jpeg.certainty, Certainty::Estimated);
        let shift = jpeg.adjustments.temperature_shift.unwrap().0;
        assert!((-50.0..=-8.0).contains(&shift), "{shift}");
        let raw = &seen(&lamp, Some(5200.0))[0];
        let kelvin = raw.adjustments.temperature_kelvin.unwrap().0;
        assert!((2500.0..5000.0).contains(&kelvin), "{kelvin}");
        assert!(raw.adjustments.temperature_shift.is_none());
    }

    #[test]
    fn a_blurry_photo_is_only_told_so() {
        let blurry = Measured {
            sharpness: Some(0.1),
            noise: Some(0.03),
            ..GOOD
        };
        let all = seen(&blurry, None);
        assert_eq!(all[0].kind, SuggestionKind::Noisy);
        assert_eq!(all[1].kind, SuggestionKind::Blurry);
        assert_eq!(*all[1].adjustments, Adjustments::default());
    }

    #[test]
    fn what_is_already_set_is_left_alone() {
        let set = Adjustments {
            shadows: percent(3.0),
            ..Adjustments::default()
        };
        let wanted = |a| Adjustments {
            shadows: percent(a),
            ..Adjustments::default()
        };
        assert!(already(&set, &wanted(10.0)).unwrap());
        assert!(!already(&set, &Adjustments::default()).unwrap());
    }
}
