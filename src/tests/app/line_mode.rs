//! RX ingest: line splitting, EOL modes, history cap and known data-model bugs.

use super::*;
use crate::app::search::{SearchDirection, SearchModeKind};
use crate::app::types::LINE_MAX;
use crate::inputs::SearchModeAction;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn line_mode(max_lines: usize) -> LineMode {
    LineMode::new(max_lines, 1000)
}

/// Feeds `bytes` right after the bytes fed before, as the RX stream numbers them
fn feed(lm: &mut LineMode, add_lf: bool, encoding: TextEncoding, bytes: &[u8]) {
    lm.feed_rx(add_lf, encoding, lm.rx_end(), bytes);
}

fn texts(lm: &LineMode) -> Vec<&str> {
    lm.history().iter().map(|e| e.text.as_str()).collect()
}

/// CRLF and LF both commit a line, and the stored text keeps its EOL.
/// How: one chunk with two lines.
#[test]
fn crlf_line_is_committed_with_its_eol() {
    let mut lm = line_mode(10);
    feed(&mut lm, false, TextEncoding::Utf8, b"abc\r\ndef\n");
    assert_eq!(texts(&lm), ["abc\r\n", "def\n"]);
    assert!(lm.partial_rx().is_empty());
}

/// MAX-317 step 4: a line that never ends is cut at `LINE_MAX` bytes into lines of its own,
/// the line in progress never longer; a UTF-8 char at the cut isn't cut in two, and the next
/// LF ends the line in progress as before, a CRLF right at the cut too.
/// How: 1 MB with no LF in chunks, then `é` across the cut, then an LF; a line of
/// `LINE_MAX` and a CRLF; 256 KB of CRs.
#[test]
fn line_without_end_is_cut() {
    let mut lm = line_mode(100);
    for _ in 0..16 {
        feed(&mut lm, false, TextEncoding::Utf8, &[b'x'; 64 * 1024]);
        assert!(lm.partial_rx().len() <= LINE_MAX);
    }
    assert_eq!(lm.history().len(), 15);
    assert!(lm.history().iter().all(|e| e.text.len() == LINE_MAX));
    assert_eq!(lm.partial_rx().len(), LINE_MAX);

    let mut lm = line_mode(10);
    let mut bytes = vec![b'x'; LINE_MAX - 1];
    bytes.extend("é\n".as_bytes());
    feed(&mut lm, false, TextEncoding::Utf8, &bytes);
    assert_eq!(texts(&lm), [format!("{}é\n", "x".repeat(LINE_MAX - 1))]);

    let mut lm = line_mode(10);
    let mut bytes = vec![b'x'; LINE_MAX];
    bytes.extend("é\n".as_bytes());
    feed(&mut lm, false, TextEncoding::Utf8, &bytes);
    assert_eq!(texts(&lm), ["x".repeat(LINE_MAX), "é\n".to_string()]);

    // a line of exactly `LINE_MAX` keeps its CRLF; CRs without end are cut all the same
    let mut lm = line_mode(10);
    let mut bytes = vec![b'x'; LINE_MAX];
    bytes.extend(b"\r\n");
    feed(&mut lm, false, TextEncoding::Utf8, &bytes);
    assert_eq!(texts(&lm), [format!("{}\r\n", "x".repeat(LINE_MAX))]);
    feed(
        &mut lm,
        false,
        TextEncoding::Utf8,
        &vec![b'\r'; 4 * LINE_MAX],
    );
    assert!(lm.partial_rx().len() <= LINE_MAX);
}

/// A line split over two chunks is joined into one entry.
/// How: feeds "ab" then "c\n".
#[test]
fn line_split_across_chunks() {
    let mut lm = line_mode(10);
    feed(&mut lm, false, TextEncoding::Utf8, b"ab");
    assert_eq!(lm.partial_rx(), b"ab");
    feed(&mut lm, false, TextEncoding::Utf8, b"c\n");
    assert_eq!(texts(&lm), ["abc\n"]);
}

/// A lone CR restarts the line (progress-bar style).
/// How: "10%\r20%\n" keeps only the last part.
#[test]
fn lone_cr_overwrites_line_in_auto_mode() {
    let mut lm = line_mode(10);
    feed(
        &mut lm,
        false,
        TextEncoding::Utf8,
        b"progress 10%\rprogress 20%\n",
    );
    assert_eq!(texts(&lm), ["progress 20%\n"]);
}

/// MAX-181: with add LF a lone CR ends its line, with its bytes as received; the
/// device's CR LF stays one line, also split across two chunks.
/// How: "a\rb\n", then "c\r" and "\nd\n" fed apart.
#[test]
fn add_lf_ends_a_line_at_a_lone_cr() {
    let mut lm = line_mode(10);
    feed(&mut lm, true, TextEncoding::Utf8, b"a\rb\n");
    assert_eq!(texts(&lm), ["a\r", "b\n"]);
    feed(&mut lm, true, TextEncoding::Utf8, b"c\r");
    feed(&mut lm, true, TextEncoding::Utf8, b"\nd\n");
    assert_eq!(texts(&lm), ["a\r", "b\n", "c\r\n", "d\n"]);
}

/// History keeps only the newest max_lines entries.
/// How: three lines with a cap of 2.
#[test]
fn history_is_capped() {
    let mut lm = line_mode(2);
    feed(&mut lm, false, TextEncoding::Utf8, b"1\n2\n3\n");
    assert_eq!(texts(&lm), ["2\n", "3\n"]);
}

/// Search matches keep pointing at the same line when old lines are dropped (#19).
/// How: match on the newest line, push more lines, check the line the index points at.
#[test]
fn search_matches_follow_their_line_when_history_is_full() {
    let mut lm = line_mode(2);
    feed(&mut lm, false, TextEncoding::Utf8, b"a\ntarget\n");
    *lm.search_mut() = SearchState {
        active: true,
        query: Input::from("target"),
        ..Default::default()
    };
    lm.update_search_matches((LineDisplayMode::Pretty, RawSideView::Hex));
    assert_eq!(lm.search().matches[0].line_idx, 1);

    feed(&mut lm, false, TextEncoding::Utf8, b"other\n");
    let idx = lm.search().matches[0].line_idx;
    assert_eq!(lm.history()[idx].text, "target\n");

    // once its line is dropped too, the match is gone
    feed(&mut lm, false, TextEncoding::Utf8, b"more\n");
    assert!(lm.search().matches.is_empty());
}

/// The copy cursor stays on its line when old lines are dropped (#19).
/// How: cursor on "b", stream two lines into a 3-line history.
#[test]
fn copy_cursor_follows_its_line_when_history_is_full() {
    let mut lm = line_mode(3);
    feed(&mut lm, false, TextEncoding::Utf8, b"a\nb\nc\n");
    lm.copy_state.enter_at(1, 0);
    feed(&mut lm, false, TextEncoding::Utf8, b"d\n");
    assert_eq!(lm.history()[lm.copy_state().cursor.line_idx].text, "b\n");
}

/// MAX-164: a mark goes on the last line, or on the copy cursor's in copy mode; it follows its
/// line when old lines are dropped, goes with it, and clearing the history takes them all.
/// How: a 3-line history: a on "c" (last), b on "b" (copy cursor), then "d" and "e" streamed in,
/// then cleared.
#[test]
fn marks_follow_their_lines_and_go_with_them() {
    let mut lm = line_mode(3);
    assert_eq!(lm.add_mark('a'), None);
    feed(&mut lm, false, TextEncoding::Utf8, b"a\nb\nc\n");
    assert_eq!(lm.add_mark('a'), Some(2));
    assert_eq!(lm.add_mark('A'), None);
    lm.copy_state.enter_at(1, 3);
    assert_eq!(lm.add_mark('b'), Some(1));
    lm.copy_state.active = false;

    feed(&mut lm, false, TextEncoding::Utf8, b"d\n");
    assert_eq!(lm.history()[lm.marks().get('a').unwrap()].text, "c\n");
    assert_eq!(lm.history()[lm.marks().get('b').unwrap()].text, "b\n");
    feed(&mut lm, false, TextEncoding::Utf8, b"e\n");
    assert_eq!(lm.marks().sorted(), [('a', 0)]);

    assert_eq!(lm.remove_mark('a'), Some(0));
    lm.add_mark('c');
    lm.clear_history();
    assert!(lm.marks().sorted().is_empty());
}

/// MAX-290: a line's absolute number is the lines before it, dropped by the cap or cleared,
/// plus its index: it stays with the line, and is never given twice. `dropped_lines` keeps
/// counting the cap's drops only (`history-size`'s `dropped`).
/// How: a 3-line history fed 5 lines, cleared, then 2 more.
#[test]
fn lines_keep_their_absolute_number() {
    let mut lm = line_mode(3);
    feed(&mut lm, false, TextEncoding::Utf8, b"l0\nl1\nl2\nl3\nl4\n");
    assert_eq!(texts(&lm), ["l2\n", "l3\n", "l4\n"]);
    assert_eq!(lm.first_line(), 2);

    lm.clear_history();
    feed(&mut lm, false, TextEncoding::Utf8, b"l5\nl6\n");
    assert_eq!(texts(&lm), ["l5\n", "l6\n"]);
    assert_eq!(lm.first_line(), 5);
    assert_eq!(lm.dropped_lines(), 2);
}

/// A large configured history doesn't reserve memory up front (#21).
/// How: capacity of a fresh 100k-line LineMode.
#[test]
fn history_is_not_preallocated() {
    let lm = line_mode(100_000);
    assert!(lm.history().capacity() < 100_000);
    assert!(lm.local_send_history.capacity() < 100_000);
}

/// Sent lines are capped at the configured `send_history_size`, oldest dropped first (#21).
/// How: submits 8 lines with a cap of 3, checks size, oldest kept and history up.
#[test]
fn send_history_is_capped() {
    let mut lm = LineMode::new(10, 3);
    let settings = SettingsConfig::default();
    for i in 0..8 {
        lm.user_input = Input::from(format!("cmd {i}").as_str());
        lm.update_action_lineinput(&settings, LineInputAction::Submit);
    }
    let kept: Vec<&str> = lm.local_send_history.iter().map(String::as_str).collect();
    assert_eq!(kept, ["cmd 5", "cmd 6", "cmd 7"]);

    lm.history_up();
    assert_eq!(lm.input().value(), "cmd 7");
}

/// A send history size of 0 keeps nothing, and history up does nothing.
/// How: cap 0, one submit, then history up on an empty input.
#[test]
fn send_history_size_zero_keeps_nothing() {
    let mut lm = LineMode::new(10, 0);
    lm.user_input = Input::from("cmd");
    lm.update_action_lineinput(&SettingsConfig::default(), LineInputAction::Submit);
    assert!(lm.local_send_history.is_empty());
    lm.history_up();
    assert_eq!(lm.input().value(), "");
}

/// Local echo (`push_history`) rebases too, not only received chunks.
/// How: match on line 1 of a full history, then push one echoed line.
#[test]
fn push_history_rebases_line_refs() {
    let mut lm = line_mode(2);
    feed(&mut lm, false, TextEncoding::Utf8, b"a\ntarget\n");
    lm.copy_state.enter_at(1, 0);
    lm.push_history("echo".to_string());
    assert_eq!(lm.copy_state().cursor.line_idx, 0);
}

/// A Latin1 line keeps its decoded text and the byte received (#20).
/// How: E9 received in Latin1 is "é" as text and E9 on the wire.
#[test]
fn latin1_line_keeps_wire_bytes() {
    let mut lm = line_mode(10);
    feed(&mut lm, false, TextEncoding::Latin1, &[0xE9, b'\n']);
    assert_eq!(lm.history()[0].text, "é\n");
    assert_eq!(lm.history()[0].wire_bytes(), [0xE9, b'\n']);
}
/// A multi-line paste in the prompt acts like typing it: each line break submits, all
/// submitted lines go out in one write, and the text after the last break stays typed.
/// How: pastes "ls\r\npwd\nec" in a prompt that already holds "a".
#[test]
fn paste_submits_each_line_in_one_write() {
    let mut lm = line_mode(10);
    let settings = SettingsConfig::default();
    let eol = settings.line_mode.tx_eol.as_bytes();
    lm.update_action_lineinput(&settings, LineInputAction::Paste("a".to_string()));

    let effect = lm.update_action_lineinput(
        &settings,
        LineInputAction::Paste("ls\r\npwd\nec".to_string()),
    );
    let UpdateEffect::Transmit(bytes) = effect else {
        panic!("expected one transmit");
    };
    assert_eq!(bytes, [b"als", eol, b"pwd", eol].concat());
    assert_eq!(lm.input().value(), "ec");
}

/// Feeds one line received as `wire` (plus LF) with `encoding`
fn received(encoding: TextEncoding, wire: &[u8]) -> LineMode {
    let mut lm = line_mode(10);
    let mut line = wire.to_vec();
    line.push(b'\n');
    feed(&mut lm, false, encoding, &line);
    lm
}

/// The bytes raw yank and the raw panel get for an entry (`get_line_raw_bytes`) are the
/// bytes received, whatever the encoding (#20).
/// How: one byte that is not plain ASCII, received with each encoding.
#[test]
fn raw_bytes_of_entries_are_the_received_bytes() {
    let cases: [(TextEncoding, &[u8]); 5] = [
        (TextEncoding::Utf8, &[0xC3, 0xA9]),
        (TextEncoding::Latin1, &[0xE9]),
        (TextEncoding::Cp437, &[0x82]),
        (TextEncoding::Utf8, &[0xFF]),
        (TextEncoding::Ascii, &[0xE9]),
    ];
    for (encoding, wire) in cases {
        let lm = received(encoding, wire);
        let mut source = LineModeTextSource {
            history: &lm.local_history,
            partial: None,
            display_mode: LineDisplayMode::Pretty,
            raw_view: RawSideView::Hex,
            view_height: 10,
        };
        let mut expected = wire.to_vec();
        expected.push(b'\n');
        assert_eq!(
            source.get_line_raw_bytes(0),
            Some(expected),
            "{encoding:?} {wire:02X?}"
        );
    }
}

/// Yanking a Latin1 line in the Hex raw view gives the bytes received (#20).
/// How: select "xéy" received as 78 E9 79 and yank raw.
#[test]
fn raw_yank_gives_received_bytes() {
    let mut lm = received(TextEncoding::Latin1, b"x\xE9y");
    let mut settings = SettingsConfig::default();
    settings.raw_side.view = RawSideView::Hex;
    lm.copy_state.enter_at(0, 0);
    lm.handle_copy_action(CopyModeAction::Select, &settings);
    lm.handle_copy_action(CopyModeAction::EndOfLine, &settings);
    let yanked = lm.handle_copy_action(CopyModeAction::YankRaw, &settings);
    assert_eq!(yanked.as_deref(), Some("78 E9 79 0A"));
}

/// Raw search looks for the bytes received: a Latin1 "é" is found as E9, not as its
/// decoded C3 A9, and the match's column is the "é" in the text (#20).
/// How: raw searches for E9 and for C3 A9 on "xéy" received as 78 E9 79.
#[test]
fn raw_search_sees_received_bytes() {
    let mut lm = received(TextEncoding::Latin1, b"x\xE9y");
    let mut found = |query: &str| {
        lm.search_state = SearchState {
            active: true,
            query: Input::from(query),
            mode_kind: SearchModeKind::RawBytes,
            ..Default::default()
        };
        lm.update_search_matches((LineDisplayMode::Pretty, RawSideView::Hex));
        lm.search_state.matches.len()
    };
    assert_eq!(found("E9"), 1);
    assert_eq!(found("C3 A9"), 0);
    found("E9");
    let m = &lm.search_state.matches[0];
    assert_eq!((m.col_idx, m.byte_offset, m.byte_len), (1, 1, 1));
}

/// MAX-72: keys that only move the query cursor don't re-run the search, so the current
/// match and the view stay; a key that changes the query does re-run it.
/// How: two matches, Next, then Left and Right in the query; then a typed space.
#[test]
fn query_cursor_keys_keep_the_current_match() {
    let mut lm = line_mode(10);
    feed(&mut lm, false, TextEncoding::Utf8, b"hit a\nhit b\n");
    lm.search_state.active = true;
    lm.search_state.query = tui_input::Input::new("hit".to_string());
    lm.update_search_matches((LineDisplayMode::Pretty, RawSideView::Hex));
    lm.search_state.next_match();
    lm.search_state.target_jump = None;

    let press = |lm: &mut LineMode, code| {
        let key = KeyEvent::new(code, KeyModifiers::NONE);
        lm.handle_input_search(key, (LineDisplayMode::Pretty, RawSideView::Hex));
    };
    press(&mut lm, KeyCode::Left);
    assert_eq!(lm.search_state.current_match, 1);
    assert_eq!(lm.search_state.target_jump, None);

    press(&mut lm, KeyCode::Right);
    press(&mut lm, KeyCode::Char(' '));
    assert_eq!(lm.search_state.current_match, 0);
    assert!(lm.search_state.target_jump.is_some());
}

/// MAX-215: Next moves the copy cursor even out of copy mode; Confirm closes the bar,
/// keeps the matches and enters copy mode on the current match, without a selection;
/// Next and Previous do nothing once the bar is closed.
/// How: matches on lines 1 and 2, Next, Confirm, then Next and Previous.
#[test]
fn search_confirm_enters_copy_mode_on_the_match() {
    let mut lm = line_mode(10);
    let settings = SettingsConfig::default();
    feed(&mut lm, false, TextEncoding::Utf8, b"x\nhit one\nthe hit\n");
    lm.handle_search_action(SearchModeAction::Query("hit".to_string()), &settings);
    assert_eq!(lm.search_state.current_match_position(), Some((1, 0)));

    lm.handle_search_action(SearchModeAction::Next, &settings);
    assert!(!lm.copy_state.active);
    let cursor = &lm.copy_state.cursor;
    assert_eq!((cursor.line_idx, cursor.char_idx), (2, 4));

    lm.handle_search_action(SearchModeAction::Confirm, &settings);
    assert!(!lm.search_state.active);
    assert_eq!(lm.search_state.matches.len(), 2);
    assert!(lm.copy_state.active);
    assert_eq!(lm.copy_state.selection_anchor, None);
    let cursor = &lm.copy_state.cursor;
    assert_eq!((cursor.line_idx, cursor.char_idx), (2, 4));

    lm.handle_search_action(SearchModeAction::Next, &settings);
    lm.handle_search_action(SearchModeAction::Previous, &settings);
    assert_eq!(lm.search_state.current_match, 1);
    let cursor = &lm.copy_state.cursor;
    assert_eq!((cursor.line_idx, cursor.char_idx), (2, 4));
}

/// MAX-215: Confirm without a match enters copy mode on the first line; from copy mode it
/// stays where it was, the selection kept.
/// How: a search for a missing text confirmed, out of copy mode then from copy mode on
/// line 1 with a selection.
#[test]
fn search_confirm_without_match() {
    let mut lm = line_mode(10);
    let settings = SettingsConfig::default();
    feed(&mut lm, false, TextEncoding::Utf8, b"a\nb\n");
    lm.handle_search_action(SearchModeAction::Query("zzz".to_string()), &settings);
    lm.handle_search_action(SearchModeAction::Confirm, &settings);
    assert!(lm.copy_state.active);
    let cursor = &lm.copy_state.cursor;
    assert_eq!((cursor.line_idx, cursor.char_idx), (0, 0));

    lm.copy_state.enter_at(1, 0);
    lm.copy_state.selection_anchor = Some(lm.copy_state.cursor);
    lm.handle_search_action(SearchModeAction::Query("zzz".to_string()), &settings);
    lm.handle_search_action(SearchModeAction::Confirm, &settings);
    assert!(lm.copy_state.active);
    assert!(lm.copy_state.selection_anchor.is_some());
    let cursor = &lm.copy_state.cursor;
    assert_eq!((cursor.line_idx, cursor.char_idx), (1, 0));
}

/// MAX-215: Cancel closes the bar and leaves copy mode as it was: cursor and selection.
/// How: copy mode on line 1 with a selection, a search with a match on line 0, Cancel.
#[test]
fn search_cancel_leaves_copy_mode_as_it_was() {
    let mut lm = line_mode(10);
    let settings = SettingsConfig::default();
    feed(&mut lm, false, TextEncoding::Utf8, b"hit\nb\n");
    lm.copy_state.enter_at(1, 0);
    lm.copy_state.selection_anchor = Some(lm.copy_state.cursor);

    lm.handle_search_action(SearchModeAction::Query("hit".to_string()), &settings);
    lm.handle_search_action(SearchModeAction::Cancel, &settings);
    assert!(!lm.search_state.active);
    assert!(lm.copy_state.active);
    assert!(lm.copy_state.selection_anchor.is_some());
    let cursor = &lm.copy_state.cursor;
    assert_eq!((cursor.line_idx, cursor.char_idx), (1, 0));
}

/// MAX-215: a backward start opens the bar on the newest match; the `search` command's
/// Query searches forward again.
/// How: matches on lines 0 and 2, Start backward with a typed query, then Query.
#[test]
fn search_backward_starts_on_the_newest_match() {
    let mut lm = line_mode(10);
    let settings = SettingsConfig::default();
    feed(&mut lm, false, TextEncoding::Utf8, b"hit\nb\nhit\n");
    lm.handle_search_action(
        SearchModeAction::Start(SearchDirection::Backward),
        &settings,
    );
    assert!(lm.search_state.active);
    paste_into_input(&mut lm.search_state.query, "hit");
    lm.update_search_matches((LineDisplayMode::Pretty, RawSideView::Hex));
    assert_eq!(lm.search_state.current_match_position(), Some((2, 0)));

    lm.handle_search_action(SearchModeAction::Query("hit".to_string()), &settings);
    assert_eq!(lm.search_state.direction, SearchDirection::Forward);
    assert_eq!(lm.search_state.current_match_position(), Some((0, 0)));
}

/// MAX-215: a search opened from copy mode moves the cursor to the match as the query
/// changes and keeps the selection; Esc brings the cursor back, Enter leaves it on the match.
/// How: copy mode on line 1 with a selection, `/` with "hit", Esc; again, Enter.
#[test]
fn search_from_copy_mode_moves_the_cursor() {
    let mut lm = line_mode(10);
    let settings = SettingsConfig::default();
    feed(&mut lm, false, TextEncoding::Utf8, b"hit\nb\nc hit\n");
    lm.copy_state.enter_at(1, 0);
    lm.copy_state.selection_anchor = Some(lm.copy_state.cursor);
    let cursor = |lm: &LineMode| (lm.copy_state.cursor.line_idx, lm.copy_state.cursor.char_idx);
    let search = |lm: &mut LineMode| {
        lm.handle_search_action(SearchModeAction::Start(SearchDirection::Forward), &settings);
        lm.handle_search_action(SearchModeAction::Paste("hit".to_string()), &settings);
    };

    search(&mut lm);
    assert_eq!(cursor(&lm), (2, 2));
    assert!(lm.copy_state.selection_anchor.is_some());
    lm.handle_search_action(SearchModeAction::Cancel, &settings);
    assert_eq!(cursor(&lm), (1, 0));
    assert!(lm.copy_state.active);

    lm.search_state.query = Input::default();
    search(&mut lm);
    lm.handle_search_action(SearchModeAction::Confirm, &settings);
    assert!(!lm.search_state.active);
    assert_eq!(cursor(&lm), (2, 2));
    assert!(lm.copy_state.selection_anchor.is_some());
    assert_eq!(lm.search_state.origin, None);
}

/// MAX-215: after Enter the matches stay shown in copy mode and `n` / `N` move the cursor
/// between them, the selection kept; leaving copy mode stops showing them, and `n` shows
/// them again. Esc in the bar doesn't keep them.
/// How: "hit" on lines 0, 2, 3, a forward search confirmed, n, N, a wrap, copy mode left.
#[test]
fn n_and_n_reverse_in_copy_mode() {
    let mut lm = line_mode(10);
    let settings = SettingsConfig::default();
    feed(&mut lm, false, TextEncoding::Utf8, b"hit\nb\nhit\nhit\n");
    let cursor = |lm: &LineMode| (lm.copy_state.cursor.line_idx, lm.copy_state.cursor.char_idx);
    lm.handle_search_action(SearchModeAction::Query("hit".to_string()), &settings);
    lm.handle_search_action(SearchModeAction::Confirm, &settings);
    assert!(lm.search_state.shows_matches());
    assert_eq!(cursor(&lm), (0, 0));
    lm.copy_state.selection_anchor = Some(lm.copy_state.cursor);

    assert_eq!(lm.repeat_search(false), Some(false));
    assert_eq!(cursor(&lm), (2, 0));
    assert_eq!(lm.repeat_search(true), Some(false));
    assert_eq!(cursor(&lm), (0, 0));
    assert_eq!(lm.repeat_search(true), Some(true));
    assert_eq!(cursor(&lm), (3, 0));
    assert!(lm.copy_state.selection_anchor.is_some());

    lm.handle_copy_action(CopyModeAction::Exit, &settings);
    assert!(!lm.search_state.shows_matches());
    lm.copy_state.enter_at(1, 0);
    assert_eq!(lm.repeat_search(false), Some(false));
    assert_eq!(cursor(&lm), (2, 0));
    assert!(lm.search_state.shows_matches());

    lm.handle_search_action(SearchModeAction::Start(SearchDirection::Forward), &settings);
    lm.handle_search_action(SearchModeAction::Cancel, &settings);
    assert!(!lm.search_state.shows_matches());
}

/// MAX-218: a search opened again starts empty, nothing lit; Enter on it searches the last
/// query from the cursor; Esc after typing another one goes back to the last, which `n`
/// goes on with.
/// How: "hit" on lines 0, 2, 3, `/hit` Enter, `/` Enter, `/zzz` Esc, then `n`.
#[test]
fn search_reopens_empty_with_the_last_query() {
    let mut lm = line_mode(10);
    let settings = SettingsConfig::default();
    feed(&mut lm, false, TextEncoding::Utf8, b"hit\nb\nhit\nhit\n");
    lm.copy_state.enter_at(0, 0);
    let cursor = |lm: &LineMode| lm.copy_state.cursor.line_idx;
    let open = |lm: &mut LineMode| {
        lm.handle_search_action(SearchModeAction::Start(SearchDirection::Forward), &settings);
    };

    open(&mut lm);
    lm.handle_search_action(SearchModeAction::Paste("hit".to_string()), &settings);
    lm.handle_search_action(SearchModeAction::Confirm, &settings);
    assert_eq!(cursor(&lm), 2);

    open(&mut lm);
    assert_eq!(lm.search_state.query_str(), "");
    assert_eq!(lm.search_state.last_query, "hit");
    assert!(!lm.search_state.shows_matches());
    lm.handle_search_action(SearchModeAction::Confirm, &settings);
    assert_eq!(lm.search_state.query_str(), "hit");
    assert_eq!(cursor(&lm), 3);

    open(&mut lm);
    lm.handle_search_action(SearchModeAction::Paste("zzz".to_string()), &settings);
    lm.handle_search_action(SearchModeAction::Cancel, &settings);
    assert_eq!(lm.search_state.query_str(), "hit");
    assert_eq!(cursor(&lm), 3);
    assert_eq!(lm.repeat_search(false), Some(true));
    assert_eq!(cursor(&lm), 0);
}

/// Copy mode with "first" ended and "prompt> ab" still arriving
fn copy_on_partial(settings: &SettingsConfig) -> LineMode {
    let mut lm = line_mode(10);
    feed(&mut lm, false, TextEncoding::Utf8, b"first\nprompt> ab");
    lm.handle_copy_action(CopyModeAction::Enter, settings);
    lm
}

/// MAX-250: the partial RX line is the line after the last entry in copy mode: copy mode
/// starts on it from the live view, the cursor goes back down onto it and a yank copies what
/// has arrived.
/// How: "prompt> ab" not ended, copy mode, MoveUp, MoveDown then JumpToBottom, select it
/// whole and yank.
#[test]
fn copy_cursor_reaches_the_partial_line() {
    let settings = SettingsConfig::default();
    let mut lm = copy_on_partial(&settings);
    assert_eq!(lm.copy_state.cursor.line_idx, 1);
    lm.handle_copy_action(CopyModeAction::MoveUp, &settings);
    assert_eq!(lm.copy_state.cursor.line_idx, 0);
    lm.handle_copy_action(CopyModeAction::MoveDown, &settings);
    assert_eq!(lm.copy_state.cursor.line_idx, 1);
    lm.handle_copy_action(CopyModeAction::JumpToTop, &settings);
    lm.handle_copy_action(CopyModeAction::JumpToBottom, &settings);
    assert_eq!(lm.copy_state.cursor.line_idx, 1);
    assert_eq!(lm.copy_line_text(&settings), "prompt> ab");

    lm.handle_copy_action(CopyModeAction::StartOfLine, &settings);
    lm.handle_copy_action(CopyModeAction::Select, &settings);
    lm.handle_copy_action(CopyModeAction::EndOfLine, &settings);
    let yanked = lm.handle_copy_action(CopyModeAction::Yank, &settings);
    assert_eq!(yanked.as_deref(), Some("prompt> ab"));
}

/// MAX-250: a raw yank of the partial line gives its bytes received so far.
/// How: select "prompt> ab" in the Hex raw view, yank raw.
#[test]
fn partial_line_raw_yank_gives_its_bytes() {
    let mut settings = SettingsConfig::default();
    settings.raw_side.view = RawSideView::Hex;
    let mut lm = copy_on_partial(&settings);
    lm.handle_copy_action(CopyModeAction::MoveDown, &settings);
    lm.handle_copy_action(CopyModeAction::Select, &settings);
    lm.handle_copy_action(CopyModeAction::EndOfLine, &settings);
    let yanked = lm.handle_copy_action(CopyModeAction::YankRaw, &settings);
    assert_eq!(yanked.as_deref(), Some("70 72 6F 6D 70 74 3E 20 61 62"));
}

/// MAX-250: a partial line not drawn is not a line for copy mode: `show_partial_rx` off,
/// or only blanks received so far.
/// How: copy mode starts on the last entry and MoveDown stays on it in both cases.
#[test]
fn hidden_partial_line_is_not_reachable() {
    let mut settings = SettingsConfig::default();
    settings.line_mode.show_partial_rx = false;
    let mut lm = copy_on_partial(&settings);
    assert_eq!(lm.copy_state.cursor.line_idx, 0);
    lm.handle_copy_action(CopyModeAction::MoveDown, &settings);
    assert_eq!(lm.copy_state.cursor.line_idx, 0);

    let settings = SettingsConfig::default();
    let mut lm = line_mode(10);
    feed(&mut lm, false, TextEncoding::Utf8, b"first\n  ");
    lm.handle_copy_action(CopyModeAction::Enter, &settings);
    lm.handle_copy_action(CopyModeAction::MoveDown, &settings);
    assert_eq!(lm.copy_state.cursor.line_idx, 0);
}

/// MAX-250: the partial line keeps its index once ended, so a selection on it stays on it
/// while bytes arrive and after its line end; a yank then has the whole line.
/// How: select from "prompt> ab"'s start, "cd" then "ef\n" arrive, yank to the line end.
#[test]
fn selection_on_partial_line_survives_its_line_end() {
    let settings = SettingsConfig::default();
    let mut lm = copy_on_partial(&settings);
    lm.handle_copy_action(CopyModeAction::MoveDown, &settings);
    lm.handle_copy_action(CopyModeAction::Select, &settings);
    feed(&mut lm, false, TextEncoding::Utf8, b"cd");
    feed(&mut lm, false, TextEncoding::Utf8, b"ef\n");
    assert_eq!(texts(&lm), ["first\n", "prompt> abcdef\n"]);
    assert_eq!(lm.copy_state.cursor.line_idx, 1);
    lm.handle_copy_action(CopyModeAction::EndOfLine, &settings);
    let yanked = lm.handle_copy_action(CopyModeAction::Yank, &settings);
    assert_eq!(yanked.as_deref(), Some("prompt> abcdef"));
}

/// MAX-250: a lone CR restarts the partial line (progress bar) under a selection ending past
/// its new end: the yank stops at the line's end.
/// How: select "progress 10%" whole, "\r2%" arrives, yank.
#[test]
fn partial_line_restarted_under_the_selection() {
    let settings = SettingsConfig::default();
    let mut lm = line_mode(10);
    feed(&mut lm, false, TextEncoding::Utf8, b"first\nprogress 10%");
    lm.handle_copy_action(CopyModeAction::Enter, &settings);
    lm.handle_copy_action(CopyModeAction::MoveDown, &settings);
    lm.handle_copy_action(CopyModeAction::Select, &settings);
    lm.handle_copy_action(CopyModeAction::EndOfLine, &settings);
    feed(&mut lm, false, TextEncoding::Utf8, b"\r2%");
    assert_eq!(lm.partial_rx(), b"2%");
    let yanked = lm.handle_copy_action(CopyModeAction::Yank, &settings);
    assert_eq!(yanked.as_deref(), Some("2%"));
}

/// MAX-250: the partial line ending with a full history drops the first entry: the cursor
/// and the selection move up with the lines and stay on it.
/// How: history capped at 2, select "ab" not ended, "c\n" arrives, yank to the line end.
#[test]
fn selection_on_partial_line_follows_an_eviction() {
    let settings = SettingsConfig::default();
    let mut lm = line_mode(2);
    feed(&mut lm, false, TextEncoding::Utf8, b"one\ntwo\nab");
    lm.handle_copy_action(CopyModeAction::Enter, &settings);
    lm.handle_copy_action(CopyModeAction::JumpToBottom, &settings);
    assert_eq!(lm.copy_state.cursor.line_idx, 2);
    lm.handle_copy_action(CopyModeAction::StartOfLine, &settings);
    lm.handle_copy_action(CopyModeAction::Select, &settings);
    feed(&mut lm, false, TextEncoding::Utf8, b"c\n");
    assert_eq!(texts(&lm), ["two\n", "abc\n"]);
    assert_eq!(lm.copy_state.cursor.line_idx, 1);
    lm.handle_copy_action(CopyModeAction::EndOfLine, &settings);
    let yanked = lm.handle_copy_action(CopyModeAction::Yank, &settings);
    assert_eq!(yanked.as_deref(), Some("abc"));
}

/// The RX offset past each line's last byte, and the line of each offset
fn ends(lm: &LineMode) -> Vec<u64> {
    lm.history().iter().map(|entry| entry.rx_end).collect()
}

fn lines_of(lm: &LineMode, offsets: std::ops::Range<u64>) -> Vec<Option<usize>> {
    offsets.map(|offset| lm.line_of_offset(offset)).collect()
}

/// MAX-297: a line ends past its last byte, the end of line included, whatever the chunks;
/// each received byte finds its line, one not received yet none.
/// How: "ab" then "c\nde\n" fed in two chunks.
#[test]
fn lines_end_at_their_rx_offset() {
    let mut lm = line_mode(10);
    feed(&mut lm, false, TextEncoding::Utf8, b"ab");
    feed(&mut lm, false, TextEncoding::Utf8, b"c\nde\n");
    assert_eq!(texts(&lm), ["abc\n", "de\n"]);
    assert_eq!(ends(&lm), [4, 7]);
    let (first, second) = (Some(0), Some(1));
    assert_eq!(
        lines_of(&lm, 0..8),
        [first, first, first, first, second, second, second, None]
    );
}

/// MAX-297: a line ended by a lone CR (add LF) ends after the CR, not after the byte that
/// showed it was lone; a CR then LF across two chunks is one end of line.
/// How: "a\rb\n" with add LF, then "c\r" and "\nd\n".
#[test]
fn lone_cr_line_ends_after_its_cr() {
    let mut lm = line_mode(10);
    feed(&mut lm, true, TextEncoding::Utf8, b"a\rb\n");
    feed(&mut lm, true, TextEncoding::Utf8, b"c\r");
    feed(&mut lm, true, TextEncoding::Utf8, b"\nd\n");
    assert_eq!(texts(&lm), ["a\r", "b\n", "c\r\n", "d\n"]);
    assert_eq!(ends(&lm), [2, 4, 7, 9]);
    assert_eq!(lm.line_of_offset(1), Some(0), "the CR");
    assert_eq!(lm.line_of_offset(2), Some(1), "the byte after it");
}

/// MAX-297: the partial line holds the bytes past the last line, at the index it keeps once
/// ended.
/// How: "x\nprom" fed, then "pt\n".
#[test]
fn partial_line_holds_the_bytes_past_the_last_line() {
    let mut lm = line_mode(10);
    feed(&mut lm, false, TextEncoding::Utf8, b"x\nprom");
    assert_eq!(lm.history().len(), 1);
    assert_eq!(
        lines_of(&lm, 2..7),
        [Some(1), Some(1), Some(1), Some(1), None]
    );
    feed(&mut lm, false, TextEncoding::Utf8, b"pt\n");
    assert_eq!(ends(&lm), [2, 9]);
    assert_eq!(lm.line_of_offset(2), Some(1));
}

/// MAX-297: a line sent while the prompt is still partial holds no byte: it takes the end of
/// the line before, and the prompt's bytes find the prompt's line, after it.
/// How: "a\nprompt> " fed, "ls" sent, the echo "ls\nout\n" fed.
#[test]
fn sent_line_holds_no_rx_byte() {
    let mut lm = line_mode(10);
    feed(&mut lm, false, TextEncoding::Utf8, b"a\nprompt> ");
    lm.push_history("ls".to_string());
    feed(&mut lm, false, TextEncoding::Utf8, b"ls\nout\n");
    assert_eq!(texts(&lm), ["a\n", "ls", "prompt> ls\n", "out\n"]);
    assert_eq!(ends(&lm), [2, 2, 13, 17]);
    let found = lines_of(&lm, 0..17);
    assert!(!found.contains(&Some(1)), "the sent line: {found:?}");
    assert_eq!(found[2], Some(2));
    assert_eq!(found[13], Some(3));
}

/// MAX-297: the bytes of a line dropped by the cap, or cleared, have no line any more; the
/// partial line after a clear still has its bytes.
/// How: history of 2 fed 3 lines, then a partial line, cleared, then a line more.
#[test]
fn dropped_and_cleared_lines_hold_no_offset() {
    let mut lm = line_mode(2);
    feed(&mut lm, false, TextEncoding::Utf8, b"a\nb\nc\nd");
    assert_eq!(texts(&lm), ["b\n", "c\n"]);
    assert_eq!(
        lines_of(&lm, 0..7),
        [None, None, Some(0), Some(0), Some(1), Some(1), Some(2)]
    );
    lm.clear_history();
    assert_eq!(
        lines_of(&lm, 0..7),
        [None; 6].into_iter().chain([Some(0)]).collect::<Vec<_>>()
    );
    feed(&mut lm, false, TextEncoding::Utf8, b"\n");
    assert_eq!(texts(&lm), ["d\n"]);
    assert_eq!(ends(&lm), [8]);
    assert_eq!(lm.line_of_offset(6), Some(0));
}

/// MAX-304: restored lines are in the RX stream (C1b): they hold their offsets as live ones,
/// the last one not ended included, and the live lines after them follow on.
/// How: two restored chunks from offset 0 (the last line not ended), then "live\n" at 15.
#[test]
fn restored_lines_hold_their_offsets() {
    let mut lm = line_mode(10);
    let chunks = [
        TimedChunk {
            bytes: b"old one\nold",
            time: None,
        },
        TimedChunk {
            bytes: b" two",
            time: None,
        },
    ];
    lm.restore_rx(false, TextEncoding::Utf8, 0, &chunks);
    lm.feed_rx(false, TextEncoding::Utf8, 15, b"live\n");
    assert_eq!(texts(&lm), ["old one\n", "old two", "live\n"]);
    assert_eq!(ends(&lm), [8, 15, 20]);
    let expected: Vec<_> = (0..21)
        .map(|offset| match offset {
            0..8 => Some(0),
            8..15 => Some(1),
            15..20 => Some(2),
            _ => None,
        })
        .collect();
    assert_eq!(lines_of(&lm, 0..21), expected);
    assert_eq!(lm.last_rx_byte(1), Some(14));
}

/// MAX-297: bytes line mode wasn't fed (another mode active alone) have no line, not the
/// next one fed; they go with the lines cleared before them.
/// How: "a\n" at 0, 5 bytes never fed, "b\n" at 7; then a clear.
#[test]
fn bytes_not_fed_hold_no_line() {
    let mut lm = line_mode(10);
    lm.feed_rx(false, TextEncoding::Utf8, 0, b"a\n");
    lm.feed_rx(false, TextEncoding::Utf8, 7, b"b\n");
    assert_eq!(ends(&lm), [2, 9]);
    assert_eq!(
        lines_of(&lm, 0..10),
        [
            Some(0),
            Some(0),
            None,
            None,
            None,
            None,
            None,
            Some(1),
            Some(1),
            None
        ]
    );
    lm.clear_history();
    assert!(lm.rx_gaps.is_empty());
}

/// MAX-303: line mode's row heights keep their own bookmark in the comments: each frame gets
/// the changes since the last one it drew, then nothing until something changes again. Frames
/// in terminal mode don't move it: back in line mode, the changes made meanwhile come at once.
/// How: a comment added, asked twice; two more added "while in terminal mode", asked once
#[test]
fn comment_changes_since_the_last_frame() {
    use crate::comments::{Changes, Comment, CommentSource, Comments};
    let comment = |anchor| {
        Comment::new(
            anchor,
            CommentSource::User,
            String::new(),
            Timestamp::UNIX_EPOCH,
        )
    };
    let mut lm = line_mode(10);
    let mut comments = Comments::default();
    comments.add(comment(4));
    assert_eq!(lm.comment_changes(&comments), Changes::Bytes(vec![4]));
    assert_eq!(lm.comment_changes(&comments), Changes::None);

    comments.add(comment(9));
    comments.add(comment(12));
    assert_eq!(lm.comment_changes(&comments), Changes::Bytes(vec![9, 12]));
}
