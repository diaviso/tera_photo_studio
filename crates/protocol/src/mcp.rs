//! Serveurs d'outils externes par le protocole MCP (ADR-09, ADR-21). Le cœur parle au serveur ;
//! la fenêtre ne voit que ce qui suit, et rien de ce que dit un serveur n'est un ordre.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::adjustments::Adjustments;
use crate::common::*;
use crate::decode::{Contract, Problem};

/// Seule version parlée. Une autre est refusée, jamais devinée.
pub const MCP_VERSION: &str = "2026-07-28";

dto! {
    McpServer {
        server_id: McpServerId,
        name: ShortName,
        /// Site et chemin contactés, sans la question.
        address: DisplayText,
        has_token: bool,
        registered_at: Timestamp,
    }
    McpListResponse {
        #[schemars(length(max = 20))]
        items: Vec<McpServer>,
    }
    McpRegisterRequest {
        name: ShortName,
        transport: McpTransport,
        /// Demander un jeton dans la boîte de Windows.
        with_token: bool,
    }
    McpRegisterResponse {
        /// `null` : l'utilisateur a refusé.
        server: Option<McpServer>,
    }
    McpServerRequest { server_id: McpServerId }
    /// Un outil, dans les mots du serveur : textes non fiables, à montrer comme tels.
    McpTool {
        #[schemars(length(min = 1, max = 128), regex(pattern = r"^[A-Za-z0-9_./-]+$"))]
        tool_id: String,
        /// Empreinte de la description approuvée : si elle change, il faut la relire.
        definition_sha256: Sha256Hex,
        title: DisplayText,
        description: NoteText,
        /// Arguments attendus, en JSON Schema, tels que reçus.
        arguments_schema: NoteText,
        /// Pourquoi l'application ne l'appellera pas.
        refused_key: Option<MessageKey>,
    }
    McpDiscoverResponse {
        #[schemars(length(max = 100))]
        tools: Vec<McpTool>,
        /// Le serveur en annonce davantage.
        more: bool,
    }
    McpCallRequest {
        /// Choisi par la fenêtre, pour pouvoir annuler pendant l'attente.
        call_id: CorrelationId,
        server_id: McpServerId,
        #[schemars(length(min = 1, max = 128), regex(pattern = r"^[A-Za-z0-9_./-]+$"))]
        tool_id: String,
        definition_sha256: Sha256Hex,
        /// Objet JSON, montré mot pour mot dans la boîte de Windows avant l'envoi.
        arguments: NoteText,
    }
    McpCallResponse {
        /// Faux : l'utilisateur a refusé, rien n'est parti.
        sent: bool,
        /// Réglages proposés, contrôlés par le contrat. Rien n'est appliqué.
        suggestion: Option<Box<Adjustments>>,
        /// Mots du serveur, si la réponse en contient.
        comment: Option<NoteText>,
    }
    McpCancelRequest { call_id: CorrelationId }
    McpCancelResponse { cancelled: bool }
    /// Seule réponse qui peut devenir une suggestion.
    RecipeSuggestion {
        schema_version: SchemaV1,
        adjustments: Box<Adjustments>,
        comment: Option<NoteText>,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum McpTransport {
    Http {
        url: HttpsUrl,
    },
    /// Programme lancé sur cet ordinateur : décrit pour pouvoir dire non, jamais lancé.
    Stdio {
        command: DisplayText,
    },
}

contracts!(
    McpListResponse,
    McpRegisterRequest,
    McpRegisterResponse,
    McpServerRequest,
    McpDiscoverResponse,
    McpCallRequest,
    McpCancelRequest,
    McpCancelResponse,
);

impl Contract for McpCallResponse {
    fn problems(&self) -> Vec<Problem> {
        let inner = self.suggestion.as_ref();
        inner.map_or_else(Vec::new, |a| a.problems("/suggestion"))
    }
}

impl Contract for RecipeSuggestion {
    fn problems(&self) -> Vec<Problem> {
        self.adjustments.problems("/adjustments")
    }
}
