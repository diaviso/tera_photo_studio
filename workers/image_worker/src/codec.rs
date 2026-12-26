//! Lecture et écriture des fichiers photo. TIFF, RAW et HEIC ont chacun leur module.

use std::borrow::Cow;
use std::io::{BufWriter, Cursor, Write};

use image::codecs::jpeg::{JpegEncoder, PixelDensity};
use image::{ExtendedColorType, ImageEncoder};
use image_webp::{WebPDecoder, WebPEncoder};
use tp_image_core::color::Output;
use tp_protocol::legend::Legend;
use zune_core::bytestream::ZCursor;
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;
use zune_jpeg::errors::DecodeErrors;

use crate::exif::{Exif, Shot};
use crate::legend;
use crate::{Failure, Result, damaged, heic, internal, raw, tiff, unsupported};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Jpeg,
    Png,
    Webp,
    Tiff,
    Raw,
    Heic,
}

impl Kind {
    pub fn media_type(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
            Self::Tiff => "image/tiff",
            Self::Raw => "image/x-raw",
            Self::Heic => "image/heic",
        }
    }
}

pub enum Samples {
    Eight(Vec<u8>),
    Sixteen(Vec<u16>),
}

/// Ce que l'en-tête annonce, sans avoir lu les pixels.
pub struct Header {
    pub kind: Kind,
    pub width: u32,
    pub height: u32,
    /// 1 gris, 2 gris et opacité, 3 couleur, 4 couleur et opacité, ou quatre encres.
    pub channels: usize,
    /// Les quatre valeurs sont des encres : cyan, magenta, jaune, noir. Dans un JPEG, 255 veut
    /// dire « pas d'encre » ; dans un TIFF, « toute l'encre ».
    pub ink: bool,
    pub sixteen_bits: bool,
    pub icc: Option<Vec<u8>>,
    /// Sens de lecture, de 1 à 8 (norme EXIF).
    pub orientation: u32,
    pub exif: Exif,
    pub legend: Legend,
    /// Lumière notée par l'appareil ; RAW seulement.
    pub kelvin: Option<f64>,
    /// Valeurs déjà en lumière linéaire sRGB : ce que vaut la plus grande.
    pub white: Option<f32>,
    /// Le fichier contient d'autres images, qui ne sont pas lues.
    pub more_pages: bool,
}

fn jpeg(e: DecodeErrors) -> Failure {
    match e {
        DecodeErrors::Unsupported(_) => unsupported("variante de JPEG non prise en charge"),
        _ => damaged("JPEG abîmé"),
    }
}

fn png(e: png::DecodingError) -> Failure {
    match e {
        png::DecodingError::LimitsExceeded => damaged("PNG trop grand"),
        _ => damaged("PNG abîmé"),
    }
}

/// Le contenu décide du format, jamais l'extension.
fn kind(bytes: &[u8]) -> Result<Kind> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Ok(Kind::Jpeg)
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Ok(Kind::Png)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Ok(Kind::Webp)
    } else if raw::is_raw(bytes) {
        Ok(Kind::Raw)
    } else if heic::is_heic(bytes) {
        Ok(Kind::Heic)
    } else if [b"II*\0", b"MM\0*", b"II+\0", b"MM\0+"]
        .iter()
        .any(|m| bytes.starts_with(*m))
    {
        Ok(Kind::Tiff)
    } else {
        Err(unsupported("format non pris en charge"))
    }
}

/// Marqueur d'Adobe. Sans lui, rien ne dit si 255 est toute l'encre ou aucune.
fn is_adobe(bytes: &[u8]) -> bool {
    let mut at = 2;
    while let Some([0xff, kind, high, low]) = bytes.get(at..at + 4) {
        if *kind == 0xff {
            at += 1;
            continue;
        }
        let size = usize::from(u16::from_be_bytes([*high, *low]));
        let name = bytes.get(at + 4..at + 9);
        if *kind == 0xee && name.is_some_and(|n| n == b"Adobe") {
            return true;
        }
        if *kind == 0xda || size < 2 {
            return false;
        }
        at += 2 + size;
    }
    false
}

fn jpeg_decoder(bytes: &[u8]) -> Result<(zune_jpeg::JpegDecoder<ZCursor<&[u8]>>, usize)> {
    // Mode strict : une fin manquante doit être une erreur, pas du gris.
    let options = DecoderOptions::default()
        .set_strict_mode(true)
        .set_max_width(65_535)
        .set_max_height(65_535);
    let mut d = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    d.decode_headers().map_err(jpeg)?;
    let (out, channels) = match d.input_colorspace() {
        Some(ColorSpace::Luma) => (ColorSpace::Luma, 1),
        Some(ColorSpace::YCbCr | ColorSpace::RGB) => (ColorSpace::RGB, 3),
        Some(ColorSpace::CMYK | ColorSpace::YCCK) if is_adobe(bytes) => (ColorSpace::CMYK, 4),
        _ => {
            let printed = unsupported("JPEG pour l'imprimerie (CMJN)");
            return Err(printed.because("import.print_colours"));
        }
    };
    d.set_options(options.jpeg_set_out_colorspace(out));
    Ok((d, channels))
}

fn png_reader(bytes: &[u8]) -> Result<png::Reader<Cursor<&[u8]>>> {
    let limits = png::Limits {
        bytes: 256 * 1024 * 1024,
    };
    let mut d = png::Decoder::new_with_limits(Cursor::new(bytes), limits);
    // Palettes et gris de moins de 8 bits deviennent des valeurs ordinaires.
    d.set_transformations(png::Transformations::EXPAND);
    d.read_info().map_err(png)
}

fn webp(e: image_webp::DecodingError) -> Failure {
    match e {
        image_webp::DecodingError::UnsupportedFeature(_) => {
            unsupported("variante de WebP non prise en charge")
        }
        _ => damaged("WebP abîmé"),
    }
}

fn webp_decoder(bytes: &[u8]) -> Result<WebPDecoder<Cursor<&[u8]>>> {
    let mut d = WebPDecoder::new(Cursor::new(bytes)).map_err(webp)?;
    d.set_memory_limit(1 << 30);
    if d.is_animated() {
        return Err(unsupported("image animée").because("import.animated"));
    }
    Ok(d)
}

pub fn header(bytes: &[u8]) -> Result<Header> {
    let kind = kind(bytes)?;
    let mut header = match kind {
        Kind::Jpeg => {
            let (d, channels) = jpeg_decoder(bytes)?;
            let (w, h) = d.dimensions().ok_or(damaged("JPEG sans dimensions"))?;
            let exif = Exif::parse(d.exif().map_or(&[], Vec::as_slice));
            Header {
                kind,
                width: w as u32,
                height: h as u32,
                channels,
                ink: channels == 4,
                sixteen_bits: false,
                icc: d.icc_profile(),
                orientation: 0,
                legend: legend::read(
                    d.iptc().map_or(&[], Vec::as_slice),
                    d.xmp().map_or(&[], Vec::as_slice),
                    &exif,
                ),
                exif,
                kelvin: None,
                white: None,
                more_pages: false,
            }
        }
        Kind::Png => {
            let r = png_reader(bytes)?;
            let (color, depth) = r.output_color_type();
            let info = r.info();
            let exif = Exif::parse(info.exif_metadata.as_deref().unwrap_or(&[]));
            let xmp = info.utf8_text.iter().find(|t| t.keyword == XMP_KEYWORD);
            // Un texte compressé qui s'étend au-delà de la limite est ignoré.
            let xmp = xmp.cloned().and_then(|mut t| {
                t.decompress_text_with_limit(legend::MAX_BLOCK).ok()?;
                t.get_text().ok()
            });
            Header {
                kind,
                width: info.width,
                height: info.height,
                channels: color.samples(),
                ink: false,
                sixteen_bits: depth == png::BitDepth::Sixteen,
                icc: info.icc_profile.as_deref().map(<[u8]>::to_vec),
                orientation: 0,
                legend: legend::read(&[], xmp.unwrap_or_default().as_bytes(), &exif),
                exif,
                kelvin: None,
                white: None,
                more_pages: false,
            }
        }
        Kind::Webp => {
            let mut d = webp_decoder(bytes)?;
            let (width, height) = d.dimensions();
            let exif = d.exif_metadata().map_err(webp)?;
            let exif = Exif::parse(exif.as_deref().unwrap_or(&[]));
            // Une légende illisible n'empêche pas d'ouvrir la photo.
            let xmp = d.xmp_metadata().ok().flatten().unwrap_or_default();
            Header {
                kind,
                width,
                height,
                channels: if d.has_alpha() { 4 } else { 3 },
                ink: false,
                sixteen_bits: false,
                icc: d.icc_profile().map_err(webp)?,
                orientation: 0,
                legend: legend::read(&[], &xmp, &exif),
                exif,
                kelvin: None,
                white: None,
                more_pages: false,
            }
        }
        Kind::Tiff => tiff::header(bytes)?,
        Kind::Raw => raw::header(bytes)?,
        Kind::Heic => heic::header(bytes)?,
    };
    if header.orientation == 0 {
        header.orientation = header.exif.orientation();
    }
    if header.width == 0 || header.height == 0 {
        return Err(damaged("image sans surface"));
    }
    Ok(header)
}

fn reserve(len: usize) -> Result<Vec<u8>> {
    let mut v = Vec::new();
    v.try_reserve_exact(len).map_err(|_| Failure {
        code: tp_protocol::common::ErrorCode::OutOfSpace,
        ..damaged("mémoire insuffisante")
    })?;
    v.resize(len, 0);
    Ok(v)
}

/// Lit tous les pixels, après avoir vérifié la taille annoncée. `fast` : une vignette
/// suffit, un RAW peut être développé plus simplement.
pub fn decode(bytes: &[u8], max_pixels: u32, fast: bool) -> Result<(Header, Samples)> {
    let mut header = header(bytes)?;
    let pixels = u64::from(header.width) * u64::from(header.height);
    if pixels > u64::from(max_pixels) {
        return Err(damaged("image trop grande"));
    }
    match header.kind {
        Kind::Tiff => {
            let samples = tiff::decode(bytes, &header)?;
            return Ok((header, samples));
        }
        Kind::Raw => {
            let samples = raw::decode(bytes, &mut header, fast)?;
            return Ok((header, samples));
        }
        Kind::Heic => {
            let samples = heic::decode(bytes)?;
            return Ok((header, samples));
        }
        Kind::Jpeg | Kind::Png | Kind::Webp => {}
    }
    let len = pixels as usize * header.channels * if header.sixteen_bits { 2 } else { 1 };
    let mut out = reserve(len)?;
    match header.kind {
        Kind::Jpeg => {
            let (mut d, _) = jpeg_decoder(bytes)?;
            if d.output_buffer_size() != Some(len) {
                return Err(damaged("JPEG incohérent"));
            }
            d.decode_into(&mut out).map_err(jpeg)?;
        }
        Kind::Png => {
            let mut r = png_reader(bytes)?;
            if r.output_buffer_size() != Some(len) {
                return Err(damaged("PNG incohérent"));
            }
            r.next_frame(&mut out).map_err(png)?;
            // Contrôle la fin du fichier : un PNG coupé est refusé.
            r.finish().map_err(png)?;
        }
        Kind::Webp => {
            let mut d = webp_decoder(bytes)?;
            if d.output_buffer_size() != Some(len) {
                return Err(damaged("WebP incohérent"));
            }
            d.read_image(&mut out).map_err(webp)?;
        }
        Kind::Tiff | Kind::Raw | Kind::Heic => return Err(internal("format déjà lu")),
    }
    let samples = if header.sixteen_bits {
        let (pairs, _) = out.as_chunks::<2>();
        Samples::Sixteen(pairs.iter().map(|b| u16::from_be_bytes(*b)).collect())
    } else {
        Samples::Eight(out)
    };
    Ok((header, samples))
}

/// Finesse d'impression proposée aux logiciels de mise en page, en points par pouce.
/// Elle ne change aucun pixel.
pub const PRINT_DPI: u32 = 300;

/// Nom du texte XMP dans un PNG.
const XMP_KEYWORD: &str = "XML:com.adobe.xmp";
/// Ce qui précède le XMP dans un segment de JPEG.
const XMP_PREFIX: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

pub struct Tags {
    pub icc: Vec<u8>,
    pub shot: Option<Shot>,
    /// Vide : rien n'est écrit.
    pub legend: Legend,
    /// Étoiles, de 1 à 5. 0 : rien n'est écrit.
    pub stars: u8,
}

/// Fin des premiers segments d'un JPEG : JFIF, puis EXIF.
fn first_segments(bytes: &[u8]) -> usize {
    let mut at = 2;
    while let Some([0xff, 0xe0 | 0xe1, high, low]) = bytes.get(at..at + 4) {
        at += 2 + usize::from(u16::from_be_bytes([*high, *low]));
    }
    at.min(bytes.len())
}

/// Lignes de valeurs entières, dans l'ordre.
pub type NextRow<'a> = &'a mut dyn FnMut(&mut [u16]) -> Result<()>;

pub fn write_jpeg(
    mut file: impl Write,
    (width, height): (u32, u32),
    quality: u32,
    tags: Tags,
    next: NextRow<'_>,
) -> Result<()> {
    let row = width as usize * 3;
    let mut pixels = reserve(row * height as usize)?;
    let mut line = vec![0u16; row];
    for out in pixels.chunks_exact_mut(row) {
        next(&mut line)?;
        for (o, v) in out.iter_mut().zip(&line) {
            *o = *v as u8;
        }
    }
    let refused = |_| internal("JPEG : informations refusées");
    let mut bytes = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut bytes, quality as u8);
    encoder.set_pixel_density(PixelDensity::dpi(PRINT_DPI as u16));
    encoder.set_icc_profile(tags.icc).map_err(refused)?;
    if let Some(shot) = tags.shot {
        encoder.set_exif_metadata(shot.block()).map_err(refused)?;
    }
    encoder
        .write_image(&pixels, width, height, ExtendedColorType::Rgb8)
        .map_err(|_| internal("écriture JPEG impossible"))?;
    // L'encodeur ne sait pas écrire le XMP : son segment se glisse après l'EXIF.
    let room = usize::from(u16::MAX) - 2 - XMP_PREFIX.len();
    let (head, tail) = bytes.split_at(first_segments(&bytes));
    file.write_all(head)?;
    if let Some(xmp) = legend::xmp(&tags.legend, tags.stars, room) {
        file.write_all(&[0xff, 0xe1])?;
        file.write_all(&((2 + XMP_PREFIX.len() + xmp.len()) as u16).to_be_bytes())?;
        file.write_all(XMP_PREFIX)?;
        file.write_all(&xmp)?;
    }
    file.write_all(tail)?;
    Ok(file.flush()?)
}

pub fn write_png(
    file: impl Write,
    (width, height): (u32, u32),
    output: Output,
    tags: Tags,
    next: NextRow<'_>,
) -> Result<()> {
    let failed = |e: png::EncodingError| match e {
        png::EncodingError::IoError(e) => e.into(),
        _ => internal("écriture PNG impossible"),
    };
    let mut info = png::Info::with_size(width, height);
    info.color_type = if output.alpha {
        png::ColorType::Rgba
    } else {
        png::ColorType::Rgb
    };
    info.bit_depth = if output.sixteen_bits {
        png::BitDepth::Sixteen
    } else {
        png::BitDepth::Eight
    };
    let per_meter = PRINT_DPI * 10_000 / 254;
    info.pixel_dims = Some(png::PixelDimensions {
        xppu: per_meter,
        yppu: per_meter,
        unit: png::Unit::Meter,
    });
    info.icc_profile = Some(Cow::Owned(tags.icc));
    info.exif_metadata = tags.shot.map(|s| Cow::Owned(s.block()));
    let xmp = legend::xmp(&tags.legend, tags.stars, legend::MAX_BLOCK);
    if let Some(text) = xmp.and_then(|x| String::from_utf8(x).ok()) {
        let chunk = png::text_metadata::ITXtChunk::new(XMP_KEYWORD, text);
        info.utf8_text.push(chunk);
    }
    let mut encoder = png::Encoder::with_info(BufWriter::new(file), info).map_err(failed)?;
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(failed)?;
    let mut stream = writer.stream_writer().map_err(failed)?;
    let mut line = vec![0u16; width as usize * output.channels()];
    let mut bytes = Vec::new();
    for _ in 0..height {
        next(&mut line)?;
        bytes.clear();
        if output.sixteen_bits {
            bytes.extend(line.iter().flat_map(|v| v.to_be_bytes()));
        } else {
            bytes.extend(line.iter().map(|v| *v as u8));
        }
        stream.write_all(&bytes)?;
    }
    stream.finish().map_err(failed)?;
    writer.finish().map_err(failed)
}

/// WebP sans perte, en 8 bits.
pub fn write_webp(
    file: impl Write,
    (width, height): (u32, u32),
    output: Output,
    tags: Tags,
    next: NextRow<'_>,
) -> Result<()> {
    let row = width as usize * output.channels();
    let mut pixels = reserve(row * height as usize)?;
    let mut line = vec![0u16; row];
    for out in pixels.chunks_exact_mut(row) {
        next(&mut line)?;
        for (o, v) in out.iter_mut().zip(&line) {
            *o = *v as u8;
        }
    }
    let mut file = BufWriter::new(file);
    let mut encoder = WebPEncoder::new(&mut file);
    encoder.set_icc_profile(tags.icc);
    if let Some(shot) = tags.shot {
        encoder.set_exif_metadata(shot.block());
    }
    if let Some(xmp) = legend::xmp(&tags.legend, tags.stars, legend::MAX_BLOCK) {
        encoder.set_xmp_metadata(xmp);
    }
    let color = if output.alpha {
        image_webp::ColorType::Rgba8
    } else {
        image_webp::ColorType::Rgb8
    };
    encoder
        .encode(&pixels, width, height, color)
        .map_err(|e| match e {
            image_webp::EncodingError::IoError(e) => e.into(),
            _ => internal("écriture WebP impossible"),
        })?;
    Ok(file.flush()?)
}
