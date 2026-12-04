/// Command registry and parser (MAX-12): the one table of named commands that keys, the
/// command line and later the API (MAX-74) run. The parser and the completion are pure, but for
/// the paths read from the disk; the commands with arguments build their actions in `build`
use std::path::{Path, PathBuf};

use crate::{
    app::App,
    configs::KeyBindingAction,
    inputs::Action,
    link::{Address, Protocol},
    overlays::SettingKey,
    paths::expand_home,
};

pub mod build;
pub mod jobs;
pub mod query;
pub mod report;
pub mod tokenizer;
pub mod value;

use tokenizer::Word;
use value::Value;

/// `Bytes` is any bytes, the word as the tokenizer made it (escapes and all), not only UTF-8.
/// `Address` is a link's address, checked when the line is read (MAX-168)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgKind {
    Int {
        min: i64,
        max: i64,
        suggestions: &'static [&'static str],
    },
    Bool,
    Enum(&'static [&'static str]),
    String,
    Path,
    Address,
    Hex,
    Bytes,
    Trigger,
    Link,
    Plot,
    Profile,
    /// A command's name, the registry's or one of `[commands]` (MAX-283)
    Command,
    /// A value of the setting named before it (MAX-219), checked when it runs
    SettingValue,
}

/// A baud rate, the common ones suggested: `baud`'s, `--baudrate`'s (MAX-294)
pub const BAUD_RATE: ArgKind = ArgKind::Int {
    min: 50,
    max: 4_000_000,
    suggestions: &[
        "9600", "19200", "38400", "57600", "115200", "230400", "460800", "921600",
    ],
};

/// The encodings the received bytes are read as: `encoding`'s, `--remotecharset`'s
pub const ENCODING: ArgKind = ArgKind::Enum(&["utf8", "ascii", "cp437", "latin1"]);

/// The flow controls: `flow`'s, `--flow`'s
pub const FLOW: ArgKind = ArgKind::Enum(&["none", "hw", "sw"]);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgValue {
    Int(i64),
    Bool(bool),
    Enum(&'static str),
    String(String),
    Path(PathBuf),
    Address(Address),
    Bytes(Vec<u8>),
}

/// One argument of a command. Optional ones come last
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArgSpec {
    pub name: &'static str,
    pub kind: ArgKind,
    pub optional: bool,
}

/// What a command runs, refused with the reason when the link can't do it
#[derive(Debug, Clone, Copy)]
pub enum Target {
    /// A keymap action
    Action(KeyBindingAction),
    /// The action built from its arguments, checked against its spec
    Build(fn(&App, &[ArgValue]) -> Result<Action, String>),
    /// A query (MAX-165): the state read, nothing changed, its value given back
    Query(QueryFn),
    /// The user's popup, the others' value (MAX-283): the action for the user, the query
    /// for a trigger, a profile or a client
    Popup {
        action: KeyBindingAction,
        query: QueryFn,
    },
}

/// A query's function (MAX-165). It takes the app mutably to read what needs it (the
/// emulator's scrollback, MAX-283), but leaves it as it was
pub type QueryFn = fn(&mut App, &[ArgValue]) -> Result<Value, String>;

/// Who started an action or a chain (MAX-165). Only `Input` acts as typing: it ends the
/// prefix and stops a mash
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// from user's key/clicks/pastes/popups
    Input,
    /// from command line popup
    CommandLine,
    /// from (named) command to keys
    KeyBinding,
    /// from a trigger
    Trigger(String),
    /// from a profile hook
    Profile(&'static str),
    /// from an API connection (MAX-287), by its number, with the name its `hello` gave. Its
    /// chains run next to the user's and the triggers', within the `[api]` levels; the CLI
    /// (MAX-285) and the MCP server (MAX-149) are clients too
    Client { conn: u64, name: Option<String> },
}

impl Origin {
    /// The user, by their input, the command line or their key bindings: what they start
    /// runs as theirs (their chains in order, their `cancel` stopping every job, the commands
    /// that ask them)
    pub fn is_user(&self) -> bool {
        matches!(self, Self::Input | Self::CommandLine | Self::KeyBinding)
    }

    /// Its kind as `status` names it (MAX-283), the trigger's or the hook's name apart
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::CommandLine => "command-line",
            Self::KeyBinding => "key-binding",
            Self::Trigger(_) => "trigger",
            Self::Profile(_) => "profile",
            Self::Client { .. } => "client",
        }
    }

    /// The trigger's name, the profile hook's, the client's; none for the user
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Trigger(name) => Some(name),
            Self::Profile(hook) => Some(hook),
            Self::Client { name, .. } => name.as_deref(),
            Self::Input | Self::CommandLine | Self::KeyBinding => None,
        }
    }
}

#[derive(Debug)]
pub struct CommandSpec {
    pub name: &'static str,
    pub args: &'static [ArgSpec],
    pub help: &'static str,
    pub target: Target,
    pub asks: Asks,
    pub access: Access,
    /// Its last argument takes every word left, one or more (`wait-for <text>...`)
    pub repeats: bool,
}

/// Whether a command needs the user there (MAX-165): what it opens or waits for takes their
/// keys, so a trigger's, a profile's or a client's chain can't run it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asks {
    /// Runs on its own
    Never,
    /// Opens a popup or a mode that takes the user's keys
    Always,
    /// Waits for the user's next key when its optional argument is missing (`mark` without
    /// its letter)
    Bare,
}

/// What a command reaches (MAX-287), for the API's access levels: a client's command runs
/// as the level of its kind lets it
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Access {
    /// Reads the state, changes nothing: the queries
    Read,
    /// Changes maxicom's own state, not the device's: the view, the marks, the settings
    Control,
    /// Reaches the device or the link: what is sent, the line's levels and settings, the
    /// link opened or replaced, what sends on its own (triggers, profile hooks)
    Device,
}

/// A spec is one entry of a registry: the same spec is the same entry
impl PartialEq for CommandSpec {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for CommandSpec {}

impl std::hash::Hash for CommandSpec {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::ptr::hash(self, state);
    }
}

impl CommandSpec {
    const fn action(name: &'static str, action: KeyBindingAction, help: &'static str) -> Self {
        Self {
            name,
            args: &[],
            help,
            target: Target::Action(action),
            asks: Asks::Never,
            access: Access::Control,
            repeats: false,
        }
    }

    const fn build(
        name: &'static str,
        args: &'static [ArgSpec],
        build: fn(&App, &[ArgValue]) -> Result<Action, String>,
        help: &'static str,
    ) -> Self {
        Self {
            name,
            args,
            help,
            target: Target::Build(build),
            asks: Asks::Never,
            access: Access::Control,
            repeats: false,
        }
    }

    const fn query(
        name: &'static str,
        args: &'static [ArgSpec],
        query: QueryFn,
        help: &'static str,
    ) -> Self {
        Self {
            name,
            args,
            help,
            target: Target::Query(query),
            asks: Asks::Never,
            access: Access::Read,
            repeats: false,
        }
    }

    /// A popup for the user, a value for the others (MAX-283). Its arguments, all optional,
    /// are the query's: the popup shows everything
    const fn popup(
        name: &'static str,
        args: &'static [ArgSpec],
        action: KeyBindingAction,
        query: QueryFn,
        help: &'static str,
    ) -> Self {
        Self {
            name,
            args,
            help,
            target: Target::Popup { action, query },
            asks: Asks::Never,
            access: Access::Read,
            repeats: false,
        }
    }

    /// The same command, needing the user as `asks` says
    const fn asking(self, asks: Asks) -> Self {
        Self { asks, ..self }
    }

    /// The same command, reaching the device (`Access::Device`)
    const fn reaching_device(self) -> Self {
        Self {
            access: Access::Device,
            ..self
        }
    }

    /// The same command, only reading (`Access::Read`): it changes nothing but what is shown
    const fn reading(self) -> Self {
        Self {
            access: Access::Read,
            ..self
        }
    }

    /// The same command, its last argument taking every word left
    const fn repeating(self) -> Self {
        Self {
            repeats: true,
            ..self
        }
    }

    /// The argument the word at `index` is (from 0, after the name): the last one again past
    /// the end when it repeats
    pub fn arg_at(&self, index: usize) -> Option<&ArgSpec> {
        match self.args.get(index) {
            Some(arg) => Some(arg),
            None if self.repeats => self.args.last(),
            None => None,
        }
    }

    /// Runs without arguments: none, or all optional. Such a command is a keymap action too
    /// (MAX-239)
    pub fn runs_bare(&self) -> bool {
        self.args.iter().all(|arg| arg.optional)
    }

    /// What it asks of the user, for a client of a headless maxicom when `headless` (MAX-293):
    /// `quit` nothing there, as nobody could confirm it
    pub fn asks_in(&self, headless: bool) -> Asks {
        match self.name {
            "quit" if headless => Asks::Never,
            _ => self.asks,
        }
    }

    /// The name and its arguments, `<required>` and `[optional]`, for the help
    pub fn usage(&self) -> String {
        let mut usage = self.name.to_string();
        for arg in self.args {
            if arg.optional {
                usage.push_str(&format!(" [{}]", arg.name));
            } else {
                usage.push_str(&format!(" <{}>", arg.name));
            }
        }
        if self.repeats {
            usage.push_str("...");
        }
        usage
    }
}

/// A mark's letter, waited for as the next key when left out (MAX-164)
const MARK_LETTER: ArgSpec = ArgSpec {
    name: "letter",
    kind: ArgKind::Enum(build::MARK_LETTERS),
    optional: true,
};

/// A terminal's rows or columns, within the resize dialog's bounds (MAX-219)
const TERMINAL_SIZE: ArgKind = ArgKind::Int {
    min: 1,
    max: crate::overlays::resize::MAX_VALUE as i64,
    suggestions: &[],
};

const fn arg(name: &'static str, kind: ArgKind) -> ArgSpec {
    ArgSpec {
        name,
        kind,
        optional: false,
    }
}

/// A parsed command, its arguments checked against its spec
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    pub spec: &'static CommandSpec,
    pub args: Vec<ArgValue>,
    /// The named command of `[commands]` it runs as part of (MAX-301), for its errors
    pub named: Option<String>,
}

impl Invocation {
    /// The command as the user would type it (MAX-287), for the API's ask popup: its name and
    /// arguments, bytes with `send`'s escapes in quotes
    pub fn text(&self) -> String {
        let mut line = self.spec.name.to_string();
        for arg in &self.args {
            line.push(' ');
            match arg {
                ArgValue::Int(n) => line.push_str(&n.to_string()),
                ArgValue::Bool(on) => line.push_str(if *on { "on" } else { "off" }),
                ArgValue::Enum(word) => line.push_str(word),
                ArgValue::String(text) => line.push_str(&escape_word(text)),
                ArgValue::Path(path) => line.push_str(&escape_word(&path.to_string_lossy())),
                ArgValue::Address(address) => line.push_str(&escape_word(&address.to_string())),
                ArgValue::Bytes(bytes) => line.push_str(&format!("\"{}\"", value::escaped(bytes))),
            }
        }
        line
    }

    /// What it reaches (MAX-287): its spec's access, but `set answer-queries` reaches the
    /// device, maxicom then writing its answers to the device's queries on its own.
    /// `trigger add` reaches what its run does, which runs later as maxicom's own, `control`
    /// at least; `trigger remove` only maxicom's state (MAX-302)
    pub fn access(&self) -> Access {
        match (self.spec.name, self.args.as_slice()) {
            ("set", [ArgValue::Enum("answer-queries"), ..]) => Access::Device,
            ("trigger", [ArgValue::Enum("add"), _, _, ArgValue::String(run), ..]) => {
                // a run that doesn't parse is refused when built: the most, meanwhile
                let reached = parse(run).map(|run| run.iter().map(Invocation::access).max());
                match reached {
                    Ok(Some(access)) => access.max(Access::Control),
                    _ => Access::Device,
                }
            }
            ("trigger", [ArgValue::Enum("remove"), ..]) => Access::Control,
            _ => self.spec.access,
        }
    }

    /// Why it can't run without the user there, as its spec asks (MAX-165); none when it runs
    /// on its own. `headless` for a client of a headless maxicom (MAX-293)
    pub fn asks_user(&self, headless: bool) -> Option<&'static str> {
        match self.spec.asks_in(headless) {
            Asks::Never => None,
            Asks::Always => Some("it opens what the user answers: only the user runs it"),
            Asks::Bare if self.args.is_empty() => Some("it waits for a key: give its argument"),
            Asks::Bare => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    UnclosedQuote,
    BadEscape(String),
    UnknownCommand(String),
    MissingArgument {
        command: &'static str,
        name: &'static str,
    },
    TooManyArguments {
        command: &'static str,
        max: usize,
    },
    BadArgument {
        command: &'static str,
        index: usize,
        reason: String,
    },
    /// Refused when it ran: the link can't do it
    Failed {
        command: &'static str,
        reason: String,
    },
    /// A named command of `[commands]` given arguments (MAX-239)
    NamedWithArguments(String),
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnclosedQuote => write!(f, "unclosed quote"),
            Self::BadEscape(escape) => write!(f, "bad escape '{escape}'"),
            Self::UnknownCommand(name) => write!(f, "unknown command '{name}'"),
            Self::MissingArgument { command, name } => {
                write!(f, "{command}: missing argument <{name}>")
            }
            Self::TooManyArguments { command, max: 0 } => write!(f, "{command} takes no argument"),
            Self::TooManyArguments { command, max } => {
                write!(f, "{command} takes {max} argument(s) at most")
            }
            Self::BadArgument {
                command,
                index,
                reason,
            } => write!(f, "{command}: bad argument {index}: {reason}"),
            Self::Failed { command, reason } => write!(f, "{command}: {reason}"),
            Self::NamedWithArguments(name) => write!(f, "{name} takes no argument"),
        }
    }
}

impl std::error::Error for CommandError {}

/// The registry: every command the command line, the keys, the triggers and the profiles run.
///
/// A command is done, and its chain goes on (MAX-165), when:
///
/// | Command | Done when |
/// | --- | --- |
/// | `open` | the link opened; its failure, or no answer after twice the connect timeout, fails the chain |
/// | `sleep` | its time is up |
/// | `break` | the break ended |
/// | `mash` | its text came in; its timeout, a key typed or the link closing fails the chain |
/// | `wait-for`, `wait-for-ms` | one of its texts came in; its timeout, the link closing or a replay taking its place fails the chain |
/// | `send-file`, `upload`, `download` | the file went through; a stop on an error fails the chain, its toast saying why |
/// | `send`, `send-hex` | the bytes are written to the link, not when the device answers |
/// | `toggle-attach` | asked: the reopen's result comes as the link's own |
/// | every other | at once, its effect applied |
pub static COMMANDS: &[CommandSpec] = {
    use KeyBindingAction as A;
    &[
        CommandSpec::action("quit", A::Quit, "Quit maxicom").asking(Asks::Always),
        CommandSpec::action(
            "toggle-input-mode",
            A::SKInputMode,
            "Switch line / terminal mode",
        ),
        CommandSpec::action("toggle-local-echo", A::SKLocalEcho, "Toggle local echo"),
        CommandSpec::action("toggle-line-wrap", A::SKLineWrap, "Toggle line wrap"),
        CommandSpec::action("toggle-add-cr", A::SKAddCr, "Read a received LF as CR LF"),
        CommandSpec::action("toggle-add-lf", A::SKAddLf, "Read a received CR as CR LF"),
        CommandSpec::action(
            "toggle-display-timestamp",
            A::SKDisplayTimestamp,
            "Toggle timestamps",
        ),
        CommandSpec::action(
            "toggle-text-encoding",
            A::SKTextEncoding,
            "Cycle the text encoding",
        ),
        CommandSpec::action(
            "toggle-indent-wrap",
            A::SKIndentWrap,
            "Toggle indented wrap",
        ),
        CommandSpec::action(
            "toggle-display-mode",
            A::SKDisplayMode,
            "Cycle the display mode",
        ),
        CommandSpec::action(
            "toggle-display-raw",
            A::SKDisplayRaw,
            "Toggle the raw side view",
        ),
        CommandSpec::action(
            "screenshot-bytes",
            A::ScreenshotBytes,
            "Screenshot the terminal with its colors",
        )
        .asking(Asks::Always),
        CommandSpec::action(
            "screenshot-text",
            A::ScreenshotTxt,
            "Screenshot the terminal as plain text",
        )
        .asking(Asks::Always),
        CommandSpec::popup(
            "help",
            &[],
            A::Help,
            query::help,
            "Open the help: the keys by where they work, and the commands",
        ),
        CommandSpec::action("settings", A::Settings, "Open the settings").asking(Asks::Always),
        CommandSpec::action("record", A::Record, "Start / stop recording (text or full)")
            .asking(Asks::Always),
        CommandSpec::build(
            "record-start",
            &[
                arg("stream", ArgKind::Enum(build::RECORD_STREAMS)),
                ArgSpec {
                    name: "path",
                    kind: ArgKind::Path,
                    optional: true,
                },
            ],
            build::record_start,
            "Start recording, full (a folder) or text (path.log), without the dialog",
        ),
        CommandSpec::build("record-stop", &[], build::record_stop, "Stop recording"),
        CommandSpec::action("resize-dialog", A::ResizeDialog, "Set the terminal size")
            .asking(Asks::Always),
        CommandSpec::action(
            "auto-resize-remote",
            A::AutoResizeRemote,
            "Resize the remote to the emulator",
        )
        .reaching_device(),
        CommandSpec::action(
            "auto-resize-remote-line",
            A::AutoResizeRemoteLine,
            "Resize the remote to the line view width",
        )
        .reaching_device(),
        CommandSpec::action(
            "auto-resize-emulator",
            A::AutoResizeEmulator,
            "Resize the emulator to the view",
        ),
        CommandSpec::build(
            "resize",
            &[arg("rows", TERMINAL_SIZE), arg("cols", TERMINAL_SIZE)],
            build::resize,
            "Set the terminal size, as the resize dialog does",
        ),
        CommandSpec::action("link-settings", A::LinkSettings, "Open the link settings")
            .asking(Asks::Always),
        CommandSpec::action("enter-copy-mode", A::EnterCopyMode, "Enter copy mode")
            .asking(Asks::Always),
        CommandSpec::action("enter-search", A::EnterSearch, "Search the history")
            .asking(Asks::Always),
        CommandSpec::action(
            "enter-search-backward",
            A::EnterSearchBackward,
            "Search the history from the end",
        )
        .asking(Asks::Always),
        CommandSpec::action("scroll-up", A::ScrollUp, "Scroll up one line"),
        CommandSpec::action("scroll-down", A::ScrollDown, "Scroll down one line"),
        CommandSpec::action(
            "scroll-to-bottom",
            A::ScrollToBottom,
            "Scroll to the bottom",
        ),
        CommandSpec::action("scroll-to-top", A::ScrollToTop, "Scroll to the top"),
        CommandSpec::build(
            "scroll-to",
            &[arg(
                "line",
                ArgKind::Int {
                    min: 0,
                    max: i64::MAX,
                    suggestions: &[],
                },
            )],
            build::scroll_to,
            "Scroll to a line by its number, history-since's or rows-since's",
        ),
        CommandSpec::build(
            "select",
            &[arg("from", ArgKind::String), arg("to", ArgKind::String)],
            build::select,
            "Select in copy mode from line[:col] to line[:col], numbered as scroll-to's",
        ),
        CommandSpec::build(
            "select-clear",
            &[],
            build::select_clear,
            "Leave copy mode, its selection gone",
        ),
        CommandSpec::action("page-up", A::PageUp, "Scroll up one page"),
        CommandSpec::action("page-down", A::PageDown, "Scroll down one page"),
        CommandSpec::action("pan-right", A::PanRight, "Pan right"),
        CommandSpec::action("pan-left", A::PanLeft, "Pan left"),
        CommandSpec::action("pan-home", A::PanHome, "Pan to the line start"),
        CommandSpec::action("pan-end", A::PanEnd, "Pan to the line end"),
        CommandSpec::action("pan-side-right", A::PanSideRight, "Pan the side view right"),
        CommandSpec::action("pan-side-left", A::PanSideLeft, "Pan the side view left"),
        CommandSpec::action(
            "scroll-side-up",
            A::ScrollSideUp,
            "Scroll the side view up a line",
        ),
        CommandSpec::action(
            "scroll-side-down",
            A::ScrollSideDown,
            "Scroll the side view down a line",
        ),
        CommandSpec::action(
            "page-side-up",
            A::PageSideUp,
            "Scroll the side view up a page",
        ),
        CommandSpec::action(
            "page-side-down",
            A::PageSideDown,
            "Scroll the side view down a page",
        ),
        CommandSpec::action("side-grow", A::SideGrow, "Grow the side view by 1 %"),
        CommandSpec::action("side-shrink", A::SideShrink, "Shrink the side view by 1 %"),
        CommandSpec::action("side-grow-5", A::SideGrow5, "Grow the side view by 5 %"),
        CommandSpec::action(
            "side-shrink-5",
            A::SideShrink5,
            "Shrink the side view by 5 %",
        ),
        CommandSpec::action("clear", A::Clear, "Clear the view, the history a scroll up"),
        CommandSpec::action("clear-history", A::ClearHistory, "Clear the history"),
        CommandSpec::popup(
            "sessions",
            &[ArgSpec {
                name: "filter",
                kind: ArgKind::String,
                optional: true,
            }],
            A::Sessions,
            query::sessions,
            "Open the session backups; to a script, the sessions kept: sessions device:ttyUSB0 \
             since:2026-11",
        )
        .repeating(),
        CommandSpec::popup(
            "directory",
            &[],
            A::Directory,
            query::directory,
            "Open the directory: the serial ports to switch to",
        ),
        CommandSpec::action("exit-prefix", A::ExitPrefix, "Leave the prefix"),
        CommandSpec::action("toggle-attach", A::ToggleAttach, "Detach / attach the link")
            .reaching_device(),
        CommandSpec::action(
            "attach",
            A::Attach,
            "Attach the link, the chain waiting for it to open",
        )
        .reaching_device(),
        CommandSpec::action("detach", A::Detach, "Detach the link").reaching_device(),
        CommandSpec::action("reload-config", A::ReloadConfig, "Reload the config files"),
        CommandSpec::action(
            "redraw",
            A::Redraw,
            "Draw the whole screen again, to clear leftovers",
        ),
        CommandSpec::action("toggle-mouse", A::ToggleMouse, "Toggle mouse support"),
        CommandSpec::action("command-line", A::CommandLine, "Open the command line")
            .asking(Asks::Always),
        CommandSpec::action(
            "cancel",
            A::CancelCommands,
            "Stop the file transfer and queued commands",
        ),
        CommandSpec::action(
            "disconnect-clients",
            A::DisconnectClients,
            "Drop every API client: their commands stopped, their connections closed",
        ),
        CommandSpec::action(
            "toggle-triggers",
            A::ToggleTriggers,
            "Arm / disarm the triggers",
        )
        .reaching_device(),
        CommandSpec::popup(
            "triggers",
            &[],
            A::Triggers,
            query::triggers,
            "Open the triggers",
        ),
        CommandSpec::popup(
            "profiles",
            &[],
            A::Profiles,
            query::profiles,
            "Open the profiles",
        ),
        CommandSpec::action(
            "plot-freeze",
            A::PlotFreeze,
            "Freeze / unfreeze the plot, its data still collected",
        ),
        CommandSpec::action(
            "plot-next",
            A::PlotNext,
            "Show the next plot of plots.toml, the first after the last",
        ),
        CommandSpec::action(
            "plot-prev",
            A::PlotPrev,
            "Show the previous plot of plots.toml, the last before the first",
        ),
        CommandSpec::action(
            "dismiss-notification",
            A::DismissNotification,
            "Close the top notification",
        ),
        CommandSpec::action(
            "dismiss-notifications",
            A::DismissNotifications,
            "Close all the notifications",
        ),
        CommandSpec::popup(
            "notifications",
            &[
                ArgSpec {
                    name: "from",
                    kind: ArgKind::Int {
                        min: 0,
                        max: 100_000,
                        suggestions: &[],
                    },
                    optional: true,
                },
                ArgSpec {
                    name: "count",
                    kind: ArgKind::Int {
                        min: 1,
                        max: query::MAX_COUNT,
                        suggestions: &[],
                    },
                    optional: true,
                },
            ],
            A::Notifications,
            query::notifications,
            "Open the notifications said since the start, to read one again",
        ),
        CommandSpec::popup(
            "clients",
            &[],
            A::Clients,
            query::clients,
            "Open the API clients: d disconnects one",
        ),
        CommandSpec::popup(
            "marks",
            &[],
            A::Marks,
            query::marks,
            "Open the marks: a letter jumps to its mark",
        ),
        CommandSpec::action("prev-mark", A::PrevMark, "Go to the mark above"),
        CommandSpec::action("next-mark", A::NextMark, "Go to the mark below"),
        CommandSpec::build(
            "mark",
            &[MARK_LETTER],
            build::mark,
            "Mark a line; without a letter, waits for it (Enter: the first free one)",
        )
        .asking(Asks::Bare),
        CommandSpec::build(
            "jump-mark",
            &[MARK_LETTER],
            build::jump_mark,
            "Go to a mark; without a letter, waits for it",
        )
        .asking(Asks::Bare),
        CommandSpec::build(
            "delete-mark",
            &[arg("letter", ArgKind::Enum(build::MARK_LETTERS))],
            build::delete_mark,
            "Delete a mark",
        ),
        CommandSpec::build(
            "send",
            &[arg("text", ArgKind::Bytes)],
            build::send,
            "Send text, with escapes: \\r \\n \\t \\xNN",
        )
        .reaching_device(),
        CommandSpec::build(
            "send-line",
            &[arg("text", ArgKind::Bytes)],
            build::send_line,
            "Send text and the line ending (tx-eol), as Enter does in line mode",
        )
        .reaching_device(),
        CommandSpec::build(
            "send-hex",
            &[arg("bytes", ArgKind::Hex)],
            build::send,
            "Send bytes written in hex: 0d0a",
        )
        .reaching_device(),
        CommandSpec::build(
            "send-file",
            &[
                arg("path", ArgKind::Path),
                ArgSpec {
                    name: "line-delay-ms",
                    kind: ArgKind::Int {
                        min: 0,
                        max: 60_000,
                        suggestions: &[],
                    },
                    optional: true,
                },
            ],
            build::send_file,
            "Send a file at the baud rate, waiting after each line",
        )
        .reaching_device(),
        CommandSpec::build(
            "upload",
            &[
                arg("protocol", ArgKind::Enum(build::UPLOAD_PROTOCOLS)),
                arg("path", ArgKind::Path),
            ],
            build::upload,
            "Send a file with XMODEM or YMODEM to a receiver (loady, loadx, rx, rb)",
        )
        .reaching_device(),
        CommandSpec::build(
            "download",
            &[
                arg("protocol", ArgKind::Enum(build::DOWNLOAD_PROTOCOLS)),
                ArgSpec {
                    name: "path",
                    kind: ArgKind::Path,
                    optional: true,
                },
            ],
            build::download,
            "Receive files sent with XMODEM or YMODEM (sb, sx), into [transfers] dir or a path",
        )
        .reaching_device(),
        CommandSpec::build(
            "open",
            &[arg("address", ArgKind::Address)],
            build::open,
            "Switch to a saved link, a port (its settings kept), tcp:// or telnet://host:port or file://path",
        )
        .reaching_device(),
        CommandSpec::build(
            "link-save",
            &[ArgSpec {
                name: "name",
                kind: ArgKind::String,
                optional: true,
            }],
            build::link_save,
            "Save the link in use to links.toml, named after its address when no name is given",
        ),
        CommandSpec::build(
            "link-delete",
            &[arg("name", ArgKind::Link)],
            build::link_delete,
            "Delete a saved link from links.toml",
        ),
        CommandSpec::build(
            "session-name",
            &[ArgSpec {
                name: "text",
                kind: ArgKind::String,
                optional: true,
            }],
            build::session_name,
            "Name the running session, in quotes with spaces; no text takes the name away",
        ),
        CommandSpec::build(
            "replay",
            &[
                arg("path", ArgKind::Path),
                ArgSpec {
                    name: "delay-ms",
                    kind: ArgKind::Int {
                        min: 0,
                        max: 10_000,
                        suggestions: &[],
                    },
                    optional: true,
                },
            ],
            build::replay,
            "Replay a raw capture in place of the link, a buffer every delay",
        )
        .reaching_device(),
        CommandSpec::build(
            "replay-at",
            &[
                arg("session", ArgKind::String),
                arg(
                    "offset",
                    ArgKind::Int {
                        min: 0,
                        max: i64::MAX,
                        suggestions: &[],
                    },
                ),
            ],
            build::replay_at,
            "Replay a session up to a search hit: its line at <offset> last, nothing after",
        )
        .reaching_device(),
        CommandSpec::build(
            "replay-stop",
            &[],
            build::replay_stop,
            "Stop the replay, back to the link it replaced",
        )
        .reaching_device(),
        CommandSpec::build("replay-pause", &[], build::replay_pause, "Pause the replay"),
        CommandSpec::build(
            "replay-resume",
            &[],
            build::replay_resume,
            "Resume the paused replay",
        ),
        CommandSpec::build(
            "replay-speed",
            &[ArgSpec {
                name: "delay-ms",
                kind: ArgKind::Int {
                    min: 0,
                    max: 10_000,
                    suggestions: &[],
                },
                optional: false,
            }],
            build::replay_speed,
            "Set the replay's delay between two buffers",
        ),
        CommandSpec::build(
            "replay-restart",
            &[],
            build::replay_restart,
            "Play the replay again from the start, on a clean screen",
        ),
        CommandSpec::build(
            "sleep",
            &[arg(
                "ms",
                ArgKind::Int {
                    min: 1,
                    max: 60_000,
                    suggestions: &[],
                },
            )],
            build::pause_commands,
            "Pause the rest of the line, the screen stays live",
        ),
        CommandSpec::build(
            "dtr",
            &[arg("state", ArgKind::Bool)],
            build::dtr,
            "Set the DTR line: on or off",
        )
        .reaching_device(),
        CommandSpec::build(
            "rts",
            &[arg("state", ArgKind::Bool)],
            build::rts,
            "Set the RTS line: on or off",
        )
        .reaching_device(),
        CommandSpec::build(
            "break",
            &[ArgSpec {
                name: "ms",
                kind: ArgKind::Int {
                    min: 1,
                    max: 10_000,
                    suggestions: &[],
                },
                optional: true,
            }],
            build::line_break,
            "Hold the line in break, 250 ms by default",
        )
        .reaching_device(),
        CommandSpec::build(
            "baud",
            &[arg("rate", BAUD_RATE)],
            build::baud,
            "Set the baud rate",
        )
        .reaching_device(),
        CommandSpec::build(
            "framing",
            &[arg("framing", ArgKind::String)],
            build::framing,
            "Set data bits, parity and stop bits: 8N1",
        )
        .reaching_device(),
        CommandSpec::build(
            "set",
            &[
                arg("setting", ArgKind::Enum(build::SET_SETTINGS)),
                arg("value", ArgKind::SettingValue),
            ],
            build::set,
            "Set a setting to a value, as get names them: set line-wrap char, set mouse off",
        ),
        CommandSpec::build(
            "mode",
            &[arg("mode", ArgKind::Enum(&["line", "terminal"]))],
            build::mode,
            "Switch to line or terminal mode, nothing when it is so already",
        ),
        CommandSpec::build(
            "encoding",
            &[arg("encoding", ENCODING)],
            build::encoding,
            "Read the received bytes as utf8, ascii, cp437 or latin1",
        ),
        CommandSpec::query(
            "status",
            &[],
            query::status,
            "Show the link, its settings and what runs: the mode, the counts, the recording",
        ),
        CommandSpec::query(
            "get",
            &[ArgSpec {
                name: "setting",
                kind: ArgKind::Enum(&SettingKey::NAMES),
                optional: true,
            }],
            query::get,
            "Show a setting's value, or every setting's",
        ),
        CommandSpec::query(
            "history",
            &[
                ArgSpec {
                    name: "from",
                    kind: ArgKind::Int {
                        min: 0,
                        max: i64::MAX,
                        suggestions: &[],
                    },
                    optional: true,
                },
                ArgSpec {
                    name: "count",
                    kind: ArgKind::Int {
                        min: 1,
                        max: query::MAX_COUNT,
                        suggestions: &[],
                    },
                    optional: true,
                },
            ],
            query::history,
            "Show the last lines of the line mode history, skipping [from] newest",
        ),
        CommandSpec::query(
            "history-since",
            &[
                ArgSpec {
                    name: "line",
                    kind: ArgKind::Int {
                        min: 0,
                        max: i64::MAX,
                        suggestions: &[],
                    },
                    optional: false,
                },
                ArgSpec {
                    name: "count",
                    kind: ArgKind::Int {
                        min: 1,
                        max: query::MAX_COUNT,
                        suggestions: &[],
                    },
                    optional: true,
                },
            ],
            query::history_since,
            "Show the line mode history from line number <line> on",
        ),
        CommandSpec::query(
            "comment-list",
            &[],
            query::comment_list,
            "Show the comments: their line, who put them there, their text",
        ),
        CommandSpec::query(
            "partial-line",
            &[],
            query::partial_line,
            "Show the line mode line still coming in",
        ),
        CommandSpec::query(
            "history-size",
            &[],
            query::history_size,
            "Show how many lines the line mode history holds, and how many its cap and clears dropped",
        ),
        CommandSpec::query(
            "screen",
            &[ArgSpec {
                name: "format",
                kind: ArgKind::Enum(&["text", "colors"]),
                optional: true,
            }],
            query::screen,
            "Show the terminal's live screen as text, or with its colors as escapes",
        ),
        CommandSpec::query(
            "rows",
            &[
                ArgSpec {
                    name: "format",
                    kind: ArgKind::Enum(&["text", "colors"]),
                    optional: true,
                },
                ArgSpec {
                    name: "from",
                    kind: ArgKind::Int {
                        min: 0,
                        max: i64::MAX,
                        suggestions: &[],
                    },
                    optional: true,
                },
                ArgSpec {
                    name: "count",
                    kind: ArgKind::Int {
                        min: 1,
                        max: query::MAX_COUNT,
                        suggestions: &[],
                    },
                    optional: true,
                },
            ],
            query::rows,
            "Show the last terminal rows that scrolled up, skipping [from] newest",
        ),
        CommandSpec::query(
            "rows-since",
            &[
                ArgSpec {
                    name: "row",
                    kind: ArgKind::Int {
                        min: 0,
                        max: i64::MAX,
                        suggestions: &[],
                    },
                    optional: false,
                },
                ArgSpec {
                    name: "count",
                    kind: ArgKind::Int {
                        min: 1,
                        max: query::MAX_COUNT,
                        suggestions: &[],
                    },
                    optional: true,
                },
                ArgSpec {
                    name: "format",
                    kind: ArgKind::Enum(&["text", "colors"]),
                    optional: true,
                },
            ],
            query::rows_since,
            "Show the terminal rows that scrolled up from row number <row> on",
        ),
        CommandSpec::query(
            "cursor",
            &[],
            query::cursor,
            "Show the terminal cursor's row and column, from 0, and whether it shows",
        ),
        CommandSpec::query(
            "matches",
            &[
                arg("text", ArgKind::String),
                MATCH_MODE,
                MATCH_COUNT,
            ],
            query::matches,
            "Show where a text is found, any case, as a search finds it: line mode's lines, or \
             terminal mode's rows; the mode shown by default",
        ),
        CommandSpec::query(
            "matches-bytes",
            &[
                arg("hex", ArgKind::String),
                MATCH_MODE,
                MATCH_COUNT,
            ],
            query::matches_bytes,
            "Show where bytes written in hex (1b 5b) are found, as a search finds them",
        ),
        CommandSpec::query(
            "selection",
            &[],
            query::selection,
            "Show copy mode's selection: its ends as select takes them and its text",
        ),
        CommandSpec::query(
            "raw",
            &[
                ArgSpec {
                    name: "from",
                    kind: ArgKind::Int {
                        min: 0,
                        max: i64::MAX,
                        suggestions: &[],
                    },
                    optional: true,
                },
                ArgSpec {
                    name: "count",
                    kind: ArgKind::Int {
                        min: 1,
                        max: query::MAX_RAW,
                        suggestions: &[],
                    },
                    optional: true,
                },
            ],
            query::raw,
            "Show the last bytes received, skipping [from] newest",
        ),
        CommandSpec::query(
            "raw-since",
            &[
                ArgSpec {
                    name: "offset",
                    kind: ArgKind::Int {
                        min: 0,
                        max: i64::MAX,
                        suggestions: &[],
                    },
                    optional: false,
                },
                ArgSpec {
                    name: "count",
                    kind: ArgKind::Int {
                        min: 1,
                        max: query::MAX_RAW,
                        suggestions: &[],
                    },
                    optional: true,
                },
            ],
            query::raw_since,
            "Show the bytes received from <offset> on",
        ),
        CommandSpec::query(
            "raw-time",
            &[ArgSpec {
                name: "offset",
                kind: ArgKind::Int {
                    min: 0,
                    max: i64::MAX,
                    suggestions: &[],
                },
                optional: false,
            }],
            query::raw_time,
            "Show when the byte at <offset> came in",
        ),
        CommandSpec::query(
            "term-size",
            &[],
            query::term_size,
            "Show the terminal's rows and columns",
        ),
        CommandSpec::query(
            "commands",
            &[ArgSpec {
                name: "name",
                kind: ArgKind::Command,
                optional: true,
            }],
            query::commands,
            "List the commands, or show one's arguments and what it needs",
        ),
        CommandSpec::build(
            "work",
            &[
                arg("state", ArgKind::Enum(&["start", "done"])),
                ArgSpec {
                    name: "outcome",
                    kind: ArgKind::String,
                    optional: true,
                },
            ],
            build::work,
            "For an API client: shown at work until `work done`: work done warn \"2/3 passed\"",
        )
        .repeating()
        .reading(),
        CommandSpec::build(
            "narrate",
            &[arg("text", ArgKind::String)],
            build::narrate,
            "For an API client: what it is doing, in a banner over the view, until `narrate off`",
        )
        .repeating()
        .reading(),
        CommandSpec::build(
            "notify",
            &[
                arg("level", ArgKind::Enum(build::NOTIFY_LEVELS)),
                arg("text", ArgKind::String),
            ],
            build::notify,
            "Show a notification: notify warn \"power-cycle the board\"",
        ),
        CommandSpec::build(
            "comment",
            &[arg("text", ArgKind::String)],
            build::comment,
            "Comment under the last line received: comment \"memory test passed\"",
        )
        .repeating(),
        CommandSpec::build(
            "comment-at",
            &[
                arg(
                    "line",
                    ArgKind::Int {
                        min: 0,
                        max: i64::MAX,
                        suggestions: &[],
                    },
                ),
                arg("text", ArgKind::String),
            ],
            build::comment_at,
            "Comment under a line, by its number: comment-at 42 \"this one shows the bug\"",
        )
        .repeating(),
        CommandSpec::build(
            "comment-row",
            &[
                arg(
                    "row",
                    ArgKind::Int {
                        min: 0,
                        max: i64::MAX,
                        suggestions: &[],
                    },
                ),
                arg("text", ArgKind::String),
            ],
            build::comment_row,
            "Comment under a terminal row, by its number: comment-row 1200 \"reset here\"",
        )
        .repeating(),
        CommandSpec::build(
            "comments",
            &[arg("state", ArgKind::Enum(build::COMMENTS_STATES))],
            build::comments,
            "Show, hide, collapse, expand, toggle or clear all the comments: comments collapse",
        ),
        CommandSpec::build(
            "search",
            &[arg("text", ArgKind::String)],
            build::search,
            "Search the history for the text",
        )
        .asking(Asks::Always),
        CommandSpec::build(
            "screenshot",
            &[arg("name", ArgKind::Path)],
            build::screenshot,
            "Save the terminal to a file: .ans keeps the colors",
        ),
        CommandSpec::build(
            "mash",
            &[
                arg("text", ArgKind::Bytes),
                arg("until", ArgKind::Bytes),
                ArgSpec {
                    name: "every-ms",
                    kind: ArgKind::Int {
                        min: 10,
                        max: 10_000,
                        suggestions: &[],
                    },
                    optional: true,
                },
                ArgSpec {
                    name: "timeout-ms",
                    kind: ArgKind::Int {
                        min: 100,
                        max: 600_000,
                        suggestions: &[],
                    },
                    optional: true,
                },
            ],
            build::mash,
            "Send text every 50 ms until a text comes in, 15 s at most",
        )
        .reaching_device(),
        CommandSpec::build(
            "wait-for",
            &[arg("text", ArgKind::Bytes)],
            build::wait_for,
            "Wait for one of the texts to come in, 10 s at most: wait-for OK ERROR",
        )
        .repeating(),
        CommandSpec::build(
            "wait-for-ms",
            &[
                arg(
                    "ms",
                    ArgKind::Int {
                        min: 1,
                        max: 600_000,
                        suggestions: &[],
                    },
                ),
                arg("text", ArgKind::Bytes),
            ],
            build::wait_for_ms,
            "Wait for one of the texts to come in, that long at most",
        )
        .repeating(),
        CommandSpec::build(
            "wait-for-since",
            &[
                ArgSpec {
                    name: "offset",
                    kind: ArgKind::Int {
                        min: 0,
                        max: i64::MAX,
                        suggestions: &[],
                    },
                    optional: false,
                },
                arg(
                    "ms",
                    ArgKind::Int {
                        min: 1,
                        max: 600_000,
                        suggestions: &[],
                    },
                ),
                arg("text", ArgKind::Bytes),
            ],
            build::wait_for_since,
            "Wait for one of the texts from a byte offset on, that long at most",
        )
        .repeating(),
        CommandSpec::build(
            "search-sessions",
            &[arg("text", ArgKind::String)],
            build::search_sessions,
            "Search the session backups for a text, the oldest first: \
             search-sessions device:ttyUSB0 since:2026-11 brownout",
        )
        .repeating()
        .reading(),
        CommandSpec::build(
            "search-sessions-back",
            &[arg("text", ArgKind::String)],
            build::search_sessions_back,
            "Search the session backups for a text, the newest first",
        )
        .repeating()
        .reading(),
        CommandSpec::build(
            "search-sessions-page",
            &[
                arg("direction", ArgKind::Enum(&["forward", "backward"])),
                arg(
                    "from",
                    ArgKind::Int {
                        min: 0,
                        max: i64::MAX,
                        suggestions: &[],
                    },
                ),
                arg(
                    "count",
                    ArgKind::Int {
                        min: 1,
                        max: query::MAX_COUNT,
                        suggestions: &[],
                    },
                ),
                arg("text", ArgKind::String),
            ],
            build::search_sessions_page,
            "Search the session backups for a text, the hits from <from> on, <count> of them",
        )
        .repeating()
        .reading(),
        CommandSpec::build(
            "trigger",
            &[
                arg(
                    "state",
                    ArgKind::Enum(&["on", "off", "toggle", "reset", "add", "remove"]),
                ),
                ArgSpec {
                    name: "name",
                    kind: ArgKind::Trigger,
                    optional: true,
                },
                // `add`'s (MAX-302)
                ArgSpec {
                    name: "match",
                    kind: ArgKind::Bytes,
                    optional: true,
                },
                ArgSpec {
                    name: "run",
                    kind: ArgKind::String,
                    optional: true,
                },
                ArgSpec {
                    name: "option",
                    kind: ArgKind::Enum(build::TRIGGER_OPTIONS),
                    optional: true,
                },
            ],
            build::trigger,
            "Arm, disarm or toggle the triggers, or reset their counts; or the one named's. \
             add <name> <match> <run> [rearm|silent|disarmed|mark=<letter>]...: one until quit, \
             <run> one word, a command line in single quotes ('send x; notify info \"y\"'), \
             add needing the access its run needs (control for notify), not device; \
             remove <name>: one added, control access",
        )
        .reaching_device()
        .repeating(),
        CommandSpec::query(
            "event-log",
            &[
                ArgSpec {
                    name: "from",
                    kind: ArgKind::Int {
                        min: 0,
                        max: i64::MAX,
                        suggestions: &[],
                    },
                    optional: true,
                },
                EVENTS_COUNT,
                EVENT_KIND,
            ],
            query::event_log,
            "Show the last events, skipping [from] newest: event-log 0 20 link-lost trigger-fired",
        )
        .repeating(),
        CommandSpec::query(
            "event-log-since",
            &[
                ArgSpec {
                    name: "seq",
                    kind: ArgKind::Int {
                        min: 0,
                        max: i64::MAX,
                        suggestions: &[],
                    },
                    optional: false,
                },
                EVENTS_COUNT,
                EVENT_KIND,
            ],
            query::event_log_since,
            "Show the events after number <seq>, for a script that polls",
        )
        .repeating(),
        CommandSpec::query(
            "plots",
            &[],
            query::plots,
            "Show the plots of plots.toml, the one shown and each series' last value",
        ),
        CommandSpec::build(
            "plot",
            &[ArgSpec {
                name: "name",
                kind: ArgKind::Plot,
                optional: true,
            }],
            build::plot,
            "Show a plot of plots.toml by name, off, or the next one",
        ),
        CommandSpec::build(
            "profile",
            &[
                ArgSpec {
                    name: "action",
                    kind: ArgKind::Enum(&["load", "unload"]),
                    optional: true,
                },
                ArgSpec {
                    name: "name",
                    kind: ArgKind::Profile,
                    optional: true,
                },
            ],
            build::profile,
            "Lay a profile over the config, take one off, or alone show them",
        )
        .reaching_device(),
        CommandSpec::build(
            "flow",
            &[arg("flow", FLOW)],
            build::flow,
            "Set flow control: none, hw (RTS/CTS), sw (XON/XOFF)",
        )
        .reaching_device(),
    ]
};

pub fn find_by_name(name: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|spec| spec.name == name)
}

pub fn find_by_action(action: KeyBindingAction) -> Option<&'static CommandSpec> {
    if let KeyBindingAction::Command(spec) = action {
        return Some(spec);
    }
    COMMANDS.iter().find(|spec| match spec.target {
        Target::Action(a) | Target::Popup { action: a, .. } => a == action,
        Target::Build(_) | Target::Query(_) => false,
    })
}

/// A command line saved under a name in `[commands]` of `keymap.toml` (MAX-239), a command
/// of its own without arguments: its chain is parsed when the keymap loads
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedCommand {
    pub name: String,
    pub run: String,
    pub help: String,
    pub invocations: Vec<Invocation>,
}

impl NamedCommand {
    /// Its help, else its chain
    pub fn description(&self) -> &str {
        if self.help.is_empty() {
            &self.run
        } else {
            &self.help
        }
    }
}

/// A value to complete a word with, and its help line (a command's, none for a value)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub value: String,
    pub help: String,
}

/// What completes the word before the cursor: where the word starts in the line (in bytes), and
/// the candidates starting like it
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Completion {
    pub start: usize,
    pub candidates: Vec<Candidate>,
}

/// The names a completion offers: the triggers (MAX-6), this machine's saved links, first for
/// an address (MAX-185), the serial ports the system lists, for an address, the plots of
/// `plots.toml` (MAX-222), the profiles that are on and the ones laid (MAX-240), and the
/// commands of `[commands]`, among the command names (MAX-239)
#[derive(Debug, Clone, Copy, Default)]
pub struct Names<'a> {
    pub triggers: &'a [String],
    pub links: &'a [String],
    pub ports: &'a [String],
    pub plots: &'a [String],
    pub profiles: &'a [String],
    pub named: &'a [NamedCommand],
}

/// The completion of the last word of `before_cursor`, the line up to the cursor: the command
/// names (sorted) for a command's first word, else the values of the argument it is, from
/// `names`. None for a word already whole, nor for one with a quote or an escape
pub fn complete(before_cursor: &str, names: &Names) -> Completion {
    complete_in(COMMANDS, before_cursor, names)
}

fn complete_in(commands: &'static [CommandSpec], line: &str, names: &Names) -> Completion {
    let Names {
        triggers: trigger_names,
        links: link_names,
        ports,
        plots: plot_names,
        profiles: profile_names,
        named,
    } = *names;
    let Some(word) = last_word(line) else {
        return Completion::default();
    };
    let prefix = &line[word.start..];
    let mut candidates: Vec<Candidate> = match word.command {
        None => {
            let builtin = commands.iter().map(|spec| Candidate {
                value: spec.name.to_string(),
                help: spec.help.to_string(),
            });
            let named = named.iter().map(|command| Candidate {
                value: command.name.clone(),
                help: command.description().to_string(),
            });
            let mut candidates: Vec<_> = builtin
                .chain(named)
                .filter(|candidate| candidate.value.starts_with(prefix))
                .collect();
            candidates.sort_unstable_by(|a, b| a.value.cmp(&b.value));
            candidates
        }
        Some(name) => commands
            .iter()
            .find(|spec| spec.name == name)
            .and_then(|spec| spec.arg_at(word.index - 1))
            .map(|arg| match arg.kind {
                ArgKind::Path => path_candidates(prefix),
                ArgKind::Address => address_candidates(prefix, link_names, ports),
                ArgKind::Trigger => (trigger_names.iter())
                    .map(|name| escape_word(name))
                    .filter(|name| name.starts_with(prefix))
                    .collect(),
                ArgKind::Profile => (profile_names.iter())
                    .map(|name| escape_word(name))
                    .filter(|name| name.starts_with(prefix))
                    .collect(),
                ArgKind::Link => (link_names.iter())
                    .map(|name| escape_word(name))
                    .filter(|name| name.starts_with(prefix))
                    .collect(),
                ArgKind::Command => {
                    let mut names: Vec<String> = (commands.iter().map(|spec| spec.name))
                        .chain(named.iter().map(|command| command.name.as_str()))
                        .filter(|name| name.starts_with(prefix))
                        .map(String::from)
                        .collect();
                    names.sort_unstable();
                    names
                }
                // the values of the setting named before it (MAX-219)
                ArgKind::SettingValue => (word.previous.and_then(SettingKey::named))
                    .map_or(&[][..], SettingKey::values)
                    .iter()
                    .filter(|value| value.starts_with(prefix))
                    .map(|value| value.to_string())
                    .collect(),
                ArgKind::Plot => (plot_names.iter().map(String::as_str))
                    .chain(["off"])
                    .map(escape_word)
                    .filter(|name| name.starts_with(prefix))
                    .collect(),
                kind => kind
                    .candidates(prefix)
                    .into_iter()
                    .map(String::from)
                    .collect(),
            })
            .unwrap_or_default()
            .into_iter()
            .map(|value| Candidate {
                value,
                help: String::new(),
            })
            .collect(),
    };
    if let [only] = &candidates[..]
        && only.value == prefix
    {
        candidates.clear();
    }
    Completion {
        start: word.start,
        candidates,
    }
}

/// The entries of the folder `prefix` names (the current one when none, `~` the home folder)
/// starting like its last part, written as `prefix` with them: a folder with a `/` after it,
/// the characters the tokenizer splits on escaped. Hidden entries only for a part starting
/// with a `.`; the names that aren't UTF-8 or have other blanks than spaces are left out
fn path_candidates(prefix: &str) -> Vec<String> {
    let (folder, part) = prefix.split_at(prefix.rfind('/').map_or(0, |i| i + 1));
    let dir = match folder {
        "" => PathBuf::from("."),
        folder => expand_home(Path::new(folder)),
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut candidates: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let hidden = name.starts_with('.') && !part.starts_with('.');
            let blank = name.chars().any(|c| c.is_whitespace() && c != ' ');
            if !name.starts_with(part) || hidden || blank {
                return None;
            }
            // through a link to a folder too
            let slash = if entry.path().is_dir() { "/" } else { "" };
            Some(format!("{folder}{}{slash}", escape_word(&name)))
        })
        .collect();
    candidates.sort_unstable();
    candidates
}

/// An address's completion (MAX-168): the saved links' names (MAX-185), the `tcp://`,
/// `telnet://` and `file://` schemes and the serial ports starting like it, then the disk's
/// entries for a path being typed. After `file://`, the paths only; after a TCP scheme, nothing
/// (no host is known)
fn address_candidates(prefix: &str, link_names: &[String], ports: &[String]) -> Vec<String> {
    if let Some(path) = prefix.strip_prefix("file://") {
        return (path_candidates(path).into_iter())
            .map(|path| format!("file://{path}"))
            .collect();
    }
    let tcp_schemes = Protocol::ALL.map(|protocol| format!("{}://", protocol.scheme()));
    if tcp_schemes.iter().any(|scheme| prefix.starts_with(scheme)) {
        return Vec::new();
    }
    let schemes = tcp_schemes.into_iter().chain(["file://".to_string()]);
    let mut candidates: Vec<String> = (link_names.iter().map(|name| escape_word(name)))
        .chain(schemes)
        .chain(ports.iter().map(|port| escape_word(port)))
        .filter(|candidate| candidate.starts_with(prefix))
        .collect();
    if prefix.contains('/') {
        for path in path_candidates(prefix) {
            if !candidates.contains(&path) {
                candidates.push(path);
            }
        }
    }
    candidates
}

/// `text` as one word for the tokenizer: its spaces, quotes, `;` and `\` escaped
fn escape_word(text: &str) -> String {
    let mut word = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, ' ' | '"' | '\'' | ';' | '\\') {
            word.push('\\');
        }
        word.push(c);
    }
    word
}

/// The last word of a line, as the tokenizer splits it
struct LastWord<'a> {
    start: usize,
    /// Its place in its command, `0` the command's name
    index: usize,
    /// Its command's name, when it isn't the name
    command: Option<&'a str>,
    /// The word before it in its command, when it isn't the name
    previous: Option<&'a str>,
}

/// None when the word has a quote or an escape: it isn't text a candidate starts like
fn last_word(line: &str) -> Option<LastWord<'_>> {
    let mut start = 0;
    let mut index = 0;
    let mut in_word = false;
    let mut command = None;
    let mut previous = None;
    let mut quote = None;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if let Some(open) = quote {
            if c == open {
                quote = None;
            } else if c == '\\' && open == '"' {
                escaped = true;
            }
            continue;
        }
        match c {
            ';' => {
                index = 0;
                in_word = false;
                command = None;
                previous = None;
                start = i + 1;
            }
            c if c.is_whitespace() => {
                if in_word {
                    if index == 0 {
                        command = Some(&line[start..i]);
                    } else {
                        previous = Some(&line[start..i]);
                    }
                    index += 1;
                    in_word = false;
                }
                start = i + c.len_utf8();
            }
            c => {
                if !in_word {
                    in_word = true;
                    start = i;
                }
                match c {
                    '\\' => escaped = true,
                    '\'' | '"' => quote = Some(c),
                    _ => {}
                }
            }
        }
    }
    let word = &line[start..];
    if quote.is_some() || escaped || word.contains(['\\', '\'', '"']) {
        return None;
    }
    Some(LastWord {
        start,
        index,
        command,
        previous,
    })
}

/// Parses a command line: commands chained with `;`, each checked against the registry
pub fn parse(line: &str) -> Result<Vec<Invocation>, CommandError> {
    parse_with(line, &[])
}

/// The same, a command of `named` (`[commands]`, MAX-239) run as its chain's commands
pub fn parse_with(line: &str, named: &[NamedCommand]) -> Result<Vec<Invocation>, CommandError> {
    let mut invocations = Vec::new();
    for words in tokenizer::split(line, is_path_word)? {
        match invocation(&words) {
            Err(CommandError::UnknownCommand(name)) => {
                let command = (named.iter().find(|command| command.name == name))
                    .ok_or(CommandError::UnknownCommand(name))?;
                if words.len() > 1 {
                    return Err(CommandError::NamedWithArguments(command.name.clone()));
                }
                invocations.extend(command.invocations.iter().cloned());
            }
            other => invocations.push(other?),
        }
    }
    Ok(invocations)
}

/// The next word of a command, after `words`, is a path or an address: its `\` stays as is
fn is_path_word(words: &[Word]) -> bool {
    let Some((name, args)) = words.split_first() else {
        return false;
    };
    std::str::from_utf8(name)
        .ok()
        .and_then(find_by_name)
        .and_then(|spec| spec.arg_at(args.len()))
        .is_some_and(|arg| matches!(arg.kind, ArgKind::Path | ArgKind::Address))
}

fn invocation(words: &[Word]) -> Result<Invocation, CommandError> {
    let (name, rest) = words
        .split_first()
        .expect("the tokenizer drops empty commands");
    let spec = std::str::from_utf8(name)
        .ok()
        .and_then(find_by_name)
        .ok_or_else(|| CommandError::UnknownCommand(String::from_utf8_lossy(name).into()))?;
    Ok(Invocation {
        spec,
        args: parse_args(spec, rest)?,
        named: None,
    })
}

/// How many events `event-log` gives at most (MAX-288)
const EVENTS_COUNT: ArgSpec = ArgSpec {
    name: "count",
    kind: ArgKind::Int {
        min: 1,
        max: query::MAX_EVENTS,
        suggestions: &[],
    },
    optional: true,
};

/// The kinds `event-log` keeps, every one when none is named (MAX-288)
const EVENT_KIND: ArgSpec = ArgSpec {
    name: "kind",
    kind: ArgKind::Enum(&crate::event::KINDS),
    optional: true,
};

/// `matches`' mode: line mode's lines or terminal mode's rows (MAX-306)
const MATCH_MODE: ArgSpec = ArgSpec {
    name: "mode",
    kind: ArgKind::Enum(&["line", "terminal"]),
    optional: true,
};

/// How many matches `matches` gives at most, the newest (MAX-306)
const MATCH_COUNT: ArgSpec = ArgSpec {
    name: "count",
    kind: ArgKind::Int {
        min: 1,
        max: query::MAX_COUNT,
        suggestions: &[],
    },
    optional: true,
};

fn parse_args(spec: &'static CommandSpec, words: &[Word]) -> Result<Vec<ArgValue>, CommandError> {
    if words.len() > spec.args.len() && !spec.repeats {
        return Err(CommandError::TooManyArguments {
            command: spec.name,
            max: spec.args.len(),
        });
    }
    let mut args = Vec::with_capacity(words.len());
    for index in 0..words.len().max(spec.args.len()) {
        let Some(arg) = spec.arg_at(index) else {
            break;
        };
        match words.get(index) {
            Some(word) => {
                let value = arg
                    .kind
                    .parse(word)
                    .map_err(|reason| CommandError::BadArgument {
                        command: spec.name,
                        index: index + 1,
                        reason,
                    })?;
                args.push(value);
            }
            None if arg.optional => break,
            None => {
                return Err(CommandError::MissingArgument {
                    command: spec.name,
                    name: arg.name,
                });
            }
        }
    }
    Ok(args)
}

impl ArgKind {
    fn parse(self, word: &[u8]) -> Result<ArgValue, String> {
        if self == Self::Bytes {
            return Ok(ArgValue::Bytes(word.to_vec()));
        }
        let text = std::str::from_utf8(word).map_err(|_| "not valid UTF-8".to_string())?;
        match self {
            Self::Int { min, max, .. } => {
                let n: i64 = text
                    .parse()
                    .map_err(|_| format!("'{text}' is not a number"))?;
                if !(min..=max).contains(&n) {
                    return Err(format!("{n} is out of {min}..={max}"));
                }
                Ok(ArgValue::Int(n))
            }
            Self::Bool => match text {
                "on" | "true" | "1" => Ok(ArgValue::Bool(true)),
                "off" | "false" | "0" => Ok(ArgValue::Bool(false)),
                _ => Err(format!("'{text}' is not on/true/1 or off/false/0")),
            },
            Self::Enum(values) => values
                .iter()
                .find(|value| **value == text)
                .map(|value| ArgValue::Enum(value))
                .ok_or_else(|| format!("'{text}' is not one of {}", values.join(", "))),
            Self::String
            | Self::Trigger
            | Self::Link
            | Self::Plot
            | Self::Profile
            | Self::Command
            | Self::SettingValue => Ok(ArgValue::String(text.to_string())),
            Self::Path => Ok(ArgValue::Path(PathBuf::from(text))),
            Self::Address => text.parse().map(ArgValue::Address),
            Self::Hex => parse_hex(text).map(ArgValue::Bytes),
            Self::Bytes => unreachable!("bytes aren't text"),
        }
    }

    /// Its name in `commands`' description of an argument (MAX-283)
    pub fn name(self) -> &'static str {
        match self {
            Self::Int { .. } => "int",
            Self::Bool => "bool",
            Self::Enum(_) => "enum",
            Self::String => "string",
            Self::Path => "path",
            Self::Address => "address",
            Self::Hex => "hex",
            Self::Bytes => "bytes",
            Self::Trigger => "trigger",
            Self::Link => "link",
            Self::Plot => "plot",
            Self::Profile => "profile",
            Self::Command => "command",
            Self::SettingValue => "setting-value",
        }
    }

    /// The values starting with `prefix` to complete this argument with
    pub fn candidates(self, prefix: &str) -> Vec<&'static str> {
        let values: &[&str] = match self {
            Self::Int { suggestions, .. } => suggestions,
            Self::Bool => &["on", "off"],
            Self::Enum(values) => values,
            // paths and addresses complete from the disk, in `path_candidates` and
            // `address_candidates`, triggers and saved links from their names
            Self::String
            | Self::Path
            | Self::Address
            | Self::Hex
            | Self::Bytes
            | Self::Trigger
            | Self::Link
            | Self::Plot
            | Self::Profile
            | Self::Command
            | Self::SettingValue => &[],
        };
        values
            .iter()
            .copied()
            .filter(|value| value.starts_with(prefix))
            .collect()
    }
}

/// Hex digits to bytes, no spaces between them: `0d0a`
fn parse_hex(text: &str) -> Result<Vec<u8>, String> {
    let digits = text.as_bytes();
    if let Some(&bad) = digits.iter().find(|byte| !byte.is_ascii_hexdigit()) {
        return Err(format!("'{}' is not a hex digit", bad.escape_ascii()));
    }
    if digits.is_empty() {
        return Err("no hex digits".to_string());
    }
    if !digits.len().is_multiple_of(2) {
        return Err("odd number of hex digits".to_string());
    }
    Ok(digits
        .chunks(2)
        .map(|pair| {
            let hex = std::str::from_utf8(pair).expect("ASCII hex digits");
            u8::from_str_radix(hex, 16).expect("two hex digits")
        })
        .collect())
}

#[cfg(test)]
#[path = "tests/commands.rs"]
mod tests;
