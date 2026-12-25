//! Fixe l'empreinte du moteur photo dans l'application, et n'autorise à la fenêtre que
//! les commandes du contrat.

use std::{env, error::Error, fs, path::Path};

use sha2::{Digest, Sha256};

const ENGINE: &str = "binaries/tp-photo-engine-x86_64-pc-windows-msvc.exe";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed={ENGINE}");
    let hash = match fs::read(ENGINE) {
        Ok(bytes) => Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
        // Sans moteur, l'application compile pour les contrôles mais ne traite rien.
        Err(_) if env::var("PROFILE")? == "debug" => String::new(),
        Err(_) => return Err("moteur photo absent : lancer scripts/build.ps1".into()),
    };
    println!("cargo:rustc-env=TP_ENGINE_SHA256={hash}");

    let list = Path::new("../../../contracts/samples/commands.json");
    println!("cargo:rerun-if-changed={}", list.display());
    let samples: serde_json::Value = serde_json::from_str(&fs::read_to_string(list)?)?;
    let names = samples.as_object().ok_or("liste des commandes illisible")?;
    let mut commands = vec!["connect", "appearance", "reopen"];
    let names: Vec<String> = names.keys().map(|n| n.replace('.', "_")).collect();
    commands.extend(names.iter().map(String::as_str));
    let commands: &'static [&'static str] = commands
        .iter()
        .map(|c| &*c.to_string().leak())
        .collect::<Vec<_>>()
        .leak();
    let manifest = tauri_build::AppManifest::new().commands(commands);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))?;
    Ok(())
}
