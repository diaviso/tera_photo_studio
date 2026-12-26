//! Diagnostic à donner à quelqu'un qui aide (doc 12). L'utilisateur le relit, puis enregistre
//! exactement ce qu'il a relu. Des versions, des mesures et des mots de l'application : jamais
//! une photo, un nom de fichier, un dossier, un nom de personne ni une clé.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Write;

use rusqlite::Connection;
use serde::Serialize;
use tp_platform::system;
use tp_protocol::care::{DiagnosticsExportRequest, DiagnosticsExportResponse};
use tp_protocol::catalog::COMMANDS;
use tp_protocol::commands::GrantKind;
use tp_protocol::common::*;
use tp_protocol::settings::Language;

use crate::db::SCHEMA;
use crate::fault::{Fault, Result};
use crate::names::{display, publish_free};
use crate::settings::work_folder;
use crate::time::{now_ms, text};
use crate::{Inner, backup, lock};

/// Lignes du journal montrées, les plus récentes.
const LINES: usize = 200;
/// Mots que l'application écrit elle-même dans son journal, en plus des noms de commandes.
const EVENTS: [&str; 27] = [
    "analyze.photo",
    "backup.daily",
    "drop",
    "enhance",
    "enhance.model",
    "export.file",
    "finish",
    "flow.deliver",
    "guard",
    "import.file",
    "models.catalog",
    "models.engine",
    "models.finish",
    "models.install",
    "models.quarantine",
    "models.queue",
    "models.recover",
    "people",
    "people.load",
    "people.photo",
    "people.start",
    "preview",
    "queue",
    "start",
    "stop",
    "thumbnail",
    "updates.sweep",
];
/// Familles des clés de texte de l'application.
const REASONS: [&str; 10] = [
    "backup", "enhance", "errors", "export", "files", "guard", "models", "people", "policy",
    "updates",
];

/// Une ligne du journal, si chacun de ses mots est de l'application. Un mot inconnu devient `…`.
fn safe(line: &str) -> Option<String> {
    let mut words = line.splitn(3, ' ');
    let at = words.next()?;
    let dated = at.len() == 24
        && at
            .bytes()
            .all(|b| b.is_ascii_digit() || b"-:.TZ".contains(&b));
    let what = words.next()?;
    let known = EVENTS.contains(&what) || COMMANDS.iter().any(|(name, _)| *name == what);
    let why = words.next().unwrap_or_default().trim();
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
    let ours = why.is_empty()
        || why
            .split_once('.')
            .is_some_and(|(family, rest)| REASONS.contains(&family) && rest.bytes().all(plain));
    dated.then(|| {
        let (what, why) = (if known { what } else { "…" }, if ours { why } else { "…" });
        format!("{at} {what} {why}").trim_end().to_owned()
    })
}

/// Valeurs d'une section de réglages : des mots, des nombres, des oui ou non.
fn values(section: &impl Serialize) -> Result<String> {
    let all = serde_json::to_value(section)?;
    let fields = all.as_object().into_iter().flatten();
    let text: Vec<String> = fields
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    Ok(text.join(" "))
}

/// Lignes comptées d'une requête : ses colonnes de mots, puis le nombre.
fn tally(db: &Connection, out: &mut String, title: &str, sql: &str) -> Result<()> {
    let mut q = db.prepare(sql)?;
    let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?)))?;
    for row in rows {
        let (words, n) = row?;
        let _ = writeln!(out, "{title} {words} : {n}");
    }
    Ok(())
}

impl Inner {
    fn describe_all(&self) -> Result<String> {
        const MB: u64 = 1 << 20;
        let settings = lock(&self.settings).clone();
        let french = match settings.display.language {
            Language::Auto => system::speaks_french(),
            Language::Fr => true,
            Language::En => false,
        };
        let say = |fr: &'static str, en: &'static str| if french { fr } else { en };
        let mut out = String::new();
        let mut line = |text: &str| {
            out.push_str(text);
            out.push('\n');
        };
        line(say(
            "Diagnostic de TeraPhoto Studio",
            "TeraPhoto Studio diagnostic report",
        ));
        line(say(
            "Ce texte ne contient ni photo, ni nom de fichier, ni dossier, ni nom de personne, ni clé.",
            "This text contains no photo, file name, folder, person's name or key.",
        ));
        line(&text(now_ms()).0);

        line(say("\n[Application]", "\n[Application]"));
        line(&format!("version {}", self.config.version));
        line(&format!("catalogue {SCHEMA}"));
        let (name, build) = system::windows_version();
        line(&format!("{} ({})", display(&name).0, display(&build).0));

        line(say("\n[Ordinateur]", "\n[Computer]"));
        line(&display(&system::cpu_name().unwrap_or_default()).0);
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        line(&format!("threads {threads}"));
        line(&format!("RAM {} MB", system::memory() / MB));
        for gpu in system::gpus() {
            line(&format!(
                "GPU {}, {} MB",
                display(&gpu.name).0,
                gpu.memory / MB
            ));
        }

        line(say("\n[Moteurs]", "\n[Engines]"));
        line(&format!("RAW {}", self.launcher.reads_raw()));
        let heic = self.launcher.heic.as_ref();
        let own = heic.is_some_and(|h| h.hold().is_none() && h.hold_any().is_some());
        let own = if own { ", replaced" } else { "" };
        line(&format!("HEIC {}{own}", self.launcher.reads_heic()));
        line(&format!("AI {}", self.config.detector.is_some()));
        line(&format!(
            "engine memory {} MB",
            self.launcher.max_memory / MB
        ));

        line(say("\n[Place]", "\n[Space]"));
        let s = self.storage()?;
        for (name, bytes) in [
            ("work", s.work_bytes),
            ("work limit", s.work_limit_bytes),
            ("free", s.free_bytes),
            ("catalogue", s.catalog_bytes),
            ("backups", s.backup_bytes),
        ] {
            line(&format!("{name} {} MB", bytes / MB));
        }
        let chosen = self.db(|db| Ok(work_folder(db).is_some()))?;
        line(&format!(
            "work folder chosen {chosen}, missing {}",
            s.work_folder_missing
        ));

        line(say("\n[Réglages]", "\n[Settings]"));
        line(&format!("display {}", values(&settings.display)?));
        line(&format!("library {}", values(&settings.library)?));
        line(&format!("resources {}", values(&settings.resources)?));
        line(&format!("export {}", values(&settings.export)?));
        line(&format!("backup {}", values(&settings.backup)?));

        line(say("\n[Sauvegardes]", "\n[Backups]"));
        let copies = backup::list(&self.folders.backups);
        line(&format!("total {}", copies.len()));
        if let Some((last, _)) = copies.first() {
            line(&last.created_at.0);
        }

        line(say("\n[Contenu]", "\n[Contents]"));
        self.db(|db| {
            let photos = "SELECT media_type, count(*) FROM assets GROUP BY 1 ORDER BY 1";
            tally(db, &mut out, "photos", photos)?;
            let jobs = "SELECT kind || ' ' || state || ' ' || coalesce(error_code, ''), count(*)
                        FROM jobs GROUP BY 1 ORDER BY 1";
            tally(db, &mut out, "jobs", jobs)?;
            let models = "SELECT source || ' ' || state, count(*) FROM models GROUP BY 1";
            tally(db, &mut out, "models", models)
        })?;

        out.push_str(say("\n[Journal]\n", "\n[Log]\n"));
        let _guard = lock(&self.log);
        let read = |name: &str| fs::read(self.folders.log.join(name)).unwrap_or_default();
        let log = [read("app.old.log"), read("app.log")].concat();
        let log = String::from_utf8_lossy(&log);
        let lines: Vec<String> = log.lines().filter_map(safe).collect();
        for l in &lines[lines.len().saturating_sub(LINES)..] {
            out.push_str(l);
            out.push('\n');
        }
        Ok(out)
    }

    /// Sans dossier : écrit le texte et le rend, à relire. Avec un dossier : enregistre celui
    /// qui vient d'être relu, au mot près.
    pub fn export_diagnostic(
        &self,
        r: &DiagnosticsExportRequest,
    ) -> Result<DiagnosticsExportResponse> {
        let Some(id) = r.grant_id else {
            let text = self.describe_all()?;
            lock(&self.diagnostic).clone_from(&text);
            return Ok(DiagnosticsExportResponse {
                text,
                file_name: None,
            });
        };
        let folder = self.granted(id, Some(GrantKind::Folder))?;
        let text = lock(&self.diagnostic).clone();
        if text.is_empty() {
            return Err(Fault::invalid("errors.not_possible_now"));
        }
        let draft = folder.join(format!(".teraphoto-{}.partial", JobId::random().0));
        let written = File::create_new(&draft).and_then(|mut f| {
            f.write_all(text.replace('\n', "\r\n").as_bytes())?;
            f.sync_all()
        });
        let placed = written
            .and_then(|()| publish_free(&draft, &folder, "Diagnostic TeraPhoto Studio", "txt"));
        if placed.is_err() {
            let _ = fs::remove_file(&draft);
        }
        Ok(DiagnosticsExportResponse {
            text,
            file_name: Some(DisplayText(placed?)),
        })
    }

    /// Efface le journal d'incidents. Il recommence aussitôt, vide.
    pub fn clear_diagnostic(&self) -> Result<Empty> {
        let _guard = lock(&self.log);
        lock(&self.diagnostic).clear();
        for name in ["app.log", "app.old.log"] {
            match fs::remove_file(self.folders.log.join(name)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        Ok(Empty {})
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_log_keeps_only_our_own_words() {
        let at = "2026-12-25T10:00:00.000Z";
        let kept = format!("{at} export.file errors.disk");
        assert_eq!(safe(&kept).unwrap(), kept);
        assert_eq!(
            safe(&format!("{at} start ")).unwrap(),
            format!("{at} start")
        );
        for (line, want) in [
            ("asset.import C:\\Users\\quelqu-un\\a.jpg", "asset.import …"),
            ("mariage.jpg errors.disk", "… errors.disk"),
            ("guard awa.ndiaye", "guard …"),
            ("enhance empreinte annoncée fausse", "enhance …"),
        ] {
            assert_eq!(
                safe(&format!("{at} {line}")).unwrap(),
                format!("{at} {want}")
            );
        }
        assert_eq!(safe("Awa Ndiaye 2026"), None);
        assert_eq!(safe(""), None);
    }
}
