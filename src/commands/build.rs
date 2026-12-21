/// The actions of the commands with arguments (MAX-12), built from the arguments their spec
/// checked, or refused with the reason when the link can't do them
use std::{
    fs::File,
    io,
    ops::Range,
    path::{Path, PathBuf},
    time::{Duration, Instant, UNIX_EPOCH},
};

use jiff::Timestamp;

use crate::{
    app::{App, mash::Mash, session_search::SearchRequest, triggers::Trigger, wait_for::TextWatch},
    capture::{Direction, SessionFilter, Stream},
    clock,
    commands::{
        ArgKind, ArgValue, query,
        value::{self, Value},
    },
    comments::{self, Fold, FoldTarget},
    configs::{Mode, TextEncoding, links::SavedLink, triggers::TriggerRule},
    inputs::{Action, AppAction, MarkAction, PendingMark, SearchModeAction, SelectEnd},
    link::{
        Address, LinkConfig, LinkKind,
        replay::ReplayControl,
        serial::{FlowControl, Framing, LineControl, LineSettings},
    },
    notification::ToastLevel,
    overlays::SettingKey,
    paths::expand_home,
    transfer::{FileTransfer, modem::Protocol},
};

/// `send` and `send-hex`: their bytes, to the link
pub fn send(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Bytes(bytes)] = args else {
        unreachable!("send takes its bytes");
    };
    if bytes.is_empty() {
        return Err("nothing to send".to_string());
    }
    if !app.link_kind().writes() {
        return Err("a replay has no link to send to".to_string());
    }
    link_open(app)?;
    if app.link_busy() {
        return Err(TRANSFER_RUNNING.to_string());
    }
    Ok(Action::TransmitRaw(bytes.clone()))
}

/// `send-line <text>` (MAX-219): the text with line mode's line ending (`tx-eol`), as Enter
/// sends it, in any mode; an empty text sends the line ending alone
pub fn send_line(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Bytes(text)] = args else {
        unreachable!("send-line takes its text");
    };
    let mut bytes = text.clone();
    bytes.extend_from_slice(app.settings().line_mode.tx_eol.as_bytes());
    send(app, &[ArgValue::Bytes(bytes)])
}

/// What `record-start` records (MAX-219), as the recording dialog names them
pub const RECORD_STREAMS: &[&str] = &["full", "text"];

/// `record-start <full|text> [path]` (MAX-219): the recording dialog's start, without it:
/// `path` taken as the dialog takes it (`.log` added for text), the dialog's name when left
/// out. Refused while one runs, one recording at a time
pub fn record_start(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let (stream, path) = match args {
        [ArgValue::Enum(stream)] => (*stream, None),
        [ArgValue::Enum(stream), ArgValue::Path(path)] => (*stream, Some(path.clone())),
        _ => unreachable!("record-start takes a stream and a path"),
    };
    if let Some(running) = app.recording() {
        let running = running.as_str();
        return Err(format!(
            "recording {running} already (record-stop stops it)"
        ));
    }
    let stream = match stream {
        "text" => Stream::Text,
        _ => Stream::Full,
    };
    let capture = &app.settings().capture;
    let path = path.unwrap_or_else(|| capture.path_for(&capture.name));
    Ok(Action::App(AppAction::StartRecording { path, stream }))
}

/// `record-stop` (MAX-219): stops the recording, nothing when none runs
pub fn record_stop(app: &App, _: &[ArgValue]) -> Result<Action, String> {
    Ok(match app.recording() {
        Some(_) => Action::App(AppAction::ToggleRecording),
        None => Action::Ignore,
    })
}

/// `resize <rows> <cols>` (MAX-219): the terminal's size, as the resize dialog sets it
pub fn resize(_: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Int(rows), ArgValue::Int(cols)] = args else {
        unreachable!("resize takes rows and columns");
    };
    let (rows, cols) = (*rows as u16, *cols as u16);
    Ok(Action::App(AppAction::ResizeTerminal { rows, cols }))
}

/// `scroll-to <line>` (MAX-219): the view centered on a line by its number, as a mark jump
/// goes to its line (the copy cursor moved in copy mode)
pub fn scroll_to(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Int(line)] = args else {
        unreachable!("scroll-to takes a line number");
    };
    let index = line_index(app, *line as u64)?;
    Ok(Action::App(AppAction::ScrollTo(index)))
}

/// `select <from> <to>` (MAX-219): copy mode's selection from a position to a position, each
/// `line` (the whole line) or `line:col`, lines numbered as `scroll-to`'s, columns from 0
pub fn select(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::String(from), ArgValue::String(to)] = args else {
        unreachable!("select takes two positions");
    };
    let position = |text: &str| -> Result<SelectEnd, String> {
        let bad = || format!("'{text}' is not line or line:col");
        let (line, col) = match text.split_once(':') {
            Some((line, col)) => (line, Some(col.parse::<usize>().map_err(|_| bad())?)),
            None => (text, None),
        };
        let line = line.parse::<u64>().map_err(|_| bad())?;
        Ok((line_index(app, line)?, col))
    };
    let (from, to) = (position(from)?, position(to)?);
    Ok(Action::App(AppAction::Select(from, to)))
}

/// `select-clear` (MAX-219): out of copy mode, its selection gone; nothing out of it
pub fn select_clear(_: &App, _: &[ArgValue]) -> Result<Action, String> {
    Ok(Action::App(AppAction::SelectClear))
}

/// Line `line`'s index in the mode shown, by its number: `history-since`'s in line mode,
/// `rows-since`'s in terminal mode, where the live screen's rows follow the scrollback's (its
/// top row is `newest`). Refused for a number not there, and on the alternate screen
fn line_index(app: &App, line: u64) -> Result<usize, String> {
    let terminal = &app.terminal_mode;
    let lines = match app.settings().mode {
        Mode::Line => app.line_mode.lines_kept(),
        Mode::Terminal if terminal.vt100_screen().alternate_screen() => {
            return Err("the alternate screen has no scrollback".to_string());
        }
        Mode::Terminal => {
            let kept = terminal.rows_kept();
            kept.start..kept.end + terminal.get_vt100_size().0 as u64
        }
    };
    match lines.is_empty() {
        _ if lines.contains(&line) => Ok((line - lines.start) as usize),
        true => Err(format!("line {line} isn't there: none is")),
        false => {
            let (first, last) = (lines.start, lines.end - 1);
            Err(format!("line {line} isn't there: {first} to {last}"))
        }
    }
}

/// `send-file <path> [line-delay-ms]`: starts sending the file, paced; the chain goes on at
/// once, without waiting for its end
pub fn send_file(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let (path, delay_ms) = match args {
        [ArgValue::Path(path)] => (path, 0),
        [ArgValue::Path(path), ArgValue::Int(ms)] => (path, *ms as u64),
        _ => unreachable!("send-file takes a path and a delay"),
    };
    can_send_file(app)?;
    let (file, name, size) = open_file(path)?;
    let transfer = FileTransfer::raw(
        Box::new(io::empty()),
        name,
        size,
        app.link_config().line.bytes_per_sec(),
        Duration::from_millis(delay_ms),
        Instant::now(),
    )
    .read_ahead(file);
    Ok(Action::App(AppAction::StartTransfer(Box::new(transfer))))
}

/// The protocols `upload` takes, as typed
pub const UPLOAD_PROTOCOLS: &[&str] = &["xmodem", "xmodem-1k", "ymodem"];

/// `upload <protocol> <path>` (MAX-162): sends the file with a protocol the receiver drives
/// (`loady`, `loadx`, `rx`, `rb`), started before or after; the chain goes on at once
pub fn upload(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Enum(protocol), ArgValue::Path(path)] = args else {
        unreachable!("upload takes a protocol and a path");
    };
    let protocol = match *protocol {
        "xmodem" => Protocol::Xmodem,
        "xmodem-1k" => Protocol::Xmodem1k,
        _ => Protocol::Ymodem,
    };
    can_send_file(app)?;
    // its bytes would break the packets
    if app.mash().is_some() {
        return Err("a mash runs (cancel stops it)".to_string());
    }
    let (file, name, size) = open_file(path)?;
    let mtime = (file
        .metadata()
        .and_then(|metadata| metadata.modified())
        .ok())
    .and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    let mut transfer = FileTransfer::modem(
        Box::new(io::empty()),
        protocol,
        name,
        size,
        app.link_config().line.bytes_per_sec(),
        Instant::now(),
    )
    .read_ahead(file);
    if let Some(mtime) = mtime {
        transfer = transfer.with_mtime(mtime.as_secs());
    }
    Ok(Action::App(AppAction::StartTransfer(Box::new(transfer))))
}

/// The protocols `download` takes, as typed: a receiver takes XMODEM-1K's packets too
pub const DOWNLOAD_PROTOCOLS: &[&str] = &["xmodem", "ymodem"];

/// `download <protocol> [path]` (MAX-162): receives what the device sends with a protocol
/// (`sb`, `sx`), into `[transfers] dir`, or the folder given. XMODEM sends no name: its file
/// is the path given when it isn't a folder, else `xmodem_name`
pub fn download(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let (protocol, path) = match args {
        [ArgValue::Enum(protocol)] => (*protocol, None),
        [ArgValue::Enum(protocol), ArgValue::Path(path)] => (*protocol, Some(path)),
        _ => unreachable!("download takes a protocol and a path"),
    };
    let protocol = match protocol {
        "xmodem" => Protocol::Xmodem,
        _ => Protocol::Ymodem,
    };
    can_send_file(app)?;
    // its bytes would break the packets
    if app.mash().is_some() {
        return Err("a mash runs (cancel stops it)".to_string());
    }
    let transfers = &app.settings().transfers;
    let xmodem_name = || clock::format(Timestamp::now(), &transfers.xmodem_name);
    let (folder, name) = match path.map(|path| expand_home(path)) {
        None => (expand_home(&transfers.dir), xmodem_name()),
        Some(path) if path.is_dir() || path.as_os_str().to_string_lossy().ends_with('/') => {
            (path, xmodem_name())
        }
        Some(path) if protocol == Protocol::Ymodem => {
            return Err(format!(
                "{} isn't a folder: YMODEM files come with their names",
                path.display()
            ));
        }
        Some(path) => {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
            let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
            (folder, name.unwrap_or_else(xmodem_name))
        }
    };
    // said as `.`, not as nothing
    let folder = if folder.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        folder
    };
    // YMODEM's files bring their names
    let name = (protocol == Protocol::Xmodem).then_some(name);
    let transfer = FileTransfer::download(protocol, folder, name, Instant::now());
    Ok(Action::App(AppAction::StartTransfer(Box::new(transfer))))
}

/// Why a file can't go through now: a replay, a link not open, a file going through already
fn can_send_file(app: &App) -> Result<(), String> {
    if !app.link_kind().writes() {
        return Err("a replay has no link to send to".to_string());
    }
    link_open(app)?;
    if app.transfer().is_some() {
        return Err("a file is being sent already (cancel stops it)".to_string());
    }
    Ok(())
}

/// The file to send, its name and its size; a folder is refused
fn open_file(path: &Path) -> Result<(File, String, u64), String> {
    let path = expand_home(path);
    let file = File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let metadata = file
        .metadata()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if metadata.is_dir() {
        return Err(format!("{} is a folder", path.display()));
    }
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    Ok((file, name, metadata.len()))
}

/// None when the link is a serial port or an RFC 2217 one, else why it has no `what` (line
/// settings, control lines): a replay, a TCP link whose bridge owns them
fn serial_only(app: &App, what: &str) -> Result<(), String> {
    match app.link_kind() {
        kind if kind.has_line_settings() => Ok(()),
        LinkKind::Replay => Err(format!("a replay has no {what}")),
        _ => Err(format!("a TCP link has no {what}, its bridge sets them")),
    }
}

/// The port's line settings with `change`, for the link to take
fn reconfigure(app: &App, change: impl FnOnce(&mut LineSettings)) -> Result<Action, String> {
    serial_only(app, "line settings")?;
    let mut line = app.link_config().line;
    change(&mut line);
    Ok(Action::App(AppAction::Reconfigure(line)))
}

/// `baud <rate>`
pub fn baud(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Int(rate)] = args else {
        unreachable!("baud takes a rate");
    };
    reconfigure(app, |line| line.baud = *rate as u32)
}

/// `framing <8N1>`
pub fn framing(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::String(text)] = args else {
        unreachable!("framing takes a framing");
    };
    let framing: Framing = text.parse()?;
    reconfigure(app, |line| line.framing = framing)
}

/// `flow none|hw|sw`
pub fn flow(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let flow_control = match args {
        [ArgValue::Enum("hw")] => FlowControl::RtsCts,
        [ArgValue::Enum("sw")] => FlowControl::XonXoff,
        [ArgValue::Enum("none")] => FlowControl::None,
        _ => unreachable!("flow takes none, hw or sw"),
    };
    reconfigure(app, |line| line.flow_control = flow_control)
}

fn control(app: &App, control: LineControl) -> Result<Action, String> {
    serial_only(app, "control lines")?;
    link_open(app)?;
    Ok(Action::App(AppAction::LineControl(control)))
}

/// `dtr on|off`
pub fn dtr(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Bool(on)] = args else {
        unreachable!("dtr takes on or off");
    };
    control(app, LineControl::Dtr(*on))
}

/// `rts on|off`, refused with hardware flow control: the driver drives RTS then
pub fn rts(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Bool(on)] = args else {
        unreachable!("rts takes on or off");
    };
    if app.link_config().line.flow_control == FlowControl::RtsCts {
        return Err("hardware flow control drives RTS (flow none first)".to_string());
    }
    control(app, LineControl::Rts(*on))
}

/// `break [ms]`: the line held in break that long, 250 ms by default; the rest of the chain
/// waits for its end
pub fn line_break(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let ms = match args {
        [] => 250,
        [ArgValue::Int(ms)] => *ms as u64,
        _ => unreachable!("break takes a duration"),
    };
    control(app, LineControl::Break(Duration::from_millis(ms)))
}

/// `sleep <ms>`: the commands pause, the rest of the chain waits that long; the screen doesn't
pub fn pause_commands(_app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Int(ms)] = args else {
        unreachable!("sleep takes a duration");
    };
    Ok(Action::App(AppAction::PauseCommands(
        Duration::from_millis(*ms as u64),
    )))
}

/// None when the link is open, else that it isn't: detached, lost, still opening
/// Why `send` and `mash` refuse while a protocol transfer owns the link (MAX-162)
const TRANSFER_RUNNING: &str = "a file transfer is running (cancel stops it)";

fn link_open(app: &App) -> Result<(), String> {
    if app.is_link_open() {
        Ok(())
    } else {
        Err("the port isn't open (detached or reconnecting)".to_string())
    }
}

/// `open <name | port | tcp://host:port | telnet://host:port | file://path>`: the link switches to it; the rest of
/// the chain waits for it to be open. A saved link's name first (MAX-185), which opens with its
/// line settings; a port keeps the ones in use. A `file://` is a replay, without delay
pub fn open(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Address(address)] = args else {
        unreachable!("open takes an address");
    };
    let saved = match address {
        Address::Serial(name) => app.saved_link(name).and_then(|link| app.resolve(link)),
        _ => None,
    };
    let (address, line) = match saved {
        Some(config) => (config.address, Some(config.line)),
        None => (address.clone(), None),
    };
    match address {
        Address::Replay(path) => Ok(Action::App(AppAction::Replay {
            path: expand_home(&path),
            delay: Duration::ZERO,
        })),
        _ if app.link_kind() == LinkKind::Replay => {
            Err("a replay can't open a link (replay-stop ends it)".to_string())
        }
        // a raw or telnet TCP link has no line: its bridge sets it
        address
            if let Some(line) = line
                && address.kind().has_line_settings() =>
        {
            Ok(Action::App(AppAction::OpenLink(LinkConfig {
                address,
                line,
            })))
        }
        address => Ok(Action::App(AppAction::Open(address))),
    }
}

/// `link-save [name]` (MAX-185): the link in use saved to `links.toml`, under `name` or its
/// address's; refused as the directory's `s` is
pub fn link_save(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let link = app.link_to_save(None)?;
    let link = match args {
        [ArgValue::String(name)] => SavedLink {
            name: name.clone(),
            ..link
        },
        _ => link,
    };
    Ok(Action::App(AppAction::SaveLink(link)))
}

/// `link-delete <name>` (MAX-185): this machine's saved link of that name taken out of
/// `links.toml`
pub fn link_delete(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::String(name)] = args else {
        unreachable!("link-delete takes a name");
    };
    let link = (app.saved_link(name)).ok_or_else(|| format!("no saved link '{name}'"))?;
    Ok(Action::App(AppAction::DeleteLink(link.clone())))
}

/// `session-name [text]` (MAX-213): the running session named, no text taking the name away
pub fn session_name(_app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let name = match args {
        [ArgValue::String(name)] => name.clone(),
        _ => String::new(),
    };
    Ok(Action::App(AppAction::NameSession(name)))
}

/// `replay <path> [delay-ms]`: the file's bytes in place of the link's, a buffer every delay
/// (MAX-166)
pub fn replay(_app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let (path, delay_ms) = match args {
        [ArgValue::Path(path)] => (path, 0),
        [ArgValue::Path(path), ArgValue::Int(ms)] => (path, *ms as u64),
        _ => unreachable!("replay takes a path and a delay"),
    };
    Ok(Action::App(AppAction::Replay {
        path: expand_home(path),
        delay: Duration::from_millis(delay_ms),
    }))
}

/// `replay-at <session> <offset>` (MAX-221): a session of the session folder, by its name in
/// the folder (a search hit's `session`), loaded up to the end of the line at `offset` in its
/// `.raw` (a hit's `offset`), in place of the link
pub fn replay_at(_app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::String(session), ArgValue::Int(offset)] = args else {
        unreachable!("replay-at takes a session and an offset");
    };
    Ok(Action::App(AppAction::ReplayAt {
        session: session.clone(),
        offset: *offset as u64,
    }))
}

/// `replay-stop`: the replay ends, back to the link it replaced if any (MAX-166)
pub fn replay_stop(app: &App, _args: &[ArgValue]) -> Result<Action, String> {
    if app.link_kind() != LinkKind::Replay {
        return Err("no replay runs".to_string());
    }
    Ok(Action::App(AppAction::StopReplay))
}

/// `replay-pause`, `replay-resume`, `replay-restart` and `replay-speed`: refused without a
/// replay reading, and when they would change nothing (MAX-166)
fn replay_control(app: &App, control: ReplayControl) -> Result<Action, String> {
    let Some(replay) = app.replay() else {
        return Err(if app.link_kind() == LinkKind::Replay {
            "the replay was stopped".to_string()
        } else {
            "no replay runs".to_string()
        });
    };
    if app.replay_group().is_some() {
        return Err("a group replay is loaded at once: it has no controls".to_string());
    }
    match control {
        ReplayControl::Pause if replay.is_paused() => {
            Err("the replay is paused already".to_string())
        }
        ReplayControl::Pause if app.is_replay_ended() => {
            Err("the replay is finished (replay-restart plays it again)".to_string())
        }
        ReplayControl::Resume if !replay.is_paused() => Err("the replay isn't paused".to_string()),
        _ => Ok(Action::App(AppAction::ControlReplay(control))),
    }
}

pub fn replay_pause(app: &App, _args: &[ArgValue]) -> Result<Action, String> {
    replay_control(app, ReplayControl::Pause)
}

pub fn replay_resume(app: &App, _args: &[ArgValue]) -> Result<Action, String> {
    replay_control(app, ReplayControl::Resume)
}

pub fn replay_restart(app: &App, _args: &[ArgValue]) -> Result<Action, String> {
    replay_control(app, ReplayControl::Restart)
}

/// `replay-speed <delay-ms>`: the wait between two buffers from now on
pub fn replay_speed(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Int(ms)] = args else {
        unreachable!("replay-speed takes a delay");
    };
    let delay = Duration::from_millis(*ms as u64);
    replay_control(app, ReplayControl::Delay(delay))
}

/// The settings `set` turns on or off, by name
pub const SET_SETTINGS: &[&str] = &[
    "local-echo",
    "timestamps",
    "mouse",
    "answer-queries",
    "byte-trace",
    "add-cr",
    "add-lf",
    "show-comments",
    "line-wrap",
    "indent-wrap",
    "prefix-place",
    "display-mode",
    "display-raw",
    "size-mode",
    "tx-eol",
    "backspace",
];

/// `set <setting> on|off`: nothing when it is so already
pub fn set(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Enum(name), ArgValue::String(value)] = args else {
        unreachable!("set takes a setting and its value");
    };
    let key = SettingKey::named(name).expect("set takes one of SET_SETTINGS");
    if let Some(is_on) = app.setting_is_on(key) {
        let Ok(ArgValue::Bool(on)) = ArgKind::Bool.parse(value.as_bytes()) else {
            return Err(format!("'{value}' is not on/true/1 or off/false/0"));
        };
        return Ok(if is_on == on {
            Action::Ignore
        } else {
            Action::App(AppAction::ToggleSetting(key))
        });
    }
    // a setting of more than two values (MAX-219)
    let values = key.values();
    let Some(&word) = values.iter().find(|word| **word == value) else {
        return Err(format!("'{value}' is not one of {}", values.join(", ")));
    };
    Ok(if query::setting(app, key) == Value::text(word) {
        Action::Ignore
    } else {
        Action::App(AppAction::SetSetting(key, word))
    })
}

/// `mode line|terminal` (MAX-247): the mode set, nothing when it is so already, as `set` does;
/// a profile's `on_load` sets it whatever it was
pub fn mode(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let mode = match args {
        [ArgValue::Enum("line")] => Mode::Line,
        [ArgValue::Enum("terminal")] => Mode::Terminal,
        _ => unreachable!("mode takes line or terminal"),
    };
    Ok(if app.settings().mode == mode {
        Action::Ignore
    } else {
        Action::App(AppAction::ToggleSetting(SettingKey::Mode))
    })
}

/// `encoding utf8|ascii|cp437|latin1`: how the received bytes are read as text
pub fn encoding(_app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let encoding = match args {
        [ArgValue::Enum("utf8")] => TextEncoding::Utf8,
        [ArgValue::Enum("ascii")] => TextEncoding::Ascii,
        [ArgValue::Enum("cp437")] => TextEncoding::Cp437,
        [ArgValue::Enum("latin1")] => TextEncoding::Latin1,
        _ => unreachable!("encoding takes utf8, ascii, cp437 or latin1"),
    };
    Ok(Action::App(AppAction::SetEncoding(encoding)))
}

/// The levels `notify` takes
pub const NOTIFY_LEVELS: &[&str] = &["info", "success", "warn", "error"];

/// `notify <level> <text>` (MAX-228): a notification of the user's, for a key bound to a
/// command line, a trigger, later the local API; it sends nothing to the device
pub fn notify(_app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Enum(level), ArgValue::String(text)] = args else {
        unreachable!("notify takes a level and a text");
    };
    if text.trim().is_empty() {
        return Err("nothing to say".to_string());
    }
    Ok(Action::App(AppAction::Notify(
        notify_level(level),
        text.clone(),
    )))
}

/// A word of `NOTIFY_LEVELS` as its level
fn notify_level(word: &str) -> ToastLevel {
    match word {
        "info" => ToastLevel::Info,
        "success" => ToastLevel::Success,
        "warn" => ToastLevel::Warn,
        _ => ToastLevel::Error,
    }
}

/// `busy on` / `busy off [level] [outcome]...` (MAX-298): the client is busy between its calls, or
/// says it's done with how it ended, at `level` (a first word of `NOTIFY_LEVELS`, `info`
/// without), on one line as a narration
pub fn busy(_app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Enum(state), words @ ..] = args else {
        unreachable!("busy takes on or off, then words");
    };
    let words = strings(words);
    let on = *state == "on";
    let outcome = match words.as_slice() {
        [] => None,
        _ if on => return Err("an outcome goes with `busy off`".to_string()),
        [level, text @ ..] if !text.is_empty() && NOTIFY_LEVELS.contains(level) => {
            Some((notify_level(level), one_line(text, NARRATION_MAX)))
        }
        text => Some((ToastLevel::Info, one_line(text, NARRATION_MAX))),
    };
    let outcome = outcome.filter(|(_, text)| !text.is_empty());
    Ok(Action::App(AppAction::Busy { on, outcome }))
}

/// The words of a command taking every word left
fn strings(words: &[ArgValue]) -> Vec<&str> {
    (words.iter())
        .map(|word| match word {
            ArgValue::String(word) => word.as_str(),
            _ => unreachable!("words are strings"),
        })
        .collect()
}

/// `words` on one line, as a narration or an outcome shows (MAX-298), or the name an agent
/// takes (MAX-325): control chars as spaces, spaces collapsed, `max` chars at most
pub fn one_line(words: &[&str], max: usize) -> String {
    let text: String = (words.join(" ").chars())
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(max)
        .collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How many chars a narration shows at most
pub const NARRATION_MAX: usize = 200;

/// `narrate <text>...` (MAX-298): the client's narration, its words on one line, control
/// chars as spaces, `NARRATION_MAX` chars at most; `narrate off` ends it
pub fn narrate(_app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let words = strings(args);
    if words == ["off"] {
        return Ok(Action::App(AppAction::Narrate(None)));
    }
    let text = one_line(&words, NARRATION_MAX);
    if text.is_empty() {
        return Err("nothing to narrate".to_string());
    }
    Ok(Action::App(AppAction::Narrate(Some(text))))
}

/// `search <text>`: the search bar open on it, its matches shown
pub fn search(_app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::String(text)] = args else {
        unreachable!("search takes its text");
    };
    Ok(Action::Search(SearchModeAction::Query(text.clone())))
}

/// `mash <text> <until> [every-ms] [timeout-ms]` (MAX-6): sends the text at once, then every
/// `every-ms` (50 by default), until `until` comes in or `timeout-ms` (15 s) is up; the rest
/// of the chain waits for `until`
pub fn mash(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let (text, until, every, timeout) = match args {
        [ArgValue::Bytes(text), ArgValue::Bytes(until), rest @ ..] => {
            let ms = |i: usize, default| match rest.get(i) {
                Some(ArgValue::Int(ms)) => Duration::from_millis(*ms as u64),
                _ => Duration::from_millis(default),
            };
            (text, until, ms(0, 50), ms(1, 15_000))
        }
        _ => unreachable!("mash takes a text, a text to wait for, then times"),
    };
    if text.is_empty() {
        return Err("nothing to send".to_string());
    }
    if !app.link_kind().writes() {
        return Err("a replay has no link to send to".to_string());
    }
    link_open(app)?;
    if app.mash().is_some() {
        return Err("a mash runs already (cancel stops it)".to_string());
    }
    // its bytes would break the packets once the receiver starts
    if app.transfer().is_some_and(FileTransfer::takes_rx) {
        return Err(TRANSFER_RUNNING.to_string());
    }
    let mash = Mash::new(text.clone(), until, every, timeout, Instant::now())
        .ok_or_else(|| "nothing to wait for".to_string())?;
    Ok(Action::App(AppAction::StartMash(Box::new(mash))))
}

/// How long `wait-for` waits at most (MAX-219)
pub const WAIT_FOR_TIMEOUT: Duration = Duration::from_secs(10);

/// `wait-for <text>...` (MAX-219): the rest of the chain waits for one of the texts to come
/// in, `WAIT_FOR_TIMEOUT` at most
pub fn wait_for(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    watch_texts(app, ran("wait-for", args), args, WAIT_FOR_TIMEOUT)
}

/// `comment <text>...` (MAX-297): a comment under the last byte received, the partial line
/// or the last line
pub fn comment(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let rx = &app.rx_bytes;
    if rx.end() == rx.start() {
        return Err("nothing received to comment on".to_string());
    }
    add_comment(rx.end() - 1, args)
}

/// `comment-at <line> <text>...` (MAX-297): a comment under line mode's line `line`, by the
/// number the getters give it
pub fn comment_at(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Int(line), words @ ..] = args else {
        unreachable!("comment-at takes a line, then words");
    };
    query::fed(app, Mode::Line)?;
    let line_mode = &app.line_mode;
    let line = u64::try_from(*line).map_err(|_| format!("no line {line}"))?;
    let kept = line_mode.lines_kept();
    if !(kept.start..=kept.end).contains(&line) {
        return Err(format!(
            "line {line} isn't there: oldest {}, newest {}",
            kept.start, kept.end
        ));
    }
    let anchor = line_mode.last_rx_byte(line).ok_or_else(|| {
        format!("line {line} holds no byte received (sent, a separator or not started)")
    })?;
    add_comment(anchor, words)
}

/// `comment-row <row> <text>...` (MAX-304): a comment under the terminal's row `row`, by the
/// numbers `rows` / `rows-since` give, the live screen's rows numbered on from them: for a
/// setup without line mode, whose line numbers `comment-at` takes
pub fn comment_row(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Int(row), words @ ..] = args else {
        unreachable!("comment-row takes a row, then words");
    };
    query::fed(app, Mode::Terminal)?;
    let terminal_mode = &app.terminal_mode;
    let row = u64::try_from(*row).map_err(|_| format!("no row {row}"))?;
    let shown = terminal_mode.rows_shown();
    if !shown.contains(&row) {
        return Err(format!(
            "row {row} isn't there: oldest {}, newest {}",
            shown.start,
            shown.end.saturating_sub(1)
        ));
    }
    let encoding = app.settings().encoding;
    let anchor = (terminal_mode.last_byte_on_row(&app.rx_bytes, encoding, row))
        .ok_or_else(|| format!("row {row} shows nothing traced (byte_trace off, or blank)"))?;
    add_comment(anchor, words)
}

/// `comments`' states (MAX-297)
pub const COMMENTS_STATES: &[&str] = &["show", "hide", "collapse", "expand", "toggle", "clear"];

/// `comments <state>` (MAX-297): all the comments shown or hidden (`show-comments`),
/// collapsed, expanded or toggled, or cleared
pub fn comments(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Enum(state)] = args else {
        unreachable!("comments takes a state");
    };
    let fold = |fold| Ok(Action::App(AppAction::FoldComments(FoldTarget::All, fold)));
    // the switch toggled when it isn't there yet, as `set` does
    let show = |on| {
        Ok(
            match app.setting_is_on(SettingKey::ShowComments) == Some(on) {
                true => Action::Ignore,
                false => Action::App(AppAction::ToggleSetting(SettingKey::ShowComments)),
            },
        )
    };
    match *state {
        "show" => show(true),
        "hide" => show(false),
        "collapse" => fold(Fold::Collapse),
        "expand" => fold(Fold::Expand),
        "toggle" => fold(Fold::Toggle),
        _ => Ok(Action::App(AppAction::ClearComments)),
    }
}

/// A comment's words joined by spaces, cleaned and checked
fn add_comment(anchor: u64, words: &[ArgValue]) -> Result<Action, String> {
    let words: Vec<&str> = (words.iter())
        .map(|word| match word {
            ArgValue::String(word) => word.as_str(),
            _ => unreachable!("a comment's words are strings"),
        })
        .collect();
    let text = comments::clean(&words.join(" "));
    if text.trim().is_empty() {
        return Err("nothing to say".to_string());
    }
    if text.len() > comments::MAX_TEXT {
        return Err(format!(
            "a comment holds {} bytes at most, not {}",
            comments::MAX_TEXT,
            text.len()
        ));
    }
    Ok(Action::App(AppAction::AddComment { anchor, text }))
}

/// `wait-for-ms <ms> <text>...` (MAX-219): `wait-for`, waiting `ms` at most
pub fn wait_for_ms(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Int(ms), texts @ ..] = args else {
        unreachable!("wait-for-ms takes a time, then texts");
    };
    let command = ran("wait-for-ms", args);
    watch_texts(app, command, texts, Duration::from_millis(*ms as u64))
}

/// `wait-for-since <offset> <ms> <text>...` (MAX-296): `wait-for-ms`, the bytes received from
/// `offset` on counting too: a text that came in after a reset, before the wait started, is
/// found
pub fn wait_for_since(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Int(offset), ArgValue::Int(ms), texts @ ..] = args else {
        unreachable!("wait-for-since takes an offset, a time, then texts");
    };
    let command = ran("wait-for-since", args);
    let action = watch_texts(app, command, texts, Duration::from_millis(*ms as u64))?;
    let Action::App(AppAction::WaitFor(watch)) = action else {
        unreachable!("watch_texts gives a watch");
    };
    let watch = watch.starting_at(*offset as u64);
    Ok(Action::App(AppAction::WaitFor(Box::new(watch))))
}

/// `search-sessions <text>...` (MAX-221): the lines of the session archive holding the text,
/// the oldest session first, the first hits
pub fn search_sessions(_app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let command = ran("search-sessions", args);
    let window = 0..query::DEFAULT_COUNT;
    search_request("search-sessions", command, Direction::Forward, window, args)
}

/// `search-sessions-back <text>...` (MAX-221): `search-sessions`, the newest session first,
/// each from its end
pub fn search_sessions_back(_app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let command = ran("search-sessions-back", args);
    let window = 0..query::DEFAULT_COUNT;
    search_request(
        "search-sessions-back",
        command,
        Direction::Backward,
        window,
        args,
    )
}

/// `search-sessions-page <forward|backward> <from> <count> <text>...` (MAX-221): the hits
/// numbered `from` on in that order, `count` of them, for a client going through them
pub fn search_sessions_page(_app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [
        ArgValue::Enum(direction),
        ArgValue::Int(from),
        ArgValue::Int(count),
        words @ ..,
    ] = args
    else {
        unreachable!("search-sessions-page takes a direction, a start, a count, then words");
    };
    let direction = match *direction {
        "backward" => Direction::Backward,
        _ => Direction::Forward,
    };
    let command = ran("search-sessions-page", args);
    let (from, count) = (*from as usize, *count as usize);
    search_request(
        "search-sessions-page",
        command,
        direction,
        from..from + count,
        words,
    )
}

/// A search for the words of `words`: the filters they start with (`device:ttyUSB0`,
/// `since:`, `until:`, `in:`), then the text, the rest joined by spaces; the hits numbered
/// `window` given. Refused for a filter that isn't one, and for no text
fn search_request(
    query: &'static str,
    command: String,
    direction: Direction,
    window: Range<usize>,
    words: &[ArgValue],
) -> Result<Action, String> {
    let words: Vec<&str> = (words.iter())
        .map(|word| match word {
            ArgValue::String(word) => word.as_str(),
            _ => unreachable!("a search's words are strings"),
        })
        .collect();
    let (filter, taken) = SessionFilter::from_words(&words)?;
    let text = words[taken..].join(" ");
    if text.trim().is_empty() {
        return Err("nothing to search for".to_string());
    }
    let request = SearchRequest {
        query,
        command,
        text,
        filter,
        direction,
        window,
    };
    Ok(Action::App(AppAction::SearchSessions(Box::new(request))))
}

/// Command `name` with `args` as it ran, as a query's answer gives it (MAX-285)
fn ran(name: &str, args: &[ArgValue]) -> String {
    let spec = crate::commands::find_by_name(name).expect("a command of the registry");
    let args = args.to_vec();
    let named = None;
    crate::commands::Invocation { spec, args, named }.text()
}

/// The texts waited for from now on, on an open link: what came in before doesn't count; its
/// answer names `command`
fn watch_texts(
    app: &App,
    command: String,
    args: &[ArgValue],
    timeout: Duration,
) -> Result<Action, String> {
    let texts = args.iter().map(|arg| match arg {
        ArgValue::Bytes(text) => text.clone(),
        _ => unreachable!("wait-for takes texts"),
    });
    link_open(app)?;
    let watch = TextWatch::new(command, texts.collect(), Instant::now() + timeout)
        .ok_or_else(|| "an empty text would match anything".to_string())?;
    Ok(Action::App(AppAction::WaitFor(Box::new(watch))))
}

/// `trigger on|off|toggle|reset [name]` (MAX-6): all the triggers, or the one named. Toggled,
/// all of them are armed when none is, else disarmed; reset, their counts (MAX-220).
/// `trigger add <name> <match> <run> [option]...` and `trigger remove <name>` (MAX-302): one
/// added at runtime, checked as a `triggers.toml` rule, and only such a one removed
pub fn trigger(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let (state, name, rest) = match args {
        [ArgValue::Enum(state)] => (*state, None, &[][..]),
        [ArgValue::Enum(state), ArgValue::String(name), rest @ ..] => {
            (*state, Some(name.clone()), rest)
        }
        _ => unreachable!("trigger takes a state, then a name"),
    };
    let triggers = app.triggers();
    let found = |name: &str| triggers.iter().find(|trigger| trigger.name == name);
    match (state, &name) {
        ("add", Some(name)) => return trigger_add(found(name), name.clone(), rest),
        ("add", None) => return Err("add takes a name, a match and a run".to_string()),
        ("remove", Some(name)) if rest.is_empty() => {
            return match found(name) {
                None => Err(format!("no trigger named '{name}'")),
                Some(trigger) if !trigger.is_added() => Err(format!(
                    "'{name}' is from the config: disarm it with trigger off {name}"
                )),
                Some(_) => Ok(Action::App(AppAction::RemoveTrigger(name.clone()))),
            };
        }
        ("remove", None) => return Err("remove takes a name".to_string()),
        (state, Some(_)) if !rest.is_empty() => {
            return Err(format!("{state} takes a name only"));
        }
        _ => {}
    }
    if triggers.is_empty() {
        return Err("triggers.toml has no trigger".to_string());
    }
    let named =
        (triggers.iter()).filter(|trigger| name.as_ref().is_none_or(|n| *n == trigger.name));
    if let Some(name) = &name
        && named.clone().count() == 0
    {
        return Err(format!("no trigger named '{name}'"));
    }
    let on = match state {
        "reset" => return Ok(Action::App(AppAction::ResetTriggers(name))),
        "on" => true,
        "off" => false,
        _ => !named.clone().any(|trigger| trigger.is_armed()),
    };
    Ok(Action::App(AppAction::ArmTriggers { on, name }))
}

/// The options of `trigger add` (MAX-302), after its run: a `triggers.toml` rule's keys, armed
/// unless `disarmed`
pub const TRIGGER_OPTIONS: &[&str] = &[
    "rearm", "silent", "disarmed", "mark=a", "mark=b", "mark=c", "mark=d", "mark=e", "mark=f",
    "mark=g", "mark=h", "mark=i", "mark=j", "mark=k", "mark=l", "mark=m", "mark=n", "mark=o",
    "mark=p", "mark=q", "mark=r", "mark=s", "mark=t", "mark=u", "mark=v", "mark=w", "mark=x",
    "mark=y", "mark=z",
];

/// `trigger add`'s rule (MAX-302), from its match, run and options; refused over a trigger of
/// the config, one added before replaced
fn trigger_add(found: Option<&Trigger>, name: String, rest: &[ArgValue]) -> Result<Action, String> {
    let (text, run, options) = match rest {
        [ArgValue::Bytes(text), ArgValue::String(run), options @ ..] => (text, run, options),
        _ => return Err("add takes a name, a match and a run".to_string()),
    };
    if found.is_some_and(|trigger| !trigger.is_added()) {
        return Err(format!(
            "'{name}' is from the config: give the new one another name"
        ));
    }
    let mut rule = TriggerRule {
        text: value::escaped(text),
        run: run.clone(),
        rearm: false,
        armed: true,
        silent: false,
        mark: None,
    };
    for option in options {
        match option {
            ArgValue::Enum("rearm") => rule.rearm = true,
            ArgValue::Enum("silent") => rule.silent = true,
            ArgValue::Enum("disarmed") => rule.armed = false,
            ArgValue::Enum(mark) => rule.mark = mark.strip_prefix("mark=").map(String::from),
            _ => unreachable!("an option is one of TRIGGER_OPTIONS"),
        }
    }
    // said now, to the one adding it
    rule.compile(&name).map_err(|err| err.to_string())?;
    Ok(Action::App(AppAction::AddTrigger { name, rule }))
}

/// `plot [name]` (MAX-222): the plot named, `off`, or alone the next one in the file's order,
/// off after the last
pub fn plot(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let plots = app.plots();
    if plots.plots.is_empty() {
        return Err("plots.toml has no plot".to_string());
    }
    let name = match args {
        [] => app.next_plot().map(String::from),
        [ArgValue::String(name)] if name == "off" => None,
        [ArgValue::String(name)] if plots.get(name).is_some() => Some(name.clone()),
        [ArgValue::String(name)] => return Err(format!("no plot named '{name}'")),
        _ => unreachable!("plot takes a name, or none"),
    };
    Ok(Action::App(AppAction::ShowPlot(name)))
}

/// `profile [load|unload <name>]` (MAX-240): a profile laid over the config on top of the
/// stack, or one taken off it, for the session; alone, the stack said. A profile laid already,
/// or not laid, changes nothing: the stack is said (MAX-330). Refused: one that isn't there,
/// doesn't read, or is off when it's loaded
pub fn profile(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let (action, name) = match args {
        [] => return Ok(Action::App(AppAction::ShowProfiles)),
        [ArgValue::Enum(action), ArgValue::String(name)] => (*action, name),
        [ArgValue::Enum(action)] => return Err(format!("{action} takes a profile's name")),
        _ => unreachable!("profile takes load or unload, then a name"),
    };
    let laid = app.profiles().iter().any(|own| own == name);
    let mut stack = app.profiles().to_vec();
    match action {
        "load" if laid => return Ok(Action::App(AppAction::ShowProfiles)),
        "load" => {
            app.check_profile(name)?;
            stack.push(name.clone());
        }
        _ if !laid => {
            // a misspelled name is still said
            app.profile(name).map_err(|err| err.to_string())?;
            return Ok(Action::App(AppAction::ShowProfiles));
        }
        _ => stack.retain(|own| own != name),
    }
    Ok(Action::App(AppAction::LayProfiles(stack)))
}

/// `screenshot <name>`: the terminal saved at once, without the dialog
pub fn screenshot(app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let [ArgValue::Path(name)] = args else {
        unreachable!("screenshot takes a name");
    };
    if app.settings().mode != Mode::Terminal {
        return Err("screenshots are in terminal mode".to_string());
    }
    Ok(Action::App(AppAction::SaveScreenshot(name.clone())))
}

/// The letters a mark takes (MAX-164)
pub const MARK_LETTERS: &[&str] = &[
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s",
    "t", "u", "v", "w", "x", "y", "z",
];

/// The letter of a mark command, none when left out
fn mark_letter(args: &[ArgValue]) -> Option<char> {
    match args {
        [] => None,
        [ArgValue::Enum(letter)] => letter.chars().next(),
        _ => unreachable!("a mark command takes a letter"),
    }
}

fn mark_action(action: MarkAction) -> Result<Action, String> {
    Ok(Action::App(AppAction::Mark(action)))
}

/// `mark [letter]`: the line a mark takes; without a letter, waits for it
pub fn mark(_app: &App, args: &[ArgValue]) -> Result<Action, String> {
    mark_action(match mark_letter(args) {
        Some(letter) => MarkAction::Add(Some(letter)),
        None => MarkAction::Await(PendingMark::Add),
    })
}

/// `jump-mark [letter]`: without a letter, waits for it
pub fn jump_mark(_app: &App, args: &[ArgValue]) -> Result<Action, String> {
    mark_action(match mark_letter(args) {
        Some(letter) => MarkAction::Jump(letter),
        None => MarkAction::Await(PendingMark::Jump),
    })
}

/// `delete-mark <letter>`
pub fn delete_mark(_app: &App, args: &[ArgValue]) -> Result<Action, String> {
    let letter = mark_letter(args).expect("delete-mark takes a letter");
    mark_action(MarkAction::Delete(letter))
}
