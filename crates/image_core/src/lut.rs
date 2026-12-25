//! Table de couleurs `.cube` (Adobe Cube LUT 1.0) : lecture bornée, sans rien exécuter.
//!
//! La table reçoit et rend des valeurs sRGB encodées. Interpolation tétraédrique :
//! une table neutre rend exactement ce qu'elle reçoit, et les gris restent gris.

use std::sync::Arc;

use crate::{Error, Result};

/// Taille maximale d'un fichier accepté, en octets.
pub const MAX_BYTES: usize = 32 << 20;
const MAX_SIDE: usize = 129;

#[derive(Clone, Debug, PartialEq)]
pub struct Lut {
    side: usize,
    low: [f32; 3],
    high: [f32; 3],
    /// Le rouge varie le plus vite.
    values: Arc<Vec<[f32; 3]>>,
}

impl Lut {
    pub fn parse(text: &str) -> Result<Self> {
        let bad = Error::Invalid;
        if text.len() > MAX_BYTES {
            return Err(bad("table de couleurs trop grosse"));
        }
        let three = |rest: &[&str]| -> Result<[f32; 3]> {
            let mut v = [0.0f32; 3];
            if rest.len() != 3 {
                return Err(bad("ligne de table illisible"));
            }
            for (v, t) in v.iter_mut().zip(rest) {
                *v = t.parse().map_err(|_| bad("nombre illisible"))?;
                if !v.is_finite() || v.abs() > 1000.0 {
                    return Err(bad("nombre hors limites"));
                }
            }
            Ok(v)
        };
        let (mut line_side, mut side) = (None, None);
        let (mut low, mut high) = ([0.0f32; 3], [1.0f32; 3]);
        let mut values: Vec<[f32; 3]> = Vec::new();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let words: Vec<&str> = line.split_whitespace().collect();
            let count = |max: usize| -> Result<usize> {
                let n = words.get(1).and_then(|w| w.parse::<usize>().ok());
                n.filter(|n| (2..=max).contains(n))
                    .ok_or(bad("taille de table refusée"))
            };
            match words[0] {
                "TITLE" => {}
                "LUT_3D_SIZE" => side = Some(count(MAX_SIDE)?),
                "LUT_1D_SIZE" => line_side = Some(count(65_536)?),
                "DOMAIN_MIN" => low = three(&words[1..])?,
                "DOMAIN_MAX" => high = three(&words[1..])?,
                w if w.starts_with(|c: char| c.is_ascii_alphabetic()) => {
                    return Err(bad("mot inconnu dans la table"));
                }
                _ => {
                    if values.len() >= MAX_SIDE.pow(3) {
                        return Err(bad("table de couleurs trop grosse"));
                    }
                    values.push(three(&words)?);
                }
            }
        }
        if low.iter().zip(&high).any(|(a, b)| a >= b) {
            return Err(bad("domaine de table vide"));
        }
        if let (Some(n), None) = (line_side, side) {
            return Self::from_line(&values, n, low, high);
        }
        let side = side.ok_or(bad("ce n'est pas une table de couleurs"))?;
        if values.len() != side.pow(3) {
            return Err(bad("table de couleurs incomplète"));
        }
        Ok(Self {
            side,
            low,
            high,
            values: Arc::new(values),
        })
    }

    /// Table à une dimension : une courbe par couleur, développée en 65 pas.
    fn from_line(values: &[[f32; 3]], n: usize, low: [f32; 3], high: [f32; 3]) -> Result<Self> {
        if values.len() != n {
            return Err(Error::Invalid("table de couleurs incomplète"));
        }
        let side = 65;
        let curve = |c: usize, i: usize| {
            let p = i as f32 / (side - 1) as f32 * (n - 1) as f32;
            let at = (p as usize).min(n - 2);
            values[at][c] + (values[at + 1][c] - values[at][c]) * (p - at as f32)
        };
        let mut out = Vec::with_capacity(side * side * side);
        for b in 0..side {
            for g in 0..side {
                for r in 0..side {
                    out.push([curve(0, r), curve(1, g), curve(2, b)]);
                }
            }
        }
        Ok(Self {
            side,
            low,
            high,
            values: Arc::new(out),
        })
    }

    pub fn at(&self, c: [f32; 3]) -> [f32; 3] {
        let last = (self.side - 1) as f32;
        let p: [f32; 3] = std::array::from_fn(|i| {
            ((c[i] - self.low[i]) / (self.high[i] - self.low[i])).clamp(0.0, 1.0) * last
        });
        let i: [usize; 3] = p.map(|v| (v as usize).min(self.side - 2));
        let f: [f32; 3] = std::array::from_fn(|k| p[k] - i[k] as f32);
        let get = |d: [usize; 3]| {
            self.values[((i[2] + d[2]) * self.side + i[1] + d[1]) * self.side + i[0] + d[0]]
        };
        // Du coin bas au coin haut, en avançant d'abord là où la part est la plus grande.
        let mut order = [0usize, 1, 2];
        order.sort_by(|a, b| f[*b].total_cmp(&f[*a]));
        let mut corner = [0usize; 3];
        let mut from = get(corner);
        let mut out = from;
        for k in order {
            corner[k] = 1;
            let to = get(corner);
            for c in 0..3 {
                out[c] += (to[c] - from[c]) * f[k];
            }
            from = to;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(n: usize, f: impl Fn([f32; 3]) -> [f32; 3]) -> String {
        let mut text = format!("# essai\nTITLE \"essai\"\nLUT_3D_SIZE {n}\n");
        let v = |i: usize| i as f32 / (n - 1) as f32;
        for b in 0..n {
            for g in 0..n {
                for r in 0..n {
                    let [x, y, z] = f([v(r), v(g), v(b)]);
                    text += &format!("{x} {y} {z}\n");
                }
            }
        }
        text
    }

    #[test]
    fn identity_and_known_tables() {
        let same = Lut::parse(&cube(17, |c| c)).unwrap();
        let swap = Lut::parse(&cube(9, |[r, g, b]| [b, g, r])).unwrap();
        for c in [
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.13, 0.77, 0.4],
            [0.5, 0.2, 0.93],
        ] {
            for (a, b) in same.at(c).iter().zip(c) {
                assert!((a - b).abs() < 1e-6);
            }
            for (a, b) in swap.at(c).iter().zip([c[2], c[1], c[0]]) {
                assert!((a - b).abs() < 1e-6);
            }
        }
        // Un gris reste gris, quelle que soit la courbe commune.
        let dark = Lut::parse(&cube(5, |c| c.map(|v| v * v))).unwrap();
        let [r, g, b] = dark.at([0.37; 3]);
        assert!((r - g).abs() < 1e-6 && (g - b).abs() < 1e-6);
    }

    #[test]
    fn one_dimension_and_domain() {
        let t = "LUT_1D_SIZE 3\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 2 2 2\n0 0 0\n0.5 0.5 0.5\n1 1 1\n";
        let l = Lut::parse(t).unwrap();
        for (a, b) in l.at([1.0, 0.5, 2.0]).iter().zip([0.5, 0.25, 1.0]) {
            assert!((a - b).abs() < 1e-6);
        }
    }

    #[test]
    fn damaged_files_are_refused() {
        let good = cube(4, |c| c);
        let short = good.rsplit_once("1 1 1").unwrap().0.to_owned();
        let nan = good.replacen("1 1 1", "1 NaN 1", 1);
        let exec = good.replacen("TITLE", "SCRIPT", 1);
        for bad in [short, nan, exec, String::new(), "LUT_3D_SIZE 100000".into()] {
            assert!(Lut::parse(&bad).is_err());
        }
    }
}
