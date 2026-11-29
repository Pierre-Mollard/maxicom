//! The animations showing what the API's clients do (MAX-286): the colors they blend, and the
//! comets running around the history's box while a client reads. The status bar's sweep is in
//! `status_bar`
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
};

use crate::ui::common::THUMB;

/// Animation steps for one lap of the comets around their box, whatever its size: 3 s
const COMET_LAP: u64 = 75;

/// How many comets run around the box, evenly spaced
const COMET_HEADS: usize = 4;

/// Each comet's trail, a part of the room between two heads
const COMET_TRAIL: f32 = 0.5;

/// A cell this bright or more is bold, and takes the comets' color when no blend is possible
const COMET_SOLID: f32 = 0.3;

/// How much white the box takes under the comets (user, 2026-11-29): a light tint of their
/// color, so the whole box shows the mode, not only where a comet is
const COMET_WHITE: f32 = 0.6;

/// The color of the whole box under the comets in `color`, their trails fading to it:
/// `color` toward white; `color` itself when it isn't RGB
pub fn comet_under(color: Color) -> Color {
    blend(color, Color::Rgb(255, 255, 255), COMET_WHITE).unwrap_or(color)
}

/// `over` laid on `under` at `level` (0 none, 1 all), when both are RGB
pub fn blend(under: Color, over: Color, level: f32) -> Option<Color> {
    let (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) = (under, over) else {
        return None;
    };
    let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * level).round() as u8;
    Some(Color::Rgb(mix(r1, r2), mix(g1, g2), mix(b1, b2)))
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

/// Each perimeter cell's brightness at animation step `step` (MAX-286): `COMET_HEADS` heads
/// evenly spaced, a lap every `COMET_LAP` steps, clockwise, each one's trail behind it fading
/// to nothing over `COMET_TRAIL` of the room to the next one
pub fn comet_levels(cells: usize, step: u64) -> Vec<f32> {
    if cells == 0 {
        return Vec::new();
    }
    let first = ((step % COMET_LAP) * cells as u64 / COMET_LAP) as usize;
    let room = cells as f32 / COMET_HEADS as f32;
    let trail = (room * COMET_TRAIL).max(1.0);
    (0..cells)
        .map(|cell| {
            // how far behind the closest head ahead of it, in its own room
            let behind = (first + cells - cell) % cells;
            let behind = behind as f32 % room;
            let level = 1.0 - behind / trail;
            if level > 0.0 { level * level } else { 0.0 }
        })
        .collect()
}

/// The comets in `color` at `step` around `area`'s border, over what is drawn there in `buf`
/// (MAX-286): the lines, the title, the buttons, the scrollbar's track, not its thumb. Every
/// cell takes `under` (`comet_under`), blended toward `color` by its brightness, the bright
/// ones bold; when no blend is possible the bright cells take `color`, the others `under`
pub fn draw_border_comet(buf: &mut Buffer, area: Rect, color: Color, under: Color, step: u64) {
    let cells = perimeter(area.intersection(buf.area));
    for (&(x, y), level) in cells.iter().zip(comet_levels(cells.len(), step)) {
        let cell = &mut buf[(x, y)];
        if cell.symbol() == THUMB {
            continue;
        }
        let solid = level >= COMET_SOLID;
        let fallback = if solid { color } else { under };
        cell.set_fg(blend(under, color, level).unwrap_or(fallback));
        if solid {
            cell.modifier.insert(Modifier::BOLD);
        }
    }
}

#[cfg(test)]
#[path = "../tests/ui/animation.rs"]
mod tests;
