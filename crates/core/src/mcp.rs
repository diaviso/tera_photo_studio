//! Serveurs d'outils externes, par le protocole MCP en version 2026-07-28 (ADR-09, ADR-21).
//!
//! Écrit d'après la spécification officielle lue le 25 décembre 2026 :
//! <https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http.md>
//! et <https://modelcontextprotocol.io/specification/2026-07-28/server/tools.md>.
//!
//! Le serveur ne reçoit que les arguments montrés à l'utilisateur, jamais une photo. Sa réponse
//! ne peut être qu'une suggestion de réglages : elle n'est ni exécutée, ni appliquée, ni suivie.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value, json};
use tp_protocol::common::*;
use tp_protocol::decode;
use tp_protocol::mcp::*;
use tp_protocol::services::NetworkPurpose;

use crate::db::{Word, word};
use crate::fault::{Fault, Result};
use crate::hub::Address;
use crate::mode::Question;
use crate::services::{Ask, Limits, Told};
use crate::time::{now_ms, text};
use crate::upscale::digest;
use crate::{Inner, lock};

const MOST_ANSWER: usize = 1 << 20;
const PATIENCE: Duration = Duration::from_secs(60);
const MOST_SERVERS: u32 = 20;
const MOST_TOOLS: usize = 100;
/// Au-delà, la boîte de Windows ne montrerait pas tout : l'appel est refusé.
const MOST_ARGUMENTS: usize = 1000;
const MOST_NOTE: usize = 4000;

const UNKNOWN: Fault = Fault::missing("mcp.unknown");
const BAD_ANSWER: Fault = Fault::new(ErrorCode::Network, "mcp.bad_answer");
const VAULT: Fault = Fault::new(ErrorCode::EngineUnavailable, "services.vault");

struct Server {
    id: McpServerId,
    name: String,
    at: Address,
    has_token: bool,
}

fn vault_name(id: McpServerId) -> String {
    format!("tools/{}", word(&id))
}

/// Un caractère invisible qui change l'ordre de lecture ferait lire autre chose que le vrai texte.
fn hidden(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// Texte d'un serveur, à montrer comme tel.
fn note(text: &str, most: usize) -> String {
    let shown = |c: &char| *c == '\n' || !(c.is_control() || hidden(*c));
    text.chars().filter(shown).take(most).collect()
}

fn line(text: &str) -> DisplayText {
    crate::names::display(&note(text, 200).replace('\n', " "))
}

/// Nom d'outil qui peut voyager dans un en-tête.
fn plain_name(name: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"_./-".contains(&b);
    (1..=128).contains(&name.len()) && name.bytes().all(plain)
}

/// Un schéma cite-t-il ce que l'application ne sait pas faire, ou refuse d'aller chercher ?
fn objection(schema: &Value) -> Option<&'static str> {
    match schema {
        Value::Object(map) => map.iter().find_map(|(name, v)| match (name.as_str(), v) {
            ("x-mcp-header", _) => Some("mcp.needs_headers"),
            ("$ref" | "$dynamicRef", Value::String(to)) if !to.starts_with('#') => {
                Some("mcp.remote_schema")
            }
            _ => objection(v),
        }),
        Value::Array(items) => items.iter().find_map(objection),
        _ => None,
    }
}

/// Messages d'un flux d'événements, dans l'ordre. Commentaires et champs inconnus sont ignorés.
fn events(body: &[u8]) -> Vec<Value> {
    let text = String::from_utf8_lossy(body).replace("\r\n", "\n");
    let data = |block: &str| {
        let lines = block.lines().filter_map(|l| l.strip_prefix("data:"));
        let lines: Vec<&str> = lines.map(|l| l.strip_prefix(' ').unwrap_or(l)).collect();
        serde_json::from_str(&lines.join("\n")).ok()
    };
    // Le dernier morceau n'est entier que si une ligne vide le suit.
    let whole = text.rfind("\n\n").map_or("", |end| &text[..end]);
    whole.split("\n\n").filter_map(data).collect()
}

fn is_answer(v: &Value) -> bool {
    v["id"] == 1 && (v.get("result").is_some() || v.get("error").is_some())
}

/// Un serveur peut garder la liaison ouverte après sa réponse.
fn answered(body: &[u8]) -> bool {
    body.ends_with(b"\n") && events(body).iter().any(is_answer)
}

/// Le résultat de la réponse, ou la raison de s'en passer.
fn result_of(told: &Told) -> Result<Map<String, Value>> {
    let refused = Fault::new(ErrorCode::Network, "mcp.refused");
    let answer = match told.media.as_str() {
        "application/json" => serde_json::from_slice(&told.body).ok(),
        "text/event-stream" => events(&told.body).into_iter().find(is_answer),
        _ => None,
    };
    match told.status {
        200 => {}
        400 if answer
            .as_ref()
            .is_some_and(|a: &Value| a["error"]["code"] == -32022) =>
        {
            return Err(Fault::new(ErrorCode::ProtocolMismatch, "mcp.other_version"));
        }
        401 | 403 => return Err(Fault::new(ErrorCode::Network, "mcp.token_refused")),
        429 => return Err(Fault::new(ErrorCode::RateLimit, "services.busy")),
        _ => return Err(refused),
    }
    let answer = answer.filter(is_answer).ok_or(BAD_ANSWER)?;
    if answer.get("error").is_some() {
        return Err(refused);
    }
    let Value::Object(result) = answer["result"].clone() else {
        return Err(BAD_ANSWER);
    };
    match result.get("resultType").and_then(Value::as_str) {
        Some("complete") => Ok(result),
        // Le serveur voudrait poser d'autres questions : cette application n'y répond pas.
        Some("input_required") => Err(Fault::new(ErrorCode::Network, "mcp.asks_more")),
        _ => Err(BAD_ANSWER),
    }
}

/// La réponse d'un outil, si elle est une suggestion de recette conforme au contrat.
fn suggestion(result: &Map<String, Value>) -> Result<RecipeSuggestion> {
    if result.get("isError") == Some(&Value::Bool(true)) {
        return Err(Fault::new(ErrorCode::Network, "mcp.tool_failed"));
    }
    let read = |t: &str| decode::<RecipeSuggestion>(t).ok();
    let structured = result.get("structuredContent").map(Value::to_string);
    let texts = result.get("content").and_then(Value::as_array);
    let texts = texts.into_iter().flatten();
    let texts = texts
        .filter(|c| c["type"] == "text")
        .filter_map(|c| c["text"].as_str());
    let found = structured.and_then(|t| read(&t));
    found
        .or_else(|| texts.into_iter().find_map(read))
        .ok_or(Fault::invalid("mcp.not_a_suggestion"))
}

fn servers(db: &Connection) -> Result<McpListResponse> {
    let mut q = db.prepare(
        "SELECT id, name, url, has_token, registered_at FROM mcp_servers
         ORDER BY registered_at, id",
    )?;
    let items = q.query_map([], |r| {
        let url: String = r.get(2)?;
        Ok(McpServer {
            server_id: r.get::<_, Word<_>>(0)?.0,
            name: ShortName(r.get(1)?),
            address: line(url.trim_start_matches("https://")),
            has_token: r.get(3)?,
            registered_at: text(r.get(4)?),
        })
    })?;
    Ok(McpListResponse {
        items: items.collect::<rusqlite::Result<_>>()?,
    })
}

/// Tant qu'elle existe, un appel peut être annulé depuis l'écran.
struct Calling<'a>(&'a Inner, CorrelationId);

impl Drop for Calling<'_> {
    fn drop(&mut self) {
        lock(&self.0.calls).remove(&self.1);
    }
}

impl Inner {
    pub fn list_servers(&self) -> Result<McpListResponse> {
        self.db(servers)
    }

    fn server(&self, id: McpServerId) -> Result<Server> {
        let sql = "SELECT name, url, has_token FROM mcp_servers WHERE id = ?1";
        let row: Option<(String, String, bool)> = self.db(|db| {
            let row = db.query_row(sql, [word(&id)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)));
            Ok(row.optional()?)
        })?;
        let (name, url, has_token) = row.ok_or(UNKNOWN)?;
        Ok(Server {
            id,
            name,
            at: Address::parse(&url).ok_or(UNKNOWN)?,
            has_token,
        })
    }

    pub fn register_server(&self, r: &McpRegisterRequest) -> Result<McpRegisterResponse> {
        let url = match &r.transport {
            McpTransport::Http { url } => &url.0,
            McpTransport::Stdio { .. } => return Err(Fault::invalid("mcp.stdio_refused")),
        };
        let outside = self.reach_out()?;
        let at = Address::parse(url).ok_or(Fault::invalid("mcp.bad_address"))?;
        // Une question dans l'adresse contient souvent une clé, qui se verrait partout.
        if at.target.contains('?') {
            return Err(Fault::invalid("mcp.bad_address"));
        }
        let shown = format!("{}{}", at.host, at.target);
        let url = format!("https://{shown}");
        self.db(|db| {
            let known = "SELECT 1 FROM mcp_servers WHERE url = ?1";
            if db.prepare(known)?.exists([&url])? {
                return Err(Fault::invalid("mcp.already_known"));
            }
            let count: u32 = db.query_row("SELECT count(*) FROM mcp_servers", [], |r| r.get(0))?;
            if count >= MOST_SERVERS || shown.len() > 200 {
                return Err(Fault::invalid("mcp.bad_address"));
            }
            Ok(())
        })?;
        let refused = McpRegisterResponse { server: None };
        let question = Question::RegisterServer {
            name: &r.name.0,
            address: &shown,
            token: r.with_token,
        };
        if !self.ask(&question)? {
            return Ok(refused);
        }
        let id = McpServerId::random();
        if r.with_token {
            let Some(token) = self.ask_secret(&r.name.0)? else {
                return Ok(refused);
            };
            (outside.vault.save(&vault_name(id), &token)).map_err(|_| VAULT)?;
        }
        let list = self.db(|db| {
            db.execute(
                "INSERT INTO mcp_servers(id, name, url, has_token, registered_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                (word(&id), &r.name.0, &url, r.with_token, now_ms()),
            )?;
            servers(db)
        })?;
        let server = list.items.into_iter().find(|s| s.server_id == id);
        Ok(McpRegisterResponse { server })
    }

    pub fn unregister_server(&self, r: &McpServerRequest) -> Result<McpListResponse> {
        let server = self.server(r.server_id)?;
        if let Some(outside) = &self.config.outside {
            (outside.vault.forget(&vault_name(server.id))).map_err(|_| VAULT)?;
        }
        self.transaction(|db| {
            let id = word(&r.server_id);
            db.execute("DELETE FROM mcp_tools WHERE server_id = ?1", [&id])?;
            db.execute("DELETE FROM mcp_servers WHERE id = ?1", [&id])?;
            servers(db)
        })
    }

    /// Une demande, une réponse : le protocole ne garde rien d'une fois à l'autre.
    fn speak(
        &self,
        server: &Server,
        method: &str,
        mut params: Map<String, Value>,
        purpose: NetworkPurpose,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Map<String, Value>> {
        let outside = self.reach_out()?;
        let access = if server.has_token {
            let token = outside.vault.load(&vault_name(server.id));
            let token = token.map_err(|_| VAULT)?;
            let missing = Fault::new(ErrorCode::ConsentRequired, "services.no_key");
            Some(("Bearer", Arc::new(token.ok_or(missing)?)))
        } else {
            None
        };
        let mut headers = vec![
            ("Content-Type", "application/json".to_owned()),
            ("Accept", "application/json, text/event-stream".to_owned()),
            ("MCP-Protocol-Version", MCP_VERSION.to_owned()),
            ("Mcp-Method", method.to_owned()),
        ];
        if let Some(name) = params.get("name").and_then(Value::as_str) {
            headers.push(("Mcp-Name", name.to_owned()));
        }
        params.insert(
            "_meta".into(),
            json!({
                "io.modelcontextprotocol/protocolVersion": MCP_VERSION,
                "io.modelcontextprotocol/clientInfo": {
                    "name": "TeraPhoto", "version": self.config.version,
                },
                "io.modelcontextprotocol/clientCapabilities": {},
            }),
        );
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let ask = Ask {
            method: "POST",
            host: server.at.host.clone(),
            target: server.at.target.clone(),
            headers,
            access,
            body: body.to_string().into_bytes(),
        };
        let limits = Limits {
            bytes: MOST_ANSWER,
            time: PATIENCE,
            stopped,
            enough: Some(answered),
        };
        result_of(&self.exchange(purpose, ask, &limits)?)
    }

    /// Lit la liste des outils. Rien n'est appelé ; chaque description est retenue telle quelle.
    pub fn discover_tools(&self, r: &McpServerRequest) -> Result<McpDiscoverResponse> {
        let server = self.server(r.server_id)?;
        let stopped = || self.stopping();
        let purpose = NetworkPurpose::Tools;
        let result = self.speak(&server, "tools/list", Map::new(), purpose, &stopped)?;
        let listed = result.get("tools").and_then(Value::as_array);
        let listed = listed.ok_or(BAD_ANSWER)?;
        let mut tools: Vec<McpTool> = Vec::new();
        for t in listed {
            let name = t["name"].as_str().filter(|n| plain_name(n));
            // Un nom douteux ou répété ne se montre pas : on ne saurait pas lequel est appelé.
            let Some(name) = name.filter(|n| tools.iter().all(|k| k.tool_id != *n)) else {
                continue;
            };
            let schema = &t["inputSchema"];
            let written = serde_json::to_string_pretty(schema)?;
            let reason = match objection(schema) {
                _ if !schema.is_object() => Some("mcp.bad_schema"),
                None if written.chars().count() > MOST_NOTE => Some("mcp.schema_too_long"),
                reason => reason,
            };
            tools.push(McpTool {
                tool_id: name.to_owned(),
                definition_sha256: Sha256Hex(digest(&t.to_string())),
                title: line(t["title"].as_str().unwrap_or(name)),
                description: NoteText(note(t["description"].as_str().unwrap_or(""), MOST_NOTE)),
                arguments_schema: NoteText(note(&written, MOST_NOTE)),
                refused_key: reason.map(|k| MessageKey(k.into())),
            });
        }
        let more = tools.len() > MOST_TOOLS || result.get("nextCursor").is_some();
        tools.truncate(MOST_TOOLS);
        self.transaction(|db| {
            let id = word(&server.id);
            db.execute("DELETE FROM mcp_tools WHERE server_id = ?1", [&id])?;
            for t in &tools {
                db.execute(
                    "INSERT INTO mcp_tools(server_id, name, sha256, refused)
                     VALUES (?1, ?2, ?3, ?4)",
                    (
                        &id,
                        &t.tool_id,
                        &t.definition_sha256.0,
                        t.refused_key.as_ref().map(|k| &k.0),
                    ),
                )?;
            }
            Ok(())
        })?;
        Ok(McpDiscoverResponse { tools, more })
    }

    /// Appelle un outil avec les arguments que l'utilisateur vient d'approuver, et eux seuls.
    pub fn call_tool(&self, r: &McpCallRequest) -> Result<McpCallResponse> {
        let server = self.server(r.server_id)?;
        self.reach_out()?;
        let sql =
            "SELECT refused FROM mcp_tools WHERE server_id = ?1 AND name = ?2 AND sha256 = ?3";
        let known: Option<Option<String>> = self.db(|db| {
            let key = (word(&server.id), &r.tool_id, &r.definition_sha256.0);
            Ok(db.query_row(sql, key, |r| r.get(0)).optional()?)
        })?;
        match known {
            None => return Err(Fault::invalid("mcp.tool_changed")),
            Some(Some(_)) => return Err(Fault::invalid("mcp.tool_refused")),
            Some(None) => {}
        }
        let bad = Fault::invalid("mcp.bad_arguments");
        let arguments: Map<String, Value> =
            serde_json::from_str(&r.arguments.0).map_err(|_| bad.clone())?;
        // Ce qui est montré est ce qui part, au caractère près.
        let shown = Value::Object(arguments.clone()).to_string();
        if shown.chars().any(hidden) {
            return Err(bad);
        }
        if shown.len() > MOST_ARGUMENTS {
            return Err(Fault::invalid("mcp.arguments_too_long"));
        }
        let flag = Arc::new(AtomicBool::new(false));
        lock(&self.calls).insert(r.call_id, Arc::clone(&flag));
        let _calling = Calling(self, r.call_id);
        let question = Question::CallTool {
            server: &server.name,
            tool: &r.tool_id,
            arguments: &shown,
        };
        if !self.ask(&question)? {
            return Ok(McpCallResponse {
                sent: false,
                suggestion: None,
                comment: None,
            });
        }
        let stopped = || self.stopping() || flag.load(Ordering::SeqCst);
        if stopped() {
            return Err(Fault::CANCELLED);
        }
        let mut params = Map::new();
        params.insert("name".into(), r.tool_id.clone().into());
        params.insert("arguments".into(), Value::Object(arguments));
        let purpose = NetworkPurpose::Call;
        let result = self.speak(&server, "tools/call", params, purpose, &stopped)?;
        let found = suggestion(&result)?;
        Ok(McpCallResponse {
            sent: true,
            suggestion: Some(found.adjustments),
            comment: found.comment.map(|c| NoteText(note(&c.0, MOST_NOTE))),
        })
    }

    /// Cesse d'attendre. Dans cette version du protocole, fermer la liaison est l'annulation.
    pub fn cancel_tool(&self, r: &McpCancelRequest) -> Result<McpCancelResponse> {
        let calls = lock(&self.calls);
        let flag = calls.get(&r.call_id);
        if let Some(flag) = flag {
            flag.store(true, Ordering::SeqCst);
        }
        Ok(McpCancelResponse {
            cancelled: flag.is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn told(media: &str, status: u16, body: &str) -> Told {
        Told {
            status,
            media: media.into(),
            retry_after: None,
            body: body.into(),
        }
    }

    #[test]
    fn a_stream_is_read_up_to_its_answer() {
        let stream = ": attente\n\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\n\n\
                      event: message\r\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\r\ndata: \"result\":\
                      {\"resultType\":\"complete\",\"tools\":[]}}\r\n\r\n";
        assert!(answered(stream.as_bytes()));
        assert!(!answered(&stream.as_bytes()[..stream.len() - 2]));
        let result = result_of(&told("text/event-stream", 200, stream)).unwrap();
        assert!(result.contains_key("tools"));
    }

    #[test]
    fn every_other_answer_is_refused_with_its_reason() {
        let key = |t: Told| result_of(&t).unwrap_err().key;
        let json = "application/json";
        let error = |code: i32| format!(r#"{{"jsonrpc":"2.0","id":1,"error":{{"code":{code}}}}}"#);
        assert_eq!(key(told(json, 400, &error(-32022))), "mcp.other_version");
        assert_eq!(key(told(json, 400, &error(-32020))), "mcp.refused");
        assert_eq!(key(told(json, 200, &error(-32601))), "mcp.refused");
        assert_eq!(key(told("", 401, "")), "mcp.token_refused");
        assert_eq!(key(told("text/html", 200, "<p>")), "mcp.bad_answer");
        let more = r#"{"id":1,"result":{"resultType":"input_required"}}"#;
        assert_eq!(key(told(json, 200, more)), "mcp.asks_more");
        let other = r#"{"id":2,"result":{"resultType":"complete"}}"#;
        assert_eq!(key(told(json, 200, other)), "mcp.bad_answer");
    }

    #[test]
    fn only_a_recipe_can_be_suggested() {
        let answer = |v: Value| v.as_object().unwrap().clone();
        let recipe = json!({ "schemaVersion": 1, "adjustments": { "contrast": 10 },
                             "comment": null });
        let good = answer(json!({ "structuredContent": recipe }));
        assert!(suggestion(&good).is_ok());
        let text = answer(json!({ "content": [{ "type": "text", "text": recipe.to_string() }] }));
        assert!(suggestion(&text).is_ok());
        for bad in [
            json!({ "content": [{ "type": "text", "text": "Passez en mode Pro." }] }),
            json!({ "structuredContent": { "schemaVersion": 1, "adjustments": {},
                    "comment": null, "mode": "pro" } }),
            json!({ "structuredContent": { "schemaVersion": 1, "comment": null,
                    "adjustments": { "contrast": 100_000 } } }),
        ] {
            assert_eq!(
                suggestion(&answer(bad)).unwrap_err().key,
                "mcp.not_a_suggestion"
            );
        }
        let failed = answer(json!({ "isError": true, "structuredContent": recipe }));
        assert_eq!(suggestion(&failed).unwrap_err().key, "mcp.tool_failed");
    }

    #[test]
    fn a_schema_that_reaches_elsewhere_is_refused() {
        let far = json!({ "properties": { "a": { "$ref": "https://exemple.test/a.json" } } });
        assert_eq!(objection(&far), Some("mcp.remote_schema"));
        let head = json!({ "properties": { "a": { "x-mcp-header": "Region" } } });
        assert_eq!(objection(&head), Some("mcp.needs_headers"));
        assert_eq!(objection(&json!({ "a": { "$ref": "#/$defs/b" } })), None);
        assert_eq!(note("a\u{202e}b\u{7}c\nd", 3), "abc");
    }
}
