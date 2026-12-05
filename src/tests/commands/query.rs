//! The queries' values for a known state (MAX-283)
use super::*;
use crate::commands::{Origin, QueryFn};
use crate::{
    app::tests::app,
    configs::settings::ByteSize,
    inputs::{Action, AppAction, HistoryAction},
    notification::ToastLevel,
    overlays::SettingKey,
};

fn lines(app: &mut App, args: &[ArgValue]) -> Vec<String> {
    commands(app, args).unwrap().lines()
}

fn named(name: &str) -> Vec<ArgValue> {
    vec![ArgValue::String(name.to_string())]
}

/// MAX-283 (step 3): bare, `commands` gives every command's name and help, the registry's
/// and the default `[commands]`', sorted.
/// How: the default keymap's named commands.
#[test]
fn commands_lists_every_command() {
    let mut app = app();
    let Value::Map(entries) = commands(&mut app, &[]).unwrap() else {
        panic!("not a map");
    };
    let names: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
    assert!(names.is_sorted(), "{names:?}");
    assert_eq!(
        entries.len(),
        COMMANDS.len() + app.key_resolver.commands.len()
    );
    let lines = lines(&mut app, &[]);
    assert!(lines.contains(&"baud: Set the baud rate".to_string()));
    let reset = "board-reset: Pulse DTR, which resets most boards".to_string();
    assert!(lines.contains(&reset), "{lines:?}");
}

/// MAX-283 (step 3): with a name, `commands` gives that command in detail: type, usage,
/// help, `asks`, `access` (MAX-287), and each argument's kind, whether it's optional, a number's bounds and
/// suggestions, an enum's values; a command of `[commands]` its chain, asking always when one
/// of its commands does, its access the widest of its commands'; an unknown name fails.
/// How: `baud`, `mark` (bare: waits for its letter), `trigger`, `status`, `board-reset`, a
/// named `prefs` running `settings`, `zz`.
#[test]
fn commands_shows_one_command() {
    let mut app = app();
    assert_eq!(
        lines(&mut app, &named("baud")),
        [
            "name: baud",
            "type: action",
            "usage: baud <rate>",
            "help: Set the baud rate",
            "asks: never",
            "access: device",
            "args:",
            "  rate:",
            "    kind: int",
            "    optional: false",
            "    min: 50",
            "    max: 4000000",
            "    suggestions: 9600, 19200, 38400, 57600, 115200, 230400, 460800, 921600",
        ]
    );
    let mark = lines(&mut app, &named("mark"));
    assert!(mark.contains(&"asks: bare".to_string()), "{mark:?}");
    assert!(mark.contains(&"    optional: true".to_string()), "{mark:?}");
    let trigger = lines(&mut app, &named("trigger"));
    assert!(
        trigger.contains(&"    values: on, off, toggle, reset, add, remove".to_string()),
        "{trigger:?}"
    );
    assert!(
        trigger.contains(&"    kind: trigger".to_string()),
        "{trigger:?}"
    );
    let status = lines(&mut app, &named("status"));
    assert!(status.contains(&"type: query".to_string()), "{status:?}");
    assert!(status.contains(&"args: none".to_string()), "{status:?}");
    assert!(status.contains(&"access: read".to_string()), "{status:?}");
    // a popup for the user, a value for the others (step 5): a query that never asks
    let marks = lines(&mut app, &named("marks"));
    assert!(marks.contains(&"type: query".to_string()), "{marks:?}");
    assert!(marks.contains(&"asks: never".to_string()), "{marks:?}");
    assert!(marks.contains(&"access: read".to_string()), "{marks:?}");
    assert_eq!(
        lines(&mut app, &named("board-reset")),
        [
            "name: board-reset",
            "type: named",
            "usage: board-reset",
            "help: Pulse DTR, which resets most boards",
            "run: dtr off; sleep 100; dtr on",
            "asks: never",
            "access: device",
            "args: none",
        ]
    );
    app.key_resolver.commands.push(NamedCommand {
        name: "prefs".to_string(),
        run: "settings".to_string(),
        help: String::new(),
        invocations: crate::commands::parse("settings").unwrap(),
    });
    let prefs = lines(&mut app, &named("prefs"));
    assert!(prefs.contains(&"help: settings".to_string()), "{prefs:?}");
    assert!(prefs.contains(&"asks: always".to_string()), "{prefs:?}");
    assert!(prefs.contains(&"access: control".to_string()), "{prefs:?}");
    assert_eq!(
        commands(&mut app, &named("zz")),
        Err("unknown command 'zz'".to_string())
    );
}

/// MAX-293: headless, `quit` asks nothing of a client, which runs it at once, and a named
/// command of it neither; the other commands that ask still do. With a screen, it asks.
/// How: `quit`, a named `bye` running `quit` and `settings`, with a screen then headless.
#[test]
fn commands_quit_asks_nothing_headless() {
    let mut app = app();
    app.key_resolver.commands.push(NamedCommand {
        name: "bye".to_string(),
        run: "quit".to_string(),
        help: String::new(),
        invocations: crate::commands::parse("quit").unwrap(),
    });
    let asks = |app: &mut App, name: &str| {
        let lines = lines(app, &named(name));
        lines
            .into_iter()
            .find(|line| line.starts_with("asks: "))
            .unwrap()
    };
    for name in ["quit", "bye", "settings"] {
        assert_eq!(asks(&mut app, name), "asks: always", "{name}");
    }
    app.set_headless();
    assert_eq!(asks(&mut app, "quit"), "asks: never");
    assert_eq!(asks(&mut app, "bye"), "asks: never");
    assert_eq!(asks(&mut app, "settings"), "asks: always");
}

/// MAX-283 (step 4): bare, `get` gives every setting by name, a switch as a yes or no, the
/// others as the settings file writes them; with a name, that setting's value alone.
/// How: the default settings, then `mode` and `local-echo` after their toggles.
#[test]
fn get_gives_the_settings() {
    let mut app = app();
    assert_eq!(
        get(&mut app, &[]).unwrap().lines(),
        [
            "mode: terminal",
            "local-echo: false",
            "timestamps: false",
            "encoding: utf8",
            "mouse: true",
            "display-raw: off",
            "plot: off",
            "add-cr: false",
            "add-lf: false",
            "tx-eol: lf",
            "line-wrap: word",
            "indent-wrap: timestamp",
            "prefix-place: border",
            "display-mode: pretty",
            "show-comments: true",
            "size-mode: auto",
            "answer-queries: true",
            "byte-trace: true",
            "backspace: del",
        ]
    );
    let one = |app: &mut App, name: &'static str| get(app, &[ArgValue::Enum(name)]).unwrap();
    assert_eq!(one(&mut app, "size-mode"), Value::text("auto"));
    for key in [SettingKey::Mode, SettingKey::LocalEcho] {
        app.update(Action::App(AppAction::ToggleSetting(key)));
    }
    assert_eq!(one(&mut app, "mode"), Value::text("line"));
    assert_eq!(one(&mut app, "local-echo"), Value::Bool(true));
}

/// MAX-288 (step 1): `event-log` gives the last events as the `event` notification does
/// (`seq`, `time`, `kind`, its fields, a `null` one left out), only the kinds named; with
/// `oldest`, `last`, and `cut` when older ones were left out. `event-log-since` pages forward
/// from a `seq`, `cut` when some after it are gone from the log (1000 kept).
/// How: three events (a `null` field in `open-failed`), the last two, `link-idle` only, since
/// the first; then 1005 more events, from 0.
#[test]
fn event_log_gives_the_events() {
    use crate::event::Event;
    let mut app = app();
    let first = app.events.last();
    app.events.push(Event::LinkIdle { secs: 30 });
    app.events.push(Event::OpenFailed {
        error: "busy".to_string(),
        back: None,
        cause: None,
    });
    app.events.push(Event::LinkIdle { secs: 60 });
    let seqs = |value: &Value| -> Vec<i64> {
        let Value::List(events) = field(value, "events") else {
            panic!("events isn't a list")
        };
        (events.iter())
            .map(|event| match field(event, "seq") {
                Value::Int(seq) => *seq,
                other => panic!("seq {other:?}"),
            })
            .collect()
    };
    let first = first as i64;
    let last_two = event_log(&mut app, &[ArgValue::Int(0), ArgValue::Int(2)]).unwrap();
    assert_eq!(seqs(&last_two), [first + 2, first + 3]);
    assert_eq!(field(&last_two, "cut"), &Value::Bool(true));
    assert_eq!(field(&last_two, "last"), &Value::Int(first + 3));
    let Value::List(events) = field(&last_two, "events") else {
        panic!("events isn't a list")
    };
    let Value::Map(failed) = &events[0] else {
        panic!("not a map")
    };
    let names: Vec<&str> = failed.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["seq", "time", "kind", "error"]);
    assert_eq!(field(&events[0], "kind"), &Value::text("open-failed"));

    let idle = [
        ArgValue::Int(0),
        ArgValue::Int(50),
        ArgValue::Enum("link-idle"),
    ];
    let idle = event_log(&mut app, &idle).unwrap();
    assert_eq!(seqs(&idle), [first + 1, first + 3]);
    assert_eq!(field(&idle, "cut"), &Value::Bool(false));
    let since = event_log_since(&mut app, &[ArgValue::Int(first + 1)]).unwrap();
    assert_eq!(seqs(&since), [first + 2, first + 3]);
    assert_eq!(field(&since, "cut"), &Value::Bool(false));

    for secs in 0..1005 {
        app.events.push(Event::LinkIdle { secs });
    }
    let gone = event_log_since(&mut app, &[ArgValue::Int(0), ArgValue::Int(3)]).unwrap();
    let oldest = match field(&gone, "oldest") {
        Value::Int(oldest) => *oldest,
        other => panic!("oldest {other:?}"),
    };
    assert_eq!(seqs(&gone), [oldest, oldest + 1, oldest + 2]);
    assert_eq!(field(&gone, "cut"), &Value::Bool(true));
}

/// MAX-306 (step 3d): `plots` gives the plots of `plots.toml` in its order and the one shown,
/// `none` when off; with one shown, whether its chart is frozen and each series' newest value,
/// a number with its fraction (`Value::Float`), a JSON number for a client.
/// How: the demo plots, off; `key-value` shown and fed `temp` twice and `hum` once; frozen.
#[test]
fn plots_gives_the_series_last_values() {
    let mut app = app();
    app.set_plots(crate::configs::plots::tests::demo_plots());
    let names = app.plots().names();
    let off = plots(&mut app, &[]).unwrap();
    assert_eq!(
        off,
        Value::Map(vec![
            (
                "plots".to_string(),
                Value::List(names.iter().map(Value::text).collect())
            ),
            ("shown".to_string(), Value::text("none")),
        ])
    );

    app.show_plot(Some("key-value"));
    app.feed_rx(b"temp=20\ntemp=25.5\nhum=3\n");
    let shown = plots(&mut app, &[]).unwrap();
    assert_eq!(
        shown.lines()[1..],
        [
            "shown: key-value",
            "frozen: false",
            "series:",
            "  name: temp",
            "  last: 25.5",
            "  name: hum",
            "  last: 3",
        ]
    );
    let Value::List(series) = field(&shown, "series") else {
        panic!("series isn't a list")
    };
    assert_eq!(
        crate::api::json(field(&series[0], "last")),
        serde_json::json!(25.5)
    );
    let _ = app.toggle_plot_freeze();
    let frozen = plots(&mut app, &[]).unwrap();
    assert_eq!(field(&frozen, "frozen"), &Value::Bool(true));
}

/// MAX-306 (step 3c): `directory` gives the saved links, each with its address, kind, line
/// settings when it has some and state, then the ports with their state: the serial ones
/// tested, a TCP link `unprobed`; a state's holder apart in `detail`. MAX-312: a port's
/// aliases, the virtual ports by what opens them with their pty and program, and the TCP
/// bridges listening, never probed. A
/// `links.toml` that didn't load gives its error in place of the links.
/// How: a saved port and a saved TCP link, two ports (one with a `by-id` alias), socat's
/// pty, a socat bridge, a probe saying one busy; then an error.
#[test]
fn directory_gives_the_links_and_the_ports() {
    use crate::{
        configs::links::SavedLink,
        link::{Address, LinkConfig, Protocol, probe::ProbeState},
        overlays::Directory,
    };
    let app = app();
    let port = Address::Serial("/dev/ttyUSB0".to_string());
    let tcp = Address::Tcp("bench:23".to_string(), Protocol::Raw);
    let config = |address: &Address| LinkConfig {
        address: address.clone(),
        line: app.link_config().line,
    };
    let saved = |name: &str, address: &Address| {
        let config = config(address);
        (
            SavedLink::from_config(name.to_string(), &config, None),
            config,
        )
    };
    let links = vec![saved("board", &port), saved("bridge", &tcp)];
    let ports = vec!["/dev/ttyUSB0".to_string(), "/dev/ttyUSB1".to_string()];
    let mut directory = Directory::new(ports.clone(), &port).with_links(Ok(links), &port);
    // MAX-312: a port's aliases, a virtual port by its link
    let alias = "/dev/serial/by-id/usb-FTDI_FT232R_A50285BI-if00-port0".to_string();
    directory.aliases.insert("/dev/ttyUSB0".into(), vec![alias]);
    directory.virtuals.push(crate::link::local::VirtualPty {
        path: "/dev/pts/8".into(),
        link: Some("/tmp/maxicom-shell-test".into()),
        holder: "socat (184849)".into(),
    });
    directory.bridges.push(crate::link::local::TcpBridge {
        address: "tcp://localhost:4444".into(),
        serves: Some("/dev/ttyUSB1".into()),
        holder: "socat (4242)".into(),
    });
    let probe = |port: &str| match port {
        "/dev/ttyUSB1" => ProbeState::Busy(Some("minicom (1234)".to_string())),
        _ => ProbeState::Free,
    };
    assert_eq!(
        directory_value(&directory, probe).lines(),
        [
            "links:",
            "  name: board",
            "  address: /dev/ttyUSB0",
            "  kind: serial",
            "  baud: 115200",
            "  framing: 8N1",
            "  state: free",
            "  name: bridge",
            "  address: tcp://bench:23",
            "  kind: tcp",
            "  state: unprobed",
            "ports:",
            "  port: /dev/ttyUSB0",
            "  aliases: /dev/serial/by-id/usb-FTDI_FT232R_A50285BI-if00-port0",
            "  state: free",
            "  port: /dev/ttyUSB1",
            "  state: busy",
            "  detail: minicom (1234)",
            "virtual:",
            "  address: /tmp/maxicom-shell-test",
            "  pty: /dev/pts/8",
            "  program: socat (184849)",
            "  state: free",
            "bridges:",
            "  address: tcp://localhost:4444",
            "  serves: /dev/ttyUSB1",
            "  program: socat (4242)",
            "  state: listening",
        ]
    );

    let broken = Directory::new(ports, &port).with_links(Err("bad toml".to_string()), &port);
    let lines = directory_value(&broken, probe).lines();
    assert_eq!(lines[0], "links_error: bad toml");
}

/// MAX-306 (step 3b): `sessions` gives the session backups, oldest first, each with its stem,
/// device, start and end, size, whether it records, and its day, week and month; kept by
/// `search-sessions`' filters. A word that isn't a filter is refused, as is no session folder.
/// How: two sessions without meta (their start from their stem); bare, `device:ttyusb1`,
/// `in:2026-12-01`, `boot`; then an app with no folder.
#[test]
fn sessions_lists_the_backups() {
    let dir = crate::capture::tests::temp_dir("query_sessions");
    let stems = ["20261201_100000000_ttyUSB0", "20261202_100000000_ttyUSB1"];
    for stem in stems {
        let folder = dir.join(stem);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("{stem}.raw")), "boot\n").unwrap();
    }
    let mut app = app();
    app.set_sessions_dir(Some(dir.clone()));
    let words = |words: &[&str]| -> Vec<ArgValue> {
        (words.iter())
            .map(|word| ArgValue::String(word.to_string()))
            .collect()
    };
    let listed = |app: &mut App, filter: &[&str]| -> Vec<Value> {
        match sessions(app, &words(filter)).unwrap() {
            Value::List(listed) => listed,
            other => panic!("not a list: {other:?}"),
        }
    };
    let all = listed(&mut app, &[]);
    let stem = |session: &Value| field(session, "stem").clone();
    assert_eq!(
        all.iter().map(stem).collect::<Vec<_>>(),
        stems.map(Value::text)
    );
    let Value::Map(first) = &all[0] else {
        panic!("not a map")
    };
    let names: Vec<&str> = first.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "stem", "device", "start", "end", "size", "running", "day", "week", "month"
        ]
    );
    assert_eq!(
        [
            field(&all[0], "device"),
            field(&all[0], "size"),
            field(&all[0], "running"),
            field(&all[0], "day"),
            field(&all[0], "week"),
            field(&all[0], "month"),
        ],
        [
            &Value::text("ttyUSB0"),
            &Value::Int(5),
            &Value::Bool(false),
            &Value::text("2026-12-01"),
            &Value::text("2026-W49"),
            &Value::text("2026-12"),
        ]
    );

    let one = listed(&mut app, &["device:ttyusb1"]);
    assert_eq!(
        one.iter().map(stem).collect::<Vec<_>>(),
        [Value::text(stems[1])]
    );
    let day = listed(&mut app, &["in:2026-12-01"]);
    assert_eq!(
        day.iter().map(stem).collect::<Vec<_>>(),
        [Value::text(stems[0])]
    );
    assert_eq!(
        sessions(&mut app, &words(&["boot"])),
        Err("'boot' isn't a filter: device:, since:, until: or in:".to_string())
    );
    let _ = std::fs::remove_dir_all(&dir);

    let mut app = crate::app::tests::app();
    assert_eq!(
        sessions(&mut app, &[]),
        Err("no session folder".to_string())
    );
}

/// MAX-306 (step 3a): `help` gives the keys by where they work, the help's tabs in their
/// order without the commands' one: each key as typed, the prefix's after the prefix, the name
/// of what it runs and its help, a `[commands]` one's too.
/// How: the default keymap: its places, `Ctrl-a h` running the named `board-reset`, `q` in
/// the popups.
#[test]
fn help_gives_the_keys_by_place() {
    let mut app = app();
    let value = help(&mut app, &[]).unwrap();
    let Value::Map(places) = &value else {
        panic!("not a map: {value:?}")
    };
    let names: Vec<&str> = places.iter().map(|(place, _)| place.as_str()).collect();
    assert_eq!(
        names,
        [
            "prefix",
            "direct",
            "copy-mode",
            "search",
            "line-mode",
            "terminal-mode",
            "popups"
        ]
    );
    let row = |place: &str, key: &str| {
        let Value::List(rows) = field(&value, place) else {
            panic!("{place} isn't a list")
        };
        let found = rows
            .iter()
            .find(|row| field(row, "key") == &Value::text(key));
        let row = found.unwrap_or_else(|| panic!("no {key} in {place}: {rows:?}"));
        let text = |name| match field(row, name) {
            Value::Text(text) => text.clone(),
            other => panic!("{name} isn't a text: {other:?}"),
        };
        (text("name"), text("help"))
    };
    let prefix = app.key_resolver.prefix.to_string();
    assert_eq!(
        row("prefix", &format!("{prefix} h")),
        (
            "board-reset".to_string(),
            "Pulse DTR, which resets most boards".to_string()
        )
    );
    assert!(!row("popups", "q").0.is_empty());
}

/// MAX-306 (step 1): `status` gives the link's kind as a word and the line as fields: `baud`
/// a number, `framing` as the `framing` command takes it, `flow` and `encoding` as the
/// settings files write them; a link without line settings has none of them, nor DTR and RTS.
/// How: the default serial link, then RTS/CTS and CP437, then a raw TCP link.
#[test]
fn status_gives_the_line_fields() {
    let mut app = app();
    let fields = |app: &mut App| {
        let status = status(app, &[]).unwrap();
        let Value::Map(entries) = &status else {
            panic!("not a map: {status:?}")
        };
        let names = ["kind", "baud", "framing", "flow", "dtr", "rts", "encoding"];
        (entries.iter())
            .filter(|(name, _)| names.contains(&name.as_str()))
            .cloned()
            .collect::<Vec<_>>()
    };
    let pairs = |pairs: &[(&str, Value)]| {
        (pairs.iter())
            .map(|(name, value)| (name.to_string(), value.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        fields(&mut app),
        pairs(&[
            ("kind", Value::text("serial")),
            ("baud", Value::Int(115200)),
            ("framing", Value::text("8N1")),
            ("flow", Value::text("none")),
            ("dtr", Value::text("unset")),
            ("rts", Value::text("unset")),
            ("encoding", Value::text("utf8")),
        ])
    );

    let mut config = app.link_config().clone();
    config.line.flow_control = crate::link::serial::FlowControl::RtsCts;
    app.link_mut().set_config(config.clone());
    app.update(Action::App(AppAction::SetEncoding(
        crate::configs::settings::TextEncoding::Cp437,
    )));
    let status = status(&mut app, &[]).unwrap();
    assert_eq!(field(&status, "flow"), &Value::text("rtscts"));
    assert_eq!(field(&status, "encoding"), &Value::text("cp437"));

    config.address =
        crate::link::Address::Tcp("127.0.0.1:1".to_string(), crate::link::Protocol::Raw);
    app.link_mut().set_config(config);
    assert_eq!(
        fields(&mut app),
        pairs(&[
            ("kind", Value::text("tcp")),
            ("encoding", Value::text("cp437")),
        ])
    );
}

/// MAX-283 (step 4): every setting has its own name, which `get` parses and finds back.
/// MAX-219: every setting is set by `set`, `mode`, `encoding` or `plot`, `set`'s with the
/// values it lists, a switch's `on` and `off`.
/// How: each `SettingKey` (the match fails to build when one is added and not listed), the
/// line setting it to each of its values parsed.
#[test]
fn every_setting_is_reachable() {
    for key in SettingKey::ALL {
        match key {
            SettingKey::LocalEcho
            | SettingKey::Mode
            | SettingKey::LineWrap
            | SettingKey::IdentWrap
            | SettingKey::PrefixPlace
            | SettingKey::DisplayTimestamp
            | SettingKey::TextEncoding
            | SettingKey::DisplayMode
            | SettingKey::DisplayRaw
            | SettingKey::Mouse
            | SettingKey::DimensionMode
            | SettingKey::AnswerQueries
            | SettingKey::ByteTrace
            | SettingKey::AddCr
            | SettingKey::AddLf
            | SettingKey::TxEol
            | SettingKey::Backspace
            | SettingKey::Plot
            | SettingKey::ShowComments => {}
        }
        assert_eq!(SettingKey::named(key.name()), Some(key));
        let line = format!("get {}", key.name());
        assert!(crate::commands::parse(&line).is_ok(), "{line}");
    }
    let mut names = SettingKey::NAMES.to_vec();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), SettingKey::ALL.len(), "a name twice");
    let app = app();
    for key in SettingKey::ALL {
        let name = key.name();
        let lines = match key {
            SettingKey::Mode => vec!["mode terminal".to_string()],
            SettingKey::TextEncoding => vec!["encoding latin1".to_string()],
            SettingKey::Plot => vec!["plot off".to_string()],
            _ => {
                assert!(crate::commands::build::SET_SETTINGS.contains(&name));
                let switch = app.setting_is_on(key).is_some();
                assert_eq!(switch, key.values() == ["on", "off"], "{name}");
                (key.values().iter())
                    .map(|value| format!("set {name} {value}"))
                    .collect()
            }
        };
        assert!(!lines.is_empty(), "{name}");
        for line in lines {
            assert!(crate::commands::parse(&line).is_ok(), "{line}");
        }
    }
}

/// MAX-283 (step 6): `[from] [count]` picks the last `count` lines after skipping `from`
/// newest, oldest first, and says when older ones are left out.
/// How: ten lines, paged in each way, past both ends.
#[test]
fn page_counts_from_the_newest() {
    let int = ArgValue::Int;
    assert_eq!(page(10, &[]), (0..10, false));
    assert_eq!(page(100, &[]), (50..100, true));
    assert_eq!(page(10, &[int(2), int(3)]), (5..8, true));
    assert_eq!(page(10, &[int(7), int(5)]), (0..3, false));
    assert_eq!(page(10, &[int(20)]), (0..0, false));
    assert_eq!(page(0, &[int(0), int(5)]), (0..0, false));
    assert_eq!(page(10, &[int(i64::MAX)]), (0..0, false));
}

/// MAX-283 (step 6): `notifications` gives how many lines the history holds, whether older
/// ones were left out, and the lines picked, oldest first: time, level, text.
/// How: three toasts, the last two asked; times left out of the comparison.
#[test]
fn notifications_gives_the_history() {
    let mut app = app();
    for (text, level) in [
        ("one", ToastLevel::Info),
        ("two", ToastLevel::Warn),
        ("three", ToastLevel::Error),
    ] {
        app.notifications
            .push(text, level, std::time::Duration::from_secs(1));
    }
    let args = [ArgValue::Int(0), ArgValue::Int(2)];
    let lines = notifications(&mut app, &args).unwrap().lines();
    // UTC to the millisecond
    let time = lines[3].strip_prefix("  time: ").unwrap();
    let (_, fraction) = time.split_once('.').unwrap();
    assert_eq!(fraction.len(), 4, "{time}");
    assert!(time.ends_with('Z'), "{time}");
    let lines: Vec<&str> = (lines.iter().map(String::as_str))
        .filter(|line| !line.starts_with("  time: "))
        .collect();
    assert_eq!(
        lines,
        [
            "total: 3",
            "cut: true",
            "notices:",
            "  level: warn",
            "  text: two",
            "  level: error",
            "  text: three",
        ]
    );
}

/// MAX-283 (step 6): `triggers` gives each trigger by name: text, chain, armed, rearm,
/// silent, mark, hits, and its last fire once it fired.
/// How: the default triggers armed, `login: ` fed.
#[test]
fn triggers_gives_each_trigger() {
    let mut app = app();
    let config = crate::configs::TriggersConfig::default();
    app.set_triggers(config.compile().unwrap());
    let before = triggers(&mut app, &[]).unwrap().lines();
    assert!(
        !before.iter().any(|line| line.contains("last: ")),
        "{before:?}"
    );
    let chain = crate::commands::parse("trigger on").unwrap();
    app.update(Action::App(AppAction::QueueCommands(chain)));
    while let Some((caller, action)) = app.next_command_action(std::time::Instant::now()) {
        app.update_for(&caller, action);
    }
    app.feed_rx(b"login: ");
    let lines = triggers(&mut app, &[]).unwrap().lines();
    let at = lines.iter().position(|line| line == "login:").unwrap();
    let login = &lines[at + 1..at + 9];
    assert_eq!(login[0], "  text: login: ");
    assert!(login[1].starts_with("  run: "), "{login:?}");
    assert_eq!(
        login[2..7],
        [
            "  armed: true",
            "  rearm: true",
            "  silent: false",
            "  mark: none",
            "  hits: 1",
        ]
    );
    assert!(login[7].starts_with("  last: "), "{login:?}");
    assert_eq!(lines[at + 9], "  from: config");

    // MAX-302: an added one, the user's or a client's by its name
    let add = |app: &mut App, origin: &Origin, name: &str| {
        let rule = crate::configs::triggers::TriggerRule {
            text: "x".to_string(),
            run: "notify info x".to_string(),
            rearm: false,
            armed: true,
            silent: false,
            mark: None,
        };
        let name = name.to_string();
        let action = Action::App(AppAction::AddTrigger { name, rule });
        let _ = app.update_from(origin, action);
    };
    add(&mut app, &Origin::CommandLine, "mine");
    let client = Origin::Client {
        conn: 1,
        name: Some("maxicom mcp".to_string()),
    };
    add(&mut app, &client, "theirs");
    let lines = triggers(&mut app, &[]).unwrap().lines();
    let from = |name: &str| {
        let at = lines
            .iter()
            .position(|line| *line == format!("{name}:"))
            .unwrap();
        (lines[at + 1..].iter())
            .take_while(|line| line.starts_with("  "))
            .filter(|line| line.starts_with("  from: ") || line.starts_with("  client: "))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(from("mine"), ["  from: user"]);
    assert_eq!(from("theirs"), ["  from: client", "  client: maxicom mcp"]);
}

/// MAX-283 (step 7): `history` gives line mode's last lines, oldest first, each with its
/// number and its text, in the shape of every stream (MAX-290: the oldest and newest numbers
/// kept, `cut` when older ones are left out); `partial-line` the line still coming in, with the
/// number it gets once ended (MAX-290); `history-size` the lines held and the ones the cap and
/// the clears dropped.
/// How: line mode, three lines and a prompt without its end fed; the last two asked, then
/// all; times left out of the comparison; the prompt, then ended.
#[test]
fn history_gives_the_last_lines() {
    let mut app = app();
    app.update(Action::App(AppAction::ToggleSetting(SettingKey::Mode)));
    assert_eq!(
        get(&mut app, &[ArgValue::Enum("mode")]),
        Ok(Value::text("line"))
    );
    app.feed_rx(b"boot\r\nok\r\nready\r\nlogin: ");
    let shown = |app: &mut App, args: &[ArgValue]| -> Vec<String> {
        let lines = history(app, args).unwrap().lines().into_iter();
        lines.filter(|line| !line.starts_with("  time: ")).collect()
    };
    assert_eq!(
        shown(&mut app, &[ArgValue::Int(0), ArgValue::Int(2)]),
        [
            "oldest: 0",
            "newest: 3",
            "cut: true",
            "entries:",
            "  line: 1",
            "  text: ok",
            "  line: 2",
            "  text: ready",
        ]
    );
    let partial = partial_line(&mut app, &[]).unwrap().lines();
    assert_eq!(
        (&partial[0], &partial[2]),
        (&"line: 3".to_string(), &"text: login: ".to_string())
    );
    assert!(partial[1].starts_with("time: "), "{partial:?}");
    let all = shown(&mut app, &[]);
    assert_eq!(
        all[..5],
        [
            "oldest: 0",
            "newest: 3",
            "cut: false",
            "entries:",
            "  line: 0"
        ]
    );
    let times = history(&mut app, &[]).unwrap().lines();
    assert_eq!(
        times.iter().filter(|l| l.starts_with("  time: ")).count(),
        3
    );
    assert_eq!(
        history_size(&mut app, &[]).unwrap().lines(),
        ["lines: 3", "dropped: 0", "cleared: 0"]
    );
    app.feed_rx(b"\r\n");
    assert_eq!(
        partial_line(&mut app, &[]).unwrap().lines(),
        ["line: 4", "text: "]
    );
}

/// The numbers of the lines a `history` value gives
fn line_numbers(value: &Value) -> Vec<String> {
    let lines = value.lines().into_iter();
    lines
        .filter_map(|line| Some(line.strip_prefix("  line: ")?.to_string()))
        .collect()
}

/// MAX-290: a line keeps its number across the cap's drops and a clear; `history-since` polls
/// from a number: from the oldest kept and `cut` when it is older, none from the newest on.
/// How: a 3-line history in line mode fed 5 lines, polled from 0, 4, 5 and 99; cleared, a line
/// more, polled from 5; `history-size` then.
#[test]
fn history_since_polls_by_line_number() {
    let mut app = app_with(|settings| {
        settings.mode = Mode::Line;
        settings.line_mode.history_size = 3;
    });
    app.feed_rx(b"l0\nl1\nl2\nl3\nl4\n");
    let since = |app: &mut App, line: i64| history_since(app, &[ArgValue::Int(line)]).unwrap();
    let from_start = since(&mut app, 0);
    assert_eq!(line_numbers(&from_start), ["2", "3", "4"]);
    assert_eq!(
        from_start.lines()[..3],
        ["oldest: 2", "newest: 5", "cut: true"]
    );
    let last = since(&mut app, 4);
    assert_eq!(line_numbers(&last), ["4"]);
    assert!(last.lines().contains(&"cut: false".to_string()));
    assert!(line_numbers(&since(&mut app, 5)).is_empty());
    assert!(line_numbers(&since(&mut app, 99)).is_empty());

    app.update(Action::History(HistoryAction::Clear));
    app.feed_rx(b"l5\n");
    let after = since(&mut app, 5);
    assert_eq!(line_numbers(&after), ["5"]);
    assert!(after.lines().iter().any(|line| line == "  text: l5"));
    assert_eq!(
        history_size(&mut app, &[]).unwrap().lines(),
        ["lines: 1", "dropped: 2", "cleared: 3"]
    );
}

/// MAX-283 (step 8): `screen` gives the terminal's rows as lines (control characters shown as
/// pictures in the TUI, kept in the value), `cursor` its row, column and visibility,
/// `term-size` the emulator's size.
/// How: two lines fed in terminal mode, one of them bold.
#[test]
fn screen_cursor_and_size() {
    let mut app = app();
    app.feed_rx(b"hello\r\n\x1b[1mworld\x1b[0m");
    let text = screen(&mut app, &[]).unwrap();
    assert_eq!(text.lines()[..2], ["hello", "world"]);
    let colors = screen(&mut app, &[ArgValue::Enum("colors")]).unwrap();
    let Value::Text(raw) = &colors else {
        panic!("not a text");
    };
    assert!(raw.contains("\x1b[1mworld"), "{raw:?}");
    assert!(colors.lines().iter().any(|line| line.contains("␛[1mworld")));
    assert_eq!(
        cursor(&mut app, &[]).unwrap().lines(),
        ["row: 1", "col: 5", "visible: true"]
    );
    let (rows, cols) = app.terminal_mode.get_vt100_size();
    assert_eq!(
        term_size(&mut app, &[]).unwrap().lines(),
        [format!("rows: {rows}"), format!("cols: {cols}")]
    );
}

/// A field of a map value
fn field<'a>(value: &'a Value, name: &str) -> &'a Value {
    let Value::Map(entries) = value else {
        panic!("not a map: {value:?}")
    };
    match entries.iter().find(|(key, _)| key == name) {
        Some((_, value)) => value,
        None => panic!("no {name} in {value:?}"),
    }
}

/// A `rows` value's `[oldest, newest]`, `cut` and its rows: number, text, wrapped
fn rows_parts(value: &Value) -> ([i64; 2], bool, Vec<(i64, String, bool)>) {
    let int = |value: &Value, name| match field(value, name) {
        Value::Int(n) => *n,
        other => panic!("{name}: {other:?}"),
    };
    let flag = |value: &Value, name| match field(value, name) {
        Value::Bool(flag) => *flag,
        other => panic!("{name}: {other:?}"),
    };
    let Value::List(entries) = field(value, "entries") else {
        panic!("no entries: {value:?}")
    };
    let rows = entries.iter().map(|row| {
        let Value::Text(text) = field(row, "text") else {
            panic!("text: {row:?}")
        };
        (int(row, "row"), text.clone(), flag(row, "wrapped"))
    });
    (
        [int(value, "oldest"), int(value, "newest")],
        flag(value, "cut"),
        rows.collect(),
    )
}

/// MAX-290: `rows` gives the terminal rows that scrolled up, each with its number, its text
/// (with its colors as escapes for `colors`) and whether the terminal wrapped it, in the shape
/// of every stream; the screen's rows aren't there. `rows-since` polls from a number: none
/// from the newest on.
/// How: a line 2 columns wider than the screen, a bold line, then enough lines to scroll them
/// up; `rows`, `rows colors 0 2`, `rows-since` from the second row and from the newest.
#[test]
fn rows_give_the_scrolled_rows() {
    let mut app = app();
    let (height, cols) = app.terminal_mode.get_vt100_size();
    let long = "x".repeat(usize::from(cols) + 2);
    let lines: String = (0..=height).map(|n| format!("\r\nl{n}")).collect();
    app.feed_rx(format!("{long}\r\n\x1b[1mbold\x1b[0m{lines}").as_bytes());

    let ([oldest, newest], cut, scrolled) = rows_parts(&rows(&mut app, &[]).unwrap());
    assert_eq!((oldest, cut), (0, false));
    assert_eq!(newest, scrolled.len() as i64);
    assert_eq!(
        scrolled[..4],
        [
            (0, "x".repeat(usize::from(cols)), true),
            (1, "xx".to_string(), false),
            (2, "bold".to_string(), false),
            (3, "l0".to_string(), false),
        ]
    );
    let last_on_screen = format!("l{height}");
    assert!(scrolled.iter().all(|(_, text, _)| *text != last_on_screen));

    let colors = [ArgValue::Enum("colors"), ArgValue::Int(0), ArgValue::Int(2)];
    let (_, cut, from_two) = rows_parts(&rows_since(&mut app, &[ArgValue::Int(2)]).unwrap());
    assert!(!cut);
    assert_eq!(from_two[0].0, 2);
    let (_, _, last_two) = rows_parts(&rows(&mut app, &colors).unwrap());
    assert_eq!(last_two.len(), 2);
    let bold = rows_since(
        &mut app,
        &[ArgValue::Int(2), ArgValue::Int(1), ArgValue::Enum("colors")],
    );
    let (_, _, bold) = rows_parts(&bold.unwrap());
    assert!(bold[0].1.contains("\x1b[1mbold"), "{bold:?}");
    let past = rows_since(&mut app, &[ArgValue::Int(newest)]).unwrap();
    assert!(rows_parts(&past).2.is_empty());
}

/// MAX-290: a row keeps its number as the scrollback evicts and across a clear; `rows-since`
/// from older than kept starts at the oldest and says `cut`. On the alternate screen nothing
/// scrolls: no rows, the numbers kept.
/// How: a 5-row terminal history fed 40 lines; a clear and a line more; a full-screen program
/// writing 40 lines.
#[test]
fn rows_keep_their_numbers() {
    let mut app = app_with(|settings| settings.terminal_mode.history_size = 5);
    let lines: Vec<String> = (0..40).map(|n| format!("l{n}")).collect();
    app.feed_rx(lines.join("\r\n").as_bytes());
    let ([oldest, newest], cut, kept) =
        rows_parts(&rows_since(&mut app, &[ArgValue::Int(0)]).unwrap());
    assert!(cut);
    assert_eq!(newest - oldest, 5);
    let numbered = (kept.iter()).all(|(row, text, _)| *text == format!("l{row}"));
    assert!(numbered, "{kept:?}");

    app.update(Action::History(HistoryAction::Clear));
    let ([cleared, _], _, none) =
        rows_parts(&rows_since(&mut app, &[ArgValue::Int(newest)]).unwrap());
    assert!(none.is_empty());
    assert!(cleared >= 40, "{cleared}");

    let full_screen: String = (0..40).map(|n| format!("menu {n}\r\n")).collect();
    app.feed_rx(format!("\x1b[?1049h{full_screen}").as_bytes());
    let ([_, during], _, none) = rows_parts(&rows(&mut app, &[]).unwrap());
    assert!(none.is_empty());
    app.feed_rx(b"\x1b[?1049l");
    let ([_, after], _, _) = rows_parts(&rows(&mut app, &[]).unwrap());
    assert_eq!((during, after), (cleared, cleared));
}

/// A `matches` value's `total`, `cut` and its matches: number (line or row), column, text
fn match_parts(value: &Value, number: &str) -> (i64, bool, Vec<(i64, i64, String)>) {
    let (Value::Int(total), Value::Bool(cut), Value::List(found)) = (
        field(value, "total"),
        field(value, "cut"),
        field(value, "matches"),
    ) else {
        panic!("not a matches value: {value:?}")
    };
    let found = found.iter().map(|hit| {
        let (Value::Int(at), Value::Int(col), Value::Text(text)) =
            (field(hit, number), field(hit, "col"), field(hit, "text"))
        else {
            panic!("not a match: {hit:?}")
        };
        (*at, *col, text.clone())
    });
    (*total, *cut, found.collect())
}

/// MAX-306 (step 2b): `matches` finds what the search finds, any case, in the mode shown by
/// default: each match's line (as `history-since` counts) or row (as `rows-since` counts), its
/// column and its line's text, the newest `count`, `total` and `cut`. `matches-bytes` reads
/// hex; a query that isn't is refused, as is an empty text.
/// How: line mode fed three lines, `boot` against the search's own matches, with a count of 2,
/// `matches-bytes 6f6b` and `zz`; then a 5-row terminal scrollback fed 40 lines, `l3` in
/// terminal mode, each row's text being `l` and its number.
#[test]
fn matches_finds_what_the_search_finds() {
    let mut app = app();
    app.update(Action::App(AppAction::ToggleSetting(SettingKey::Mode)));
    app.feed_rx(b"Boot\r\nok\r\nboot BOOT\r\n");
    let text = |text: &str| ArgValue::String(text.to_string());
    let (total, cut, found) = match_parts(&matches(&mut app, &[text("boot")]).unwrap(), "line");
    assert_eq!((total, cut), (3, false));
    assert_eq!(
        found,
        [
            (0, 0, "Boot".to_string()),
            (2, 0, "boot BOOT".to_string()),
            (2, 5, "boot BOOT".to_string()),
        ]
    );
    let mut search = crate::app::search::SearchState {
        query: tui_input::Input::from("boot"),
        ..Default::default()
    };
    let view = crate::app::search::SearchView::from(app.settings());
    search.update_matches_from_entries(app.line_mode.history(), view.display_mode, view.raw_view);
    let searched: Vec<(i64, i64)> = (search.matches.iter())
        .map(|hit| (hit.line_idx as i64, hit.col_idx as i64))
        .collect();
    let given: Vec<(i64, i64)> = found.iter().map(|(at, col, _)| (*at, *col)).collect();
    assert_eq!(searched, given);

    let two = [text("boot"), ArgValue::Enum("line"), ArgValue::Int(2)];
    let (total, cut, found) = match_parts(&matches(&mut app, &two).unwrap(), "line");
    assert_eq!((total, cut, found.len()), (3, true, 2));
    assert_eq!(found[0].0, 2);
    let bytes = matches_bytes(&mut app, &[text("6f6b")]).unwrap();
    assert_eq!(match_parts(&bytes, "line").2, [(1, 0, "ok".to_string())]);
    assert_eq!(
        matches_bytes(&mut app, &[text("zz")]),
        Err("'zz' isn't bytes in hex, like 1b 5b".to_string())
    );
    assert_eq!(
        matches(&mut app, &[text("")]),
        Err("no text to find".to_string())
    );

    let mut app = app_with(|settings| settings.terminal_mode.history_size = 5);
    let lines: Vec<String> = (0..40).map(|n| format!("l{n}")).collect();
    app.feed_rx(lines.join("\r\n").as_bytes());
    let terminal = [text("L3"), ArgValue::Enum("terminal")];
    let (total, _, found) = match_parts(&matches(&mut app, &terminal).unwrap(), "row");
    assert!(total > 0);
    let numbered = (found.iter()).all(|(row, col, text)| *col == 0 && *text == format!("l{row}"));
    assert!(numbered, "{found:?}");
    assert_eq!(found.last().map(|hit| hit.2.as_str()), Some("l39"));
}

/// An app built with `settings` changed
fn app_with(change: impl FnOnce(&mut crate::configs::SettingsConfig)) -> App {
    use crate::{
        configs::{KeyBindingsConfig, KeyResolver, SettingsConfig},
        link::LinkConfig,
    };
    let mut settings = SettingsConfig::default();
    change(&mut settings);
    App::new(
        settings,
        KeyResolver::try_new(&KeyBindingsConfig::default()).unwrap(),
        LinkConfig::default(),
    )
}

/// The parts of a `raw` value: its bytes, `[start, oldest, newest]` and `cut`
fn raw_parts(value: &Value) -> (Vec<u8>, [i64; 3], bool) {
    let Value::Map(entries) = value else {
        panic!("not a map: {value:?}")
    };
    let field = |name: &str| match entries.iter().find(|(key, _)| key == name) {
        Some((_, value)) => value,
        None => panic!("no {name}"),
    };
    let int = |name: &str| match field(name) {
        Value::Int(n) => *n,
        other => panic!("{name}: {other:?}"),
    };
    let (Value::Bytes(bytes), Value::Bool(cut)) = (field("bytes"), field("cut")) else {
        panic!("bytes and cut: {value:?}")
    };
    (
        bytes.clone(),
        [int("start"), int("oldest"), int("newest")],
        *cut,
    )
}

/// MAX-284 (step 2a): `raw [from] [count]` gives the last bytes received, skipping `from`
/// newest, in the shape of every stream (MAX-290): the oldest and newest offsets kept, `cut`
/// when older bytes kept are left out, the first byte's offset and the bytes; `raw-since`
/// gives them from an offset on, `count` at most, none past the end. The TUI shows them as hex
/// and escaped text.
/// How: two reads in terminal mode, then each form.
#[test]
fn raw_gives_the_bytes_received() {
    let mut app = app();
    app.feed_rx(b"boot\r\n");
    app.feed_rx(b"\x1b[1mok\\");
    let all = raw(&mut app, &[]).unwrap();
    assert_eq!(
        raw_parts(&all),
        (b"boot\r\n\x1b[1mok\\".to_vec(), [0, 0, 13], false)
    );
    assert_eq!(
        all.lines(),
        [
            "oldest: 0",
            "newest: 13",
            "cut: false",
            "start: 0",
            "bytes:",
            "  62 6f 6f 74 0d 0a 1b 5b 31 6d 6f 6b 5c           boot\\r\\n\\x1b[1mok\\\\",
        ]
    );
    let middle = raw(&mut app, &[ArgValue::Int(3), ArgValue::Int(4)]).unwrap();
    assert_eq!(raw_parts(&middle), (b"\x1b[1m".to_vec(), [6, 0, 13], true));
    let since = raw_since(&mut app, &[ArgValue::Int(6), ArgValue::Int(2)]).unwrap();
    assert_eq!(raw_parts(&since), (b"\x1b[".to_vec(), [6, 0, 13], false));
    let rest = raw_since(&mut app, &[ArgValue::Int(8)]).unwrap();
    assert_eq!(raw_parts(&rest), (b"1mok\\".to_vec(), [8, 0, 13], false));
    let past = raw_since(&mut app, &[ArgValue::Int(99)]).unwrap();
    assert_eq!(raw_parts(&past), (Vec::new(), [13, 0, 13], false));
    assert!(past.lines().contains(&"bytes: none".to_string()));
}

/// MAX-284 (step 2a): bytes older than the stream keeps are gone: `raw-since` from before
/// them starts at the oldest kept and says `cut` (MAX-290); after a clear-history none are
/// kept, the offsets counting on.
/// How: more than the stream's 64 KiB floor fed, then `raw-since 0`; a clear-history.
#[test]
fn raw_since_older_than_kept() {
    // `rx_bytes` at 0: the stream keeps its 64 KiB floor
    let mut app = app_with(|settings| settings.rx_bytes = ByteSize(0));
    app.feed_rx(&vec![b'a'; 70 * 1024]);
    app.feed_rx(b"end");
    let value = raw_since(&mut app, &[ArgValue::Int(0), ArgValue::Int(10)]).unwrap();
    let (bytes, [start, oldest, newest], cut) = raw_parts(&value);
    assert!(oldest > 0 && cut, "{oldest}");
    assert_eq!((start, newest), (oldest, 70 * 1024 + 3));
    assert_eq!(bytes, vec![b'a'; 10]);
    let last = raw(&mut app, &[ArgValue::Int(0), ArgValue::Int(3)]).unwrap();
    assert_eq!(raw_parts(&last).0, b"end");
    app.update(Action::History(HistoryAction::Clear));
    let cleared = raw_since(&mut app, &[ArgValue::Int(0)]).unwrap();
    assert_eq!(
        raw_parts(&cleared),
        (Vec::new(), [newest, newest, newest], true)
    );
}

/// MAX-284 (step 2a): a mode's getters are refused when the bytes received don't go to that
/// mode, saying why: `rows`, `rows-since`, `screen`, `cursor` with terminal mode disabled or hidden under
/// `active_only`; `history`, `history-since`, `partial-line`, `history-size` the same for line mode. Fed by
/// `always_both`, the hidden mode's getters answer. `raw` and `raw-since` answer in any mode
/// (MAX-290).
/// How: an app for each setting, each getter.
#[test]
fn getters_of_a_mode_not_fed_refused() {
    use crate::configs::{DualBufferMode, settings::DisabledMode};
    let since = [ArgValue::Int(0)];
    let terminal: [(QueryFn, &[ArgValue]); 4] = [
        (rows, &[]),
        (rows_since, &since),
        (screen, &[]),
        (cursor, &[]),
    ];
    let line: [(QueryFn, &[ArgValue]); 4] = [
        (history, &[]),
        (history_since, &since),
        (partial_line, &[]),
        (history_size, &[]),
    ];
    let any: [(QueryFn, &[ArgValue]); 2] = [(raw, &[]), (raw_since, &since)];
    let refusal = |app: &mut App, (query, args): (QueryFn, &[ArgValue])| query(app, args).err();

    let mut no_terminal = app_with(|settings| {
        settings.mode = Mode::Line;
        settings.disabled_mode = DisabledMode::Terminal;
    });
    for query in terminal {
        let error = refusal(&mut no_terminal, query);
        assert_eq!(
            error.as_deref(),
            Some("terminal mode is disabled (disabled_mode)")
        );
    }
    for query in any {
        assert_eq!(refusal(&mut no_terminal, query), None);
    }
    let hidden = "terminal mode isn't fed while it's hidden (dual_mode_buffering = active_only)";
    let mut line_only = app_with(|settings| {
        settings.mode = Mode::Line;
        settings.dual_mode_buffering = DualBufferMode::ActiveOnly;
    });
    for query in terminal {
        assert_eq!(refusal(&mut line_only, query).as_deref(), Some(hidden));
    }
    for query in line {
        assert_eq!(refusal(&mut line_only, query), None);
    }
    let mut terminal_only = app_with(|settings| {
        settings.dual_mode_buffering = DualBufferMode::ActiveOnly;
    });
    let hidden = "line mode isn't fed while it's hidden (dual_mode_buffering = active_only)";
    for query in line {
        assert_eq!(refusal(&mut terminal_only, query).as_deref(), Some(hidden));
    }
    for query in any {
        assert_eq!(refusal(&mut line_only, query), None);
        assert_eq!(refusal(&mut terminal_only, query), None);
    }
    let mut both = app_with(|settings| settings.mode = Mode::Line);
    for query in terminal.into_iter().chain(line) {
        assert_eq!(refusal(&mut both, query), None);
    }
}
