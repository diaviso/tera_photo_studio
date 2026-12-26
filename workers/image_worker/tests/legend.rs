//! Légendes : lues dans chaque format, récrites proprement, jamais recopiées telles quelles.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;

use common::press::{press, tiff};
use common::{Worker, fixture, rendition};
use tp_protocol::common::*;
use tp_protocol::legend::Legend;
use tp_protocol::worker::*;

const XMP: &str = "<?xpacket begin='' id='W5M0MpCehiHzreSzNTczkc9d'?>\
<x:xmpmeta xmlns:x='adobe:ns:meta/'><rdf:RDF xmlns:rdf='http://www.w3.org/1999/02/22-rdf-syntax-ns#'>\
<rdf:Description rdf:about='' xmlns:dc='http://purl.org/dc/elements/1.1/' \
xmlns:exif='http://ns.adobe.com/exif/1.0/' xmlns:ph='http://ns.adobe.com/photoshop/1.0/' \
exif:GPSLatitude='48,51.5N' ph:History='Retouche secrète'>\
<dc:title><rdf:Alt><rdf:li xml:lang='x-default'>Le port &amp; la mer</rdf:li></rdf:Alt></dc:title>\
<dc:creator><rdf:Seq><rdf:li>Autrice d'essai</rdf:li></rdf:Seq></dc:creator>\
<dc:subject><rdf:Bag><rdf:li>port</rdf:li><rdf:li>été</rdf:li></rdf:Bag></dc:subject>\
</rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end='w'?>";

/// Photo d'essai avec position GPS, où sont glissés un XMP et un IPTC.
fn told() -> Vec<u8> {
    let photo = fs::read(fixture("orientation/gps.jpg")).unwrap();
    let mut out = photo[..2].to_vec();
    let mut part = |kind: u8, body: &[u8]| {
        out.extend([0xff, kind]);
        out.extend(((body.len() + 2) as u16).to_be_bytes());
        out.extend(body);
    };
    part(
        0xe1,
        &[b"http://ns.adobe.com/xap/1.0/\0", XMP.as_bytes()].concat(),
    );
    let mut sets = b"\x1c\x02\x05\0\x05Autre".to_vec();
    sets.extend(b"\x1c\x02\x78\0\x0bUn soir \xe0 q");
    sets.extend(b"\x1c\x02\x74\0\x07\xa9 essai");
    let mut block = b"Photoshop 3.0\x008BIM\x04\x04\0\0".to_vec();
    block.extend((sets.len() as u32).to_be_bytes());
    block.extend(sets);
    part(0xed, &block);
    out.extend(&photo[2..]);
    out
}

fn probe(w: &mut Worker, name: &str) -> ProbeInfo {
    match w.run(Operation::ImageProbe(Empty {}), &[name], None) {
        Ok(WorkerResult::Probe { info, .. }) => info,
        other => panic!("{other:?}"),
    }
}

fn has(bytes: &[u8], word: &str) -> bool {
    bytes.windows(word.len()).any(|w| w == word.as_bytes())
}

#[test]
fn a_legend_goes_through_every_format_without_the_place_or_the_history() {
    let mut w = Worker::new("legend");
    let photo = told();
    fs::write(w.dir.join("photo.jpg"), &photo).unwrap();
    let info = probe(&mut w, "photo.jpg");
    assert!(info.has_gps);
    let legend = info.legend.unwrap();
    // Le XMP d'abord, l'IPTC pour ce qui manque.
    assert_eq!(legend.title.as_ref().unwrap().0, "Le port & la mer");
    assert_eq!(legend.caption.as_ref().unwrap().0, "Un soir à q");
    assert_eq!(legend.rights.as_ref().unwrap().0, "© essai");
    assert_eq!(legend.creators[0].0, "Autrice d'essai");
    assert_eq!(
        legend.keywords,
        [ShortName("port".into()), ShortName("été".into())]
    );

    w.decode("photo.jpg", "a.tpr", false).unwrap();
    for (format, quality) in [
        (OutputFormat::Jpeg, Some(92)),
        (OutputFormat::Png, None),
        (OutputFormat::Tiff, None),
        (OutputFormat::Webp, None),
    ] {
        for metadata in [
            MetadataPolicy::WithoutGps,
            MetadataPolicy::All,
            MetadataPolicy::None,
        ] {
            let mut r = rendition(format, quality);
            r.metadata = metadata;
            let step = Operation::ImageEncode(EncodeParams {
                rendition: r,
                stars: 4,
            });
            w.run(step, &["a.tpr", "photo.jpg"], Some("o.bin")).unwrap();
            let info = probe(&mut w, "o.bin");
            let bytes = fs::read(w.dir.join("o.bin")).unwrap();
            let what = format!("{format:?} {metadata:?}");
            assert!(
                !has(&bytes, "GPSLatitude") && !has(&bytes, "Retouche"),
                "{what}"
            );
            if metadata == MetadataPolicy::None {
                assert_eq!(info.legend, None, "{what}");
                assert!(!has(&bytes, "xmpmeta"), "{what}");
            } else {
                assert_eq!(info.legend.as_ref(), Some(&legend), "{what}");
            }
            // Les étoiles, là où un autre logiciel les cherche.
            let starred = has(&bytes, "xmp:Rating=\"4\"");
            assert_eq!(starred, metadata != MetadataPolicy::None, "{what}");
            assert_eq!(info.has_gps, metadata == MetadataPolicy::All, "{what}");
            // Le fichier reste lisible, et sans remarque.
            assert!(
                w.decode("o.bin", "o.tpr", true).unwrap().is_empty(),
                "{what}"
            );
            for f in ["o.bin", "o.tpr"] {
                fs::remove_file(w.dir.join(f)).unwrap();
            }
        }
    }
    // L'original n'a pas bougé.
    assert_eq!(fs::read(w.dir.join("photo.jpg")).unwrap(), photo);
}

#[test]
fn a_hostile_legend_never_keeps_the_photo_closed() {
    let mut w = Worker::new("legend-hostile");
    let press = press();
    let flat = [[0u8; 4]; 16];
    let trap = format!(
        "<!DOCTYPE x [<!ENTITY a \"{}\"><!ENTITY b \"&a;&a;&a;\">]>{XMP}",
        "a".repeat(1000)
    );
    let deep = "<a>".repeat(100_000);
    let huge = format!("{XMP}{}", " ".repeat(2 << 20));
    let unread: [&[u8]; 6] = [
        trap.as_bytes(),
        deep.as_bytes(),
        huge.as_bytes(),
        b"\xff\xfe<\0x\0",
        b"\xc3\x28<x/>",
        b"<x a='1' ",
    ];
    for xmp in unread {
        let photo = tiff(&flat, 4, 1, &[(700, xmp), (34675, &press)]);
        fs::write(w.dir.join("in.bin"), photo).unwrap();
        assert_eq!(probe(&mut w, "in.bin").legend, None);
    }
    let good = tiff(&flat, 4, 1, &[(700, XMP.as_bytes()), (34675, &press)]);
    fs::write(w.dir.join("in.bin"), good).unwrap();
    let read: Option<Box<Legend>> = probe(&mut w, "in.bin").legend;
    assert_eq!(read.unwrap().keywords.len(), 2);
    // Chaque octet abîmé d'un JPEG : une réponse à chaque fois.
    let photo = told();
    for at in (2..2 + XMP.len() + 100).step_by(5) {
        let mut bad = photo.clone();
        bad[at] ^= 0xff;
        fs::write(w.dir.join("in.bin"), bad).unwrap();
        let _ = w.run(Operation::ImageProbe(Empty {}), &["in.bin"], None);
    }
    fs::write(w.dir.join("in.bin"), &photo).unwrap();
    assert!(probe(&mut w, "in.bin").legend.is_some());
}
