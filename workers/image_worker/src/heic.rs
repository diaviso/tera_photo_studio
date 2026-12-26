//! Photos HEIC des iPhone : décompressées par libde265, dans une DLL séparée (ADR-26).

use std::path::Path;
use std::sync::OnceLock;

use tp_heif::{Coded, Error, Library, Pixels};
use tp_image_core::color::Gamut;

use crate::codec::{Header, Kind, Samples};
use crate::exif::Exif;
use crate::{Failure, Result, damaged, icc, legend, unsupported};

pub use tp_heif::is_heif as is_heic;

static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();

/// Charge libde265. Appelé une fois, au démarrage, quand le cœur a vérifié la DLL.
pub fn load(path: &Path) -> bool {
    LIBRARY.get_or_init(|| Library::load(path)).is_some()
}

fn library() -> Result<&'static Library> {
    let absent = || unsupported("lecteur HEIC absent").because("import.heic_absent");
    let library = LIBRARY.get().and_then(Option::as_ref);
    library.ok_or_else(absent)
}

fn failed(e: Error) -> Failure {
    match e {
        Error::Unsupported => unsupported("HEIC particulier").because("import.heic_unusual"),
        Error::Damaged => damaged("HEIC abîmé"),
        Error::Memory => Failure {
            code: tp_protocol::common::ErrorCode::OutOfSpace,
            ..damaged("mémoire insuffisante")
        },
    }
}

/// Profil que désignent les codes du fichier (norme H.273). Des couleurs pour écran HDR
/// seraient fausses une fois lues comme les autres : elles sont refusées.
fn profile(coded: Coded) -> Result<Option<Vec<u8>>> {
    match (coded.primaries, coded.transfer) {
        (1 | 2, 1 | 2 | 6 | 13) => Ok(None),
        (12, 1 | 2 | 6 | 13) => icc::output(Gamut::DisplayP3).map(Some),
        _ => Err(failed(Error::Unsupported)),
    }
}

pub fn header(bytes: &[u8]) -> Result<Header> {
    let library = library()?;
    let photo = tp_heif::read(bytes).map_err(failed)?;
    let icc = match photo.icc {
        Some(_) => photo.icc.clone(),
        None => profile(library.coded(bytes, &photo).map_err(failed)?)?,
    };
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
    let pixels = library()?.decode(bytes, &photo).map_err(failed)?;
    Ok(match pixels {
        Pixels::Eight(v) => Samples::Eight(v),
        Pixels::Sixteen(v) => Samples::Sixteen(v),
    })
}
