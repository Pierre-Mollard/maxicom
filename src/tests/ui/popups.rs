//! Key hints and where their keys and labels are, for the mouse (MAX-125).

use super::*;
use crate::configs::KeyBindingsConfig;

fn hints_with(dialog_actions: &[(&str, &str)]) -> Hints<'static> {
    let config = KeyBindingsConfig {
        dialog_actions: dialog_actions
            .iter()
            .map(|(k, a)| (k.to_string(), a.to_string()))
            .collect(),
        ..Default::default()
    };
    let resolver = KeyResolver::try_new(&config).unwrap();
    key_hints(
        &resolver,
        false,
        &[
            (
                &[
                    KeyBindingDialogAction::NavLeft,
                    KeyBindingDialogAction::NavRight,
                ],
                "Move",
            ),
            (&[KeyBindingDialogAction::Confirm], "Apply"),
            (&[KeyBindingDialogAction::Close], "Cancel"),
        ],
        &ThemeConfig::default(),
    )
}

/// The text of each button, cut from the drawn line with a space on each side (a button's
/// column counts from the one before the line), with its action
fn spots(hints: &Hints) -> Vec<(String, KeyBindingDialogAction)> {
    let text: String = hints
        .line
        .spans
        .iter()
        .map(|s| s.content.as_ref())
        .collect();
    let chars: Vec<char> = format!(" {text} ").chars().collect();
    hints
        .spots
        .iter()
        .map(|&(start, width, target)| {
            let (start, width) = (start as usize, width as usize);
            let PopupTarget::Hint(action) = target else {
                panic!("a key hint's spot is its action: {target:?}");
            };
            (chars[start..start + width].iter().collect(), action)
        })
        .collect()
}

/// A hint is one button: its key, its label, the space between and one on each side, so its
/// hover reads as one; a hint of several actions is a button per key, its label only text; a
/// hint with no key bound is neither drawn nor a button. The buttons are placed from the
/// column before the line, cut to the clip, and their cells pushed again as
/// `PopupTarget::Button` for their hover.
/// How: `h`/`l` Move, Enter unbound, `q` Cancel.
#[test]
fn key_hints_buttons_follow_the_line() {
    use KeyBindingDialogAction::{Close, NavLeft, NavRight};
    let hints = hints_with(&[("h", "left"), ("l", "right"), ("q", "close")]);
    assert_eq!(hints.line.to_string(), "h/l Move · q Cancel");
    assert_eq!(
        spots(&hints),
        [
            ("h".to_string(), NavLeft),
            ("l".to_string(), NavRight),
            (" q Cancel ".to_string(), Close),
        ]
    );

    let mut targets = Vec::new();
    hints.push_targets((10, 3), Rect::new(0, 0, 21, 5), &mut targets);
    // the line from 10: "q Cancel" at 21..29, its button from 20, cut at 21
    assert_eq!(
        targets,
        [
            (Rect::new(10, 3, 1, 1), PopupTarget::Hint(NavLeft)),
            (Rect::new(10, 3, 1, 1), PopupTarget::Button),
            (Rect::new(12, 3, 1, 1), PopupTarget::Hint(NavRight)),
            (Rect::new(12, 3, 1, 1), PopupTarget::Button),
            (Rect::new(20, 3, 1, 1), PopupTarget::Hint(Close)),
            (Rect::new(20, 3, 1, 1), PopupTarget::Button),
        ]
    );
}

/// Keys running the same value are aliases: one button for the hint (`Esc/Enter Quit`).
/// A line drawn from column 0 has its first button start there, one column short.
/// How: two keys with the same target, placed at x 0.
#[test]
fn alias_keys_make_one_button() {
    let key = |c| KeyPattern {
        code: crossterm::event::KeyCode::Char(c),
        modifiers: crossterm::event::KeyModifiers::NONE,
    };
    let close = PopupTarget::Hint(KeyBindingDialogAction::Close);
    let (line, spots) = hint_spans(
        [(vec![(key('q'), close), (key('x'), close)], "Quit")],
        &ThemeConfig::default(),
    );
    assert_eq!(line.to_string(), "q/x Quit");
    assert_eq!(spots, [(0, 10, close)]);

    let mut targets = Vec::new();
    push_spots(spots, (0, 0), Rect::new(0, 0, 40, 1), &mut targets);
    assert_eq!(targets[0], (Rect::new(0, 0, 9, 1), close));
}

/// MAX-274: an end cut keeps the start of a long text, `…` in its last column, wide characters
/// counted as two columns; no space is left before the `…` (the help's descriptions did that).
/// How: texts that fit, one column too long, Japanese text, a cut that lands after a space.
#[test]
fn end_cut_keeps_the_start() {
    assert_eq!(cut("pid", 10), "pid");
    assert_eq!(cut("0123456789", 10), "0123456789");
    assert_eq!(cut("0123456789a", 10), "012345678…");
    assert_eq!(cut("温度温度温度", 6), "温度…");
    assert_eq!(cut("Hold the line in break", 15), "Hold the line…");
}

/// MAX-279: a middle cut keeps both ends of a long text, `…` between, in the width given:
/// text that fits is left; the end gets the larger half (a `by-id` path keeps its port
/// suffix); a wide character that doesn't fit leaves its column to the end; nothing fits in
/// 0 columns, only `…` in 1, the last character joins it in 2.
/// How: a `by-id` path in 20 columns; Japanese text (2 columns a character) in 9 and 8.
#[test]
fn middle_cut_keeps_both_ends() {
    let path = "/dev/serial/by-id/usb-FTDI_FT232R_A50285BI-if00-port0";
    assert_eq!(cut_middle("/dev/ttyUSB0", 20), "/dev/ttyUSB0");
    let cut = cut_middle(path, 20);
    assert_eq!(cut, "/dev/seri…if00-port0");
    assert_eq!(cut.width(), 20);

    let wide = "日本語のポート名です";
    assert_eq!(cut_middle(wide, 9), "日本…です");
    // 7 columns of room: one character in the start's 3, two in the end's 4 and the 1 left
    assert_eq!(cut_middle(wide, 8), "日…です");

    assert_eq!(cut_middle(path, 0), "");
    assert_eq!(cut_middle(path, 1), "…");
    assert_eq!(cut_middle(path, 2), "…0");
}

/// MAX-274: a path cut in its middle keeps its file name whole: its first folder, `…`, then
/// as many of its last folders as fit. A name too long for that, or text that isn't a path
/// (an address), takes the plain middle cut.
/// How: a long theme path in 40 columns, a `~` path in 20, a Windows path in 18, a by-id
/// port, a short name in too little room, a `tcp://` address.
#[test]
fn path_cut_keeps_the_file_name() {
    let theme = "/srv/shared/maxicom/teams/firmware-bring-up/themes/dark-high-contrast.toml";
    assert_eq!(
        cut_middle(theme, 40),
        "/srv/…/themes/dark-high-contrast.toml"
    );
    assert_eq!(
        cut_middle("~/.config/maxicom/theme.toml", 20),
        "~/…/theme.toml"
    );
    assert_eq!(
        cut_middle(r"C:\Users\me\logs\boot.raw", 18),
        r"C:\…\logs\boot.raw"
    );
    // the name alone is longer than the room: the middle cut, its end kept
    let by_id = "/dev/serial/by-id/usb-FTDI_FT232R_A50285BI-if00-port0";
    assert_eq!(cut_middle(by_id, 20), "/dev/seri…if00-port0");
    assert_eq!(cut_middle("/a/verylongname.toml", 8), "/a/…toml");
    // not a path
    assert_eq!(cut_middle("tcp://192.168.1.50:4000", 12), "tcp:/…0:4000");
}
