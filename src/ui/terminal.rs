use std::hash::{DefaultHasher, Hash, Hasher};

use ratatui::{
    Frame,
    buffer::{Buffer, Cell},
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, ScrollbarState},
};

use crate::{
    app::{
        App,
        selection::CopySide,
        terminal_mode::WHOLE_ROW,
        types::{FocusTarget, RowChars, ScrollbarMap, TextRow},
    },
    clock,
    configs::{KeywordHighlight, Mode, ThemeConfig},
    glyphs::invalid_bytes::{shown, shown_string},
    terminal::{MaxicomCursor, MaxicomTerminal, vt100_size},
    ui::{
        comments::{COMMENT_BAR_IN_BORDER, comment_look, line_comments_rows, source_color},
        common::{
            draw_scrollbar_comments, draw_scrollbar_marks, flash_style, ghost_over,
            keyword_matches, mark_style, render_search_bar, scrollbar,
        },
        layout::{TermLayout, TermRow},
        raw_side,
    },
};

/// Colors the rules' matches in the grid rows drawn in `area`, panned by `pan` (columns, rows).
/// Each row is matched as part of its line: the rows the remote wrapped joined, read over the
/// grid's whole width, so neither the wrap nor the pan cuts a word (MAX-229). A line wrapped
/// from above the grid's window (scrolled back) can only be read from the window's first row.
/// A line on one row is read from vt100's row text, without its blank end, and its cells only
/// looked up when a rule matched (MAX-237: a lookup per cell was most of the frame's cost)
fn highlight_grid(
    buf: &mut Buffer,
    area: Rect,
    screen: &vt100::Screen,
    (pan_x, pan_y): (u16, u16),
    highlights: &[KeywordHighlight],
) {
    if highlights.iter().all(|hl| hl.pattern.is_empty()) {
        return;
    }
    let grid_rows = vt100_size(screen).0;
    let shown_end = grid_rows.min(pan_y.saturating_add(area.height));
    // the first line shown can start above the view
    let mut row = pan_y;
    while row > 0 && screen.row_wrapped(row - 1) {
        row -= 1;
    }
    let mut row_texts = screen
        .rows(0, WHOLE_ROW)
        .skip(usize::from(row))
        .map(shown_string);
    let mut joined = String::new();
    // each cell's text start in the line's text, its grid row and column
    let mut cells: Vec<(usize, u16, u16)> = Vec::new();
    while row < shown_end {
        let first_row = row;
        let mut row_text = row_texts.next().unwrap_or_default();
        cells.clear();
        // a line the remote wrapped: its rows read cell by cell, the blank end of each but the
        // last one included (they are part of the line)
        if screen.row_wrapped(row) && row + 1 < grid_rows {
            joined.clear();
            loop {
                let wrapped = screen.row_wrapped(row) && row + 1 < grid_rows;
                push_row_cells(screen, row, wrapped, &mut joined, &mut cells);
                row += 1;
                if !wrapped {
                    break;
                }
                row_texts.next();
            }
            std::mem::swap(&mut row_text, &mut joined);
        } else {
            row += 1;
        }
        if row_text.is_empty() {
            continue;
        }
        // one row of ASCII: one byte per cell, a match's bytes are its columns
        let by_column = cells.is_empty() && row_text.is_ascii();
        let mut set_style = |row: u16, col: u16, style: Style| {
            let y = row.checked_sub(pan_y).filter(|&y| y < area.height);
            let x = col.checked_sub(pan_x).filter(|&x| x < area.width);
            if let (Some(x), Some(y)) = (x, y) {
                buf[(area.x + x, area.y + y)].set_style(style);
            }
        };

        for hl in highlights.iter().filter(|hl| !hl.pattern.is_empty()) {
            for (start, end) in keyword_matches(&row_text, hl) {
                if by_column {
                    for col in start..end {
                        set_style(first_row, col as u16, hl.style);
                    }
                    continue;
                }
                if cells.is_empty() {
                    joined.clear();
                    push_row_cells(screen, first_row, false, &mut joined, &mut cells);
                    debug_assert_eq!(joined, row_text);
                }
                let first = cells.partition_point(|cell| cell.0 < start);
                let last = cells.partition_point(|cell| cell.0 < end);
                for &(_, row, col) in &cells[first..last] {
                    set_style(row, col, hl.style);
                }
            }
        }
    }
}

/// Appends grid row `row`'s text to `text` as vt100's row text has it (an empty cell before a
/// char as a space, a wide char's second cell left out: its first cell's style covers both),
/// and each of those cells' text start, row and column to `cells`; with `to_end`, the empty
/// cells at the end too. The whole row: a scrollback row kept from a wider grid is longer than
/// the grid (MAX-282)
fn push_row_cells(
    screen: &vt100::Screen,
    row: u16,
    to_end: bool,
    text: &mut String,
    cells: &mut Vec<(usize, u16, u16)>,
) {
    let mut blanks_from = None;
    let mut prev_was_wide = false;
    let mut row_end = 0;
    for col in 0..WHOLE_ROW {
        let Some(cell) = screen.cell(row, col) else {
            break;
        };
        row_end = col + 1;
        if std::mem::take(&mut prev_was_wide) {
            continue;
        }
        prev_was_wide = cell.is_wide();
        if !cell.has_contents() {
            blanks_from.get_or_insert(col);
            continue;
        }
        for blank in blanks_from.take().unwrap_or(col)..col {
            cells.push((text.len(), row, blank));
            text.push(' ');
        }
        cells.push((text.len(), row, col));
        text.push_str(&shown(cell.contents()));
    }
    if to_end && let Some(from) = blanks_from {
        for blank in from..row_end {
            cells.push((text.len(), row, blank));
            text.push(' ');
        }
    }
}

/// The links the device drew whose text is still there, in the `link` style (MAX-277)
fn draw_links(
    app: &App,
    buf: &mut Buffer,
    area: Rect,
    (pan_x, pan_y): (u16, u16),
    theme: &ThemeConfig,
) {
    for (_, cells) in app.terminal_mode.shown_links() {
        for (row, cols) in cells {
            let Some(y) = row.checked_sub(pan_y).filter(|&y| y < area.height) else {
                continue;
            };
            for x in cols
                .filter_map(|col| col.checked_sub(pan_x))
                .filter(|&x| x < area.width)
            {
                buf[(area.x + x, area.y + y)].set_style(*theme.terminal.link);
            }
        }
    }
}

/// The terminal widget over vt100's screen as it's scrolled now, from grid row `y_offset`
fn grid_widget<'a>(
    app: &'a App,
    theme: &'a ThemeConfig,
    focused: bool,
    y_offset: u16,
) -> MaxicomTerminal<'a> {
    let cursor = MaxicomCursor::from_config(
        *theme.ui.cursor_unfocused,
        &app.settings().terminal_mode.unfocused_cursor_glyph,
    );
    MaxicomTerminal::new(app.terminal_mode.vt100_screen())
        .x_offset(app.terminal_mode.pan_offset_x() as u16)
        .y_offset(y_offset)
        .focused(focused)
        .cursor(cursor)
        .style(*theme.terminal.term_inside)
        .filling_char(&app.settings().terminal_mode.empty_fill_char)
        .filling_char_style(*theme.terminal.term_outside)
        .blank_to(app.terminal_mode.blank_cols())
        .zero_width(app.settings().ui.draw_zero_width)
        .unsure_width(app.settings().ui.draw_unsure_width)
}

/// The view's world lines with comment rows between them (MAX-297): each run of lines next to
/// each other drawn in its slice of `area` as the whole view is, vt100 scrolled back so the
/// run's first line is in the grid, with its highlights and links; vt100's scroll put back
/// after
fn draw_grid_runs(
    app: &mut App,
    frame: &mut Frame,
    area: Rect,
    layout: &TermLayout,
    (theme, highlights): (&ThemeConfig, &[KeywordHighlight]),
    focused: bool,
) {
    let kept = app.terminal_mode.vt100_screen().scrollback();
    let pan_x = app.terminal_mode.pan_offset_x() as u16;
    let rows = layout.rows();
    let mut at = 0;
    while at < rows.len() {
        let TermRow::Device(first) = rows[at] else {
            at += 1;
            continue;
        };
        let run = (rows[at..].iter())
            .take_while(|row| matches!(row, TermRow::Device(_)))
            .count();
        let (scrollback, y_offset) = app.terminal_mode.grid_window(first);
        app.terminal_mode.set_grid_scrollback(scrollback);
        let slice = Rect {
            y: area.y + at as u16,
            height: run as u16,
            ..area
        };
        frame.render_widget(grid_widget(app, theme, focused, y_offset), slice);
        let screen = app.terminal_mode.vt100_screen();
        let pan = (pan_x, y_offset);
        highlight_grid(frame.buffer_mut(), slice, screen, pan, highlights);
        draw_links(app, frame.buffer_mut(), slice, pan, theme);
        at += run;
    }
    app.terminal_mode.set_grid_scrollback(kept);
}

/// The comment rows of the view's layout, from column `x`, `width` wide, never panned (MAX-297)
fn draw_comment_rows(app: &App, buf: &mut Buffer, area: Rect, layout: &TermLayout, x: u16) {
    let width = area.right() - x;
    for (y, &row) in (area.top()..area.bottom()).zip(layout.rows()) {
        let TermRow::Comment { line, row } = row else {
            continue;
        };
        if let Some((text, _)) = app.terminal_mode.comment_rows_at(line).get(row) {
            buf.set_line(x, y, text, width);
        }
    }
}

/// `color` behind a row's first cell, the device's char kept, in black: where a mark or a
/// comment shows when the row has no border and no timestamp bar beside it
fn tint_cell(cell: &mut Cell, color: Color) {
    let style = Style::default().bg(color).fg(Color::Black);
    cell.set_style(style.remove_modifier(Modifier::REVERSED));
}

/// On the live view, the bar of the comments under a row, in the color of who wrote the first
/// one (MAX-297): in the left border's cell, else on the bar after the time, else that color
/// behind the row's first cell; nothing on the alternate screen
fn draw_live_bars(
    app: &App,
    buf: &mut Buffer,
    content: Rect,
    gutter: Option<Rect>,
    theme: &ThemeConfig,
) {
    let left = gutter.map_or(content.x, |gutter| gutter.x);
    if app.terminal_mode.vt100_screen().alternate_screen() {
        return;
    }
    let bar_x = if app.show_borders() && left > 0 {
        Some(left - 1)
    } else {
        gutter.map(|gutter| gutter.x + app.settings().timestamp_width() as u16)
    };
    let (top, bottom) = app.terminal_mode.visible_lines();
    for (line, y) in (top..=bottom).zip(content.top()..content.bottom()) {
        let Some(&(_, id)) = app.terminal_mode.comment_rows_at(line).first() else {
            continue;
        };
        if let Some(comment) = app.comments.iter().find(|comment| comment.id == id) {
            let color = source_color(&comment.source, theme);
            match bar_x {
                Some(x) => {
                    buf[(x, y)].set_symbol(COMMENT_BAR_IN_BORDER).set_fg(color);
                }
                None => tint_cell(&mut buf[(content.x, y)], color),
            }
        }
    }
}

/// The marked rows' first cell in the mark's color, when their letters have no place
/// (`draw_mark_letters`): not on the alternate screen, a full-screen program's own
fn draw_mark_tints(
    app: &App,
    buf: &mut Buffer,
    content: Rect,
    layout: &TermLayout,
    theme: &ThemeConfig,
) {
    if !app.settings().ui.marks.letters || app.terminal_mode.vt100_screen().alternate_screen() {
        return;
    }
    let marks = app.terminal_mode.marks();
    for (&row, y) in (layout.rows().iter()).zip(content.top()..content.bottom()) {
        if let TermRow::Device(line) = row
            && let Some(letter) = marks.letter_at(line)
        {
            let color = mark_style(marks.owner(letter), theme).fg;
            tint_cell(
                &mut buf[(content.x, y)],
                color.unwrap_or(theme.palette.secondary),
            );
        }
    }
}

/// A world position a traced byte drew (line, column), and whether its cell still shows that
/// byte's char (MAX-256): what `trace_cell` and `selection_cells` give
type TracedCell = ((usize, usize), bool);

/// Where the view's rows are on the screen, for everything drawn over them (MAX-303): the
/// content area, the layout saying which world line each row shows (comment rows between),
/// and the pan. A world position (line, column) is on screen at `cell`: its line's row in the
/// layout, its column less the pan. It's the one way from the terminal's world to the screen:
/// search matches, the selection, the cursors, the flash and the mouse all go through it
struct ViewPlace<'a> {
    area: Rect,
    layout: &'a TermLayout,
    pan_x: usize,
}

impl ViewPlace<'_> {
    /// The row (from the area's top) showing world line `line`; none when it isn't shown: out
    /// of the view, or pushed out at the top by comment rows
    fn row_of(&self, line: usize) -> Option<usize> {
        (self.layout.screen_row_of(line)).filter(|&row| row < self.area.height as usize)
    }

    /// The screen cell showing world position (`line`, `col`); none when its line isn't shown
    /// or its column is panned out, left of the view or past its right edge
    fn cell(&self, line: usize, col: usize) -> Option<(u16, u16)> {
        let row = self.row_of(line)?;
        let col = (col.checked_sub(self.pan_x)).filter(|&col| col < self.area.width as usize)?;
        Some((self.area.x + col as u16, self.area.y + row as u16))
    }
}

/// Terminal mode's comment rows brought up to date (MAX-297), first thing in the frame: the
/// search jump and the dump follow scroll through the layout, which counts these rows. They
/// span from the gutter's left edge (a comment row covers the times too) to the content's
/// right edge, drawn by line mode's own `line_comments_rows`; rebuilt only when the comments
/// or this look changed (`TermComments::update_rows`). Returns the rows' first column
fn update_comment_rows(
    app: &mut App,
    (content, gutter): (Rect, Option<Rect>),
    theme: &ThemeConfig,
) -> u16 {
    let left = gutter.map_or(content.x, |gutter| gutter.x);
    let (x, look) = comment_look(app, left, content.right());
    // the look as one number in the cache's key: a change of width, bar or padding redraws
    let look_key = {
        let mut hasher = DefaultHasher::new();
        look.hash(&mut hasher);
        hasher.finish()
    };
    let shown = app.settings().comments.show;
    let encoding = app.settings().encoding;
    let draw = |list: &[&_]| line_comments_rows(list.iter().copied(), look, theme);
    let (mode, rx, comments) = (&mut app.terminal_mode, &app.rx_bytes, &app.comments);
    mode.update_comment_rows(rx, encoding, comments, (look_key, shown), draw);
    x
}

/// The grid in one piece, when no comment row is in the view (the live view, mostly): the
/// widget over vt100 as the scroll left it, its highlights and links
fn draw_grid_whole(
    app: &App,
    frame: &mut Frame,
    content: Rect,
    (theme, highlights): (&ThemeConfig, &[KeywordHighlight]),
    focused: bool,
) {
    let pan_y = app.terminal_mode.pan_offset_y() as u16;
    frame.render_widget(grid_widget(app, theme, focused, pan_y), content);
    let pan = (app.terminal_mode.pan_offset_x() as u16, pan_y);
    let screen = app.terminal_mode.vt100_screen();
    highlight_grid(frame.buffer_mut(), content, screen, pan, highlights);
    draw_links(app, frame.buffer_mut(), content, pan, theme);
}

/// What the mouse finds on each row of the view (MAX-113): a world line's row has its chars
/// one per column from the pan on; a comment row has its comment, which a click folds (MAX-297)
fn map_rows_for_mouse(app: &mut App, view: &ViewPlace) {
    let (text_rows, comment_rows) = (view.layout.rows().iter())
        .map(|&row| match row {
            TermRow::Device(line_idx) => {
                let chars = RowChars::Grid { first: view.pan_x };
                (Some(TextRow { line_idx, chars }), None)
            }
            TermRow::Comment { line, row } => {
                let comment = app.terminal_mode.comment_rows_at(line).get(row);
                (None, comment.map(|&(_, id)| id))
            }
        })
        .unzip();
    let map = app.frame_map_mut();
    map.text_area = view.area;
    map.text_rows = text_rows;
    map.comment_rows = comment_rows;
}

/// The search's matches on the rows shown, the current one in its own style; a match's chars
/// panned out or past the view's edge are left out
fn draw_search_matches(app: &App, buf: &mut Buffer, view: &ViewPlace, theme: &ThemeConfig) {
    let search = app.terminal_mode.search();
    for (idx, found) in search.matches.iter().enumerate() {
        // most matches are off the view: skip them on their line before looking at chars
        if view.row_of(found.line_idx).is_none() {
            continue;
        }
        let style = match idx == search.current_match {
            true => *theme.search.search_match_active,
            false => *theme.search.search_match,
        };
        for col in found.col_idx..found.col_idx + found.match_char_len.max(1) {
            if let Some(at) = view.cell(found.line_idx, col) {
                buf[at].set_style(style);
            }
        }
    }
}

/// Copy mode's selection on the rows shown, in the look of the side the cursor is on: each
/// selected char of a line up to its last char, not the blank cells after it. Comment rows are
/// never selected: only the lines between the layout's first and last are walked
fn draw_selection(app: &mut App, buf: &mut Buffer, view: &ViewPlace, theme: &ThemeConfig) {
    let Some((start, end)) = app.terminal_mode.copy_state().normalized_selection() else {
        return;
    };
    // where each line's chars end, from its text: read a grid window at a time (`line_texts`)
    let (top, bottom) = view.layout.lines();
    let texts = app.terminal_mode.line_texts(top..bottom + 1);
    let copy_state = app.terminal_mode.copy_state();
    let style = theme.ui.selection_style(copy_state.side == CopySide::Raw);
    for line in start.line_idx.max(top)..=end.line_idx.min(bottom) {
        let text = texts.get(line - top).map_or("", String::as_str);
        let chars = text.trim_end().chars().count();
        let shown = view.pan_x..chars.min(view.pan_x + view.area.width as usize);
        for col in shown.filter(|&col| copy_state.is_selected(line, col)) {
            if let Some(at) = view.cell(line, col) {
                buf[at].set_style(style);
            }
        }
    }
}

/// The dump's selection mirrored on the cells its bytes drew (MAX-256), in the ghost look,
/// dimmer where the cell no longer shows that byte's char: still selected (MAX-262)
fn draw_dump_mirror(
    buf: &mut Buffer,
    view: &ViewPlace,
    mirror: &[TracedCell],
    theme: &ThemeConfig,
) {
    let ghost = theme.ui.selection_ghost_style(true);
    for &((line, col), shown) in mirror {
        if let Some(at) = view.cell(line, col) {
            let style = match shown {
                true => ghost,
                false => ghost.add_modifier(Modifier::DIM),
            };
            buf[at].set_style(style);
        }
    }
}

/// The cell the dump copy cursor's byte drew (MAX-256): the cursor's ghost, the older one when
/// the cell shows another char now; mixed with the mirrored selection when that covers the
/// cell (MAX-262)
fn draw_dump_cursor(
    buf: &mut Buffer,
    view: &ViewPlace,
    (traced, mirror): (Option<TracedCell>, &[TracedCell]),
    theme: &ThemeConfig,
) {
    let Some((at_line, shown)) = traced else {
        return;
    };
    let Some(at) = view.cell(at_line.0, at_line.1) else {
        return;
    };
    let ghost = match shown {
        true => *theme.ui.cursor_ghost,
        false => *theme.ui.cursor_ghost_old,
    };
    let cell = &mut buf[at];
    let style = match mirror.iter().any(|&(pos, _)| pos == at_line) {
        true => ghost_over(cell.style(), ghost),
        false => ghost,
    };
    cell.set_style(style);
}

/// The terminal's cursor on copy mode's cursor; reversed by hand while the window isn't
/// focused, as the terminal then hides its own
fn place_copy_cursor(app: &App, frame: &mut Frame, view: &ViewPlace) {
    let cursor = app.terminal_mode.copy_state().cursor;
    let Some(at) = view.cell(cursor.line_idx, cursor.char_idx) else {
        return;
    };
    if !app.is_app_focused() {
        frame.buffer_mut()[at].set_style(Style::default().add_modifier(Modifier::REVERSED));
    }
    frame.set_cursor_position(at);
}

/// The scrollbar over the whole scroll, its thumb as long as the view's `view` rows, with the
/// marks' ticks (MAX-164); its place kept for the mouse (MAX-142). Nothing to scroll: none, a
/// blank column without borders
fn draw_scrollbar(
    app: &mut App,
    frame: &mut Frame,
    (area, view): (Rect, usize),
    theme: &ThemeConfig,
) {
    let max = app.terminal_mode.max_vertical_scroll();
    if max == 0 || view == 0 {
        if !app.show_borders() {
            frame.render_widget(Paragraph::new(" "), area);
        }
        return;
    }
    let position = max.saturating_sub(app.terminal_mode.scrollback_offset());
    let mut state = ScrollbarState::new(max)
        .viewport_content_length(view)
        .position(position);
    frame.render_stateful_widget(scrollbar(theme), area, &mut state);
    let total = app.terminal_mode.total_timeline_len();
    // the comments' ticks under the marks' letters (MAX-304)
    let comments = &app.settings().comments;
    if comments.show && comments.scrollbar {
        let encoding = app.settings().encoding;
        let lines = (app.terminal_mode).comment_lines(&app.rx_bytes, encoding, &app.comments);
        let ticks: Vec<_> = (lines.into_iter())
            .map(|(line, comment)| (line, source_color(&comment.source, theme)))
            .collect();
        draw_scrollbar_comments(frame.buffer_mut(), area, &ticks, total, theme);
    }
    if app.settings().ui.marks.scrollbar {
        let marks = app.terminal_mode.marks();
        draw_scrollbar_marks(
            frame.buffer_mut(),
            area,
            &marks.sorted(),
            marks,
            total,
            theme,
        );
    }
    app.frame_map_mut().scrollbar = Some(ScrollbarMap {
        area,
        max,
        position,
        view,
    });
}

/// The device's cursor, where vt100 has it, on the live view only: not in copy mode or while
/// searching (their own cursor shows), not scrolled into the history, not when the device hid
/// it. Drawn by hand while the window isn't focused
fn place_emulator_cursor(
    app: &App,
    frame: &mut Frame,
    content: Rect,
    (theme, terminal_focused): (&ThemeConfig, bool),
) {
    let screen = app.terminal_mode.vt100_screen();
    let tm = &app.terminal_mode;
    if tm.copy_state().active
        || tm.search().active
        || !terminal_focused
        || screen.hide_cursor()
        || screen.scrollback() > 0
    {
        return;
    }
    let (row, col) = screen.cursor_position();
    let col = col.checked_sub(tm.pan_offset_x() as u16);
    let row = row.checked_sub(tm.pan_offset_y() as u16);
    let (Some(col), Some(row)) = (col, row) else {
        return;
    };
    if col >= content.width || row >= content.height {
        return;
    }
    let at = (content.x + col, content.y + row);
    if !app.is_app_focused() {
        frame.buffer_mut()[at].set_style(*theme.ui.cursor_unfocused);
    }
    frame.set_cursor_position(at);
}

/// The line a mark jump landed on, flashed for a moment in the color of who set the mark
/// (MAX-164), or a hit replay's (MAX-221)
fn draw_line_flash(app: &mut App, frame: &mut Frame, view: &ViewPlace, theme: &ThemeConfig) {
    let Some((line, origin)) = app.line_flash(Mode::Terminal) else {
        return;
    };
    let Some(row) = view.row_of(line) else {
        return;
    };
    let style = flash_style(origin, app.terminal_mode.marks(), theme);
    let row = Rect {
        y: view.area.y + row as u16,
        height: 1,
        ..view.area
    };
    frame.buffer_mut().set_style(row, style);
}

/// Terminal mode's frame: the grid, then what's drawn over it, in this order
pub fn render_vt100_terminal(
    app: &mut App,
    frame: &mut Frame,
    (content_area, gutter): (Rect, Option<Rect>),
    raw_side_area: Option<Rect>,
    scrollbar_area: Option<Rect>,
    theme: &ThemeConfig,
    highlights: &[KeywordHighlight],
) {
    // matches shown while data came, found again once a frame (MAX-218)
    let raw_view = app.settings().raw_side.view;
    app.terminal_mode
        .refresh_stale_matches(&app.rx_bytes, raw_view);
    let comment_x = update_comment_rows(app, (content_area, gutter), theme);

    // what may still scroll the view, before it's laid out: a search jump (a raw search's
    // matches are in the dump instead, MAX-252), the screen following the dump copy cursor's
    // cell (MAX-256)
    let dump_search = app.terminal_mode.dump_search();
    let search_jump = app.terminal_mode.search_mut().target_jump.take();
    if let Some((line, col)) = search_jump.filter(|_| !dump_search) {
        let (width, height) = (content_area.width as usize, content_area.height as usize);
        app.terminal_mode
            .center_on_target_match(line, col, width, height);
    }
    let encoding = app.settings().encoding;
    let traced = app.terminal_mode.trace_cell(&app.rx_bytes, encoding);

    // the view laid out, final for this frame. With comment rows in it, the lines are drawn a
    // run at a time around them (MAX-297); else the grid in one piece, as before
    let layout = app.terminal_mode.layout();
    let laid = (layout.rows().iter()).any(|row| matches!(row, TermRow::Comment { .. }));
    let focused = app.focus_target() == FocusTarget::Terminal;
    let grid_focused = focused && app.is_app_focused();
    let looks = (theme, highlights);
    match laid {
        true => draw_grid_runs(app, frame, content_area, &layout, looks, grid_focused),
        false => draw_grid_whole(app, frame, content_area, looks, grid_focused),
    }

    // from here on, everything finds its row through the layout
    let view = ViewPlace {
        area: content_area,
        layout: &layout,
        pan_x: app.terminal_mode.pan_offset_x(),
    };
    if app.settings().ui.mouse {
        map_rows_for_mouse(app, &view);
    }
    // the times, then the comment rows over the gutter: a comment row covers its times
    if let Some(gutter) = gutter {
        render_timestamp_gutter(app, frame, gutter, &layout, theme);
    }
    if laid {
        draw_comment_rows(app, frame.buffer_mut(), content_area, &layout, comment_x);
    } else {
        draw_live_bars(app, frame.buffer_mut(), content_area, gutter, theme);
    }
    // under the selection and the cursors, and over a comment's tint: a mark wins the cell
    if gutter.is_none() && !app.show_borders() {
        draw_mark_tints(app, frame.buffer_mut(), content_area, &layout, theme);
    }
    if let Some(raw_area) = raw_side_area {
        raw_side::terminal::render(app, frame, raw_area, theme);
    }
    if app.terminal_mode.search().shows_matches() && !dump_search {
        draw_search_matches(app, frame.buffer_mut(), &view, theme);
    }
    if app.terminal_mode.copy_state().active {
        // the dump copy selection's cells, for the mirror and the dump cursor's ghost over it
        let (top, bottom) = layout.lines();
        let rx = &app.rx_bytes;
        let mirror = (app.terminal_mode).selection_cells(rx, encoding, top..bottom + 1);
        draw_selection(app, frame.buffer_mut(), &view, theme);
        draw_dump_mirror(frame.buffer_mut(), &view, &mirror, theme);
        match app.terminal_mode.copy_state().side {
            CopySide::Raw => {
                let dump = (traced, mirror.as_slice());
                draw_dump_cursor(frame.buffer_mut(), &view, dump, theme);
            }
            CopySide::Text => place_copy_cursor(app, frame, &view),
        }
    }
    if let Some(area) = scrollbar_area {
        draw_scrollbar(app, frame, (area, content_area.height as usize), theme);
    }
    place_emulator_cursor(app, frame, content_area, (theme, focused));
    // the search bar: open, or its matches kept in copy mode (MAX-215)
    if app.terminal_mode.search().active || app.terminal_mode.search().shows_matches() {
        let (targets, query) = render_search_bar(app, frame, content_area, theme);
        let map = app.frame_map_mut();
        map.click_targets.extend(targets);
        map.search_query = query;
    }
    draw_line_flash(app, frame, &view, theme);
    // the screenshot's flash, over the whole view
    if app.terminal_mode.is_flashing() {
        frame.buffer_mut().set_style(content_area, *theme.ui.flash);
    }
}

/// The times of the world lines the view shows, on their rows (a comment row's is drawn over)
fn render_timestamp_gutter(
    app: &mut App,
    frame: &mut Frame,
    area: Rect,
    layout: &TermLayout,
    theme: &ThemeConfig,
) {
    let (top, bottom) = layout.lines();
    let with_content = app.terminal_mode.lines_with_content(top..bottom + 1);
    let rows_to_draw = (area.height as usize).min(layout.rows().len());
    let mut lines = Vec::with_capacity(rows_to_draw);
    let blank_ts = " ".repeat(app.settings().timestamp_width());

    for &row in &layout.rows()[..rows_to_draw] {
        let (maybe_ts, row_has_text) = match row {
            TermRow::Device(line) => (
                app.terminal_mode.get_timeline_timestamp(line),
                with_content.get(line - top) == Some(&true),
            ),
            TermRow::Comment { .. } => (None, false),
        };

        // the bar has one style on every row, as line mode's (MAX-273)
        let time = match maybe_ts {
            Some(ts) if row_has_text => Span::styled(
                clock::format(ts, &app.settings().timestamp_format),
                theme.terminal.timestamp,
            ),
            _ => Span::raw(blank_ts.as_str()),
        };
        lines.push(Line::from(vec![
            time,
            Span::styled("│", theme.terminal.timestamp_del),
        ]));
    }

    let gutter = Paragraph::new(lines);
    frame.render_widget(gutter, area);
}

/// The history marks' letters on their rows (MAX-164), next to the text: on the timestamp
/// gutter's `│`, else in the left border; with neither, none (never over the screen's text):
/// `draw_mark_tints` shows the row is marked
pub fn draw_mark_letters(
    app: &App,
    buf: &mut Buffer,
    content_area: Rect,
    gutter: Option<Rect>,
    theme: &ThemeConfig,
) {
    if !app.settings().ui.marks.letters {
        return;
    }
    let x = if let Some(gutter) = gutter {
        // the bar after the time
        gutter.x + app.settings().timestamp_width() as u16
    } else if app.show_borders() && content_area.x > 0 {
        content_area.x - 1
    } else {
        return;
    };
    let marks = app.terminal_mode.marks();
    let layout = app.terminal_mode.layout();
    for (&row, y) in layout
        .rows()
        .iter()
        .zip(content_area.top()..content_area.bottom())
    {
        // a world line's row, through the layout (MAX-297)
        if let TermRow::Device(line) = row
            && let Some(letter) = marks.letter_at(line)
        {
            buf[(x, y)]
                .set_symbol(letter.encode_utf8(&mut [0; 4]))
                .set_style(mark_style(marks.owner(letter), theme));
        }
    }
}
