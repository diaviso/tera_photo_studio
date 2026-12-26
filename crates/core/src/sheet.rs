//! Planches-contact : des pages de petites photos avec leur nom, écrites dans un dossier.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use tp_image_core::color::{Gamut, Output, decode};
use tp_image_core::raster::{Info, Memory, Rows, Space, Writer};
use tp_image_core::stamp::{Grid, Ink, Page};
use tp_platform::files::{free_space, publish};
use tp_protocol::commands::*;
use tp_protocol::common::*;
use tp_protocol::events::JobPhase;
use tp_protocol::marks::*;
use tp_protocol::worker::*;

use crate::Inner;
use crate::db::{Word, word};
use crate::engine::{Engine, Request, hash_file};
use crate::export::copy_out;
use crate::fault::{Fault, Result};
use crate::jobs::{Job, Outcome, insert, reject};
use crate::names;
use crate::recipe::recipe_of;
use crate::store::{Task, as_told, open_locked, store_name, time_limit};
use crate::upscale::REFUSED;

/// Papier A4 à 300 points par pouce.
const A4: (u32, u32) = (2480, 3508);
const QUALITY: u32 = 92;

#[derive(Serialize, Deserialize)]
struct Body {
    folder: PathBuf,
    assets: Vec<AssetId>,
    spec: SheetSpec,
}

fn grid(s: &SheetSpec) -> Grid {
    let page = if s.landscape { (A4.1, A4.0) } else { A4 };
    Grid {
        page,
        columns: s.columns,
        rows: s.rows,
        margin: 110,
        gap: 36,
        title: 130,
        caption: if s.names { 62 } else { 0 },
    }
}

/// Texte noir ou gris sur papier blanc.
fn ink(text: &str, height: u32, bold: bool, limit: u32, grey: f32) -> Result<Ink> {
    let drawn = tp_platform::text::line(text, height, bold, limit)?;
    let c = decode(grey);
    let pixel = |v: &u8| [c, c, c, f32::from(*v) / 255.0];
    Ok(Ink {
        width: drawn.width,
        height: drawn.height,
        pixels: drawn.cover.iter().map(pixel).collect(),
        opacity: 1.0,
    })
}

impl Inner {
    pub fn start_sheet(&self, r: &SheetStartRequest) -> Result<SheetStartResponse> {
        let folder = self.granted(r.destination_grant_id, Some(GrantKind::Folder))?;
        let folder = fs::canonicalize(folder)?;
        if folder.starts_with(fs::canonicalize(&self.folders.data)?) {
            return Err(Fault::invalid("errors.own_folder"));
        }
        let pages = r.asset_ids.len().div_ceil(grid(&r.spec).per_page()) as u32;
        let body = serde_json::to_string(&Body {
            folder,
            assets: r.asset_ids.clone(),
            spec: r.spec.clone(),
        })?;
        let job_id = self.transaction(|db| {
            for id in &r.asset_ids {
                // Refuse tout de suite une photo inconnue ou retirée.
                crate::store::asset_size(db, *id)?;
            }
            insert(db, JobKind::Sheet, None, None, &body)
        })?;
        self.wake();
        Ok(SheetStartResponse { job_id, pages })
    }

    /// Une page à la fois. Après une coupure, les pages déjà sorties ne sont pas refaites.
    pub fn sheet(&self, task: &mut Task<'_>, job: &Job) -> Result<Outcome> {
        let body: Body = serde_json::from_str(&job.body)?;
        let grid = grid(&body.spec);
        let pages: Vec<&[AssetId]> = body.assets.chunks(grid.per_page()).collect();
        let (mut report, first) = self.saved_report(job.id)?;
        let mut second = Engine::default();
        for (n, assets) in pages.iter().enumerate().skip(first) {
            task.check()?;
            self.pause_point(job.id)?;
            let mut page = Page::new(grid.page.0, grid.page.1, [1.0; 3])?;
            self.head(&mut page, &grid, &body, (n + 1, pages.len()))?;
            for (k, asset) in assets.iter().enumerate() {
                task.check()?;
                let done = n * grid.per_page() + k;
                (task.progress)(JobPhase::Process, done as u32, body.assets.len() as u32);
                match self.small(task, *asset, &grid, k, &mut page, body.spec.names) {
                    Err(f) if f == Fault::CANCELLED || f == Fault::SPACE => return Err(f),
                    // La case reste vide, et le bilan dit laquelle et pourquoi.
                    Err(f) => reject(&mut report, &self.photo_name(*asset)?, f.key),
                    Ok(()) => {}
                }
            }
            self.put_page(task, &mut second, &mut page, &body, n + 1)?;
            report.succeeded += 1;
            self.save_report(job.id, &report, n + 1)?;
        }
        second.stop();
        Ok(Outcome::default())
    }

    fn head(
        &self,
        page: &mut Page,
        grid: &Grid,
        body: &Body,
        (n, of): (usize, usize),
    ) -> Result<()> {
        let title = body.spec.title.0.trim();
        let wide = grid.page.0 - 2 * grid.margin;
        if !title.is_empty() {
            page.write(
                &ink(title, 74, true, wide * 3 / 4, 0.1)?,
                (grid.margin, grid.margin),
            );
        }
        let number = ink(&format!("{n} / {of}"), 46, false, wide / 5, 0.4)?;
        let x = grid.page.0 - grid.margin - number.width;
        page.write(&number, (x, grid.margin + 18));
        Ok(())
    }

    fn photo_name(&self, asset: AssetId) -> Result<String> {
        let sql = "SELECT file_name FROM asset_locations WHERE asset_id = ?1 ORDER BY seq LIMIT 1";
        let name =
            self.db(|db| Ok(db.query_row(sql, [word(&asset)], |r| r.get(0)).optional()?))?;
        Ok(name.unwrap_or_else(|| "?".into()))
    }

    /// Une photo telle qu'elle est retouchée aujourd'hui, à la taille de sa case.
    fn small(
        &self,
        task: &mut Task<'_>,
        asset: AssetId,
        grid: &Grid,
        rank: usize,
        page: &mut Page,
        named: bool,
    ) -> Result<()> {
        let allowed = self.db(|db| {
            let sql = "SELECT current_revision_id FROM assets WHERE id = ?1";
            let now = db.query_row(sql, [word(&asset)], |r| r.get::<_, Word<_>>(0))?;
            // Ramenée aux bornes d'aujourd'hui, comme partout.
            self.draft(db, asset, &recipe_of(db, asset, now.0)?)
        })?;
        let whole = allowed.rules.size;
        let shown = tp_image_core::geometry::Geometry::fitted(
            &allowed.adjustments,
            whole.width,
            whole.height,
        );
        let size = shown.size();
        let cell = grid.cell(rank);
        let (small, at) = grid.fit(cell, (size.width, size.height));
        let output = PixelSize {
            width: small.0,
            height: small.1,
        };
        let look = self.prepare(&allowed)?;
        let base = self.base(task, asset)?;
        let request = Request {
            job: task.job,
            mode: look.mode,
            inputs: look.inputs((store_name(base.id), base.sha256.clone())),
            step: Operation::PreviewRender(Box::new(PreviewParams {
                proof: None,
                development: look.development,
                uncropped: false,
                viewport: Viewport {
                    x: 0,
                    y: 0,
                    size,
                    output,
                },
                generation: 0,
            })),
            output: None,
            limit: time_limit(crate::size::pixels(size)),
            cancelled: task.cancelled,
        };
        let (told, bytes) = task
            .engine
            .run(&self.launcher, request, &mut |_, _, _| {})?;
        let whole = crate::size::pixels(output) as usize * 4;
        match told {
            WorkerResult::PreviewFrame { size, .. } if size == output && bytes.len() == whole => {}
            _ => return Err(Fault::ENGINE),
        }
        let samples = bytes.as_chunks::<4>().0.iter().flat_map(|p| {
            let c = |i: usize| decode(f32::from(p[i]) / 255.0);
            [c(0), c(1), c(2), f32::from(p[3]) / 255.0]
        });
        let info = Info::new(output.width, output.height, 4, Space::LinearSrgb)?;
        let mut image = Memory {
            info,
            samples: samples.collect(),
        };
        page.put(&mut image, at)?;
        if named {
            let name = self.photo_name(asset)?;
            let text = ink(&name, 42, false, cell.width, 0.2)?;
            let x = cell.x + (cell.width - text.width) / 2;
            page.write(&text, (x, cell.y + cell.height + 10));
        }
        Ok(())
    }

    /// Écrit la page, la fait relire par l'autre moteur, la compare, puis la publie.
    fn put_page(
        &self,
        task: &mut Task<'_>,
        second: &mut Engine,
        page: &mut Page,
        body: &Body,
        n: usize,
    ) -> Result<()> {
        let folder = self.folders.job(task.job);
        for old in ["page.tpr", "page.jpg", "read.tpr"] {
            let _ = fs::remove_file(folder.join(old));
        }
        let info = page.info();
        let count = info.pixels();
        self.make_room(count * 32)?;
        let mut out = Writer::create(&folder.join("page.tpr"), info)?;
        let mut line = vec![0.0; info.row_len()];
        for y in 0..info.height {
            page.read(y, &mut line)?;
            out.write(&line)?;
        }
        let sha = out.finish()?;
        let encode = Operation::ImageEncode(EncodeParams {
            stars: 0,
            rendition: RenditionSpec {
                dimension: None,
                upscale_only: false,
                format: OutputFormat::Jpeg,
                bit_depth: BitDepth::Eight,
                quality: Some(QUALITY),
                color: OutputColor::Srgb,
                metadata: MetadataPolicy::None,
                watermark_id: None,
            },
        });
        let size = PixelSize {
            width: info.width,
            height: info.height,
        };
        let input = vec![(task.path("page.tpr"), sha)];
        let told = task.run(self, encode, input, Some("page.jpg"), count)?;
        let file = folder.join("page.jpg");
        // À partir d'ici, le moteur ne peut plus modifier ce fichier.
        let mut held = open_locked(&file)?;
        let sha = hash_file(&mut held)?;
        as_told(&told, &sha, size)?;
        let mut again = Task {
            engine: second,
            job: task.job,
            cancelled: task.cancelled,
            progress: &mut |_, _, _| {},
        };
        let decode = Operation::ImageDecode(DecodeParams {
            max_pixels: crate::size::MAX_PIXELS,
            keep_encoded: true,
        });
        let input = vec![(task.path("page.jpg"), sha.clone())];
        let read = again.run(self, decode, input, Some("read.tpr"), count)?;
        let (mut back, _) = self.receive(task, "read.tpr", &read, size)?;
        let expected = Output {
            gamut: Gamut::Srgb,
            sixteen_bits: false,
            alpha: false,
        };
        let cancelled = task.cancelled;
        let mut tick = |_, _| !cancelled();
        let refused =
            tp_export_guard::check_file(page, &mut back, expected, Some(QUALITY), &mut tick)?;
        if let Some(reason) = refused {
            self.write_log("guard", reason);
            return Err(REFUSED);
        }
        drop(back);
        if !body.folder.is_dir() {
            return Err(Fault::missing("errors.folder_missing"));
        }
        if free_space(&body.folder)? < fs::metadata(&file)?.len() + (1 << 20) {
            return Err(Fault::SPACE);
        }
        let draft = body
            .folder
            .join(format!(".teraphoto-{}.partial", task.job.0));
        let _ = fs::remove_file(&draft);
        let placed = copy_out(&file, &draft, &sha).and_then(|()| place(&draft, body, n));
        if placed.is_err() {
            let _ = fs::remove_file(&draft);
        }
        placed
    }
}

fn place(draft: &Path, body: &Body, n: usize) -> Result<()> {
    let title = match body.spec.title.0.trim() {
        "" => "Planche",
        t => t,
    };
    let none = PixelSize {
        width: 1,
        height: 1,
    };
    let stem = names::from_template("{stem}", &format!("{title} - {n:02}.jpg"), none, n);
    for k in 1..10_000 {
        match publish(draft, &body.folder.join(names::numbered(&stem, "jpg", k))) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    Err(Fault::invalid("errors.too_many_copies"))
}
