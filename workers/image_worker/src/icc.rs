//! Profils de couleur, par Little CMS 2, à l'entrée et à la sortie seulement (ADR-02).

use lcms2::{
    CIExyY, CIExyYTRIPLE, ColorSpaceSignature, DisallowCache, Flags, GlobalContext, InfoType,
    Intent, Locale, MLU, PixelFormat, Profile, Tag, TagSignature, ToneCurve, Transform,
};
use tp_image_core::color::{ADOBE_GAMMA, Gamut, encode};

use crate::{Result, internal};

type Convert<T> = Transform<T, [f32; 3], GlobalContext, DisallowCache>;

pub enum Source {
    /// Pas de profil, profil illisible, ou profil équivalent à sRGB.
    Srgb,
    Rgb(Convert<[f32; 3]>),
    Gray(Convert<f32>),
}

pub struct Input {
    pub source: Source,
    /// Nom du profil utilisé.
    pub name: Option<String>,
    /// Un profil existait, mais il est inutilisable.
    pub ignored: bool,
}

const D65: CIExyY = CIExyY {
    x: 0.3127,
    y: 0.3290,
    Y: 1.0,
};

const D50: CIExyY = CIExyY {
    x: 0.3457,
    y: 0.3585,
    Y: 1.0,
};

fn rgb(primaries: [(f64, f64); 3], white: &CIExyY, curve: &ToneCurve) -> Result<Profile> {
    let [r, g, b] = primaries.map(|(x, y)| CIExyY { x, y, Y: 1.0 });
    let triple = CIExyYTRIPLE {
        Red: r,
        Green: g,
        Blue: b,
    };
    Profile::new_rgb(white, &triple, &[curve, curve, curve]).map_err(|_| internal("profil refusé"))
}

const SRGB: [(f64, f64); 3] = [(0.64, 0.33), (0.30, 0.60), (0.15, 0.06)];
const P3: [(f64, f64); 3] = [(0.680, 0.320), (0.265, 0.690), (0.150, 0.060)];
const ADOBE: [(f64, f64); 3] = [(0.64, 0.33), (0.21, 0.71), (0.15, 0.06)];
const PROPHOTO: [(f64, f64); 3] = [
    (0.734_699, 0.265_301),
    (0.159_597, 0.840_403),
    (0.036_598, 0.000_105),
];

fn convert<T: lcms2::Pod>(profile: &Profile, format: PixelFormat) -> Option<Convert<T>> {
    let working = rgb(SRGB, &D65, &ToneCurve::new(1.0)).ok()?;
    let flags = Flags::NO_CACHE | Flags::HIGHRES_PRECALC;
    let intent = Intent::RelativeColorimetric;
    Transform::new_flags_context(
        GlobalContext::new(),
        profile,
        format,
        &working,
        PixelFormat::RGB_FLT,
        intent,
        flags,
    )
    .ok()
}

/// Un profil sRGB, d'où qu'il vienne, est remplacé par la formule exacte.
fn is_srgb(t: &Convert<[f32; 3]>) -> bool {
    let steps = [0.0f32, 0.25, 0.5, 0.75, 1.0];
    let mut colours = Vec::new();
    for r in steps {
        for g in steps {
            colours.extend(steps.map(|b| [r, g, b]));
        }
    }
    let mut out = vec![[0.0f32; 3]; colours.len()];
    t.transform_pixels(&colours, &mut out);
    let close = |(a, b): (&f32, &f32)| (a - encode(*b)).abs() < 0.004;
    let mut pairs = colours.iter().zip(&out);
    pairs.all(|(a, b)| a.iter().zip(b).all(close))
}

pub fn input(icc: Option<&[u8]>, gray: bool) -> Input {
    let none = |ignored| Input {
        source: Source::Srgb,
        name: None,
        ignored,
    };
    let Some(icc) = icc.filter(|b| !b.is_empty()) else {
        return none(false);
    };
    let Ok(profile) = Profile::new_icc(icc) else {
        return none(true);
    };
    let source = match (profile.color_space(), gray) {
        (ColorSpaceSignature::RgbData, false) => convert(&profile, PixelFormat::RGB_FLT).map(|t| {
            if is_srgb(&t) {
                Source::Srgb
            } else {
                Source::Rgb(t)
            }
        }),
        (ColorSpaceSignature::GrayData, true) => {
            convert(&profile, PixelFormat::GRAY_FLT).map(Source::Gray)
        }
        _ => None,
    };
    let Some(source) = source else {
        return none(true);
    };
    let name = profile.info(InfoType::Description, Locale::none());
    let clean = |n: String| -> String {
        let n = n
            .chars()
            .filter(|c| !c.is_control())
            .take(120)
            .collect::<String>();
        n.trim().to_owned()
    };
    Input {
        source,
        name: Some(
            name.map(clean)
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "ICC".into()),
        ),
        ignored: false,
    }
}

/// L'un de nos profils, à l'octet près.
pub fn is_ours(icc: &[u8]) -> bool {
    let same = |g| output(g).is_ok_and(|ours| ours == icc);
    Gamut::ALL.into_iter().any(same)
}

/// Profil écrit dans un export. Toujours le même, à l'octet près.
pub fn output(gamut: Gamut) -> Result<Vec<u8>> {
    let failed = |_| internal("profil de sortie impossible");
    // Forme paramétrique à cinq valeurs : une droite près du noir, puis une puissance.
    let bent = |p: [f64; 5]| ToneCurve::new_parametric(4, &p).map_err(failed);
    let srgb = [2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045];
    let (primaries, white, curve) = match gamut {
        Gamut::Srgb => (SRGB, D65, bent(srgb)?),
        Gamut::DisplayP3 => (P3, D65, bent(srgb)?),
        Gamut::AdobeRgb => (ADOBE, D65, ToneCurve::new(ADOBE_GAMMA.into())),
        Gamut::Prophoto => {
            let curve = bent([1.8, 1.0, 0.0, 1.0 / 16.0, 1.0 / 32.0])?;
            (PROPHOTO, D50, curve)
        }
    };
    let mut profile = rgb(primaries, &white, &curve)?;
    let mut text = MLU::new(1);
    text.set_text(gamut.profile(), Locale::new("en_US"));
    profile.write_tag(TagSignature::ProfileDescriptionTag, Tag::MLU(&text));
    let mut bytes = profile.icc().map_err(failed)?;
    // La date de création rendrait deux exports identiques différents.
    if let Some(date) = bytes.get_mut(24..36) {
        date.copy_from_slice(&[7, 234, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0]);
    }
    Ok(bytes)
}
