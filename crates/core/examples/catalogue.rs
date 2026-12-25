//! Outil de l'éditeur : crée la clé qui signe le catalogue des modèles, signe, vérifie (ADR-18).
//!
//! ```text
//! catalogue cle <dossier hors du projet>
//! catalogue signer <dossier de la clé> <dossier du catalogue>
//! catalogue verifier <dossier du catalogue>
//! ```
//!
//! La clé secrète (`catalogue.key`) ne quitte jamais son dossier. La clé publique et la signature
//! (`catalogue.pub`, `catalogue.sig`) vont à côté du catalogue et peuvent être publiées.

use std::error::Error;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use tp_core::catalogue::{SignedCatalog, open, read, signed_message};

const SECRET: &str = "catalogue.key";
const PUBLIC: &str = "catalogue.pub";
const SIGNATURE: &str = "catalogue.sig";
const CATALOG: &str = "catalogue.json";

type Done = Result<(), Box<dyn Error>>;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Le dossier est dans un projet Git : une clé secrète n'a rien à y faire.
fn in_a_project(folder: &Path) -> bool {
    folder.ancestors().any(|f| f.join(".git").exists())
}

fn create(folder: &Path) -> Done {
    let folder = std::path::absolute(folder)?;
    if in_a_project(&folder) {
        return Err("choisir un dossier hors de tout projet Git".into());
    }
    fs::create_dir_all(&folder)?;
    let secret = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
        .map_err(|_| "Windows n'a pas fourni de hasard")?;
    let pair = Ed25519KeyPair::from_pkcs8(secret.as_ref()).map_err(|_| "clé inutilisable")?;
    // Jamais par-dessus une clé existante : la perdre bloquerait les mises à jour du catalogue.
    File::create_new(folder.join(SECRET))?.write_all(secret.as_ref())?;
    fs::write(folder.join(PUBLIC), hex(pair.public_key().as_ref()) + "\n")?;
    println!("Clé créée. Garder {SECRET} hors ligne, avec une copie de secours.");
    Ok(())
}

fn sign(keys: &Path, folder: &Path) -> Done {
    let secret = fs::read(keys.join(SECRET))?;
    let pair = Ed25519KeyPair::from_pkcs8(&secret).map_err(|_| "clé inutilisable")?;
    let catalog = fs::read(folder.join(CATALOG))?;
    let found = read(&catalog).map_err(|r| format!("catalogue refusé : {r:?}"))?;
    let signature = pair.sign(&signed_message(&catalog));
    fs::write(folder.join(SIGNATURE), hex(signature.as_ref()) + "\n")?;
    fs::write(folder.join(PUBLIC), hex(pair.public_key().as_ref()) + "\n")?;
    println!(
        "Catalogue {} signé : {} modèles.",
        found.sequence,
        found.models.len()
    );
    verify(folder)
}

fn verify(folder: &Path) -> Done {
    let signed = SignedCatalog {
        bytes: fs::read(folder.join(CATALOG))?,
        signature: fs::read_to_string(folder.join(SIGNATURE))?,
    };
    let key = fs::read_to_string(folder.join(PUBLIC))?;
    let found = open(&signed, &[key]).map_err(|r| format!("catalogue refusé : {r:?}"))?;
    println!("Signature valable, catalogue {}.", found.sequence);
    Ok(())
}

fn main() -> Done {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words[..] {
        ["cle", folder] => create(Path::new(folder)),
        ["signer", keys, folder] => sign(Path::new(keys), Path::new(folder)),
        ["verifier", folder] => verify(Path::new(folder)),
        _ => Err("cle <dossier> | signer <dossier clé> <dossier> | verifier <dossier>".into()),
    }
}
