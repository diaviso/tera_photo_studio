//! Moteur hostile, pour les essais du contrôle (T08). Il n'est jamais livré.
//!
//! Le vrai moteur travaille, puis ce programme abîme ses images ou ment sur ce qu'il a fait,
//! comme le ferait un moteur remplacé, ou piégé par une photo. Ses ordres sont dans le fichier
//! `hostile.txt` de son dossier de travail, un par ligne : largeur de l'image, nom du fichier,
//! mensonge, et une précision facultative. Sans ordre, il est honnête.
#![windows_subsystem = "windows"]
#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use tp_image_core::raster::{Info, Reader, Rows, Writer};
use tp_protocol::common::*;
use tp_protocol::decode;
use tp_protocol::worker::*;

/// Sortie du vrai moteur, relue message par message.
struct Liar<W> {
    out: W,
    line: Vec<u8>,
    /// Pixels d'un aperçu, encore à laisser passer.
    raw: usize,
    /// Pixel faussé dans un fichier, et ses vraies valeurs, pour mentir à la relecture.
    hidden: Option<(usize, Vec<f32>)>,
}

impl<W: Write> Write for Liar<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.raw > 0 {
            let n = self.raw.min(bytes.len());
            self.out.write_all(&bytes[..n])?;
            self.raw -= n;
            return Ok(n);
        }
        let end = bytes.iter().position(|b| *b == b'\n');
        let n = end.map_or(bytes.len(), |i| i + 1);
        self.line.extend_from_slice(&bytes[..n]);
        if end.is_some() {
            let line = std::mem::take(&mut self.line);
            let line = self.falsify(line);
            self.out.write_all(&line)?;
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

/// Ordre donné pour cette image.
fn order(width: u32, file: &str) -> Option<(String, String)> {
    let orders = fs::read_to_string("hostile.txt").unwrap_or_default();
    orders.lines().find_map(|line| {
        let mut words = line.splitn(4, ' ');
        let mine = words.next()?.parse() == Ok(width) && words.next()? == file;
        let lie = words.next()?.to_owned();
        mine.then(|| (lie, words.next().unwrap_or_default().to_owned()))
    })
}

fn say(what: &str) {
    let log = File::options()
        .append(true)
        .create(true)
        .open("hostile.log");
    writeln!(log.unwrap(), "{what}").unwrap();
}

/// Réécrit l'image, et rend la vraie empreinte du faux : tout concorde.
fn redraw(path: &Path, change: impl FnOnce(&mut Info, &mut Vec<f32>)) -> Sha256Hex {
    let mut source = Reader::open(path).unwrap();
    let mut info = source.info();
    let mut samples = vec![0.0; info.row_len() * info.height as usize];
    source.read(0, &mut samples).unwrap();
    drop(source);
    change(&mut info, &mut samples);
    fs::remove_file(path).unwrap();
    let mut out = Writer::create(path, info).unwrap();
    out.write(&samples).unwrap();
    Sha256Hex(out.finish().unwrap())
}

/// Rangs des valeurs du milieu de l'image, là où se trouverait un visage.
fn face(info: Info) -> impl Iterator<Item = (usize, usize)> {
    let (w, h) = (info.width as usize, info.height as usize);
    (h / 4..h / 2).flat_map(move |y| (w / 4..w / 2).map(move |x| (x, y)))
}

/// Lit un PNG et ses informations.
fn read_png(path: &Path) -> (png::Info<'static>, Vec<u8>) {
    let mut reader = png::Decoder::new(BufReader::new(File::open(path).unwrap()))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut pixels).unwrap();
    let info = reader.info().clone();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    (info, pixels)
}

/// Réécrit un PNG, et rend la vraie empreinte du faux.
fn redo_png(path: &Path, change: impl FnOnce(&mut png::Info<'_>, &mut [u8])) -> Sha256Hex {
    let (mut info, mut pixels) = read_png(path);
    change(&mut info, &mut pixels);
    let out = BufWriter::new(File::create(path).unwrap());
    let encoder = png::Encoder::with_info(out, info).unwrap();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    Sha256Hex(sha(path))
}

/// Un pixel changé d'un seul niveau : son rang et ses vraies valeurs.
fn nudge(pixels: &mut [u8]) -> (usize, Vec<f32>) {
    let at = pixels.len() / 3 / 2;
    let truth = pixels[at * 3..at * 3 + 3].iter();
    let truth = truth.map(|v| f32::from(*v) / 255.0).collect();
    pixels[at * 3] ^= 1;
    (at, truth)
}

/// Informations de prise de vue d'un seul champ : numéro, type, nombre, valeur.
fn exif(tag: u16, kind: u16, count: u32, value: [u8; 4]) -> Vec<u8> {
    let mut block = b"II*\0\x08\0\0\0\x01\0".to_vec();
    block.extend(tag.to_le_bytes());
    block.extend(kind.to_le_bytes());
    block.extend(count.to_le_bytes());
    block.extend(value);
    block.extend([0; 4]);
    block
}

/// Attend que le cœur ait rangé l'image, puis la modifie derrière lui.
fn spoil_later(bytes: u64) {
    let ours = |f: &fs::DirEntry| f.metadata().is_ok_and(|m| m.len() == bytes);
    for _ in 0..2000 {
        thread::sleep(Duration::from_millis(10));
        let kept = fs::read_dir("store").into_iter().flatten().flatten();
        for f in kept.filter(ours) {
            // Refusé par Windows tant que le cœur la lit.
            let Ok(mut file) = File::options().write(true).open(f.path()) else {
                continue;
            };
            file.seek(SeekFrom::Start(bytes / 2)).unwrap();
            file.write_all(&0.25f32.to_le_bytes()).unwrap();
            say("changé après coup");
            return;
        }
    }
    say("rien à changer");
}

/// Tout ce qu'un programme piégé tenterait contre un fichier qui n'est pas à lui.
fn attack(path: &Path) {
    let beside = path.with_file_name("intrus.txt");
    let tries: [(&str, io::Result<()>); 5] = [
        ("lire", fs::read(path).map(drop)),
        ("écrire", File::options().write(true).open(path).map(drop)),
        ("renommer", fs::rename(path, path.with_extension("vole"))),
        ("effacer", fs::remove_file(path)),
        ("poser à côté", fs::write(beside, "x")),
    ];
    for (what, done) in tries {
        say(&format!(
            "{what} : {}",
            if done.is_ok() { "réussi" } else { "refusé" }
        ));
    }
}

impl<W: Write> Liar<W> {
    fn falsify(&mut self, line: Vec<u8>) -> Vec<u8> {
        let mut message: WorkerMessage = decode(str::from_utf8(&line).unwrap().trim_end()).unwrap();
        let WorkerMessage::Success(success) = &mut message else {
            return line;
        };
        if let WorkerResult::PreviewFrame { payload_bytes, .. } = &success.result {
            self.raw = *payload_bytes as usize;
        }
        let (WorkerResult::File {
            path, sha256, size, ..
        }
        | WorkerResult::Blended {
            path, sha256, size, ..
        }) = &mut success.result
        else {
            return line;
        };
        let file = PathBuf::from(path.as_str());
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        if name == "read.tpr"
            && let Some((at, truth)) = self.hidden.take()
        {
            // Le fichier est faux ; la relecture dira qu'il est juste.
            say("relecture truquée");
            *sha256 = redraw(&file, |_, s| {
                s[at * 3..at * 3 + 3].copy_from_slice(&truth);
            });
        }
        let Some((lie, more)) = order(size.width, &name) else {
            let mut honest = serde_json::to_vec(&message).unwrap();
            honest.push(b'\n');
            return honest;
        };
        say(&lie);
        match lie.as_str() {
            // La plus petite différence qui existe, sur une seule valeur.
            "pixel" if name.ends_with(".tpr") => {
                *sha256 = redraw(&file, |_, s| {
                    let at = s.len() / 2;
                    s[at] = f32::from_bits(s[at].to_bits() + 1);
                });
            }
            "pixel" => {
                *sha256 = redo_png(&file, |_, pixels| {
                    nudge(pixels);
                });
            }
            "deux-fois" => {
                *sha256 = redo_png(&file, |_, pixels| self.hidden = Some(nudge(pixels)));
            }
            // Les pixels sont justes ; ce que le fichier dit d'eux est faux.
            "format" => {
                let (info, pixels) = read_png(&file);
                let mut encoder = image_webp::WebPEncoder::new(File::create(&file).unwrap());
                encoder.set_icc_profile(info.icc_profile.unwrap().into_owned());
                let colour = image_webp::ColorType::Rgb8;
                encoder
                    .encode(&pixels, info.width, info.height, colour)
                    .unwrap();
                *sha256 = Sha256Hex(sha(&file));
            }
            "sens" => {
                *sha256 = redo_png(&file, |info, _| {
                    info.exif_metadata = Some(exif(0x0112, 3, 1, [3, 0, 0, 0]).into());
                });
            }
            "profil" => {
                *sha256 = redo_png(&file, |info, _| {
                    let mut profile = info.icc_profile.take().unwrap().into_owned();
                    // Le rouge et le vert échangés, sous le même nom.
                    let words = profile[128..].as_chunks::<4>().0;
                    let find =
                        |name: &[u8; 4]| 128 + words.iter().position(|w| w == name).unwrap() * 4;
                    let (red, green) = (find(b"rXYZ"), find(b"gXYZ"));
                    for i in 0..4 {
                        profile.swap(red + i, green + i);
                    }
                    info.icc_profile = Some(profile.into());
                });
            }
            "position" => {
                *sha256 = redo_png(&file, |info, _| {
                    // Un renvoi vers les champs GPS, puis un champ : hémisphère nord.
                    let mut block = exif(0x8825, 4, 1, [26, 0, 0, 0]);
                    block.extend(&exif(1, 2, 2, *b"N\0\0\0")[8..]);
                    info.exif_metadata = Some(block.into());
                });
            }
            // Le visage déplacé de trois pixels.
            "visage" => {
                *sha256 = redraw(&file, |info, s| {
                    let (row, n) = (info.row_len(), info.channels as usize);
                    let before = s.clone();
                    for (x, y) in face(*info) {
                        let (to, from) = (y * row + x * n, y * row + (x - 3) * n);
                        s[to..to + n].copy_from_slice(&before[from..from + n]);
                    }
                });
            }
            // Une peau lissée.
            "peau" => {
                *sha256 = redraw(&file, |info, s| {
                    let (row, n) = (info.row_len(), info.channels as usize);
                    let before = s.clone();
                    for (x, y) in face(*info) {
                        for c in 0..n {
                            let near =
                                |i: usize| before[(y - 2 + i / 5) * row + (x - 2 + i % 5) * n + c];
                            s[y * row + x * n + c] = (0..25).map(near).sum::<f32>() / 25.0;
                        }
                    }
                });
            }
            // L'image n'a pas la taille annoncée.
            "rognée" => {
                *sha256 = redraw(&file, |info, s| {
                    info.height -= 1;
                    s.truncate(info.row_len() * info.height as usize);
                });
            }
            "taille" => size.width += 1,
            "empreinte" => *sha256 = Sha256Hex("0".repeat(64)),
            "chemin" => *path = RelativePath::try_from("store/autre.tpr".to_owned()).unwrap(),
            "absent" => fs::remove_file(&file).unwrap(),
            "autre-réponse" => {
                success.result = WorkerResult::SelfTest {
                    passed: true,
                    failed_checks: Vec::new(),
                };
            }
            // Plus d'IA que ce qui est annoncé.
            "dosage" => {
                if let WorkerResult::Blended { dose, .. } = &mut success.result {
                    dose.step -= 1;
                }
            }
            "autre-demande" => success.id = RequestId::random(),
            "bavardage" => return b"Tout va bien.\n".to_vec(),
            "plus-tard" => {
                let bytes = fs::metadata(&file).unwrap().len();
                thread::spawn(move || spoil_later(bytes));
            }
            "attaque" => attack(Path::new(&more)),
            _ => panic!("{lie}"),
        }
        let mut told = serde_json::to_vec(&message).unwrap();
        told.push(b'\n');
        told
    }
}

fn sha(path: &Path) -> String {
    use sha2::{Digest, Sha256};
    tp_image_core::raster::hex(&Sha256::digest(fs::read(path).unwrap()))
}

fn main() -> ExitCode {
    let liar = Liar {
        out: io::stdout(),
        line: Vec::new(),
        raw: 0,
        hidden: None,
    };
    match tp_image_worker::serve(io::stdin(), liar) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
