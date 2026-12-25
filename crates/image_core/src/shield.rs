//! Masque protecteur des personnes, gardé à part de la photo (docs 05 et 19).
//!
//! Carte de la photo entière, non recadrée. 255 : protégé exactement. Moins de 255 :
//! transition vers le décor, toujours hors des zones. Une carte `incomplete` ne suffit
//! pas à elle seule : toute la photo est protégée tant que rien n'est confirmé.
//!
//! Fichier : « TPSHIELD », cinq mots de 32 bits petit-boutistes (version, carte complète
//! ou non, largeur, hauteur, octets de la carte), la carte comprimée, puis le SHA-256 de
//! tout ce qui précède. Une carte n'a qu'un seul fichier possible.

use sha2::{Digest, Sha256};

use crate::{Error, Result};

const MAGIC: &[u8; 8] = b"TPSHIELD";
const VERSION: u32 = 1;
const HEADER: usize = 28;
const HASH: usize = 32;
/// Suite de valeurs égales à partir de laquelle la répétition est plus courte.
const REPEAT: usize = 4;

/// Zones protégées d'une photo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shield {
    width: u32,
    height: u32,
    cells: Vec<u8>,
    complete: bool,
}

impl Shield {
    /// Grand côté de toutes les cartes, en cellules.
    pub const EDGE: u32 = 1024;
    /// Protection entière.
    pub const FULL: u8 = 255;

    /// Taille de la carte d'une photo. `None` si la photo n'a pas de surface.
    pub fn size_for(width: u32, height: u32) -> Option<(u32, u32)> {
        let long = u64::from(width.max(height));
        if width == 0 || height == 0 {
            return None;
        }
        let side = |n: u32| {
            let cells = (u64::from(n) * u64::from(Self::EDGE) * 2 + long) / (2 * long);
            (cells as u32).max(1)
        };
        Some((side(width), side(height)))
    }

    /// Carte incomplète : elle protège toute la photo, quelles que soient ses cellules.
    pub fn new(width: u32, height: u32, cells: Vec<u8>) -> Result<Self> {
        let sides = width.max(height) == Self::EDGE && width.min(height) >= 1;
        if !sides || cells.len() as u64 != u64::from(width) * u64::from(height) {
            return Err(Error::Invalid("masque refusé"));
        }
        Ok(Self {
            width,
            height,
            cells,
            complete: false,
        })
    }

    /// Les zones suffisent : le reste de la photo est libre. À n'appeler que pour une
    /// couverture fiable, ou confirmée par l'utilisateur (ADR-12).
    #[must_use]
    pub fn completed(self) -> Self {
        Self {
            complete: true,
            ..self
        }
    }

    pub fn is_complete(&self) -> bool {
        self.complete
    }

    /// Largeur et hauteur de la carte.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Cellules, ligne après ligne.
    pub fn cells(&self) -> &[u8] {
        &self.cells
    }

    /// Aucune zone, même partielle.
    pub fn is_empty(&self) -> bool {
        self.cells.iter().all(|c| *c == 0)
    }

    /// Les proportions sont-elles celles de cette photo ?
    pub fn fits(&self, width: u32, height: u32) -> bool {
        Self::size_for(width, height)
            .is_some_and(|(w, h)| w.abs_diff(self.width) <= 1 && h.abs_diff(self.height) <= 1)
    }

    /// Réunit deux cartes : jamais moins protégé que l'une ou l'autre.
    pub fn join(&mut self, other: &Self) -> Result<()> {
        if self.size() != other.size() {
            return Err(Error::Invalid("masques de tailles différentes"));
        }
        for (a, b) in self.cells.iter_mut().zip(&other.cells) {
            *a = (*a).max(*b);
        }
        self.complete &= other.complete;
        Ok(())
    }

    /// Contenu du fichier.
    pub fn encode(&self) -> Vec<u8> {
        let packed = pack(&self.cells);
        let mut out = Vec::with_capacity(HEADER + packed.len() + HASH);
        out.extend_from_slice(MAGIC);
        let complete = u32::from(self.complete);
        let words = [
            VERSION,
            complete,
            self.width,
            self.height,
            packed.len() as u32,
        ];
        for w in words {
            out.extend_from_slice(&w.to_le_bytes());
        }
        out.extend_from_slice(&packed);
        let hash = Sha256::digest(&out);
        out.extend_from_slice(&hash);
        out
    }

    /// Relit un fichier. Refuse tout ce que [`Self::encode`] n'aurait pas écrit.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let bad = Error::Invalid("masque abîmé");
        let word = |i: usize| {
            let four = bytes.get(8 + i * 4..12 + i * 4)?;
            Some(u32::from_le_bytes([four[0], four[1], four[2], four[3]]))
        };
        let shield = (|| {
            if bytes.get(..8)? != MAGIC || word(0)? != VERSION {
                return None;
            }
            let (width, height) = (word(2)?, word(3)?);
            // Borné avant toute allocation.
            if width > Self::EDGE || height > Self::EDGE {
                return None;
            }
            let packed = bytes.get(HEADER..bytes.len().checked_sub(HASH)?)?;
            let cells = unpack(packed, width as usize * height as usize)?;
            let shield = Self::new(width, height, cells).ok()?;
            match word(1)? {
                0 => Some(shield),
                1 => Some(shield.completed()),
                _ => None,
            }
        })();
        // Longueur, empreinte et forme unique sont contrôlées d'un coup.
        shield.filter(|s| s.encode() == bytes).ok_or(bad)
    }
}

/// Nombre écrit par paquets de 7 bits, du plus faible au plus fort.
fn put(out: &mut Vec<u8>, mut n: usize) {
    while n >= 128 {
        out.push(n as u8 | 128);
        n >>= 7;
    }
    out.push(n as u8);
}

fn take(bytes: &mut &[u8]) -> Option<usize> {
    let mut n = 0;
    for shift in [0, 7, 14, 21] {
        let (first, rest) = bytes.split_first()?;
        *bytes = rest;
        n |= usize::from(first & 127) << shift;
        if first & 128 == 0 {
            return Some(n);
        }
    }
    None
}

/// Chaque groupe : longueur × 2, plus 1 pour une valeur répétée ; puis la ou les valeurs.
fn pack(cells: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let single = |out: &mut Vec<u8>, cells: &[u8]| {
        if !cells.is_empty() {
            put(out, cells.len() * 2);
            out.extend_from_slice(cells);
        }
    };
    let (mut from, mut at) = (0, 0);
    while at < cells.len() {
        let same = cells[at..].iter().take_while(|c| **c == cells[at]).count();
        if same >= REPEAT {
            single(&mut out, &cells[from..at]);
            put(&mut out, same * 2 + 1);
            out.push(cells[at]);
            from = at + same;
        }
        at += same;
    }
    single(&mut out, &cells[from..]);
    out
}

fn unpack(mut bytes: &[u8], len: usize) -> Option<Vec<u8>> {
    let mut cells = Vec::with_capacity(len);
    while !bytes.is_empty() {
        let n = take(&mut bytes)?;
        let (count, repeated) = (n / 2, n % 2 == 1);
        if count == 0 || count > len - cells.len() {
            return None;
        }
        let (values, rest) = bytes.split_at_checked(if repeated { 1 } else { count })?;
        bytes = rest;
        if repeated {
            cells.resize(cells.len() + count, values[0]);
        } else {
            cells.extend_from_slice(values);
        }
    }
    (cells.len() == len).then_some(cells)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::develop::{Developer, Recipe};
    use crate::geometry::Rect;
    use crate::mask::Shade;
    use crate::raster::{Info, Memory, Space};

    /// Un disque plein, puis une pente jusqu'à zéro.
    fn disc(width: u32, height: u32) -> Shield {
        let (cx, cy) = (width as f32 * 0.4, height as f32 * 0.5);
        let r = width.min(height) as f32 * 0.2;
        let cells = (0..width * height).map(|i| {
            let (x, y) = ((i % width) as f32 + 0.5 - cx, (i / width) as f32 + 0.5 - cy);
            let far = (x.hypot(y) - r) / r;
            if far <= 0.0 {
                255
            } else {
                ((1.0 - far).max(0.0) * 254.0) as u8
            }
        });
        Shield::new(width, height, cells.collect()).unwrap()
    }

    #[test]
    fn a_map_follows_the_shape_of_its_photo() {
        assert_eq!(Shield::size_for(6000, 4000), Some((1024, 683)));
        assert_eq!(Shield::size_for(4096, 2731), Some((1024, 683)));
        assert_eq!(Shield::size_for(3000, 4000), Some((768, 1024)));
        assert_eq!(Shield::size_for(1, 1_000_000), Some((1, 1024)));
        assert_eq!(Shield::size_for(0, 10), None);
        let map = disc(1024, 683);
        assert!(map.fits(6000, 4000) && !map.fits(4000, 6000) && !map.fits(6000, 4100));
        assert!(Shield::new(1000, 683, vec![0; 683_000]).is_err());
        assert!(Shield::new(1024, 683, vec![0; 683]).is_err());
    }

    #[test]
    fn a_file_comes_back_identical_and_stays_small() {
        for map in [
            disc(1024, 683),
            disc(768, 1024).completed(),
            Shield::new(1024, 1, (0..1024).map(|i| i as u8).collect()).unwrap(),
            Shield::new(1024, 1024, vec![0; 1 << 20]).unwrap(),
        ] {
            let file = map.encode();
            assert_eq!(file, map.encode());
            assert_eq!(Shield::decode(&file).unwrap(), map);
        }
        let empty = Shield::new(1024, 1024, vec![0; 1 << 20]).unwrap();
        assert!(empty.encode().len() < 80);
        // Très large pente, presque sans répétition : un octet par cellule de la pente.
        let size = disc(1024, 683).encode().len();
        assert!(size < 1024 * 683 / 4, "{size}");
    }

    #[test]
    fn a_damaged_file_is_refused() {
        let good = disc(1024, 64).completed().encode();
        assert!(Shield::decode(&good).is_ok());
        for at in (0..good.len()).step_by(7).chain(0..HEADER) {
            for flip in [1u8, 0x80, 0xff] {
                let mut bad = good.clone();
                bad[at] ^= flip;
                assert!(Shield::decode(&bad).is_err(), "octet {at} changé");
            }
        }
        for cut in [0, 7, HEADER, HEADER + HASH, good.len() - 1] {
            assert!(Shield::decode(&good[..cut]).is_err(), "coupé à {cut}");
        }
        assert!(Shield::decode(&[good.clone(), vec![0]].concat()).is_err());
    }

    /// Une empreinte juste ne suffit pas : la carte doit être écrite de la seule façon admise.
    #[test]
    fn a_file_with_a_valid_hash_but_another_writing_is_refused() {
        let sealed = |complete: u32, width: u32, height: u32, packed: &[u8]| {
            let mut out = MAGIC.to_vec();
            for w in [VERSION, complete, width, height, packed.len() as u32] {
                out.extend_from_slice(&w.to_le_bytes());
            }
            out.extend_from_slice(packed);
            let hash = Sha256::digest(&out);
            out.extend_from_slice(&hash);
            out
        };
        let run = |n: usize, v: u8| {
            let mut out = Vec::new();
            put(&mut out, n * 2 + 1);
            out.push(v);
            out
        };
        assert!(Shield::decode(&sealed(1, 1024, 1, &run(1024, 9))).is_ok());
        let halves = [run(512, 9), run(512, 9)].concat();
        for (complete, width, height, packed) in [
            (1, 1024, 1, halves),
            (2, 1024, 1, run(1024, 9)),
            (1, 1024, 1, run(1023, 9)),
            (1, 1024, 1, run(1025, 9)),
            (1, 1024, 1, Vec::new()),
            (1, 1024, 1, vec![0xff; 6]),
            (1, 512, 2, run(1024, 9)),
            (1, u32::MAX, u32::MAX, run(1024, 9)),
        ] {
            assert!(Shield::decode(&sealed(complete, width, height, &packed)).is_err());
        }
    }

    #[test]
    fn joining_never_protects_less() {
        let (a, mut b) = (disc(1024, 700), disc(1024, 700).completed());
        b.cells.reverse();
        let mut both = a.clone();
        both.join(&b).unwrap();
        let more = |x: &Shield| both.cells.iter().zip(&x.cells).all(|(u, v)| u >= v);
        assert!(more(&a) && more(&b) && !both.is_complete());
        assert!(both.join(&disc(1024, 683)).is_err());
    }

    #[test]
    fn an_incomplete_map_protects_the_whole_photo() {
        let map = disc(1024, 683);
        let (closed, open) = (Shade::guard(&map), Shade::guard(&map.clone().completed()));
        assert_eq!((closed.at(0.99, 0.01), open.at(0.99, 0.01)), (1.0, 0.0));
        assert_eq!((closed.at(0.4, 0.5), open.at(0.4, 0.5)), (1.0, 1.0));
        // Même une carte vide : sans confirmation, rien n'est libre.
        let none = Shield::new(1024, 1024, vec![0; 1 << 20]).unwrap();
        assert!(none.is_empty() && Shade::guard(&none).at(0.5, 0.5) == 1.0);
        assert_eq!(Shade::guard(&none.completed()).at(0.5, 0.5), 0.0);
    }

    /// Dans une vraie recette : pas un bit de changé dans les zones protégées, même après
    /// un quart de tour et un recadrage.
    #[test]
    fn a_local_setting_never_reaches_a_protected_pixel() {
        let (w, h) = (300u32, 200u32);
        let samples = (0..w * h * 3).map(|i| (i % 97) as f32 / 97.0).collect();
        let info = Info::new(w, h, 3, Space::LinearSrgb).unwrap();
        let mut photo = Memory { info, samples };
        let local = r#"[{"shape": {"kind": "linear", "from": [0, 1.9], "to": [0, 2]},
            "invert": false, "disabled": false, "adjustments": {"exposure_ev": 1}}]"#;
        let frame =
            r#""rotation_deg": 90, "crop": {"x": 0.1, "y": 0.2, "width": 0.8, "height": 0.7}"#;
        let mut render = |text: &str, protect: Option<&Shield>| {
            let a = serde_json::from_str(text).unwrap();
            let mut recipe = Recipe::new(&a);
            recipe.protect = protect.map(|s| Arc::new(Shade::guard(s)));
            let d = Developer::new(&recipe, (w, h), &Arc::default(), 0).unwrap();
            let (width, height) = d.size();
            let whole = Rect {
                x: 0,
                y: 0,
                width,
                height,
            };
            (d.render(&mut photo, whole).unwrap(), width as usize)
        };
        let map = disc(1024, 683);
        let shade = Shade::guard(&map.clone().completed());
        for frame in ["", frame] {
            let comma = if frame.is_empty() { "" } else { "," };
            let with = format!("{{{frame}{comma} \"masks\": {local}}}");
            let (plain, wide) = render(&format!("{{{frame}}}"), None);
            assert_ne!(render(&with, None).0, plain);
            assert_eq!(render(&with, Some(&map)).0, plain, "carte incomplète");
            let (kept, _) = render(&with, Some(&map.clone().completed()));
            let (mut inside, mut free) = (0, 0);
            for (i, (a, b)) in kept.chunks(3).zip(plain.chunks(3)).enumerate() {
                let (i, j) = ((i % wide) as f32 + 0.5, (i / wide) as f32 + 0.5);
                // Quart de tour : la gauche du cadre vient du bas de la photo.
                let (x, y) = if frame.is_empty() {
                    (i / 300.0, j / 200.0)
                } else {
                    ((j + 60.0) / 300.0, (180.0 - i) / 200.0)
                };
                if shade.at(x, y) == 1.0 {
                    inside += 1;
                    assert_eq!(a, b);
                } else if shade.at(x, y) == 0.0 && b.iter().all(|v| (0.1..0.4).contains(v)) {
                    free += 1;
                    assert_ne!(a, b);
                }
            }
            assert!(inside > 2000 && free > 2000, "{inside} et {free}");
        }
    }

    /// Là où les quatre cellules voisines protègent entièrement, l'interpolation rend 1
    /// exactement, à toute taille d'image.
    #[test]
    fn full_protection_survives_interpolation_exactly() {
        let map = disc(1024, 683).completed();
        let shade = Shade::guard(&map);
        let full = |x: i64, y: i64| {
            let (x, y) = (x.clamp(0, 1023) as usize, y.clamp(0, 682) as usize);
            map.cells[y * 1024 + x] == Shield::FULL
        };
        let mut inside = 0;
        for (w, h) in [(5999u32, 4001u32), (640, 427), (12_000, 8004)] {
            for i in 0..40_000u32 {
                let (px, py) = (i.wrapping_mul(7919) % w, i.wrapping_mul(104_729) % h);
                let (x, y) = ((px as f32 + 0.5) / w as f32, (py as f32 + 0.5) / h as f32);
                let (cx, cy) = ((x * 1024.0) as i64, (y * 683.0) as i64);
                let around = (-1..=1).all(|j| (-1..=1).all(|i| full(cx + i, cy + j)));
                let v = shade.at(x, y);
                assert!((0.0..=1.0).contains(&v));
                if around {
                    inside += 1;
                    assert_eq!(v, 1.0);
                }
            }
        }
        assert!(inside > 5000, "{inside}");
    }
}
