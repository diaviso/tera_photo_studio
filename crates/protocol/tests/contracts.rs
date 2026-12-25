//! Les contrats acceptent ce qu'ils doivent, refusent le reste, et disent la
//! même chose que les documents.

// Un test qui échoue doit s'arrêter net, fonctions d'aide comprises.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Map, Value, json};
use tp_protocol::commands::{DEFINED, check_request, check_response};
use tp_protocol::common::{ApiFailure, RelativePath};
use tp_protocol::events::EventMessage;
use tp_protocol::hub::ModelCatalog;
use tp_protocol::model::ModelManifest;
use tp_protocol::preset::Preset;
use tp_protocol::worker::{WorkerCommand, WorkerMessage};
use tp_protocol::workflow::{NodeKind, Workflow, check_graph};
use tp_protocol::{Contract, ContractError, MAX_MESSAGE_BYTES, catalog, decode, schemas};

fn root() -> PathBuf {
    // Lu à l'exécution : un programme de test déjà compilé suit le dépôt s'il est déplacé.
    let here = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    Path::new(&here).join("../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path} : {e}"))
}

fn sample(name: &str) -> Value {
    serde_json::from_str(&read(&format!("contracts/samples/{name}.json"))).unwrap()
}

fn without_nulls(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let kept = m.iter().filter(|(_, v)| !v.is_null());
            kept.map(|(k, v)| (k.clone(), without_nulls(v))).collect()
        }
        Value::Array(a) => a.iter().map(without_nulls).collect(),
        // 0 et 0.0 sont la même valeur JSON.
        Value::Number(n) => json!(n.as_f64()),
        other => other.clone(),
    }
}

/// Contrôle, puis vérifie qu'une relecture-réécriture ne perd rien.
fn pass<T: Contract + Serialize>(text: &str) -> Result<(), ContractError> {
    let decoded = decode::<T>(text)?;
    let before: Value = serde_json::from_str(text).unwrap();
    let after = serde_json::to_value(&decoded).unwrap();
    assert_eq!(without_nulls(&before), without_nulls(&after));
    Ok(())
}

fn check(contract: &str, value: &Value) -> Result<(), ContractError> {
    let text = value.to_string();
    match contract {
        "ApiFailure" => pass::<ApiFailure>(&text),
        "EventMessage" => pass::<EventMessage>(&text),
        "WorkerCommand" => pass::<WorkerCommand>(&text),
        "WorkerMessage" => pass::<WorkerMessage>(&text),
        "Workflow" => pass::<Workflow>(&text),
        "Preset" => pass::<Preset>(&text),
        "ModelManifest" => pass::<ModelManifest>(&text),
        "ModelCatalog" => pass::<ModelCatalog>(&text),
        command => match command.strip_suffix("!") {
            Some(name) => check_response(name, &text),
            None => check_request(command, &text),
        },
    }
}

/// Tous les exemples valides ; `commande!` désigne une réponse.
fn valid() -> Vec<(String, Value)> {
    let mut all = Vec::new();
    for (name, s) in sample("commands").as_object().unwrap() {
        for v in s["request"].as_array().unwrap() {
            all.push((name.clone(), v.clone()));
        }
        for v in s["response"].as_array().unwrap() {
            all.push((format!("{name}!"), v.clone()));
        }
    }
    for (name, list) in sample("messages").as_object().unwrap() {
        for v in list.as_array().unwrap() {
            all.push((name.clone(), v.clone()));
        }
    }
    all
}

#[test]
fn every_valid_sample_is_accepted() {
    for (contract, value) in valid() {
        if let Err(e) = check(&contract, &value) {
            panic!("{contract} refusé : {e}\n{value:#}");
        }
    }
}

#[test]
fn every_command_event_and_message_kind_has_a_sample() {
    let commands = sample("commands");
    for name in DEFINED {
        for side in ["request", "response"] {
            let n = commands[name][side].as_array().map_or(0, Vec::len);
            assert!(n > 0, "{name} : aucun exemple de {side}");
        }
    }
    let bundle: Value =
        serde_json::from_str(&read("contracts/schemas/protocol.schema.json")).unwrap();
    let messages = sample("messages");
    for (def, list, tag) in [
        ("EventBody", "EventMessage", "/body/event"),
        ("WorkerCommand", "WorkerCommand", "/method"),
        ("WorkerNotification", "WorkerMessage", "/method"),
        ("WorkerResult", "WorkerMessage", "/result/kind"),
        ("Operation", "WorkerCommand", "/params/step/operation"),
    ] {
        let key = tag.rsplit('/').next().unwrap();
        let expected: BTreeSet<&str> = bundle["$defs"][def]["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["properties"][key]["const"].as_str().unwrap())
            .collect();
        let found: BTreeSet<&str> = messages[list]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|m| m.pointer(tag)?.as_str())
            .collect();
        assert_eq!(expected, found, "{def}");
    }
}

#[test]
fn every_refusal_happens_for_the_stated_reason() {
    for case in sample("refused").as_array().unwrap() {
        let (contract, why) = (case["contract"].as_str().unwrap(), &case["why"]);
        let (layer, at) = (
            case["layer"].as_str().unwrap(),
            case["at"].as_str().unwrap(),
        );
        let (got, problems) = match check(contract, &case["value"]) {
            Ok(()) => panic!("{contract} accepté à tort : {why}"),
            Err(ContractError::Schema(p)) => ("schema", p),
            Err(ContractError::Rule(p)) => ("rule", p),
            Err(e) => panic!("{contract}, {why} : {e}"),
        };
        assert!(
            layer.contains(got),
            "{contract}, {why} : refusé par {got}, attendu {layer}"
        );
        // Une variante refusée est signalée au niveau du choix, pas du champ.
        let near = |p: &str| {
            p == at || p.starts_with(&format!("{at}/")) || (got == "schema" && at.starts_with(p))
        };
        assert!(
            problems.iter().any(|p| near(&p.at)),
            "{contract}, {why} : attendu en {at:?}, obtenu {problems:?}"
        );
    }
}

/// Applique `change` à chaque emplacement du document et rend les copies modifiées.
fn mutants(value: &Value, change: &dyn Fn(&Value) -> Option<Value>) -> Vec<(String, Value)> {
    fn walk(v: &Value, at: &str, out: &mut Vec<String>) {
        out.push(at.to_owned());
        match v {
            Value::Object(m) => m
                .iter()
                .for_each(|(k, v)| walk(v, &format!("{at}/{k}"), out)),
            Value::Array(a) => {
                a.iter()
                    .enumerate()
                    .for_each(|(i, v)| walk(v, &format!("{at}/{i}"), out));
            }
            _ => {}
        }
    }
    let mut places = Vec::new();
    walk(value, "", &mut places);
    let mut out = Vec::new();
    for at in places {
        if let Some(new) = change(value.pointer(&at).unwrap()) {
            let mut copy = value.clone();
            *copy.pointer_mut(&at).unwrap() = new;
            out.push((at, copy));
        }
    }
    out
}

#[test]
fn an_unknown_field_is_refused_everywhere() {
    let add = |v: &Value| {
        let mut m: Map<String, Value> = v.as_object()?.clone();
        m.insert("champInconnu".into(), json!("x"));
        Some(Value::Object(m))
    };
    let mut tried = 0;
    for (contract, value) in valid() {
        for (at, mutant) in mutants(&value, &add) {
            // Seul dictionnaire libre du protocole.
            if at.ends_with("/safeDetails") {
                continue;
            }
            tried += 1;
            assert!(
                check(&contract, &mutant).is_err(),
                "{contract} accepte un champ inconnu en {at:?}"
            );
        }
    }
    assert!(tried > 200, "{tried} essais seulement");
}

#[test]
fn a_wrong_type_is_refused_everywhere() {
    let twist = |v: &Value| match v {
        Value::String(_) => Some(json!(12345)),
        Value::Number(_) => Some(json!("12")),
        Value::Bool(b) => Some(json!(b.to_string())),
        Value::Array(_) => Some(json!({})),
        Value::Object(_) => Some(json!([])),
        Value::Null => None,
    };
    let mut tried = 0;
    for (contract, value) in valid() {
        for (at, mutant) in mutants(&value, &twist) {
            if at.contains("/safeDetails/") {
                continue;
            }
            tried += 1;
            assert!(
                check(&contract, &mutant).is_err(),
                "{contract} accepte un mauvais type en {at:?}"
            );
        }
    }
    assert!(tried > 600, "{tried} essais seulement");
}

#[test]
fn hostile_text_is_refused_without_repeating_it() {
    let secret = "C:/Users/prenom.nom/Photos privees/IMG_1.jpg";
    let bad = json!({ "grantIds": [secret], "projectId": secret, "recursive": secret });
    let error = check_request("asset.import", &bad.to_string()).unwrap_err();
    assert!(!format!("{error} {error:?}").contains("prenom"), "{error}");

    let error = check_request("asset.import", &json!({ secret: 1 }).to_string()).unwrap_err();
    assert!(!format!("{error} {error:?}").contains("prenom"), "{error}");

    let large = format!("\"{}\"", "a".repeat(MAX_MESSAGE_BYTES));
    assert!(matches!(
        check_request("asset.get", &large),
        Err(ContractError::TooLarge { .. })
    ));
    let deep = "[".repeat(100_000);
    assert!(matches!(
        check_request("asset.get", &deep),
        Err(ContractError::Syntax { .. })
    ));
    for text in ["", "{", "NaN", "{\"assetId\":}", "\u{feff}{}"] {
        assert!(matches!(
            check_request("asset.get", text),
            Err(ContractError::Syntax { .. })
        ));
    }
}

#[test]
fn a_relative_path_never_leaves_its_folder() {
    for good in [
        "a",
        "inputs/source.jpg",
        "work/a-b_c.1/x.tiles",
        "work/com.txt",
        "work/COM10",
    ] {
        assert!(RelativePath::try_from(good.to_owned()).is_ok(), "{good}");
    }
    for bad in [
        "",
        "/a",
        "a/",
        "..",
        "a/..",
        "a/../b",
        "./a",
        "a//b",
        "a\\b",
        "C:/a",
        "c:a",
        "a:flux",
        "a ",
        "a.",
        "é",
        "a/NUL",
        "nul.txt",
        "a/Com1.tiles",
        "LPT9",
        "CON",
        "\\\\?\\C:\\a",
        "a\0b",
        "a\nb",
        "-a",
        "%TEMP%",
    ] {
        assert!(
            RelativePath::try_from(bad.to_owned()).is_err(),
            "{bad:?} accepté"
        );
    }
}

/// Une licence gratuite ne suffit pas : ADR-11.
#[test]
fn a_model_without_proven_rights_is_never_bundled() {
    let samples = sample("messages");
    let list = samples["ModelManifest"].as_array().unwrap();
    let read = |v: &Value| decode::<ModelManifest>(&v.to_string()).unwrap();
    assert_eq!(read(&list[0]).bundling_problems(), []);
    assert_eq!(
        read(&list[1]).bundling_problems()[0].at,
        "/licenses/redistribution"
    );
}

fn json_blocks(path: &str) -> Vec<Value> {
    let text = read(path);
    let blocks = text.split("```json\n").skip(1);
    blocks
        .map(|b| serde_json::from_str(b.split("```").next().unwrap()).unwrap())
        .collect()
}

#[test]
fn documents_and_contracts_agree_on_examples() {
    let workflow = &json_blocks("docs/09_AUTOMATISATION.md")[0];
    check("Workflow", workflow).unwrap_or_else(|e| panic!("doc 09 : {e}"));
    let preset = &json_blocks("docs/10_PRESETS_ET_COLORIMETRIE.md")[0];
    check("Preset", preset).unwrap_or_else(|e| panic!("doc 10 : {e}"));
    let request = &json_blocks("docs/11_CONTRATS_TECHNIQUES.md")[0];
    check("WorkerCommand", request).unwrap_or_else(|e| panic!("doc 11 : {e}"));
    // Le manifeste du doc 06 est un modèle à remplir : il ne doit pas passer tel quel.
    let manifest = &json_blocks("docs/06_MODELES_IA.md")[0];
    let Err(ContractError::Schema(p)) = check("ModelManifest", manifest) else {
        panic!("doc 06 : manifeste à remplir accepté");
    };
    let blanks = [
        "/artifact/sha256",
        "/artifact/sizeBytes",
        "/artifact/sourceUrl",
    ];
    let found: Vec<_> = p
        .iter()
        .filter(|p| blanks.contains(&p.at.as_str()))
        .collect();
    assert!(found.len() >= 3, "doc 06 : {p:?}");
    let allowed = [
        "/artifact",
        "/licenses",
        "/compatibility",
        "/selfTest",
        "/origin",
    ];
    let other = p.iter().find(|p| {
        !allowed.iter().any(|a| p.at.starts_with(a))
            || p.message.contains("absent")
            || p.message.contains("inconnu")
    });
    assert!(
        other.is_none(),
        "doc 06, forme différente du contrat : {other:?}"
    );
}

#[test]
fn documents_and_contracts_agree_on_ports() {
    let doc = read("docs/09_AUTOMATISATION.md");
    let names = |ports: &[(&'static str, _)]| {
        ports
            .iter()
            .map(|(n, _)| (*n).to_owned())
            .collect::<BTreeSet<_>>()
    };
    let quoted = |cell: &str| {
        cell.split('`')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect::<BTreeSet<_>>()
    };
    let mut seen = 0;
    for line in doc.lines() {
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        let [kinds, inputs, outputs] = cells[..] else {
            continue;
        };
        for kind in kinds.split(", ") {
            let Some((_, k)) = NodeKind::ALL.iter().find(|(n, _)| *n == kind) else {
                continue;
            };
            seen += 1;
            assert_eq!(quoted(inputs), names(k.inputs()), "entrées de {kind}");
            assert_eq!(quoted(outputs), names(k.outputs()), "sorties de {kind}");
        }
    }
    assert_eq!(seen, NodeKind::ALL.len(), "nœuds décrits dans le doc 09");
}

#[test]
fn documents_and_contracts_agree_on_commands() {
    let doc = read("docs/11_CONTRATS_TECHNIQUES.md");
    let table = doc.split("| Commande | Entrée | Sortie |").nth(1).unwrap();
    let mut listed = BTreeSet::new();
    for line in table.lines().skip(2).take_while(|l| l.starts_with('|')) {
        let cell = line.split('|').nth(1).unwrap().trim();
        for part in cell.split(", ") {
            let (prefix, verbs) = part.split_once('.').unwrap();
            listed.extend(verbs.split('/').map(|v| format!("{prefix}.{v}")));
        }
    }
    let known: BTreeSet<String> = catalog::COMMANDS
        .iter()
        .map(|(n, _)| (*n).to_owned())
        .collect();
    assert_eq!(known.len(), catalog::COMMANDS.len(), "commande en double");
    assert_eq!(listed, known);

    let due = catalog::COMMANDS
        .iter()
        .filter(|(n, p)| catalog::DEFINED.contains(p) && !catalog::TO_COME.contains(n));
    let due: BTreeSet<&str> = due.map(|(n, _)| *n).collect();
    assert_eq!(
        due,
        DEFINED.iter().copied().collect(),
        "contrats écrits et phase annoncée"
    );
}

#[test]
fn execution_order_follows_the_links() {
    for v in sample("messages")["Workflow"].as_array().unwrap() {
        let w = decode::<Workflow>(&v.to_string()).unwrap();
        let order = check_graph(&w).unwrap();
        assert_eq!(order.len(), w.nodes.len());
        let rank = |port: &str| {
            let id = port.split('.').next().unwrap();
            order.iter().position(|n| n.0 == id).unwrap()
        };
        assert!(w.edges.iter().all(|e| rank(&e.from.0) < rank(&e.to.0)));
    }
}

#[test]
fn generated_schemas_are_current() {
    for (name, text) in schemas::files() {
        let path = format!("contracts/schemas/{name}");
        assert!(
            read(&path) == text,
            "{path} périmé : relancer scripts/generate.ps1"
        );
        let schema: Value = serde_json::from_str(&text).unwrap();
        if name.ends_with(".schema.json") {
            jsonschema::draft202012::meta::validate(&schema)
                .unwrap_or_else(|e| panic!("{name} : {e}"));
        }
    }
}
