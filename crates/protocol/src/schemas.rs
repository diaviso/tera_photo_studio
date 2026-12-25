//! Production des fichiers de `contracts/schemas`.

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde_json::{Value, json};

use crate::ai_worker::AiExchange;
use crate::commands::{CommandContract, describe};
use crate::common::ApiFailure;
use crate::events::{CHANNEL, EventMessage};
use crate::hub::ModelCatalog;
use crate::model::ModelManifest;
use crate::preset::Preset;
use crate::worker::{WorkerCommand, WorkerMessage};
use crate::workflow::Workflow;
use crate::{PROTOCOL_VERSION, catalog};

fn pretty(value: &Value) -> String {
    // `{:#}` de serde_json produit un texte stable, clés triées.
    format!("{value:#}\n")
}

fn standalone<T: JsonSchema>(name: &str) -> String {
    let mut schema: Schema = SchemaGenerator::default().into_root_schema_for::<T>();
    schema.insert("$id".into(), json!(format!("urn:teraphoto:{name}:1")));
    pretty(schema.as_value())
}

fn command_index(contracts: &[CommandContract]) -> Value {
    let row = |(name, phase): &(&str, u8)| {
        let c = contracts.iter().find(|c| c.name == *name);
        json!({
            "name": name,
            "phase": format!("P{phase}"),
            "request": c.map(|c| &c.request),
            "response": c.map(|c| &c.response),
        })
    };
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "eventChannel": CHANNEL,
        "commands": catalog::COMMANDS.iter().map(row).collect::<Vec<_>>(),
    })
}

/// Nom et contenu de chaque fichier généré.
pub fn files() -> Vec<(&'static str, String)> {
    let mut generator = SchemaGenerator::default();
    let contracts = describe(&mut generator);
    generator.subschema_for::<ApiFailure>();
    generator.subschema_for::<EventMessage>();
    generator.subschema_for::<WorkerCommand>();
    generator.subschema_for::<WorkerMessage>();
    generator.subschema_for::<Workflow>();
    generator.subschema_for::<Preset>();
    generator.subschema_for::<ModelManifest>();
    generator.subschema_for::<ModelCatalog>();
    let bundle = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "urn:teraphoto:protocol:1",
        "title": "TeraPhotoProtocol",
        "description": "Tous les types partagés. Un message se valide contre l'un des `$defs`.",
        "$defs": generator.take_definitions(true),
    });
    vec![
        ("protocol.schema.json", pretty(&bundle)),
        ("commands.json", pretty(&command_index(&contracts))),
        ("workflow.schema.json", standalone::<Workflow>("workflow")),
        ("preset.schema.json", standalone::<Preset>("preset")),
        (
            "model-manifest.schema.json",
            standalone::<ModelManifest>("model-manifest"),
        ),
        (
            "model-catalog.schema.json",
            standalone::<ModelCatalog>("model-catalog"),
        ),
        (
            "ai-worker.schema.json",
            standalone::<AiExchange>("ai-worker"),
        ),
    ]
}
