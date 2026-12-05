/// Keyboard event polling and translation
/// Using the 'crossterm' crate
use std::{io, path::PathBuf, time::Duration};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::Rect;

use crate::{
    app::{
        App, InputContext,
        mash::Mash,
        search::SearchDirection,
        selection::{CopySide, LogicalPosition, MouseUnit},
        session_search::SearchRequest,
        types::SidePanel,
        wait_for::TextWatch,
    },
    capture::{ScreenshotFormat, Stream},
    commands::{Invocation, report::Answer},
    comments::{Fold, FoldTarget},
    configs::{
        KeyBindingAction, KeyPattern, Mode, TextEncoding, keybindings::KeyBindingDialogAction,
        links::SavedLink, triggers::TriggerRule,
    },
    inputs::mouse::handle_mouse,
    link::{
        Address, LinkConfig,
        replay::ReplayControl,
        serial::{LineControl, LineSettings},
    },
    notification::ToastLevel,
    overlays::{Overlay, PopupTarget, SettingKey},
    transfer::FileTransfer,
};

pub mod global_dispatchers;
pub mod local_dispatchers;
pub mod mouse;
pub mod vi;

// Re-exports
pub use local_dispatchers::{
    click_input_at, dispatch_input_key, dispatch_input_key_vi, paste_into_input,
};
pub use vi::{
    ViMode, ViPending, ViState, find_next_word, find_prev_word, find_prev_word_end, find_word_end,
};

#[derive(Debug)]
pub enum Action {
    App(AppAction),
    TransmitRaw(Vec<u8>),
    LineInput(LineInputAction),
    Terminal(TerminalAction),
    History(HistoryAction),
    CopyMode(CopyModeAction),
    Search(SearchModeAction),
    Overlay(DialogAction),
    Redraw,
    Ignore,
}

/// An end of `select`'s selection (MAX-219): a line's index, its column or none (the whole
/// line)
pub type SelectEnd = (usize, Option<usize>);

#[derive(Debug)]
pub enum AppAction {
    SetPrefix(bool),
    FocusGained(bool),
    ToggleSetting(SettingKey),
    SetSetting(SettingKey, &'static str),
    ToggleRecording,
    StartRecording {
        path: PathBuf,
        stream: Stream,
    },
    ResizeTerminal {
        rows: u16,
        cols: u16,
    },
    ScrollTo(usize),
    Select(SelectEnd, SelectEnd),
    SelectClear,
    ToggleAttach,
    SetAttached(bool),
    ReloadConfig,
    Redraw,
    DisconnectClients,
    OpenOverlay(Overlay),
    SideView(SideViewAction),
    ResizeSidePanel(i16),
    SideHandle(SideHandleAction),
    Hover(u16, u16),
    Scrollbar(ScrollbarAction),
    ClickHold(ClickHoldAction),
    PasteBuffer,
    OpenSessions,
    StartTransfer(Box<FileTransfer>),
    CancelCommands,
    Reconfigure(LineSettings),
    LineControl(LineControl),
    PauseCommands(Duration),
    Open(Address),
    OpenLink(LinkConfig),
    SaveLink(SavedLink),
    DeleteLink(SavedLink),
    NameSession(String),
    Replay {
        path: PathBuf,
        delay: Duration,
    },
    ReplayAt {
        session: String,
        offset: u64,
    },
    StopReplay,
    ControlReplay(ReplayControl),
    SetEncoding(TextEncoding),
    SaveScreenshot(PathBuf),
    QueueCommands(Vec<Invocation>),
    ToggleTriggers,
    ArmTriggers {
        on: bool,
        name: Option<String>,
    },
    ResetTriggers(Option<String>),
    AddTrigger {
        name: String,
        rule: TriggerRule,
    },
    RemoveTrigger(String),
    AddComment {
        anchor: u64,
        text: String,
    },
    FoldComments(FoldTarget, Fold),
    ClearComments,
    ShowPlot(Option<String>),
    TogglePlotFreeze,
    ShowProfiles,
    LayProfiles(Vec<String>),
    StepPlot(bool),
    DismissToast(Option<u64>),
    DismissToasts,
    Notify(ToastLevel, String),
    Work {
        start: bool,
        outcome: Option<(ToastLevel, String)>,
    },
    Narrate(Option<String>),
    StartMash(Box<Mash>),
    WaitFor(Box<TextWatch>),
    SearchSessions(Box<SearchRequest>),
    Mark(MarkAction),
    OpenMarks,
    OpenNotices,
    OpenClients,
    Answer(Box<Answer>),
    CloseOverlay,
    Quit,
}

/// The history's marks (MAX-164), in the view of the current mode
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkAction {
    /// Waits for the next key: a letter, Enter for the first free one when adding
    Await(PendingMark),
    /// The key waited for wasn't a letter
    Cancel,
    /// On the line `add_mark` picks; none = the first free letter
    Add(Option<char>),
    /// On that history line, the first free letter: the menu's "Add mark"
    AddAt(usize),
    Jump(char),
    Delete(char),
    /// The closest mark below (`true`) or above
    Adjacent(bool),
}

/// What a letter key does while a mark waits for it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingMark {
    Add,
    Jump,
}

/// The left button on a scrollbar (MAX-142): a press on one of its rows (`0` the `▲`), a drag
/// held from it on a row (above or below it too), the release
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollbarAction {
    Press(ScrollbarId, u16),
    Drag(i32),
    Release,
}

/// Which scrollbar: the history's, terminal mode's raw panel dump's (MAX-252), or the open
/// popup's list's (MAX-221)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollbarId {
    /// the history's
    History,
    /// the raw panel dump's
    Dump,
    /// the popup list's
    Popup,
}

/// The left button on a side panel's border (MAX-189): the press on that panel's, a drag held
/// from it to a cell, the release
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideHandleAction {
    Press(SidePanel),
    Drag(u16, u16),
    Release,
}

/// The left button held on a click target that repeats (MAX-143): the press on its cells runs
/// its action, a drag off them stops the repeat, the release
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickHoldAction {
    Press(KeyBindingAction, Rect),
    Drag(u16, u16),
    Release,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LineInputAction {
    Submit,
    HistoryUp,
    HistoryDown,
    AutoResizeRemoteToWidth,
    ClearLine,
    Interrupt,
    ClickAt(usize),
    HandleKey(KeyEvent),
    Paste(String),
}

#[derive(Debug)]
pub enum TerminalAction {
    AutoResizeRemoteToEmulator,
    AutoResizeEmulatorToViewer,
    Screenshot(ScreenshotFormat),
    Key(KeyEvent),
    Paste(String),
    MouseReport(Vec<u8>),
}

#[derive(Debug, PartialEq, Eq)]
pub enum HistoryAction {
    ScrollUp(usize),
    ScrollDown(usize),
    ScrollUpPage,
    ScrollDownPage,
    ScrollToBottom,
    ScrollToTop,
    PanLeft(usize),
    PanRight(usize),
    Clear,
    ClearView,
    ScrollTo(usize),
}

/// The side panel moved: panned, or scrolled (terminal mode's dump scrolls on its own, line
/// mode's panel with the history, MAX-252)
#[derive(Debug, PartialEq, Eq)]
pub enum SideViewAction {
    PanLeft(usize),
    PanRight(usize),
    ScrollUp(usize),
    ScrollDown(usize),
    PageUp,
    PageDown,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SearchModeAction {
    Start(SearchDirection),
    Next,
    Previous,
    Cancel,
    Confirm,
    Kind,
    HandleKey(KeyEvent),
    Paste(String),
    ClickAt(usize),
    Query(String),
    Repeat(bool),
    History(bool),
    Word(SearchDirection),
}

#[derive(Debug, PartialEq, Eq)]
pub enum CopyModeAction {
    Enter,
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    PageUp,
    PageDown,
    StartOfLine,
    EndOfLine,
    NextWord,
    NextBigWord,
    PrevWord,
    PrevBigWord,
    WordEnd,
    BigWordEnd,
    PrevWordEnd,
    PrevBigWordEnd,
    JumpToTop,
    JumpToBottom,
    Select,
    SelectLine,
    SelectRange(usize, usize),
    /// `select` (MAX-219): from an end to an end, both included
    SelectArea(SelectEnd, SelectEnd),
    Yank,
    YankRaw,
    ToggleSide,
    MousePress(LogicalPosition, CopySide, MouseUnit),
    MouseDrag(LogicalPosition, (u16, u16)),
    MouseRelease,
    HandleKey(KeyEvent),
    /// The view scrolled, the cursor staying: the dump's when the cursor is in it (MAX-252),
    /// else the history's
    ScrollView(HistoryAction),
    Exit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogAction {
    /// closes the popup, or goes back a step
    Close,
    /// Enter
    Confirm,
    /// the selection up
    Up,
    /// the selection down
    Down,
    /// left: a field's previous value, a group closed
    Left,
    /// right: a field's next value, a group opened
    Right,
    /// the next field or tab
    CycleNext,
    /// the previous field or tab
    CyclePrev,
    /// a page up
    PageUp,
    /// a page down
    PageDown,
    /// the first row
    Home,
    /// the last row
    End,
    /// a key typed in a field
    HandleKey(KeyEvent),
    /// a paste into a field
    Paste(String),
    /// a click on a part of the popup
    Pick(PopupTarget),
    /// a click in the command line, at this column
    ClickAt(usize),
    /// the list's scrollbar moved: its first row shown, and the rows shown (MAX-221)
    ScrollTo(usize, usize),
}

/// Using crossterm's event API instead of stdin.read() to handle multi-byte ANSI sequence like
/// arrows and page up and prefix
pub fn poll_event(timeout: Duration) -> io::Result<Option<Event>> {
    if event::poll(timeout)? {
        Ok(Some(event::read()?))
    } else {
        Ok(None)
    }
}

/// Pure translation: takes a crossterm Event and turns it into a typed Action
pub fn handle_event(event: Event, app: &App) -> Action {
    // non key events
    match event {
        Event::FocusGained => {
            return Action::App(AppAction::FocusGained(true));
        }
        Event::FocusLost => {
            return Action::App(AppAction::FocusGained(false));
        }
        Event::Paste(text) => return handle_paste(text, app),
        Event::Mouse(mouse_event) => return handle_mouse(mouse_event, app),
        Event::Resize(..) => return Action::Redraw,
        _ => {}
    }

    // key event from here
    let Event::Key(key_event) = event else {
        return Action::Ignore;
    };

    // ignores release events if emitted (only processing press/repeat)
    if key_event.kind == KeyEventKind::Release {
        return Action::Ignore;
    }

    let pattern = KeyPattern::from_event(&key_event);
    let resolver = &app.key_resolver;
    let ctx = app.input_context();

    // the quit key leaves from anywhere (MAX-274): it closes a popup that closes (a text field's
    // and the help's filter with it), then asks, and asked, it quits (MAX-125): three presses at
    // most. Over the link's alerts, the restore question or the loading, and in the search bar,
    // copy mode or a mark waiting for its letter, it asks at once. The direct one, or the
    // prefixed one after the prefix
    let quit = Some(&KeyBindingAction::Quit);
    if resolver.direct_actions.get(&pattern) == quit
        || (app.is_prefix_active() && resolver.prefix_actions.get(&pattern) == quit)
    {
        return match app.overlay() {
            Some(Overlay::ConfirmQuit) => Action::Overlay(DialogAction::Confirm),
            Some(overlay) if overlay.closes_on_click_outside() => {
                Action::App(AppAction::CloseOverlay)
            }
            _ => Action::App(AppAction::Quit),
        };
    }

    // the key after an add or jump mark key is its letter (MAX-164)
    if let Some(pending) = app.pending_mark()
        && ctx != InputContext::Overlay
    {
        return Action::App(AppAction::Mark(mark_key(pending, key_event)));
    }

    // Actions using or ignoring with prefix
    match ctx {
        InputContext::Overlay => {
            let is_text_input = app.overlay().map_or_else(|| false, |o| o.is_text_input());

            // the marks popup jumps on a letter, `q` and `j` too (MAX-164)
            let plain = !key_event
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
            if let KeyCode::Char(letter) = key_event.code
                && letter.is_ascii_lowercase()
                && plain
                && app.overlay().is_some_and(|o| o.takes_letter(letter))
            {
                return Action::Overlay(DialogAction::HandleKey(key_event));
            }

            if is_text_input {
                // only close, confirm and cycle: the field keeps Ctrl-U, Ctrl-D, Home, End (MAX-155)
                if pattern.is_modal()
                    && let Some(dialog_action_binding) = resolver.dialog_actions.get(&pattern)
                    && dialog_action_binding.is_text_input_action()
                {
                    // in the command line a cycle key other than Tab (Ctrl-n, Ctrl-p) is Down or
                    // Up: the next candidate when listed, else the history, as in a shell (MAX-274)
                    let arrow = match dialog_action_binding {
                        KeyBindingDialogAction::CycleNext => Some(KeyCode::Down),
                        KeyBindingDialogAction::CyclePrev => Some(KeyCode::Up),
                        _ => None,
                    };
                    if let Some(arrow) = arrow
                        && !matches!(key_event.code, KeyCode::Tab | KeyCode::BackTab)
                        && matches!(app.overlay(), Some(Overlay::CommandLine(_)))
                    {
                        let key = KeyEvent::new(arrow, KeyModifiers::NONE);
                        return Action::Overlay(DialogAction::HandleKey(key));
                    }
                    return dialog_action_binding.to_action();
                }
                // force typing text for input fields
                return Action::Overlay(DialogAction::HandleKey(key_event));
            }

            if let Some(dialog_action_binding) = resolver.dialog_actions.get(&pattern) {
                return dialog_action_binding.to_action();
            } else {
                return Action::Overlay(DialogAction::HandleKey(key_event));
            }
        }
        InputContext::Search => {
            if let Some(search_action_binding) = resolver.search_actions.get(&pattern) {
                return search_action_binding.to_action();
            }
            if pattern == resolver.prefix {
                return Action::App(AppAction::SetPrefix(true));
            }
            if let Some(action_binding) = resolver.direct_actions.get(&pattern)
                && action_binding.is_navigation()
            {
                return action_binding.to_action(app);
            }
            return Action::Search(SearchModeAction::HandleKey(key_event));
        }
        InputContext::Prefix if app.is_search_active() => {
            if pattern == resolver.prefix {
                return Action::Search(SearchModeAction::HandleKey(key_event));
            }
            return match resolver.prefix_actions.get(&pattern) {
                Some(action_binding) if action_binding.is_navigation() => {
                    action_binding.to_action(app)
                }
                _ => Action::App(AppAction::SetPrefix(false)),
            };
        }
        InputContext::Prefix => {
            // Prefix pressed twice (terminal send, line mode forward)
            if pattern == resolver.prefix {
                match app.settings().mode {
                    Mode::Line => {
                        return Action::LineInput(LineInputAction::HandleKey(key_event));
                    }
                    Mode::Terminal => {
                        let bytes = resolver.prefix.to_raw_bytes();
                        if !bytes.is_empty() {
                            return Action::TransmitRaw(bytes);
                        }
                        return Action::App(AppAction::SetPrefix(false));
                    }
                }
            }

            if let Some(prefix_action_binding) = resolver.prefix_actions.get(&pattern) {
                return prefix_action_binding.to_action(app);
            } else if let Some(command) = resolver.prefix_commands.get(&pattern) {
                return Action::App(AppAction::QueueCommands(command.invocations.clone()));
            } else {
                return Action::App(AppAction::SetPrefix(false));
            }
        }
        _ => {}
    }

    if pattern == resolver.prefix {
        return Action::App(AppAction::SetPrefix(true));
    }

    // Actions unreachable with prefix
    match ctx {
        InputContext::CopyMode => {
            if let Some(copy_action_binding) = resolver.copy_actions.get(&pattern) {
                copy_action_binding.to_action()
            } else if let Some(command) = resolver.copy_commands.get(&pattern) {
                Action::App(AppAction::QueueCommands(command.invocations.clone()))
            } else if let Some(action_binding) = resolver.direct_actions.get(&pattern)
                && action_binding.is_navigation()
            {
                // the direct scroll and pan keys move the view, the cursor stays (MAX-143)
                action_binding.to_action(app)
            } else if let Some(command) = resolver.direct_commands.get(&pattern) {
                // a direct named command runs in copy mode too (MAX-239)
                Action::App(AppAction::QueueCommands(command.invocations.clone()))
            } else {
                Action::CopyMode(CopyModeAction::HandleKey(key_event))
            }
        }
        InputContext::LineInput => {
            if let Some(action_binding) = resolver.direct_actions.get(&pattern) {
                action_binding.to_action(app)
            } else if let Some(command) = resolver.direct_commands.get(&pattern) {
                Action::App(AppAction::QueueCommands(command.invocations.clone()))
            } else if let Some(line_action_binding) = resolver.line_actions.get(&pattern) {
                line_action_binding.to_action()
            } else if let Some(command) = resolver.line_commands.get(&pattern) {
                Action::App(AppAction::QueueCommands(command.invocations.clone()))
            } else {
                Action::LineInput(LineInputAction::HandleKey(key_event))
            }
        }
        InputContext::Terminal => {
            if let Some(action_binding) = resolver.direct_actions.get(&pattern) {
                action_binding.to_action(app)
            } else if let Some(command) = resolver.direct_commands.get(&pattern) {
                Action::App(AppAction::QueueCommands(command.invocations.clone()))
            } else if let Some(term_action_binding) = resolver.terminal_actions.get(&pattern) {
                term_action_binding.to_action()
            } else if let Some(command) = resolver.terminal_commands.get(&pattern) {
                Action::App(AppAction::QueueCommands(command.invocations.clone()))
            } else {
                Action::Terminal(TerminalAction::Key(key_event))
            }
        }
        InputContext::Overlay | InputContext::Search | InputContext::Prefix => unreachable!(),
    }
}

/// The mark action for the key a mark waited for: a letter `a`..`z` (no Ctrl or Alt), Enter
/// for the first free letter when adding; anything else cancels
fn mark_key(pending: PendingMark, key_event: KeyEvent) -> MarkAction {
    let plain = !key_event
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
    match (pending, key_event.code) {
        (PendingMark::Add, KeyCode::Char(letter)) if plain && letter.is_ascii_lowercase() => {
            MarkAction::Add(Some(letter))
        }
        (PendingMark::Jump, KeyCode::Char(letter)) if plain && letter.is_ascii_lowercase() => {
            MarkAction::Jump(letter)
        }
        (PendingMark::Add, KeyCode::Enter) => MarkAction::Add(None),
        _ => MarkAction::Cancel,
    }
}

fn handle_paste(text: String, app: &App) -> Action {
    if text.is_empty() {
        return Action::Ignore;
    }
    match app.input_context() {
        InputContext::Overlay => {
            if app.overlay().is_some_and(|o| o.is_text_input()) {
                Action::Overlay(DialogAction::Paste(text))
            } else {
                Action::Ignore
            }
        }
        InputContext::Search => Action::Search(SearchModeAction::Paste(text)),
        InputContext::Prefix => Action::App(AppAction::SetPrefix(false)),
        InputContext::CopyMode => Action::Ignore,
        InputContext::LineInput => Action::LineInput(LineInputAction::Paste(text)),
        InputContext::Terminal => Action::Terminal(TerminalAction::Paste(text)),
    }
}

#[cfg(test)]
#[path = "tests/inputs.rs"]
mod tests;
