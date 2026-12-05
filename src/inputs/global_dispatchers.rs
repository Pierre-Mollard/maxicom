/// Converts Keybinding config action to a real action within contexts (mostly no context needed)
use crate::{
    app::{App, search::SearchDirection},
    capture::ScreenshotFormat,
    commands::Invocation,
    comments::{Fold, FoldTarget},
    configs::{
        AppConfig, KeyBindingAction, KeyBindingCopyAction, KeyBindingLineAction,
        KeyBindingSearchAction, KeyBindingTerminalAction, keybindings::KeyBindingDialogAction,
    },
    inputs::{
        Action, AppAction, CopyModeAction, DialogAction, HistoryAction, LineInputAction,
        MarkAction, PendingMark, SearchModeAction, SideViewAction, TerminalAction,
    },
    link::serial,
    overlays::{
        CommandLine, HelpDialog, LineSettingsDialog, Overlay, ProfileBrowser, ResizeDialog,
        SettingKey, SettingsDialog, TriggerBrowser,
    },
};

impl KeyBindingAction {
    pub fn to_action(self, app: &App) -> Action {
        match self {
            KeyBindingAction::Quit => Action::App(AppAction::Quit),
            KeyBindingAction::SKInputMode => {
                Action::App(AppAction::ToggleSetting(SettingKey::Mode))
            }
            KeyBindingAction::SKLocalEcho => {
                Action::App(AppAction::ToggleSetting(SettingKey::LocalEcho))
            }
            KeyBindingAction::SKLineWrap => {
                Action::App(AppAction::ToggleSetting(SettingKey::LineWrap))
            }
            KeyBindingAction::SKDisplayTimestamp => {
                Action::App(AppAction::ToggleSetting(SettingKey::DisplayTimestamp))
            }
            KeyBindingAction::SKTextEncoding => {
                Action::App(AppAction::ToggleSetting(SettingKey::TextEncoding))
            }
            KeyBindingAction::SKIndentWrap => {
                Action::App(AppAction::ToggleSetting(SettingKey::IdentWrap))
            }
            KeyBindingAction::SKDisplayMode => {
                Action::App(AppAction::ToggleSetting(SettingKey::DisplayMode))
            }
            KeyBindingAction::SKDisplayRaw => {
                Action::App(AppAction::ToggleSetting(SettingKey::DisplayRaw))
            }
            KeyBindingAction::Help => {
                Action::App(AppAction::OpenOverlay(Overlay::Help(HelpDialog::new())))
            }
            KeyBindingAction::Settings => Action::App(AppAction::OpenOverlay(Overlay::Settings(
                SettingsDialog::new(),
            ))),
            KeyBindingAction::Record => Action::App(AppAction::ToggleRecording),
            KeyBindingAction::ResizeDialog => {
                let (r, c) = app.terminal_mode.get_vt100_size();
                Action::App(AppAction::OpenOverlay(Overlay::TerminalSize(
                    ResizeDialog::new(r, c),
                )))
            }
            KeyBindingAction::AutoResizeRemoteLine => {
                Action::LineInput(LineInputAction::AutoResizeRemoteToWidth)
            }
            KeyBindingAction::AutoResizeRemote => {
                Action::Terminal(TerminalAction::AutoResizeRemoteToEmulator)
            }
            KeyBindingAction::AutoResizeEmulator => {
                Action::Terminal(TerminalAction::AutoResizeEmulatorToViewer)
            }
            KeyBindingAction::ScreenshotBytes => {
                Action::Terminal(TerminalAction::Screenshot(ScreenshotFormat::Ansi))
            }
            KeyBindingAction::ScreenshotTxt => {
                Action::Terminal(TerminalAction::Screenshot(ScreenshotFormat::Text))
            }
            KeyBindingAction::LinkSettings => {
                let dialog = LineSettingsDialog::new(app.link_config())
                    .with_recorded_line(app.recorded_line());
                Action::App(AppAction::OpenOverlay(Overlay::LinkSettings(dialog)))
            }
            KeyBindingAction::ScrollUp => Action::History(HistoryAction::ScrollUp(1)),
            KeyBindingAction::ScrollDown => Action::History(HistoryAction::ScrollDown(1)),
            KeyBindingAction::ScrollToBottom => Action::History(HistoryAction::ScrollToBottom),
            KeyBindingAction::ScrollToTop => Action::History(HistoryAction::ScrollToTop),
            KeyBindingAction::PanLeft => Action::History(HistoryAction::PanLeft(1)),
            KeyBindingAction::PanRight => Action::History(HistoryAction::PanRight(1)),
            KeyBindingAction::PanHome => Action::History(HistoryAction::PanLeft(usize::MAX)),
            KeyBindingAction::PanEnd => Action::History(HistoryAction::PanRight(usize::MAX)),
            KeyBindingAction::PageUp => Action::History(HistoryAction::ScrollUpPage),
            KeyBindingAction::PageDown => Action::History(HistoryAction::ScrollDownPage),
            KeyBindingAction::EnterCopyMode => Action::CopyMode(CopyModeAction::Enter),
            KeyBindingAction::EnterSearch => {
                Action::Search(SearchModeAction::Start(SearchDirection::Forward))
            }
            KeyBindingAction::EnterSearchBackward => {
                Action::Search(SearchModeAction::Start(SearchDirection::Backward))
            }
            KeyBindingAction::PanSideRight => {
                Action::App(AppAction::SideView(SideViewAction::PanRight(2)))
            }
            KeyBindingAction::PanSideLeft => {
                Action::App(AppAction::SideView(SideViewAction::PanLeft(2)))
            }
            KeyBindingAction::ScrollSideUp => {
                Action::App(AppAction::SideView(SideViewAction::ScrollUp(1)))
            }
            KeyBindingAction::ScrollSideDown => {
                Action::App(AppAction::SideView(SideViewAction::ScrollDown(1)))
            }
            KeyBindingAction::PageSideUp => {
                Action::App(AppAction::SideView(SideViewAction::PageUp))
            }
            KeyBindingAction::PageSideDown => {
                Action::App(AppAction::SideView(SideViewAction::PageDown))
            }
            KeyBindingAction::SideGrow => Action::App(AppAction::ResizeSidePanel(1)),
            KeyBindingAction::SideShrink => Action::App(AppAction::ResizeSidePanel(-1)),
            KeyBindingAction::SideGrow5 => Action::App(AppAction::ResizeSidePanel(5)),
            KeyBindingAction::SideShrink5 => Action::App(AppAction::ResizeSidePanel(-5)),
            KeyBindingAction::Clear => Action::History(HistoryAction::ClearView),
            KeyBindingAction::SKAddCr => Action::App(AppAction::ToggleSetting(SettingKey::AddCr)),
            KeyBindingAction::SKAddLf => Action::App(AppAction::ToggleSetting(SettingKey::AddLf)),
            KeyBindingAction::ClearHistory => Action::History(HistoryAction::Clear),
            KeyBindingAction::ExitPrefix => Action::App(AppAction::SetPrefix(false)),
            KeyBindingAction::ToggleAttach => Action::App(AppAction::ToggleAttach),
            KeyBindingAction::Attach => Action::App(AppAction::SetAttached(true)),
            KeyBindingAction::Detach => Action::App(AppAction::SetAttached(false)),
            KeyBindingAction::ReloadConfig => Action::App(AppAction::ReloadConfig),
            KeyBindingAction::Redraw => Action::App(AppAction::Redraw),
            KeyBindingAction::Sessions => Action::App(AppAction::OpenSessions),
            KeyBindingAction::ToggleMouse => {
                Action::App(AppAction::ToggleSetting(SettingKey::Mouse))
            }
            KeyBindingAction::CancelCommands => Action::App(AppAction::CancelCommands),
            KeyBindingAction::DisconnectClients => Action::App(AppAction::DisconnectClients),
            KeyBindingAction::ToggleTriggers => Action::App(AppAction::ToggleTriggers),
            KeyBindingAction::PlotFreeze => Action::App(AppAction::TogglePlotFreeze),
            KeyBindingAction::PlotNext => Action::App(AppAction::StepPlot(true)),
            KeyBindingAction::PlotPrev => Action::App(AppAction::StepPlot(false)),
            KeyBindingAction::DismissNotification => Action::App(AppAction::DismissToast(None)),
            KeyBindingAction::DismissNotifications => Action::App(AppAction::DismissToasts),
            KeyBindingAction::Notifications => Action::App(AppAction::OpenNotices),
            KeyBindingAction::Clients => Action::App(AppAction::OpenClients),
            KeyBindingAction::Marks => Action::App(AppAction::OpenMarks),
            KeyBindingAction::PrevMark => Action::App(AppAction::Mark(MarkAction::Adjacent(false))),
            KeyBindingAction::NextMark => Action::App(AppAction::Mark(MarkAction::Adjacent(true))),
            KeyBindingAction::Directory => {
                let directory = app.directory(serial::port_names());
                Action::App(AppAction::OpenOverlay(Overlay::Directory(Box::new(
                    directory,
                ))))
            }
            KeyBindingAction::Profiles => Action::App(AppAction::OpenOverlay(Overlay::Profiles(
                ProfileBrowser::new(app.profile_rows(), app.profiles_dir().to_path_buf()),
            ))),
            KeyBindingAction::Triggers => {
                let names = app.triggers().iter().map(|t| t.name.clone()).collect();
                let path = AppConfig::active_triggers_path(app.settings());
                Action::App(AppAction::OpenOverlay(Overlay::Triggers(
                    TriggerBrowser::new(names, path),
                )))
            }
            KeyBindingAction::Command(spec) => {
                let invocation = Invocation {
                    spec,
                    args: Vec::new(),
                    named: None,
                };
                Action::App(AppAction::QueueCommands(vec![invocation]))
            }
            KeyBindingAction::CommandLine => {
                let history = app.command_history().iter().cloned().collect();
                let triggers = app.triggers().iter().map(|t| t.name.clone()).collect();
                let command_line = CommandLine::new(history, triggers, serial::port_names())
                    .with_link_names(app.saved_names())
                    .with_plot_names(app.plots().names())
                    .with_profile_names(app.profile_names())
                    .with_named_commands(app.key_resolver.commands.clone());
                Action::App(AppAction::OpenOverlay(Overlay::CommandLine(Box::new(
                    command_line,
                ))))
            }
        }
    }
}

impl KeyBindingLineAction {
    pub fn to_action(self) -> Action {
        match self {
            Self::Submit => Action::LineInput(LineInputAction::Submit),
            Self::HistoryPrev => Action::LineInput(LineInputAction::HistoryUp),
            Self::HistoryNext => Action::LineInput(LineInputAction::HistoryDown),
            Self::AutoResizeRemoteLine => {
                Action::LineInput(LineInputAction::AutoResizeRemoteToWidth)
            }
            Self::ClearLine => Action::LineInput(LineInputAction::ClearLine),
            Self::Interrupt => Action::LineInput(LineInputAction::Interrupt),
            Self::PageUp => Action::History(HistoryAction::ScrollUpPage),
            Self::PageDown => Action::History(HistoryAction::ScrollDownPage),
            Self::Quit => Action::App(AppAction::Quit),
        }
    }
}

impl KeyBindingTerminalAction {
    pub fn to_action(self) -> Action {
        match self {
            Self::AutoResizeRemote => Action::Terminal(TerminalAction::AutoResizeRemoteToEmulator),
            Self::AutoResizeEmulator => {
                Action::Terminal(TerminalAction::AutoResizeEmulatorToViewer)
            }
            Self::Quit => Action::App(AppAction::Quit),
        }
    }
}

impl KeyBindingSearchAction {
    pub fn to_action(self) -> Action {
        match self {
            Self::Next => Action::Search(SearchModeAction::Next),
            Self::Previous => Action::Search(SearchModeAction::Previous),
            Self::Cancel => Action::Search(SearchModeAction::Cancel),
            Self::HistoryPrev => Action::Search(SearchModeAction::History(true)),
            Self::HistoryNext => Action::Search(SearchModeAction::History(false)),
            Self::Confirm => Action::Search(SearchModeAction::Confirm),
            Self::Kind => Action::Search(SearchModeAction::Kind),
        }
    }
}

impl KeyBindingCopyAction {
    pub fn to_action(self) -> Action {
        match self {
            Self::Up => Action::CopyMode(CopyModeAction::MoveUp),
            Self::Down => Action::CopyMode(CopyModeAction::MoveDown),
            Self::Left => Action::CopyMode(CopyModeAction::MoveLeft),
            Self::Right => Action::CopyMode(CopyModeAction::MoveRight),
            Self::PageUp => Action::CopyMode(CopyModeAction::PageUp),
            Self::PageDown => Action::CopyMode(CopyModeAction::PageDown),
            Self::StartOfLine => Action::CopyMode(CopyModeAction::StartOfLine),
            Self::EndOfLine => Action::CopyMode(CopyModeAction::EndOfLine),
            Self::Select => Action::CopyMode(CopyModeAction::Select),
            Self::SelectLine => Action::CopyMode(CopyModeAction::SelectLine),
            Self::Yank => Action::CopyMode(CopyModeAction::Yank),
            Self::YankSideInspector => Action::CopyMode(CopyModeAction::YankRaw),
            Self::ToggleSide => Action::CopyMode(CopyModeAction::ToggleSide),
            Self::Exit => Action::CopyMode(CopyModeAction::Exit),
            Self::ScrollUp => {
                Action::CopyMode(CopyModeAction::ScrollView(HistoryAction::ScrollUp(1)))
            }
            Self::ScrollDown => {
                Action::CopyMode(CopyModeAction::ScrollView(HistoryAction::ScrollDown(1)))
            }
            Self::ScrollPageUp => {
                Action::CopyMode(CopyModeAction::ScrollView(HistoryAction::ScrollUpPage))
            }
            Self::ScrollPageDown => {
                Action::CopyMode(CopyModeAction::ScrollView(HistoryAction::ScrollDownPage))
            }
            Self::Mark => Action::App(AppAction::Mark(MarkAction::Await(PendingMark::Add))),
            Self::Marks => Action::App(AppAction::OpenMarks),
            Self::PrevMark => Action::App(AppAction::Mark(MarkAction::Adjacent(false))),
            Self::NextMark => Action::App(AppAction::Mark(MarkAction::Adjacent(true))),
            Self::Search => Action::Search(SearchModeAction::Start(SearchDirection::Forward)),
            Self::SearchBackward => {
                Action::Search(SearchModeAction::Start(SearchDirection::Backward))
            }
            Self::SearchNext => Action::Search(SearchModeAction::Repeat(false)),
            Self::SearchPrev => Action::Search(SearchModeAction::Repeat(true)),
            Self::SearchWord => Action::Search(SearchModeAction::Word(SearchDirection::Forward)),
            Self::SearchWordBackward => {
                Action::Search(SearchModeAction::Word(SearchDirection::Backward))
            }
            Self::ToggleComments => Action::App(AppAction::FoldComments(
                FoldTarget::CursorLine,
                Fold::Toggle,
            )),
            Self::ToggleAllComments => {
                Action::App(AppAction::FoldComments(FoldTarget::All, Fold::Toggle))
            }
        }
    }
}

impl KeyBindingDialogAction {
    pub fn to_action(self) -> Action {
        match self {
            Self::Close => Action::Overlay(DialogAction::Close),
            Self::Confirm => Action::Overlay(DialogAction::Confirm),
            Self::NavUp => Action::Overlay(DialogAction::Up),
            Self::NavDown => Action::Overlay(DialogAction::Down),
            Self::NavLeft => Action::Overlay(DialogAction::Left),
            Self::NavRight => Action::Overlay(DialogAction::Right),
            Self::CycleNext => Action::Overlay(DialogAction::CycleNext),
            Self::CyclePrev => Action::Overlay(DialogAction::CyclePrev),
            Self::PageUp => Action::Overlay(DialogAction::PageUp),
            Self::PageDown => Action::Overlay(DialogAction::PageDown),
            Self::Home => Action::Overlay(DialogAction::Home),
            Self::End => Action::Overlay(DialogAction::End),
        }
    }
}
