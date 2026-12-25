//! Fixe dans l'application l'empreinte des programmes et des bibliothèques livrés avec elle, et
//! n'autorise à la fenêtre que les commandes du contrat.

use std::{env, error::Error, fs, path::Path};

use sha2::{Digest, Sha256};

/// Fichier livré, et nom de son empreinte dans l'application.
const SHIPPED: [(&str, &str); 8] = [
    (
        "tp-photo-engine-x86_64-pc-windows-msvc.exe",
        "TP_ENGINE_SHA256",
    ),
    ("tp-raw.dll", "TP_RAW_SHA256"),
    (
        "tp-ai-engine-x86_64-pc-windows-msvc.exe",
        "TP_FINDER_SHA256",
    ),
    ("onnxruntime.dll", "TP_RUNTIME_SHA256"),
    ("msvcp140.dll", "TP_MSVCP140_SHA256"),
    ("msvcp140_1.dll", "TP_MSVCP140_1_SHA256"),
    ("vcruntime140.dll", "TP_VCRUNTIME140_SHA256"),
    ("vcruntime140_1.dll", "TP_VCRUNTIME140_1_SHA256"),
];

/// Nom de la fonction Rust d'une commande : `recipe.pickWhite` donne `recipe_pick_white`.
fn function(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c == '.' || c.is_ascii_uppercase() {
            out.push('_');
        }
        if c != '.' {
            out.push(c.to_ascii_lowercase());
        }
    }
    out
}

fn main() -> Result<(), Box<dyn Error>> {
    // Sans eux, l'application compile pour les contrôles mais ne traite rien.
    for (file, name) in SHIPPED {
        let file = format!("binaries/{file}");
        println!("cargo:rerun-if-changed={file}");
        let hash = match fs::read(&file) {
            Ok(bytes) => Sha256::digest(bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            Err(_) if env::var("PROFILE")? == "debug" => String::new(),
            Err(_) => return Err(format!("{file} absent : lancer scripts/build.ps1").into()),
        };
        println!("cargo:rustc-env={name}={hash}");
    }

    let list = Path::new("../../../contracts/samples/commands.json");
    println!("cargo:rerun-if-changed={}", list.display());
    let samples: serde_json::Value = serde_json::from_str(&fs::read_to_string(list)?)?;
    let names = samples.as_object().ok_or("liste des commandes illisible")?;
    let mut commands = vec!["connect", "appearance", "reopen"];
    let names: Vec<String> = names.keys().map(|n| function(n)).collect();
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
