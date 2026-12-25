//! Bilan d'un lot : ce qui a été fait, photo par photo. Ni image, ni dossier, ni secret.

use std::fs::{self, File};
use std::io::{ErrorKind, Write as _};

use rusqlite::{Connection, OptionalExtension};
use tp_platform::files::publish;
use tp_protocol::commands::*;
use tp_protocol::common::*;
use tp_protocol::marks::ReportFormat;
use tp_protocol::settings::Language;

use crate::Inner;
use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::names::numbered;
use crate::time::text;

struct Line {
    name: String,
    state: JobState,
    error: Option<ErrorCode>,
    from: PixelSize,
    made: Option<PixelSize>,
    elapsed_ms: u64,
    learnt: bool,
    files: u32,
}

fn lines(db: &Connection, batch: BatchId) -> Result<Vec<Line>> {
    let sql = "SELECT coalesce((SELECT file_name FROM asset_locations l WHERE l.asset_id = a.id
                 ORDER BY l.seq LIMIT 1), '?'),
               j.state, j.error_code, a.width, a.height, r.width, r.height,
               coalesce(j.elapsed_ms, 0), json_extract(r.engine, '$.learnt') IS NOT NULL,
               (SELECT count(*) FROM exports e WHERE e.artifact_id = r.id
                 AND e.state = 'published')
               FROM jobs j JOIN assets a ON a.id = j.asset_id
               LEFT JOIN artifacts r ON r.id = j.artifact_id
               WHERE j.batch_id = ?1 ORDER BY j.seq";
    let mut q = db.prepare(sql)?;
    let rows = q.query_map([word(&batch)], |r| {
        let made: (Option<u32>, Option<u32>) = (r.get(5)?, r.get(6)?);
        Ok(Line {
            name: r.get(0)?,
            state: r.get::<_, Word<_>>(1)?.0,
            error: r.get::<_, Option<Word<_>>>(2)?.map(|w| w.0),
            from: PixelSize {
                width: r.get(3)?,
                height: r.get(4)?,
            },
            made: made
                .0
                .zip(made.1)
                .map(|(width, height)| PixelSize { width, height }),
            elapsed_ms: r.get(7)?,
            learnt: r.get(8)?,
            files: r.get(9)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Une cellule de tableur. Un nom de photo qui ressemble à une formule reste un texte.
fn cell(value: &str) -> String {
    let risky = value.starts_with(['=', '+', '-', '@', '\t', '\r', '\n']);
    let safe = value.replace('"', "\"\"").replace(['\r', '\n'], " ");
    format!("\"{}{safe}\"", if risky { "'" } else { "" })
}

fn label(state: JobState, french: bool) -> &'static str {
    let (fr, en) = match state {
        JobState::Completed => ("Terminée", "Done"),
        JobState::NeedsReview => ("À vérifier", "To review"),
        JobState::Failed => ("Échec", "Failed"),
        JobState::Cancelled => ("Annulée", "Cancelled"),
        JobState::Paused | JobState::PauseRequested => ("En pause", "Paused"),
        _ => ("En attente", "Waiting"),
    };
    if french { fr } else { en }
}

/// Séparé par des points-virgules et marqué UTF-8 : Excel l'ouvre bien, accents compris.
fn csv(lines: &[Line], french: bool) -> String {
    let titles = if french {
        "Photo;État;Code d'erreur;Largeur;Hauteur;Largeur obtenue;Hauteur obtenue;Secondes;Méthode;Fichiers écrits"
    } else {
        "Photo;State;Error code;Width;Height;Result width;Result height;Seconds;Method;Files written"
    };
    let mut out = format!("\u{feff}{titles}\r\n");
    for l in lines {
        let method = match (l.made, l.learnt, french) {
            (None, ..) => "",
            (_, true, true) => "Classique et IA",
            (_, true, false) => "Classic and AI",
            (_, false, true) => "Classique",
            (_, false, false) => "Classic",
        };
        let seconds = format!("{:.1}", l.elapsed_ms as f64 / 1000.0);
        let seconds = if french {
            seconds.replace('.', ",")
        } else {
            seconds
        };
        let side = |v: Option<u32>| v.map(|v| v.to_string()).unwrap_or_default();
        out += &format!(
            "{};{};{};{};{};{};{};{seconds};{method};{}\r\n",
            cell(&l.name),
            label(l.state, french),
            l.error.map(|e| word(&e)).unwrap_or_default(),
            l.from.width,
            l.from.height,
            side(l.made.map(|m| m.width)),
            side(l.made.map(|m| m.height)),
            l.files,
        );
    }
    out
}

impl Inner {
    pub fn batch_report(&self, r: &BatchReportRequest) -> Result<BatchReport> {
        Ok(self.gather(r.batch_id)?.0)
    }

    fn gather(&self, batch: BatchId) -> Result<(BatchReport, Vec<Line>)> {
        let sql = "SELECT b.created_at, (SELECT max(updated_at) FROM jobs WHERE batch_id = b.id)
                   FROM batches b WHERE b.id = ?1";
        let (times, all) = self.db(|db| {
            let row = db.query_row(sql, [word(&batch)], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?))
            });
            let times = row
                .optional()?
                .ok_or(Fault::missing("errors.batch_unknown"))?;
            Ok((times, lines(db, batch)?))
        })?;
        let count = |f: &dyn Fn(&Line) -> bool| all.iter().filter(|l| f(l)).count() as u32;
        let state = |s: JobState| count(&|l| l.state == s);
        let pixels = |s: PixelSize| crate::size::pixels(s);
        let report = BatchReport {
            batch_id: batch,
            created_at: text(times.0),
            updated_at: text(times.1.unwrap_or(times.0)),
            total: all.len() as u32,
            completed: state(JobState::Completed),
            failed: state(JobState::Failed),
            cancelled: state(JobState::Cancelled),
            needs_review: state(JobState::NeedsReview),
            work_ms: all.iter().map(|l| l.elapsed_ms).sum(),
            pixels: all.iter().filter_map(|l| l.made).map(pixels).sum(),
            enhanced: count(&|l| l.learnt),
            files: all.iter().map(|l| l.files).sum(),
        };
        Ok((report, all))
    }

    /// Écrit le bilan dans un dossier choisi, sans rien remplacer.
    pub fn save_batch_report(&self, r: &BatchSaveReportRequest) -> Result<BatchSaveReportResponse> {
        let folder = self.export_folder(r.destination_grant_id)?;
        let (report, all) = self.gather(r.batch_id)?;
        let french = r.language == Language::Fr;
        let (extension, body) = match r.format {
            ReportFormat::Csv => ("csv", csv(&all, french)),
            ReportFormat::Json => {
                let photos = all.iter().map(|l| {
                    serde_json::json!({
                        "name": l.name, "state": l.state, "errorCode": l.error,
                        "size": l.from, "result": l.made, "elapsedMs": l.elapsed_ms,
                        "enhanced": l.learnt, "files": l.files,
                    })
                });
                let whole = serde_json::json!({
                    "schemaVersion": 1, "summary": report, "photos": photos.collect::<Vec<_>>(),
                });
                ("json", serde_json::to_string_pretty(&whole)? + "\n")
            }
        };
        let draft = folder.join(format!(".teraphoto-{}.partial", JobId::random().0));
        let written = File::create_new(&draft).and_then(|mut f| {
            f.write_all(body.as_bytes())?;
            f.sync_all()
        });
        let placed = written.map_err(Fault::from).and_then(|()| {
            let stem = if french {
                "Bilan du lot"
            } else {
                "Batch report"
            };
            for n in 1..1000 {
                let name = numbered(stem, extension, n);
                match publish(&draft, &folder.join(&name)) {
                    Ok(()) => return Ok(name),
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(e.into()),
                }
            }
            Err(Fault::invalid("errors.too_many_copies"))
        });
        if placed.is_err() {
            let _ = fs::remove_file(&draft);
        }
        Ok(BatchSaveReportResponse {
            file_name: DisplayText(placed?),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spreadsheet_never_runs_a_photo_name() {
        for name in ["=cmd|' /C calc'!A0", "+1", "-1", "@SUM(A1)", "\t=1"] {
            assert!(cell(name).starts_with("\"'"), "{name}");
        }
        assert_eq!(cell("a;\"b\".jpg"), "\"a;\"\"b\"\".jpg\"");
        let line = Line {
            name: "=1+1.jpg".into(),
            state: JobState::Completed,
            error: None,
            from: PixelSize {
                width: 30,
                height: 20,
            },
            made: Some(PixelSize {
                width: 60,
                height: 40,
            }),
            elapsed_ms: 1250,
            learnt: false,
            files: 2,
        };
        let text = csv(&[line], true);
        assert!(text.starts_with('\u{feff}'));
        assert!(
            text.ends_with("\"'=1+1.jpg\";Terminée;;30;20;60;40;1,2;Classique;2\r\n"),
            "{text}"
        );
    }
}
