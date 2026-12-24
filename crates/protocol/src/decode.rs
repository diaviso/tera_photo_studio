//! Entrée unique des données externes : taille, syntaxe, schéma, puis règles
//! qu'un schéma ne sait pas exprimer.

use std::any::TypeId;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use jsonschema::Validator;
use jsonschema::error::ValidationErrorKind;
use schemars::{JsonSchema, SchemaGenerator};
use serde::de::DeserializeOwned;
use serde_json::Value;

/// Taille maximale d'un message. Les images passent par des fichiers de travail.
pub const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

/// Nombre maximal de problèmes rapportés pour un même message.
const MAX_PROBLEMS: usize = 20;

/// Un problème localisé, sans jamais recopier la valeur fautive : elle peut
/// contenir un chemin ou une donnée personnelle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Pointeur JSON, vide pour la racine.
    pub at: String,
    pub message: String,
}

impl Problem {
    pub fn new(at: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            at: at.into(),
            message: message.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContractError {
    TooLarge { bytes: usize },
    Syntax { line: usize, column: usize },
    Schema(Vec<Problem>),
    Rule(Vec<Problem>),
    Internal(String),
}

impl fmt::Display for ContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { bytes } => write!(f, "message trop grand : {bytes} octets"),
            Self::Syntax { line, column } => {
                write!(f, "JSON invalide, ligne {line}, colonne {column}")
            }
            Self::Schema(p) | Self::Rule(p) => {
                for (i, p) in p.iter().enumerate() {
                    let sep = if i == 0 { "" } else { " ; " };
                    write!(f, "{sep}{} : {}", p.at, p.message)?;
                }
                Ok(())
            }
            Self::Internal(m) => write!(f, "contrat inutilisable : {m}"),
        }
    }
}

impl std::error::Error for ContractError {}

/// Un type que l'on accepte de recevoir de l'extérieur.
pub trait Contract: DeserializeOwned + JsonSchema + 'static {
    /// Règles inexprimables en JSON Schema.
    fn problems(&self) -> Vec<Problem> {
        Vec::new()
    }
}

static VALIDATORS: LazyLock<Mutex<HashMap<TypeId, Arc<Validator>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn validator<T: Contract>() -> Result<Arc<Validator>, ContractError> {
    let mut cache = VALIDATORS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(v) = cache.get(&TypeId::of::<T>()) {
        return Ok(Arc::clone(v));
    }
    let schema = SchemaGenerator::default().into_root_schema_for::<T>();
    let built = jsonschema::draft202012::new(schema.as_value())
        .map_err(|e| ContractError::Internal(e.to_string()))?;
    let built = Arc::new(built);
    cache.insert(TypeId::of::<T>(), Arc::clone(&built));
    Ok(built)
}

/// N'écrit que des mots venus du schéma. Le message de la bibliothèque citerait
/// un nom de champ inconnu, qui peut être un chemin.
fn describe(error: &jsonschema::ValidationError<'_>) -> Problem {
    let message = match error.kind() {
        ValidationErrorKind::Required { property } => {
            format!("champ obligatoire absent : {property}")
        }
        ValidationErrorKind::AdditionalProperties { .. } => "champ inconnu".to_owned(),
        _ => {
            let path = error.schema_path().to_string();
            let rule = path.rsplit('/').find(|s| s.parse::<usize>().is_err());
            format!("règle non respectée : {}", rule.unwrap_or("schéma"))
        }
    };
    Problem::new(error.instance_path().to_string(), message)
}

/// Lit et contrôle un message externe.
pub fn decode<T: Contract>(text: &str) -> Result<T, ContractError> {
    if text.len() > MAX_MESSAGE_BYTES {
        return Err(ContractError::TooLarge { bytes: text.len() });
    }
    let value: Value = serde_json::from_str(text).map_err(|e| ContractError::Syntax {
        line: e.line(),
        column: e.column(),
    })?;
    let schema_problems: Vec<Problem> = validator::<T>()?
        .iter_errors(&value)
        .take(MAX_PROBLEMS)
        .map(|e| describe(&e))
        .collect();
    if !schema_problems.is_empty() {
        return Err(ContractError::Schema(schema_problems));
    }
    // Le schéma est plus strict que serde : un échec ici est un défaut du contrat.
    let decoded: T = serde_json::from_value(value)
        .map_err(|_| ContractError::Rule(vec![Problem::new("", "valeur hors contrat")]))?;
    let mut rules = decoded.problems();
    if rules.is_empty() {
        return Ok(decoded);
    }
    rules.truncate(MAX_PROBLEMS);
    Err(ContractError::Rule(rules))
}
