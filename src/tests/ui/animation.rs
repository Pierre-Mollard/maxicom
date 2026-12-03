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

/// MAX-298: a comet on each side, from its corner at the start, all four at the next corner
/// clockwise at half a swing, the trail behind each whichever way it goes, whatever the box's
/// size; along a side the
/// comet is the sweep over as many cells, so they turn together.
/// How: a 10x6 box (corners at 0, 9, 14, 23 of 28) at step 0, half a swing, a quarter going
/// out and coming back; the top row inside its corners against the sweep's levels over a
/// swing; a box too small.
#[test]
fn comets_one_per_side() {
    let heads = |levels: &[f32]| -> Vec<usize> {
        (0..levels.len())
            .filter(|&cell| levels[cell] == 1.0)
            .collect()
    };
    let start = comet_levels(10, 6, 0);
    assert_eq!(start.len(), 28);
    assert_eq!(heads(&start), [0, 9, 14, 23]);
    assert_eq!(start.iter().filter(|&&level| level > 0.0).count(), 4);
    assert_eq!(heads(&comet_levels(10, 6, SWING / 2)), [0, 9, 14, 23]);
    // a quarter swing on (step 12): partway along each side, the trail behind; as far coming
    // back, the trail on the other side
    let out = comet_levels(10, 6, SWING / 4);
    assert_eq!(heads(&out), [4, 11, 18, 25]);
    assert!(
        out[3] > 0.0 && out[5] == 0.0,
        "trail behind, going out: {out:?}"
    );
    let back = comet_levels(10, 6, SWING - SWING / 4);
    assert_eq!(heads(&back), [4, 11, 18, 25]);
    assert!(
        back[5] > 0.0 && back[3] == 0.0,
        "trail behind, coming back: {back:?}"
    );

    for step in 0..SWING {
        let top = &comet_levels(10, 6, step)[1..9];
        let mut sweep = vec![0.0; 10];
        swing_into(&mut sweep, (0, 9), COMET_TRAIL, step);
        assert_eq!(top, &sweep[1..9], "step {step}");
    }
    assert!(comet_levels(1, 5, 3).is_empty());
}

/// MAX-298: the box's base breathes from 0.35 to 0.6 of the comets' color and back with the
/// swing; a cell's color goes from the dark end by that base, toward the
/// comets' color by its brightness, a head past it toward white; a named color is taken as is.
/// How: the base at the start, half a breath, a breath; a dim cell and a head at step 0, a
/// dim cell at half a breath; a named color.
#[test]
fn comet_colors_breathe() {
    let round = |level: f32| (level * 100.0).round() / 100.0;
    assert_eq!(round(comet_base(0)), 0.35);
    assert_eq!(round(comet_base(SWING / 2)), 0.6);
    assert_eq!(round(comet_base(SWING)), 0.35);
    let (api, dark) = (Color::Rgb(200, 100, 0), Color::Rgb(0, 0, 0));
    assert_eq!(comet_color(api, dark, 0.0, 0), Color::Rgb(70, 35, 0));
    assert_eq!(comet_color(api, dark, 1.0, 0), Color::Rgb(219, 154, 89));
    assert_eq!(
        comet_color(api, dark, 0.0, SWING / 2),
        Color::Rgb(120, 60, 0)
    );
    assert_eq!(comet_color(Color::Magenta, dark, 0.0, 0), Color::Magenta);
}

/// MAX-286 (step 4b), MAX-298: drawn on a box's border, the comets color every cell there,
/// the title too, whatever its own color: each cell its `comet_color` by its brightness, the
/// bright ones bold, the cells between the trails in the base's color, the scrollbar's thumb
/// too, whatever its own color; with a named comet color every cell takes it.
/// How: a 10x4 bordered box titled "ab", heads on the top-left corner (step 0), in an RGB
/// border then a DarkGray one; a black thumb on the right column, then a DarkGray one; a named
/// color.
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
    let (api, dark) = (Color::Rgb(200, 100, 0), Color::Rgb(0, 0, 0));
    let mut buf = boxed(Color::Rgb(0, 0, 0));
    draw_border_comet(&mut buf, area, api, dark, 0);
    let cells = perimeter(area);
    let levels = comet_levels(10, 4, 0);
    for (&(x, y), &level) in cells.iter().zip(&levels) {
        let cell = &buf[(x, y)];
        assert_eq!(cell.fg, comet_color(api, dark, level, 0), "({x}, {y})");
        let bold = cell.modifier.contains(Modifier::BOLD);
        assert_eq!(bold, level >= COMET_SOLID, "({x}, {y}) at {level}");
    }
    assert_eq!(
        buf[(0, 0)].fg,
        Color::Rgb(219, 154, 89),
        "a head on the corner"
    );
    assert_eq!(buf[(1, 0)].symbol(), "a");
    let between = levels.iter().position(|&level| level == 0.0).unwrap();
    let (x, y) = cells[between];
    assert_eq!(buf[(x, y)].fg, Color::Rgb(70, 35, 0), "the base, no white");
    let mut gray = boxed(Color::DarkGray);
    draw_border_comet(&mut gray, area, api, dark, 0);
    assert_eq!(gray, buf, "the border's own color plays no part");

    // the thumb on cell 11 of the perimeter, between two heads at step 0: the base's color,
    // whatever its own
    for own in [Color::Rgb(0, 0, 0), Color::DarkGray] {
        let mut buf = boxed(Color::Rgb(0, 0, 0));
        buf[(9, 2)].set_symbol(crate::ui::common::THUMB).set_fg(own);
        draw_border_comet(&mut buf, area, api, dark, 0);
        assert_eq!(levels[11], 0.0);
        assert_eq!(buf[(9, 2)].fg, Color::Rgb(70, 35, 0), "{own:?}");
    }

    let mut buf = boxed(Color::Rgb(0, 0, 0));
    draw_border_comet(&mut buf, area, Color::Magenta, dark, 0);
    assert!(cells.iter().all(|&(x, y)| buf[(x, y)].fg == Color::Magenta));
}
