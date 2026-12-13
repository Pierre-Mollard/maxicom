//! Events (MAX-165): what happens in the session without anyone asking at that moment, the
//! link lost, a transfer done, a session restored, published with `App::emit`: the user's toast
//! and the notification history, and the API's subscribers (MAX-284), who get it as JSON
//! from the log. A result answers an action instead (`commands::report`). Each event says its
//! own note, so its wording lives here and every listener reads the same
use std::collections::VecDeque;

use jiff::Timestamp;
use serde::{Serialize, Serializer};

use crate::{
    capture::MAX_QUEUED,
    commands::{Origin, report::Note},
    link::{LinkKind, serial::FlowControl},
    notification::ToastLevel,
    overlays::sessions,
};

/// Something that happened in the session on its own, with what its note says. In JSON its
/// kind's name (`link-opened`) and its fields (MAX-284)
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Event {
    /// The link opened, `label` its name or address; `cause` who asked for this open, none for
    /// a retry or the start
    LinkOpened {
        label: String,
        how: Opened,
        #[serde(skip_serializing_if = "Option::is_none")]
        cause: Option<Cause>,
    },
    /// The link opened while another program holds it too (a server taking several clients)
    LinkShared { label: String, holder: String },
    /// The link didn't open at start, or after a replay, `error` why; `cause` who stopped the
    /// replay
    LinkNotOpened {
        error: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        cause: Option<Cause>,
    },
    /// A detached link didn't attach again, `error` why; `cause` who asked
    ReattachFailed {
        error: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        cause: Option<Cause>,
    },
    /// The link closed under a read or a write, `link` its kind, `reason` the error that
    /// closed it when it isn't a plain close
    LinkLost {
        #[serde(serialize_with = "kind_word")]
        link: LinkKind,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// The link was quiet for its inactivity timeout and got detached
    LinkIdle { secs: u64 },
    /// A write failed, the link kept: said once until it writes again
    WriteFailed {
        #[serde(serialize_with = "kind_word")]
        link: LinkKind,
        error: String,
    },
    /// A read failed with an error nothing handles: the loop ends
    ReadFailed {
        #[serde(serialize_with = "kind_word")]
        link: LinkKind,
        error: String,
    },
    /// A break failed at its end
    BreakFailed { error: String },
    /// The far end said something wrong (an RFC 2217 server's answer)
    LinkWarning { text: String },
    /// A file sent, `protocol` the one it went with, none for a raw send
    Sent {
        name: String,
        size: u64,
        protocol: Option<&'static str>,
    },
    /// A file of a download came in, named as it comes (a YMODEM batch)
    FileReceived { name: String, size: u64 },
    /// A download ended with no file: the sender sent none
    NothingReceived,
    /// A download ended with its one file, in `folder`
    ReceivedFile {
        name: String,
        size: u64,
        folder: String,
    },
    /// A download ended with `count` files of `size` bytes in all, in `folder`
    ReceivedFiles {
        count: usize,
        size: u64,
        folder: String,
    },
    /// A transfer stopped before its end: its `direction` (`send`, `receive`) and file, how far
    /// a send got, the partial file a download keeps, `why`. Cancelled by someone (`cause`,
    /// silent: they were told), `why` is `cancelled`
    TransferStopped {
        direction: &'static str,
        name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        percent: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        kept: Option<String>,
        why: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        cause: Option<Cause>,
    },
    /// A trigger's text came in and its command line runs; a silent one says nothing
    TriggerFired {
        name: String,
        run: String,
        silent: bool,
    },
    /// Bytes the terminal doesn't handle came in: the kinds most seen with their counts, and
    /// how many kinds more
    Unhandled {
        kinds: Vec<(String, usize)>,
        more: usize,
    },
    /// The device copied to the user's clipboard (OSC 52), `base64_len` long as it sent it
    DeviceCopied { base64_len: usize },
    /// The device answered like a shell (a terminal query) in line mode: `key` switches to
    /// terminal mode, for its line editing and history
    ShellSeen { key: String },
    /// A replay read its whole file
    ReplayFinished,
    /// The session folder was full: its `removed` oldest sessions removed, `size` bytes, the
    /// newest of them from the day `up_to` (`2026-10-12`)
    SessionsPruned {
        removed: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        up_to: Option<String>,
        size: u64,
    },
    /// The session backup didn't start, `error` why: the app runs on without it
    BackupOff { error: String },
    /// The session backup passed `sessions.max_size`, `size` bytes: a new one started on the
    /// same link, the full one pruned as the others (MAX-317)
    SessionRolled { size: u64 },
    /// The thread writing the session backup and the recording falls behind (MAX-321): stuck on
    /// a disk that doesn't answer, or too much to write. What it can't hold isn't saved
    CapturesBehind,
    /// That thread caught up, `lost` bytes received meanwhile not saved (MAX-321)
    CapturesCaughtUp { lost: u64 },
    /// A past session restored into the history, `span` when it ran
    SessionRestored { span: String },
    /// A past session not restored, `error` why
    RestoreFailed { error: String },
    /// Too much came in while the restore dialog asked: no restore
    RestoreOverflowed,
    /// A recording stopped: by someone (`cause`, silent: they were told), or a full one when
    /// the device it records changed (no cause)
    RecordingStopped {
        #[serde(skip_serializing_if = "Option::is_none")]
        cause: Option<Cause>,
    },
    /// A group of sessions loaded (MAX-202): `sessions` asked, `unreadable` of them not read,
    /// `kept` with lines still in line mode's history of `lines`, whether line mode misses
    /// anything (`line_cut`), and whether terminal mode, with its `terminal_rows`, does
    GroupLoaded {
        sessions: usize,
        unreadable: usize,
        kept: usize,
        lines: usize,
        line_cut: bool,
        terminal_rows: usize,
        terminal_cut: bool,
    },
    /// A config file read with something wrong in it: at start, on a reload, a profile laid,
    /// `links.toml`, a key no one can reach, a hook that doesn't parse
    ConfigWarning { text: String },
    /// The device's clipboard copy (OSC 52) didn't make it to the clipboard, `error` why
    DeviceCopyFailed { error: String },
    /// The screen is too small for a part of the layout: `text` says which
    ScreenWarning { text: String },
    // what reaches the device or the link (MAX-284), silent: the one who did it was told by
    // its result. An action names its `cause`; what comes of it later (`open-failed`,
    // `mash-done`) doesn't, as `link-opened`
    /// Line settings set: the baud rate, the framing (`8N1`) and the flow control
    LineSettings {
        baud: u32,
        framing: String,
        flow: FlowControl,
        cause: Cause,
    },
    /// A control line set, `line` DTR or RTS
    LineLevel {
        line: &'static str,
        on: bool,
        cause: Cause,
    },
    /// A break started, held `ms` long
    BreakSent { ms: u64, cause: Cause },
    /// The link detached by hand
    LinkDetached { cause: Cause },
    /// The link opening, `label` the one opened (`open`, the directory, an attach): what it
    /// gives comes as its own event
    LinkOpening { label: String, cause: Cause },
    /// A setting changed, `setting` its name as `get` and `set` know it, `value` what `get`
    /// gives now
    SettingChanged {
        setting: &'static str,
        value: SettingValue,
        cause: Cause,
    },
    /// An `open` (or a pick in the directory) failed: `error` says why, naming what it tried;
    /// `back` the link it went back to, none before the first pick; `cause` who asked
    OpenFailed {
        error: String,
        back: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        cause: Option<Cause>,
    },
    /// A replay in place of the link: a file, or a group of `sessions` loaded at once, `path`
    /// the newest's
    ReplayStarted {
        path: String,
        sessions: usize,
        cause: Cause,
    },
    /// The replay stopped: the live link it set aside opens again, said by `link-opening`
    ReplayStopped { cause: Cause },
    /// The replay paused, resumed, restarted or its delay set (`delay_ms`)
    ReplayControl {
        control: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        delay_ms: Option<u64>,
        cause: Cause,
    },
    /// A file transfer started, `direction` send or receive: a protocol's waits for the other
    /// side, its end comes as its own event
    TransferStarted {
        direction: &'static str,
        name: String,
        size: Option<u64>,
        protocol: Option<&'static str>,
        cause: Cause,
    },
    /// A mash started: its text sent again and again until `until` comes in
    MashStarted { until: String, cause: Cause },
    /// The mash's text came in: it ended
    MashDone { until: String },
    /// The mash ended before its text came in, `why`
    MashStopped { why: String },
    // the session's own actions (MAX-288 step 2), silent as the ones above
    /// A recording started, `stream` `text` or `full`
    RecordingStarted { stream: &'static str, cause: Cause },
    /// Triggers armed or disarmed: `armed` the names armed after
    TriggersArmed { armed: Vec<String>, cause: Cause },
    /// The counts of the trigger `name`, or of every trigger, back to zero
    TriggersReset {
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        cause: Cause,
    },
    /// A trigger added at runtime (`trigger add`), or one of that name replaced, `armed` or not
    TriggerAdded {
        name: String,
        armed: bool,
        cause: Cause,
    },
    /// A trigger added at runtime removed
    TriggerRemoved { name: String, cause: Cause },
    /// A comment put after the byte at `offset` (an offset of `raw-since`)
    CommentAdded {
        offset: u64,
        text: String,
        cause: Cause,
    },
    /// Every comment taken away, `count` of them
    CommentsCleared { count: usize, cause: Cause },
    /// A link saved in `links.toml`
    LinkSaved { name: String, cause: Cause },
    /// A saved link deleted from `links.toml`
    LinkDeleted { name: String, cause: Cause },
    /// The session backup named, none when its name was taken away
    SessionNamed { name: Option<String>, cause: Cause },
    /// The profile stack laid: by a command, or by the link opened (`link`)
    ProfilesLaid { profiles: Vec<String>, cause: Cause },
    /// A client at work, or done
    Work { at_work: bool, cause: Cause },
    /// A client's narration, none when it ended
    Narrate { text: Option<String>, cause: Cause },
    /// The config files read again and applied: `settings` the ones it changed, each said by
    /// its `setting-changed` (cause `config`) before
    ConfigReloaded { settings: Vec<String>, cause: Cause },
    // what the device or the window set of the terminal (MAX-288 step 4), silent, no cause
    /// A switch of the terminal turned on or off, `mode` its name
    TerminalMode { mode: &'static str, on: bool },
    /// The title the device set, none when it cleared it
    Title {
        #[serde(skip_serializing_if = "Option::is_none")]
        title: Option<String>,
    },
    /// The terminal's size changed: by the window, the auto size, a `resize`, a restore
    TermSize { rows: u16, cols: u16 },
    /// The popup shown now by its name, none when it closed (MAX-288): silent, no cause
    Popup {
        #[serde(skip_serializing_if = "Option::is_none")]
        popup: Option<&'static str>,
    },
}

/// A setting's value in an event (MAX-284): on or off, or its word
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum SettingValue {
    /// an on/off setting
    On(bool),
    /// the others: a config word, a plot's name
    Word(String),
}

/// Who did what an event says (MAX-284): its origin's kind as `status` names it, with the
/// trigger's or the profile hook's name
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cause {
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

impl Cause {
    /// The link itself, not an origin: what an open sets on its own (the DTR and RTS levels
    /// of its line)
    pub fn link() -> Self {
        Self {
            kind: "link",
            name: None,
        }
    }

    /// The config files, not an origin: what a reload sets from them (MAX-288)
    pub fn config() -> Self {
        Self {
            kind: "config",
            name: None,
        }
    }
}

impl From<&Origin> for Cause {
    fn from(origin: &Origin) -> Self {
        Self {
            kind: origin.kind(),
            name: origin.name().map(str::to_string),
        }
    }
}

/// How the link came to open, as its note says it
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Opened {
    /// At start
    Connected,
    /// Attached again, or reopened after it was lost
    Reconnected,
    /// Switched to, by `open` or the directory
    Switched,
}

/// Every event's kind, as `kind()` names it: what a subscriber may ask for (MAX-284)
pub const KINDS: [&str; 66] = [
    "link-opened",
    "link-shared",
    "link-not-opened",
    "reattach-failed",
    "link-lost",
    "link-idle",
    "write-failed",
    "read-failed",
    "break-failed",
    "link-warning",
    "sent",
    "file-received",
    "nothing-received",
    "received-file",
    "received-files",
    "transfer-stopped",
    "trigger-fired",
    "unhandled",
    "device-copied",
    "shell-seen",
    "replay-finished",
    "sessions-pruned",
    "backup-off",
    "session-rolled",
    "captures-behind",
    "captures-caught-up",
    "session-restored",
    "restore-failed",
    "restore-overflowed",
    "recording-stopped",
    "group-loaded",
    "config-warning",
    "device-copy-failed",
    "screen-warning",
    "line-settings",
    "line-level",
    "break-sent",
    "link-detached",
    "link-opening",
    "setting-changed",
    "open-failed",
    "replay-started",
    "replay-stopped",
    "replay-control",
    "transfer-started",
    "mash-started",
    "mash-done",
    "mash-stopped",
    "recording-started",
    "triggers-armed",
    "triggers-reset",
    "trigger-added",
    "trigger-removed",
    "comment-added",
    "comments-cleared",
    "link-saved",
    "link-deleted",
    "session-named",
    "profiles-laid",
    "work",
    "narrate",
    "config-reloaded",
    "terminal-mode",
    "title",
    "term-size",
    "popup",
];

impl Event {
    /// Its kind's name, the same as in its JSON
    pub fn kind(&self) -> &'static str {
        match self {
            Self::LinkOpened { .. } => "link-opened",
            Self::LinkShared { .. } => "link-shared",
            Self::LinkNotOpened { .. } => "link-not-opened",
            Self::ReattachFailed { .. } => "reattach-failed",
            Self::LinkLost { .. } => "link-lost",
            Self::LinkIdle { .. } => "link-idle",
            Self::WriteFailed { .. } => "write-failed",
            Self::ReadFailed { .. } => "read-failed",
            Self::BreakFailed { .. } => "break-failed",
            Self::LinkWarning { .. } => "link-warning",
            Self::Sent { .. } => "sent",
            Self::FileReceived { .. } => "file-received",
            Self::NothingReceived => "nothing-received",
            Self::ReceivedFile { .. } => "received-file",
            Self::ReceivedFiles { .. } => "received-files",
            Self::TransferStopped { .. } => "transfer-stopped",
            Self::TriggerFired { .. } => "trigger-fired",
            Self::Unhandled { .. } => "unhandled",
            Self::DeviceCopied { .. } => "device-copied",
            Self::ShellSeen { .. } => "shell-seen",
            Self::ReplayFinished => "replay-finished",
            Self::SessionsPruned { .. } => "sessions-pruned",
            Self::BackupOff { .. } => "backup-off",
            Self::SessionRolled { .. } => "session-rolled",
            Self::CapturesBehind => "captures-behind",
            Self::CapturesCaughtUp { .. } => "captures-caught-up",
            Self::SessionRestored { .. } => "session-restored",
            Self::RestoreFailed { .. } => "restore-failed",
            Self::RestoreOverflowed => "restore-overflowed",
            Self::RecordingStopped { .. } => "recording-stopped",
            Self::GroupLoaded { .. } => "group-loaded",
            Self::ConfigWarning { .. } => "config-warning",
            Self::DeviceCopyFailed { .. } => "device-copy-failed",
            Self::ScreenWarning { .. } => "screen-warning",
            Self::LineSettings { .. } => "line-settings",
            Self::LineLevel { .. } => "line-level",
            Self::BreakSent { .. } => "break-sent",
            Self::LinkDetached { .. } => "link-detached",
            Self::LinkOpening { .. } => "link-opening",
            Self::SettingChanged { .. } => "setting-changed",
            Self::OpenFailed { .. } => "open-failed",
            Self::ReplayStarted { .. } => "replay-started",
            Self::ReplayStopped { .. } => "replay-stopped",
            Self::ReplayControl { .. } => "replay-control",
            Self::TransferStarted { .. } => "transfer-started",
            Self::MashStarted { .. } => "mash-started",
            Self::MashDone { .. } => "mash-done",
            Self::MashStopped { .. } => "mash-stopped",
            Self::RecordingStarted { .. } => "recording-started",
            Self::TriggersArmed { .. } => "triggers-armed",
            Self::TriggersReset { .. } => "triggers-reset",
            Self::TriggerAdded { .. } => "trigger-added",
            Self::TriggerRemoved { .. } => "trigger-removed",
            Self::CommentAdded { .. } => "comment-added",
            Self::CommentsCleared { .. } => "comments-cleared",
            Self::LinkSaved { .. } => "link-saved",
            Self::LinkDeleted { .. } => "link-deleted",
            Self::SessionNamed { .. } => "session-named",
            Self::ProfilesLaid { .. } => "profiles-laid",
            Self::Work { .. } => "work",
            Self::Narrate { .. } => "narrate",
            Self::ConfigReloaded { .. } => "config-reloaded",
            Self::TerminalMode { .. } => "terminal-mode",
            Self::Title { .. } => "title",
            Self::TermSize { .. } => "term-size",
            Self::Popup { .. } => "popup",
        }
    }

    /// What the user is shown: the level, the box (the link's or the transfer's for what
    /// follows on from its last message, MAX-228) and the text; none for a silent one
    pub fn note(&self) -> Option<Note> {
        let link = |level, text: String| Note::new(level, text).in_slot("link");
        let transfer = |level, text: String| Note::new(level, text).in_slot("transfer");
        let note = match self {
            Self::LinkOpened { label, how, .. } => {
                let done = match how {
                    Opened::Connected => "Connected to",
                    Opened::Reconnected => "Reconnected to",
                    Opened::Switched => "Opened",
                };
                link(ToastLevel::Success, format!("{done} {label}"))
            }
            // in a box of its own, as the link's box says it opened right after (MAX-186)
            Self::LinkShared { label, holder } => {
                Note::warn(format!("{label} is open in {holder} too"))
            }
            Self::LinkNotOpened { error, .. } => link(ToastLevel::Warn, error.clone()),
            Self::ReattachFailed { error, .. } => {
                link(ToastLevel::Error, format!("Failed to reattach: {error}"))
            }
            Self::LinkLost { link: kind, .. } => {
                link(ToastLevel::Warn, format!("{} lost", kind.name()))
            }
            Self::LinkIdle { secs } => link(
                ToastLevel::Warn,
                format!("Device idle for {secs}s: port detached"),
            ),
            Self::WriteFailed { link: kind, error } => {
                link(ToastLevel::Error, format!("{}: {error}", kind.name()))
            }
            Self::ReadFailed { link: kind, error } => link(
                ToastLevel::Error,
                format!("{} read error: {error}", kind.name()),
            ),
            Self::BreakFailed { error } => Note::new(ToastLevel::Error, format!("break: {error}")),
            Self::LinkWarning { text } => Note::warn(text.clone()),
            Self::Sent {
                name,
                size,
                protocol,
            } => {
                let protocol = protocol.map(|p| format!(", {p}")).unwrap_or_default();
                transfer(
                    ToastLevel::Success,
                    format!("Sent {name} ({size} bytes{protocol})"),
                )
            }
            // by name as they come: the folder is said once, at the end (MAX-228)
            Self::FileReceived { name, size } => transfer(
                ToastLevel::Success,
                format!("Received {name} ({size} bytes)"),
            ),
            Self::NothingReceived => transfer(
                ToastLevel::Info,
                "Nothing received: the sender sent no file".to_string(),
            ),
            Self::ReceivedFile { name, size, folder } => transfer(
                ToastLevel::Success,
                format!("Received {name} ({size} bytes) into {folder}"),
            ),
            Self::ReceivedFiles {
                count,
                size,
                folder,
            } => transfer(
                ToastLevel::Success,
                format!("Received {count} files ({size} bytes) into {folder}"),
            ),
            Self::TransferStopped {
                name,
                percent,
                kept,
                why,
                cause: None,
                ..
            } => {
                let stopped = match (percent, kept) {
                    (Some(percent), _) => format!("Stopped sending {name} at {percent}%"),
                    (None, Some(kept)) => format!("Stopped receiving {name}, kept as {kept}"),
                    (None, None) => "Stopped receiving".to_string(),
                };
                transfer(ToastLevel::Error, format!("{stopped}: {why}"))
            }
            // a silent one leaves it to its command line (`notify`, MAX-228)
            Self::TriggerFired { name, run, silent } => {
                return (!silent).then(|| Note::info(format!("Trigger {name}: {run}")));
            }
            // in a box of its own, its counts going on while it shows (`App::unhandled`)
            Self::Unhandled { kinds, more } => {
                let mut parts: Vec<String> = (kinds.iter())
                    .map(|(label, count)| match count {
                        1 => label.clone(),
                        _ => format!("{label} ×{count}"),
                    })
                    .collect();
                match more {
                    0 => {}
                    1 => parts.push("1 more kind".to_string()),
                    more => parts.push(format!("{more} more kinds")),
                }
                Note::info(format!("Unhandled: {}", parts.join(", "))).in_slot("unhandled")
            }
            // said every time, `notify_copy` or not, as the user didn't ask for it (MAX-275)
            Self::DeviceCopied { base64_len } => {
                let bytes = base64_len / 4 * 3;
                let text = format!("The device copied about {bytes} bytes to your clipboard");
                Note::info(text).in_slot("copy")
            }
            Self::ShellSeen { key } => Note::info(format!(
                "The device looks like a shell (it sent a terminal query): {key} switches to \
                 terminal mode for its line editing and history"
            ))
            .in_slot("shell"),
            Self::ReplayFinished => Note::info("Replay finished"),
            Self::SessionsPruned {
                removed,
                up_to,
                size,
            } => {
                let what = match removed {
                    1 => "the oldest session".to_string(),
                    n => format!("the {n} oldest sessions"),
                };
                let up_to = (up_to.as_ref())
                    .map(|day| format!("up to {day}, "))
                    .unwrap_or_default();
                Note::info(format!(
                    "Session folder full: removed {what} ({up_to}{})",
                    sessions::size(*size)
                ))
            }
            Self::BackupOff { error } => Note::warn(format!("Session backup off: {error}")),
            Self::SessionRolled { size } => Note::info(format!(
                "Session backup past {}: a new session started",
                sessions::size(*size)
            )),
            Self::CapturesBehind => Note::warn(format!(
                "The disk doesn't keep up: the captures wait in memory, past {} what comes in \
                 isn't saved",
                sessions::size(MAX_QUEUED)
            )),
            Self::CapturesCaughtUp { lost: 0 } => Note::info("The captures are written again"),
            Self::CapturesCaughtUp { lost } => Note::warn(format!(
                "The captures are written again: {} received meanwhile weren't saved",
                sessions::size(*lost)
            )),
            Self::SessionRestored { span } => Note::info(format!("Restored the session of {span}")),
            Self::RestoreFailed { error } => Note::warn(format!("Session not restored: {error}")),
            Self::RestoreOverflowed => {
                Note::warn("Session not restored: too much data came in while asking")
            }
            Self::RecordingStopped { cause: None } => {
                Note::warn("Full recording stopped: the device changed")
            }
            Self::GroupLoaded {
                sessions,
                unreadable,
                kept,
                lines,
                line_cut,
                terminal_rows,
                terminal_cut,
            } => {
                let count = sessions::sessions(*sessions);
                let mut message = if !line_cut {
                    format!("Loaded {count}")
                } else if kept == sessions {
                    format!(
                        "Loaded {count} without the start of the oldest: line mode holds {lines} lines"
                    )
                } else {
                    format!("Loaded the last {kept} of {count}: line mode holds {lines} lines")
                };
                if *unreadable > 0 {
                    message.push_str(&format!(", {unreadable} unreadable"));
                }
                if *terminal_cut {
                    message.push_str(&format!(
                        ". Terminal mode keeps the last {terminal_rows} rows"
                    ));
                    if !line_cut {
                        message.push_str(", line mode has them all");
                    }
                }
                // a warning when line mode misses something too
                match *line_cut || *unreadable > 0 {
                    true => Note::warn(message),
                    false => Note::info(message),
                }
            }
            Self::ConfigWarning { text } | Self::ScreenWarning { text } => Note::warn(text.clone()),
            Self::DeviceCopyFailed { error } => {
                Note::new(ToastLevel::Error, format!("Clipboard error: {error}")).in_slot("copy")
            }
            Self::LineSettings { .. }
            | Self::LineLevel { .. }
            | Self::BreakSent { .. }
            | Self::LinkDetached { .. }
            | Self::LinkOpening { .. }
            | Self::SettingChanged { .. }
            | Self::OpenFailed { .. }
            | Self::ReplayStarted { .. }
            | Self::ReplayStopped { .. }
            | Self::ReplayControl { .. }
            | Self::TransferStarted { .. }
            | Self::MashStarted { .. }
            | Self::MashDone { .. }
            | Self::MashStopped { .. }
            | Self::RecordingStopped { cause: Some(_) }
            | Self::TransferStopped { cause: Some(_), .. }
            | Self::RecordingStarted { .. }
            | Self::TriggersArmed { .. }
            | Self::TriggersReset { .. }
            | Self::TriggerAdded { .. }
            | Self::TriggerRemoved { .. }
            | Self::CommentAdded { .. }
            | Self::CommentsCleared { .. }
            | Self::LinkSaved { .. }
            | Self::LinkDeleted { .. }
            | Self::SessionNamed { .. }
            | Self::ProfilesLaid { .. }
            | Self::Work { .. }
            | Self::Narrate { .. }
            | Self::ConfigReloaded { .. }
            | Self::TerminalMode { .. }
            | Self::Title { .. }
            | Self::TermSize { .. }
            | Self::Popup { .. } => return None,
        };
        Some(note)
    }
}

/// An event as the log keeps it: its number, counted from 1 since the start, and its time
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logged {
    pub seq: u64,
    pub time: Timestamp,
    pub event: Event,
}

/// The last events emitted (MAX-284), for the API's subscribers: a client that comes back asks
/// from the last number it saw
#[derive(Debug, Default)]
pub struct EventLog {
    events: VecDeque<Logged>,
    last: u64,
}

/// The events the log keeps
const LOG_SIZE: usize = 1000;

impl EventLog {
    pub fn push(&mut self, event: Event) {
        self.last += 1;
        if self.events.len() == LOG_SIZE {
            self.events.pop_front();
        }
        self.events.push_back(Logged {
            seq: self.last,
            time: Timestamp::now(),
            event,
        });
    }

    /// The number of the last event, 0 before the first
    pub fn last(&self) -> u64 {
        self.last
    }

    /// The number of the oldest event kept: past `last` when none is
    pub fn oldest(&self) -> u64 {
        self.events
            .front()
            .map_or(self.last + 1, |logged| logged.seq)
    }

    /// The events kept after number `seq`, oldest first
    pub fn after(&self, seq: u64) -> impl Iterator<Item = &Logged> {
        let skip = seq.saturating_sub(self.oldest().saturating_sub(1));
        self.events
            .iter()
            .skip(usize::try_from(skip).unwrap_or(usize::MAX))
    }
}

/// A link's kind in an event as `status` gives it (MAX-288): `serial`, `tcp` or `replay`
fn kind_word<S: Serializer>(kind: &LinkKind, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(kind.word())
}

#[cfg(test)]
#[path = "tests/event.rs"]
mod tests;
