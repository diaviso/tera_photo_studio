//! Écrit les schémas : `cargo run -p tp-protocol --example schemas -- contracts/schemas`.
//! Avec `--check`, compare sans écrire et échoue au premier écart.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> std::io::Result<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let check = args.iter().any(|a| a == "--check");
    let Some(dir) = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
    else {
        eprintln!("usage : schemas [--check] <dossier>");
        return Ok(ExitCode::from(2));
    };
    let mut stale = 0;
    for (name, text) in tp_protocol::schemas::files() {
        let path = dir.join(name);
        if !check {
            std::fs::write(&path, &text)?;
            println!("écrit {}", path.display());
        } else if std::fs::read_to_string(&path).ok().as_deref() != Some(&text) {
            eprintln!("périmé : {}", path.display());
            stale += 1;
        }
    }
    Ok(if stale == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
