//! Profils de couleur, par Little CMS 2, à l'entrée et à la sortie seulement (ADR-02).

use lcms2::{
    CIExyY, CIExyYTRIPLE, ColorSpaceSignature, DisallowCache, Flags, GlobalContext, InfoType,
    Intent, Locale, MLU, PixelFormat, Profile, ProfileClassSignature, Tag, TagSignature, ToneCurve,
    Transform,
};
use tp_image_core::color::{ADOBE_GAMMA, Gamut, encode};
use tp_image_core::tone::{luminance, to_oklab};

use crate::{Result, internal, unsupported};

type Convert<T> = Transform<T, [f32; 3], GlobalContext, DisallowCache>;

pub enum Source {
    /// Pas de profil, profil illisible, ou profil équivalent à sRGB.
    Srgb,
    Rgb(Convert<[f32; 3]>),
    Gray(Convert<f32>),
    /// Quatre encres, de 0 à 100.
    Ink(Convert<[f32; 4]>),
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

fn convert<T: lcms2::Pod>(
    profile: &Profile,
    format: PixelFormat,
    more: Flags,
) -> Option<Convert<T>> {
    let working = rgb(SRGB, &D65, &ToneCurve::new(1.0)).ok()?;
    let flags = Flags::NO_CACHE | Flags::HIGHRES_PRECALC | more;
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

/// Le noir de l'appareil et celui de l'écran se correspondent.
const BLACK: Flags = Flags::BLACKPOINT_COMPENSATION;

/// Nom lisible d'un profil.
fn name(profile: &Profile) -> Option<String> {
    let name = profile.info(InfoType::Description, Locale::none())?;
    let name: String = name.chars().filter(|c| !c.is_control()).take(120).collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// `channels` : 1 et 2 pour du gris. `ink` : quatre encres.
pub fn input(icc: Option<&[u8]>, channels: usize, ink: bool) -> Input {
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
    let usual = Flags::default();
    let source = match (profile.color_space(), channels, ink) {
        (ColorSpaceSignature::CmykData, 4, true) => {
            convert(&profile, PixelFormat::CMYK_FLT, BLACK).map(Source::Ink)
        }
        (ColorSpaceSignature::RgbData, 3 | 4, false) => {
            convert(&profile, PixelFormat::RGB_FLT, usual).map(|t| {
                if is_srgb(&t) {
                    Source::Srgb
                } else {
                    Source::Rgb(t)
                }
            })
        }
        (ColorSpaceSignature::GrayData, 1 | 2, false) => {
            convert(&profile, PixelFormat::GRAY_FLT, usual).map(Source::Gray)
        }
        _ => None,
    };
    let Some(source) = source else {
        return none(true);
    };
    Input {
        source,
        name: Some(name(&profile).unwrap_or_else(|| "ICC".into())),
        ignored: false,
    }
}

type Leave<T> = Transform<[f32; 3], T, GlobalContext, DisallowCache>;

/// Aller vers un appareil, et retour dans l'espace de travail.
pub struct Trip<T> {
    /// Les couleurs que l'appareil sait rendre ne bougent pas.
    strict: Leave<T>,
    /// Avec le resserrement prévu par le profil.
    soft: Option<Leave<T>>,
    back: Convert<T>,
    limit: fn(T) -> T,
}

impl<T: lcms2::Pod> Trip<T> {
    fn new(profile: &Profile, format: PixelFormat, soft: bool, limit: fn(T) -> T) -> Option<Self> {
        let working = rgb(SRGB, &D65, &ToneCurve::new(1.0)).ok()?;
        let leave = |intent| {
            let flags = Flags::NO_CACHE | Flags::HIGHRES_PRECALC | BLACK;
            let context = GlobalContext::new();
            let from = PixelFormat::RGB_FLT;
            Transform::new_flags_context(context, &working, from, profile, format, intent, flags)
                .ok()
        };
        Some(Self {
            strict: leave(Intent::RelativeColorimetric)?,
            soft: if soft {
                Some(leave(Intent::Perceptual)?)
            } else {
                None
            },
            back: convert(profile, format, BLACK)?,
            limit,
        })
    }

    fn turn(&self, leave: &Leave<T>, colours: &[[f32; 3]]) -> Vec<[f32; 3]> {
        let mut inside = vec![T::zeroed(); colours.len()];
        leave.transform_pixels(colours, &mut inside);
        for v in &mut inside {
            *v = (self.limit)(*v);
        }
        let mut out = vec![[0.0f32; 3]; colours.len()];
        self.back.transform_pixels(&inside, &mut out);
        out
    }

    fn proof(&self, colours: &[[f32; 3]]) -> Vec<([f32; 3], bool)> {
        let strict = self.turn(&self.strict, colours);
        let lost = colours.iter().zip(&strict).map(|(a, b)| is_lost(*a, *b));
        let lost: Vec<bool> = lost.collect();
        let shown = match &self.soft {
            Some(soft) => self.turn(soft, colours),
            None => strict,
        };
        shown.into_iter().zip(lost).collect()
    }
}

/// Écart, dans OKLab multiplié par cent, à partir duquel une couleur est dite perdue. Un profil
/// d'imprimante fait de lui-même un aller-retour à un ou deux points près, davantage dans les
/// ombres : la clarté y compte pour moitié.
const LOST: f32 = 4.0;

fn is_lost(wanted: [f32; 3], got: [f32; 3]) -> bool {
    // Un blanc brûlé n'est pas une teinte perdue.
    let bright = luminance(wanted).max(1.0);
    let (a, b) = (to_oklab(wanted.map(|v| v / bright)), to_oklab(got));
    let [light, green, blue] = [(a[0] - b[0]) / 2.0, a[1] - b[1], a[2] - b[2]];
    (light * light + green * green + blue * blue).sqrt() * 100.0 > LOST
}

/// Écran ou imprimante décrit par un profil importé.
pub enum Device {
    Rgb(Trip<[f32; 3]>),
    Ink(Trip<[f32; 4]>),
}

impl Device {
    /// `soft` : prépare aussi le rendu perceptif. Rend le nom du profil.
    pub fn open(icc: &[u8], soft: bool) -> Result<(Self, Option<String>)> {
        let refused = || unsupported("profil de couleur illisible").because("import.not_a_profile");
        let profile = Profile::new_icc(icc).map_err(|_| refused())?;
        let device = match (profile.device_class(), profile.color_space()) {
            (
                ProfileClassSignature::DisplayClass | ProfileClassSignature::OutputClass,
                ColorSpaceSignature::RgbData,
            ) => {
                let limit = |v: [f32; 3]| v.map(|v| v.clamp(0.0, 1.0));
                Trip::new(&profile, PixelFormat::RGB_FLT, soft, limit).map(Self::Rgb)
            }
            (ProfileClassSignature::OutputClass, ColorSpaceSignature::CmykData) => {
                let limit = |v: [f32; 4]| v.map(|v| v.clamp(0.0, 100.0));
                Trip::new(&profile, PixelFormat::CMYK_FLT, soft, limit).map(Self::Ink)
            }
            _ => None,
        };
        Ok((device.ok_or(refused())?, name(&profile)))
    }

    /// Ce que l'appareil montrerait de chaque couleur, et si elle est perdue.
    pub fn proof(&self, colours: &[[f32; 3]]) -> Vec<([f32; 3], bool)> {
        match self {
            Self::Rgb(t) => t.proof(colours),
            Self::Ink(t) => t.proof(colours),
        }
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
