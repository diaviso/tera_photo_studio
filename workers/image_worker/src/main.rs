#![windows_subsystem = "windows"]

use std::process::ExitCode;

/// Lancé par le cœur, dans son dossier de travail, avec des tubes pour toute liaison.
fn main() -> ExitCode {
    // Le cœur a contrôlé l'empreinte de chaque lecteur avant de passer son argument.
    if let Ok(me) = std::env::current_exe() {
        for reader in std::env::args().skip(1) {
            match reader.as_str() {
                "--raw" => tp_image_worker::load_raw(&me.with_file_name("tp-raw.dll")),
                "--heic" => tp_image_worker::load_heic(&me.with_file_name("tp-heic.dll")),
                _ => false,
            };
        }
    }
    match tp_image_worker::serve(std::io::stdin(), std::io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
