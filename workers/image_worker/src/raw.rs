//! Fichiers RAW : reconnus par leur contenu, développés par LibRaw (ADR-03).

use std::path::Path;
use std::sync::OnceLock;

use tp_raw::{Error, Library, Raw};

use crate::codec::{Header, Kind, Samples};
use crate::exif::Exif;
use crate::{Failure, Result, damaged, tiff, unsupported};

static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();

/// Charge LibRaw. Appelé une fois, au démarrage, quand le cœur a vérifié la DLL.
pub fn load(path: &Path) -> bool {
    LIBRARY.get_or_init(|| Library::load(path)).is_some()
}

pub fn cameras() -> Vec<String> {
    let library = LIBRARY.get().and_then(Option::as_ref);
    library.map_or_else(Vec::new, |l| l.cameras().to_vec())
}

/// Signature d'un RAW. Beaucoup sont des TIFF particuliers : leurs champs les trahissent.
pub fn is_raw(bytes: &[u8]) -> bool {
    let starts: [&[u8]; 5] = [b"FUJIFILMCCD-RAW", b"IIU\0", b"IIRO", b"IIRS", b"MMOR"];
    if starts.iter().any(|s| bytes.starts_with(s)) || bytes.get(4..12) == Some(b"ftypcrx ") {
        return true;
    }
    let tiff = bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*");
    tiff && (bytes.get(8..10) == Some(b"CR") || Exif::parse(bytes).is_raw())
}

fn failed(e: Error) -> Failure {
    match e {
        Error::Unsupported => unsupported("RAW non pris en charge").because("import.raw_unknown"),
        Error::Damaged => damaged("RAW abîmé"),
        Error::Memory => Failure {
            code: tp_protocol::common::ErrorCode::OutOfSpace,
            ..damaged("mémoire insuffisante")
        },
    }
}

fn open(bytes: &[u8]) -> Result<Raw<'_>> {
    let absent = unsupported("lecteur RAW absent").because("import.raw_absent");
    let library = LIBRARY.get().and_then(Option::as_ref).ok_or(absent)?;
    let raw = library.open(bytes).map_err(failed)?;
    if !raw.is_trusted() {
        // Il s'ouvrirait peut-être, avec des couleurs fausses.
        return Err(unsupported("appareil inconnu de LibRaw").because("import.raw_unknown"));
    }
    if !(raw.colors() == 1 || raw.colors() == 3) {
        return Err(unsupported("capteur à quatre couleurs").because("import.raw_unknown"));
    }
    Ok(raw)
}

pub fn header(bytes: &[u8]) -> Result<Header> {
    let raw = open(bytes)?;
    let (width, height) = raw.size();
    let exif = Exif::of_raw(bytes).with_camera(raw.camera());
    Ok(Header {
        more_pages: false,
        kind: Kind::Raw,
        width,
        height,
        channels: 3,
        sixteen_bits: true,
        icc: None,
        // LibRaw redresse lui-même la photo.
        orientation: 1,
        legend: tiff::legend(bytes, &exif),
        exif,
        ink: false,
        kelvin: raw.kelvin(),
        white: Some(1.0),
    })
}

/// `fast` : pour une vignette.
pub fn decode(bytes: &[u8], h: &mut Header, fast: bool) -> Result<Samples> {
    let image = open(bytes)?.develop(fast).map_err(failed)?;
    if (image.width, image.height) != (h.width, h.height) {
        return Err(damaged("RAW de taille inattendue"));
    }
    h.white = Some(image.white);
    Ok(Samples::Sixteen(image.samples))
}
