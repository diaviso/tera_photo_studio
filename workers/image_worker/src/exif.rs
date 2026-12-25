//! Informations de prise de vue : lecture prudente, puis réécriture complète.
//!
//! On ne recopie jamais le bloc d'origine : il peut contenir une vignette de la
//! photo non traitée, des données de fabricant ou une position GPS. Seuls les
//! champs connus ci-dessous passent dans un export.

use tp_protocol::common::MetadataPolicy;

const ORIENTATION: u16 = 0x0112;
const EXIF_IFD: u16 = 0x8769;
const GPS_IFD: u16 = 0x8825;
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

struct Entry {
    tag: u16,
    kind: u16,
    /// Valeurs petit-boutistes.
    data: Vec<u8>,
}

#[derive(Default)]
pub struct Exif {
    main: Vec<Entry>,
    detail: Vec<Entry>,
    gps: Vec<Entry>,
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
    fn directory(&self, at: usize) -> Vec<Entry> {
        let count = self.u16(at).map_or(0, usize::from).min(MAX_ENTRIES);
        (0..count)
            .filter_map(|i| self.entry(at + 2 + i * 12))
            .collect()
    }

    fn entry(&self, at: usize) -> Option<Entry> {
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
        Some(Entry { tag, kind, data })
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
        if !(blob.big || bytes.starts_with(b"II")) || blob.u16(2) != Some(42) {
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

    /// Bloc neuf, sans l'en-tête `Exif`. `None` s'il n'y a rien à garder.
    pub fn rewrite(&self, policy: MetadataPolicy) -> Option<Vec<u8>> {
        if policy == MetadataPolicy::None {
            return None;
        }
        let all = policy == MetadataPolicy::All;
        let pick = |from: &[Entry], tags: &[u16]| -> Vec<(u16, u16, Vec<u8>)> {
            let kept = from.iter().filter(|e| tags.contains(&e.tag));
            kept.map(|e| (e.tag, e.kind, e.data.clone())).collect()
        };
        let mut main = pick(&self.main, MAIN);
        let mut detail = pick(&self.detail, DETAIL);
        if all {
            detail.extend(pick(&self.detail, PERSONAL));
        }
        let gps: Vec<_> = if all { &self.gps[..] } else { &[] }
            .iter()
            .map(|e| (e.tag, e.kind, e.data.clone()))
            .collect();
        if main.is_empty() && detail.is_empty() && gps.is_empty() {
            return None;
        }
        let mut out = b"II*\0\x08\0\0\0".to_vec();
        // Les positions des sous-dossiers dépendent de la taille du premier.
        let children: Vec<_> = [(EXIF_IFD, detail), (GPS_IFD, gps)]
            .into_iter()
            .filter(|(_, e)| !e.is_empty())
            .collect();
        for (tag, _) in &children {
            main.push((*tag, 4, vec![0; 4]));
        }
        let mut at = 8 + size(&main);
        for (tag, entries) in &children {
            if let Some(e) = main.iter_mut().find(|e| e.0 == *tag) {
                e.2 = (at as u32).to_le_bytes().to_vec();
            }
            at += size(entries);
        }
        write(&mut out, main);
        for (_, entries) in children {
            write(&mut out, entries);
        }
        Some(out)
    }
}

/// Texte affichable d'un champ, ou `None` s'il est vide.
fn words(entries: &[Entry], tag: u16) -> Option<String> {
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

fn number(entries: &[Entry], tag: u16) -> Option<u32> {
    let e = entries.iter().find(|e| e.tag == tag)?;
    match e.kind {
        3 => Some(u32::from(u16::from_le_bytes(
            e.data.get(..2)?.try_into().ok()?,
        ))),
        4 => Some(u32::from_le_bytes(e.data.get(..4)?.try_into().ok()?)),
        _ => None,
    }
}

fn size(entries: &[(u16, u16, Vec<u8>)]) -> usize {
    let outside = |d: &Vec<u8>| {
        if d.len() > 4 {
            d.len().next_multiple_of(2)
        } else {
            0
        }
    };
    6 + entries.iter().map(|e| 12 + outside(&e.2)).sum::<usize>()
}

fn write(out: &mut Vec<u8>, mut entries: Vec<(u16, u16, Vec<u8>)>) {
    entries.sort_by_key(|e| e.0);
    let mut at = out.len() + 6 + entries.len() * 12;
    let mut values = Vec::new();
    out.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, mut data) in entries {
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
    out.extend([0; 4]);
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
        let out = read.rewrite(MetadataPolicy::WithoutGps).unwrap();
        let back = Exif::parse(&out);
        assert_eq!(back.main[0].data, b"Zed\0");
        assert_eq!(back.detail[0].data, [1, 0, 0, 0, 250, 0, 0, 0]);
        assert_eq!((back.orientation(), back.has_gps()), (1, false));
        assert!(!out.windows(3).any(|w| w == b"S42"));

        let back = Exif::parse(&read.rewrite(MetadataPolicy::All).unwrap());
        assert!(back.has_gps() && back.detail.iter().any(|e| e.tag == 0xa431));
        assert!(read.rewrite(MetadataPolicy::None).is_none());
    }

    #[test]
    fn camera_and_date() {
        let text = |tag, v: &str| Entry {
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
                let _ = Exif::parse(&bad).rewrite(MetadataPolicy::All);
            }
        }
    }
}
