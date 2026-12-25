//! Réglages d'une recette ou d'un preset, avec les domaines du doc 04.
//!
//! Les noms s'écrivent en snake_case. Les bornes propres à chaque mode (doc 19)
//! s'appliquent ensuite, dans la politique du cœur.

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

use crate::common::{ColorProfileId, Unit};
use crate::decode::Problem;

macro_rules! bounded {
    ($($(#[$doc:meta])* $name:ident($min:literal, $max:literal)),* $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize, JsonSchema)]
        #[serde(transparent)]
        pub struct $name(#[schemars(range(min = $min, max = $max))] pub f64);
    )*};
}

bounded! {
    /// Réglage de -100 à 100, neutre à 0.
    Percent(-100.0, 100.0),
    /// Exposition en EV.
    ExposureEv(-5.0, 5.0),
    /// Plafond de l'exposition automatique, en EV.
    AutoExposureEv(0.0, 2.0),
    /// Température en kelvins, RAW seulement.
    Kelvin(2000.0, 15000.0),
    /// Rayon de netteté en pixels.
    RadiusPx(0.3, 4.0),
    /// Angle en degrés.
    Degrees(-180.0, 180.0),
    /// Teinte sur le cercle, en degrés.
    HueDegrees(0.0, 360.0),
    /// Saturation d'un virage partiel.
    ToneSaturation(0.0, 100.0),
    /// Poids d'un canal en noir et blanc.
    ChannelWeight(-2.0, 2.0),
}

/// Point d'une courbe : `[x, y]`, entre 0 et 1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CurvePoint(pub [f64; 2]);

impl JsonSchema for CurvePoint {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "CurvePoint".into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "array",
            "items": { "type": "number", "minimum": 0, "maximum": 1 },
            "minItems": 2,
            "maxItems": 2,
            "description": "Point d'une courbe : `[x, y]`, entre 0 et 1."
        })
    }
}

/// Courbe : de 2 à 32 points, x strictement croissants.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Curve(#[schemars(length(min = 2, max = 32))] pub Vec<CurvePoint>);

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HslBand {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hue: Option<Degrees>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saturation: Option<Percent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub luminance: Option<Percent>,
}

/// Huit secteurs de couleur.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Hsl {
    pub red: HslBand,
    pub orange: HslBand,
    pub yellow: HslBand,
    pub green: HslBand,
    pub aqua: HslBand,
    pub blue: HslBand,
    pub purple: HslBand,
    pub magenta: HslBand,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToneTint {
    pub hue: HueDegrees,
    pub saturation: ToneSaturation,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SplitTone {
    pub shadows: ToneTint,
    pub highlights: ToneTint,
    pub balance: Percent,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Monochrome {
    pub red: ChannelWeight,
    pub green: ChannelWeight,
    pub blue: ChannelWeight,
}

/// Recadrage en fractions de l'image redressée.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CropRect {
    pub x: Unit,
    pub y: Unit,
    pub width: Unit,
    pub height: Unit,
}

/// Grain créatif. La graine rend le résultat reproductible.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Grain {
    pub amount: Unit,
    pub seed: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LutUse {
    pub profile_id: ColorProfileId,
    pub amount: Unit,
}

/// Redressement des lignes fuyantes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Perspective {
    #[schemars(range(min = -100.0, max = 100.0))]
    pub vertical: f64,
    #[schemars(range(min = -100.0, max = 100.0))]
    pub horizontal: f64,
}

/// Position dans l'image redressée, de 0 à 1 sur chaque côté.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Position(pub [f64; 2]);

impl JsonSchema for Position {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Position".into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        // Un trait peut commencer un peu en dehors de la photo.
        json_schema!({
            "type": "array",
            "items": { "type": "number", "minimum": -1, "maximum": 2 },
            "minItems": 2,
            "maxItems": 2,
            "description": "Position dans l'image redressée, de 0 à 1 sur chaque côté."
        })
    }
}

/// Trait de pinceau. Le rayon est une fraction du grand côté.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    #[schemars(length(min = 1, max = 2000))]
    pub points: Vec<Position>,
    #[schemars(range(min = 0.0005, max = 0.5))]
    pub radius: f64,
    /// Part du rayon où l'effet s'efface.
    pub feather: Unit,
    pub erase: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MaskShape {
    Brush {
        #[schemars(length(min = 1, max = 200))]
        strokes: Vec<Stroke>,
    },
    /// Plein avant `from`, nul après `to`.
    Linear { from: Position, to: Position },
    /// Ellipse : rayons en fraction du grand côté.
    Radial {
        center: Position,
        #[schemars(range(min = 0.001, max = 2.0))]
        radius_x: f64,
        #[schemars(range(min = 0.001, max = 2.0))]
        radius_y: f64,
        angle: Degrees,
        feather: Unit,
    },
}

/// Lumière et couleur d'une zone : classe A seulement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LocalAdjustments {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exposure_ev: Option<ExposureEv>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contrast: Option<Percent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub highlights: Option<Percent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadows: Option<Percent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature_shift: Option<Percent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tint: Option<Percent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saturation: Option<Percent>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mask {
    pub shape: MaskShape,
    pub invert: bool,
    /// Masque gardé mais sans effet.
    pub disabled: bool,
    pub adjustments: LocalAdjustments,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Masks(#[schemars(length(min = 1, max = 16))] pub Vec<Mask>);

macro_rules! adjustments {
    ($($(#[$doc:meta])* $field:ident: $ty:ty),* $(,)?) => {
        /// Réglages non destructifs. Un champ absent est neutre.
        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
        #[serde(deny_unknown_fields)]
        pub struct Adjustments {$(
            $(#[$doc])*
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub $field: Option<$ty>,
        )*}
    };
}

adjustments! {
    exposure_ev: ExposureEv,
    auto_exposure_max_ev: AutoExposureEv,
    /// RAW seulement.
    temperature_kelvin: Kelvin,
    /// Images déjà développées : décalage relatif, neutre à 0.
    temperature_shift: Percent,
    tint: Percent,
    contrast: Percent,
    highlights: Percent,
    shadows: Percent,
    whites: Percent,
    blacks: Percent,
    saturation: Percent,
    vibrance: Percent,
    curve_luma: Curve,
    curve_red: Curve,
    curve_green: Curve,
    curve_blue: Curve,
    hsl: Hsl,
    split_tone: SplitTone,
    monochrome: Monochrome,
    lut: LutUse,
    sharpen_amount: Unit,
    sharpen_radius_px: RadiusPx,
    sharpen_threshold: Unit,
    denoise_luma: Unit,
    denoise_chroma: Unit,
    deblock: Unit,
    deblur: Unit,
    local_contrast: Percent,
    dehaze: Unit,
    vignette: Unit,
    grain: Grain,
    hot_pixels: bool,
    chromatic_aberration: bool,
    crop: CropRect,
    rotation_deg: Degrees,
    flip_horizontal: bool,
    perspective: Perspective,
    masks: Masks,
}

impl Adjustments {
    pub fn problems(&self, at: &str) -> Vec<Problem> {
        let mut out = Vec::new();
        let curves = [
            ("curve_luma", &self.curve_luma),
            ("curve_red", &self.curve_red),
            ("curve_green", &self.curve_green),
            ("curve_blue", &self.curve_blue),
        ];
        for (name, curve) in curves {
            let Some(Curve(points)) = curve else { continue };
            if points.windows(2).any(|w| w[0].0[0] >= w[1].0[0]) {
                let m = "les x d'une courbe doivent être strictement croissants";
                out.push(Problem::new(format!("{at}/{name}"), m));
            }
        }
        if let Some(c) = self.crop {
            let (w, h) = (c.width.0, c.height.0);
            // Tolérance d'arrondi : bien inférieure à un pixel.
            let outside = c.x.0 + w > 1.0 + 1e-9 || c.y.0 + h > 1.0 + 1e-9;
            if w <= 0.0 || h <= 0.0 || outside {
                let m = "le recadrage doit être non vide et rester dans l'image";
                out.push(Problem::new(format!("{at}/crop"), m));
            }
        }
        if self.temperature_kelvin.is_some() && self.temperature_shift.is_some() {
            let m = "température absolue et décalage relatif s'excluent";
            out.push(Problem::new(format!("{at}/temperature_shift"), m));
        }
        out
    }
}
