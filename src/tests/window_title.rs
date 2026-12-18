//! The title given to the window maxicom runs in (MAX-328).

use super::*;

/// MAX-328: the window's own title is kept once, before the first one, and given back at the
/// end; a title can't hold a sequence.
#[test]
fn the_windows_title_is_kept_and_given_back() {
    let (a, b) = (Some("maxicom: a"), Some("maxicom: b"));
    assert_eq!(change(None, a), "\x1b[22;2t\x1b]2;maxicom: a\x1b\\");
    assert_eq!(change(a, b), "\x1b]2;maxicom: b\x1b\\");
    assert_eq!(change(b, None), "\x1b]2;\x1b\\\x1b[23;2t");
    assert_eq!(change(None, None), "");
    assert_eq!(change(a, Some("x\x1b\x07\ny")), "\x1b]2;xy\x1b\\");
}
