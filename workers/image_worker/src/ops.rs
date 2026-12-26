//! Opérations demandées par le cœur.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use rayon::prelude::*;
use tp_enhance::blend::{Classic, TARGET, choose, compose};
use tp_enhance::crown::{Crown, Scene};
use tp_enhance::{REACH, hide};
use tp_image_core::color::{Gamut, Output, decode as to_linear, encode as to_screen};
use tp_image_core::develop::{Developed, Developer, Facts, Recipe};
use tp_image_core::geometry::Geometry;
use tp_image_core::lut::{self, Lut};
use tp_image_core::mask::Shade;
use tp_image_core::raster::{Info, Memory, Reader, Rows, Space, Writer};
use tp_image_core::resample::{Kernel, Plan};
use tp_image_core::shield::Shield;
use tp_image_core::view::{Pyramid, Region};
use tp_image_core::white::{self, Spot};
use tp_protocol::common::{
    BitDepth, DisplayText, MediaType, MetadataPolicy, OutputColor, OutputFormat, PhotoDate,
    PixelSize,
};
use tp_protocol::legend::Legend;
use tp_protocol::proof::{Proof, ProofIntent};
use tp_protocol::worker::{
    BlendParams, DevelopThumbnailParams, Development, Dose, EncodeParams, HideParams, PhotoMetrics,
    PreviewParams, ProbeInfo, ReduceParams, ResampleKernel, ResampleParams, SampleParams,
    ThumbnailParams,
};

use crate::codec::{self, Header, Kind, Samples, Tags};
use crate::exif::Exif;
use crate::icc::{self, Device, Source};
use crate::measure;
use crate::tiff;
use crate::{Result, damaged, raw, unsupported};

/// Un fichier compressé plus gros que cela n'est pas une photo.
const MAX_FILE: u64 = 1 << 30;

pub type Tick<'a> = tp_image_core::Progress<'a>;

fn read(path: &Path) -> Result<Vec<u8>> {
    let file = File::open(path)?;
    if file.metadata()?.len() > MAX_FILE {
        return Err(unsupported("fichier trop gros").because("import.too_large"));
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
    let input = icc::input(h.icc.as_deref(), h.channels, h.ink);
    printable(&h, &input.source)?;
    Ok(ProbeInfo {
        media_type: MediaType(h.kind.media_type().into()),
        size: size(h.width, h.height),
        exif_orientation: h.orientation,
        bit_depth: if h.sixteen_bits {
            BitDepth::Sixteen
        } else {
            BitDepth::Eight
        },
        has_alpha: h.channels % 2 == 0 && !h.ink,
        has_gps: h.exif.has_gps(),
        icc_name: input.name.map(DisplayText),
        camera: h.exif.camera().map(DisplayText),
        taken_at: h.exif.taken_at().map(PhotoDate),
        shot_kelvin: h.kelvin,
        legend: Some(h.legend).filter(|l| !l.is_empty()).map(Box::new),
    })
}

/// Quatre encres sans profil lisible : leur couleur serait inventée.
fn printable(h: &Header, source: &Source) -> Result<()> {
    if h.ink && !matches!(source, Source::Ink(_)) {
        return Err(unsupported("CMJN sans profil").because("import.print_colours"));
    }
    Ok(())
}

/// Un profil d'appareil plus gros que cela n'est pas lu.
const MAX_PROFILE: u64 = 16 << 20;

fn device(path: &Path, soft: bool) -> Result<(Device, Option<String>)> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_PROFILE + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_PROFILE {
        return Err(unsupported("profil trop gros").because("import.not_a_profile"));
    }
    Device::open(&bytes, soft)
}

/// Vérifie qu'un profil d'écran ou d'imprimante sert vraiment dans les deux sens. Rend son nom.
pub fn profile(path: &Path) -> Result<Option<String>> {
    let (device, name) = device(path, true)?;
    let greys = [0.0f32, 0.05, 0.2, 0.5, 1.0].map(|v| [v; 3]);
    let shown = device.proof(&greys);
    let sound = |(v, _): &([f32; 3], bool)| v.iter().all(|v| (-0.5..=1.5).contains(v));
    if !shown.iter().all(sound) {
        return Err(damaged("profil incohérent").because("import.not_a_profile"));
    }
    Ok(name)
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
    /// Rend aussi ce qu'il faut signaler à l'utilisateur, en clés de texte. `encoded` :
    /// relecture d'un export, qui n'est jamais un RAW et porte l'un de nos profils.
    fn open(
        path: &Path,
        max_pixels: u32,
        encoded: bool,
        fast: bool,
    ) -> Result<(Self, Vec<&'static str>)> {
        let bytes = read(path)?;
        if encoded && raw::is_raw(&bytes) {
            return Err(damaged("un export n'est pas un RAW"));
        }
        let (header, samples) = codec::decode(&bytes, max_pixels, fast)?;
        let foreign = encoded && !header.icc.as_deref().is_some_and(icc::is_ours);
        if encoded && header.ink {
            return Err(damaged("un export n'est pas en CMJN"));
        }
        let input = icc::input(header.icc.as_deref(), header.channels, header.ink);
        printable(&header, &input.source)?;
        let orientation = if encoded { 1 } else { header.orientation };
        let (w, h) = if orientation > 4 {
            (header.height, header.width)
        } else {
            (header.width, header.height)
        };
        let clear = header.channels % 2 == 0 && !header.ink;
        let channels = if clear { 4 } else { 3 };
        let space = if encoded {
            Space::Encoded
        } else {
            Space::LinearSrgb
        };
        let max = if header.sixteen_bits { 65535u32 } else { 255 };
        let source = if encoded { Source::Srgb } else { input.source };
        let curved = !encoded && matches!(source, Source::Srgb);
        let value = |i: u32| {
            let v = i as f32 / max as f32;
            match header.white {
                // En pour cent d'encre. Un JPEG d'imprimerie est enregistré à l'envers.
                _ if header.ink && header.kind == Kind::Jpeg => 100.0 * (1.0 - v),
                _ if header.ink => 100.0 * v,
                Some(white) => v * white,
                None if curved => to_linear(v),
                None => v,
            }
        };
        let notes = [
            (input.ignored && !encoded || foreign, "image.icc_ignored"),
            (header.more_pages, "image.first_page_only"),
        ];
        let photo = Self {
            info: Info::new(w, h, channels, space)?,
            table: (0..=max).map(value).collect(),
            header,
            samples,
            source,
            orientation,
        };
        let notes = notes.into_iter().filter(|n| n.0).map(|n| n.1);
        Ok((photo, notes.collect()))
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
        if let Source::Ink(t) = &self.source {
            let width = self.info.width as usize;
            let ink = |x| {
                let at = self.stored(x, y) * 4;
                std::array::from_fn(|c| self.sample(at + c))
            };
            let from: Vec<[f32; 4]> = (0..width).map(ink).collect();
            convert(out, channels, width, |to| t.transform_pixels(&from, to));
            return;
        }
        for (x, o) in out.chunks_exact_mut(channels).enumerate() {
            let at = self.stored(x, y) * n;
            for (c, v) in o.iter_mut().take(3).enumerate() {
                *v = self.sample(at + if n < 3 { 0 } else { c });
            }
        }
        match &self.source {
            Source::Srgb | Source::Ink(_) => {}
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

pub fn decode(
    input: &Path,
    output: &Path,
    max: u32,
    encoded: bool,
    tick: Tick<'_>,
) -> Result<Produced> {
    let (mut photo, warnings) = Photo::open(input, max, encoded, false)?;
    let info = photo.info;
    let plan = Plan::new(info, info.width, info.height)?;
    let sha256 = plan.write(&mut photo, Writer::create(output, info)?, tick)?;
    Ok(Produced {
        sha256,
        size: size(info.width, info.height),
        warnings,
    })
}

/// Photo redressée, réduite, au format de travail.
pub fn reduce(input: &Path, output: &Path, p: ReduceParams, tick: Tick<'_>) -> Result<Produced> {
    let (mut photo, warnings) = Photo::open(input, p.max_pixels, false, true)?;
    let plan = smaller(photo.info, p.long_edge)?;
    let to = plan.to;
    let sha256 = plan.write(&mut photo, Writer::create(output, to)?, tick)?;
    Ok(Produced {
        sha256,
        size: size(to.width, to.height),
        warnings,
    })
}

fn table(path: Option<&Path>) -> Result<Option<Lut>> {
    let Some(path) = path else { return Ok(None) };
    if fs::metadata(path)?.len() > lut::MAX_BYTES as u64 {
        return Err(damaged("table de couleurs trop grosse"));
    }
    Ok(Some(Lut::parse(&fs::read_to_string(path)?)?))
}

/// Plus grand fichier de masque lu.
const MAX_MASK: u64 = 2 << 20;

/// Masque des personnes. Une carte qui n'est pas complète protège toute la photo.
fn shield(path: &Path) -> Result<Shield> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_MASK + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_MASK {
        return Err(damaged("masque trop gros"));
    }
    Ok(Shield::decode(&bytes)?)
}

/// Fichiers qui accompagnent une recette : table de couleurs, masque des personnes.
#[derive(Clone, Copy, Default)]
pub struct Extras<T> {
    pub lut: Option<T>,
    pub mask: Option<T>,
}

/// Les mêmes, lus.
#[derive(Default)]
struct Ready {
    lut: Option<Lut>,
    protect: Option<Arc<Shade>>,
}

impl Ready {
    fn read(extras: Extras<&Path>, photo: Info) -> Result<Self> {
        let mask = extras.mask.map(shield).transpose()?;
        if mask
            .as_ref()
            .is_some_and(|m| !m.fits(photo.width, photo.height))
        {
            return Err(damaged("masque d'une autre photo"));
        }
        Ok(Self {
            lut: table(extras.lut)?,
            protect: mask.map(|m| Arc::new(Shade::guard(&m))),
        })
    }
}

fn recipe(d: &Development, ready: Ready) -> Result<Recipe<'_>> {
    if d.adjustments.lut.is_some() != ready.lut.is_some() {
        return Err(damaged("table de couleurs absente"));
    }
    if d.people.is_some() != ready.protect.is_some() {
        return Err(damaged("masque absent"));
    }
    Ok(Recipe {
        kelvin: d.shot_kelvin,
        lut: ready.lut,
        protect: ready.protect,
        people: d.people.as_ref(),
        ..Recipe::new(&d.adjustments)
    })
}

/// Développe la photo, puis l'amène à sa taille. `lut` : table de couleurs de la recette.
pub fn resample(
    input: &Path,
    extras: Extras<&Path>,
    output: &Path,
    p: &ResampleParams,
    tick: Tick<'_>,
) -> Result<Produced> {
    let mut photo = Reader::open(input)?;
    let (info, mut facts) = (photo.info(), Facts::default());
    facts.complete(&mut photo, &p.development.adjustments)?;
    let recipe = recipe(&p.development, Ready::read(extras, info)?)?;
    facts.mend(&mut photo, recipe.adjustments, recipe.protect.as_ref())?;
    let developer = Developer::new(&recipe, (info.width, info.height), &Arc::new(facts), 0)?;
    let mut source = Developed::new(&mut photo, &developer)?;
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

/// Personnes à protéger pendant un agrandissement par un modèle appris. `None` : l'utilisateur
/// a confirmé qu'il n'y a personne.
fn crown(guarded: bool, mask: Option<&Path>, photo: Info) -> Result<Option<Crown>> {
    if !guarded {
        return Ok(None);
    }
    let mask = shield(mask.ok_or(damaged("masque absent"))?)?;
    if !mask.fits(photo.width, photo.height) {
        return Err(damaged("masque d'une autre photo"));
    }
    let crown = Crown::new(&mask, (photo.width, photo.height), REACH);
    let crown = crown.ok_or(damaged("ce masque ne délimite personne"))?;
    Ok(Some(crown))
}

/// La photo développée, prête à être lue, et les personnes qu'elle montre.
fn developer(
    photo: &mut Reader,
    extras: Extras<&Path>,
    d: &Development,
    guarded: bool,
) -> Result<(Developer, Option<Crown>)> {
    let (info, mut facts) = (photo.info(), Facts::default());
    facts.complete(photo, &d.adjustments)?;
    let crown = crown(guarded, extras.mask, info)?;
    // Le masque ne sert à la recette que si elle est plus douce sur les personnes.
    let mask = extras.mask.filter(|_| d.people.is_some());
    let recipe = recipe(d, Ready::read(Extras { mask, ..extras }, info)?)?;
    facts.mend(photo, recipe.adjustments, recipe.protect.as_ref())?;
    let developer = Developer::new(&recipe, (info.width, info.height), &Arc::new(facts), 0)?;
    Ok((developer, crown))
}

/// Développe la photo à sa taille, sans les personnes.
pub fn hide_people(
    input: &Path,
    extras: Extras<&Path>,
    output: &Path,
    p: &HideParams,
    tick: Tick<'_>,
) -> Result<Produced> {
    let mut photo = Reader::open(input)?;
    let native = photo.info();
    let (developer, crown) = developer(&mut photo, extras, &p.development, p.guarded)?;
    let mut developed = Developed::new(&mut photo, &developer)?;
    let info = developed.info();
    let scene = Scene {
        geometry: developer.geometry(),
        photo: (native.width, native.height),
        to: info,
        crown: crown.as_ref(),
    };
    let mut writer = Writer::create(output, hide::shape(info)?)?;
    hide::hide(
        &mut developed,
        &|x, y| scene.covers(x, y),
        tick,
        &mut |rows| writer.write(rows),
    )?;
    Ok(Produced {
        sha256: writer.finish()?,
        size: size(info.width, info.height),
        warnings: Vec::new(),
    })
}

/// Agrandit par la méthode classique, puis ajoute loin des personnes le détail de `learnt`.
pub fn blend(
    input: &Path,
    extras: Extras<&Path>,
    learnt: &Path,
    output: &Path,
    p: &BlendParams,
    tick: Tick<'_>,
) -> Result<(Produced, Dose)> {
    let mut photo = Reader::open(input)?;
    let native = photo.info();
    let (developer, crown) = developer(&mut photo, extras, &p.development, p.guarded)?;
    let mut developed = Developed::new(&mut photo, &developer)?;
    let mut classic = Classic::new(&mut developed, p.target.width, p.target.height)?;
    let mut learnt = Reader::open(learnt)?;
    let scene = Scene {
        geometry: developer.geometry(),
        photo: (native.width, native.height),
        to: classic.info(),
        crown: crown.as_ref(),
    };
    // Un passage pour doser s'il y a quelqu'un, un autre pour écrire.
    let height = p.target.height;
    let (mut before, mut passes) = (0, if p.guarded { 2 } else { 1 });
    let mut choice = choose(
        &scene,
        &mut classic,
        &mut learnt,
        p.strength.0 as f32,
        &mut |done, _| tick(done, height * passes),
    )?;
    before += passes - 1;
    loop {
        let mut writer = Writer::create(output, scene.to)?;
        let seam = compose(
            &scene,
            &mut classic,
            &mut learnt,
            choice,
            &mut |done, _| tick(height * before + done, height * passes),
            &mut |rows| writer.write(rows),
        )?
        .seam;
        let sha256 = writer.finish()?;
        if choice.step == 0 || seam.is_none_or(|s| TARGET.contains(&s)) {
            let produced = Produced {
                sha256,
                size: p.target,
                warnings: Vec::new(),
            };
            let dose = Dose {
                step: choice.step,
                grain: choice.grain.into(),
                seam: seam.map(f64::from),
            };
            return Ok((produced, dose));
        }
        // Le raccord réel sort de la cible, l'estimation n'y suffisait pas : un cran plus bas.
        fs::remove_file(output)?;
        choice = choice.lower();
        (before, passes) = (before + 1, passes + 1);
    }
}

fn new_file(path: &Path) -> Result<File> {
    Ok(File::options().write(true).create_new(true).open(path)?)
}

/// Réduit au plus grand côté demandé. Une photo plus petite garde sa taille.
fn smaller(from: Info, long_edge: u32) -> Result<Plan> {
    let scale = (f64::from(long_edge) / f64::from(from.width.max(from.height))).min(1.0);
    let side = |n: u32| ((f64::from(n) * scale).round() as u32).max(1);
    Ok(Plan::new(from, side(from.width), side(from.height))?)
}

fn reduced(source: &mut dyn Rows, long_edge: u32, tick: Tick<'_>) -> Result<Memory> {
    let plan = smaller(source.info(), long_edge)?;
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
    let (mut photo, _) = Photo::open(path, 250_000_000, false, true)?;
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
    let (mut photo, warnings) = Photo::open(input, p.max_pixels, false, true)?;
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
        shot: None,
        legend: Legend::default(),
        stars: 0,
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
        warnings,
    };
    Ok((produced, measured))
}

/// Vignette de la photo retouchée, à partir de la photo décodée.
pub fn develop_thumbnail(
    input: &Path,
    extras: Extras<&Path>,
    output: &Path,
    p: &DevelopThumbnailParams,
    tick: Tick<'_>,
) -> Result<Produced> {
    let mut photo = Reader::open(input)?;
    let native = photo.info();
    let pyramid = Pyramid::build(&mut photo, tick)?;
    let mut facts = Facts::default();
    facts.complete(&mut photo, &p.development.adjustments)?;
    let ready = Ready::read(extras, native)?;
    let recipe = recipe(&p.development, ready)?;
    facts.mend(&mut photo, recipe.adjustments, recipe.protect.as_ref())?;
    let facts = Arc::new(facts);
    let native = (native.width, native.height);
    let whole = Developer::new(&recipe, native, &facts, 0)?
        .geometry()
        .size();
    let scale = f64::from(p.long_edge) / f64::from(whole.width.max(whole.height));
    let side = |n: u32| ((f64::from(n) * scale.min(1.0)).round() as u32).max(1);
    let small = size(side(whole.width), side(whole.height));
    let region = Region {
        x: 0,
        y: 0,
        width: whole.width,
        height: whole.height,
        out_width: small.width,
        out_height: small.height,
    };
    let developer = Developer::new(&recipe, native, &facts, pyramid.depth(&region))?;
    let pixels = pyramid.render(&mut photo, Some(&developer), &region)?;
    let mut lines = pixels.chunks_exact(small.width as usize * 4);
    let tags = Tags {
        icc: icc::output(Gamut::Srgb)?,
        shot: None,
        legend: Legend::default(),
        stars: 0,
    };
    codec::write_jpeg(
        new_file(output)?,
        (small.width, small.height),
        82,
        tags,
        &mut |line| {
            let from = lines.next().ok_or(damaged("lignes manquantes"))?;
            let points = from.as_chunks::<4>().0;
            for (o, p) in line.as_chunks_mut::<3>().0.iter_mut().zip(points) {
                let a = f32::from(p[3]) / 255.0;
                for (o, v) in o.iter_mut().zip(p) {
                    // Sans transparence, l'image est posée sur du blanc.
                    let v = to_linear(f32::from(*v) / 255.0) * a + 1.0 - a;
                    *o = (to_screen(v) * 255.0).round() as u16;
                }
            }
            Ok(())
        },
    )?;
    Ok(Produced {
        sha256: hash(output)?,
        size: small,
        warnings: Vec::new(),
    })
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

/// `None` : un profil importé.
fn gamut(color: OutputColor) -> Option<Gamut> {
    Some(match color {
        OutputColor::Srgb => Gamut::Srgb,
        OutputColor::DisplayP3 => Gamut::DisplayP3,
        OutputColor::AdobeRgb => Gamut::AdobeRgb,
        OutputColor::Prophoto => Gamut::Prophoto,
        OutputColor::Custom { .. } => return None,
    })
}

/// `original` : copie de la photo d'origine, pour ses informations de prise de vue.
pub fn encode(
    input: &Path,
    original: Option<&Path>,
    output: &Path,
    EncodeParams {
        rendition: r,
        stars,
    }: &EncodeParams,
    tick: Tick<'_>,
) -> Result<Produced> {
    let mut source = Reader::open(input)?;
    let info = source.info();
    if info.space != Space::LinearSrgb {
        return Err(damaged("cette image n'est pas dans l'espace de travail"));
    }
    let gamut = gamut(r.color).ok_or(unsupported("espace couleur non livré"))?;
    let out = Output {
        gamut,
        sixteen_bits: r.bit_depth == BitDepth::Sixteen,
        alpha: r.format != OutputFormat::Jpeg && info.channels == 4,
    };
    let (exif, legend) = match original {
        Some(p) => {
            let h = codec::header(&read(p)?)?;
            (h.exif, h.legend)
        }
        None => (Exif::default(), Legend::default()),
    };
    let quiet = r.metadata == MetadataPolicy::None;
    let tags = Tags {
        icc: icc::output(gamut)?,
        shot: exif.kept(r.metadata),
        legend: if quiet { Legend::default() } else { legend },
        stars: if quiet { 0 } else { *stars },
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
        (OutputFormat::Tiff, None) => tiff::write(file, dims, out, tags, &mut next)?,
        (OutputFormat::Webp, None) if dims.0.max(dims.1) <= 16_383 => {
            codec::write_webp(file, dims, out, tags, &mut next)?;
        }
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

/// Image regardée, avec ses réductions et ce qu'on y a mesuré.
struct Open {
    key: String,
    reader: Reader,
    pyramid: Pyramid,
    facts: Arc<Facts>,
}

struct Mask {
    key: String,
    shield: Shield,
    shade: Arc<Shade>,
}

/// Dernières images regardées, dernière table de couleurs et dernier masque.
#[derive(Default)]
pub struct Viewer {
    open: Vec<Open>,
    lut: Option<(String, Lut)>,
    mask: Option<Mask>,
    /// Dernier profil d'appareil, avec ou sans rendu perceptif.
    device: Option<(String, bool, Arc<Device>)>,
}

/// Couleur vive des endroits perdus : aucune photo n'est faite de ce magenta pur.
const ALERT: [f32; 3] = [1.0, 0.0, 1.0];

/// Passe une ligne d'aperçu par l'espace de sortie choisi.
fn show(proof: &Proof, device: Option<&Device>, line: &mut [[f32; 4]]) {
    let colours: Vec<[f32; 3]> = line.iter().map(|p| [p[0], p[1], p[2]]).collect();
    let made = match (device, gamut(proof.color)) {
        (Some(device), _) => device.proof(&colours),
        (None, Some(gamut)) => colours.iter().map(|c| gamut.proof(*c)).collect(),
        (None, None) => return,
    };
    for (p, (kept, lost)) in line.iter_mut().zip(made) {
        let shown = if lost && proof.alert { ALERT } else { kept };
        p[..3].copy_from_slice(&shown);
    }
}

/// Images gardées prêtes : l'original et le résultat de deux photos.
const KEPT: usize = 4;

/// Fichier et son empreinte, qui le désigne dans les mémoires.
pub type Named<'a> = (&'a str, &'a Path);

impl Viewer {
    fn table(&mut self, file: Option<Named<'_>>) -> Result<Option<Lut>> {
        let Some((key, path)) = file else {
            return Ok(None);
        };
        if self.lut.as_ref().is_none_or(|l| l.0 != key) {
            self.lut = table(Some(path))?.map(|l| (key.to_owned(), l));
        }
        Ok(self.lut.as_ref().map(|l| l.1.clone()))
    }

    fn protect(&mut self, file: Option<Named<'_>>, photo: Info) -> Result<Option<Arc<Shade>>> {
        let Some((key, path)) = file else {
            return Ok(None);
        };
        let mask = match self.mask.take().filter(|m| m.key == key) {
            Some(known) => known,
            None => {
                let shield = shield(path)?;
                Mask {
                    key: key.to_owned(),
                    shade: Arc::new(Shade::guard(&shield)),
                    shield,
                }
            }
        };
        if !mask.shield.fits(photo.width, photo.height) {
            return Err(damaged("masque d'une autre photo"));
        }
        let mask = self.mask.insert(mask);
        Ok(Some(Arc::clone(&mask.shade)))
    }

    /// Le profil accompagne la demande si, et seulement si, elle en nomme un.
    fn device(
        &mut self,
        p: &PreviewParams,
        file: Option<Named<'_>>,
    ) -> Result<Option<Arc<Device>>> {
        let wanted = p.proof.filter(|p| gamut(p.color).is_none());
        let (proof, (key, path)) = match (wanted, file) {
            (None, None) => return Ok(None),
            (Some(proof), Some(file)) => (proof, file),
            _ => return Err(damaged("profil d'épreuve absent ou en trop")),
        };
        let soft = proof.intent == ProofIntent::Perceptual;
        let known = |d: &&(String, bool, Arc<Device>)| d.0 == key && d.1 == soft;
        if let Some(d) = self.device.as_ref().filter(known) {
            return Ok(Some(Arc::clone(&d.2)));
        }
        let opened = Arc::new(device(path, soft)?.0);
        self.device = Some((key.to_owned(), soft, Arc::clone(&opened)));
        Ok(Some(opened))
    }

    fn take(&mut self, (key, path): Named<'_>, tick: Tick<'_>) -> Result<Open> {
        if let Some(i) = self.open.iter().position(|e| e.key == key) {
            return Ok(self.open.remove(i));
        }
        let mut reader = Reader::open(path)?;
        Ok(Open {
            key: key.to_owned(),
            pyramid: Pyramid::build(&mut reader, tick)?,
            reader,
            facts: Arc::default(),
        })
    }

    pub fn render(
        &mut self,
        image: Named<'_>,
        extras: Extras<Named<'_>>,
        profile: Option<Named<'_>>,
        p: &PreviewParams,
        tick: Tick<'_>,
    ) -> Result<Vec<u8>> {
        let device = self.device(p, profile)?;
        let lut = self.table(extras.lut)?;
        let mut open = self.take(image, tick)?;
        let protect = self.protect(extras.mask, open.reader.info());
        let device = device.as_deref();
        let out = protect.and_then(|protect| open.render(Ready { lut, protect }, p, device));
        self.keep(open);
        out
    }

    /// Couleur d'un endroit de la photo, lue dans ses vrais pixels.
    pub fn sample(&mut self, image: Named<'_>, p: &SampleParams, tick: Tick<'_>) -> Result<Spot> {
        let mut open = self.take(image, tick)?;
        let out = open.sample(p);
        self.keep(open);
        out
    }

    fn keep(&mut self, open: Open) {
        self.open.insert(0, open);
        self.open.truncate(KEPT);
    }
}

impl Open {
    fn sample(&mut self, p: &SampleParams) -> Result<Spot> {
        let info = self.reader.info();
        let at = &p.point;
        let geometry = if at.uncropped {
            Geometry::uncropped(&p.adjustments, info.width, info.height)
        } else {
            Geometry::fitted(&p.adjustments, info.width, info.height)
        };
        let shown = geometry.size();
        let (w, h) = (f64::from(shown.width), f64::from(shown.height));
        let centre = geometry.source(at.x.0 * w, at.y.0 * h);
        Ok(white::spot(&mut self.reader, centre, at.radius * w.max(h))?)
    }

    fn render(
        &mut self,
        ready: Ready,
        p: &PreviewParams,
        device: Option<&Device>,
    ) -> Result<Vec<u8>> {
        let v = &p.viewport;
        let region = Region {
            x: v.x,
            y: v.y,
            width: v.size.width,
            height: v.size.height,
            out_width: v.output.width,
            out_height: v.output.height,
        };
        let a = &p.development.adjustments;
        let mut facts = (*self.facts).clone();
        facts.complete(&mut self.reader, a)?;
        let info = self.reader.info();
        let recipe = Recipe {
            uncropped: p.uncropped,
            ..recipe(&p.development, ready)?
        };
        facts.mend(
            &mut self.reader,
            recipe.adjustments,
            recipe.protect.as_ref(),
        )?;
        self.facts = Arc::new(facts);
        let native = (info.width, info.height);
        let depth = self.pyramid.depth(&region);
        let developer = Developer::new(&recipe, native, &self.facts, depth)?;
        let used = (!developer.is_neutral()).then_some(&developer);
        let Some(proof) = &p.proof else {
            return Ok(self.pyramid.render(&mut self.reader, used, &region)?);
        };
        let finish = |line: &mut [[f32; 4]]| show(proof, device, line);
        let source = &mut self.reader;
        Ok(self
            .pyramid
            .render_as(source, used, &region, Some(&finish))?)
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
            shot: None,
            legend: Legend::default(),
            stars: 0,
        };
        codec::write_png(&mut bytes, (4, 4), out, tags, &mut rows(&mut new()?, out))?;
        Ok(bytes)
    };
    check(
        "png",
        png().and_then(|b| {
            let (h, s) = codec::decode(&b, 100, false)?;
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
