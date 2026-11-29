//! `maxicom mcp`'s stdio loop (MAX-149): framing and the dispatch skeleton.

use std::io::Cursor;

use serde_json::json;

use super::*;

/// The lines `input` gives back, each one read as JSON, sorted by the id's JSON text (strings
/// first): the calls answer in any order
fn served(input: &[u8]) -> Vec<Json> {
    let to_agent = Arc::new(ToAgent::new(Vec::new()));
    for call in serve_agent(Cursor::new(input.to_vec()), &to_agent) {
        call.join().unwrap();
    }
    let output = to_agent.stdout.lock().unwrap().clone();
    let mut replies: Vec<Json> = (String::from_utf8(output).unwrap().lines())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    replies.sort_by_key(|reply| reply["id"].to_string());
    replies
}

/// MAX-149: an unknown method gets the standard message; a reply per request, to its id, one
/// line each.
#[test]
fn unknown_methods_get_the_standard_error() {
    let replies = served(
        b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"resources/list\"}\n\
          {\"jsonrpc\":\"2.0\",\"id\":\"b\",\"method\":\"prompts/list\",\"params\":{}}\n",
    );
    assert_eq!(
        replies,
        [
            json!({"jsonrpc": "2.0", "id": "b",
                   "error": {"code": -32601, "message": "Method not found"}}),
            json!({"jsonrpc": "2.0", "id": 1,
                   "error": {"code": -32601, "message": "Method not found"}}),
        ]
    );
}

/// MAX-149: notifications and the client's responses get no reply, nor do blank lines; the
/// last line needs no newline.
#[test]
fn notifications_responses_and_blank_lines_are_silent() {
    let replies = served(
        b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n\
          \n   \r\n\
          {\"jsonrpc\":\"2.0\",\"id\":7,\"result\":{}}\n\
          {\"jsonrpc\":\"2.0\",\"id\":8,\"error\":{\"code\":1,\"message\":\"no\"}}\n\
          {\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}",
    );
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0]["id"], 2);
}

/// MAX-149: a line that isn't JSON is a parse error to a null id, a request that isn't valid
/// an invalid request to its id, and the server reads on after both (the API socket closes on
/// the first: stdio has no second connection).
#[test]
fn bad_lines_are_answered_and_reading_goes_on() {
    let replies = served(
        b"not json\n\
          {\"jsonrpc\":\"1.0\",\"id\":3,\"method\":\"ping\"}\n\
          [1, 2]\n\
          {\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"resources/list\"}\n",
    );
    let codes: Vec<_> = (replies.iter())
        .map(|reply| (reply["id"].clone(), reply["error"]["code"].clone()))
        .collect();
    assert_eq!(
        codes,
        [
            (json!(3), json!(-32600)),
            (json!(4), json!(-32601)),
            (json!(null), json!(-32700)),
            (json!(null), json!(-32600)),
        ]
    );
}

/// MAX-149: a line past `rpc::MAX_LINE` is skipped to its newline, answered with a parse
/// error, and the next line is read.
#[test]
fn a_too_long_line_is_skipped() {
    let mut input = vec![b'x'; rpc::MAX_LINE * 2 + 10];
    input.push(b'\n');
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"ping\"}\n");
    let replies = served(&input);
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0]["id"], 5);
    assert_eq!(replies[1]["error"]["code"], -32700);
    // and when the input ends inside it
    let replies = served(&vec![b'x'; rpc::MAX_LINE + 1]);
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0]["error"]["code"], -32700);
}

/// MAX-149: `notifications/cancelled` takes its request out of the running ones, so its call
/// thread sends no reply; an unknown or ended request is ignored.
#[test]
fn a_cancelled_call_sends_no_reply() {
    let running = RunningCalls::default();
    running.start(&json!(1));
    running.start(&json!("1"));
    cancel(&running, Some(&json!({ "requestId": 1, "reason": "user" })));
    assert!(!running.finish(&json!(1)));
    // the string id "1" is another request
    assert!(running.finish(&json!("1")));
    // unknown, ended, or no id: nothing happens
    cancel(&running, Some(&json!({ "requestId": 9 })));
    cancel(&running, Some(&json!({})));
    cancel(&running, None);
}

/// MAX-149: `subscriptions/listen` gets its acknowledgement and never a reply, and the server
/// reads on.
#[test]
fn listen_is_acknowledged_without_reply() {
    let meta = r#"{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}"#;
    let input = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"subscriptions/listen\",\"params\":{{\"_meta\":{meta}}}}}\n\
         {{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"tools/list\",\"params\":{{\"_meta\":{meta}}}}}\n"
    );
    let lines = served(input.as_bytes());
    assert_eq!(lines.len(), 2);
    // the list's reply first, then the acknowledgement, which has no id (sorted as `null`)
    assert_eq!(lines[0]["id"], 4);
    assert_eq!(lines[0]["result"]["tools"][0]["name"], "list_instances");
    assert_eq!(
        lines[1]["method"],
        "notifications/subscriptions/acknowledged"
    );
    assert_eq!(
        lines[1]["params"]["_meta"]["io.modelcontextprotocol/subscriptionId"],
        3
    );
}

/// MAX-149 step 3: a legacy start as OpenCode and Pi send it: `initialize` is answered, the
/// `initialized` notification isn't. (The requests after it are in the protocol tests: here
/// each line runs on its own thread, while an agent waits for the `initialize` reply.)
#[test]
fn a_legacy_start() {
    let lines = served(
        b"{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-11-25\",\"capabilities\":{},\"clientInfo\":{\"name\":\"pi\",\"version\":\"1.6.0\"}}}\n\
          {\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
    );
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["id"], 0);
    assert_eq!(lines[0]["result"]["protocolVersion"], "2025-11-25");
}
