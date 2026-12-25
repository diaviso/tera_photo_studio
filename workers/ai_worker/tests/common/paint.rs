//! Des gens dessinés, que les vrais modèles reconnaissent. Jamais une vraie personne.

use rayon::prelude::*;

#[derive(Clone, Copy)]
pub struct Portrait {
    /// Milieu du visage, en pixels.
    pub x: f64,
    pub y: f64,
    /// Du front au menton, en pixels.
    pub height: f64,
    /// De 0, peau claire, à 3, peau très foncée.
    pub skin: usize,
    /// Une des quatre tenues.
    pub clothes: usize,
    /// De −1 à 1 : tête tournée d'un côté ou de l'autre.
    pub turn: f64,
    /// Vu de dos.
    pub back: bool,
    /// Tout le corps penché, en degrés.
    pub tilt: f64,
    /// Lunettes noires ; bas du visage caché.
    pub glasses: bool,
    pub covered: bool,
}

pub fn face(x: f64, y: f64, height: f64, skin: usize) -> Portrait {
    Portrait {
        x,
        y,
        height,
        skin,
        clothes: skin,
        turn: 0.0,
        back: false,
        tilt: 0.0,
        glasses: false,
        covered: false,
    }
}

impl Portrait {
    /// 0 au milieu de la tête, 1 sur le bord des cheveux, davantage au-delà.
    pub fn away(&self, x: f64, y: f64) -> f64 {
        let [u, v] = self.own(x, y);
        (u / 0.50).hypot((v + 0.12) / 0.62)
    }

    /// Un point de la photo, en hauteurs de visage depuis son milieu, la personne debout.
    fn own(&self, x: f64, y: f64) -> [f64; 2] {
        let (sin, cos) = self.tilt.to_radians().sin_cos();
        let (u, v) = ((x - self.x) / self.height, (y - self.y) / self.height);
        [u * cos + v * sin, v * cos - u * sin]
    }

    /// Partie visible de la personne : gauche, haut, largeur et hauteur, en pixels.
    pub fn body(&self, (width, height): (u32, u32)) -> [f64; 4] {
        let h = self.height;
        let across = [-1.5, 1.5].map(|u| (self.x + u * h).clamp(0.0, f64::from(width)));
        let down = [-0.74, 8.4].map(|v| (self.y + v * h).clamp(0.0, f64::from(height)));
        [across[0], down[0], across[1] - across[0], down[1] - down[0]]
    }

    /// Points de toute la tête, cheveux et oreilles compris, en fractions de la photo.
    pub fn head(&self, (width, height): (u32, u32)) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        for ring in 0..=8 {
            for i in 0..64 {
                let (sin, cos) = (f64::from(i) * std::f64::consts::TAU / 64.0).sin_cos();
                let r = f64::from(ring) / 8.0;
                let (u, v) = (0.50 * r * cos, 0.62 * r * sin - 0.12);
                let (sin, cos) = self.tilt.to_radians().sin_cos();
                let x = self.x + (u * cos - v * sin) * self.height;
                let y = self.y + (v * cos + u * sin) * self.height;
                let inside = (0.0..f64::from(width)).contains(&x) && y < f64::from(height);
                if inside && y >= 0.0 {
                    out.push((x / f64::from(width), y / f64::from(height)));
                }
            }
        }
        out
    }
}

type Colour = [f64; 3];

const SKINS: [Colour; 4] = [
    [232.0, 190.0, 165.0],
    [205.0, 150.0, 115.0],
    [150.0, 100.0, 70.0],
    [95.0, 62.0, 45.0],
];
const HAIR: Colour = [40.0, 29.0, 23.0];
/// Haut et pantalon.
const CLOTHES: [[Colour; 2]; 4] = [
    [[60.0, 75.0, 120.0], [50.0, 52.0, 60.0]],
    [[150.0, 60.0, 55.0], [70.0, 85.0, 120.0]],
    [[70.0, 110.0, 80.0], [95.0, 80.0, 60.0]],
    [[205.0, 200.0, 190.0], [40.0, 40.0, 45.0]],
];
/// Buste : hauteur, puis demi-largeur.
const TORSO: [[f64; 2]; 7] = [
    [0.66, 0.30],
    [0.80, 0.72],
    [1.0, 1.02],
    [1.4, 1.02],
    [2.6, 0.80],
    [3.5, 0.88],
    [3.95, 0.90],
];

fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn bump(x: f64) -> f64 {
    (-x * x).exp()
}

/// Part d'une ellipse au bord doux : centre, puis demi-axes.
fn oval(x: f64, y: f64, [cx, cy, rx, ry]: [f64; 4], soft: f64) -> f64 {
    let d = ((x - cx) / rx).hypot((y - cy) / ry);
    smooth((1.0 + soft - d) / (2.0 * soft))
}

fn over(under: &mut Colour, part: f64, colour: Colour) {
    for (u, c) in under.iter_mut().zip(colour) {
        *u += (c - *u) * part;
    }
}

fn times(colour: Colour, k: f64) -> Colour {
    colour.map(|v| (v * k).min(255.0))
}

/// Un membre qui s'affine de `a` à `b` : distance à son bord, et place en travers, de −1 à 1.
fn limb(x: f64, y: f64, a: [f64; 2], b: [f64; 2], [ra, rb]: [f64; 2]) -> [f64; 2] {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let t = (((x - a[0]) * dx + (y - a[1]) * dy) / length).clamp(0.0, 1.0);
    let (px, py) = (x - a[0] - t * dx, y - a[1] - t * dy);
    let r = ra + (rb - ra) * t;
    let side = (px * dy - py * dx) / length.sqrt() / r;
    [px.hypot(py) - r, side.clamp(-1.0, 1.0)]
}

/// Un vêtement : ses parties réunies, éclairées, avec quelques plis.
fn cloth(out: &mut Colour, x: f64, y: f64, parts: &[[f64; 2]], colour: Colour) {
    let nearest = parts.iter().min_by(|a, b| a[0].total_cmp(&b[0]));
    let [d, s] = *nearest.unwrap();
    let folds = 0.05 * (7.0 * y + 2.5 * (3.0 * x + y).sin()).sin();
    let light = 0.62 + 0.42 * (1.0 - s * s).max(0.0).sqrt() - 0.10 * s + folds;
    over(out, smooth((0.02 - d) / 0.04), times(colour, light));
}

fn torso(x: f64, y: f64) -> [f64; 2] {
    let half = match TORSO.iter().position(|p| p[0] >= y) {
        Some(0) => TORSO[0][1],
        None => TORSO[6][1],
        Some(i) => {
            let ([y0, w0], [y1, w1]) = (TORSO[i - 1], TORSO[i]);
            w0 + (w1 - w0) * (y - y0) / (y1 - y0)
        }
    };
    let d = (x.abs() - half).max(0.66 - y).max(y - 3.95);
    [d, 0.9 * (x / half).clamp(-1.0, 1.0)]
}

/// Jambes, bras, buste et cou. Le détecteur de personnes reconnaît cette silhouette.
fn body(out: &mut Colour, p: &Portrait, x: f64, y: f64) {
    let skin = SKINS[p.skin];
    let [shirt, trousers] = CLOTHES[p.clothes];
    let sides = [-1.0, 1.0];
    // Ombre au sol, chaussures.
    over(
        out,
        0.45 * oval(x, y, [0.3, 8.45, 1.7, 0.22], 0.6),
        [35.0; 3],
    );
    for s in sides {
        let shoe = oval(x, y, [s * 0.58, 8.25, 0.36, 0.2], 0.1);
        over(out, shoe, [38.0, 30.0, 28.0]);
    }
    let legs = sides.map(|s| {
        let knee = [s * 0.47, 5.9];
        [
            limb(x, y, [s * 0.42, 3.7], knee, [0.46, 0.33]),
            limb(x, y, knee, [s * 0.5, 8.05], [0.33, 0.22]),
        ]
    });
    cloth(out, x, y, legs.as_flattened(), trousers);
    for s in sides {
        let hand = oval(x, y, [s * 1.38, 4.05, 0.17, 0.27], 0.1);
        over(out, hand, times(skin, 0.85));
    }
    let [d, s] = limb(x, y, [0.0, 0.35], [0.0, 0.95], [0.25, 0.30]);
    let light = 0.62 + 0.3 * (1.0 - s * s).max(0.0).sqrt();
    over(out, smooth((0.02 - d) / 0.04), times(skin, light));
    let sleeves = sides.map(|s| {
        let elbow = [s * 1.18, 2.4];
        [
            limb(x, y, [s * 0.86, 1.12], elbow, [0.33, 0.25]),
            limb(x, y, elbow, [s * 1.33, 3.75], [0.25, 0.18]),
        ]
    });
    let [[a, b], [c, d]] = sleeves;
    cloth(out, x, y, &[torso(x, y), a, b, c, d], shirt);
    for s in sides {
        let gap = bump((x - s * (0.93 - 0.02 * y)) / 0.025);
        let gap = gap * smooth((y - 1.35) / 0.2) * smooth((3.7 - y) / 0.2);
        over(out, 0.45 * gap, times(shirt, 0.35));
    }
    if !p.back {
        let collar = oval(x, y, [0.0, 0.72, 0.27, 0.16], 0.15);
        over(out, collar, times(skin, 0.8));
    }
}

/// Ajoute une personne à un point. `x` et `y` se comptent en hauteurs de visage.
fn person(out: &mut Colour, p: &Portrait, x: f64, y: f64) {
    if !(-2.1..=2.1).contains(&x) || !(-0.9..=8.9).contains(&y) {
        return;
    }
    let skin = SKINS[p.skin];
    body(out, p, x, y);
    let strands = 1.0 + 0.25 * (x * 60.0 + 3.0 * (y * 9.0).sin()).sin();
    over(
        out,
        oval(x, y, [0.0, -0.12, 0.50, 0.62], 0.05),
        times(HAIR, strands),
    );
    if p.back {
        return;
    }
    // Oreilles, puis visage éclairé d'en haut à gauche.
    for side in [-1.0, 1.0] {
        let ear = [side * 0.40 - p.turn * 0.05, 0.02, 0.06, 0.13];
        over(out, oval(x, y, ear, 0.1), times(skin, 0.85));
    }
    let (u, v) = (x / (0.39 - 0.05 * smooth((y - 0.05) / 0.5)), y / 0.52);
    let depth = (1.0 - u * u - v * v).max(0.0).sqrt();
    let light = 0.55 + 0.5 * (-0.35 * u - 0.35 * v + 0.87 * depth).clamp(0.0, 1.0);
    over(out, smooth((1.03 - u.hypot(v)) / 0.06), times(skin, light));
    let k = p.turn * 0.16;
    for side in [-1.0, 1.0] {
        let eye = side * 0.165 + k;
        over(
            out,
            0.35 * oval(x, y, [eye, -0.075, 0.115, 0.075], 0.5),
            times(skin, 0.45),
        );
        let cheek = [side * 0.2 + k, 0.14, 0.12, 0.09];
        over(out, 0.18 * oval(x, y, cheek, 0.9), [215.0, 95.0, 85.0]);
        let white = oval(x, y, [eye, -0.06, 0.078, 0.034], 0.18);
        over(out, white, [236.0, 232.0, 228.0]);
        let gaze = eye + 0.01 * p.turn;
        over(
            out,
            white * oval(x, y, [gaze, -0.06, 0.034, 0.036], 0.12),
            [70.0, 50.0, 35.0],
        );
        over(
            out,
            white * oval(x, y, [gaze, -0.06, 0.016, 0.017], 0.2),
            [12.0, 10.0, 10.0],
        );
        over(
            out,
            oval(x, y, [eye + 0.012, -0.072, 0.006, 0.006], 0.4),
            [250.0; 3],
        );
        if (x - eye).abs() < 0.085 {
            let lid = 0.034 * (1.0 - ((x - eye) / 0.085).powi(2)).max(0.0).sqrt();
            over(
                out,
                0.85 * bump((y + 0.06 + lid) / 0.008),
                [35.0, 22.0, 18.0],
            );
        }
        let brow = bump((y + 0.145 + 0.02 * ((x - eye) * 14.0).cos()) / 0.014);
        over(
            out,
            0.9 * brow * smooth((0.105 - (x - eye).abs()) / 0.03),
            HAIR,
        );
    }
    // Nez, bouche, menton.
    let nose = k * 1.15;
    let ridge = bump((x - nose) / 0.022) * smooth((y + 0.05) / 0.08) * smooth((0.13 - y) / 0.05);
    over(out, 0.35 * ridge, times(skin, 1.18));
    let dark = bump((x - nose - 0.045) / 0.02) * smooth((y + 0.04) / 0.08);
    over(
        out,
        0.35 * dark * smooth((0.14 - y) / 0.05),
        times(skin, 0.5),
    );
    over(
        out,
        0.3 * oval(x, y, [nose, 0.125, 0.065, 0.04], 0.7),
        times(skin, 0.7),
    );
    for side in [-1.0, 1.0] {
        let nostril = [nose + side * 0.03, 0.143, 0.014, 0.009];
        over(out, 0.85 * oval(x, y, nostril, 0.5), [45.0, 22.0, 18.0]);
    }
    over(
        out,
        0.85 * oval(x, y, [k, 0.255, 0.115, 0.036], 0.25),
        [178.0, 82.0, 80.0],
    );
    let lips = bump((y - 0.252 - 0.012 * ((x - k) * 22.0).cos()) / 0.006);
    over(
        out,
        0.9 * lips * smooth((0.115 - (x - k).abs()) / 0.03),
        [80.0, 28.0, 30.0],
    );
    over(
        out,
        0.25 * oval(x, y, [k, 0.315, 0.07, 0.02], 0.8),
        times(skin, 0.5),
    );
    if p.glasses {
        for side in [-1.0, 1.0] {
            let glass = [side * 0.17 + k, -0.055, 0.135, 0.085];
            over(out, oval(x, y, glass, 0.08), [18.0, 18.0, 22.0]);
        }
        let bridge = bump((y + 0.075) / 0.014) * smooth((0.36 - x.abs()) / 0.02);
        over(out, bridge, [18.0, 18.0, 22.0]);
    }
    if p.covered {
        let cloth = smooth((1.02 - u.hypot(v)) / 0.04) * smooth((y - 0.06) / 0.03);
        over(out, cloth, times([120.0, 165.0, 190.0], light));
    }
    // Frange.
    if y < -0.2 {
        let fringe = oval(x, y, [0.0, -0.42, 0.40, 0.17], 0.1);
        over(out, fringe, times(HAIR, 1.05 + 0.2 * (x * 70.0).sin()));
    }
}

/// Bruit fixe d'un appareil photo, entre −1 et 1.
fn grain(x: u32, y: u32, c: u32) -> f64 {
    let mut h =
        x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ c.wrapping_mul(0xC2B2_AE3D);
    for _ in 0..2 {
        h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    }
    f64::from(h >> 8) / f64::from(1u32 << 23) - 1.0
}

/// Un mur, et un plancher.
fn room(u: f64, v: f64, height: f64) -> Colour {
    let below = v - 0.72;
    let wave = (9.0 * u).sin();
    let colour = if below > 0.0 {
        let boards = ((2.0 * u - 1.0) / (below.max(0.01) + 0.25) * 9.0)
            .sin()
            .signum();
        let base = [
            120.0 + 40.0 * below,
            98.0 + 34.0 * below,
            78.0 + 28.0 * below,
        ];
        times(base, 0.93 + 0.07 * boards)
    } else {
        [
            188.0 - 30.0 * u + 8.0 * wave,
            184.0 - 26.0 * u + 6.0 * wave,
            172.0 - 20.0 * u,
        ]
    };
    times(colour, 1.0 - 0.5 * bump(below * height / 3.0))
}

/// Une photo dessinée, en rouge, vert et bleu. Les derniers sont devant.
pub fn scene((width, height): (u32, u32), people: &[Portrait]) -> Vec<u8> {
    let mut rgb = vec![0u8; (width * height * 3) as usize];
    let rows = rgb.par_chunks_mut(width as usize * 3);
    rows.zip(0..height).for_each(|(row, line)| {
        for (pixel, column) in row.chunks_mut(3).zip(0..width) {
            let u = f64::from(column) / f64::from(width);
            let v = f64::from(line) / f64::from(height);
            let mut colour = room(u, v, f64::from(height));
            for p in people {
                let [x, y] = p.own(f64::from(column) + 0.5, f64::from(line) + 0.5);
                person(&mut colour, p, x, y);
            }
            for ((out, value), c) in pixel.iter_mut().zip(colour).zip(0..) {
                *out = (value + 5.0 * grain(column, line, c) + 0.5) as u8;
            }
        }
    });
    rgb
}
