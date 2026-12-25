//! Ce que le cœur demande à la fenêtre : boîtes de Windows, événements, pixels.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tp_core::{Host, Question};
use tp_platform::system;
use tp_protocol::commands::PickerPurpose;
use tp_protocol::common::IdentityMode;
use tp_protocol::events::EventMessage;
use tp_protocol::settings::Language;

use crate::question;
use crate::shared::Shared;

pub struct Window {
    app: AppHandle,
    shared: Arc<Shared>,
}

impl Window {
    pub fn new(app: AppHandle, shared: Arc<Shared>) -> Self {
        Self { app, shared }
    }
}

/// L'Explorateur ne comprend pas la forme longue `\\?\C:\…` rendue par Windows.
fn ordinary(path: &Path) -> String {
    let text = path.to_string_lossy();
    match (text.strip_prefix(r"\\?\UNC\"), text.strip_prefix(r"\\?\")) {
        (Some(rest), _) => format!(r"\\{rest}"),
        (None, Some(rest)) => rest.to_owned(),
        _ => text.into_owned(),
    }
}

/// Nom d'un mode, dans la phrase « Passer en mode … ».
fn mode(mode: IdentityMode, french: bool) -> &'static str {
    match (mode, french) {
        (IdentityMode::Strict, _) => "Strict",
        (IdentityMode::Pro, _) => "Pro",
        (IdentityMode::Restoration, true) => "Restauration",
        (IdentityMode::Restoration, false) => "Restoration",
        (IdentityMode::Documentary, true) => "Documentaire",
        (IdentityMode::Documentary, false) => "Documentary",
    }
}

/// Nom de photo montré dans une boîte : assez court pour y tenir, sans caractère qui en
/// changerait la mise en page.
fn shown(name: &str) -> String {
    let plain = name
        .chars()
        .filter(|c| !c.is_control() && !matches!(*c, '\u{200e}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'));
    let plain: Vec<char> = plain.collect();
    if plain.len() <= 60 {
        return plain.into_iter().collect();
    }
    let (start, end) = (&plain[..40], &plain[plain.len() - 18..]);
    let both = start.iter().chain(&['…']).chain(end);
    both.collect()
}

/// Texte d'une question : le message, ce qui accepte, ce qui refuse.
/// Taille en mégaoctets, arrondie au dixième supérieur.
fn weight(bytes: u64, french: bool) -> String {
    let tenths = bytes.div_ceil(100_000);
    let (whole, rest) = (tenths / 10, tenths % 10);
    if french {
        format!("{whole},{rest} Mo")
    } else {
        format!("{whole}.{rest} MB")
    }
}

fn words(question: &Question<'_>, french: bool) -> (String, &'static str, &'static str) {
    match question {
        Question::WeakerMode { photo, from, to } => {
            let pro = *to == IdentityMode::Pro;
            let (photo, from, to) = (shown(photo), mode(*from, french), mode(*to, french));
            if french {
                let effect = if pro {
                    "Le bruit et la netteté pourront être corrigés aussi sur les visages, dans \
                     des bornes étroites. Chaque résultat sera comparé à la photo ; si un visage \
                     change trop, il sera refusé ou soumis à votre avis."
                } else {
                    "Les visages resteront protégés, mais les couleurs et la lumière pourront \
                     changer davantage qu'en mode Documentaire."
                };
                let text = format!(
                    "Passer « {photo} » du mode {from} au mode {to} ?\n\nCe mode protège moins. \
                     {effect}\n\nCela ne concerne que cette photo."
                );
                (text, "Changer de mode", "Garder la protection")
            } else {
                let effect = if pro {
                    "Noise and sharpness may then be corrected on faces too, within narrow \
                     limits. Each result will be compared with the photo; if a face changes too \
                     much, it will be refused or shown to you for a decision."
                } else {
                    "Faces stay protected, but colours and light may change more than in \
                     Documentary mode."
                };
                let text = format!(
                    "Switch \"{photo}\" from {from} mode to {to} mode?\n\nThis mode protects \
                     less. {effect}\n\nThis applies to this photo only."
                );
                (text, "Change mode", "Keep protection")
            }
        }
        Question::AcceptResult { photo } => {
            let photo = shown(photo);
            if french {
                let text = format!(
                    "Accepter le résultat de « {photo} » ?\n\nLe contrôle a mesuré sur les \
                     personnes un écart à regarder avec la photo d'origine. L'avez-vous comparé \
                     à la photo, et vous convient-il ?"
                );
                (text, "Accepter ce résultat", "Ne pas accepter")
            } else {
                let text = format!(
                    "Accept the result for \"{photo}\"?\n\nThe check measured a difference \
                     on people that deserves a look. Have you compared it with the photo, and \
                     are you happy with it?"
                );
                (text, "Accept this result", "Do not accept")
            }
        }
        Question::NobodyThere { photo } => {
            let photo = shown(photo);
            if french {
                let text = format!(
                    "Dire qu'il n'y a personne sur « {photo} » ?\n\nL'application pense y avoir \
                     vu quelqu'un. Si vous confirmez, plus aucun visage n'y sera protégé."
                );
                (text, "Il n'y a personne", "Garder la protection")
            } else {
                let text = format!(
                    "Say that nobody is in \"{photo}\"?\n\nThe application thinks it saw \
                     someone. If you confirm, no face will be protected in this photo."
                );
                (text, "Nobody is there", "Keep protection")
            }
        }
        Question::InstallModel {
            name,
            publisher,
            license,
            host,
            bytes,
        } => {
            let (publisher, license, host) = (shown(publisher), shown(license), shown(host));
            let size = weight(*bytes, french);
            if french {
                let text = format!(
                    "Installer « {} » ?\n\nL'application va se connecter à {host} pour télécharger \
                     {size}. Ce site verra l'adresse Internet de cet ordinateur ; aucune photo ni \
                     information sur vous ne lui est envoyée.\n\nAuteur : {publisher}. \
                     Licence : {license}.",
                    shown(&name.fr.0)
                );
                (text, "Télécharger", "Ne pas se connecter")
            } else {
                let text = format!(
                    "Install \"{}\"?\n\nThe application will connect to {host} and download \
                     {size}. That site will see this computer's Internet address; no photo and no \
                     information about you is sent.\n\nAuthor: {publisher}. Licence: {license}.",
                    shown(&name.en.0)
                );
                (text, "Download", "Do not connect")
            }
        }
        Question::ImportModel { file, bytes } => {
            let (file, size) = (shown(file), weight(*bytes, french));
            if french {
                let text = format!(
                    "Importer « {file} » ({size}) ?\n\nL'application ne connaît ni l'origine ni les \
                     droits de ce modèle. Vérifiez vous-même que sa licence permet votre usage. \
                     Il peut inventer des détails ; il n'agira jamais sur les zones protégées."
                );
                (text, "Importer", "Ne pas importer")
            } else {
                let text = format!(
                    "Import \"{file}\" ({size})?\n\nThe application knows neither the origin nor \
                     the rights of this model. Check for yourself that its licence allows your \
                     use. It may invent details; it will never act on protected areas."
                );
                (text, "Import", "Do not import")
            }
        }
    }
}

impl Host for Window {
    fn pick(&self, purpose: PickerPurpose, multiple: bool) -> Vec<PathBuf> {
        let mut dialog = self.app.dialog().file();
        if let Some(window) = self.app.get_webview_window("main") {
            dialog = dialog.set_parent(&window);
        }
        let one = |f: Option<FilePath>| f.map(|f| vec![f]);
        let chosen = match (purpose, multiple) {
            (PickerPurpose::ImportFiles, many) => {
                let dialog = dialog.add_filter("Photos", &tp_core::photo_extensions());
                if many {
                    dialog.blocking_pick_files()
                } else {
                    one(dialog.blocking_pick_file())
                }
            }
            (PickerPurpose::ColourTables, many) => {
                let dialog = dialog.add_filter("LUT (.cube)", &["cube"]);
                if many {
                    dialog.blocking_pick_files()
                } else {
                    one(dialog.blocking_pick_file())
                }
            }
            (PickerPurpose::Workflows, many) => {
                let dialog = dialog.add_filter("TeraPhoto (.teraflow)", &["teraflow"]);
                if many {
                    dialog.blocking_pick_files()
                } else {
                    one(dialog.blocking_pick_file())
                }
            }
            (PickerPurpose::Styles, many) => {
                let dialog = dialog.add_filter("TeraPhoto (.terapreset)", &["terapreset"]);
                if many {
                    dialog.blocking_pick_files()
                } else {
                    one(dialog.blocking_pick_file())
                }
            }
            (PickerPurpose::Watermark, _) => {
                let kinds = ["png", "webp", "tif", "tiff", "jpg", "jpeg"];
                one(dialog.add_filter("Logo", &kinds).blocking_pick_file())
            }
            (PickerPurpose::ModelFile, _) => {
                one(dialog.add_filter("ONNX", &["onnx"]).blocking_pick_file())
            }
            (PickerPurpose::ImportFolder | PickerPurpose::SearchFolder, true) => {
                dialog.blocking_pick_folders()
            }
            _ => one(dialog.blocking_pick_folder()),
        };
        let paths = chosen.unwrap_or_default().into_iter();
        paths.filter_map(|p| p.into_path().ok()).collect()
    }

    fn emit(&self, event: &EventMessage) {
        let _ = self.app.emit_to("main", "tp:event", event);
    }

    fn show(&self, generation: u32, pixels: &[u8]) -> Option<u32> {
        self.shared.write(generation, pixels)
    }

    fn reveal(&self, file: &Path) {
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        // Un nom de fichier Windows ne peut pas contenir de guillemet.
        let _ = Command::new(Path::new(&windows).join("explorer.exe"))
            .raw_arg(format!("/select,\"{}\"", ordinary(file)))
            .spawn();
    }

    fn confirm(&self, asked: &Question<'_>, language: Language) -> bool {
        let french = match language {
            Language::Auto => system::speaks_french(),
            Language::Fr => true,
            Language::En => false,
        };
        let (text, yes, no) = words(asked, french);
        let window = self.app.get_webview_window("main");
        question::ask(window.as_ref(), crate::TITLE, &text, [yes, no])
    }
}

#[cfg(test)]
mod tests {
    use tp_protocol::common::DisplayText;
    use tp_protocol::hub::LocalText;

    use super::*;

    #[test]
    fn paths_the_explorer_understands() {
        let path = |p: &str| ordinary(Path::new(p));
        assert_eq!(path(r"\\?\C:\Été\a.jpg"), r"C:\Été\a.jpg");
        assert_eq!(
            path(r"\\?\UNC\serveur\photos\a.jpg"),
            r"\\serveur\photos\a.jpg"
        );
        assert_eq!(path(r"D:\a.jpg"), r"D:\a.jpg");
    }

    #[test]
    fn a_question_names_the_photo_and_never_breaks() {
        let from = IdentityMode::Strict;
        let to = IdentityMode::Pro;
        let long = format!("{}\u{202e}gpj.\n\nOui.jpg", "a".repeat(300));
        for french in [true, false] {
            assert!(weight(1_361_094, french).starts_with(if french { "1,4" } else { "1.4" }));
            for photo in ["Été 2024.jpg", &long] {
                let name = LocalText {
                    fr: DisplayText(photo.into()),
                    en: DisplayText(photo.into()),
                };
                let questions = [
                    Question::WeakerMode { photo, from, to },
                    Question::WeakerMode {
                        photo,
                        from: IdentityMode::Documentary,
                        to: from,
                    },
                    Question::AcceptResult { photo },
                    Question::NobodyThere { photo },
                    Question::InstallModel {
                        name: &name,
                        publisher: photo,
                        license: "MIT",
                        host: "example.com",
                        bytes: 117_085_438,
                    },
                    Question::ImportModel {
                        file: photo,
                        bytes: 1,
                    },
                ];
                for question in questions {
                    let (text, yes, no) = words(&question, french);
                    assert!(text.contains(&shown(photo)) && yes != no);
                    assert!(text.len() < 700 && !text.contains('\u{202e}'));
                    assert!(!text.contains("  "), "{text}");
                }
            }
        }
        assert_eq!(shown(&long).chars().count(), 59);
        assert!(shown(&long).ends_with("Oui.jpg"));
    }
}
