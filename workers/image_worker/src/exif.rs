//! Informations de prise de vue : lecture prudente, puis réécriture complète.
//!
//! On ne recopie jamais le bloc d'origine : il peut contenir une vignette de la
//! photo non traitée, des données de fabricant ou une position GPS. Seuls les
//! champs connus ci-dessous passent dans un export.

use tp_protocol::common::MetadataPolicy;

const ORIENTATION: u16 = 0x0112;
const EXIF_IFD: u16 = 0x8769;
const GPS_IFD: u16 = 0x8825;
/// TIFF ordinaire, puis Panasonic et Olympus.
const MAGIC: [u16; 4] = [42, 0x55, 0x4f52, 0x5352];
const MAX_ENTRIES: usize = 512;
const MAX_VALUE: usize = 64 * 1024;

/// Description, marque, modèle, date, auteur, droits.
const MAIN: &[u16] = &[0x010e, 0x010f, 0x0110, 0x0132, 0x013b, 0x8298];
/// Exposition, dates, optique.
const DETAIL: &[u16] = &[
    0x829a, 0x829d, 0x8822, 0x8827, 0x8830, 0x8831, 0x8832, 0x9000, 0x9003, 0x9004, 0x9010, 0x9011,
    0x9012, 0x9201, 0x9202, 0x9203, 0x9204, 0x9205, 0x9206, 0x9207, 0x9208, 0x9209, 0x920a, 0x9290,
    0x9291, 0x9292, 0xa217, 0xa402, 0xa403, 0xa404, 0xa405, 0xa406, 0xa432, 0xa433, 0xa434,
];
/// Propriétaire et numéros de série : seulement si tout est demandé.
const PERSONAL: &[u16] = &[0xa430, 0xa431, 0xa435];

/// Champ d'un répertoire TIFF.
#[derive(Clone)]
pub struct Field {
    tag: u16,
    kind: u16,
    /// Valeurs petit-boutistes.
    data: Vec<u8>,
}

impl Field {
    pub fn shorts(tag: u16, values: &[u16]) -> Self {
        let data = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        Self { tag, kind: 3, data }
    }

    pub fn longs(tag: u16, values: &[u32]) -> Self {
        let data = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        Self { tag, kind: 4, data }
    }

    pub fn ratio(tag: u16, over: u32, under: u32) -> Self {
        let data = [over.to_le_bytes(), under.to_le_bytes()].concat();
        Self { tag, kind: 5, data }
    }

    pub fn bytes(tag: u16, data: Vec<u8>) -> Self {
        Self { tag, kind: 7, data }
    }

    /// Suite d'octets, comme l'attend le champ XMP.
    pub fn octets(tag: u16, data: Vec<u8>) -> Self {
        Self { tag, kind: 1, data }
    }
}

/// Octets d'un champ du premier répertoire, tels quels. `None` s'il manque, s'il dépasse `max`
/// ou si le fichier n'est pas un TIFF ordinaire.
pub fn block(bytes: &[u8], tag: u16, max: usize) -> Option<&[u8]> {
    let big = bytes.starts_with(b"MM");
    let blob = Blob { bytes, big };
    if !(big || bytes.starts_with(b"II")) || !MAGIC.contains(&blob.u16(2)?) {
        return None;
    }
    let start = blob.u32(4)? as usize;
    let count = usize::from(blob.u16(start)?).min(MAX_ENTRIES);
    let at = (0..count)
        .map(|i| start + 2 + i * 12)
        .find(|at| blob.u16(*at) == Some(tag))?;
    let (size, _) = unit(blob.u16(at + 2)?)?;
    let len = (blob.u32(at + 4)? as usize).checked_mul(size)?;
    let from = blob.u32(at + 8)? as usize;
    // Quatre octets ou moins tiendraient dans l'entrée : aucun texte utile n'est si court.
    if len <= 4 || len > max {
        return None;
    }
    bytes.get(from..from.checked_add(len)?)
}

/// Informations de prise de vue gardées dans un export.
#[derive(Clone, Default)]
pub struct Shot {
    pub main: Vec<Field>,
    pub detail: Vec<Field>,
    pub gps: Vec<Field>,
}

impl Shot {
    /// Bloc neuf, sans l'en-tête `Exif`.
    pub fn block(self) -> Vec<u8> {
        let mut out = b"II*\0\x08\0\0\0".to_vec();
        out.extend(directories(self.main, self.detail, self.gps, 8));
        out
    }
}

/// Répertoires qui commencent à la position `at` du fichier.
pub fn directories(
    mut main: Vec<Field>,
    detail: Vec<Field>,
    gps: Vec<Field>,
    at: usize,
) -> Vec<u8> {
    let children: Vec<_> = [(EXIF_IFD, detail), (GPS_IFD, gps)]
        .into_iter()
        .filter(|(_, e)| !e.is_empty())
        .collect();
    for (tag, _) in &children {
        main.push(Field::longs(*tag, &[0]));
    }
    // Les positions des sous-dossiers dépendent de la taille du premier.
    let mut next = at + size(&main);
    for (tag, fields) in &children {
        if let Some(f) = main.iter_mut().find(|f| f.tag == *tag) {
            f.data = (next as u32).to_le_bytes().to_vec();
        }
        next += size(fields);
    }
    let mut out = Vec::new();
    write(&mut out, at, main);
    for (_, fields) in children {
        write(&mut out, at, fields);
    }
    out
}

#[derive(Default)]
pub struct Exif {
    main: Vec<Field>,
    detail: Vec<Field>,
    gps: Vec<Field>,
}

fn unit(kind: u16) -> Option<(usize, usize)> {
    // (octets par valeur, octets à retourner ensemble)
    Some(match kind {
        1 | 2 | 6 | 7 => (1, 1),
        3 | 8 => (2, 2),
        4 | 9 | 11 => (4, 4),
        5 | 10 => (8, 4),
        12 => (8, 8),
        _ => return None,
    })
}

struct Blob<'a> {
    bytes: &'a [u8],
    big: bool,
}

impl Blob<'_> {
    fn u16(&self, at: usize) -> Option<u16> {
        let b: [u8; 2] = self.bytes.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.big {
            u16::from_be_bytes(b)
        } else {
            u16::from_le_bytes(b)
        })
    }

    fn u32(&self, at: usize) -> Option<u32> {
        let b: [u8; 4] = self.bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if self.big {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        })
    }

    /// Une entrée illisible est ignorée, les autres restent.
    fn directory(&self, at: usize) -> Vec<Field> {
        let count = self.u16(at).map_or(0, usize::from).min(MAX_ENTRIES);
        (0..count)
            .filter_map(|i| self.entry(at + 2 + i * 12))
            .collect()
    }

    fn entry(&self, at: usize) -> Option<Field> {
        let (tag, kind) = (self.u16(at)?, self.u16(at + 2)?);
        let (size, swap) = unit(kind)?;
        let len = (self.u32(at + 4)? as usize).checked_mul(size)?;
        if len == 0 || len > MAX_VALUE {
            return None;
        }
        let from = if len <= 4 {
            at + 8
        } else {
            self.u32(at + 8)? as usize
        };
        let mut data = self.bytes.get(from..from.checked_add(len)?)?.to_vec();
        if self.big {
            data.chunks_exact_mut(swap).for_each(<[u8]>::reverse);
        }
        Some(Field { tag, kind, data })
    }
}

impl Exif {
    /// Ne refuse rien : un bloc illisible donne des informations vides.
    pub fn parse(bytes: &[u8]) -> Self {
        let bytes = bytes.strip_prefix(b"Exif\0\0").unwrap_or(bytes);
        let blob = Blob {
            bytes,
            big: bytes.starts_with(b"MM"),
        };
        if !(blob.big || bytes.starts_with(b"II"))
            || !blob.u16(2).is_some_and(|m| MAGIC.contains(&m))
        {
            return Self::default();
        }
        let main = blob
            .u32(4)
            .map_or_else(Vec::new, |at| blob.directory(at as usize));
        let child = |tag| {
            let at = number(&main, tag).unwrap_or(0) as usize;
            if at == 0 {
                Vec::new()
            } else {
                blob.directory(at)
            }
        };
        Self {
            detail: child(EXIF_IFD),
            gps: child(GPS_IFD),
            main,
        }
    }

    /// De 1 à 8 ; toute autre valeur vaut 1.
    pub fn orientation(&self) -> u32 {
        let v = number(&self.main, ORIENTATION).unwrap_or(1);
        if (1..=8).contains(&v) { v } else { 1 }
    }

    pub fn has_gps(&self) -> bool {
        !self.gps.is_empty()
    }

    /// « Canon EOS R6 » : la marque n'est pas répétée si le modèle la contient déjà.
    pub fn camera(&self) -> Option<String> {
        let (make, model) = (words(&self.main, 0x010f), words(&self.main, 0x0110));
        match (make, model) {
            (Some(make), Some(model)) => {
                let brand = make.split(' ').next().unwrap_or(&make).to_lowercase();
                let known = model.to_lowercase().starts_with(&brand);
                Some(if known {
                    model
                } else {
                    format!("{make} {model}")
                })
            }
            (make, model) => model.or(make),
        }
    }

    /// Heure de l'appareil au moment du déclenchement, sans fuseau.
    pub fn taken_at(&self) -> Option<String> {
        let date = words(&self.detail, 0x9003).or_else(|| words(&self.detail, 0x9004))?;
        let number = |r: std::ops::Range<usize>| {
            let digits = date.get(r)?;
            let all = digits.bytes().all(|b| b.is_ascii_digit());
            if all {
                digits.parse::<u32>().ok()
            } else {
                None
            }
        };
        let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
        let (h, m, s) = (number(11..13)?, number(14..16)?, number(17..19)?);
        let valid = (1826..=9999).contains(&year)
            && (1..=12).contains(&month)
            && (1..=31).contains(&day)
            && h < 24
            && m < 60
            && s < 60;
        valid.then(|| format!("{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}"))
    }

    /// Marque un RAW : description d'appareil, mosaïque du capteur, ou image réduite
    /// suivie des vraies données.
    pub fn is_raw(&self) -> bool {
        let photometric = number(&self.main, 0x0106).unwrap_or(0);
        let reduced = number(&self.main, 0x00fe).is_some_and(|v| v & 1 == 1);
        let has = |tag| self.main.iter().any(|f| f.tag == tag);
        has(0xc612) || matches!(photometric, 32_803 | 34_892) || (reduced && has(0x014a))
    }

    /// Informations d'un RAW. Selon la marque, elles sont au début du fichier, dans la
    /// photo d'aperçu, ou dans des boîtes nommées.
    pub fn of_raw(bytes: &[u8]) -> Self {
        let find = |from: usize, name: &[u8]| {
            let part = bytes.get(from..bytes.len().min(from + (4 << 20)))?;
            let at = part.windows(name.len()).position(|w| w == name)?;
            Some(from + at + name.len())
        };
        if bytes.starts_with(b"FUJIFILM") {
            let at = find(0, b"Exif\0\0");
            return at.map_or_else(Self::default, |at| Self::parse(&bytes[at..]));
        }
        if bytes.get(4..12) == Some(b"ftypcrx ") {
            let block =
                |name| find(0, name).map_or_else(Self::default, |a| Self::parse(&bytes[a..]));
            return Self {
                main: block(b"CMT1").main,
                detail: block(b"CMT2").main,
                gps: block(b"CMT4").main,
            };
        }
        Self::parse(bytes)
    }

    /// Nom d'appareil connu du lecteur RAW, si le fichier ne le donne pas lisiblement.
    pub fn with_camera(mut self, (make, model): (String, String)) -> Self {
        for (tag, name) in [(0x010f, make), (0x0110, model)] {
            if words(&self.main, tag).is_none() && !name.is_empty() {
                self.main.retain(|f| f.tag != tag);
                let mut data = name.into_bytes();
                data.push(0);
                self.main.push(Field { tag, kind: 2, data });
            }
        }
        self
    }

    /// Auteur et droits.
    pub fn signed(&self) -> (Option<String>, Option<String>) {
        (words(&self.main, 0x013b), words(&self.main, 0x8298))
    }

    /// Champs permis par la règle choisie. `None` s'il n'y a rien à garder.
    pub fn kept(&self, policy: MetadataPolicy) -> Option<Shot> {
        if policy == MetadataPolicy::None {
            return None;
        }
        let all = policy == MetadataPolicy::All;
        let pick = |from: &[Field], tags: &[u16]| -> Vec<Field> {
            from.iter()
                .filter(|e| tags.contains(&e.tag))
                .cloned()
                .collect()
        };
        let mut shot = Shot {
            main: pick(&self.main, MAIN),
            detail: pick(&self.detail, DETAIL),
            gps: Vec::new(),
        };
        if all {
            shot.detail.extend(pick(&self.detail, PERSONAL));
            shot.gps.clone_from(&self.gps);
        }
        let empty = shot.main.is_empty() && shot.detail.is_empty() && shot.gps.is_empty();
        (!empty).then_some(shot)
    }
}

/// Texte affichable d'un champ, ou `None` s'il est vide.
fn words(entries: &[Field], tag: u16) -> Option<String> {
    let e = entries.iter().find(|e| e.tag == tag && e.kind == 2)?;
    let text = String::from_utf8_lossy(&e.data);
    let text: String = text
        .split('\0')
        .next()?
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    let text: String = text.trim().chars().take(100).collect();
    (!text.is_empty()).then_some(text)
}

fn number(entries: &[Field], tag: u16) -> Option<u32> {
    let e = entries.iter().find(|e| e.tag == tag)?;
    match e.kind {
        3 => Some(u32::from(u16::from_le_bytes(
            e.data.get(..2)?.try_into().ok()?,
        ))),
        4 => Some(u32::from_le_bytes(e.data.get(..4)?.try_into().ok()?)),
        _ => None,
    }
}

fn size(fields: &[Field]) -> usize {
    let outside = |f: &Field| {
        if f.data.len() > 4 {
            f.data.len().next_multiple_of(2)
        } else {
            0
        }
    };
    6 + fields.iter().map(|f| 12 + outside(f)).sum::<usize>()
}

/// Ajoute un répertoire à `out`, qui commence lui-même à la position `base` du fichier.
fn write(out: &mut Vec<u8>, base: usize, mut fields: Vec<Field>) {
    fields.sort_by_key(|f| f.tag);
    let mut at = base + out.len() + 6 + fields.len() * 12;
    let mut values = Vec::new();
    out.extend((fields.len() as u16).to_le_bytes());
    for Field {
        tag,
        kind,
        mut data,
    } in fields
    {
        let count = data.len() / unit(kind).map_or(1, |u| u.0);
        out.extend(tag.to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend((count as u32).to_le_bytes());
        if data.len() <= 4 {
            data.resize(4, 0);
            out.extend(data);
        } else {
            out.extend((at as u32).to_le_bytes());
            data.resize(data.len().next_multiple_of(2), 0);
            at += data.len();
            values.extend(data);
        }
    }
    out.extend(0u32.to_le_bytes());
    out.extend(values);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bloc gros-boutiste avec marque, orientation, exposition, série et GPS.
    fn sample() -> Vec<u8> {
        let mut b = b"Exif\0\0MM\0*\0\0\0\x08".to_vec();
        let entry = |b: &mut Vec<u8>, tag: u16, kind: u16, n: u32, v: [u8; 4]| {
            b.extend(tag.to_be_bytes());
            b.extend(kind.to_be_bytes());
            b.extend(n.to_be_bytes());
            b.extend(v);
        };
        b.extend([0, 4]);
        entry(&mut b, 0x010f, 2, 4, *b"Zed\0");
        entry(&mut b, ORIENTATION, 3, 1, [0, 6, 0, 0]);
        entry(&mut b, EXIF_IFD, 4, 1, 62u32.to_be_bytes());
        entry(&mut b, GPS_IFD, 4, 1, 100u32.to_be_bytes());
        b.extend([0; 4]);
        b.extend([0, 2]); // à 62
        entry(&mut b, 0x829a, 5, 1, 92u32.to_be_bytes());
        entry(&mut b, 0xa431, 2, 4, *b"S42\0");
        b.extend([0; 4]);
        b.extend([0, 0, 0, 1, 0, 0, 0, 250]); // à 92
        b.extend([0, 1]); // à 100
        entry(&mut b, 1, 2, 2, *b"N\0\0\0");
        b.extend([0; 4]);
        b
    }

    #[test]
    fn keeps_the_shot_and_drops_the_place_and_the_owner() {
        let read = Exif::parse(&sample());
        assert_eq!(read.orientation(), 6);
        assert!(read.has_gps());
        let out = read.kept(MetadataPolicy::WithoutGps).unwrap().block();
        let back = Exif::parse(&out);
        assert_eq!(back.main[0].data, b"Zed\0");
        assert_eq!(back.detail[0].data, [1, 0, 0, 0, 250, 0, 0, 0]);
        assert_eq!((back.orientation(), back.has_gps()), (1, false));
        assert!(!out.windows(3).any(|w| w == b"S42"));

        let back = Exif::parse(&read.kept(MetadataPolicy::All).unwrap().block());
        assert!(back.has_gps() && back.detail.iter().any(|e| e.tag == 0xa431));
        assert!(read.kept(MetadataPolicy::None).is_none());
    }

    #[test]
    fn camera_and_date() {
        let text = |tag, v: &str| Field {
            tag,
            kind: 2,
            data: v.as_bytes().to_vec(),
        };
        let shot = |make: &str, model: &str, date: &str| {
            let e = Exif {
                main: vec![text(0x010f, make), text(0x0110, model)],
                detail: vec![text(0x9003, date)],
                gps: Vec::new(),
            };
            (e.camera(), e.taken_at())
        };
        let (camera, date) = shot("Canon\0", "Canon EOS R6\0", "2026:07:14 18:32:05\0");
        assert_eq!(camera.as_deref(), Some("Canon EOS R6"));
        assert_eq!(date.as_deref(), Some("2026-07-14T18:32:05"));
        let (camera, date) = shot("NIKON CORPORATION", "NIKON Z 6", "0000:00:00 00:00:00");
        assert_eq!((camera.as_deref(), date), (Some("NIKON Z 6"), None));
        let (camera, date) = shot("Zed", "A\u{7}1  ", "2026:07:14");
        assert_eq!((camera.as_deref(), date), (Some("Zed A1"), None));
        assert_eq!(shot("", " ", "é026:07:14 18:32:05"), (None, None));
    }

    #[test]
    fn any_damage_is_survived() {
        let good = sample();
        for cut in 0..good.len() {
            let read = Exif::parse(&good[..cut]);
            let _ = (read.camera(), read.taken_at());
        }
        for at in 0..good.len() {
            for v in [0, 1, 0x7f, 0xff] {
                let mut bad = good.clone();
                bad[at] = v;
                let _ = Exif::parse(&bad).kept(MetadataPolicy::All).map(Shot::block);
                let _ = Exif::of_raw(&bad);
            }
        }
    }
}
