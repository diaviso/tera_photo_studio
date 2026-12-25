//! Opérations demandées par le cœur.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use rayon::prelude::*;
use tp_image_core::color::{Gamut, Output, decode as to_linear};
use tp_image_core::raster::{Info, Memory, Reader, Rows, Space, Writer};
use tp_image_core::resample::{Kernel, Plan};
use tp_image_core::view::{Pyramid, Region};
use tp_protocol::commands::Viewport;
use tp_protocol::common::{
    BitDepth, DisplayText, MediaType, OutputColor, OutputFormat, PhotoDate, PixelSize,
    RenditionSpec,
};
use tp_protocol::worker::{
    PhotoMetrics, ProbeInfo, ResampleKernel, ResampleParams, ThumbnailParams,
};

use crate::codec::{self, Header, Samples, Tags};
use crate::exif::Exif;
use crate::icc::{self, Source};
use crate::measure;
use crate::{Result, damaged, unsupported};

/// Un fichier compressé plus gros que cela n'est pas une photo.
const MAX_FILE: u64 = 1 << 30;

pub type Tick<'a> = tp_image_core::Progress<'a>;

fn read(path: &Path) -> Result<Vec<u8>> {
    let file = File::open(path)?;
    if file.metadata()?.len() > MAX_FILE {
        return Err(unsupported("fichier trop gros"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn size(width: u32, height: u32) -> PixelSize {
    PixelSize { width, height }
}

pub fn probe(path: &Path) -> Result<ProbeInfo> {
    let h = codec::header(&read(path)?)?;
    let input = icc::input(h.icc.as_deref(), h.channels < 3);
    Ok(ProbeInfo {
        media_type: MediaType(h.kind.media_type().into()),
        size: size(h.width, h.height),
        exif_orientation: h.exif.orientation(),
        bit_depth: if h.sixteen_bits {
            BitDepth::Sixteen
        } else {
            BitDepth::Eight
        },
        has_alpha: h.channels % 2 == 0,
        has_gps: h.exif.has_gps(),
        icc_name: input.name.map(DisplayText),
        camera: h.exif.camera().map(DisplayText),
        taken_at: h.exif.taken_at().map(PhotoDate),
    })
}

/// Image lue, qui rend ses lignes redressées en lumière linéaire.
struct Photo {
    header: Header,
    samples: Samples,
    source: Source,
    table: Vec<f32>,
    orientation: u32,
    info: Info,
}

impl Photo {
    fn open(path: &Path, max_pixels: u32, encoded: bool) -> Result<(Self, bool)> {
        let (header, samples) = codec::decode(&read(path)?, max_pixels)?;
        let input = icc::input(header.icc.as_deref(), header.channels < 3);
        let orientation = if encoded {
            1
        } else {
            header.exif.orientation()
        };
        let (w, h) = if orientation > 4 {
            (header.height, header.width)
        } else {
            (header.width, header.height)
        };
        let channels = if header.channels % 2 == 0 { 4 } else { 3 };
        let space = if encoded {
            Space::Encoded
        } else {
            Space::LinearSrgb
        };
        let max = if header.sixteen_bits { 65535u32 } else { 255 };
        let source = if encoded { Source::Srgb } else { input.source };
        let linear = !encoded && matches!(source, Source::Srgb);
        let value = |i: u32| {
            let v = i as f32 / max as f32;
            if linear { to_linear(v) } else { v }
        };
        let photo = Self {
            info: Info::new(w, h, channels, space)?,
            table: (0..=max).map(value).collect(),
            header,
            samples,
            source,
            orientation,
        };
        Ok((photo, input.ignored && !encoded))
    }

    /// Position dans le fichier du pixel redressé (x, y).
    fn stored(&self, x: usize, y: usize) -> usize {
        let (w, h) = (self.header.width as usize, self.header.height as usize);
        let (sx, sy) = match self.orientation {
            2 => (w - 1 - x, y),
            3 => (w - 1 - x, h - 1 - y),
            4 => (x, h - 1 - y),
            5 => (y, x),
            6 => (y, h - 1 - x),
            7 => (w - 1 - y, h - 1 - x),
            8 => (w - 1 - y, x),
            _ => (x, y),
        };
        sy * w + sx
    }

    fn sample(&self, at: usize) -> f32 {
        match &self.samples {
            Samples::Eight(v) => self.table[usize::from(v[at])],
            Samples::Sixteen(v) => self.table[usize::from(v[at])],
        }
    }

    fn row(&self, y: usize, out: &mut [f32]) {
        let (n, channels) = (self.header.channels, self.info.channels as usize);
        for (x, o) in out.chunks_exact_mut(channels).enumerate() {
            let at = self.stored(x, y) * n;
            for (c, v) in o.iter_mut().take(3).enumerate() {
                *v = self.sample(at + if n < 3 { 0 } else { c });
            }
        }
        match &self.source {
            Source::Srgb => {}
            Source::Rgb(t) => {
                let from: Vec<[f32; 3]> = out
                    .chunks_exact(channels)
                    .map(|p| [p[0], p[1], p[2]])
                    .collect();
                convert(out, channels, from.len(), |to| {
                    t.transform_pixels(&from, to)
                });
            }
            Source::Gray(t) => {
                let from: Vec<f32> = out.chunks_exact(channels).map(|p| p[0]).collect();
                convert(out, channels, from.len(), |to| {
                    t.transform_pixels(&from, to)
                });
            }
        }
        // L'opacité n'a pas de courbe.
        if channels == 4 {
            for (x, o) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let at = self.stored(x, y) * n + n - 1;
                o[3] = match &self.samples {
                    Samples::Eight(v) => f32::from(v[at]) / 255.0,
                    Samples::Sixteen(v) => f32::from(v[at]) / 65535.0,
                };
            }
        }
    }
}

fn convert(out: &mut [f32], channels: usize, n: usize, run: impl Fn(&mut [[f32; 3]])) {
    let mut to = vec![[0.0f32; 3]; n];
    run(&mut to);
    for (o, p) in out.chunks_exact_mut(channels).zip(to) {
        o[..3].copy_from_slice(&p);
    }
}

impl Rows for Photo {
    fn info(&self) -> Info {
        self.info
    }

    fn read(&mut self, y: u32, out: &mut [f32]) -> tp_image_core::Result<()> {
        let row = self.info.row_len();
        let me = &*self;
        out.par_chunks_exact_mut(row)
            .enumerate()
            .for_each(|(i, o)| me.row(y as usize + i, o));
        Ok(())
    }
}

/// Fichier produit : empreinte, taille, avertissements.
pub struct Produced {
    pub sha256: String,
    pub size: PixelSize,
    pub warnings: Vec<&'static str>,
}

fn warnings(ignored: bool) -> Vec<&'static str> {
    if ignored {
        vec!["image.icc_ignored"]
    } else {
        Vec::new()
    }
}

pub fn decode(
    input: &Path,
    output: &Path,
    max: u32,
    encoded: bool,
    tick: Tick<'_>,
) -> Result<Produced> {
    let (mut photo, ignored) = Photo::open(input, max, encoded)?;
    let info = photo.info;
    let plan = Plan::new(info, info.width, info.height)?;
    let sha256 = plan.write(&mut photo, Writer::create(output, info)?, tick)?;
    Ok(Produced {
        sha256,
        size: size(info.width, info.height),
        warnings: warnings(ignored),
    })
}

pub fn resample(
    input: &Path,
    output: &Path,
    p: &ResampleParams,
    tick: Tick<'_>,
) -> Result<Produced> {
    let mut source = Reader::open(input)?;
    let plan = Plan::new(source.info(), p.target.width, p.target.height)?;
    let agreed = match plan.kernel {
        Kernel::Identity => true,
        Kernel::Lanczos3Clamped => p.kernel == ResampleKernel::Lanczos3Clamped,
        Kernel::Area => p.kernel == ResampleKernel::Area,
    };
    if !agreed {
        return Err(damaged("méthode et taille incompatibles"));
    }
    let sha256 = plan.write(&mut source, Writer::create(output, plan.to)?, tick)?;
    Ok(Produced {
        sha256,
        size: p.target,
        warnings: Vec::new(),
    })
}

fn new_file(path: &Path) -> Result<File> {
    Ok(File::options().write(true).create_new(true).open(path)?)
}

fn reduced(source: &mut dyn Rows, long_edge: u32, tick: Tick<'_>) -> Result<Memory> {
    let from = source.info();
    let scale = (f64::from(long_edge) / f64::from(from.width.max(from.height))).min(1.0);
    let side = |n: u32| ((f64::from(n) * scale).round() as u32).max(1);
    let plan = Plan::new(from, side(from.width), side(from.height))?;
    let mut samples = Vec::new();
    plan.run(source, tick, &mut |_, rows| {
        samples.extend_from_slice(rows);
        Ok(())
    })?;
    Ok(Memory {
        info: plan.to,
        samples,
    })
}

/// Mesures seules, pour régler les seuils (`examples/mesure.rs`).
pub fn measure_file(path: &Path) -> Result<PhotoMetrics> {
    let (mut photo, _) = Photo::open(path, 250_000_000, false)?;
    let middle = reduced(&mut photo, measure::EDGE, &mut |_, _| true)?;
    Ok(measure::photo(&middle))
}

/// Vignette et mesures, en une seule lecture de la photo.
pub fn thumbnail(
    input: &Path,
    output: &Path,
    p: ThumbnailParams,
    tick: Tick<'_>,
) -> Result<(Produced, PhotoMetrics)> {
    let (mut photo, ignored) = Photo::open(input, p.max_pixels, false)?;
    let mut middle = reduced(&mut photo, measure::EDGE.max(p.long_edge), tick)?;
    drop(photo);
    let measured = measure::photo(&middle);
    let mut small = reduced(&mut middle, p.long_edge, tick)?;
    let info = small.info;
    let out = Output {
        gamut: Gamut::Srgb,
        sixteen_bits: false,
        alpha: false,
    };
    let tags = Tags {
        icc: icc::output(Gamut::Srgb)?,
        exif: None,
    };
    let file = new_file(output)?;
    codec::write_jpeg(
        file,
        (info.width, info.height),
        82,
        tags,
        &mut rows(&mut small, out),
    )?;
    let produced = Produced {
        sha256: hash(output)?,
        size: size(info.width, info.height),
        warnings: warnings(ignored),
    };
    Ok((produced, measured))
}

/// Rend une à une les lignes entières de `source`, calculées par paquets.
fn rows(source: &mut dyn Rows, out: Output) -> impl FnMut(&mut [u16]) -> Result<()> {
    let info = source.info();
    let (row, wide) = (info.row_len(), info.width as usize * out.channels());
    let batch = ((8 << 20) / row).clamp(1, 256) as u32;
    let mut floats = Vec::new();
    let mut ints: Vec<u16> = Vec::new();
    let (mut loaded, mut next) = (0u32, 0u32);
    move |line| {
        if next == loaded {
            let n = batch.min(info.height - loaded) as usize;
            floats.resize(n * row, 0.0);
            ints.resize(n * wide, 0);
            source.read(loaded, &mut floats)?;
            ints.par_chunks_exact_mut(wide)
                .zip(floats.par_chunks_exact(row))
                .for_each(|(o, f)| {
                    let pixels = f.chunks_exact(info.channels as usize);
                    for (o, p) in o.chunks_exact_mut(out.channels()).zip(pixels) {
                        o.copy_from_slice(&out.quantize(p)[..o.len()]);
                    }
                });
            loaded += n as u32;
        }
        let at = (next % batch) as usize * wide;
        line.copy_from_slice(&ints[at..at + wide]);
        next += 1;
        Ok(())
    }
}

/// `original` : copie de la photo d'origine, pour ses informations de prise de vue.
pub fn encode(
    input: &Path,
    original: Option<&Path>,
    output: &Path,
    r: &RenditionSpec,
    tick: Tick<'_>,
) -> Result<Produced> {
    let mut source = Reader::open(input)?;
    let info = source.info();
    if info.space != Space::LinearSrgb {
        return Err(damaged("cette image n'est pas dans l'espace de travail"));
    }
    let gamut = match r.color {
        OutputColor::Srgb => Gamut::Srgb,
        OutputColor::DisplayP3 => Gamut::DisplayP3,
        _ => return Err(unsupported("espace couleur non livré")),
    };
    let out = Output {
        gamut,
        sixteen_bits: r.bit_depth == BitDepth::Sixteen,
        alpha: r.format == OutputFormat::Png && info.channels == 4,
    };
    let exif = match original {
        Some(p) => codec::header(&read(p)?)?.exif,
        None => Exif::default(),
    };
    let tags = Tags {
        icc: icc::output(gamut)?,
        exif: exif.rewrite(r.metadata),
    };
    let dims = (info.width, info.height);
    let mut make = rows(&mut source, out);
    let mut done = 0;
    let mut next = |line: &mut [u16]| {
        if done % 64 == 0 && !tick(done, info.height) {
            return Err(tp_image_core::Error::Cancelled.into());
        }
        done += 1;
        make(line)
    };
    let file = new_file(output)?;
    match (r.format, r.quality) {
        (OutputFormat::Jpeg, Some(q)) if dims.0.max(dims.1) <= 65_535 => {
            codec::write_jpeg(file, dims, q, tags, &mut next)?;
        }
        (OutputFormat::Jpeg, _) => return Err(damaged("trop grand pour un JPEG")),
        (OutputFormat::Png, None) => codec::write_png(file, dims, out, tags, &mut next)?,
        _ => return Err(unsupported("format d'export non livré")),
    }
    Ok(Produced {
        sha256: hash(output)?,
        size: size(info.width, info.height),
        warnings: Vec::new(),
    })
}

pub fn hash(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(tp_image_core::raster::hex(&hash.finalize())),
            n => hash.update(&buffer[..n]),
        }
    }
}

/// Dernières images regardées, avec leurs réductions.
#[derive(Default)]
pub struct Viewer {
    open: Vec<(String, Reader, Pyramid)>,
}

/// Images gardées prêtes : l'original et le résultat de deux photos.
const KEPT: usize = 4;

impl Viewer {
    pub fn render(
        &mut self,
        key: &str,
        path: &Path,
        v: &Viewport,
        tick: Tick<'_>,
    ) -> Result<Vec<u8>> {
        let mut entry = match self.open.iter().position(|e| e.0 == key) {
            Some(i) => self.open.remove(i),
            None => {
                let mut reader = Reader::open(path)?;
                let pyramid = Pyramid::build(&mut reader, tick)?;
                (key.to_owned(), reader, pyramid)
            }
        };
        let region = Region {
            x: v.x,
            y: v.y,
            width: v.size.width,
            height: v.size.height,
            out_width: v.output.width,
            out_height: v.output.height,
        };
        let out = entry.2.render(&mut entry.1, &region);
        self.open.insert(0, entry);
        self.open.truncate(KEPT);
        Ok(out?)
    }
}

/// Vérifie le moteur sur une image connue, sans aucun fichier.
pub fn self_test() -> Vec<&'static str> {
    let mut failed = Vec::new();
    let mut check = |name, ok: Result<bool>| {
        if !matches!(ok, Ok(true)) {
            failed.push(name);
        }
    };
    let samples: Vec<f32> = (0..48).map(|i| to_linear(i as f32 / 47.0)).collect();
    let new = || -> Result<Memory> {
        let info = Info::new(4, 4, 3, Space::LinearSrgb)?;
        Ok(Memory {
            info,
            samples: samples.clone(),
        })
    };
    let out = Output {
        gamut: Gamut::Srgb,
        sixteen_bits: true,
        alpha: false,
    };
    let png = || -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let tags = Tags {
            icc: icc::output(Gamut::Srgb)?,
            exif: None,
        };
        codec::write_png(&mut bytes, (4, 4), out, tags, &mut rows(&mut new()?, out))?;
        Ok(bytes)
    };
    check(
        "png",
        png().and_then(|b| {
            let (h, s) = codec::decode(&b, 100)?;
            let want = |i: usize| out.quantize(&[samples[i], 0.0, 0.0])[0];
            let same = matches!(s, Samples::Sixteen(v) if v.iter().enumerate().all(|(i, v)| *v == want(i)));
            Ok(same && h.width == 4)
        }),
    );
    check(
        "resample",
        new().and_then(|mut m| {
            let plan = Plan::new(m.info, 8, 8)?;
            let mut n = 0;
            plan.run(&mut m, &mut |_, _| true, &mut |_, r| {
                n += r.iter().filter(|v| (-0.1..=1.1).contains(*v)).count();
                Ok(())
            })?;
            Ok(n == 192)
        }),
    );
    failed
}

/// Ne laisse pas de résultat à moitié écrit.
pub fn cleaned<T>(output: &Path, r: Result<T>) -> Result<T> {
    r.inspect_err(|_| {
        let _ = fs::remove_file(output);
    })
}
