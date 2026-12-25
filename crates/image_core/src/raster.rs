//! Format interne d'échange entre processus : en-tête fixe de 64 octets, puis
//! des lignes de `f32` petit-boutistes. Chaque ligne est une tuile. Aucun codec.

use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::geometry::Rect;
use crate::{Error, Result};

const MAGIC: &[u8; 8] = b"TPRASTER";
const VERSION: u32 = 1;
const HEADER: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    /// Espace de travail (ADR-02).
    LinearSrgb,
    /// Valeurs du fichier, de 0 à 1, sans conversion : relecture d'un export.
    Encoded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub width: u32,
    pub height: u32,
    /// 3, ou 4 avec transparence non prémultipliée.
    pub channels: u32,
    pub space: Space,
}

impl Info {
    pub fn new(width: u32, height: u32, channels: u32, space: Space) -> Result<Self> {
        let info = Self {
            width,
            height,
            channels,
            space,
        };
        let sides = (1..=1_000_000).contains(&width) && (1..=1_000_000).contains(&height);
        if !sides || !(3..=4).contains(&channels) || info.pixels() > 4_000_000_000 {
            return Err(Error::Invalid("dimensions refusées"));
        }
        Ok(info)
    }

    pub fn pixels(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    /// Nombre de valeurs d'une ligne.
    pub fn row_len(self) -> usize {
        self.width as usize * self.channels as usize
    }

    pub fn file_bytes(self) -> u64 {
        HEADER as u64 + self.pixels() * u64::from(self.channels) * 4
    }
}

/// Lit des lignes. Implémenté par un fichier, et par la mémoire dans les tests.
pub trait Rows {
    fn info(&self) -> Info;
    /// Remplit `out`, dont la longueur donne le nombre de lignes, à partir de `y`.
    fn read(&mut self, y: u32, out: &mut [f32]) -> Result<()>;

    /// Remplit `out` avec le rectangle `r`, ligne après ligne.
    fn read_rect(&mut self, r: Rect, out: &mut [f32]) -> Result<()> {
        let info = self.info();
        let (row, n) = (info.row_len(), info.channels as usize);
        let wide = r.width as usize * n;
        if r.right() > info.width || out.len() != wide * r.height as usize || wide == 0 {
            return Err(Error::Invalid("partie d'image refusée"));
        }
        if wide == row {
            return self.read(r.y, out);
        }
        let mut line = vec![0.0; row];
        for (y, out) in (r.y..).zip(out.chunks_exact_mut(wide)) {
            self.read(y, &mut line)?;
            out.copy_from_slice(&line[r.x as usize * n..][..wide]);
        }
        Ok(())
    }
}

/// La même image, avec une opacité pleine : pour la comparer à une image qui en a une.
pub struct Opaque<'a>(pub &'a mut dyn Rows);

impl Rows for Opaque<'_> {
    fn info(&self) -> Info {
        Info {
            channels: 4,
            ..self.0.info()
        }
    }

    fn read(&mut self, y: u32, out: &mut [f32]) -> Result<()> {
        if self.0.info().channels == 4 {
            return self.0.read(y, out);
        }
        let mut own = vec![0.0; out.len() / 4 * 3];
        self.0.read(y, &mut own)?;
        let pairs = out.as_chunks_mut::<4>().0.iter_mut();
        for (to, &[r, g, b]) in pairs.zip(own.as_chunks::<3>().0) {
            *to = [r, g, b, 1.0];
        }
        Ok(())
    }
}

pub struct Reader {
    file: File,
    info: Info,
}

impl Reader {
    pub fn open(path: &Path) -> Result<Self> {
        Self::from_file(File::open(path)?)
    }

    pub fn from_file(mut file: File) -> Result<Self> {
        let mut header = [0u8; HEADER];
        file.read_exact(&mut header)?;
        let word = |i: usize| {
            let at = 8 + i * 4;
            u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
        };
        if &header[..8] != MAGIC || word(0) != VERSION {
            return Err(Error::Invalid("ce n'est pas une image de travail"));
        }
        let space = match word(4) {
            1 => Space::LinearSrgb,
            2 => Space::Encoded,
            _ => return Err(Error::Invalid("espace couleur inconnu")),
        };
        let info = Info::new(word(1), word(2), word(3), space)?;
        if file.metadata()?.len() != info.file_bytes() {
            return Err(Error::Invalid("image de travail incomplète"));
        }
        Ok(Self { file, info })
    }

    /// Empreinte de tout le fichier.
    pub fn sha256(&mut self) -> Result<String> {
        self.file.seek(SeekFrom::Start(0))?;
        let mut hash = Sha256::new();
        let mut buffer = vec![0u8; 1 << 20];
        loop {
            match self.file.read(&mut buffer)? {
                0 => return Ok(hex(&hash.finalize())),
                n => hash.update(&buffer[..n]),
            }
        }
    }
}

impl Rows for Reader {
    fn info(&self) -> Info {
        self.info
    }

    fn read(&mut self, y: u32, out: &mut [f32]) -> Result<()> {
        let row = self.info.row_len();
        let rows = out.len() / row;
        if !out.len().is_multiple_of(row)
            || u64::from(y) + rows as u64 > u64::from(self.info.height)
        {
            return Err(Error::Invalid("lignes hors de l'image"));
        }
        let at = HEADER as u64 + u64::from(y) * row as u64 * 4;
        self.file.seek(SeekFrom::Start(at))?;
        self.file.read_exact(bytemuck::cast_slice_mut(out))?;
        Ok(())
    }

    fn read_rect(&mut self, r: Rect, out: &mut [f32]) -> Result<()> {
        let (row, n) = (self.info.row_len(), self.info.channels as usize);
        let wide = r.width as usize * n;
        let inside = r.right() <= self.info.width && r.bottom() <= self.info.height;
        if !inside || wide == 0 || out.len() != wide * r.height as usize {
            return Err(Error::Invalid("partie d'image refusée"));
        }
        if wide == row {
            return self.read(r.y, out);
        }
        for (y, out) in (r.y..).zip(out.chunks_exact_mut(wide)) {
            let at = HEADER as u64 + (y as u64 * row as u64 + r.x as u64 * n as u64) * 4;
            self.file.seek(SeekFrom::Start(at))?;
            self.file.read_exact(bytemuck::cast_slice_mut(out))?;
        }
        Ok(())
    }
}

/// Écrit une image de travail et calcule son empreinte au passage.
pub struct Writer {
    file: File,
    hash: Sha256,
    info: Info,
    samples: u64,
}

impl Writer {
    /// Refuse d'écrire sur un fichier existant.
    pub fn create(path: &Path, info: Info) -> Result<Self> {
        let mut file = File::options().write(true).create_new(true).open(path)?;
        let mut header = [0u8; HEADER];
        header[..8].copy_from_slice(MAGIC);
        let space = match info.space {
            Space::LinearSrgb => 1,
            Space::Encoded => 2,
        };
        for (i, v) in [VERSION, info.width, info.height, info.channels, space]
            .into_iter()
            .enumerate()
        {
            header[8 + i * 4..12 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        file.write_all(&header)?;
        let mut hash = Sha256::new();
        hash.update(header);
        Ok(Self {
            file,
            hash,
            info,
            samples: 0,
        })
    }

    pub fn write(&mut self, rows: &[f32]) -> Result<()> {
        let bytes: &[u8] = bytemuck::cast_slice(rows);
        self.file.write_all(bytes)?;
        self.hash.update(bytes);
        self.samples += rows.len() as u64;
        Ok(())
    }

    /// Rend l'empreinte du fichier terminé.
    pub fn finish(self) -> Result<String> {
        if self.samples != self.info.pixels() * u64::from(self.info.channels) {
            return Err(Error::Invalid("image de travail incomplète"));
        }
        Ok(hex(&self.hash.finalize()))
    }
}

pub fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Image en mémoire.
pub struct Memory {
    pub info: Info,
    pub samples: Vec<f32>,
}

impl Rows for Memory {
    fn info(&self) -> Info {
        self.info
    }

    fn read(&mut self, y: u32, out: &mut [f32]) -> Result<()> {
        let at = y as usize * self.info.row_len();
        let from = self.samples.get(at..at + out.len());
        out.copy_from_slice(from.ok_or(Error::Invalid("lignes hors de l'image"))?);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_hash_and_refusals() {
        let dir = std::env::temp_dir().join(format!("tp-raster-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.tpr");
        let _ = std::fs::remove_file(&path);
        let info = Info::new(3, 2, 3, Space::LinearSrgb).unwrap();
        let samples: Vec<f32> = (0..18).map(|i| i as f32 / 7.0 - 0.5).collect();
        let mut w = Writer::create(&path, info).unwrap();
        w.write(&samples).unwrap();
        let sha = w.finish().unwrap();
        assert!(Writer::create(&path, info).is_err(), "jamais réécrit");

        let mut r = Reader::open(&path).unwrap();
        let mut back = vec![0.0; 9];
        r.read(1, &mut back).unwrap();
        assert_eq!(back, samples[9..]);
        assert_eq!(r.sha256().unwrap(), sha);
        assert!(r.read(2, &mut back).is_err());

        let mut bytes = std::fs::read(&path).unwrap();
        bytes.pop();
        std::fs::write(&path, &bytes).unwrap();
        assert!(Reader::open(&path).is_err(), "fichier coupé");
        bytes[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        std::fs::write(&path, &bytes).unwrap();
        assert!(Reader::open(&path).is_err(), "largeur folle");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
