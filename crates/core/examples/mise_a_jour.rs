//! Outil de l'éditeur : crée la clé des mises à jour, signe une version, la vérifie (ADR-22).
//!
//! ```text
//! mise_a_jour cle <dossier hors du projet>
//! mise_a_jour signer <dossier de la clé> <installateur> <annonce.json>
//! mise_a_jour verifier <mise-a-jour.pub> <annonce.teramaj>
//! ```
//!
//! `annonce.json` donne `sequence`, `version`, `dbSchema`, `publishedAt` et `notes` (fr, en) ; la
//! taille et l'empreinte se calculent ici. L'annonce signée (`.teramaj`) s'écrit à côté de
//! l'installateur. La clé secrète ne quitte jamais son dossier ; elle n'est ni celle du catalogue
//! des modèles, ni le certificat de Windows (ADR-08).

use std::error::Error;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tp_core::update_notice::{SignedNotice, open, signed_message};

const SECRET: &str = "mise-a-jour.key";
const PUBLIC: &str = "mise-a-jour.pub";

type Done = Result<(), Box<dyn Error>>;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn create(folder: &Path) -> Done {
    let folder = std::path::absolute(folder)?;
    if folder.ancestors().any(|f| f.join(".git").exists()) {
        return Err("choisir un dossier hors de tout projet Git".into());
    }
    fs::create_dir_all(&folder)?;
    let secret = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
        .map_err(|_| "Windows n'a pas fourni de hasard")?;
    let pair = Ed25519KeyPair::from_pkcs8(secret.as_ref()).map_err(|_| "clé inutilisable")?;
    // Jamais par-dessus une clé existante : la perdre couperait les mises à jour.
    File::create_new(folder.join(SECRET))?.write_all(secret.as_ref())?;
    fs::write(folder.join(PUBLIC), hex(pair.public_key().as_ref()) + "\n")?;
    println!("Clé créée. Garder {SECRET} hors ligne, avec une copie de secours.");
    Ok(())
}

fn sign(keys: &Path, installer: &Path, notes: &Path) -> Done {
    let secret = fs::read(keys.join(SECRET))?;
    let pair = Ed25519KeyPair::from_pkcs8(&secret).map_err(|_| "clé inutilisable")?;
    let bytes = fs::read(installer)?;
    let name = installer.file_name().and_then(|n| n.to_str());
    let mut manifest: Value = serde_json::from_str(&fs::read_to_string(notes)?)?;
    manifest["schemaVersion"] = json!(1);
    manifest["fileName"] = json!(name.ok_or("nom d'installateur illisible")?);
    manifest["sizeBytes"] = json!(bytes.len());
    manifest["sha256"] = json!(hex(&Sha256::digest(&bytes)));
    let manifest = serde_json::to_string(&manifest)?;
    let signature = hex(pair.sign(&signed_message(&manifest)).as_ref());
    let notice = serde_json::to_vec(&SignedNotice {
        manifest,
        signature,
    })?;
    // Relue comme le fera l'application, avant d'être écrite.
    let public = hex(pair.public_key().as_ref());
    let read = open(&notice, &[public]).map_err(|e| format!("annonce refusée : {}", e.key))?;
    let place = installer.with_extension("teramaj");
    fs::write(&place, notice)?;
    println!("Version {} signée : {}", read.version.0, place.display());
    Ok(())
}

fn verify(public: &Path, notice: &Path) -> Done {
    let key = fs::read_to_string(public)?.trim().to_owned();
    let found = open(&fs::read(notice)?, &[key]).map_err(|e| format!("refusée : {}", e.key))?;
    let installer = fs::read(notice.with_file_name(&found.file_name.0))?;
    if hex(&Sha256::digest(&installer)) != found.sha256.0 {
        return Err("l'installateur n'est pas celui de l'annonce".into());
    }
    println!(
        "Version {}, signature et empreinte valables.",
        found.version.0
    );
    Ok(())
}

fn main() -> Done {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words[..] {
        ["cle", folder] => create(Path::new(folder)),
        ["signer", keys, installer, notes] => {
            sign(Path::new(keys), Path::new(installer), Path::new(notes))
        }
        ["verifier", public, notice] => verify(Path::new(public), Path::new(notice)),
        _ => Err("cle <dossier> | signer <clé> <installateur> <annonce.json> | verifier <clé publique> <annonce>".into()),
    }
}
