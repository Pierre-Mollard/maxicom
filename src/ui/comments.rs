//! A comment's rows (MAX-297): at the very left a `┃` bar in the color of who put it there,
//! its name (`[claude] `, none for the user's own), then its text, word-wrapped to the view,
//! every row after the first indented past the name; the comment style's background across
//! the whole row. A line's comments drawn together, with a padding row above, between and
//! below them (`comments.padding`)

use ratatui::{
    style::Color,
    text::{Line, Span},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{
    app::App,
    comments::{Comment, CommentSource},
    configs::{ThemeConfig, settings::CommentBar},
};

/// The bar on the left of every row of a comment, before its text
pub const COMMENT_BAR: &str = "┃ ";

/// The bar in the history's left border cell (`comments.bar = "border"`): the text starts on
/// the view's first column
pub const COMMENT_BAR_IN_BORDER: &str = "┃";

/// How a line's comments are drawn: the columns of a row, its bar, whether padding rows set
/// them apart. With the bar in the border, a row is one column wider than the view, drawn
/// from the border's cell
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommentLook {
    pub width: usize,
    pub bar: &'static str,
    pub padding: bool,
}

/// Where a view's comment rows start and how they look, for a view whose rows run from column
/// `left` to column `right` (MAX-297, one place for both modes since MAX-303). Line mode gives
/// its content's edges (its timestamps are part of each line); terminal mode starts at its
/// timestamp gutter, so a comment row covers the gutter too.
///
/// The bar goes before the text (`comments.bar = "inset"`, `┃ ` beside the left border), or in
/// the border's cell itself (`"border"`): the rows then start one column left of `left`, and
/// are one column wider, so the text starts on the view's first column. That needs a border
/// there: without borders shown, or at the screen's edge, the bar stays inset. Returns the
/// rows' first column, and the look `line_comments_rows` draws them with
pub fn comment_look(app: &App, left: u16, right: u16) -> (u16, CommentLook) {
    let in_border =
        app.settings().comments.bar == CommentBar::Border && app.show_borders() && left > 0;
    let x = left - u16::from(in_border);
    let look = CommentLook {
        width: usize::from(right.saturating_sub(x)),
        bar: match in_border {
            true => COMMENT_BAR_IN_BORDER,
            false => COMMENT_BAR,
        },
        padding: app.settings().comments.padding,
    };
    (x, look)
}

/// The rows of a line's `comments`, in order, each with its comment's id. With `look`'s
/// padding, a row above, between and below the expanded ones; the collapsed ones a row each,
/// next to each other
pub fn line_comments_rows<'a>(
    comments: impl IntoIterator<Item = &'a Comment>,
    look: CommentLook,
    theme: &ThemeConfig,
) -> Vec<(Line<'static>, u64)> {
    let mut rows = Vec::new();
    let mut last: Option<&Comment> = None;
    for comment in comments {
        // above an expanded one, and between an expanded one and the next
        let after_expanded = last.is_some_and(|last| !last.collapsed);
        if look.padding && (!comment.collapsed || after_expanded) {
            rows.push((padding_row(&comment.source, look, theme), comment.id));
        }
        let drawn = match comment.collapsed {
            true => vec![collapsed_row(comment, look, theme)],
            false => comment_rows(comment, look, theme),
        };
        rows.extend(drawn.into_iter().map(|row| (row, comment.id)));
        last = Some(comment);
    }
    if look.padding
        && let Some(last) = last.filter(|last| !last.collapsed)
    {
        rows.push((padding_row(&last.source, look, theme), last.id));
    }
    rows
}

/// A row of the comment's bar and background only
fn padding_row(source: &CommentSource, look: CommentLook, theme: &ThemeConfig) -> Line<'static> {
    let style = *theme.ui.comment;
    let bar = Span::styled(look.bar, style.fg(source_color(source, theme)));
    let rest = " ".repeat(look.width.saturating_sub(look.bar.width()));
    Line::from(vec![bar, Span::styled(rest, style)])
}

/// The color of who put a comment there: its bar and its name
pub fn source_color(source: &CommentSource, theme: &ThemeConfig) -> Color {
    let palette = &theme.palette;
    match source {
        CommentSource::User => palette.main,
        CommentSource::Trigger(_) => palette.secondary,
        CommentSource::Profile(_) => palette.ternary,
        CommentSource::Client(_) => palette.api,
    }
}

/// The name shown before a comment's text, none for the user's own
fn source_name(source: &CommentSource) -> Option<&str> {
    match source {
        CommentSource::User => None,
        CommentSource::Trigger(name) => Some(name),
        CommentSource::Profile(hook) => Some(hook),
        CommentSource::Client(name) => Some(name.as_deref().unwrap_or("client")),
    }
}

/// `[name] `, its name cut with `…` to fit `room` columns, none when even `[…] ` doesn't
fn shown_name(name: &str, room: usize) -> String {
    let full = format!("[{name}] ");
    if full.width() <= room {
        return full;
    }
    // `[`, `…`, `] ` around what is kept
    let Some(mut left) = room.checked_sub(4).filter(|&left| left > 0) else {
        return String::new();
    };
    let kept: String = (name.chars())
        .take_while(|c| match left.checked_sub(c.width().unwrap_or(0)) {
            Some(rest) => {
                left = rest;
                true
            }
            None => false,
        })
        .collect();
    format!("[{kept}…] ")
}

/// Where a comment's text goes on its rows: its name (none for the user's), the indent of
/// the rows after the first, the columns left for the text
struct TextPlace {
    name: Option<String>,
    indent: usize,
    room: usize,
}

impl TextPlace {
    fn of(comment: &Comment, look: CommentLook) -> Self {
        // the name, the indent of the rows after the first, cut to half the room at most
        let room_after_bar = look.width.saturating_sub(look.bar.width());
        let name = source_name(&comment.source).map(|name| shown_name(name, room_after_bar / 2));
        let indent = name.as_deref().map_or(0, str::width);
        let room = room_after_bar.saturating_sub(indent).max(1);
        Self { name, indent, room }
    }
}

/// `comment` collapsed: its first row's start, `…` and how many rows it hides, on one row; as
/// it is when it fits on one
fn collapsed_row(comment: &Comment, look: CommentLook, theme: &ThemeConfig) -> Line<'static> {
    let mut rows = comment_rows(comment, look, theme);
    if rows.len() <= 1 {
        return rows.pop().unwrap_or_default();
    }
    let style = *theme.ui.comment;
    let marked = style.fg(source_color(&comment.source, theme));
    let TextPlace { name, room, .. } = TextPlace::of(comment, look);
    let folded = format!("… (+{})", rows.len() - 1);
    let first = comment.text.split('\n').next().unwrap_or_default();
    let text = cut(first, room.saturating_sub(folded.width()));
    let lead = name.unwrap_or_default();
    let used = look.bar.width() + lead.width() + text.width() + folded.width();
    Line::from(vec![
        Span::styled(look.bar, marked),
        Span::styled(lead, marked),
        Span::styled(text, style),
        Span::styled(folded, marked),
        Span::styled(" ".repeat(look.width.saturating_sub(used)), style),
    ])
}

/// The start of `text` that fits `room` columns, without the spaces it ends on
fn cut(text: &str, room: usize) -> String {
    let mut width = 0;
    let kept: String = (text.chars())
        .take_while(|c| {
            width += c.width().unwrap_or(0);
            width <= room
        })
        .collect();
    kept.trim_end().to_string()
}

/// `comment`'s rows, `look`'s width and bar
pub fn comment_rows(
    comment: &Comment,
    look: CommentLook,
    theme: &ThemeConfig,
) -> Vec<Line<'static>> {
    let CommentLook { width, bar, .. } = look;
    let style = *theme.ui.comment;
    let marked = style.fg(source_color(&comment.source, theme));
    let TextPlace { name, indent, room } = TextPlace::of(comment, look);

    let texts = comment.text.split('\n').flat_map(|line| wrap(line, room));
    texts
        .enumerate()
        .map(|(idx, text)| {
            let mut spans = vec![Span::styled(bar, marked)];
            let lead = match (idx, &name) {
                (0, Some(name)) => Span::styled(name.clone(), marked),
                _ => Span::styled(" ".repeat(indent), style),
            };
            let used = bar.width() + lead.width() + text.width();
            spans.push(lead);
            spans.push(Span::styled(text, style));
            spans.push(Span::styled(" ".repeat(width.saturating_sub(used)), style));
            Line::from(spans)
        })
        .collect()
}

/// `text` cut into rows of `room` columns at most, between words when it can, a word longer
/// than a row cut where it reaches the end; an empty text is one empty row
fn wrap(text: &str, room: usize) -> Vec<String> {
    let mut rows = Vec::new();
    let mut row = String::new();
    let mut row_width = 0;
    for word in text.split_inclusive(' ') {
        let word_width = word.trim_end().width();
        if row_width + word_width > room && row_width > 0 {
            rows.push(std::mem::take(&mut row).trim_end().to_string());
            row_width = 0;
        }
        for c in word.chars() {
            let c_width = c.width().unwrap_or(0);
            if row_width + c_width > room && c != ' ' && row_width > 0 {
                rows.push(std::mem::take(&mut row));
                row_width = 0;
            }
            row.push(c);
            row_width += c_width;
        }
    }
    rows.push(row.trim_end().to_string());
    rows
}

#[cfg(test)]
#[path = "../tests/ui/comments.rs"]
mod tests;
