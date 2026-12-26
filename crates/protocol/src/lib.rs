//! Contrats de TeraPhoto Studio.
//!
//! Les types Rust de ce crate sont la seule source. Les schémas JSON
//! (`contracts/schemas`) et les types TypeScript (`contracts/generated`) en
//! sont générés ; `scripts/check.ps1` refuse tout écart.
//!
//! Règle d'usage : une donnée venue de l'extérieur entre par [`decode`],
//! jamais par `serde_json` directement.

#[macro_use]
mod macros;

pub mod adjustments;
pub mod ai_worker;
pub mod care;
pub mod catalog;
pub mod cohort;
pub mod commands;
pub mod common;
mod decode;
pub mod events;
pub mod extension;
pub mod flow;
pub mod hub;
pub mod identity;
pub mod legend;
pub mod library;
pub mod marks;
pub mod mcp;
pub mod model;
pub mod preset;
pub mod proof;
pub mod provenance;
pub mod recipe;
pub mod schemas;
pub mod services;
pub mod settings;
pub mod suggest;
pub mod variant;
pub mod worker;
pub mod workflow;

pub use decode::{Contract, ContractError, MAX_MESSAGE_BYTES, Problem, decode};

/// Version du protocole entre la fenêtre, le cœur et les workers.
pub const PROTOCOL_VERSION: u32 = 1;
