use std::time::Duration;

use crate::commands::ArgValue;

use super::*;

/// The toasts shown, as `[key] text ×count`
fn boxes(app: &App) -> Vec<String> {
    (app.notifications.active_toasts().iter())
        .map(|toast| {
            let key = toast.key.as_deref().unwrap_or("-");
            format!("[{key}] {} ×{}", toast.message, toast.count)
        })
        .collect()
}

/// MAX-286 (step 1): a client is said once it asks something, in the box of its name: a
/// connection that asks nothing, or only says `hello` (MAX-323), shows nothing; the same name coming again while its box shows
/// counts there (×N), even after the first one left, its end then unsaid; another name gets
/// its own box; the unnamed share one.
/// How: a silent connection gone; `py` named, gone, named again on a second connection;
/// `sh` named; an unnamed client reading.
#[test]
fn a_box_per_client_name() {
    let mut app = crate::app::tests::app();
    app.client_connected(1);
    app.client_gone(1);
    assert!(boxes(&app).is_empty());

    app.client_connected(2);
    app.client_named(2, "py", None);
    assert!(boxes(&app).is_empty());
    app.client_ran(2, "status".to_string());
    assert_eq!(boxes(&app), ["[api:py] API client 'py' connected ×1"]);
    app.client_gone(2);
    app.client_connected(3);
    app.client_named(3, "py", None);
    app.client_read(3);
    assert_eq!(boxes(&app), ["[api:py] API client 'py' connected ×2"]);

    app.client_connected(4);
    app.client_named(4, "sh", None);
    app.client_read(4);
    app.client_connected(5);
    app.client_read(5);
    assert_eq!(
        boxes(&app),
        [
            "[api:py] API client 'py' connected ×2",
            "[api:sh] API client 'sh' connected ×1",
            "[api] An API client connected ×1",
        ]
    );
    // one line in the history for the two `py` connects
    let history: Vec<&str> = (app.notifications.history().iter())
        .map(|notice| notice.message.as_str())
        .collect();
    assert_eq!(
        history,
        [
            "API client 'py' connected",
            "API client 'sh' connected",
            "An API client connected",
        ]
    );
}

/// MAX-286 (step 1): a client leaving once its box is gone says so in a new box of its name;
/// after the user dropped every client, their ends aren't said (the drop's note counts them).
/// The app's list follows: name, last command, last read, gone.
/// How: `mcp` named, the toasts dismissed, `mcp` gone; two clients dropped, then gone.
#[test]
fn a_client_leaving_later_says_so() {
    let mut app = crate::app::tests::app();
    app.client_connected(1);
    app.client_named(1, "mcp", None);
    app.client_ran(1, "mark a".to_string());
    app.client_read(1);
    let client = &app.clients[&1];
    assert_eq!(client.name.as_deref(), Some("mcp"));
    assert_eq!(client.last_command.as_ref().unwrap().0, "mark a");
    assert!(client.last_read.is_some());

    app.notifications.dismiss_all();
    app.client_gone(1);
    assert_eq!(boxes(&app), ["[api:mcp] API client 'mcp' disconnected ×1"]);
    assert!(app.clients.is_empty());

    app.notifications.dismiss_all();
    app.client_connected(2);
    app.client_named(2, "a", None);
    app.client_connected(3);
    app.client_named(3, "b", None);
    app.client_read(2);
    app.client_read(3);
    app.notifications.dismiss_all();
    app.clients_dropped();
    app.client_gone(2);
    app.client_gone(3);
    assert!(boxes(&app).is_empty());
    assert!(app.clients.is_empty());
}

/// MAX-323: the calls of one caller, each a connection of its own, say it connected once, none
/// says it left; another caller is said apart; one back after `[api] client_idle` without a call
/// is said again, not while a call of its still runs, however long; dropping it forgets it.
/// How: two calls from `pts/1` with the toasts dismissed, one from `pts/2`; its last call aged;
/// aged again with a call still open; dropped alone, then with every client.
#[test]
fn a_caller_is_said_once() {
    let mut app = crate::app::tests::app();
    app.settings_mut().api.client_idle = Duration::from_secs(600);
    let call = |app: &mut App, conn: u64, caller: &str| {
        app.client_connected(conn);
        app.client_named(conn, "maxicom-cli", Some(caller));
        app.client_ran(conn, "status".to_string());
        let shown = boxes(app);
        app.notifications.dismiss_all();
        shown
    };
    let said = |caller: &str| {
        vec![format!(
            "[api:maxicom-cli ({caller})] API client 'maxicom-cli' ({caller}) connected ×1"
        )]
    };
    let age = |app: &mut App| app.callers.values_mut().for_each(|last| *last = ago(601));
    assert_eq!(call(&mut app, 1, "pts/1"), said("pts/1"));
    app.client_gone(1);
    assert!(boxes(&app).is_empty(), "its end isn't said");
    assert!(call(&mut app, 2, "pts/1").is_empty());
    app.client_gone(2);
    assert_eq!(call(&mut app, 3, "pts/2"), said("pts/2"));
    app.client_gone(3);

    age(&mut app);
    assert_eq!(call(&mut app, 4, "pts/1"), said("pts/1"));
    age(&mut app);
    assert!(call(&mut app, 5, "pts/1").is_empty(), "4 still runs");
    app.client_gone(5);

    assert_eq!(app.client_rows()[0].label(), "'maxicom-cli' (pts/1)");
    let note = app.disconnect_client(4).expect("a note");
    assert_eq!(note.text, "Disconnected API client 'maxicom-cli' (pts/1)");
    assert_eq!(call(&mut app, 6, "pts/1"), said("pts/1"));
    app.clients_dropped();
    app.client_gone(6);
    assert_eq!(call(&mut app, 7, "pts/1"), said("pts/1"));
}

/// MAX-324: a caller's narration and busy state outlive its call, its client staying in the list, the
/// count and the open popup; its next call takes them over, so it can change or end them, and
/// another caller doesn't; ended, its client goes with the call. They end after `[api]
/// client_idle` without a call, by `drop`, by a disconnect from the popup (its call moved on
/// meanwhile) and when every client is dropped. A client without a caller keeps none.
/// How: calls of `maxicom-cli` from `pts/1` and `flash`, each connected, named, run, gone.
#[test]
fn a_caller_narrates_between_its_calls() {
    let mut app = crate::app::tests::app();
    let open = |app: &mut App, conn: u64, caller: Option<&str>| {
        app.client_connected(conn);
        app.client_named(conn, "cli", caller);
    };
    let call = |app: &mut App, conn: u64, caller: Option<&str>, line: &str| {
        open(app, conn, caller);
        app.client_ran(conn, line.to_string());
        run_for(app, conn, line);
        app.client_gone(conn);
    };
    let texts = |app: &App| -> Vec<String> {
        (app.narrations().into_iter())
            .map(|(label, text, _)| format!("{label}: {text}"))
            .collect()
    };
    let pts = Some("pts/1");
    call(&mut app, 1, pts, "narrate erasing");
    assert_eq!(texts(&app), ["cli (pts/1): erasing"]);
    call(&mut app, 2, pts, "status");
    call(&mut app, 3, pts, "narrate flashing; busy on");
    assert_eq!(texts(&app), ["cli (pts/1): flashing"]);
    assert_eq!(app.clients.len(), 1, "one client, not one per call");
    app.clients.get_mut(&3).unwrap().last_command = None;
    assert!(app.client_active(), "busy between its calls");
    call(&mut app, 4, Some("flash"), "narrate off; busy off");
    assert_eq!(texts(&app), ["cli (pts/1): flashing"], "another caller's");
    // a call still running narrates, another of the same caller ends it
    open(&mut app, 5, pts);
    run_for(&mut app, 5, "narrate waiting");
    call(&mut app, 6, pts, "busy off");
    assert!(texts(&app).is_empty());
    app.client_gone(5);
    assert!(app.clients.is_empty());

    app.settings_mut().api.client_idle = Duration::from_secs(600);
    call(&mut app, 7, pts, "narrate erasing");
    assert!(!app.end_idle_clients(Instant::now()));
    app.clients.get_mut(&7).unwrap().last_command = Some((String::new(), ago(601)));
    assert!(app.end_idle_clients(Instant::now()));
    assert!(app.clients.is_empty());

    call(&mut app, 8, pts, "narrate erasing; busy on");
    open(&mut app, 9, pts);
    assert_eq!(app.drop_caller(9).text, "Dropped 'pts/1'");
    assert_eq!(app.drop_caller(9).text, "Nothing to drop");
    app.client_gone(9);
    assert!(app.clients.is_empty());
    assert!(!app.callers.contains_key("api:cli (pts/1)"));

    call(&mut app, 10, pts, "narrate erasing");
    app.open_overlay(Overlay::Clients(crate::overlays::ClientBrowser::new(
        app.client_rows(),
    )));
    call(&mut app, 11, pts, "status");
    let Some(Overlay::Clients(browser)) = app.overlay() else {
        panic!("the clients popup");
    };
    let conn = browser.rows[0].conn;
    assert_eq!(conn, 11);
    assert!(app.disconnect_client(conn).is_some());
    assert!(app.clients.is_empty());

    call(&mut app, 12, pts, "narrate erasing");
    open(&mut app, 13, None);
    assert_eq!(app.clients_dropped(), 1, "the one with no connection");
    assert_eq!(app.clients.keys().collect::<Vec<_>>(), [&13]);
    call(&mut app, 14, None, "narrate erasing");
    assert!(
        texts(&app).is_empty(),
        "no caller: gone with its connection"
    );
}

/// Runs `line` as a job of client `conn`, its commands started as the loop starts them
fn run_for(app: &mut App, conn: u64, line: &str) {
    let invocations = crate::commands::parse_with(line, &app.key_resolver.commands).unwrap();
    let origin = Origin::Client { conn, name: None };
    assert!(app.run_for_client(origin, invocations).0.is_some());
    while let Some((caller, action)) = app.next_command_action(Instant::now()) {
        app.dispatch_from(&caller, action);
    }
}

/// An instant `seconds` ago
fn ago(seconds: u64) -> Instant {
    Instant::now()
        .checked_sub(Duration::from_secs(seconds))
        .unwrap()
}

/// MAX-286 (step 2), MAX-298 (step 1): a client is active while one of its jobs runs (a
/// `wait-for` too), or for a second after it ran a command or read. Each turn of it, and a
/// client come or gone, asks for a frame once.
/// How: a command ran, then aged; a read, then aged; a `sleep` job; a `wait-for` job, each
/// cancelled with the client gone.
#[test]
fn active_while_acting_or_reading() {
    let mut app = crate::app::tests::app();
    app.client_connected(1);
    assert!(!app.client_active());
    assert!(app.client_signals_turned(), "a client come");
    assert!(!app.client_signals_turned());

    app.client_ran(1, "mark a".to_string());
    assert!(app.client_active());
    assert!(app.client_signals_turned());
    assert!(!app.client_signals_turned(), "a frame per turn only");
    app.clients.get_mut(&1).unwrap().last_command = Some(("mark a".to_string(), ago(2)));
    assert!(!app.client_active());
    assert!(app.client_signals_turned());

    app.client_read(1);
    assert!(app.client_active());
    app.clients.get_mut(&1).unwrap().last_read = Some(ago(2));
    assert!(!app.client_active());

    app.client_connected(2);
    run_for(&mut app, 2, "sleep 60000");
    app.clients.get_mut(&2).unwrap().last_command = None;
    assert!(app.client_active());
    app.client_gone(2);
    assert!(!app.client_active());

    app.client_connected(3);
    run_for(&mut app, 3, "wait-for-ms 60000 OK");
    app.clients.get_mut(&3).unwrap().last_command = None;
    assert!(app.client_active());
    app.client_gone(3);
    assert!(!app.client_active());
}

/// MAX-298 (step 2): `busy on` keeps a client active between its calls, past
/// `SHOWN_FOR`, and shows in its row and value; `busy off` ends it, and so does its
/// disconnect; left `[api] client_idle` without a call (its latest command, read or start),
/// maxicom ends it and says so in the client's box; only a client works.
/// How: `busy on` from client 1, its start aged; `busy off`; again then gone; client `py`
/// busy with a recent read, then everything older than 10 minutes; the command line.
#[test]
fn busy_keeps_a_client_active() {
    let mut app = crate::app::tests::app();
    app.client_connected(1);
    run_for(&mut app, 1, "busy on");
    let busy = |app: &App, conn| app.clients[&conn].busy_since.is_some();
    assert!(busy(&app, 1));
    app.clients.get_mut(&1).unwrap().busy_since = Some(ago(5));
    assert!(app.client_active(), "past SHOWN_FOR");
    assert!(app.client_rows()[0].busy);
    run_for(&mut app, 1, "busy off");
    assert!(!busy(&app, 1));
    assert!(!app.client_active());

    run_for(&mut app, 1, "busy on");
    app.client_gone(1);
    assert!(!app.client_active(), "gone with its client");

    app.client_connected(2);
    app.client_named(2, "py", None);
    run_for(&mut app, 2, "busy on");
    app.settings_mut().api.client_idle = Duration::from_secs(600);
    let client = app.clients.get_mut(&2).unwrap();
    client.busy_since = Some(ago(700));
    client.last_read = Some(ago(10));
    assert!(!app.end_idle_clients(Instant::now()), "a read 10 s ago");
    let client = app.clients.get_mut(&2).unwrap();
    client.last_read = Some(ago(601));
    client.last_command = Some(("busy on".to_string(), ago(650)));
    assert!(app.end_idle_clients(Instant::now()));
    assert!(!busy(&app, 2));
    let taken = "API client 'py' made no call for 10m: no longer busy";
    assert!(
        app.notifications.shows("api:py", taken),
        "{:?}",
        boxes(&app)
    );

    let note = app.set_busy(&Origin::CommandLine, true, None);
    assert_eq!(note.level, ToastLevel::Warn, "{}", note.text);
}

/// MAX-298 (step 3): a client's narration, its words on one line (control chars as spaces,
/// 200 chars at most), replaced by its next one, listed by connection with its name or number;
/// in its row and value; ended by `narrate off`, by `busy off`, by its disconnect, and after `[api] client_idle` without a call; only a client narrates.
/// How: client 1 unnamed and `py` narrating; a new text, a long one with a newline; off; again
/// then busy off; again then gone; again then aged; the command line.
#[test]
fn narration_comes_and_goes() {
    let mut app = crate::app::tests::app();
    app.client_connected(1);
    app.client_connected(2);
    app.client_named(2, "py", None);
    run_for(&mut app, 2, "narrate memory test 1/3");
    run_for(&mut app, 1, "narrate \"flashing\"");
    let texts = |app: &App| -> Vec<(String, String)> {
        (app.narrations().into_iter())
            .map(|(label, text, _)| (label, text.to_string()))
            .collect()
    };
    let pair = |label: &str, text: &str| (label.to_string(), text.to_string());
    assert_eq!(
        texts(&app),
        [pair("client 1", "flashing"), pair("py", "memory test 1/3")]
    );
    run_for(&mut app, 2, "narrate 'memory test 2/3'");
    assert_eq!(texts(&app)[1], pair("py", "memory test 2/3"));
    let row = |app: &App| {
        app.client_rows()
            .into_iter()
            .find(|row| row.conn == 2)
            .unwrap()
    };
    assert_eq!(row(&app).narration.as_deref(), Some("memory test 2/3"));

    let long = format!("narrate \"one\\ntwo {}\"", "x".repeat(300));
    run_for(&mut app, 2, &long);
    let text = texts(&app)[1].1.clone();
    assert!(text.starts_with("one two xx"), "{text}");
    assert_eq!(text.chars().count(), crate::commands::build::NARRATION_MAX);

    run_for(&mut app, 2, "narrate off");
    assert_eq!(texts(&app), [pair("client 1", "flashing")]);
    run_for(&mut app, 2, "narrate again; busy off");
    assert_eq!(texts(&app).len(), 1, "gone with the busy off");
    app.client_gone(1);
    assert!(texts(&app).is_empty());

    run_for(&mut app, 2, "narrate waiting");
    app.settings_mut().api.client_idle = Duration::from_secs(600);
    let client = app.clients.get_mut(&2).unwrap();
    client.last_command = Some(("narrate waiting".to_string(), ago(601)));
    assert!(app.end_idle_clients(Instant::now()));
    assert!(texts(&app).is_empty(), "ended after client_idle");

    let note = app.set_narration(&Origin::CommandLine, Some("hi".to_string()));
    assert_eq!(note.level, ToastLevel::Warn, "{}", note.text);
}

/// MAX-298 (step 4): `busy off` with an outcome leaves it in the client's box at its level (a
/// first word of the levels, `info` without), in the history too; without one, nothing; `busy
/// on` takes none. A client's `notify` goes in its box as well. Disconnecting while its box
/// still shows what it said leaves it there, no "disconnected" over it.
/// How: client `py` busy, done with `warn` and words; again with only words; again with
/// nothing; `busy on` with words; its `notify`; then gone.
#[test]
fn busy_off_says_how_it_ended() {
    let mut app = crate::app::tests::app();
    app.client_connected(1);
    app.client_named(1, "py", None);
    let shown = |app: &App| -> Vec<(String, ToastLevel)> {
        (app.notifications.active_toasts().iter())
            .filter(|toast| toast.key.as_deref() == Some("api:py"))
            .map(|toast| (toast.message.clone(), toast.level))
            .collect()
    };
    let last = |app: &App| app.notifications.history().last().unwrap().message.clone();

    run_for(&mut app, 1, "busy on; busy off warn 2/3 panics recovered");
    assert_eq!(
        shown(&app),
        [("2/3 panics recovered".to_string(), ToastLevel::Warn)]
    );
    assert_eq!(last(&app), "2/3 panics recovered");
    run_for(&mut app, 1, "busy on; busy off \"3/3 passed\"");
    assert_eq!(shown(&app), [("3/3 passed".to_string(), ToastLevel::Info)]);
    let before = app.notifications.history().len();
    run_for(&mut app, 1, "busy on; busy off");
    assert_eq!(
        app.notifications.history().len(),
        before,
        "no outcome, no notice"
    );

    let words = [ArgValue::Enum("on"), ArgValue::String("now".to_string())];
    let built = crate::commands::build::busy(&app, &words);
    assert!(built.is_err(), "an outcome only with busy off");

    run_for(&mut app, 1, "notify error \"power-cycle the board\"");
    assert_eq!(
        shown(&app),
        [("power-cycle the board".to_string(), ToastLevel::Error)]
    );
    app.client_gone(1);
    assert_eq!(
        shown(&app),
        [("power-cycle the board".to_string(), ToastLevel::Error)],
        "not covered by its disconnection"
    );
}

/// MAX-286 (step 4a): the tick asks for a frame for an animation only after a frame that drew
/// one, and only once its step moved on: no animation drawn, no frame.
/// How: a fresh app ticked; a frame with an animation at a past step, then at the step now.
#[test]
fn animation_frames_only_while_one_shows() {
    let mut app = crate::app::tests::app();
    assert!(!app.tick());
    app.frame_map_mut().animated = Some(app.animation_step().wrapping_sub(1));
    assert!(app.tick());
    app.frame_map_mut().clear();
    assert!(!app.tick());
}

/// MAX-286 (step 5): the clients popup's rows and the `clients` value list each client by
/// connection: its name, its jobs with what they wait for, its last command, its "Always"
/// answers; disconnecting one from the popup cancels its jobs at once, says so in a note and
/// not with a "disconnected" box, and leaves the others; one gone already gives no note.
/// How: `py` with a `sleep` job and an always for the device, an unnamed client; the value;
/// `py` disconnected, then again.
#[test]
fn rows_value_and_disconnect() {
    use crate::commands::{Access, value::Value};
    let mut app = crate::app::tests::app();
    app.client_connected(1);
    app.client_named(1, "py", None);
    run_for(&mut app, 1, "sleep 60000");
    app.allowed_always.push((1, Access::Device));
    app.client_connected(2);
    let rows = app.client_rows();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].name.as_deref(), Some("py"));
    assert_eq!(rows[0].jobs.len(), 1);
    assert_eq!(rows[0].jobs[0].1, "time");
    assert_eq!(rows[0].always, [Access::Device]);
    assert_eq!((rows[1].name.as_deref(), rows[1].jobs.len()), (None, 0));

    let Ok(Value::List(value)) = crate::commands::query::clients(&mut app, &[]) else {
        panic!("clients is a list");
    };
    let Value::Map(py) = &value[0] else {
        panic!("a client is a map");
    };
    let field = |name: &str| {
        py.iter()
            .find(|(key, _)| key == name)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(field("conn"), Some(Value::Int(1)));
    assert_eq!(field("name"), Some(Value::text("py")));
    assert_eq!(
        field("always"),
        Some(Value::List(vec![Value::text("device")]))
    );
    assert!(matches!(field("jobs"), Some(Value::List(jobs)) if jobs.len() == 1));
    assert!(field("since").is_some() && field("last").is_none());

    app.notifications.dismiss_all();
    let note = app.disconnect_client(1).expect("a note");
    assert_eq!(note.text, "Disconnected API client 'py'");
    assert_eq!(app.jobs().running().count(), 0);
    assert!(boxes(&app).is_empty(), "{:?}", boxes(&app));
    assert_eq!(app.clients.keys().collect::<Vec<_>>(), [&2]);
    assert!(app.disconnect_client(1).is_none());
}
