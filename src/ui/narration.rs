//! The narration banner (MAX-298): what each API client says it is doing (`narrate`), in a
//! popup with no border at the top of the view, centered: its name, then its text, on the
//! palette's `api` color, softened by the bar's. It's still, but for a text too long, which slides. It takes no key and no click: the view under it works as usual
use ratatui::{
    Frame,
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::Clear,
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{
    app::App,
    configs::ThemeConfig,
    ui::{animation::lit_colors, popups::cut},
};

/// How many clients' banners show at once, one under the other
const MAX_BANNERS: usize = 3;

/// A banner's width at most, margins included
const MAX_WIDTH: u16 = 80;

/// A banner's rows: its text's, and half a row of margin over and under it, drawn with half
/// blocks: it stands off the view's text, and two banners off each other
const HEIGHT: u16 = 3;

/// Blank columns at each end of the text's row
const MARGIN: u16 = 2;

/// Between the client's name and its text
const SEPARATOR: &str = " · ";

/// How much of the `api` color the background takes: one still color, only the mode badge
/// moves while a client is at work (user, 2026-12-15)
const LEVEL: f32 = 0.45;

/// How far from the `api` color to white the text is, and the name
const INK: (f32, f32) = (0.75, 1.0);

/// Animation steps a sliding text stays on its start: 2 s, the time to begin reading
const HOLD: u64 = 50;

/// Animation steps per column it slides: 6 columns a second, a reading pace
const SLIDE: u64 = 4;

/// What follows a sliding text before it comes again
const AGAIN: &str = "   •   ";

/// The banners over `view`, the history's box (or the terminal's): one per client narrating,
/// from the view's first row, `MAX_BANNERS` at most, each fitting the view; none when the
/// setting is off or the view too small
pub fn render_narrations(app: &mut App, frame: &mut Frame, view: Rect, theme: &ThemeConfig) {
    if !app.settings().ui.narration_banner {
        return;
    }
    let top = view.y + u16::from(app.show_borders());
    let room = view.width.saturating_sub(4).min(MAX_WIDTH);
    // the animations off, a long text is cut
    let step = (app.settings().ui.animations).then(|| app.animation_step());
    let mut drew = false;
    let banners = app.narrations().into_iter().take(MAX_BANNERS);
    for (y, (label, text, since)) in (top..).step_by(usize::from(HEIGHT)).zip(banners) {
        if room < 20 || y + HEIGHT > view.bottom() {
            break;
        }
        let inner = usize::from(room - 2 * MARGIN);
        let name = cut(&label, inner / 3);
        let text_room = inner - name.width() - SEPARATOR.width();
        let shown = match step {
            Some(step) => slid(text, text_room, step.saturating_sub(since)),
            None => cut(text, text_room),
        };
        let width = (name.width() + SEPARATOR.width() + shown.width()) as u16 + 2 * MARGIN;
        let area = Rect::new(view.x + (view.width - width) / 2, y, width, HEIGHT);
        // a blank column on each side, so the view's text doesn't touch it
        let around = Rect::new(area.x - 1, y, width + 2, HEIGHT);
        frame.render_widget(Clear, around);
        frame.buffer_mut().set_style(around, *theme.ui.background);
        draw_banner(frame.buffer_mut(), area, (&name, &shown), theme);
        drew |= step.is_some() && text.width() > text_room;
    }
    if drew {
        app.drew_animation();
    }
}

/// A banner in `area`: the half blocks, the client's `name` and its `text`. Where no blend is
/// possible, on the plain `api` color
fn draw_banner(buf: &mut Buffer, area: Rect, (name, text): (&str, &str), theme: &ThemeConfig) {
    let (top, middle, bottom) = (area.y, area.y + 1, area.y + 2);
    let x = area.x + MARGIN;
    let text_x = x + (name.width() + SEPARATOR.width()) as u16;
    buf.set_string(
        x,
        middle,
        name,
        Style::default().add_modifier(Modifier::BOLD),
    );
    buf.set_string(
        text_x - SEPARATOR.width() as u16,
        middle,
        SEPARATOR,
        Style::default(),
    );
    buf.set_string(text_x, middle, text, Style::default());

    let api = theme.palette.api;
    // the bar's background, as the badge's; a named one can't be blended: the default gray then
    let behind = match theme.ui.status_bar.bg {
        Some(rgb @ Color::Rgb(..)) => rgb,
        _ => Color::Rgb(0x2d, 0x2f, 0x38),
    };
    for x in area.left()..area.right() {
        let ink = if x < text_x { INK.1 } else { INK.0 };
        let (fg, bg) = lit_colors(api, behind, LEVEL, ink).unwrap_or((Color::Black, api));
        buf[(x, middle)].set_fg(fg).set_bg(bg);
        let outside = *theme.ui.background;
        buf[(x, top)].set_symbol("▄").set_style(outside).set_fg(bg);
        buf[(x, bottom)]
            .set_symbol("▀")
            .set_style(outside)
            .set_fg(bg);
    }
}

/// `text` in `width` columns, `steps` animation steps after it came: whole when it fits; else
/// it stays on its start (`HOLD`), slides to its end and comes again after `AGAIN`, round and
/// round. A wide char half in the view is a blank
fn slid(text: &str, width: usize, steps: u64) -> String {
    if text.width() <= width {
        return text.to_string();
    }
    let round = text.width() + AGAIN.width();
    let period = HOLD + round as u64 * SLIDE;
    let offset = ((steps % period).saturating_sub(HOLD) / SLIDE) as usize;
    let mut shown = String::new();
    let mut column = 0;
    for ch in text.chars().chain(AGAIN.chars()).cycle() {
        let end = column + ch.width().unwrap_or(0);
        if column >= offset + width {
            break;
        }
        if column >= offset && end <= offset + width {
            shown.push(ch);
        } else {
            let seen = end.min(offset + width).saturating_sub(column.max(offset));
            shown.extend(std::iter::repeat_n(' ', seen));
        }
        column = end;
    }
    shown
}

#[cfg(test)]
#[path = "../tests/ui/narration.rs"]
mod tests;
