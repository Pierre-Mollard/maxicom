//! The maxicoms' side of `maxicom mcp` (MAX-149): the reader thread's routing of the replies.

use std::io::Cursor;

use super::*;

/// The calls waiting for `ids`, and their receivers
fn waiting_for(ids: &[u64]) -> (Waiting, Vec<mpsc::Receiver<Heard>>) {
    let waiting = Waiting::default();
    let receivers = (ids.iter())
        .map(|&id| {
            let (reply_to, reply) = mpsc::channel();
            waiting.lock().insert(id, reply_to);
            reply
        })
        .collect();
    (waiting, receivers)
}

/// MAX-149: each reply from the maxicom goes to the call waiting for its id, in any order; an
/// error reply is read as the maxicom's error; notifications, replies nobody waits for and
/// lines that aren't JSON are skipped.
#[test]
fn replies_go_to_their_calls() {
    let (waiting, receivers) = waiting_for(&[1, 2]);
    let from_maxicom = "\
        {\"jsonrpc\":\"2.0\",\"method\":\"event\",\"params\":{}}\n\
        not json\n\
        {\"jsonrpc\":\"2.0\",\"id\":9,\"result\":{}}\n\
        {\"jsonrpc\":\"2.0\",\"id\":2,\"error\":{\"code\":111,\"message\":\"refused\"}}\n\
        {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"pid\":42}}\n";
    read_from_maxicom(Cursor::new(from_maxicom), &waiting);
    assert_eq!(
        receivers[0].recv().unwrap(),
        Heard::Reply(Ok(json!({ "pid": 42 })))
    );
    let Heard::Reply(Err(refused)) = receivers[1].recv().unwrap() else {
        panic!("not an error reply");
    };
    assert_eq!((refused.code, refused.message.as_str()), (111, "refused"));
}

/// MAX-149: the connection's end leaves it gone, and every call still waiting `Lost::Gone`
/// (its sender dropped).
#[test]
fn the_end_drops_the_waiting_calls() {
    let (waiting, receivers) = waiting_for(&[3]);
    assert!(!waiting.is_gone());
    read_from_maxicom(Cursor::new(""), &waiting);
    assert!(waiting.is_gone());
    assert!(receivers[0].recv().is_err());
    assert!(waiting.lock().is_empty());
}

/// MAX-296: a `job` notification goes to the call that announced its `run`, which keeps
/// waiting for its reply; one for a call nobody waits for is dropped.
#[test]
fn job_numbers_go_to_their_calls() {
    let (waiting, receivers) = waiting_for(&[4]);
    let from_maxicom = "\
        {\"jsonrpc\":\"2.0\",\"method\":\"job\",\"params\":{\"id\":9,\"job\":1}}\n\
        {\"jsonrpc\":\"2.0\",\"method\":\"job\",\"params\":{\"id\":4,\"job\":7}}\n\
        {\"jsonrpc\":\"2.0\",\"id\":4,\"result\":{\"job\":7}}\n";
    read_from_maxicom(Cursor::new(from_maxicom), &waiting);
    assert_eq!(receivers[0].recv().unwrap(), Heard::Job(7));
    assert_eq!(
        receivers[0].recv().unwrap(),
        Heard::Reply(Ok(json!({ "job": 7 })))
    );
}

/// MAX-296: the agent's cancel tells the call listening; a call starting after it doesn't
/// start; one that stopped listening isn't told.
#[test]
fn cancel_tells_the_call_listening() {
    let cancel = Cancel::default();
    let (heard_by, heard) = mpsc::channel();
    assert!(cancel.listen(heard_by));
    cancel.cancel();
    assert_eq!(heard.recv().unwrap(), Heard::Cancel);
    let (late, _) = mpsc::channel();
    assert!(!cancel.listen(late));

    let quiet = Cancel::default();
    let (heard_by, heard) = mpsc::channel();
    assert!(quiet.listen(heard_by));
    quiet.stop_listening();
    quiet.cancel();
    assert!(heard.try_recv().is_err());
}

/// MAX-325: the name an agent takes goes after its own, never in its place, on one line and
/// cut to `NAME_MAX`; the next one replaces it, an empty one takes it back.
#[test]
fn an_agent_takes_a_name() {
    let maxicoms = Maxicoms::default();
    let name = || maxicoms.client_name(Some("claude-code"));
    maxicoms.rename(" flash\n\x1b tests ");
    assert_eq!(name(), "maxicom mcp (claude-code: flash tests)");
    assert_eq!(
        maxicoms.client_name(None),
        "maxicom mcp (unknown agent: flash tests)"
    );
    maxicoms.rename(&"é".repeat(NAME_MAX + 1));
    let cut = "é".repeat(NAME_MAX);
    assert_eq!(name(), format!("maxicom mcp (claude-code: {cut})"));
    maxicoms.rename(" ");
    assert_eq!(name(), "maxicom mcp (claude-code)");
}
