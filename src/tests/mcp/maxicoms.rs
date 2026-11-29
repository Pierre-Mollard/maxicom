//! The maxicoms' side of `maxicom mcp` (MAX-149): the reader thread's routing of the replies.

use std::io::Cursor;

use super::*;

/// The calls waiting for `ids`, and their receivers
fn waiting_for(ids: &[u64]) -> (Waiting, Vec<mpsc::Receiver<Result<Json, RpcError>>>) {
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
    assert_eq!(receivers[0].recv().unwrap(), Ok(json!({ "pid": 42 })));
    let refused = receivers[1].recv().unwrap().unwrap_err();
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
