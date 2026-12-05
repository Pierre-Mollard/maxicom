use ratatui::{
    Frame,
    buffer::{Buffer, Cell},
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Scrollbar, ScrollbarOrientation},
};

use std::fmt::Write;

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{
    app::{
        App,
        marks::{MarkOwner, Marks},
        search::{MAX_SEARCH_MATCHES, SearchDirection, SearchModeKind, find_case_insensitive_iter},
        types::{ClickAction, ClickTarget, FlashOrigin, FocusTarget, PromptMap},
    },
    configs::{
        KeyBindingAction, KeyBindingCopyAction, KeyBindingSearchAction, KeywordHighlight, Mode,
        ThemeConfig,
    },
    glyphs::drawn_text,
    ui::{
        comments::COMMENT_BAR_IN_BORDER,
        popups::{button_hover, hint_spans},
    },
};

/// A copy cursor's ghost drawn on a selected cell (MAX-262): its style with both backgrounds
/// averaged, so the cell still reads as selected; the ghost alone when either isn't RGB (a
/// named color has no value to mix)
pub fn ghost_over(under: Style, ghost: Style) -> Style {
    match (under.bg, ghost.bg) {
        (Some(Color::Rgb(r1, g1, b1)), Some(Color::Rgb(r2, g2, b2))) => {
            let mid = |a: u8, b: u8| ((u16::from(a) + u16::from(b)) / 2) as u8;
            ghost.bg(Color::Rgb(mid(r1, r2), mid(g1, g2), mid(b1, b2)))
        }
        _ => ghost,
    }
}

/// The device's titles to show, as `show_device_title` and `show_device_icon_name` ask, drawn
/// as the screen draws its cells; the icon name only when it differs from the title (OSC 0
/// sets both) (MAX-275)
fn device_titles(app: &App) -> Option<String> {
    let ui = &app.settings().ui;
    let tm = &app.terminal_mode;
    let title = tm.device_title().filter(|_| ui.show_device_title);
    let icon = (tm.device_icon_name())
        .filter(|_| ui.show_device_icon_name)
        .filter(|&icon| Some(icon) != title);
    let parts: Vec<&str> = [title, icon].into_iter().flatten().collect();
    if parts.is_empty() {
        return None;
    }
    let text = parts.join(" | ");
    Some(drawn_text(&text, ui.draw_zero_width, ui.draw_unsure_width).into_owned())
}

/// `text` cut to at most `width` columns, a wide char that doesn't fit whole left out
fn cut_to_width(text: &str, width: usize) -> &str {
    let mut used = 0;
    for (i, c) in text.char_indices() {
        used += c.width().unwrap_or(0);
        if used > width {
            return &text[..i];
        }
    }
    text
}

/// The history box's title, ` maxicom `; with `title_details` also the alerts (`!` for missed
/// content, `● REC`), the mode (MAX-274: the status bar says it already), the sizes, the
/// scroll, the pan and the prefix. What doesn't fit in
/// `room` columns is left out whole, never cut: the details from the last one, then the
/// prefix, then the alerts; without room for the name, no title (MAX-137). The device's title
/// goes after the name in the room left, cut to fit (MAX-275)
pub fn monitor_title(app: &App, area: &Rect, room: u16) -> String {
    let title = monitor_title_parts(app, area, room);
    let Some(device) = device_titles(app) else {
        return title;
    };
    let name = "maxicom";
    let name_end = title.find(name).map(|at| at + name.len());
    // ` | ` and at least one column of the device's title
    let left = (room as usize).saturating_sub(title.width());
    let (Some(at), true) = (name_end, left > 3) else {
        return title;
    };
    let device = cut_to_width(&device, left - 3);
    if device.is_empty() {
        return title;
    }
    format!("{} | {device}{}", &title[..at], &title[at..])
}

fn monitor_title_parts(app: &App, area: &Rect, room: u16) -> String {
    let view = format!(
        "VIEW {}x{}",
        area.width.saturating_sub(2),
        area.height.saturating_sub(2)
    );
    let logging = app.recording().is_some();
    let (mut details, missed, scroll_offset, pan_offset) = match app.settings().mode {
        Mode::Terminal => {
            let tm = &app.terminal_mode;
            let (rows, cols) = tm.vt100_screen().size();
            (
                vec!["TERMINAL".to_string(), format!("VT {cols}x{rows}"), view],
                tm.is_new_content_missed(),
                tm.vt100_screen().scrollback(),
                tm.pan_offset(),
            )
        }
        Mode::Line => {
            let lm = &app.line_mode;
            (
                vec!["LINE".to_string(), view],
                lm.is_new_content_missed(),
                lm.scroll_status().offset_from_bottom,
                lm.x_offset(),
            )
        }
    };
    let name = "maxicom";
    let compose = |alerts: &[&str], details: &[String], prefix: bool| {
        let mut title = String::from(" ");
        for alert in alerts {
            title.push_str(alert);
            title.push(' ');
        }
        title.push_str(name);
        if !details.is_empty() {
            let _ = write!(title, " [{}]", details.join(" | "));
        }
        if prefix {
            title.push_str(" | PREFIX");
        }
        title.push(' ');
        title
    };
    let fits = |title: &String| title.width() <= room as usize;

    if !app.settings().ui.title_details {
        return Some(compose(&[], &[], false))
            .filter(fits)
            .unwrap_or_default();
    }
    let alerts: Vec<&str> = [(missed, "!"), (logging, "● REC")]
        .into_iter()
        .filter_map(|(on, alert)| on.then_some(alert))
        .collect();
    details.push(if scroll_offset > 0 {
        format!("SCROLL +{scroll_offset}")
    } else {
        "LIVE".to_string()
    });
    if pan_offset > 0 {
        details.push(format!("PAN +{pan_offset}"));
    }
    let prefix = app.is_prefix_active();

    (0..=details.len())
        .rev()
        .map(|count| compose(&alerts, &details[..count], prefix))
        .chain([compose(&alerts, &[], false), compose(&[], &[], false)])
        .find(fits)
        .unwrap_or_default()
}

pub fn monitor_bottom_title<'a>(app: &App, theme: &ThemeConfig) -> Vec<Line<'a>> {
    let mut titles = Vec::with_capacity(2);
    let arrow_style = Style::default()
        .fg(theme.palette.secondary)
        .add_modifier(Modifier::BOLD);

    if let Some(left) = pan_left_indicator(app) {
        titles
            .push(Line::from(vec![Span::raw(" "), Span::styled(left, arrow_style)]).left_aligned());
    }

    if let Some(right) = pan_right_indicator(app) {
        titles.push(
            Line::from(vec![Span::styled(right, arrow_style), Span::raw(" ")]).right_aligned(),
        );
    }

    titles
}

/// The parts of the history's title a click runs (MAX-143): `SCROLL +n` back to the live view,
/// `PAN +n` to the left edge. The title starts on the column after the border's corner
pub fn monitor_title_targets(title: &str, outer: Rect, hover: Style) -> Vec<ClickTarget> {
    [
        ("SCROLL +", KeyBindingAction::ScrollToBottom),
        ("PAN +", KeyBindingAction::PanHome),
    ]
    .into_iter()
    .filter_map(|(part, action)| {
        let start = title.find(part)?;
        let digits = title[start + part.len()..]
            .chars()
            .take_while(char::is_ascii_digit)
            .count();
        let x = outer.x + 1 + title[..start].width() as u16;
        let width = (part.len() + digits) as u16;
        Some(ClickTarget {
            area: Rect::new(x, outer.y, width, 1).intersection(outer),
            action: ClickAction::Run(action),
            hover: Some(hover),
        })
    })
    .collect()
}

/// The pan arrows of the history's bottom border (`monitor_bottom_title`) as click targets
/// (MAX-143): `◀ (n)` pans left, `(n) ▶` right. Each is a space away from its corner
pub fn monitor_bottom_targets(app: &App, outer: Rect, hover: Style) -> Vec<ClickTarget> {
    let y = outer.bottom().saturating_sub(1);
    let target = |x: u16, text: &str, action| ClickTarget {
        area: Rect::new(x, y, text.width() as u16, 1).intersection(outer),
        action: ClickAction::Run(action),
        hover: Some(hover),
    };
    let left =
        pan_left_indicator(app).map(|left| target(outer.x + 2, &left, KeyBindingAction::PanLeft));
    let right = pan_right_indicator(app).map(|right| {
        let x = outer.right().saturating_sub(2 + right.width() as u16);
        target(x, &right, KeyBindingAction::PanRight)
    });
    left.into_iter().chain(right).collect()
}

pub fn pan_left_indicator(app: &App) -> Option<String> {
    app.pan_left_status()
        .filter(|&cols| cols > 0)
        .map(|cols| format!("◀ ({})", cols))
}

pub fn pan_right_indicator(app: &App) -> Option<String> {
    app.pan_right_status().and_then(|(cols, explored)| {
        if cols == 0 {
            return None;
        }

        let alert = if app.settings().mode == crate::configs::Mode::Line
            && cols > explored.saturating_sub(app.line_mode.x_offset())
        {
            "!"
        } else {
            ""
        };

        Some(format!("{}({}) ▶", alert, cols))
    })
}

/// Draws the search bar; returns its hints as click targets (MAX-131), and where its query is
/// for a click in it. Closed, in copy mode with its matches kept, it shows the last search and
/// the copy keys going through its matches, without a cursor (MAX-215)
pub fn render_search_bar(
    app: &App,
    frame: &mut Frame,
    area: Rect,
    theme: &ThemeConfig,
) -> (Vec<ClickTarget>, Option<PromptMap>) {
    // in the history's bottom border, or on the row the layout leaves it (MAX-218)
    let in_border = !app.search_bar_row();
    let s = app.search();

    let query_str = s.query_str();
    let visual_cursor = s.query.visual_cursor() as u16;
    let match_count = s.matches_count();
    let current_pos = s.current_match_display();

    let stats_style = if match_count > 0 {
        Style::default().fg(theme.palette.text_good)
    } else if !query_str.is_empty() {
        Style::default().fg(theme.palette.text_warn)
    } else {
        Style::default().fg(theme.palette.text_muted)
    };

    // as typed in vi: `/` forward, `?` backward, the query right after (MAX-218)
    let label = match s.direction {
        SearchDirection::Forward => " /",
        SearchDirection::Backward => " ?",
    };
    // the matches past the cap aren't counted
    let count = match match_count {
        MAX_SEARCH_MATCHES.. => format!("{MAX_SEARCH_MATCHES}+"),
        count => count.to_string(),
    };

    let muted = Style::default().fg(theme.palette.text_muted);
    let typed = Style::default()
        .fg(theme.palette.secondary)
        .add_modifier(Modifier::BOLD);
    // an empty query shows the last one dimmed, which Enter searches again (MAX-218)
    let query_span = if query_str.is_empty() && !s.last_query.is_empty() {
        Span::styled(format!("{} ", s.last_query), muted)
    } else {
        Span::styled(format!("{} ", query_str), typed)
    };

    // a text search, the default, has no tag; a byte search's is dimmed (MAX-218)
    let mut spans = Vec::with_capacity(6);
    if s.mode_kind == SearchModeKind::RawBytes {
        spans.push(Span::styled(" [bytes]", muted));
    }
    spans.push(Span::styled(label, typed));
    let query_col: usize = spans.iter().map(Span::width).sum();
    spans.push(query_span);
    let counter = Span::styled(format!("({current_pos}/{count})"), stats_style);

    // one key per action, like the popups; the hints that don't fit whole are left out, the
    // least needed ones first. A click on a key runs its action, on a label the first one
    let first_key = |action| {
        let keys = app.key_resolver.search_keys(action).into_iter().take(1);
        keys.map(move |key| (key, ClickAction::Search(action)))
    };
    let first_copy_key = |action| {
        let keys = app.key_resolver.copy_keys(action).into_iter().take(1);
        keys.map(move |key| (key, ClickAction::Copy(action)))
    };
    let hints: Vec<(Vec<_>, &str)> = if s.active {
        vec![
            (
                first_key(KeyBindingSearchAction::Next)
                    .chain(first_key(KeyBindingSearchAction::Previous))
                    .collect(),
                "Match",
            ),
            (
                first_key(KeyBindingSearchAction::Cancel).collect(),
                "Cancel",
            ),
            (first_key(KeyBindingSearchAction::Confirm).collect(), "Go"),
            (first_key(KeyBindingSearchAction::Kind).collect(), "Mode"),
        ]
    } else {
        vec![
            (
                first_copy_key(KeyBindingCopyAction::SearchNext)
                    .chain(first_copy_key(KeyBindingCopyAction::SearchPrev))
                    .collect(),
                "Match",
            ),
            (first_copy_key(KeyBindingCopyAction::Exit).collect(), "Exit"),
            (
                first_copy_key(KeyBindingCopyAction::Search).collect(),
                "Search",
            ),
            (
                first_copy_key(KeyBindingCopyAction::SearchBackward).collect(),
                "Back",
            ),
        ]
    };
    // in the border the bar starts 2 columns in and keeps a space before the corner
    let room = if in_border {
        area.width.saturating_sub(4)
    } else {
        area.width
    } as usize;
    // the counter and the hints at the bar's right end, so typing doesn't move them; after
    // the query when it's too long for that (MAX-218). The hints that fit there are shown
    let left_width: usize = spans.iter().map(Span::width).sum();
    let used = left_width + counter.width() + 4;
    let (hints, spots) = (0..=hints.len())
        .rev()
        .map(|count| hint_spans(hints[..count].iter().cloned(), theme))
        .find(|(line, _)| line.width() + used <= room)
        .unwrap_or_default();
    // a space before the counter, off the border line
    let counter_width = counter.width() + 1;
    let mut right = vec![Span::raw(" "), counter];
    if !hints.spans.is_empty() {
        right.push(Span::raw("  "));
        right.extend(hints.spans);
    }
    right.push(Span::raw(" "));
    let right_width: usize = right.iter().map(Span::width).sum();
    let right_col = room.saturating_sub(right_width).max(left_width);
    // where the hints start in the bar, after the counter and the two spaces before them; a
    // button's column counts from the one before (see `hint_spans`)
    let hints_col = (right_col + counter_width + 1) as u16;

    // under the view: on its bottom border, or the row the layout leaves it (MAX-218)
    let bar_y = area.y + area.height;
    let bar_x = if in_border { area.x + 2 } else { area.x };
    let targets = spots
        .into_iter()
        .map(|(col, width, action)| ClickTarget {
            area: Rect::new(bar_x + hints_col + col, bar_y, width, 1),
            action,
            hover: Some(button_hover(theme)),
        })
        .collect();
    // the query, right after the kind and the label, and a column past it for its end
    let query_x = bar_x + query_col as u16;
    let query = PromptMap {
        text_area: Rect::new(query_x, bar_y, query_str.width() as u16 + 1, 1),
        scroll: 0,
    };

    // cut at the bar's end; in the border, the border line shows between the two parts
    let bar_end = bar_x as usize + room;
    let buf = frame.buffer_mut();
    for (col, part) in [(0, &spans), (right_col, &right)] {
        let mut x = bar_x as usize + col;
        for span in part.iter() {
            let width = bar_end.saturating_sub(x);
            if width == 0 {
                break;
            }
            buf.set_stringn(x as u16, bar_y, &span.content, width, span.style);
            x += span.width();
        }
    }
    let (cursor_x, cursor_y) = (query_x + visual_cursor, bar_y);

    // kept in copy mode, its query isn't typed in: no cursor, no click in it
    if !s.active {
        return (targets, None);
    }
    if !app.is_app_focused() {
        let buf = frame.buffer_mut();
        if cursor_x < buf.area.width && cursor_y < buf.area.height {
            buf[(cursor_x, cursor_y)].set_style(Style::default().add_modifier(Modifier::REVERSED));
        }
    }
    frame.set_cursor_position((cursor_x, cursor_y));
    (targets, Some(query))
}

/// A centered `width` x `height` popup, cut to the screen when it is smaller
pub fn popup_area(parent: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(parent.width);
    let height = height.min(parent.height);
    let x = parent.x + (parent.width - width) / 2;
    let y = parent.y + (parent.height - height) / 2;
    Rect::new(x, y, width, height)
}

pub fn border_style_for(
    target: FocusTarget,
    current: FocusTarget,
    app_focused: bool,
    theme: &ThemeConfig,
) -> Style {
    if !app_focused {
        *theme.ui.border_app_unfocused
    } else if target == current {
        *theme.ui.border_panel_focused
    } else {
        *theme.ui.border_panel
    }
}

/// The start and end bytes of `hl`'s matches in `line`: as written, or in any case; with
/// `whole_word`, only those with no letter, digit or `_` against them (MAX-216). A `line_start`
/// rule matches the whole line, its trailing blanks left out, when it starts with the prefix
/// (MAX-229)
pub fn keyword_matches<'a>(
    line: &'a str,
    hl: &'a KeywordHighlight,
) -> impl Iterator<Item = (usize, usize)> + 'a {
    let found: Box<dyn Iterator<Item = (usize, usize)>> = if hl.line_start {
        let same =
            |c: char, p: char| c == p || (hl.ignore_case && c.to_lowercase().eq(p.to_lowercase()));
        let mut chars = line.chars();
        let starts = (hl.pattern.chars()).all(|p| chars.next().is_some_and(|c| same(c, p)));
        let prefix_end = line.len() - chars.as_str().len();
        let end = line.trim_end().len().max(prefix_end);
        Box::new(starts.then_some((0, end)).into_iter())
    } else if hl.ignore_case {
        find_case_insensitive_iter(line, &hl.pattern)
    } else {
        let len = hl.pattern.len();
        Box::new(
            line.match_indices(&hl.pattern)
                .map(move |(at, _)| (at, at + len)),
        )
    };
    let word_char = |c: char| c.is_alphanumeric() || c == '_';
    found.filter(move |&(start, end)| {
        let before = line[..start].chars().next_back();
        let after = line[end..].chars().next();
        !hl.whole_word || !(before.is_some_and(word_char) || after.is_some_and(word_char))
    })
}

/// `spans` with the rules' matches styled in, the spans' text matched as one line: each
/// match gets what its rule sets over the received style, later rules over earlier ones
/// (MAX-229). The spans are cut once, at every match's start and end (MAX-237)
pub fn highlight_spans(
    spans: Vec<Span<'static>>,
    highlights: &[KeywordHighlight],
) -> Vec<Span<'static>> {
    if highlights.is_empty() {
        return spans;
    }
    let text: String = spans.iter().map(|span| span.content.as_ref()).collect();
    // every match as chars `start..end` with its rule's style, in rule order
    let mut matches: Vec<(usize, usize, Style)> = Vec::new();
    for hl in highlights {
        if hl.pattern.is_empty() {
            continue;
        }
        // a rule's matches come in order: chars counted from the previous one
        let (mut byte, mut at) = (0, 0);
        for (start, end) in keyword_matches(&text, hl) {
            at += text[byte..start].chars().count();
            byte = start;
            let len = text[start..end].chars().count();
            if len > 0 {
                matches.push((at, at + len, hl.style));
            }
        }
    }
    if matches.is_empty() {
        return spans;
    }
    let mut cuts: Vec<usize> = matches
        .iter()
        .flat_map(|&(start, end, _)| [start, end])
        .collect();
    cuts.sort_unstable();
    cuts.dedup();

    let mut out = Vec::with_capacity(spans.len() + cuts.len());
    let mut span_start = 0;
    for span in spans {
        let span_end = span_start + span.content.chars().count();
        let touched = matches
            .iter()
            .any(|&(start, end, _)| start < span_end && end > span_start);
        if span_end == span_start || !touched {
            out.push(span);
            span_start = span_end;
            continue;
        }
        // the span in pieces between the cuts inside it, each with the matches covering it
        // patched over the received style, later rules over earlier ones
        let content = span.content.as_ref();
        // the byte offset of each char in the span, and of its end; `next` is the next one's char
        let mut offsets = content
            .char_indices()
            .map(|(at, _)| at)
            .chain([content.len()]);
        let mut next = 0;
        let mut piece = (span_start, 0);
        let ends = cuts
            .iter()
            .copied()
            .filter(|&cut| cut > span_start && cut < span_end)
            .chain([span_end]);
        for piece_end in ends {
            let local_end = piece_end - span_start;
            let piece_byte_end = offsets.nth(local_end - next).unwrap_or(content.len());
            next = local_end + 1;
            let style = matches
                .iter()
                .filter(|&&(start, end, _)| start <= piece.0 && end >= piece_end)
                .fold(span.style, |style, &(_, _, patch)| style.patch(patch));
            out.push(Span::styled(
                content[piece.1..piece_byte_end].to_string(),
                style,
            ));
            piece = (piece_end, piece_byte_end);
        }
        span_start = span_end;
    }
    out
}

pub fn apply_selection_to_spans(
    spans: Vec<Span<'static>>,
    sel_start: usize,
    sel_end: usize,
    selection_style: Style,
) -> Vec<Span<'static>> {
    restyle_spans(spans, sel_start, sel_end, |_| selection_style)
}

/// `spans` with the chars `sel_start..=sel_end` in `restyle` of their style
fn restyle_spans(
    spans: Vec<Span<'static>>,
    sel_start: usize,
    sel_end: usize,
    restyle: impl Fn(Style) -> Style,
) -> Vec<Span<'static>> {
    if sel_start > sel_end {
        return spans;
    }

    let mut out = Vec::with_capacity(spans.len() + 2);
    let mut char_cursor: usize = 0;

    for span in spans {
        let span_chars: Vec<char> = span.content.chars().collect();
        let span_len = span_chars.len();
        if span_len == 0 {
            out.push(span);
            continue;
        }

        let span_start = char_cursor;
        let span_end = char_cursor + span_len - 1;
        char_cursor += span_len;

        if span_end < sel_start || span_start > sel_end {
            out.push(span);
            continue;
        }

        if span_start >= sel_start && span_end <= sel_end {
            out.push(Span::styled(span.content, restyle(span.style)));
            continue;
        }

        let overlap_start = span_start.max(sel_start);
        let overlap_end = span_end.min(sel_end);

        let local_start = overlap_start - span_start;
        let local_end = overlap_end - span_start + 1;

        if local_start > 0 {
            let before: String = span_chars[..local_start].iter().collect();
            out.push(Span::styled(before, span.style));
        }

        if local_start < local_end {
            let selected: String = span_chars[local_start..local_end].iter().collect();
            out.push(Span::styled(selected, restyle(span.style)));
        }

        if local_end < span_len {
            let after: String = span_chars[local_end..].iter().collect();
            out.push(Span::styled(after, span.style));
        }
    }

    out
}

/// A one-row input's scroll (the TX input, the command line): the text's columns hidden on the
/// left, and whether text is hidden on the left and on the right, each shown by a mark on that
/// edge's cell (MAX-145). The view keeps the last frame's scroll while the cursor is on one of
/// its text cells, not under a mark, and moves just enough to bring it back otherwise: a cursor
/// pushing past an edge scrolls by one. At the end of the text the cursor takes one more cell
pub fn prompt_view(
    text_width: usize,
    cursor: usize,
    width: usize,
    last_scroll: usize,
) -> (usize, bool, bool) {
    let content = text_width.max(cursor + 1);
    if content <= width {
        return (0, false, false);
    }
    // too narrow for marks
    if width < 3 {
        let scroll = last_scroll.clamp((cursor + 1).saturating_sub(width), cursor);
        return (scroll, false, false);
    }
    // at most the end of the text shown, after the left mark, with the cell after it kept
    // whatever the cursor's place, so moving off the end doesn't scroll
    let max_scroll = text_width + 1 - width;
    let mut scroll = last_scroll.min(max_scroll);
    let first = if scroll > 0 { scroll + 1 } else { 0 };
    let last = if scroll < max_scroll {
        scroll + width - 2
    } else {
        scroll + width - 1
    };
    if cursor < first {
        // the cursor right after the left mark, or the text's start
        scroll = cursor.saturating_sub(1);
    } else if cursor > last {
        // the cursor right before the right mark, or the text's end
        scroll = (cursor + 2 - width).min(max_scroll);
    }
    (scroll, scroll > 0, scroll < max_scroll)
}

/// A mark's letter in the history's left column: a client's in the palette's `api` color,
/// in `mark`'s style (MAX-286)
pub fn mark_style(owner: &MarkOwner, theme: &ThemeConfig) -> Style {
    match owner {
        MarkOwner::User => *theme.ui.mark,
        MarkOwner::Client(_) => theme.ui.mark.fg(theme.palette.api),
    }
}

/// The flash on a line: a jumped-to mark's, a client's mark's on the `api` color (MAX-286);
/// a search hit's (MAX-221)
pub fn flash_style(origin: FlashOrigin, marks: &Marks, theme: &ThemeConfig) -> Style {
    match origin {
        FlashOrigin::Mark(letter) if matches!(marks.owner(letter), MarkOwner::Client(_)) => {
            theme.ui.flash.bg(theme.palette.api)
        }
        FlashOrigin::Mark(_) | FlashOrigin::Hit => *theme.ui.flash,
    }
}

/// The scrollbars' thumb
pub const THUMB: &str = "█";

/// The history marks' letters on the scrollbar's track, each where its row is in the whole
/// history (MAX-164): `marks` gives each letter's row, of `total` rows, `owners` who set it,
/// a client's in the palette's `api` color (MAX-286). On the thumb a letter takes the thumb's
/// color as its background, so the thumb shows no hole
pub fn draw_scrollbar_marks(
    buf: &mut Buffer,
    area: Rect,
    marks: &[(char, usize)],
    owners: &Marks,
    total: usize,
    theme: &ThemeConfig,
) {
    for &(letter, row) in marks {
        let Some(at) = track_cell(area, row, total) else {
            return;
        };
        let mut style = *theme.ui.scrollbar_mark;
        if let MarkOwner::Client(_) = owners.owner(letter) {
            style = style.fg(theme.palette.api);
        }
        put_on_track(&mut buf[at], letter.encode_utf8(&mut [0; 4]), style, theme);
    }
}

/// The comments' ticks on the scrollbar's track (MAX-304): their bar, each where its line's
/// row is in the whole history (`rows` of `total`), in the color of who wrote it. Drawn before
/// the marks' letters, which win a cell they share
pub fn draw_scrollbar_comments(
    buf: &mut Buffer,
    area: Rect,
    rows: &[(usize, Color)],
    total: usize,
    theme: &ThemeConfig,
) {
    for &(row, color) in rows {
        let Some(at) = track_cell(area, row, total) else {
            return;
        };
        let style = Style::default().fg(color);
        put_on_track(&mut buf[at], COMMENT_BAR_IN_BORDER, style, theme);
    }
}

/// The track's cell for row `row` of `total`: between the arrows, the last row on the last
/// cell. None without a track
fn track_cell(area: Rect, row: usize, total: usize) -> Option<(u16, u16)> {
    let track = area.height.saturating_sub(2) as usize;
    if track == 0 || total == 0 {
        return None;
    }
    let at = (row * track / total).min(track - 1);
    Some((area.x, area.y + 1 + at as u16))
}

/// `symbol` in `style` on a track cell; on the thumb, with the thumb's color as its background
fn put_on_track(cell: &mut Cell, symbol: &str, mut style: Style, theme: &ThemeConfig) {
    if cell.symbol() == THUMB
        && let Some(thumb) = theme.ui.scrollbar_thumb.fg
    {
        style = style.bg(thumb);
    }
    cell.set_symbol(symbol).set_style(style);
}

/// The history's and the dump's scrollbar
pub fn scrollbar(theme: &ThemeConfig) -> Scrollbar<'static> {
    Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(Some("▲"))
        .end_symbol(Some("▼"))
        .track_symbol(Some("│"))
        .thumb_symbol(THUMB)
        .thumb_style(*theme.ui.scrollbar_thumb)
        .track_style(*theme.ui.scrollbar_track)
        .begin_style(*theme.ui.scrollbar_thumb)
        .end_style(*theme.ui.scrollbar_thumb)
}

#[cfg(test)]
#[path = "../tests/ui/common.rs"]
mod tests;
