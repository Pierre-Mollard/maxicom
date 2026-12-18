/// View, render screen from state (app)
/// Using the 'ratatui' crate
pub mod animation;
pub mod comments;
pub mod common;
pub mod data_display;
pub mod layout;
pub mod lines;
pub mod narration;
pub mod plot;
pub mod popups;
pub mod raw_side;
pub mod status_bar;
pub mod terminal;
pub mod transfer_row;

use ratatui::{
    Frame,
    layout::Rect,
    text::Line,
    widgets::{Block, Borders},
};

use crate::{
    app::{
        App,
        types::{ClickAction, ClickTarget, FrameAreas, SideHandle, SidePanel, ViewportSize},
    },
    configs::{KeyBindingAction, KeywordHighlight, Mode, ThemeConfig},
    overlays::{Overlay, PopupTarget},
    ui::{
        common::{
            border_style_for, monitor_bottom_targets, monitor_bottom_title, monitor_title,
            monitor_title_targets,
        },
        layout::{LayoutWarning, ScreenLayout},
        lines::{render_input_prompt, render_monitor},
        plot::render_plot_panel,
        popups::{
            alert::{
                Detached, render_ask_popup, render_confirm_quit_popup, render_delete_link_popup,
                render_detached_popup, render_disconnected_popup, render_error_popup,
                render_loading_popup, render_no_device_popup, render_restore_popup,
            },
            clients::render_clients_popup,
            command_line::render_command_line,
            directory::{render_directory_popup, render_link_form_popup},
            filepath::{render_filepath_popup, render_screenshot_popup},
            help::render_help_popup,
            marks::render_marks_popup,
            menu::render_action_menu,
            notices::render_notices_popup,
            notifications::{render_busy, render_notifications},
            profiles::render_profiles_popup,
            query::render_query_popup,
            reconfigure::render_reconfigure_popup,
            resize::render_resize_popup,
            sessions::render_sessions_popup,
            settings::render_settings_popup,
            triggers::render_triggers_popup,
        },
        status_bar::{CompiledStatusBar, render_status_bar},
        terminal::{draw_mark_letters, render_vt100_terminal},
        transfer_row::render_transfer_row,
    },
};

/// The buttons in the history border's top-right, with what a click runs: for the mouse,
/// with the status bar hidden too (MAX-128). Plain glyphs every font has
const BORDER_BUTTONS: [(&str, KeyBindingAction); 3] = [
    ("[?]", KeyBindingAction::Help),
    ("[≡]", KeyBindingAction::Settings),
    ("[×]", KeyBindingAction::Quit),
];

#[derive(Debug, PartialEq, Eq)]
pub enum PostRenderEffect {
    None,
    LayoutWarnings(Vec<LayoutWarning>),
    _CopyToClipboard(String),
}

pub fn render(
    app: &mut App,
    theme: &ThemeConfig,
    frame: &mut Frame,
    highlights: &[KeywordHighlight],
    status_bar: &CompiledStatusBar,
) -> PostRenderEffect {
    let root_area = frame.area();
    let root_backdrop = Block::default().style(*theme.ui.background);
    frame.render_widget(root_backdrop, root_area);

    app.set_screen_size(root_area.width, root_area.height);
    let mut layout = ScreenLayout::compute(root_area, app);
    // the dump's first showing: its panel fits a group of bytes a line
    if let Some(split) = layout.raw_split_area
        && app.fit_dump_once(split)
    {
        layout = ScreenLayout::compute(root_area, app);
    }
    app.set_frame_areas(FrameAreas {
        content: layout.content_area,
        raw_side: layout.raw_side_area,
        plot: layout.plot_area,
    });
    app.frame_map_mut().clear();
    let settings = app.settings();
    let sides = [
        (
            SidePanel::Raw,
            layout.raw_side_area.zip(layout.raw_split_area),
            settings.raw_side.orientation,
        ),
        (
            SidePanel::Plot,
            layout.plot_area.zip(layout.plot_split_area),
            settings.plot_side.orientation,
        ),
    ];
    for (side, areas, orientation) in sides {
        if let Some((panel, split)) = areas {
            let handle = SideHandle::new(side, panel, split, orientation);
            app.frame_map_mut().side_handles.push(handle);
        }
    }
    let borders = if app.show_borders() { 2 } else { 0 };
    // in the right border, the scrollbar takes no column of the view
    let in_border = |area: &Rect| borders > 0 && area.right() == layout.monitor_outer.right();
    let scrollbar = (layout.scrollbar_area)
        .filter(|area| !in_border(area))
        .map_or(0, |area| area.width);
    app.update_viewport(ViewportSize {
        frame_cols: borders + scrollbar,
        ..ViewportSize::new(layout.content_area.width, layout.content_area.height)
    });

    if app.show_borders() {
        let border_style = border_style_for(
            layout.focus_target,
            app.focus_target(),
            app.is_app_focused(),
            theme,
        );

        // the title gets the top border between its corners, but for the buttons and a dash
        // before them (MAX-137)
        let outer = layout.monitor_outer;
        let buttons: String = BORDER_BUTTONS.iter().map(|(text, _)| *text).collect();
        let buttons_width = buttons.chars().count() as u16;
        let room = outer.width.saturating_sub(3 + buttons_width);
        let title = monitor_title(app, &outer, room);
        let targets = monitor_title_targets(&title, outer, *theme.ui.hover);
        app.frame_map_mut().click_targets.extend(targets);
        let mut block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .style(*theme.ui.background)
            .title(title);

        // the pan shows once: in the status bar when it is drawn with a pan variable, else here;
        // and in terminal mode the bar can take this bottom border (MAX-135, MAX-139), as the
        // search bar does while it's shown (MAX-218)
        let bar_in_border = layout
            .status_bar_area
            .is_some_and(|bar| bar.y + 1 == outer.bottom());
        let pan_in_bar = layout.status_bar_area.is_some() && status_bar.shows_pan();
        let search_in_border = app.is_search_bar_shown() && !app.search_bar_row();
        if !bar_in_border && !pan_in_bar && !search_in_border {
            for bottom_title in monitor_bottom_title(app, theme) {
                block = block.title_bottom(bottom_title);
            }
            let targets = monitor_bottom_targets(app, outer, *theme.ui.hover);
            app.frame_map_mut().click_targets.extend(targets);
        }

        // right-aligned in the top border, inside its corner
        let mut x = outer.right().saturating_sub(1 + buttons_width);
        block = block.title(Line::styled(buttons, border_style).right_aligned());
        for (text, action) in BORDER_BUTTONS {
            let width = text.chars().count() as u16;
            let cell = Rect::new(x, outer.y, width, 1).intersection(outer);
            if !cell.is_empty() {
                app.frame_map_mut().click_targets.push(ClickTarget {
                    area: cell,
                    action: ClickAction::Run(action),
                    hover: Some(*theme.ui.hover),
                });
            }
            x += width;
        }

        frame.render_widget(block, layout.monitor_outer);
    }

    let post_effect = match app.settings().mode {
        Mode::Terminal => {
            render_vt100_terminal(
                app,
                frame,
                (layout.content_area, layout.timestamp_gutter),
                layout.raw_side_area,
                layout.scrollbar_area,
                theme,
                highlights,
            );
            let (content, gutter) = (layout.content_area, layout.timestamp_gutter);
            draw_mark_letters(app, frame.buffer_mut(), content, gutter, theme);
            PostRenderEffect::None
        }
        Mode::Line => render_monitor(
            app,
            frame,
            layout.content_area,
            layout.raw_side_area,
            layout.scrollbar_area,
            theme,
            highlights,
        ),
    };

    if let Some(plot_area) = layout.plot_area {
        let targets = render_plot_panel(app, frame, plot_area, theme);
        app.frame_map_mut().click_targets.extend(targets);
        if let Some(raw_area) = layout.raw_side_area {
            join_side_borders(frame.buffer_mut(), raw_area, plot_area);
        }
    }

    // the side panels' borders meet the app's (MAX-230)
    if app.show_borders() {
        let settings = app.settings();
        let panels = [
            (layout.raw_side_area, settings.raw_side.orientation),
            (layout.plot_area, settings.plot_side.orientation),
        ];
        for (area, orientation) in panels {
            if let Some(area) = area {
                let (outer, scrollbar) = (layout.monitor_outer, layout.scrollbar_area);
                join_panel_to_frame(frame.buffer_mut(), outer, area, orientation, scrollbar);
            }
        }
    }

    if let Some(prompt_rect) = layout.prompt_area {
        render_input_prompt(app, frame, prompt_rect, theme);
    }

    // a client at work: the comets run around the history's box and the line-mode prompt's,
    // over their titles, buttons and scrollbar, with the mode badge's sweep (MAX-298); the
    // status bar drawn after keeps its own colors (MAX-286)
    if app.show_borders() && app.settings().ui.animations && app.client_active() {
        let (api, step) = (theme.palette.api, app.animation_step());
        let dark = (theme.ui.status_bar.bg).unwrap_or(ratatui::style::Color::Black);
        let buf = frame.buffer_mut();
        for area in std::iter::once(layout.monitor_outer).chain(layout.prompt_area) {
            animation::draw_border_comet(buf, area, api, dark, step);
        }
        app.drew_animation();
    }

    if let Some(transfer_rect) = layout.transfer_area {
        let targets = render_transfer_row(app, frame, transfer_rect, theme);
        app.frame_map_mut().click_targets.extend(targets);
    }

    if let Some(status_rect) = layout.status_bar_area {
        let (targets, swept) = render_status_bar(app, frame, status_rect, theme, status_bar);
        app.frame_map_mut().click_targets.extend(targets);
        if swept {
            app.drew_animation();
        }
    }

    // what the clients narrate, over the view, under the popups (MAX-298)
    narration::render_narrations(app, frame, layout.monitor_outer, theme);

    render_active_overlay(app, frame, theme, layout.status_bar_area);

    // the part under the pointer: of the popup when one is open, the menu showing it as its
    // selection; else a border button or search bar hint (MAX-131)
    if let Some((x, y)) = app.pointer() {
        let map = app.frame_map();
        let hovered = if map.popup.is_some() {
            map.popup_target_at(x, y)
                .filter(|(_, target)| !matches!(target, PopupTarget::MenuItem(_)))
                .map(|(area, target)| {
                    // a list's row is one bar, as the selected one: a color doesn't read reversed
                    let is_row = matches!(
                        target,
                        PopupTarget::DirectoryRow(_)
                            | PopupTarget::SessionRow(_)
                            | PopupTarget::MarkRow(_)
                            | PopupTarget::ClientRow(_)
                            | PopupTarget::TriggerRow(_)
                            | PopupTarget::ProfileRow(_)
                    );
                    if is_row {
                        let plain = ratatui::style::Style::default().fg(theme.palette.text);
                        frame.buffer_mut().set_style(area, plain);
                    }
                    if map.popup_buttons.contains(&area) {
                        return (area, popups::button_hover(theme));
                    }
                    (area, *theme.ui.hover)
                })
                .or_else(|| Some((map.popup_scrollbar?.part_at(x, y)?, *theme.ui.hover)))
        } else {
            map.click_target_at(x, y)
                .and_then(|target| Some((target.area, target.hover?)))
                .or_else(|| Some((map.scrollbar_part_at(x, y)?, *theme.ui.hover)))
                .or_else(|| Some((map.side_handle_at(x, y)?.area, *theme.ui.hover)))
        };
        if let Some((area, style)) = hovered {
            frame.buffer_mut().set_style(area, style);
        }
    }

    if let Some((label, since)) = app.busy() {
        render_busy(label, since, frame, theme);
    }
    let toasts = render_notifications(&app.notifications, frame, theme);
    // their time starts when they're first seen (MAX-228)
    let ids: Vec<u64> = toasts.iter().map(|(_, id)| *id).collect();
    app.notifications.shown(ids, std::time::Instant::now());
    app.frame_map_mut().toasts = toasts;

    if !layout.warnings.is_empty() {
        PostRenderEffect::LayoutWarnings(layout.warnings)
    } else {
        post_effect
    }
}

/// The open popup, `status_bar` the status bar's area when it is drawn: the command line can
/// take its place (MAX-12)
fn render_active_overlay(
    app: &mut App,
    frame: &mut Frame,
    theme: &ThemeConfig,
    status_bar: Option<Rect>,
) {
    let mut targets = std::mem::take(&mut app.frame_map_mut().popup_targets);
    let resolver = &app.key_resolver;
    let mut command_line_prompt = None;
    let area = match app.overlay() {
        Some(Overlay::Settings(dialog)) => {
            render_settings_popup(app, dialog, frame, theme, &mut targets)
        }
        Some(Overlay::Help(dialog)) => render_help_popup(app, dialog, frame, theme, &mut targets),
        Some(Overlay::TerminalSize(dialog)) => {
            render_resize_popup(dialog, resolver, frame, theme, &mut targets)
        }
        Some(Overlay::LinkSettings(dialog)) => {
            render_reconfigure_popup(dialog, resolver, frame, theme, &mut targets)
        }
        Some(Overlay::FilePath(dialog)) => {
            render_filepath_popup(dialog, resolver, frame, theme, &mut targets)
        }
        Some(Overlay::Screenshot(dialog)) => {
            render_screenshot_popup(dialog, resolver, frame, theme, &mut targets)
        }
        Some(Overlay::DeviceDisconnected) => {
            let (kind, label, reason) = (app.link_kind(), app.link_label(), app.lost_reason());
            render_disconnected_popup(kind, label, reason, resolver, frame, theme, &mut targets)
        }
        Some(Overlay::DeviceDetached) => {
            let (kind, label, reason) = (app.link_kind(), app.link_label(), app.lost_reason());
            let reason = match app.is_link_opening() {
                true => Detached::Opening,
                false => Detached::Waiting(reason),
            };
            render_detached_popup(kind, label, reason, resolver, frame, theme, &mut targets)
        }
        Some(Overlay::NoDevice) => render_no_device_popup(resolver, frame, theme, &mut targets),
        Some(Overlay::Error(err)) => render_error_popup(err, resolver, frame, theme, &mut targets),
        Some(Overlay::ConfirmQuit) => {
            render_confirm_quit_popup(resolver, frame, theme, &mut targets)
        }
        Some(Overlay::RestoreSession(session)) => {
            render_restore_popup(session, resolver, frame, theme, &mut targets)
        }
        Some(Overlay::Sessions(browser)) => {
            render_sessions_popup(browser, resolver, frame, theme, &mut targets)
        }
        Some(Overlay::Triggers(browser)) => {
            render_triggers_popup(app, browser, frame, theme, &mut targets)
        }
        Some(Overlay::Profiles(browser)) => {
            render_profiles_popup(app, browser, frame, theme, &mut targets)
        }
        Some(Overlay::Marks(browser)) => {
            render_marks_popup(app, browser, frame, theme, &mut targets)
        }
        Some(Overlay::Notices(browser)) => {
            render_notices_popup(app, browser, frame, theme, &mut targets)
        }
        Some(Overlay::Clients(browser)) => {
            render_clients_popup(app, browser, frame, theme, &mut targets)
        }
        Some(Overlay::Query(view)) => render_query_popup(app, view, frame, theme, &mut targets),
        Some(Overlay::Directory(directory)) => {
            render_directory_popup(app, directory, frame, theme, &mut targets)
        }
        Some(Overlay::LinkForm(form)) => {
            render_link_form_popup(form, resolver, frame, theme, &mut targets)
        }
        Some(Overlay::DeleteLink(link)) => {
            render_delete_link_popup(link, resolver, frame, theme, &mut targets)
        }
        Some(Overlay::ClientAsk(_)) => match app.asked() {
            Some(ask) => render_ask_popup(ask, resolver, frame, theme, &mut targets),
            None => return,
        },
        Some(Overlay::Loading) => match app.group_load() {
            Some(load) => render_loading_popup(load, resolver, frame, theme, &mut targets),
            None => return,
        },
        Some(Overlay::ActionMenu(menu)) => {
            render_action_menu(menu, resolver, frame, theme, &mut targets)
        }
        Some(Overlay::CommandLine(command_line)) => {
            let (area, prompt) =
                render_command_line(app, command_line, status_bar, frame, theme, &mut targets);
            command_line_prompt = Some(prompt);
            area
        }
        None => return,
    };
    // a list's scrollbar the mouse holds, not a part it picks (MAX-221)
    let map = app.frame_map_mut();
    map.popup_scrollbar = targets.iter().find_map(|(_, target)| match target {
        PopupTarget::Scrollbar(bar) => Some(*bar),
        _ => None,
    });
    map.popup_buttons = (targets.iter())
        .filter(|(_, target)| *target == PopupTarget::Button)
        .map(|(area, _)| *area)
        .collect();
    targets
        .retain(|(_, target)| !matches!(target, PopupTarget::Scrollbar(_) | PopupTarget::Button));
    map.popup = Some(area);
    map.popup_targets = targets;
    map.command_line = command_line_prompt;
}

/// A side panel's border meets the app's where it reaches it: `├` `┤` at the ends of a
/// bottom panel's, `┬` `┴` of a right panel's (MAX-230). A title, a button or the scrollbar
/// over that cell is left alone.
fn join_panel_to_frame(
    buf: &mut ratatui::buffer::Buffer,
    outer: Rect,
    panel: Rect,
    orientation: crate::configs::settings::RawSideOrientation,
    scrollbar: Option<Rect>,
) {
    use crate::configs::settings::RawSideOrientation;
    let (right, bottom) = (
        outer.right().saturating_sub(1),
        outer.bottom().saturating_sub(1),
    );
    let joints = match orientation {
        RawSideOrientation::Bottom => [
            (panel.x == outer.x + 1, (outer.x, panel.y), "│", "├"),
            (panel.right() == right, (right, panel.y), "│", "┤"),
        ],
        RawSideOrientation::Right => [
            (panel.y == outer.y + 1, (panel.x, outer.y), "─", "┬"),
            (panel.bottom() == bottom, (panel.x, bottom), "─", "┴"),
        ],
    };
    let on_scrollbar =
        |(x, y)| scrollbar.is_some_and(|bar| bar.contains(ratatui::layout::Position::new(x, y)));
    for (reaches, at, line, joint) in joints {
        if !reaches || on_scrollbar(at) {
            continue;
        }
        if let Some(cell) = buf.cell_mut(at)
            && cell.symbol() == line
        {
            cell.set_symbol(joint);
        }
    }
}

/// The raw panel's border ends on the plot's separator: `┴` where a right raw panel's meets a
/// bottom plot's, `┤` where a bottom raw panel's meets a right plot's (MAX-230). A title over
/// that cell is left alone.
fn join_side_borders(buf: &mut ratatui::buffer::Buffer, raw: Rect, plot: Rect) {
    let (at, line, joint) = if plot.y == raw.bottom() {
        ((raw.x, plot.y), "─", "┴")
    } else if plot.x == raw.right() {
        ((plot.x, raw.y), "│", "┤")
    } else {
        return;
    };
    if let Some(cell) = buf.cell_mut(at)
        && cell.symbol() == line
    {
        cell.set_symbol(joint);
    }
}

#[cfg(test)]
#[path = "tests/ui.rs"]
mod tests;
