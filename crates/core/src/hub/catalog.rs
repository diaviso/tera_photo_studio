//! Catalogue signé (ADR-18). La signature se vérifie sans Internet, avec les clés publiques
//! fixées dans l'application ; puis chaque modèle doit respecter nos règles, signé ou pas.

use ring::signature::{ED25519, UnparsedPublicKey};
use tp_protocol::common::RelativePath;
use tp_protocol::decode;
use tp_protocol::hub::{CatalogModel, LicenseLabel, ModelCatalog};
use tp_protocol::model::{AllowedZone, ModelLicenses, Right};

use super::address::Address;

/// Signé avec le contenu : une signature faite pour autre chose ne vaut rien ici.
const PURPOSE: &[u8] = b"TeraPhoto Studio, catalogue de modeles 1\n";
/// Plus gros fichier installé ou importé.
pub const MAX_BYTES: u64 = 512 << 20;
/// Licences qui permettent de vendre l'application et ses résultats (ADR-11).
const LICENSES: [&str; 8] = [
    "MIT",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "MIT-0",
    "CC0-1.0",
    "CC-BY-4.0",
];
/// Seul essai connu : un carré de synthèse, à retrouver dans le résultat.
pub const FIXTURE: [&str; 2] = ["gradient-v1", "keeps-picture-v1"];

/// Un catalogue tel qu'il est livré.
#[derive(Clone, Debug, Default)]
pub struct SignedCatalog {
    pub bytes: Vec<u8>,
    /// En hexadécimal ; vide si le catalogue n'est pas signé.
    pub signature: String,
}

/// Pourquoi un catalogue est refusé en entier, et le modèle en cause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub key: &'static str,
    pub model: Option<String>,
}

fn whole(key: &'static str) -> Refusal {
    Refusal { key, model: None }
}

/// Octets écrits en hexadécimal minuscule ou majuscule.
fn bytes(text: &str) -> Option<Vec<u8>> {
    let digits: Option<Vec<u8>> = text
        .trim()
        .chars()
        .map(|c| Some(c.to_digit(16)? as u8))
        .collect();
    let (pairs, []) = digits.as_deref()?.as_chunks::<2>() else {
        return None;
    };
    Some(pairs.iter().map(|[a, b]| a << 4 | b).collect())
}

/// Ce que l'éditeur signe.
pub fn signed_message(catalog: &[u8]) -> Vec<u8> {
    [PURPOSE, catalog].concat()
}

/// Vrai si l'une de ces clés publiques, en hexadécimal, a signé ce message.
pub fn genuine(message: &[u8], signature: &str, keys: &[String]) -> bool {
    let Some(signature) = bytes(signature) else {
        return false;
    };
    keys.iter().any(|key| {
        let key = bytes(key).filter(|k| k.len() == 32);
        key.is_some_and(|k| {
            let key = UnparsedPublicKey::new(&ED25519, k);
            key.verify(message, &signature).is_ok()
        })
    })
}

/// Ouvre un catalogue signé par l'une de ces clés publiques, écrites en hexadécimal.
pub fn open(signed: &SignedCatalog, keys: &[String]) -> Result<ModelCatalog, Refusal> {
    if signed.signature.trim().is_empty() || keys.is_empty() {
        return Err(whole("models.catalog_unsigned"));
    }
    if !genuine(&signed_message(&signed.bytes), &signed.signature, keys) {
        return Err(whole("models.catalog_altered"));
    }
    read(&signed.bytes)
}

/// Lit et contrôle un catalogue, sans regarder qui l'a signé.
pub fn read(catalog: &[u8]) -> Result<ModelCatalog, Refusal> {
    let text = std::str::from_utf8(catalog).ok();
    let read = text.and_then(|t| decode::<ModelCatalog>(t).ok());
    let catalog = read.ok_or(whole("models.catalog_invalid"))?;
    for model in &catalog.models {
        if let Err(key) = check(model) {
            let model = Some(model.manifest.model_id.0.clone());
            return Err(Refusal { key, model });
        }
    }
    Ok(catalog)
}

pub fn label(l: &ModelLicenses) -> LicenseLabel {
    // Un ensemble peut en réunir plusieurs : toutes doivent convenir.
    let known = |t: &str| t.split(" AND ").all(|l| LICENSES.contains(&l));
    if l.commercial_use == Right::No {
        LicenseLabel::NonCommercial
    } else if l.commercial_use == Right::Yes
        && l.redistribution == Right::Yes
        && known(&l.code.0)
        && known(&l.weights.0)
    {
        LicenseLabel::Free
    } else {
        LicenseLabel::Uncertain
    }
}

/// Règles que même un catalogue bien signé doit respecter.
fn check(model: &CatalogModel) -> Result<(), &'static str> {
    let m = &model.manifest;
    match label(&m.licenses) {
        LicenseLabel::Free => {}
        LicenseLabel::NonCommercial => return Err("models.license_not_commercial"),
        LicenseLabel::Uncertain => return Err("models.license_unknown"),
    }
    if !Address::parse(&m.artifact.source_url.0).is_some_and(|a| a.may_start()) {
        return Err("models.address_refused");
    }
    let print = m.artifact.sha256.0.as_bytes();
    if print.iter().all(|b| Some(b) == print.first()) || m.artifact.size_bytes > MAX_BYTES {
        return Err("models.manifest_invalid");
    }
    let caps = &m.capabilities;
    let test = [
        m.self_test.fixture_id.0.as_str(),
        &m.self_test.tolerance_profile.0,
    ];
    // Un modèle n'agit jamais sur les personnes, et ne rend que des images en couleurs.
    let known = !m.kind.is_analysis()
        && caps.identity_modes == [AllowedZone::OutsideProtectedOnly]
        && caps.channels == [3]
        && test == FIXTURE
        && folder(&m.model_id.0, &m.release.0).is_some();
    if known {
        Ok(())
    } else {
        Err("models.manifest_invalid")
    }
}

/// Dossier d'une version, dans celui des modèles. Rien si Windows n'en voudrait pas.
pub fn folder(id: &str, release: &str) -> Option<RelativePath> {
    RelativePath::try_from(format!("{id}/{release}")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hexadecimal_is_read_strictly() {
        assert_eq!(bytes(" 0aFf\n"), Some(vec![0x0a, 0xff]));
        for bad in ["0", "0g", "é0", "0 0"] {
            assert_eq!(bytes(bad), None, "{bad}");
        }
    }
}
