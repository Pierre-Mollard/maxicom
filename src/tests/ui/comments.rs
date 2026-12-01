//! A comment's rows: bar, name, wrap, indent, background (MAX-297).

use super::*;
use crate::comments::CommentSource;
use jiff::Timestamp;

fn comment(source: CommentSource, text: &str) -> Comment {
    Comment::new(0, source, text.to_string(), Timestamp::UNIX_EPOCH)
}

/// A view `width` columns wide, the bar before the text, no padding
fn look(width: usize) -> CommentLook {
    CommentLook {
        width,
        bar: COMMENT_BAR,
        padding: false,
    }
}

fn texts(rows: &[Line]) -> Vec<String> {
    rows.iter().map(ToString::to_string).collect()
}

/// The user's comment has no name; its rows fill the width, the bar on each, wrapped between
/// words, a line break a new row.
/// How: a 20-column view, a text of two lines, the first one too long for a row.
#[test]
fn user_comment_rows() {
    let theme = ThemeConfig::default();
    let rows = comment_rows(
        &comment(CommentSource::User, "the board came up fine\nok"),
        look(20),
        &theme,
    );
    assert_eq!(
        texts(&rows),
        [
            "┃ the board came up ",
            "┃ fine              ",
            "┃ ok                ",
        ]
    );
}

/// A client's comment starts with its name in its color, the rows after it indented past the
/// name; a word longer than a row is cut; the bar and the name take the source's color, all
/// of it the comment's background.
/// How: a client named claude, a 24-column view, a 30-char word.
#[test]
fn client_comment_rows() {
    let theme = ThemeConfig::default();
    let source = CommentSource::Client(Some("claude".to_string()));
    let rows = comment_rows(
        &comment(source, "crc f7295159 aaaaaaaaaaaaaaaaa"),
        look(24),
        &theme,
    );
    assert_eq!(
        texts(&rows),
        [
            "┃ [claude] crc f7295159 ",
            "┃          aaaaaaaaaaaaa",
            "┃          aaaa         ",
        ]
    );
    let background = theme.line_mode.comment.bg;
    for span in rows.iter().flat_map(|row| &row.spans) {
        assert_eq!(span.style.bg, background, "{:?}", span.content);
    }
    let (bar, name) = (&rows[0].spans[0], &rows[0].spans[1]);
    assert_eq!(bar.style.fg, Some(theme.palette.api));
    assert_eq!(name.style.fg, Some(theme.palette.api));
    assert_eq!(rows[1].spans[0].style.fg, Some(theme.palette.api));
}

/// A name wider than half the room is cut with `…` to the indent, so the first row fits the
/// view like the others; each source has its color, a client without a name is `client`.
/// How: a trigger named u-boot-reset on 16 columns; the colors of the four sources.
#[test]
fn comment_names_and_colors() {
    let theme = ThemeConfig::default();
    let source = CommentSource::Trigger("u-boot-reset".to_string());
    let rows = comment_rows(&comment(source, "reset seen here"), look(16), &theme);
    assert_eq!(
        texts(&rows),
        ["┃ [u-b…] reset  ", "┃        seen   ", "┃        here   "]
    );

    let palette = &theme.palette;
    for (source, color, first) in [
        (CommentSource::User, palette.main, "┃ hi"),
        (
            CommentSource::Trigger("t".to_string()),
            palette.secondary,
            "┃ [t] hi",
        ),
        (
            CommentSource::Profile("on_load"),
            palette.ternary,
            "┃ [on_load] hi",
        ),
        (CommentSource::Client(None), palette.api, "┃ [client] hi"),
    ] {
        let rows = comment_rows(&comment(source, "hi"), look(30), &theme);
        assert_eq!(rows[0].spans[0].style.fg, Some(color));
        assert_eq!(rows[0].to_string().trim_end(), first);
    }
}

/// A line's comments with padding: a row above, one between two comments, one below, each of
/// the bar and the background only, the bar in the color of the comment after it (the last
/// one's below); the bar in the border takes one column, the text starting after it.
/// How: a user's comment then a client's, padded, on 16 columns; then the bar in the border.
#[test]
fn padding_rows_around_a_lines_comments() {
    let theme = ThemeConfig::default();
    let comments = [
        comment(CommentSource::User, "first"),
        comment(CommentSource::Client(Some("ai".to_string())), "second"),
    ];
    let padded = CommentLook {
        padding: true,
        ..look(16)
    };
    let rows = line_comments_rows(&comments, padded, &theme);
    assert_eq!(
        texts_of(&rows),
        [
            "┃               ",
            "┃ first         ",
            "┃               ",
            "┃ [ai] second   ",
            "┃               ",
        ]
    );
    let palette = &theme.palette;
    let bars: Vec<_> = rows.iter().map(|(row, _)| row.spans[0].style.fg).collect();
    let (main, api) = (Some(palette.main), Some(palette.api));
    assert_eq!(bars, [main, main, api, api, api]);
    let background = theme.line_mode.comment.bg;
    assert!(
        rows[0]
            .0
            .spans
            .iter()
            .all(|span| span.style.bg == background)
    );

    let in_border = CommentLook {
        bar: COMMENT_BAR_IN_BORDER,
        ..look(17)
    };
    let rows = line_comments_rows(&comments[..1], in_border, &theme);
    assert_eq!(texts_of(&rows), ["┃first           "]);
}

/// A collapsed comment is one row: its first row's start, `…` and how many rows it hides, the
/// fold mark in the source's color; one that fits on a row stays as it is.
/// How: a 3-row client comment collapsed on 30 columns; a short one collapsed.
#[test]
fn collapsed_comment_row() {
    let theme = ThemeConfig::default();
    let source = CommentSource::Client(Some("claude".to_string()));
    let mut long = comment(source.clone(), "memory tests: PASS (4 words)\nsecond line");
    long.collapsed = true;
    let rows = line_comments_rows([&long], look(30), &theme);
    assert_eq!(texts_of(&rows), ["┃ [claude] memory tests:… (+2)"]);
    let fold = rows[0]
        .0
        .spans
        .iter()
        .find(|span| span.content.contains('…'));
    assert_eq!(fold.unwrap().style.fg, Some(theme.palette.api));

    let mut short = comment(source, "ok");
    short.collapsed = true;
    let rows = line_comments_rows([&short], look(30), &theme);
    assert_eq!(texts_of(&rows), ["┃ [claude] ok                 "]);
}

/// With padding, collapsed comments sit next to each other, the padding only around the
/// expanded ones; every row names its comment, a padding row the one after it (the last
/// one's below).
/// How: collapsed, expanded, collapsed, collapsed, padded, ids 1 to 4.
#[test]
fn padding_around_expanded_comments_only() {
    let theme = ThemeConfig::default();
    let comments: Vec<Comment> = [(true, "a\nb"), (false, "open"), (true, "c\nd"), (true, "e")]
        .into_iter()
        .zip(1..)
        .map(|((collapsed, text), id)| Comment {
            id,
            collapsed,
            ..comment(CommentSource::User, text)
        })
        .collect();
    let padded = CommentLook {
        padding: true,
        ..look(12)
    };
    let rows = line_comments_rows(&comments, padded, &theme);
    assert_eq!(
        texts_of(&rows),
        [
            "┃ a… (+1)   ",
            "┃           ",
            "┃ open      ",
            "┃           ",
            "┃ c… (+1)   ",
            "┃ e         ",
        ]
    );
    let ids: Vec<u64> = rows.iter().map(|(_, id)| *id).collect();
    assert_eq!(ids, [1, 2, 2, 3, 3, 4]);
}

fn texts_of(rows: &[(Line, u64)]) -> Vec<String> {
    rows.iter().map(|(row, _)| row.to_string()).collect()
}
