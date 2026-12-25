#![windows_subsystem = "windows"]

use std::process::ExitCode;

/// Lancé par le cœur, dans son dossier de travail, avec des tubes pour toute liaison.
fn main() -> ExitCode {
    // Le cœur a contrôlé l'empreinte du lecteur RAW avant de passer cet argument.
    if std::env::args().nth(1).as_deref() == Some("--raw")
        && let Ok(me) = std::env::current_exe()
    {
        tp_image_worker::load_raw(&me.with_file_name("tp-raw.dll"));
    }
    match tp_image_worker::serve(std::io::stdin(), std::io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
