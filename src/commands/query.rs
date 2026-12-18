//! The queries (MAX-165): commands that read the app's state and change nothing, run at once,
//! their `Value` shown in a popup for the user and later given to a client (MAX-284). A
//! trigger's or a profile's query does nothing: nobody waits for its answer
use super::{
    Access, ArgKind, ArgSpec, ArgValue, Asks, COMMANDS, CommandSpec, Invocation, NamedCommand,
    Target,
    jobs::{Job, Wait},
    value::Value,
};
use crate::{
    api::event_json,
    app::{
        App,
        data_processing::entry_display_text,
        marks::MarkOwner,
        search::{Needle, entry_matches, parse_raw_bytes_for_view, text_matches},
        selection::Selected,
        triggers::TriggerSource,
    },
    capture::{Session, SessionFilter, list_sessions},
    comments::CommentSource,
    configs::{Mode, settings::RawSideView},
    event::Logged,
    link::{
        Address, LinkKind,
        probe::{ProbeState, probe_port},
        serial::{LineLevel, port_names},
    },
    overlays::{Directory, HelpCategory, MarkRow, SettingKey, help::tab_rows},
};

/// `status`: the link (its name, kind and state, its baud, framing and flow, DTR and RTS), the
/// mode, the encoding as the settings file writes it, the bytes received and sent, the
/// recording, the session backup, the file going through, the profiles laid, the popup shown
/// (MAX-288, one can hold the jobs) and the jobs running
pub fn status(app: &mut App, _args: &[ArgValue]) -> Result<Value, String> {
    let kind = app.link_kind();
    let state = match (kind, app.is_link_open()) {
        (LinkKind::Replay, _) => "replay",
        (_, true) => "open",
        (_, false) => "closed",
    };
    let mut entries = vec![
        ("link".to_string(), Value::text(app.link_label())),
        ("kind".to_string(), Value::text(kind.word())),
        ("state".to_string(), Value::text(state)),
    ];
    if let Some(line) = app.line_settings() {
        entries.push(("baud".to_string(), Value::Int(i64::from(line.baud))));
        entries.push(("framing".to_string(), Value::text(line.framing.to_string())));
    }
    if kind.has_line_settings() {
        let flow = app.link_config().line.flow_control;
        entries.push(("flow".to_string(), config_word(flow)));
        let (dtr, rts) = app.line_levels();
        entries.push(("dtr".to_string(), Value::text(level(dtr))));
        entries.push(("rts".to_string(), Value::text(level(rts))));
    }
    let settings = app.settings();
    let recording = app.recording().map_or("none", |stream| stream.as_str());
    let transfer = match app.transfer() {
        Some(transfer) => format!("{} at {}%", transfer.name(), transfer.percent()),
        None => "none".to_string(),
    };
    let profiles = app.profiles().iter().map(Value::text).collect();
    let popup = app.popup_name().unwrap_or("none");
    entries.extend([
        ("mode".to_string(), Value::text(settings.mode.as_str())),
        ("encoding".to_string(), config_word(settings.encoding)),
        ("rx".to_string(), Value::Int(app.stats.rx() as i64)),
        ("tx".to_string(), Value::Int(app.stats.tx() as i64)),
        ("recording".to_string(), Value::text(recording)),
        ("session".to_string(), session(app)),
        ("transfer".to_string(), Value::text(transfer)),
        ("profiles".to_string(), Value::List(profiles)),
        ("popup".to_string(), Value::text(popup)),
        (
            "jobs".to_string(),
            Value::List(app.jobs().running().map(job).collect()),
        ),
    ]);
    Ok(Value::Map(entries))
}

/// A control line's level as maxicom last set it (MAX-283), `unset` for one it didn't touch
/// since the open: the OS's, or the driver's under hardware flow control
fn level(level: LineLevel) -> &'static str {
    match level {
        LineLevel::On => "on",
        LineLevel::Off => "off",
        LineLevel::Keep => "unset",
    }
}

/// The session backup (MAX-283): its stem, its folder holding its files, and whether it
/// records or a replay paused it; `none` without one
fn session(app: &App) -> Value {
    let Some((raw, paused)) = app.session_backup() else {
        return Value::text("none");
    };
    let folder = raw.parent().unwrap_or(raw);
    let stem = folder.file_name().unwrap_or_default().to_string_lossy();
    let state = if paused { "paused" } else { "running" };
    Value::Map(vec![
        ("stem".to_string(), Value::text(stem)),
        (
            "folder".to_string(),
            Value::text(folder.display().to_string()),
        ),
        ("state".to_string(), Value::text(state)),
    ])
}

/// A job running (MAX-283): its number, who started it (and the trigger's or the hook's
/// name), its command due and how many are left, counting that one, and what it waits for
fn job(job: &Job) -> Value {
    let origin = job.origin();
    let mut entries = vec![
        ("id".to_string(), Value::Int(job.id() as i64)),
        ("origin".to_string(), Value::text(origin.kind())),
    ];
    if let Some(name) = origin.name() {
        entries.push(("name".to_string(), Value::text(name)));
    }
    let next = job.commands().front().map_or("none", |next| next.spec.name);
    let wait = wait_word(job.wait());
    entries.extend([
        ("next".to_string(), Value::text(next)),
        ("left".to_string(), Value::Int(job.commands().len() as i64)),
        ("wait".to_string(), Value::text(wait)),
    ]);
    Value::Map(entries)
}

/// What a job waits for, as `status` names it (MAX-283)
pub fn wait_word(wait: Option<Wait>) -> &'static str {
    match wait {
        None => "none",
        Some(Wait::Until(_)) => "time",
        Some(Wait::LinkOpen { .. }) => "link-open",
        Some(Wait::Mash) => "mash",
        Some(Wait::Text { .. }) => "text",
        Some(Wait::Transfer) => "transfer",
        Some(Wait::Asked { .. }) => "user",
        Some(Wait::Search { .. }) => "search",
    }
}

/// `clients` (MAX-286), for a trigger, a profile or a client (the user gets the popup): each
/// API client connected, by its connection's number: its name when its `hello` gave one, its
/// caller (MAX-323), when
/// it connected, its jobs running with what each waits for, its last command and when, what
/// the user let it do always, whether it is busy, what it narrates (MAX-298)
pub fn clients(app: &mut App, _args: &[ArgValue]) -> Result<Value, String> {
    let rows = app.client_rows().into_iter().map(|row| {
        let mut entries = vec![("conn".to_string(), Value::Int(row.conn as i64))];
        if let Some(name) = row.name {
            entries.push(("name".to_string(), Value::Text(name)));
        }
        if let Some(caller) = row.caller {
            entries.push(("caller".to_string(), Value::Text(caller)));
        }
        entries.push(("since".to_string(), time(row.since)));
        let jobs = (row.jobs.into_iter())
            .map(|(id, wait)| {
                Value::Map(vec![
                    ("id".to_string(), Value::Int(id as i64)),
                    ("wait".to_string(), Value::text(wait)),
                ])
            })
            .collect();
        entries.push(("jobs".to_string(), Value::List(jobs)));
        if let Some((line, at)) = row.last {
            entries.push(("last".to_string(), Value::Text(line)));
            entries.push(("last_time".to_string(), time(at)));
        }
        let always = row
            .always
            .into_iter()
            .map(|access| Value::text(access_word(access)));
        entries.push(("always".to_string(), Value::List(always.collect())));
        entries.push(("busy".to_string(), Value::Bool(row.busy)));
        if let Some(text) = row.narration {
            entries.push(("narration".to_string(), Value::Text(text)));
        }
        Value::Map(entries)
    });
    Ok(Value::List(rows.collect()))
}

/// `commands [name]` (MAX-283), the API's description of itself: bare, every command's name
/// and help, the registry's and `[commands]`', sorted; with a name, that command in detail:
/// its type (action, query, or named for one of `[commands]`), usage, help, whether it needs
/// the user (`asks`), what it reaches (`access`, the API level a client needs, MAX-287), and
/// its arguments (kind, optional, bounds, values)
pub fn commands(app: &mut App, args: &[ArgValue]) -> Result<Value, String> {
    let named = &app.key_resolver.commands;
    let name = match args {
        [] => {
            let builtin = COMMANDS.iter().map(|spec| (spec.name, spec.help));
            let named =
                (named.iter()).map(|command| (command.name.as_str(), command.description()));
            let mut list: Vec<_> = builtin.chain(named).collect();
            list.sort_unstable_by_key(|(name, _)| *name);
            let entries = list
                .into_iter()
                .map(|(name, help)| (name.to_string(), Value::text(help)));
            return Ok(Value::Map(entries.collect()));
        }
        [ArgValue::String(name)] => name,
        _ => unreachable!("commands takes a command's name"),
    };
    // what it asks of a client, the one asking (MAX-293)
    let headless = app.is_headless();
    if let Some(spec) = COMMANDS.iter().find(|spec| spec.name == name) {
        return Ok(builtin(spec, headless));
    }
    (named.iter().find(|command| command.name == *name))
        .map(|command| named_command(command, headless))
        .ok_or_else(|| format!("unknown command '{name}'"))
}

/// A command of the registry, in detail, what it asks as a headless maxicom's when `headless`
fn builtin(spec: &CommandSpec, headless: bool) -> Value {
    let kind = match spec.target {
        Target::Action(_) | Target::Build(_) => "action",
        Target::Query(_) | Target::Popup { .. } => "query",
    };
    let asks = match spec.asks_in(headless) {
        Asks::Never => "never",
        Asks::Always => "always",
        Asks::Bare => "bare",
    };
    let access = access_word(spec.access);
    let args = spec
        .args
        .iter()
        .map(|arg| (arg.name.to_string(), argument(arg)));
    Value::Map(vec![
        ("name".to_string(), Value::text(spec.name)),
        ("type".to_string(), Value::text(kind)),
        ("usage".to_string(), Value::text(spec.usage())),
        ("help".to_string(), Value::text(spec.help)),
        ("asks".to_string(), Value::text(asks)),
        ("access".to_string(), Value::text(access)),
        ("args".to_string(), Value::Map(args.collect())),
    ])
}

/// An argument: its kind, whether it can be left out, a number's bounds and suggestions, an
/// enum's values
fn argument(arg: &ArgSpec) -> Value {
    let texts = |values: &[&str]| Value::List(values.iter().copied().map(Value::text).collect());
    let mut entries = vec![
        ("kind".to_string(), Value::text(arg.kind.name())),
        ("optional".to_string(), Value::Bool(arg.optional)),
    ];
    match arg.kind {
        ArgKind::Int {
            min,
            max,
            suggestions,
        } => {
            entries.push(("min".to_string(), Value::Int(min)));
            entries.push(("max".to_string(), Value::Int(max)));
            if !suggestions.is_empty() {
                entries.push(("suggestions".to_string(), texts(suggestions)));
            }
        }
        ArgKind::Enum(values) => entries.push(("values".to_string(), texts(values))),
        _ => {}
    }
    Value::Map(entries)
}

/// An access as the API's levels name it
fn access_word(access: Access) -> &'static str {
    match access {
        Access::Read => "read",
        Access::Control => "control",
        Access::Device => "device",
    }
}

/// A command of `[commands]`: its chain, no arguments, `asks` always when one of its
/// commands needs the user, and the widest access of its commands
fn named_command(command: &NamedCommand, headless: bool) -> Value {
    let asks =
        (command.invocations.iter()).any(|invocation| invocation.asks_user(headless).is_some());
    let access = (command.invocations.iter())
        .map(Invocation::access)
        .max()
        .unwrap_or(Access::Read);
    Value::Map(vec![
        ("name".to_string(), Value::text(&command.name)),
        ("type".to_string(), Value::text("named")),
        ("usage".to_string(), Value::text(&command.name)),
        ("help".to_string(), Value::text(command.description())),
        ("run".to_string(), Value::text(&command.run)),
        (
            "asks".to_string(),
            Value::text(if asks { "always" } else { "never" }),
        ),
        ("access".to_string(), Value::text(access_word(access))),
        ("args".to_string(), Value::Map(Vec::new())),
    ])
}

/// `get [setting]` (MAX-283): a setting's value, or bare every setting's by name. A switch is
/// a yes or no, the others the word the settings file takes, the plot its name or `off`
pub fn get(app: &mut App, args: &[ArgValue]) -> Result<Value, String> {
    match args {
        [] => Ok(Value::Map(
            (SettingKey::ALL.into_iter())
                .map(|key| (key.name().to_string(), setting(app, key)))
                .collect(),
        )),
        [ArgValue::Enum(name)] => {
            let key = SettingKey::named(name).expect("get takes one of SettingKey::NAMES");
            Ok(setting(app, key))
        }
        _ => unreachable!("get takes a setting's name"),
    }
}

/// A setting's value as `get` gives it: on/off, or its word (MAX-284: `setting-changed` too)
pub fn setting(app: &App, key: SettingKey) -> Value {
    if let Some(on) = app.setting_is_on(key) {
        return Value::Bool(on);
    }
    let settings = app.settings();
    let line_mode = &settings.line_mode;
    match key {
        SettingKey::Mode => Value::text(settings.mode.as_str()),
        SettingKey::LineWrap => config_word(line_mode.wrap_mode),
        SettingKey::IdentWrap => config_word(line_mode.wrap_indent),
        SettingKey::PrefixPlace => config_word(line_mode.prefix_place),
        SettingKey::TextEncoding => config_word(settings.encoding),
        SettingKey::DisplayMode => config_word(line_mode.display_mode),
        SettingKey::DisplayRaw => config_word(settings.raw_side.view),
        SettingKey::DimensionMode => config_word(settings.terminal_mode.dimension_mode),
        SettingKey::TxEol => config_word(line_mode.tx_eol),
        SettingKey::Backspace => config_word(settings.terminal_mode.backspace),
        SettingKey::Plot => Value::text(app.plot().map_or("off", |plot| plot.name.as_str())),
        SettingKey::LocalEcho
        | SettingKey::DisplayTimestamp
        | SettingKey::Mouse
        | SettingKey::AnswerQueries
        | SettingKey::ByteTrace
        | SettingKey::AddCr
        | SettingKey::AddLf
        | SettingKey::ShowComments => unreachable!("a switch, read above"),
    }
}

/// A setting's value as the settings file writes it: `word`, `grow_only`
fn config_word(value: impl serde::Serialize) -> Value {
    match toml::Value::try_from(value) {
        Ok(toml::Value::String(word)) => Value::Text(word),
        _ => unreachable!("a setting's enum is written as a word"),
    }
}

/// `help` (MAX-306), for a trigger, a profile or a client (the user gets the popup): the keys
/// by where they work, as the help's tabs list them, `[commands]`' named ones among them: each
/// key as typed (the prefix's after the prefix), the name of what it runs, and its help
pub fn help(app: &mut App, _args: &[ArgValue]) -> Result<Value, String> {
    let prefix = app.key_resolver.prefix.to_string();
    let places = HelpCategory::ALL.into_iter().filter_map(|category| {
        let place = category.place()?;
        let rows = tab_rows(app, category).into_iter().map(|row| {
            let key = match category {
                HelpCategory::Prefix => format!("{prefix} {}", row.key),
                _ => row.key,
            };
            Value::Map(vec![
                ("key".to_string(), Value::Text(key)),
                ("name".to_string(), Value::Text(row.name)),
                ("help".to_string(), Value::Text(row.help)),
            ])
        });
        Some((place.to_string(), Value::List(rows.collect())))
    });
    Ok(Value::Map(places.collect()))
}

/// `sessions [filter]...` (MAX-306), for a trigger, a profile or a client (the user gets the
/// browser): the session backups of the session folder, oldest first, kept by the filters
/// `search-sessions` takes (`device:` `since:` `until:` `in:`); each with its stem, its name
/// when given, its device, when it started and ended, its size, whether it still records, and
/// the day, the week and the month it started in, local as the browser groups them
pub fn sessions(app: &mut App, args: &[ArgValue]) -> Result<Value, String> {
    let words: Vec<&str> = (args.iter())
        .map(|word| match word {
            ArgValue::String(word) => word.as_str(),
            _ => unreachable!("sessions' filters are words"),
        })
        .collect();
    let (filter, taken) = SessionFilter::from_words(&words)?;
    if let Some(word) = words.get(taken) {
        return Err(format!(
            "'{word}' isn't a filter: device:, since:, until: or in:"
        ));
    }
    let dir = app.sessions_dir().ok_or("no session folder")?;
    let listed = list_sessions(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    // the newest first from the folder
    let kept = listed.iter().rev().filter(|session| filter.keeps(session));
    Ok(Value::List(kept.map(session_value).collect()))
}

/// A session as `sessions` gives it
fn session_value(session: &Session) -> Value {
    let mut entries = vec![("stem".to_string(), Value::text(&session.stem))];
    if let Some(name) = session.name() {
        entries.push(("name".to_string(), Value::text(name)));
    }
    entries.push(("device".to_string(), Value::text(session.port_tag())));
    if let Some(started) = session.started {
        entries.push(("start".to_string(), time(started)));
    }
    if let Some(ended) = session.ended {
        entries.push(("end".to_string(), time(ended)));
    }
    entries.extend([
        ("size".to_string(), Value::Int(session.size as i64)),
        ("running".to_string(), Value::Bool(session.running)),
    ]);
    if let Some(started) = session.started {
        let day = crate::clock::local(started).date();
        entries.extend([
            (
                "day".to_string(),
                Value::text(day.strftime("%Y-%m-%d").to_string()),
            ),
            (
                "week".to_string(),
                Value::text(day.strftime("%G-W%V").to_string()),
            ),
            (
                "month".to_string(),
                Value::text(day.strftime("%Y-%m").to_string()),
            ),
        ]);
    }
    Value::Map(entries)
}

/// `directory` (MAX-306), for a trigger, a profile or a client (the user gets the popup): the
/// directory's tabs, the saved links of this machine, the serial ports the system lists, the
/// virtual ports programs made and the TCP bridges listening here (MAX-312), each with its
/// state as the directory's test finds it. Serial ports only are tested,
/// without opening them where the system allows: a TCP test waits for its answer, so a TCP
/// link is `unprobed`
pub fn directory(app: &mut App, _args: &[ArgValue]) -> Result<Value, String> {
    let directory = app.directory(port_names());
    Ok(directory_value(&directory, probe_port))
}

/// The directory's tabs as `directory` gives them, each serial port's state from `probe`:
/// `links` (each with its name, its address, its kind, its baud and framing for a link that
/// has them, and its state) or `links_error` when `links.toml` didn't load, then `ports`
/// (each with its name, its aliases, its USB device and `vid:pid` when known, and its state),
/// then `virtual` (each with what opens it, its pty, the program holding it, and its
/// state), then `bridges` (each with its address, what it serves when known, its program,
/// and `listening`). A state is a
/// word, with its `detail` when it has one (who holds the port, the group to join)
pub fn directory_value(directory: &Directory, probe: impl Fn(&str) -> ProbeState) -> Value {
    let state = |entries: &mut Vec<(String, Value)>, state: Option<ProbeState>| {
        let word = state.as_ref().map_or("unprobed", ProbeState::word);
        entries.push(("state".to_string(), Value::text(word)));
        if let Some(detail) = state.as_ref().and_then(ProbeState::detail) {
            entries.push(("detail".to_string(), Value::text(detail)));
        }
    };
    let mut tabs = Vec::new();
    match &directory.links {
        Ok(links) => {
            let links = links.iter().map(|(link, config)| {
                let kind = config.address.kind();
                let mut entries = vec![
                    ("name".to_string(), Value::text(&link.name)),
                    (
                        "address".to_string(),
                        Value::text(config.address.to_string()),
                    ),
                    ("kind".to_string(), Value::text(kind.word())),
                ];
                if kind.has_line_settings() {
                    let line = &config.line;
                    entries.push(("baud".to_string(), Value::Int(i64::from(line.baud))));
                    entries.push(("framing".to_string(), Value::text(line.framing.to_string())));
                }
                let probed = match &config.address {
                    Address::Serial(port) => Some(probe(port)),
                    _ => None,
                };
                state(&mut entries, probed);
                Value::Map(entries)
            });
            tabs.push(("links".to_string(), Value::List(links.collect())));
        }
        Err(err) => tabs.push(("links_error".to_string(), Value::text(err))),
    }
    let ports = directory.ports.iter().map(|port| {
        let mut entries = vec![("port".to_string(), Value::text(port))];
        // udev's names for it, the stablest first (MAX-312)
        if let Some(aliases) = directory.aliases.get(port) {
            let aliases = aliases.iter().map(Value::text).collect();
            entries.push(("aliases".to_string(), Value::List(aliases)));
        }
        if let Some(details) = directory.details.get(port) {
            if let Some(device) = &details.device {
                entries.push(("device".to_string(), Value::text(device)));
            }
            if let Some(id) = &details.id {
                entries.push(("id".to_string(), Value::text(id)));
            }
        }
        state(&mut entries, Some(probe(port)));
        Value::Map(entries)
    });
    tabs.push(("ports".to_string(), Value::List(ports.collect())));
    // what opens it, its link when it has one, the pty and the program holding it (MAX-312)
    let virtuals = directory.virtuals.iter().map(|pty| {
        let mut entries = vec![("address".to_string(), Value::text(pty.address()))];
        entries.push(("pty".to_string(), Value::text(&pty.path)));
        entries.push(("program".to_string(), Value::text(&pty.holder)));
        state(&mut entries, Some(probe(pty.address())));
        Value::Map(entries)
    });
    tabs.push(("virtual".to_string(), Value::List(virtuals.collect())));
    // listening, as found: never connected to, one could end with it (MAX-312)
    let bridges = directory.bridges.iter().map(|bridge| {
        let mut entries = vec![("address".to_string(), Value::text(&bridge.address))];
        if let Some(serves) = &bridge.serves {
            entries.push(("serves".to_string(), Value::text(serves)));
        }
        entries.push(("program".to_string(), Value::text(&bridge.holder)));
        entries.push(("state".to_string(), Value::text("listening")));
        Value::Map(entries)
    });
    tabs.push(("bridges".to_string(), Value::List(bridges.collect())));
    Value::Map(tabs)
}

/// `plots` (MAX-306): the plots of `plots.toml` by name, in the file's order, the one shown
/// (`none` when off), and for that one whether its chart is frozen and each series with its
/// newest value, a series still without one left with its name alone. The values are the
/// live ones: freezing stops the chart, not the series
pub fn plots(app: &mut App, _args: &[ArgValue]) -> Result<Value, String> {
    let names = app.plots().names().into_iter().map(Value::Text).collect();
    let mut entries = vec![("plots".to_string(), Value::List(names))];
    let Some(plot) = app.plot() else {
        entries.push(("shown".to_string(), Value::text("none")));
        return Ok(Value::Map(entries));
    };
    let series = plot.data().series().iter().map(|series| {
        let mut entries = vec![("name".to_string(), Value::text(&series.name))];
        if let Some(last) = series.last() {
            entries.push(("last".to_string(), Value::Float(last)));
        }
        Value::Map(entries)
    });
    entries.extend([
        ("shown".to_string(), Value::text(&plot.name)),
        ("frozen".to_string(), Value::Bool(plot.is_frozen())),
        ("series".to_string(), Value::List(series.collect())),
    ]);
    Ok(Value::Map(entries))
}

/// How many events `event-log` gives by default, and at most (MAX-288): the log keeps 1000
pub const EVENTS_COUNT: usize = 50;
pub const MAX_EVENTS: i64 = 500;

/// `event-log [from] [count] [kind]...` (MAX-288): the last events kept, `count` (50 by default,
/// 500 at most) after skipping `from` newest, oldest first, only the kinds named when some
/// are: each as the API's `event` notification gives it (`seq`, `time`, `kind`, its fields,
/// a field without a value left out). `cut` when older ones kept were left out
pub fn event_log(app: &mut App, args: &[ArgValue]) -> Result<Value, String> {
    let (numbers, kinds) = event_args(args);
    let (from, count) = back_args(numbers, EVENTS_COUNT);
    let kept: Vec<&Logged> = app
        .events
        .after(0)
        .filter(|logged| kinds.wants(logged))
        .collect();
    let end = kept.len().saturating_sub(from as usize);
    let start = end.saturating_sub(count as usize);
    Ok(events_value(app, &kept[start..end], start > 0))
}

/// `event-log-since <seq> [count] [kind]...` (MAX-288): the events kept after number `seq`, a
/// client's poll, `count` at most (50 by default, 500 at most), only the kinds named when some
/// are. `cut` when some after `seq` are gone already: the log keeps the last 1000. Polls go on
/// from the last one's `seq`, or from `last` when none came
pub fn event_log_since(app: &mut App, args: &[ArgValue]) -> Result<Value, String> {
    let (numbers, kinds) = event_args(args);
    let (since, count) = since_args(numbers, EVENTS_COUNT);
    let page: Vec<&Logged> = (app.events.after(since))
        .filter(|logged| kinds.wants(logged))
        .take(count as usize)
        .collect();
    let gone = since.saturating_add(1) < app.events.oldest();
    Ok(events_value(app, &page, gone))
}

/// The kinds an `event-log` getter names, every kind when none
struct EventKinds<'a>(Vec<&'a str>);

impl EventKinds<'_> {
    fn wants(&self, logged: &Logged) -> bool {
        self.0.is_empty() || self.0.contains(&logged.event.kind())
    }
}

/// An `event-log` getter's numbers, then its kinds
fn event_args(args: &[ArgValue]) -> (&[ArgValue], EventKinds<'_>) {
    let numbers = args
        .iter()
        .take_while(|arg| matches!(arg, ArgValue::Int(_)));
    let numbers = &args[..numbers.count()];
    let kinds = args[numbers.len()..].iter().map(|arg| match arg {
        ArgValue::Enum(kind) => *kind,
        _ => unreachable!("an event's kind is one of KINDS"),
    });
    (numbers, EventKinds(kinds.collect()))
}

/// The page of events in the shape both `event-log` getters answer with: the oldest `seq` kept
/// (past `last` when none is), the `last` one so far, `cut`, the events
fn events_value(app: &App, page: &[&Logged], cut: bool) -> Value {
    let events = page
        .iter()
        .filter_map(|logged| Value::from_json(&event_json(logged)));
    Value::Map(vec![
        ("oldest".to_string(), int(app.events.oldest())),
        ("last".to_string(), int(app.events.last())),
        ("cut".to_string(), Value::Bool(cut)),
        ("events".to_string(), Value::List(events.collect())),
    ])
}

/// `marks` (MAX-283), for a trigger, a profile or a client (the user gets the popup): each
/// view's marks by letter, with their line (a history entry's index in line mode, a world
/// row's in terminal mode), its time when known, its text, and the client that set it, by
/// its name (MAX-286)
pub fn marks(app: &mut App, _args: &[ArgValue]) -> Result<Value, String> {
    let mut view = |mode| Value::Map(app.mark_rows(mode).into_iter().map(mark).collect());
    Ok(Value::Map(vec![
        ("line".to_string(), view(Mode::Line)),
        ("terminal".to_string(), view(Mode::Terminal)),
    ]))
}

fn mark(row: MarkRow) -> (String, Value) {
    let mut entries = vec![("line".to_string(), Value::Int(row.line as i64))];
    if let Some(at) = row.time {
        entries.push(("time".to_string(), time(at)));
    }
    entries.push(("text".to_string(), Value::Text(row.text)));
    if let MarkOwner::Client(name) = row.owner {
        // an unnamed one as the popup calls it
        let name = name.unwrap_or_else(|| "client".to_string());
        entries.push(("client".to_string(), Value::Text(name)));
    }
    (row.letter.to_string(), Value::Map(entries))
}

/// `comment-list` (MAX-297): every comment, in the order of the bytes they are on: its id,
/// the RX offset of its byte, the number of the line mode line holding it when there is one
/// (the partial line's is the number it gets), the number of the terminal row it shows under
/// when terminal mode places it (MAX-304, numbered as `rows`), who put it there, its time,
/// whether it is collapsed, its text
pub fn comment_list(app: &mut App, _args: &[ArgValue]) -> Result<Value, String> {
    let encoding = app.settings().encoding;
    let (line_mode, terminal_mode) = (&app.line_mode, &mut app.terminal_mode);
    let rx = &app.rx_bytes;
    let comments = app.comments.iter().map(|comment| {
        let mut entries = vec![
            ("id".to_string(), int(comment.id)),
            ("offset".to_string(), int(comment.anchor)),
        ];
        if let Some(line) = line_mode.line_of_offset(comment.anchor) {
            entries.push((
                "line".to_string(),
                int(line_mode.first_line() + line as u64),
            ));
        }
        if let Some(row) = terminal_mode.comment_row(rx, encoding, comment) {
            entries.push(("row".to_string(), int(row)));
        }
        let (from, name) = match &comment.source {
            CommentSource::User => ("user", None),
            CommentSource::Trigger(name) => ("trigger", Some(name.as_str())),
            CommentSource::Profile(hook) => ("profile", Some(hook.as_str())),
            CommentSource::Client(name) => ("client", Some(name.as_deref().unwrap_or("client"))),
        };
        entries.push(("from".to_string(), Value::text(from)));
        if let Some(name) = name {
            entries.push(("name".to_string(), Value::text(name)));
        }
        entries.push(("time".to_string(), time(comment.time)));
        entries.push(("collapsed".to_string(), Value::Bool(comment.collapsed)));
        entries.push(("text".to_string(), Value::text(comment.text.as_str())));
        Value::Map(entries)
    });
    Ok(Value::List(comments.collect()))
}

/// `profiles` (MAX-301), for a trigger, a profile or a client (the user gets the popup): each
/// profile of the folder by name, as the popup lists it: its description, whether it's on and
/// laid, why its file doesn't read; then the ones laid with no file
pub fn profiles(app: &mut App, _args: &[ArgValue]) -> Result<Value, String> {
    let laid = app.profiles().to_vec();
    let rows = app.profile_rows().into_iter().map(|row| {
        let mut entries = vec![
            ("description".to_string(), Value::Text(row.description)),
            ("enabled".to_string(), Value::Bool(row.enabled)),
            ("laid".to_string(), Value::Bool(laid.contains(&row.name))),
        ];
        if let Some(error) = row.error {
            entries.push(("error".to_string(), Value::Text(error)));
        }
        (row.name, Value::Map(entries))
    });
    Ok(Value::Map(rows.collect()))
}

/// `triggers` (MAX-283), for a trigger, a profile or a client (the user gets the popup):
/// each trigger by name, its text and chain, whether it is armed, rearms, is silent, the
/// mark it puts, how many times it fired and when it last did, where it comes from (MAX-302)
pub fn triggers(app: &mut App, _args: &[ArgValue]) -> Result<Value, String> {
    let triggers = app.triggers().iter().map(|trigger| {
        let mut entries = vec![
            ("text".to_string(), Value::text(&trigger.text)),
            ("run".to_string(), Value::text(&trigger.run)),
            ("armed".to_string(), Value::Bool(trigger.is_armed())),
            ("rearm".to_string(), Value::Bool(trigger.rearm)),
            ("silent".to_string(), Value::Bool(trigger.silent)),
            (
                "mark".to_string(),
                Value::text(trigger.mark.map_or("none".to_string(), String::from)),
            ),
            ("hits".to_string(), Value::Int(i64::from(trigger.hits))),
        ];
        if let Some(at) = trigger.last_hit {
            entries.push(("last".to_string(), time(at)));
        }
        // where it comes from, a client's by its name as a mark's (MAX-302)
        let from = match &trigger.source {
            TriggerSource::Config => "config",
            TriggerSource::User => "user",
            TriggerSource::Client(_) => "client",
        };
        entries.push(("from".to_string(), Value::text(from)));
        if let TriggerSource::Client(name) = &trigger.source {
            let name = name.as_deref().unwrap_or("client");
            entries.push(("client".to_string(), Value::text(name)));
        }
        (trigger.name.clone(), Value::Map(entries))
    });
    Ok(Value::Map(triggers.collect()))
}

/// A time as the getters give it (MAX-283): UTC, to the millisecond, `2026-11-24T21:20:52.854Z`
fn time(at: jiff::Timestamp) -> Value {
    Value::text(utc(at))
}

/// A time as the API writes it, the getters' and the API's own (MAX-74)
pub fn utc(at: jiff::Timestamp) -> String {
    format!("{at:.3}")
}

/// How many lines a getter gives at most, and by default (MAX-283)
pub const MAX_COUNT: i64 = 500;
pub const DEFAULT_COUNT: usize = 50;

/// The lines `[from] [count]` picks out of `len`, `from` counted back from the newest: the
/// range, oldest first, and whether older ones are left out
fn page(len: usize, args: &[ArgValue]) -> (std::ops::Range<usize>, bool) {
    let size = |n: i64| usize::try_from(n).unwrap_or(usize::MAX);
    let (from, count) = match args {
        [] => (0, DEFAULT_COUNT),
        [ArgValue::Int(from)] => (size(*from), DEFAULT_COUNT),
        [ArgValue::Int(from), ArgValue::Int(count)] => (size(*from), size(*count)),
        _ => unreachable!("[from] [count] are numbers"),
    };
    let end = len.saturating_sub(from);
    let start = end.saturating_sub(count);
    (start..end, start > 0)
}

/// A selection's value (MAX-299), what `select` answers a client: the mode, whether it takes
/// whole lines, its ends as `select` takes them (`line`, `line:col`), and the text a yank
/// copies, its first 500 lines (`cut` when there are more)
pub fn selection_value(mode: Mode, selected: &Selected) -> Value {
    let lines: Vec<&str> = selected.text.split('\n').collect();
    let kept = lines.len().min(MAX_COUNT as usize);
    Value::Map(vec![
        ("mode".to_string(), Value::text(mode.as_str())),
        ("line_wise".to_string(), Value::Bool(selected.line_wise)),
        ("from".to_string(), Value::Text(selected.end(selected.from))),
        ("to".to_string(), Value::Text(selected.end(selected.to))),
        ("cut".to_string(), Value::Bool(kept < lines.len())),
        ("text".to_string(), Value::Text(lines[..kept].join("\n"))),
    ])
}

/// `selection` (MAX-299): copy mode's selection, as `select` answers it (`selection_value`);
/// none (an empty map) out of copy mode, without a selection, or on the raw side panel
pub fn selection(app: &mut App, _args: &[ArgValue]) -> Result<Value, String> {
    let mode = app.settings().mode;
    Ok(app.selected().map_or(Value::Map(Vec::new()), |selected| {
        selection_value(mode, &selected)
    }))
}

/// `notifications [from] [count]` (MAX-283), for a trigger, a profile or a client (the user
/// gets the popup): the notification history's lines, oldest first, the last `count` (50 by
/// default, 500 at most) after skipping `from` newest; how many there are, and `cut` when
/// older ones were left out
pub fn notifications(app: &mut App, args: &[ArgValue]) -> Result<Value, String> {
    let history = app.notifications.history();
    let (range, cut) = page(history.len(), args);
    let notices = history[range].iter().map(|notice| {
        Value::Map(vec![
            ("time".to_string(), time(notice.time)),
            ("level".to_string(), Value::text(notice.level.word())),
            ("text".to_string(), Value::text(&notice.message)),
        ])
    });
    Ok(Value::Map(vec![
        ("total".to_string(), Value::Int(history.len() as i64)),
        ("cut".to_string(), Value::Bool(cut)),
        ("notices".to_string(), Value::List(notices.collect())),
    ]))
}

/// `history [from] [count]` (MAX-283): line mode's history, the last `count` lines (50 by
/// default, 500 at most) after skipping `from` newest, oldest first, in the shape of every
/// stream (`stream_value`, MAX-290): each line with its number (`line`), its time when known
/// and its text. The line still coming in is `partial-line`'s
pub fn history(app: &mut App, args: &[ArgValue]) -> Result<Value, String> {
    fed(app, Mode::Line)?;
    let (from, count) = back_args(args, DEFAULT_COUNT);
    let window = Window::back(app.line_mode.lines_kept(), from, count);
    Ok(history_value(app, window))
}

/// `history-since <line> [count]` (MAX-290): the lines from number `line` on, `count` at most
/// (50 by default, 500 at most), a client's poll: from the oldest kept when `line` is older
/// (`cut`), none when it is past the newest
pub fn history_since(app: &mut App, args: &[ArgValue]) -> Result<Value, String> {
    fed(app, Mode::Line)?;
    let (since, count) = since_args(args, DEFAULT_COUNT);
    let window = Window::since(app.line_mode.lines_kept(), since, count);
    Ok(history_value(app, window))
}

/// The lines of `window`
fn history_value(app: &App, window: Window) -> Value {
    let line_mode = &app.line_mode;
    let first = line_mode.first_line();
    let entries = window.numbers().map(|line| {
        let entry = &line_mode.history()[(line - first) as usize];
        line_value(line, entry.timestamp, &entry.text)
    });
    let entries = ("entries".to_string(), Value::List(entries.collect()));
    stream_value(line_mode.lines_kept(), window.cut, [entries])
}

/// A line as the line mode getters give it: its number, its time when known, its text without
/// its end of line
fn line_value(line: u64, at: Option<jiff::Timestamp>, text: &str) -> Value {
    let mut entries = vec![("line".to_string(), int(line))];
    if let Some(at) = at {
        entries.push(("time".to_string(), time(at)));
    }
    let text = text.trim_end_matches(['\r', '\n']);
    entries.push(("text".to_string(), Value::text(text)));
    Value::Map(entries)
}

/// `partial-line` (MAX-290): the line still coming in, line mode's live part as `screen` is
/// terminal mode's: the number it gets once ended (`newest`), the time it started when known,
/// its text so far (empty when none): a prompt without its end of line is there
pub fn partial_line(app: &mut App, _args: &[ArgValue]) -> Result<Value, String> {
    fed(app, Mode::Line)?;
    let line_mode = &app.line_mode;
    let text = app.settings().encoding.decode(line_mode.partial_rx());
    let line = line_mode.lines_kept().end;
    Ok(line_value(line, line_mode.partial_time(), &text))
}

/// `history-size` (MAX-283): the lines line mode's history holds, the ones its cap dropped
/// since the start, and the ones `clear-history` took away (MAX-290)
pub fn history_size(app: &mut App, _args: &[ArgValue]) -> Result<Value, String> {
    fed(app, Mode::Line)?;
    let line_mode = &app.line_mode;
    Ok(Value::Map(vec![
        (
            "lines".to_string(),
            Value::Int(line_mode.history().len() as i64),
        ),
        (
            "dropped".to_string(),
            Value::Int(line_mode.dropped_lines() as i64),
        ),
        (
            "cleared".to_string(),
            Value::Int(line_mode.cleared_lines() as i64),
        ),
    ]))
}

/// `rows [text|colors] [from] [count]` (MAX-290): the terminal's rows that scrolled into the
/// scrollback, the last `count` (50 by default, 500 at most) after skipping `from` newest, in
/// the shape of every stream (`stream_value`): each with its number (`row`), its text (its
/// colors as escapes with `colors`) and whether the terminal wrapped it into the next row. The
/// screen's rows can still change: `screen` gives them
pub fn rows(app: &mut App, args: &[ArgValue]) -> Result<Value, String> {
    fed(app, Mode::Terminal)?;
    let (styled, args) = match args {
        [ArgValue::Enum(format), rest @ ..] => (*format == "colors", rest),
        _ => (false, args),
    };
    let (from, count) = back_args(args, DEFAULT_COUNT);
    let window = Window::back(app.terminal_mode.rows_kept(), from, count);
    Ok(rows_value(app, window, styled))
}

/// `rows-since <row> [count] [text|colors]` (MAX-290): the scrolled rows from number `row` on,
/// `count` at most (50 by default, 500 at most), a client's poll: from the oldest kept when
/// `row` is older (`cut`), none when it is past the newest. Nothing scrolls while a full-screen
/// program runs on the alternate screen
pub fn rows_since(app: &mut App, args: &[ArgValue]) -> Result<Value, String> {
    fed(app, Mode::Terminal)?;
    let (styled, args) = match args {
        [rest @ .., ArgValue::Enum(format)] => (*format == "colors", rest),
        _ => (false, args),
    };
    let (since, count) = since_args(args, DEFAULT_COUNT);
    let window = Window::since(app.terminal_mode.rows_kept(), since, count);
    Ok(rows_value(app, window, styled))
}

fn rows_value(app: &mut App, window: Window, styled: bool) -> Value {
    let rows = app.terminal_mode.scrolled_rows(window.numbers(), styled);
    let entries = rows.into_iter().map(|row| {
        Value::Map(vec![
            ("row".to_string(), int(row.number)),
            ("text".to_string(), Value::Text(row.text)),
            ("wrapped".to_string(), Value::Bool(row.wrapped)),
        ])
    });
    let entries = ("entries".to_string(), Value::List(entries.collect()));
    stream_value(app.terminal_mode.rows_kept(), window.cut, [entries])
}

/// `matches <text> [line|terminal] [count]` (MAX-306): where a search finds `text`, any case,
/// its matcher's own (`entry_matches`, `text_matches`): in line mode the text the display mode
/// shows, in terminal mode the rows, the scrollback's then the screen's. The mode shown by
/// default, refused when the mode isn't fed. See `matches_value`
pub fn matches(app: &mut App, args: &[ArgValue]) -> Result<Value, String> {
    let [ArgValue::String(text), rest @ ..] = args else {
        unreachable!("matches takes a text");
    };
    if text.is_empty() {
        return Err("no text to find".to_string());
    }
    matches_value(app, &Needle::Text(text.clone()), rest)
}

/// `matches-bytes <hex> [line|terminal] [count]` (MAX-306): `matches` for bytes, written as the
/// search's hex (`1b 5b`, `1b5b`, `0x1b`), found in the bytes each line came with
pub fn matches_bytes(app: &mut App, args: &[ArgValue]) -> Result<Value, String> {
    let [ArgValue::String(hex), rest @ ..] = args else {
        unreachable!("matches-bytes takes hex bytes");
    };
    let bytes = parse_raw_bytes_for_view(hex, RawSideView::Hex)
        .ok_or_else(|| format!("'{hex}' isn't bytes in hex, like 1b 5b"))?;
    matches_value(app, &Needle::Bytes(bytes), rest)
}

/// The matches of `needle` in `[line|terminal]`, the newest `[count]` (50 by default, 500 at
/// most), oldest first: how many there are (`total`), `cut` when older ones were left out,
/// and each with its line's number (`line`, as `history-since` counts) or its row's (`row`,
/// as `rows-since` counts), its column in chars from 0, and the text it was found in
fn matches_value(app: &mut App, needle: &Needle, args: &[ArgValue]) -> Result<Value, String> {
    let (mode, args) = match args {
        [ArgValue::Enum("line"), rest @ ..] => (Mode::Line, rest),
        [ArgValue::Enum(_), rest @ ..] => (Mode::Terminal, rest),
        _ => (app.settings().mode, args),
    };
    let count = match args {
        [] => DEFAULT_COUNT,
        [ArgValue::Int(count)] => usize::try_from(*count).unwrap_or(usize::MAX),
        _ => unreachable!("[count] is a number"),
    };
    fed(app, mode)?;
    let found: Vec<(u64, usize, String)> = match mode {
        Mode::Line => {
            let display_mode = app.settings().line_mode.display_mode;
            let first = app.line_mode.first_line();
            let history = app.line_mode.history().iter().enumerate();
            (history.flat_map(|(idx, entry)| {
                let found = entry_matches(entry, idx, needle, display_mode);
                // the text only for a line found in
                let text = (found.first())
                    .map(|_| {
                        let text = entry_display_text(entry, display_mode);
                        text.trim_end_matches(['\r', '\n']).to_string()
                    })
                    .unwrap_or_default();
                (found.into_iter()).map(move |hit| (first + idx as u64, hit.col_idx, text.clone()))
            }))
            .collect()
        }
        Mode::Terminal => {
            let first = app.terminal_mode.first_row();
            let lines = app.terminal_mode.all_text_lines();
            (lines.iter().enumerate())
                .flat_map(|(idx, text)| {
                    (text_matches(text, idx, needle).into_iter())
                        .map(move |hit| (first + idx as u64, hit.col_idx, text.clone()))
                })
                .collect()
        }
    };
    let number = match mode {
        Mode::Line => "line",
        Mode::Terminal => "row",
    };
    let kept = &found[found.len().saturating_sub(count)..];
    let entries = kept.iter().map(|(at, col, text)| {
        Value::Map(vec![
            (number.to_string(), int(*at)),
            ("col".to_string(), Value::Int(*col as i64)),
            ("text".to_string(), Value::text(text)),
        ])
    });
    Ok(Value::Map(vec![
        ("total".to_string(), Value::Int(found.len() as i64)),
        ("cut".to_string(), Value::Bool(kept.len() < found.len())),
        ("matches".to_string(), Value::List(entries.collect())),
    ]))
}

/// `screen [text|colors]` (MAX-283): the terminal's live screen, its rows on lines, plain or
/// with its colors and styles as escape sequences; the view scrolled back doesn't change it
pub fn screen(app: &mut App, args: &[ArgValue]) -> Result<Value, String> {
    fed(app, Mode::Terminal)?;
    let styled = match args {
        [] | [ArgValue::Enum("text")] => false,
        [ArgValue::Enum("colors")] => true,
        _ => unreachable!("screen takes text or colors"),
    };
    Ok(Value::Text(app.terminal_mode.live_screen(styled)))
}

/// `cursor` (MAX-283): the terminal cursor's row and column on the live screen, from 0, and
/// whether the remote shows it
pub fn cursor(app: &mut App, _args: &[ArgValue]) -> Result<Value, String> {
    fed(app, Mode::Terminal)?;
    let (row, col, visible) = app.terminal_mode.cursor();
    Ok(Value::Map(vec![
        ("row".to_string(), Value::Int(i64::from(row))),
        ("col".to_string(), Value::Int(i64::from(col))),
        ("visible".to_string(), Value::Bool(visible)),
    ]))
}

/// The bytes `raw` gives by default, and at most (MAX-284)
pub const RAW_COUNT: usize = 4096;
pub const MAX_RAW: i64 = 64 * 1024;

/// `raw [from] [count]` (MAX-284): the last bytes received in any mode (MAX-290), `count`
/// (4096 by default, 64 KiB at most) after skipping `from` newest, in the shape of every
/// stream (`stream_value`): their first byte's offset (`start`) and the bytes
pub fn raw(app: &mut App, args: &[ArgValue]) -> Result<Value, String> {
    let (from, count) = back_args(args, RAW_COUNT);
    let window = Window::back(bytes_kept(app), from, count);
    Ok(raw_value(app, window))
}

/// `raw-since <offset> [count]` (MAX-284): the bytes received from `offset` on, a client's
/// poll: from the oldest kept when `offset` is older (`cut`), none when it is past the end
pub fn raw_since(app: &mut App, args: &[ArgValue]) -> Result<Value, String> {
    let (since, count) = since_args(args, RAW_COUNT);
    let window = Window::since(bytes_kept(app), since, count);
    Ok(raw_value(app, window))
}

/// `raw-time <offset>` (MAX-300): when the byte at `offset` came in, the time of the read it
/// came with; refused for a byte not kept or not come yet
pub fn raw_time(app: &mut App, args: &[ArgValue]) -> Result<Value, String> {
    let [ArgValue::Int(offset)] = args else {
        unreachable!("raw-time takes an offset");
    };
    let offset = number(*offset);
    match app.rx_bytes.time_of(offset) {
        Some(at) => Ok(time(at)),
        None => {
            let kept = bytes_kept(app);
            match kept.is_empty() {
                true => Err(format!("byte {offset} isn't there: none is")),
                false => Err(format!(
                    "byte {offset} isn't there: {} to {}",
                    kept.start,
                    kept.end - 1
                )),
            }
        }
    }
}

/// The offsets of the bytes received still kept
fn bytes_kept(app: &App) -> std::ops::Range<u64> {
    app.rx_bytes.start()..app.rx_bytes.end()
}

fn raw_value(app: &App, window: Window) -> Value {
    let bytes = app.rx_bytes.bytes(window.numbers());
    let items = [
        ("start".to_string(), int(window.start)),
        ("bytes".to_string(), Value::Bytes(bytes)),
    ];
    stream_value(bytes_kept(app), window.cut, items)
}

/// What a stream getter gives (MAX-290): the numbers `start..end` (lines, rows or byte offsets)
/// out of the ones kept, and whether some before `start` are left out (`cut`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Window {
    start: u64,
    end: u64,
    cut: bool,
}

impl Window {
    /// `count` at most after skipping `from` newest of `kept`: `cut` when older ones are kept
    fn back(kept: std::ops::Range<u64>, from: u64, count: u64) -> Self {
        let end = kept.end.saturating_sub(from).max(kept.start);
        let start = end.saturating_sub(count).max(kept.start);
        Self {
            start,
            end,
            cut: start > kept.start,
        }
    }

    /// `count` at most from `since` on: from the oldest of `kept` when `since` is older, `cut`
    /// then (they're gone), none when it is past the newest
    fn since(kept: std::ops::Range<u64>, since: u64, count: u64) -> Self {
        let start = since.clamp(kept.start, kept.end);
        Self {
            start,
            end: start.saturating_add(count).min(kept.end),
            cut: since < kept.start,
        }
    }

    fn numbers(self) -> std::ops::Range<u64> {
        self.start..self.end
    }
}

/// The shape every stream getter answers with, `raw`, `history` and `rows` alike (MAX-290):
/// the `oldest` number kept and the `newest`, the one the next will get (a poll goes on from
/// it), `cut` (see `Window`), then `items`, what was asked for
fn stream_value(
    kept: std::ops::Range<u64>,
    cut: bool,
    items: impl IntoIterator<Item = (String, Value)>,
) -> Value {
    let mut entries = vec![
        ("oldest".to_string(), int(kept.start)),
        ("newest".to_string(), int(kept.end)),
        ("cut".to_string(), Value::Bool(cut)),
    ];
    entries.extend(items);
    Value::Map(entries)
}

/// `[from] [count]`, `count` by default
fn back_args(args: &[ArgValue], count: usize) -> (u64, u64) {
    match args {
        [] => (0, count as u64),
        [ArgValue::Int(from)] => (number(*from), count as u64),
        [ArgValue::Int(from), ArgValue::Int(count)] => (number(*from), number(*count)),
        _ => unreachable!("[from] [count] are numbers"),
    }
}

/// `<since> [count]`, `count` by default
fn since_args(args: &[ArgValue], count: usize) -> (u64, u64) {
    match args {
        [ArgValue::Int(since)] => (number(*since), count as u64),
        [ArgValue::Int(since), ArgValue::Int(count)] => (number(*since), number(*count)),
        _ => unreachable!("<since> [count] are numbers"),
    }
}

/// An argument checked as positive by its spec, as a number or a count
fn number(n: i64) -> u64 {
    u64::try_from(n).unwrap_or(0)
}

/// A number as a value
fn int(n: u64) -> Value {
    Value::Int(i64::try_from(n).unwrap_or(i64::MAX))
}

/// A getter of a mode's state needs that mode fed (MAX-284): a mode the received bytes don't
/// go to holds what it had when they stopped, so it is refused, saying why
pub fn fed(app: &App, mode: Mode) -> Result<(), String> {
    let (line, terminal) = app.fed_modes();
    let (fed, name) = match mode {
        Mode::Line => (line, "line mode"),
        Mode::Terminal => (terminal, "terminal mode"),
    };
    if fed {
        Ok(())
    } else if !app.settings().mode_enabled(mode) {
        Err(format!("{name} is disabled (disabled_mode)"))
    } else {
        Err(format!(
            "{name} isn't fed while it's hidden (dual_mode_buffering = active_only)"
        ))
    }
}

/// `term-size` (MAX-283): the terminal emulator's rows and columns, the size the remote is
/// told
pub fn term_size(app: &mut App, _args: &[ArgValue]) -> Result<Value, String> {
    let (rows, cols) = app.terminal_mode.get_vt100_size();
    Ok(Value::Map(vec![
        ("rows".to_string(), Value::Int(i64::from(rows))),
        ("cols".to_string(), Value::Int(i64::from(cols))),
    ]))
}

#[cfg(test)]
#[path = "../tests/commands/query.rs"]
mod tests;
