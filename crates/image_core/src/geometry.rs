//! Recadrage, rotation, retournement et perspective : une seule transformation.
//!
//! Sans angle ni perspective, les pixels sont recopiés tels quels. Sinon l'image
//! est échantillonnée une seule fois, avec le même filtre que l'agrandissement.

use tp_protocol::adjustments::Adjustments;
use tp_protocol::common::PixelSize;

use crate::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn right(self) -> u32 {
        self.x + self.width
    }

    pub fn bottom(self) -> u32 {
        self.y + self.height
    }

    pub fn area(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    /// Plus petit rectangle qui contient les deux.
    pub fn union(self, o: Self) -> Self {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Self {
            x,
            y,
            width: self.right().max(o.right()) - x,
            height: self.bottom().max(o.bottom()) - y,
        }
    }

    /// Élargi de `margin`, sans sortir de l'image.
    pub fn grown(self, margin: u32, width: u32, height: u32) -> Self {
        let (x, y) = (self.x.saturating_sub(margin), self.y.saturating_sub(margin));
        Self {
            x,
            y,
            width: (self.right() + margin).min(width) - x,
            height: (self.bottom() + margin).min(height) - y,
        }
    }
}

/// Du cadre final vers l'image redressée, tous deux à la taille d'origine.
#[derive(Clone, Debug)]
pub struct Geometry {
    from: [f64; 2],
    /// Côtés après les quarts de tour.
    frame: [f64; 2],
    quarter: i32,
    flip: bool,
    angle: f64,
    perspective: [f64; 2],
    /// Cadre retenu, en pixels.
    crop: Rect,
    /// Le cadre demandé sortait de la photo.
    moved: bool,
    /// Le cadre peut montrer du vide.
    open: bool,
}

/// Force de la perspective à 100.
const PERSPECTIVE: f64 = 0.35;

impl Geometry {
    pub fn new(a: &Adjustments, width: u32, height: u32) -> Result<Self> {
        let me = Self::fitted(a, width, height);
        if a.crop.is_some() && me.moved {
            return Err(Error::Invalid("le cadre sort de l'image"));
        }
        Ok(me)
    }

    /// Toute la photo tournée. Ce qui tombe hors d'elle est transparent.
    pub fn uncropped(a: &Adjustments, width: u32, height: u32) -> Self {
        let mut a = a.clone();
        a.crop = None;
        let mut me = Self::fitted(&a, width, height);
        let [w, h] = me.frame;
        me.crop = Rect {
            x: 0,
            y: 0,
            width: w as u32,
            height: h as u32,
        };
        me.open = me.warps();
        me
    }

    /// Comme `new`, mais un cadre qui sort de la photo est ramené dedans.
    pub fn fitted(a: &Adjustments, width: u32, height: u32) -> Self {
        let total = a.rotation_deg.map_or(0.0, |d| d.0);
        // Jusqu'à 45 degrés, c'est un redressement ; au-delà, un quart de tour d'abord.
        let quarter = if total.abs() <= 45.0 {
            0.0
        } else {
            (total / 90.0).round()
        };
        let angle = total - quarter * 90.0;
        let quarter = (quarter as i32).rem_euclid(4);
        let p = a.perspective.unwrap_or_default();
        let from = [f64::from(width), f64::from(height)];
        let frame = if quarter % 2 == 1 {
            [from[1], from[0]]
        } else {
            from
        };
        let mut me = Self {
            from,
            frame,
            quarter,
            flip: a.flip_horizontal.unwrap_or(false),
            angle,
            perspective: [p.horizontal, p.vertical].map(|v| v / 100.0 * PERSPECTIVE),
            crop: Rect {
                x: 0,
                y: 0,
                width: frame[0] as u32,
                height: frame[1] as u32,
            },
            moved: false,
            open: false,
        };
        let pixels = |x: f64, y: f64, w: f64, h: f64| {
            let (fw, fh) = (frame[0], frame[1]);
            // La taille d'abord : arrondir chaque bord à part fausserait un carré d'un pixel.
            let (width, height) = ((w * fw).round(), (h * fh).round());
            let (width, height) = (width.clamp(1.0, fw), height.clamp(1.0, fh));
            Rect {
                x: (x * fw).round().clamp(0.0, fw - width) as u32,
                y: (y * fh).round().clamp(0.0, fh - height) as u32,
                width: width as u32,
                height: height as u32,
            }
        };
        match a.crop {
            Some(c) => {
                let wish = [c.x.0, c.y.0, c.width.0, c.height.0];
                let at = |r: [f64; 4]| pixels(r[0], r[1], r[2], r[3]);
                me.crop = at(wish);
                if me.warps() && !me.inside(me.crop, 1.0) {
                    me.moved = true;
                    // Même forme, au centre, puis le plus près possible de la demande.
                    let centered = |s: f64| {
                        let (w, h) = (wish[2] * s, wish[3] * s);
                        [(1.0 - w) / 2.0, (1.0 - h) / 2.0, w, h]
                    };
                    let largest = |ok: &dyn Fn(f64) -> bool| {
                        let (mut low, mut high) = (0.0, 1.0);
                        for _ in 0..40 {
                            let s = (low + high) / 2.0;
                            if ok(s) { low = s } else { high = s }
                        }
                        low
                    };
                    let safe = centered(largest(&|s| me.inside(at(centered(s)), 0.0)));
                    let toward =
                        |t: f64| std::array::from_fn(|i| safe[i] + (wish[i] - safe[i]) * t);
                    me.crop = at(toward(largest(&|t| me.inside(at(toward(t)), 0.0))));
                }
            }
            None if me.warps() => {
                // Plus grand cadre centré, de mêmes proportions, sans bord vide.
                let (mut low, mut high) = (0.0, 1.0);
                for _ in 0..40 {
                    let s = (low + high) / 2.0;
                    let r = pixels((1.0 - s) / 2.0, (1.0 - s) / 2.0, s, s);
                    if me.inside(r, 0.0) { low = s } else { high = s }
                }
                me.crop = pixels((1.0 - low) / 2.0, (1.0 - low) / 2.0, low, low);
            }
            None => {}
        }
        me
    }

    /// Taille de la photo tournée, avant recadrage.
    pub fn frame(&self) -> PixelSize {
        PixelSize {
            width: self.frame[0] as u32,
            height: self.frame[1] as u32,
        }
    }

    /// Part du pixel (x, y) de l'image redressée qui montre la photo.
    pub fn shown(&self, [x, y]: [f64; 2]) -> f32 {
        if !self.open {
            return 1.0;
        }
        let edge = |v: f64, n: f64| (v + 0.5).min(n - v + 0.5).clamp(0.0, 1.0);
        (edge(x, self.from[0]) * edge(y, self.from[1])) as f32
    }

    /// Le cadre peut montrer du vide : l'image a besoin d'une opacité.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Taille de l'image recadrée.
    pub fn size(&self) -> PixelSize {
        PixelSize {
            width: self.crop.width,
            height: self.crop.height,
        }
    }

    /// Cadre retenu, en fractions de l'image tournée.
    pub fn crop(&self) -> [f64; 4] {
        let c = self.crop;
        let [w, h] = self.frame;
        [
            f64::from(c.x) / w,
            f64::from(c.y) / h,
            f64::from(c.width) / w,
            f64::from(c.height) / h,
        ]
    }

    /// Faux si les pixels sont seulement recopiés.
    pub fn warps(&self) -> bool {
        self.angle != 0.0 || self.perspective != [0.0; 2]
    }

    /// Vrai si largeur et hauteur s'échangent.
    pub fn turned(&self) -> bool {
        self.quarter % 2 == 1
    }

    /// Sans angle : pixel d'origine du pixel (i, j) d'un cadre de `w` sur `h`.
    pub fn oriented(&self, i: u32, j: u32, w: u32, h: u32) -> (u32, u32) {
        let x = if self.flip { w - 1 - i } else { i };
        match self.quarter {
            1 => (j, w - 1 - x),
            2 => (w - 1 - x, h - 1 - j),
            3 => (h - 1 - j, x),
            _ => (x, j),
        }
    }

    pub fn is_neutral(&self) -> bool {
        !self.warps()
            && self.quarter == 0
            && !self.flip
            && self.crop.area() as f64 == self.from[0] * self.from[1]
    }

    /// Point du cadre final vers l'image redressée, en pixels.
    pub fn source(&self, x: f64, y: f64) -> [f64; 2] {
        let [fw, fh] = self.frame;
        let (mut u, mut v) = (
            x + f64::from(self.crop.x) - fw / 2.0,
            y + f64::from(self.crop.y) - fh / 2.0,
        );
        if self.warps() {
            let (s, c) = self.angle.to_radians().sin_cos();
            // Tourner l'image de +angle, c'est chercher ses pixels à -angle.
            (u, v) = (u * c + v * s, v * c - u * s);
            let long = fw.max(fh) / 2.0;
            let [ph, pv] = self.perspective;
            let d = (1.0 + (ph * u + pv * v) / long).max(1e-3);
            (u, v) = (u / d, v / d);
        }
        let (u, v) = if self.flip { (-u, v) } else { (u, v) };
        let (u, v) = match self.quarter {
            1 => (v, -u),
            2 => (-u, -v),
            3 => (-v, u),
            _ => (u, v),
        };
        [u + self.from[0] / 2.0, v + self.from[1] / 2.0]
    }

    /// Le même passage que `source`, d'une fraction du cadre tourné à une fraction de la photo :
    /// `x = (m0·x + m1·y + m2) / d`, `y = (m3·x + m4·y + m5) / d`, `d = m6·x + m7·y + m8`.
    pub fn matrix(&self) -> [f64; 9] {
        let [fw, fh] = self.frame;
        let sum = |a: [f64; 3], p: f64, b: [f64; 3], q: f64| -> [f64; 3] {
            std::array::from_fn(|i| a[i] * p + b[i] * q)
        };
        let (x, y) = ([fw, 0.0, -fw / 2.0], [0.0, fh, -fh / 2.0]);
        let one = [0.0, 0.0, 1.0];
        let (mut u, mut v, mut d) = (x, y, one);
        if self.warps() {
            let (s, c) = self.angle.to_radians().sin_cos();
            (u, v) = (sum(x, c, y, s), sum(y, c, x, -s));
            let long = fw.max(fh) / 2.0;
            let [ph, pv] = self.perspective;
            d = sum(sum(u, ph / long, v, pv / long), 1.0, one, 1.0);
        }
        let minus = |a: [f64; 3]| a.map(|n| -n);
        let u = if self.flip { minus(u) } else { u };
        let (u, v) = match self.quarter {
            1 => (v, minus(u)),
            2 => (minus(u), minus(v)),
            3 => (minus(v), u),
            _ => (u, v),
        };
        let (a, b) = (
            sum(u, 1.0 / self.from[0], d, 0.5),
            sum(v, 1.0 / self.from[1], d, 0.5),
        );
        [a[0], a[1], a[2], b[0], b[1], b[2], d[0], d[1], d[2]]
    }

    fn corners(r: Rect) -> [[f64; 2]; 4] {
        let (x0, y0) = (0.0, 0.0);
        let (x1, y1) = (f64::from(r.width), f64::from(r.height));
        [[x0, y0], [x1, y0], [x0, y1], [x1, y1]]
    }

    /// Les quatre coins du cadre tombent-ils dans la photo ? Ses bords étant droits,
    /// tout le cadre y est alors.
    fn inside(&self, crop: Rect, slack: f64) -> bool {
        let me = Self {
            crop,
            ..self.clone()
        };
        Self::corners(crop).iter().all(|p| {
            let [x, y] = me.source(p[0], p[1]);
            (-slack..=self.from[0] + slack).contains(&x)
                && (-slack..=self.from[1] + slack).contains(&y)
        })
    }

    /// Partie de la photo utile au rectangle `r` du cadre final, agrandi ou non par `level`.
    pub fn needed(&self, r: [f64; 4], margin: f64, level: f64, limit: (u32, u32)) -> Rect {
        let [x0, y0, x1, y1] = r;
        let points = [[x0, y0], [x1, y0], [x0, y1], [x1, y1]].map(|p| self.source(p[0], p[1]));
        let range = |i: usize, limit: u32| {
            let low = points.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min) * level;
            let high = points.iter().map(|p| p[i]).fold(0.0, f64::max) * level;
            let low = (low - margin + 1e-6)
                .floor()
                .clamp(0.0, f64::from(limit - 1)) as u32;
            let high = (high + margin - 1e-6)
                .ceil()
                .clamp(f64::from(low + 1), f64::from(limit));
            (low, high as u32 - low)
        };
        let ((x, width), (y, height)) = (range(0, limit.0), range(1, limit.1));
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    /// Plus fort étirement local dû à la perspective : 0,03 pour 3 %.
    pub fn stretch(&self) -> f64 {
        if self.perspective == [0.0; 2] {
            return 0.0;
        }
        let r = self.crop;
        let mut worst: f64 = 0.0;
        for [x, y] in Self::corners(r) {
            let at = |dx: f64, dy: f64| self.source(x + dx, y + dy);
            let (a, b, c) = (at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0));
            let (p, q) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
            // Rapport des deux étirements principaux.
            let (e, f) = ((p[0] + q[1]) / 2.0, (p[0] - q[1]) / 2.0);
            let (g, h) = ((p[1] + q[0]) / 2.0, (p[1] - q[0]) / 2.0);
            let (m, n) = (e.hypot(h), f.hypot(g));
            worst = worst.max((m + n) / (m - n).abs().max(1e-6) - 1.0);
        }
        worst
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn of(a: serde_json::Value) -> Result<Geometry> {
        Geometry::new(&serde_json::from_value(a).unwrap(), 600, 400)
    }

    #[test]
    fn quarter_turns_and_flips_send_corners_to_corners() {
        assert!(of(json!({})).unwrap().is_neutral());
        let g = of(json!({"rotation_deg": 90})).unwrap();
        assert_eq!((g.size().width, g.size().height), (400, 600));
        // Tournée d'un quart de tour à droite, le coin haut gauche vient du bas gauche.
        assert_eq!(g.source(0.0, 0.0), [0.0, 400.0]);
        assert_eq!(g.source(400.0, 0.0), [0.0, 0.0]);
        let g = of(json!({"rotation_deg": 180, "flip_horizontal": true})).unwrap();
        assert_eq!(g.source(0.0, 0.0), [0.0, 400.0]);
        assert!(!g.warps());
    }

    #[test]
    fn the_screen_and_the_engine_agree_on_every_place() {
        for a in [
            json!({}),
            json!({"rotation_deg": 90}),
            json!({"rotation_deg": -90, "flip_horizontal": true}),
            json!({"rotation_deg": 180}),
            json!({"rotation_deg": 97, "crop": {"x": 0.2, "y": 0.3, "width": 0.4, "height": 0.3}}),
            json!({"rotation_deg": -12, "flip_horizontal": true,
                "perspective": {"vertical": 40, "horizontal": -25}}),
        ] {
            let g = Geometry::fitted(&serde_json::from_value(a.clone()).unwrap(), 600, 400);
            let (m, frame, crop) = (g.matrix(), g.frame(), g.crop());
            for (x, y) in [(0.2, 0.3), (0.5, 0.5), (0.7, 0.45)] {
                let row = |i: usize| m[i] * x + m[i + 1] * y + m[i + 2];
                let found = [row(0) / row(6) * 600.0, row(3) / row(6) * 400.0];
                let (w, h) = (f64::from(frame.width), f64::from(frame.height));
                let exact = g.source((x - crop[0]) * w, (y - crop[1]) * h);
                let gap = (found[0] - exact[0]).hypot(found[1] - exact[1]);
                assert!(gap < 1e-6, "{a} : {found:?} au lieu de {exact:?}");
            }
        }
    }

    #[test]
    fn crop_is_exact_and_a_tilted_frame_never_shows_an_empty_corner() {
        let g = of(json!({"crop": {"x": 0.1, "y": 0.25, "width": 0.5, "height": 0.5}})).unwrap();
        assert_eq!((g.size().width, g.size().height), (300, 200));
        assert_eq!(g.source(0.0, 0.0), [60.0, 100.0]);
        for angle in [-44.0, -10.0, 0.5, 12.0, 45.0] {
            let g = of(json!({"rotation_deg": angle, "perspective": {"vertical": 30.0}})).unwrap();
            assert!(g.inside(g.crop, 1.0), "{angle}");
            let s = g.size();
            let ratio = f64::from(s.width) / f64::from(s.height);
            assert!(
                (ratio - 1.5).abs() < 0.03 && s.width > 150,
                "{angle} {s:?} {ratio}"
            );
        }
        let all = json!({"rotation_deg": 10, "crop": {"x": 0, "y": 0, "width": 1, "height": 1}});
        assert!(of(all).is_err());
    }

    #[test]
    fn a_square_stays_a_square_wherever_it_is() {
        // Photo de 600 × 400 : un carré de 201 pixels, posé n'importe où, redressé ou non.
        for i in 0..40 {
            let x = 0.007 * f64::from(i);
            let crop = json!({"x": x, "y": x, "width": 201.0 / 600.0, "height": 201.0 / 400.0});
            let s = of(json!({"crop": crop})).unwrap().size();
            assert_eq!((s.width, s.height), (201, 201), "{x}");
            let tilted: Adjustments =
                serde_json::from_value(json!({"crop": crop, "rotation_deg": 8.0})).unwrap();
            let s = Geometry::fitted(&tilted, 600, 400).size();
            assert_eq!(s.width, s.height, "{x}");
        }
    }

    #[test]
    fn stretch_measures_perspective_only() {
        assert_eq!(of(json!({"rotation_deg": 20})).unwrap().stretch(), 0.0);
        let s = |v: f64| {
            of(json!({"perspective": {"vertical": v}}))
                .unwrap()
                .stretch()
        };
        assert!(s(2.0) > 0.0 && s(2.0) < 0.03, "{}", s(2.0));
        assert!(s(40.0) > 0.05, "{}", s(40.0));
    }
}
