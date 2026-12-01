//! Word and char wrapping of styled lines into visual sub-lines.

use super::*;

type WrapFn = fn(Line<'static>, usize, usize, usize) -> Vec<VisualSubLine>;
const WRAPPERS: [(&str, WrapFn); 2] =
    [("words", wrap_line_by_words), ("chars", wrap_line_by_chars)];

fn line(parts: &[&str]) -> Line<'static> {
    Line::from(
        parts
            .iter()
            .map(|p| Span::raw(p.to_string()))
            .collect::<Vec<_>>(),
    )
}

fn sub_text(sub: &VisualSubLine) -> String {
    sub.spans.iter().map(|s| s.content.as_ref()).collect()
}

/// Wrapping never loses text, char counts add up, and the gutter is only on the first row.
/// How: both wrappers over several samples.
#[test]
fn wrap_preserves_text_and_char_counts() {
    let samples: [&[&str]; 4] = [
        &["│ ", "hello world foo bar"],
        &["│ ", "abcdefghijklmnopqrstuvwxyz"],
        &["│ ", "héllo ✓ wörld"],
        &["│ ", ""],
    ];
    for (name, wrap) in WRAPPERS {
        for parts in samples {
            let full: String = parts.concat();
            let subs = wrap(line(parts), 8, 2, 0);
            let joined: String = subs.iter().map(sub_text).collect();
            assert_eq!(joined, full, "{name} on {parts:?}");

            let counted: usize = subs
                .iter()
                .map(|s| s.gutter_chars + s.content_char_len)
                .sum();
            assert_eq!(counted, full.chars().count(), "{name} on {parts:?}");

            assert!(subs.iter().skip(1).all(|s| s.gutter_chars == 0), "{name}");
        }
    }
}

/// No row is wider than max_width, long words included (input without space runs).
/// How: checks visual_width on every row.
#[test]
fn wrap_respects_width_without_whitespace_runs() {
    for (name, wrap) in WRAPPERS {
        let subs = wrap(line(&["│ ", "hello world foo bar abcdefghijkl"]), 8, 2, 0);
        for sub in &subs {
            assert!(
                sub.visual_width <= 8,
                "{name}: {:?} is too wide",
                sub_text(sub)
            );
        }
    }
}

/// Word wrap breaks after the space; char wrap splits at the width.
/// How: exact rows for short inputs.
#[test]
fn wrap_breaks_at_words_and_chars() {
    let subs = wrap_line_by_words(line(&["hello world"]), 8, 0, 0);
    let texts: Vec<String> = subs.iter().map(sub_text).collect();
    assert_eq!(texts, ["hello ", "world"]);

    let subs = wrap_line_by_chars(line(&["abcdefghij"]), 4, 0, 0);
    let texts: Vec<String> = subs.iter().map(sub_text).collect();
    assert_eq!(texts, ["abcd", "efgh", "ij"]);
}

/// A word longer than the width is split over several rows (#26).
/// How: a 10-char word at width 4, then the same after a short word and a gutter.
#[test]
fn word_wrap_splits_long_word() {
    let subs = wrap_line_by_words(line(&["abcdefghij"]), 4, 0, 0);
    let texts: Vec<String> = subs.iter().map(sub_text).collect();
    assert_eq!(texts, ["abcd", "efgh", "ij"]);

    let subs = wrap_line_by_words(line(&["│ ", "hi abcdefghij"]), 6, 2, 0);
    let texts: Vec<String> = subs.iter().map(sub_text).collect();
    assert_eq!(texts, ["│ hi ", "abcdef", "ghij"]);
    assert_eq!(subs[0].gutter_chars, 2);
    assert_eq!(subs[0].content_char_len, 3);
}

/// A long word with wide chars breaks before a char that would overflow the row.
/// How: "日本語日本" (width 10) at width 5 gives rows of width 4, 4, 2.
#[test]
fn word_wrap_splits_long_word_with_wide_chars() {
    let subs = wrap_line_by_words(line(&["日本語日本"]), 5, 0, 0);
    let widths: Vec<usize> = subs.iter().map(|s| s.visual_width).collect();
    assert_eq!(widths, [4, 4, 2]);
}

/// A single char wider than max_width still lands on its own row (no infinite loop).
/// How: one double-width char at width 1.
#[test]
fn word_wrap_char_wider_than_width() {
    let subs = wrap_line_by_words(line(&["日日"]), 1, 0, 0);
    let texts: Vec<String> = subs.iter().map(sub_text).collect();
    assert_eq!(texts, ["日", "日"]);
}

/// Current behavior: a run of spaces can make a row wider than max_width. Not fixed because it
/// add a special case to check for something that is not visible (spaces) so out of screen
/// spaces are ok.
/// How: exact first row and its width.
#[test]
fn word_wrap_whitespace_run_can_exceed_width() {
    let subs = wrap_line_by_words(line(&["aaaa     b"]), 5, 0, 0);
    assert_eq!(sub_text(&subs[0]), "aaaa     ");
    assert_eq!(subs[0].visual_width, 9);
}

/// Char wrap counts double-width chars as width 2.
/// How: CJK text at width 5.
#[test]
fn char_wrap_handles_wide_chars() {
    // each '✓' is width 1, each '日' is width 2
    let subs = wrap_line_by_chars(line(&["日本語"]), 5, 0, 0);
    let texts: Vec<String> = subs.iter().map(sub_text).collect();
    assert_eq!(texts, ["日本", "語"]);
    assert_eq!(subs[0].visual_width, 4);
}

/// Rows after the first leave room for the wrap indent (#30).
/// How: a 10-char word at width 6 with a 2-wide indent: 6 chars, then 4 per row.
#[test]
fn wrap_continuation_rows_leave_room_for_indent() {
    for (name, wrap) in WRAPPERS {
        let subs = wrap(line(&["abcdefghij"]), 6, 0, 2);
        let texts: Vec<String> = subs.iter().map(sub_text).collect();
        assert_eq!(texts, ["abcdef", "ghij"], "{name}");
    }
}

/// An indent as wide as the view still makes progress, one char per row.
/// How: indent 4 at width 4.
#[test]
fn wrap_indent_as_wide_as_view_still_progresses() {
    for (name, wrap) in WRAPPERS {
        let subs = wrap(line(&["abcdef"]), 4, 0, 4);
        let texts: Vec<String> = subs.iter().map(sub_text).collect();
        assert_eq!(texts, ["abcd", "e", "f"], "{name}");
    }
}

/// End to end: no visual row (indent included) is wider than the view, and no char is lost.
/// How: the case seen in the app, a 150-char word in a 59-col view, both wrap modes.
#[test]
fn prepared_layout_rows_fit_view_with_indent() {
    let theme = ThemeConfig::default();
    let word = "0123456789".repeat(15);
    for wrap_mode in [WrapMode::Word, WrapMode::Char] {
        let mut settings = SettingsConfig::default();
        settings.line_mode.prefix_place = crate::configs::settings::PrefixPlace::Inset;
        settings.line_mode.wrap_mode = wrap_mode;
        let prefix = settings.line_prefixes().line.to_string();
        let indent = settings.line_prefixes().indent.to_string();

        let input = line(&[prefix.as_str(), word.as_str()]);
        let layout = prepare_view_layout(vec![input], &settings, &theme, 59);

        let mut content = String::new();
        for (row_idx, row) in layout.visual_lines.iter().enumerate() {
            assert!(
                row.width() <= 59,
                "{wrap_mode:?} row {row_idx} is {}",
                row.width()
            );
            let text: String = row.spans.iter().map(|s| s.content.as_ref()).collect();
            let skip = if row_idx == 0 { &prefix } else { &indent };
            content.push_str(text.strip_prefix(skip.as_str()).unwrap());
        }
        assert_eq!(content, word, "{wrap_mode:?}");
    }
}

/// Width 0 returns the whole line as a single sub-line.
/// How: checks gutter and content counts.
#[test]
fn zero_width_returns_single_sub_line() {
    for (name, wrap) in WRAPPERS {
        let subs = wrap(line(&["│ ", "hello"]), 0, 2, 0);
        assert_eq!(subs.len(), 1, "{name}");
        assert_eq!(subs[0].gutter_chars, 2, "{name}");
        assert_eq!(subs[0].content_char_len, 5, "{name}");
    }
}

/// An empty line still produces one (empty) sub-line.
/// How: both wrappers on an empty line.
#[test]
fn empty_line_gives_one_empty_sub_line() {
    for (name, wrap) in WRAPPERS {
        let subs = wrap(Line::default(), 10, 0, 0);
        assert_eq!(subs.len(), 1, "{name}");
        assert_eq!(subs[0].content_char_len, 0, "{name}");
    }
}

/// Lines laid out one at a time then joined give the layout of all of them at once (#5a).
/// How: wrapped, multi-row and empty lines, word wrap with an indent prefix and timestamps.
#[test]
fn concat_of_single_layouts_matches_one_layout() {
    let theme = ThemeConfig::default();
    let mut settings = SettingsConfig::default();
    settings.show_timestamps = true;
    settings.line_mode.wrap_indent = PrefixWrapBehavior::Prefix;
    let lines = [
        line(&["short"]),
        line(&[
            "a much longer line that wraps ",
            "over several rows ",
            "of the view",
        ]),
        line(&[""]),
        line(&["mid ", "sized line"]),
    ];
    let all = prepare_view_layout(lines.to_vec(), &settings, &theme, 16);
    let joined = PreparedLayout::concat(
        lines
            .iter()
            .map(|l| prepare_view_layout(vec![l.clone()], &settings, &theme, 16)),
    );
    assert_eq!(joined.visual_lines, all.visual_lines);
    assert_eq!(joined.max_line_width, all.max_line_width);
    assert_eq!(joined.line_layouts.len(), all.line_layouts.len());
    for (j, a) in joined.line_layouts.iter().zip(&all.line_layouts) {
        assert_eq!(j.visual_row_start, a.visual_row_start);
        let chars = |l: &LogicalLineLayout| -> Vec<usize> {
            l.sub_lines.iter().map(|s| s.content_char_len).collect()
        };
        assert_eq!(chars(j), chars(a));
    }
}

/// Every row of a laid out line as `gutter|content chars|width|text` (spaces as `·`).
fn rows_of(layout: &PreparedLayout) -> Vec<String> {
    layout
        .line_layouts
        .iter()
        .flat_map(|line| &line.sub_lines)
        .map(|sub| {
            let text: String = sub.spans.iter().map(|s| s.content.as_ref()).collect();
            format!(
                "{}|{}|{}|{}",
                sub.gutter_chars,
                sub.content_char_len,
                sub.visual_width,
                text.replace(' ', "·")
            )
        })
        .collect()
}

/// Golden rows of the word wrap, captured before it stopped copying spans (#5c): byte modes
/// (2 borrowed spans per byte), a gutter (timestamp + prefix) and an indent prefix, a byte
/// wider than the row (split char by char), and a Pretty line whose owned spans are split.
/// How: real entries through `history_entry_to_line` then `prepare_view_layout`.
#[test]
fn word_wrap_golden_rows() {
    use crate::{
        app::types::LogEntry,
        configs::{LineDisplayMode, TextEncoding},
        ui::lines::history_entry_to_line,
    };
    let theme = ThemeConfig::default();
    let laid_out = |mode, wire: &[u8], width, timestamps, indent| {
        let mut settings = SettingsConfig::default();
        // the goldens were written with 2-column "│ " prefixes: the timestamp bar then a
        // blank, or the whole prefix without timestamps
        let pad = if timestamps { " " } else { "│ " };
        settings.line_mode.prefix_place = crate::configs::settings::PrefixPlace::Inset;
        settings.line_mode.inset_prefix = crate::configs::settings::InsetPrefix {
            line: String::from(pad),
            wrap: String::from(pad),
            partial: String::from(pad),
        };
        settings.line_mode.display_mode = mode;
        settings.show_timestamps = timestamps;
        settings.timestamp_format = String::from("%M:%S");
        settings.line_mode.wrap_indent = indent;
        let wall = jiff::civil::date(2026, 10, 24).at(12, 34, 56, 0);
        let time = crate::clock::from_local(wall).unwrap();
        let entry = LogEntry::received(TextEncoding::Utf8.decode(wire), wire, Some(time));
        let prefix = settings.line_prefixes().line.to_string();
        let line = history_entry_to_line(&entry, &settings, &[], &[], None, &theme, &prefix);
        rows_of(&prepare_view_layout(vec![line], &settings, &theme, width))
    };
    use LineDisplayMode::{Binary, Hex, Octal, Pretty};
    use PrefixWrapBehavior::{None as NoIndent, Prefix};
    let cases = [
        laid_out(Hex, b"Hello World!", 20, false, NoIndent),
        laid_out(Hex, b"Hello World!", 24, true, Prefix),
        laid_out(Octal, b"abcdefgh", 18, false, Prefix),
        laid_out(Binary, b"AB\r\n", 12, false, NoIndent),
        laid_out(Binary, b"AB", 6, false, NoIndent),
        laid_out(
            Pretty,
            b"hello \x1b[31mwonderful world\x1b[0m, again",
            10,
            false,
            Prefix,
        ),
    ];
    let expected: [&[&str]; 6] = [
        &["2|18|20|│·48·65·6C·6C·6F·20·", "0|17|17|57·6F·72·6C·64·21"],
        // the trailing separator is kept even past the width (ratatui cuts it when drawing)
        &[
            "16|9|25|34:56│·48·65·6C·6C·6F·20·",
            "0|17|17|57·6F·72·6C·64·21",
        ],
        &["2|16|18|│·141·142·143·144·", "0|15|15|145·146·147·150"],
        &[
            "2|9|11|│·01000001·",
            "0|9|9|01000010·",
            "0|9|9|00001101·",
            "0|8|8|00001010",
        ],
        // a byte wider than the row is split char by char
        &[
            "2|0|2|│·",
            "0|6|6|010000",
            "0|3|3|01·",
            "0|6|6|010000",
            "0|2|2|10",
        ],
        // owned spans split: a word wider than a continuation row (10 - 2 indent) is cut
        &[
            "2|6|8|│·hello·",
            "0|8|8|wonderfu",
            "0|9|9|l·world,·",
            "0|5|5|again",
        ],
    ];
    for (rows, expected) in cases.iter().zip(expected) {
        assert_eq!(rows, expected);
    }
}

/// MAX-272: a text line counted one row without its layout is one row once laid out: the
/// shortcut never says one row for a line that wraps.
/// How: plain lines (empty, words, trailing spaces, line ends), lines with a tab, escape codes,
/// a CR or a control char, and one it must leave to the layout (accents) in Pretty / Clean /
/// Raw, with and without timestamps
/// and an indent prefix, word and char wrap, at widths 4-90: count vs `prepare_view_layout`.
#[test]
fn plain_line_rows_match_the_wrap() {
    use crate::{app::types::LogEntry, configs::LineDisplayMode, ui::lines::history_entry_to_line};
    let theme = ThemeConfig::default();
    let texts = [
        "",
        "a",
        "hello world",
        "I (1234) app: sensor reading 42 temp=21.5 hum=40",
        "trailing spaces   ",
        "ends with a line end\r\n",
        "a-very-long-word-without-any-space-at-all-that-must-be-cut-somewhere",
        "tab\there",
        "\x1b[0;32mI (1234) app: a colored log line\x1b[0m",
        "\x1b[2Kerased, then \x1b[1mbold\x1b[0m text",
        "progress 10%\rprogress 20%",
        "bell\x07 inside",
        "accentué",
    ];
    let mut counted = 0;
    for mode in [
        LineDisplayMode::Pretty,
        LineDisplayMode::Clean,
        LineDisplayMode::Raw,
    ] {
        for wrap in [WrapMode::Word, WrapMode::Char] {
            for timestamps in [false, true] {
                for indent in [PrefixWrapBehavior::None, PrefixWrapBehavior::Prefix] {
                    let mut settings = SettingsConfig::default();
                    settings.line_mode.prefix_place = crate::configs::settings::PrefixPlace::Inset;
                    settings.line_mode.display_mode = mode;
                    settings.line_mode.wrap_mode = wrap;
                    settings.show_timestamps = timestamps;
                    settings.line_mode.wrap_indent = indent;
                    let prefix = settings.line_prefixes().line.to_string();
                    let gutter = settings.line_gutter_width();
                    for text in texts {
                        let entry = LogEntry::received(
                            text.to_string(),
                            text.as_bytes(),
                            Some(jiff::Timestamp::now()),
                        );
                        let line = history_entry_to_line(
                            &entry,
                            &settings,
                            &[],
                            &[],
                            None,
                            &theme,
                            &prefix,
                        );
                        for width in 4..=90 {
                            let Some(rows) = plain_line_rows(text, mode, width, gutter) else {
                                continue;
                            };
                            let layout =
                                prepare_view_layout(vec![line.clone()], &settings, &theme, width);
                            let context = format!(
                                "{mode:?} {wrap:?} ts {timestamps} {indent:?} {text:?} width {width}"
                            );
                            assert_eq!(rows, layout.visual_lines.len(), "{context}");
                            counted += 1;
                        }
                    }
                }
            }
        }
    }
    // the plain lines that fit are counted
    assert!(counted > 3000, "{counted}");
    // a tab counts as the spaces it shows, up to column 8; a non-ASCII char is left to the
    // layout, even when short
    assert_eq!(
        plain_line_rows("tab\there", LineDisplayMode::Pretty, 12, 0),
        Some(1)
    );
    assert_eq!(
        plain_line_rows("tab\there", LineDisplayMode::Pretty, 11, 0),
        None
    );
    assert_eq!(
        plain_line_rows("accentué", LineDisplayMode::Pretty, 90, 0),
        None
    );
    // a colored line counts by its shown text, in Pretty and Clean but not Raw
    let colored = "\x1b[0;32mI (1) ok\x1b[0m";
    assert_eq!(
        plain_line_rows(colored, LineDisplayMode::Pretty, 8, 0),
        Some(1)
    );
    assert_eq!(plain_line_rows(colored, LineDisplayMode::Clean, 7, 0), None);
    assert_eq!(plain_line_rows(colored, LineDisplayMode::Raw, 90, 0), None);
    assert_eq!(plain_line_rows("line\r", LineDisplayMode::Raw, 90, 0), None);
}

/// The arithmetic row count of byte mode lines equals the rows the word wrap makes, when it
/// gives a count (#5d).
/// How: generated lines (0-60 bytes) in Hex / Octal / Binary, with and without timestamps
/// and an indent prefix, at widths 4-90: count vs `prepare_view_layout` rows.
#[test]
fn byte_mode_rows_match_the_word_wrap() {
    use crate::{
        app::types::LogEntry,
        configs::{LineDisplayMode, TextEncoding},
        ui::lines::history_entry_to_line,
    };
    let theme = ThemeConfig::default();
    let mut counted = 0;
    for (mode, digits) in [
        (LineDisplayMode::Hex, 2),
        (LineDisplayMode::Octal, 3),
        (LineDisplayMode::Binary, 8),
    ] {
        for timestamps in [false, true] {
            for indent in [PrefixWrapBehavior::None, PrefixWrapBehavior::Prefix] {
                let mut settings = SettingsConfig::default();
                settings.line_mode.prefix_place = crate::configs::settings::PrefixPlace::Inset;
                settings.line_mode.display_mode = mode;
                settings.show_timestamps = timestamps;
                settings.line_mode.wrap_indent = indent;
                let prefix = settings.line_prefixes().line.to_string();
                let gutter = settings.line_gutter_width();
                let indent_width = continuation_indent(&settings).width();
                for len in [0, 1, 2, 5, 13, 31, 60] {
                    let wire: Vec<u8> = (0..len as u8).map(|b| b'A' + b % 26).collect();
                    let entry = LogEntry::received(
                        TextEncoding::Utf8.decode(&wire),
                        &wire,
                        Some(jiff::Timestamp::now()),
                    );
                    let line =
                        history_entry_to_line(&entry, &settings, &[], &[], None, &theme, &prefix);
                    for width in 4..=90 {
                        let Some(rows) = byte_mode_rows(len, digits, width, gutter, indent_width)
                        else {
                            continue;
                        };
                        let layout =
                            prepare_view_layout(vec![line.clone()], &settings, &theme, width);
                        let context = format!(
                            "{mode:?} ts {timestamps} {indent:?} {len} bytes width {width}"
                        );
                        assert_eq!(rows, layout.visual_lines.len(), "{context}");
                        counted += 1;
                    }
                }
            }
        }
    }
    // most cases are counted, the fallback is only for rows too narrow
    assert!(counted > 3000, "{counted}");
}

// ---- MAX-297: terminal mode's view with comment rows ----

use TermRow::Device;

/// Comment row `row` under world line `line`
fn comment(line: usize, row: usize) -> TermRow {
    TermRow::Comment { line, row }
}

/// The comment rows of each line listed, none for the others
fn counts(list: &'static [(usize, usize)]) -> impl Fn(usize) -> usize {
    move |line| {
        (list.iter())
            .find(|&&(at, _)| at == line)
            .map_or(0, |&(_, count)| count)
    }
}

/// The rows of `lay_out`
fn laid(
    bottom: usize,
    height: usize,
    lines: usize,
    list: &'static [(usize, usize)],
) -> Vec<TermRow> {
    TermLayout::lay_out(bottom, height, lines, counts(list))
        .rows()
        .to_vec()
}

/// MAX-297: without comments the layout is the view as it was: `height` lines ending on the
/// bottom one, a line's row its distance from the top; the scroll helpers give today's
/// bottoms. Fewer lines than rows: all of them.
/// How: 50 lines, 10 rows, bottom 49; then 3 lines
#[test]
fn term_layout_without_comments_is_the_view() {
    let none = counts(&[]);
    let layout = TermLayout::lay_out(49, 10, 50, &none);
    assert_eq!(layout.rows(), (40..50).map(Device).collect::<Vec<_>>());
    assert_eq!(layout.lines(), (40, 49));
    assert_eq!(layout.device_rows(), 10);
    assert_eq!(layout.screen_row_of(45), Some(5));
    assert_eq!(layout.screen_row_of(39), None);
    assert_eq!(layout.row(9), Some(Device(49)));
    assert_eq!(layout.row(10), None);
    assert_eq!(TermLayout::bottom_for_top(40, 10, 50, &none), 49);
    // 5 rows above it, as `rows_below_middle` centers
    assert_eq!(TermLayout::bottom_for_middle(45, 10, 50, &none), 49);
    assert_eq!(TermLayout::bottom_for_middle(45, 9, 50, &none), 49);

    assert_eq!(laid(2, 10, 3, &[]), [Device(0), Device(1), Device(2)]);
    assert!(laid(0, 10, 0, &[]).is_empty());
}

/// MAX-297: comment rows go under their line and push the lines above out at the top, the
/// bottom line staying last; the bottom line's own comments go under it, as many as fit with
/// it; the top cut can fall inside a comment's rows, its line then not shown.
/// How: 50 lines, bottom 49: 3 rows on line 45 in 10 rows; 3 rows on line 49; 20 on line 49
/// in 5 rows; 6 on line 48 in 5 rows
#[test]
fn term_layout_comment_rows_under_their_line() {
    let layout = TermLayout::lay_out(49, 10, 50, counts(&[(45, 3)]));
    let mut expected: Vec<TermRow> = (43..=45).map(Device).collect();
    expected.extend((0..3).map(|row| comment(45, row)));
    expected.extend((46..=49).map(Device));
    assert_eq!(layout.rows(), expected);
    assert_eq!(layout.lines(), (43, 49));
    assert_eq!(layout.device_rows(), 7);
    assert_eq!(layout.screen_row_of(46), Some(6));
    assert_eq!(layout.row(4), Some(comment(45, 1)));

    let mut expected: Vec<TermRow> = (43..=49).map(Device).collect();
    expected.extend((0..3).map(|row| comment(49, row)));
    assert_eq!(laid(49, 10, 50, &[(49, 3)]), expected);

    let mut expected = vec![Device(49)];
    expected.extend((0..4).map(|row| comment(49, row)));
    assert_eq!(laid(49, 5, 50, &[(49, 20)]), expected, "the line kept");

    let layout = TermLayout::lay_out(49, 5, 50, counts(&[(48, 6)]));
    let mut expected: Vec<TermRow> = (2..6).map(|row| comment(48, row)).collect();
    expected.push(Device(49));
    assert_eq!(layout.rows(), expected);
    assert_eq!(layout.screen_row_of(48), None);
    assert_eq!(layout.lines(), (49, 49));
}

/// MAX-297: at the top of the history, comments leave room the lines under the bottom one
/// fill, so line 0 stays on the first row; the view with line 0 on top ends higher.
/// How: 20 lines, 10 rows, 3 rows on line 2, bottom 5; 50 lines, 4 rows on line 3
#[test]
fn term_layout_top_of_the_history() {
    let mut expected: Vec<TermRow> = (0..=2).map(Device).collect();
    expected.extend((0..3).map(|row| comment(2, row)));
    expected.extend((3..=6).map(Device));
    assert_eq!(laid(5, 10, 20, &[(2, 3)]), expected);

    // the view with line 0 on top ends on line 5, not 9
    let rows = counts(&[(3, 4)]);
    assert_eq!(TermLayout::bottom_for_top(0, 10, 50, &rows), 5);
    let layout = TermLayout::lay_out(5, 10, 50, &rows);
    assert_eq!(layout.lines(), (0, 5));
}

/// MAX-297: the bottom line for a view starting on a line, or centered on one, counts the
/// comments between: laid out from it, the line is the top's first device row, or has `h / 2`
/// rows above it. A line whose comments don't fit stays out, and the top line is then lower
/// than the first row; a centered line with comments under it sits on the middle row too, one
/// with more comments than the half below is the bottom line.
/// How: 50 lines, 10 rows: top 40 with 3 rows on 42; top 40 with 5 rows on 45; centered 45
/// with 2 rows on 46; centered 45 with 8 rows of its own
#[test]
fn term_layout_bottoms_for_a_top_or_a_middle() {
    let rows = counts(&[(42, 3)]);
    let bottom = TermLayout::bottom_for_top(40, 10, 50, &rows);
    assert_eq!(bottom, 46);
    let layout = TermLayout::lay_out(bottom, 10, 50, &rows);
    assert_eq!(layout.screen_row_of(40), Some(0));

    let rows = counts(&[(45, 5)]);
    let bottom = TermLayout::bottom_for_top(40, 10, 50, &rows);
    assert_eq!(bottom, 44, "line 45 and its 5 rows don't fit");
    let layout = TermLayout::lay_out(bottom, 10, 50, &rows);
    assert_eq!(layout.screen_row_of(40), Some(5));

    let rows = counts(&[(46, 2)]);
    let bottom = TermLayout::bottom_for_middle(45, 10, 50, &rows);
    assert_eq!(bottom, 47);
    let layout = TermLayout::lay_out(bottom, 10, 50, &rows);
    assert_eq!(layout.screen_row_of(45), Some(5));

    let rows = counts(&[(45, 8)]);
    assert_eq!(TermLayout::bottom_for_middle(45, 10, 50, &rows), 45);
    let layout = TermLayout::lay_out(45, 10, 50, &rows);
    assert_eq!(layout.screen_row_of(45), Some(1));
    assert_eq!(
        TermLayout::bottom_for_middle(48, 10, 50, counts(&[])),
        49,
        "clamped"
    );
}

/// Blank rows first: a view filled from its top line keeps its lines where they are and
/// pushes the lines under a comment down; the last line's comment rows are cut at the bottom,
/// their first rows kept; without comments it's the grid's view from that line.
/// How: 50 lines, 10 rows: from 38 (blank rows past 40 are lines 41..47); 3 rows under 39; 3
/// rows under 46, cut after 1; no comments; 3 lines only; none
#[test]
fn term_layout_filled_from_the_top() {
    let from_top = |top, lines, list: &'static [(usize, usize)]| {
        TermLayout::from_top(top, 10, lines, counts(list))
            .rows()
            .to_vec()
    };
    let mut expected: Vec<TermRow> = vec![Device(38), Device(39)];
    expected.extend((0..3).map(|row| comment(39, row)));
    expected.extend((40..=44).map(Device));
    assert_eq!(from_top(38, 50, &[(39, 3)]), expected, "lines pushed down");

    let mut expected: Vec<TermRow> = (37..=46).map(Device).collect();
    expected.truncate(10);
    assert_eq!(from_top(37, 50, &[]), expected);

    let mut expected: Vec<TermRow> = (38..=46).map(Device).collect();
    expected.push(comment(46, 0));
    assert_eq!(from_top(38, 50, &[(46, 3)]), expected, "cut at the bottom");

    assert_eq!(from_top(0, 3, &[]), [Device(0), Device(1), Device(2)]);
    assert!(from_top(0, 0, &[]).is_empty());
}

/// Blank rows first: the views filled from the top last while the lines down to the content's
/// last one leave a blank row with their comments (a view they fill exactly is the first one
/// ending on that line); without comments, one per blank row; it stops at line 0; none when the
/// first view already can't show the last line, or just fills.
/// How: 10 rows, last line 40, view from 38: 4 comment rows under 37 (the doc's example), no
/// comments; from 2 with the last line 4; from 38 with 9 rows under 39; a top past the last
#[test]
fn term_layout_top_steps() {
    assert_eq!(TermLayout::top_steps(38, 40, 10, counts(&[(37, 4)])), 3);
    // 7 blank rows: the views from 38 down to 32, the one from 31 filling the view
    assert_eq!(TermLayout::top_steps(38, 40, 10, counts(&[])), 7);
    assert_eq!(
        TermLayout::top_steps(31, 40, 10, counts(&[])),
        0,
        "a full screen"
    );
    // from 2, 1, 0: the history's top
    assert_eq!(TermLayout::top_steps(2, 4, 10, counts(&[])), 3);
    assert_eq!(TermLayout::top_steps(38, 40, 10, counts(&[(39, 9)])), 0);
    assert_eq!(TermLayout::top_steps(41, 40, 10, counts(&[])), 0);
}
