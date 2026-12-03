use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Clear, Padding, Paragraph},
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::App,
    clock,
    commands::Access,
    configs::{KeyPattern, Level, ReadLevel, ThemeConfig, keybindings::KeyBindingDialogAction},
    overlays::{ClientBrowser, ClientRow, PopupTarget},
    ui::{
        common::popup_area,
        popups::{Hints, cut, hint_spans, popup_block},
    },
};

/// The popup's inner width at most, as the marks and notifications popups
const WIDTH: usize = 72;
const EMPTY: &str = "No API client connected";

/// The API clients popup (MAX-286): the `[api]` levels every client has, then one row per
/// client: its name in the palette's `api` color, when it connected, its jobs or idle, its
/// last command and when, what the user let it do always; the selected one reversed. Asking
/// to disconnect one, the question under the list and its own buttons
pub fn render_clients_popup(
    app: &App,
    browser: &ClientBrowser,
    frame: &mut Frame,
    theme: &ThemeConfig,
    targets: &mut Vec<(Rect, PopupTarget)>,
) -> Rect {
    // the popup's own keys, as typed
    let key = |c| {
        Some(KeyPattern {
            code: KeyCode::Char(c),
            modifiers: KeyModifiers::NONE,
        })
    };
    let close = (app.key_resolver)
        .dialog_keys(KeyBindingDialogAction::Close)
        .into_iter()
        .next();
    let buttons = match browser.confirm {
        Some(_) => vec![
            (key('y'), PopupTarget::ClientConfirm, "Disconnect"),
            (key('n'), PopupTarget::ClientCancel, "Cancel"),
        ],
        None => vec![
            (key('d'), PopupTarget::ClientDisconnect, "Disconnect"),
            (
                close,
                PopupTarget::Hint(KeyBindingDialogAction::Close),
                "Close",
            ),
        ],
    };
    let buttons = buttons
        .into_iter()
        .map(|(key, target, label)| (key.map(|key| (key, target)).into_iter().collect(), label));
    let (line, spots) = hint_spans(buttons, theme);
    let hints = Hints {
        line,
        spots: Vec::new(),
    };

    let access = levels(app);
    let texts: Vec<(String, String)> = browser.rows.iter().map(row_text).collect();
    let name_width = texts
        .iter()
        .map(|(name, _)| name.width())
        .max()
        .unwrap_or(0);
    let body = (texts.iter())
        .map(|(_, rest)| name_width + 2 + rest.width())
        .chain([access.width(), EMPTY.width()])
        .max()
        .unwrap_or(0)
        .min(WIDTH);
    let question = (browser.confirm)
        .and_then(|row| browser.rows.get(row))
        .map(|row| format!("Disconnect {}? Its jobs are cancelled", row.label()));
    // the levels and a blank row above the list, the question and a blank row under it
    let rows = 2 + browser.rows.len().max(1) + question.as_ref().map_or(0, |_| 2);
    let width = (body as u16).max(hints.line.width() as u16) + 4;
    let area = popup_area(frame.area(), width, rows as u16 + 3);

    let block = popup_block("API clients", &hints, theme).padding(Padding::new(1, 1, 0, 1));
    frame.render_widget(Clear, area);
    let mut inner = block.inner(area);
    frame.render_widget(block, area);
    let (x, y) = (area.x + 2, area.bottom().saturating_sub(1));
    for (start, width, target) in spots {
        let button = Rect::new(x.saturating_add(start), y, width, 1).intersection(area);
        if !button.is_empty() {
            targets.push((button, target));
        }
    }

    let muted = Style::default().fg(theme.palette.text_muted);
    let room = inner.width as usize;
    frame.render_widget(
        Paragraph::new(Span::styled(cut(&access, room), muted)),
        inner,
    );
    inner.y += 2;
    inner.height = inner.height.saturating_sub(2);
    if browser.rows.is_empty() {
        frame.render_widget(Paragraph::new(Span::styled(EMPTY, muted)), inner);
        return area;
    }
    if let Some(question) = question {
        let at = Rect::new(inner.x, inner.bottom().saturating_sub(1), inner.width, 1);
        let warn = Style::default()
            .fg(theme.palette.text_warn)
            .add_modifier(Modifier::BOLD);
        frame.render_widget(Paragraph::new(Span::styled(cut(&question, room), warn)), at);
        inner.height = inner.height.saturating_sub(2);
    }

    // from the row that keeps the selection in view; each row is a click target
    let visible = inner.height as usize;
    let first = (browser.selected + 1).saturating_sub(visible);
    let lines: Vec<Line> = (texts.into_iter().enumerate().skip(first).take(visible))
        .map(|(idx, (name, rest))| {
            let mut base = Style::default().fg(theme.palette.text);
            if idx == browser.selected {
                base = base.add_modifier(Modifier::REVERSED);
            }
            let row_area = Rect::new(inner.x, inner.y + (idx - first) as u16, inner.width, 1);
            targets.push((row_area, PopupTarget::ClientRow(idx)));
            let pad = name_width.saturating_sub(name.width()) + 2;
            let rest = cut(&rest, room.saturating_sub(name_width + 2));
            let fill = room.saturating_sub(name_width + 2 + rest.width());
            Line::from(vec![
                Span::styled(
                    name,
                    base.fg(theme.palette.api).add_modifier(Modifier::BOLD),
                ),
                Span::styled(" ".repeat(pad), base),
                Span::styled(rest, base),
                Span::styled(" ".repeat(fill), base),
            ])
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
    area
}

/// What every client may do, from `[api]`: `Access: read on · control on · device off`
fn levels(app: &App) -> String {
    let api = app.settings().api;
    let read = match api.read {
        ReadLevel::On => "on",
        ReadLevel::Off => "off",
    };
    let level = |level| match level {
        Level::Off => "off",
        Level::Ask => "ask",
        Level::On => "on",
    };
    format!(
        "Access: read {read} · control {} · device {}",
        level(api.control),
        level(api.device)
    )
}

/// A row's name, and the rest: `since 10:42:17 · at work · job 3 waits for text · mark a at
/// 10:43:02 · always device`
fn row_text(row: &ClientRow) -> (String, String) {
    let time = |at| clock::format(at, "%H:%M:%S");
    let mut parts = vec![format!("since {}", time(row.since))];
    if row.working {
        parts.push("at work".to_string());
    }
    if let Some(text) = &row.narration {
        parts.push(format!("\u{201c}{text}\u{201d}"));
    }
    parts.push(match row.jobs.as_slice() {
        [] => "idle".to_string(),
        [(id, wait)] => format!("job {id} waits for {wait}"),
        jobs => format!("{} jobs", jobs.len()),
    });
    if let Some((line, at)) = &row.last {
        parts.push(format!("{line} at {}", time(*at)));
    }
    if !row.always.is_empty() {
        let always: Vec<&str> = (row.always.iter())
            .map(|access| match access {
                Access::Read => "read",
                Access::Control => "control",
                Access::Device => "device",
            })
            .collect();
        parts.push(format!("always {}", always.join(", ")));
    }
    (row.label(), parts.join(" · "))
}
