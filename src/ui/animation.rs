//! The animations showing an API client at work (MAX-286): the colors they blend, the swing
//! the status bar's sweep and the comets share (MAX-298), and the comets on the borders of the
//! history's box and the line-mode prompt's. The sweep's drawing is in `status_bar`
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
};

/// Animation steps for a swing from one end to the other and back, the sweep's and the comets'
/// together, whatever their length (user, 2026-12-03: in step): 2 s
pub const SWING: u64 = 50;

/// A comet's trail: where its head was over these last animation steps, fading, 320 ms
const COMET_TRAIL: u64 = 8;

/// A cell this bright or more is bold
const COMET_SOLID: f32 = 0.3;

/// How much of the comets' color the whole box takes under them, from the dark end, breathing
/// between the two (user, 2026-12-03): always the api color, never a white tint, and moving
/// even between the comets. A breath takes a swing
const COMET_BASE: (f32, f32) = (0.35, 0.6);

/// How far toward white a comet's head goes, over the comets' color: a highlight
const COMET_GLOW: f32 = 0.35;

/// How far along its way a swinging head is at `step`, 0 at its start to 1 at its end and back
/// every `SWING` steps, slowing down into each turn
fn swing(step: u64) -> f32 {
    let phase = (step % SWING) as f32 / SWING as f32;
    (1.0 - (phase * std::f32::consts::TAU).cos()) / 2.0
}

/// A head swinging over the `span` cells after `start` in `levels` (MAX-298), round them, its
/// trail where it was over the last `trail` steps, fading: squeezed at a turn, behind it
/// whichever way it goes. Each cell keeps the brightest it gets
fn swing_into(levels: &mut [f32], (start, span): (usize, usize), trail: u64, step: u64) {
    if levels.is_empty() {
        return;
    }
    let at_step = |step: u64| (swing(step) * span as f32).round() as usize;
    for back in 0..trail {
        let Some(at) = step.checked_sub(back) else {
            break;
        };
        let fade = 1.0 - back as f32 / trail as f32;
        // the cells from where it was then up to where it was a step before: a quick move
        // leaves no gap
        let (then, before) = (at_step(at), at_step(at.saturating_sub(1)));
        let passed = (then.min(before)..=then.max(before)).filter(|&o| o == then || o != before);
        for offset in passed {
            let cell = (start + offset) % levels.len();
            levels[cell] = f32::max(levels[cell], fade * fade);
        }
    }
}

/// How much of the comets' color the box's base takes at `step`: from `COMET_BASE`'s low to
/// its high and back with the swing
pub fn comet_base(step: u64) -> f32 {
    let (low, high) = COMET_BASE;
    low + (high - low) * swing(step)
}

/// The color of a border cell `level` bright (`comet_levels`) at `step`: the comets' `color`
/// over `dark` by the base, the brighter cells toward `color` itself, the heads past it
/// toward white. `color` itself when no blend is possible
fn comet_color(color: Color, dark: Color, level: f32, step: u64) -> Color {
    let base = comet_base(step);
    let over = base + (1.0 - base) * level;
    (blend(dark, color, over))
        .and_then(|cell| blend(cell, Color::Rgb(255, 255, 255), COMET_GLOW * level * level))
        .unwrap_or(color)
}

/// How lit cell `at` of a row of `cells` is at `step`, 0 to 1: a soft light `reach` cells wide
/// each way, fading evenly, swinging from one end to the other and back with the comets. It
/// moves by less than a cell, so it glides where a lit cell would jump
pub fn soft_light(at: usize, cells: usize, reach: f32, step: u64) -> f32 {
    let head = swing(step) * cells.saturating_sub(1) as f32;
    (1.0 - (at as f32 - head).abs() / reach).max(0.0)
}

/// `over` laid on `under` at `level` (0 none, 1 all), when both are RGB
pub fn blend(under: Color, over: Color, level: f32) -> Option<Color> {
    let (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) = (under, over) else {
        return None;
    };
    let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * level).round() as u8;
    Some(Color::Rgb(mix(r1, r2), mix(g1, g2), mix(b1, b2)))
}

/// The text and background of a cell lit by `color` over `behind`: the background takes
/// `level` of `color`, the text goes `ink` of the way from `color` to white, or to black on a
/// light `behind`. None when no blend is possible
pub fn lit_colors(color: Color, behind: Color, level: f32, ink: f32) -> Option<(Color, Color)> {
    let bg = blend(behind, color, level)?;
    let far = match behind {
        Color::Rgb(r, g, b) if u16::from(r) + u16::from(g) + u16::from(b) > 382 => 0,
        _ => 255,
    };
    Some((blend(color, Color::Rgb(far, far, far), ink)?, bg))
}

/// The cells around `area`, clockwise from its top-left corner: the top row, the right
/// column, the bottom row, the left column
pub fn perimeter(area: Rect) -> Vec<(u16, u16)> {
    if area.width < 2 || area.height < 2 {
        return Vec::new();
    }
    let (left, top) = (area.x, area.y);
    let (right, bottom) = (area.right() - 1, area.bottom() - 1);
    let top_row = (left..=right).map(|x| (x, top));
    let right_column = (top + 1..bottom).map(|y| (right, y));
    let bottom_row = (left..=right).rev().map(|x| (x, bottom));
    let left_column = (top + 1..bottom).rev().map(|y| (left, y));
    (top_row
        .chain(right_column)
        .chain(bottom_row)
        .chain(left_column))
    .collect()
}

/// Each perimeter cell's brightness at animation step `step` (MAX-286), around a box
/// `width` by `height`: a comet on each side swinging from corner to corner and back (MAX-298),
/// all four clockwise together, turning with the sweep; evenly placed whatever the box's size
pub fn comet_levels(width: usize, height: usize, step: u64) -> Vec<f32> {
    if width < 2 || height < 2 {
        return Vec::new();
    }
    let (across, down) = (width - 1, height - 1);
    let mut levels = vec![0.0; 2 * (across + down)];
    // from the top-left, top-right, bottom-right and bottom-left corners
    let sides = [
        (0, across),
        (across, down),
        (across + down, across),
        (2 * across + down, down),
    ];
    for (start, span) in sides {
        swing_into(&mut levels, (start, span), COMET_TRAIL, step);
    }
    levels
}

/// The comets in `color` at `step` around `area`'s border, over what is drawn there in `buf`
/// (MAX-286): the lines, the title, the buttons, the scrollbar. Every cell takes `comet_color`
/// from `dark` (the bar's background, the terminal's own can't be blended), the bright ones
/// bold; when no blend is possible every cell takes `color`
pub fn draw_border_comet(buf: &mut Buffer, area: Rect, color: Color, dark: Color, step: u64) {
    let area = area.intersection(buf.area);
    let cells = perimeter(area);
    let levels = comet_levels(area.width.into(), area.height.into(), step);
    for (&(x, y), level) in cells.iter().zip(levels) {
        let cell = &mut buf[(x, y)];
        cell.set_fg(comet_color(color, dark, level, step));
        if level >= COMET_SOLID {
            cell.modifier.insert(Modifier::BOLD);
        }
    }
}

#[cfg(test)]
#[path = "../tests/ui/animation.rs"]
mod tests;
