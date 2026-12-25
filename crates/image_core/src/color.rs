//! Couleur : espace de travail sRGB linéaire non borné (ADR-02) et sorties.

/// Courbe sRGB prolongée symétriquement : une valeur hors de 0–1 n'est pas perdue.
pub fn encode(linear: f32) -> f32 {
    let v = linear.abs();
    let e = if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    e.copysign(linear)
}

pub fn decode(encoded: f32) -> f32 {
    let v = encoded.abs();
    let l = if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    };
    l.copysign(encoded)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gamut {
    Srgb,
    DisplayP3,
    AdobeRgb,
    /// En 16 bits seulement : 8 bits y laisseraient des paliers visibles.
    Prophoto,
}

pub const ADOBE_GAMMA: f32 = 563.0 / 256.0;

impl Gamut {
    pub const ALL: [Self; 4] = [Self::Srgb, Self::DisplayP3, Self::AdobeRgb, Self::Prophoto];

    /// Nom du profil écrit dans un export.
    pub fn profile(self) -> &'static str {
        match self {
            Self::Srgb => "sRGB",
            Self::DisplayP3 => "Display P3",
            Self::AdobeRgb => "Adobe RGB (1998) compatible",
            Self::Prophoto => "ProPhoto RGB compatible",
        }
    }

    /// Courbe du fichier, pour une valeur entre 0 et 1.
    fn encode(self, v: f32) -> f32 {
        match self {
            Self::Srgb | Self::DisplayP3 => encode(v),
            Self::AdobeRgb => v.powf(1.0 / ADOBE_GAMMA),
            Self::Prophoto if v < 1.0 / 512.0 => v * 16.0,
            Self::Prophoto => v.powf(1.0 / 1.8),
        }
    }
}

/// Primaires sRGB vers Display P3, en linéaire. Même blanc D65 : aucune adaptation.
const SRGB_TO_P3: [[f32; 3]; 3] = [
    [0.822_461_97, 0.177_538_03, 0.0],
    [0.033_194_2, 0.966_805_8, 0.0],
    [0.017_082_63, 0.072_397_44, 0.910_519_9],
];

/// Vers Adobe RGB (1998), même blanc.
const SRGB_TO_ADOBE: [[f32; 3]; 3] = [
    [0.715_125_6, 0.284_874_4, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.041_161_95, 0.958_838_05],
];
/// Vers ProPhoto, dont le blanc est D50 : adaptation de Bradford.
const SRGB_TO_PROPHOTO: [[f32; 3]; 3] = [
    [0.529_276_98, 0.330_154_5, 0.140_568_52],
    [0.098_365_86, 0.873_470_7, 0.028_163_43],
    [0.016_875_34, 0.117_659_41, 0.865_465_2],
];

/// Valeurs entières d'un fichier de sortie. Le moteur les écrit, le contrôle les recalcule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Output {
    pub gamut: Gamut,
    pub sixteen_bits: bool,
    /// Sans transparence, l'image est posée sur du blanc.
    pub alpha: bool,
}

impl Output {
    pub fn channels(self) -> usize {
        if self.alpha { 4 } else { 3 }
    }

    pub fn max(self) -> f32 {
        if self.sixteen_bits { 65535.0 } else { 255.0 }
    }

    /// `pixel` : 3 ou 4 valeurs linéaires. Rend jusqu'à 4 entiers.
    pub fn quantize(self, pixel: &[f32]) -> [u16; 4] {
        let alpha = pixel.get(3).copied().unwrap_or(1.0).clamp(0.0, 1.0);
        let mut c = [pixel[0], pixel[1], pixel[2]];
        if !self.alpha {
            c = c.map(|v| v * alpha + (1.0 - alpha));
        }
        let matrix = match self.gamut {
            Gamut::Srgb => None,
            Gamut::DisplayP3 => Some(SRGB_TO_P3),
            Gamut::AdobeRgb => Some(SRGB_TO_ADOBE),
            Gamut::Prophoto => Some(SRGB_TO_PROPHOTO),
        };
        if let Some(matrix) = matrix {
            c = matrix.map(|m| m[0] * c[0] + m[1] * c[1] + m[2] * c[2]);
        }
        let max = self.max();
        let q = |v: f32| (self.gamut.encode(v.clamp(0.0, 1.0)) * max).round() as u16;
        [q(c[0]), q(c[1]), q(c[2]), (alpha * max).round() as u16]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_integer_survives_the_round_trip() {
        for (max, sixteen_bits) in [(255u32, false), (65535, true)] {
            let out = Output {
                gamut: Gamut::Srgb,
                sixteen_bits,
                alpha: true,
            };
            for i in 0..=max {
                let v = decode(i as f32 / max as f32);
                assert_eq!(u32::from(out.quantize(&[v, v, v, 1.0])[1]), i);
            }
        }
    }

    #[test]
    fn values_outside_the_gamut_are_kept_while_working() {
        for v in [-0.2f32, 1.7] {
            assert!((decode(encode(v)) - v).abs() < 1e-5);
        }
    }

    #[test]
    fn display_p3_keeps_greys_and_shrinks_saturated_red() {
        let out = Output {
            gamut: Gamut::DisplayP3,
            sixteen_bits: false,
            alpha: false,
        };
        assert_eq!(out.quantize(&[1.0, 1.0, 1.0])[..3], [255, 255, 255]);
        // Valeur publiée pour le rouge sRGB exprimé en Display P3.
        assert_eq!(out.quantize(&[1.0, 0.0, 0.0])[..3], [234, 51, 35]);
    }

    #[test]
    fn transparency_becomes_white_without_alpha() {
        let out = Output {
            gamut: Gamut::Srgb,
            sixteen_bits: false,
            alpha: false,
        };
        assert_eq!(out.quantize(&[0.0, 0.0, 0.0, 0.0])[..3], [255, 255, 255]);
    }
}
