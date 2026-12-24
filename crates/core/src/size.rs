//! Taille exacte d'un résultat (doc 04).

use tp_protocol::common::{DimensionSpec, Fit, PixelSize};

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

#[cfg(test)]
mod tests {
    use super::*;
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
        };
        assert_eq!(
            key(target(s(30, 20), Some(cover), true)),
            "errors.not_delivered"
        );
    }
}
