//! Structure des fichiers HEIC, puis pixels si cet ordinateur a les extensions de Windows.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::PathBuf;

use tp_heif::{Error, Missing, decode, is_heif, read, support};

fn fixture(name: &str) -> Vec<u8> {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let folder = root.join("../../fixtures/images/heic");
    fs::read(folder.join(name).with_extension("heic")).unwrap()
}

#[test]
fn the_file_says_its_size_direction_and_colours() {
    for turn in 1..=8 {
        let photo = read(&fixture(&format!("turn-{turn}"))).unwrap();
        // L'EXIF de ces fichiers annonce exprès un autre sens.
        assert_eq!(photo.orientation, turn);
        let size = if turn < 5 { (160, 96) } else { (96, 160) };
        assert_eq!((photo.width, photo.height, photo.bits), (size.0, size.1, 8));
        assert_eq!((photo.coded_colour, photo.icc), (Some((1, 13)), None));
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
    assert_eq!((coded.coded_colour, coded.icc), (Some((12, 13)), None));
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
fn a_hidden_crop_is_refused() {
    assert_eq!(read(&fixture("cropped")).unwrap_err(), Error::Unsupported);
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
fn windows_gives_the_pixels_or_says_what_is_missing() {
    let file = fixture("single");
    let photo = read(&file).unwrap();
    if let Err(missing) = support() {
        println!("NON CONTRÔLÉ : les pixels, il manque à Windows {missing:?}");
        let refusal = decode(&file, &photo).err();
        assert_eq!(refusal, Some(Error::Missing(missing)));
        assert!([Missing::Media, Missing::Image, Missing::Video].contains(&missing));
        return;
    }
    assert!(decode(&file, &photo).is_ok());
    let cut = fixture("truncated");
    if let Ok(photo) = read(&cut) {
        assert_eq!(decode(&cut, &photo).err(), Some(Error::Damaged));
    }
}
