//! Lumière et couleur, pixel par pixel (classe A du doc 19).
//!
//! Tout part de la lumière linéaire sRGB non bornée et y revient. Un réglage
//! neutre ne fait rien : les étapes inutiles sont absentes, pas approchées.

use tp_protocol::adjustments::{Adjustments, Curve, Hsl, HslBand, LocalAdjustments};

use crate::color::{decode, encode};
use crate::lut::Lut;

pub type Rgb = [f32; 3];
type Matrix = [[f32; 3]; 3];

/// Luminance relative d'une couleur linéaire sRGB.
pub fn luminance(c: Rgb) -> f32 {
    0.212_639 * c[0] + 0.715_168_7 * c[1] + 0.072_192_3 * c[2]
}

fn multiply(m: &Matrix, c: Rgb) -> Rgb {
    m.map(|r| r[0] * c[0] + r[1] * c[1] + r[2] * c[2])
}

/// OKLab (Björn Ottosson, domaine public), prolongé aux couleurs hors sRGB.
pub fn to_oklab(c: Rgb) -> Rgb {
    let lms = multiply(
        &[
            [0.412_221_46, 0.536_332_55, 0.051_445_995],
            [0.211_903_5, 0.680_699_5, 0.107_396_96],
            [0.088_302_46, 0.281_718_85, 0.629_978_7],
        ],
        c,
    )
    .map(f32::cbrt);
    multiply(
        &[
            [0.210_454_26, 0.793_617_8, -0.004_072_047],
            [1.977_998_5, -2.428_592_2, 0.450_593_7],
            [0.025_904_037, 0.782_771_77, -0.808_675_77],
        ],
        lms,
    )
}

pub fn from_oklab(c: Rgb) -> Rgb {
    let lms = multiply(
        &[
            [1.0, 0.396_337_78, 0.215_803_76],
            [1.0, -0.105_561_346, -0.063_854_17],
            [1.0, -0.089_484_18, -1.291_485_5],
        ],
        c,
    )
    .map(|v| v * v * v);
    multiply(
        &[
            [4.076_741_7, -3.307_711_6, 0.230_969_94],
            [-1.268_438, 2.609_757_4, -0.341_319_4],
            [-0.004_196_086_3, -0.703_418_6, 1.707_614_7],
        ],
        lms,
    )
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Courbe d'un axe, dans le domaine perçu. Droite prolongée hors de 0–1.
struct Tone(Vec<f32>);

const STEPS: usize = 4096;

impl Tone {
    fn new(f: impl Fn(f64) -> f64) -> Self {
        Self(
            (0..=STEPS)
                .map(|i| f(i as f64 / STEPS as f64) as f32)
                .collect(),
        )
    }

    fn at(&self, x: f32) -> f32 {
        let last = STEPS as f32;
        let p = x * last;
        if p <= 0.0 {
            return self.0[0] + (self.0[1] - self.0[0]) * p;
        }
        if p >= last {
            return self.0[STEPS] + (self.0[STEPS] - self.0[STEPS - 1]) * (p - last);
        }
        let i = p as usize;
        self.0[i] + (self.0[i + 1] - self.0[i]) * (p - i as f32)
    }
}

/// Courbe passant par les points, sans dépassement entre eux (Fritsch et Carlson).
pub fn curve(points: &Curve, x: f64) -> f64 {
    let p: Vec<[f64; 2]> = points.0.iter().map(|p| p.0).collect();
    let n = p.len();
    if n == 0 {
        return x;
    }
    if x <= p[0][0] {
        return p[0][1];
    }
    if x >= p[n - 1][0] {
        return p[n - 1][1];
    }
    let slope = |i: usize| (p[i + 1][1] - p[i][1]) / (p[i + 1][0] - p[i][0]);
    let tangent = |i: usize| {
        if i == 0 {
            slope(0)
        } else if i == n - 1 {
            slope(n - 2)
        } else {
            let (a, b) = (slope(i - 1), slope(i));
            if a * b <= 0.0 {
                0.0
            } else {
                // Moyenne harmonique pondérée : jamais plus raide que trois fois un voisin.
                let (h0, h1) = (p[i][0] - p[i - 1][0], p[i + 1][0] - p[i][0]);
                let (w0, w1) = (2.0 * h1 + h0, h1 + 2.0 * h0);
                (w0 + w1) / (w0 / a + w1 / b)
            }
        }
    };
    let i = (0..n - 1).find(|&i| x < p[i + 1][0]).unwrap_or(n - 2);
    let h = p[i + 1][0] - p[i][0];
    let t = (x - p[i][0]) / h;
    let (t2, t3) = (t * t, t * t * t);
    p[i][1] * (2.0 * t3 - 3.0 * t2 + 1.0)
        + h * tangent(i) * (t3 - 2.0 * t2 + t)
        + p[i + 1][1] * (3.0 * t2 - 2.0 * t3)
        + h * tangent(i + 1) * (t3 - t2)
}

/// Réglages de lumière, de -1 à 1.
#[derive(Clone, Copy, Default, PartialEq)]
struct Shape {
    contrast: f64,
    highlights: f64,
    shadows: f64,
    whites: f64,
    blacks: f64,
}

impl Shape {
    fn at(self, x: f64) -> f64 {
        // Chaque étape monte toujours : leur suite aussi, quels que soient les réglages.
        let bump = |x: f64, power: [i32; 2]| {
            let x = x.clamp(0.0, 1.0);
            0.1 * 256.0 / 27.0 * x.powi(power[0]) * (1.0 - x).powi(power[1])
        };
        let mut e = x + 0.12 * self.whites * x.powi(3) + 0.08 * self.blacks * (1.0 - x).powi(3);
        e += self.shadows * bump(e, [1, 3]);
        e += self.highlights * bump(e, [3, 1]);
        let turn = 2.0 * std::f64::consts::PI;
        e - self.contrast * 0.7 / turn * (turn * e.clamp(0.0, 1.0)).sin()
    }
}

/// Change la luminosité sans changer la teinte.
struct Light {
    tone: Tone,
}

impl Light {
    fn apply(&self, c: Rgb) -> Rgb {
        const TINY: f32 = 5e-4;
        let from = luminance(c).max(0.0);
        let to = decode(self.tone.at(encode(from)));
        let k = ((to + TINY) / (from + TINY)).max(0.0);
        c.map(|v| (v + TINY) * k - TINY)
    }
}

/// Blanc d'une lumière, en coordonnées xy : corps noir (Krystek 1985), puis écart
/// perpendiculaire vers le vert ou le magenta.
fn white(mired: f64, tint: f64) -> [f64; 2] {
    let uv = |mired: f64| {
        let t = 1e6 / mired.clamp(40.0, 600.0);
        let u = (0.860_117_757 + 1.541_182_54e-4 * t + 1.286_412_12e-7 * t * t)
            / (1.0 + 8.424_202_35e-4 * t + 7.081_451_63e-7 * t * t);
        let v = (0.317_398_726 + 4.228_062_45e-5 * t + 4.204_816_91e-8 * t * t)
            / (1.0 - 2.897_418_16e-5 * t + 1.614_560_53e-7 * t * t);
        [u, v]
    };
    let ([u, v], [u2, v2]) = (uv(mired), uv(mired + 1.0));
    let (du, dv) = (u2 - u, v2 - v);
    let n = du.hypot(dv).max(1e-12);
    // Vers le magenta : sous la courbe des corps noirs.
    let (u, v) = (u + dv / n * tint * 0.03, v - du / n * tint * 0.03);
    let d = 2.0 * u - 8.0 * v + 4.0;
    [3.0 * u / d, 2.0 * v / d]
}

type Matrix64 = [[f64; 3]; 3];

fn product(a: &Matrix64, b: &Matrix64) -> Matrix64 {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

const SRGB_TO_XYZ: Matrix64 = [
    [0.412_390_799, 0.357_584_339, 0.180_480_788],
    [0.212_639_006, 0.715_168_679, 0.072_192_315],
    [0.019_330_819, 0.119_194_780, 0.950_532_152],
];
const XYZ_TO_SRGB: Matrix64 = [
    [3.240_969_942, -1.537_383_178, -0.498_610_760],
    [-0.969_243_636, 1.875_967_502, 0.041_555_057],
    [0.055_630_080, -0.203_976_959, 1.056_971_514],
];
const BRADFORD: Matrix64 = [
    [0.8951, 0.2664, -0.1614],
    [-0.7502, 1.7135, 0.0367],
    [0.0389, -0.0685, 1.0296],
];
const BRADFORD_BACK: Matrix64 = [
    [0.986_992_9, -0.147_054_3, 0.159_962_7],
    [0.432_305_3, 0.518_360_3, 0.049_291_2],
    [-0.008_528_7, 0.040_042_8, 0.968_486_7],
];

/// Fait passer une image d'une lumière à une autre, en sRGB linéaire.
fn adapt(from: [f64; 2], to: [f64; 2]) -> Matrix {
    let cone = |[x, y]: [f64; 2]| {
        let xyz = [x / y, 1.0, (1.0 - x - y) / y];
        BRADFORD.map(|r| r[0] * xyz[0] + r[1] * xyz[1] + r[2] * xyz[2])
    };
    let (a, b) = (cone(from), cone(to));
    let scale: Matrix64 =
        std::array::from_fn(|i| std::array::from_fn(|j| if i == j { b[i] / a[i] } else { 0.0 }));
    let m = product(&BRADFORD_BACK, &product(&scale, &BRADFORD));
    let m = product(&XYZ_TO_SRGB, &product(&m, &SRGB_TO_XYZ));
    m.map(|r| r.map(|v| v as f32))
}

/// Lumière supposée d'une image déjà développée.
const NEUTRAL_MIRED: f64 = 1e6 / 6504.0;

/// `shift` et `tint` de -1 à 1. Positif : plus chaud, plus magenta.
fn balance(shift: f64, tint: f64) -> Matrix {
    adapt(
        white(NEUTRAL_MIRED, 0.0),
        white(NEUTRAL_MIRED + 90.0 * shift, tint),
    )
}

/// `shot` : lumière notée par l'appareil. `wanted` : lumière choisie, en kelvins.
fn develop(shot: f64, wanted: f64, tint: f64) -> Matrix {
    // Dire que la lumière était plus froide réchauffe l'image, et inversement.
    let delta = 1e6 / shot - 1e6 / wanted;
    adapt(
        white(NEUTRAL_MIRED, 0.0),
        white(NEUTRAL_MIRED + delta, tint),
    )
}

/// Centres des huit secteurs, en degrés sur le cercle OKLCh.
const SECTORS: [f32; 8] = [29.0, 58.0, 105.0, 143.0, 195.0, 260.0, 302.0, 345.0];

struct Mixer {
    /// Teinte en radians, saturation, luminosité.
    bands: [Rgb; 8],
}

impl Mixer {
    fn new(h: &Hsl) -> Option<Self> {
        let all = [
            h.red, h.orange, h.yellow, h.green, h.aqua, h.blue, h.purple, h.magenta,
        ];
        let part = |p: Option<f64>, by: f64| p.map_or(0.0, |v| v / by) as f32;
        let bands = all.map(|b: HslBand| {
            [
                part(b.hue.map(|v| v.0.to_radians()), 1.0),
                part(b.saturation.map(|v| v.0), 100.0),
                part(b.luminance.map(|v| v.0), 100.0),
            ]
        });
        bands
            .iter()
            .flatten()
            .any(|v| *v != 0.0)
            .then_some(Self { bands })
    }

    fn at(&self, degrees: f32) -> Rgb {
        let i = SECTORS.iter().rposition(|s| degrees >= *s).unwrap_or(7);
        let (a, b) = (SECTORS[i], SECTORS[(i + 1) % 8]);
        let span = (b - a).rem_euclid(360.0);
        let t = smooth((degrees - a).rem_euclid(360.0) / span);
        let (p, q) = (self.bands[i], self.bands[(i + 1) % 8]);
        std::array::from_fn(|c| p[c] + (q[c] - p[c]) * t)
    }
}

/// Réglages de couleur qui se calculent en OKLCh.
#[derive(Default)]
struct Chroma {
    saturation: f32,
    vibrance: f32,
    mixer: Option<Mixer>,
}

impl Chroma {
    fn new(saturation: f64, vibrance: f64, hsl: Option<&Hsl>) -> Option<Self> {
        let me = Self {
            saturation: saturation as f32,
            vibrance: vibrance as f32,
            mixer: hsl.and_then(Mixer::new),
        };
        (me.saturation != 0.0 || me.vibrance != 0.0 || me.mixer.is_some()).then_some(me)
    }

    fn apply(&self, c: Rgb) -> Rgb {
        let [mut l, a, b] = to_oklab(c);
        let chroma = a.hypot(b);
        if chroma < 1e-6 {
            return c;
        }
        let mut hue = b.atan2(a);
        let degrees = hue.to_degrees().rem_euclid(360.0);
        let mut k = 1.0 + self.saturation;
        if self.vibrance != 0.0 {
            // Les couleurs déjà vives et les teintes de peau bougent moins.
            let skin = smooth(1.0 - (degrees - 55.0).abs() / 40.0);
            k *= 1.0 + self.vibrance * (1.0 - (chroma / 0.25).min(1.0)) * (1.0 - 0.6 * skin);
        }
        if let Some(m) = &self.mixer {
            // Un gris n'a pas de teinte : il ne change pas.
            let part = smooth(chroma / 0.04);
            let [turn, saturation, light] = m.at(degrees);
            hue += turn * part;
            k *= 1.0 + saturation * part;
            l *= 1.0 + 0.4 * light * part;
        }
        let chroma = chroma * k.max(0.0);
        from_oklab([l, chroma * hue.cos(), chroma * hue.sin()])
    }
}

struct Split {
    shadows: [f32; 2],
    highlights: [f32; 2],
    pivot: f32,
}

impl Split {
    fn apply(&self, c: Rgb) -> Rgb {
        let [l, a, b] = to_oklab(c);
        let t = smooth((l - self.pivot + 0.5).clamp(0.0, 1.0));
        // Le noir et le blanc purs restent neutres.
        let room = (4.0 * l * (1.0 - l)).clamp(0.0, 1.0);
        let mix = |i: usize| (self.shadows[i] * (1.0 - t) + self.highlights[i] * t) * room;
        from_oklab([l, a + mix(0), b + mix(1)])
    }
}

/// Partie commune aux réglages de toute l'image et à ceux d'un masque.
#[derive(Default)]
pub struct Grade {
    gain: Option<Matrix>,
    light: Option<Light>,
    curves: Option<[Tone; 3]>,
    chroma: Option<Chroma>,
}

impl Grade {
    pub fn is_neutral(&self) -> bool {
        self.gain.is_none()
            && self.light.is_none()
            && self.curves.is_none()
            && self.chroma.is_none()
    }

    pub fn apply(&self, mut c: Rgb) -> Rgb {
        if let Some(m) = &self.gain {
            c = multiply(m, c);
        }
        if let Some(l) = &self.light {
            c = l.apply(c);
        }
        if let Some(t) = &self.curves {
            c = std::array::from_fn(|i| decode(t[i].at(encode(c[i]))));
        }
        if let Some(s) = &self.chroma {
            c = s.apply(c);
        }
        c
    }

    pub fn local(a: &LocalAdjustments) -> Self {
        let of = |p: Option<tp_protocol::adjustments::Percent>| p.map_or(0.0, |v| v.0 / 100.0);
        let shape = Shape {
            contrast: of(a.contrast),
            highlights: of(a.highlights),
            shadows: of(a.shadows),
            ..Shape::default()
        };
        Self {
            gain: gain(
                a.exposure_ev.map_or(0.0, |v| v.0),
                (of(a.temperature_shift), of(a.tint)),
                None,
            ),
            light: light(shape, None),
            curves: None,
            chroma: Chroma::new(of(a.saturation), 0.0, None),
        }
    }
}

/// `raw` : lumière notée par l'appareil et lumière choisie.
fn gain(ev: f64, (shift, tint): (f64, f64), raw: Option<(f64, f64)>) -> Option<Matrix> {
    let m = match raw {
        Some((shot, wanted)) if shot != wanted || tint != 0.0 => Some(develop(shot, wanted, tint)),
        None if shift != 0.0 || tint != 0.0 => Some(balance(shift, tint)),
        _ => None,
    };
    let k = ev.exp2() as f32;
    match m {
        Some(m) => Some(m.map(|r| r.map(|v| v * k))),
        None if ev != 0.0 => Some([[k, 0.0, 0.0], [0.0, k, 0.0], [0.0, 0.0, k]]),
        None => None,
    }
}

fn light(shape: Shape, points: Option<&Curve>) -> Option<Light> {
    if shape == Shape::default() && points.is_none() {
        return None;
    }
    let tone = Tone::new(|x| {
        let y = shape.at(x);
        points.map_or(y, |c| curve(c, y.clamp(0.0, 1.0)) + (y - y.clamp(0.0, 1.0)))
    });
    Some(Light { tone })
}

/// Fin du traitement : noir et blanc, virage, table de couleurs.
#[derive(Default)]
pub struct Look {
    mono: Option<Rgb>,
    split: Option<Split>,
    lut: Option<(Lut, f32)>,
}

impl Look {
    pub fn is_neutral(&self) -> bool {
        self.mono.is_none() && self.split.is_none() && self.lut.is_none()
    }

    pub fn apply(&self, mut c: Rgb) -> Rgb {
        if let Some(w) = self.mono {
            c = [w[0] * c[0] + w[1] * c[1] + w[2] * c[2]; 3];
        }
        if let Some(s) = &self.split {
            c = s.apply(c);
        }
        if let Some((lut, amount)) = &self.lut {
            let from = c.map(encode);
            let to = lut.at(from);
            c = std::array::from_fn(|i| decode(from[i] + (to[i] - from[i]) * amount));
        }
        c
    }
}

/// Ce que les réglages supposent connu de la photo.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shot {
    /// Température notée par l'appareil : RAW seulement.
    pub kelvin: Option<f64>,
    /// Luminance moyenne, pour l'exposition automatique.
    pub mean: Option<f32>,
}

/// Exposition automatique : ramène la moyenne vers un gris moyen, sans dépasser `max`.
pub fn auto_exposure(mean: f32, max: f64) -> f64 {
    let wanted = (0.18 / f64::from(mean.max(1e-4))).log2() * 0.6;
    wanted.clamp(-max, max)
}

pub fn grade(a: &Adjustments, shot: Shot) -> Grade {
    let of = |p: Option<tp_protocol::adjustments::Percent>| p.map_or(0.0, |v| v.0 / 100.0);
    let auto = a.auto_exposure_max_ev.zip(shot.mean);
    let ev =
        a.exposure_ev.map_or(0.0, |v| v.0) + auto.map_or(0.0, |(max, m)| auto_exposure(m, max.0));
    let raw = shot
        .kelvin
        .map(|k| (k, a.temperature_kelvin.map_or(k, |v| v.0)));
    let shape = Shape {
        contrast: of(a.contrast),
        highlights: of(a.highlights),
        shadows: of(a.shadows),
        whites: of(a.whites),
        blacks: of(a.blacks),
    };
    let channel = [&a.curve_red, &a.curve_green, &a.curve_blue];
    let curves = channel
        .iter()
        .any(|c| c.is_some())
        .then(|| channel.map(|c| Tone::new(|x| c.as_ref().map_or(x, |c| curve(c, x)))));
    Grade {
        gain: gain(ev, (of(a.temperature_shift), of(a.tint)), raw),
        light: light(shape, a.curve_luma.as_ref()),
        curves,
        chroma: Chroma::new(of(a.saturation), of(a.vibrance), a.hsl.as_ref()),
    }
}

/// `lut` : table déjà lue et contrôlée, si la recette en utilise une.
pub fn look(a: &Adjustments, lut: Option<Lut>) -> Look {
    let tint = |t: tp_protocol::adjustments::ToneTint| {
        let (s, c) = (t.hue.0 as f32).to_radians().sin_cos();
        let r = t.saturation.0 as f32 / 100.0 * 0.1;
        [r * c, r * s]
    };
    Look {
        mono: a
            .monochrome
            .map(|m| [m.red.0 as f32, m.green.0 as f32, m.blue.0 as f32]),
        split: a
            .split_tone
            .filter(|s| s.shadows.saturation.0 + s.highlights.saturation.0 > 0.0)
            .map(|s| Split {
                shadows: tint(s.shadows),
                highlights: tint(s.highlights),
                pivot: 0.5 + s.balance.0 as f32 / 100.0 * 0.4,
            }),
        lut: a
            .lut
            .as_ref()
            .and_then(|u| Some((lut?, u.amount.0 as f32)))
            .filter(|(_, amount)| *amount > 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn graded(a: serde_json::Value, c: Rgb) -> Rgb {
        let a: Adjustments = serde_json::from_value(a).unwrap();
        look(&a, None).apply(grade(&a, Shot::default()).apply(c))
    }

    fn near(a: Rgb, b: Rgb, gap: f32) {
        let ok = a.iter().zip(b).all(|(a, b)| (a - b).abs() <= gap);
        assert!(ok, "{a:?} au lieu de {b:?}");
    }

    #[test]
    fn neutral_settings_have_no_step_at_all() {
        let a: Adjustments = serde_json::from_value(json!({
            "contrast": 0, "saturation": 0, "exposure_ev": 0, "hsl": {}, "tint": 0
        }))
        .unwrap();
        assert!(grade(&a, Shot::default()).is_neutral() && look(&a, None).is_neutral());
    }

    #[test]
    fn exposure_doubles_light_and_grey_stays_grey() {
        near(
            graded(json!({"exposure_ev": 1}), [0.1, 0.2, 0.4]),
            [0.2, 0.4, 0.8],
            1e-6,
        );
        for key in [
            "contrast",
            "highlights",
            "shadows",
            "whites",
            "blacks",
            "saturation",
        ] {
            for v in [-100, 100] {
                let [r, g, b] = graded(json!({ key: v }), [0.18; 3]);
                assert!((r - g).abs() < 1e-4 && (g - b).abs() < 1e-4, "{key} {v}");
            }
        }
    }

    #[test]
    fn every_light_setting_keeps_the_order_of_greys() {
        for all in 0..243 {
            let v = |i: u32| f64::from(all / 3u32.pow(i) % 3) - 1.0;
            let s = Shape {
                contrast: v(0),
                highlights: v(1),
                shadows: v(2),
                whites: v(3),
                blacks: v(4),
            };
            let mut last = f64::NEG_INFINITY;
            for i in 0..=1000 {
                let y = s.at(f64::from(i) / 1000.0);
                assert!(y >= last - 1e-9, "réglage {all}, position {i}");
                last = y;
            }
        }
    }

    #[test]
    fn colours_survive_oklab_and_keep_their_hue_when_light_changes() {
        for c in [[0.9, 0.2, 0.1], [-0.05, 0.4, 1.3], [0.02, 0.02, 0.02]] {
            near(from_oklab(to_oklab(c)), c, 2e-5);
        }
        let hue = |c: Rgb| {
            let [_, a, b] = to_oklab(c);
            b.atan2(a).to_degrees()
        };
        let skin = [0.45, 0.24, 0.16];
        let lifted = graded(json!({"shadows": 60, "contrast": 30}), skin);
        assert!((hue(lifted) - hue(skin)).abs() < 3.0);
    }

    #[test]
    fn warmer_adds_red_and_removes_blue_at_equal_brightness() {
        let c = graded(json!({"temperature_shift": 50}), [0.5; 3]);
        assert!(c[0] > 0.52 && c[2] < 0.42, "{c:?}");
        assert!((luminance(c) - 0.5).abs() < 0.01);
        let c = graded(json!({"tint": 50}), [0.5; 3]);
        assert!(c[1] < c[0] && c[1] < c[2], "{c:?}");
    }

    #[test]
    fn a_raw_keeps_its_own_light_until_another_is_chosen() {
        let a = |v| serde_json::from_value::<Adjustments>(v).unwrap();
        let shot = Shot {
            kelvin: Some(5200.0),
            mean: None,
        };
        assert!(grade(&a(json!({})), shot).is_neutral());
        assert!(grade(&a(json!({"temperature_kelvin": 5200})), shot).is_neutral());
        let c = grade(&a(json!({"temperature_kelvin": 7500})), shot).apply([0.5; 3]);
        assert!(
            c[0] > c[2],
            "une lumière dite plus froide réchauffe : {c:?}"
        );
    }

    #[test]
    fn curves_pass_through_their_points_without_waves() {
        let c: Curve =
            serde_json::from_value(json!([[0, 0], [0.25, 0.2], [0.75, 0.85], [1, 1]])).unwrap();
        for p in &c.0 {
            assert!((curve(&c, p.0[0]) - p.0[1]).abs() < 1e-12);
        }
        let mut last = -1.0;
        for i in 0..=500 {
            let y = curve(&c, f64::from(i) / 500.0);
            assert!(y >= last);
            last = y;
        }
        let v = graded(json!({"curve_luma": [[0, 0], [1, 1]]}), [0.3, 0.2, 0.1]);
        near(v, [0.3, 0.2, 0.1], 1e-4);
    }

    #[test]
    fn saturation_mixer_and_mono() {
        let red = [0.6, 0.05, 0.04];
        let [r, g, b] = graded(json!({"saturation": -100}), red);
        assert!((r - g).abs() < 1e-4 && (g - b).abs() < 1e-4);
        let blue = [0.05, 0.1, 0.6];
        let only_red = json!({"hsl": {"red": {"saturation": -80}}});
        near(graded(only_red.clone(), blue), blue, 0.02);
        let c = graded(only_red, red);
        assert!(c[0] - c[1] < 0.35, "{c:?}");
        let mono = graded(
            json!({"monochrome": {"red": 0, "green": 1, "blue": 0}}),
            red,
        );
        assert_eq!(mono, [0.05; 3]);
    }
}
