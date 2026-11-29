use ratatui::{
    style::Style,
    widgets::{Block, Widget},
};

use super::*;

/// MAX-286 (step 4b): the perimeter goes clockwise from the top-left corner, each cell once;
/// a box under 2x2 has none.
/// How: a 4x3 box at (1, 1); a 1x5 one.
#[test]
fn perimeter_clockwise() {
    assert_eq!(
        perimeter(Rect::new(1, 1, 4, 3)),
        [
            (1, 1),
            (2, 1),
            (3, 1),
            (4, 1),
            (4, 2),
            (4, 3),
            (3, 3),
            (2, 3),
            (1, 3),
            (1, 2),
        ]
    );
    assert!(perimeter(Rect::new(0, 0, 1, 5)).is_empty());
}

/// MAX-286 (step 4b): four heads evenly spaced make a lap every `COMET_LAP` steps whatever
/// the perimeter, each one's trail behind it (counter-clockwise) fading over half the room to
/// the next head.
/// How: 40 cells at step 0, at a lap, and a few steps later.
#[test]
fn comet_runs_around() {
    let round = |levels: Vec<f32>| -> Vec<f32> {
        levels.iter().map(|l| (l * 100.0).round() / 100.0).collect()
    };
    let mut expected = vec![0.0; 40];
    for head in [0, 10, 20, 30] {
        expected[head] = 1.0;
        for (back, level) in [0.64, 0.36, 0.16, 0.04].into_iter().enumerate() {
            expected[(head + 40 - 1 - back) % 40] = level;
        }
    }
    assert_eq!(round(comet_levels(40, 0)), expected);
    assert_eq!(round(comet_levels(40, COMET_LAP)), expected);
    let later = comet_levels(40, 4);
    assert_eq!(
        [later[2], later[12], later[22], later[32]],
        [1.0; 4],
        "{later:?}"
    );
    assert!(comet_levels(0, 3).is_empty());
}

/// MAX-286 (step 4b): drawn on a box's border, the comets color every cell there, the title
/// too, whatever its own color: the whole box in `under`, blended toward the comets' color by
/// each cell's brightness, the bright ones bold, but the scrollbar's thumb, left as drawn; a
/// named comet color takes the bright cells, `under` the others. `under` is the comets' color
/// toward white.
/// How: a 10x4 bordered box titled "ab", heads on the top-left corner (step 0), in an RGB
/// border then a DarkGray one; heads two cells past the title (step 10); a thumb under a head
/// (cell 10 at step 13); a named color.
#[test]
fn comet_over_the_border() {
    let area = Rect::new(0, 0, 10, 4);
    let boxed = |fg: Color| {
        let mut buf = Buffer::empty(area);
        let block = Block::bordered()
            .title("ab")
            .border_style(Style::default().fg(fg));
        block.render(area, &mut buf);
        buf
    };
    let (api, under) = (Color::Rgb(200, 100, 0), Color::Rgb(100, 100, 100));
    let fg = |buf: &Buffer, x, y| buf[(x, y)].fg;
    let bold = |buf: &Buffer, x, y| buf[(x, y)].modifier.contains(Modifier::BOLD);
    let mut buf = boxed(Color::Rgb(0, 0, 0));
    draw_border_comet(&mut buf, area, api, under, 0);
    assert_eq!(fg(&buf, 0, 0), api, "a head on the corner");
    assert!(bold(&buf, 0, 0));
    // its trail up the left column: (1 - 1/3)^2, then (1 - 2/3)^2 of the way
    assert_eq!(fg(&buf, 0, 1), Color::Rgb(144, 100, 56));
    assert!(bold(&buf, 0, 1));
    assert_eq!(fg(&buf, 0, 2), Color::Rgb(111, 100, 89));
    assert!(!bold(&buf, 0, 2), "0.11: dim");
    assert_eq!(
        fg(&buf, 3, 0),
        under,
        "between two trails: the box's color, not its own"
    );
    let mut gray = boxed(Color::DarkGray);
    draw_border_comet(&mut gray, area, api, under, 0);
    assert_eq!(gray, buf, "the border's own color plays no part");

    let mut buf = boxed(Color::Rgb(0, 0, 0));
    draw_border_comet(&mut buf, area, api, under, 10);
    assert_eq!(fg(&buf, 3, 0), api);
    assert_eq!(buf[(2, 0)].symbol(), "b");
    assert_eq!(fg(&buf, 2, 0), Color::Rgb(144, 100, 56));
    assert_eq!(fg(&buf, 1, 0), Color::Rgb(111, 100, 89));

    let mut buf = boxed(Color::Rgb(0, 0, 0));
    buf[(9, 1)].set_symbol(crate::ui::common::THUMB);
    draw_border_comet(&mut buf, area, api, under, 13);
    assert_eq!(
        fg(&buf, 9, 1),
        Color::Rgb(0, 0, 0),
        "the thumb left as drawn"
    );
    assert!(!bold(&buf, 9, 1));
    assert_eq!(fg(&buf, 9, 0), Color::Rgb(144, 100, 56));

    assert_eq!(comet_under(api), Color::Rgb(233, 193, 153));
    assert_eq!(comet_under(Color::Magenta), Color::Magenta);

    let mut buf = boxed(Color::Rgb(0, 0, 0));
    draw_border_comet(&mut buf, area, Color::Magenta, Color::White, 0);
    assert_eq!(fg(&buf, 0, 0), Color::Magenta);
    assert_eq!(fg(&buf, 0, 1), Color::Magenta, "0.44: bright");
    assert_eq!(fg(&buf, 0, 2), Color::White, "0.11: dim");
    assert_eq!(fg(&buf, 3, 0), Color::White);
}
