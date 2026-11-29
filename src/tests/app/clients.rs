use std::time::Duration;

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
/// connection that asks nothing shows nothing; the same name coming again while its box shows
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
    app.client_named(2, "py");
    app.client_ran(2, "status".to_string());
    assert_eq!(boxes(&app), ["[client:py] API client 'py' connected ×1"]);
    app.client_gone(2);
    app.client_connected(3);
    app.client_named(3, "py");
    assert_eq!(boxes(&app), ["[client:py] API client 'py' connected ×2"]);

    app.client_connected(4);
    app.client_named(4, "sh");
    app.client_connected(5);
    app.client_read(5);
    assert_eq!(
        boxes(&app),
        [
            "[client:py] API client 'py' connected ×2",
            "[client:sh] API client 'sh' connected ×1",
            "[client] An API client connected ×1",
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
    app.client_named(1, "mcp");
    app.client_ran(1, "mark a".to_string());
    app.client_read(1);
    let client = &app.clients[&1];
    assert_eq!(client.name.as_deref(), Some("mcp"));
    assert_eq!(client.last_command.as_ref().unwrap().0, "mark a");
    assert!(client.last_read.is_some());

    app.notifications.dismiss_all();
    app.client_gone(1);
    assert_eq!(
        boxes(&app),
        ["[client:mcp] API client 'mcp' disconnected ×1"]
    );
    assert!(app.clients.is_empty());

    app.notifications.dismiss_all();
    app.client_connected(2);
    app.client_named(2, "a");
    app.client_connected(3);
    app.client_named(3, "b");
    app.notifications.dismiss_all();
    app.clients_dropped();
    app.client_gone(2);
    app.client_gone(3);
    assert!(boxes(&app).is_empty());
    assert!(app.clients.is_empty());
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

/// MAX-286 (step 2): a client acts while one of its jobs runs, or for a second after it ran
/// a command; it reads for a second after a read, or while a `wait-for` of its waits (which
/// isn't acting). Each turn of the two, and a client come or gone, asks for a frame once.
/// How: a command ran, then aged; a read, then aged; a `sleep` job; a `wait-for` job, each
/// cancelled with the client gone.
#[test]
fn acting_and_reading() {
    let mut app = crate::app::tests::app();
    app.client_connected(1);
    assert_eq!((app.client_busy(), app.client_reading()), (false, false));
    assert!(app.client_signals_turned(), "a client come");
    assert!(!app.client_signals_turned());

    app.client_ran(1, "mark a".to_string());
    assert_eq!((app.client_busy(), app.client_reading()), (true, false));
    assert!(app.client_signals_turned());
    assert!(!app.client_signals_turned(), "a frame per turn only");
    app.clients.get_mut(&1).unwrap().last_command = Some(("mark a".to_string(), ago(2)));
    assert!(!app.client_busy());
    assert!(app.client_signals_turned());

    app.client_read(1);
    assert_eq!((app.client_busy(), app.client_reading()), (false, true));
    app.clients.get_mut(&1).unwrap().last_read = Some(ago(2));
    assert!(!app.client_reading());

    app.client_connected(2);
    run_for(&mut app, 2, "sleep 60000");
    app.clients.get_mut(&2).unwrap().last_command = None;
    assert_eq!((app.client_busy(), app.client_reading()), (true, false));
    app.client_gone(2);
    assert!(!app.client_busy());

    app.client_connected(3);
    run_for(&mut app, 3, "wait-for-ms 60000 OK");
    assert_eq!((app.client_busy(), app.client_reading()), (false, true));
    app.client_gone(3);
    assert!(!app.client_reading());
}
