//! The narration banner's sliding text.

use super::*;

/// A text that fits stays as it is; a longer one holds on its start, slides a column at a time
/// and comes back to its start after a round, always as wide as its room.
/// How: a 10-column text in 10, then in 6 columns over a round and the next one.
#[test]
fn a_long_text_slides() {
    assert_eq!(slid("0123456789", 10, 500), "0123456789");

    let at = |steps| slid("0123456789", 6, steps);
    assert_eq!(at(0), "012345");
    assert_eq!(at(HOLD), "012345", "held on its start");
    assert_eq!(at(HOLD + SLIDE), "123456");
    assert_eq!(at(HOLD + 4 * SLIDE), "456789", "its end");
    assert_eq!(at(HOLD + 8 * SLIDE), "89   •");
    let round = HOLD + (10 + AGAIN.width() as u64) * SLIDE;
    assert_eq!(at(round - 1), " 01234", "coming again");
    for steps in 0..round {
        assert_eq!(at(steps).width(), 6, "step {steps}");
        assert_eq!(at(steps), at(steps + round));
    }
}

/// Wide chars slide a column at a time too, the one half out of the view a blank.
/// How: three of them in 3 columns, at the start and a column on.
#[test]
fn wide_chars_slide() {
    assert_eq!(slid("日本語", 3, 0), "日 ");
    assert_eq!(slid("日本語", 3, HOLD + SLIDE), " 本");
    for steps in 0..200 {
        assert_eq!(slid("日本語", 3, steps).width(), 3);
    }
}
