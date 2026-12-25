//! Zones trouvées dans la photo : couleurs proches d'un point, ou ciel. Aucun modèle appris :
//! ce sont des calculs simples sur une copie réduite, que l'utilisateur peut toujours corriger.

use crate::tone::{Rgb, to_oklab};

/// Copie réduite de la photo, pour choisir des zones d'après leurs couleurs.
#[derive(Clone, Debug, PartialEq)]
pub struct Guide {
    pub width: usize,
    pub height: usize,
    colors: Vec<Rgb>,
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Écart de couleur. La lumière compte moins que la teinte : une ombre reste du même objet.
fn gap(a: Rgb, b: Rgb) -> f32 {
    let l = (a[0] - b[0]) * 0.55;
    (l * l + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

impl Guide {
    /// `pixels` : lumière linéaire, comme les lit le développement.
    pub fn new(pixels: &[Rgb], width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            colors: pixels.iter().map(|c| to_oklab(*c)).collect(),
        }
    }

    fn cell(&self, x: f32, y: f32) -> usize {
        let one = |v: f32, n: usize| ((v.clamp(0.0, 1.0) * n as f32) as usize).min(n - 1);
        one(y, self.height) * self.width + one(x, self.width)
    }

    /// Couleur du milieu parmi les voisins : un grain isolé ne trompe pas.
    fn around(&self, at: usize) -> Rgb {
        let (x, y) = (at % self.width, at / self.width);
        let mut near = Vec::with_capacity(25);
        for j in y.saturating_sub(2)..(y + 3).min(self.height) {
            for i in x.saturating_sub(2)..(x + 3).min(self.width) {
                near.push(self.colors[j * self.width + i]);
            }
        }
        std::array::from_fn(|c| {
            let mut v: Vec<f32> = near.iter().map(|p| p[c]).collect();
            v.sort_by(f32::total_cmp);
            v[v.len() / 2]
        })
    }

    fn neighbours(&self, at: usize) -> impl Iterator<Item = usize> + use<> {
        let (w, h) = (self.width, self.height);
        let (x, y) = (at % w, at / w);
        [
            (x > 0).then(|| at - 1),
            (x + 1 < w).then(|| at + 1),
            (y > 0).then(|| at - w),
            (y + 1 < h).then(|| at + w),
        ]
        .into_iter()
        .flatten()
    }

    /// Endroits dont la couleur ressemble à celle du point désigné. `touching` : seulement ceux
    /// qui le rejoignent sans interruption.
    pub fn similar(&self, [x, y]: [f32; 2], tolerance: f32, touching: bool) -> Vec<f32> {
        let start = self.cell(x, y);
        let wanted = self.around(start);
        let far = 0.012 + 0.28 * tolerance * tolerance.max(0.15);
        let force = |c: &Rgb| smooth((far * 1.35 - gap(*c, wanted)) / (far * 0.5));
        let mut out: Vec<f32> = self.colors.iter().map(force).collect();
        if touching {
            let mut seen = vec![false; out.len()];
            let mut next = vec![start];
            seen[start] = true;
            while let Some(at) = next.pop() {
                for n in self.neighbours(at) {
                    if !std::mem::replace(&mut seen[n], true) && out[n] > 0.3 {
                        next.push(n);
                    }
                    // Le bord adouci compte aussi : il est vu, mais ne mène pas plus loin.
                }
            }
            for (v, seen) in out.iter_mut().zip(seen) {
                if !seen {
                    *v = 0.0;
                }
            }
        }
        self.settled(out)
    }

    /// Le ciel : ce qui descend du haut de la photo sans contour net, clair ou bleu. Vide si
    /// rien n'y ressemble.
    pub fn sky(&self) -> Vec<f32> {
        let (w, h) = (self.width, self.height);
        let none = vec![0.0; w * h];
        let likely = |c: Rgb| {
            let blue = c[2] < -0.015 && c[0] > 0.3 && c[2] < c[1].abs() * -0.5;
            let pale = c[0] > 0.72 && c[1].hypot(c[2]) < 0.06;
            // Coucher de soleil : clair et chaud, jamais vert.
            let warm = c[0] > 0.6 && c[2] > 0.02 && c[1] > -0.01;
            blue || pale || warm
        };
        let mut seen = vec![false; w * h];
        let mut next: Vec<usize> = (0..w).filter(|x| likely(self.around(*x))).collect();
        if next.len() < w / 8 {
            return none;
        }
        for at in &next {
            seen[*at] = true;
        }
        // Contour toléré d'une case à l'autre : un nuage passe, une ligne de toits non.
        let step = 1.6 / w.max(h) as f32 + 0.022;
        while let Some(at) = next.pop() {
            for n in self.neighbours(at) {
                let c = self.colors[n];
                if !seen[n] && gap(self.colors[at], c) < step && likely(c) {
                    seen[n] = true;
                    next.push(n);
                }
            }
        }
        // Petits trous (oiseaux, grain) comblés, colonne par colonne.
        let hole = (h / 60).max(2);
        for x in 0..w {
            let mut last: Option<usize> = None;
            for y in 0..h {
                if seen[y * w + x] {
                    if let Some(l) = last.filter(|l| y - l <= hole) {
                        (l + 1..y).for_each(|k| seen[k * w + x] = true);
                    }
                    last = Some(y);
                }
            }
        }
        if seen.iter().filter(|s| **s).count() * 40 < w * h {
            return none;
        }
        self.settled(seen.into_iter().map(|s| f32::from(u8::from(s))).collect())
    }

    /// Bord adouci d'une case : la carte est ensuite agrandie.
    fn settled(&self, values: Vec<f32>) -> Vec<f32> {
        let near = |at: usize| {
            let (mut sum, mut n) = (values[at] * 2.0, 2.0);
            for k in self.neighbours(at) {
                sum += values[k];
                n += 1.0;
            }
            sum / n
        };
        (0..values.len()).map(near).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::decode;

    /// Ciel bleu qui s'éclaircit vers l'horizon, toits rouges, herbe ; un mur bleu en bas.
    fn guide(sky: bool) -> Guide {
        let (w, h) = (160, 100);
        let at = |i: usize| {
            let (x, y) = (i % w, i / w);
            let roof = 45 + (x / 20 % 2) * 8;
            let c = if y < roof && sky {
                let t = y as f32 / 50.0;
                [0.35 + 0.3 * t, 0.55 + 0.25 * t, 0.9]
            } else if y < 65 {
                [0.55, 0.2, 0.15]
            } else if x > 120 {
                [0.4, 0.6, 0.9]
            } else {
                [0.2, 0.45, 0.12]
            };
            c.map(decode)
        };
        Guide::new(&(0..w * h).map(at).collect::<Vec<_>>(), w, h)
    }

    #[test]
    fn close_colours_are_chosen_near_or_everywhere() {
        let g = guide(true);
        let at = |v: &[f32], x: usize, y: usize| v[y * g.width + x];
        let near = g.similar([0.3, 0.85], 0.3, true);
        assert!(at(&near, 20, 80) > 0.95 && at(&near, 100, 95) > 0.95);
        assert!(at(&near, 50, 58) < 0.05 && at(&near, 140, 80) < 0.05);
        // Le mur ressemble au ciel : il n'est pris que si l'on ne demande pas d'être d'un bloc.
        let wall = |touching| at(&g.similar([0.4, 0.2], 0.6, touching), 140, 85);
        assert!(wall(true) < 0.05 && wall(false) > 0.9);
    }

    #[test]
    fn the_sky_stops_at_the_roofs_and_is_never_invented() {
        let g = guide(true);
        let sky = g.sky();
        let at = |x: usize, y: usize| sky[y * g.width + x];
        assert!(at(10, 5) > 0.95 && at(150, 40) > 0.95);
        assert!(at(10, 50) < 0.05 && at(30, 60) < 0.05 && at(140, 85) == 0.0);
        assert!(guide(false).sky().iter().all(|v| *v == 0.0));
    }
}
