//! Bornes des réglages (doc 19). Le cœur les applique à toute recette, d'où qu'elle
//! vienne ; l'interface ne fait que les montrer.
//!
//! Une recette est vue comme une liste de chemins et de nombres, tirée du contrat :
//! un réglage ajouté demain et oublié ici est refusé par les essais, pas ignoré.

use std::collections::BTreeMap;

use serde_json::{Map, Value};
use tp_image_core::geometry::Geometry;
use tp_image_core::tone::curve;
use tp_protocol::adjustments::{Adjustments, Curve, CurvePoint};
use tp_protocol::common::{CoverageState, IdentityMode, MessageKey, PixelSize};
use tp_protocol::recipe::{RecipeChange, RecipeLimit, RecipeLimits};

use crate::fault::{Fault, Result};

/// Écart permis à une courbe, sur une échelle de 0 à 1.
const CURVE: f64 = 0.15;
/// Étirement permis à la perspective.
const STRETCH: f64 = 0.03;
/// Écart de lumière permis, en kelvins.
const KELVIN: f64 = 1500.0;
/// Taille d'une recette enregistrée.
pub const MAX_RECIPE: usize = 256 << 10;

const CURVES: [&str; 4] = ["curve_luma", "curve_red", "curve_green", "curve_blue"];

/// Bornes du mode Strict tant qu'une personne peut être sur la photo.
/// Deux zéros : réglage interdit, parce qu'il crée ou efface de la matière.
const STRICT: &[(&str, f64, f64)] = &[
    ("exposure_ev", -2.0, 2.0),
    ("auto_exposure_max_ev", 0.0, 2.0),
    // 1500 K autour de la lumière du jour, sur l'échelle de ce réglage.
    ("temperature_shift", -32.0, 51.0),
    ("tint", -30.0, 30.0),
    ("contrast", -40.0, 40.0),
    ("highlights", -60.0, 60.0),
    ("shadows", -60.0, 60.0),
    ("whites", -60.0, 60.0),
    ("blacks", -60.0, 60.0),
    ("saturation", -25.0, 25.0),
    ("vibrance", -25.0, 25.0),
    ("hsl.hue", -10.0, 10.0),
    ("hsl.saturation", -25.0, 25.0),
    ("hsl.luminance", -25.0, 25.0),
    ("split_tone.shadows.saturation", 0.0, 15.0),
    ("split_tone.highlights.saturation", 0.0, 15.0),
    ("denoise_luma", 0.0, 0.35),
    ("denoise_chroma", 0.0, 0.60),
    ("deblock", 0.0, 0.30),
    ("sharpen_amount", 0.0, 0.0),
    ("deblur", 0.0, 0.0),
    ("local_contrast", 0.0, 0.0),
    ("dehaze", 0.0, 0.0),
    ("grain.amount", 0.0, 0.0),
    ("masks", 0.0, 0.0),
];

/// Ce que l'on sait de la photo au moment d'appliquer la politique.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    pub coverage: CoverageState,
    /// L'utilisateur a confirmé qu'il n'y a personne.
    pub nobody: bool,
    pub shot_kelvin: Option<f64>,
    /// Taille de la photo redressée.
    pub size: PixelSize,
}

/// Recette telle qu'elle peut être appliquée.
pub struct Checked {
    pub adjustments: Adjustments,
    pub changes: Vec<RecipeChange>,
    pub geometry: Geometry,
}

pub fn key(path: &str) -> MessageKey {
    MessageKey(format!("recipe.{path}"))
}

/// Chemin de la borne : les huit couleurs du mélangeur partagent la leur.
fn family(path: &str) -> String {
    let parts: Vec<&str> = path.split('.').collect();
    match parts[..] {
        ["hsl", _, channel] => format!("hsl.{channel}"),
        _ => path.to_owned(),
    }
}

fn object(a: &Adjustments) -> Result<Map<String, Value>> {
    match serde_json::to_value(a)? {
        Value::Object(o) => Ok(o),
        _ => Err(Fault::invalid("errors.invalid_request")),
    }
}

/// Applique `f` à chaque nombre, avec son chemin. Les listes de points n'en ont pas.
fn numbers(at: &str, value: &mut Value, f: &mut dyn FnMut(&str, f64) -> f64) {
    match value {
        Value::Object(fields) => {
            for (name, v) in fields {
                let path = if at.is_empty() {
                    name.clone()
                } else {
                    format!("{at}.{name}")
                };
                numbers(&path, v, f);
            }
        }
        Value::Number(n) => {
            let (from, integer) = (n.as_f64().unwrap_or(0.0), n.is_u64());
            let to = f(at, from);
            if to != from && !integer {
                *value = to.into();
            }
        }
        _ => {}
    }
}

/// Retire ce qui ne change rien : la recette d'une photo remise à zéro est vide.
fn tidy(o: &mut Map<String, Value>) {
    let zero = |v: &Value| v.as_f64() == Some(0.0);
    let inner_zero = |v: &Value, name: &str| v.get(name).is_some_and(zero);
    o.retain(|name, v| match name.as_str() {
        "temperature_kelvin" | "sharpen_radius_px" | "sharpen_threshold" => true,
        "hsl" => {
            if let Some(bands) = v.as_object_mut() {
                for band in bands.values_mut() {
                    if let Some(b) = band.as_object_mut() {
                        b.retain(|_, v| !zero(v));
                    }
                }
                bands.retain(|_, b| b.as_object().is_some_and(|b| !b.is_empty()));
                return !bands.is_empty();
            }
            true
        }
        "split_tone" => {
            let quiet = |part: &str| v.get(part).is_some_and(|p| inner_zero(p, "saturation"));
            !(quiet("shadows") && quiet("highlights"))
        }
        "grain" => !inner_zero(v, "amount"),
        "perspective" => !(inner_zero(v, "vertical") && inner_zero(v, "horizontal")),
        "crop" => {
            let n = |name: &str| v.get(name).and_then(Value::as_f64).unwrap_or(0.0);
            !(n("x") == 0.0 && n("y") == 0.0 && n("width") >= 1.0 && n("height") >= 1.0)
        }
        _ => !zero(v) && *v != Value::Bool(false),
    });
    if !o.contains_key("sharpen_amount") {
        o.remove("sharpen_radius_px");
        o.remove("sharpen_threshold");
    }
    for name in CURVES {
        let straight = |v: &Value| {
            let points = v.as_array().map(Vec::as_slice).unwrap_or_default();
            let on_line = points.iter().all(|p| p.get(0) == p.get(1));
            let whole = points.first().and_then(|p| p.get(0)).is_some_and(zero)
                && points.last().and_then(|p| p.get(0)).and_then(Value::as_f64) == Some(1.0);
            on_line && whole
        };
        if o.get(name).is_some_and(straight) {
            o.remove(name);
        }
    }
}

/// Plus grand écart d'une courbe à la droite neutre.
fn bend(c: &Curve) -> f64 {
    let gap = |i: u32| {
        let x = f64::from(i) / 256.0;
        (curve(c, x) - x).abs()
    };
    (0..=256).map(gap).fold(0.0, f64::max)
}

/// Rapproche la courbe de la droite neutre. `None` : elle n'y arrive pas.
fn eased(c: &Curve) -> Option<Curve> {
    let toward = |k: f64| {
        let point = |p: &CurvePoint| CurvePoint([p.0[0], p.0[0] + (p.0[1] - p.0[0]) * k]);
        Curve(c.0.iter().map(point).collect())
    };
    let (mut low, mut high) = (0.0, 1.0);
    if bend(&toward(0.0)) > CURVE {
        return None;
    }
    for _ in 0..30 {
        let k = (low + high) / 2.0;
        if bend(&toward(k)) > CURVE {
            high = k;
        } else {
            low = k;
        }
    }
    Some(toward(low))
}

impl Rules {
    fn full(&self) -> bool {
        self.nobody && self.coverage == CoverageState::Confirmed
    }

    fn bounds(&self) -> BTreeMap<&'static str, (f64, f64)> {
        let mut all = BTreeMap::new();
        if self.full() {
            return all;
        }
        all.extend(STRICT.iter().map(|(p, low, high)| (*p, (*low, *high))));
        if let Some(k) = self.shot_kelvin {
            let around = ((k - KELVIN).max(2000.0), (k + KELVIN).min(15_000.0));
            all.insert("temperature_kelvin", around);
        }
        all
    }

    /// Bornes à montrer, dans l'ordre alphabétique.
    pub fn limits(&self) -> RecipeLimits {
        let mut limits: Vec<RecipeLimit> = Vec::new();
        for (path, (min, max)) in self.bounds() {
            limits.push(RecipeLimit {
                key: key(path),
                min,
                max,
            });
        }
        if !self.full() {
            for (path, max) in [("curve", CURVE), ("perspective", STRETCH)] {
                limits.push(RecipeLimit {
                    key: key(path),
                    min: 0.0,
                    max,
                });
            }
        }
        RecipeLimits {
            identity_mode: IdentityMode::Strict,
            coverage: self.coverage,
            nobody: self.nobody,
            limits,
        }
    }

    /// Ramène la recette à ce qui est permis et rend la liste de ce qui a changé.
    pub fn check(&self, asked: &Adjustments) -> Result<Checked> {
        let mut changes: Vec<RecipeChange> = Vec::new();
        let mut note = |path: &str, asked: f64, kept: f64| {
            if changes.len() < 64 {
                changes.push(RecipeChange {
                    key: key(path),
                    asked,
                    kept,
                });
            }
        };
        let mut fields = object(asked)?;
        // Réglage du RAW sans lumière connue, ou sur une photo déjà développée : sans effet.
        if self.shot_kelvin.is_none() {
            fields.remove("temperature_kelvin");
        } else {
            fields.remove("temperature_shift");
        }
        let bounds = self.bounds();
        let ev = fields.get("exposure_ev").and_then(Value::as_f64);
        let mut value = Value::Object(fields);
        numbers("", &mut value, &mut |path, v| {
            let Some(&(low, mut high)) = bounds.get(family(path).as_str()) else {
                return v;
            };
            if path == "auto_exposure_max_ev" {
                // Les deux expositions s'ajoutent : ensemble, elles restent dans la borne.
                high -= ev.unwrap_or(0.0).abs().min(high);
            }
            let kept = v.clamp(low, high);
            if kept != v {
                note(path, v, kept);
            }
            kept
        });
        let Value::Object(mut fields) = value else {
            return Err(Fault::invalid("errors.invalid_request"));
        };
        if bounds.contains_key("masks")
            && let Some(Value::Array(masks)) = fields.remove("masks")
        {
            note("masks", masks.len() as f64, 0.0);
        }
        tidy(&mut fields);
        let mut a: Adjustments = serde_json::from_value(Value::Object(fields))?;
        if !self.full() {
            let curves = [
                &mut a.curve_luma,
                &mut a.curve_red,
                &mut a.curve_green,
                &mut a.curve_blue,
            ];
            for (name, slot) in CURVES.iter().zip(curves) {
                let Some(gap) = slot.as_ref().map(bend).filter(|g| *g > CURVE + 1e-6) else {
                    continue;
                };
                *slot = slot.as_ref().and_then(eased);
                note(name, gap, slot.as_ref().map_or(0.0, bend));
            }
            self.straighten(&mut a, &mut note);
        }
        let geometry = Geometry::fitted(&a, self.size.width, self.size.height);
        if a.crop.is_some() {
            let [x, y, width, height] = geometry.crop();
            a.crop = serde_json::from_value(serde_json::json!({
                "x": x, "y": y, "width": width, "height": height }))?;
        }
        let mut fields = object(&a)?;
        tidy(&mut fields);
        let adjustments = serde_json::from_value(Value::Object(fields))?;
        Ok(Checked {
            adjustments,
            changes,
            geometry,
        })
    }

    /// Limite l'étirement dû à la perspective.
    fn straighten(&self, a: &mut Adjustments, note: &mut dyn FnMut(&str, f64, f64)) {
        let Some(asked) = a.perspective else { return };
        let mut stretch = |k: f64| {
            let mut p = asked;
            (p.vertical, p.horizontal) = (asked.vertical * k, asked.horizontal * k);
            a.perspective = Some(p);
            Geometry::fitted(a, self.size.width, self.size.height).stretch()
        };
        let found = stretch(1.0);
        if found <= STRETCH {
            return;
        }
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..24 {
            let k = (low + high) / 2.0;
            if stretch(k) > STRETCH {
                high = k;
            } else {
                low = k;
            }
        }
        let kept = stretch(low);
        note("perspective", found, kept);
    }

    /// Vrai si la recette respecte déjà toutes les bornes.
    pub fn allows(&self, a: &Adjustments) -> Result<bool> {
        Ok(self.check(a)?.changes.is_empty())
    }
}

/// Recette qui ne garde que le cadrage : la photo « avant ».
pub fn framing(a: &Adjustments) -> Adjustments {
    Adjustments {
        crop: a.crop,
        rotation_deg: a.rotation_deg,
        flip_horizontal: a.flip_horizontal,
        perspective: a.perspective,
        ..Adjustments::default()
    }
}

/// Réglages d'une recette, pour montrer ce qu'une étape a changé. Sans nombre : `None`.
pub fn settings(a: &Adjustments) -> Result<BTreeMap<String, (Option<f64>, String)>> {
    let mut out = BTreeMap::new();
    for (name, mut value) in object(a)? {
        let whole = matches!(name.as_str(), "crop" | "grain" | "lut" | "monochrome")
            || !(value.is_object() || value.is_number());
        if whole {
            let amount = value.get("amount").and_then(Value::as_f64);
            out.insert(name, (amount, value.to_string()));
            continue;
        }
        numbers(&name, &mut value, &mut |path, v| {
            out.insert(path.to_owned(), (Some(v), v.to_string()));
            v
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rules(nobody: bool) -> Rules {
        Rules {
            coverage: if nobody {
                CoverageState::Confirmed
            } else {
                CoverageState::Uncertain
            },
            nobody,
            shot_kelvin: None,
            size: PixelSize {
                width: 600,
                height: 400,
            },
        }
    }

    fn of(v: Value) -> Adjustments {
        serde_json::from_value(v).unwrap()
    }

    /// Réglages permis en entier, même avec une personne (doc 19).
    const FREE: &[&str] = &[
        "crop",
        "rotation_deg",
        "flip_horizontal",
        "vignette",
        "monochrome",
        "lut",
        "hot_pixels",
        "chromatic_aberration",
    ];

    #[test]
    fn every_setting_has_a_rule() {
        let schema = serde_json::to_value(schemars::schema_for!(Adjustments)).unwrap();
        let limits = rules(false).limits().limits;
        for name in schema["properties"].as_object().unwrap().keys() {
            let begins = |k: &str| k.trim_start_matches("recipe.").split('.').next() == Some(name);
            let known = FREE.contains(&name.as_str())
                || limits.iter().any(|l| begins(&l.key.0))
                || name.starts_with("curve_")
                // Bornée quand la lumière de la photo est connue, sans effet sinon.
                || name == "temperature_kelvin"
                // Sans la quantité, ils ne font rien.
                || name == "sharpen_radius_px"
                || name == "sharpen_threshold";
            assert!(known, "{name} n'a pas de règle");
        }
    }

    #[test]
    fn each_bound_is_accepted_and_passing_it_is_brought_back() {
        for (path, low, high) in STRICT.iter().filter(|r| r.0 != "masks") {
            let build = |v: f64| {
                let v = match *path {
                    "hsl.hue" => json!({"hsl": {"red": {"hue": v}}}),
                    "hsl.saturation" => json!({"hsl": {"blue": {"saturation": v}}}),
                    "hsl.luminance" => json!({"hsl": {"green": {"luminance": v}}}),
                    "split_tone.shadows.saturation" => json!({"split_tone": {
                        "shadows": {"hue": 30.0, "saturation": v},
                        "highlights": {"hue": 200.0, "saturation": 5.0}, "balance": 0.0}}),
                    "split_tone.highlights.saturation" => json!({"split_tone": {
                        "shadows": {"hue": 30.0, "saturation": 5.0},
                        "highlights": {"hue": 200.0, "saturation": v}, "balance": 0.0}}),
                    "grain.amount" => json!({"grain": {"amount": v, "seed": 7}}),
                    _ => json!({*path: v}),
                };
                of(v)
            };
            let strict = rules(false);
            for edge in [*low, *high] {
                assert!(strict.allows(&build(edge)).unwrap(), "{path} à {edge}");
            }
            let checked = strict.check(&build(high + 0.05)).unwrap();
            assert_eq!(checked.changes.len(), 1, "{path}");
            assert_eq!(checked.changes[0].kept, *high, "{path}");
            assert!(strict.allows(&checked.adjustments).unwrap());
            assert!(rules(true).allows(&build(high + 0.05)).unwrap(), "{path}");
        }
    }

    #[test]
    fn curves_perspective_and_zones_are_held_too() {
        let strict = rules(false);
        let hard = of(json!({
            "curve_luma": [[0.0, 0.0], [0.4, 0.8], [1.0, 1.0]],
            "curve_red": [[0.5, 0.2], [0.6, 0.9]],
            "perspective": {"vertical": 80.0, "horizontal": 0.0},
            "masks": [{"shape": {"kind": "linear", "from": [0.0, 0.0], "to": [1.0, 1.0]},
                "invert": false, "disabled": false, "adjustments": {"exposure_ev": 1.0}}],
        }));
        let checked = strict.check(&hard).unwrap();
        assert_eq!(checked.changes.len(), 4);
        let kept = &checked.adjustments;
        assert!((bend(kept.curve_luma.as_ref().unwrap()) - CURVE).abs() < 1e-3);
        assert!(kept.curve_red.is_none() && kept.masks.is_none());
        assert!((0.02..=STRETCH).contains(&checked.geometry.stretch()));
        assert!(strict.allows(kept).unwrap());
        assert_eq!(rules(true).check(&hard).unwrap().adjustments, hard);
    }

    #[test]
    fn both_exposures_share_one_bound() {
        let both = of(json!({"exposure_ev": 1.5, "auto_exposure_max_ev": 1.0}));
        let kept = rules(false).check(&both).unwrap().adjustments;
        assert_eq!(kept.auto_exposure_max_ev.unwrap().0, 0.5);
    }

    #[test]
    fn a_raw_keeps_its_own_light_and_others_a_shift() {
        let mut r = rules(false);
        assert_eq!(
            r.check(&of(json!({"temperature_kelvin": 4000.0})))
                .unwrap()
                .adjustments,
            Adjustments::default()
        );
        r.shot_kelvin = Some(5000.0);
        let c = r.check(&of(json!({"temperature_kelvin": 9000.0}))).unwrap();
        assert_eq!(c.adjustments.temperature_kelvin.unwrap().0, 6500.0);
    }

    #[test]
    fn a_recipe_back_to_neutral_is_empty_and_a_frame_stays_inside() {
        let zero = of(json!({"exposure_ev": 0.0, "hot_pixels": false,
            "hsl": {"red": {"hue": 0.0}}, "crop": {"x": 0.0, "y": 0.0, "width": 1.0, "height": 1.0},
            "curve_blue": [[0.0, 0.0], [0.5, 0.5], [1.0, 1.0]], "sharpen_radius_px": 1.0,
            "perspective": {"vertical": 0.0, "horizontal": 0.0}, "vignette": 0.0}));
        let checked = rules(false).check(&zero).unwrap();
        assert_eq!(checked.adjustments, Adjustments::default());
        assert!(checked.geometry.is_neutral());

        let turned = of(json!({"rotation_deg": 10.0,
            "crop": {"x": 0.0, "y": 0.0, "width": 1.0, "height": 0.9}}));
        let kept = rules(false).check(&turned).unwrap().adjustments;
        assert!(Geometry::new(&kept, 600, 400).is_ok());
        // Contrôler deux fois ne change plus rien.
        assert_eq!(rules(false).check(&kept).unwrap().adjustments, kept);
    }

    #[test]
    fn settings_name_what_changed() {
        let s = settings(&of(
            json!({"exposure_ev": 1.0, "hsl": {"red": {"hue": 5.0}},
            "crop": {"x": 0.0, "y": 0.0, "width": 0.5, "height": 1.0},
            "curve_luma": [[0.0, 0.1], [1.0, 1.0]]}),
        ))
        .unwrap();
        assert_eq!(s["exposure_ev"].0, Some(1.0));
        assert_eq!(s["hsl.red.hue"].0, Some(5.0));
        assert_eq!(s["crop"].0, None);
        assert!(s.contains_key("curve_luma") && s.len() == 4);
    }
}
