//! Structure d'un fichier HEIF (ISO/IEC 23008-12) : des boîtes emboîtées. Rien n'est cru sur
//! parole : chaque longueur est vérifiée, chaque liste est bornée.

use crate::{Error, Result};

/// Bien au-delà d'une photo de 200 millions de points.
const MAX_ITEMS: usize = 20_000;
/// Un profil, un EXIF ou un XMP plus gros que cela n'est pas lu.
const MAX_BLOCK: usize = 16 << 20;
/// Noms d'une image de transparence.
const ALPHA: &[u8] = b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha";
const OLD_ALPHA: &[u8] = b"urn:mpeg:hevc:2015:auxid:1";

/// Ce que le fichier annonce de sa photo principale.
#[derive(Debug)]
pub struct Photo {
    /// Taille enregistrée, avant d'être redressée.
    pub width: u32,
    pub height: u32,
    /// Sens de lecture, de 1 à 8 (norme EXIF).
    pub orientation: u32,
    pub bits: u8,
    /// Le fichier contient d'autres photos, qui ne sont pas lues.
    pub more_pages: bool,
    pub icc: Option<Vec<u8>>,
    /// Couleurs primaires et courbe, en codes de la norme H.273, quand il n'y a pas de profil.
    pub coded_colour: Option<(u16, u16)>,
    /// Bloc EXIF, à partir de son en-tête TIFF. Vide s'il n'y en a pas.
    pub exif: Vec<u8>,
    pub xmp: Vec<u8>,
    /// Octets à remplacer pour que Windows rende les pixels tels qu'ils sont enregistrés :
    /// c'est nous qui redressons, une seule fois.
    pub(crate) neutral: Vec<(usize, u8)>,
}

/// Lecteur borné. Une lecture trop longue rend `None`.
#[derive(Clone, Copy)]
struct Bytes<'a> {
    data: &'a [u8],
    /// Position de `data` dans le fichier.
    at: usize,
}

struct Unit<'a> {
    kind: [u8; 4],
    body: Bytes<'a>,
    /// Position des quatre lettres du nom.
    name_at: usize,
}

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.data.split_at_checked(n)?;
        self.data = tail;
        self.at += n;
        Some(head)
    }

    /// Nombre de `n` octets ; 0 octet vaut 0.
    fn number(&mut self, n: usize) -> Option<u64> {
        let bytes = self.take(n)?;
        Some(bytes.iter().fold(0, |v, b| (v << 8) | u64::from(*b)))
    }

    fn u8(&mut self) -> Option<u8> {
        self.number(1).map(|v| v as u8)
    }

    fn u16(&mut self) -> Option<u16> {
        self.number(2).map(|v| v as u16)
    }

    fn u32(&mut self) -> Option<u32> {
        self.number(4).map(|v| v as u32)
    }

    fn four(&mut self) -> Option<[u8; 4]> {
        self.take(4)?.try_into().ok()
    }

    /// Version et drapeaux d'une boîte « complète ».
    fn version(&mut self) -> Option<(u8, u32)> {
        let v = self.u32()?;
        Some(((v >> 24) as u8, v & 0xff_ffff))
    }

    /// Boîte suivante. `None` à la fin, ou si la taille annoncée dépasse ce qui reste.
    fn unit(&mut self) -> Option<Unit<'a>> {
        let start = self.data.len();
        let small = self.u32()?;
        let name_at = self.at;
        let kind = self.four()?;
        let size = match small {
            0 => start,
            1 => usize::try_from(self.number(8)?).ok()?,
            n => n as usize,
        };
        let head = start - self.data.len();
        let body = Self {
            at: self.at,
            data: self.take(size.checked_sub(head)?)?,
        };
        Some(Unit {
            kind,
            body,
            name_at,
        })
    }

    fn units(mut self) -> Vec<Unit<'a>> {
        let next = std::iter::from_fn(|| self.unit());
        next.take(MAX_ITEMS).collect()
    }
}

fn child<'a>(units: &[Unit<'a>], kind: &[u8; 4]) -> Option<Bytes<'a>> {
    units.iter().find(|u| &u.kind == kind).map(|u| u.body)
}

/// Marques d'une image HEIF fixe. Une séquence seule n'en porte aucune.
const BRANDS: [&[u8; 4]; 5] = [b"heic", b"heix", b"heim", b"heis", b"mif1"];

/// Le contenu décide, jamais l'extension. Un AVIF est une autre photo, encore refusée.
pub fn is_heif(bytes: &[u8]) -> bool {
    let whole = Bytes { data: bytes, at: 0 };
    let Some(first) = { whole }.unit().filter(|u| &u.kind == b"ftyp") else {
        return false;
    };
    let (brands, _) = first.body.data.as_chunks::<4>();
    let mut brands = brands
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != 1)
        .map(|b| b.1);
    let major = first.body.data.get(..4);
    major != Some(b"avif") && brands.any(|b| BRANDS.contains(&b))
}

struct Item {
    id: u32,
    kind: [u8; 4],
    /// Type annoncé d'un bloc de texte.
    mime: Vec<u8>,
    kind_at: usize,
    hidden: bool,
}

/// `infe`, versions 2 et 3 : numéro, type, nom.
fn items(mut b: Bytes) -> Option<Vec<Item>> {
    let (version, _) = b.version()?;
    b.number(if version == 0 { 2 } else { 4 })?;
    let entries = b.units().into_iter().filter(|u| &u.kind == b"infe");
    let entry = |u: Unit| {
        let mut b = u.body;
        let (version, flags) = b.version()?;
        let id = match version {
            2 => u32::from(b.u16()?),
            3 => b.u32()?,
            _ => return None,
        };
        b.u16()?;
        let kind_at = b.at;
        let kind = b.four()?;
        let mut words = b.data.split(|c| *c == 0);
        words.next();
        Some(Item {
            id,
            kind,
            mime: words.next().unwrap_or(&[]).to_vec(),
            kind_at,
            hidden: flags & 1 == 1,
        })
    };
    Some(entries.filter_map(entry).collect())
}

/// Contenu d'un élément, réuni depuis ses morceaux (`iloc`).
fn content(file: &[u8], mut b: Bytes, idat: &[u8], wanted: u32) -> Option<Vec<u8>> {
    let (version, _) = b.version()?;
    let sizes = b.u16()?;
    let size = |shift: u16| usize::from((sizes >> shift) & 15);
    let (offset, length, base) = (size(12), size(8), size(4));
    let index = if version == 0 { 0 } else { size(0) };
    let wide = if version < 2 { 2 } else { 4 };
    let count = b.number(wide)? as usize;
    for _ in 0..count.min(MAX_ITEMS) {
        let id = b.number(wide)? as u32;
        let method = if version == 0 { 0 } else { b.u16()? & 15 };
        b.u16()?;
        let base = b.number(base)?;
        let extents = b.u16()?;
        let mut out = Vec::new();
        for _ in 0..extents {
            b.number(index)?;
            let (from, len) = (b.number(offset)?, b.number(length)?);
            if id != wanted {
                continue;
            }
            let source = match method {
                0 => file,
                1 => idat,
                _ => return None,
            };
            let from = usize::try_from(base.checked_add(from)?).ok()?;
            let len = usize::try_from(len).ok()?;
            if out.len().checked_add(len)? > MAX_BLOCK {
                return None;
            }
            out.extend_from_slice(source.get(from..from.checked_add(len)?)?);
        }
        if id == wanted {
            return Some(out);
        }
    }
    None
}

/// Numéros des propriétés d'un élément, à partir de 1, dans l'ordre où elles s'appliquent.
fn associations(mut b: Bytes, wanted: u32) -> Option<Vec<usize>> {
    let (version, flags) = b.version()?;
    let count = b.u32()? as usize;
    for _ in 0..count.min(MAX_ITEMS) {
        let id = b.number(if version == 0 { 2 } else { 4 })? as u32;
        let n = usize::from(b.u8()?);
        let mut found = Vec::with_capacity(n);
        for _ in 0..n {
            // Le bit de tête dit seulement si la propriété est indispensable.
            found.push(if flags & 1 == 1 {
                usize::from(b.u16()? & 0x7fff)
            } else {
                usize::from(b.u8()? & 0x7f)
            });
        }
        if id == wanted {
            return Some(found);
        }
    }
    None
}

struct Link {
    kind: [u8; 4],
    from: u32,
    to: Vec<u32>,
}

/// Liens entre éléments (`iref`) : les tuiles d'une photo, sa miniature, sa transparence.
fn links(mut b: Bytes) -> Option<Vec<Link>> {
    let (version, _) = b.version()?;
    let wide = if version == 0 { 2 } else { 4 };
    let read = |unit: Unit| {
        let mut b = unit.body;
        let from = b.number(wide)? as u32;
        let to = (0..b.u16()?).map(|_| Some(b.number(wide)? as u32));
        Some(Link {
            kind: unit.kind,
            from,
            to: to.collect::<Option<_>>()?,
        })
    };
    b.units().into_iter().map(read).collect()
}

/// Sens EXIF obtenu en appliquant les rotations et les miroirs, dans l'ordre du fichier.
/// Le sens est suivi comme la place des deux axes : `[xx, xy, yx, yy]`.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Turn([i8; 4]);

impl Turn {
    const NONE: Self = Self([1, 0, 0, 1]);

    fn then(self, next: [i8; 4]) -> Self {
        let [a, b, c, d] = self.0;
        let [e, f, g, h] = next;
        Self([e * a + f * c, e * b + f * d, g * a + h * c, g * b + h * d])
    }

    /// Quart de tour dans le sens inverse des aiguilles d'une montre ; y va vers le bas.
    fn quarter(self) -> Self {
        self.then([0, 1, -1, 0])
    }

    /// `axis` 0 : haut et bas échangés ; 1 : gauche et droite.
    fn mirror(self, axis: u8) -> Self {
        self.then(if axis == 0 {
            [1, 0, 0, -1]
        } else {
            [-1, 0, 0, 1]
        })
    }

    fn exif(self) -> u32 {
        match self.0 {
            [-1, 0, 0, 1] => 2,
            [-1, 0, 0, -1] => 3,
            [1, 0, 0, -1] => 4,
            [0, 1, 1, 0] => 5,
            [0, -1, 1, 0] => 6,
            [0, -1, -1, 0] => 7,
            [0, 1, -1, 0] => 8,
            _ => 1,
        }
    }
}

/// Lit la structure, sans toucher aux pixels.
pub fn read(file: &[u8]) -> Result<Photo> {
    let whole = Bytes { data: file, at: 0 };
    let mut meta = child(&whole.units(), b"meta").ok_or(Error::Damaged)?;
    meta.version().ok_or(Error::Damaged)?;
    let meta = meta.units();
    let need = |kind| child(&meta, kind).ok_or(Error::Damaged);
    let primary = {
        let mut b = need(b"pitm")?;
        let version = b.version().ok_or(Error::Damaged)?.0;
        let id = b.number(if version == 0 { 2 } else { 4 });
        id.ok_or(Error::Damaged)? as u32
    };
    let items = items(need(b"iinf")?).ok_or(Error::Damaged)?;
    let kind = |id| items.iter().find(|i| i.id == id).map(|i| i.kind);
    let links = child(&meta, b"iref").map_or(Some(Vec::new()), links);
    let links = links.ok_or(Error::Damaged)?;
    // Une photo d'iPhone est une grille de tuiles : c'est la tuile qui dit le codec.
    let tile = match &kind(primary).ok_or(Error::Damaged)? {
        b"grid" => {
            let mut tiles = links
                .iter()
                .filter(|l| &l.kind == b"dimg" && l.from == primary);
            let first = tiles.next().and_then(|l| l.to.first());
            *first.ok_or(Error::Damaged)?
        }
        _ => primary,
    };
    if kind(tile) != Some(*b"hvc1") {
        return Err(Error::Unsupported);
    }
    let part = |id| {
        let extra = |l: &Link| [b"thmb", b"auxl"].contains(&&l.kind) && l.from == id;
        links
            .iter()
            .any(|l| extra(l) || (&l.kind == b"dimg" && l.to.contains(&id)))
    };
    let photo = |i: &Item| [b"hvc1", b"grid"].contains(&&i.kind) && !i.hidden && !part(i.id);
    let more_pages = items.iter().any(|i| i.id != primary && photo(i));

    let boxes = need(b"iprp")?.units();
    let all = child(&boxes, b"ipco").ok_or(Error::Damaged)?.units();
    let linked = |id| {
        let maps = boxes.iter().filter(|u| &u.kind == b"ipma");
        let found = maps.filter_map(|u| associations(u.body, id)).next();
        let numbers = found.unwrap_or_default().into_iter();
        numbers
            .filter_map(|n| all.get(n.checked_sub(1)?))
            .collect::<Vec<_>>()
    };
    let (ours, tiled) = (linked(primary), linked(tile));
    let first = |kind: &[u8; 4]| {
        let mut both = ours.iter().chain(&tiled);
        both.find(|u| &u.kind == kind).map(|u| u.body)
    };

    // Lue sans sa transparence, l'image montrerait ce qui doit rester caché.
    let clear = |l: &Link| {
        let mask = linked(l.from).into_iter().find(|u| &u.kind == b"auxC");
        let name = mask.and_then(|u| u.body.data.get(4..)).unwrap_or(&[]);
        name.starts_with(ALPHA) || name.starts_with(OLD_ALPHA)
    };
    let masks = links
        .iter()
        .filter(|l| &l.kind == b"auxl" && l.to.contains(&primary));
    if masks.into_iter().any(clear) {
        return Err(Error::Unsupported);
    }

    let mut b = child_of(&ours, b"ispe").ok_or(Error::Damaged)?;
    let size = b.version().and_then(|_| Some((b.u32()?, b.u32()?)));
    let (width, height) = size.ok_or(Error::Damaged)?;
    if width == 0 || height == 0 {
        return Err(Error::Damaged);
    }
    let mut turn = Turn::NONE;
    let mut neutral = Vec::new();
    for unit in &ours {
        let mut b = unit.body;
        match &unit.kind {
            b"irot" => {
                let quarters = b.u8().ok_or(Error::Damaged)? & 3;
                turn = (0..quarters).fold(turn, |t, _| t.quarter());
            }
            b"imir" => turn = turn.mirror(b.u8().ok_or(Error::Damaged)? & 1),
            // Un recadrage caché : la partie coupée ne doit pas réapparaître.
            b"clap" => return Err(Error::Unsupported),
            _ => continue,
        }
        // « Tourner de zéro » : même longueur, même droit d'exister, aucun effet.
        neutral.extend((unit.name_at..).zip(*b"irot"));
        neutral.push((unit.body.at, 0));
    }
    let bits = first(b"hvcC").and_then(|b| b.data.get(17).map(|v| 8 + (v & 7)));
    let bits = bits.or_else(|| first(b"pixi").and_then(|b| b.data.get(5).copied()));

    let colours = ours.iter().chain(&tiled).filter(|u| &u.kind == b"colr");
    let (mut icc, mut coded_colour) = (None, None);
    for unit in colours {
        let mut b = unit.body;
        match b.four() {
            Some(k) if (&k == b"prof" || &k == b"rICC") && icc.is_none() => {
                icc = Some(b.data).filter(|d| d.len() <= MAX_BLOCK);
            }
            Some(k) if &k == b"nclx" && coded_colour.is_none() => {
                coded_colour = b.u16().zip(b.u16());
            }
            _ => {}
        }
    }

    let idat = child(&meta, b"idat").map_or(&[][..], |b| b.data);
    let places = child(&meta, b"iloc");
    let block = |i: &Item| places.and_then(|b| content(file, b, idat, i.id));
    let shot = items.iter().find(|i| &i.kind == b"Exif");
    // Quatre octets disent combien en sauter avant l'en-tête TIFF.
    let exif = shot.and_then(block).and_then(|data| {
        let (skip, rest) = data.split_first_chunk::<4>()?;
        let skip = usize::try_from(u32::from_be_bytes(*skip)).ok()?;
        rest.get(skip..).map(<[u8]>::to_vec)
    });
    let xmp = items
        .iter()
        .find(|i| &i.kind == b"mime" && i.mime == b"application/rdf+xml");
    // Un sens noté dans l'EXIF ne doit pas s'ajouter au nôtre.
    if let Some(i) = shot {
        neutral.extend((i.kind_at..).zip(*b"free"));
    }
    Ok(Photo {
        width,
        height,
        orientation: turn.exif(),
        bits: bits.unwrap_or(8),
        more_pages,
        icc: icc.map(<[u8]>::to_vec),
        coded_colour,
        exif: exif.unwrap_or_default(),
        xmp: xmp.and_then(block).unwrap_or_default(),
        neutral,
    })
}

fn child_of<'a>(units: &[&Unit<'a>], kind: &[u8; 4]) -> Option<Bytes<'a>> {
    units.iter().find(|u| &u.kind == kind).map(|u| u.body)
}
