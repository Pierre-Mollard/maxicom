//! The device's bytes as lines for a model (MAX-296).

use super::*;

fn owned(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| line.to_string()).collect()
}

/// MAX-296: colors, cursor moves, titles and other escapes go; tabs stay; other control
/// characters go; text with nothing to take out is borrowed as it is.
#[test]
fn escapes_are_taken_out() {
    assert_eq!(
        strip("\u{1b}[31mE (123) boot\u{1b}[0m ok"),
        "E (123) boot ok"
    );
    assert_eq!(strip("a\u{1b}[2;5Hb\u{1b}[?25lc"), "abc");
    assert_eq!(strip("\u{1b}]0;title\u{7}x\u{1b}]2;t\u{1b}\\y"), "xy");
    assert_eq!(strip("\u{1b}(Bkeep\u{1b}="), "keep");
    assert_eq!(strip("a\tb\u{7}\u{8}c\u{0}"), "a\tbc");
    assert!(matches!(strip("plain\ttext\n"), Cow::Borrowed(_)));
}

/// MAX-296: lines cut at their newline, CR LF or LF; a lone CR starts the line again; the
/// last line without its end is kept and said partial, an empty one isn't; bytes that
/// aren't UTF-8 show as U+FFFD.
#[test]
fn bytes_become_lines() {
    assert_eq!(
        lines(b"boot\r\nready\nesp32> "),
        (owned(&["boot", "ready", "esp32> "]), true)
    );
    assert_eq!(
        lines(b"10%\r50%\r100%\r\ndone\n"),
        (owned(&["100%", "done"]), false)
    );
    assert_eq!(lines_of(b"\xffok\n"), owned(&["\u{fffd}ok"]));
    assert_eq!(lines_of(b""), Vec::<String>::new());
    assert_eq!(lines_of(b"\n\n"), owned(&["", ""]));
}

fn lines_of(bytes: &[u8]) -> Vec<String> {
    lines(bytes).0
}

/// MAX-296: a run of the same line is given once with its count, only a run next to itself.
#[test]
fn runs_collapse() {
    let lines = owned(&["tick", "tick", "tick", "boot", "tick"]);
    assert_eq!(collapsed(lines), owned(&["tick … ×3", "boot", "tick"]));
}

/// MAX-296: a filter keeps the lines holding one of its texts; none keeps all.
#[test]
fn filters_keep_lines() {
    let lines = owned(&["I (10) boot", "E (20) fail", "W (30) slow"]);
    let filter = owned(&["E (", "W ("]);
    assert_eq!(
        filtered(lines.clone(), &filter),
        owned(&["E (20) fail", "W (30) slow"])
    );
    assert_eq!(filtered(lines.clone(), &[]), lines);
}
