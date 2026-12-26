//! Structure des fichiers HEIC, puis pixels si libde265 a été construit (`scripts/heic.ps1`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::PathBuf;

use tp_heif::{Coded, Error, Library, Pixels, is_heif, read};

/// Coins de la photo de départ : rouge, vert, bleu, jaune.
const CORNERS: [[u8; 3]; 4] = [[220, 40, 40], [40, 200, 60], [50, 70, 220], [230, 210, 50]];

fn root() -> PathBuf {
    let here = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    fs::canonicalize(here.join("../..")).unwrap()
}

fn fixture(name: &str) -> Vec<u8> {
    let folder = root().join("fixtures/images/heic");
    fs::read(folder.join(name).with_extension("heic")).unwrap()
}

fn library() -> Option<Library> {
    let built = root().join(".local/libde265/tp-heic.dll");
    let found = Library::load(&built);
    assert_eq!(found.is_some(), built.is_file());
    if found.is_none() {
        println!("NON CONTRÔLÉ : les pixels des HEIC, lancer scripts/heic.ps1");
    }
    found
}

fn codes(primaries: u16) -> Coded {
    Coded {
        primaries,
        transfer: 13,
        matrix: 6,
        full: true,
    }
}

#[test]
fn the_file_says_its_size_direction_and_colours() {
    for turn in 1..=8 {
        let photo = read(&fixture(&format!("turn-{turn}"))).unwrap();
        // L'EXIF de ces fichiers annonce exprès un autre sens.
        assert_eq!(photo.orientation, turn);
        let size = if turn < 5 { (160, 96) } else { (96, 160) };
        assert_eq!((photo.width, photo.height, photo.bits), (size.0, size.1, 8));
        assert_eq!((photo.coded, photo.icc), (Some(codes(1)), None));
        assert!(photo.exif.starts_with(b"II*\0") || photo.exif.starts_with(b"MM\0*"));
        assert!(photo.xmp.starts_with(b"<x:xmpmeta"));
        assert!(!photo.more_pages, "les tuiles ne sont pas d'autres photos");
    }
    let one = read(&fixture("single")).unwrap();
    assert_eq!((one.width, one.height, one.orientation), (160, 96, 1));
    assert!(one.exif.is_empty() && one.xmp.is_empty());
    let deep = read(&fixture("p3-10bit")).unwrap();
    assert_eq!((deep.bits, deep.icc.is_some()), (10, true));
    let coded = read(&fixture("p3-coded")).unwrap();
    assert_eq!((coded.coded, coded.icc), (Some(codes(12)), None));
}

#[test]
fn the_contents_decide_and_an_avif_is_something_else() {
    assert!(is_heif(&fixture("single")));
    assert!(!is_heif(&fixture("avif")));
    for other in [
        &b""[..],
        b"\0\0\0\x18ftyp",
        b"\0\0\0\x10ftypisom\0\0\0\0",
        b"\xff\xd8\xff",
    ] {
        assert!(!is_heif(other));
    }
}

#[test]
fn what_was_cropped_away_stays_hidden() {
    let file = fixture("cropped");
    let photo = read(&file).unwrap();
    assert_eq!((photo.width, photo.height), (80, 48));
    // Plus grand que la photo : impossible.
    let mut bad = file.clone();
    let at = file.windows(4).position(|w| w == b"clap").unwrap() + 4;
    bad[at + 2] = 9;
    assert_eq!(read(&bad).unwrap_err(), Error::Damaged);
    let Some(library) = library() else { return };
    let Pixels::Eight(pixels) = library.decode(&file, &photo).unwrap() else {
        panic!("8 bits attendus");
    };
    assert_eq!(pixels.len(), 80 * 48 * 3);
    // Le centre de la photo : ses quatre couleurs se touchent au milieu.
    for ((x, y), want) in [(4, 16), (76, 16), (4, 44), (76, 44)]
        .into_iter()
        .zip(CORNERS)
    {
        let seen = &pixels[(y * 80 + x) * 3..][..3];
        let near = seen.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 3);
        assert!(near, "{x},{y} : {seen:?}, attendu {want:?}");
    }
}

/// Aucun fichier abîmé ne doit arrêter le moteur, ni lui faire réserver une mémoire démesurée.
#[test]
fn damaged_files_never_panic() {
    let whole = fixture("turn-6");
    for end in 0..whole.len() {
        let _ = is_heif(&whole[..end]);
        let _ = read(&whole[..end]);
    }
    let table = whole.windows(4).position(|w| w == b"mdat").unwrap();
    for at in 0..table {
        for value in [0, 1, 0x7f, 0x80, 0xff] {
            let mut bad = whole.clone();
            bad[at] = value;
            if let Ok(photo) = read(&bad) {
                assert!(photo.exif.len() <= bad.len() && photo.xmp.len() <= bad.len());
            }
        }
    }
}

#[test]
fn tiles_and_single_images_give_the_same_pixels() {
    let Some(library) = library() else { return };
    for name in ["single", "turn-1"] {
        let file = fixture(name);
        let photo = read(&file).unwrap();
        let Pixels::Eight(pixels) = library.decode(&file, &photo).unwrap() else {
            panic!("8 bits attendus");
        };
        assert_eq!(pixels.len(), 160 * 96 * 3);
        let places = [(20, 12), (140, 12), (20, 84), (140, 84)];
        for ((x, y), want) in places.into_iter().zip(CORNERS) {
            let seen = &pixels[(y * 160 + x) * 3..][..3];
            let near = seen.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 3);
            assert!(near, "{name} {x},{y} : {seen:?}, attendu {want:?}");
        }
    }
}

/// Une photo coupée ou abîmée est refusée, ou se lit entière : jamais d'arrêt, ni de lecture
/// hors du fichier.
#[test]
fn damaged_pixels_never_crash() {
    let Some(library) = library() else { return };
    let data = |file: &[u8]| file.windows(4).position(|w| w == b"mdat").unwrap() + 4;
    let one = fixture("single");
    for end in data(&one)..one.len() {
        if let Ok(photo) = read(&one[..end]) {
            assert!(library.decode(&one[..end], &photo).is_err(), "{end}");
        }
    }
    let whole = fixture("turn-1");
    let start = data(&whole);
    for at in start..whole.len() {
        let mut bad = whole.clone();
        bad[at] ^= 0xff;
        if let Ok(photo) = read(&bad)
            && let Ok(Pixels::Eight(v)) = library.decode(&bad, &photo)
        {
            assert_eq!(v.len(), 160 * 96 * 3);
        }
    }
}
