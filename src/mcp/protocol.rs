//! The agent's requests (MAX-149), revision 2026-07-28: stateless, each request carrying its
//! protocol version and the agent's capabilities in `params._meta`. In front, the legacy
//! handshake (2025-11-25, 2025-06-18) most agents still use: `initialize` gives the values
//! the later requests then carry none of. What each method answers, no stdio here, so it is
//! tested alone
use std::{
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use serde_json::{Value as Json, json};

use super::maxicoms::{Lost, Maxicoms};
use crate::api::rpc::{self, Request, RpcError};

/// The revisions answered: the one this server follows
pub const SUPPORTED: &[&str] = &["2026-07-28"];

/// The legacy revisions `initialize` agrees on, the newest first
pub const LEGACY: &[&str] = &["2025-11-25", "2025-06-18"];

/// The `_meta` keys of a request, and of a result
const PROTOCOL_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const CLIENT_CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
const CLIENT_INFO: &str = "io.modelcontextprotocol/clientInfo";
const SERVER_INFO: &str = "io.modelcontextprotocol/serverInfo";
const SUBSCRIPTION_ID: &str = "io.modelcontextprotocol/subscriptionId";

/// A version not in `SUPPORTED`, the spec's code
pub const UNSUPPORTED_VERSION: i64 = -32022;

/// The standard message of "method not found": Claude Code reads the text, not only the code,
/// to fall back to `initialize`
const METHOD_NOT_FOUND: &str = "Method not found";

/// How long the agent may keep `server/discover` and `tools/list`, in ms: the tools never
/// change while this build runs
const TTL_MS: u64 = 60 * 60 * 1000;

/// How long a tool waits for a maxicom that never waits (a query): one busy longer is said
const CALL_WAIT: Duration = Duration::from_secs(10);

/// The guide given to the model with `server/discover`: Claude Code keeps 2048 characters
pub const INSTRUCTIONS: &str = "\
maxicom is a serial and TCP terminal, often linked to an embedded board. Each maxicom \
running on this computer is an instance: list_instances shows them. Every other tool takes \
an optional `instance`, a pid or a saved link's name, needed only when several run. No \
maxicom running: ask the user to start one, e.g. `maxicom --headless`. The user sets what \
this server may do in maxicom's [api] settings, and may be asked in maxicom to allow an \
action: a refused call says so, don't retry it.";

/// What answering a request gives
#[derive(Debug, PartialEq)]
pub enum Answer {
    /// the reply to send
    Reply(Result<Json, RpcError>),
    /// a subscription opened: its acknowledgement line, then no reply until it is cancelled
    Listening(String),
}

/// The legacy handshake's values, once `initialize` came: the `_meta` the later requests
/// carry none of, kept for the server's life
#[derive(Default)]
pub struct Handshake {
    meta: Mutex<Option<Json>>,
}

impl Handshake {
    fn set(&self, meta: Json) {
        *self.lock() = Some(meta);
    }

    fn done(&self) -> bool {
        self.lock().is_some()
    }

    /// The agent's `clientInfo` from `initialize`
    fn client_info(&self) -> Option<Json> {
        let meta = self.lock();
        meta.as_ref()?.get(CLIENT_INFO).cloned()
    }

    fn lock(&self) -> MutexGuard<'_, Option<Json>> {
        self.meta
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The revision a request is read in: its own `_meta`'s, else the legacy handshake's
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Era {
    /// 2026-07-28, the values in the request
    Modern,
    /// after `initialize`, the values from it
    Legacy,
}

/// What answers the agent: the legacy handshake, and the maxicoms reached, both kept for the
/// server's life and shared by the call threads
#[derive(Default)]
pub struct Server {
    handshake: Handshake,
    maxicoms: Maxicoms,
}

impl Server {
    /// The answer to `request`, which has an id
    pub fn answer(&self, request: &Request) -> Answer {
        let handshake = &self.handshake;
        let params = request.params.as_ref();
        let era = || era(params, handshake);
        let reply = match request.method.as_str() {
            "initialize" => return Answer::Reply(initialize(params, handshake)),
            "ping" => era().map(|era| (era, json!({}))),
            "server/discover" => era().map(|era| (era, discover())),
            "tools/list" => era().map(|era| (era, tools_list())),
            "tools/call" => era().and_then(|era| Ok((era, self.tools_call(params)?))),
            "subscriptions/listen" => match era() {
                Ok(_) => return Answer::Listening(acknowledged(request)),
                Err(error) => Err(error),
            },
            method => {
                eprintln!("maxicom mcp: {method}: method not found");
                Err(RpcError {
                    code: rpc::METHOD_NOT_FOUND,
                    message: METHOD_NOT_FOUND.to_string(),
                    data: None,
                })
            }
        };
        Answer::Reply(reply.map(|(era, result)| match era {
            Era::Modern => complete(result),
            Era::Legacy => legacy(result),
        }))
    }

    /// `tools/call`: the tool named. A tool that fails answers `isError: true`; an unknown
    /// one is an error of the request
    fn tools_call(&self, params: Option<&Json>) -> Result<Json, RpcError> {
        let Some(name) = params.and_then(|params| params.get("name")?.as_str()) else {
            return Err(RpcError::invalid_params(
                "tools/call needs a tool's \"name\"",
            ));
        };
        match name {
            "list_instances" => {
                let instances = self.maxicoms.list(&self.client_name(params));
                Ok(tool_result(json!({ "instances": instances })))
            }
            "query" => Ok(self.query(params)),
            name => Err(RpcError::invalid_params(format!("Unknown tool: {name}"))),
        }
    }

    /// `query`: a getter's value from the maxicom `instance` names, the API's `query`
    fn query(&self, params: Option<&Json>) -> Json {
        let arguments = params.and_then(|params| params.get("arguments"));
        let argument = |name| arguments.and_then(|arguments| arguments.get(name));
        let Some(command) = argument("command").and_then(Json::as_str) else {
            return tool_error("query needs a \"command\": a getter, e.g. `status`");
        };
        // a pid may come as a number
        let instance = argument("instance").map(|instance| match instance {
            Json::String(text) => text.clone(),
            other => other.to_string(),
        });
        let maxicom = match (self.maxicoms).instance(instance.as_deref(), &self.client_name(params))
        {
            Ok(maxicom) => maxicom,
            Err(why) => return tool_error(&why),
        };
        match maxicom.call("query", json!({ "command": command }), Some(CALL_WAIT)) {
            Ok(Ok(value)) => tool_result(json!({ "command": command, "value": value })),
            Ok(Err(error)) => tool_error(&error.message),
            Err(Lost::Gone) => tool_error("maxicom quit before its answer"),
            Err(Lost::TimedOut) => tool_error("maxicom didn't answer in time"),
        }
    }

    /// The name given to the maxicoms in `hello`: the agent's own, from the request's
    /// `_meta` or the handshake, as "maxicom mcp (claude-code)"
    fn client_name(&self, params: Option<&Json>) -> String {
        let info = (params.and_then(|params| params.get("_meta")?.get(CLIENT_INFO).cloned()))
            .or_else(|| self.handshake.client_info());
        match info.as_ref().and_then(|info| info.get("name")?.as_str()) {
            Some(agent) => format!("maxicom mcp ({agent})"),
            None => "maxicom mcp".to_string(),
        }
    }
}

/// A request without a version in its `_meta` is legacy once `initialize` came; else its
/// `_meta` is checked
fn era(params: Option<&Json>, handshake: &Handshake) -> Result<Era, RpcError> {
    let meta = params.and_then(|params| params.get("_meta"));
    if meta.and_then(|meta| meta.get(PROTOCOL_VERSION)).is_none() && handshake.done() {
        return Ok(Era::Legacy);
    }
    check_meta(params).map(|()| Era::Modern)
}

/// `initialize`, the legacy handshake: the version asked when it is one of `LEGACY`, else the
/// newest, kept with the agent's capabilities and name for the requests after it
fn initialize(params: Option<&Json>, handshake: &Handshake) -> Result<Json, RpcError> {
    let Some(asked) = params.and_then(|params| params.get("protocolVersion")?.as_str()) else {
        return Err(RpcError::invalid_params(
            "initialize needs a \"protocolVersion\"",
        ));
    };
    let version = *LEGACY
        .iter()
        .find(|&&known| known == asked)
        .unwrap_or(&LEGACY[0]);
    let given = |key| params.and_then(|params| params.get(key)).cloned();
    handshake.set(json!({
        PROTOCOL_VERSION: version,
        CLIENT_CAPABILITIES: given("capabilities").unwrap_or_else(|| json!({})),
        CLIENT_INFO: given("clientInfo"),
    }));
    Ok(json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": server_info(),
        "instructions": INSTRUCTIONS,
    }))
}

/// Checks the `_meta` every request carries: a supported version, the agent's capabilities
fn check_meta(params: Option<&Json>) -> Result<(), RpcError> {
    let meta = params.and_then(|params| params.get("_meta"));
    let missing = |key: &str| RpcError::invalid_params(format!("_meta needs \"{key}\""));
    let Some(version) = meta.and_then(|meta| meta.get(PROTOCOL_VERSION)) else {
        return Err(missing(PROTOCOL_VERSION));
    };
    if !meta.is_some_and(|meta| meta.get(CLIENT_CAPABILITIES).is_some_and(Json::is_object)) {
        return Err(missing(CLIENT_CAPABILITIES));
    }
    if !version
        .as_str()
        .is_some_and(|version| SUPPORTED.contains(&version))
    {
        return Err(RpcError {
            code: UNSUPPORTED_VERSION,
            message: "Unsupported protocol version".to_string(),
            data: Some(Box::new(
                json!({ "supported": SUPPORTED, "requested": version }),
            )),
        });
    }
    Ok(())
}

/// A result as every one ends: complete, with the server's name and version
fn complete(mut result: Json) -> Json {
    if let Json::Object(object) = &mut result {
        object.insert("resultType".to_string(), json!("complete"));
        let meta = object.entry("_meta").or_insert_with(|| json!({}));
        meta[SERVER_INFO] = server_info();
    }
    result
}

/// A result as the legacy revisions give it: no cache hints, which they don't have
fn legacy(mut result: Json) -> Json {
    if let Json::Object(object) = &mut result {
        object.remove("ttlMs");
        object.remove("cacheScope");
    }
    result
}

fn server_info() -> Json {
    json!({ "name": "maxicom", "version": env!("CARGO_PKG_VERSION") })
}

/// `server/discover`: the revisions, the capabilities (tools, a list that never changes) and
/// the guide
fn discover() -> Json {
    json!({
        "supportedVersions": SUPPORTED,
        "capabilities": { "tools": {} },
        "instructions": INSTRUCTIONS,
        "ttlMs": TTL_MS,
        "cacheScope": "public",
    })
}

/// `tools/list`: one page, always the same. Claude Code shows no tools without the cache
/// hints
fn tools_list() -> Json {
    json!({ "tools": [list_instances(), query_tool()], "ttlMs": TTL_MS, "cacheScope": "public" })
}

/// `list_instances`, the maxicoms running on this computer
fn list_instances() -> Json {
    json!({
        "name": "list_instances",
        "title": "List maxicom instances",
        "description": "The maxicoms running on this computer, each one an instance: its pid, \
            its link (label, saved link name and address), when it started, what the user lets \
            this server do there (access), and whether it answers. Give a pid or a saved \
            link's name as `instance` to the other tools when several run.",
        "inputSchema": { "type": "object", "additionalProperties": false },
        "annotations": { "readOnlyHint": true, "openWorldHint": false },
    })
}

/// `query`, a getter's value
fn query_tool() -> Json {
    json!({
        "name": "query",
        "title": "Query maxicom",
        "description": "A value from maxicom: one of its getters, as typed on its command \
            line, e.g. `status`, `screen`, `get local-echo`. `commands` lists them all, with \
            their arguments.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "command": { "type": "string", "description": "The getter and its arguments" },
                "instance": {
                    "type": "string",
                    "description": "The maxicom: its pid or its saved link's name, needed \
                        only when several run",
                },
            },
            "required": ["command"],
            "additionalProperties": false,
        },
        "annotations": { "readOnlyHint": true, "openWorldHint": false },
    })
}

/// A tool that failed: why, for the model to read
fn tool_error(why: &str) -> Json {
    json!({ "content": [{ "type": "text", "text": why }], "isError": true })
}

/// A tool's result: its value as structured content, and as JSON text for the agents that
/// read only the text
fn tool_result(value: Json) -> Json {
    json!({
        "content": [{ "type": "text", "text": value.to_string() }],
        "structuredContent": value,
        "isError": false,
    })
}

/// The acknowledgement of `subscriptions/listen`, the notification sent before any other on
/// it: no kind of notification agreed, as the tools never change
fn acknowledged(request: &Request) -> String {
    let id = request.id.clone().unwrap_or(Json::Null);
    let params = json!({ "_meta": { SUBSCRIPTION_ID: id }, "notifications": {} });
    rpc::notification("notifications/subscriptions/acknowledged", params)
}

#[cfg(test)]
#[path = "../tests/mcp/protocol.rs"]
mod tests;
