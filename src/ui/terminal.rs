use std::hash::{DefaultHasher, Hash, Hasher};

use ratatui::{
    Frame,
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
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
    configs::{KeywordHighlight, Mode, ThemeConfig, settings::CommentBar},
    glyphs::invalid_bytes::{shown, shown_string},
    terminal::{MaxicomCursor, MaxicomTerminal, vt100_size},
    ui::{
        comments::{
            COMMENT_BAR, COMMENT_BAR_IN_BORDER, CommentLook, line_comments_rows, source_color,
        },
        common::{
            draw_scrollbar_marks, flash_style, ghost_over, keyword_matches, mark_style,
            render_search_bar, scrollbar,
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

/// Where terminal mode's comment rows go (MAX-297): from the timestamp gutter's left edge (the
/// border's cell before it with `comments.bar = "border"`) to the content's right edge; their
/// first column and their look
fn comment_look(app: &App, content: Rect, gutter: Option<Rect>) -> (u16, CommentLook) {
    let left = gutter.map_or(content.x, |gutter| gutter.x);
    let bar_in_border =
        app.settings().comments.bar == CommentBar::Border && app.show_borders() && left > 0;
    let x = left - u16::from(bar_in_border);
    let look = CommentLook {
        width: usize::from(content.right() - x),
        bar: match bar_in_border {
            true => COMMENT_BAR_IN_BORDER,
            false => COMMENT_BAR,
        },
        padding: app.settings().comments.padding,
    };
    (x, look)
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

/// On the live view, the bar of the comments under a row in the left border's cell, in the
/// color of who wrote the first one (MAX-297); nothing without borders or on the alternate
/// screen
fn draw_live_bars(
    app: &App,
    buf: &mut Buffer,
    content: Rect,
    gutter: Option<Rect>,
    theme: &ThemeConfig,
) {
    let left = gutter.map_or(content.x, |gutter| gutter.x);
    if !app.show_borders() || left == 0 || app.terminal_mode.vt100_screen().alternate_screen() {
        return;
    }
    let (top, bottom) = app.terminal_mode.visible_lines();
    for (line, y) in (top..=bottom).zip(content.top()..content.bottom()) {
        let Some(&(_, id)) = app.terminal_mode.comment_rows_at(line).first() else {
            continue;
        };
        if let Some(comment) = app.comments.iter().find(|comment| comment.id == id) {
            buf[(left - 1, y)]
                .set_symbol(COMMENT_BAR_IN_BORDER)
                .set_fg(source_color(&comment.source, theme));
        }
    }
}

pub fn render_vt100_terminal(
    app: &mut App,
    frame: &mut Frame,
    (content_area, gutter): (Rect, Option<Rect>),
    raw_side_area: Option<Rect>,
    scrollbar_area: Option<Rect>,
    theme: &ThemeConfig,
    highlights: &[KeywordHighlight],
) {
    let view_height = content_area.height as usize;
    let focus = app.focus_target();
    let is_terminal_focused = focus == FocusTarget::Terminal;
    let raw_view = app.settings().raw_side.view;
    // matches shown while data came, found again once a frame (MAX-218)
    app.terminal_mode
        .refresh_stale_matches(&app.rx_bytes, raw_view);

    // the comments' rows, before anything lays the view out (MAX-297)
    let encoding = app.settings().encoding;
    let (comment_x, look) = comment_look(app, content_area, gutter);
    let look_key = {
        let mut hasher = DefaultHasher::new();
        look.hash(&mut hasher);
        hasher.finish()
    };
    let shown = app.settings().comments.show;
    let draw = |list: &[&_]| line_comments_rows(list.iter().copied(), look, theme);
    let (mode, rx, comments) = (&mut app.terminal_mode, &app.rx_bytes, &app.comments);
    mode.update_comment_rows(rx, encoding, comments, (look_key, shown), draw);

    // a raw search's matches are in the dump, its cursor brought it there (MAX-252)
    let dump_search = app.terminal_mode.dump_search();
    let search_jump = app.terminal_mode.search_mut().target_jump.take();
    if let Some((target_row, target_col)) = search_jump.filter(|_| !dump_search) {
        app.terminal_mode.center_on_target_match(
            target_row,
            target_col,
            content_area.width as usize,
            view_height,
        );
    }

    // the dump copy cursor's cell (MAX-256), before the view: the screen may follow it
    let traced = app.terminal_mode.trace_cell(&app.rx_bytes, encoding);

    // with comment rows in the view, the lines a run at a time around them (MAX-297); else the
    // grid as the scroll shows it, the live view's rows holding comments marked in the border
    let layout = app.terminal_mode.layout();
    let laid = (layout.rows().iter()).any(|row| matches!(row, TermRow::Comment { .. }));
    let focused = is_terminal_focused && app.is_app_focused();
    if laid {
        let looks = (theme, highlights);
        draw_grid_runs(app, frame, content_area, &layout, looks, focused);
    } else {
        let pan_y = app.terminal_mode.pan_offset_y() as u16;
        frame.render_widget(grid_widget(app, theme, focused, pan_y), content_area);
        let pan = (app.terminal_mode.pan_offset_x() as u16, pan_y);
        let screen = app.terminal_mode.vt100_screen();
        highlight_grid(frame.buffer_mut(), content_area, screen, pan, highlights);
        draw_links(app, frame.buffer_mut(), content_area, pan, theme);
        draw_live_bars(app, frame.buffer_mut(), content_area, gutter, theme);
    }

    // every overlay finds its row in the layout: a world line's screen row, comment rows
    // between them (MAX-297)
    let pan_x = app.terminal_mode.pan_offset_x();
    let height = content_area.height as usize;
    let row_of = |line: usize| layout.screen_row_of(line).filter(|&row| row < height);
    let (top, bottom) = layout.lines();
    let shown_lines = top..bottom + 1;
    // the dump copy selection's cells on the rows shown, in its look (MAX-256)
    let mirror = (app.terminal_mode).selection_cells(&app.rx_bytes, encoding, shown_lines.clone());

    // the grid rows shown, for mouse clicks (MAX-113): one char per column; a comment row has
    // its comment, a click folds it (MAX-297)
    if app.settings().ui.mouse {
        let (text_rows, comment_rows) = (layout.rows().iter())
            .map(|&row| match row {
                TermRow::Device(line_idx) => {
                    let chars = RowChars::Grid { first: pan_x };
                    (Some(TextRow { line_idx, chars }), None)
                }
                TermRow::Comment { line, row } => {
                    let comment = app.terminal_mode.comment_rows_at(line).get(row);
                    (None, comment.map(|&(_, id)| id))
                }
            })
            .unzip();
        let map = app.frame_map_mut();
        map.text_area = content_area;
        map.text_rows = text_rows;
        map.comment_rows = comment_rows;
    }

    // the times of the lines shown, on their rows (MAX-297: after the scroll is final)
    if let Some(gutter) = gutter {
        render_timestamp_gutter(app, frame, gutter, &layout, theme);
    }
    if laid {
        draw_comment_rows(app, frame.buffer_mut(), content_area, &layout, comment_x);
    }

    let is_search_active = app.terminal_mode.search().shows_matches() && !dump_search;

    if let Some(raw_area) = raw_side_area {
        raw_side::terminal::render(app, frame, raw_area, theme);
    }

    // seach
    if is_search_active {
        let normal_style = *theme.search.search_match;
        let active_style = *theme.search.search_match_active;
        let active_match_idx = app.terminal_mode.search().current_match;

        let buf = frame.buffer_mut();

        for (idx, search_match) in app.terminal_mode.search().matches.iter().enumerate() {
            let Some(viewer_row) = row_of(search_match.line_idx) else {
                continue;
            };

            let char_col_start = search_match.col_idx;
            let match_len = search_match.match_char_len.max(1);

            if char_col_start + match_len <= pan_x {
                continue;
            }

            let is_active = idx == active_match_idx;
            let style = if is_active {
                active_style
            } else {
                normal_style
            };

            for c in 0..match_len {
                let world_col = char_col_start + c;
                if world_col < pan_x {
                    continue;
                }
                let viewer_col = world_col - pan_x;
                if viewer_col >= content_area.width as usize {
                    break;
                }

                let buf_x = content_area.x + viewer_col as u16;
                let buf_y = content_area.y + viewer_row as u16;

                let cell = &mut buf[(buf_x, buf_y)];
                cell.set_style(style);
            }
        }
    }

    // selection
    if app.terminal_mode.copy_state().active {
        // the selected lines' texts, read a grid at a time
        let selecting = app.terminal_mode.copy_state().selection_anchor.is_some();
        let texts = match selecting {
            true => app.terminal_mode.line_texts(shown_lines),
            false => Vec::new(),
        };
        let copy_state = app.terminal_mode.copy_state();
        let cursor = copy_state.cursor;
        let buf = frame.buffer_mut();

        // selection highlight
        if selecting {
            let (start_pos, end_pos) = copy_state.normalized_selection().unwrap();

            for (r, &row) in layout.rows().iter().enumerate().take(height) {
                let TermRow::Device(world_row) = row else {
                    continue;
                };
                if world_row < start_pos.line_idx || world_row > end_pos.line_idx {
                    continue;
                }
                let row_text = texts.get(world_row - top).map_or("", String::as_str);
                let trimmed_len = row_text.trim_end().chars().count();
                for c in 0..content_area.width as usize {
                    let world_col = c + pan_x;
                    if copy_state.is_selected(world_row, world_col) && world_col < trimmed_len {
                        let cell = &mut buf[(content_area.x + c as u16, content_area.y + r as u16)];
                        let raw = copy_state.side == CopySide::Raw;
                        cell.set_style(theme.ui.selection_style(raw));
                    }
                }
            }
        }

        for &((line, col), shown) in &mirror {
            let (Some(row), Some(col)) = (row_of(line), col.checked_sub(pan_x)) else {
                continue;
            };
            if col < content_area.width as usize {
                // the dump selection's ghost, dimmer where written over: still selected (MAX-262)
                let style = match shown {
                    true => theme.ui.selection_ghost_style(true),
                    false => theme
                        .ui
                        .selection_ghost_style(true)
                        .add_modifier(Modifier::DIM),
                };
                buf[(content_area.x + col as u16, content_area.y + row as u16)].set_style(style);
            }
        }

        // the dump copy cursor's cell, its byte still shown or written over (MAX-256)
        if copy_state.side == CopySide::Raw
            && let Some(((line, col), shown)) = traced
            && let Some(row) = row_of(line)
            && let Some(col) = col
                .checked_sub(pan_x)
                .filter(|&col| col < content_area.width as usize)
        {
            let ghost = match shown {
                true => *theme.ui.cursor_ghost,
                false => *theme.ui.cursor_ghost_old,
            };
            // on the dump selection's ghost when it covers the cell (MAX-262)
            let cell = &mut buf[(content_area.x + col as u16, content_area.y + row as u16)];
            let style = match mirror.iter().any(|&(at, _)| at == (line, col + pan_x)) {
                true => ghost_over(cell.style(), ghost),
                false => ghost,
            };
            cell.set_style(style);
        }

        // selection cursor
        if copy_state.side == CopySide::Text
            && let Some(viewer_row) = row_of(cursor.line_idx)
            && let Some(viewer_col) = cursor.char_idx.checked_sub(pan_x)
            && viewer_col < content_area.width as usize
        {
            let screen_x = content_area.x + viewer_col as u16;
            let screen_y = content_area.y + viewer_row as u16;

            if !app.is_app_focused() {
                buf[(screen_x, screen_y)]
                    .set_style(Style::default().add_modifier(Modifier::REVERSED));
            }
            frame.set_cursor_position((screen_x, screen_y));
        }
    }

    // scrollbar
    if let Some(sb_area) = scrollbar_area {
        let max_vertical = app.terminal_mode.max_vertical_scroll();
        let has_borders = app.show_borders();

        if max_vertical > 0 && view_height > 0 {
            let position_from_top =
                max_vertical.saturating_sub(app.terminal_mode.scrollback_offset());

            let mut scrollbar_state = ScrollbarState::new(max_vertical)
                .viewport_content_length(view_height)
                .position(position_from_top);

            frame.render_stateful_widget(scrollbar(theme), sb_area, &mut scrollbar_state);
            // the marks' ticks, each at its row of the scrollback and the screen (MAX-164)
            if app.settings().ui.marks.scrollbar {
                let marks = app.terminal_mode.marks().sorted();
                let total = app.terminal_mode.total_timeline_len();
                let owners = app.terminal_mode.marks();
                draw_scrollbar_marks(frame.buffer_mut(), sb_area, &marks, owners, total, theme);
            }
            // for the mouse (MAX-142)
            app.frame_map_mut().scrollbar = Some(ScrollbarMap {
                area: sb_area,
                max: max_vertical,
                position: position_from_top,
                view: view_height,
            });
        } else if !has_borders {
            let blank = Paragraph::new(" ");
            frame.render_widget(blank, sb_area);
        }
    }

    // emulation cursor
    let screen = app.terminal_mode.vt100_screen();
    let is_scrolled_into_history = screen.scrollback() > 0;

    if !app.terminal_mode.copy_state().active
        && !app.terminal_mode.search().active
        && is_terminal_focused
        && !screen.hide_cursor()
        && !is_scrolled_into_history
    {
        let (c_row, c_col) = screen.cursor_position();

        let local_col = c_col.checked_sub(app.terminal_mode.pan_offset_x() as u16);
        let local_row = c_row.checked_sub(app.terminal_mode.pan_offset_y() as u16);

        if let (Some(col), Some(row)) = (local_col, local_row)
            && col < content_area.width
            && row < content_area.height
        {
            let cursor_x = content_area.x + col;
            let cursor_y = content_area.y + row;
            if !app.is_app_focused() {
                let buf = frame.buffer_mut();
                buf[(cursor_x, cursor_y)].set_style(*theme.ui.cursor_unfocused);
            }
            frame.set_cursor_position((cursor_x, cursor_y));
        }
    }

    // search input
    // open, or its matches kept in copy mode (MAX-215)
    if app.terminal_mode.search().active || app.terminal_mode.search().shows_matches() {
        let (targets, query) = render_search_bar(app, frame, content_area, theme);
        let map = app.frame_map_mut();
        map.click_targets.extend(targets);
        map.search_query = query;
    }

    // the row a mark jump landed on, flashed for a moment (MAX-164)
    if let Some((flash, letter)) = app.mark_flash(Mode::Terminal) {
        let style = flash_style(app.terminal_mode.marks().owner(letter), theme);
        if let Some(row) = row_of(flash) {
            let row = Rect {
                y: content_area.y + row as u16,
                height: 1,
                ..content_area
            };
            frame.buffer_mut().set_style(row, style);
        }
    }

    // flash for screenshot
    if app.terminal_mode.is_flashing() {
        let buf = frame.buffer_mut();
        for y in content_area.top()..content_area.bottom() {
            for x in content_area.left()..content_area.right() {
                let cell = &mut buf[(x, y)];
                cell.set_style(*theme.ui.flash);
            }
        }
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
/// gutter's `│`, else in the left border; with neither, none (never over the screen's text)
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
