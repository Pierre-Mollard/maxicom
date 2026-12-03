//! The narration banner (MAX-298): what each API client says it is doing (`narrate`), in a
//! box at the top of the view, centered, its name on the border, in the palette's `api` color
//! with the comets around it, its text as dim as the border under them. It takes no key and no
//! click: the view under it works as usual
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::App,
    configs::ThemeConfig,
    ui::{animation, popups::cut},
};

/// How many clients' banners show at once, one under the other
const MAX_BANNERS: usize = 3;

/// A banner's width at most, borders included
const MAX_WIDTH: u16 = 80;

/// The banners over `view`, the history's box (or the terminal's): one per client narrating,
/// from its second row, `MAX_BANNERS` at most, each fitting the view; none when the setting is
/// off or the view too small
pub fn render_narrations(app: &mut App, frame: &mut Frame, view: Rect, theme: &ThemeConfig) {
    if !app.settings().ui.narration_banner {
        return;
    }
    let top = view.y + u16::from(app.show_borders());
    let room = view.width.saturating_sub(4).min(MAX_WIDTH);
    let api = theme.palette.api;
    let dark = (theme.ui.status_bar.bg).unwrap_or(Color::Black);
    let (animate, step) = (app.settings().ui.animations, app.animation_step());
    // the text as the border's cells no comet is on, breathing with them
    let text_color = match animate {
        true => animation::comet_color(api, dark, 0.0, step),
        false => api,
    };
    let narrations: Vec<(String, String)> = (app.narrations().into_iter())
        .take(MAX_BANNERS)
        .map(|(label, text)| (label, text.to_string()))
        .collect();
    let mut drew = false;
    for (at, (label, text)) in narrations.iter().enumerate() {
        let y = top + 3 * at as u16;
        if room < 10 || y + 3 > view.bottom() {
            break;
        }
        let title = format!(" {} ", cut(label, room as usize - 4));
        let text = cut(text, room as usize - 4);
        let width = (text.width().max(title.width()) as u16 + 4).min(room);
        let area = Rect::new(view.x + (view.width - width) / 2, y, width, 3);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(api))
            .title(Span::styled(
                title,
                Style::default().add_modifier(Modifier::BOLD),
            ))
            .style(*theme.ui.background);
        let line = Line::from(Span::styled(text, Style::default().fg(text_color)));
        frame.render_widget(Clear, area);
        frame.render_widget(Paragraph::new(line).centered().block(block), area);
        if animate {
            animation::draw_border_comet(frame.buffer_mut(), area, api, dark, step);
            drew = true;
        }
    }
    if drew {
        app.drew_animation();
    }
}
