//! The client side of the API: the instance rule (MAX-285, moved from `maxicom cli`).

use super::*;

fn found(pid: u32, name: Option<&str>, address: &str) -> Found<()> {
    let link = match name {
        Some(name) => format!("{name} ({address})"),
        None => address.to_string(),
    };
    let hello = json!({ "pid": pid, "link": link, "name": name, "address": address });
    Found {
        pid,
        hello,
        location: format!("/run/maxicom/maxicom-{pid}.sock"),
        connection: (),
    }
}

fn picked(id: Option<&str>, found: Vec<Found<()>>) -> Result<u32, String> {
    pick(id, found, "--instance").map(|found| found.pid)
}

/// MAX-285: `--instance` names a maxicom by its pid, its saved link's name or its address;
/// without it the only one running is picked. None running, none matching or several give
/// why, with the ones to pick from.
#[test]
fn instance_picked() {
    let two = || {
        vec![
            found(101, Some("board"), "/dev/ttyUSB0"),
            found(202, None, "tcp://127.0.0.1:4000"),
        ]
    };
    assert_eq!(picked(Some("101"), two()), Ok(101));
    assert_eq!(picked(Some("board"), two()), Ok(101));
    assert_eq!(picked(Some("/dev/ttyUSB0"), two()), Ok(101));
    assert_eq!(picked(Some("tcp://127.0.0.1:4000"), two()), Ok(202));
    assert_eq!(picked(None, vec![found(303, None, "COM3")]), Ok(303));

    assert_eq!(
        picked(None, Vec::new()),
        Err("no maxicom is running, or its [api] isn't enabled".to_string())
    );
    assert_eq!(
        picked(Some("board"), Vec::new()),
        Err("no maxicom is running, so none is 'board', or its [api] isn't enabled".to_string())
    );
    assert_eq!(
        picked(Some("other"), two()),
        Err(
            "no maxicom running is 'other': pick one by its pid, its link's name or its \
             address:\n      101  board (/dev/ttyUSB0)\n      202  tcp://127.0.0.1:4000"
                .to_string()
        )
    );
    assert_eq!(
        picked(None, two()),
        Err(
            "several maxicoms match: pick one with --instance, by its pid, its link's name or \
             its address:\n      101  board (/dev/ttyUSB0)\n      202  tcp://127.0.0.1:4000"
                .to_string()
        )
    );
    // two maxicoms on the same saved link can't be, but the same address twice can (a replay)
    let same = vec![found(1, None, "file://a"), found(2, None, "file://a")];
    assert!(
        picked(Some("file://a"), same)
            .unwrap_err()
            .starts_with("several")
    );
}
