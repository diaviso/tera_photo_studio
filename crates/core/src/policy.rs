//! Bornes des réglages (doc 19). Le cœur les applique à toute recette, d'où qu'elle
//! vienne ; l'interface ne fait que les montrer.
//!
//! Une recette est vue comme une liste de chemins et de nombres, tirée du contrat :
//! un réglage ajouté demain et oublié ici est refusé par les essais, pas ignoré.

use std::collections::BTreeMap;

use serde_json::{Map, Value};
use tp_image_core::develop::uniform;
use tp_image_core::geometry::Geometry;
use tp_image_core::mask::Shade;
use tp_image_core::tone::curve;
use tp_protocol::adjustments::{Adjustments, Curve, CurvePoint, Masks};
use tp_protocol::common::{CoverageState, ErrorCode, IdentityMode, MessageKey, PixelSize};
use tp_protocol::identity::{PolicyAction, PolicyDecision, ProtectedZone};
use tp_protocol::recipe::{RecipeChange, RecipeLimit, RecipeLimits};

use crate::fault::{Fault, Result};

/// Écart permis à une courbe, sur une échelle de 0 à 1.
const CURVE: f64 = 0.15;
/// Étirement permis à la perspective.
const STRETCH: f64 = 0.03;
/// Écart de lumière permis, en kelvins.
const KELVIN: f64 = 1500.0;
/// Étirement permis en Pro.
const PRO_STRETCH: f64 = 0.05;
/// Courbe et lumière permises en Documentaire ; la perspective y est interdite.
const DOCUMENTARY_CURVE: f64 = 0.075;
const DOCUMENTARY_KELVIN: f64 = 800.0;
/// Aucune IA de restauration n'est livrée : le mode n'a rien à permettre.
pub const UNAVAILABLE: Fault = Fault::new(
    ErrorCode::ModelUnavailable,
    "errors.restoration_unavailable",
);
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
    ("moire", 0.0, 0.0),
    ("local_contrast", 0.0, 0.0),
    ("dehaze", 0.0, 0.0),
    ("grain.amount", 0.0, 0.0),
    ("masks", 0.0, 0.0),
    ("repairs", 0.0, 0.0),
];

/// Ce qui s'ouvre autour des personnes quand un masque vérifié les délimite, avec les
/// zones locales. Sur elles, les bornes de la zone protégée restent les mêmes.
const AROUND: &[(&str, f64, f64)] = &[("sharpen_amount", 0.0, 0.20), ("deblur", 0.0, 0.30)];

/// Bornes du mode Pro dans la zone protégée. Un réglage absent garde tout son domaine.
/// Une zone locale n'y dépasse jamais ce que le mode Documentaire permet à la photo entière.
const PRO: &[(&str, f64, f64)] = &[
    ("denoise_luma", 0.0, 0.50),
    ("denoise_chroma", 0.0, 0.80),
    ("deblock", 0.0, 0.50),
    ("sharpen_amount", 0.0, 0.15),
    ("deblur", 0.0, 0.20),
    ("local_contrast", 0.0, 0.0),
    ("dehaze", 0.0, 0.0),
    ("moire", 0.0, 0.0),
    ("repairs", 0.0, 0.0),
    ("masks.exposure_ev", -0.5, 0.5),
    ("masks.contrast", -15.0, 15.0),
    ("masks.highlights", -30.0, 30.0),
    ("masks.shadows", -30.0, 30.0),
    ("masks.temperature_shift", -10.0, 10.0),
    ("masks.tint", -10.0, 10.0),
    ("masks.saturation", -10.0, 10.0),
];

/// Bornes du mode Documentaire, sur toute la photo, même sans personne.
const DOCUMENTARY: &[(&str, f64, f64)] = &[
    ("exposure_ev", -1.0, 1.0),
    ("auto_exposure_max_ev", 0.0, 1.0),
    // 800 K autour de la lumière du jour.
    ("temperature_shift", -18.0, 23.0),
    ("tint", -16.0, 16.0),
    ("contrast", -20.0, 20.0),
    ("highlights", -30.0, 30.0),
    ("shadows", -30.0, 30.0),
    ("whites", -30.0, 30.0),
    ("blacks", -30.0, 30.0),
    ("saturation", -10.0, 10.0),
    ("vibrance", -10.0, 10.0),
    ("hsl.hue", 0.0, 0.0),
    ("hsl.saturation", 0.0, 0.0),
    ("hsl.luminance", 0.0, 0.0),
    ("split_tone.shadows.saturation", 0.0, 0.0),
    ("split_tone.highlights.saturation", 0.0, 0.0),
    ("lut", 0.0, 0.0),
    ("vignette", 0.0, 0.0),
    ("denoise_luma", 0.0, 0.0),
    ("denoise_chroma", 0.0, 0.0),
    ("moire", 0.0, 0.0),
    ("deblock", 0.0, 0.0),
    ("sharpen_amount", 0.0, 0.0),
    ("deblur", 0.0, 0.0),
    ("local_contrast", 0.0, 0.0),
    ("dehaze", 0.0, 0.0),
    ("grain.amount", 0.0, 0.0),
    ("masks", 0.0, 0.0),
    ("repairs", 0.0, 0.0),
];

/// Ce que l'on sait de la photo au moment d'appliquer la politique.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    pub mode: IdentityMode,
    pub coverage: CoverageState,
    /// L'utilisateur a confirmé qu'il n'y a personne.
    pub nobody: bool,
    /// Un masque des personnes est présent et vérifié.
    pub mask: bool,
    pub shot_kelvin: Option<f64>,
    /// Taille de la photo redressée.
    pub size: PixelSize,
}

/// Recette telle qu'elle peut être appliquée.
pub struct Checked {
    pub adjustments: Adjustments,
    /// Recette plus douce à suivre sur les personnes, délimitées par le masque.
    pub people: Option<Adjustments>,
    pub changes: Vec<RecipeChange>,
    pub geometry: Geometry,
    pub decision: PolicyDecision,
}

/// Bornes à appliquer. Une valeur infinie : pas de borne.
struct Bounds {
    rows: BTreeMap<&'static str, (f64, f64)>,
    curve: f64,
    stretch: f64,
}

impl Bounds {
    fn closed(&self, path: &str) -> bool {
        self.rows.get(family(path).as_str()) == Some(&(0.0, 0.0))
            || (path == "perspective" && self.stretch == 0.0)
    }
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

/// Rapproche la courbe de la droite neutre, jusqu'à un écart `most`. `None` : elle n'y
/// arrive pas.
fn eased(c: &Curve, most: f64) -> Option<Curve> {
    let toward = |k: f64| {
        let point = |p: &CurvePoint| CurvePoint([p.0[0], p.0[0] + (p.0[1] - p.0[0]) * k]);
        Curve(c.0.iter().map(point).collect())
    };
    let (mut low, mut high) = (0.0, 1.0);
    if bend(&toward(0.0)) > most {
        return None;
    }
    for _ in 0..30 {
        let k = (low + high) / 2.0;
        if bend(&toward(k)) > most {
            high = k;
        } else {
            low = k;
        }
    }
    Some(toward(low))
}

/// Zones superposées : en chaque point, leur total reste dans la borne d'une seule zone.
/// Une grille grossière suffit à la politique ; le contrôle final mesure chaque pixel.
fn unstack(
    masks: &mut [Value],
    shapes: &Masks,
    size: PixelSize,
    bounds: &Bounds,
    note: &mut dyn FnMut(&str, f64, f64),
) {
    const SIDE: usize = 96;
    let grid = |z: usize| -> Vec<f64> {
        let shade = Shade::sketch(&shapes.0[z], size.width, size.height);
        let at = |i: usize| (i as f32 + 0.5) / SIDE as f32;
        let cells = (0..SIDE * SIDE).map(|i| shade.at(at(i % SIDE), at(i / SIDE)));
        cells.map(f64::from).collect()
    };
    let mut grids: Vec<Option<Vec<f64>>> = vec![None; masks.len()];
    for (path, (low, high)) in &bounds.rows {
        let Some(name) = path.strip_prefix("masks.") else {
            continue;
        };
        for (sign, limit) in [(1.0, *high), (-1.0, -*low)] {
            let force = |(m, shape): (&Value, &tp_protocol::adjustments::Mask)| {
                let v = m["adjustments"][name].as_f64().unwrap_or(0.0);
                if shape.disabled {
                    0.0
                } else {
                    (v * sign).max(0.0)
                }
            };
            let forces: Vec<f64> = masks.iter().zip(&shapes.0).map(force).collect();
            if forces.iter().sum::<f64>() <= limit {
                continue;
            }
            let mut total = vec![0.0; SIDE * SIDE];
            for (z, force) in forces.iter().enumerate().filter(|f| *f.1 > 0.0) {
                let grid = grids[z].get_or_insert_with(|| grid(z));
                total
                    .iter_mut()
                    .zip(grid)
                    .for_each(|(t, w)| *t += force * *w);
            }
            let most = total.into_iter().fold(0.0, f64::max);
            if most <= limit * (1.0 + 1e-6) {
                continue;
            }
            for (m, force) in masks.iter_mut().zip(&forces).filter(|f| *f.1 > 0.0) {
                m["adjustments"][name] = (sign * force * limit / most).into();
            }
            note(path, sign * most, sign * limit);
        }
    }
}

impl Rules {
    /// Où sont les pixels protégés (ADR-12). Dans le doute, partout.
    pub fn zone(&self) -> ProtectedZone {
        match self.coverage {
            CoverageState::Confirmed if self.nobody => ProtectedZone::Nobody,
            CoverageState::Confirmed | CoverageState::Reliable if self.mask => {
                ProtectedZone::People
            }
            _ => ProtectedZone::Whole,
        }
    }

    fn bounds(&self, zone: ProtectedZone) -> Bounds {
        let (rows, curve, stretch, kelvin) = match self.mode {
            IdentityMode::Documentary => (DOCUMENTARY, DOCUMENTARY_CURVE, 0.0, DOCUMENTARY_KELVIN),
            _ if zone == ProtectedZone::Nobody => {
                (&[] as &[_], f64::INFINITY, f64::INFINITY, f64::INFINITY)
            }
            IdentityMode::Pro => (PRO, f64::INFINITY, PRO_STRETCH, f64::INFINITY),
            // La restauration n'existe pas encore : `check` la refuse.
            IdentityMode::Strict | IdentityMode::Restoration => (STRICT, CURVE, STRETCH, KELVIN),
        };
        let mut rows: BTreeMap<_, _> = rows.iter().map(|r| (r.0, (r.1, r.2))).collect();
        if zone == ProtectedZone::People && self.mode != IdentityMode::Documentary {
            rows.retain(|path, _| !path.starts_with("masks") && *path != "repairs");
            rows.extend(AROUND.iter().map(|r| (r.0, (r.1, r.2))));
        }
        if let Some(k) = self.shot_kelvin.filter(|_| kelvin.is_finite()) {
            let around = ((k - kelvin).max(2000.0), (k + kelvin).min(15_000.0));
            rows.insert("temperature_kelvin", around);
        }
        Bounds {
            rows,
            curve,
            stretch,
        }
    }

    /// Bornes à montrer, dans l'ordre alphabétique.
    pub fn limits(&self) -> RecipeLimits {
        let list = |zone: ProtectedZone| -> Vec<RecipeLimit> {
            let b = self.bounds(zone);
            let more = [("curve", b.curve), ("perspective", b.stretch)];
            let more = more.into_iter().filter(|(_, max)| max.is_finite());
            let rows = b
                .rows
                .into_iter()
                .map(|(path, (min, max))| (path, min, max));
            rows.chain(more.map(|(path, max)| (path, 0.0, max)))
                .map(|(path, min, max)| RecipeLimit {
                    key: key(path),
                    min,
                    max,
                })
                .collect()
        };
        let zone = self.zone();
        let limits = list(zone);
        let people = if zone == ProtectedZone::People {
            let held = list(ProtectedZone::Whole);
            held.into_iter().filter(|l| !limits.contains(l)).collect()
        } else {
            Vec::new()
        };
        RecipeLimits {
            identity_mode: self.mode,
            coverage: self.coverage,
            nobody: self.nobody,
            zone,
            limits,
            people,
        }
    }

    /// Ramène la recette à ce qui est permis et rend la liste de ce qui a changé.
    pub fn check(&self, asked: &Adjustments) -> Result<Checked> {
        if self.mode == IdentityMode::Restoration {
            return Err(UNAVAILABLE);
        }
        let zone = self.zone();
        let (adjustments, changes, geometry) = self.hold(asked, zone)?;
        let people = if zone == ProtectedZone::People {
            let held = self.hold(&adjustments, ProtectedZone::Whole)?.0;
            let held = softened(&adjustments, held);
            (held != adjustments).then_some(held)
        } else {
            None
        };
        let bounds = self.bounds(zone);
        let refused = self.mode == IdentityMode::Documentary
            && changes
                .iter()
                .any(|c| bounds.closed(c.key.0.trim_start_matches("recipe.")));
        let mut reasons = Vec::new();
        if refused {
            reasons.push("guard.documentary_forbids");
        } else if !changes.is_empty() {
            reasons.push("guard.brought_back");
        }
        if people.is_some() {
            reasons.push(self.milder());
        }
        let action = match reasons.first() {
            Some(_) if refused => PolicyAction::Deny,
            Some(_) => PolicyAction::UseConservative,
            None => PolicyAction::Allow,
        };
        if self.measures(&adjustments) {
            reasons.push("guard.will_be_measured");
        }
        if zone == ProtectedZone::Nobody {
            reasons.push("guard.nobody");
        }
        Ok(Checked {
            decision: PolicyDecision {
                action,
                reason_keys: reasons.iter().map(|r| MessageKey((*r).into())).collect(),
            },
            adjustments,
            people,
            changes,
            geometry,
        })
    }

    /// Ce que reçoivent les personnes quand le reste de la photo reçoit davantage.
    pub fn milder(&self) -> &'static str {
        match self.mode {
            IdentityMode::Pro => "guard.people_softened",
            _ => "guard.people_spared",
        }
    }

    /// En Pro, une retouche locale peut toucher une personne : l'écart se mesure.
    pub fn measures(&self, a: &Adjustments) -> bool {
        self.mode == IdentityMode::Pro && self.zone() != ProtectedZone::Nobody && uniform(a) != *a
    }

    fn hold(
        &self,
        asked: &Adjustments,
        zone: ProtectedZone,
    ) -> Result<(Adjustments, Vec<RecipeChange>, Geometry)> {
        let mut changes: Vec<RecipeChange> = Vec::new();
        let mut note = |path: &str, asked: f64, kept: f64| {
            let new = RecipeChange {
                key: key(path),
                asked,
                kept,
            };
            // Plusieurs zones ramenées à la même borne : une seule ligne, la plus forte.
            let gap = |c: &RecipeChange| (c.asked - c.kept).abs();
            match changes.iter().position(|c| c.key == new.key) {
                Some(i) if gap(&new) > gap(&changes[i]) => changes[i] = new,
                Some(_) => {}
                None if changes.len() < 64 => changes.push(new),
                None => {}
            }
        };
        let mut fields = object(asked)?;
        // Réglage du RAW sans lumière connue, ou sur une photo déjà développée : sans effet.
        if self.shot_kelvin.is_none() {
            fields.remove("temperature_kelvin");
        } else {
            fields.remove("temperature_shift");
        }
        let bounds = self.bounds(zone);
        let ev = fields.get("exposure_ev").and_then(Value::as_f64);
        let mut within = |path: &str, v: f64| {
            let Some(&(low, mut high)) = bounds.rows.get(family(path).as_str()) else {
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
        };
        let mut value = Value::Object(fields);
        numbers("", &mut value, &mut within);
        let masks = value.get_mut("masks").and_then(Value::as_array_mut);
        for m in masks.into_iter().flatten() {
            if let Some(local) = m.get_mut("adjustments") {
                numbers("masks", local, &mut within);
            }
        }
        if zone == ProtectedZone::Whole {
            // Remplacer change le contenu : jamais là où quelqu'un peut se trouver.
            let masks = value.get_mut("masks").and_then(Value::as_array_mut);
            let masks = masks.into_iter().flatten().filter_map(Value::as_object_mut);
            if masks.filter_map(|m| m.remove("fill")).count() > 0 {
                note("masks.fill", 1.0, 0.0);
            }
        }
        let Value::Object(mut fields) = value else {
            return Err(Fault::invalid("errors.invalid_request"));
        };
        for name in ["lut", "masks", "repairs"] {
            if bounds.closed(name)
                && let Some(v) = fields.remove(name)
            {
                // Une table de couleurs dosée à zéro ne fait rien : la retirer ne change rien.
                let count = v.as_array().map(|list| list.len() as f64);
                let amount = count.or(v["amount"].as_f64()).unwrap_or(1.0);
                if amount > 0.0 {
                    note(name, amount, 0.0);
                }
            }
        }
        if let (Some(Value::Array(list)), Some(shapes)) = (fields.get_mut("masks"), &asked.masks) {
            unstack(list, shapes, self.size, &bounds, &mut note);
        }
        tidy(&mut fields);
        let mut a: Adjustments = serde_json::from_value(Value::Object(fields))?;
        let curves = [
            &mut a.curve_luma,
            &mut a.curve_red,
            &mut a.curve_green,
            &mut a.curve_blue,
        ];
        for (name, slot) in CURVES.iter().zip(curves) {
            let gap = slot.as_ref().map(bend);
            let Some(gap) = gap.filter(|g| *g > bounds.curve + 1e-6) else {
                continue;
            };
            *slot = slot.as_ref().and_then(|c| eased(c, bounds.curve));
            note(name, gap, slot.as_ref().map_or(0.0, bend));
        }
        self.straighten(&mut a, bounds.stretch, &mut note);
        let geometry = Geometry::fitted(&a, self.size.width, self.size.height);
        if a.crop.is_some() {
            let [x, y, width, height] = geometry.crop();
            a.crop = serde_json::from_value(serde_json::json!({
                "x": x, "y": y, "width": width, "height": height }))?;
        }
        let mut fields = object(&a)?;
        tidy(&mut fields);
        let adjustments = serde_json::from_value(Value::Object(fields))?;
        Ok((adjustments, changes, geometry))
    }

    /// Limite l'étirement dû à la perspective.
    fn straighten(&self, a: &mut Adjustments, most: f64, note: &mut dyn FnMut(&str, f64, f64)) {
        let Some(asked) = a.perspective else { return };
        let mut stretch = |k: f64| {
            let mut p = asked;
            (p.vertical, p.horizontal) = (asked.vertical * k, asked.horizontal * k);
            a.perspective = Some(p);
            Geometry::fitted(a, self.size.width, self.size.height).stretch()
        };
        let found = stretch(1.0);
        if found <= most {
            return;
        }
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..24 {
            let k = (low + high) / 2.0;
            if stretch(k) > most {
                high = k;
            } else {
                low = k;
            }
        }
        let kept = stretch(low);
        note("perspective", found, kept);
    }
}

/// `whole`, avec ce que `held` prévoit pour les personnes : netteté, défloutage et zones. Le
/// reste vaut pour toute la photo et ne peut pas différer.
pub fn softened(whole: &Adjustments, held: Adjustments) -> Adjustments {
    Adjustments {
        sharpen_amount: held.sharpen_amount,
        sharpen_radius_px: held.sharpen_radius_px,
        sharpen_threshold: held.sharpen_threshold,
        deblur: held.deblur,
        masks: held.masks,
        repairs: held.repairs,
        ..whole.clone()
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

    impl Rules {
        /// Vrai si la recette respecte déjà toutes les bornes.
        fn allows(&self, a: &Adjustments) -> Result<bool> {
            Ok(self.check(a)?.changes.is_empty())
        }
    }

    fn rules(nobody: bool) -> Rules {
        Rules {
            mode: IdentityMode::Strict,
            coverage: if nobody {
                CoverageState::Confirmed
            } else {
                CoverageState::Uncertain
            },
            nobody,
            mask: false,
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
        for (path, low, high) in STRICT
            .iter()
            .filter(|r| !matches!(r.0, "masks" | "repairs"))
        {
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

    /// Colonnes du doc 19 que la version 0.4 applique.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Column {
        Strict,
        StrictAround,
        Pro,
        Documentary,
    }
    use Column::*;

    fn column(c: Column) -> Rules {
        let mut r = rules(false);
        r.mode = match c {
            Strict | StrictAround => IdentityMode::Strict,
            Pro => IdentityMode::Pro,
            Documentary => IdentityMode::Documentary,
        };
        if c == StrictAround {
            (r.coverage, r.mask) = (CoverageState::Reliable, true);
        }
        r
    }

    /// Zones peintes : deux qui se recouvrent en partie, une troisième ailleurs.
    fn zones(name: &str, values: [f64; 3]) -> Value {
        let zone = |x: f64, v: f64| {
            json!({"shape": {"kind": "radial", "center": [x, 0.5], "radius_x": 0.2,
                "radius_y": 0.2, "angle": 0, "feather": 0.5},
                "invert": false, "disabled": false, "adjustments": {name: v}})
        };
        json!({"masks": [zone(0.2, values[0]), zone(0.3, values[1]), zone(0.8, values[2])]})
    }

    /// Recette qui donne la valeur `v` au réglage `path`.
    fn setting(path: &str, v: f64) -> Adjustments {
        let split = |shadows: f64, highlights: f64| {
            json!({"split_tone": {"shadows": {"hue": 30.0, "saturation": shadows},
                "highlights": {"hue": 200.0, "saturation": highlights}, "balance": 0.0}})
        };
        of(match path {
            "hsl.hue" => json!({"hsl": {"red": {"hue": v}}}),
            "hsl.saturation" => json!({"hsl": {"blue": {"saturation": v}}}),
            "hsl.luminance" => json!({"hsl": {"green": {"luminance": v}}}),
            "split_tone.shadows.saturation" => split(v, 0.0),
            "split_tone.highlights.saturation" => split(0.0, v),
            "grain.amount" => json!({"grain": {"amount": v, "seed": 7}}),
            "lut.amount" => json!({"lut": {"amount": v,
                "profile_id": "00000000-0000-4000-8000-00000000000d"}}),
            _ => match path.strip_prefix("masks.") {
                Some(name) => zones(name, [v, 0.0, 0.0]),
                None => json!({path: v}),
            },
        })
    }

    const FREE_RANGE: f64 = f64::INFINITY;

    /// Le doc 19, recopié à part : domaine du réglage, puis borne haute de chaque colonne
    /// (Strict, Strict hors des personnes, Pro, Documentaire). Infini : tout le domaine ;
    /// zéro : interdit.
    const MATRIX: &[(&str, [f64; 2], [f64; 4])] = &[
        ("exposure_ev", [-5.0, 5.0], [2.0, 2.0, FREE_RANGE, 1.0]),
        (
            "auto_exposure_max_ev",
            [0.0, 2.0],
            [2.0, 2.0, FREE_RANGE, 1.0],
        ),
        ("tint", [-100.0, 100.0], [30.0, 30.0, FREE_RANGE, 16.0]),
        ("contrast", [-100.0, 100.0], [40.0, 40.0, FREE_RANGE, 20.0]),
        (
            "highlights",
            [-100.0, 100.0],
            [60.0, 60.0, FREE_RANGE, 30.0],
        ),
        ("shadows", [-100.0, 100.0], [60.0, 60.0, FREE_RANGE, 30.0]),
        ("whites", [-100.0, 100.0], [60.0, 60.0, FREE_RANGE, 30.0]),
        ("blacks", [-100.0, 100.0], [60.0, 60.0, FREE_RANGE, 30.0]),
        (
            "saturation",
            [-100.0, 100.0],
            [25.0, 25.0, FREE_RANGE, 10.0],
        ),
        ("vibrance", [-100.0, 100.0], [25.0, 25.0, FREE_RANGE, 10.0]),
        ("hsl.hue", [-180.0, 180.0], [10.0, 10.0, FREE_RANGE, 0.0]),
        (
            "hsl.saturation",
            [-100.0, 100.0],
            [25.0, 25.0, FREE_RANGE, 0.0],
        ),
        (
            "hsl.luminance",
            [-100.0, 100.0],
            [25.0, 25.0, FREE_RANGE, 0.0],
        ),
        (
            "split_tone.shadows.saturation",
            [0.0, 100.0],
            [15.0, 15.0, FREE_RANGE, 0.0],
        ),
        (
            "split_tone.highlights.saturation",
            [0.0, 100.0],
            [15.0, 15.0, FREE_RANGE, 0.0],
        ),
        (
            "lut.amount",
            [0.0, 1.0],
            [FREE_RANGE, FREE_RANGE, FREE_RANGE, 0.0],
        ),
        (
            "vignette",
            [0.0, 1.0],
            [FREE_RANGE, FREE_RANGE, FREE_RANGE, 0.0],
        ),
        ("denoise_luma", [0.0, 1.0], [0.35, 0.35, 0.50, 0.0]),
        ("denoise_chroma", [0.0, 1.0], [0.60, 0.60, 0.80, 0.0]),
        ("deblock", [0.0, 1.0], [0.30, 0.30, 0.50, 0.0]),
        ("sharpen_amount", [0.0, 1.0], [0.0, 0.20, 0.15, 0.0]),
        ("deblur", [0.0, 1.0], [0.0, 0.30, 0.20, 0.0]),
        ("local_contrast", [-100.0, 100.0], [0.0, 0.0, 0.0, 0.0]),
        ("dehaze", [0.0, 1.0], [0.0, 0.0, 0.0, 0.0]),
        ("moire", [0.0, 1.0], [0.0, 0.0, 0.0, 0.0]),
        ("grain.amount", [0.0, 1.0], [0.0, 0.0, FREE_RANGE, 0.0]),
        (
            "masks.exposure_ev",
            [-5.0, 5.0],
            [0.0, FREE_RANGE, 0.5, 0.0],
        ),
        (
            "masks.contrast",
            [-100.0, 100.0],
            [0.0, FREE_RANGE, 15.0, 0.0],
        ),
        (
            "masks.highlights",
            [-100.0, 100.0],
            [0.0, FREE_RANGE, 30.0, 0.0],
        ),
        (
            "masks.shadows",
            [-100.0, 100.0],
            [0.0, FREE_RANGE, 30.0, 0.0],
        ),
        (
            "masks.temperature_shift",
            [-100.0, 100.0],
            [0.0, FREE_RANGE, 10.0, 0.0],
        ),
        ("masks.tint", [-100.0, 100.0], [0.0, FREE_RANGE, 10.0, 0.0]),
        (
            "masks.saturation",
            [-100.0, 100.0],
            [0.0, FREE_RANGE, 10.0, 0.0],
        ),
    ];

    /// Un essai par cellule de la matrice, et par borne : la valeur limite passe, celle
    /// d'après est ramenée, une opération interdite ne laisse rien.
    #[test]
    fn every_cell_of_the_matrix_holds() {
        for (path, [least, most], bounds) in MATRIX {
            for (c, bound) in [Strict, StrictAround, Pro, Documentary]
                .into_iter()
                .zip(bounds)
            {
                let r = column(c);
                for (end, sign) in [(*most, 1.0), (*least, -1.0)] {
                    if end == 0.0 {
                        continue;
                    }
                    let edge = if bound.is_finite() { sign * bound } else { end };
                    if edge != 0.0 {
                        let held = r.check(&setting(path, edge)).unwrap();
                        assert!(held.changes.is_empty(), "{path}, {c:?} : {edge} refusé");
                        assert_ne!(held.decision.action, PolicyAction::Deny);
                    }
                    if edge.abs() >= end.abs() {
                        continue;
                    }
                    // Juste après la borne, puis le plus loin que le contrat laisse passer.
                    for beyond in [edge + (end - edge) * 1e-3, end] {
                        let asked = setting(path, beyond);
                        let held = r.check(&asked).unwrap();
                        assert_eq!(held.changes.len(), 1, "{path}, {c:?} : {beyond}");
                        assert!((held.changes[0].kept - edge).abs() < 1e-9, "{path}, {c:?}");
                        let action = held.decision.action;
                        if *bound == 0.0 {
                            assert_eq!(held.adjustments, Adjustments::default(), "{path}, {c:?}");
                            assert_eq!(action == PolicyAction::Deny, c == Documentary);
                        } else {
                            assert_eq!(action, PolicyAction::UseConservative, "{path}, {c:?}");
                        }
                        // Une recette déjà ramenée ne bouge plus.
                        assert!(r.allows(&held.adjustments).unwrap(), "{path}, {c:?}");
                        assert!(!r.allows(&asked).unwrap());
                    }
                }
            }
        }
    }

    #[test]
    fn the_matrix_names_every_bounded_setting() {
        let named = |table: &[(&str, f64, f64)]| {
            for (path, ..) in table
                .iter()
                .filter(|r| !matches!(r.0, "lut" | "masks" | "repairs"))
            {
                let known = MATRIX.iter().any(|m| m.0 == *path) || *path == "temperature_shift";
                assert!(known, "{path}");
            }
        };
        [STRICT, AROUND, PRO, DOCUMENTARY]
            .into_iter()
            .for_each(named);
        // Le Documentaire ne laisse libre que ce que le doc 19 y permet.
        let schema = serde_json::to_value(schemars::schema_for!(Adjustments)).unwrap();
        let free: Vec<&String> = schema["properties"]
            .as_object()
            .unwrap()
            .keys()
            .filter(|name| !name.starts_with("curve_") && *name != "perspective")
            .filter(|name| {
                let begins = |r: &&(&str, f64, f64)| r.0.split('.').next() == Some(name.as_str());
                !DOCUMENTARY.iter().any(|r| begins(&r))
            })
            .collect();
        let expected = [
            "chromatic_aberration",
            "crop",
            "flip_horizontal",
            "hot_pixels",
            "monochrome",
            "rotation_deg",
            "sharpen_radius_px",
            "sharpen_threshold",
            "temperature_kelvin",
        ];
        assert_eq!(free, expected);
    }

    #[test]
    fn frames_and_tracings_are_open_in_every_mode() {
        let free = of(json!({
            "monochrome": {"red": 0.3, "green": 0.6, "blue": 0.1},
            "hot_pixels": true, "chromatic_aberration": true, "rotation_deg": 12.0,
            "flip_horizontal": true,
        }));
        for c in [Strict, StrictAround, Pro, Documentary] {
            let held = column(c).check(&free).unwrap();
            assert_eq!(held.adjustments, free, "{c:?}");
            assert_eq!(held.decision.action, PolicyAction::Allow);
            let crop = of(json!({"crop": {"x": 0.1, "y": 0.0, "width": 0.5, "height": 1.0}}));
            assert!(column(c).allows(&crop).unwrap());
        }
    }

    #[test]
    fn light_curves_and_perspective_follow_the_mode() {
        let bent = of(json!({"curve_luma": [[0.0, 0.0], [0.4, 0.8], [1.0, 1.0]]}));
        let leaning = of(json!({"perspective": {"vertical": 60.0, "horizontal": 0.0}}));
        for (c, curve, stretch, shift, kelvin) in [
            (Strict, 0.15, 0.03, [-32.0, 51.0], 1500.0),
            (StrictAround, 0.15, 0.03, [-32.0, 51.0], 1500.0),
            (Pro, 0.4, 0.05, [-100.0, 100.0], f64::INFINITY),
            (Documentary, 0.075, 0.0, [-18.0, 23.0], 800.0),
        ] {
            let mut r = column(c);
            let held = r.check(&bent).unwrap().adjustments;
            let gap = held.curve_luma.as_ref().map_or(0.0, bend);
            assert!((gap - curve).abs() < 1e-2, "{c:?} : {gap}");
            let found = r.check(&leaning).unwrap().geometry.stretch();
            assert!((found - stretch).abs() < 2e-3, "{c:?} : {found}");
            for (asked, edge) in [(-100.0, shift[0]), (100.0, shift[1])] {
                let held = r.check(&setting("temperature_shift", asked)).unwrap();
                assert_eq!(held.adjustments.temperature_shift.unwrap().0, edge, "{c:?}");
            }
            r.shot_kelvin = Some(5000.0);
            for (asked, edge) in [(2000.0, 5000.0 - kelvin), (15_000.0, 5000.0 + kelvin)] {
                let held = r.check(&setting("temperature_kelvin", asked)).unwrap();
                let kept = held.adjustments.temperature_kelvin.unwrap().0;
                assert_eq!(kept, edge.clamp(2000.0, 15_000.0), "{c:?}");
            }
        }
        let refused = column(Documentary).check(&leaning).unwrap();
        assert_eq!(refused.decision.action, PolicyAction::Deny);
        assert_eq!(refused.adjustments, Adjustments::default());
    }

    #[test]
    fn overlapping_zones_share_the_bound_of_one() {
        let pro = column(Pro);
        // Au même endroit, deux zones de 0,4 EV feraient 0,8 ; la troisième est ailleurs.
        let asked = of(zones("exposure_ev", [0.4, 0.4, 0.4]));
        let held = pro.check(&asked).unwrap();
        assert_eq!(held.changes.len(), 1);
        let change = &held.changes[0];
        assert_eq!(change.key.0, "recipe.masks.exposure_ev");
        assert!((0.6..=0.8).contains(&change.asked) && change.kept == 0.5);
        assert!(pro.allows(&held.adjustments).unwrap());
        // Séparées, ou en sens contraires, elles ne s'ajoutent pas.
        assert!(
            pro.allows(&of(zones("exposure_ev", [0.5, 0.0, 0.5])))
                .unwrap()
        );
        assert!(
            pro.allows(&of(zones("exposure_ev", [0.4, -0.4, 0.4])))
                .unwrap()
        );
        // Seize fois la même zone : une demande forgée ne va pas plus loin qu'une seule.
        let one = zones("exposure_ev", [0.5, 0.0, 0.0])["masks"][0].clone();
        let many = of(json!({"masks": vec![one; 16]}));
        let held = pro.check(&many).unwrap();
        assert!((held.changes[0].asked - 8.0).abs() < 1e-6);
        let sum = |a: &Adjustments| -> f64 {
            let masks = &a.masks.as_ref().unwrap().0;
            masks
                .iter()
                .map(|m| m.adjustments.exposure_ev.unwrap().0)
                .sum()
        };
        assert!((sum(&held.adjustments) - 0.5).abs() < 1e-6);
        // Une zone éteinte garde ses réglages, sans compter.
        let mut off = zones("exposure_ev", [0.4, 0.4, 0.0]);
        off["masks"][1]["disabled"] = true.into();
        assert!(pro.allows(&of(off)).unwrap());
    }

    #[test]
    fn people_keep_the_bounds_of_a_protected_zone() {
        let all = of(
            json!({"exposure_ev": 1.0, "sharpen_amount": 0.2, "deblur": 0.1,
            "masks": zones("exposure_ev", [2.0, 0.0, 0.3])["masks"]}),
        );
        // Strict : ni netteté, ni défloutage, ni zone sur elles.
        let strict = column(StrictAround);
        let held = strict.check(&all).unwrap();
        assert_eq!(held.adjustments, all);
        assert_eq!(held.people, Some(of(json!({"exposure_ev": 1.0}))));
        assert_eq!(held.decision.action, PolicyAction::UseConservative);
        assert_eq!(held.decision.reason_keys[0].0, "guard.people_spared");
        // Pro : les bornes de Pro sur elles, plus larges autour.
        let mut pro = column(Pro);
        (pro.coverage, pro.mask) = (CoverageState::Reliable, true);
        let held = pro.check(&all).unwrap();
        assert_eq!(held.adjustments, all);
        let people = held.people.unwrap();
        assert_eq!(people.sharpen_amount.unwrap().0, 0.15);
        assert_eq!(people.deblur.unwrap().0, 0.1);
        let local = |i: usize| people.masks.as_ref().unwrap().0[i].adjustments;
        assert_eq!(local(0).exposure_ev.unwrap().0, 0.5);
        assert_eq!(local(2).exposure_ev.unwrap().0, 0.3);
        assert_eq!(held.decision.reason_keys[0].0, "guard.people_softened");
        // Rien de local : la même recette pour tous.
        let plain = of(json!({"exposure_ev": 1.0}));
        assert_eq!(strict.check(&plain).unwrap().people, None);
        assert_eq!(
            strict.check(&plain).unwrap().decision.action,
            PolicyAction::Allow
        );
        // Contraste local, voile et moiré restent fermés dès qu'une personne est là.
        for path in ["local_contrast", "dehaze", "moire"] {
            assert!(!pro.allows(&setting(path, 0.5)).unwrap());
        }
    }

    /// ADR-12 : un masque ne sert que s'il est sûr, et l'absence de personne ne se devine pas.
    #[test]
    fn doubt_protects_the_whole_photo() {
        use CoverageState::*;
        for mode in [IdentityMode::Strict, IdentityMode::Pro] {
            for (coverage, nobody, mask, zone) in [
                (Uncertain, false, true, ProtectedZone::Whole),
                (NoneFound, false, true, ProtectedZone::Whole),
                (NoneFound, true, false, ProtectedZone::Whole),
                (Uncertain, true, false, ProtectedZone::Whole),
                (Reliable, false, false, ProtectedZone::Whole),
                (Confirmed, false, false, ProtectedZone::Whole),
                (Reliable, false, true, ProtectedZone::People),
                (Confirmed, false, true, ProtectedZone::People),
                (Confirmed, true, true, ProtectedZone::Nobody),
                (Confirmed, true, false, ProtectedZone::Nobody),
            ] {
                let r = Rules {
                    mode,
                    coverage,
                    nobody,
                    mask,
                    ..rules(false)
                };
                assert_eq!(r.zone(), zone, "{coverage:?} {nobody} {mask}");
                assert_eq!(
                    r.allows(&setting("dehaze", 1.0)).unwrap(),
                    zone == ProtectedZone::Nobody
                );
            }
        }
    }

    #[test]
    fn documentary_holds_even_when_nobody_is_there() {
        let mut r = rules(true);
        r.mode = IdentityMode::Documentary;
        assert!(!r.allows(&setting("exposure_ev", 1.5)).unwrap());
        let refused = r.check(&setting("vignette", 0.2)).unwrap();
        assert_eq!(refused.decision.action, PolicyAction::Deny);
        assert_eq!(
            refused.decision.reason_keys[0].0,
            "guard.documentary_forbids"
        );
    }

    #[test]
    fn restoration_is_refused_whatever_is_asked() {
        for nobody in [false, true] {
            let mut r = rules(nobody);
            r.mode = IdentityMode::Restoration;
            for path in ["exposure_ev", "sharpen_amount", "masks.exposure_ev"] {
                let e = r.check(&setting(path, 0.1)).err().unwrap();
                assert_eq!(e.code, ErrorCode::ModelUnavailable);
                assert_eq!(e.key, "errors.restoration_unavailable");
            }
            assert!(r.check(&Adjustments::default()).is_err());
        }
    }

    /// Le Pro ne relâche rien que le Strict permettrait déjà, le Documentaire ne relâche rien.
    #[test]
    fn a_stronger_mode_is_never_wider() {
        let wider = |a: Column, b: Column, path: &str, v: f64| {
            !column(a).allows(&setting(path, v)).unwrap()
                && column(b).allows(&setting(path, v)).unwrap()
        };
        for (path, [least, most], _) in MATRIX {
            for i in 0..=40 {
                let v = least + (most - least) * f64::from(i) / 40.0;
                assert!(!wider(Pro, Strict, path, v), "{path} {v}");
                assert!(!wider(Strict, Documentary, path, v), "{path} {v}");
            }
        }
    }
}
