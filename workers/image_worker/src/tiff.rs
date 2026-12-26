//! TIFF : lecture en 8 et 16 bits, écriture par bandes compressées sans perte.

use std::io::{BufWriter, Cursor, Seek, SeekFrom, Write};

use flate2::Compression;
use flate2::write::ZlibEncoder;
use rayon::prelude::*;
use tiff::decoder::{Decoder, DecodingResult, Limits};
use tiff::tags::Tag;
use tiff::{ColorType, TiffError};
use tp_image_core::color::Output;
use tp_protocol::legend::Legend;

use crate::codec::{Header, Kind, NextRow, PRINT_DPI, Samples, Tags};
use crate::exif::{Exif, Field, block, directories};
use crate::legend;
use crate::{Failure, Result, damaged, unsupported};

fn failed(e: TiffError) -> Failure {
    match e {
        TiffError::UnsupportedError(_) => unsupported("variante de TIFF non prise en charge"),
        TiffError::LimitsExceeded => damaged("TIFF trop grand"),
        _ => damaged("TIFF abîmé"),
    }
}

fn decoder(bytes: &[u8]) -> Result<Decoder<Cursor<&[u8]>>> {
    let mut limits = Limits::default();
    limits.decoding_buffer_size = 4 << 30;
    limits.ifd_value_size = 64 << 20;
    let d = Decoder::new(Cursor::new(bytes)).map_err(failed)?;
    Ok(d.with_limits(limits))
}

/// Transparence déjà multipliée dans les couleurs.
fn is_associated(d: &mut Decoder<Cursor<&[u8]>>) -> bool {
    let extra = d.find_tag_unsigned_vec::<u16>(Tag::ExtraSamples);
    extra.is_ok_and(|v| v.is_some_and(|v| v.first() == Some(&1)))
}

/// D'autres pages suivent-elles ? Une copie réduite de la première n'en est pas une.
fn has_more_pages(d: &mut Decoder<Cursor<&[u8]>>) -> bool {
    for _ in 0..16 {
        if !d.more_images() {
            return false;
        }
        match d.next_image() {
            Ok(()) => {}
            Err(TiffError::UnsupportedError(_)) => return true,
            Err(_) => return false,
        }
        let kind = d.find_tag_unsigned::<u32>(Tag::NewSubfileType);
        if !kind.ok().flatten().is_some_and(|k| k & 1 == 1) {
            return true;
        }
    }
    false
}

/// Légende d'un TIFF ou d'un RAW rangé comme un TIFF : IPTC, blocs de Photoshop, XMP.
pub fn legend(bytes: &[u8], exif: &Exif) -> Legend {
    let field = |tag| block(bytes, tag, legend::MAX_BLOCK);
    let iptc = field(0x83bb).or_else(|| field(0x8649)).unwrap_or(&[]);
    legend::read(iptc, field(0x02bc).unwrap_or(&[]), exif)
}

/// Quatre encres ordinaires, non compressées en JPEG : là, le sens des valeurs est incertain.
const SET_OF_INKS: Tag = Tag::Unknown(332);

pub fn header(bytes: &[u8]) -> Result<Header> {
    let mut d = decoder(bytes)?;
    let (width, height) = d.dimensions().map_err(failed)?;
    let rare = || unsupported("couleurs de TIFF rares").because("import.unusual_colours");
    let color = d.colortype().map_err(|e| match e {
        TiffError::UnsupportedError(_) => rare(),
        e => failed(e),
    })?;
    let mut number = |tag| d.find_tag_unsigned::<u16>(tag).map_err(failed);
    // La bibliothèque ne rendrait que le premier plan, sans prévenir (ADR-03).
    if number(Tag::PlanarConfiguration)?.unwrap_or(1) != 1 {
        return Err(unsupported("TIFF à plans séparés").because("import.separate_planes"));
    }
    let rgb = number(Tag::PhotometricInterpretation)? == Some(2);
    let orientation = number(Tag::Orientation)?.unwrap_or(1);
    let plain_inks =
        number(SET_OF_INKS)?.unwrap_or(1) == 1 && !matches!(number(Tag::Compression)?, Some(6 | 7));
    // Une seule valeur, ou une par couleur comme l'écrit libtiff.
    let formats = d.find_tag_unsigned_vec::<u16>(Tag::SampleFormat);
    let formats = formats.map_err(failed)?.unwrap_or_default();
    let integer = formats.iter().all(|f| *f == 1);
    let (channels, bits) = match color {
        ColorType::Gray(b) => (1, b),
        ColorType::GrayA(b) => (2, b),
        ColorType::RGB(b) => (3, b),
        ColorType::RGBA(b) => (4, b),
        // Sélections enregistrées par un logiciel de retouche : elles ne se voient pas.
        ColorType::Multiband {
            bit_depth,
            num_samples: 4..=16,
        } if rgb => (3, bit_depth),
        ColorType::CMYK(b) if plain_inks => (4, b),
        ColorType::CMYK(_) | ColorType::CMYKA(_) => {
            return Err(unsupported("TIFF d'imprimerie").because("import.print_colours"));
        }
        _ => return Err(rare()),
    };
    if !integer || !(bits == 8 || bits == 16) {
        return Err(unsupported("TIFF ni en 8 ni en 16 bits").because("import.unusual_depth"));
    }
    let icc = d.find_tag(Tag::IccProfile).map_err(failed)?;
    let exif = Exif::parse(bytes);
    Ok(Header {
        kind: Kind::Tiff,
        width,
        height,
        channels,
        ink: matches!(color, ColorType::CMYK(_)),
        sixteen_bits: bits == 16,
        icc: icc.and_then(|v| v.into_u8_vec().ok()),
        orientation: if (1..=8).contains(&orientation) {
            orientation.into()
        } else {
            1
        },
        legend: legend(bytes, &exif),
        exif,
        kelvin: None,
        white: None,
        more_pages: has_more_pages(&mut d),
    })
}

pub fn decode(bytes: &[u8], h: &Header) -> Result<Samples> {
    let mut d = decoder(bytes)?;
    let stored = d.colortype().map_err(failed)?.num_samples().into();
    let associated = h.channels.is_multiple_of(2) && !h.ink && is_associated(&mut d);
    let pixels = h.width as usize * h.height as usize;
    let mut samples = match d.read_image().map_err(failed)? {
        DecodingResult::U8(v) if !h.sixteen_bits && v.len() == pixels * stored => Samples::Eight(v),
        DecodingResult::U16(v) if h.sixteen_bits && v.len() == pixels * stored => {
            Samples::Sixteen(v)
        }
        _ => return Err(damaged("TIFF incohérent")),
    };
    match &mut samples {
        Samples::Eight(v) => tidy(v, stored, h.channels, associated.then_some(255)),
        Samples::Sixteen(v) => tidy(v, stored, h.channels, associated.then_some(65535)),
    }
    Ok(samples)
}

/// Garde `kept` valeurs par pixel, et sépare les couleurs de la transparence.
fn tidy<T>(v: &mut Vec<T>, stored: usize, kept: usize, associated: Option<u32>)
where
    T: Copy + Into<u32> + TryFrom<u32> + Send + Sync,
{
    if stored > kept {
        let packed = v.chunks_exact(stored).flat_map(|p| p[..kept].to_vec());
        *v = packed.collect();
    }
    let Some(max) = associated else { return };
    v.par_chunks_exact_mut(kept).for_each(|p| {
        let a: u32 = p[kept - 1].into();
        for c in &mut p[..kept - 1] {
            let v: u32 = (*c).into();
            let clear = (v * max + a / 2).checked_div(a).unwrap_or(0).min(max);
            *c = T::try_from(clear).unwrap_or(*c);
        }
    });
}

/// Octets d'une bande avant compression.
const STRIP: usize = 1 << 20;

pub fn write(
    file: impl Write + Seek,
    (width, height): (u32, u32),
    output: Output,
    tags: Tags,
    next: NextRow<'_>,
) -> Result<()> {
    let mut file = BufWriter::new(file);
    file.write_all(b"II*\0\0\0\0\0")?;
    let (n, size) = (output.channels(), if output.sixteen_bits { 2 } else { 1 });
    let row = width as usize * n;
    let per_strip = (STRIP / (row * size)).clamp(1, height as usize);
    let too_big = damaged("TIFF de plus de 4 Go");
    let mut at = 8u64;
    let (mut offsets, mut counts) = (Vec::new(), Vec::new());
    let mut left = height as usize;
    while left > 0 {
        // Quelques bandes à la fois : lues dans l'ordre, compressées ensemble.
        let mut strips = Vec::new();
        while left > 0 && strips.len() < 32 {
            let rows = per_strip.min(left);
            let mut strip = vec![0u16; rows * row];
            for line in strip.chunks_exact_mut(row) {
                next(line)?;
            }
            left -= rows;
            strips.push(strip);
        }
        let packed: Vec<Vec<u8>> = strips
            .into_par_iter()
            .map(|s| compress(s, row, n, output.sixteen_bits))
            .collect::<std::io::Result<_>>()?;
        for p in packed {
            offsets.push(u32::try_from(at).map_err(|_| too_big)?);
            counts.push(p.len() as u32);
            file.write_all(&p)?;
            at += p.len() as u64;
            if at % 2 == 1 {
                file.write_all(&[0])?;
                at += 1;
            }
        }
    }
    let start = u32::try_from(at).map_err(|_| too_big)?;
    let mut main = vec![
        Field::longs(0x0100, &[width]),
        Field::longs(0x0101, &[height]),
        Field::shorts(0x0102, &vec![size as u16 * 8; n]),
        // Deflate, avec différence entre voisins.
        Field::shorts(0x0103, &[8]),
        Field::shorts(0x0106, &[2]),
        Field::longs(0x0111, &offsets),
        Field::shorts(0x0112, &[1]),
        Field::shorts(0x0115, &[n as u16]),
        Field::longs(0x0116, &[per_strip as u32]),
        Field::longs(0x0117, &counts),
        Field::ratio(0x011a, PRINT_DPI, 1),
        Field::ratio(0x011b, PRINT_DPI, 1),
        Field::shorts(0x011c, &[1]),
        Field::shorts(0x0128, &[2]),
        Field::shorts(0x013d, &[2]),
        Field::bytes(0x8773, tags.icc),
    ];
    if output.alpha {
        main.push(Field::shorts(0x0152, &[2]));
    }
    if let Some(xmp) = legend::xmp(&tags.legend, tags.stars, legend::MAX_BLOCK) {
        main.push(Field::octets(0x02bc, xmp));
    }
    let shot = tags.shot.unwrap_or_default();
    main.extend(shot.main);
    file.write_all(&directories(main, shot.detail, shot.gps, start as usize))?;
    file.seek(SeekFrom::Start(4))?;
    file.write_all(&start.to_le_bytes())?;
    Ok(file.flush()?)
}

fn compress(mut v: Vec<u16>, row: usize, n: usize, wide: bool) -> std::io::Result<Vec<u8>> {
    for line in v.chunks_exact_mut(row) {
        for i in (n..row).rev() {
            line[i] = line[i].wrapping_sub(line[i - n]);
        }
    }
    let bytes: Vec<u8> = if wide {
        v.iter().flat_map(|v| v.to_le_bytes()).collect()
    } else {
        v.iter().map(|v| *v as u8).collect()
    };
    let mut z = ZlibEncoder::new(Vec::new(), Compression::new(5));
    z.write_all(&bytes)?;
    z.finish()
}
