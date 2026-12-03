//! `search-sessions` (MAX-221): the search on its thread, its answer, its job's end.

use std::fs;
use std::time::{Duration, Instant};

use super::*;
use crate::app::tests::app;
use crate::capture::tests::temp_dir;
use crate::commands::Origin;
use crate::inputs::{Action, AppAction};
use crate::overlays::Overlay;

const OLD: &str = "20261201_100000000_ttyUSB0";
const NEW: &str = "20261202_100000000_ttyUSB1";

/// A session folder with two sessions holding `error`, one line each
fn sessions(name: &str) -> PathBuf {
    let dir = temp_dir(name);
    for (stem, raw) in [(OLD, "boot\nERROR old\n"), (NEW, "error new\n")] {
        let folder = dir.join(stem);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(format!("{stem}.raw")), raw).unwrap();
    }
    dir
}

/// The commands due run, then the loop turned until the searches are done, 2 s at most
fn run_until_searched(app: &mut App) {
    let drain = |app: &mut App| {
        while let Some((caller, action)) = app.next_command_action(Instant::now()) {
            app.update_for(&caller, action);
        }
    };
    drain(app);
    let until = Instant::now() + Duration::from_secs(2);
    while !app.session_searches.is_empty() && Instant::now() < until {
        app.tick();
        std::thread::sleep(Duration::from_millis(2));
    }
    drain(app);
}

fn field<'a>(value: &'a Value, name: &str) -> &'a Value {
    let Value::Map(entries) = value else {
        panic!("not a map: {value:?}");
    };
    let found = entries.iter().find(|(key, _)| key == name);
    &found.unwrap_or_else(|| panic!("no {name} in {value:?}")).1
}

/// MAX-221: a client's search waits on its thread and gives its hits as its job's answer: the
/// window asked, the total, `cut` when hits are left, the sessions read, each hit's session,
/// device, place and line (no time without a `.times`, no name without one).
/// How: a client's `search-sessions-page backward 0 1 error` on two sessions.
#[test]
fn a_clients_search_answers_its_hits() {
    let dir = sessions("app_search_client");
    let mut app = app();
    app.sessions_dir = Some(dir.clone());
    let client = Origin::Client {
        conn: 1,
        name: None,
    };
    let chain = crate::commands::parse("search-sessions-page backward 0 1 error").unwrap();
    let job = app.run_for_client(client, chain).0.unwrap();
    run_until_searched(&mut app);

    let runs = app.finished_runs();
    assert_eq!(runs.len(), 1, "{runs:?}");
    let (ended, outcome) = &runs[0];
    assert_eq!(*ended, job);
    assert!(outcome.failure.is_none(), "{outcome:?}");
    assert_eq!(outcome.notes, ["Searching the sessions for 'error'"]);
    let answer = &outcome.answers[0];
    assert_eq!(answer.query, "search-sessions-page");
    assert_eq!(answer.command, "search-sessions-page backward 0 1 error");
    let value = &answer.value;
    assert_eq!(field(value, "direction"), &Value::text("backward"));
    assert_eq!(field(value, "total"), &Value::Int(2));
    assert_eq!(field(value, "cut"), &Value::Bool(true));
    assert_eq!(field(value, "sessions"), &Value::Int(2));
    let hit = Value::Map(vec![
        ("session".to_string(), Value::text(NEW)),
        ("device".to_string(), Value::text("ttyUSB1")),
        ("offset".to_string(), Value::Int(0)),
        ("end".to_string(), Value::Int(9)),
        ("line".to_string(), Value::text("error new")),
    ]);
    assert_eq!(field(value, "hits"), &Value::List(vec![hit]));
    let _ = fs::remove_dir_all(&dir);
}

/// The commands `line` queued as the user's, from the command line
fn queue(app: &mut App, line: &str) {
    let invocations = crate::commands::parse(line).unwrap();
    app.update(Action::App(AppAction::QueueCommands(invocations)));
}

/// The toasts' messages, the oldest first
fn toasts(app: &App) -> Vec<String> {
    let toasts = app.notifications.active_toasts();
    toasts.iter().map(|toast| toast.message.clone()).collect()
}

/// MAX-221: the user's search holds none of their commands: the rest of the chain runs while
/// it reads; when it ends its result replaces its "Searching" note, and its answer opens in
/// the query popup.
/// How: `search-sessions error; notify info next` from the command line.
#[test]
fn the_users_search_holds_nothing_and_opens_its_answer() {
    let dir = sessions("app_search_user");
    let mut app = app();
    app.sessions_dir = Some(dir.clone());
    queue(&mut app, "search-sessions error; notify info next");
    while let Some((caller, action)) = app.next_command_action(Instant::now()) {
        app.update_for(&caller, action);
    }
    assert_eq!(app.jobs.running().count(), 0);
    assert!(
        toasts(&app).contains(&"next".to_string()),
        "{:?}",
        toasts(&app)
    );
    run_until_searched(&mut app);
    let found = "search-sessions: 2 hits for 'error' in 2 sessions".to_string();
    let shown = toasts(&app);
    assert!(shown.contains(&found), "{shown:?}");
    assert!(
        !shown.iter().any(|toast| toast.starts_with("Searching")),
        "{shown:?}"
    );
    let Some(Overlay::Query(view)) = &app.overlay else {
        panic!("no query popup: {:?}", app.overlay.is_some());
    };
    assert_eq!(view.query, "search-sessions");
    assert!(
        view.lines.contains(&"total: 2".to_string()),
        "{:?}",
        view.lines
    );
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-221: a popup open when the user's search ends keeps its place (the answer would take
/// their keys): the result is only said.
/// How: a query popup opened while `search-sessions-back new` runs.
#[test]
fn an_open_popup_gets_the_result_as_a_note() {
    let dir = sessions("app_search_popup");
    let mut app = app();
    app.sessions_dir = Some(dir.clone());
    queue(&mut app, "search-sessions-back new");
    while let Some((caller, action)) = app.next_command_action(Instant::now()) {
        app.update_for(&caller, action);
    }
    queue(&mut app, "status");
    run_until_searched(&mut app);
    let Some(Overlay::Query(view)) = &app.overlay else {
        panic!("no query popup: {:?}", app.overlay.is_some());
    };
    assert_eq!(view.query, "status");
    let found = "search-sessions-back: 1 hit for 'new' in 2 sessions".to_string();
    assert!(toasts(&app).contains(&found), "{:?}", toasts(&app));
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-221: a new search of the user replaces one of theirs still running, and their
/// `cancel` stops it, saying so; a client's search stays.
/// How: two user searches, a client's, then the user's `cancel`, the threads' stop flags read.
#[test]
fn the_users_new_search_and_cancel_stop_theirs() {
    let dir = sessions("app_search_replace");
    let mut app = app();
    app.sessions_dir = Some(dir.clone());
    let run = |app: &mut App| {
        while let Some((caller, action)) = app.next_command_action(Instant::now()) {
            app.update_for(&caller, action);
        }
    };
    queue(&mut app, "search-sessions error");
    run(&mut app);
    let first = Arc::clone(&app.session_searches[0].stop);
    queue(&mut app, "search-sessions boot");
    run(&mut app);
    assert!(first.load(Ordering::Relaxed));
    let client = Origin::Client {
        conn: 1,
        name: None,
    };
    let chain = crate::commands::parse("search-sessions error").unwrap();
    app.run_for_client(client, chain);
    run(&mut app);
    assert_eq!(app.session_searches.len(), 2);
    let second = Arc::clone(&app.session_searches[0].stop);
    let report = app.cancel(&Origin::CommandLine);
    let notes: Vec<_> = report.notes.iter().map(|note| note.text.as_str()).collect();
    assert_eq!(notes, ["Stopped the session search"]);
    assert!(second.load(Ordering::Relaxed));
    assert_eq!(app.session_searches.len(), 1);
    assert!(!app.session_searches[0].users);
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-221: a `cancel` takes the search's job away, and the search is stopped and dropped at
/// the loop's next turn, its thread told to stop.
/// How: a client's search started, the client's `cancel` before the loop polls it.
#[test]
fn cancel_stops_the_search() {
    let dir = sessions("app_search_cancel");
    let mut app = app();
    app.sessions_dir = Some(dir.clone());
    let client = Origin::Client {
        conn: 1,
        name: None,
    };
    let chain = crate::commands::parse("search-sessions error").unwrap();
    app.run_for_client(client.clone(), chain);
    while let Some((caller, action)) = app.next_command_action(Instant::now()) {
        app.update_for(&caller, action);
    }
    assert_eq!(app.session_searches.len(), 1);
    let stop = Arc::clone(&app.session_searches[0].stop);
    let _ = app.cancel(&client);
    app.next_command_action(Instant::now());
    assert!(app.session_searches.is_empty());
    assert!(stop.load(Ordering::Relaxed));
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-221: a search's filters read only the sessions they keep, and its answer says them; a
/// filter that isn't one, or filters with no text after, refuse the command.
/// How: a client's `search-sessions device:ttyUSB1 in:2026-12 error`, then two refused ones.
#[test]
fn a_filtered_search_says_its_filters() {
    let dir = sessions("app_search_filter");
    let mut app = app();
    app.sessions_dir = Some(dir.clone());
    let client = Origin::Client {
        conn: 1,
        name: None,
    };
    let line = "search-sessions device:ttyUSB1 in:2026-12 error";
    let chain = crate::commands::parse(line).unwrap();
    app.run_for_client(client.clone(), chain);
    run_until_searched(&mut app);
    let runs = app.finished_runs();
    let value = &runs[0].1.answers[0].value;
    assert_eq!(field(value, "text"), &Value::text("error"));
    assert_eq!(field(value, "device"), &Value::text("ttyUSB1"));
    assert_eq!(field(value, "since"), &Value::text("2026-12-01"));
    assert_eq!(field(value, "until"), &Value::text("2026-12-31"));
    assert_eq!(field(value, "total"), &Value::Int(1));
    assert_eq!(field(value, "sessions"), &Value::Int(1));

    for (line, refused) in [
        (
            "search-sessions since:2026-13 error",
            "search-sessions: since: '2026-13' isn't a day (2026-11-19), a week (2026-W47) or \
             a month (2026-11)",
        ),
        (
            "search-sessions device:ttyUSB0",
            "search-sessions: nothing to search for",
        ),
    ] {
        let chain = crate::commands::parse(line).unwrap();
        app.run_for_client(client.clone(), chain);
        run_until_searched(&mut app);
        let runs = app.finished_runs();
        let failure = runs[0].1.failure.as_ref().expect("refused");
        assert_eq!(failure.message, refused);
    }
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-221: `replay-at` loads its session alone in place of the link, from its start to the
/// end of the line at the offset, nothing after: that line last, above a separator saying the
/// rest wasn't loaded. An unknown session, or an offset past its end, refuses it.
/// How: `replay-at` on a session of three lines at an offset inside the second, from the
/// command line, the load run to its end; then two refused.
#[test]
fn replay_at_loads_up_to_the_hit() {
    let dir = temp_dir("app_replay_at");
    let folder = dir.join(OLD);
    fs::create_dir_all(&folder).unwrap();
    let raw = "one\r\nhit two\r\nthree\r\n";
    fs::write(folder.join(format!("{OLD}.raw")), raw).unwrap();
    let mut app = app();
    app.sessions_dir = Some(dir.clone());
    let run = |app: &mut App, line: &str| {
        queue(app, line);
        while let Some((caller, action)) = app.next_command_action(Instant::now()) {
            app.dispatch_from(&caller, action);
        }
        while app.load_group_slice(Instant::now()) {}
    };
    run(&mut app, &format!("replay-at {OLD} 7"));
    assert_eq!(app.link_kind(), crate::link::LinkKind::Replay);
    let lines: Vec<_> = (app.line_mode.history().iter())
        .map(|entry| entry.text.trim_end().to_string())
        .collect();
    assert_eq!(lines[..2], ["one", "hit two"], "{lines:?}");
    assert!(
        lines[2].starts_with("── search hit above, the rest not loaded: ttyUSB0, "),
        "{lines:?}"
    );
    assert_eq!(lines.len(), 3, "{lines:?}");
    let terminal = app.terminal_mode.all_text_lines();
    assert!(terminal.iter().any(|row| row == "hit two"), "{terminal:?}");
    assert!(!terminal.iter().any(|row| row == "three"), "{terminal:?}");

    run(&mut app, "replay-at nope 0");
    assert_eq!(toasts(&app).last().unwrap(), "replay-at: no session nope");
    run(&mut app, &format!("replay-at {OLD} 99"));
    assert_eq!(
        toasts(&app).last().unwrap(),
        "replay-at: the session has 21 bytes"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-221: a hit replay's last line, the hit's, flashes once loaded, as a mark jump's line
/// does, in the flash's own color; not with `[ui.marks] flash` off.
/// How: `replay-at` inside the second of three lines, the load run to its end, the flash
/// read in terminal mode, where a replay shows; then the same with the flash off.
#[test]
fn replay_at_flashes_the_hit() {
    use crate::app::types::FlashOrigin;
    let dir = temp_dir("app_replay_at_flash");
    let folder = dir.join(OLD);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join(format!("{OLD}.raw")),
        "one\r\nhit two\r\nthree\r\n",
    )
    .unwrap();
    for flash in [true, false] {
        let mut app = app();
        app.sessions_dir = Some(dir.clone());
        app.settings.ui.marks.flash = flash;
        queue(&mut app, &format!("replay-at {OLD} 7"));
        while let Some((caller, action)) = app.next_command_action(Instant::now()) {
            app.dispatch_from(&caller, action);
        }
        while app.load_group_slice(Instant::now()) {}

        let flashed = app.line_flash(crate::configs::Mode::Terminal);
        if !flash {
            assert_eq!(flashed, None);
            continue;
        }
        let rows = app.terminal_mode.all_text_lines();
        let hit = rows.iter().position(|row| row == "hit two").unwrap();
        assert_eq!(flashed, Some((hit, FlashOrigin::Hit)), "{rows:?}");
    }
    let _ = fs::remove_dir_all(&dir);
}
