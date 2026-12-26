//! Le vrai programme, lancé dans un dossier vide.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod press;

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use sha2::{Digest, Sha256};
use tp_image_core::color::encode;
use tp_image_core::raster::{Info, Reader, Rows, Space, hex};
use tp_protocol::common::*;
use tp_protocol::worker::*;

pub struct Worker {
    pub child: Child,
    pub send: ChildStdin,
    pub receive: BufReader<ChildStdout>,
    pub dir: PathBuf,
    /// Raison du dernier refus.
    pub reason: Option<String>,
}

/// Le moteur cherche ses lecteurs à côté de lui : les mettre là s'ils ont été construits
/// (`scripts/libraw.ps1`, `scripts/heic.ps1`).
fn program() -> PathBuf {
    let program = PathBuf::from(env!("CARGO_BIN_EXE_tp-image-worker"));
    for (folder, name) in [("libraw", "tp-raw.dll"), ("libde265", "tp-heic.dll")] {
        let (built, wanted) = (local(folder).join(name), program.with_file_name(name));
        let length = |p: &Path| fs::metadata(p).map(|m| m.len()).ok();
        if length(&built).is_some() && length(&built) != length(&wanted) {
            // Un autre essai peut la copier ou l'utiliser au même moment.
            let _ = fs::copy(&built, &wanted);
        }
    }
    program
}

/// Fichiers de cet ordinateur, hors de Git.
pub fn local(name: &str) -> PathBuf {
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    Path::new(&root).join("../../.local").join(name)
}

pub fn fixture(name: &str) -> PathBuf {
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    Path::new(&root).join("../../fixtures/images").join(name)
}

pub fn relative(name: &str) -> RelativePath {
    name.to_owned().try_into().unwrap()
}

pub fn rendition(format: OutputFormat, quality: Option<u32>) -> RenditionSpec {
    RenditionSpec {
        dimension: None,
        upscale_only: true,
        format,
        bit_depth: BitDepth::Eight,
        quality,
        color: OutputColor::Srgb,
        metadata: MetadataPolicy::WithoutGps,
        watermark_id: None,
    }
}

impl Worker {
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("tp-worker-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut child = Command::new(program())
            .args(["--raw", "--heic"])
            .current_dir(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            send: child.stdin.take().unwrap(),
            receive: BufReader::new(child.stdout.take().unwrap()),
            child,
            dir,
            reason: None,
        }
    }

    pub fn write(&mut self, command: &WorkerCommand) {
        let line = serde_json::to_string(command).unwrap();
        writeln!(self.send, "{line}").unwrap();
    }

    pub fn message(&mut self) -> WorkerMessage {
        let mut line = String::new();
        self.receive.read_line(&mut line).unwrap();
        assert!(!line.is_empty(), "le moteur s'est arrêté");
        tp_protocol::decode(line.trim_end()).unwrap()
    }

    pub fn answer(&mut self) -> Result<WorkerResult, ErrorCode> {
        loop {
            match self.message() {
                WorkerMessage::Success(s) => return Ok(s.result),
                WorkerMessage::Failure(f) => {
                    self.reason = f.error.data.reason.map(|r| r.0);
                    return Err(f.error.data.code);
                }
                WorkerMessage::Notification(_) => {}
            }
        }
    }

    pub fn command(
        step: Operation,
        inputs: &[&str],
        output: Option<&str>,
    ) -> (RequestId, WorkerCommand) {
        let id = RequestId::random();
        // Le moteur garde ses dernières images sous leur empreinte : une par fichier.
        let input = |p: &&str| WorkerInput {
            path: relative(p),
            sha256: Sha256Hex(hex(&Sha256::digest(p.as_bytes()))),
        };
        let params = RunParams {
            protocol_version: ProtocolV1,
            job_id: JobId::random(),
            step,
            inputs: inputs.iter().map(input).collect(),
            output: output.map(relative),
            expected: None,
            budget: Budget {
                max_ram_bytes: 1 << 30,
                timeout_ms: 60_000,
            },
            policy: WorkerPolicy {
                mode: IdentityMode::Strict,
                deny_generative: true,
            },
        };
        let jsonrpc = JsonRpc2;
        let params = Box::new(params);
        (
            id,
            WorkerCommand::Run {
                jsonrpc,
                id,
                params,
            },
        )
    }

    pub fn run(
        &mut self,
        step: Operation,
        inputs: &[&str],
        output: Option<&str>,
    ) -> Result<WorkerResult, ErrorCode> {
        self.write(&Self::command(step, inputs, output).1);
        self.answer()
    }

    pub fn put(&self, fixture_name: &str, name: &str) {
        fs::copy(fixture(fixture_name), self.dir.join(name)).unwrap();
    }

    pub fn decode(
        &mut self,
        input: &str,
        output: &str,
        keep_encoded: bool,
    ) -> Result<Vec<String>, ErrorCode> {
        let step = Operation::ImageDecode(DecodeParams {
            max_pixels: 250_000_000,
            keep_encoded,
        });
        match self.run(step, &[input], Some(output))? {
            WorkerResult::File {
                sha256,
                warning_keys,
                ..
            } => {
                let mut r = Reader::open(&self.dir.join(output)).unwrap();
                assert_eq!(r.sha256().unwrap(), sha256.0);
                Ok(warning_keys.into_iter().map(|k| k.0).collect())
            }
            r => panic!("{r:?}"),
        }
    }

    /// Ouvre une image de test et rend ses valeurs, courbe sRGB appliquée.
    pub fn open(&mut self, name: &str) -> (Info, Vec<f32>) {
        self.put(name, "in.bin");
        self.decode("in.bin", "out.tpr", false).unwrap();
        let r = self.pixels("out.tpr");
        fs::remove_file(self.dir.join("out.tpr")).unwrap();
        r
    }

    pub fn pixels(&self, name: &str) -> (Info, Vec<f32>) {
        let mut r = Reader::open(&self.dir.join(name)).unwrap();
        let info = r.info();
        let mut v = vec![0.0; info.row_len() * info.height as usize];
        r.read(0, &mut v).unwrap();
        if info.space == Space::LinearSrgb {
            v.iter_mut().for_each(|x| *x = encode(*x));
        }
        (info, v)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

pub fn worst(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    let gaps = a.iter().zip(b).map(|(a, b)| (a - b).abs());
    gaps.fold(0.0, f32::max) * 255.0
}
