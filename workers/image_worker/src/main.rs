#![windows_subsystem = "windows"]

use std::process::ExitCode;

/// Lancé par le cœur, dans son dossier de travail, avec des tubes pour toute liaison.
fn main() -> ExitCode {
    match tp_image_worker::serve(std::io::stdin(), std::io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
