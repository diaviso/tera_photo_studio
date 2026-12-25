//! Taille exacte d'un résultat (doc 04).

use tp_image_core::stamp::{Mount, Place};
use tp_protocol::common::{DimensionSpec, Fit, Paper, PixelSize, RenditionSpec};

use crate::fault::{Fault, Result};

/// Plus grand résultat produit en 0.1 : 250 millions de pixels.
pub const MAX_PIXELS: u32 = 250_000_000;

pub fn pixels(s: PixelSize) -> u64 {
    u64::from(s.width) * u64::from(s.height)
}

/// Octets d'une image de travail de cette taille.
pub fn work_bytes(s: PixelSize, channels: u64) -> u64 {
    pixels(s) * channels * 4 + 64
}

/// Refuse un agrandissement qui n'en est pas un, ou une image démesurée.
pub fn target(
    from: PixelSize,
    wanted: Option<DimensionSpec>,
    upscale_only: bool,
) -> Result<PixelSize> {
    let (w, h) = (f64::from(from.width), f64::from(from.height));
    let scale = match wanted {
        None => 1.0,
        Some(DimensionSpec::Scale { factor }) => f64::from(u32::from(factor)),
        Some(DimensionSpec::LongEdge { pixels }) => f64::from(pixels) / w.max(h),
        Some(DimensionSpec::Box {
            width,
            height,
            fit: Fit::Contain,
            ..
        }) => (f64::from(width) / w).min(f64::from(height) / h),
        Some(DimensionSpec::Box { .. }) => return Err(Fault::invalid("errors.not_delivered")),
    };
    if wanted.is_some() && upscale_only && scale <= 1.0 {
        return Err(Fault::invalid("plan.already_large_enough"));
    }
    let side = |v: f64| (v * scale).round().max(1.0);
    let (w, h) = (side(w), side(h));
    if w * h > f64::from(MAX_PIXELS) || w.max(h) > 1_000_000.0 {
        return Err(Fault::invalid("plan.too_large"));
    }
    Ok(PixelSize {
        width: w as u32,
        height: h as u32,
    })
}

/// Un résultat mis dans le cadre d'un rendu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Framing {
    /// Taille de l'image, avant le cadre.
    pub inner: PixelSize,
    pub out: PixelSize,
    x: i64,
    y: i64,
    paper: f32,
}

impl Framing {
    pub fn untouched(&self, result: PixelSize) -> bool {
        self.inner == result && self.out == result
    }

    pub fn mount(&self) -> Mount {
        Mount {
            out: (self.out.width, self.out.height),
            x: self.x,
            y: self.y,
            paper: self.paper,
        }
    }

    /// Partie de l'image sous ce rectangle du cadre ; `None` : il est tout entier sur le papier.
    pub fn under(&self, at: Place) -> Option<Place> {
        let cut = |start: u32, length: u32, shift: i64, whole: u32| {
            let low = (i64::from(start) - shift).max(0);
            let high = (i64::from(start) + i64::from(length) - shift).min(i64::from(whole));
            (low < high).then_some((low as u32, (high - low) as u32))
        };
        let (x, width) = cut(at.x, at.width, self.x, self.inner.width)?;
        let (y, height) = cut(at.y, at.height, self.y, self.inner.height)?;
        Some(Place {
            x,
            y,
            width,
            height,
        })
    }
}

/// Taille et cadre d'un rendu. L'image garde toujours ses proportions.
pub fn framing(from: PixelSize, r: &RenditionSpec) -> Result<Framing> {
    let plain = |size| Framing {
        inner: size,
        out: size,
        x: 0,
        y: 0,
        paper: 1.0,
    };
    let Some(DimensionSpec::Box {
        width,
        height,
        fit: fit @ (Fit::Cover | Fit::Pad),
        paper,
    }) = r.dimension
    else {
        let size = target(from, r.dimension, false)?;
        // Une taille d'écran ne fait que réduire ; « seulement agrandir » ne réduit jamais.
        let keep = r.upscale_only == (pixels(size) < pixels(from));
        return Ok(plain(if keep { from } else { size }));
    };
    let out = PixelSize { width, height };
    let across = f64::from(width) / f64::from(from.width);
    let down = f64::from(height) / f64::from(from.height);
    let cover = fit == Fit::Cover;
    let scale = if cover {
        across.max(down)
    } else {
        across.min(down)
    };
    let side = |v: u32, frame: u32| {
        let v = (f64::from(v) * scale).round().max(1.0) as u32;
        if cover { v.max(frame) } else { v.min(frame) }
    };
    let inner = PixelSize {
        width: side(from.width, width),
        height: side(from.height, height),
    };
    if pixels(out).max(pixels(inner)) > u64::from(MAX_PIXELS) {
        return Err(Fault::invalid("plan.too_large"));
    }
    let middle = |frame: u32, image: u32| (i64::from(frame) - i64::from(image)).div_euclid(2);
    Ok(Framing {
        inner,
        out,
        x: middle(width, inner.width),
        y: middle(height, inner.height),
        paper: if paper == Some(Paper::Black) {
            0.0
        } else {
            1.0
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_exact_and_the_photo_keeps_its_shape() {
        let made = |from, fit| {
            let r = RenditionSpec {
                dimension: Some(DimensionSpec::Box {
                    width: 1772,
                    height: 1181,
                    fit,
                    paper: None,
                }),
                ..crate::flow_run::rendition("web-jpeg").unwrap()
            };
            framing(from, &r).unwrap()
        };
        let square = s(2000, 2000);
        let cut = made(square, Fit::Cover);
        assert_eq!((cut.inner, cut.out), (s(1772, 1772), s(1772, 1181)));
        assert_eq!((cut.x, cut.y), (0, -296));
        let bands = made(square, Fit::Pad);
        assert_eq!((bands.inner, bands.x, bands.y), (s(1181, 1181), 295, 0));
        // Un filigrane sur le papier ne couvre personne ; à cheval, seule l'image compte.
        let at = |x| Place {
            x,
            y: 10,
            width: 100,
            height: 20,
        };
        assert_eq!(bands.under(at(100)), None);
        let half = bands.under(at(250)).unwrap();
        assert_eq!((half.x, half.width), (0, 55));
    }
    use tp_protocol::common::ScaleFactor;

    fn s(width: u32, height: u32) -> PixelSize {
        PixelSize { width, height }
    }

    #[test]
    fn sizes_of_the_specification() {
        let edge = |pixels| Some(DimensionSpec::LongEdge { pixels });
        let from = s(3000, 2000);
        assert_eq!(target(from, edge(3840), true), Ok(s(3840, 2560)));
        assert_eq!(target(from, edge(7680), true), Ok(s(7680, 5120)));
        assert_eq!(target(from, edge(15360), true), Ok(s(15360, 10240)));
        assert_eq!(target(s(2000, 3000), edge(3840), true), Ok(s(2560, 3840)));
        let times = |factor| Some(DimensionSpec::Scale { factor });
        assert_eq!(
            target(from, times(ScaleFactor::X4), true),
            Ok(s(12000, 8000))
        );
        assert_eq!(target(s(1, 1), times(ScaleFactor::X8), true), Ok(s(8, 8)));
        assert_eq!(target(from, None, true), Ok(from));
        assert_eq!(target(from, edge(300), false), Ok(s(300, 200)));
        assert_eq!(target(s(4000, 1), edge(16), false), Ok(s(16, 1)));
    }

    #[test]
    fn refusals_are_explained() {
        let edge = |pixels| Some(DimensionSpec::LongEdge { pixels });
        let key = |r: Result<PixelSize>| r.unwrap_err().key;
        assert_eq!(
            key(target(s(3000, 2000), edge(3000), true)),
            "plan.already_large_enough"
        );
        assert_eq!(key(target(s(20000, 20000), None, true)), "plan.too_large");
        let cover = DimensionSpec::Box {
            width: 100,
            height: 100,
            fit: Fit::Cover,
            paper: None,
        };
        assert_eq!(
            key(target(s(30, 20), Some(cover), true)),
            "errors.not_delivered"
        );
    }
}
