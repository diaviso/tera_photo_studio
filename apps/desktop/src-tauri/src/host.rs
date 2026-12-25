//! Ce que le cœur demande à la fenêtre : boîtes de Windows, événements, pixels.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tp_core::Host;
use tp_protocol::commands::PickerPurpose;
use tp_protocol::events::EventMessage;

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
}

#[cfg(test)]
mod tests {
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
}
