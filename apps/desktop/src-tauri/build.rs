//! Fixe dans l'application l'empreinte des programmes et des bibliothèques livrés avec elle, et
//! n'autorise à la fenêtre que les commandes du contrat.

use std::{env, error::Error, fs, path::Path};

use sha2::{Digest, Sha256};

/// Fichier livré, et nom de son empreinte dans l'application.
const SHIPPED: [(&str, &str); 10] = [
    (
        "tp-photo-engine-x86_64-pc-windows-msvc.exe",
        "TP_ENGINE_SHA256",
    ),
    ("tp-raw.dll", "TP_RAW_SHA256"),
    ("tp-heic.dll", "TP_HEIC_SHA256"),
    (
        "tp-ai-engine-x86_64-pc-windows-msvc.exe",
        "TP_FINDER_SHA256",
    ),
    ("onnxruntime.dll", "TP_RUNTIME_SHA256"),
    ("DirectML.dll", "TP_DIRECTML_SHA256"),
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

    // Catalogue des modèles, avec la clé publique qui le vérifie. Sans signature, l'application le
    // dit et n'installe rien depuis Internet (ADR-18).
    println!("cargo:rerun-if-env-changed=TP_CATALOG_DIR");
    let folder = env::var("TP_CATALOG_DIR").unwrap_or_else(|_| "../../../models".into());
    let folder = Path::new(&folder);
    println!("cargo:rerun-if-changed={}", folder.display());
    let catalog = fs::read(folder.join("catalogue.json"))?;
    fs::write(
        Path::new(&env::var("OUT_DIR")?).join("catalogue.json"),
        catalog,
    )?;
    for (file, name) in [
        ("catalogue.pub", "TP_CATALOG_KEY"),
        ("catalogue.sig", "TP_CATALOG_SIG"),
    ] {
        let text = fs::read_to_string(folder.join(file)).unwrap_or_default();
        println!("cargo:rustc-env={name}={}", text.trim());
    }

    // Mises à jour (ADR-22) : l'éditeur donne sa clé publique et l'adresse de l'annonce à la
    // construction. Sans elles, l'application n'accepte aucune mise à jour et ne se connecte pas.
    for name in ["TP_UPDATE_KEY", "TP_UPDATE_URL"] {
        println!("cargo:rerun-if-env-changed={name}");
        let value = env::var(name).unwrap_or_default();
        println!("cargo:rustc-env={name}={}", value.trim());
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
