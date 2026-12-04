use std::cell::Cell;

use crossterm::event::KeyCode;
use tui_input::Input;

use std::collections::HashMap;

use crate::{
    app::App,
    commands::COMMANDS,
    configs::{KeyPattern, SettingsConfig, keybindings::BoundCommand},
    inputs::{DialogAction, dispatch_input_key, paste_into_input},
    overlays::{OverlayResponse, PopupTarget, copy_config_path},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HelpCategory {
    #[default]
    Prefix,
    Direct,
    Commands,
    CopyMode,
    Search,
    LineMode,
    TerminalMode,
    Dialog,
}

impl HelpCategory {
    pub const ALL: [Self; 8] = [
        Self::Prefix,
        Self::Direct,
        Self::Commands,
        Self::CopyMode,
        Self::Search,
        Self::LineMode,
        Self::TerminalMode,
        Self::Dialog,
    ];

    /// Where a tab's keys work, as `help` names it for a client (MAX-306); none for the
    /// commands, which aren't keys
    pub fn place(self) -> Option<&'static str> {
        Some(match self {
            Self::Prefix => "prefix",
            Self::Direct => "direct",
            Self::Commands => return None,
            Self::CopyMode => "copy-mode",
            Self::Search => "search",
            Self::LineMode => "line-mode",
            Self::TerminalMode => "terminal-mode",
            Self::Dialog => "popups",
        })
    }

    /// Short enough for the eight tabs to fit an 80-column screen (MAX-274)
    pub fn title(self) -> &'static str {
        match self {
            Self::Prefix => "Prefixed",
            Self::Direct => "Direct",
            Self::Commands => "Commands",
            Self::CopyMode => "Copy",
            Self::Search => "Search",
            Self::LineMode => "Line",
            Self::TerminalMode => "Term",
            Self::Dialog => "Dialog",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Prefix => Self::Direct,
            Self::Direct => Self::Commands,
            Self::Commands => Self::CopyMode,
            Self::CopyMode => Self::Search,
            Self::Search => Self::LineMode,
            Self::LineMode => Self::TerminalMode,
            Self::TerminalMode => Self::Dialog,
            Self::Dialog => Self::Prefix,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::Prefix => Self::Dialog,
            Self::Direct => Self::Prefix,
            Self::Commands => Self::Direct,
            Self::CopyMode => Self::Commands,
            Self::Search => Self::CopyMode,
            Self::LineMode => Self::Search,
            Self::TerminalMode => Self::LineMode,
            Self::Dialog => Self::TerminalMode,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct HelpDialog {
    pub category: HelpCategory,
    pub scroll: usize,
    pub max_scroll: Cell<usize>,
    /// The first tab shown when they don't all fit (MAX-12): kept while the selected one is in
    /// view, moved just enough to bring it back
    pub first_tab: Cell<usize>,
    /// The filter `/` opened (MAX-274): while it holds text, the help lists the keys and
    /// commands of every tab matching it; `typing` while its field takes the keys
    pub filter: Option<Input>,
    pub typing: bool,
}

impl HelpDialog {
    pub fn new() -> Self {
        Self::default()
    }

    /// The filter's text, when it holds some
    pub fn query(&self) -> Option<&str> {
        (self.filter.as_ref())
            .map(Input::value)
            .filter(|text| !text.is_empty())
    }

    pub fn handle_action(
        &mut self,
        action: DialogAction,
        settings: &SettingsConfig,
    ) -> OverlayResponse {
        if self.typing {
            return self.handle_typing(action);
        }
        let max = self.max_scroll.get();

        match action {
            // a filter goes first, then the help (MAX-274)
            DialogAction::Close if self.filter.is_some() => {
                self.clear_filter();
                OverlayResponse::Handled
            }
            DialogAction::Close => OverlayResponse::Close,
            DialogAction::Pick(PopupTarget::HelpFilter) => {
                self.typing = true;
                self.filter.get_or_insert_default();
                OverlayResponse::Handled
            }
            DialogAction::HandleKey(key) if key.code == KeyCode::Char('/') => {
                self.typing = true;
                self.filter.get_or_insert_default();
                OverlayResponse::Handled
            }
            DialogAction::Pick(PopupTarget::HelpTab(category)) => {
                // picking a tab leaves the filter
                self.clear_filter();
                self.category = category;
                self.scroll = 0;
                self.max_scroll.set(0);
                OverlayResponse::Handled
            }
            DialogAction::Right | DialogAction::CycleNext => {
                self.clear_filter();
                self.category = self.category.next();
                self.scroll = 0;
                self.max_scroll.set(0);
                OverlayResponse::Handled
            }
            DialogAction::Left | DialogAction::CyclePrev => {
                self.clear_filter();
                self.category = self.category.prev();
                self.scroll = 0;
                self.max_scroll.set(0);
                OverlayResponse::Handled
            }
            DialogAction::Down => {
                self.scroll = self.scroll.saturating_add(1).min(max);
                OverlayResponse::Handled
            }
            DialogAction::Up => {
                self.scroll = self.scroll.saturating_sub(1);
                OverlayResponse::Handled
            }
            DialogAction::PageDown => {
                self.scroll = self.scroll.saturating_add(5).min(max);
                OverlayResponse::Handled
            }
            DialogAction::PageUp => {
                self.scroll = self.scroll.saturating_sub(5);
                OverlayResponse::Handled
            }
            DialogAction::Home => {
                self.scroll = 0;
                OverlayResponse::Handled
            }
            DialogAction::End => {
                self.scroll = max;
                OverlayResponse::Handled
            }
            // the config folder, from any tab (MAX-163)
            DialogAction::Pick(PopupTarget::ConfigPath(index)) => copy_config_path(settings, index),
            DialogAction::HandleKey(key) if key.code == KeyCode::Char('c') => {
                copy_config_path(settings, 0)
            }
            _ => OverlayResponse::Handled,
        }
    }

    /// The filter's field takes the keys: Enter keeps the filter and gives the keys back to the
    /// list, Esc clears it; each edit lists the matches from their top
    fn handle_typing(&mut self, action: DialogAction) -> OverlayResponse {
        let input = self.filter.get_or_insert_default();
        match action {
            DialogAction::Confirm => {
                self.typing = false;
                if self.query().is_none() {
                    self.filter = None;
                }
            }
            DialogAction::Close => self.clear_filter(),
            DialogAction::HandleKey(key) => {
                dispatch_input_key(input, key);
                self.scroll = 0;
            }
            DialogAction::Paste(text) => {
                paste_into_input(input, &text);
                self.scroll = 0;
            }
            _ => {}
        }
        OverlayResponse::Handled
    }

    fn clear_filter(&mut self) {
        self.filter = None;
        self.typing = false;
        self.scroll = 0;
    }
}

/// A tab's keys, or its commands, as rows: a command's key is its usage, its name left out;
/// what the filter looks through (MAX-274)
pub fn tab_rows(app: &App, category: HelpCategory) -> Vec<KeyRow> {
    let resolver = &app.key_resolver;
    match category {
        HelpCategory::Prefix => with_named(
            &resolver.prefix_actions,
            |a| a.help(),
            &resolver.prefix_commands,
        ),
        HelpCategory::Direct => with_named(
            &resolver.direct_actions,
            |a| a.help(),
            &resolver.direct_commands,
        ),
        HelpCategory::Commands => {
            let command = |key: String, help: &str| KeyRow {
                key,
                name: String::new(),
                help: help.to_string(),
                order: Default::default(),
            };
            let named = (resolver.commands.iter()).map(|named| {
                let help = if named.help.is_empty() {
                    &named.run
                } else {
                    &named.help
                };
                command(named.name.clone(), help)
            });
            let specs = COMMANDS.iter().map(|spec| command(spec.usage(), spec.help));
            named.chain(specs).collect()
        }
        HelpCategory::CopyMode => {
            let (moves, scrolls) = copy_sections(app);
            moves.into_iter().chain(scrolls).collect()
        }
        HelpCategory::Search => key_rows(&resolver.search_actions, |a| a.help().to_string()),
        HelpCategory::LineMode => with_named(
            &resolver.line_actions,
            |a| a.help(),
            &resolver.line_commands,
        ),
        HelpCategory::TerminalMode => with_named(
            &resolver.terminal_actions,
            |a| a.help(),
            &resolver.terminal_commands,
        ),
        HelpCategory::Dialog => key_rows(&resolver.dialog_actions, |a| a.help().to_string()),
    }
}

/// Copy mode's keys in two sections: the moves and the keys running a named command, then the
/// scrolls, which move the view and not the cursor
pub fn copy_sections(app: &App) -> (Vec<KeyRow>, Vec<KeyRow>) {
    let resolver = &app.key_resolver;
    let (scrolls, moves): (Vec<_>, Vec<_>) = resolver
        .copy_actions
        .iter()
        .partition(|(_, action)| action.is_scroll());
    let moves = key_rows(moves, |action| action.help().to_string());
    // the copy keys running a named command, and the direct ones no copy key takes
    // (MAX-239)
    let taken = |key: &KeyPattern| {
        resolver.copy_actions.contains_key(key) || resolver.copy_commands.contains_key(key)
    };
    let direct_named = (resolver.direct_commands.iter()).filter(|(key, _)| !taken(key));
    let mut bound = key_rows(&resolver.copy_commands, |command| command.help.clone());
    bound.extend(key_rows(direct_named, |command| command.help.clone()));
    let scrolls = key_rows(scrolls, |action| action.help().to_string());
    // the direct scroll and pan keys a copy key doesn't take reach copy mode (MAX-143)
    let direct = key_rows(
        resolver
            .direct_actions
            .iter()
            .filter(|(k, action)| action.is_navigation() && !taken(k)),
        |action| action.help().to_string(),
    );

    let moves = moves.into_iter().chain(bound).collect();
    let scrolls = scrolls.into_iter().chain(direct).collect();
    (moves, scrolls)
}

/// One key of a tab: the key, the name of what it runs, and that one's help (MAX-239)
#[derive(Clone)]
pub struct KeyRow {
    pub key: String,
    pub name: String,
    pub help: String,
    pub order: (u8, u8, u32, bool),
}

/// The rows of `bindings` in the help's key order, the help of each from `help`
fn key_rows<'a, A: std::fmt::Display + 'a>(
    bindings: impl IntoIterator<Item = (&'a KeyPattern, &'a A)>,
    help: impl Fn(&A) -> String,
) -> Vec<KeyRow> {
    let mut rows: Vec<_> = (bindings.into_iter())
        .map(|(key, action)| KeyRow {
            key: key.to_string(),
            name: action.to_string(),
            help: help(action),
            order: key.help_order(),
        })
        .collect();
    rows.sort_by_key(|row| row.order);
    rows
}

/// The rows of a section's actions and of its keys running a named command (MAX-239), in
/// the help's key order
fn with_named<A: std::fmt::Display>(
    actions: &HashMap<KeyPattern, A>,
    help: impl Fn(&A) -> &'static str,
    commands: &HashMap<KeyPattern, BoundCommand>,
) -> Vec<KeyRow> {
    let mut rows = key_rows(actions, |action| help(action).to_string());
    rows.extend(key_rows(commands, |command| command.help.clone()));
    rows.sort_by_key(|row| row.order);
    rows
}
