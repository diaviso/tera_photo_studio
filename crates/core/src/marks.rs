//! Filigranes enregistrés, et leur place sur un rendu. Jamais sur une personne (doc 19).

use std::fs;

use rusqlite::{Connection, OptionalExtension};
use tp_enhance::blend::Classic;
use tp_image_core::color::{decode, encode};
use tp_image_core::geometry::Geometry;
use tp_image_core::raster::{Info, Memory, Rows, Space, hex};
use tp_image_core::stamp::{ANCHORS, Anchor, Ink, Place};
use tp_protocol::common::*;
use tp_protocol::identity::ProtectedZone;
use tp_protocol::marks::*;
use tp_protocol::worker::{DecodeParams, Operation};

use crate::Inner;
use crate::db::{Word, word};
use crate::engine::Engine;
use crate::fault::{Fault, Result};
use crate::people::Allowed;
use crate::size::Framing;
use crate::store::Task;
use crate::time::now_ms;

/// Plus grand côté gardé d'un logo.
const LOGO: u32 = 2048;
/// Plus grande image acceptée comme logo.
const LOGO_PIXELS: u32 = 40_000_000;
/// Petit aperçu montré dans la liste.
const THUMB: (u32, u32) = (160, 48);

/// Logo rangé au catalogue : couleurs affichées et opacité, sur 8 bits.
struct Logo {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

fn stored(db: &Connection, id: WatermarkId) -> Result<Option<(WatermarkSpec, Option<Logo>)>> {
    let sql = "SELECT spec, width, height, pixels FROM watermarks WHERE id = ?1";
    let row = db.query_row(sql, [word(&id)], |r| {
        let size: (Option<u32>, Option<u32>, Option<Vec<u8>>) = (r.get(1)?, r.get(2)?, r.get(3)?);
        Ok((r.get::<_, String>(0)?, size))
    });
    let Some((spec, size)) = row.optional()? else {
        return Ok(None);
    };
    let logo = match size {
        (Some(width), Some(height), Some(pixels)) => Some(Logo {
            width,
            height,
            pixels,
        }),
        _ => None,
    };
    Ok(Some((serde_json::from_str(&spec)?, logo)))
}

/// Dessine ce filigrane pour un rendu de cette taille.
fn draw(spec: &WatermarkSpec, logo: Option<&Logo>, page: (u32, u32)) -> Result<Ink> {
    let short = f64::from(page.0.min(page.1));
    let broken = || Fault::missing("errors.watermark_unknown");
    let (width, height, pixels) = match &spec.content {
        WatermarkContent::Text { text, light, bold } => {
            let tall = (short * spec.scale.0).round().clamp(8.0, 4096.0) as u32;
            let most = (f64::from(page.0) * 0.9) as u32;
            let drawn = tp_platform::text::line(&text.0, tall, *bold, most)?;
            let c = decode(if *light { 1.0 } else { 0.0 });
            let pixel = |v: u8| [c, c, c, f32::from(v) / 255.0];
            let pixels: Vec<_> = drawn.cover.into_iter().map(pixel).collect();
            (drawn.width, drawn.height, pixels)
        }
        WatermarkContent::Picture { .. } => {
            let logo = logo.ok_or_else(broken)?;
            // La taille demandée est celle de la hauteur ; un logo très large reste dans la page.
            let ratio = f64::from(logo.width) / f64::from(logo.height);
            let tall = (short * spec.scale.0).min(f64::from(page.0) * 0.9 / ratio);
            let one = |v: f64| (v.round() as u32).max(1);
            let (w, h) = (one(tall * ratio), one(tall));
            let values = logo.pixels.as_chunks::<4>().0.iter().flat_map(|p| {
                let c = |i: usize| decode(f32::from(p[i]) / 255.0);
                [c(0), c(1), c(2), f32::from(p[3]) / 255.0]
            });
            let mut from = Memory {
                info: Info::new(logo.width, logo.height, 4, Space::LinearSrgb)?,
                samples: values.collect(),
            };
            let mut out = vec![0.0; w as usize * h as usize * 4];
            Classic::new(&mut from, w, h)?.read(0, &mut out)?;
            // Le rééchantillonnage peut dépasser un peu les bornes.
            let clean = |p: &[f32; 4]| std::array::from_fn(|i| p[i].clamp(0.0, 1.0));
            (w, h, out.as_chunks::<4>().0.iter().map(clean).collect())
        }
    };
    Ok(Ink {
        width,
        height,
        pixels,
        opacity: spec.opacity.0 as f32,
    })
}

fn anchor(a: WatermarkAnchor) -> Anchor {
    match a {
        WatermarkAnchor::TopLeft => Anchor::TopLeft,
        WatermarkAnchor::TopRight => Anchor::TopRight,
        WatermarkAnchor::BottomLeft => Anchor::BottomLeft,
        WatermarkAnchor::BottomRight => Anchor::BottomRight,
        WatermarkAnchor::Center => Anchor::Center,
    }
}

/// Une personne se trouve-t-elle, même en partie, sous ce rectangle ?
fn on_somebody(allowed: &Allowed, photo: PixelSize, page: PixelSize, at: Place) -> Result<bool> {
    match allowed.rules.zone() {
        ProtectedZone::Nobody => return Ok(false),
        ProtectedZone::Whole => return Ok(true),
        ProtectedZone::People => {}
    }
    // Masque absent : on ne sait pas où sont les personnes.
    let Some(mask) = &allowed.mask else {
        return Ok(true);
    };
    let cut = Geometry::new(&allowed.adjustments, photo.width, photo.height)?;
    let made = cut.size();
    let ratio = [
        f64::from(made.width) / f64::from(page.width),
        f64::from(made.height) / f64::from(page.height),
    ];
    // Un point au moins par cellule du masque, bords compris.
    let steps = |length: u32, whole: u32| (u64::from(length) * 2048 / u64::from(whole)) as u32 + 2;
    let (nx, ny) = (steps(at.width, page.width), steps(at.height, page.height));
    for j in 0..=ny {
        for i in 0..=nx {
            let along = |start: u32, length: u32, k: u32, n: u32| {
                f64::from(start) + f64::from(length) * f64::from(k) / f64::from(n)
            };
            let [x, y] = cut.source(
                along(at.x, at.width, i, nx) * ratio[0],
                along(at.y, at.height, j, ny) * ratio[1],
            );
            let share = |v: f64, whole: u32| (v / f64::from(whole)) as f32;
            if mask.shade.at(share(x, photo.width), share(y, photo.height)) > 0.0 {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn known(db: &Connection, id: WatermarkId) -> Result<(WatermarkSpec, Option<Logo>)> {
    stored(db, id)?.ok_or(Fault::missing("errors.watermark_unknown"))
}

/// Un filigrane retiré ne sert plus à une nouvelle demande.
pub fn offered(db: &Connection, id: WatermarkId) -> Result<()> {
    let sql = "SELECT 1 FROM watermarks WHERE id = ?1 AND removed_at IS NULL";
    let row = db.query_row(sql, [word(&id)], |_| Ok(())).optional()?;
    row.ok_or(Fault::missing("errors.watermark_unknown"))
}

fn thumb(spec: &WatermarkSpec, logo: Option<&Logo>) -> Result<WatermarkThumb> {
    // La même fonction que pour l'export : ce qui est montré est ce qui sera posé.
    let shown = WatermarkSpec {
        scale: Unit(0.8),
        opacity: Unit(1.0),
        ..spec.clone()
    };
    let ink = draw(&shown, logo, (THUMB.0 * 100 / 90, THUMB.1 * 100 / 80))?;
    let byte = |v: f32| (v * 255.0).round() as u8;
    let pixels: Vec<u8> = ink
        .pixels
        .iter()
        .flat_map(|p| {
            [
                byte(encode(p[0])),
                byte(encode(p[1])),
                byte(encode(p[2])),
                byte(p[3]),
            ]
        })
        .collect();
    Ok(WatermarkThumb {
        width: ink.width,
        height: ink.height,
        rgba: hex(&pixels),
    })
}

impl Inner {
    pub fn list_watermarks(&self) -> Result<WatermarkListResponse> {
        let sql = "SELECT id FROM watermarks WHERE removed_at IS NULL ORDER BY seq DESC LIMIT 50";
        let all = self.db(|db| {
            let mut q = db.prepare(sql)?;
            let ids = q.query_map([], |r| Ok(r.get::<_, Word<WatermarkId>>(0)?.0))?;
            let ids = ids.collect::<rusqlite::Result<Vec<_>>>()?;
            let one = |id| Ok((id, known(db, id)?));
            ids.into_iter().map(one).collect::<Result<Vec<_>>>()
        })?;
        let items = all.into_iter().map(|(id, (spec, logo))| {
            Ok(Watermark {
                watermark_id: id,
                thumb: thumb(&spec, logo.as_ref())?,
                spec,
            })
        });
        Ok(WatermarkListResponse {
            items: items.collect::<Result<_>>()?,
        })
    }

    /// Crée un filigrane, ou change celui-ci. Les exports déjà demandés gardent l'ancien.
    pub fn save_watermark(&self, r: &WatermarkSaveRequest) -> Result<Watermark> {
        let mut spec = r.spec.clone();
        let old = match r.watermark_id {
            Some(id) => Some(self.db(|db| known(db, id))?),
            None => None,
        };
        let mut logo = None;
        match (&spec.content, old) {
            (WatermarkContent::Text { text, .. }, _) if text.0.trim().is_empty() => {
                return Err(Fault::invalid("errors.watermark_empty"));
            }
            (WatermarkContent::Text { .. }, _) => {}
            // L'image ne change pas d'ici : elle vient d'un fichier.
            (WatermarkContent::Picture { .. }, Some((was, Some(l)))) => {
                spec.content = was.content;
                logo = Some(l);
            }
            _ => return Err(Fault::missing("errors.watermark_unknown")),
        }
        self.put_watermark(spec, logo, r.watermark_id)
    }

    fn put_watermark(
        &self,
        spec: WatermarkSpec,
        logo: Option<Logo>,
        replaces: Option<WatermarkId>,
    ) -> Result<Watermark> {
        let thumb = thumb(&spec, logo.as_ref())?;
        let id = WatermarkId::random();
        let text = serde_json::to_string(&spec)?;
        let (width, height) = (
            logo.as_ref().map(|l| l.width),
            logo.as_ref().map(|l| l.height),
        );
        self.transaction(|db| {
            if let Some(old) = replaces {
                remove(db, old)?;
            }
            db.execute(
                "INSERT INTO watermarks(id, spec, width, height, pixels, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                (
                    word(&id),
                    text,
                    width,
                    height,
                    logo.map(|l| l.pixels),
                    now_ms(),
                ),
            )?;
            Ok(())
        })?;
        Ok(Watermark {
            watermark_id: id,
            spec,
            thumb,
        })
    }

    pub fn remove_watermark(&self, r: &WatermarkRemoveRequest) -> Result<Empty> {
        self.db(|db| remove(db, r.watermark_id))?;
        Ok(Empty {})
    }

    /// Logo choisi par l'utilisateur. Le moteur isolé l'ouvre, comme n'importe quelle image.
    pub fn import_watermark(&self, r: &WatermarkImportRequest) -> Result<Watermark> {
        let path = self.granted(r.grant_id, None)?;
        let job = JobId::random();
        let folder = self.folders.job(job);
        fs::create_dir_all(&folder)?;
        let logo = self.read_logo(&path, job);
        let _ = fs::remove_dir_all(&folder);
        let logo = logo?;
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let spec = WatermarkSpec {
            content: WatermarkContent::Picture {
                name: crate::names::display(&name),
            },
            anchor: WatermarkAnchor::BottomRight,
            elsewhere: true,
            scale: Unit(0.12),
            opacity: Unit(0.8),
        };
        self.put_watermark(spec, Some(logo), None)
    }

    fn read_logo(&self, path: &std::path::Path, job: JobId) -> Result<Logo> {
        let copy = crate::import::copy_in(path, &self.folders.job(job).join("source.bin"))?;
        let mut engine = Engine::default();
        let cancelled = || self.stopping();
        let mut task = Task {
            engine: &mut engine,
            job,
            cancelled: &cancelled,
            progress: &mut |_, _, _| {},
        };
        let decode = Operation::ImageDecode(DecodeParams {
            max_pixels: LOGO_PIXELS,
            keep_encoded: false,
        });
        let input = vec![(task.path("source.bin"), copy.sha256)];
        let count = u64::from(LOGO_PIXELS);
        let told = task.run(self, decode, input, Some("logo.tpr"), count);
        let size = told.as_ref().ok().and_then(|t| match t {
            tp_protocol::worker::WorkerResult::File { size, .. } => Some(*size),
            _ => None,
        });
        let refused = Fault::invalid("errors.watermark_unreadable");
        let (Ok(told), Some(size)) = (told, size) else {
            engine.stop();
            return Err(refused);
        };
        let received = self.receive(&task, "logo.tpr", &told, size);
        engine.stop();
        let (mut image, _) = received?;
        let long = f64::from(size.width.max(size.height));
        let ratio = (f64::from(LOGO) / long).min(1.0);
        let one = |v: u32| ((f64::from(v) * ratio).round() as u32).max(1);
        let (width, height) = (one(size.width), one(size.height));
        let mut small = Classic::new(&mut image, width, height)?;
        let n = small.info().channels as usize;
        let mut samples = vec![0.0; small.info().row_len() * height as usize];
        small.read(0, &mut samples)?;
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let pixels = samples.chunks_exact(n).flat_map(|p| {
            let c = |i: usize| byte(encode(p[i].clamp(0.0, 1.0)));
            [c(0), c(1), c(2), byte(p.get(3).copied().unwrap_or(1.0))]
        });
        Ok(Logo {
            width,
            height,
            pixels: pixels.collect(),
        })
    }

    /// Filigrane prêt à poser sur ce rendu, ou la raison de ne pas le poser. Quand une personne
    /// se trouve à la place voulue, une autre est essayée si le filigrane le permet.
    pub fn place_watermark(
        &self,
        id: WatermarkId,
        allowed: &Allowed,
        photo: PixelSize,
        frame: &Framing,
    ) -> Result<std::result::Result<(Ink, Place), &'static str>> {
        let page = frame.out;
        let (spec, logo) = self.db(|db| known(db, id))?;
        let size = (page.width, page.height);
        let ink = draw(&spec, logo.as_ref(), size)?;
        let margin = page.width.min(page.height) / 40;
        let wanted = anchor(spec.anchor);
        let others = ANCHORS
            .into_iter()
            .filter(|a| *a != wanted && spec.elsewhere);
        let mut fits = false;
        for a in std::iter::once(wanted).chain(others) {
            let Some(at) = a.place(size, (ink.width, ink.height), margin) else {
                continue;
            };
            fits = true;
            // Sur une marge de papier, il n'y a personne.
            let free = match frame.under(at) {
                Some(at) => !on_somebody(allowed, photo, frame.inner, at)?,
                None => true,
            };
            if free {
                return Ok(Ok((ink, at)));
            }
        }
        // Déplacer le filigrane n'y changerait rien : il faut d'abord dire où sont les personnes.
        let unknown = match allowed.rules.zone() {
            ProtectedZone::Nobody => false,
            ProtectedZone::Whole => true,
            ProtectedZone::People => allowed.mask.is_none(),
        };
        Ok(Err(if fits && unknown {
            "export.mark_people_unknown"
        } else if fits {
            "export.mark_on_person"
        } else {
            "export.mark_too_large"
        }))
    }
}

fn remove(db: &Connection, id: WatermarkId) -> Result<()> {
    let sql = "UPDATE watermarks SET removed_at = ?2 WHERE id = ?1 AND removed_at IS NULL";
    match db.execute(sql, (word(&id), now_ms()))? {
        0 => Err(Fault::missing("errors.watermark_unknown")),
        _ => Ok(()),
    }
}
