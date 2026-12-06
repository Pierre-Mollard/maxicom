//! Bytes sent in terminal mode: typed keys (#31) and bracketed paste (#28).

use super::*;
use crate::inputs::SearchModeAction;

/// Bytes restored without their times
fn untimed(bytes: &[u8]) -> [TimedChunk<'_>; 1] {
    [TimedChunk { bytes, time: None }]
}
use crossterm::event::{KeyCode, KeyModifiers};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn sent(code: KeyCode, modifiers: KeyModifiers, application_cursor: bool) -> Vec<u8> {
    encode_terminal_key(
        KeyEvent::new(code, modifiers),
        application_cursor,
        BackspaceByte::Del,
    )
    .unwrap()
}

/// Normal cursor mode sends the same bytes as before #31 (captured from the old
/// `handle_terminal_mode` in inputs.rs).
/// How: arrows, Home, End, a modified arrow, a char, Enter, F1 and PageUp.
#[test]
fn keys_in_normal_cursor_mode() {
    let none = KeyModifiers::NONE;
    assert_eq!(sent(KeyCode::Up, none, false), b"\x1b[A");
    assert_eq!(sent(KeyCode::Down, none, false), b"\x1b[B");
    assert_eq!(sent(KeyCode::Right, none, false), b"\x1b[C");
    assert_eq!(sent(KeyCode::Left, none, false), b"\x1b[D");
    assert_eq!(sent(KeyCode::Home, none, false), b"\x1b[H");
    assert_eq!(sent(KeyCode::End, none, false), b"\x1b[F");
    assert_eq!(
        sent(KeyCode::Up, KeyModifiers::CONTROL, false),
        b"\x1b[1;5A"
    );
    assert_eq!(sent(KeyCode::Char('a'), none, false), b"a");
    assert_eq!(sent(KeyCode::Enter, none, false), b"\r");
    assert_eq!(sent(KeyCode::F(1), none, false), b"\x1bOP");
    assert_eq!(sent(KeyCode::PageUp, none, false), b"\x1b[5~");
}

/// Application cursor mode only changes unmodified arrows, Home and End to `ESC O x`.
/// How: the same keys with the mode on.
#[test]
fn keys_in_application_cursor_mode() {
    let none = KeyModifiers::NONE;
    assert_eq!(sent(KeyCode::Up, none, true), b"\x1bOA");
    assert_eq!(sent(KeyCode::Down, none, true), b"\x1bOB");
    assert_eq!(sent(KeyCode::Right, none, true), b"\x1bOC");
    assert_eq!(sent(KeyCode::Left, none, true), b"\x1bOD");
    assert_eq!(sent(KeyCode::Home, none, true), b"\x1bOH");
    assert_eq!(sent(KeyCode::End, none, true), b"\x1bOF");
    assert_eq!(sent(KeyCode::Up, KeyModifiers::CONTROL, true), b"\x1b[1;5A");
    assert_eq!(sent(KeyCode::Char('a'), none, true), b"a");
    assert_eq!(sent(KeyCode::PageUp, none, true), b"\x1b[5~");
}

/// Terminal mode with the bytes received, as the app holds them (MAX-290): the calls that read
/// the bytes are given them here, the others go to the mode itself
struct Term {
    mode: TerminalMode,
    rx: RxStream,
}

impl std::ops::Deref for Term {
    type Target = TerminalMode;

    fn deref(&self) -> &TerminalMode {
        &self.mode
    }
}

impl std::ops::DerefMut for Term {
    fn deref_mut(&mut self) -> &mut TerminalMode {
        &mut self.mode
    }
}

impl Term {
    fn new(history: usize, rows: u16, cols: u16) -> Self {
        Self {
            mode: TerminalMode::new(history, rows, cols),
            rx: RxStream::new(0),
        }
    }

    /// A device read, kept with the bytes received first, as `App::feed` does
    fn process_device_rx(
        &mut self,
        encoding: TextEncoding,
        bytes: &[u8],
        add_cr: bool,
        add_lf: bool,
        trace: bool,
    ) {
        self.rx.push(bytes);
        let rx = &self.rx;
        (self.mode).process_device_rx(rx, encoding, bytes, add_cr, add_lf, trace);
    }

    fn restore(
        &mut self,
        encoding: TextEncoding,
        chunks: &[TimedChunk],
        separator: &str,
        trace: bool,
    ) {
        let first = self.rx.end();
        for chunk in chunks {
            self.rx.push(chunk.bytes);
        }
        let newlines = (false, false);
        (self.mode).restore(
            (&self.rx, first),
            encoding,
            chunks,
            separator,
            newlines,
            trace,
        );
    }

    /// The history cleared with the bytes received, as `clear-history` does
    fn clear_history(&mut self) {
        self.mode.clear_history();
        self.rx.clear();
        self.mode.dump.clear();
    }

    fn searching(&mut self) -> TerminalSearch<'_> {
        self.mode.searching(&self.rx)
    }

    fn handle_copy_action(
        &mut self,
        action: CopyModeAction,
        settings: &SettingsConfig,
    ) -> Option<String> {
        self.mode.handle_copy_action(&self.rx, action, settings)
    }

    fn selection_bytes(&mut self, encoding: TextEncoding) -> Vec<Range<u64>> {
        self.mode.selection_bytes(&self.rx, encoding)
    }

    fn writes_at(
        &mut self,
        line: usize,
        col: usize,
        encoding: TextEncoding,
        max: usize,
    ) -> Option<Vec<Write>> {
        self.mode.writes_at(&self.rx, line, col, encoding, max)
    }

    fn written_at(
        &mut self,
        offset: u64,
        encoding: TextEncoding,
    ) -> Option<((usize, usize), bool)> {
        self.mode.written_at(&self.rx, offset, encoding)
    }

    /// The cell a comment numbered `id` on byte `anchor` goes under (MAX-297), from the
    /// comments' cache
    fn comment_cell(&mut self, id: u64, anchor: u64) -> Option<Cell> {
        let mut comment =
            Comment::new(anchor, CommentSource::User, String::new(), Timestamp::now());
        comment.id = id;
        let mode = &mut self.mode;
        (mode.term_comments).cell(&mode.dump, &self.rx, TextEncoding::Utf8, &comment)
    }
}

fn terminal(rows: u16) -> Term {
    Term::new(100, rows, 80)
}

/// Feeds one line per chunk, 1 ms apart so every row gets a distinct timestamp.
fn feed_lines(tm: &mut TerminalMode, lines: &[&str]) {
    for (i, line) in lines.iter().enumerate() {
        let sep = if i + 1 < lines.len() { "\r\n" } else { "" };
        tm.process_rx(TextEncoding::Utf8, format!("{line}{sep}").as_bytes());
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Timestamps of every world row, history first (top to bottom).
fn timeline(tm: &TerminalMode) -> Vec<Option<Timestamp>> {
    (0..tm.total_timeline_len())
        .map(|i| tm.get_timeline_timestamp(i))
        .collect()
}

fn terminal_with(history: usize, rows: u16) -> Term {
    Term::new(history, rows, 80)
}

/// Feeds each line as its own chunk, 1 ms apart, and returns each line's text with the
/// timestamp of the row the cursor is on right after it arrived.
fn feed_and_stamp(tm: &mut TerminalMode, lines: &[&str]) -> Vec<(String, Option<Timestamp>)> {
    let mut stamps = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let sep = if i == 0 { "" } else { "\r\n" };
        tm.process_rx(TextEncoding::Utf8, format!("{sep}{line}").as_bytes());
        let cursor_world = tm.get_max_scrollback() + tm.vt100_screen().cursor_position().0 as usize;
        stamps.push((line.to_string(), tm.get_timeline_timestamp(cursor_world)));
        std::thread::sleep(Duration::from_millis(1));
    }
    stamps
}

/// Checks every world row with text has the timestamp its line got when it arrived.
fn assert_rows_keep_their_stamps(tm: &mut TerminalMode, stamps: &[(String, Option<Timestamp>)]) {
    let world = tm.get_max_scrollback() + tm.get_vt100_size().0 as usize;
    assert_eq!(
        tm.total_timeline_len(),
        world,
        "one timestamp slot per world row"
    );
    for row in 0..world {
        let text = read_vt100_world_line_text(&mut tm.vt100_parser, tm.max_content_scrollback, row)
            .unwrap();
        if let Some((_, ts)) = stamps.iter().find(|(line, _)| *line == text.trim_end()) {
            assert!(ts.is_some(), "{text:?} was never stamped");
            assert_eq!(tm.get_timeline_timestamp(row), *ts, "row {row} {text:?}");
        }
    }
}

/// Text of a world row, without the trailing spaces.
fn row_text(tm: &mut TerminalMode, row: usize) -> String {
    read_vt100_world_line_text(&mut tm.vt100_parser, tm.max_content_scrollback, row)
        .unwrap_or_default()
        .trim_end()
        .to_string()
}

/// The absolute number of the main screen row showing `text` (MAX-290), none when no row kept
/// shows it
fn row_number(tm: &mut TerminalMode, text: &str) -> Option<u64> {
    let world = tm.max_content_scrollback + usize::from(tm.get_vt100_size().0);
    let row = (0..world).find(|&row| row_text(tm, row) == text)?;
    Some(tm.first_row() + row as u64)
}

/// The absolute numbers of the rows showing `l<from>` to `l<to>`
fn row_numbers(tm: &mut TerminalMode, lines: std::ops::RangeInclusive<u64>) -> Vec<Option<u64>> {
    lines.map(|n| row_number(tm, &format!("l{n}"))).collect()
}

/// MAX-290: a row's absolute number (the rows before it, evicted or cleared, plus its world
/// line) stays with the row as it scrolls into the scrollback and as the scrollback evicts;
/// after a clear the numbers go on past every row cleared.
/// How: a 3-row history under a 2-row grid fed l0..l6 (2 rows evicted), cleared, then l7.
#[test]
fn rows_keep_their_absolute_number() {
    let mut tm = terminal_with(3, 2);
    tm.process_rx(TextEncoding::Utf8, b"l0\r\nl1\r\nl2");
    assert_eq!(row_numbers(&mut tm, 0..=2), [Some(0), Some(1), Some(2)]);
    tm.process_rx(TextEncoding::Utf8, b"\r\nl3\r\nl4\r\nl5\r\nl6");
    assert_eq!(tm.first_row(), 2);
    let kept = row_numbers(&mut tm, 2..=6);
    assert_eq!(kept, [2, 3, 4, 5, 6].map(Some));

    tm.clear_history();
    tm.process_rx(TextEncoding::Utf8, b"l7");
    assert_eq!(row_number(&mut tm, "l7"), Some(7));
}

/// MAX-290: a resize moves rows between the screen and the scrollback, never their numbers,
/// with or without rows evicted before it: a row kept has its number, a row the full
/// scrollback evicted is gone, the blank rows vt100 puts back in their place on a grow don't
/// push the rows kept down.
/// How: l0..l9 on a 4-row grid with a 100-row history then a 3-row one (3 rows evicted),
/// shrunk to 2 rows (2 more evicted from the 3-row one), grown to 6.
#[test]
fn resize_keeps_the_row_numbers() {
    for history in [100, 3] {
        let mut tm = terminal_with(history, 4);
        let lines: Vec<String> = (0..10).map(|n| format!("l{n}")).collect();
        tm.process_rx(TextEncoding::Utf8, lines.join("\r\n").as_bytes());
        let first = 10 - (history.min(6) as u64 + 4);
        let before = row_numbers(&mut tm, first..=9);
        assert_eq!(
            before,
            (first..=9).map(Some).collect::<Vec<_>>(),
            "{history}"
        );
        for rows in [2, 6] {
            tm.set_vt100_size(rows, 80);
            let after = row_numbers(&mut tm, first..=9);
            let kept = after
                .iter()
                .zip(&before)
                .filter(|(after, _)| after.is_some());
            assert!(
                kept.clone().all(|(after, before)| after == before),
                "{after:?}"
            );
            assert!(
                kept.count() >= usize::from(rows.min(4)),
                "{history}, {rows}: {after:?}"
            );
        }
    }
}

/// MAX-290: the alternate screen scrolls its own grid: the main screen's rows keep their
/// numbers, none counted gone.
/// How: l0..l4 on a 2-row grid, 20 lines on the alternate screen, back to the main one.
#[test]
fn alternate_screen_keeps_the_row_numbers() {
    let mut tm = terminal_with(100, 2);
    tm.process_rx(TextEncoding::Utf8, b"l0\r\nl1\r\nl2\r\nl3\r\nl4");
    let before = row_numbers(&mut tm, 0..=4);
    let full_screen: String = (0..20).map(|n| format!("menu {n}\r\n")).collect();
    tm.process_rx(
        TextEncoding::Utf8,
        format!("\x1b[?1049h{full_screen}").as_bytes(),
    );
    tm.process_rx(TextEncoding::Utf8, b"\x1b[?1049l");
    assert_eq!(tm.first_row(), 0);
    assert_eq!(row_numbers(&mut tm, 0..=4), before);
}

/// Search text is built once and reused while typing, and rebuilt after anything that
/// changes the terminal's text: RX, resize, clear (#12).
/// How: count the matches of "hit" before and after each of those.
#[test]
fn search_text_follows_terminal_changes() {
    let mut tm = terminal(3);
    feed_lines(&mut tm, &["hit", "miss"]);
    tm.search_state.query = tui_input::Input::new("hit".to_string());
    let matches = |tm: &mut Term| {
        tm.searching().update_search_matches(RawSideView::default());
        tm.search_state.matches.len()
    };
    assert_eq!(matches(&mut tm), 1);
    assert_eq!(matches(&mut tm), 1);

    tm.process_rx(TextEncoding::Utf8, b"\r\nhit again");
    assert_eq!(matches(&mut tm), 2);

    // a shrink of 3 cols cuts "hit again" to "hit": still 2 rows, and nothing stale
    tm.set_vt100_size(3, 3);
    assert_eq!(matches(&mut tm), 2);

    tm.clear_history();
    assert_eq!(matches(&mut tm), 0);
}

/// Once scrollback is full each new row evicts the oldest: the copy cursor, the selection
/// anchor and the search matches stay on their rows instead of sliding (#34).
/// How: 3 rows of history, 2 on screen, cursor and anchor on "l4", a match on "l5", then
/// 2 more lines; then enough lines to evict the match's row too.
#[test]
fn line_refs_follow_rows_when_scrollback_is_full() {
    let mut tm = terminal_with(3, 2);
    feed_and_stamp(&mut tm, &["l0", "l1", "l2", "l3", "l4", "l5", "l6"]);
    let l4 = (0..5).find(|&r| row_text(&mut tm, r) == "l4").unwrap();
    tm.copy_state.enter_at(l4, 1);
    tm.copy_state.selection_anchor = Some(tm.copy_state.cursor);
    tm.search_state.query = tui_input::Input::new("l5".to_string());
    tm.searching().update_search_matches(RawSideView::default());
    assert_eq!(tm.search_state.matches.len(), 1);

    tm.process_rx(TextEncoding::Utf8, b"\r\nl7\r\nl8");
    let cursor_row = tm.copy_state.cursor.line_idx;
    assert_eq!(row_text(&mut tm, cursor_row), "l4");
    assert_eq!(tm.copy_state.cursor.char_idx, 1);
    let anchor_row = tm.copy_state.selection_anchor.unwrap().line_idx;
    assert_eq!(row_text(&mut tm, anchor_row), "l4");
    let match_row = tm.search_state.matches[0].line_idx;
    assert_eq!(row_text(&mut tm, match_row), "l5");

    // "l5" and "l4" scroll out of the history: the match goes, the cursor stays on row 0
    tm.process_rx(TextEncoding::Utf8, b"\r\nl9\r\nl10\r\nl11");
    assert!(tm.search_state.matches.is_empty());
    assert_eq!(tm.copy_state.cursor.line_idx, 0);
}

/// MAX-164: a mark goes on the terminal cursor's row, or on the copy cursor's in copy mode; it
/// follows its row when the scrollback is full, goes with it, and clearing the history takes
/// them all.
/// How: 3 rows of history, 2 on screen: a on "l4" (cursor), b on "l2" (copy cursor), then
/// lines until "l2" is evicted (row 0 after "l6", gone after "l7"), then cleared.
#[test]
fn marks_follow_their_rows_and_go_with_them() {
    let mut tm = terminal_with(3, 2);
    feed_and_stamp(&mut tm, &["l0", "l1", "l2", "l3", "l4"]);
    let a = tm.add_mark('a').unwrap();
    assert_eq!(row_text(&mut tm, a), "l4");
    assert_eq!(tm.add_mark('1'), None);
    let l2 = (0..5).find(|&r| row_text(&mut tm, r) == "l2").unwrap();
    tm.copy_state.enter_at(l2, 1);
    assert_eq!(tm.add_mark('b'), Some(l2));
    tm.copy_state.active = false;

    tm.process_rx(TextEncoding::Utf8, b"\r\nl5");
    let a = tm.marks().get('a').unwrap();
    assert_eq!(row_text(&mut tm, a), "l4");
    let b = tm.marks().get('b').unwrap();
    assert_eq!(row_text(&mut tm, b), "l2");
    tm.process_rx(TextEncoding::Utf8, b"\r\nl6");
    assert_eq!(tm.marks().get('b'), Some(0));
    tm.process_rx(TextEncoding::Utf8, b"\r\nl7");
    assert_eq!(tm.marks().get('b'), None);
    assert!(tm.marks().get('a').is_some());

    assert!(tm.remove_mark('a').is_some());
    tm.add_mark('c');
    tm.clear_history();
    assert!(tm.marks().sorted().is_empty());
}

/// One chunk with several lines stamps every row it writes, the first one included (#13).
/// How: "a", "b", "c" in a single chunk on a 5 row screen; the 2 rows below stay unstamped.
#[test]
fn one_chunk_stamps_every_row_it_writes() {
    let mut tm = terminal(5);
    tm.process_rx(TextEncoding::Utf8, b"a\r\nb\r\nc");
    let timeline = timeline(&tm);
    assert!(timeline[..3].iter().all(Option::is_some), "{timeline:?}");
    assert!(timeline[3..].iter().all(Option::is_none), "{timeline:?}");
}

/// Once scrollback is full, every new row drops the oldest one: timestamps stay on their
/// rows instead of drifting (#13).
/// How: 3 rows of history, 2 on screen, 8 lines one chunk each.
#[test]
fn timestamps_follow_rows_with_full_scrollback() {
    let mut tm = terminal_with(3, 2);
    let stamps = feed_and_stamp(&mut tm, &["l0", "l1", "l2", "l3", "l4", "l5", "l6", "l7"]);
    assert_eq!(tm.get_max_scrollback(), 3);
    assert_rows_keep_their_stamps(&mut tm, &stamps);
}

/// Without scrollback, rows scrolled off the top take their timestamps with them (#13).
/// How: `history_size = 0`, 2 rows, 5 lines.
#[test]
fn timestamps_follow_rows_without_scrollback() {
    let mut tm = terminal_with(0, 2);
    let stamps = feed_and_stamp(&mut tm, &["l0", "l1", "l2", "l3", "l4"]);
    assert_eq!(tm.get_max_scrollback(), 0);
    assert_rows_keep_their_stamps(&mut tm, &stamps);
}

/// `CSI 3 J` clears scrollback: its timestamps go too, the screen keeps its own (#13).
/// How: 6 lines on 3 rows, then `ESC[3J`.
#[test]
fn clear_scrollback_drops_its_timestamps() {
    let mut tm = terminal(3);
    let stamps = feed_and_stamp(&mut tm, &["l0", "l1", "l2", "l3", "l4", "l5"]);
    tm.process_rx(TextEncoding::Utf8, b"\x1b[3J");
    assert_eq!(tm.get_max_scrollback(), 0);
    assert_rows_keep_their_stamps(&mut tm, &stamps);
}

/// The alternate screen (vim, less) never touches the main screen's timestamps (#13).
/// How: 4 lines, then 10 lines in the alternate screen, then back.
#[test]
fn alternate_screen_keeps_main_timestamps() {
    let mut tm = terminal(3);
    let stamps = feed_and_stamp(&mut tm, &["l0", "l1", "l2", "l3"]);
    let before = timeline(&tm);
    tm.process_rx(TextEncoding::Utf8, b"\x1b[?1049h");
    for i in 0..10 {
        tm.process_rx(TextEncoding::Utf8, format!("alt{i}\r\n").as_bytes());
    }
    tm.process_rx(TextEncoding::Utf8, b"\x1b[?1049l");
    assert_eq!(timeline(&tm), before);
    assert_rows_keep_their_stamps(&mut tm, &stamps);
}

/// The max scrollback is the number of rows scrolled off, read with `scrollback_len` instead
/// of the old set/read/restore offset trick, and the view offset is left alone (#29).
/// How: 6 lines on a 3 row screen, scrolled back by 1.
#[test]
fn max_scrollback_counts_scrolled_rows() {
    let mut tm = terminal(3);
    feed_lines(&mut tm, &["1", "2", "3", "4", "5", "6"]);
    assert_eq!(tm.get_max_scrollback(), 3);
    tm.vt100_parser.screen_mut().set_scrollback(1);
    tm.refresh_max_scrollback();
    assert_eq!(tm.get_max_scrollback(), 3);
    assert_eq!(tm.vt100_screen().scrollback(), 1);
}

/// vt100 0.18 pushes the top rows into scrollback when the height shrinks (cursor at the
/// bottom) and pulls them back when it grows: the timestamps follow their rows (#29).
/// How: 4 lines on 4 rows, shrink to 2, then grow back to 4, comparing the timestamps of
/// the whole world (history + screen) with the ones before.
#[test]
fn resize_moves_timestamps_with_rows() {
    let mut tm = terminal(4);
    feed_lines(&mut tm, &["a", "b", "c", "d"]);
    let before = timeline(&tm);
    assert_eq!(before.len(), 4);
    assert!(before.iter().all(Option::is_some));

    tm.set_vt100_size(2, 80);
    assert_eq!(tm.get_max_scrollback(), 2);
    assert_eq!(timeline(&tm), before);

    tm.set_vt100_size(4, 80);
    assert_eq!(tm.get_max_scrollback(), 0);
    assert_eq!(timeline(&tm), before);
}

/// Shrinking with a full scrollback pushes the top rows in and evicts as many of the oldest:
/// timestamps leave from the top, not the bottom.
/// How: 3 rows of history, 4 on screen, 8 lines (scrollback full), shrink to 2.
#[test]
fn shrink_with_full_scrollback_evicts_oldest_timestamps() {
    let mut tm = terminal_with(3, 4);
    let lines = ["l0", "l1", "l2", "l3", "l4", "l5", "l6", "l7"];
    let stamps = feed_and_stamp(&mut tm, &lines);
    assert_eq!(tm.get_max_scrollback(), 3);
    tm.set_vt100_size(2, 80);
    assert_eq!(tm.get_max_scrollback(), 3);
    assert_rows_keep_their_stamps(&mut tm, &stamps);
}

/// Growing past what scrollback still holds makes vt100 insert blank rows at the top (for the
/// rows it evicted): they get empty slots there, the other rows keep theirs (#13b).
/// How: 3 rows of history, 2 on screen, 8 lines, grow to 7 (3 rows pulled back, 2 blank).
#[test]
fn grow_past_scrollback_inserts_blank_rows_at_top() {
    let mut tm = terminal_with(3, 2);
    let lines = ["l0", "l1", "l2", "l3", "l4", "l5", "l6", "l7"];
    let stamps = feed_and_stamp(&mut tm, &lines);
    tm.set_vt100_size(7, 80);
    assert_eq!(tm.get_max_scrollback(), 0);
    assert_eq!(timeline(&tm)[..2], [None, None]);
    assert_rows_keep_their_stamps(&mut tm, &stamps);
}

/// Without scrollback every row inserted at the top on grow is blank (#13b).
/// How: `history_size = 0`, 2 rows, 5 lines, grow to 4.
#[test]
fn grow_without_scrollback_inserts_blank_rows_at_top() {
    let mut tm = terminal_with(0, 2);
    let stamps = feed_and_stamp(&mut tm, &["l0", "l1", "l2", "l3", "l4"]);
    tm.set_vt100_size(4, 80);
    assert_eq!(timeline(&tm)[..2], [None, None]);
    assert_rows_keep_their_stamps(&mut tm, &stamps);
}

/// With the cursor at the top, shrinking drops rows from the bottom (nothing goes to
/// scrollback), like before 0.18: the bottom timestamps are dropped.
/// How: 1 line on 4 rows, shrink to 2.
#[test]
fn resize_with_cursor_at_top_drops_bottom_rows() {
    let mut tm = terminal(4);
    feed_lines(&mut tm, &["a"]);
    let before = timeline(&tm);
    tm.set_vt100_size(2, 80);
    assert_eq!(tm.get_max_scrollback(), 0);
    assert_eq!(timeline(&tm), before[..2]);
}

/// Copy mode reads a row like vt100 shows it: the gaps a tab or a cursor move leave are
/// spaces, so the copy cursor's char index is the screen column search and the selection use.
/// How: "a\\tb" and "ESC[5C" then "c", read from the screen and once scrolled into history.
#[test]
fn copy_mode_row_text_keeps_gaps() {
    let mut tm = terminal(3);
    tm.process_rx(TextEncoding::Utf8, b"a\tb\r\n\x1b[5Cc");
    let read = |tm: &mut TerminalMode, row| {
        read_vt100_world_line_text(&mut tm.vt100_parser, tm.max_content_scrollback, row)
    };
    assert_eq!(read(&mut tm, 0).as_deref(), Some("a       b"));
    assert_eq!(read(&mut tm, 1).as_deref(), Some("     c"));

    tm.process_rx(TextEncoding::Utf8, b"\r\n\r\n\r\n");
    assert_eq!(tm.get_max_scrollback(), 2);
    assert_eq!(read(&mut tm, 0).as_deref(), Some("a       b"));
    assert_eq!(read(&mut tm, 1).as_deref(), Some("     c"));
}

/// The mode follows what the remote sends: `ESC[?1h` turns it on, `ESC[?1l` off.
/// How: an Up key through `update_action_terminal` before, during and after the mode.
#[test]
fn cursor_mode_follows_remote() {
    let mut tm = Term::new(100, 24, 80);
    let up = |tm: &mut TerminalMode| match tm
        .update_action_terminal(TerminalAction::Key(key(KeyCode::Up)), BackspaceByte::Del)
    {
        UpdateEffect::Transmit(bytes) => bytes,
        _ => panic!("expected a transmit"),
    };
    assert_eq!(up(&mut tm), b"\x1b[A");
    tm.process_rx(TextEncoding::Utf8, b"\x1b[?1h");
    assert_eq!(up(&mut tm), b"\x1bOA");
    tm.process_rx(TextEncoding::Utf8, b"\x1b[?1l");
    assert_eq!(up(&mut tm), b"\x1b[A");
}

/// LF, CRLF and CR all become one `\r`, like pressing Enter.
/// How: one paste with each kind of line break.
#[test]
fn terminal_paste_line_breaks_become_cr() {
    assert_eq!(terminal_paste_bytes("a\nb\r\nc\rd", false), b"a\rb\rc\rd");
}

/// The paste markers are only added when the remote enabled bracketed paste.
/// How: same text with the remote flag off then on.
#[test]
fn terminal_paste_markers_follow_remote_mode() {
    assert_eq!(terminal_paste_bytes("ls", false), b"ls");
    assert_eq!(terminal_paste_bytes("ls", true), b"\x1b[200~ls\x1b[201~");
}

/// Non-ASCII text is sent as its UTF-8 bytes, like typed chars.
/// How: a paste with an accented char.
#[test]
fn terminal_paste_keeps_utf8() {
    assert_eq!(terminal_paste_bytes("é", false), "é".as_bytes());
}

/// MAX-72: keys that only move the query cursor don't re-run the search (same as line
/// mode); a key that changes the query does.
#[test]
fn query_cursor_keys_keep_the_current_match() {
    let mut tm = terminal(3);
    feed_lines(&mut tm, &["hit a", "hit b"]);
    tm.search_state.active = true;
    tm.search_state.query = tui_input::Input::new("hit".to_string());
    tm.searching().update_search_matches(RawSideView::default());
    tm.search_state.next_match();
    tm.search_state.target_jump = None;

    tm.searching()
        .handle_input_search(key(KeyCode::Left), RawSideView::default());
    assert_eq!(tm.search_state.current_match, 1);
    assert_eq!(tm.search_state.target_jump, None);

    tm.searching()
        .handle_input_search(key(KeyCode::Right), RawSideView::default());
    tm.searching()
        .handle_input_search(key(KeyCode::Char(' ')), RawSideView::default());
    assert_eq!(tm.search_state.current_match, 0);
    assert!(tm.search_state.target_jump.is_some());
}

/// A view of `cols`x`rows` in `mode`, the configured size 24x80; 10x40 for `auto`, whose
/// smallest size it is (MAX-282): below the views of the tests, so they show its sizing
fn view(tm: &mut TerminalMode, mode: TerminalDimensionMode, cols: u16, rows: u16) {
    let (conf_rows, conf_cols) = match mode {
        TerminalDimensionMode::Auto => (10, 40),
        _ => (24, 80),
    };
    tm.update_viewport(ViewportSize::new(cols, rows), 0, mode, conf_rows, conf_cols);
}

/// MAX-140: `auto`, `match_view` and `fixed_cols` don't shrink the grid past the content
/// below the cursor (vt100 would drop those rows), and finish shrinking once it is gone.
/// How: a 30-row grid with "menu" on row 20 and the prompt on row 1, a 10-row view in each
/// mode, then the screen cleared.
#[test]
fn shrinking_keeps_the_rows_below_the_cursor() {
    use TerminalDimensionMode::{Auto, FixedCols, MatchView};
    for mode in [Auto, MatchView, FixedCols] {
        let mut tm = terminal(30);
        tm.process_rx(TextEncoding::Utf8, b"\x1b[20;1Hmenu\x1b[1;1H$ ");
        view(&mut tm, mode, 80, 10);
        assert_eq!(tm.get_vt100_size(), (20, 80), "{mode:?}");
        let menu = tm.get_max_scrollback() + 19;
        assert_eq!(row_text(&mut tm, menu), "menu", "{mode:?}");

        tm.process_rx(TextEncoding::Utf8, b"\x1b[2J");
        view(&mut tm, mode, 80, 10);
        assert_eq!(tm.get_vt100_size(), (10, 80), "{mode:?}");
    }
}

/// MAX-140: `auto` and `match_view` don't make the grid narrower than its widest row (vt100
/// would cut the rows), and finish once that row is gone; with blank rows and columns only
/// they match the view.
/// How: in each mode, a 70-column row on an 80-column grid and a 40x10 view, then the screen
/// cleared; a fresh grid with a prompt only.
#[test]
fn shrinking_keeps_the_widest_row() {
    use TerminalDimensionMode::{Auto, MatchView};
    for mode in [Auto, MatchView] {
        let mut tm = terminal(10);
        let long = "x".repeat(70);
        tm.process_rx(TextEncoding::Utf8, long.as_bytes());
        view(&mut tm, mode, 40, 10);
        assert_eq!(tm.get_vt100_size(), (10, 70), "{mode:?}");
        let row = tm.get_max_scrollback();
        assert_eq!(row_text(&mut tm, row), long, "{mode:?}");

        tm.process_rx(TextEncoding::Utf8, b"\x1b[2J");
        view(&mut tm, mode, 40, 10);
        assert_eq!(tm.get_vt100_size(), (10, 40), "{mode:?}");

        let mut tm = terminal(30);
        tm.process_rx(TextEncoding::Utf8, b"$ ");
        view(&mut tm, mode, 40, 10);
        assert_eq!(tm.get_vt100_size(), (10, 40), "{mode:?}");
    }
}

/// MAX-140: a size the user asks for (the resize popup, fit to the view) applies exactly,
/// content or not; only the automatic resizes keep the content.
/// How: a 70-column row and "menu" below the cursor, then a 5x40 size.
#[test]
fn an_explicit_size_applies_as_asked() {
    let mut tm = terminal(30);
    let long = "x".repeat(70);
    tm.process_rx(
        TextEncoding::Utf8,
        format!("{long}\x1b[20;1Hmenu\x1b[1;1H").as_bytes(),
    );
    tm.set_vt100_size(5, 40);
    assert_eq!(tm.get_vt100_size(), (5, 40));
}

/// A 100-column line `A0123…` and a 130-column one `Bbcd…`, received on a 120x10 grid (the
/// second one wraps), then 20 more lines to push both into the scrollback if `scrolled`
fn wide_lines(mode: TerminalDimensionMode, scrolled: bool) -> Term {
    let a: String = std::iter::once('A')
        .chain((1..100).map(|i| char::from(b'0' + i % 10)))
        .collect();
    let b: String = std::iter::once('B')
        .chain((1..130).map(|i| char::from(b'a' + i % 26)))
        .collect();
    let mut tm = terminal(24);
    tm.set_vt100_size(10, 120);
    tm.process_rx(TextEncoding::Utf8, format!("{a}\r\n{b}\r\n").as_bytes());
    if scrolled {
        for i in 0..20 {
            tm.process_rx(TextEncoding::Utf8, format!("line {i}\r\n").as_bytes());
        }
    }
    view(&mut tm, mode, 120, 10);
    tm
}

/// The length of the line starting with `first` as search and copy read it, and the cells
/// vt100 still holds for it, read past the grid's width
fn line_widths(tm: &mut TerminalMode, first: char) -> (usize, usize) {
    let read = tm
        .all_text_lines()
        .iter()
        .find(|line| line.starts_with(first))
        .map_or(0, |line| line.trim_end().len());
    let rows = tm.get_vt100_size().0;
    let mut held = 0;
    for offset in 0..=tm.get_max_scrollback() {
        tm.vt100_parser.screen_mut().set_scrollback(offset);
        let screen = tm.vt100_parser.screen();
        for row in (0..rows).filter(|&row| {
            screen
                .cell(row, 0)
                .is_some_and(|c| c.contents() == first.to_string())
        }) {
            held = (0..u16::MAX)
                .take_while(|&col| screen.cell(row, col).is_some_and(|c| c.has_contents()))
                .count();
        }
    }
    tm.vt100_parser.screen_mut().set_scrollback(0);
    (read, held)
}

/// MAX-282: `grow_only` never loses a line, on screen or in the scrollback; its pan reaches
/// the content, not the grid's blank columns past it, and a wider grid clears the wrap of the
/// rows on screen (vt100).
/// How: the wide lines on screen, a wider then a narrower view; the same lines in the
/// scrollback, a narrower view, a taller one (rows pulled back), a wider one.
#[test]
fn grow_only_keeps_wide_lines() {
    use TerminalDimensionMode::GrowOnly;
    let mut tm = wide_lines(GrowOnly, false);
    let b_row = tm.get_max_scrollback() + 1;
    assert!(tm.vt100_screen().row_wrapped(1));
    view(&mut tm, GrowOnly, 160, 10);
    assert!(!tm.vt100_screen().row_wrapped(1));
    view(&mut tm, GrowOnly, 60, 10);
    assert_eq!(tm.get_vt100_size(), (10, 160));
    assert_eq!(line_widths(&mut tm, 'A'), (100, 100));
    assert_eq!(row_text(&mut tm, b_row).len(), 120);
    // 120 columns of content in a 160-column grid
    assert_eq!(tm.scroller.max_pan_x, 60);

    let mut tm = wide_lines(GrowOnly, true);
    for (cols, rows) in [(60, 10), (60, 40), (160, 40)] {
        view(&mut tm, GrowOnly, cols, rows);
        assert_eq!(line_widths(&mut tm, 'A'), (100, 100), "{cols}x{rows}");
    }
}

/// MAX-282: `auto` keeps the rows on screen whole, and shrinks past the rows in the
/// scrollback: they are read whole and the pan reaches them while they are shown; a taller
/// view pulling them back on screen widens the grid for them first, and it shrinks again once
/// they are back in the scrollback.
/// How: the wide lines on screen then in the scrollback, a narrower view, scrolled to the top
/// and back, a taller view, a wider one, 40 more lines and a narrower view.
#[test]
fn auto_keeps_wide_scrollback_lines() {
    use TerminalDimensionMode::Auto;
    let mut tm = wide_lines(Auto, false);
    view(&mut tm, Auto, 60, 10);
    assert_eq!(tm.get_vt100_size(), (10, 120));
    assert_eq!(line_widths(&mut tm, 'A'), (100, 100));

    let mut tm = wide_lines(Auto, true);
    view(&mut tm, Auto, 60, 10);
    assert_eq!(tm.get_vt100_size(), (10, 60));
    assert_eq!(line_widths(&mut tm, 'A'), (100, 100));
    assert_eq!(tm.scroller.max_pan_x, 0);
    // B's first row is 120 columns wide
    tm.scroll_to_top();
    view(&mut tm, Auto, 60, 10);
    assert_eq!(tm.scroller.max_pan_x, 60);
    tm.scroll_to_bottom();
    view(&mut tm, Auto, 60, 10);
    assert_eq!(tm.scroller.max_pan_x, 0);
    view(&mut tm, Auto, 60, 40);
    assert_eq!(tm.get_vt100_size(), (40, 120));
    assert_eq!(line_widths(&mut tm, 'A'), (100, 100));
    view(&mut tm, Auto, 160, 40);
    assert_eq!(line_widths(&mut tm, 'A'), (100, 100));

    for i in 0..40 {
        tm.process_rx(TextEncoding::Utf8, format!("more {i}\r\n").as_bytes());
    }
    view(&mut tm, Auto, 60, 40);
    assert_eq!(tm.get_vt100_size(), (40, 60));
    assert_eq!(line_widths(&mut tm, 'A'), (100, 100));
}

/// MAX-282: `auto` is never smaller than the configured size, its columns counting the
/// history's frame (a 79-column view beside a scrollbar is 80 columns of window: no pan by
/// one), and holds its size while a full-screen program uses the alternate screen: vt100
/// resizes the main screen along, which can't be measured then. Back on the main screen it
/// follows the view again, nothing cut.
/// How: a 24x80 configured size and a 60x10 view; 79 and 60 columns with a one-column frame;
/// then the wide lines on screen, a full-screen program, a 60-column view then a taller one
/// during it, and the program leaving.
#[test]
fn auto_minimum_and_alternate_screen() {
    use TerminalDimensionMode::Auto;
    let size = |tm: &mut TerminalMode, cols, rows| {
        tm.update_viewport(ViewportSize::new(cols, rows), 0, Auto, 24, 80);
    };
    let mut tm = terminal(10);
    size(&mut tm, 60, 10);
    assert_eq!(tm.get_vt100_size(), (24, 80));
    for (cols, grid_cols) in [(79, 79), (60, 79)] {
        let viewport = ViewportSize {
            frame_cols: 1,
            ..ViewportSize::new(cols, 30)
        };
        tm.update_viewport(viewport, 0, Auto, 24, 80);
        assert_eq!(tm.get_vt100_size(), (30, grid_cols), "{cols}");
    }

    let mut tm = wide_lines(Auto, false);
    tm.process_rx(TextEncoding::Utf8, b"\x1b[?1049hmenu");
    size(&mut tm, 60, 10);
    assert_eq!(tm.get_vt100_size(), (10, 120));
    size(&mut tm, 60, 40);
    assert_eq!(tm.get_vt100_size(), (10, 120));
    tm.process_rx(TextEncoding::Utf8, b"\x1b[?1049l");
    size(&mut tm, 60, 40);
    assert_eq!(tm.get_vt100_size(), (40, 120));
    assert_eq!(line_widths(&mut tm, 'A'), (100, 100));
}

/// MAX-282: the byte trace lays each run out as wide as the screen was when it came, so `Y`
/// finds the bytes of a line after the screen's width changed: the second row of a wrapped
/// line once the screen got wider, a history line wider than the screen once it got narrower.
/// How: a 130-char line wrapping at 100 columns, the screen 200 wide, its second row selected;
/// a 178-char line at 220 columns, 20 lines after it, `auto` at 98 columns, the line selected
#[test]
fn trace_follows_the_width_runs_were_written_at() {
    use TerminalDimensionMode::{Auto, GrowOnly};
    let settings = crate::configs::SettingsConfig::default();
    let traced = |tm: &mut Term, line: usize| {
        tm.handle_copy_action(CopyModeAction::Enter, &settings);
        tm.copy_state.enter_at(line, 0);
        tm.handle_copy_action(CopyModeAction::SelectLine, &settings);
        let bytes = tm.selection_bytes(TextEncoding::Utf8);
        tm.handle_copy_action(CopyModeAction::Exit, &settings);
        bytes
            .iter()
            .map(|range| range.end - range.start)
            .sum::<u64>()
    };
    let device = |tm: &mut Term, text: &str| {
        tm.process_device_rx(TextEncoding::Utf8, text.as_bytes(), false, false, true);
    };

    let mut tm = terminal(10);
    tm.set_vt100_size(10, 100);
    device(&mut tm, &format!("Z {}\r\n", "q".repeat(128)));
    view(&mut tm, GrowOnly, 200, 10);
    let second_row = tm.get_max_scrollback() + 1;
    assert_eq!(traced(&mut tm, second_row), 30);

    let mut tm = terminal(10);
    tm.set_vt100_size(10, 220);
    device(&mut tm, &format!("Y {} END\r\n", "w".repeat(172)));
    for i in 0..20 {
        device(&mut tm, &format!("after {i}\r\n"));
    }
    view(&mut tm, Auto, 98, 10);
    assert_eq!(tm.get_vt100_size().1, 98);
    let line = (tm.all_text_lines().iter())
        .position(|line| line.starts_with("Y "))
        .unwrap();
    assert_eq!(traced(&mut tm, line), 178);
}

/// MAX-282: `match_view` is `auto` without the rows pulled back from the scrollback: a taller
/// view cuts the scrollback lines wider than the grid for good (lossy, as the fixed modes).
/// How: the wide lines in the scrollback, a narrower view, a taller one, a wider one.
#[test]
fn match_view_cuts_wide_scrollback_lines() {
    use TerminalDimensionMode::MatchView;
    let mut tm = wide_lines(MatchView, true);
    view(&mut tm, MatchView, 60, 10);
    assert_eq!(line_widths(&mut tm, 'A'), (100, 100));
    view(&mut tm, MatchView, 60, 40);
    assert_eq!(tm.get_vt100_size(), (40, 60));
    assert_eq!(line_widths(&mut tm, 'A'), (60, 60));
    view(&mut tm, MatchView, 160, 40);
    assert_eq!(line_widths(&mut tm, 'A'), (60, 60));
}

/// MAX-282: `grow_only` widens for the rows a taller view pulls back too, when they were kept
/// from a grid `auto` had wider.
/// How: the wide lines in the scrollback, `auto` at 60 columns, then `grow_only` taller.
#[test]
fn grow_only_widens_for_rows_pulled_back() {
    use TerminalDimensionMode::{Auto, GrowOnly};
    let mut tm = wide_lines(Auto, true);
    view(&mut tm, Auto, 60, 10);
    assert_eq!(tm.get_vt100_size(), (10, 60));
    view(&mut tm, GrowOnly, 60, 40);
    assert_eq!(tm.get_vt100_size(), (40, 120));
    assert_eq!(line_widths(&mut tm, 'A'), (100, 100));
}

/// MAX-282: `fixed_cols` and `fixed` cut the lines on screen at the configured width, and
/// the scrollback lines they pull back on screen (simple modes, accepted); a line left in
/// the scrollback stays whole.
/// How: the wide lines on screen, then in the scrollback, each mode; a taller view.
#[test]
fn fixed_modes_cut_at_the_configured_width() {
    use TerminalDimensionMode::{Fixed, FixedCols};
    for mode in [FixedCols, Fixed] {
        let mut tm = wide_lines(mode, false);
        assert_eq!(tm.get_vt100_size().1, 80, "{mode:?}");
        assert_eq!(line_widths(&mut tm, 'A'), (80, 80), "{mode:?}");
    }

    let mut tm = wide_lines(FixedCols, true);
    assert_eq!(line_widths(&mut tm, 'A'), (100, 100));
    view(&mut tm, FixedCols, 60, 40);
    assert_eq!(line_widths(&mut tm, 'A'), (80, 80));

    // `fixed` takes its 24 rows at once: the line is pulled back and cut
    let mut tm = wide_lines(Fixed, true);
    assert_eq!(tm.get_vt100_size(), (24, 80));
    assert_eq!(line_widths(&mut tm, 'A'), (80, 80));
}

/// MAX-282: the pan reaches the widest content of the rows shown and the remote's cursor when
/// its row is shown, not the grid's blank columns: none for a grid grown for a moment, none
/// for a hidden cursor, the cursor's last column after a full row (a wrap pending).
/// How: a 40-column line in a grid grown to 160 columns, an 80-column view; the cursor moved
/// to column 151 on a blank row, then hidden; a full 160-column row.
#[test]
fn pan_reaches_the_content_and_the_cursor() {
    use TerminalDimensionMode::GrowOnly;
    let mut tm = terminal(10);
    view(&mut tm, GrowOnly, 160, 10);
    tm.process_rx(
        TextEncoding::Utf8,
        format!("{}\r\n", "x".repeat(40)).as_bytes(),
    );
    view(&mut tm, GrowOnly, 80, 10);
    assert_eq!(tm.get_vt100_size().1, 160);
    assert_eq!(tm.scroller.max_pan_x, 0);
    assert_eq!(tm.can_pan_right(), None);

    tm.process_rx(TextEncoding::Utf8, b"\x1b[5;151H");
    view(&mut tm, GrowOnly, 80, 10);
    assert_eq!(tm.scroller.max_pan_x, 71);
    tm.process_rx(TextEncoding::Utf8, b"\x1b[?25l");
    view(&mut tm, GrowOnly, 80, 10);
    assert_eq!(tm.scroller.max_pan_x, 0);

    tm.process_rx(
        TextEncoding::Utf8,
        format!("\x1b[?25h\x1b[6;1H{}", "y".repeat(160)).as_bytes(),
    );
    view(&mut tm, GrowOnly, 80, 10);
    assert_eq!(tm.scroller.max_pan_x, 80);
}

/// MAX-282: the pan's reach is the end of the widest row shown whatever it holds: rows ending
/// far from the grid's edge, a wider one after a narrower one, a wide char last, a full row.
/// How: a 200-column grid in a 60-column view, a 100-column row then a 150-column one ending in
/// a wide char; then a full 200-column row.
#[test]
fn pan_reach_finds_the_widest_row() {
    use TerminalDimensionMode::Fixed;
    let mut tm = Term::new(100, 10, 200);
    let rows = format!("{}\r\n{}界\r\n", "x".repeat(100), "y".repeat(148));
    tm.process_rx(TextEncoding::Utf8, rows.as_bytes());
    tm.update_viewport(ViewportSize::new(60, 10), 0, Fixed, 10, 200);
    assert_eq!(tm.scroller.max_pan_x, 90);

    tm.process_rx(TextEncoding::Utf8, "z".repeat(200).as_bytes());
    tm.update_viewport(ViewportSize::new(60, 10), 0, Fixed, 10, 200);
    assert_eq!(tm.scroller.max_pan_x, 140);
}

/// MAX-282: a scrollback row wider than the grid reads whole, for search and copy, and a
/// search match past the grid's width pans the view to it.
/// How: `auto` shrunk to 60 columns with the 100-column line in the scrollback: its
/// text, then centered on its column 95.
#[test]
fn wide_scrollback_rows_read_whole() {
    use TerminalDimensionMode::Auto;
    let mut tm = wide_lines(Auto, true);
    view(&mut tm, Auto, 60, 10);
    assert_eq!(tm.get_vt100_size().1, 60);
    let line = (tm.all_text_lines().iter())
        .position(|line| line.starts_with('A'))
        .unwrap();
    assert_eq!(row_text(&mut tm, line).len(), 100);

    tm.center_on_target_match(line, 95, 60, 10);
    view(&mut tm, Auto, 60, 10);
    // 120 columns shown (B's first row): the pan stops at 60
    assert_eq!(tm.pan_offset_x(), 60);
}

/// MAX-272: a restore skips the erases of the scrollback (`ESC[3J`, `ESC[?3J`), whole or cut
/// between two feeds, and keeps everything else; live bytes still erase it.
/// How: `keep_scrollback` on a clear, a DECSED, a cut one, a lone ESC at the end; then a restore
/// whose `clear` comes in two chunks cut inside it, then the same bytes live.
#[test]
fn restore_keeps_the_scrollback() {
    let mut held = Vec::new();
    let kept = keep_scrollback(&mut held, b"a\x1b[H\x1b[2J\x1b[3Jb\x1b[?3Jc\x1b[1md");
    assert_eq!(kept.as_ref(), b"a\x1b[H\x1b[2Jbc\x1b[1md");
    assert_eq!(keep_scrollback(&mut held, b"plain").as_ref(), b"plain");
    assert_eq!(keep_scrollback(&mut held, b"x\x1b[3").as_ref(), b"x");
    assert_eq!(held, b"\x1b[3");
    assert_eq!(keep_scrollback(&mut held, b"Jy").as_ref(), b"y");
    assert_eq!(keep_scrollback(&mut held, b"z\x1b").as_ref(), b"z");
    assert_eq!(keep_scrollback(&mut held, b"[0m").as_ref(), b"\x1b[0m");
    assert!(held.is_empty());

    let old: String = (0..30).map(|i| format!("old {i}\r\n")).collect();
    let first = format!("{old}\x1b[H\x1b[2J\x1b[");
    let chunks = [
        TimedChunk {
            bytes: first.as_bytes(),
            time: None,
        },
        TimedChunk {
            bytes: b"3Jnew\r\n",
            time: None,
        },
    ];
    let mut tm = Term::new(100, 10, 80);
    tm.restore(TextEncoding::Utf8, &chunks, "-- restored --", false);
    let lines = tm.all_text_lines();
    assert!(lines.iter().any(|l| l == "old 0"), "{lines:?}");
    assert!(lines.iter().any(|l| l == "new"), "{lines:?}");

    let mut tm = Term::new(100, 10, 80);
    tm.process_rx(
        TextEncoding::Utf8,
        format!("{old}\x1b[H\x1b[2J\x1b[3Jnew\r\n").as_bytes(),
    );
    let lines = tm.all_text_lines();
    assert!(!lines.iter().any(|l| l == "old 0"), "{lines:?}");
}

/// MAX-148: a restore replays the raw bytes, then leaves a session that ended inside a
/// full-screen program usable: main screen, normal cursor keys, no mouse reports, no
/// bracketed paste, cursor shown. The separator follows on its own line, the restored rows
/// have no time, and a live line after them gets one.
#[test]
fn restore_resets_the_modes_left_set() {
    let mut tm = Term::new(100, 24, 80);
    let raw = b"before\r\nkept\r\n\x1b[?1049h\x1b[?1h\x1b[?1000h\x1b[?2004h\x1b[?25l\x1b[5;10rvim";
    tm.restore(TextEncoding::Utf8, &untimed(raw), "-- restored --", true);
    let screen = tm.vt100_screen();
    assert!(!screen.alternate_screen());
    assert!(!screen.application_cursor());
    assert_eq!(screen.mouse_protocol_mode(), vt100::MouseProtocolMode::None);
    assert!(!screen.bracketed_paste());
    assert!(!screen.hide_cursor());
    // like a `clear`: the separator on the top row, the restored rows in the scrollback
    let contents = screen.contents();
    assert!(contents.starts_with("-- restored --"), "{contents:?}");
    let lines = tm.all_text_lines();
    let separator = lines.iter().position(|l| l == "-- restored --").unwrap();
    assert_eq!(
        lines[separator - 2..separator],
        ["before", "kept"],
        "{lines:?}"
    );
    assert!(tm.row_timestamps.iter().all(Option::is_none));

    tm.process_rx(TextEncoding::Utf8, b"live\r\n");
    assert!(
        tm.vt100_screen()
            .contents()
            .contains("-- restored --\nlive")
    );
    // the live row and the one the cursor went on to, the restored ones stay without
    let stamped = tm.row_timestamps.iter().filter(|t| t.is_some()).count();
    assert_eq!(stamped, 2);

    // a session that ended mid-line: the separator goes on the next one
    let mut tm = Term::new(100, 24, 80);
    tm.restore(TextEncoding::Utf8, &untimed(b"abc"), "-- restored --", true);
    let lines = tm.all_text_lines();
    let separator = lines.iter().position(|l| l == "-- restored --").unwrap();
    assert_eq!(lines[separator - 1], "abc", "{lines:?}");

    // text left under the cursor (a full-screen program's) goes up too: none stays under
    // the separator
    let mut tm = Term::new(100, 24, 80);
    tm.restore(
        TextEncoding::Utf8,
        &untimed(b"top\x1b[10;1Hstatus\x1b[2;1H"),
        "-- restored --",
        true,
    );
    let screen = tm.vt100_screen();
    assert_eq!(screen.contents().trim_end(), "-- restored --");
    assert_eq!(screen.cursor_position(), (1, 0));
    let lines = tm.all_text_lines();
    assert!(lines.iter().any(|l| l == "status"), "{lines:?}");
}

/// MAX-176: `clear` puts the cursor's row (a prompt) on the top row, the rows above it in
/// the scrollback, the cursor's column kept; on the alternate screen it does nothing.
/// How: 3 lines and a `$ ` prompt in a 24-row grid, cleared; then a full-screen program's.
#[test]
fn clear_puts_the_cursor_row_on_top() {
    let mut tm = Term::new(100, 24, 80);
    tm.process_rx(TextEncoding::Utf8, b"one\r\ntwo\r\nthree\r\n$ ");
    tm.clear_view();
    let screen = tm.vt100_screen();
    assert_eq!(screen.contents().trim_end(), "$");
    assert_eq!(screen.cursor_position(), (0, 2));
    let lines = tm.all_text_lines();
    let prompt = lines.iter().position(|l| l.trim_end() == "$").unwrap();
    assert_eq!(lines[..prompt], ["one", "two", "three"], "{lines:?}");

    let mut tm = Term::new(100, 24, 80);
    tm.process_rx(TextEncoding::Utf8, b"\x1b[?1049h\x1b[5;1Hmenu");
    tm.clear_view();
    let screen = tm.vt100_screen();
    assert_eq!(screen.cursor_position(), (4, 4));
    assert!(screen.contents().starts_with("\n\n\n\nmenu"));
}

/// MAX-176: the restore separator stays on the top row when the first frame grows the grid
/// (vt100 pulls rows back from the scrollback then), also with lines received before the
/// grid got its size (an app started in line mode); the restored lines stay a scroll up.
/// How: 30 lines restored in a 24-row grid, grown to 50 rows by `grow_only`; then the same
/// with a live line received before.
#[test]
fn restore_separator_stays_on_top_when_the_grid_grows() {
    let raw: String = (0..30).map(|i| format!("line {i:02}\r\n")).collect();
    for live in [None, Some("live")] {
        let mut tm = Term::new(100, 24, 80);
        tm.restore(
            TextEncoding::Utf8,
            &untimed(raw.as_bytes()),
            "-- restored --",
            true,
        );
        if let Some(live) = live {
            tm.process_rx(TextEncoding::Utf8, format!("{live}\r\n").as_bytes());
        }
        let viewport = ViewportSize::new(80, 50);
        tm.update_viewport(viewport, 0, TerminalDimensionMode::GrowOnly, 24, 80);
        assert_eq!(tm.get_vt100_size().0, 50);
        let screen = tm.vt100_screen();
        let rows: Vec<String> = screen.rows(0, 80).take(3).collect();
        let expected = ["-- restored --", live.unwrap_or(""), ""];
        assert_eq!(rows, expected, "{live:?}");
        let cursor_row = if live.is_some() { 2 } else { 1 };
        assert_eq!(screen.cursor_position(), (cursor_row, 0), "{live:?}");
        let lines = tm.all_text_lines();
        let separator = lines.iter().position(|l| l == "-- restored --").unwrap();
        assert_eq!(lines[separator - 1], "line 29", "{lines:?}");
        // the line feeds give the cursor's row no time (the live line's gave it one)
        assert_eq!(tm.cursor_row_time().is_some(), live.is_some());
    }
}

/// MAX-151: Alt-R tells the remote the emulator's size, where its lines wrap, the size the
/// query answers give too, not the window's.
/// How: `fixed` 24x80 in a 50x200 window, then `grow_only` after the window shrank.
#[test]
fn auto_resize_remote_sends_the_emulator_size() {
    let stty = |tm: &mut TerminalMode| match tm.update_action_terminal(
        TerminalAction::AutoResizeRemoteToEmulator,
        BackspaceByte::Del,
    ) {
        UpdateEffect::Transmit(bytes) => String::from_utf8(bytes).unwrap(),
        _ => panic!("nothing sent"),
    };
    let mut tm = terminal(24);
    view(&mut tm, TerminalDimensionMode::Fixed, 200, 50);
    assert_eq!(
        stty(&mut tm),
        "stty rows 24 cols 80; export LINES=24 COLUMNS=80\n"
    );

    view(&mut tm, TerminalDimensionMode::GrowOnly, 120, 40);
    view(&mut tm, TerminalDimensionMode::GrowOnly, 60, 20);
    assert_eq!(tm.get_vt100_size(), (40, 120));
    assert_eq!(
        stty(&mut tm),
        "stty rows 40 cols 120; export LINES=40 COLUMNS=120\n"
    );
}

/// MAX-181: add CR makes a lone LF CR LF, add LF a CR CR LF; the device's own CR LF stays
/// one line break with either, also split across two chunks; both off leaves the bytes.
/// How: each input with each setting, then CR LF split between two calls.
#[test]
fn add_newlines_cases() {
    let run = |bytes: &[u8], add_cr, add_lf| {
        let mut after_cr = false;
        add_newlines(bytes, add_cr, add_lf, &mut after_cr).into_owned()
    };
    let input = b"a\nb\rc\r\nd";
    assert_eq!(run(input, false, false), input);
    assert_eq!(run(input, true, false), b"a\r\nb\rc\r\nd");
    assert_eq!(run(input, false, true), b"a\nb\r\nc\r\nd");
    assert_eq!(run(input, true, true), b"a\r\nb\r\nc\r\nd");

    for (add_cr, add_lf) in [(true, false), (false, true), (true, true)] {
        let mut after_cr = false;
        let first = add_newlines(b"x\r", add_cr, add_lf, &mut after_cr).into_owned();
        let second = add_newlines(b"\ny", add_cr, add_lf, &mut after_cr).into_owned();
        assert_eq!([first, second].concat(), b"x\r\ny", "{add_cr} {add_lf}");
    }
    // off, the last CR is still known when it's turned on before the LF comes
    let mut after_cr = false;
    let _ = add_newlines(b"x\r", false, false, &mut after_cr);
    let lf = add_newlines(b"\n", true, false, &mut after_cr);
    assert_eq!(lf.as_ref(), b"\n");
}

/// MAX-215: a new search starts on the oldest match; Confirm closes the bar, keeps the
/// matches and enters copy mode on the current match, without a selection; Next and
/// Previous do nothing once the bar is closed.
/// How: "hit" on the first and last of 5 rows, Next, Confirm, then Next and Previous.
#[test]
fn search_confirm_enters_copy_mode_on_the_match() {
    let raw_view = RawSideView::default();
    let mut tm = terminal(3);
    feed_lines(&mut tm, &["hit one", "b", "c", "d", "the hit"]);
    tm.searching()
        .handle_search_action(SearchModeAction::Query("hit".to_string()), raw_view);
    let first = tm.search_state.matches[0];
    let last = tm.search_state.matches[1];
    assert!(first.line_idx < last.line_idx);
    assert_eq!(
        tm.search_state.current_match_position(),
        Some((first.line_idx, 0))
    );

    tm.searching()
        .handle_search_action(SearchModeAction::Next, raw_view);
    tm.searching()
        .handle_search_action(SearchModeAction::Confirm, raw_view);
    assert!(!tm.search_state.active);
    assert_eq!(tm.search_state.matches.len(), 2);
    assert!(tm.copy_state.active);
    assert_eq!(tm.copy_state.selection_anchor, None);
    let cursor = &tm.copy_state.cursor;
    assert_eq!((cursor.line_idx, cursor.char_idx), (last.line_idx, 4));

    tm.searching()
        .handle_search_action(SearchModeAction::Next, raw_view);
    tm.searching()
        .handle_search_action(SearchModeAction::Previous, raw_view);
    assert_eq!(tm.search_state.current_match, 1);
    let cursor = &tm.copy_state.cursor;
    assert_eq!((cursor.line_idx, cursor.char_idx), (last.line_idx, 4));
}

/// The contents of the first `n` cells of screen row 0 (an empty string for an empty cell)
fn first_cells(tm: &TerminalMode, n: u16) -> Vec<String> {
    let screen = tm.vt100_screen();
    (0..n)
        .map(|col| {
            screen
                .cell(0, col)
                .map(|c| c.contents().to_string())
                .unwrap_or_default()
        })
        .collect()
}

/// MAX-249 step 0: valid UTF-8 cut between two reads is one char, a wide char takes two
/// cells; the invalid bytes fix must not change it.
/// How: "a" C3 | A9 "b", then a rocket fed byte by byte and "b".
#[test]
fn valid_utf8_split_across_reads() {
    let mut tm = terminal(3);
    tm.process_rx(TextEncoding::Utf8, b"a\xC3");
    tm.process_rx(TextEncoding::Utf8, b"\xA9b");
    assert_eq!(first_cells(&tm, 3), ["a", "é", "b"]);

    let mut tm = terminal(3);
    for byte in "🚀b".as_bytes() {
        tm.process_rx(TextEncoding::Utf8, &[*byte]);
    }
    assert_eq!(first_cells(&tm, 3), ["🚀", "", "b"]);
    assert!(tm.vt100_screen().cell(0, 0).unwrap().is_wide());
}

/// MAX-249 step 0: escape sequences right after text, and cut between two reads, still
/// apply.
/// How: "a" ESC[31m "b" ESC[0m "c", then ESC[3 | 1m "x": b and x red, a and c not.
#[test]
fn escape_sequences_next_to_text_and_split() {
    let red = vt100::Color::Idx(1);
    let mut tm = terminal(3);
    tm.process_rx(TextEncoding::Utf8, b"a\x1b[31mb\x1b[0mc\x1b[3");
    tm.process_rx(TextEncoding::Utf8, b"1mx");
    assert_eq!(first_cells(&tm, 4), ["a", "b", "c", "x"]);
    let fg = |col| tm.vt100_screen().cell(0, col).unwrap().fgcolor();
    assert_eq!(fg(0), vt100::Color::Default);
    assert_eq!(fg(1), red);
    assert_eq!(fg(2), vt100::Color::Default);
    assert_eq!(fg(3), red);
}

/// MAX-249 step 0: the single byte encodings decode every byte, none is invalid.
/// How: E9 FF in Latin1, 82 in CP437.
#[test]
fn single_byte_encodings_decode_every_byte() {
    let mut tm = terminal(3);
    tm.process_rx(TextEncoding::Latin1, b"\xE9\xFF");
    assert_eq!(first_cells(&tm, 2), ["é", "ÿ"]);

    let mut tm = terminal(3);
    tm.process_rx(TextEncoding::Cp437, b"\x82");
    assert_eq!(first_cells(&tm, 1), ["é"]);
}

/// MAX-249 step 0: the control bytes the emulator ignores stay hidden (marking them is
/// MAX-253, not the invalid bytes fix).
/// How: "a" NUL 01 DEL "b".
#[test]
fn ignored_control_bytes_stay_hidden() {
    let mut tm = terminal(3);
    tm.process_rx(TextEncoding::Utf8, b"a\x00\x01\x7Fb");
    assert_eq!(first_cells(&tm, 3), ["a", "b", ""]);
}

/// MAX-249: invalid UTF-8 shows as one `�` per broken char, like line mode; the text copy
/// and search read keeps a char per column, so a match after it is in the right column.
/// How: "a" F1 80 "b" 80 80 "c": a�b��c, "c" found at column 5; a screenshot has it too.
#[test]
fn invalid_utf8_shows_like_line_mode() {
    let raw_view = RawSideView::default();
    let input = b"a\xF1\x80b\x80\x80c";
    let mut tm = terminal(3);
    tm.process_rx(TextEncoding::Utf8, input);
    assert_eq!(row_text(&mut tm, 0), String::from_utf8_lossy(input));
    assert_eq!(row_text(&mut tm, 0), "a\u{FFFD}b\u{FFFD}\u{FFFD}c");

    tm.searching()
        .handle_search_action(SearchModeAction::Query("c".to_string()), raw_view);
    assert_eq!(tm.search_state.matches[0].col_idx, 5);
    assert!(
        tm.screenshot()
            .text
            .starts_with("a\u{FFFD}b\u{FFFD}\u{FFFD}c")
    );
}

/// MAX-249: received as ASCII, each byte from 80 up is a `�`, as line mode shows it.
/// How: "a" E9 "b" in ASCII.
#[test]
fn ascii_high_bytes_show_as_replacement() {
    let mut tm = terminal(3);
    tm.process_rx(TextEncoding::Ascii, b"a\xE9b");
    assert_eq!(row_text(&mut tm, 0), "a\u{FFFD}b");
}

/// MAX-249: a broken char cut at the end of a read shows once the next read says it's broken,
/// a valid one cut the same way is whole.
/// How: "a" F1 then "b": a�b.
#[test]
fn broken_char_cut_between_reads() {
    let mut tm = terminal(3);
    tm.process_rx(TextEncoding::Utf8, b"a\xF1");
    assert_eq!(row_text(&mut tm, 0), "a");
    tm.process_rx(TextEncoding::Utf8, b"b");
    assert_eq!(row_text(&mut tm, 0), "a\u{FFFD}b");
}

/// MAX-249 step 3: the marks popup shows a row's invalid bytes as `�`.
/// How: "a" F1 "b" marked a.
#[test]
fn marks_popup_shows_invalid_bytes() {
    let mut tm = terminal(3);
    tm.process_rx(TextEncoding::Utf8, b"a\xF1b");
    tm.marks.set('a', 0);
    assert_eq!(tm.mark_rows()[0].text.trim_end(), "a\u{FFFD}b");
}

/// Every byte received still kept (MAX-252)
fn stream_bytes(tm: &Term) -> Vec<u8> {
    tm.rx.bytes(tm.rx.start()..tm.rx.end())
}

/// MAX-252 step 1: the stream keeps the device's bytes as received, before add CR, the
/// invalid bytes included.
/// How: "a\nb" F1 with add CR on, then "c".
#[test]
fn stream_keeps_the_device_bytes_as_received() {
    let mut tm = terminal(3);
    tm.process_device_rx(TextEncoding::Utf8, b"a\nb\xF1", true, false, true);
    tm.process_device_rx(TextEncoding::Utf8, b"c", true, false, true);
    assert_eq!(stream_bytes(&tm), b"a\nb\xF1c");
}

/// MAX-252 step 1: a restored session's chunks go in the stream, maxicom's own restore reset
/// doesn't; Clear history empties it.
/// How: restore "one\r\n" and "two" (no time), then clear the history.
#[test]
fn stream_holds_restored_bytes_not_the_reset() {
    let mut tm = terminal(3);
    let chunks = [
        TimedChunk {
            bytes: b"one\r\n",
            time: None,
        },
        TimedChunk {
            bytes: b"two",
            time: None,
        },
    ];
    tm.restore(TextEncoding::Utf8, &chunks, "--", true);
    assert_eq!(stream_bytes(&tm), b"one\r\ntwo");

    tm.clear_history();
    assert!(stream_bytes(&tm).is_empty());
}

// ---- MAX-256: which bytes wrote which cells ----

/// The device's bytes, read as they come in `reads`
fn device(tm: &mut Term, reads: &[&[u8]]) {
    for read in reads {
        tm.process_device_rx(TextEncoding::Utf8, read, false, false, true);
    }
}

/// The byte range `start..end`
fn span(start: u64, end: u64) -> std::ops::Range<u64> {
    start..end
}

/// The bytes of the writes at a world position, newest first
fn bytes_at(tm: &mut Term, line: usize, col: usize) -> Option<Vec<std::ops::Range<u64>>> {
    let writes = tm.writes_at(line, col, TextEncoding::Utf8, 32)?;
    Some(writes.into_iter().map(|write| write.bytes).collect())
}

/// MAX-256: a printable byte leads to the cell it drew, which still shows it; a control byte
/// or a sequence draws nothing. Colors between runs don't move the cells.
/// How: "ab" CR LF ESC[31m "red" ESC[0m " x": 'b' (1), 'r' (9), 'x' (17), the CR, the
/// sequence
#[test]
fn a_byte_leads_to_its_cell() {
    let mut tm = terminal(24);
    device(&mut tm, &[b"ab\r\n\x1b[31mred\x1b[0m x"]);
    let at = |tm: &mut Term, offset| tm.written_at(offset, TextEncoding::Utf8);
    assert_eq!(at(&mut tm, 1), Some(((0, 1), true)));
    assert_eq!(at(&mut tm, 9), Some(((1, 0), true)));
    assert_eq!(at(&mut tm, 17), Some(((1, 4), true)));
    assert_eq!(at(&mut tm, 2), None);
    assert_eq!(at(&mut tm, 4), None);
    assert_eq!(bytes_at(&mut tm, 1, 4), Some(vec![span(17, 18)]));
}

/// MAX-256: a cell written again and again (a progress bar) leads to the write it shows now,
/// then the earlier ones; an earlier byte leads to its cell, which no longer shows it.
/// How: CR "10%", CR "20%", CR "30%": the cell of the tens
#[test]
fn a_redrawn_cell_keeps_its_history() {
    let mut tm = terminal(24);
    device(&mut tm, &[b"\r10%", b"\r20%", b"\r30%"]);
    assert_eq!(bytes_at(&mut tm, 0, 0), Some(vec![9..10, 5..6, 1..2]));
    assert_eq!(tm.written_at(1, TextEncoding::Utf8), Some(((0, 0), false)));
    assert_eq!(tm.written_at(9, TextEncoding::Utf8), Some(((0, 0), true)));
}

/// MAX-256: a cell that no longer shows its newest write leads to no bytes, never wrong ones: an
/// erase leaves it blank, a scroll region moves other text onto it. (A moved char equal to the
/// one written there passes: the check reads the char, not where it came from.)
/// How: "abc" erased by ESC[2K; then "one" "two" "six" on rows 2 to 4, a scroll region on
/// them scrolled once: "two" is on the row "one" was written on
#[test]
fn a_changed_cell_has_no_link() {
    let mut tm = terminal(24);
    device(&mut tm, &[b"abc\x1b[2K"]);
    assert_eq!(bytes_at(&mut tm, 0, 0), None);
    assert_eq!(tm.written_at(0, TextEncoding::Utf8), Some(((0, 0), false)));

    let mut tm = terminal(24);
    device(
        &mut tm,
        &[b"\x1b[2;4r\x1b[2;1Hone\x1b[3;1Htwo\x1b[4;1Hsix\n"],
    );
    assert_eq!(bytes_at(&mut tm, 1, 0), None);
    assert_eq!(bytes_at(&mut tm, 2, 0), None);
}

/// MAX-256: a run wraps at the row's end, also when it starts there with the cursor waiting
/// past the last cell; wide chars take two cells, a char cut between two reads is one.
/// How: 80 columns: 85 'x'; 80 'y', a color, "z"; "中a"; 'é' cut between two reads
#[test]
fn cells_follow_wraps_wide_and_cut_chars() {
    let mut tm = terminal(24);
    device(&mut tm, &[&[b'x'; 85]]);
    assert_eq!(tm.written_at(82, TextEncoding::Utf8), Some(((1, 2), true)));

    let mut tm = terminal(24);
    let mut bytes = vec![b'y'; 80];
    bytes.extend_from_slice(b"\x1b[1mz");
    device(&mut tm, &[&bytes]);
    assert_eq!(tm.written_at(84, TextEncoding::Utf8), Some(((1, 0), true)));

    let mut tm = terminal(24);
    device(&mut tm, &["中a".as_bytes()]);
    assert_eq!(tm.written_at(3, TextEncoding::Utf8), Some(((0, 2), true)));
    assert_eq!(bytes_at(&mut tm, 0, 1), Some(vec![span(0, 3)]));

    let mut tm = terminal(24);
    device(&mut tm, &[b"a\xC3", b"\xA9b"]);
    assert_eq!(bytes_at(&mut tm, 0, 1), Some(vec![span(1, 3)]));
    assert_eq!(tm.written_at(3, TextEncoding::Utf8), Some(((0, 2), true)));
}

/// MAX-256: after a run and only colors, the next run starts where the run before ended (vt100
/// isn't asked): past the row's end it wraps. On the alternate screen's last row a wrap scrolls
/// the screen (it has no history, its rows move): the char past it leads nowhere, and vt100 is
/// asked again for the next run.
/// How: 78 'a', a color, "bcd" ('d' wraps); the alternate screen, its last row: 79 'e', a
/// color, "fg" ('g' scrolls the screen up), a color, "h"
#[test]
fn runs_after_colors_start_where_the_last_ended() {
    let mut tm = terminal(24);
    let mut bytes = vec![b'a'; 78];
    bytes.extend_from_slice(b"\x1b[1mbcd");
    device(&mut tm, &[&bytes]);
    // ESC[1m is bytes 78..82: 'b' 82, 'c' 83, 'd' 84
    assert_eq!(tm.written_at(82, TextEncoding::Utf8), Some(((0, 78), true)));
    assert_eq!(tm.written_at(83, TextEncoding::Utf8), Some(((0, 79), true)));
    assert_eq!(tm.written_at(84, TextEncoding::Utf8), Some(((1, 0), true)));

    let mut tm = terminal(24);
    let mut bytes = b"\x1b[?1049h\x1b[24;1H".to_vec();
    let start = bytes.len() as u64;
    bytes.extend_from_slice(&[b'e'; 79]);
    bytes.extend_from_slice(b"\x1b[31mfg\x1b[0mh");
    device(&mut tm, &[&bytes]);
    tm.refresh_max_scrollback();
    let last = tm.max_content_scrollback + 23;
    let g = start + 79 + 5 + 1;
    assert_eq!(tm.written_at(g, TextEncoding::Utf8), None);
    assert_eq!(
        tm.written_at(g + 5, TextEncoding::Utf8),
        Some(((last, 1), true))
    );
}

/// MAX-256: with the byte trace off (`byte_trace`) nothing is recorded: no bytes lead to the
/// screen, no cell to bytes.
/// How: "abc" received with the trace off
#[test]
fn no_trace_when_off() {
    let mut tm = terminal(24);
    tm.process_device_rx(TextEncoding::Utf8, b"abc", false, false, false);
    assert_eq!(tm.dump.writes().len(), 0);
    assert_eq!(tm.written_at(0, TextEncoding::Utf8), None);
    assert_eq!(bytes_at(&mut tm, 0, 0), None);
}

/// MAX-256: a broken char before a run is drawn (as its `�`) before the run's cell is read, also
/// when it was cut between two reads: the run lands after it.
/// How: "a" F1 80 "b" in one read, then "a" F1 | 80 "b"
#[test]
fn a_broken_char_before_a_run_takes_its_cell() {
    for reads in [&[&b"a\xF1\x80b"[..]][..], &[b"a\xF1", b"\x80b"]] {
        let mut tm = terminal(24);
        device(&mut tm, reads);
        assert_eq!(
            tm.written_at(3, TextEncoding::Utf8),
            Some(((0, 2), true)),
            "{reads:?}"
        );
    }
}

/// MAX-256: a `�` received as such is shown (vt100 alone drops it), and the byte trace finds its
/// cell as showing it.
/// How: "a" U+FFFD "b": the line reads "a�b", byte 1 drew column 1
#[test]
fn a_received_replacement_char_is_shown() {
    let mut tm = terminal(24);
    device(&mut tm, &["a\u{FFFD}b".as_bytes()]);
    assert_eq!(tm.copy_line_text(), "a\u{FFFD}b");
    assert_eq!(tm.written_at(1, TextEncoding::Utf8), Some(((0, 1), true)));
    assert_eq!(tm.written_at(4, TextEncoding::Utf8), Some(((0, 2), true)));
}

/// MAX-256: small reads don't multiply the runs, and rows scrolled into the history keep their
/// bytes; add CR doesn't shift the offsets.
/// How: "hello" a byte a read; 30 numbered lines on 24 rows; "a" LF "b" with add CR
#[test]
fn trace_survives_small_reads_scrolling_and_added_cr() {
    let mut tm = terminal(24);
    let bytes: Vec<&[u8]> = b"hello".chunks(1).collect();
    device(&mut tm, &bytes);
    assert_eq!(tm.dump.writes().len(), 1);

    let mut tm = terminal(24);
    let lines: String = (0..30).map(|i| format!("line {i:02}\r\n")).collect();
    device(&mut tm, &[lines.as_bytes()]);
    tm.refresh_max_scrollback();
    // "line 00" is in the history now
    assert_eq!(tm.written_at(0, TextEncoding::Utf8), Some(((0, 0), true)));
    assert_eq!(
        bytes_at(&mut tm, 29, 5),
        Some(vec![span(29 * 9 + 5, 29 * 9 + 6)])
    );

    let mut tm = terminal(24);
    tm.process_device_rx(TextEncoding::Utf8, b"a\nb", true, false, true);
    assert_eq!(tm.written_at(2, TextEncoding::Utf8), Some(((1, 0), true)));
}

/// MAX-256: on the alternate screen the trace is its own and holds while it's shown; back on
/// the main screen its writes lead nowhere, the main screen's lead to their cells again.
/// How: "main", then the alternate screen with "alt", then back
#[test]
fn the_alternate_screen_has_its_own_links() {
    let mut tm = terminal(24);
    device(&mut tm, &[b"main\x1b[?1049h\x1b[Halt"]);
    let alt = 4 + 8 + 3;
    tm.refresh_max_scrollback();
    let line = tm.max_content_scrollback;
    assert_eq!(
        tm.written_at(alt, TextEncoding::Utf8),
        Some(((line, 0), true))
    );
    assert_eq!(tm.written_at(0, TextEncoding::Utf8), None);

    device(&mut tm, &[b"\x1b[?1049l"]);
    assert_eq!(tm.written_at(alt, TextEncoding::Utf8), None);
    assert_eq!(tm.written_at(0, TextEncoding::Utf8), Some(((0, 0), true)));
}

// ---- MAX-297: where a comment goes in terminal mode ----

use crate::comments::CommentSource;

/// A main screen cell
fn main_cell(row: u64, col: u16) -> Option<Cell> {
    Some(Cell {
        row,
        col,
        alternate: false,
    })
}

/// MAX-297: a comment goes on the last char drawn at or before its byte: on a line end, the
/// line's last char, on the row a long line wrapped to; on a prompt still waiting, its last
/// char; on an empty line, the line above's last char; on a char, that char.
/// How: "hello" CRLF, its CR and LF; 85 'x' CRLF at 80 columns; "ok" CRLF "$ "; "a" CRLF CRLF
/// "b"; 'l' of "hello"
#[test]
fn a_comment_goes_on_the_last_char_to_its_byte() {
    let mut tm = terminal(24);
    device(&mut tm, &[b"hello\r\nworld"]);
    assert_eq!(tm.comment_cell(0, 5), main_cell(0, 4), "the CR");
    assert_eq!(tm.comment_cell(1, 6), main_cell(0, 4), "the LF");
    assert_eq!(tm.comment_cell(2, 2), main_cell(0, 2), "a char");

    let mut tm = terminal(24);
    let mut bytes = vec![b'x'; 85];
    bytes.extend_from_slice(b"\r\n");
    device(&mut tm, &[&bytes]);
    assert_eq!(tm.comment_cell(0, 86), main_cell(1, 4), "wrapped");

    let mut tm = terminal(24);
    device(&mut tm, &[b"ok\r\n$ "]);
    assert_eq!(tm.comment_cell(0, 5), main_cell(1, 1), "the prompt's space");

    let mut tm = terminal(24);
    device(&mut tm, &[b"a\r\n\r\nb"]);
    assert_eq!(tm.comment_cell(0, 4), main_cell(0, 0), "the line above");
}

/// MAX-297: a byte before any run traced has no cell; a char drawn on the alternate screen
/// gives its cell there, which `line_of` refuses once the main screen is back; with the byte
/// trace off, or the runs dropped past their limit, nothing.
/// How: ESC[1m then "a"; "main" then the alternate screen with "alt" CRLF, then back; "abc"
/// with the trace off; 5000 lines on a history of 100 rows (4096 runs kept)
#[test]
fn a_comment_has_no_cell_without_its_trace() {
    let mut tm = terminal(24);
    device(&mut tm, &[b"\x1b[1ma"]);
    assert_eq!(tm.comment_cell(0, 2), None, "before the first char");

    let mut tm = terminal(24);
    device(&mut tm, &[b"main\x1b[?1049h\x1b[Halt\r\n"]);
    let lf = 4 + 8 + 3 + 3 + 1;
    let cell = tm.comment_cell(0, lf).unwrap();
    assert_eq!(
        cell,
        Cell {
            row: 0,
            col: 2,
            alternate: true
        }
    );
    device(&mut tm, &[b"\x1b[?1049l"]);
    assert_eq!(tm.line_of(cell), None);

    let mut tm = terminal(24);
    tm.process_device_rx(TextEncoding::Utf8, b"abc\r\n", false, false, false);
    assert_eq!(tm.comment_cell(0, 4), None, "trace off");

    let mut tm = terminal(24);
    let lines: String = (0..5000).map(|i| format!("{i:04}\r\n")).collect();
    device(&mut tm, &[lines.as_bytes()]);
    assert_eq!(tm.comment_cell(0, 5), None, "line 0's run dropped");
    assert_eq!(tm.comment_cell(1, 6 * 4999 + 5), main_cell(4999, 3));
}

/// MAX-297: a line written after the screen got narrower wraps at its width then.
/// How: "a" CRLF at 80 columns, then 40 columns and 45 'b' CRLF: its LF is on row 2, col 4
#[test]
fn a_comment_cell_follows_the_width_then() {
    let mut tm = terminal(10);
    device(&mut tm, &[b"a\r\n"]);
    tm.set_vt100_size(10, 40);
    let mut bytes = vec![b'b'; 45];
    bytes.extend_from_slice(b"\r\n");
    device(&mut tm, &[&bytes]);
    assert_eq!(tm.comment_cell(0, 3 + 45 + 1), main_cell(2, 4));
}

/// MAX-297: a comment's cell is found once, then kept without the trace; the cells of the
/// comments gone are forgotten once the comments changed.
/// How: "hi" CRLF; comment 0 looked up, the trace dropped, looked up again; comment 1 on the
/// same byte finds nothing; comment 0 cleared from the comments, the cells pruned
#[test]
fn comment_cells_are_cached() {
    let mut tm = terminal(24);
    device(&mut tm, &[b"hi\r\n"]);
    assert_eq!(tm.comment_cell(0, 3), main_cell(0, 1));
    tm.dump.forget_trace();
    assert_eq!(tm.comment_cell(0, 3), main_cell(0, 1), "kept");
    assert_eq!(tm.comment_cell(1, 3), None, "not traced any more");

    let mut comments = Comments::default();
    comments.add(Comment::new(
        3,
        CommentSource::User,
        String::new(),
        Timestamp::now(),
    ));
    tm.term_comments.prune_cells(&comments);
    assert_eq!(tm.term_comments.cells.len(), 1, "comment 0 kept");
    comments.clear();
    tm.term_comments.prune_cells(&comments);
    assert!(tm.term_comments.cells.is_empty());
}

/// 60 numbered lines on a 10-row grid as tall as the view: line `i` is world line `i`, the
/// cursor on line 60 (MAX-297)
fn sixty_lines() -> Term {
    let mut tm = Term::new(100, 10, 80);
    view(&mut tm, TerminalDimensionMode::MatchView, 80, 10);
    let lines: String = (0..60).map(|i| format!("line {i:02}\r\n")).collect();
    device(&mut tm, &[lines.as_bytes()]);
    tm.refresh_max_scrollback();
    assert_eq!(tm.world_lines(), 61);
    tm
}

/// Comment rows under the world lines listed, as the render builds them (MAX-297)
fn with_comment_rows(tm: &mut Term, list: &[(usize, usize)]) {
    let first = tm.first_row();
    tm.term_comments.rows = (list.iter())
        .map(|&(line, count)| (first + line as u64, vec![(Line::from("c"), 0); count]))
        .collect();
}

/// MAX-297: the live view stays as the device drew it, comment rows or not; scrolled up, the
/// comment rows push the lines above out, the bottom line kept: the first step shows them with
/// the content's last line at the bottom, each step after moves up a line; copy mode shows
/// them at the live end too, its cursor in the view.
/// How: 60 lines, 3 rows on line 57: live, scrolled up 3 (line 58 at the bottom), then copy
/// mode back at the live end
#[test]
fn comment_rows_show_scrolled_or_in_copy_mode() {
    let settings = SettingsConfig::default();
    let mut tm = sixty_lines();
    with_comment_rows(&mut tm, &[(57, 3)]);
    assert_eq!(tm.visible_lines(), (51, 60));
    assert_eq!(tm.layout().device_rows(), 10);

    tm.scroll_up(3);
    assert_eq!(tm.visible_lines(), (52, 58));
    assert_eq!(tm.layout().screen_row_of(58), Some(9));

    tm.scroll_to_bottom();
    tm.handle_copy_action(CopyModeAction::Enter, &settings);
    assert_eq!(tm.visible_lines(), (54, 60));
    assert!(tm.copy_cursor_shown());
}

/// MAX-297: the copy cursor stepping out of the view brings its line to the top or the bottom
/// with the comment rows counted; a jump centers it on the middle row, comment rows above it
/// cut, or a row lower when the next line's comments don't fit in the half below; a search
/// match off copy mode too.
/// How: 60 lines, 3 rows on lines 45 and 50: copy mode up from line 51 to 50, then down past
/// the bottom; jumps to lines 53 and 46; off copy mode, a search match on line 30 between
/// comments
#[test]
fn reveals_count_the_comment_rows() {
    let settings = SettingsConfig::default();
    let mut tm = sixty_lines();
    with_comment_rows(&mut tm, &[(45, 3), (50, 3)]);
    tm.handle_copy_action(CopyModeAction::Enter, &settings);
    assert_eq!(tm.visible_lines(), (51, 60));
    tm.copy_state.enter_at(51, 0);
    tm.handle_copy_action(CopyModeAction::MoveUp, &settings);
    assert_eq!(tm.copy_state.cursor.line_idx, 50);
    // line 50, its 3 comment rows, lines 51 to 56
    assert_eq!(tm.layout().screen_row_of(50), Some(0));
    assert_eq!(tm.visible_lines(), (50, 56));

    let (_, bottom) = tm.visible_lines();
    tm.copy_state.enter_at(bottom, 0);
    tm.handle_copy_action(CopyModeAction::MoveDown, &settings);
    let line = tm.copy_state.cursor.line_idx;
    assert_eq!(tm.visible_lines().1, line);

    tm.go_to_row(53);
    let layout = tm.layout();
    assert_eq!(layout.screen_row_of(53), Some(5), "{layout:?}");
    assert_eq!(
        layout.row(0),
        Some(crate::ui::layout::TermRow::Comment { line: 50, row: 0 })
    );
    tm.go_to_row(46);
    assert_eq!(
        tm.layout().screen_row_of(46),
        Some(6),
        "line 50 and its rows don't fit"
    );
    tm.handle_copy_action(CopyModeAction::Exit, &settings);

    with_comment_rows(&mut tm, &[(29, 2), (31, 2)]);
    tm.center_on_target_match(30, 0, 80, 10);
    assert_eq!(tm.layout().screen_row_of(30), Some(5));
}

/// MAX-297: a page up puts the line that was on top on the bottom row, comment rows or not;
/// the scroll reaches the view with line 0 on the first row and its comment shown: as many
/// steps as from the content's last line to that view's bottom line, plus the first one.
/// How: 60 lines, 3 rows on line 40: scrolled up 10 then a page; 2 rows on line 1, to the top
#[test]
fn page_and_top_with_comment_rows() {
    let mut tm = sixty_lines();
    with_comment_rows(&mut tm, &[(40, 3)]);
    tm.scroll_up(10);
    let (top, _) = tm.visible_lines();
    tm.scroll_up_page();
    assert_eq!(tm.visible_lines().1, top);

    with_comment_rows(&mut tm, &[(1, 2)]);
    // from line 60 (the cursor's) to line 7 (that view's bottom): 53 steps, and the first
    assert_eq!(tm.max_vertical_scroll(), 54);
    tm.scroll_to_top();
    let layout = tm.layout();
    assert_eq!(layout.lines(), (0, 7));
    assert_eq!(
        layout.row(2),
        Some(crate::ui::layout::TermRow::Comment { line: 1, row: 0 })
    );
    assert_eq!(tm.vt100_screen().scrollback(), tm.max_content_scrollback);
    // line 9 at the bottom: line 1's rows push lines 0 and 1 out
    tm.scroll_down(2);
    assert_eq!(tm.visible_lines(), (2, 9));
}

/// MAX-297, blank rows first: with comment rows, the blank grid rows under the cursor give
/// their room to comment rows before any line moves, so nothing jumps. A screen not full yet,
/// in copy mode at the live end, shows all its lines and the comment, the blank rows after
/// them. After a clear, the first step up leaves the prompt on the top row as the live view
/// has it; each step after starts a line higher, the comment rows taking blank rows, until the
/// lines fill the view, then the views end on the prompt, a line higher each step: every step
/// shows a new top line. A line printed into the blank rows leaves a view scrolled up where it
/// is.
/// How: 10-row view: "a" "b" "c" with 3 comment rows on line 1, copy mode; 40 lines then a
/// clear and a prompt, 2 rows on the line before it, scrolled up 1, 2, then step by step to 9;
/// then "ok" CRLF
#[test]
fn blank_rows_under_the_cursor_push_nothing_out() {
    let settings = SettingsConfig::default();
    let mut tm = Term::new(100, 10, 80);
    view(&mut tm, TerminalDimensionMode::MatchView, 80, 10);
    device(&mut tm, &[b"a\r\nb\r\nc"]);
    tm.refresh_max_scrollback();
    with_comment_rows(&mut tm, &[(1, 3)]);
    tm.handle_copy_action(CopyModeAction::Enter, &settings);
    let layout = tm.layout();
    assert_eq!(layout.screen_row_of(0), Some(0), "{layout:?}");
    assert_eq!(layout.screen_row_of(2), Some(5));
    assert_eq!(tm.visible_lines(), (0, 6));

    let mut tm = Term::new(100, 10, 80);
    view(&mut tm, TerminalDimensionMode::MatchView, 80, 10);
    let lines: String = (0..40).map(|i| format!("line {i:02}\r\n")).collect();
    device(&mut tm, &[lines.as_bytes(), b"\x1b[2J\x1b[H$ "]);
    tm.refresh_max_scrollback();
    let prompt = tm.max_content_scrollback;
    with_comment_rows(&mut tm, &[(prompt - 1, 2)]);
    let live = (prompt, prompt + 9);
    assert_eq!(tm.visible_lines(), live, "live: the screen as drawn");
    tm.scroll_up(1);
    assert_eq!(tm.layout().screen_row_of(prompt), Some(0), "nothing moved");
    tm.scroll_up(1);
    let layout = tm.layout();
    assert_eq!(layout.screen_row_of(prompt - 1), Some(0), "{layout:?}");
    assert_eq!(
        layout.screen_row_of(prompt),
        Some(3),
        "under the 2 comment rows"
    );

    // offsets 1 to 7 start on the prompt then a line higher each; 8 and 9 end on the prompt
    // then on the line above it: a new top line at every step
    let mut tops = Vec::new();
    for offset in 1..=9 {
        tm.scroll_to_row(offset);
        tops.push(tm.visible_lines().0);
    }
    let expected: Vec<usize> = (0..=8).map(|up| prompt - up).collect();
    assert_eq!(tops, expected);
    assert_eq!(tm.visible_lines().1, prompt - 1);

    let shown = tm.visible_lines();
    device(&mut tm, &[b"ok\r\n"]);
    tm.refresh_max_scrollback();
    assert_eq!(tm.visible_lines(), shown, "the view stays");
}

/// MAX-297 with MAX-176: after a restore the live view keeps the separator on the top row,
/// comment rows or not; the first step up leaves it there too (blank rows first), the next
/// one shows the last restored line on top with its comment rows, the separator under them.
/// How: 30 lines restored, a 10-row view, 2 comment rows on the last restored line; live,
/// then scrolled up 1, then 1 more
#[test]
fn restore_separator_on_top_with_comment_rows() {
    let raw: String = (0..30).map(|i| format!("line {i:02}\r\n")).collect();
    let mut tm = Term::new(100, 24, 80);
    tm.restore(
        TextEncoding::Utf8,
        &untimed(raw.as_bytes()),
        "-- restored --",
        true,
    );
    view(&mut tm, TerminalDimensionMode::MatchView, 80, 10);
    let lines = tm.all_text_lines();
    let separator = lines.iter().position(|l| l == "-- restored --").unwrap();
    with_comment_rows(&mut tm, &[(separator - 1, 2)]);
    assert_eq!(
        tm.visible_lines().0,
        separator,
        "live: the separator on top"
    );
    assert_eq!(
        tm.vt100_screen().rows(0, 80).next().unwrap(),
        "-- restored --"
    );

    tm.scroll_up(1);
    let layout = tm.layout();
    assert_eq!(layout.screen_row_of(separator), Some(0), "{layout:?}");
    assert_eq!(
        layout.screen_row_of(separator + 1),
        Some(1),
        "the cursor's row"
    );
    tm.scroll_up(1);
    let layout = tm.layout();
    assert_eq!(layout.screen_row_of(separator - 1), Some(0), "{layout:?}");
    assert_eq!(layout.screen_row_of(separator), Some(3));
}

/// MAX-303, blank rows first: the grid's counting ends each view `offset` rows above the
/// grid's last and converts back to the same offset. With comment rows, the offset counts
/// views: the first at offsets 0 and 1 (0 only in copy mode), filled from the live view's
/// first line, a line higher each step for `steps` views, then views ending on the floor, a
/// line higher each step. Back from a view: its offset; a view no longer filled from the top,
/// or ending under the floor, is the first ending on the floor. Without blank rows to give
/// (`steps` 0) the views end on the floor from the first. The last view up is the one filled
/// from line 0 when those reach it, else the one ending on the top view's last line. A view
/// keeps its lines when old rows are evicted: their numbers go down.
/// How: the numbers of `ScrollCount`'s doc: 10 rows, the live view from 38, the floor on 40, 3
/// views from the top; then no steps; then views from the top reaching line 0
#[test]
fn scroll_counts_and_their_inverse() {
    use ViewAnchor::{Bottom, Top};
    let grid = ScrollCount::Grid { total: 61 };
    for (offset, bottom) in [(0, 60), (1, 59), (4, 56)] {
        assert_eq!(grid.anchor_of(offset), Bottom(bottom));
        assert_eq!(grid.offset_of(Bottom(bottom)), offset);
    }

    let content = |copy| ScrollCount::Content {
        top: 38,
        floor: 40,
        steps: 3,
        copy,
    };
    let views = [
        (0, Top(38)),
        (1, Top(38)),
        (2, Top(37)),
        (3, Top(36)),
        (4, Bottom(40)),
        (5, Bottom(39)),
    ];
    for (offset, view) in views {
        assert_eq!(content(false).anchor_of(offset), view, "offset {offset}");
    }
    for (view, offset) in [(Top(38), 1), (Top(36), 3), (Bottom(40), 4), (Bottom(39), 5)] {
        assert_eq!(content(false).offset_of(view), offset, "{view:?}");
    }
    assert_eq!(
        content(false).offset_of(Top(30)),
        4,
        "no longer from the top"
    );
    assert_eq!(content(false).offset_of(Bottom(45)), 4, "under the floor");
    assert_eq!(content(true).offset_of(Top(38)), 0, "copy mode's live end");
    assert_eq!(
        content(false).last_offset(7),
        37,
        "33 lines from 40 to 7, after 3 views"
    );

    let no_room = ScrollCount::Content {
        top: 51,
        floor: 60,
        steps: 0,
        copy: false,
    };
    assert_eq!(no_room.anchor_of(1), Bottom(60));
    assert_eq!(no_room.anchor_of(4), Bottom(57));

    let to_line_0 = ScrollCount::Content {
        top: 2,
        floor: 4,
        steps: 3,
        copy: false,
    };
    assert_eq!(to_line_0.last_offset(9), 3, "the view from line 0");
    assert_eq!(Top(30).after_eviction(5), Top(25));
}

// ---- MAX-270: differences found against minicom ----

/// MAX-270 step 0: vt100 keeps a zero-width char in the cell before it, and a variation
/// selector widens its emoji to two cells; copy and search read the cell's whole text. The
/// render fix (step 1) must not change either.
/// How: "ab" ZWSP "cd", "x" soft hyphen "y", "a" heart VS16 "b"
#[test]
fn zero_width_chars_stay_in_their_cell() {
    let mut tm = terminal(3);
    tm.process_rx(TextEncoding::Utf8, "ab\u{200B}cd".as_bytes());
    assert_eq!(first_cells(&tm, 4), ["a", "b\u{200B}", "c", "d"]);
    assert_eq!(row_text(&mut tm, 0), "ab\u{200B}cd");

    let mut tm = terminal(3);
    tm.process_rx(TextEncoding::Utf8, "x\u{AD}y".as_bytes());
    assert_eq!(first_cells(&tm, 2), ["x\u{AD}", "y"]);
    assert_eq!(row_text(&mut tm, 0), "x\u{AD}y");

    let mut tm = terminal(3);
    tm.process_rx(TextEncoding::Utf8, "a\u{2764}\u{FE0F}b".as_bytes());
    assert_eq!(first_cells(&tm, 4), ["a", "\u{2764}\u{FE0F}", "", "b"]);
    assert!(tm.vt100_screen().cell(0, 1).unwrap().is_wide());
    assert_eq!(row_text(&mut tm, 0), "a\u{2764}\u{FE0F}b");
}

/// MAX-270 step 0: Backspace sends DEL and Ctrl-h BS (xterm), Alt-Backspace ESC DEL; the
/// backspace setting (step 3) keeps these as the default.
/// How: the three keys
#[test]
fn backspace_bytes() {
    let none = KeyModifiers::NONE;
    assert_eq!(sent(KeyCode::Backspace, none, false), b"\x7f");
    assert_eq!(
        sent(KeyCode::Char('h'), KeyModifiers::CONTROL, false),
        b"\x08"
    );
    assert_eq!(
        sent(KeyCode::Backspace, KeyModifiers::ALT, false),
        b"\x1b\x7f"
    );
}

/// MAX-270: with `backspace = "bs"` Backspace sends BS, Alt-Backspace ESC BS; Ctrl-h,
/// Ctrl-Backspace (BS with both) and the other keys don't change.
/// How: the keys encoded with each setting
#[test]
fn backspace_setting_picks_the_byte() {
    let bs = |code, modifiers| {
        encode_terminal_key(KeyEvent::new(code, modifiers), false, BackspaceByte::Bs).unwrap()
    };
    let none = KeyModifiers::NONE;
    assert_eq!(bs(KeyCode::Backspace, none), b"\x08");
    assert_eq!(bs(KeyCode::Backspace, KeyModifiers::ALT), b"\x1b\x08");
    assert_eq!(bs(KeyCode::Char('h'), KeyModifiers::CONTROL), b"\x08");
    assert_eq!(bs(KeyCode::Delete, none), b"\x1b[3~");
    assert_eq!(bs(KeyCode::Char('a'), none), b"a");
    // Ctrl-Backspace is BS with both
    assert_eq!(bs(KeyCode::Backspace, KeyModifiers::CONTROL), b"\x08");
    assert_eq!(
        sent(KeyCode::Backspace, KeyModifiers::CONTROL, false),
        b"\x08"
    );
}

/// MAX-270 step 0: autowrap is on by default: a char past the last column goes to the next
/// row, the row marked wrapped; a full row then CR LF makes no blank row; a wide char that
/// doesn't fit on the last column goes whole to the next row. DECAWM (step 4) keeps this
/// while the mode is set.
/// How: 80 columns: 80 'x' "ab"; 80 'y' CR LF "z"; 79 'w' then a wide char
#[test]
fn autowrap_on_by_default() {
    let mut tm = terminal(5);
    let mut bytes = vec![b'x'; 80];
    bytes.extend_from_slice(b"ab");
    tm.process_rx(TextEncoding::Utf8, &bytes);
    assert_eq!(row_text(&mut tm, 0), "x".repeat(80));
    assert_eq!(row_text(&mut tm, 1), "ab");
    assert!(tm.vt100_screen().row_wrapped(0));

    let mut tm = terminal(5);
    let mut bytes = vec![b'y'; 80];
    bytes.extend_from_slice(b"\r\nz");
    tm.process_rx(TextEncoding::Utf8, &bytes);
    assert_eq!(row_text(&mut tm, 1), "z");

    let mut tm = terminal(5);
    let mut bytes = vec![b'w'; 79];
    bytes.extend_from_slice("中".as_bytes());
    tm.process_rx(TextEncoding::Utf8, &bytes);
    assert_eq!(row_text(&mut tm, 0), "w".repeat(79));
    assert_eq!(row_text(&mut tm, 1), "中");
}

// ---- MAX-256 benches: the byte trace's cost and coverage (ignored: run by hand, in release) ----
//
// cargo test --release trace_coverage_bench -- --ignored --nocapture
// cargo test --release trace_cost_bench -- --ignored --nocapture   (a few minutes)
//
// The cost bench feeds the same bytes with the trace off and on, for 2 sizes, 2 amounts, 7
// kinds of data and 3 read sizes; both print a table

/// Non-blank cells on the live screen: (with a current link, without), through the lookup the
/// UI uses
fn bench_coverage(tm: &mut Term) -> (usize, usize) {
    let (rows, cols) = tm.get_vt100_size();
    tm.refresh_max_scrollback();
    let sb = tm.max_content_scrollback;
    let lines: Vec<usize> = if tm.vt100_parser.screen().alternate_screen() {
        (sb..sb + rows as usize).collect()
    } else {
        // the screen shown live: a lookup scans the runs, every history row would take long
        (sb..sb + rows as usize).collect()
    };
    let (mut current, mut none) = (0, 0);
    for line in lines {
        let text = if tm.vt100_parser.screen().alternate_screen() {
            let screen = tm.vt100_parser.screen();
            screen.rows(0, cols).nth(line - sb).unwrap_or_default()
        } else {
            read_vt100_world_line_text(&mut tm.vt100_parser, sb, line).unwrap_or_default()
        };
        for (col, ch) in text.chars().enumerate() {
            if ch == ' ' {
                continue;
            }
            match tm.writes_at(line, col, TextEncoding::Utf8, 1) {
                Some(_) => current += 1,
                None => none += 1,
            }
        }
    }
    (current, none)
}

/// Feeds `bytes` in reads of `read` bytes, as a serial port gives them
fn bench_feed(tm: &mut Term, bytes: &[u8], read: usize) {
    for chunk in bytes.chunks(read) {
        tm.process_device_rx(TextEncoding::Utf8, chunk, false, false, true);
    }
}

#[test]
#[ignore = "MAX-256 bench: prints the byte trace's coverage"]
fn trace_coverage_bench() {
    let boot: String = (0..300)
        .map(|i| {
            format!(
                "[{:5}.{:06}] \x1b[32m  OK  \x1b[0m Started service number {i}.\r\n",
                i / 10,
                i * 337 % 1_000_000
            )
        })
        .collect();
    let mut progress = String::from("Downloading firmware.bin\r\n");
    for p in 0..=100 {
        let bar = "#".repeat(p / 2);
        progress.push_str(&format!("\r[{bar:<50}] \x1b[1m{p:3}%\x1b[0m"));
    }
    progress.push_str("\r\ndone\r\n$ ");
    let mut top = String::from("\x1b[?1049h");
    for frame in 0..10 {
        top.push_str("\x1b[H");
        for n in 0..22 {
            top.push_str(&format!(
                "{:5} root 20 0 {:6} S {:4.1} \x1b[1mproc{n}\x1b[0m\x1b[K\r\n",
                1000 + n,
                (n * 977 + frame * 13) % 100_000,
                ((n + frame) % 37) as f32 / 3.0
            ));
        }
        top.push_str("\x1b[J");
    }
    let mut vi = String::from("\x1b[?1049h\x1b[H\x1b[2J");
    for r in 1..=23 {
        vi.push_str(&format!("\x1b[{r};1Hfn line_{r}() {{ body {r} }}"));
    }
    vi.push_str("\x1b[1;23r");
    for n in 0..10 {
        vi.push_str(&format!("\x1b[23;1H\nfn added_{n}() {{}}"));
    }
    vi.push_str("\x1b[5;1H\x1b[Linserted line\x1b[10;3H\x1b[2P\x1b[r");
    let mut shell = String::from("$ ");
    for ch in "ls -la /tmp".chars() {
        shell.push(ch);
    }
    shell.push_str("\x08\x1b[K\x08\x1b[K\x08\x1b[Kvar\r\x1b[K$ cat notes.txt\r\n");
    for i in 0..30 {
        shell.push_str(&format!(
            "note {i}: \x1b[33mtodo\x1b[0m check the board\r\n"
        ));
    }
    shell.push_str("$ ");

    for (name, bytes) in [
        ("boot log", boot.as_bytes()),
        ("progress bar", progress.as_bytes()),
        ("top (alternate)", top.as_bytes()),
        ("vi (alternate, scroll region, IL, DCH)", vi.as_bytes()),
        ("shell line editing", shell.as_bytes()),
    ] {
        let mut tm = Term::new(1000, 24, 80);
        bench_feed(&mut tm, bytes, 64);
        let (current, none) = bench_coverage(&mut tm);
        let all = (current + none).max(1) as f64;
        println!(
            "{name:40} cells {:6}  current {:5.1}%  no link {:5.1}%  runs {}",
            current + none,
            100.0 * current as f64 / all,
            100.0 * none as f64 / all,
            tm.dump.writes().len(),
        );
    }
}

/// The bench's streams by kind, about `amount` bytes each, for a `cols` wide screen
fn bench_streams(amount: usize, cols: usize) -> Vec<(&'static str, Vec<u8>)> {
    let fill = |unit: &dyn Fn(usize) -> String| {
        let mut out = String::new();
        let mut i = 0;
        while out.len() < amount {
            out.push_str(&unit(i));
            i += 1;
        }
        out.into_bytes()
    };
    let words = [
        "error", "warn", "info", "debug", "trace", "ok", "fail", "done",
    ];
    let mut garbage = Vec::with_capacity(amount);
    let mut seed: u32 = 0x1234_5678;
    while garbage.len() < amount {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        garbage.push((seed >> 16) as u8);
    }
    vec![
        (
            "plain log",
            fill(&|i| format!("[{:8}] sensor {i}: temp=21.{} hum=40 ok\r\n", i * 7, i % 10)),
        ),
        (
            "colored words",
            fill(&|i| {
                let line: Vec<String> = (0..8)
                    .map(|w| format!("\x1b[3{}m{}\x1b[0m", (i + w) % 7 + 1, words[(i + w) % 8]))
                    .collect();
                format!("{}\r\n", line.join(" "))
            }),
        ),
        (
            "progress bar",
            fill(&|i| {
                let p = i % 101;
                let bar = "#".repeat(p / 2);
                let end = if p == 100 { "\r\n" } else { "" };
                format!("\r[{bar:<50}] \x1b[1m{p:3}%\x1b[0m{end}")
            }),
        ),
        (
            "top redraw",
            fill(&|i| {
                let mut frame = String::from("\x1b[H");
                for n in 0..20 {
                    frame.push_str(&format!(
                        "{:5} root 20 0 {:6} S {:4.1} \x1b[1mproc{n}\x1b[0m\x1b[K\r\n",
                        1000 + n,
                        (n * 977 + i * 13) % 100_000,
                        ((n + i) % 37) as f32 / 3.0
                    ));
                }
                frame
            }),
        ),
        (
            "vi scroll region",
            fill(&|i| {
                // a line inserted now and then, as vi opening one
                let insert = if i % 10 == 0 { "\x1b[5;1H\x1b[L" } else { "" };
                format!("\x1b[1;20r\x1b[20;1H\nfn added_{i}() {{ x }}{insert}\x1b[r")
            }),
        ),
        (
            "long wrapping lines",
            fill(&|i| format!("{}\r\n", "x".repeat(cols * 3 + i % 7))),
        ),
        ("binary garbage", garbage),
    ]
}

/// The bytes received in reads of `read` bytes, the trace off or on: seconds taken
fn bench_time(bytes: &[u8], rows: u16, cols: u16, read: usize, trace: bool) -> (f64, Term) {
    let mut tm = Term::new(10_000, rows, cols);
    let start = std::time::Instant::now();
    for chunk in bytes.chunks(read) {
        tm.process_device_rx(TextEncoding::Utf8, chunk, false, false, trace);
    }
    (start.elapsed().as_secs_f64(), tm)
}

#[test]
#[ignore = "MAX-256 bench: prints the byte trace's cost (run in release)"]
fn trace_cost_bench() {
    let mb = 1024.0 * 1024.0;
    println!(
        "{:10} {:6} {:22} {:>6} {:>9} {:>9} {:>7} {:>9} {:>8} {:>8}",
        "size",
        "MB",
        "kind",
        "read",
        "off MB/s",
        "on MB/s",
        "cost",
        "runs/MB",
        "current",
        "no link"
    );
    for (rows, cols) in [(24u16, 80u16), (60, 200)] {
        for amount in [1 << 20, 10 << 20] {
            for (kind, bytes) in bench_streams(amount, cols as usize) {
                for read in [1usize, 64, 4096] {
                    // a 1 byte read of 10 MB takes long and says the same as at 1 MB
                    if read == 1 && amount > 1 << 20 {
                        continue;
                    }
                    let (old, _) = bench_time(&bytes, rows, cols, read, false);
                    let (new, mut tm) = bench_time(&bytes, rows, cols, read, true);
                    let size = bytes.len() as f64 / mb;
                    let runs = tm.dump.writes().len() as f64;
                    let (current, none) = bench_coverage(&mut tm);
                    let all = (current + none).max(1) as f64;
                    println!(
                        "{:10} {:6.1} {:22} {:>6} {:>9.1} {:>9.1} {:>+6.0}% {:>9.0} {:>7.1}% {:>7.1}%",
                        format!("{cols}x{rows}"),
                        size,
                        kind,
                        read,
                        size / old,
                        size / new,
                        100.0 * (new - old) / old,
                        runs / size,
                        100.0 * current as f64 / all,
                        100.0 * none as f64 / all,
                    );
                }
            }
        }
    }
}

/// What vt100 dropped from `reads`, fed as the device's, collecting, the byte trace on or off
fn dropped(reads: &[&[u8]], trace: bool) -> Vec<(DropKind, Vec<u8>)> {
    let mut tm = Term::new(100, 5, 40);
    tm.collect_dropped(true, true);
    for read in reads {
        tm.process_device_rx(TextEncoding::Utf8, read, false, false, trace);
    }
    let dropped = tm.take_dropped();
    dropped.into_iter().map(|d| (d.kind, d.bytes)).collect()
}

/// MAX-264: each kind of thing vt100 doesn't use is listed with its bytes, from its callbacks
/// and, for what has none (DEL, SO / SI, strings), from the tokenizer, trace on or off.
/// How: one read per kind, each read alone, with the trace and without
#[test]
fn dropped_kinds_listed_with_their_bytes() {
    let cases: [(&[u8], DropKind, &[u8]); 10] = [
        (b"a\x00b", DropKind::Control, b"\x00"),
        (b"a\x7fb", DropKind::Control, b"\x7f"),
        (b"a\x0eb", DropKind::Control, b"\x0e"),
        (b"a\xc2\x85b", DropKind::C1, b"\xc2\x85"),
        (b"a\x1b#3b", DropKind::Escape, b"\x1b#3"),
        (b"a\x1b[?2026hb", DropKind::Csi, b"\x1b[?2026h"),
        (b"a\x1b[1;2:3$zb", DropKind::Csi, b"\x1b[1;2:3$z"),
        (
            b"a\x1b]7;file://h/x\x07b",
            DropKind::Osc,
            b"\x1b]7;file://h/x\x07",
        ),
        (b"a\x1bPq#0\x1b\\b", DropKind::String, b"\x1bPq#0\x1b\\"),
        (b"a\x1b_apc\x1b\\b", DropKind::String, b"\x1b_apc\x1b\\"),
    ];
    for trace in [true, false] {
        for (read, kind, bytes) in cases {
            assert_eq!(
                dropped(&[read], trace),
                [(kind, bytes.to_vec())],
                "{read:?} {trace}"
            );
        }
    }
}

/// MAX-264: what maxicom answers or vt100 draws counts as used: nothing listed.
/// How: ENQ, DA1, DSR, DECID, mode 2048 on and off, a title, colors, text and the controls
/// vt100 runs
#[test]
fn answered_and_used_not_listed() {
    let reads: [&[u8]; 9] = [
        b"\x05",
        b"\x1b[c",
        b"\x1b[6n",
        b"\x1bZ",
        b"\x1b[?2048h\x1b[?2048l",
        b"\x1b]0;title\x07",
        b"\x1b[31mred\x1b[0m",
        b"t\te\x08x\r\n\x07",
        "é中".as_bytes(),
    ];
    for trace in [true, false] {
        for read in reads {
            assert_eq!(dropped(&[read], trace), [], "{read:?} {trace}");
        }
    }
}

/// MAX-264: the callbacks' items and the tokenizer's come in the order received, the feed
/// cut at each item the tokenizer finds; the screen is the same as fed whole.
/// How: NUL, DEL, an unknown CSI, a DCS, SOH and text, trace on and off, then the text drawn
#[test]
fn dropped_in_stream_order() {
    let read: &[u8] = b"a\x00\x7fb\x1b[5W\x1bPq\x1b\\c\x01d";
    for trace in [true, false] {
        let kinds: Vec<(DropKind, Vec<u8>)> = dropped(&[read], trace);
        assert_eq!(
            kinds,
            [
                (DropKind::Control, b"\x00".to_vec()),
                (DropKind::Control, b"\x7f".to_vec()),
                (DropKind::Csi, b"\x1b[5W".to_vec()),
                (DropKind::String, b"\x1bPq\x1b\\".to_vec()),
                (DropKind::Control, b"\x01".to_vec()),
            ],
            "{trace}"
        );
        let mut tm = Term::new(100, 5, 40);
        tm.collect_dropped(true, true);
        tm.process_device_rx(TextEncoding::Utf8, read, false, false, trace);
        assert_eq!(tm.vt100_screen().contents(), "abcd");
    }
}

/// MAX-264: a string cut between two reads is listed once, when it ends, with the bytes of
/// the read it ends in; nothing is listed when not collecting.
/// How: `ESC P q` then `#0 ESC \`, trace on and off; then a NUL without collecting
#[test]
fn dropped_string_across_reads_and_not_collecting() {
    for trace in [true, false] {
        let dropped = dropped(&[b"\x1bPq", b"#0\x1b\\"], trace);
        assert_eq!(dropped.len(), 1, "{dropped:?}");
        assert_eq!(dropped[0].0, DropKind::String);
    }
    let mut tm = Term::new(100, 5, 40);
    tm.process_device_rx(TextEncoding::Utf8, b"\x00\x7f", false, false, true);
    assert!(tm.take_dropped().is_empty());
    // without `tokens`, only the callbacks' items: no DEL, no string, no tokenizer of its own
    let mut tm = Term::new(100, 5, 40);
    tm.collect_dropped(true, false);
    tm.process_device_rx(
        TextEncoding::Utf8,
        b"\x7f\x1bPq\x1b\\\x00",
        false,
        false,
        false,
    );
    let kinds: Vec<DropKind> = tm.take_dropped().into_iter().map(|d| d.kind).collect();
    assert_eq!(kinds, [DropKind::Control]);
    assert!(tm.drop_tokenizer.is_none());
    // maxicom's own bytes, a local echo here, aren't the device's
    tm.collect_dropped(true, true);
    tm.echo(b"\x00\x1b[5W");
    assert!(tm.take_dropped().is_empty());
}

/// The device's title and icon name after `reads`, fed as the device's
fn titles(reads: &[&[u8]]) -> (Option<String>, Option<String>) {
    let mut tm = Term::new(100, 5, 40);
    for read in reads {
        tm.process_device_rx(TextEncoding::Utf8, read, false, false, false);
    }
    let owned = |s: Option<&str>| s.map(str::to_string);
    (owned(tm.device_title()), owned(tm.device_icon_name()))
}

/// MAX-275: OSC 0 sets the title and the icon name, OSC 2 and 1 one each; a title with `;`
/// (vt100 doesn't take it) is kept whole; an empty one clears it.
/// How: each sequence on a fresh terminal, then a set followed by a clear
#[test]
fn device_titles_from_osc() {
    let some = |s: &str| Some(s.to_string());
    assert_eq!(titles(&[b"\x1b]0;both\x07"]), (some("both"), some("both")));
    assert_eq!(titles(&[b"\x1b]2;title\x1b\\"]), (some("title"), None));
    assert_eq!(titles(&[b"\x1b]1;icon\x07"]), (None, some("icon")));
    assert_eq!(titles(&[b"\x1b]2;a;b;c\x07"]), (some("a;b;c"), None));
    assert_eq!(
        titles(&[b"\x1b]0;x\x07", b"\x1b]2;\x07"]),
        (None, some("x"))
    );
}

/// MAX-275: a title is kept without its control chars, cut at 200 chars, invalid UTF-8 as
/// `�`; a title isn't listed as dropped (MAX-264).
/// How: tabs and a C1 in a title, a 300 char title, a broken byte, then collecting
#[test]
fn device_titles_cleaned() {
    let (title, _) = titles(&[b"\x1b]2;a\tb\xc2\x85c\x07"]);
    assert_eq!(title.as_deref(), Some("abc"));
    let (title, _) = titles(&[b"\x1b]2;a\xffb\x07"]);
    assert_eq!(title.as_deref(), Some("a\u{FFFD}b"));
    let long = format!("\x1b]2;{}\x07", "x".repeat(300));
    let (title, _) = titles(&[long.as_bytes()]);
    assert_eq!(title.map(|t| t.chars().count()), Some(200));
    assert_eq!(dropped(&[b"\x1b]0;t\x07\x1b]2;a;b\x07"], true), []);
}

/// MAX-275: clearing the history keeps the titles (the device still has them); a new
/// terminal, as a link switch makes, has none.
/// How: a title set, the history cleared, then a fresh `TerminalMode`
#[test]
fn device_titles_kept_on_clear_history() {
    let mut tm = Term::new(100, 5, 40);
    tm.process_device_rx(TextEncoding::Utf8, b"\x1b]0;board\x07", false, false, false);
    tm.clear_history();
    assert_eq!(tm.device_title(), Some("board"));
    assert_eq!(tm.device_icon_name(), Some("board"));
    assert_eq!(TerminalMode::new(100, 5, 40).device_title(), None);
}

/// MAX-275: an OSC 52 copy is kept until taken; the clipboard query is never answered and is
/// listed as dropped (MAX-264), as is a copy too long; a restored session's copy is left out.
/// How: a copy, the query while collecting, a 2 MB copy, then a restore holding a copy
#[test]
fn device_copies_kept_until_taken() {
    let mut tm = Term::new(100, 5, 40);
    tm.process_device_rx(
        TextEncoding::Utf8,
        b"\x1b]52;c;aGk=\x07",
        false,
        false,
        false,
    );
    assert_eq!(tm.take_device_copy().as_deref(), Some(&b"aGk="[..]));
    assert_eq!(tm.take_device_copy(), None);

    assert_eq!(
        dropped(&[b"\x1b]52;c;?\x07"], false),
        [(DropKind::Osc, b"\x1b]52;c;?\x07".to_vec())]
    );
    let long = [&b"\x1b]52;c;"[..], &vec![b'A'; 2 << 20], b"\x07"].concat();
    assert_eq!(
        dropped(&[&long], false),
        [(DropKind::Osc, b"\x1b]52;c;...\x07".to_vec())]
    );

    let mut tm = Term::new(100, 5, 40);
    tm.collect_dropped(true, true);
    tm.restore(
        TextEncoding::Utf8,
        &untimed(b"\x1b]52;c;aGk=\x07\x00"),
        "",
        false,
    );
    assert_eq!(tm.take_device_copy(), None);
    // what a restored session dropped isn't news either (MAX-264)
    assert!(tm.take_dropped().is_empty());
}

/// MAX-317 step 4b: an OSC without end can't grow the emulator: an OSC 52 copy of
/// `CLIPBOARD_MAX` is still taken; a longer one, ended at `OSC_MAX`, is dropped as before, one
/// item, nothing of it drawn, the text after it drawn; with the byte trace on and off.
/// How: a copy of `CLIPBOARD_MAX` base64 bytes, then one of 4 MB in 64 KB reads and `ok`.
#[test]
fn long_osc_ended_for_the_emulator() {
    use crate::terminal::CLIPBOARD_MAX;
    let copy = [&b"\x1b]52;c;"[..], &vec![b'A'; CLIPBOARD_MAX], b"\x07"].concat();
    let mut tm = Term::new(100, 5, 40);
    tm.process_device_rx(TextEncoding::Utf8, &copy, false, false, false);
    assert_eq!(tm.take_device_copy().map(|c| c.len()), Some(CLIPBOARD_MAX));

    let long = [&b"\x1b]52;c;"[..], &vec![b'A'; 4 << 20], b"\x07ok"].concat();
    let reads: Vec<&[u8]> = long.chunks(64 * 1024).collect();
    for trace in [true, false] {
        assert_eq!(
            dropped(&reads, trace),
            [(DropKind::Osc, b"\x1b]52;c;...\x07".to_vec())]
        );
        let mut tm = Term::new(100, 5, 40);
        for read in &reads {
            tm.process_device_rx(TextEncoding::Utf8, read, false, false, trace);
        }
        assert_eq!(tm.take_device_copy(), None);
        assert_eq!(tm.vt100_parser.screen().contents().trim(), "ok");
    }
}

/// MAX-264: every C1 control, U+0080 to U+009F, is one `C1` item: in UTF-8 none starts a
/// sequence (the 8-bit CSI, OSC, DCS are plain controls) and none is run.
/// How: the 32 C1 chars, each after an `x`, trace on and off
#[test]
fn every_c1_is_listed() {
    let read: String = (0x80..=0x9F_u32)
        .flat_map(|c| ['x', char::from_u32(c).unwrap()])
        .collect();
    for trace in [true, false] {
        let kinds: Vec<DropKind> = dropped(&[read.as_bytes()], trace)
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        assert_eq!(kinds, [DropKind::C1; 32], "{trace}");
    }
}

/// The screen's first row after `read`, fed as the device's, the groups marked
fn marked(read: &[u8], groups: &[UnhandledGroup], trace: bool) -> String {
    let mut tm = Term::new(100, 3, 40);
    tm.collect_dropped(true, true);
    tm.mark_dropped(groups);
    tm.process_device_rx(TextEncoding::Utf8, read, false, false, trace);
    let row = tm
        .vt100_screen()
        .contents()
        .lines()
        .next()
        .unwrap_or("")
        .to_string();
    row.trim_end().to_string()
}

const ALL_GROUPS: [UnhandledGroup; 7] = [
    UnhandledGroup::Controls,
    UnhandledGroup::C1,
    UnhandledGroup::Escape,
    UnhandledGroup::Csi,
    UnhandledGroup::Osc,
    UnhandledGroup::Strings,
    UnhandledGroup::Shell,
];

/// MAX-253: each kind not handled gets its marker in the cell where it came, the rest of the
/// line after it: a control byte its control picture, the rest `◊`; the same with the byte
/// trace on and off.
/// How: one read per kind between `a` and `b`, every group marked
#[test]
fn unhandled_marked_in_place() {
    let cases: [(&[u8], &str); 10] = [
        (b"a\x00b", "a\u{2400}b"),
        (b"a\x01\x1fb", "a\u{2401}\u{241f}b"),
        (b"a\x7fb", "a\u{2421}b"),
        (b"a\x0eb", "a\u{240e}b"),
        (b"a\xc2\x85b", "a\u{25ca}b"),
        (b"a\x1b#3b", "a\u{25ca}b"),
        (b"a\x1b[5Wb", "a\u{25ca}b"),
        (b"a\x1b]52;c;?\x07b", "a\u{25ca}b"),
        (b"a\x1bPq\x1b\\b", "a\u{25ca}b"),
        (b"a\x1b]7;x\x07b", "a\u{25ca}b"),
    ];
    for trace in [true, false] {
        for (read, row) in cases {
            assert_eq!(marked(read, &ALL_GROUPS, trace), row, "{read:?} {trace}");
        }
    }
}

/// MAX-253: only the listed groups are marked; none, nothing; what is handled never is.
/// How: NUL and an unknown CSI with `controls` alone, `csi` alone, none; then text, colors,
/// a tab and an answered query with every group
#[test]
fn unhandled_marked_by_group() {
    let read = b"a\x00b\x1b[5Wc";
    assert_eq!(
        marked(read, &[UnhandledGroup::Controls], true),
        "a\u{2400}bc"
    );
    assert_eq!(marked(read, &[UnhandledGroup::Csi], true), "ab\u{25ca}c");
    assert_eq!(marked(read, &[], true), "abc");
    let handled = b"a\x1b[31mb\x1b[0mc\td\x1b[6n\x1b]0;t\x07e";
    assert_eq!(marked(handled, &ALL_GROUPS, true), "abc     de");
}

/// MAX-253: a marker after a style sequence or a cursor move is drawn at the cursor, and the
/// text after it follows it, the byte trace's guess dropped.
/// How: bold and an unknown SGR part between letters; a jump to column 5 then NUL
#[test]
fn unhandled_marker_moves_the_text() {
    for trace in [true, false] {
        assert_eq!(marked(b"a\x1b[1;9mbc", &ALL_GROUPS, trace), "a\u{25ca}bc");
        assert_eq!(
            marked(b"\x1b[1;5Hx\x00y", &ALL_GROUPS, trace),
            "    x\u{2400}y"
        );
    }
}

/// MAX-253: a restored session gets its markers again, its bytes replayed.
/// How: a restore holding NUL, every group marked
#[test]
fn unhandled_markers_restored() {
    let mut tm = Term::new(100, 3, 40);
    tm.collect_dropped(true, true);
    tm.mark_dropped(&ALL_GROUPS);
    tm.restore(TextEncoding::Utf8, &untimed(b"a\x00b\r\n"), "", false);
    let lines = tm.all_text_lines();
    assert!(lines.iter().any(|line| line == "a\u{2400}b"), "{lines:?}");
}

/// The links shown, each its URI and its cells as (screen row, columns)
fn shown_links(tm: &TerminalMode) -> Vec<(String, LinkCells)> {
    let shown = tm.shown_links();
    shown
        .into_iter()
        .map(|(link, cells)| (link.uri.clone(), cells))
        .collect()
}

/// A link to `uri` around `text`
fn osc8(uri: &str, text: &str) -> Vec<u8> {
    format!("\x1b]8;;{uri}\x07{text}\x1b]8;;\x07").into_bytes()
}

/// MAX-277: a link is shown on its cells while they show its text: the same text written
/// again keeps it, other text kills it. A link wrapped to the next row has cells on both, a
/// wide char takes two cells.
/// How: "ab" then a link "link"; the same line written again; then "LINK" over it. 10
/// columns: "12345678" then "abcdef". "a漢b"
#[test]
fn links_shown_while_their_text_is_there() {
    let mut tm = terminal_with(100, 4);
    let mut bytes = b"ab".to_vec();
    bytes.extend(osc8("http://a", "link"));
    tm.process_rx(TextEncoding::Utf8, &bytes);
    let link = ("http://a".to_string(), vec![(0, 2..6)]);
    assert_eq!(shown_links(&tm), std::slice::from_ref(&link));
    tm.process_rx(TextEncoding::Utf8, b"\rablink");
    assert_eq!(shown_links(&tm), [link]);
    tm.process_rx(TextEncoding::Utf8, b"\rabLINK");
    assert_eq!(shown_links(&tm), []);

    let mut tm = Term::new(100, 4, 10);
    let mut bytes = b"12345678".to_vec();
    bytes.extend(osc8("http://b", "abcdef"));
    tm.process_rx(TextEncoding::Utf8, &bytes);
    let cells = vec![(0, 8..10), (1, 0..4)];
    assert_eq!(shown_links(&tm), [("http://b".to_string(), cells)]);

    let mut tm = terminal_with(100, 4);
    tm.process_rx(TextEncoding::Utf8, &osc8("http://c", "a漢b"));
    assert_eq!(
        shown_links(&tm),
        [("http://c".to_string(), vec![(0, 0..4)])]
    );
}

/// MAX-277: a link follows its rows as they scroll: half of it gone above the screen, its
/// other half is shown; in the scrollback it shows when the view goes back up to it.
/// How: 2 rows of 4 columns, a link "abcdef" on both rows, then a line end: its "ef" on the
/// top row. Two more lines: none on the screen; vt100's view 3 rows up: both rows
#[test]
fn links_follow_their_rows() {
    let mut tm = Term::new(100, 2, 4);
    tm.process_rx(TextEncoding::Utf8, &osc8("http://a", "abcdef"));
    tm.process_rx(TextEncoding::Utf8, b"\r\nx");
    assert_eq!(
        shown_links(&tm),
        [("http://a".to_string(), vec![(0, 0..2)])]
    );

    tm.process_rx(TextEncoding::Utf8, b"\r\ny\r\nz");
    assert_eq!(shown_links(&tm), []);
    tm.vt100_parser.screen_mut().set_scrollback(3);
    let cells = vec![(0, 0..4), (1, 0..2)];
    assert_eq!(shown_links(&tm), [("http://a".to_string(), cells)]);
}

/// MAX-255: the device's bytes tell it's a shell by prompt marks, bracketed paste left on or a
/// query, the strongest kept: a weaker one later, bracketed paste turned off or a size report
/// queued by a resize don't lower it. Echoed and restored bytes don't count.
/// How: each sign on a fresh terminal, in order, then the ones that must not count
#[test]
fn shell_signal_from_device_bytes() {
    let device = |tm: &mut Term, bytes: &[u8]| {
        tm.process_device_rx(TextEncoding::Utf8, bytes, false, false, false);
    };
    let mut tm = terminal(5);
    device(&mut tm, b"plain text\r\n\x1b[1mbold\x1b[0m ");
    assert_eq!(tm.shell_signal(), None);
    device(&mut tm, b"\x1b]133;A\x07$ ");
    assert_eq!(tm.shell_signal(), Some(ShellSignal::PromptMarks));
    device(&mut tm, b"\x1b[?2004h$ ");
    assert_eq!(tm.shell_signal(), Some(ShellSignal::BracketedPaste));
    device(&mut tm, b"\x1b[?2004l\x1b]133;A\x07");
    assert_eq!(tm.shell_signal(), Some(ShellSignal::BracketedPaste));
    device(&mut tm, b"\x1b[6n");
    assert_eq!(tm.shell_signal(), Some(ShellSignal::Query));
    device(&mut tm, b"\x1b]133;A\x07");
    assert_eq!(tm.shell_signal(), Some(ShellSignal::Query));

    let mut own = terminal(5);
    own.echo(b"\x1b[?2004h\x1b]133;A\x07\x1b[5n");
    own.restore(
        TextEncoding::Utf8,
        &untimed(b"\x1b[?2004h\x1b]133;A\x07\x1b[5n"),
        "-- restored --",
        false,
    );
    assert_eq!(own.shell_signal(), None);
    device(&mut own, b"after the restore ");
    assert_eq!(own.shell_signal(), None);
}

/// MAX-283 (step 8): `screen` reads the live screen, plain or with its styles, whatever the
/// view scrolled back to, which stays scrolled; `cursor` is on the live screen too.
/// How: five lines on a three-row terminal, the view scrolled back two rows.
#[test]
fn live_screen_ignores_the_scroll_back() {
    let mut tm = terminal(3);
    tm.process_rx(
        TextEncoding::Utf8,
        b"one\r\ntwo\r\nthree\r\n\x1b[1mfour\x1b[0m\r\nfive",
    );
    tm.vt100_parser.screen_mut().set_scrollback(2);
    assert_eq!(tm.live_screen(false), "three\nfour\nfive");
    assert!(tm.live_screen(true).contains("\x1b[1mfour"));
    assert_eq!(tm.vt100_parser.screen().scrollback(), 2);
    assert_eq!(tm.cursor(), (2, 4, true));
    tm.process_rx(TextEncoding::Utf8, b"\x1b[?25l");
    assert_eq!(tm.cursor(), (2, 4, false));
}
