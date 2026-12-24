//! Lecture et écriture des fichiers JPEG et PNG.

use std::borrow::Cow;
use std::io::{BufWriter, Cursor, Write};

use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder};
use tp_image_core::color::Output;
use zune_core::bytestream::ZCursor;
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;
use zune_jpeg::errors::DecodeErrors;

use crate::exif::Exif;
use crate::{Failure, Result, damaged, internal, unsupported};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Jpeg,
    Png,
}

impl Kind {
    pub fn media_type(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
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
    /// 1 gris, 2 gris et opacité, 3 couleur, 4 couleur et opacité.
    pub channels: usize,
    pub sixteen_bits: bool,
    pub icc: Option<Vec<u8>>,
    pub exif: Exif,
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
    } else {
        Err(unsupported("format non pris en charge"))
    }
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
        _ => {
            return Err(unsupported(
                "JPEG pour l'imprimerie (CMJN) non pris en charge",
            ));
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

pub fn header(bytes: &[u8]) -> Result<Header> {
    let kind = kind(bytes)?;
    let header = match kind {
        Kind::Jpeg => {
            let (d, channels) = jpeg_decoder(bytes)?;
            let (w, h) = d.dimensions().ok_or(damaged("JPEG sans dimensions"))?;
            Header {
                kind,
                width: w as u32,
                height: h as u32,
                channels,
                sixteen_bits: false,
                icc: d.icc_profile(),
                exif: Exif::parse(d.exif().map_or(&[], Vec::as_slice)),
            }
        }
        Kind::Png => {
            let r = png_reader(bytes)?;
            let (color, depth) = r.output_color_type();
            let info = r.info();
            Header {
                kind,
                width: info.width,
                height: info.height,
                channels: color.samples(),
                sixteen_bits: depth == png::BitDepth::Sixteen,
                icc: info.icc_profile.as_deref().map(<[u8]>::to_vec),
                exif: Exif::parse(info.exif_metadata.as_deref().unwrap_or(&[])),
            }
        }
    };
    if header.width == 0 || header.height == 0 {
        return Err(damaged("image sans surface"));
    }
    Ok(header)
}

fn reserve(len: usize) -> Result<Vec<u8>> {
    let mut v = Vec::new();
    v.try_reserve_exact(len).map_err(|_| Failure {
        code: tp_protocol::common::ErrorCode::OutOfSpace,
        message: "mémoire insuffisante",
    })?;
    v.resize(len, 0);
    Ok(v)
}

/// Lit tous les pixels, après avoir vérifié la taille annoncée.
pub fn decode(bytes: &[u8], max_pixels: u32) -> Result<(Header, Samples)> {
    let header = header(bytes)?;
    let pixels = u64::from(header.width) * u64::from(header.height);
    if pixels > u64::from(max_pixels) {
        return Err(damaged("image trop grande"));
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
    }
    let samples = if header.sixteen_bits {
        let (pairs, _) = out.as_chunks::<2>();
        Samples::Sixteen(pairs.iter().map(|b| u16::from_be_bytes(*b)).collect())
    } else {
        Samples::Eight(out)
    };
    Ok((header, samples))
}

pub struct Tags {
    pub icc: Vec<u8>,
    pub exif: Option<Vec<u8>>,
}

/// Lignes de valeurs entières, dans l'ordre.
pub type NextRow<'a> = &'a mut dyn FnMut(&mut [u16]) -> Result<()>;

pub fn write_jpeg(
    file: impl Write,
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
    let mut encoder = JpegEncoder::new_with_quality(BufWriter::new(file), quality as u8);
    encoder.set_icc_profile(tags.icc).map_err(refused)?;
    if let Some(exif) = tags.exif {
        encoder.set_exif_metadata(exif).map_err(refused)?;
    }
    encoder
        .write_image(&pixels, width, height, ExtendedColorType::Rgb8)
        .map_err(|e| match e {
            image::ImageError::IoError(e) => e.into(),
            _ => internal("écriture JPEG impossible"),
        })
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
    info.icc_profile = Some(Cow::Owned(tags.icc));
    info.exif_metadata = tags.exif.map(Cow::Owned);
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
