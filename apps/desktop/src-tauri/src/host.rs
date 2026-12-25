//! Ce que le cœur demande à la fenêtre : boîtes de Windows, événements, pixels.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tp_core::{Host, Question, Secret};
use tp_platform::system;
use tp_protocol::commands::PickerPurpose;
use tp_protocol::common::{IdentityMode, PixelSize};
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

/// Somme en dollars, arrondie au centime supérieur.
fn dollars(micros: u64, french: bool) -> String {
    let cents = micros.div_ceil(10_000);
    let (whole, rest) = (cents / 100, cents % 100);
    if french {
        format!("{whole},{rest:02} $ US")
    } else {
        format!("US${whole}.{rest:02}")
    }
}

/// Adresse ou nom d'outil : coupé, il pourrait passer pour un autre. Il se montre entier.
fn long(text: &str) -> String {
    text.chars().filter(|c| c.is_ascii_graphic()).collect()
}

fn french(language: Language) -> bool {
    match language {
        Language::Auto => system::speaks_french(),
        Language::Fr => true,
        Language::En => false,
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
        Question::AllowServices => {
            if french {
                let text = "Autoriser les services externes ?\n\nAujourd'hui, tout se calcule sur \
                            cet ordinateur. Si vous acceptez, vous pourrez confier une photo à un \
                            service payant, ou interroger un serveur d'outils. Rien ne part \
                            maintenant : chaque envoi vous sera demandé à part.\n\nVous pourrez \
                            revenir au « local uniquement » à tout moment.";
                (text.to_owned(), "Autoriser", "Rester en local")
            } else {
                let text = "Allow external services?\n\nToday, everything is computed on this \
                            computer. If you accept, you will be able to hand a photo to a paid \
                            service, or query a tool server. Nothing leaves now: each sending \
                            will be asked separately.\n\nYou can return to \"local only\" at any \
                            time.";
                (text.to_owned(), "Allow", "Stay local")
            }
        }
        Question::Budget { micros } => {
            let sum = dollars(*micros, french);
            if french {
                let text = format!(
                    "Porter le budget des services externes à {sum} par mois ?\n\nL'application \
                     refusera tout envoi qui le dépasserait. Elle ne remplace pas la limite que \
                     vous pouvez fixer chez le service lui-même."
                );
                (text, "Fixer ce budget", "Ne rien changer")
            } else {
                let text = format!(
                    "Set the external services budget to {sum} a month?\n\nThe application will \
                     refuse any sending that would exceed it. It does not replace the limit you \
                     can set with the service itself."
                );
                (text, "Set this budget", "Change nothing")
            }
        }
        Question::SendPhoto {
            photo,
            service,
            model,
            version,
            sent,
            made,
            estimate,
            most,
            minutes,
        } => {
            let photo = shown(photo);
            let size = |s: &PixelSize| format!("{} × {}", s.width, s.height);
            let (sent, made, most) = (size(sent), size(made), dollars(*most, french));
            let about = estimate.map(|e| dollars(e, french));
            if french {
                let version = version.unwrap_or("non précisée par le service");
                let about = about.map_or("Coût inconnu d'avance".into(), |e| {
                    format!("Coût estimé : {e}")
                });
                let text = format!(
                    "Envoyer « {photo} » à {service} ?\n\nUne copie développée ({sent}), sans date, \
                     lieu ni nom, partira vers ce service hors de cet ordinateur. Modèle : {model}, \
                     version {version}. Retour demandé : {made}.\n\n{about}, réservé au plus : \
                     {most}. Accord valable {minutes} minutes, pour un seul envoi."
                );
                (text, "Envoyer et payer", "Ne pas envoyer")
            } else {
                let version = version.unwrap_or("not stated by the service");
                let about = about.map_or("Cost unknown in advance".into(), |e| {
                    format!("Estimated cost: {e}")
                });
                let text = format!(
                    "Send \"{photo}\" to {service}?\n\nA developed copy ({sent}), without date, \
                     place or name, will leave this computer for that service. Model: {model}, \
                     version {version}. Requested result: {made}.\n\n{about}, at most {most} set \
                     aside. Valid for {minutes} minutes and a single sending."
                );
                (text, "Send and pay", "Do not send")
            }
        }
        Question::RegisterServer {
            name,
            address,
            token,
        } => {
            let (name, address) = (shown(name), long(address));
            if french {
                let next = if *token {
                    " Windows vous demandera ensuite son jeton d'accès."
                } else {
                    ""
                };
                let text = format!(
                    "Ajouter le serveur d'outils « {name} » ?\n\nAdresse : {address}\n\nIl verra \
                     l'adresse Internet de cet ordinateur et les textes que vous choisirez de lui \
                     envoyer, jamais une photo. L'application ne peut pas vérifier à qui il \
                     appartient.{next}"
                );
                (text, "Ajouter", "Ne pas ajouter")
            } else {
                let next = if *token {
                    " Windows will then ask for its access token."
                } else {
                    ""
                };
                let text = format!(
                    "Add the tool server \"{name}\"?\n\nAddress: {address}\n\nIt will see this \
                     computer's Internet address and the text you choose to send, never a photo. \
                     The application cannot check who owns it.{next}"
                );
                (text, "Add", "Do not add")
            }
        }
        Question::CallTool {
            server,
            tool,
            arguments,
        } => {
            let (server, tool) = (shown(server), long(tool));
            if french {
                let text = format!(
                    "Appeler l'outil {tool} de « {server} » ?\n\nVoici exactement ce qui sera \
                     envoyé :\n{arguments}\n\nLa réponse ne pourra être qu'une suggestion de \
                     réglages. Rien ne sera appliqué sans vous."
                );
                (text, "Envoyer", "Ne pas envoyer")
            } else {
                let text = format!(
                    "Call the tool {tool} of \"{server}\"?\n\nThis is exactly what will be \
                     sent:\n{arguments}\n\nThe answer can only be a suggestion of settings. \
                     Nothing will be applied without you."
                );
                (text, "Send", "Do not send")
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
            (PickerPurpose::Extension, _) => {
                let dialog = dialog.add_filter("TeraPhoto (.teraplug)", &["teraplug"]);
                one(dialog.blocking_pick_file())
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
        let (text, yes, no) = words(asked, french(language));
        let window = self.app.get_webview_window("main");
        question::ask(window.as_ref(), crate::TITLE, &text, [yes, no])
    }

    fn secret(&self, service: &str, language: Language) -> std::io::Result<Option<Secret>> {
        let service = shown(service);
        let text = if french(language) {
            format!(
                "Collez la clé d'accès de {service} dans le champ du mot de passe. Windows la \
                 garde chiffrée pour votre compte ; l'application ne l'affiche jamais."
            )
        } else {
            format!(
                "Paste the {service} access key in the password field. Windows keeps it encrypted \
                 for your account; the application never shows it."
            )
        };
        let window = self.app.get_webview_window("main");
        let above = window.and_then(|w| w.hwnd().ok());
        let above = above.map_or(0, |h| h.0 as isize);
        tp_platform::secret::prompt(above, crate::TITLE, &text)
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
                    Question::SendPhoto {
                        photo,
                        service: "fal.ai",
                        model: "SeedVR2",
                        version: None,
                        sent: PixelSize {
                            width: 3000,
                            height: 2000,
                        },
                        made: PixelSize {
                            width: 6000,
                            height: 4000,
                        },
                        estimate: Some(24_000),
                        most: 48_000,
                        minutes: 15,
                    },
                    Question::RegisterServer {
                        name: photo,
                        address: "outils.example.com/mcp",
                        token: true,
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
        assert_eq!(dollars(24_001, true), "0,03 $ US");
        assert_eq!(dollars(12_000_000, false), "US$12.00");
        for french in [true, false] {
            let call = Question::CallTool {
                server: "Atelier",
                tool: "suggest_recipe",
                arguments: r#"{"mood":"doux"}"#,
            };
            assert!(words(&call, french).0.contains(r#"{"mood":"doux"}"#));
            let budget = Question::Budget { micros: 5_000_000 };
            for q in [budget, Question::AllowServices] {
                let (text, yes, no) = words(&q, french);
                assert!(!text.contains("  ") && yes != no);
            }
        }
        assert_eq!(shown(&long).chars().count(), 59);
        assert!(shown(&long).ends_with("Oui.jpg"));
    }
}
