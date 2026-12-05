use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Padding, Scrollbar, ScrollbarOrientation, ScrollbarState},
};

use unicode_width::UnicodeWidthStr;

use crate::{
    app::types::ScrollbarMap,
    configs::{KeyPattern, KeyResolver, ThemeConfig, keybindings::KeyBindingDialogAction},
    overlays::PopupTarget,
    ui::common::popup_area,
};

pub mod alert;
pub mod clients;
pub mod command_line;
pub mod directory;
pub mod filepath;
pub mod help;
pub mod marks;
pub mod menu;
pub mod notices;
pub mod notifications;
pub mod profiles;
pub mod query;
pub mod reconfigure;
pub mod resize;
pub mod sessions;
pub mod settings;
pub mod triggers;

/// Width of the form popups (settings, serial, logging, resize) and of the alerts
pub const FORM_WIDTH: u16 = 48;

/// The frame every popup shares: a title and the key hints set in by a space, and one row and
/// column of padding around the content
pub fn popup_block<'a>(title: &str, hints: &Hints<'a>, theme: &ThemeConfig) -> Block<'a> {
    let mut block = Block::bordered()
        .border_style(*theme.popup.border)
        .style(*theme.popup.background)
        .padding(Padding::uniform(1))
        .title(Span::styled(format!(" {title} "), *theme.popup.title));
    if !hints.line.spans.is_empty() {
        let mut spans = hints.line.spans.clone();
        spans.insert(0, Span::raw(" "));
        spans.push(Span::raw(" "));
        block = block.title_bottom(Line::from(spans));
    }
    block
}

/// The part of a popup's inner area where content `width` wide sits centered: from its
/// indent to the right edge, so a longer line is cut no sooner than without it
pub fn centered(inner: Rect, width: u16) -> Rect {
    let indent = inner.width.saturating_sub(width) / 2;
    Rect {
        x: inner.x + indent,
        width: inner.width - indent,
        ..inner
    }
}

/// A centered popup as tall as `lines` inside `popup_block`
pub fn form_area(parent: Rect, width: u16, lines: usize) -> Rect {
    popup_area(parent, width, lines as u16 + 4)
}

/// Row `y` of a popup's inner area, as a click target (MAX-113): cut to the area
pub fn row_area(inner: Rect, y: usize) -> Rect {
    Rect::new(inner.x, inner.y + y as u16, inner.width, 1).intersection(inner)
}

/// A popup's scrollbar in the column `bar`, for content scrolled to `position` of
/// `max_scroll` with `visible` rows shown: the help's, the settings', the session browser's
/// (MAX-175). Returns it as drawn, for a popup whose list the mouse scrolls by it (MAX-221)
pub fn render_scrollbar(
    frame: &mut Frame,
    bar: Rect,
    (position, max_scroll, visible): (usize, usize, usize),
    theme: &ThemeConfig,
) -> ScrollbarMap {
    let mut state = ScrollbarState::new(max_scroll)
        .viewport_content_length(visible)
        .position(position);
    let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(Some("▲"))
        .end_symbol(Some("▼"))
        .thumb_symbol("█")
        .track_symbol(Some("│"))
        .thumb_style(*theme.ui.scrollbar_thumb)
        .track_style(*theme.ui.scrollbar_track)
        .begin_style(*theme.ui.scrollbar_thumb)
        .end_style(*theme.ui.scrollbar_thumb);
    frame.render_stateful_widget(scrollbar, bar, &mut state);
    ScrollbarMap {
        area: bar,
        max: max_scroll,
        position,
        view: visible,
    }
}

/// `text` cut to `width` columns, `…` in its last one when it's cut, for prose: its start says
/// the most. A path, an address or a device name says the most at its end: `cut_middle`
pub fn cut(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }
    let mut cut = String::new();
    for c in text.chars() {
        let next = cut.width() + c.to_string().width();
        if next + 1 > width {
            break;
        }
        cut.push(c);
    }
    cut.truncate(cut.trim_end().len());
    cut.push('…');
    cut
}

/// `text` cut to `width` columns in its middle, `…` between its start and its end (MAX-279):
/// the end gets the larger half and any column the start leaves, being where a serial number,
/// a part number or a port's suffix is. A path is cut between whole folders, its file name
/// kept whole, when that fits (MAX-274, `cut_path`). Nothing left for a width of 0
pub fn cut_middle(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }
    if let Some(cut) = cut_path(text, width) {
        return cut;
    }
    let Some(room) = width.checked_sub(1) else {
        return String::new();
    };
    // the characters of one end that fit in `room` columns
    let take = |chars: &mut dyn Iterator<Item = char>, room: usize| {
        let mut kept = Vec::new();
        let mut used = 0;
        for c in chars {
            let c_width = c.to_string().width();
            if used + c_width > room {
                break;
            }
            used += c_width;
            kept.push(c);
        }
        (kept, used)
    };
    let (head, used) = take(&mut text.chars(), room / 2);
    let (mut tail, _) = take(&mut text.chars().rev(), room - used);
    tail.reverse();
    let mut cut: String = head.into_iter().collect();
    cut.push('…');
    cut.extend(tail);
    cut
}

/// A path cut between whole folders (MAX-274): its first folder, `…`, then as many of its last
/// folders as fit and its file name whole, `/srv/…/themes/dark.toml`. `None` for text that
/// isn't a path (`/`, `~`, `.`, `\\` or a drive letter first: not `tcp://host`), or when its
/// first folder, `…` and its name don't fit
fn cut_path(text: &str, width: usize) -> Option<String> {
    let bytes = text.as_bytes();
    let drive = bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && matches!(bytes.get(1..3), Some(b":\\" | b":/"));
    if !text.starts_with(['/', '~', '.', '\\']) && !drive {
        return None;
    }
    let separator = |c: char| matches!(c, '/' | '\\');
    let separators: Vec<usize> = (text.char_indices())
        .filter(|&(_, c)| separator(c))
        .map(|(at, _)| at)
        .collect();
    // the head ends with the separator after the first folder: `/srv/`, `~/`, `C:\`
    let head = 1 + *separators
        .iter()
        .find(|&&at| text[..at].contains(|c: char| !separator(c)))?;
    let fits = |at: usize| text[..head].width() + 1 + text[at..].width() <= width;
    // the tail from a separator: the name, then a folder more while it fits
    let tail = (separators.iter().rev())
        .take_while(|&&at| at >= head && fits(at))
        .last()?;
    Some(format!("{}…{}", &text[..head], &text[*tail..]))
}

/// A section header inside a popup
pub fn section<'a>(title: &'a str, theme: &ThemeConfig) -> Line<'a> {
    Line::from(Span::styled(
        title,
        Style::default()
            .fg(theme.palette.ternary)
            .add_modifier(Modifier::BOLD),
    ))
}

/// A popup's key hints as drawn, and for the mouse where each button is in the line (start
/// column, width: see `hint_spans`) and the target a click on it runs (MAX-125)
#[derive(Default)]
pub struct Hints<'a> {
    pub line: Line<'a>,
    spots: Vec<(u16, u16, PopupTarget)>,
}

impl Hints<'_> {
    /// The hints as click targets, their line drawn from `(x, y)`, cut to `clip`
    pub fn push_targets(
        &self,
        (x, y): (u16, u16),
        clip: Rect,
        targets: &mut Vec<(Rect, PopupTarget)>,
    ) {
        push_spots(self.spots.iter().copied(), (x, y), clip, targets);
    }

    /// The hints as click targets in the bottom border of a `popup_block` drawn on `area`
    pub fn push_block_targets(&self, area: Rect, targets: &mut Vec<(Rect, PopupTarget)>) {
        // after the corner and the space `popup_block` puts before them
        let at = (area.x + 2, area.bottom().saturating_sub(1));
        self.push_targets(at, area, targets);
    }
}

/// The buttons of a `hint_spans` line drawn from `(x, y)`, as click targets cut to `clip`.
/// Each button's cells are also pushed as a `PopupTarget::Button`, for its hover
pub fn push_spots(
    spots: impl IntoIterator<Item = (u16, u16, PopupTarget)>,
    (x, y): (u16, u16),
    clip: Rect,
    targets: &mut Vec<(Rect, PopupTarget)>,
) {
    for (start, width, target) in spots {
        // the spots count from the column before the line: none left of the screen
        let left = x as i32 + start as i32 - 1;
        let width = (width as i32 + left.min(0)).max(0) as u16;
        let area = Rect::new(left.max(0) as u16, y, width, 1).intersection(clip);
        if !area.is_empty() {
            targets.push((area, target));
            targets.push((area, PopupTarget::Button));
        }
    }
}

/// A button's look under the mouse: filled in the keys' color, so the whole button lights up
/// as one, as the status bar's `[?]` and `[≡]` do
pub fn button_hover(theme: &ThemeConfig) -> Style {
    Style::new().bg(theme.palette.secondary).fg(Color::Black)
}

/// The key of a hint, in the accent color: a tag beside the action it runs
pub fn hint_key_style(theme: &ThemeConfig) -> Style {
    Style::default().fg(theme.palette.secondary)
}

/// The label of a hint, in the text's color: the action, what the eye looks for
pub fn hint_label_style(theme: &ThemeConfig) -> Style {
    Style::default().fg(theme.palette.text)
}

/// Hints like `Enter Apply · Esc Cancel` from the user's `[dialog]` (MAX-73).
/// Each action shows its first key, so hints fit the narrow popups; a hint with no key bound is
/// left out. A text input popup types every key that is not modal (see
/// `KeyPattern::is_modal`), so only modal keys are shown there. A hint of several actions is a
/// button per key (see `hint_spans`)
pub fn key_hints<'a>(
    resolver: &KeyResolver,
    is_text_input: bool,
    hints: &[(&[KeyBindingDialogAction], &'a str)],
    theme: &ThemeConfig,
) -> Hints<'a> {
    let hints = hints.iter().map(|&(actions, label)| {
        let keys = actions.iter().filter_map(|&action| {
            let key = resolver
                .dialog_keys(action)
                .into_iter()
                .find(|key| !is_text_input || key.is_modal())?;
            Some((key, PopupTarget::Hint(action)))
        });
        (keys.collect(), label)
    });
    let (line, spots) = hint_spans(hints, theme);
    Hints { line, spots }
}

/// Each hint's keys then its label, the hints apart by ` · `; a hint with no key is left out.
/// Also the buttons, for the mouse: where each is in the line with the value a click on it
/// runs. A hint is one button, its keys, label and the space between them, and the space on
/// each side of it (from the ` · `, or the one the caller leaves around the line), so its
/// hover lights up a button and not two words. Its keys run the same value (`Esc/Enter Quit`,
/// aliases). A hint whose keys run different values (`←/→ Tab`) is a button per key instead,
/// its label only text. A button's column counts from the column before the line, for the
/// space before the first one: `push_spots` places them
pub fn hint_spans<'a, T: Copy + PartialEq>(
    hints: impl IntoIterator<Item = (Vec<(KeyPattern, T)>, &'a str)>,
    theme: &ThemeConfig,
) -> (Line<'a>, Vec<(u16, u16, T)>) {
    let (key_style, label_style) = (hint_key_style(theme), hint_label_style(theme));
    let muted = Style::default().fg(theme.palette.text_muted);
    let mut spans = Vec::new();
    let mut spots = Vec::new();
    // the column before the line is 0
    let mut col = 1;

    for (keys, label) in hints {
        let Some(&(_, first)) = keys.first() else {
            continue;
        };
        if !spans.is_empty() {
            spans.push(Span::styled(" · ", muted));
            col += 3;
        }
        let names: Vec<String> = keys.iter().map(|(key, _)| key.to_string()).collect();
        let keys_text = names.join("/");
        let width = (keys_text.width() + 1 + label.width()) as u16;
        if keys.iter().all(|&(_, value)| value == first) {
            spots.push((col - 1, width + 2, first));
        } else {
            let mut at = col;
            for ((_, value), name) in keys.iter().zip(&names) {
                let name_width = name.width() as u16;
                spots.push((at, name_width, *value));
                at += name_width + 1;
            }
        }
        col += width;
        spans.push(Span::styled(keys_text, key_style));
        spans.push(Span::styled(format!(" {label}"), label_style));
    }

    (Line::from(spans), spots)
}

#[cfg(test)]
#[path = "../tests/ui/popups.rs"]
mod tests;
