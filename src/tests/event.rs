use super::*;

/// MAX-165 (E1): each link event says the note the user saw before events: the same level,
/// box and words; the shared link and a break's failure in no box, the link's others in the
/// link's box.
/// How: one event of each kind.
#[test]
fn link_events_say_their_notes() {
    let link = |level, text: &str| Note::new(level, text).in_slot("link");
    let label = "/dev/ttyUSB0".to_string();
    let opened = |how| Event::LinkOpened {
        label: label.clone(),
        how,
        cause: None,
    };
    let cases = [
        (
            opened(Opened::Connected),
            link(ToastLevel::Success, "Connected to /dev/ttyUSB0"),
        ),
        (
            opened(Opened::Reconnected),
            link(ToastLevel::Success, "Reconnected to /dev/ttyUSB0"),
        ),
        (
            opened(Opened::Switched),
            link(ToastLevel::Success, "Opened /dev/ttyUSB0"),
        ),
        (
            Event::LinkShared {
                label: "host:23".to_string(),
                holder: "minicom".to_string(),
            },
            Note::warn("host:23 is open in minicom too"),
        ),
        (
            Event::LinkNotOpened {
                error: "no such port".to_string(),
                cause: None,
            },
            link(ToastLevel::Warn, "no such port"),
        ),
        (
            Event::ReattachFailed {
                error: "busy".to_string(),
                cause: Some(Cause::from(&Origin::Input)),
            },
            link(ToastLevel::Error, "Failed to reattach: busy"),
        ),
        (
            Event::LinkLost {
                link: LinkKind::Serial,
                reason: Some("EIO".to_string()),
            },
            link(ToastLevel::Warn, "Serial port lost"),
        ),
        (
            Event::LinkIdle { secs: 30 },
            link(ToastLevel::Warn, "Device idle for 30s: port detached"),
        ),
        (
            Event::WriteFailed {
                link: LinkKind::Serial,
                error: "EIO".to_string(),
            },
            link(ToastLevel::Error, "Serial port: EIO"),
        ),
        (
            Event::ReadFailed {
                link: LinkKind::Tcp(crate::link::Protocol::Raw),
                error: "EIO".to_string(),
            },
            link(ToastLevel::Error, "TCP connection read error: EIO"),
        ),
        (
            Event::BreakFailed {
                error: "EIO".to_string(),
            },
            Note::new(ToastLevel::Error, "break: EIO"),
        ),
        (
            Event::LinkWarning {
                text: "rate not taken".to_string(),
            },
            Note::warn("rate not taken"),
        ),
    ];
    for (event, note) in cases {
        assert_eq!(event.note(), Some(note), "{event:?}");
    }
}

/// MAX-165 (E2): the transfer, trigger, terminal and replay events say the notes the user saw
/// before events, a silent trigger none; the transfer's in its box, the unhandled bytes, the
/// device's copy and the shell hint each in theirs. MAX-288: a stopped transfer's note is
/// built from its fields, a cancelled one (with its cause) has none.
/// How: one event of each kind, a stopped send, download with and without its partial file,
/// and a cancelled send.
#[test]
fn session_events_say_their_notes() {
    let transfer = |level, text: &str| Some(Note::new(level, text).in_slot("transfer"));
    let stopped = |percent: Option<u64>, kept: Option<&str>, cause| Event::TransferStopped {
        direction: if percent.is_some() { "send" } else { "receive" },
        name: "fw.bin".to_string(),
        percent,
        kept: kept.map(str::to_string),
        why: "the link closed".to_string(),
        cause,
    };
    let fired = |silent| Event::TriggerFired {
        name: "uboot".to_string(),
        run: "send ' '".to_string(),
        silent,
    };
    let cases = [
        (
            Event::Sent {
                name: "fw.bin".to_string(),
                size: 10,
                protocol: Some("YMODEM"),
            },
            transfer(ToastLevel::Success, "Sent fw.bin (10 bytes, YMODEM)"),
        ),
        (
            Event::Sent {
                name: "fw.bin".to_string(),
                size: 10,
                protocol: None,
            },
            transfer(ToastLevel::Success, "Sent fw.bin (10 bytes)"),
        ),
        (
            Event::FileReceived {
                name: "a.txt".to_string(),
                size: 3,
            },
            transfer(ToastLevel::Success, "Received a.txt (3 bytes)"),
        ),
        (
            Event::NothingReceived,
            transfer(
                ToastLevel::Info,
                "Nothing received: the sender sent no file",
            ),
        ),
        (
            Event::ReceivedFile {
                name: "a.txt".to_string(),
                size: 3,
                folder: "/tmp".to_string(),
            },
            transfer(ToastLevel::Success, "Received a.txt (3 bytes) into /tmp"),
        ),
        (
            Event::ReceivedFiles {
                count: 2,
                size: 7,
                folder: "/tmp".to_string(),
            },
            transfer(ToastLevel::Success, "Received 2 files (7 bytes) into /tmp"),
        ),
        (
            stopped(Some(40), None, None),
            transfer(
                ToastLevel::Error,
                "Stopped sending fw.bin at 40%: the link closed",
            ),
        ),
        (
            stopped(None, Some("/tmp/fw.bin.part"), None),
            transfer(
                ToastLevel::Error,
                "Stopped receiving fw.bin, kept as /tmp/fw.bin.part: the link closed",
            ),
        ),
        (
            stopped(None, None, None),
            transfer(ToastLevel::Error, "Stopped receiving: the link closed"),
        ),
        (
            stopped(Some(40), None, Some(Cause::from(&Origin::Input))),
            None,
        ),
        (fired(false), Some(Note::info("Trigger uboot: send ' '"))),
        (fired(true), None),
        (
            Event::Unhandled {
                kinds: vec![("NUL".to_string(), 9), ("CSI ?2026h".to_string(), 1)],
                more: 1,
            },
            Some(Note::info("Unhandled: NUL ×9, CSI ?2026h, 1 more kind").in_slot("unhandled")),
        ),
        (
            Event::DeviceCopied { base64_len: 8 },
            Some(Note::info("The device copied about 6 bytes to your clipboard").in_slot("copy")),
        ),
        (
            Event::ShellSeen {
                key: "Ctrl-a m".to_string(),
            },
            Some(
                Note::info(
                    "The device looks like a shell (it sent a terminal query): Ctrl-a m \
                     switches to terminal mode for its line editing and history",
                )
                .in_slot("shell"),
            ),
        ),
        (Event::ReplayFinished, Some(Note::info("Replay finished"))),
    ];
    for (event, note) in cases {
        assert_eq!(event.note(), note, "{event:?}");
    }
}

/// MAX-165 (E3): the capture events say the notes the user saw before events; a group load
/// warns only when line mode misses something too. MAX-288: the pruning's and the group's
/// notes are built from their fields.
/// How: one event of each kind, the group's whole, cut in terminal mode, missing the oldest's
/// start, missing sessions with one unreadable.
#[test]
fn capture_events_say_their_notes() {
    let group = |kept, line_cut, unreadable, terminal_cut| Event::GroupLoaded {
        sessions: 3,
        unreadable,
        kept,
        lines: 500,
        line_cut,
        terminal_rows: 1000,
        terminal_cut,
    };
    let cases = [
        (
            Event::SessionsPruned {
                removed: 1,
                up_to: None,
                size: 1024,
            },
            Note::info("Session folder full: removed the oldest session (1.0KB)"),
        ),
        (
            Event::BackupOff {
                error: "no cache folder".to_string(),
            },
            Note::warn("Session backup off: no cache folder"),
        ),
        (
            Event::SessionRolled { size: 5 << 30 },
            Note::info("Session backup past 5.0GB: a new session started"),
        ),
        (
            Event::CapturesBehind,
            Note::warn(
                "The disk doesn't keep up: the captures wait in memory, past 32MB what comes \
                 in isn't saved",
            ),
        ),
        (
            Event::CapturesCaughtUp { lost: 0 },
            Note::info("The captures are written again"),
        ),
        (
            Event::CapturesCaughtUp { lost: 2048 },
            Note::warn("The captures are written again: 2.0KB received meanwhile weren't saved"),
        ),
        (
            Event::SessionRestored {
                span: "today 10:00-10:05".to_string(),
            },
            Note::info("Restored the session of today 10:00-10:05"),
        ),
        (
            Event::RestoreFailed {
                error: "not a complete session".to_string(),
            },
            Note::warn("Session not restored: not a complete session"),
        ),
        (
            Event::RestoreOverflowed,
            Note::warn("Session not restored: too much data came in while asking"),
        ),
        (
            Event::RecordingStopped { cause: None },
            Note::warn("Full recording stopped: the device changed"),
        ),
        (group(3, false, 0, false), Note::info("Loaded 3 sessions")),
        (
            group(3, false, 0, true),
            Note::info(
                "Loaded 3 sessions. Terminal mode keeps the last 1000 rows, line mode has them all",
            ),
        ),
        (
            group(3, true, 0, false),
            Note::warn(
                "Loaded 3 sessions without the start of the oldest: line mode holds 500 lines",
            ),
        ),
        (
            group(2, true, 1, true),
            Note::warn(
                "Loaded the last 2 of 3 sessions: line mode holds 500 lines, 1 unreadable. \
                 Terminal mode keeps the last 1000 rows",
            ),
        ),
    ];
    for (event, note) in cases {
        assert_eq!(event.note(), Some(note), "{event:?}");
    }
}

/// MAX-165 (E4): the config, clipboard and screen events say the notes the user saw before
/// events; the device's failed copy in the copy's box.
/// How: one event of each kind.
#[test]
fn config_and_screen_events_say_their_notes() {
    let cases = [
        (
            Event::ConfigWarning {
                text: "Keymap: unreachable Ctrl-a x".to_string(),
            },
            Note::warn("Keymap: unreachable Ctrl-a x"),
        ),
        (
            Event::DeviceCopyFailed {
                error: "no terminal".to_string(),
            },
            Note::new(ToastLevel::Error, "Clipboard error: no terminal").in_slot("copy"),
        ),
        (
            Event::ScreenWarning {
                text: "Terminal window too small (20x5). Minimum is 40x10".to_string(),
            },
            Note::warn("Terminal window too small (20x5). Minimum is 40x10"),
        ),
    ];
    for (event, note) in cases {
        assert_eq!(event.note(), Some(note), "{event:?}");
    }
}

/// One event of each kind, for the JSON tests (MAX-284): a new kind must be added here
fn one_of_each() -> Vec<Event> {
    let text = || "x".to_string();
    let cause = || Cause::from(&Origin::Input);
    vec![
        Event::LinkOpened {
            label: text(),
            how: Opened::Switched,
            cause: Some(cause()),
        },
        Event::LinkShared {
            label: text(),
            holder: text(),
        },
        Event::LinkNotOpened {
            error: text(),
            cause: None,
        },
        Event::ReattachFailed {
            error: text(),
            cause: Some(cause()),
        },
        Event::LinkLost {
            link: LinkKind::Serial,
            reason: None,
        },
        Event::LinkIdle { secs: 5 },
        Event::WriteFailed {
            link: LinkKind::Serial,
            error: text(),
        },
        Event::ReadFailed {
            link: LinkKind::Serial,
            error: text(),
        },
        Event::BreakFailed { error: text() },
        Event::LinkWarning { text: text() },
        Event::Sent {
            name: text(),
            size: 1,
            protocol: Some("xmodem"),
        },
        Event::FileReceived {
            name: text(),
            size: 1,
        },
        Event::NothingReceived,
        Event::ReceivedFile {
            name: text(),
            size: 1,
            folder: text(),
        },
        Event::ReceivedFiles {
            count: 2,
            size: 1,
            folder: text(),
        },
        Event::TransferStopped {
            direction: "send",
            name: text(),
            percent: Some(40),
            kept: None,
            why: text(),
            cause: None,
        },
        Event::TriggerFired {
            name: text(),
            run: text(),
            silent: false,
        },
        Event::Unhandled {
            kinds: vec![(text(), 2)],
            more: 0,
        },
        Event::DeviceCopied { base64_len: 8 },
        Event::ShellSeen { key: text() },
        Event::ReplayFinished,
        Event::SessionsPruned {
            removed: 2,
            up_to: Some(text()),
            size: 1,
        },
        Event::BackupOff { error: text() },
        Event::SessionRolled { size: 1 },
        Event::CapturesBehind,
        Event::CapturesCaughtUp { lost: 1 },
        Event::SessionRestored { span: text() },
        Event::RestoreFailed { error: text() },
        Event::RestoreOverflowed,
        Event::RecordingStopped { cause: None },
        Event::GroupLoaded {
            sessions: 3,
            unreadable: 0,
            kept: 3,
            lines: 9,
            line_cut: false,
            terminal_rows: 9,
            terminal_cut: false,
        },
        Event::ConfigWarning { text: text() },
        Event::DeviceCopyFailed { error: text() },
        Event::ScreenWarning { text: text() },
        Event::LineSettings {
            baud: 9600,
            framing: "8N1".to_string(),
            flow: FlowControl::RtsCts,
            cause: Cause::from(&Origin::Input),
        },
        Event::LineLevel {
            line: "dtr",
            on: false,
            cause: Cause::from(&Origin::Input),
        },
        Event::BreakSent {
            ms: 250,
            cause: Cause::from(&Origin::Input),
        },
        Event::LinkDetached {
            cause: Cause::from(&Origin::Input),
        },
        Event::LinkOpening {
            label: text(),
            cause: Cause::from(&Origin::Input),
        },
        Event::SettingChanged {
            setting: "local-echo",
            value: SettingValue::On(true),
            cause: Cause::from(&Origin::Input),
        },
        Event::OpenFailed {
            error: text(),
            back: Some(text()),
            cause: Some(cause()),
        },
        Event::ReplayStarted {
            path: text(),
            sessions: 1,
            cause: Cause::from(&Origin::Input),
        },
        Event::ReplayStopped {
            cause: Cause::from(&Origin::Input),
        },
        Event::ReplayControl {
            control: "delay",
            delay_ms: Some(20),
            cause: Cause::from(&Origin::Input),
        },
        Event::TransferStarted {
            direction: "send",
            name: text(),
            size: Some(3),
            protocol: Some("ymodem"),
            cause: Cause::from(&Origin::Input),
        },
        Event::MashStarted {
            until: text(),
            cause: Cause::from(&Origin::Input),
        },
        Event::MashDone { until: text() },
        Event::MashStopped { why: text() },
        Event::RecordingStarted {
            stream: "full",
            cause: cause(),
        },
        Event::TriggersArmed {
            armed: vec![text()],
            cause: cause(),
        },
        Event::TriggersReset {
            name: None,
            cause: cause(),
        },
        Event::TriggerAdded {
            name: text(),
            armed: true,
            cause: cause(),
        },
        Event::TriggerRemoved {
            name: text(),
            cause: cause(),
        },
        Event::CommentAdded {
            offset: 4,
            text: text(),
            cause: cause(),
        },
        Event::CommentsCleared {
            count: 2,
            cause: cause(),
        },
        Event::LinkSaved {
            name: text(),
            cause: cause(),
        },
        Event::LinkDeleted {
            name: text(),
            cause: cause(),
        },
        Event::SessionNamed {
            name: Some(text()),
            cause: cause(),
        },
        Event::ProfilesLaid {
            profiles: vec![text()],
            cause: Cause::link(),
        },
        Event::Work {
            at_work: true,
            cause: cause(),
        },
        Event::Narrate {
            text: Some(text()),
            cause: cause(),
        },
        Event::ConfigReloaded {
            settings: vec![text()],
            cause: cause(),
        },
        Event::TerminalMode {
            mode: "cursor-keys",
            on: true,
        },
        Event::Title { title: None },
        Event::TermSize { rows: 24, cols: 80 },
        Event::Popup {
            popup: Some("restore"),
        },
    ]
}

/// MAX-284 (step 2c): what reaches the device or the link is silent, whoever did it: its
/// result told them; so are the session's actions of MAX-288 step 2, and a recording stopped
/// by someone. In JSON an action's cause is the origin's kind as `status` says it, with
/// the trigger's or the hook's name, or `link` for what an open sets itself; the line
/// settings' framing as written (`8N1`), the flow as a config word; a setting's value as
/// `get` gives it, on/off or a word; a replay's delay only for `delay`.
/// How: each such kind from `one_of_each`, then a few with a cause or a value of each sort.
#[test]
fn device_actions_are_silent_with_their_cause() {
    let events = one_of_each();
    let actions = &events[KINDS
        .iter()
        .position(|kind| *kind == "line-settings")
        .unwrap()..];
    assert_eq!(actions.len(), 32);
    for event in actions {
        assert_eq!(event.note(), None, "{event:?}");
    }
    // MAX-288 (step 2): a recording stopped by someone is silent, as they were told; when the
    // device changed it says so
    let stopped = |cause| Event::RecordingStopped { cause };
    assert_eq!(stopped(Some(Cause::from(&Origin::Input))).note(), None);
    assert!(stopped(None).note().is_some());
    let json = |event: &Event| serde_json::to_value(event).unwrap();
    assert_eq!(
        json(&actions[0]),
        serde_json::json!({
            "kind": "line-settings", "baud": 9600, "framing": "8N1", "flow": "rtscts",
            "cause": {"kind": "input"}
        })
    );
    let level = Event::LineLevel {
        line: "rts",
        on: true,
        cause: Cause::link(),
    };
    assert_eq!(json(&level)["cause"], serde_json::json!({"kind": "link"}));
    let mode = Event::SettingChanged {
        setting: "mode",
        value: SettingValue::Word("terminal".to_string()),
        cause: Cause::from(&Origin::Trigger("boot".to_string())),
    };
    assert_eq!(
        json(&mode),
        serde_json::json!({
            "kind": "setting-changed", "setting": "mode", "value": "terminal",
            "cause": {"kind": "trigger", "name": "boot"}
        })
    );
    let echo = json(&actions[5]);
    assert_eq!(
        (&echo["value"], &echo["cause"]["kind"]),
        (&serde_json::json!(true), &serde_json::json!("input"))
    );
    let hook = Event::ReplayControl {
        control: "pause",
        delay_ms: None,
        cause: Cause::from(&Origin::Profile("on_load")),
    };
    assert_eq!(
        json(&hook),
        serde_json::json!({
            "kind": "replay-control", "control": "pause",
            "cause": {"kind": "profile", "name": "on_load"}
        })
    );
    let failed = Event::OpenFailed {
        error: "no such port".to_string(),
        back: None,
        cause: None,
    };
    assert_eq!(
        json(&failed),
        serde_json::json!({"kind": "open-failed", "error": "no such port", "back": null})
    );
}

/// MAX-284 (step 2b): every event's kind is named once in `KINDS`, the same as its JSON's
/// `kind`, its fields beside it by their names; `Opened` in lowercase; a link's kind as
/// `status` gives it (MAX-288), `link-lost`'s reason left out for a plain close.
/// How: one event of each kind, serialized.
#[test]
fn every_kind_named_as_in_its_json() {
    let events = one_of_each();
    assert_eq!(events.len(), KINDS.len());
    let kinds: Vec<&str> = events.iter().map(Event::kind).collect();
    assert_eq!(kinds, KINDS);
    for event in &events {
        let json = serde_json::to_value(event).unwrap();
        assert_eq!(json["kind"], event.kind(), "{json}");
    }
    let opened = serde_json::to_value(&events[0]).unwrap();
    assert_eq!(
        opened,
        serde_json::json!({
            "kind": "link-opened", "label": "x", "how": "switched", "cause": {"kind": "input"}
        })
    );
    let unit = serde_json::to_value(Event::ReplayFinished).unwrap();
    assert_eq!(unit, serde_json::json!({"kind": "replay-finished"}));
    let lost = |reason: Option<&str>| Event::LinkLost {
        link: LinkKind::Tcp(crate::link::Protocol::Rfc2217),
        reason: reason.map(str::to_string),
    };
    assert_eq!(
        serde_json::to_value(lost(Some("EIO"))).unwrap(),
        serde_json::json!({"kind": "link-lost", "link": "tcp", "reason": "EIO"})
    );
    assert_eq!(
        serde_json::to_value(lost(None)).unwrap(),
        serde_json::json!({"kind": "link-lost", "link": "tcp"}),
        "a plain close"
    );
}

/// MAX-284 (step 2b): the log numbers its events from 1 and keeps the last 1000: `after`
/// gives those after a number, all kept ones from before the oldest, none past the last;
/// `oldest` is past `last` while it is empty.
/// How: an empty log, then 1003 events.
#[test]
fn log_numbers_and_keeps_the_last() {
    let mut log = EventLog::default();
    assert_eq!((log.last(), log.oldest()), (0, 1));
    assert_eq!(log.after(0).count(), 0);
    for secs in 1..=1003 {
        log.push(Event::LinkIdle { secs });
    }
    assert_eq!((log.last(), log.oldest()), (1003, 4));
    let seqs = |after: u64| -> Vec<u64> { log.after(after).map(|logged| logged.seq).collect() };
    assert_eq!(seqs(1000), [1001, 1002, 1003]);
    assert_eq!(seqs(0).len(), 1000);
    assert_eq!(seqs(0)[0], 4);
    assert!(seqs(1003).is_empty());
    assert!(seqs(5000).is_empty());
    let last = log.after(1002).next().unwrap();
    assert_eq!(last.event, Event::LinkIdle { secs: 1003 });
}

/// What a client sees of an action or a setting (MAX-288 step 0): every one is decided here,
/// so a new one can't be added without deciding
#[derive(Debug, Clone, Copy)]
enum Seen {
    /// event kinds of `KINDS` it publishes
    Events(&'static [&'static str]),
    /// a stream it moves (`tx`), which its own notification says
    Stream(&'static str),
    /// nothing, and why
    No(&'static str),
}

use crate::inputs::{Action, AppAction, HistoryAction, LineInputAction, TerminalAction};
use Seen::{Events, No, Stream};

/// The match over every action and the list of its answers, both from one table: the match
/// fails to build when an action is added, the list is what the test checks
macro_rules! seen_table {
    ($name:ident, $all:ident, $ty:ty, { $($pattern:pat => $seen:expr,)* }) => {
        #[allow(dead_code)]
        fn $name(action: &$ty) -> Seen {
            match action {
                $($pattern => $seen,)*
            }
        }
        const $all: &[Seen] = &[$($seen,)*];
    };
}

/// The view's state, chatty and the user's own: a client reads what it needs (`selection`,
/// `rows`), the snapshot of step 5 says when the view changes mode
const VIEW_ONLY: &str = "where the user looks: a client reads the numbered streams";
const JOBS: &str = "`status` lists the jobs running, the asking session has its `job` notification";

seen_table!(app_action_seen, APP_ACTIONS, AppAction, {
    AppAction::SetPrefix(_) | AppAction::FocusGained(_) => No(VIEW_ONLY),
    AppAction::ToggleSetting(_) | AppAction::SetSetting(..) => Events(&["setting-changed"]),
    AppAction::ToggleRecording | AppAction::StartRecording { .. } => {
        Events(&["recording-started", "recording-stopped"])
    },
    AppAction::ResizeTerminal { .. } => Events(&["term-size"]),
    AppAction::ScrollTo(_) => No(VIEW_ONLY),
    AppAction::Select(..) | AppAction::SelectClear => {
        No("where the user looks: a client asks `selection` when it needs it")
    },
    AppAction::ToggleAttach | AppAction::SetAttached(_) => {
        Events(&["link-opening", "link-detached"])
    },
    AppAction::ReloadConfig => Events(&["config-reloaded", "setting-changed"]),
    AppAction::Redraw => No("draws the screen again: nothing changes"),
    AppAction::DisconnectClients => No("the clients see their connection close"),
    AppAction::OpenOverlay(_)
    | AppAction::OpenSessions
    | AppAction::ShowProfiles
    | AppAction::OpenMarks
    | AppAction::OpenNotices
    | AppAction::OpenClients
    | AppAction::Answer(_)
    | AppAction::CloseOverlay => Events(&["popup"]),
    AppAction::SideView(_) | AppAction::ResizeSidePanel(_) => No(VIEW_ONLY),
    AppAction::SideHandle(_)
    | AppAction::Hover(..)
    | AppAction::Scrollbar(_)
    | AppAction::ClickHold(_) => No("a mouse gesture: what it ends in is an action of its own"),
    AppAction::PasteBuffer => Stream("tx"),
    AppAction::StartTransfer(_) => Events(&["transfer-started"]),
    AppAction::CancelCommands => Events(&["transfer-stopped"]),
    AppAction::Reconfigure(_) => Events(&["line-settings"]),
    AppAction::LineControl(_) => Events(&["line-level", "break-sent"]),
    AppAction::PauseCommands(_) => No("a job's sleep: the job's events say the job"),
    AppAction::Open(_) | AppAction::OpenLink(_) => Events(&["link-opening"]),
    AppAction::SaveLink(_) | AppAction::DeleteLink(_) => Events(&["link-saved", "link-deleted"]),
    AppAction::NameSession(_) => Events(&["session-named"]),
    AppAction::Replay { .. } | AppAction::ReplayAt { .. } => Events(&["replay-started"]),
    AppAction::StopReplay => Events(&["replay-stopped"]),
    AppAction::ControlReplay(_) => Events(&["replay-control"]),
    AppAction::SetEncoding(_) => Events(&["setting-changed"]),
    AppAction::SaveScreenshot(_) => No("writes the file its command names, which it says"),
    AppAction::QueueCommands(_) => No(JOBS),
    AppAction::ToggleTriggers | AppAction::ArmTriggers { .. } => {
        Events(&["triggers-armed"])
    },
    AppAction::ResetTriggers(_) => Events(&["triggers-reset"]),
    AppAction::AddTrigger { .. } => Events(&["trigger-added"]),
    AppAction::RemoveTrigger(_) => Events(&["trigger-removed"]),
    AppAction::AddComment { .. } => Events(&["comment-added"]),
    AppAction::FoldComments(..) => No(VIEW_ONLY),
    AppAction::ClearComments => Events(&["comments-cleared"]),
    AppAction::ShowPlot(_) | AppAction::StepPlot(_) => Events(&["setting-changed"]),
    AppAction::TogglePlotFreeze => No(VIEW_ONLY),
    AppAction::LayProfiles(_) => Events(&["profiles-laid"]),
    AppAction::DismissToast(_) | AppAction::DismissToasts => {
        No("the user's screen: a notice going away changes nothing")
    },
    AppAction::Notify(..) => No("the `notifications` getter gives the history"),
    AppAction::Work { .. } => Events(&["work"]),
    AppAction::Narrate(_) => Events(&["narrate"]),
    AppAction::StartMash(_) => Events(&["mash-started"]),
    AppAction::WaitFor(_) => No("a step of its job: what came in is the job's answer"),
    AppAction::SearchSessions(_) => No("its hits are its job's answer"),
    AppAction::Mark(_) => No("a place to go back to for the user: `marks` lists them"),
    AppAction::Quit => {
        No("the clients see their connection close; `quitting` when one must tell a quit from a crash")
    },
});

seen_table!(action_seen, ACTIONS, Action, {
    Action::App(_) => No("decided by `app_action_seen`"),
    Action::TransmitRaw(_) => Stream("tx"),
    Action::LineInput(LineInputAction::Submit | LineInputAction::Interrupt) => Stream("tx"),
    Action::LineInput(LineInputAction::AutoResizeRemoteToWidth) => Events(&["term-size"]),
    Action::LineInput(_) => No("the line being typed: maxicom's own until it is sent"),
    Action::Terminal(
        TerminalAction::Key(_) | TerminalAction::Paste(_) | TerminalAction::MouseReport(_),
    ) => Stream("tx"),
    Action::Terminal(
        TerminalAction::AutoResizeRemoteToEmulator | TerminalAction::AutoResizeEmulatorToViewer,
    ) => Events(&["term-size"]),
    Action::Terminal(TerminalAction::Screenshot(_)) => {
        No("writes a screenshot file, which it says")
    },
    Action::History(HistoryAction::Clear) => {
        No("the numbers go on: `history-size` counts the lines cleared")
    },
    Action::History(_) => No(VIEW_ONLY),
    Action::CopyMode(_) | Action::Search(_) => No(VIEW_ONLY),
    Action::Overlay(_) => No("inside a popup: what it does on Enter is an action of its own"),
    Action::Redraw | Action::Ignore => No("nothing changes"),
});

/// MAX-288 (step 0): every action is decided: the kinds it publishes are kinds that exist,
/// every "no" says why. Every setting publishes `setting-changed`
/// when toggling it changes `get`'s value, nothing when it doesn't.
/// How: the tables' answers; then each `SettingKey` toggled by the user on the test app.
#[test]
fn every_action_and_setting_is_decided() {
    for seen in APP_ACTIONS.iter().chain(ACTIONS) {
        match *seen {
            Events(kinds) => {
                for kind in kinds {
                    assert!(KINDS.contains(kind), "{kind} isn't an event kind");
                }
            }
            Stream(stream) => assert_eq!(stream, "tx"),
            No(why) => assert!(!why.is_empty()),
        }
    }

    use crate::{commands::query, overlays::SettingKey};
    let mut app = crate::app::tests::app();
    for key in SettingKey::ALL {
        let before = query::setting(&app, key);
        let since = app.events.last();
        let toggle = Action::App(AppAction::ToggleSetting(key));
        let _ = app.update_from(&crate::commands::Origin::Input, toggle);
        let changed = query::setting(&app, key) != before;
        let published = (app.events.after(since)).any(|logged| {
            matches!(&logged.event, Event::SettingChanged { setting, .. } if *setting == key.name())
        });
        assert_eq!(published, changed, "{}", key.name());
    }
}
