//! Photos HEIC des iPhone : lues par les extensions de Windows, si elles sont là (ADR-26).

use tp_heif::{Error, Missing, Photo, Pixels};
use tp_image_core::color::Gamut;

use crate::codec::{Header, Kind, Samples};
use crate::exif::Exif;
use crate::{Failure, Result, damaged, icc, legend, unsupported};

pub use tp_heif::is_heif as is_heic;

fn failed(e: Error) -> Failure {
    let absent = |reason| unsupported("extension de Windows absente").because(reason);
    match e {
        Error::Unsupported => unsupported("HEIC particulier").because("import.heic_unusual"),
        Error::Damaged => damaged("HEIC abîmé"),
        Error::Memory => Failure {
            code: tp_protocol::common::ErrorCode::OutOfSpace,
            ..damaged("mémoire insuffisante")
        },
        Error::Missing(Missing::Media) => absent("import.heic_media"),
        Error::Missing(Missing::Image) => absent("import.heic_image"),
        Error::Missing(Missing::Video) => absent("import.heic_video"),
        Error::Missing(Missing::Both) => absent("import.heic_both"),
    }
}

/// Profil du fichier, ou celui que ses codes désignent (norme H.273). Des couleurs pour
/// écran HDR seraient fausses une fois lues comme les autres : elles sont refusées.
fn profile(photo: &mut Photo) -> Result<Option<Vec<u8>>> {
    if let Some(icc) = photo.icc.take() {
        return Ok(Some(icc));
    }
    match photo.coded_colour {
        None | Some((1 | 2, 1 | 2 | 6 | 13)) => Ok(None),
        Some((12, 1 | 2 | 6 | 13)) => icc::output(Gamut::DisplayP3).map(Some),
        Some(_) => Err(failed(Error::Unsupported)),
    }
}

/// Une photo que Windows ne saura pas lire est refusée dès l'en-tête, avec ce qui manque.
pub fn header(bytes: &[u8]) -> Result<Header> {
    let mut photo = tp_heif::read(bytes).map_err(failed)?;
    let icc = profile(&mut photo)?;
    tp_heif::support().map_err(|m| failed(Error::Missing(m)))?;
    let exif = Exif::parse(&photo.exif);
    Ok(Header {
        kind: Kind::Heic,
        width: photo.width,
        height: photo.height,
        channels: 3,
        ink: false,
        sixteen_bits: photo.bits > 8,
        icc,
        // Le sens noté dans l'EXIF répète celui du fichier : il ne compte pas (ISO 23008-12).
        orientation: photo.orientation,
        legend: legend::read(&[], &photo.xmp, &exif),
        exif,
        kelvin: None,
        white: None,
        more_pages: photo.more_pages,
    })
}

pub fn decode(bytes: &[u8]) -> Result<Samples> {
    let photo = tp_heif::read(bytes).map_err(failed)?;
    Ok(match tp_heif::decode(bytes, &photo).map_err(failed)? {
        Pixels::Eight(v) => Samples::Eight(v),
        Pixels::Sixteen(v) => Samples::Sixteen(v),
    })
}
