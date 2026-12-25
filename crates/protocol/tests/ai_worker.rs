//! Messages du moteur d'analyse : acceptés, refusés pour la bonne raison, et fermés.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeSet;
use std::path::Path;

use serde::Serialize;
use serde_json::{Value, json};
use tp_protocol::ai_worker::{AiCommand, AiMessage};
use tp_protocol::worker::WorkerCommand;
use tp_protocol::{Contract, ContractError, decode};

fn samples() -> Value {
    let here = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let path = Path::new(&here).join("../../contracts/samples/ai_worker.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Contrôle, puis vérifie qu'une relecture-réécriture ne perd rien.
fn check(contract: &str, value: &Value) -> Result<(), ContractError> {
    fn pass<T: Contract + Serialize>(value: &Value) -> Result<(), ContractError> {
        let decoded = decode::<T>(&value.to_string())?;
        assert_eq!(serde_json::to_value(&decoded).unwrap(), *value);
        Ok(())
    }
    match contract {
        "AiCommand" => pass::<AiCommand>(value),
        "AiMessage" => pass::<AiMessage>(value),
        other => panic!("{other}"),
    }
}

fn valid() -> Vec<(&'static str, Value)> {
    let all = samples();
    let list = |name: &'static str| all[name].as_array().unwrap().iter().map(move |v| (name, v));
    let both = list("AiCommand").chain(list("AiMessage"));
    both.map(|(n, v)| (n, v.clone())).collect()
}

/// Chaque emplacement d'un document, sauf la racine.
fn places(value: &Value, at: &str, out: &mut Vec<String>) {
    let mut go = |k: String, v: &Value| {
        let at = format!("{at}/{k}");
        out.push(at.clone());
        places(v, &at, out);
    };
    match value {
        Value::Object(m) => m.iter().for_each(|(k, v)| go(k.clone(), v)),
        Value::Array(a) => a.iter().enumerate().for_each(|(i, v)| go(i.to_string(), v)),
        _ => {}
    }
}

#[test]
fn every_sample_is_accepted_and_every_kind_has_one() {
    let all = valid();
    for (contract, value) in &all {
        if let Err(e) = check(contract, value) {
            panic!("{contract} refusé : {e}\n{value:#}");
        }
    }
    let found = |at: &str| -> BTreeSet<String> {
        let texts = all.iter().filter_map(|(_, v)| v.pointer(at)?.as_str());
        texts.map(str::to_owned).collect()
    };
    let methods = "cancel heartbeat hello load prepare progress run selfTest shutdown try";
    assert_eq!(
        found("/method"),
        methods.split(' ').map(str::to_owned).collect()
    );
    let kinds = "enlarged hello loaded people prepared self_test tried";
    assert_eq!(
        found("/result/kind"),
        kinds.split(' ').map(str::to_owned).collect()
    );
}

#[test]
fn every_refusal_happens_for_the_stated_reason() {
    for case in samples()["refused"].as_array().unwrap() {
        let text = |k: &str| case[k].as_str().unwrap();
        let (contract, at, why) = (text("contract"), text("at"), text("why"));
        let (layer, problems) = match check(contract, &case["value"]) {
            Ok(()) => panic!("accepté à tort : {why}"),
            Err(ContractError::Schema(p)) => ("schema", p),
            Err(ContractError::Rule(p)) => ("rule", p),
            Err(e) => panic!("{why} : {e}"),
        };
        assert_eq!(layer, text("layer"), "{why}");
        // Un choix refusé est signalé au niveau du choix, pas du champ.
        let near = |p: &str| p.starts_with(at) || (layer == "schema" && at.starts_with(p));
        assert!(problems.iter().any(|p| near(&p.at)), "{why} : {problems:?}");
    }
}

#[test]
fn messages_are_closed_and_typed_everywhere() {
    let mut tried = 0;
    for (contract, value) in valid() {
        let mut all = vec![String::new()];
        places(&value, "", &mut all);
        for at in all {
            let old = value.pointer(&at).unwrap();
            let mut changes = vec![match old {
                Value::Null => continue,
                Value::String(_) => json!(12345),
                Value::Number(_) => json!("12"),
                Value::Bool(b) => json!(b.to_string()),
                Value::Array(_) => json!({}),
                Value::Object(_) => json!([]),
            }];
            if let Value::Object(m) = old {
                let mut m = m.clone();
                m.insert("champInconnu".into(), json!("x"));
                changes.push(Value::Object(m));
            }
            for new in changes {
                let mut copy = value.clone();
                *copy.pointer_mut(&at).unwrap() = new;
                tried += 1;
                assert!(check(contract, &copy).is_err(), "{contract} accepte {copy}");
            }
        }
    }
    assert!(tried > 200, "{tried} essais seulement");
}

/// Le cœur écrit ces demandes de la même façon pour tous les moteurs.
#[test]
fn common_requests_are_written_like_those_of_the_photo_engine() {
    let common = |v: &&Value| matches!(v["method"].as_str(), Some("hello" | "selfTest" | "cancel"));
    let all = samples();
    let all: Vec<_> = all["AiCommand"]
        .as_array()
        .unwrap()
        .iter()
        .filter(common)
        .collect();
    assert_eq!(all.len(), 3);
    for value in all {
        let photo = decode::<WorkerCommand>(&value.to_string()).unwrap();
        assert_eq!(serde_json::to_value(&photo).unwrap(), *value);
    }
}

#[test]
fn a_path_is_never_repeated_in_a_refusal() {
    let mut load = samples()["AiCommand"][2].clone();
    load["params"]["folder"] = json!("C:\\Utilisateurs\\prenom.nom\\..");
    load["params"]["runtime"]["path"] = json!("\\\\serveur\\prenom.nom\\a.dll");
    let error = check("AiCommand", &load).unwrap_err();
    assert!(!format!("{error} {error:?}").contains("prenom"), "{error}");
}
