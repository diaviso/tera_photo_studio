//! Balance des blancs : passer d'une lumière à une autre, et trouver celle qui rend
//! gris un point choisi dans la photo.

use crate::geometry::Rect;
use crate::raster::Rows;
use crate::tone::Rgb;
use crate::{Error, Result};

pub(crate) type Matrix = [[f32; 3]; 3];
type Matrix64 = [[f64; 3]; 3];

fn times(m: &Matrix64, v: [f64; 3]) -> [f64; 3] {
    m.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2])
}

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

/// Écart le plus grand vers le vert ou le magenta, en coordonnées uv (CIE 1960).
const TINT: f64 = 0.03;

/// Corps noir (Krystek 1985) en uv, et direction du magenta : sous la courbe.
fn locus(mired: f64) -> ([f64; 2], [f64; 2]) {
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
    ([u, v], [dv / n, -du / n])
}

/// Blanc d'une lumière, en coordonnées xy. `tint` de -1 à 1, positif vers le magenta.
fn white(mired: f64, tint: f64) -> [f64; 2] {
    let ([u, v], [a, b]) = locus(mired);
    let (u, v) = (u + a * tint * TINT, v + b * tint * TINT);
    let d = 2.0 * u - 8.0 * v + 4.0;
    [3.0 * u / d, 2.0 * v / d]
}

fn cone([x, y]: [f64; 2]) -> [f64; 3] {
    times(&BRADFORD, [x / y, 1.0, (1.0 - x - y) / y])
}

/// Fait passer une image d'une lumière à une autre, en sRGB linéaire.
fn adapt(from: [f64; 2], to: [f64; 2]) -> Matrix64 {
    let (a, b) = (cone(from), cone(to));
    let scale: Matrix64 =
        std::array::from_fn(|i| std::array::from_fn(|j| if i == j { b[i] / a[i] } else { 0.0 }));
    let m = product(&BRADFORD_BACK, &product(&scale, &BRADFORD));
    product(&XYZ_TO_SRGB, &product(&m, &SRGB_TO_XYZ))
}

/// Lumière supposée d'une image déjà développée.
const NEUTRAL_MIRED: f64 = 1e6 / 6504.0;
/// Écart de lumière du réglage de température à 100.
const REACH: f64 = 90.0;
/// Températures que l'on peut choisir pour un RAW.
const KELVIN: [f64; 2] = [2000.0, 15_000.0];

fn towards(mired: f64, tint: f64) -> Matrix64 {
    adapt(white(NEUTRAL_MIRED, 0.0), white(mired, tint))
}

fn short(m: Matrix64) -> Matrix {
    m.map(|r| r.map(|v| v as f32))
}

/// `shift` et `tint` de -1 à 1. Positif : plus chaud, plus magenta.
pub(crate) fn balance(shift: f64, tint: f64) -> Matrix {
    short(towards(NEUTRAL_MIRED + REACH * shift, tint))
}

/// `shot` : lumière notée par l'appareil. `wanted` : lumière choisie, en kelvins.
pub(crate) fn develop(shot: f64, wanted: f64, tint: f64) -> Matrix {
    // Dire que la lumière était plus froide réchauffe l'image, et inversement.
    let delta = 1e6 / shot - 1e6 / wanted;
    short(towards(NEUTRAL_MIRED + delta, tint))
}

/// Réglages qui rendent gris un point de la photo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Neutral {
    /// Lumière à choisir, en kelvins ; RAW seulement.
    pub kelvin: Option<f64>,
    /// Écart de température, de -100 à 100, pour une photo déjà développée.
    pub shift: Option<f64>,
    /// De -100 à 100.
    pub tint: f64,
    /// Faux si les réglages ne vont pas assez loin : le point reste coloré.
    pub complete: bool,
}

/// Cherche les réglages qui rendent gris la couleur `c` de la photo, avant toute retouche.
/// `shot` : lumière notée par l'appareil, pour un RAW. Rien si `c` n'est pas une couleur
/// réelle.
pub fn neutral(c: Rgb, shot: Option<f64>) -> Option<Neutral> {
    let seen = times(&BRADFORD, times(&SRGB_TO_XYZ, c.map(f64::from)));
    let grey = times(&BRADFORD, times(&SRGB_TO_XYZ, [1.0; 3]));
    if seen.iter().any(|v| !v.is_finite() || *v <= 1e-6) {
        return None;
    }
    // La lumière d'arrivée doit défaire exactement la dominante du point.
    let from = cone(white(NEUTRAL_MIRED, 0.0));
    let to: [f64; 3] = std::array::from_fn(|i| from[i] * grey[i] / seen[i]);
    let [x, y, z] = times(&BRADFORD_BACK, to);
    let d = x + 15.0 * y + 3.0 * z;
    if d <= 0.0 {
        return None;
    }
    let (u, v) = (4.0 * x / d, 6.0 * y / d);
    let (low, high) = match shot {
        Some(s) => {
            let at = |k: f64| NEUTRAL_MIRED + 1e6 / s - 1e6 / k;
            (at(KELVIN[0]).max(40.0), at(KELVIN[1]).min(599.0))
        }
        None => (NEUTRAL_MIRED - REACH, NEUTRAL_MIRED + REACH),
    };
    let gap = |m: f64| {
        let ([a, b], _) = locus(m);
        (u - a).hypot(v - b)
    };
    // Point le plus proche sur la courbe : à un mired près, puis finement.
    let steps = (high - low).max(1.0).ceil() as u32;
    let place = |i: u32| low + (high - low) * f64::from(i) / f64::from(steps);
    let near = (0..=steps).min_by(|a, b| gap(place(*a)).total_cmp(&gap(place(*b))))?;
    let (mut a, mut b) = (place(near.saturating_sub(1)), place((near + 1).min(steps)));
    for _ in 0..60 {
        let (p, q) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
        if gap(p) <= gap(q) { b = q } else { a = p }
    }
    let mired = (a + b) / 2.0;
    let ([u0, v0], [nu, nv]) = locus(mired);
    let tint = ((u - u0) * nu + (v - v0) * nv) / TINT;
    let tenth = |v: f64| (v * 10.0).round() / 10.0;
    let tint = tenth(tint.clamp(-1.0, 1.0) * 100.0);
    let (kelvin, shift, mired) = match shot {
        Some(s) => {
            let k = 1e6 / (1e6 / s - (mired - NEUTRAL_MIRED));
            let k = k.round().clamp(KELVIN[0], KELVIN[1]);
            (Some(k), None, NEUTRAL_MIRED + 1e6 / s - 1e6 / k)
        }
        None => {
            let shift = tenth((mired - NEUTRAL_MIRED) / REACH * 100.0).clamp(-100.0, 100.0);
            (None, Some(shift), NEUTRAL_MIRED + REACH * shift / 100.0)
        }
    };
    // Ce que ces réglages donnent vraiment, arrondis compris.
    let made = times(&towards(mired, tint / 100.0), c.map(f64::from));
    let (least, most) = made
        .iter()
        .fold((f64::INFINITY, 0.0f64), |(a, b), v| (a.min(*v), b.max(*v)));
    Some(Neutral {
        kelvin,
        shift,
        tint,
        complete: least > 0.0 && most / least < 1.03,
    })
}

/// Partie de la photo autour d'un point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// Couleur moyenne, en lumière linéaire.
    pub colour: Rgb,
    /// Part des pixels dont une couleur est au maximum : leur teinte est perdue.
    pub burnt: f32,
    /// Part de l'endroit qui montre la photo.
    pub covered: f32,
}

/// Pixels moyennés d'un coup au plus, de chaque côté du point.
const WIDEST: f64 = 512.0;

/// Moyenne d'un disque de `radius` pixels autour du point `at` de la photo redressée.
pub fn spot(source: &mut dyn Rows, at: [f64; 2], radius: f64) -> Result<Spot> {
    let info = source.info();
    let radius = radius.clamp(1.5, WIDEST);
    let side = |c: f64, n: u32| {
        let low = (c - radius).floor().clamp(0.0, f64::from(n));
        let high = (c + radius).ceil().clamp(0.0, f64::from(n));
        (low as u32, (high - low) as u32)
    };
    if at.iter().any(|v| !v.is_finite()) {
        return Err(Error::Invalid("point refusé"));
    }
    let ((x, width), (y, height)) = (side(at[0], info.width), side(at[1], info.height));
    let r = Rect {
        x,
        y,
        width,
        height,
    };
    let nothing = Spot {
        colour: [0.0; 3],
        burnt: 0.0,
        covered: 0.0,
    };
    if r.area() == 0 {
        return Ok(nothing);
    }
    let channels = info.channels as usize;
    let mut v = vec![0.0; r.area() as usize * channels];
    source.read_rect(r, &mut v)?;
    let (mut sum, mut weight, mut burnt, mut inside) = ([0.0f64; 3], 0.0f64, 0.0f64, 0.0f64);
    for (i, p) in v.chunks_exact(channels).enumerate() {
        let (i, j) = (i as u32 % width, i as u32 / width);
        let dx = f64::from(x + i) + 0.5 - at[0];
        let dy = f64::from(y + j) + 0.5 - at[1];
        if dx.hypot(dy) > radius {
            continue;
        }
        let alpha = p.get(3).map_or(1.0, |a| f64::from(a.clamp(0.0, 1.0)));
        inside += 1.0;
        weight += alpha;
        for c in 0..3 {
            sum[c] += f64::from(p[c]) * alpha;
        }
        if p[..3].iter().any(|c| *c >= 0.985) {
            burnt += alpha;
        }
    }
    if weight < 1e-3 {
        return Ok(nothing);
    }
    // Un disque qui dépasse du bord de la photo n'est couvert qu'en partie.
    let whole = (std::f64::consts::PI * radius * radius).max(inside);
    Ok(Spot {
        colour: sum.map(|s| (s / weight) as f32),
        burnt: (burnt / weight) as f32,
        covered: (weight / whole).min(1.0) as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::{Info, Memory, Space};
    use crate::tone::{Shot, grade};
    use serde_json::json;
    use tp_protocol::adjustments::Adjustments;

    /// Couleur que donnent ces réglages, par le même chemin que la vraie retouche.
    fn made(c: Rgb, n: Neutral, shot: Option<f64>) -> Rgb {
        let a = match (n.kelvin, n.shift) {
            (Some(k), _) => json!({"temperature_kelvin": k, "tint": n.tint}),
            (_, s) => json!({"temperature_shift": s, "tint": n.tint}),
        };
        let a: Adjustments = serde_json::from_value(a).unwrap();
        let shot = Shot {
            kelvin: shot,
            mean: None,
        };
        grade(&a, shot).apply(c)
    }

    fn uneven(c: Rgb) -> f32 {
        let most = c.iter().fold(f32::MIN, |a, b| a.max(*b));
        most / c.iter().fold(f32::MAX, |a, b| a.min(*b)) - 1.0
    }

    #[test]
    fn a_point_under_a_coloured_light_becomes_grey() {
        for shot in [None, Some(3200.0), Some(5200.0), Some(9000.0)] {
            for c in [
                [0.40, 0.36, 0.28],
                [0.20, 0.22, 0.27],
                [0.30, 0.33, 0.28],
                [0.31, 0.28, 0.31],
                [0.05, 0.05, 0.05],
            ] {
                let n = neutral(c, shot).unwrap();
                assert!(n.complete, "{c:?} {shot:?} {n:?}");
                assert_eq!(n.kelvin.is_some(), shot.is_some());
                let left = uneven(made(c, n, shot));
                assert!(left < 0.01, "{c:?} {shot:?} {n:?} : {left}");
            }
        }
    }

    #[test]
    fn a_grey_point_changes_nothing_and_a_warm_one_is_cooled() {
        let n = neutral([0.3; 3], None).unwrap();
        assert!(
            n.shift.unwrap().abs() <= 1.0 && n.tint.abs() <= 1.5,
            "{n:?}"
        );
        let warm = neutral([0.4, 0.3, 0.2], None).unwrap();
        assert!(warm.shift.unwrap() < -10.0, "{warm:?}");
        let cold = neutral([0.2, 0.25, 0.4], None).unwrap();
        assert!(cold.shift.unwrap() > 10.0, "{cold:?}");
        let green = neutral([0.3, 0.36, 0.3], None).unwrap();
        assert!(green.tint > 10.0, "{green:?}");
    }

    #[test]
    fn a_colour_too_strong_is_only_brought_closer() {
        let red = [0.6, 0.1, 0.05];
        let n = neutral(red, None).unwrap();
        assert!(!n.complete);
        assert!((-100.0..=100.0).contains(&n.shift.unwrap()));
        assert!((-100.0..=100.0).contains(&n.tint));
        assert!(uneven(made(red, n, None)) < uneven(red));
        for nothing in [[0.0; 3], [f32::NAN, 0.1, 0.1], [-0.2, 0.0, 0.0]] {
            assert_eq!(neutral(nothing, None), None);
        }
    }

    #[test]
    fn the_spot_is_a_disc_and_knows_what_it_missed() {
        let (w, h) = (60u32, 40u32);
        let mut samples = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let inside = (f64::from(x) + 0.5 - 20.0).hypot(f64::from(y) + 0.5 - 15.0) <= 6.0;
                let c = if inside { [0.2, 0.3, 0.4] } else { [1.0; 3] };
                samples.extend(c);
            }
        }
        let info = Info::new(w, h, 3, Space::LinearSrgb).unwrap();
        let mut m = Memory { info, samples };
        let s = spot(&mut m, [20.0, 15.0], 6.0).unwrap();
        let near = |a: Rgb, b: Rgb| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
        assert!(near(s.colour, [0.2, 0.3, 0.4]), "{s:?}");
        assert!(s.burnt == 0.0 && s.covered > 0.95, "{s:?}");
        let s = spot(&mut m, [40.0, 20.0], 6.0).unwrap();
        assert_eq!(s.burnt, 1.0);
        // À cheval sur le coin, puis tout à fait dehors.
        let s = spot(&mut m, [0.0, 0.0], 8.0).unwrap();
        assert!((0.15..0.35).contains(&s.covered), "{s:?}");
        assert_eq!(spot(&mut m, [-50.0, 10.0], 5.0).unwrap().covered, 0.0);
        assert!(spot(&mut m, [f64::NAN, 1.0], 5.0).is_err());
    }
}
