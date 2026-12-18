//! The agent's requests, revision 2026-07-28 (MAX-149).

use serde_json::json;

use super::*;
use crate::mcp::maxicoms::Cancel;

fn meta() -> Json {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": { "name": "claude-code", "version": "2.1.332" },
        "io.modelcontextprotocol/clientCapabilities": { "roots": { "listChanged": true } },
    })
}

fn request(method: &str, params: Json) -> Request {
    Request {
        id: Some(json!(1)),
        method: method.to_string(),
        params: Some(params),
    }
}

fn reply(method: &str, params: Json) -> Result<Json, RpcError> {
    match Server::default().answer(&request(method, params), &Cancel::default()) {
        Answer::Reply(reply) => reply,
        Answer::Listening(line) => panic!("listening: {line}"),
    }
}

/// MAX-149: `server/discover` as Claude Code's probe gets it: complete, the one revision,
/// tools that never change, the server's info in `_meta`, and the cache hints.
#[test]
fn discover_answers_the_probe() {
    let result = reply("server/discover", json!({ "_meta": meta() })).unwrap();
    assert_eq!(result["resultType"], "complete");
    assert_eq!(result["supportedVersions"], json!(["2026-07-28"]));
    assert_eq!(result["capabilities"], json!({ "tools": {} }));
    assert_eq!(result["instructions"], INSTRUCTIONS);
    assert_eq!(result["ttlMs"], 3_600_000);
    assert_eq!(result["cacheScope"], "public");
    let info = &result["_meta"]["io.modelcontextprotocol/serverInfo"];
    assert_eq!(info["name"], "maxicom");
    assert_eq!(info["version"], env!("CARGO_PKG_VERSION"));
}

/// MAX-149: Claude Code keeps 2048 characters of the instructions.
#[test]
fn instructions_fit() {
    assert!(INSTRUCTIONS.chars().count() <= 2048);
}

/// MAX-149: a request without the version or the capabilities is invalid params; an unknown
/// version is the spec's -32022 with what is supported and what was asked.
#[test]
fn meta_is_checked() {
    let error = |params| reply("tools/list", params).unwrap_err();
    for params in [json!({}), json!({ "_meta": {} })] {
        let missing = error(params);
        assert_eq!(missing.code, rpc::INVALID_PARAMS);
        assert!(missing.message.contains("protocolVersion"), "{missing:?}");
    }
    let mut no_capabilities = meta();
    no_capabilities
        .as_object_mut()
        .unwrap()
        .remove("io.modelcontextprotocol/clientCapabilities");
    let missing = error(json!({ "_meta": no_capabilities }));
    assert_eq!(missing.code, rpc::INVALID_PARAMS);
    assert!(
        missing.message.contains("clientCapabilities"),
        "{missing:?}"
    );
    let mut old = meta();
    old["io.modelcontextprotocol/protocolVersion"] = json!("2025-11-25");
    let unsupported = error(json!({ "_meta": old }));
    assert_eq!(unsupported.code, UNSUPPORTED_VERSION);
    assert_eq!(unsupported.message, "Unsupported protocol version");
    assert_eq!(
        unsupported.data,
        Some(Box::new(
            json!({ "supported": ["2026-07-28"], "requested": "2025-11-25" })
        ))
    );
    // and the reply line carries the data
    let line = rpc::reply(&json!(1), Err(unsupported));
    let sent: Json = serde_json::from_str(&line).unwrap();
    assert_eq!(sent["error"]["data"]["requested"], "2025-11-25");
}

/// MAX-149: an unknown method keeps the standard text, and is checked before `_meta`.
#[test]
fn unknown_method_before_meta() {
    let error = reply("resources/list", json!({})).unwrap_err();
    assert_eq!(error.code, rpc::METHOD_NOT_FOUND);
    assert_eq!(error.message, "Method not found");
}

/// MAX-149: `tools/list` is complete with the cache hints (Claude Code shows no tools
/// without them); `tools/call` of an unknown tool, or with no name, is invalid params.
#[test]
fn tools_list_and_call() {
    let result = reply("tools/list", json!({ "_meta": meta() })).unwrap();
    assert_eq!(result["resultType"], "complete");
    let tools = result["tools"].as_array().unwrap();
    let names: Vec<_> = tools.iter().map(|tool| tool["name"].clone()).collect();
    assert_eq!(
        names,
        [
            "list_instances",
            "status",
            "get_screen",
            "read_output",
            "wait_for",
            "events",
            "query",
            "run",
            "send",
            "reset",
            "busy",
            "narrate"
        ]
        .map(|name| json!(name))
    );
    assert_eq!(
        tools[0]["inputSchema"],
        json!({ "type": "object", "additionalProperties": false })
    );
    assert_eq!(result["ttlMs"], 3_600_000);
    assert_eq!(result["cacheScope"], "public");
    assert!(result["_meta"]["io.modelcontextprotocol/serverInfo"].is_object());
    let call = |params| reply("tools/call", params).unwrap_err();
    let unknown = call(json!({ "_meta": meta(), "name": "nope", "arguments": {} }));
    assert_eq!(unknown.code, rpc::INVALID_PARAMS);
    assert_eq!(unknown.message, "Unknown tool: nope");
    assert_eq!(call(json!({ "_meta": meta() })).code, rpc::INVALID_PARAMS);
}

/// MAX-149: `subscriptions/listen` is acknowledged by a notification naming the subscription
/// by the request's id, with no kind of notification agreed; it gets no reply.
#[test]
fn listen_is_acknowledged() {
    let params = json!({ "_meta": meta(), "notifications": { "toolsListChanged": true } });
    let Answer::Listening(line) =
        Server::default().answer(&request("subscriptions/listen", params), &Cancel::default())
    else {
        panic!("not listening");
    };
    let sent: Json = serde_json::from_str(&line).unwrap();
    assert_eq!(
        sent,
        json!({
            "jsonrpc": "2.0",
            "method": "notifications/subscriptions/acknowledged",
            "params": {
                "_meta": { "io.modelcontextprotocol/subscriptionId": 1 },
                "notifications": {},
            },
        })
    );
    // without its `_meta`, an error reply as any request
    let answered = Server::default().answer(
        &request("subscriptions/listen", json!({})),
        &Cancel::default(),
    );
    assert!(matches!(answered, Answer::Reply(Err(_))));
}

/// The answer to `method` from `server`, after the handshake it holds when it had one
fn legacy_reply(server: &Server, method: &str, params: Json) -> Result<Json, RpcError> {
    match server.answer(&request(method, params), &Cancel::default()) {
        Answer::Reply(reply) => reply,
        Answer::Listening(line) => panic!("listening: {line}"),
    }
}

/// MAX-149 step 3: `initialize` agrees on the version asked when it is a legacy one, else on
/// the newest; its result is the legacy shape, with the guide; no version is invalid params.
#[test]
fn initialize_agrees_on_a_version() {
    let initialize = |version: &str| {
        let params = json!({
            "protocolVersion": version,
            "capabilities": { "roots": {} },
            "clientInfo": { "name": "opencode", "version": "2.3.2" },
        });
        legacy_reply(&Server::default(), "initialize", params).unwrap()
    };
    assert_eq!(
        initialize("2025-11-25"),
        json!({
            "protocolVersion": "2025-11-25",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "maxicom", "version": env!("CARGO_PKG_VERSION") },
            "instructions": INSTRUCTIONS,
        })
    );
    assert_eq!(initialize("2025-06-18")["protocolVersion"], "2025-06-18");
    for asked in ["2024-11-05", "2026-07-28"] {
        assert_eq!(
            initialize(asked)["protocolVersion"],
            "2025-11-25",
            "{asked}"
        );
    }
    let error = legacy_reply(&Server::default(), "initialize", json!({})).unwrap_err();
    assert_eq!(error.code, rpc::INVALID_PARAMS);
}

/// MAX-149 step 3: after `initialize`, a request without `_meta` is answered in the legacy
/// shape (no resultType, cache hints or `_meta`); one with its own `_meta` stays modern;
/// before `initialize`, a request without `_meta` is still invalid params. `ping` answers {}.
#[test]
fn requests_after_the_handshake() {
    let server = Server::default();
    let before = legacy_reply(&server, "tools/list", json!({})).unwrap_err();
    assert_eq!(before.code, rpc::INVALID_PARAMS);
    let params = json!({ "protocolVersion": "2025-11-25", "capabilities": {} });
    legacy_reply(&server, "initialize", params).unwrap();
    let listed = legacy_reply(&server, "tools/list", json!({})).unwrap();
    assert_eq!(listed.as_object().unwrap().len(), 1, "{listed}");
    assert_eq!(listed["tools"][0]["name"], "list_instances");
    assert_eq!(legacy_reply(&server, "ping", json!({})).unwrap(), json!({}));
    let unknown = legacy_reply(&server, "tools/call", json!({ "name": "nope" }));
    assert_eq!(unknown.unwrap_err().message, "Unknown tool: nope");
    let modern = legacy_reply(&server, "tools/list", json!({ "_meta": meta() })).unwrap();
    assert_eq!(modern["resultType"], "complete");
    assert_eq!(modern["ttlMs"], 3_600_000);
    // and a modern `ping`
    let ping = reply("ping", json!({ "_meta": meta() })).unwrap();
    assert_eq!(ping["resultType"], "complete");
}

/// MAX-149 step 4: the name given to the maxicoms in `hello` is the agent's, from the
/// request's `_meta`, else from `initialize`, else none.
#[test]
fn hello_names_the_agent() {
    let server = Server::default();
    let client_name = |params: Option<&Json>| {
        let agent = server.agent_name(params);
        server.maxicoms.client_name(agent.as_deref())
    };
    assert_eq!(client_name(None), "maxicom mcp");
    let modern = json!({ "_meta": meta() });
    assert_eq!(client_name(Some(&modern)), "maxicom mcp (claude-code)");
    let params = json!({
        "protocolVersion": "2025-11-25",
        "capabilities": {},
        "clientInfo": { "name": "opencode", "version": "2.3.2" },
    });
    legacy_reply(&server, "initialize", params).unwrap();
    assert_eq!(client_name(Some(&json!({}))), "maxicom mcp (opencode)");
}

/// MAX-149 step 4c: a tool that fails answers its reason with `isError: true`, not an error
/// of the request: `query` without its command.
#[test]
fn tool_errors_are_results() {
    let server = Server::default();
    let params = json!({ "_meta": meta(), "name": "query", "arguments": {} });
    let result = legacy_reply(&server, "tools/call", params).unwrap();
    assert_eq!(result["isError"], true);
    assert_eq!(result["resultType"], "complete");
    let why = result["content"][0]["text"].as_str().unwrap();
    assert!(why.contains("\"command\""), "{why}");
}
