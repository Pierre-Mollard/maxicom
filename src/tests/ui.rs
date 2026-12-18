//! Whole-frame rendering through `render`, on a test backend.

use super::*;
use crate::app::search::SearchDirection;
use crate::{
    app::{
        UpdateEffect,
        selection::{CopySide, LogicalPosition},
    },
    capture::{Screenshot, ScreenshotFormat, Stream},
    commands::{Origin, report::Note},
    configs::{
        KeyBindingsConfig, KeyResolver, LineDisplayMode, RawSideView, SettingsConfig, TextEncoding,
    },
    inputs::{Action, AppAction, CopyModeAction, DialogAction, HistoryAction, SearchModeAction},
    link::{Address, LinkConfig},
    notification::ToastLevel,
    overlays::{
        CommandLine, ErrorDialog, FilePathDialog, HelpDialog, LineSettingsDialog, ResizeDialog,
        ScreenshotDialog, SettingKey, SettingsDialog,
    },
};
use crossterm::event::{Event, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend};

struct Harness {
    app: App,
    theme: ThemeConfig,
    status_bar: CompiledStatusBar,
    terminal: Terminal<TestBackend>,
    highlights: Vec<KeywordHighlight>,
}

impl Harness {
    /// Line mode, no timestamps, `display_mode`, on a `w`x`h` screen
    fn line_mode(display_mode: LineDisplayMode, w: u16, h: u16) -> Self {
        Self::line_mode_with(display_mode, w, h, |_| {})
    }

    /// Same, with settings that must be set before the app is built (history size)
    fn line_mode_with(
        display_mode: LineDisplayMode,
        w: u16,
        h: u16,
        tweak: impl FnOnce(&mut SettingsConfig),
    ) -> Self {
        let mut settings = SettingsConfig::default();
        settings.mode = Mode::Line;
        settings.show_timestamps = false;
        // the rows the tests expect have no border and a 2-column inset "│ " prefix,
        // whatever the defaults, and their small screens aren't compact (MAX-136)
        settings.ui.show_borders = false;
        settings.ui.status_bar.layout = crate::configs::StatusBarLayout::Border;
        settings.line_mode.prefix_place = crate::configs::settings::PrefixPlace::Inset;
        settings.line_mode.inset_prefix = crate::configs::settings::InsetPrefix {
            line: String::from("│ "),
            wrap: String::from("│ "),
            partial: String::from("│…"),
        };
        settings.ui.hide_borders_below = [0, 0];
        settings.ui.hide_scrollbar_below = [0, 0];
        settings.ui.hide_status_bar_below = [0, 0];
        // a fixed clock: two frames compared whole can straddle a second (MAX-210)
        settings.ui.status_bar.time_format = String::from("--:--:--");
        settings.line_mode.display_mode = display_mode;
        tweak(&mut settings);
        let theme = ThemeConfig::default();
        let status_bar = CompiledStatusBar::new(&settings.ui.status_bar, &theme);
        let app = App::new(
            settings,
            KeyResolver::try_new(&KeyBindingsConfig::default()).unwrap(),
            LinkConfig::default(),
        );
        let terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        Self {
            app,
            theme,
            status_bar,
            terminal,
            highlights: Vec::new(),
        }
    }

    fn feed(&mut self, bytes: &[u8]) {
        self.feed_as(TextEncoding::Utf8, bytes);
    }

    fn feed_as(&mut self, encoding: TextEncoding, bytes: &[u8]) {
        let offset = self.app.line_mode.rx_end();
        self.app.line_mode.feed_rx(false, encoding, offset, bytes);
    }

    /// A device read straight to terminal mode, kept with the bytes received first as
    /// `App::feed` does (MAX-290)
    fn device_rx(&mut self, bytes: &[u8], add_cr: bool, add_lf: bool, trace: bool) {
        self.app.rx_bytes.push(bytes);
        let (mode, rx) = (&mut self.app.terminal_mode, &self.app.rx_bytes);
        mode.process_device_rx(rx, TextEncoding::Utf8, bytes, add_cr, add_lf, trace);
    }

    fn scroll(&mut self, action: HistoryAction) {
        let effect = self.app.update(Action::History(action));
        assert!(matches!(effect, UpdateEffect::None));
    }

    /// Draws a frame and returns its rows as text, the session browser's preview read first
    /// and its toast shown (MAX-320)
    fn draw(&mut self) -> Vec<String> {
        while matches!(self.app.overlay(),
            Some(Overlay::Sessions(browser))
                if browser.preview_read.is_some() || browser.notice.is_some())
        {
            self.app.tick();
        }
        let Self {
            app,
            theme,
            status_bar,
            terminal,
            highlights,
        } = self;
        terminal
            .draw(|frame| {
                render(app, theme, frame, highlights, status_bar);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect()
            })
            .collect()
    }
}

/// Screen rows showing Binary data (at least one 8 digit byte), as drawn, without the last
/// column: the scrollbar, which moves with every step since it counts rows (#5d).
fn binary_rows(rows: &[String]) -> Vec<String> {
    let is_byte = |word: &str| word.len() == 8 && word.bytes().all(|b| b == b'0' || b == b'1');
    rows.iter()
        .filter(|row| row.split(|c: char| !c.is_ascii_digit()).any(is_byte))
        .map(|row| {
            let mut row = row.clone();
            row.pop();
            row
        })
        .collect()
}

/// Four lines of 120 bytes in Binary (about 14 rows each) on a screen showing about 9.
/// Bytes run through printable ASCII 32..=126 (valid UTF-8, never CR or LF), and 95 is not
/// a multiple of the 8 bytes per row, so no two views look the same.
fn tall_binary_lines() -> Harness {
    let mut h = Harness::line_mode(LineDisplayMode::Binary, 80, 12);
    for line in 0..4 {
        let mut bytes: Vec<u8> = (0..120)
            .map(|i| ((line * 120 + i) % 95 + 32) as u8)
            .collect();
        bytes.extend_from_slice(b"\r\n");
        h.feed(&bytes);
    }
    h
}

/// Scrolling moves one row at a time through entries taller than the view, every row is
/// reachable, and the top and bottom are clamped (#36).
/// How: from the bottom, scroll up one row at a time until the view stops changing; each
/// view must be the previous one moved down by one row; then page down and back to bottom.
#[test]
fn line_scroll_moves_one_row_through_tall_entries() {
    let mut h = tall_binary_lines();
    let mut views = vec![binary_rows(&h.draw())];
    loop {
        h.scroll(HistoryAction::ScrollUp(1));
        let view = binary_rows(&h.draw());
        if &view == views.last().unwrap() {
            break;
        }
        views.push(view);
        assert!(views.len() < 200, "scrolling never reached the top");
    }

    // each step shows the previous view moved down by one row: no row skipped
    for pair in views.windows(2) {
        let (below, above) = (&pair[0], &pair[1]);
        assert_eq!(above[1..], below[..below.len() - 1]);
    }
    // the top shows the first byte received (32 = 00100000)
    let top = views.last().unwrap();
    assert!(top[0].contains("00100000 00100001"), "{}", top[0]);
    // 4 entries of about 14 rows each all went by, not 3 steps
    assert!(views.len() > 40, "{} views", views.len());

    // scroll to top from the bottom lands on the same view, even with entries taller than it
    h.scroll(HistoryAction::ScrollToBottom);
    h.draw();
    h.scroll(HistoryAction::ScrollToTop);
    assert_eq!(&binary_rows(&h.draw()), top);

    // a page down from the top moves by a view height minus one row
    h.scroll(HistoryAction::ScrollDownPage);
    let paged = binary_rows(&h.draw());
    assert_eq!(paged[0], top[top.len() - 1]);
    // and scroll to bottom is back to the live view
    h.scroll(HistoryAction::ScrollToBottom);
    assert_eq!(binary_rows(&h.draw()), views[0]);
}

/// The raw panel and the byte display modes show the bytes received for a Latin1 line (#20).
/// How: "xéy" received as 78 E9 79 in Latin1, raw panel in Hex, then the main view in Hex.
#[test]
fn raw_panel_and_hex_view_show_received_bytes() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.feed_as(TextEncoding::Latin1, b"x\xE9y\n");
    let rows = h.draw();
    let line = rows.iter().find(|row| row.contains("xéy")).unwrap();
    assert!(line.contains("78 E9 79"), "{line}");
    assert!(!line.contains("C3 A9"), "{line}");

    h.app.settings_mut().raw_side.view = RawSideView::Off;
    h.app.settings_mut().line_mode.display_mode = LineDisplayMode::Hex;
    let rows = h.draw();
    assert!(
        rows.iter().any(|row| row.contains("78 E9 79 0A")),
        "{rows:#?}"
    );
}

/// A harness showing the plot `key-value` with the raw view in Hex, fed `rx` live, the plot
/// on the right at 40 %, the raw panel's place the MAX-222 tests were written for
fn plot_harness(w: u16, h: u16, rx: &[u8]) -> Harness {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, w, h);
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.app.settings_mut().plot_side = crate::configs::settings::PlotSideConfig {
        orientation: crate::configs::settings::RawSideOrientation::Right,
        split_percent: 40,
    };
    h.app.set_plots(crate::configs::plots::tests::demo_plots());
    h.app.show_plot(Some("key-value"));
    h.app.feed_rx(rx);
    h.app.notifications.dismiss_all();
    h
}

/// MAX-222: a plot takes the raw side panel's place, raw view on or off: its name in the
/// title, the window back to now on the X axis, the legend with each series' last, lowest
/// and highest value, no raw bytes. The mouse sees no raw panel there, the border drag
/// still works. Off, the raw panel is back.
/// How: two values of `temp` on an 80x16 screen, the raw view in Hex, then off, then the
/// plot off with Hex.
#[test]
fn plot_in_the_side_panel() {
    let mut h = plot_harness(80, 16, b"temp=20\ntemp=25\n");
    let rows = h.draw();
    let screen = rows.join("\n");
    assert!(screen.contains(" key-value "), "{screen}");
    assert!(screen.contains("temp 25 ↓20 ↑25"), "{screen}");
    assert!(
        screen.contains("-30s") && screen.contains("now"),
        "{screen}"
    );
    // the lines in braille dots
    let braille = |c: char| ('\u{2801}'..='\u{28FF}').contains(&c);
    assert!(rows.iter().any(|row| row.chars().any(braille)), "{screen}");
    assert!(!screen.contains("74 65 6D"), "{screen}");
    assert_eq!(h.app.frame_areas().raw_side, None);
    assert!(h.app.frame_map().side_handle(SidePanel::Plot).is_some());

    h.app.settings_mut().raw_side.view = RawSideView::Off;
    let screen = h.draw().join("\n");
    assert!(screen.contains("temp 25 ↓20 ↑25"), "{screen}");
    assert!(h.app.frame_map().side_handle(SidePanel::Plot).is_some());

    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.app.show_plot(None);
    h.feed(b"temp=1\n");
    let screen = h.draw().join("\n");
    assert!(!screen.contains("key-value"), "{screen}");
    assert!(screen.contains("74 65 6D 70"), "{screen}");
}

/// MAX-222: a click on the title's `▶` shows the next plot, on its `◀` the previous one; a
/// name too long for the panel is cut with `…`, the buttons kept. MAX-230: `◀` on the first
/// plot goes to the last, never off; `✕` closes the plot (the hex panel back). MAX-269: `▶`
/// stays in its column from one plot to the next.
/// How: `key-value` shown, `▶`, `◀`, `◀`, `✕`; then a plot with a long name.
#[test]
fn plot_title_arrows_and_long_names() {
    let mut h = plot_harness(80, 16, b"");
    let rows = h.draw();
    click(&mut h, cell_of(&rows, "▶"));
    assert_eq!(
        h.app.plot().map(|p| p.name.as_str()),
        Some("serial-plotter")
    );
    let rows = h.draw();
    assert!(has(&rows, "  ◀ serial-plotter ▶ "), "{rows:#?}");
    let next_at = cell_of(&rows, "▶");
    click(&mut h, cell_of(&rows, "◀"));
    assert_eq!(h.app.plot().map(|p| p.name.as_str()), Some("key-value"));
    let rows = h.draw();
    // MAX-269: the name centered in the longest one's width, `▶` doesn't move
    assert_eq!(cell_of(&rows, "▶"), next_at, "{rows:#?}");
    click(&mut h, cell_of(&rows, "◀"));
    assert_eq!(h.app.plot().map(|p| p.name.as_str()), Some("tagged"));
    let rows = h.draw();
    click(&mut h, cell_of(&rows, "✕"));
    assert!(h.app.plot().is_none());
    h.app.notifications.dismiss_all();
    let rows = h.draw();
    assert!(!has(&rows, "✕"), "{rows:#?}");

    let long = "a-plot-with-a-name-far-too-long-for-the-side-panel";
    let mut plots = crate::configs::plots::tests::demo_plots();
    plots.plots[0].0 = long.to_string();
    h.app.set_plots(plots);
    h.app.show_plot(Some(long));
    h.app.notifications.dismiss_all();
    let rows = h.draw();
    let title = rows.iter().find(|row| row.contains('◀')).unwrap();
    assert!(
        title.ends_with("  ◀ a-plot-with-a-name-fa… ▶ ✕ "),
        "{title}"
    );
    click(&mut h, cell_of(&rows, "▶"));
    assert_eq!(
        h.app.plot().map(|p| p.name.as_str()),
        Some("serial-plotter")
    );
}

/// MAX-222: frozen, the panel's title says so after the plot's name and its buttons.
#[test]
fn plot_frozen_title() {
    let mut h = plot_harness(80, 16, b"temp=20\n");
    let _ = h.app.toggle_plot_freeze();
    h.app.notifications.dismiss_all();
    let screen = h.draw().join("\n");
    assert!(screen.contains("│  ◀   key-value    ▶ frozen "), "{screen}");
    assert!(screen.contains("temp 20 "), "{screen}");
}

/// MAX-222: before a number comes in, the panel says the format it waits for. MAX-230: at
/// the bottom, the panel's top border is a plain separator and the title is on the row
/// under it; the hint is in the middle of the curves' room, between the Y axis and the
/// right edge, the title row and the X axis.
#[test]
fn plot_waiting_at_the_bottom() {
    let mut h = plot_harness(60, 30, b"boot\n");
    h.app.settings_mut().plot_side.orientation =
        crate::configs::settings::RawSideOrientation::Bottom;
    let rows = h.draw();
    let at = |text: &str| rows.iter().position(|row| row.contains(text)).unwrap();
    let title = at("  ◀   key-value    ▶ ");
    assert!(rows[title].ends_with("✕ "), "{rows:#?}");
    assert!(
        rows[title - 1].chars().all(|c| c == '─' || c == '┴'),
        "{rows:#?}"
    );
    // the curves' room: right of the Y axis' `│` to the X axis' end, above its `└`
    let axis = at("└");
    let left = rows[axis].chars().position(|c| c == '└').unwrap() + 1;
    let right = rows[axis]
        .chars()
        .collect::<Vec<_>>()
        .iter()
        .rposition(|c| *c == '─')
        .unwrap()
        + 1;
    let (top, bottom) = (title + 1, axis);
    let hint = at("Waiting for key=value");
    let start = rows[hint].chars().position(|c| c == 'W').unwrap();
    let end = start + "Waiting for key=value".len();
    assert_eq!(hint, top + (bottom - top) / 2, "{rows:#?}");
    assert!((start + end).abs_diff(left + right) <= 1, "{rows:#?}");
}

/// MAX-222: a side too small for the panel warns as for the raw panel, and the plot isn't
/// drawn.
#[test]
fn plot_side_too_small() {
    let mut h = plot_harness(40, 16, b"temp=20\n");
    h.app.settings_mut().raw_side.view = RawSideView::Off;
    let Harness {
        app,
        theme,
        status_bar,
        terminal,
        ..
    } = &mut h;
    let mut effect = PostRenderEffect::None;
    terminal
        .draw(|frame| effect = render(app, theme, frame, &[], status_bar))
        .unwrap();
    assert!(
        matches!(&effect, PostRenderEffect::LayoutWarnings(warnings)
            if matches!(warnings[..], [LayoutWarning::SidePanelTooSmall { required: 50, .. }])),
        "{effect:?}"
    );
    assert!(!h.draw().join("\n").contains("key-value"));
}

/// The terminal dump's first showing sizes its panel (`App::fit_dump_once`): a first draw
/// lets it, then the panel goes back to the default 40 %
fn past_dump_fit(h: &mut Harness) {
    h.draw();
    h.app.settings_mut().raw_side.split_percent = 40;
}

/// MAX-230 step 0: where the raw side panel and the scrollbar sit, locked before the plot
/// gets its own placement: right and bottom, borders on and off, in line and terminal mode.
/// The raw panel must stay there whatever the plot does.
/// How: a 100x30 screen, the raw view in Hex at the default 40 % split, no plot; the
/// layout's rects compared whole.
#[test]
fn raw_side_layout_locked() {
    use crate::configs::settings::RawSideOrientation::{self, Bottom, Right};
    use ratatui::layout::Rect;
    let r = Rect::new;
    // content, scrollbar, raw side, split
    type Rects = (Rect, Option<Rect>, Option<Rect>, Option<Rect>);
    let layout = |mode: Mode, orientation: RawSideOrientation, borders: bool| -> Rects {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 100, 30, |s| {
            s.mode = mode;
            s.raw_side.view = RawSideView::Hex;
            s.raw_side.orientation = orientation;
            s.ui.show_borders = borders;
        });
        past_dump_fit(&mut h);
        let l = ScreenLayout::compute(r(0, 0, 100, 30), &h.app);
        assert_eq!(l.plot_area, None);
        // the drawn frame agrees with the computed one
        h.draw();
        assert_eq!(h.app.frame_areas().raw_side, l.raw_side_area);
        (
            l.content_area,
            l.scrollbar_area,
            l.raw_side_area,
            l.raw_split_area,
        )
    };

    // borders on: the scrollbar in the app's right border, along the whole split
    for (mode, orientation, want) in [
        (
            Mode::Line,
            Right,
            (
                r(1, 1, 59, 25),
                Some(r(99, 1, 1, 25)),
                Some(r(60, 1, 39, 25)),
            ),
        ),
        (
            Mode::Line,
            Bottom,
            (
                r(1, 1, 98, 15),
                Some(r(99, 1, 1, 25)),
                Some(r(1, 16, 98, 10)),
            ),
        ),
    ] {
        let (content, scrollbar, side) = want;
        let split = Some(r(1, 1, 98, scrollbar.unwrap().height));
        assert_eq!(
            layout(mode, orientation, true),
            (content, scrollbar, side, split),
            "{mode:?} {orientation:?}"
        );
    }

    // borders on in terminal mode: the dump has its own bar, so the history's stays in the
    // history's last column, never beside the dump's (MAX-252)
    for (orientation, want) in [
        (
            Right,
            (
                r(1, 1, 58, 28),
                Some(r(59, 1, 1, 28)),
                Some(r(60, 1, 39, 28)),
            ),
        ),
        (
            Bottom,
            (
                r(1, 1, 97, 17),
                Some(r(98, 1, 1, 17)),
                Some(r(1, 18, 98, 11)),
            ),
        ),
    ] {
        let (content, scrollbar, side) = want;
        let mode = Mode::Terminal;
        let split = Some(r(1, 1, 98, 28));
        assert_eq!(
            layout(mode, orientation, true),
            (content, scrollbar, side, split),
            "{mode:?} {orientation:?}"
        );
    }

    // borders off: the scrollbar in the history's last column, along the history's rows,
    // never over the raw panel (MAX-230 step 4)
    for (mode, orientation, want) in [
        (
            Mode::Line,
            Right,
            (
                r(0, 0, 59, 28),
                Some(r(59, 0, 1, 28)),
                Some(r(60, 0, 40, 28)),
            ),
        ),
        (
            Mode::Line,
            Bottom,
            (
                r(0, 0, 99, 17),
                Some(r(99, 0, 1, 17)),
                Some(r(0, 17, 100, 11)),
            ),
        ),
        (
            Mode::Terminal,
            Right,
            (
                r(0, 0, 59, 29),
                Some(r(59, 0, 1, 29)),
                Some(r(60, 0, 40, 29)),
            ),
        ),
        (
            Mode::Terminal,
            Bottom,
            (
                r(0, 0, 99, 17),
                Some(r(99, 0, 1, 17)),
                Some(r(0, 17, 100, 12)),
            ),
        ),
    ] {
        let (content, scrollbar, side) = want;
        let rows = if mode == Mode::Line { 28 } else { 29 };
        let split = Some(r(0, 0, 100, rows));
        assert_eq!(
            layout(mode, orientation, false),
            (content, scrollbar, side, split),
            "{mode:?} {orientation:?}"
        );
    }
}

/// MAX-230: a plot sits in its own place, `[plot_side]` (at the bottom on 35 % by default),
/// whatever `[raw_side]` says; the drag handle follows it and a drag sets the plot's split
/// only. With the plot off, the raw panel is back in its place. A bottom plot too short
/// warns with the bottom's 12 rows.
/// How: 100x30 line mode, the raw view off and `[raw_side]` on the right at 40 %; the
/// default plot place, then the plot on the right at 30 %, a drag, the plot off with the
/// raw view in Hex, a short screen.
#[test]
fn plot_in_its_own_place() {
    use crate::configs::settings::RawSideOrientation::{Bottom, Right};
    use ratatui::layout::Rect;
    let r = Rect::new;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 30);
    h.app.set_plots(crate::configs::plots::tests::demo_plots());
    h.app.show_plot(Some("key-value"));
    h.app.notifications.dismiss_all();
    let areas = |h: &mut Harness| {
        let l = ScreenLayout::compute(r(0, 0, 100, 30), &h.app);
        h.draw();
        (l.content_area, l.plot_area, l.raw_side_area)
    };

    // the bottom, the whole width, 35 % of the 28 rows
    assert_eq!(
        areas(&mut h),
        (r(0, 0, 99, 18), Some(r(0, 18, 100, 10)), None)
    );
    let handle = h.app.frame_map().side_handle(SidePanel::Plot).unwrap();
    assert_eq!(
        (handle.orientation, handle.area),
        (Bottom, r(0, 18, 100, 1))
    );
    let rows = h.draw();
    assert!(rows[18].starts_with("────"), "{rows:#?}");
    assert!(rows[19].starts_with("  ◀   key-value    ▶ "), "{rows:#?}");
    assert!(rows[19].ends_with("✕ "), "{rows:#?}");

    h.app.settings_mut().plot_side.orientation = Right;
    h.app.settings_mut().plot_side.split_percent = 30;
    assert_eq!(
        areas(&mut h),
        (r(0, 0, 69, 28), Some(r(70, 0, 30, 28)), None)
    );
    let handle = h.app.frame_map().side_handle(SidePanel::Plot).unwrap();
    assert_eq!((handle.orientation, handle.area.x), (Right, 70));

    // a drag of the border to column 50 gives the plot half the room, the raw panel keeps 40
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), (70, 5));
    mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), (50, 5));
    mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (50, 5));
    let s = h.app.settings();
    assert_eq!(
        (s.plot_side.split_percent, s.raw_side.split_percent),
        (50, 40)
    );

    h.app.show_plot(None);
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    assert_eq!(
        areas(&mut h),
        (r(0, 0, 59, 28), None, Some(r(60, 0, 40, 28)))
    );

    // too short for a bottom plot: 11 rows of view
    h.app.show_plot(Some("key-value"));
    h.app.settings_mut().raw_side.view = RawSideView::Off;
    h.app.settings_mut().plot_side.orientation = Bottom;
    let l = ScreenLayout::compute(r(0, 0, 100, 13), &h.app);
    assert_eq!(l.plot_area, None);
    assert!(
        matches!(
            l.warnings[..],
            [LayoutWarning::SidePanelTooSmall {
                panel: SidePanel::Plot,
                required: 12,
                actual: 11,
                orientation: Bottom
            }]
        ),
        "{:?}",
        l.warnings
    );
}

/// MAX-230: the raw panel and a plot show at once when in different places. With the
/// defaults, the plot spans the whole width at the bottom and the raw panel sits beside the
/// history above it, its border ending on the plot's separator with `┴`; swapped (raw at the
/// bottom, plot on the right) the joint is `┤`. Each border drags its own panel. In the same
/// place the plot has it. Too narrow for the raw panel, the plot stays and the notice names
/// the raw panel.
/// How: 100x30 line mode, the raw view in Hex, the `key-value` plot fed two lines; the
/// defaults, two drags, the swap, both on the right, a 45-column screen.
#[test]
fn raw_and_plot_both_shown() {
    use crate::configs::settings::RawSideOrientation::{Bottom, Right};
    use ratatui::layout::Rect;
    let r = Rect::new;
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 100, 30, |s| {
        s.raw_side.view = RawSideView::Hex;
    });
    h.app.set_plots(crate::configs::plots::tests::demo_plots());
    h.app.show_plot(Some("key-value"));
    h.app.feed_rx(b"temp=20\ntemp=25\n");
    h.app.notifications.dismiss_all();
    let areas = |h: &App| {
        let l = ScreenLayout::compute(r(0, 0, 100, 30), h);
        (l.content_area, l.raw_side_area, l.plot_area)
    };

    assert_eq!(
        areas(&h.app),
        (
            r(0, 0, 59, 18),
            Some(r(60, 0, 40, 18)),
            Some(r(0, 18, 100, 10))
        )
    );
    let rows = h.draw();
    assert!(
        rows[0].ends_with("│74 65 6D 70 3D 32 30 0A                "),
        "{rows:#?}"
    );
    assert!(has(&rows, "temp 25 ↓20 ↑25"), "{rows:#?}");
    assert_eq!(rows[17].chars().nth(60), Some('│'), "{rows:#?}");
    assert_eq!(rows[18].chars().nth(60), Some('┴'), "{rows:#?}");
    assert!(rows[19].starts_with("  ◀   key-value    ▶ "), "{rows:#?}");
    assert!(rows[19].ends_with("✕ "), "{rows:#?}");

    // each border its own split: the raw one to column 50, the plot's to row 14
    let map = h.app.frame_map();
    let raw = map.side_handle(SidePanel::Raw).unwrap();
    let plot = map.side_handle(SidePanel::Plot).unwrap();
    assert_eq!((raw.area, plot.area), (r(60, 0, 1, 18), r(0, 18, 100, 1)));
    for (from, to) in [((60, 5), (50, 5)), ((5, 18), (5, 14))] {
        mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), from);
        mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), to);
        mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), to);
        h.draw();
    }
    let splits = |h: &Harness| {
        let s = h.app.settings();
        (s.raw_side.split_percent, s.plot_side.split_percent)
    };
    assert_eq!(splits(&h), (50, 50));

    h.app.settings_mut().raw_side.split_percent = 40;
    h.app.settings_mut().plot_side.split_percent = 35;
    h.app.settings_mut().raw_side.orientation = Bottom;
    h.app.settings_mut().plot_side.orientation = Right;
    assert_eq!(
        areas(&h.app),
        (
            r(0, 0, 64, 17),
            Some(r(0, 17, 65, 11)),
            Some(r(65, 0, 35, 28))
        )
    );
    let rows = h.draw();
    assert_eq!(rows[17].chars().nth(65), Some('┤'), "{rows:#?}");
    assert!(rows[18].starts_with("74 65 6D 70 3D 32 30 0A"), "{rows:#?}");

    // the same place: the plot has it
    h.app.settings_mut().raw_side.orientation = Right;
    assert_eq!(
        areas(&h.app),
        (r(0, 0, 64, 28), None, Some(r(65, 0, 35, 28)))
    );

    // too narrow for the raw panel (50 columns): the bottom plot stays
    h.app.settings_mut().plot_side.orientation = Bottom;
    let l = ScreenLayout::compute(r(0, 0, 45, 30), &h.app);
    assert_eq!(
        (l.raw_side_area, l.plot_area),
        (None, Some(r(0, 18, 45, 10)))
    );
    assert!(
        matches!(
            l.warnings[..],
            [LayoutWarning::SidePanelTooSmall {
                panel: SidePanel::Raw,
                required: 50,
                actual: 45,
                orientation: Right
            }]
        ),
        "{:?}",
        l.warnings
    );
}

/// MAX-230: with a plot, the scrollbar runs beside the history and never along the plot, in
/// line and terminal mode: borders on, in the app's right border above a bottom plot (the
/// border along the plot plain, its separator joined with `├` `┤`), in the history's last
/// column beside a right plot (the separator joined with `┬` `┴`); borders off, in the
/// history's last column. It still scrolls the history at its new place.
/// How: 60 lines on 100x30, the raw view off, the `key-value` plot at the bottom then on the
/// right; borders on then off; `▲` and `▼` clicked.
#[test]
fn scrollbar_beside_the_history_with_a_plot() {
    use crate::configs::settings::RawSideOrientation::{self, Bottom, Right};
    use ratatui::layout::Rect;
    let r = Rect::new;
    // borders, the plot's place, then the scrollbar and the plot in line and terminal mode
    type Case = (bool, RawSideOrientation, [(Rect, Rect); 2]);
    let cases: [Case; 4] = [
        (
            true,
            Bottom,
            [
                (r(99, 1, 1, 16), r(1, 17, 98, 9)),
                (r(99, 1, 1, 18), r(1, 19, 98, 10)),
            ],
        ),
        (
            true,
            Right,
            [
                (r(64, 1, 1, 25), r(65, 1, 34, 25)),
                (r(64, 1, 1, 28), r(65, 1, 34, 28)),
            ],
        ),
        (
            false,
            Bottom,
            [
                (r(99, 0, 1, 18), r(0, 18, 100, 10)),
                (r(99, 0, 1, 19), r(0, 19, 100, 10)),
            ],
        ),
        (
            false,
            Right,
            [
                (r(64, 0, 1, 28), r(65, 0, 35, 28)),
                (r(64, 0, 1, 29), r(65, 0, 35, 29)),
            ],
        ),
    ];
    for (borders, orientation, want) in cases {
        for (mode, (bar, plot)) in [Mode::Line, Mode::Terminal].into_iter().zip(want) {
            let case = format!("{mode:?} borders {borders} {orientation:?}");
            let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 100, 30, |s| {
                s.mode = mode;
                s.ui.show_borders = borders;
                s.plot_side.orientation = orientation;
            });
            h.app.set_plots(crate::configs::plots::tests::demo_plots());
            h.app.show_plot(Some("key-value"));
            for i in 0..60 {
                h.app.feed_rx(format!("line {i:02}\r\n").as_bytes());
            }
            h.app.notifications.dismiss_all();
            let l = ScreenLayout::compute(r(0, 0, 100, 30), &h.app);
            assert_eq!(
                (l.scrollbar_area, l.plot_area),
                (Some(bar), Some(plot)),
                "{case}"
            );
            assert_eq!(bar.intersection(plot).area(), 0, "{case}");
            if !borders || orientation == Right {
                assert_eq!(bar.x, l.content_area.right(), "{case}");
            }

            let rows = h.draw();
            assert_eq!(
                h.app.frame_map().scrollbar.map(|b| b.area),
                Some(bar),
                "{case}"
            );
            let cell = |x: u16, y: u16| rows[y as usize].chars().nth(x as usize).unwrap();
            if borders && orientation == Bottom {
                assert_eq!(cell(99, plot.y + 3), '│', "{case}\n{rows:#?}");
                let joints = (cell(0, plot.y), cell(99, plot.y));
                assert_eq!(joints, ('├', '┤'), "{case}\n{rows:#?}");
            }
            if borders && orientation == Right {
                assert_eq!(cell(plot.x, 0), '┬', "{case}\n{rows:#?}");
            }

            let offset = |h: &mut Harness| {
                h.draw();
                h.app.scroll_status().offset_from_bottom
            };
            click(&mut h, (bar.x, bar.y));
            assert_eq!(offset(&mut h), 1, "{case} ▲");
            click(&mut h, (bar.x, bar.bottom() - 1));
            assert_eq!(offset(&mut h), 0, "{case} ▼");
        }
    }
}

/// MAX-230: the raw panel's border meets the app's as the plot's does, where it reaches it:
/// on the right `┬` in the top border and `┴` in the bottom one, at the bottom `├` on the
/// left; the scrollbar in the right border keeps its track (line mode: terminal mode's is in
/// the history's column, MAX-252). Above a bottom plot, a right raw
/// panel's border ends on the plot's separator (`┴`), the app's bottom border left plain.
/// How: 100x30, borders on, the raw view in Hex, line then terminal mode: on the right, at
/// the bottom, then on the right with the plot at the bottom.
#[test]
fn raw_panel_joins_the_frame() {
    use crate::configs::settings::RawSideOrientation::{Bottom, Right};
    use ratatui::layout::Rect;
    for mode in [Mode::Line, Mode::Terminal] {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 100, 30, |s| {
            s.mode = mode;
            s.ui.show_borders = true;
            s.raw_side.view = RawSideView::Hex;
        });
        past_dump_fit(&mut h);
        // the rows drawn, the raw panel and the app border's last row
        let frame = |h: &mut Harness| {
            let l = ScreenLayout::compute(Rect::new(0, 0, 100, 30), &h.app);
            let bottom = l.monitor_outer.bottom() - 1;
            (h.draw(), l.raw_side_area.unwrap(), bottom)
        };
        let at = |rows: &[String], x: u16, y: u16| rows[y as usize].chars().nth(x as usize);

        let (rows, raw, bottom) = frame(&mut h);
        assert_eq!(at(&rows, raw.x, 0), Some('┬'), "{mode:?}\n{rows:#?}");
        // terminal mode's status bar is in that border
        if mode == Mode::Line {
            assert_eq!(at(&rows, raw.x, bottom), Some('┴'), "{mode:?}\n{rows:#?}");
        }

        h.app.settings_mut().raw_side.orientation = Bottom;
        let (rows, raw, _) = frame(&mut h);
        let ends = (at(&rows, 0, raw.y), at(&rows, 99, raw.y));
        // terminal mode's history bar is in the history's column, not the border (MAX-252)
        let right = if mode == Mode::Line { '│' } else { '┤' };
        assert_eq!(ends, (Some('├'), Some(right)), "{mode:?}\n{rows:#?}");

        h.app.settings_mut().raw_side.orientation = Right;
        h.app.set_plots(crate::configs::plots::tests::demo_plots());
        h.app.show_plot(Some("key-value"));
        h.app.notifications.dismiss_all();
        let (rows, raw, bottom) = frame(&mut h);
        assert_eq!(at(&rows, raw.x, 0), Some('┬'), "{mode:?}\n{rows:#?}");
        assert_eq!(
            at(&rows, raw.x, raw.bottom()),
            Some('┴'),
            "{mode:?}\n{rows:#?}"
        );
        if mode == Mode::Line {
            assert_eq!(at(&rows, raw.x, bottom), Some('─'), "{mode:?}\n{rows:#?}");
        }
    }
}

/// MAX-230: the chart keeps an empty column on each side, so the newest points and `now`
/// don't touch the app's edge, and as much room right of the curves as the padding and the
/// labels take left of the axis; the Y labels are round values right aligned against the axis,
/// more of them on a taller chart, the autoscaled axis a bit past the values. The X labels
/// start at the axis' corner, with the window's middle on a wide chart only.
/// How: `temp` 15-25 and `load` 0-98 fed, borders on: the plot at the bottom of 100x30 (5
/// chart rows: 0, 50, 100), then on the right of 120x30 (22 rows: every 25).
#[test]
fn plot_padding_and_y_labels() {
    use crate::configs::settings::RawSideOrientation::{self, Bottom, Right};
    use ratatui::layout::Rect;
    let cases: [(RawSideOrientation, u16, &[&str]); 2] = [
        (Bottom, 100, &["100", "50", "0"]),
        (Right, 120, &["100", "75", "50", "25", "0"]),
    ];
    for (orientation, width, labels) in cases {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, width, 30, |s| {
            s.ui.show_borders = true;
            s.plot_side.orientation = orientation;
        });
        h.app.set_plots(crate::configs::plots::tests::demo_plots());
        h.app.show_plot(Some("key-value"));
        for i in 0..20 {
            let line = format!("temp={} load={}\n", 15 + i % 11, (i * 7) % 100);
            h.app.feed_rx(line.as_bytes());
        }
        h.app.notifications.dismiss_all();
        let plot = ScreenLayout::compute(Rect::new(0, 0, width, 30), &h.app)
            .plot_area
            .unwrap();
        let rows = h.draw();
        let text = |y: u16, from: u16, to: u16| -> String {
            let row = &rows[y as usize];
            row.chars()
                .skip(from as usize)
                .take((to - from) as usize)
                .collect()
        };
        // the chart's rows: under the separator (bottom) and the title row
        let first = plot.y + if orientation == Bottom { 2 } else { 1 };
        // the panel's inside (right of its border on the right): its first and last columns
        // are the padding
        let left = plot.x + u16::from(orientation == Right);
        let right = plot.right() - 1;

        // a blank column each side of the chart
        for y in first..plot.bottom() {
            assert_eq!(
                text(y, right, right + 1),
                " ",
                "{orientation:?} row {y}\n{rows:#?}"
            );
            assert_eq!(
                text(y, left, left + 1),
                " ",
                "{orientation:?} row {y}\n{rows:#?}"
            );
        }
        let last = plot.bottom() - 1;
        assert!(
            text(last, left, right).trim_end().ends_with("now"),
            "{rows:#?}"
        );

        // the labels, right aligned against the Y axis' column
        let axis = left
            + 1
            + rows[(last - 1) as usize]
                .chars()
                .skip((left + 1) as usize)
                .position(|c| c == '└')
                .unwrap() as u16;
        // the curves centered: from the X axis' end to the panel's edge as wide as from the
        // panel's edge to the Y axis line, which reads as part of the chart
        let x_axis: Vec<char> = rows[(last - 1) as usize].chars().collect();
        let end = x_axis.iter().rposition(|c| *c == '─').unwrap() as u16;
        assert_eq!(right - end, axis - left, "{orientation:?}\n{rows:#?}");

        // the X labels: the window from the axis' corner on, its middle, now
        let x_labels = text(last, axis, right);
        assert!(x_labels.starts_with("-30s"), "{x_labels:?}\n{rows:#?}");
        // the right panel is too narrow for the middle one
        let middle = x_labels.contains(" -15s ");
        assert_eq!(middle, orientation == Bottom, "{x_labels:?}\n{rows:#?}");

        let found: Vec<String> = (first..last - 1)
            .map(|y| text(y, left + 1, axis))
            .filter(|label| !label.trim().is_empty())
            .collect();
        let trimmed: Vec<&str> = found.iter().map(|label| label.trim()).collect();
        assert_eq!(trimmed, labels, "{orientation:?}\n{rows:#?}");
        for label in &found {
            assert!(
                !label.ends_with(' '),
                "{label:?} not right aligned\n{rows:#?}"
            );
        }
    }
}

/// MAX-230: the compact legend: no box, a row per series in the top left corner of the
/// curves, after a blank row and a blank column next to the Y axis; the cells under each
/// row are cleared (no braille dot under or around the text, where ratatui's box left the
/// curves), only as wide as that row, so the curves show on the right of each.
/// How: the `serial-plotter` plot (a 500 samples window) on 100x30, `temp` at 100 then 0 and `hum`
/// at 50 then 100, so the oldest points run along the top left, under the legend.
#[test]
fn plot_compact_legend() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 100, 30, |s| {
        s.ui.show_borders = true;
    });
    h.app.set_plots(crate::configs::plots::tests::demo_plots());
    h.app.show_plot(Some("serial-plotter"));
    for i in 0..500 {
        let temp = if i < 250 { 100 } else { 0 };
        h.app
            .feed_rx(format!("temp:{temp},hum:{}\n", 100 - temp / 2).as_bytes());
    }
    h.app.notifications.dismiss_all();
    let rows = h.draw();
    let braille = |c: char| ('\u{2801}'..='\u{28FF}').contains(&c);
    let chars = |y: usize| rows[y].chars().collect::<Vec<_>>();

    let temp = rows
        .iter()
        .position(|row| row.contains("temp 0 ↓0 ↑100"))
        .unwrap();
    let hum = temp + 1;
    let line = chars(temp);
    let text = line.iter().position(|c| *c == 't').unwrap();
    // the Y axis, a blank column, the text
    assert_eq!((line[text - 2], line[text - 1]), ('│', ' '), "{rows:#?}");
    let entry =
        |y: usize, width: usize| -> String { chars(y)[text..text + width].iter().collect() };
    assert_eq!(entry(hum, 16), "hum 100 ↓50 ↑100", "{rows:#?}");

    // the blank row over the first entry, then the entries: cleared under them and a
    // space after them
    for (y, width) in [(temp - 1, 14), (temp, 14), (hum, 16)] {
        let cleared: String = chars(y)[text - 1..=text + width].iter().collect();
        assert!(
            !cleared.chars().any(braille),
            "row {y}: {cleared:?}\n{rows:#?}"
        );
    }
    assert_eq!(chars(temp - 1)[text - 2], '│', "{rows:#?}");
    // the curves pass right of the rows: `temp` at 100 on the blank row and around the
    // entries, `hum` at 50 next to `temp`'s shorter entry
    assert!(
        chars(temp - 1)[text + 15..].iter().copied().any(braille),
        "{rows:#?}"
    );
    assert!(
        chars(hum)[text + 17..].iter().copied().any(braille),
        "{rows:#?}"
    );
}

/// The rows `prefix_place` marks: a line, a wrapped row and the partial RX line (MAX-163).
/// Fed: a short line, a line wrapping over two rows, then a partial line; drawn 40 wide.
fn prefix_rows(tweak: impl FnOnce(&mut SettingsConfig)) -> Vec<String> {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 40, 12, |s| {
        s.line_mode.prefix_place = crate::configs::settings::PrefixPlace::Border;
        tweak(s);
    });
    h.feed(b"short\r\n");
    h.feed(format!("{}\r\n", "word ".repeat(10)).as_bytes());
    h.feed(b"part");
    h.draw()
}

/// `border`: the text starts at the pane's first column, the left border cell marks the
/// wrapped row `┆` and the partial line `╎`, a line keeps the plain `│`.
#[test]
fn border_prefix_marks_the_left_border() {
    let rows = prefix_rows(|s| s.ui.show_borders = true);
    let short = rows.iter().position(|row| row.contains("short")).unwrap();
    assert!(rows[short].starts_with("│short"), "{rows:#?}");
    assert!(rows[short + 1].starts_with("│word word"), "{rows:#?}");
    assert!(rows[short + 2].starts_with("┆word"), "{rows:#?}");
    assert!(rows[short + 3].starts_with("╎part"), "{rows:#?}");
    assert!(rows[short + 4].starts_with("│ "), "{rows:#?}");
}

/// `border` with no left border: the rows start with a column of their own for the marks,
/// blank on a line and on the rows with no text, `┆` on the wrapped row, `╎` on the partial
/// line. The same when the screen's size hides the borders.
#[test]
fn border_prefix_without_borders_has_its_column() {
    let hidden = |s: &mut SettingsConfig| {
        s.ui.show_borders = true;
        s.ui.hide_borders_below = [60, 16];
    };
    for rows in [prefix_rows(|_| {}), prefix_rows(hidden)] {
        let short = rows.iter().position(|row| row.contains("short")).unwrap();
        assert!(rows[short].starts_with(" short"), "{rows:#?}");
        assert!(rows[short + 1].starts_with(" word word"), "{rows:#?}");
        assert!(rows[short + 2].starts_with("┆word"), "{rows:#?}");
        assert!(rows[short + 3].starts_with("╎part"), "{rows:#?}");
        assert!(rows[short + 4].trim().is_empty(), "{rows:#?}");
    }
}

/// The marks' own column stands for the left border: without borders, every row is the one
/// drawn with them, marks, wraps and mouse columns included, only `│` is blank.
/// How: the same lines on a 40-column screen, both 38 wide for the text (the scrollbar is in
/// the right border, else in a column), in each wrap mode, indent and a few display modes: a
/// word longer than a row, spaces before text, wide chars, a partial line.
#[test]
fn marks_column_stands_for_the_left_border() {
    use crate::app::types::RowChars;
    use crate::configs::settings::{PrefixPlace, PrefixWrapBehavior as Indent, WrapMode};
    let draw = |borders: bool, display, wrap, indent| {
        let mut h = Harness::line_mode_with(display, 40, 120, |s| {
            s.line_mode.prefix_place = PrefixPlace::Border;
            s.line_mode.wrap_mode = wrap;
            s.line_mode.wrap_indent = indent;
            s.ui.show_borders = borders;
        });
        h.feed(b"short\r\n\r\n");
        h.feed(format!("{}\r\n", "word ".repeat(10)).as_bytes());
        for len in [37, 38, 39, 76, 77, 100] {
            h.feed(format!("{}\r\n", "x".repeat(len)).as_bytes());
        }
        h.feed(format!("  {} end\r\n", "y".repeat(50)).as_bytes());
        h.feed(format!("{}\r\n", "日".repeat(30)).as_bytes());
        h.feed("z".repeat(45).as_bytes());
        h.app.line_mode.add_mark_at('a', 2);
        let rows = h.draw();
        let top = h.app.frame_areas().content.y as usize;
        let text: Vec<String> = (rows[top..top + 50].iter())
            .map(|row| {
                let first = row.chars().next().map(|c| if c == '│' { ' ' } else { c });
                let rest = row.chars().skip(1).take(38);
                first.into_iter().chain(rest).collect()
            })
            .collect();
        // the char under each screen column, as the mouse finds it
        let left = h.app.frame_areas().content.x;
        let clicks: Vec<_> = (h.app.frame_map().text_rows[..50].iter())
            .map(|row| {
                row.as_ref().map(|row| match &row.chars {
                    RowChars::Cols { cols, .. } => {
                        let cols = cols.iter().map(|&(col, idx)| (col + left, idx));
                        (row.line_idx, cols.collect::<Vec<_>>())
                    }
                    RowChars::Grid { .. } => panic!("line mode rows are cols"),
                })
            })
            .collect();
        (text, clicks)
    };
    for display in [
        LineDisplayMode::Pretty,
        LineDisplayMode::Raw,
        LineDisplayMode::Hex,
    ] {
        for wrap in [WrapMode::Word, WrapMode::Char, WrapMode::Truncate] {
            for indent in [Indent::Timestamp, Indent::Prefix, Indent::None] {
                let case = format!("{display:?} {wrap:?} {indent:?}");
                let (with, with_clicks) = draw(true, display, wrap, indent);
                let (without, clicks) = draw(false, display, wrap, indent);
                assert_eq!(without, with, "{case}");
                assert_eq!(clicks, with_clicks, "{case}");
            }
        }
    }
}

/// `border` with timestamps: the marks go in the column after the timestamp, merged with
/// it, and the separator runs down the rows with no text.
/// How: `%M:%S` timestamps (5 columns), the default wrap indent under the timestamp.
#[test]
fn border_prefix_follows_the_timestamp() {
    let rows = prefix_rows(|s| {
        s.show_timestamps = true;
        s.timestamp_format = String::from("%M:%S");
        s.refresh_timestamp_width();
    });
    let after_time = |row: usize| rows[row].chars().skip(5).collect::<String>();
    let short = rows.iter().position(|row| row.contains("short")).unwrap();
    assert!(after_time(short).starts_with("│short"), "{rows:#?}");
    assert!(after_time(short + 2).starts_with("┆word"), "{rows:#?}");
    assert!(rows[short + 2].starts_with("     ┆"), "{rows:#?}");
    assert!(after_time(short + 3).starts_with("╎part"), "{rows:#?}");
    assert_eq!(after_time(short + 4).trim_end(), "│", "{rows:#?}");
}

/// `inset` with timestamps: the `│` bar follows the timestamp, the default prefixes come
/// after it, on every row kind; the bar runs down the rows with no text.
/// How: `%M:%S` timestamps (5 columns), the default wrap indent under the timestamp.
#[test]
fn inset_prefix_after_the_timestamp_bar() {
    let rows = prefix_rows(|s| {
        s.line_mode.prefix_place = crate::configs::settings::PrefixPlace::Inset;
        s.line_mode.inset_prefix = crate::configs::settings::InsetPrefix::default();
        s.show_timestamps = true;
        s.timestamp_format = String::from("%M:%S");
        s.refresh_timestamp_width();
    });
    let after_time = |row: usize| rows[row].chars().skip(5).collect::<String>();
    let short = rows.iter().position(|row| row.contains("short")).unwrap();
    assert!(after_time(short).starts_with("│> short"), "{rows:#?}");
    assert!(rows[short + 2].starts_with("     │  word"), "{rows:#?}");
    assert!(after_time(short + 3).starts_with("│… part"), "{rows:#?}");
    assert_eq!(after_time(short + 4).trim_end(), "│", "{rows:#?}");
}

/// `inset` without timestamps: no bar of its own, the prefixes follow the box border (no
/// `││`), and the rows with no text stay blank.
#[test]
fn inset_prefix_after_the_border() {
    let rows = prefix_rows(|s| {
        s.line_mode.prefix_place = crate::configs::settings::PrefixPlace::Inset;
        s.line_mode.inset_prefix = crate::configs::settings::InsetPrefix::default();
        s.ui.show_borders = true;
    });
    let short = rows.iter().position(|row| row.contains("short")).unwrap();
    assert!(rows[short].starts_with("│> short"), "{rows:#?}");
    assert!(rows[short + 2].starts_with("│  word"), "{rows:#?}");
    assert!(rows[short + 3].starts_with("│… part"), "{rows:#?}");
    assert!(rows[short + 4].starts_with("│ "), "{rows:#?}");
}

/// `none` with timestamps: still the `│` bar after the timestamp, no marks, down to the
/// bottom of the pane, also with no entry yet.
/// How: `%M:%S` timestamps (5 columns), 12 rows with a prompt and a status bar row below
/// the pane (10 rows).
#[test]
fn none_keeps_the_timestamp_bar() {
    let tweak = |s: &mut SettingsConfig| {
        s.line_mode.prefix_place = crate::configs::settings::PrefixPlace::None;
        s.show_timestamps = true;
        s.timestamp_format = String::from("%M:%S");
        s.refresh_timestamp_width();
    };
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 40, 12, tweak);
    let rows = h.draw();
    let bar_column = |row: &String| row.chars().nth(5) == Some('│');
    assert!(rows[..10].iter().all(bar_column), "{rows:#?}");

    let rows = prefix_rows(tweak);
    let after_time = |row: usize| rows[row].chars().skip(5).collect::<String>();
    let short = rows.iter().position(|row| row.contains("short")).unwrap();
    assert!(after_time(short).starts_with("│short"), "{rows:#?}");
    assert!(rows[short + 2].starts_with("     │word"), "{rows:#?}");
    assert!(after_time(short + 3).starts_with("│part"), "{rows:#?}");
    assert_eq!(after_time(short + 4).trim_end(), "│", "{rows:#?}");
}

/// `entry_spacing`: blank rows before each entry, in the text and in the raw panel next to
/// it; the mouse finds no text on them; in `border` they keep the plain border.
/// How: 2 short lines with 1 row of spacing, the raw panel in Hex (80 columns for it).
#[test]
fn entry_spacing_puts_blank_rows_before_entries() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
        s.line_mode.entry_spacing = 1;
        s.raw_side.view = RawSideView::Hex;
    });
    h.feed(b"a\r\nb\r\n");
    let rows = h.draw();
    // the text, left of the raw panel, and no bytes in the panel
    let blank = |row: &String| row.chars().take(40).all(|c| c == ' ') && !row.contains("0A");
    assert!(blank(&rows[0]), "{rows:#?}");
    assert!(
        rows[1].starts_with("│ a") && rows[1].contains("61"),
        "{rows:#?}"
    );
    assert!(blank(&rows[2]), "{rows:#?}");
    assert!(
        rows[3].starts_with("│ b") && rows[3].contains("62"),
        "{rows:#?}"
    );
    let text_rows = &h.app.frame_map().text_rows;
    assert!(text_rows[0].is_none() && text_rows[2].is_none());
    assert_eq!(text_rows[1].as_ref().map(|row| row.line_idx), Some(0));
    assert_eq!(text_rows[3].as_ref().map(|row| row.line_idx), Some(1));
    let crate::app::types::RawRows::Lines(raw_rows) = &h.app.frame_map().raw_rows else {
        panic!("line mode's raw rows");
    };
    assert!(raw_rows[0].is_none() && raw_rows[2].is_none());
    assert_eq!(raw_rows[3].as_ref().map(|row| row.line_idx), Some(1));

    let rows = prefix_rows(|s| {
        s.ui.show_borders = true;
        s.line_mode.entry_spacing = 1;
    });
    let short = rows.iter().position(|row| row.contains("short")).unwrap();
    assert!(rows[short - 1].starts_with("│ "), "{rows:#?}");
    assert!(rows[short + 1].starts_with("│ "), "{rows:#?}");
    assert!(rows[short + 2].starts_with("│word"), "{rows:#?}");
    assert!(rows[short + 3].starts_with("┆word"), "{rows:#?}");
    assert!(rows[short + 4].starts_with("│ "), "{rows:#?}");
    assert!(rows[short + 5].starts_with("╎part"), "{rows:#?}");
}

/// `entry_spacing` counts in the scroll: every entry is its gap and its rows, also when the
/// height is counted without laying the entry out (Truncate, byte modes).
/// How: 100 numbered lines with 1 row of spacing, in Pretty, Hex and Truncate: the rows
/// to scroll are 200 less a view; live, the last line is on the bottom row.
#[test]
fn entry_spacing_counts_in_the_scroll() {
    for (display_mode, wrap_mode) in [
        (LineDisplayMode::Pretty, crate::configs::WrapMode::Word),
        (LineDisplayMode::Hex, crate::configs::WrapMode::Word),
        (LineDisplayMode::Pretty, crate::configs::WrapMode::Truncate),
    ] {
        let mut h = Harness::line_mode_with(display_mode, 40, 12, |s| {
            s.line_mode.entry_spacing = 1;
            s.line_mode.wrap_mode = wrap_mode;
        });
        for i in 0..100 {
            h.feed(format!("line {i:02}\r\n").as_bytes());
        }
        let rows = h.draw();
        let height = h.app.frame_areas().content.height as usize;
        let status = h.app.line_mode.scroll_status();
        assert_eq!(
            status.max_scroll,
            200 - height,
            "{display_mode:?} {wrap_mode:?}"
        );
        // the text, left of the scrollbar
        let blank = |row: &String| row.chars().take(39).all(|c| c == ' ');
        assert!(!blank(&rows[height - 1]), "{rows:#?}");
        assert!(blank(&rows[height - 2]), "{rows:#?}");
    }
}

/// `entry_spacing` in copy mode: the cursor is drawn on the text rows, a step up skips the
/// gap; entered from a view whose bottom row is a gap, it goes to the entry above, shown.
/// How: 100 numbered lines with 1 row of spacing; from the live view, then scrolled 1 row.
#[test]
fn entry_spacing_in_copy_mode() {
    let numbered = || {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 40, 12, |s| {
            s.line_mode.entry_spacing = 1;
        });
        for i in 0..100 {
            h.feed(format!("line {i:02}\r\n").as_bytes());
        }
        h.draw();
        let height = h.app.frame_areas().content.height;
        (h, height)
    };
    let (mut h, height) = numbered();
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    let rows = h.draw();
    assert_eq!(cursor_cell(&mut h).1, height - 1, "{rows:#?}");
    h.app.update(Action::CopyMode(CopyModeAction::MoveUp));
    let rows = h.draw();
    let y = cursor_cell(&mut h).1;
    assert_eq!(y, height - 3, "{rows:#?}");
    assert!(rows[y as usize].contains("line 98"), "{rows:#?}");

    let (mut h, height) = numbered();
    h.scroll(HistoryAction::ScrollUp(1));
    let rows = h.draw();
    let gap = &rows[height as usize - 1];
    assert!(gap.chars().take(39).all(|c| c == ' '), "{rows:#?}");
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    let rows = h.draw();
    assert_eq!(h.app.line_mode.copy_state().cursor.line_idx, 98);
    assert_eq!(cursor_cell(&mut h).1, height - 2, "{rows:#?}");
}

/// 30 numbered lines, the live view cleared, then a separator, as a restore does (MAX-176):
/// the history's rows, the text columns only (the scrollbar left out)
fn cleared_view() -> (Harness, usize) {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 40, 12);
    for i in 0..30 {
        h.feed(format!("line {i:02}\r\n").as_bytes());
    }
    h.app.line_mode.clear_view();
    h.feed(b"-- restored --\r\n");
    h.draw();
    let height = h.app.frame_areas().content.height as usize;
    (h, height)
}

fn text_rows(h: &mut Harness, height: usize) -> Vec<String> {
    h.draw()[..height]
        .iter()
        .map(|row| {
            row.chars()
                .take(39)
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

/// MAX-176: after a `clear` the separator is on the top row, blank rows under it, filled by
/// the new lines; once they reach the bottom the normal live view takes over.
/// How: 30 lines and the separator, cleared; 1 new line, then 12 more (the view is 10).
#[test]
fn cleared_view_starts_on_the_separator() {
    let (mut h, height) = cleared_view();
    let rows = text_rows(&mut h, height);
    assert_eq!(rows[0], "│ -- restored --", "{rows:#?}");
    assert!(rows[1..].iter().all(String::is_empty), "{rows:#?}");

    h.feed(b"new\r\n");
    let rows = text_rows(&mut h, height);
    assert_eq!(rows[..3], ["│ -- restored --", "│ new", ""], "{rows:#?}");

    for i in 0..12 {
        h.feed(format!("more {i:02}\r\n").as_bytes());
    }
    let rows = text_rows(&mut h, height);
    assert_eq!(rows[height - 1], "│ more 11", "{rows:#?}");
    assert_eq!(h.app.line_mode.view_floor(), None);
}

/// MAX-176: from the cleared view, scrolling moves row by row: up shows the restored lines
/// one row at a time, also past the point where the blank rows are gone (the view becomes a
/// normal one); down comes back, never lower than the separator on the top row.
/// How: cleared on the separator (row 30) with 1 new line, a view of 10 rows: up 3, 3, 3
/// (the top at line 21 is under the live top, 22), then down 9 from the floor.
#[test]
fn cleared_view_scrolls_by_rows() {
    let (mut h, height) = cleared_view();
    h.feed(b"new\r\n");
    let top = |h: &mut Harness| text_rows(h, height)[0].clone();
    h.scroll(HistoryAction::ScrollUp(3));
    assert_eq!(top(&mut h), "│ line 27");
    h.scroll(HistoryAction::ScrollDown(9));
    assert_eq!(top(&mut h), "│ -- restored --");
    assert!(h.app.line_mode.view_floor().is_some());

    h.scroll(HistoryAction::ScrollUp(3));
    assert_eq!(top(&mut h), "│ line 27");
    h.scroll(HistoryAction::ScrollUp(3));
    assert_eq!(top(&mut h), "│ line 24");
    h.scroll(HistoryAction::ScrollUp(3));
    assert_eq!(top(&mut h), "│ line 21");
    assert_eq!(h.app.line_mode.view_floor(), None);
    h.scroll(HistoryAction::ScrollUp(1));
    assert_eq!(top(&mut h), "│ line 20");
    // back down: the normal live view, the floor is gone
    h.scroll(HistoryAction::ScrollToBottom);
    assert_eq!(top(&mut h), "│ line 22");
}

/// MAX-176: copy mode entered on the cleared view keeps it (the cursor is shown); a step
/// above it moves the view one row, as scrolling does. A search jump into the restored
/// lines drops the floor.
/// How: cleared with 1 new line; Enter, Up (the separator), Up (line 29, above the view).
#[test]
fn cleared_view_in_copy_mode_and_search() {
    let (mut h, height) = cleared_view();
    h.feed(b"new\r\n");
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    let rows = text_rows(&mut h, height);
    assert_eq!(rows[0], "│ -- restored --", "{rows:#?}");
    assert_eq!(cursor_cell(&mut h).1, 1);
    h.app.update(Action::CopyMode(CopyModeAction::MoveUp));
    let rows = text_rows(&mut h, height);
    assert_eq!(rows[0], "│ -- restored --", "{rows:#?}");
    assert!(h.app.line_mode.view_floor().is_some());
    h.app.update(Action::CopyMode(CopyModeAction::MoveUp));
    let rows = text_rows(&mut h, height);
    assert_eq!(
        rows[..3],
        ["│ line 29", "│ -- restored --", "│ new"],
        "{rows:#?}"
    );
    assert_eq!(cursor_cell(&mut h).1, 0);

    let (mut h, height) = cleared_view();
    search(&mut h, "line 05");
    let rows = text_rows(&mut h, height);
    assert!(rows.iter().any(|row| row == "│ line 05"), "{rows:#?}");
    assert_eq!(h.app.line_mode.view_floor(), None);
}

/// MAX-176: the `clear` command starts the live view on the next line: blank rows, then the
/// new lines from the top; the lines before stay a scroll up. A prompt not ended yet (the
/// partial RX line) stays on the top row and its line keeps it there once ended.
/// How: 30 lines, cleared; 1 new line, scroll up 1. Then 30 lines and a `$ ` prompt,
/// cleared; the prompt ended by the echoed `ls`.
#[test]
fn clear_starts_the_view_on_the_next_line() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 40, 12);
    h.draw();
    let height = h.app.frame_areas().content.height as usize;
    for i in 0..30 {
        h.feed(format!("line {i:02}\r\n").as_bytes());
    }
    h.app.update(Action::History(HistoryAction::ClearView));
    let rows = text_rows(&mut h, height);
    assert!(rows.iter().all(String::is_empty), "{rows:#?}");
    h.feed(b"new\r\n");
    let rows = text_rows(&mut h, height);
    assert_eq!(rows[..2], ["│ new", ""], "{rows:#?}");
    h.scroll(HistoryAction::ScrollUp(1));
    let rows = text_rows(&mut h, height);
    assert_eq!(rows[..3], ["│ line 29", "│ new", ""], "{rows:#?}");

    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 40, 12);
    for i in 0..30 {
        h.feed(format!("line {i:02}\r\n").as_bytes());
    }
    h.feed(b"$ ");
    h.app.update(Action::History(HistoryAction::ClearView));
    let rows = text_rows(&mut h, height);
    assert!(rows[0].ends_with('$'), "{rows:#?}");
    assert!(rows[1..].iter().all(String::is_empty), "{rows:#?}");
    h.feed(b"ls\r\n");
    let rows = text_rows(&mut h, height);
    assert_eq!(rows[..2], ["│ $ ls", ""], "{rows:#?}");
}

/// Truncate mode scrolled up and panned right shows the same rows and columns once the
/// paragraph only gets the visible rows (#5b).
/// How: 40 numbered lines wider than the view, scroll up 5 rows, pan right 3 columns (the
/// line numbers stay in view).
#[test]
fn truncate_scrolled_and_panned_view() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 60, 12);
    h.app.settings_mut().line_mode.wrap_mode = crate::configs::WrapMode::Truncate;
    for i in 0..40 {
        h.feed(format!("line {i:02} {}\r\n", "abcdefghij".repeat(8)).as_bytes());
    }
    h.draw();
    for _ in 0..5 {
        h.scroll(HistoryAction::ScrollUp(1));
    }
    h.scroll(HistoryAction::PanRight(3));
    let rows = h.draw();
    // the 59 text columns (the last one is the scrollbar): "│ line NN abc…" panned by 3
    let shown: Vec<String> = rows[..9]
        .iter()
        .map(|row| row.chars().take(59).collect())
        .collect();
    let expected: Vec<String> = (25..34)
        .map(|i| format!("ine {i:02} {}ab", "abcdefghij".repeat(5)))
        .collect();
    assert_eq!(shown, expected);
}

/// MAX-252: in line mode, where the raw panel scrolls with the history, `Ctrl-a Shift-Up` /
/// `Ctrl-a Shift-Down` (`scroll-side-up` / `scroll-side-down`) scroll the history a row and
/// `Ctrl-a Shift-PageUp` a page, the prefix staying between them.
/// How: the tall Binary lines with the raw panel in hex: `Ctrl-a` once, up, up, down, page up
#[test]
fn line_side_scroll_keys_scroll_the_history() {
    use crossterm::event::KeyCode::{Char, Down, PageUp, Up};
    let mut h = tall_binary_lines();
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.draw();
    key_do(&mut h, Char('a'), KeyModifiers::CONTROL);
    for (code, offset) in [(Up, 1), (Up, 2), (Down, 1)] {
        key_do(&mut h, code, KeyModifiers::SHIFT);
        h.draw();
        assert_eq!(h.app.scroll_status().offset_from_bottom, offset);
    } // a page, the prefix still on
    key_do(&mut h, PageUp, KeyModifiers::SHIFT);
    h.draw();
    assert!(h.app.scroll_status().offset_from_bottom > 2);
}

/// The scroll position counts rows (#5d): each scroll step moves it by one, from 0 (live,
/// `Bot`) to `max_scroll` = total rows - view (`Top`), and scroll to top / bottom land on
/// both ends exactly.
/// How: the tall Binary lines, scrolled up one row at a time until the view stops moving.
#[test]
fn scroll_status_counts_rows() {
    let mut h = tall_binary_lines();
    h.draw();
    let status = h.app.scroll_status();
    assert_eq!(status.offset_from_bottom, 0);
    assert!(status.is_bottom());
    let max_scroll = status.max_scroll;
    // 4 entries of ~15 rows each, minus a view: more than the 3 entries the old count gave
    assert!(max_scroll > 40, "{max_scroll}");

    for step in 1..=max_scroll {
        h.scroll(HistoryAction::ScrollUp(1));
        h.draw();
        assert_eq!(h.app.scroll_status().offset_from_bottom, step);
    }
    h.scroll(HistoryAction::ScrollUp(1));
    h.draw();
    assert_eq!(h.app.scroll_status().offset_from_bottom, max_scroll);
    assert!(h.app.scroll_status().is_top());

    h.scroll(HistoryAction::ScrollToBottom);
    h.draw();
    assert_eq!(h.app.scroll_status().offset_from_bottom, 0);
    h.scroll(HistoryAction::ScrollToTop);
    h.draw();
    assert_eq!(h.app.scroll_status().offset_from_bottom, max_scroll);
}

/// Entry heights stay aligned with the history when old entries are evicted, and are
/// counted again after a width change (#5d).
/// How: the status after 6 tall lines with a history of 3, drawn after each line, equals a
/// history that only got the last 3; a view drawn at 80 then 60 columns equals one drawn
/// at 60 from the start.
#[test]
fn row_heights_follow_evictions_and_width() {
    // drawn after each line, like live RX, so heights are counted before the evictions
    // (lines of different lengths, so a misaligned height shows)
    let feed = |h: &mut Harness, lines: std::ops::Range<u8>| {
        for line in lines {
            let mut bytes = vec![b'a' + line; 40 + 20 * line as usize];
            bytes.extend_from_slice(b"\r\n");
            h.feed(&bytes);
            h.draw();
        }
    };
    let small_history = |w, hgt| {
        Harness::line_mode_with(LineDisplayMode::Binary, w, hgt, |s| {
            s.line_mode.history_size = 3;
        })
    };

    let mut evicted = small_history(80, 12);
    feed(&mut evicted, 0..6);
    evicted.draw();
    let mut fresh = small_history(80, 12);
    feed(&mut fresh, 3..6);
    fresh.draw();
    assert_eq!(evicted.app.scroll_status(), fresh.app.scroll_status());

    evicted.terminal.backend_mut().resize(60, 12);
    evicted.draw();
    let mut narrow = small_history(60, 12);
    feed(&mut narrow, 3..6);
    narrow.draw();
    assert_eq!(evicted.app.scroll_status(), narrow.app.scroll_status());
    assert!(narrow.app.scroll_status().max_scroll > fresh.app.scroll_status().max_scroll);
}

/// Six tall Hex entries (~7 rows each) on a 60x12 view, Binary side panel: entry `k` is its
/// letter repeated, `E` (second from the bottom) holds "in" (69 6E), `F` starts with "ZZ".
fn tall_hex_lines() -> Harness {
    tall_lines(LineDisplayMode::Hex, RawSideView::Binary, |_| {})
}

/// The same entries in another main view / side panel setup
fn tall_lines(
    mode: LineDisplayMode,
    raw: RawSideView,
    tweak: impl FnOnce(&mut SettingsConfig),
) -> Harness {
    let mut h = Harness::line_mode_with(mode, 60, 12, tweak);
    h.app.settings_mut().raw_side.view = raw;
    for letter in b"ABCDEF" {
        let mut bytes = vec![*letter; 120];
        if *letter == b'E' {
            bytes[50..52].copy_from_slice(b"in");
        }
        if *letter == b'F' {
            bytes[..2].copy_from_slice(b"ZZ");
        }
        bytes.extend_from_slice(b"\r\n");
        h.feed(&bytes);
    }
    h.draw();
    h
}

fn shows(rows: &[String], text: &str) -> bool {
    rows.iter().any(|row| row.contains(text))
}

/// MAX-123: copy mode entered from a search match keeps the cursor's row on screen when the
/// cursor moves, with tall entries near the bottom of the history.
/// How: search "69 6e" (only in `E`), confirm with Enter, move right: the match must still be
/// shown, before and after each move. Two setups: Hex main view with a Binary side panel and
/// a text search; Binary main view with timestamps and an indent prefix, a Hex side panel
/// and a raw bytes search (the ticket's)
#[test]
fn copy_mode_from_search_keeps_cursor_row_in_view() {
    let ticket_setup = |s: &mut SettingsConfig| {
        s.show_timestamps = true;
        s.line_mode.wrap_indent = crate::configs::settings::PrefixWrapBehavior::Prefix;
    };
    let setups = [
        (tall_hex_lines(), false, "69 6E"),
        (
            tall_lines(LineDisplayMode::Binary, RawSideView::Hex, ticket_setup),
            true,
            "01101001 01101110",
        ),
    ];
    for (mut h, raw_search, shown) in setups {
        h.app.update(Action::Search(SearchModeAction::Start(
            SearchDirection::Forward,
        )));
        if raw_search {
            h.app.update(Action::Search(SearchModeAction::Kind));
        }
        let query = String::from("69 6e");
        h.app.update(Action::Search(SearchModeAction::Paste(query)));
        h.draw();
        h.app.update(Action::Search(SearchModeAction::Confirm));
        let rows = h.draw();
        assert!(shows(&rows, shown), "after Enter: {rows:#?}");
        for _ in 0..3 {
            h.app.update(Action::CopyMode(CopyModeAction::MoveRight));
            let rows = h.draw();
            assert!(shows(&rows, shown), "after a move: {rows:#?}");
        }
    }
}

/// MAX-123: entering copy mode at the bottom puts the cursor on the first row of the last
/// entry, which must be on screen even when that entry is taller than the view.
/// How: copy mode entered on the tall `F` entry, which starts with "ZZ" (5A 5A).
#[test]
fn copy_mode_at_bottom_shows_the_cursor_row() {
    let mut h = tall_hex_lines();
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    let rows = h.draw();
    assert!(shows(&rows, "5A 5A"), "{rows:#?}");
    h.app.update(Action::CopyMode(CopyModeAction::MoveRight));
    let rows = h.draw();
    assert!(shows(&rows, "5A 5A"), "{rows:#?}");
}

/// MAX-124: a view scrolled up into the history keeps showing the same rows when new lines
/// arrive, also when old ones are evicted; the live view still follows the new lines.
/// How: 20 numbered lines with a history of 15, scrolled up 3 rows, then 2 more lines
#[test]
fn scrolled_view_stays_put_when_lines_arrive() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 60, 12, |s| {
        s.line_mode.history_size = 15;
    });
    let line_rows = |rows: &[String]| -> Vec<String> {
        rows.iter()
            .filter(|row| row.contains("line "))
            .map(|row| row.chars().take(59).collect())
            .collect()
    };
    for i in 0..20 {
        h.feed(format!("line {i:02}\r\n").as_bytes());
    }
    h.draw();
    for _ in 0..3 {
        h.scroll(HistoryAction::ScrollUp(1));
    }
    let before = line_rows(&h.draw());
    h.feed(b"line 20\r\nline 21\r\n");
    assert_eq!(line_rows(&h.draw()), before);

    h.scroll(HistoryAction::ScrollToBottom);
    h.draw();
    h.feed(b"line 22\r\n");
    assert!(shows(&h.draw(), "line 22"));

    // a scroll not drawn yet when a line arrives: 2 rows up from "line 22", not from the
    // new line
    h.scroll(HistoryAction::ScrollUp(2));
    h.feed(b"line 23\r\n");
    let rows = line_rows(&h.draw());
    assert!(rows.last().unwrap().contains("line 20"), "{rows:#?}");
}

/// MAX-193: copy mode holds the live view when lines arrive, in both modes: the rows drawn
/// and the selection stay where they were. Leaving copy mode goes back to the live view; a
/// view scrolled up by hand before copy mode stays scrolled after it, and without copy mode
/// the live view follows.
/// How: 20 numbered lines in a 12-row screen, copy mode with a line selected, 2 more lines,
/// then Esc; again scrolled up 2 rows first. Line mode, then terminal mode.
#[test]
fn copy_mode_holds_the_live_view() {
    for mode in [Mode::Line, Mode::Terminal] {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 60, 12, |s| s.mode = mode);
        let line_rows = |rows: &[String]| -> Vec<String> {
            rows.iter()
                .filter(|row| row.contains("line "))
                .map(|row| row.chars().take(59).collect())
                .collect()
        };
        let selection = h_theme().ui.selection.bg;
        for i in 0..20 {
            h.app.feed_rx(format!("line {i:02}\r\n").as_bytes());
        }
        h.draw();
        h.app.update(Action::CopyMode(CopyModeAction::Enter));
        h.app.update(Action::CopyMode(CopyModeAction::MoveUp));
        h.app.update(Action::CopyMode(CopyModeAction::SelectLine));
        // the selected row: its text's first cell on the selection's background
        let selected = |h: &Harness, rows: &[String]| -> Vec<String> {
            let lines = rows
                .iter()
                .enumerate()
                .filter(|(_, row)| row.contains("line "));
            lines
                .filter(|&(y, row)| {
                    let x = cell_of(std::slice::from_ref(row), "line ").0;
                    bg_at(h, (x, y as u16)) == selection
                })
                .map(|(_, row)| row.chars().take(59).collect())
                .collect()
        };
        let rows = h.draw();
        let before = line_rows(&rows);
        let before_selected = selected(&h, &rows);
        assert_eq!(before_selected.len(), 1, "{mode:?} {rows:#?}");

        h.app.feed_rx(b"line 20\r\nline 21\r\n");
        let rows = h.draw();
        // the same rows, the blank one under them (the remote's cursor) may fill
        assert_eq!(line_rows(&rows)[..before.len()], before[..], "{mode:?}");
        assert!(!shows(&rows, "line 21"), "{mode:?} {rows:#?}");
        assert_eq!(selected(&h, &rows), before_selected, "{mode:?} {rows:#?}");

        h.app.update(Action::CopyMode(CopyModeAction::Exit));
        let rows = h.draw();
        assert!(shows(&rows, "line 21"), "{mode:?} {rows:#?}");
        h.app.feed_rx(b"line 22\r\n");
        assert!(shows(&h.draw(), "line 22"), "{mode:?}");

        // scrolled up by hand first: still scrolled after copy mode
        h.scroll(HistoryAction::ScrollUp(2));
        h.draw();
        h.app.update(Action::CopyMode(CopyModeAction::Enter));
        let before = line_rows(&h.draw());
        h.app.feed_rx(b"line 23\r\n");
        h.app.update(Action::CopyMode(CopyModeAction::Exit));
        let rows = h.draw();
        assert_eq!(line_rows(&rows), before, "{mode:?}");
        assert!(!shows(&rows, "line 23"), "{mode:?} {rows:#?}");
    }
}

/// MAX-124, with rows: scrolled up one row inside the last tall entry (the entry offset is
/// still 0, only rows are hidden below), a new tall line leaves the view where it was.
#[test]
fn view_scrolled_inside_the_last_entry_stays_put() {
    let mut h = tall_binary_lines();
    h.draw();
    h.scroll(HistoryAction::ScrollUp(1));
    let before = binary_rows(&h.draw());
    let mut bytes = vec![b'~'; 120];
    bytes.extend_from_slice(b"\r\n");
    h.feed(&bytes);
    assert_eq!(binary_rows(&h.draw()), before);
}

/// A row with each run of blanks and border line as one space: the search bar reads as
/// `/hit (1/3) n/N Match`, its counter and hints at the right end (MAX-218)
fn squeeze(row: &str) -> String {
    let mut out = String::with_capacity(row.len());
    for c in row.chars() {
        let blank = c == ' ' || c == '─';
        if !(blank && out.ends_with(' ')) {
            out.push(if blank { ' ' } else { c });
        }
    }
    out
}

/// Some row holds `text` once squeezed: the search bar's query and counter together
fn has_bar(rows: &[String], text: &str) -> bool {
    rows.iter().any(|row| squeeze(row).contains(text))
}

fn search(h: &mut Harness, query: &str) {
    h.app.update(Action::Search(SearchModeAction::Start(
        SearchDirection::Forward,
    )));
    h.app
        .update(Action::Search(SearchModeAction::Paste(query.to_string())));
}

/// MAX-72: a search jump centers the view on the match once; after that the view scrolls
/// freely and stays where it was moved, also on Next to the match it still shows.
/// How: 40 numbered lines, search "line 20", scroll down 3 rows, draw twice, then Next
#[test]
fn search_view_scrolls_freely_after_the_jump() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 60, 12);
    for i in 0..40 {
        h.feed(format!("line {i:02}\r\n").as_bytes());
    }
    h.draw();
    let line_rows = |rows: &[String]| -> Vec<String> {
        rows.iter()
            .filter(|row| row.starts_with("│ line"))
            .map(|row| row.chars().take(9).collect())
            .collect()
    };
    search(&mut h, "line 20");
    let centered = line_rows(&h.draw());
    assert!(centered.contains(&"│ line 20".to_string()), "{centered:#?}");

    h.scroll(HistoryAction::ScrollDown(3));
    let moved = line_rows(&h.draw());
    assert_eq!(
        moved[..moved.len() - 3],
        centered[3..],
        "{centered:#?} {moved:#?}"
    );
    assert_eq!(line_rows(&h.draw()), moved);

    // MAX-215: the search runs in copy mode, whose view stays when it shows the match
    h.app.update(Action::Search(SearchModeAction::Next));
    assert_eq!(line_rows(&h.draw()), moved);
}

/// MAX-72: the raw panel pan is centered on the match by the jump, then follows the side
/// pan keys, in line mode and in terminal mode.
/// How: a line of 100 bytes with "QQ" at 90 (far right in the Hex panel), search "QQ",
/// pan the side panel left by 6, draw twice
#[test]
fn search_raw_pan_moves_after_the_jump() {
    let mut line = vec![b'a'; 100];
    line[90..92].copy_from_slice(b"QQ");
    line.extend_from_slice(b"\r\n");

    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.app.settings_mut().line_mode.wrap_mode = crate::configs::WrapMode::Truncate;
    h.feed(&line);
    h.draw();

    search(&mut h, "QQ");
    h.draw();
    let centered = h.app.line_mode.line_bytes().pan_x();
    assert!(centered >= 6, "{centered}");
    h.app.update(Action::App(crate::inputs::AppAction::SideView(
        crate::inputs::SideViewAction::PanLeft(2),
    )));
    h.draw();
    h.draw();
    assert_eq!(h.app.line_mode.line_bytes().pan_x(), centered - 6);
}

/// MAX-72: terminal mode scrolls while the search bar is open (the scroller's offset counts
/// the rows panned inside the grid, then the scrollback).
#[test]
fn terminal_scrolls_during_a_search() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
        s.mode = Mode::Terminal;
    });
    for i in 0..60 {
        let line = format!("line {i:02}\r\n");
        h.app
            .terminal_mode
            .process_rx(TextEncoding::Utf8, line.as_bytes());
    }
    h.draw();
    search(&mut h, "line 50");
    h.draw();
    let before = h.app.terminal_mode.scroller().offset_y;
    h.scroll(HistoryAction::ScrollUp(3));
    h.draw();
    assert_eq!(h.app.terminal_mode.scroller().offset_y, before + 3);
}

/// MAX-72: the view stored by a search jump is the centered one, also inside tall entries:
/// the next frame (plain scrolling from that position) shows the same rows.
/// How: the tall Hex lines, search "69 6e" (inside `E`), draw twice; then the same at the
/// bottom (`F` holds "ZZ", the view ends on the last row: back to the live view)
#[test]
fn search_jump_view_is_kept_with_tall_entries() {
    for query in ["69 6e", "ZZ"] {
        let mut h = tall_hex_lines();
        search(&mut h, query);
        let jumped = h.draw();
        assert_eq!(h.draw(), jumped, "{query}");
    }
}

/// MAX-71, MAX-252: terminal mode's raw panel pans the dump's bytes and text, not past the
/// text's end, on a byte start; the offset column stays.
/// How: 80 columns, Binary (8 bytes a line, wider than the panel), pan right by 100 bytes
#[test]
fn terminal_raw_pan_stops_at_the_dump_end() {
    let mut h = terminal_raw(b"a\xF1\x80b\x1b[0m");
    h.app.settings_mut().raw_side.view = RawSideView::Binary;
    h.draw();
    h.app.update(Action::App(crate::inputs::AppAction::SideView(
        crate::inputs::SideViewAction::PanRight(100),
    )));
    let max = h.app.terminal_mode.dump().pan_x();
    assert!(max > 0 && max.is_multiple_of(9), "{max}");
    h.app.update(Action::App(crate::inputs::AppAction::SideView(
        crate::inputs::SideViewAction::PanRight(1),
    )));
    assert_eq!(h.app.terminal_mode.dump().pan_x(), max);
    let rows = h.draw();
    assert!(shows(&rows, "00000030"), "{rows:#?}");
    assert!(shows(&rows, "a..b.[0m"), "{rows:#?}");
}

/// The two hex digits under the frame's cursor (MAX-71)
fn under_cursor(h: &mut Harness, rows: &[String]) -> String {
    let pos = h.terminal.get_cursor_position().unwrap();
    rows[pos.y as usize]
        .chars()
        .skip(pos.x as usize)
        .take(2)
        .collect()
}

/// MAX-71: on the raw side the copy cursor is drawn on its byte in the raw panel, also on
/// bytes the text does not show.
/// How: a green "ok" line and "abc", Hex panel; copy mode (on "abc"), Tab: on 61 ("a"); up:
/// on 1B, the ESC starting the line; Tab back: the cursor is on the "o" of the text
#[test]
fn raw_copy_cursor_is_drawn_in_the_panel() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.feed(b"\x1b[32mok\x1b[0m\r\nabc\r\n");
    h.draw();
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    h.app.update(Action::CopyMode(CopyModeAction::ToggleSide));
    let rows = h.draw();
    assert_eq!(under_cursor(&mut h, &rows), "61");
    h.app.update(Action::CopyMode(CopyModeAction::MoveUp));
    let rows = h.draw();
    assert_eq!(under_cursor(&mut h, &rows), "1B");
    h.app.update(Action::CopyMode(CopyModeAction::ToggleSide));
    let rows = h.draw();
    assert_eq!(under_cursor(&mut h, &rows), "ok");
}

/// Screen cell (x, y) where `text` starts, searched in chars (single-width cells)
fn cell_of(rows: &[String], text: &str) -> (u16, u16) {
    let needle: Vec<char> = text.chars().collect();
    for (y, row) in rows.iter().enumerate() {
        let chars: Vec<char> = row.chars().collect();
        if let Some(x) = chars.windows(needle.len()).position(|w| w == needle) {
            return (x as u16, y as u16);
        }
    }
    panic!("{text} not on screen: {rows:#?}");
}

fn bg_at(h: &Harness, (x, y): (u16, u16)) -> Option<ratatui::style::Color> {
    Some(h.terminal.backend().buffer()[(x, y)].bg)
}

/// MAX-71: the panel the cursor is not in shows a ghost of it, and a selection made on the
/// raw side covers its bytes, the ones the text does not show included. MAX-193: in the
/// `selection_raw` style while the cursor is on the raw side, `selection` back on the text.
/// MAX-262: the panel without the cursor shows it in the dim ghost of that hue.
/// How: green "ok" and "abc", Hex panel. Copy mode on "abc": ghost on 61. Raw side, up to
/// 1B: ghost on the "o" of "ok". Select 1B to 6D (the 5 bytes of ESC[32m): selected, 6F not;
/// then the text side again, the panel in the text hue's ghost
#[test]
fn copy_ghosts_and_raw_selection() {
    let ghost = h_theme().ui.cursor_ghost.bg;
    let selection = h_theme().ui.selection_raw.bg;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.feed(b"\x1b[32mok\x1b[0m\r\nabc\r\n");
    h.draw();
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    let rows = h.draw();
    assert_eq!(bg_at(&h, cell_of(&rows, "61 62")), ghost);

    h.app.update(Action::CopyMode(CopyModeAction::ToggleSide));
    h.app.update(Action::CopyMode(CopyModeAction::MoveUp));
    let rows = h.draw();
    assert_eq!(bg_at(&h, cell_of(&rows, "ok")), ghost);
    assert_ne!(bg_at(&h, cell_of(&rows, "61 62")), ghost);

    h.app.update(Action::CopyMode(CopyModeAction::Select));
    for _ in 0..4 {
        h.app.update(Action::CopyMode(CopyModeAction::MoveRight));
    }
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "1B 5B 33 32 6D 6F");
    assert_eq!(bg_at(&h, (x, y)), selection);
    assert_eq!(bg_at(&h, (x + 12, y)), selection);
    assert_ne!(bg_at(&h, (x + 15, y)), selection);
    assert_ne!(selection, h_theme().ui.selection.bg);

    h.app.update(Action::CopyMode(CopyModeAction::ToggleSide));
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "1B 5B 33 32 6D 6F");
    assert_eq!(bg_at(&h, (x, y)), h_theme().ui.selection_ghost.bg);
}

/// MAX-262: in line mode the copy cursor's ghost sits on the selection's end, in the other
/// panel: both backgrounds mixed, so its cell still reads as selected.
/// How: "abc", Hex panel. Copy mode, select "ab": 61 in the text hue's ghost, 62 mixed with
/// the cursor's ghost. Tab: the cursor in the panel, the "b" in the text mixed with the raw
/// hue's ghost
#[test]
fn line_mode_ghost_mixes_with_the_selection() {
    use ratatui::style::Color::Rgb;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.feed(b"abc\r\n");
    h.draw();
    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::Select);
    copy(&mut h, CopyModeAction::MoveRight);
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "61 62 63");
    assert_eq!(bg_at(&h, (x, y)), h_theme().ui.selection_ghost.bg, "61");
    // #5F3A5F and #4A4A5A averaged
    assert_eq!(bg_at(&h, (x + 3, y)), Some(Rgb(0x54, 0x42, 0x5C)), "62");

    copy(&mut h, CopyModeAction::ToggleSide);
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "abc");
    assert_eq!(bg_at(&h, (x, y)), h_theme().ui.selection_raw_ghost.bg, "a");
    // #5F3434 and #4A4A5A averaged
    assert_eq!(bg_at(&h, (x + 1, y)), Some(Rgb(0x54, 0x3F, 0x47)), "b");
}

fn h_theme() -> ThemeConfig {
    ThemeConfig::default()
}

/// MAX-127: `V` through the default keymap selects whole lines in line mode: every char of
/// them is highlighted, in the text and in the raw panel (its ghost, MAX-262), whatever the
/// cursor's column.
/// How: copy mode on the last line, `l` twice, `V`, `k`: both lines are highlighted from
/// their first char to their last, and their bytes in the panel.
#[test]
fn select_line_key_highlights_whole_lines() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.feed(b"first line\r\nsecond line\r\n");
    h.draw();
    let key = |h: &mut Harness, code, modifiers| {
        let event = Event::Key(crossterm::event::KeyEvent::new(code, modifiers));
        let action = crate::inputs::handle_event(event, &h.app);
        h.app.update(action);
    };
    use crossterm::event::KeyCode::Char;
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    key(&mut h, Char('l'), KeyModifiers::NONE);
    key(&mut h, Char('l'), KeyModifiers::NONE);
    key(&mut h, Char('V'), KeyModifiers::SHIFT);
    key(&mut h, Char('k'), KeyModifiers::NONE);
    assert!(h.app.line_mode.copy_state().line_select);
    let rows = h.draw();

    let selection = h_theme().ui.selection.bg;
    for (text, len) in [("first line", 10), ("second line", 11)] {
        let (x, y) = cell_of(&rows, text);
        assert_eq!(bg_at(&h, (x, y)), selection, "{text}");
        assert_eq!(bg_at(&h, (x + len - 1, y)), selection, "{text}");
    }
    // "fi" and "ne" of "first line", in the panel
    let ghost = h_theme().ui.selection_ghost.bg;
    let (x, y) = cell_of(&rows, "66 69");
    assert_eq!(bg_at(&h, (x, y)), ghost);
    let (x, y) = cell_of(&rows, "6E 65");
    assert_eq!(bg_at(&h, (x + 3, y)), ghost);
}

/// Rows of a frame drawn with `overlay` open and the `[dialog]` of `keymap`
/// (the default ones when empty)
fn popup_rows(overlay: Overlay, keymap: &[(&str, &str)]) -> Vec<String> {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    if !keymap.is_empty() {
        let config = KeyBindingsConfig {
            dialog_actions: keymap
                .iter()
                .map(|(k, a)| (k.to_string(), a.to_string()))
                .collect(),
            ..Default::default()
        };
        h.app.key_resolver = KeyResolver::try_new(&config).unwrap();
    }
    h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
    h.draw()
}

fn has(rows: &[String], text: &str) -> bool {
    rows.iter().any(|row| row.contains(text))
}

/// Popup hints show the keys of the user's keymap (MAX-73).
#[test]
fn popup_hints_follow_the_keymap() {
    let serial = || Overlay::LinkSettings(LineSettingsDialog::new(&LinkConfig::default()));

    let rows = popup_rows(serial(), &[]);
    assert!(has(&rows, "Enter Apply · Esc Cancel"), "{rows:#?}");

    let rows = popup_rows(serial(), &[("x", "close"), ("ctrl-s", "confirm")]);
    assert!(has(&rows, "Ctrl-s Apply · x Cancel"), "{rows:#?}");

    let rows = popup_rows(Overlay::Help(HelpDialog::new()), &[]);
    assert!(
        has(
            &rows,
            "Left/Right Tab · Up/Down Move · / Filter · c Config folder · Esc Close"
        ),
        "{rows:#?}"
    );

    // MAX-274: the settings say first that a setting's letter changes it
    let rows = popup_rows(Overlay::Settings(SettingsDialog::new()), &[("x", "close")]);
    assert!(has(&rows, "[key] Change · x Close"), "{rows:#?}");
}

/// MAX-274: the settings popup's letters are the prefixed keys' where they can be: `u` Add CR
/// (`Ctrl-a u`), `a` Add LF (`Ctrl-a a`), `O` Rx Encoding (`Ctrl-a O`); the settings they
/// pushed out moved: `r` Query Answers, `x` Backspace, `z` Mouse.
/// How: the popup open, each letter pressed, its setting compared before and after.
#[test]
fn settings_letters_follow_the_prefixed_keys() {
    use crossterm::event::KeyCode::Char;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let overlay = Overlay::Settings(SettingsDialog::new());
    h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
    h.draw();
    let state = |h: &Harness| {
        let s = h.app.settings();
        (
            s.add_cr,
            s.add_lf,
            s.encoding.as_str(),
            s.terminal_mode.answer_groups.is_empty(),
            s.terminal_mode.backspace.as_str(),
            s.ui.mouse,
        )
    };
    let before = state(&h);
    for letter in ['u', 'a', 'O', 'r', 'x', 'z'] {
        key_do(&mut h, Char(letter), KeyModifiers::NONE);
    }
    let after = state(&h);
    assert_ne!(after.0, before.0, "add cr");
    assert_ne!(after.1, before.1, "add lf");
    assert_ne!(after.2, before.2, "encoding");
    assert_ne!(after.3, before.3, "answers");
    assert_ne!(after.4, before.4, "backspace");
    assert_ne!(after.5, before.5, "mouse");
    assert!(h.app.overlay().is_some());
}

/// MAX-256: every key the settings popup shows works in both cases: none is one of the popups'
/// own keys (`h` `j` `k` `l` move, `g` goes home), which would take it first.
/// How: the popup drawn, each `[X]` label's letter pressed lowercase and uppercase
#[test]
fn settings_popup_keys_work_in_both_cases() {
    use crossterm::event::{KeyCode, KeyEvent};
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 40);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Settings(
            SettingsDialog::new(),
        ))));
    let rows = h.draw();
    let letters: Vec<char> = rows
        .iter()
        .flat_map(|row| row.match_indices('[').map(move |(at, _)| &row[at..]))
        .filter_map(|label| {
            let mut chars = label.chars();
            match (chars.next(), chars.next(), chars.next()) {
                (Some('['), Some(c), Some(']')) if c.is_ascii_alphabetic() => Some(c),
                _ => None,
            }
        })
        .collect();
    assert!(letters.contains(&'Y') && letters.len() > 10, "{letters:?}");
    for letter in letters {
        for (code, mods) in [
            (letter.to_ascii_lowercase(), KeyModifiers::NONE),
            (letter.to_ascii_uppercase(), KeyModifiers::SHIFT),
        ] {
            let event = Event::Key(KeyEvent::new(KeyCode::Char(code), mods));
            let action = crate::inputs::handle_event(event, &h.app);
            assert!(
                matches!(action, Action::Overlay(DialogAction::HandleKey(_))),
                "{code:?}: {action:?}"
            );
        }
    }
}

/// MAX-163: the settings show the config folder and the files a setting puts out of it;
/// `c` or a click on the folder copies its path, the file's number or a click on it the
/// file's, a number with no file nothing. The
/// help copies the folder with `c`, from any tab, or a click on its hint.
/// How: a theme set out of the folder; the settings popup drawn, `c`, clicks on both rows,
/// `1` and `2`;
/// then the help, `c` on its second tab and a click on the hint.
#[test]
fn settings_and_help_copy_the_config_folder() {
    use crossterm::event::KeyCode::{Char, Right};
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 40);
    h.app.settings_mut().theme_path = Some("/themes/dark.toml".into());
    let folder = crate::configs::AppConfig::config_dir();
    let folder_text = crate::paths::shorten_home(&folder);
    let copies = |effect: UpdateEffect| match effect {
        UpdateEffect::CopyToClipboardAs { text, what } => Some((text, what)),
        _ => None,
    };
    let folder_copy = Some((
        folder.display().to_string(),
        "config folder path".to_string(),
    ));
    let press =
        |h: &mut Harness, (x, y)| mouse_do(h, MouseEventKind::Down(MouseButton::Left), (x, y));

    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Settings(
            SettingsDialog::new(),
        ))));
    let rows = h.draw();
    assert!(
        has(&rows, &format!("[C] Config        : {folder_text}")),
        "{rows:#?}"
    );
    assert!(
        has(&rows, "[1] Theme         : /themes/dark.toml"),
        "{rows:#?}"
    );
    assert_eq!(
        copies(key_do(&mut h, Char('c'), KeyModifiers::NONE)),
        folder_copy
    );
    assert_eq!(
        copies(press(&mut h, cell_of(&rows, "[C] Config"))),
        folder_copy
    );
    let theme = Some((
        "/themes/dark.toml".to_string(),
        "theme file path".to_string(),
    ));
    assert_eq!(
        copies(press(&mut h, cell_of(&rows, "/themes/dark.toml"))),
        theme
    );
    assert_eq!(copies(key_do(&mut h, Char('1'), KeyModifiers::NONE)), theme);
    assert_eq!(copies(key_do(&mut h, Char('2'), KeyModifiers::NONE)), None);
    assert!(matches!(h.app.overlay(), Some(Overlay::Settings(_))));

    h.app.update(Action::Overlay(DialogAction::Close));
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Help(
            HelpDialog::new(),
        ))));
    key_do(&mut h, Right, KeyModifiers::NONE);
    assert_eq!(
        copies(key_do(&mut h, Char('c'), KeyModifiers::NONE)),
        folder_copy
    );
    let rows = h.draw();
    assert_eq!(
        copies(press(&mut h, cell_of(&rows, "Config folder"))),
        folder_copy
    );
    assert!(matches!(h.app.overlay(), Some(Overlay::Help(_))));
}

/// MAX-274: a file path too long for the settings popup is cut in its middle between whole
/// folders, so the row keeps the file's name whole; a click still copies the whole path.
/// How: a theme set to a long path out of the config folder, the popup drawn at 80x24.
#[test]
fn settings_cut_a_long_path_in_its_middle() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let path = "/srv/shared/maxicom/teams/firmware-bring-up/themes/dark-high-contrast.toml";
    h.app.settings_mut().theme_path = Some(path.into());
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Settings(
            SettingsDialog::new(),
        ))));
    let rows = h.draw();
    assert!(
        has(
            &rows,
            "[1] Theme         : /srv/…/themes/dark-high-contrast.toml"
        ),
        "{rows:#?}"
    );
    let press = mouse_do(
        &mut h,
        MouseEventKind::Down(MouseButton::Left),
        cell_of(&rows, "[1] Theme"),
    );
    assert!(matches!(
        press,
        UpdateEffect::CopyToClipboardAs { ref text, .. } if text == path
    ));
}

/// MAX-163: on a screen too short for the settings, the popup scrolls with a scrollbar; the
/// wheel and Down/End bring the last rows in view, the click targets follow the rows.
/// How: a 12-row screen; the popup drawn, End, drawn again, a click on the config row.
#[test]
fn settings_scroll_on_a_short_screen() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 12);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Settings(
            SettingsDialog::new(),
        ))));
    let rows = h.draw();
    assert!(has(&rows, "General"), "{rows:#?}");
    assert!(!has(&rows, "[C] Config"), "{rows:#?}");
    assert!(has(&rows, "▼"), "{rows:#?}");

    h.app.update(Action::Overlay(DialogAction::End));
    let rows = h.draw();
    assert!(!has(&rows, "General"), "{rows:#?}");
    assert!(has(&rows, "[C] Config"), "{rows:#?}");
    let folder = crate::configs::AppConfig::config_dir()
        .display()
        .to_string();
    let press = mouse_do(
        &mut h,
        MouseEventKind::Down(MouseButton::Left),
        cell_of(&rows, "[C] Config"),
    );
    assert!(matches!(
        press,
        UpdateEffect::CopyToClipboardAs { ref text, .. } if *text == folder
    ));

    h.app.update(Action::Overlay(DialogAction::Home));
    mouse_do(&mut h, MouseEventKind::ScrollDown, (50, 6));
    let rows = h.draw();
    assert!(!has(&rows, "General"), "{rows:#?}");
}

/// MAX-184: on 80x24 the settings show in two columns with no scrollbar, General and
/// Newlines on the left, Line Mode and Terminal Mode on the right, Files under both; a
/// click on a right-column row toggles its setting, `N` cycles what Enter sends. A
/// narrower screen has one column, scrolled. Each value is padded to the longest one, so
/// the popup keeps its width as they change (the mode, `Line` or `Terminal`). MAX-230: the
/// raw panel's and the plot's rows sit together, after Mouse. MAX-235: the values read the
/// same way, words in Title Case, switches `On` / `Off`, acronyms in capitals. MAX-297:
/// Comments last in General, a setting of both modes.
/// How: the popup at 80x24, a click on Query Answers, `N` three times, `M`; then at 60x24.
#[test]
fn settings_in_two_columns() {
    use crate::configs::settings::TxNewlineSymbol;
    use crossterm::event::KeyCode::Char;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let open = |h: &mut Harness| {
        let overlay = Overlay::Settings(SettingsDialog::new());
        h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
        h.draw()
    };
    let rows = open(&mut h);
    for row in [
        "General                           Line Mode",
        "[M] Input Mode    : Line          [W] Line Wrap     : Word-Wrap",
        "[B] Byte Inspect  : Off           Terminal Mode",
        "[V] Plot          : Off           [S] Size Mode     : Auto     ",
        "[F] Comments      : On            [R] Query Answers : On",
        "Newlines                          [X] Backspace     : DEL",
        "Newlines",
        "[N] Line Enter    : LF",
        "Files",
        "[C] Config        :",
    ] {
        assert!(has(&rows, row), "{row}: {rows:#?}");
    }
    assert!(!has(&rows, "▼"), "{rows:#?}");
    // MAX-235: every value in Title Case or an acronym (UTF8, LF), switches On / Off
    for row in &rows {
        for value in row.split(" : ").skip(1) {
            let value = value.split_whitespace().next().unwrap_or("");
            let acronym =
                ["UTF8", "ASCII", "CP437", "LF", "CR", "CRLF", "DEL", "BS"].contains(&value);
            let title = value.chars().next().is_some_and(char::is_uppercase)
                && !value.chars().skip(1).all(|c| c.is_uppercase());
            assert!(
                acronym || title || value.starts_with('~'),
                "{value:?} in {row:?}"
            );
        }
    }
    // Mouse, then the side panels' rows together (MAX-230)
    let row_of = |text| rows.iter().position(|row| row.contains(text)).unwrap();
    let order = [row_of("[Z] Mouse"), row_of("[B] Byte"), row_of("[V] Plot")];
    assert_eq!(order, [order[0], order[0] + 1, order[0] + 2], "{rows:#?}");

    let answers = h.app.settings().terminal_mode.answer_groups.is_empty();
    click(&mut h, cell_of(&rows, "Query Answers"));
    let now = h.app.settings().terminal_mode.answer_groups.is_empty();
    assert_eq!(now, !answers);
    let mut eols = Vec::new();
    for _ in 0..3 {
        key_do(&mut h, Char('n'), KeyModifiers::NONE);
        eols.push(h.app.settings().line_mode.tx_eol);
    }
    use TxNewlineSymbol::{Cr, CrLf, Lf};
    assert_eq!(eols, [Cr, CrLf, Lf]);

    let before = h.app.frame_map().popup;
    key_do(&mut h, Char('m'), KeyModifiers::NONE);
    let rows = h.draw();
    assert!(
        has(&rows, "[M] Input Mode    : Terminal      [W]"),
        "{rows:#?}"
    );
    assert_eq!(h.app.frame_map().popup, before);

    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 60, 24);
    let rows = open(&mut h);
    assert!(has(&rows, "[N] Line Enter    : LF"), "{rows:#?}");
    let side_by_side = |row: &String| row.contains("[M]") && row.contains("[W]");
    assert!(!rows.iter().any(side_by_side), "{rows:#?}");
    assert!(has(&rows, "▼"), "{rows:#?}");
}

/// The resize and recording popups center their content. The recording's stays put as its
/// name gets shorter, and moves once the name outgrows the widest it has been.
/// How: the resize popup, then the recording popup with a 30-char name, 10 chars deleted,
/// then 20 typed past the start; the column of each popup's labels.
#[test]
fn form_popups_center_their_content() {
    use crossterm::event::KeyCode::{Backspace, Char};
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let column = |rows: &[String], text: &str| cell_of(rows, text).0;
    let border = |rows: &[String]| column(rows, "┌");

    let resize = Overlay::TerminalSize(ResizeDialog::new(24, 80));
    h.app.update(Action::App(AppAction::OpenOverlay(resize)));
    let rows = h.draw();
    // the popup's 2 columns of border and padding, then at least 5 more
    assert!(
        column(&rows, "Rows    :") >= border(&rows) + 2 + 5,
        "{rows:#?}"
    );
    h.app.update(Action::Overlay(DialogAction::Close));

    let name = "a".repeat(30);
    let record = Overlay::FilePath(FilePathDialog::new(Stream::Text, name));
    h.app.update(Action::App(AppAction::OpenOverlay(record)));
    let rows = h.draw();
    let stream = column(&rows, "Stream  :");
    assert!(stream > border(&rows) + 2 + 2, "{rows:#?}");
    for _ in 0..10 {
        key_do(&mut h, Backspace, KeyModifiers::NONE);
    }
    assert_eq!(column(&h.draw(), "Stream  :"), stream);
    for _ in 0..20 {
        key_do(&mut h, Char('b'), KeyModifiers::NONE);
    }
    assert!(column(&h.draw(), "Stream  :") < stream);
}

/// A name longer than the recording or screenshot popup scrolls in its field: the cursor
/// at its end stays in the popup with the name's end before it, the recording's suffix
/// after it; the screenshot's note goes while the name doesn't leave room for it.
/// How: a 100-char name ending in "zzzz" in each popup, the cursor at its end.
#[test]
fn long_names_scroll_in_their_field() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let name = format!("{}zzzz", "a".repeat(96));
    let check = |h: &mut Harness, overlay, tail: &str| {
        h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
        let rows = h.draw();
        let popup = h.app.frame_map().popup.unwrap();
        let (x, y) = cursor_cell(h);
        assert!(x < popup.right() - 2, "{x} {popup:?} {rows:#?}");
        let row = &rows[y as usize];
        assert!(row.contains(tail), "{row:?}");
        assert!(!row.contains("[type filepath]"), "{row:?}");
        h.app.update(Action::Overlay(DialogAction::Close));
    };
    let record = Overlay::FilePath(FilePathDialog::new(Stream::Full, name.clone()));
    check(&mut h, record, "zzzz/");
    let shot = ScreenshotDialog::new(ScreenshotFormat::Text, &name, Screenshot::default());
    check(&mut h, Overlay::Screenshot(shot), "zzzz.txt");
}

/// MAX-12: the command line is a bordered popup of one row, its input a third of the way
/// down (MAX-311), or with `layout = "status_bar"` takes the status bar's row, inside its
/// box; the popup again when the status bar is hidden. The cursor follows the text.
/// How: the command line open with `help` typed, drawn in each case.
#[test]
fn command_line_layouts() {
    use crate::configs::{CommandLineLayout, StatusBarLayout};
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 24, |s| {
        s.ui.show_borders = true;
        s.ui.status_bar.layout = StatusBarLayout::Box;
    });
    let mut command_line = CommandLine::new(Vec::new(), Vec::new(), Vec::new());
    command_line.handle_action(DialogAction::Paste("help".into()));
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::CommandLine(
            Box::new(command_line),
        ))));

    // 64 wide, 3 high, the input row at a third of the height (MAX-311): inside the
    // border and the padding column
    let rows = h.draw();
    assert_eq!(cell_of(&rows, ":help"), (10, 8));
    assert_eq!(cursor_cell(&mut h), (15, 8));
    assert!(rows[7].contains(" Command "), "{:?}", rows[7]);
    assert!(has(&rows, "Enter Run · Esc Cancel"), "{rows:#?}");
    assert!(rows[22].starts_with("│ LINE "), "{:?}", rows[22]);

    h.app.settings_mut().command_line.layout = CommandLineLayout::StatusBar;
    let rows = h.draw();
    assert!(rows[22].starts_with("│:help "), "{:?}", rows[22]);
    assert!(rows[22].ends_with(" │"), "{:?}", rows[22]);
    assert_eq!(cursor_cell(&mut h), (6, 22));
    assert!(!has(&rows, " Command "), "{rows:#?}");

    h.app.settings_mut().ui.show_status_bar = false;
    let rows = h.draw();
    assert_eq!(cell_of(&rows, ":help"), (10, 8));
}

/// MAX-12: the command line scrolls as the TX input, a mark on the edge hiding text, and a
/// click on its text puts the cursor there; a click outside the popup still closes it.
/// How: 80 digits typed in the 59 columns of the popup's text, the cursor at the end.
#[test]
fn command_line_scroll_and_click() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let mut command_line = CommandLine::new(Vec::new(), Vec::new(), Vec::new());
    command_line.handle_action(DialogAction::Paste("0123456789".repeat(8)));
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::CommandLine(
            Box::new(command_line),
        ))));
    let input_cursor = |h: &Harness| match h.app.overlay() {
        Some(Overlay::CommandLine(command_line)) => command_line.input.visual_cursor(),
        _ => panic!("the command line is closed"),
    };

    // the text starts after the `:` at column 11: 22 columns hidden on the left
    let rows = h.draw();
    let row: Vec<char> = rows[8].chars().collect();
    assert_eq!(row[10..13], [':', '◀', '3'], "{:?}", rows[8]);
    assert_eq!(row[68], '9', "{:?}", rows[8]);
    assert_eq!(cursor_cell(&mut h), (69, 8));

    click(&mut h, (16, 8));
    assert_eq!(input_cursor(&h), 27);
    let rows = h.draw();
    assert_eq!(cursor_cell(&mut h), (16, 8), "{:?}", rows[8]);

    // the `:` puts it at the text's first column shown
    click(&mut h, (10, 8));
    assert_eq!(input_cursor(&h), 22);

    click(&mut h, (2, 8));
    assert!(h.app.overlay().is_none());
}

/// MAX-12: the completion is listed under the popup, one column inside it on each side,
/// with each command's help; the selected candidate is in the `selected` color and a click
/// takes one. With the status bar layout the list is above the bar, inside it too.
/// How: `help; toggle-d` typed (3 candidates), Tab, a click.
#[test]
fn command_line_completion_list() {
    use crate::configs::{CommandLineLayout, StatusBarLayout};
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 24, |s| {
        s.ui.show_borders = true;
        s.ui.status_bar.layout = StatusBarLayout::Box;
    });
    let open = |h: &mut Harness, text: &str| {
        let mut command_line = CommandLine::new(Vec::new(), Vec::new(), Vec::new());
        command_line.handle_action(DialogAction::Paste(text.into()));
        h.app
            .update(Action::App(AppAction::OpenOverlay(Overlay::CommandLine(
                Box::new(command_line),
            ))));
        h.draw()
    };

    // the popup on columns 8 to 71 and rows 7 to 9, the list on columns 9 to 70 from row 10
    let rows = open(&mut h, "help; toggle-d");
    let row: Vec<char> = rows[10].chars().collect();
    assert_eq!((row[9], row[70]), ('┌', '┐'), "{:?}", rows[10]);
    assert_eq!(cell_of(&rows, "toggle-display-mode"), (11, 11));
    assert!(
        rows[11].contains("Cycle the display mode"),
        "{:?}",
        rows[11]
    );
    assert_eq!(cell_of(&rows, "toggle-display-timestamp"), (11, 13));
    assert!(has(&rows, "Tab Complete"), "{rows:#?}");

    h.app.update(Action::Overlay(DialogAction::CycleNext));
    let rows = h.draw();
    assert!(
        rows[8].contains(":help; toggle-display-mode"),
        "{:?}",
        rows[8]
    );
    let selected = h.theme.command_line.selected.bg;
    assert_eq!(bg_at(&h, (17, 11)), selected);
    assert_ne!(bg_at(&h, (17, 12)), selected);

    click(&mut h, (17, 12));
    let rows = h.draw();
    assert!(
        rows[8].contains(":help; toggle-display-raw "),
        "{:?}",
        rows[8]
    );
    assert!(!has(&rows, "toggle-display-mode"), "{rows:#?}");

    // the bar's box on rows 21 to 23, the list on columns 1 to 78 above it
    h.app.close_overlay();
    h.app.settings_mut().command_line.layout = CommandLineLayout::StatusBar;
    let rows = open(&mut h, "toggle-d");
    assert_eq!(cell_of(&rows, "toggle-display-mode"), (3, 17));
    let row: Vec<char> = rows[16].chars().collect();
    assert_eq!((row[1], row[78]), ('┌', '┐'), "{:?}", rows[16]);
    assert!(rows[20].starts_with('└'), "{:?}", rows[20]);
    assert!(rows[22].starts_with("│:toggle-d"), "{:?}", rows[22]);
}

/// MAX-190: every candidate is one row, its help cut with `…`; under a rule, the selected
/// command's usage and its whole help wrapped. A click on a row takes its candidate. A
/// list longer than 8 rows keeps the selected one in view, and the wheel scrolls it.
/// How: `replay-re` typed on a 60-column screen, `replay-restart` (the longest help)
/// selected, a click on `replay-resume`; then every command listed, cycled to
/// `replay-restart`, the wheel down and up.
#[test]
fn command_line_selected_help_below_the_list() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 60, 24);
    let open = |h: &mut Harness, typed: &str, until: &str| {
        let mut command_line = CommandLine::new(Vec::new(), Vec::new(), Vec::new());
        if typed.is_empty() {
            command_line.handle_action(DialogAction::CycleNext);
        } else {
            command_line.handle_action(DialogAction::Paste(typed.into()));
        }
        while command_line.input.value() != until {
            command_line.handle_action(DialogAction::CycleNext);
        }
        h.app
            .update(Action::App(AppAction::OpenOverlay(Overlay::CommandLine(
                Box::new(command_line),
            ))));
        h.draw()
    };
    let rows = open(&mut h, "replay-re", "replay-restart");
    let (_, y) = cell_of(&rows, "replay-restart  Play the replay again");
    assert!(rows[usize::from(y)].contains("…"), "{rows:#?}");
    let (_, rule) = cell_of(&rows, "├");
    assert!(rows[usize::from(rule)].contains('┤'), "{rows:#?}");
    let usage = crate::commands::find_by_name("replay-restart")
        .unwrap()
        .usage();
    let under = rows[usize::from(rule) + 1].trim_matches([' ', '│']);
    assert_eq!(under, usage, "{rows:#?}");
    let help: Vec<&str> = rows[usize::from(rule) + 2..]
        .iter()
        .take_while(|row| !row.contains('└'))
        // the TX prompt in the column left of the list
        .map(|row| row.trim_matches([' ', '│', '>']))
        .collect();
    assert_eq!(
        help.join(" "),
        "Play the replay again from the start, on a clean screen"
    );

    click(&mut h, cell_of(&rows, "replay-resume "));
    assert!(has(&h.draw(), ":replay-resume "));

    // every command listed: 8 rows, the selected one the last shown
    h.app.close_overlay();
    let rows = open(&mut h, "", "replay-restart");
    let corner =
        |rows: &[String], c: char| (rows.iter()).position(|row| row.chars().nth(1) == Some(c));
    let top = corner(&rows, '┌').unwrap();
    let (_, rule) = cell_of(&rows, "├");
    assert_eq!(usize::from(rule) - top - 1, 8, "{rows:#?}");
    assert!(rows[usize::from(rule) - 1].contains("replay-restart "));
    // the wheel: a row down, the selection kept; back up
    let first = |rows: &[String]| rows[top + 1].clone();
    let before = first(&rows);
    h.app.update(Action::Overlay(DialogAction::Down));
    let rows = h.draw();
    assert_ne!(first(&rows), before, "{rows:#?}");
    assert!(has(&rows, ":replay-restart"), "{rows:#?}");
    h.app.update(Action::Overlay(DialogAction::Up));
    assert_eq!(first(&h.draw()), before);
}

fn raw_transfer(size: usize) -> crate::transfer::FileTransfer {
    crate::transfer::FileTransfer::raw(
        Box::new(std::io::Cursor::new(vec![b'x'; size])),
        "fw.bin".to_string(),
        size as u64,
        960.0,
        std::time::Duration::ZERO,
        std::time::Instant::now(),
    )
}

fn modem_transfer(size: usize) -> crate::transfer::FileTransfer {
    crate::transfer::FileTransfer::modem(
        Box::new(std::io::Cursor::new(vec![b'x'; size])),
        crate::transfer::modem::Protocol::Xmodem,
        "fw.bin".to_string(),
        size as u64,
        960.0,
        std::time::Instant::now(),
    )
}

/// MAX-162: the file being sent shows on the view's last row, only while it is sent, with a
/// gauge, the percent and the bytes: the prompt and the status bar under it don't move. The
/// default status bar doesn't show it (MAX-12 did); a click on the row's ✕ stops it.
#[test]
fn transfer_row_progress() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 10);
    let before = h.draw();
    assert!(!has(&before, "⇡"));
    h.app.update(Action::App(AppAction::StartTransfer(Box::new(
        raw_transfer(300),
    ))));
    let rows = h.draw();
    assert_eq!(rows[8..], before[8..]);
    assert!(rows[7].starts_with(" ⇡ fw.bin [░"), "{rows:#?}");
    assert!(
        rows[7].contains("]   0%  0/300 ") && rows[7].ends_with(" ✕ "),
        "{rows:#?}"
    );
    assert_eq!(rows.iter().filter(|row| row.contains('⇡')).count(), 1);

    let later = std::time::Instant::now() + std::time::Duration::from_secs(1);
    assert_eq!(h.app.transfer_step(&[], later).out.len(), 96);
    let rows = h.draw();
    assert!(
        rows[7].contains("[█████████░") && rows[7].contains("]  32%  96/300 "),
        "{rows:#?}"
    );

    click(&mut h, cell_of(&rows, "✕"));
    assert!(h.app.transfer().is_none());
    assert!(!has(&h.draw(), "⇡"));
}

/// MAX-162: a protocol transfer names its protocol and says it waits for the receiver until
/// its first NAK or C; on a narrow row the bytes go before the protocol and the gauge.
#[test]
fn transfer_row_protocol_and_narrow() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 10);
    h.app.update(Action::App(AppAction::StartTransfer(Box::new(
        modem_transfer(300),
    ))));
    let rows = h.draw();
    assert!(
        rows[7].starts_with(" ⇡ fw.bin XMODEM waiting for the receiver (C or NAK) "),
        "{rows:#?}"
    );

    h.app.transfer_step(b"C", std::time::Instant::now());
    let rows = h.draw();
    assert!(rows[7].starts_with(" ⇡ fw.bin XMODEM [░"), "{rows:#?}");
    assert!(rows[7].contains(" 0/300 "), "{rows:#?}");

    h.terminal.backend_mut().resize(40, 10);
    let rows = h.draw();
    assert!(rows[7].starts_with(" ⇡ fw.bin XMODEM [░"), "{rows:#?}");
    assert!(!rows[7].contains("/300"), "{rows:#?}");
    assert!(rows[7].ends_with(" ✕ "), "{rows:#?}");
}

/// MAX-162: `ui.transfer_row` off hides the row: the status bar's `{send_*}` variables can
/// show the transfer instead.
#[test]
fn transfer_row_off() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 10);
    h.app.settings_mut().ui.transfer_row = false;
    h.app.update(Action::App(AppAction::StartTransfer(Box::new(
        raw_transfer(300),
    ))));
    assert!(!has(&h.draw(), "⇡"));
}

/// MAX-162: a search during a transfer goes on its own row over the transfer row, with
/// borders too (its usual place is the history's bottom border, right under the view): from
/// the bottom, the status bar, the transfer row, the search bar. The status bar stays put.
#[test]
fn transfer_row_under_the_search_bar() {
    for borders in [false, true] {
        let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 12);
        h.app.settings_mut().ui.show_borders = borders;
        // an empty history draws no search bar
        h.feed(b"a\nb\n");
        let before = h.draw();
        h.app.update(Action::App(AppAction::StartTransfer(Box::new(
            raw_transfer(300),
        ))));
        h.app
            .update(KeyBindingAction::EnterSearch.to_action(&h.app));
        let rows = h.draw();
        let row_of = |text: &str| cell_of(&rows, text).1;
        let (search, transfer) = (row_of("(0/0)"), row_of("⇡ fw.bin"));
        assert_eq!(search + 1, transfer, "{rows:#?}");
        // the status bar on its row, or in the prompt's border: where it was
        let status = row_of("115200 8N1");
        assert_eq!(status, cell_of(&before, "115200 8N1").1, "{rows:#?}");
        assert!(transfer < status, "{rows:#?}");
    }
}

/// MAX-162: a download's row has ⇣ and waits for the sender; XMODEM sends no size, so the
/// row shows the bytes received, without a gauge or a percent.
#[test]
fn transfer_row_download() {
    use crate::transfer::{FileTransfer, modem::Protocol, modem::packet};
    let folder =
        std::env::temp_dir().join(format!("maxicom_test_{}_ui_download", std::process::id()));
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 10);
    let now = std::time::Instant::now();
    let transfer = FileTransfer::download(
        Protocol::Xmodem,
        folder.clone(),
        Some("dump.bin".into()),
        now,
    );
    h.app
        .update(Action::App(AppAction::StartTransfer(Box::new(transfer))));
    let rows = h.draw();
    assert!(
        rows[7].starts_with(" ⇣ dump.bin XMODEM waiting for the sender (sb, sx) "),
        "{rows:#?}"
    );

    h.app.transfer_step(&packet(1, &[7; 128], true), now);
    let rows = h.draw();
    assert!(rows[7].starts_with(" ⇣ dump.bin XMODEM  128 "), "{rows:#?}");
    assert!(
        !rows[7].contains('%') && !rows[7].contains('['),
        "{rows:#?}"
    );
    let _ = std::fs::remove_dir_all(&folder);
}

/// MAX-228: a notification said again while shown counts in its title.
#[test]
fn repeated_notification_counts() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 10);
    h.app.show_note(Note::warn("a warning"));
    assert!(has(&h.draw(), "┌ Warning ─"));
    h.app.show_note(Note::warn("a warning"));
    let rows = h.draw();
    assert!(has(&rows, "┌ Warning ×2 ─"), "{rows:#?}");
    assert_eq!(
        rows.iter().filter(|row| row.contains("a warning")).count(),
        1
    );
}

/// MAX-228: a notification's time starts at the first frame that shows it; a screen too
/// small for notifications leaves it waiting.
#[test]
fn notification_time_starts_when_drawn() {
    let expires = |h: &Harness| h.app.notifications.active_toasts()[0].expires_at;
    let mut small = Harness::line_mode(LineDisplayMode::Pretty, 20, 5);
    small
        .app
        .show_note(Note::new(ToastLevel::Error, "not seen yet"));
    small.draw();
    assert_eq!(expires(&small), None);

    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 10);
    h.app.show_note(Note::info("seen"));
    assert_eq!(expires(&h), None);
    h.draw();
    assert!(expires(&h).is_some());
}

#[test]
fn transfer_clock() {
    use crate::ui::transfer_row::clock;
    use std::time::Duration;
    assert_eq!(clock(Duration::from_secs(5)), "0:05");
    assert_eq!(clock(Duration::from_secs(65)), "1:05");
    assert_eq!(clock(Duration::from_secs(3725)), "1:02:05");
}

/// MAX-272: the gauge the transfer row and the loading popup share fills by the percent, capped
/// at full, always `width` cells inside.
/// How: 0, 50 and past 100 percent on 10 cells.
#[test]
fn transfer_gauge_fills_by_percent() {
    use crate::ui::transfer_row::gauge;
    let text = |percent| -> String {
        let style = ratatui::style::Style::default();
        gauge(percent, 10, style, style)
            .iter()
            .map(|span| span.content.as_ref())
            .collect()
    };
    assert_eq!(text(0), "[░░░░░░░░░░]");
    assert_eq!(text(50), "[█████░░░░░]");
    assert_eq!(text(250), "[██████████]");
}

#[test]
fn transfer_rate_and_bytes_texts() {
    use crate::ui::transfer_row::{bytes_text, rate_text};
    assert_eq!(rate_text(11_500.0), "11K/s");
    assert_eq!(rate_text(0.0), "0/s");
    assert_eq!(bytes_text(70 * 1024, Some(131 * 1024)), "70K/131K");
    assert_eq!(bytes_text(512, None), "512");
}

/// A text input popup types the keys that are not Esc, Enter, Tab or modified, so they
/// are not hints there.
/// How: Cancel bound to `q` only, then to `q` and Ctrl-q (`q` comes first in the order).
#[test]
fn text_input_popups_hint_only_keys_they_route() {
    let file = || Overlay::FilePath(FilePathDialog::new(Stream::Text, "log.txt".into()));
    let resize = || Overlay::TerminalSize(ResizeDialog::new(24, 80));

    let rows = popup_rows(file(), &[("q", "close"), ("enter", "confirm")]);
    assert!(has(&rows, "Enter Apply"), "{rows:#?}");
    assert!(!has(&rows, "Cancel"), "{rows:#?}");

    let rows = popup_rows(file(), &[("q", "close"), ("ctrl-q", "close")]);
    assert!(has(&rows, "Ctrl-q Cancel"), "{rows:#?}");

    let rows = popup_rows(resize(), &[]);
    assert!(
        has(&rows, "Tab Switch · Enter Apply · Esc Cancel"),
        "{rows:#?}"
    );
}

/// The alerts name the keys that answer them, and no longer Ctrl+C, which nothing binds.
/// Their text wraps, and they grow to show all of it.
#[test]
fn alert_hints_follow_the_keymap() {
    let rows = popup_rows(Overlay::DeviceDisconnected, &[]);
    assert!(has(&rows, "d Directory · Esc/Enter Quit"), "{rows:#?}");
    assert!(!has(&rows, "Ctrl"), "{rows:#?}");

    // a long port path wraps instead of being cut; the popup shows the link's address
    let port = "/dev/serial/by-id/usb-FTDI_FT232R_USB_UART_A50285BI-if00-port0";
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app
        .link_mut()
        .set_address(port.parse::<Address>().unwrap());
    h.app.update(Action::App(AppAction::OpenOverlay(
        Overlay::DeviceDisconnected,
    )));
    let rows = h.draw();
    assert!(has(&rows, "if00-port0"), "{rows:#?}");
    assert!(has(&rows, "Esc/Enter Quit"), "{rows:#?}");

    let rows = popup_rows(Overlay::DeviceDetached, &[]);
    assert!(
        has(&rows, "Enter Reattach · d Directory · Esc Quit"),
        "{rows:#?}"
    );

    let error = ErrorDialog::new("Oops", "it broke");
    let rows = popup_rows(Overlay::Error(error), &[("x", "close")]);
    assert!(has(&rows, "x Close"), "{rows:#?}");
}

/// MAX-163: an alert's border and title take its tone: the link and error alerts warn,
/// the quit question is neutral, the restore question is good news.
/// How: each popup opened, the color of the first letter of its title.
#[test]
fn alert_tones() {
    let title_fg = |h: &mut Harness, title: &str| {
        let rows = h.draw();
        let (x, y) = cell_of(&rows, &format!(" {title} "));
        h.terminal.backend().buffer()[(x + 1, y)].fg
    };
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let palette = h.theme.palette;
    let error = ErrorDialog::new("Oops", "it broke");
    for (overlay, title, color) in [
        (
            Overlay::DeviceDisconnected,
            "Connection Lost",
            palette.text_warn,
        ),
        (Overlay::DeviceDetached, "Detached", palette.text_warn),
        (Overlay::Error(error), "Oops", palette.text_warn),
        (Overlay::ConfirmQuit, "Quit", palette.main),
    ] {
        h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
        assert_eq!(title_fg(&mut h, title), color, "{title}");
        h.app.update(Action::Overlay(DialogAction::Close));
    }

    let dir = std::env::temp_dir().join(format!("maxicom_test_{}_alert_tones", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    crate::capture::tests::write_test_session(
        &dir,
        "/dev/ttyUSB0",
        &crate::capture::CaptureFormat::default(),
        b"old line\r\n",
        b"",
    );
    h.app.settings_mut().sessions.restore = crate::configs::settings::RestoreMode::Ask;
    h.app.restore_last_session(Some(&dir), None);
    assert_eq!(title_fg(&mut h, "Restore"), palette.text_good);
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-168: the disconnected and detached popups say the link's kind: a serial port's
/// words for a port, a connection's for a TCP link.
/// How: both popups on the default port, then on a TCP address.
#[test]
fn link_popups_follow_the_kind() {
    let rows = popup_rows(Overlay::DeviceDisconnected, &[]);
    assert!(has(&rows, "SERIAL PORT DISCONNECTED"), "{rows:#?}");
    assert!(has(&rows, "Waiting for it to come back"), "{rows:#?}");
    let rows = popup_rows(Overlay::DeviceDetached, &[]);
    assert!(has(&rows, "SERIAL PORT DETACHED"), "{rows:#?}");
    assert!(has(&rows, "Other programs can open it now"), "{rows:#?}");

    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app
        .link_mut()
        .set_address("tcp://192.168.1.50:4000".parse::<Address>().unwrap());
    for (overlay, words) in [
        (Overlay::DeviceDisconnected, "TCP CONNECTION LOST"),
        (Overlay::DeviceDetached, "TCP CONNECTION DETACHED"),
    ] {
        h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
        let rows = h.draw();
        assert!(has(&rows, words), "{rows:#?}");
        assert!(has(&rows, "192.168.1.50:4000"), "{rows:#?}");
        assert!(!has(&rows, "SERIAL") && !has(&rows, "Port "), "{rows:#?}");
        h.app.close_overlay();
    }
}

/// MAX-199: the lost popup says the read error that closed the link, under its next line;
/// a plain close shows none.
/// How: the popup drawn alone with a reason, then without.
#[test]
fn lost_popup_says_its_reason() {
    use crate::ui::popups::alert::render_disconnected_popup;
    let theme = ThemeConfig::default();
    let resolver = KeyResolver::try_new(&KeyBindingsConfig::default()).unwrap();
    let draw = |reason: Option<&str>| {
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| {
                let label = "COM3".to_string();
                let mut targets = Vec::new();
                let kind = crate::link::LinkKind::Serial;
                render_disconnected_popup(
                    kind,
                    label,
                    reason,
                    &resolver,
                    frame,
                    &theme,
                    &mut targets,
                );
            })
            .unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect()
            })
            .collect::<Vec<String>>()
    };
    let reason = "failed to read from the link: Bad command (os error 22)";
    let rows = draw(Some(reason));
    let next = rows
        .iter()
        .position(|row| row.contains("Waiting for it to come back"));
    let said = rows.iter().position(|row| row.contains("(os error 22)"));
    assert!(
        matches!((next, said), (Some(n), Some(s)) if s > n),
        "{rows:#?}"
    );
    let rows = draw(None);
    assert!(!has(&rows, "failed to read"), "{rows:#?}");
}

/// MAX-12: the help's third tab lists every command: those with arguments with their help
/// under them, then the others, one a row. MAX-239: the named commands of `[commands]` come
/// first, each with the line it runs and its help under them; no key is listed there, a key
/// bound to a named command is in its own tab.
/// How: the default keymap, the tab reached two forward from the first.
#[test]
fn help_lists_the_commands() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 60);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Help(
            HelpDialog::new(),
        ))));
    h.app.update(Action::Overlay(DialogAction::CycleNext));
    h.app.update(Action::Overlay(DialogAction::CycleNext));
    let rows = h.draw();
    let row_of = |rows: &[String], text: &str| rows.iter().position(|row| row.contains(text));
    let named = row_of(&rows, "Named commands, [commands] in keymap.toml:").expect("named");
    let expected = [
        " board-reset    dtr off; sleep 100; dtr on",
        "     Pulse DTR, which resets most boards",
        " ctrl-c         send-hex 03",
        "     Send Ctrl-c, which stops the program running",
        " ctrl-d         send-hex 04",
        "     Send Ctrl-d: the end of the input, or a shell's logout",
        " u-boot-toggle  trigger toggle u-boot",
        "     Arm / disarm the u-boot trigger",
    ];
    // a blank row under the header, as under the other tabs' title (MAX-274)
    assert!(
        rows[named + 1]
            .trim_matches([' ', '│', '█', '▲'])
            .is_empty(),
        "{rows:#?}"
    );
    for (i, text) in expected.into_iter().enumerate() {
        assert!(rows[named + 2 + i].contains(text), "{text}: {rows:#?}");
    }
    assert!(!has(&rows, "Ctrl-a, then:"), "{rows:#?}");
    assert!(!has(&rows, "copy mode "), "{rows:#?}");
    assert!(has(&rows, "on the command line (Ctrl-a :)"), "{rows:#?}");

    // scrolled down until `text` shows with the row under it
    let scroll_to = |h: &mut Harness, text: &str| loop {
        let rows = h.draw();
        if let Some(row) = row_of(&rows, text).filter(|row| !rows[row + 1].contains('└')) {
            return (rows[row].clone(), rows[row + 1].clone());
        }
        assert!(
            !has(&rows, " cancel "),
            "{text} not before the last command"
        );
        h.app.update(Action::Overlay(DialogAction::Down));
    };
    let (_, help) = scroll_to(&mut h, " dtr <state>");
    assert!(help.contains("     Set the DTR line: on or off"), "{help}");
    let (quit, _) = scroll_to(&mut h, " quit ");
    assert!(quit.contains("Quit maxicom"), "{quit}");
    // the last command, whole: the scrollbar keeps its own column
    h.app.update(Action::Overlay(DialogAction::End));
    let rows = h.draw();
    let last = &rows[row_of(&rows, " next-mark ").expect("next-mark")];
    assert!(last.contains("Go to the mark below "), "{last}");
}

/// MAX-12: the help popup takes four fifths of the screen, 74 columns at least; MAX-239:
/// 100 at most, room for the actions' help. Every tab fits from 99 columns, no arrow; at 80
/// the last ones hide behind `▶` (MAX-274: from 80 they all fit, at 60 they hide).
#[test]
fn help_popup_widens() {
    // MAX-274: the tabs fit from 80 columns (Direct, Term, Dialog), hide below
    for (width, popup, arrow) in [
        (200, 100, false),
        (99, 79, false),
        (80, 74, false),
        (60, 60, true),
    ] {
        let mut h = Harness::line_mode(LineDisplayMode::Pretty, width, 24);
        h.app
            .update(Action::App(AppAction::OpenOverlay(Overlay::Help(
                HelpDialog::new(),
            ))));
        let rows = h.draw();
        let top = rows.iter().find(|row| row.contains("┌ Help")).unwrap();
        assert_eq!(top.trim().chars().count(), popup, "{rows:#?}");
        assert_eq!(has(&rows, "Dialog"), !arrow, "{rows:#?}");
        assert_eq!(has(&rows, "▶"), arrow, "{rows:#?}");
    }
}

/// The help popup has a tab for the popup bindings, the last one (MAX-73), brought into
/// view when the tabs overflow (MAX-12).
/// How: back one tab from the first, with Close also on Ctrl-x.
#[test]
fn help_lists_the_popup_bindings() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let mut config = KeyBindingsConfig::default();
    config
        .dialog_actions
        .insert("ctrl-x".to_string(), "close".to_string());
    h.app.key_resolver = KeyResolver::try_new(&config).unwrap();
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Help(
            HelpDialog::new(),
        ))));
    h.app.update(Action::Overlay(DialogAction::CyclePrev));
    let rows = h.draw();

    assert!(has(&rows, "Dialog"), "{rows:#?}");
    let bound_to_close = |rows: &[String], key: &str| {
        let line = rows.iter().find(|row| row.contains(&format!(" {key} ")));
        line.is_some_and(|row| names(row, "close"))
    };
    // the letters come first, the named keys and the Ctrl ones below the view
    assert!(bound_to_close(&rows, "q"), "{rows:#?}");
    h.app.update(Action::Overlay(DialogAction::End));
    let rows = h.draw();
    assert!(bound_to_close(&rows, "Esc"), "{rows:#?}");
    assert!(bound_to_close(&rows, "Ctrl-x"), "{rows:#?}");
    assert!(rows.iter().any(|row| names(row, "cycle-next")), "{rows:#?}");
}

/// MAX-155: the prefix tab's actions start on one column, past the longest key
/// (`Shift-Right`, one char wider than the old fixed column). MAX-274: the prefix is said
/// once above the keys, each row has its key alone; the help comes first. The one-character
/// keys come first, their help right after them; the longer keys after a blank row and a
/// dimmed title, their help on a column of their own.
/// How: the default keymap, every page of the tab, `Shift-Right` sorting in the middle.
#[test]
fn help_prefix_actions_align() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 60);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Help(
            HelpDialog::new(),
        ))));
    let mut rows = h.draw();
    for _ in 0..20 {
        h.app.update(Action::Overlay(DialogAction::PageDown));
        rows.extend(h.draw());
    }
    assert!(has(&rows, "Shift-Right"), "{rows:#?}");
    assert!(has(&rows, "│  Named keys and combinations:"), "{rows:#?}");
    assert!(has(&rows, " Ctrl-a, then:"), "{rows:#?}");
    assert!(!has(&rows, "Ctrl-a + "), "{rows:#?}");
    // where the help starts, after a key at the row's start and the spaces padding it
    let help_column = |key: &str| {
        let start = format!("│  {key} ");
        let row = rows.iter().find(|row| row.contains(&start))?;
        let after = row.find(&start)? + start.len();
        Some(after + row[after..].find(|c| c != ' ')?)
    };
    let same = |columns: &[Option<usize>]| columns.iter().all(|c| c.is_some() && *c == columns[0]);
    let short = ["a", "e", "'", "z"].map(help_column);
    let long = ["Ctrl-l", "Shift-Right", "Shift-PageDown"].map(help_column);
    assert!(same(&short) && same(&long), "{rows:#?}");
    // the letters' help two columns after them, the long keys' further
    assert!(has(&rows, "│  a  Read a received CR"), "{rows:#?}");
    assert!(short[0] < long[0], "{rows:#?}");
}

/// MAX-274: `/` types a filter in the help: the rows of every tab holding it, under the tab's
/// name; `j` or `q` type while it takes the keys, the footer says how to leave it. Enter keeps
/// it and gives the keys back (`j` scrolls); Esc clears it, a second Esc closes the help; a
/// tab picked leaves it; no match says so.
/// How: the default keymap, keys through the input routing; "mark", Enter, Esc twice; then
/// "zq" and Left.
#[test]
fn help_filter_lists_matches_of_every_tab() {
    use crossterm::event::KeyCode::{Char, Enter, Esc, Left};
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 30);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Help(
            HelpDialog::new(),
        ))));
    h.draw();
    let help = |h: &Harness| match h.app.overlay() {
        Some(Overlay::Help(help)) => Some(help.clone()),
        _ => None,
    };
    let typed = |h: &mut Harness, text: &str| {
        for c in text.chars() {
            key_do(h, Char(c), KeyModifiers::NONE);
        }
    };
    typed(&mut h, "/mark");
    let rows = h.draw();
    assert!(has(&rows, "│  / mark "), "{rows:#?}");
    assert!(has(&rows, "Prefixed · Ctrl-a, then:"), "{rows:#?}");
    assert!(has(&rows, "  Commands "), "{rows:#?}");
    assert!(has(&rows, "Go to the mark above"), "{rows:#?}");
    assert!(!has(&rows, "Read a received CR"), "{rows:#?}");
    assert!(has(&rows, "Enter Keep · Esc Clear"), "{rows:#?}");

    key_do(&mut h, Enter, KeyModifiers::NONE);
    key_do(&mut h, Char('j'), KeyModifiers::NONE);
    let state = help(&h).expect("help open");
    assert_eq!(
        (state.query(), state.typing, state.scroll),
        (Some("mark"), false, 1)
    );
    let rows = h.draw();
    assert!(has(&rows, "/ Filter"), "{rows:#?}");

    key_do(&mut h, Esc, KeyModifiers::NONE);
    let state = help(&h).expect("help open");
    assert!(state.filter.is_none(), "{state:?}");
    let rows = h.draw();
    assert!(has(&rows, "Read a received CR"), "{rows:#?}");
    key_do(&mut h, Esc, KeyModifiers::NONE);
    assert!(help(&h).is_none());

    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Help(
            HelpDialog::new(),
        ))));
    typed(&mut h, "/zq");
    let rows = h.draw();
    assert!(has(&rows, "/ zq"), "{rows:#?}");
    assert!(has(&rows, "Nothing matches"), "{rows:#?}");
    key_do(&mut h, Enter, KeyModifiers::NONE);
    key_do(&mut h, Left, KeyModifiers::NONE);
    let state = help(&h).expect("help open");
    assert!(state.filter.is_none(), "{state:?}");
    assert_eq!(state.category, crate::overlays::HelpCategory::Dialog);
}

/// MAX-274: each tab of keys starts with where they work and the key that gets there, from
/// the keymap in use; the commands tab has its own headers.
/// How: the default keymap, each tab drawn in turn on a wide screen.
#[test]
fn help_tabs_say_where_their_keys_work() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 130, 24);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Help(
            HelpDialog::new(),
        ))));
    for title in [
        Some("Ctrl-a, then:"),
        Some("Without the prefix, in both modes, never sent:"),
        None,
        Some("In copy mode (Ctrl-a b):"),
        Some("In the search bar (Ctrl-a /):"),
        Some("In line mode (Ctrl-a m), while typing:"),
        Some("In terminal mode (Ctrl-a m), before the key is sent:"),
        Some("In the popups:"),
    ] {
        let rows = h.draw();
        match title {
            Some(title) => assert!(has(&rows, &format!("│  {title} ")), "{title}: {rows:#?}"),
            None => assert!(has(&rows, "Named commands"), "{rows:#?}"),
        }
        h.app.update(Action::Overlay(DialogAction::CycleNext));
    }
}

/// MAX-239: every help tab lists its keys with their help and name (MAX-274: `key  help  name`,
/// the name at the row's end). The keys bound to a command
/// without its arguments (`mark`, `break`, `plot`, `replay-stop`) are actions, and the keys
/// bound to a named command (`board-reset`, `u-boot-toggle`) are in their own tab too; the
/// commands tab lists no key. On 80 columns, the letters' helps fit whole beside their name.
/// How: the default keymap on a wide screen, each tab in turn, paged down to its end; then
/// the prefix tab on 80 columns.
#[test]
fn help_tabs_list_keys_and_names() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 130, 24);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Help(
            HelpDialog::new(),
        ))));
    let mut tabs = Vec::new();
    for _ in crate::overlays::HelpCategory::ALL {
        // the popup knows how far it scrolls once drawn
        let mut rows = h.draw();
        for _ in 0..12 {
            h.app.update(Action::Overlay(DialogAction::PageDown));
            rows.extend(h.draw());
        }
        tabs.push(rows);
        h.app.update(Action::Overlay(DialogAction::CycleNext));
    }
    let [
        prefix,
        direct,
        commands,
        copy,
        search,
        line,
        terminal,
        dialog,
    ] = &tabs[..]
    else {
        unreachable!("eight tabs");
    };
    let bound = |rows: &[String], key: &str, name: &str| {
        rows.iter()
            .any(|row| row.contains(&format!(" {key}  ")) && names(row, name))
    };
    let described = |rows: &[String], key: &str, help: &str| {
        rows.iter()
            .any(|row| row.contains(&format!(" {key}  ")) && row.contains(&format!("  {help}")))
    };
    for (rows, key, help) in [
        (prefix, "e", "Toggle local echo"),
        (prefix, "f", "Hold the line in break, 250 ms by default"),
        (prefix, "h", "Pulse DTR, which resets most boards"),
        (direct, "Ctrl-q", "Quit maxicom"),
        (copy, "k", "Cursor up"),
        (
            copy,
            ",",
            "Mark the cursor's line, waits for its letter (Enter: the first free one)",
        ),
        (copy, "Ctrl-y", "Scroll the view up a line"),
        (search, "Ctrl-n", "Next match"),
        (line, "Enter", "Send the line"),
        (terminal, "Alt-r", "Send the emulator's size to the device"),
        (dialog, "Esc", "Close the popup"),
    ] {
        assert!(described(rows, key, help), "{key}: {rows:#?}");
    }
    for (key, name) in [
        ("e", "toggle-local-echo"),
        ("'", "marks"),
        ("G", "plot-freeze"),
        (",", "mark"),
        ("f", "break"),
        ("g", "plot"),
        ("L", "replay-stop"),
        ("h", "board-reset"),
        ("U", "u-boot-toggle"),
    ] {
        assert!(bound(prefix, key, name), "{key}: {prefix:#?}");
    }
    assert!(bound(direct, "Ctrl-q", "quit"), "{direct:#?}");
    // the commands tab lists no key
    assert!(!has(commands, "Ctrl-a, then:"), "{commands:#?}");
    assert!(!has(commands, " copy mode , "), "{commands:#?}");
    for (key, help) in [
        ("h", "Pulse DTR"),
        ("f", "Hold the line"),
        ("g", "Show a plot"),
    ] {
        assert!(!described(commands, key, help), "{key}: {commands:#?}");
    }
    assert!(bound(copy, "k", "up"), "{copy:#?}");
    assert!(bound(copy, ",", "mark"), "{copy:#?}");
    assert!(bound(search, "Ctrl-n", "next"), "{search:#?}");
    assert!(bound(line, "Enter", "submit"), "{line:#?}");
    assert!(
        bound(terminal, "Alt-r", "auto-resize-remote"),
        "{terminal:#?}"
    );
    assert!(bound(dialog, "Esc", "close"), "{dialog:#?}");

    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Help(
            HelpDialog::new(),
        ))));
    let rows = h.draw();
    // MAX-274: on 80 columns, room for these helps whole beside their name (the cut is
    // `key_row_puts_the_name_last`'s)
    let row = |key: &str| {
        rows.iter()
            .find(|row| row.contains(&format!("│  {key}  ")))
            .unwrap()
    };
    let directory = row("d");
    assert!(
        directory.contains("the serial ports to switch to "),
        "{directory}"
    );
    assert!(names(directory, "directory"), "{directory}");
    let plot = row("g");
    assert!(plot.contains("or the next one "), "{plot}");
    assert!(names(plot, "plot"), "{plot}");
}

/// MAX-239: a key bound to a named command shows in its section's tab with the command's
/// help, its line without one; a direct one shows in the copy mode tab too, unless a copy
/// key takes it.
/// How: `bell` in line mode, `ctrl-c` direct on F5 and F8, F8 taken in copy mode; the line,
/// terminal and copy tabs on a wide screen.
#[test]
fn help_lists_named_keys_in_their_tab() {
    use crate::configs::keybindings::NamedCommandConfig;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 130, 40);
    let mut config = KeyBindingsConfig::default();
    let named = |run: &str, help: &str| NamedCommandConfig {
        run: run.to_string(),
        help: help.to_string(),
    };
    config
        .commands
        .insert("ctrl-c".into(), named("send-hex 03", "Send Ctrl-c"));
    config
        .commands
        .insert("bell".into(), named("send-hex 07", ""));
    config.direct_actions.insert("f5".into(), "ctrl-c".into());
    config.direct_actions.insert("f8".into(), "ctrl-c".into());
    config.line_mode.insert("f7".into(), "bell".into());
    config.terminal_mode.insert("f7".into(), "ctrl-c".into());
    config.copy_mode.insert("f8".into(), "bell".into());
    h.app.key_resolver = KeyResolver::try_new(&config).unwrap();
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Help(
            HelpDialog::new(),
        ))));
    let mut tabs = Vec::new();
    for _ in crate::overlays::HelpCategory::ALL {
        h.draw();
        h.app.update(Action::Overlay(DialogAction::End));
        tabs.push(h.draw());
        h.app.update(Action::Overlay(DialogAction::CycleNext));
    }
    let row = |rows: &[String], key: &str| -> String {
        let row = rows.iter().find(|row| row.contains(&format!(" {key} ")));
        row.cloned().unwrap_or_default()
    };
    let (direct, copy, line, terminal) = (&tabs[1], &tabs[3], &tabs[5], &tabs[6]);
    assert!(names(&row(direct, "F5"), "ctrl-c"), "{direct:#?}");
    assert!(row(direct, "F5").contains("Send Ctrl-c"), "{direct:#?}");
    assert!(names(&row(line, "F7"), "bell"), "{line:#?}");
    assert!(row(line, "F7").contains("send-hex 07"), "{line:#?}");
    assert!(names(&row(terminal, "F7"), "ctrl-c"), "{terminal:#?}");
    assert!(names(&row(copy, "F5"), "ctrl-c"), "{copy:#?}");
    assert!(names(&row(copy, "F8"), "bell"), "{copy:#?}");
}

/// Rows inside the popup frame (between its top and bottom borders), without the borders
/// MAX-143: the help's copy tab lists the scroll keys apart from the move keys, last: the
/// copy mode's own, then the direct scroll and pan keys no copy key takes.
/// Every tab ends with a blank row.
/// How: the default keymap, the copy tab (the fourth) scrolled to its end.
#[test]
fn help_lists_the_copy_scroll_keys_apart() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Help(
            HelpDialog::new(),
        ))));
    h.app.update(Action::Overlay(DialogAction::CycleNext));
    h.app.update(Action::Overlay(DialogAction::CycleNext));
    h.app.update(Action::Overlay(DialogAction::CycleNext));
    // the popup knows how far it scrolls once drawn
    h.draw();
    h.app.update(Action::Overlay(DialogAction::End));
    let rows = h.draw();
    let row_of = |text: &str| rows.iter().position(|row| row.contains(text));
    // the last row is blank, off the bottom border
    let bottom = rows.iter().position(|row| row.contains("└")).unwrap();
    let last = rows[bottom - 1].trim_matches(|c| " │▼".contains(c));
    assert!(last.is_empty(), "{rows:#?}");
    let header = row_of("Scrolling moves the view").expect("the scroll header");
    assert!(
        (rows.iter().position(|row| names(row, "down"))).is_none_or(|row| row < header),
        "{rows:#?}"
    );
    for scroll in ["scroll-up", "scroll-down", "scroll-to-top", "page-up"] {
        let below = rows[header..].iter().any(|row| names(row, scroll));
        assert!(below, "{scroll}: {rows:#?}");
    }
    // `PageUp` moves the copy cursor, the direct `Shift-PageUp` scrolls (MAX-155)
    assert!(
        row_of("Shift-PageUp").is_some_and(|row| row > header),
        "{rows:#?}"
    );
    assert!(row_of("Ctrl-y").is_some(), "{rows:#?}");
}

/// Whether a help row ends with the action or command name `name`, the scrollbar trimmed
/// (MAX-274: the name is dimmed at the row's right end)
fn names(row: &str, name: &str) -> bool {
    (row.trim_end_matches([' ', '│', '█', '▲', '▼'])).ends_with(&format!(" {name}"))
}

fn popup_inside(rows: &[String]) -> Vec<String> {
    let top = rows.iter().position(|row| row.contains('┌')).unwrap();
    let bottom = rows.iter().position(|row| row.contains('└')).unwrap();
    rows[top + 1..bottom]
        .iter()
        .map(|row| {
            let chars: Vec<char> = row.chars().collect();
            let left = chars.iter().position(|&c| c == '│').unwrap();
            let right = chars.iter().rposition(|&c| c == '│').unwrap();
            chars[left + 1..right].iter().collect()
        })
        .collect()
}

/// The form popups are as tall as their content: one padding row above and below it, no
/// empty rows left over, and one padding column on each side.
#[test]
fn popups_fit_their_content() {
    let popups = [
        Overlay::Settings(SettingsDialog::new()),
        Overlay::LinkSettings(LineSettingsDialog::new(&LinkConfig::default())),
        Overlay::FilePath(FilePathDialog::new(Stream::Text, "log.txt".into())),
        Overlay::TerminalSize(ResizeDialog::new(24, 80)),
    ];
    for overlay in popups {
        let rows = popup_rows(overlay, &[]);
        let inside = popup_inside(&rows);
        let blank = |row: &String| row.trim().is_empty();
        assert!(blank(&inside[0]), "{rows:#?}");
        assert!(blank(&inside[inside.len() - 1]), "{rows:#?}");
        assert!(!blank(&inside[1]), "{rows:#?}");
        assert!(!blank(&inside[inside.len() - 2]), "{rows:#?}");
        assert!(
            inside
                .iter()
                .all(|row| row.starts_with(' ') && row.ends_with(' ')),
            "{rows:#?}"
        );
    }
}

/// The serial popup shows the data and stop bits as numbers.
#[test]
fn serial_popup_values_are_readable() {
    let dialog = LineSettingsDialog::new(&LinkConfig::default());
    let rows = popup_rows(Overlay::LinkSettings(dialog), &[]);
    assert!(has(&rows, "< 8 >"), "{rows:#?}");
    assert!(has(&rows, "< 1 >"), "{rows:#?}");
}

/// MAX-156: a TCP link's popup shows its address and nothing to edit, and any key but
/// navigation closes it without reconfiguring.
/// How: the popup rows for a `tcp://` port, then its answers to Confirm and Right.
#[test]
fn serial_popup_for_a_tcp_link() {
    let config = LinkConfig {
        address: "tcp://192.168.1.50:4000".parse::<Address>().unwrap(),
        ..LinkConfig::default()
    };
    let rows = popup_rows(Overlay::LinkSettings(LineSettingsDialog::new(&config)), &[]);
    assert!(has(&rows, "Network Link"), "{rows:#?}");
    assert!(has(&rows, "tcp://192.168.1.50:4000"), "{rows:#?}");
    assert!(
        !has(&rows, "Baud Rate") && !has(&rows, "< 8 >"),
        "{rows:#?}"
    );

    let mut dialog = LineSettingsDialog::new(&config);
    assert!(matches!(
        dialog.handle_action(DialogAction::Right),
        crate::overlays::OverlayResponse::Handled
    ));
    assert_eq!(
        (&dialog.address, dialog.line),
        (&config.address, config.line)
    );
    assert!(matches!(
        dialog.handle_action(DialogAction::Confirm),
        crate::overlays::OverlayResponse::Close
    ));
}

/// MAX-166: a replayed session's popup shows what it was recorded with, and that a replay
/// has nothing to set.
/// How: the popup rows for a `file://` port with a recorded 9600 7E1.
#[test]
fn serial_popup_for_a_session_replay() {
    let config = LinkConfig {
        address: "file:///tmp/boot.raw".parse::<Address>().unwrap(),
        ..LinkConfig::default()
    };
    let line = crate::capture::CaptureLine {
        baud: 9600,
        framing: "7E1".parse().unwrap(),
    };
    let dialog = LineSettingsDialog::new(&config).with_recorded_line(Some(line));
    let rows = popup_rows(Overlay::LinkSettings(dialog), &[]);
    assert!(has(&rows, "Recorded    : 9600 7E1"), "{rows:#?}");
    assert!(has(&rows, "A replay plays what was recorded"), "{rows:#?}");
    assert!(!has(&rows, "Baud Rate"), "{rows:#?}");
}

/// MAX-166: a replay's popup shows its address and that a file has nothing to set.
/// How: the popup rows for a `file://` port.
#[test]
fn serial_popup_for_a_replay() {
    let config = LinkConfig {
        address: "file:///tmp/boot.raw".parse::<Address>().unwrap(),
        ..LinkConfig::default()
    };
    let rows = popup_rows(Overlay::LinkSettings(LineSettingsDialog::new(&config)), &[]);
    assert!(
        has(&rows, "Replay") && !has(&rows, "Network Link"),
        "{rows:#?}"
    );
    assert!(has(&rows, "file:///tmp/boot.raw"), "{rows:#?}");
    assert!(
        has(&rows, "A replayed file has no baud nor framing"),
        "{rows:#?}"
    );
    assert!(!has(&rows, "Baud Rate"), "{rows:#?}");
}

/// The text cursor of the text input popups sits right after the typed text.
#[test]
fn text_input_cursor_follows_the_text() {
    let popups = [
        (
            Overlay::FilePath(FilePathDialog::new(Stream::Text, "log.txt".into())),
            "log.txt",
        ),
        (Overlay::TerminalSize(ResizeDialog::new(24, 80)), "24"),
    ];
    for (overlay, text) in popups {
        let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
        h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
        let rows = h.draw();
        let (x, y) = cell_of(&rows, text);
        let cursor = h.terminal.get_cursor_position().unwrap();
        assert_eq!(
            (cursor.x, cursor.y),
            (x + text.len() as u16, y),
            "{rows:#?}"
        );
    }
}

/// The search bar hint names the keys of the user's `[search_mode]` (MAX-73), with or
/// without borders, and only the hints that fit whole.
/// How: the default keymap, then Next on F3, Previous on Shift-F3 and Cancel on Ctrl-g only
/// (Kind and Confirm unbound: no hint).
#[test]
fn search_bar_hint_follows_the_keymap() {
    for show_borders in [true, false] {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 90, 10, |settings| {
            settings.ui.show_borders = show_borders;
        });
        h.feed(b"hi there\r\n");
        search(&mut h, "hi");
        let rows = h.draw();
        assert!(
            has(
                &rows,
                "Ctrl-n/Ctrl-p Match · Esc Cancel · Enter Go · Tab Mode"
            ),
            "{rows:#?}"
        );

        let config = KeyBindingsConfig {
            search_mode: [
                ("f3", "next"),
                ("shift-f3", "previous"),
                ("ctrl-g", "cancel"),
            ]
            .iter()
            .map(|(k, a)| (k.to_string(), a.to_string()))
            .collect(),
            ..Default::default()
        };
        h.app.key_resolver = KeyResolver::try_new(&config).unwrap();
        let rows = h.draw();
        assert!(has(&rows, "F3/Shift-F3 Match · Ctrl-g Cancel"), "{rows:#?}");
        assert!(!has(&rows, "Tab"), "{rows:#?}");
    }

    // a narrow bar shows the hints that fit whole, Match first: Esc Cancel would end on
    // column 45
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 40, 10);
    h.feed(b"hi there\r\n");
    search(&mut h, "hi");
    let rows = h.draw();
    assert!(has(&rows, "(1/1)  Ctrl-n/Ctrl-p Match "), "{rows:#?}");
    assert!(!has(&rows, "Match ·"), "{rows:#?}");
}

/// A mouse event at a screen cell
fn mouse(kind: MouseEventKind, (x, y): (u16, u16), modifiers: KeyModifiers) -> Event {
    Event::Mouse(MouseEvent {
        kind,
        column: x,
        row: y,
        modifiers,
    })
}

/// The wheel scrolls the history, and pans it with Shift or sideways; over the raw panel
/// Shift+wheel pans the panel. In copy mode too, the copy cursor stays (MAX-143), and in a
/// popup it moves up and down (MAX-113).
/// How: line mode with the Hex panel, events on the history and on the panel, as they
/// were last drawn.
#[test]
fn mouse_wheel_scrolls_and_pans() {
    use crate::inputs::{DialogAction, SideViewAction, handle_event};
    use MouseEventKind::{ScrollDown, ScrollLeft, ScrollRight, ScrollUp};

    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 12);
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    for i in 0..30 {
        h.feed(format!("line {i:02} with some text\r\n").as_bytes());
    }
    h.draw();
    let areas = h.app.frame_areas();
    let text = (areas.content.x + 1, areas.content.y + 1);
    let raw = areas.raw_side.unwrap();
    let raw = (raw.x + 1, raw.y + 1);
    let none = KeyModifiers::NONE;
    let shift = KeyModifiers::SHIFT;
    let wheel = |h: &Harness, kind, at, modifiers| handle_event(mouse(kind, at, modifiers), &h.app);

    assert!(matches!(
        wheel(&h, ScrollUp, text, none),
        Action::History(HistoryAction::ScrollUp(3))
    ));
    assert!(matches!(
        wheel(&h, ScrollDown, raw, none),
        Action::History(HistoryAction::ScrollDown(3))
    ));
    assert!(matches!(
        wheel(&h, ScrollDown, text, shift),
        Action::History(HistoryAction::PanRight(4))
    ));
    assert!(matches!(
        wheel(&h, ScrollLeft, text, none),
        Action::History(HistoryAction::PanLeft(4))
    ));
    assert!(matches!(
        wheel(&h, ScrollUp, raw, shift),
        Action::App(AppAction::SideView(SideViewAction::PanLeft(2)))
    ));
    assert!(matches!(
        wheel(&h, ScrollRight, raw, none),
        Action::App(AppAction::SideView(SideViewAction::PanRight(2)))
    ));

    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    assert!(matches!(
        wheel(&h, ScrollUp, text, none),
        Action::History(HistoryAction::ScrollUp(3))
    ));
    assert!(matches!(
        wheel(&h, ScrollUp, text, shift),
        Action::History(HistoryAction::PanLeft(4))
    ));
    h.app.update(Action::CopyMode(CopyModeAction::Exit));

    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Help(
            HelpDialog::new(),
        ))));
    assert!(matches!(
        wheel(&h, ScrollDown, text, none),
        Action::Overlay(DialogAction::Down)
    ));
}

/// MAX-286: the API's notices have the palette's `api` border, a client's connect box and
/// the API's own box alike, their title still saying their level; the others keep their
/// level's color.
/// How: client `py` connected (its `api:py` box), a warning in the `api` box, a plain info;
/// each box's top-left corner.
#[test]
fn api_toasts_have_the_api_border() {
    use crate::notification::API_SLOT;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 30);
    h.app.client_connected(1);
    h.app.client_named(1, "py", None);
    h.app.client_read(1);
    h.app
        .show_note(Note::warn("API not started: busy").in_slot(API_SLOT));
    h.app.show_note(Note::info("plain toast"));
    let rows = h.draw();
    let api = ThemeConfig::default().palette.api;
    let corner = |text: &str| {
        let (_, y) = cell_of(&rows, text);
        let x = rows[y as usize - 1].chars().position(|c| c == '┌').unwrap() as u16;
        h.terminal.backend().buffer()[(x, y - 1)].fg
    };
    assert_eq!(corner("API client 'py' connected"), api, "{rows:#?}");
    assert_eq!(corner("API not started: busy"), api);
    assert!(has(&rows, "Warning"), "{rows:#?}");
    assert_ne!(corner("plain toast"), api);
}

/// MAX-197: a press anywhere on a toast dismisses that one, the others kept, and goes no
/// further: the popup under it stays open. A press beside the toasts doesn't touch them.
/// How: two toasts over the help popup, a press on the first one's text, then on the
/// second one's border, then one far from both.
#[test]
fn click_dismisses_a_toast() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app.show_note(Note::info("first toast"));
    h.app.show_note(Note::warn("second toast"));
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Help(
            HelpDialog::new(),
        ))));
    let rows = h.draw();
    let first = cell_of(&rows, "first toast");
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), first);
    let rows = h.draw();
    assert!(!has(&rows, "first toast"), "{rows:#?}");
    assert!(has(&rows, "second toast"), "{rows:#?}");
    assert!(matches!(h.app.overlay(), Some(Overlay::Help(_))));

    let (x, y) = cell_of(&rows, "Warning");
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), (x, y));
    let rows = h.draw();
    assert!(!has(&rows, "second toast"), "{rows:#?}");
    assert!(matches!(h.app.overlay(), Some(Overlay::Help(_))));

    h.app.show_note(Note::info("third toast"));
    h.draw();
    click(&mut h, (0, 23));
    let rows = h.draw();
    assert!(has(&rows, "third toast"), "{rows:#?}");
}

/// Terminal mode: a plain click only focuses, it doesn't enter copy mode, so the next keys
/// still reach the device. A drag selects from the press and copies on the release, a double
/// click its word, as before; in copy mode a click moves the cursor. Line mode
/// keeps a click on the history entering copy mode.
/// How: two lines on the grid; a click on "hello", a drag from it to "world", a double
/// click on "second", a click while in copy mode; then a click in line mode.
#[test]
fn terminal_click_only_focuses() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
        s.mode = Mode::Terminal;
    });
    h.app.feed_rx(b"hello world\r\nsecond line");
    let rows = h.draw();
    let (hello, world) = (cell_of(&rows, "hello"), cell_of(&rows, "world"));
    let down = MouseEventKind::Down(MouseButton::Left);
    let up = MouseEventKind::Up(MouseButton::Left);

    click(&mut h, hello);
    assert_eq!(h.app.copy_side(), None);
    assert_eq!(h.app.input_context(), crate::app::InputContext::Terminal);

    mouse_do(&mut h, down, hello);
    mouse_do(
        &mut h,
        MouseEventKind::Drag(MouseButton::Left),
        (world.0 + 4, world.1),
    );
    assert_eq!(h.app.copy_side(), Some(CopySide::Text));
    let effect = mouse_do(&mut h, up, (world.0 + 4, world.1));
    let copied = match effect {
        UpdateEffect::CopyToClipboard(text) => text,
        _ => panic!("no copy on the release"),
    };
    assert_eq!(copied, "hello world");
    assert_eq!(h.app.copy_side(), None);

    let rows = h.draw();
    let second = cell_of(&rows, "second");
    click(&mut h, second);
    assert_eq!(h.app.copy_side(), None);
    mouse_do(&mut h, down, second);
    assert_eq!(h.app.copy_side(), Some(CopySide::Text));
    let copied = match mouse_do(&mut h, up, second) {
        UpdateEffect::CopyToClipboard(text) => text,
        _ => panic!("no copy on the double click's release"),
    };
    assert_eq!(copied, "second");

    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    click(&mut h, hello);
    assert_eq!(h.app.copy_side(), Some(CopySide::Text));
    h.app.update(Action::CopyMode(CopyModeAction::Exit));

    let mut l = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    l.feed(b"hello\r\n");
    let rows = l.draw();
    click(&mut l, cell_of(&rows, "hello"));
    assert_eq!(l.app.copy_side(), Some(CopySide::Text));
}

/// The click that focuses the window doesn't select, in either mode: a press while it's
/// unfocused (a terminal that sends the click first), or right after it gained focus (one
/// that sends the focus first). A later click selects again; a quick second click after a
/// focus gained late (after the press) too.
/// How: line mode history, the focus lost then each order; a click 250 ms after the focus.
#[test]
fn focusing_click_doesnt_select() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.feed(b"hello\r\n");
    let rows = h.draw();
    let at = cell_of(&rows, "hello");
    let focus = |h: &mut Harness, on: bool| h.app.update(Action::App(AppAction::FocusGained(on)));
    // whether a click's press enters copy mode (quick clicks here make a double click,
    // which copies on the release: read on the press)
    let selects = |h: &mut Harness| {
        mouse_do(h, MouseEventKind::Down(MouseButton::Left), at);
        let on = h.app.copy_side().is_some();
        mouse_do(h, MouseEventKind::Up(MouseButton::Left), at);
        h.app.update(Action::CopyMode(CopyModeAction::Exit));
        on
    };

    // the click before the focus
    focus(&mut h, false);
    assert!(!selects(&mut h));
    focus(&mut h, true);
    assert!(selects(&mut h));

    // the focus before the click
    focus(&mut h, false);
    focus(&mut h, true);
    assert!(!selects(&mut h));
    assert!(selects(&mut h));

    // back by the keyboard, then a click later on
    focus(&mut h, false);
    focus(&mut h, true);
    std::thread::sleep(std::time::Duration::from_millis(250));
    assert!(selects(&mut h));
}

/// MAX-204: with `focus_effects` off the window keeps its focused look when it loses the
/// focus (the focused panel's border here), while the focusing click is still only a focus.
/// How: line mode with borders, the input box's corner color focused then unfocused, with
/// the setting on then off; then a click while unfocused.
#[test]
fn focus_effects_off_keeps_the_focused_look() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
        s.ui.show_borders = true;
    });
    h.feed(b"hello\r\n");
    let focus = |h: &mut Harness, on: bool| h.app.update(Action::App(AppAction::FocusGained(on)));
    // the input box's corner: the focused panel's border, gray when the window isn't focused
    let corner = |h: &mut Harness| {
        let y = cell_of(&h.draw(), "Transmit").1;
        h.terminal.backend().buffer()[(0, y)].fg
    };
    let focused = corner(&mut h);
    focus(&mut h, false);
    assert_ne!(corner(&mut h), focused);

    h.app.settings_mut().ui.focus_effects = false;
    assert_eq!(corner(&mut h), focused);
    let rows = h.draw();
    mouse_do(
        &mut h,
        MouseEventKind::Down(MouseButton::Left),
        cell_of(&rows, "hello"),
    );
    assert_eq!(h.app.copy_side(), None);
}

/// Terminal mode scrolled into the history: the real cursor isn't placed, a fake one is drawn
/// where the remote's cursor still shows, in the unfocused cursor's style, so it doesn't
/// vanish. Live, the real cursor is back.
/// How: the grid sized to the view, 30 rows then the cursor 4 rows up from the bottom, the
/// view scrolled up 2 rows.
#[test]
fn scrolled_terminal_keeps_a_fake_cursor() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
        s.mode = Mode::Terminal;
        // `auto` would grow it back to its 24 rows
        s.terminal_mode.dimension_mode = crate::configs::TerminalDimensionMode::GrowOnly;
    });
    // the grid as tall as the view: scrolling up goes into the history, not a pan of it
    h.draw();
    h.app.update(Action::Terminal(
        crate::inputs::TerminalAction::AutoResizeEmulatorToViewer,
    ));
    let bytes: String = (0..30).map(|i| format!("row {i:02}\r\n")).collect();
    h.app.feed_rx(bytes.as_bytes());
    h.app.feed_rx(b"\x1b[4A\x1b[2Kat");
    let rows = h.draw();
    let live = cursor_cell(&mut h);
    assert_eq!(live, (cell_of(&rows, "at").0 + 2, cell_of(&rows, "at").1));

    h.scroll(HistoryAction::ScrollUp(2));
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "at");
    // on the empty cell after "at": the unfocused glyph in the unfocused cursor's color
    let fake = &h.terminal.backend().buffer()[(x + 2, y)];
    assert_eq!(fake.symbol(), "█", "{rows:#?}");
    assert_eq!(Some(fake.fg), h_theme().ui.cursor_unfocused.fg);

    h.scroll(HistoryAction::ScrollToBottom);
    let rows = h.draw();
    assert_eq!(cursor_cell(&mut h), live, "{rows:#?}");
}

/// A mouse event through the input path, applied
fn mouse_do(h: &mut Harness, kind: MouseEventKind, at: (u16, u16)) -> UpdateEffect {
    let action = crate::inputs::handle_event(mouse(kind, at, KeyModifiers::NONE), &h.app);
    h.app.update(action)
}

fn click(h: &mut Harness, at: (u16, u16)) {
    mouse_do(h, MouseEventKind::Down(MouseButton::Left), at);
    mouse_do(h, MouseEventKind::Up(MouseButton::Left), at);
}

fn cursor_cell(h: &mut Harness) -> (u16, u16) {
    let pos = h.terminal.get_cursor_position().unwrap();
    (pos.x, pos.y)
}

/// Wrapped lines with a timestamp gutter, in line mode
fn wrapped_lines() -> Harness {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 40, 12, |settings| {
        settings.show_timestamps = true;
    });
    for i in 0..30 {
        h.feed(format!("line {i:02} alpha beta gamma delta epsilon zeta eta theta\r\n").as_bytes());
    }
    h
}

/// A click in the history puts the copy cursor on the clicked char, on a first row or a
/// wrapped one, and the view stays where it was (MAX-113).
/// How: wrapped lines with timestamps; click a char of a first row, then one of a
/// continuation row while in copy mode; the cursor is drawn on the clicked cell and the
/// history rows don't move.
#[test]
fn mouse_click_puts_the_copy_cursor_there() {
    let mut h = wrapped_lines();
    let before = h.draw();
    let height = h.app.frame_areas().content.height as usize;

    let (x, y) = cell_of(&before, "alpha");
    click(&mut h, (x + 2, y));
    let after = h.draw();
    assert!(h.app.line_mode.copy_state().active);
    assert_eq!(cursor_cell(&mut h), (x + 2, y), "{after:#?}");
    assert_eq!(before[..height], after[..height]);

    let (x, y) = cell_of(&after, "theta");
    click(&mut h, (x + 4, y));
    let again = h.draw();
    assert_eq!(cursor_cell(&mut h), (x + 4, y), "{again:#?}");
    assert_eq!(before[..height], again[..height]);

    // a key step that stays in view doesn't move it either (MAX-143)
    h.app.update(Action::CopyMode(CopyModeAction::MoveDown));
    let moved = h.draw();
    assert!(cursor_cell(&mut h).1 > y, "{moved:#?}");
    assert_eq!(before[..height], moved[..height]);
}

/// The cell of `text` on the row holding `on`, for labels drawn more than once.
fn cell_on_row(rows: &[String], on: &str, text: &str) -> (u16, u16) {
    let y = cell_of(rows, on).1;
    let row = &rows[y as usize];
    let x = row[..row.find(text).unwrap()].chars().count();
    (x as u16, y)
}

/// MAX-167: the trigger browser lists the triggers with their state (`◎` armed, `○` not) and
/// the selected one's rule on the side; a click selects a row, a click on the selected one or
/// the Toggle button toggles it, Toggle all toggles them all, and it stays open. The status
/// bar's count opens it. The list and the rule under their titles, the rule's the selected
/// name, the file's path from `~` (MAX-183).
/// How: the default triggers, the popup opened by its action, then by the status bar.
#[test]
fn trigger_browser_lists_and_toggles() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 30);
    h.app.set_triggers(
        crate::configs::triggers::tests::two_examples()
            .compile()
            .unwrap(),
    );
    h.app.update(KeyBindingAction::Triggers.to_action(&h.app));
    let rows = h.draw();
    let shows = |rows: &[String], texts: &[&str]| {
        for text in texts {
            assert!(has(rows, text), "{text}: {rows:#?}");
        }
    };
    shows(
        &rows,
        &[
            "Rules     login",
            "○ login",
            "○ u-boot",
            "State  disarmed",
            r#"Match  "login: ""#,
            "Run    send root\\r",
            "Fires  each time, it stays armed",
        ],
    );

    click(&mut h, cell_of(&rows, "u-boot"));
    let rows = h.draw();
    shows(
        &rows,
        &[
            "Rules     u-boot",
            "Run    send ' '",
            "Fires  once, then disarms",
        ],
    );
    assert!(h.app.armed_triggers().is_empty());
    // the row, not the rule's title
    click(&mut h, cell_of(&rows, "○ u-boot"));
    assert_eq!(h.app.armed_triggers(), ["u-boot"]);
    let rows = h.draw();
    shows(&rows, &["○ login", "◎ u-boot", "State  armed"]);
    click(&mut h, cell_of(&rows, "Toggle all"));
    assert!(h.app.armed_triggers().is_empty());
    click(&mut h, cell_of(&rows, "Toggle all"));
    assert_eq!(h.app.armed_triggers(), ["login", "u-boot"]);
    let (x, y) = cell_of(&rows, " Toggle ");
    click(&mut h, (x + 1, y));
    assert_eq!(h.app.armed_triggers(), ["login"]);
    assert!(matches!(h.app.overlay(), Some(Overlay::Triggers(_))));

    h.app.update(Action::Overlay(DialogAction::Close));
    let rows = h.draw();
    click(&mut h, cell_of(&rows, "◎ 1"));
    assert!(matches!(h.app.overlay(), Some(Overlay::Triggers(_))));
}

/// MAX-181: the directory lists the serial ports under their title, `●` and "in use" on
/// the device in use, which starts selected; Enter on another switches to it, as `open`
/// does, the popup staying with "opening…" on it until it's open. With no port it says
/// how to list them again.
/// How: the default device and `/dev/ttyACM0` listed, Down and Enter; then an empty list.
#[test]
fn directory_lists_and_opens_the_ports() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let current = h.app.link_config().address.clone();
    let ports = vec![current.to_string(), "/dev/ttyACM0".to_string()];
    let directory = crate::overlays::Directory::new(ports, &current);
    let open = Overlay::Directory(Box::new(directory));
    h.app.update(Action::App(AppAction::OpenOverlay(open)));
    // not open: like the other ports
    let rows = h.draw();
    assert!(has(&rows, &format!("  {current}")), "{rows:#?}");
    assert!(!has(&rows, "in use"), "{rows:#?}");
    // open (a file stands for the device): in use
    let path = std::env::temp_dir().join(format!("maxicom_dir_{}.raw", std::process::id()));
    std::fs::write(&path, b"").unwrap();
    let replay = crate::link::replay::Replay::open(&path, std::time::Duration::ZERO).unwrap();
    h.app.link_mut().set_replay(replay);
    let rows = h.draw();
    let _ = std::fs::remove_file(&path);
    assert!(has(&rows, "Serial ports"), "{rows:#?}");
    assert!(has(&rows, &format!("● {current}  in use")), "{rows:#?}");
    assert!(has(&rows, "  /dev/ttyACM0"), "{rows:#?}");

    h.app.update(Action::Overlay(DialogAction::Down));
    let effect = h.app.update(Action::Overlay(DialogAction::Confirm));
    assert!(matches!(
        effect,
        UpdateEffect::Open(address) if address.to_string() == "/dev/ttyACM0"
    ));
    assert!(has(&h.draw(), "/dev/ttyACM0  opening…"));

    let empty = crate::overlays::Directory::new(Vec::new(), &current);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Directory(
            Box::new(empty),
        ))));
    let rows = h.draw();
    assert!(
        has(&rows, "No serial port found: plug one in, then r"),
        "{rows:#?}"
    );
    // MAX-274: no test note over an empty tab
    let note = crate::ui::popups::directory::TEST_NOTE;
    assert!(!has(&rows, note.trim()), "{rows:#?}");
}

/// MAX-185 step 0: the directory's title and buttons; a click on a row selects it, a click
/// on the selected one or on Open opens it, Close closes the directory.
/// How: three ports, the bottom border read, clicks on the third row (twice), on the
/// first row then Open, then on Close.
#[test]
fn directory_buttons_and_clicks() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let current = h.app.link_config().address.clone();
    let ports = vec![
        current.to_string(),
        "/dev/ttyACM0".to_string(),
        "/dev/ttyACM1".to_string(),
    ];
    let directory = crate::overlays::Directory::new(ports, &current);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Directory(
            Box::new(directory),
        ))));
    let rows = h.draw();
    assert!(has(&rows, "Directory"), "{rows:#?}");
    assert!(
        has(
            &rows,
            "Enter Open · s Save · t Test · r Refresh · Esc Close"
        ),
        "{rows:#?}"
    );
    let opens = |effect: UpdateEffect| match effect {
        UpdateEffect::Open(address) => Some(address.to_string()),
        _ => None,
    };
    let selected = |h: &Harness| match h.app.overlay() {
        Some(Overlay::Directory(directory)) => directory.selected,
        _ => panic!("no directory"),
    };

    let at = cell_of(&rows, "/dev/ttyACM1");
    click(&mut h, at);
    assert_eq!(selected(&h), 2);
    h.draw();
    // a popup click acts on the press
    let effect = mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), at);
    mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), at);
    assert_eq!(opens(effect).as_deref(), Some("/dev/ttyACM1"));

    let rows = h.draw();
    click(&mut h, cell_of(&rows, &current.to_string()));
    assert_eq!(selected(&h), 0);
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "Enter Open");
    let effect = mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), (x + 6, y));
    mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (x + 6, y));
    assert_eq!(opens(effect), Some(current.to_string()));

    let rows = h.draw();
    let (x, y) = cell_of(&rows, "Esc Close");
    click(&mut h, (x + 4, y));
    assert!(h.app.overlay().is_none());
}

/// MAX-185: the saved links of this machine in columns, name, address and line (`raw TCP`
/// for TCP), centered (MAX-188), the ones for another machine left out; the Saved tab's buttons; a click on
/// the ports' tab shows them with theirs. The tabs touch the top border, and both tabs
/// have the same size. A `links.toml` that didn't load shows why; no
/// link says so.
/// How: three links, one for another machine; the tabs clicked; then an error, then none.
#[test]
fn directory_saved_tab() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let links = "[[link]]\nname = 'esp32'\naddress = '/dev/ttyUSB9'\nbaud = 9600\n\
                     [[link]]\nname = 'lab'\nhosts = ['not-this-machine-0']\naddress = 'COM3'\n\
                     [[link]]\nname = 'router'\naddress = 'tcp://10.0.0.1:4000'\n";
    h.app.set_links(Ok(toml::from_str(links).unwrap()));
    let open = |h: &mut Harness| {
        let directory = h.app.directory(vec!["/dev/ttyACM0".to_string()]);
        h.app
            .update(Action::App(AppAction::OpenOverlay(Overlay::Directory(
                Box::new(directory),
            ))));
        h.draw()
    };
    let rows = open(&mut h);
    assert!(has(&rows, "Saved links │ Serial ports"), "{rows:#?}");
    assert!(
        has(&rows, "  esp32   /dev/ttyUSB9         9600 8N1"),
        "{rows:#?}"
    );
    assert!(
        has(&rows, "  router  tcp://10.0.0.1:4000  raw TCP"),
        "{rows:#?}"
    );
    assert!(!has(&rows, "COM3"), "{rows:#?}");
    // MAX-188: narrower than the popup, the table is centered in it
    let row = rows.iter().find(|row| row.contains("esp32")).unwrap();
    let inside = row.trim().trim_matches('│');
    let left = inside.len() - inside.trim_start().len();
    // the State column, empty before a test, as blank
    let state = "unknown host".len() + 2;
    let right = inside.len() - inside.trim_end().len() - state;
    assert!(
        left > 2 && left.abs_diff(right) <= 1,
        "{left} {right}: {rows:#?}"
    );
    // MAX-186: the test from this tab too
    let note = crate::ui::popups::directory::TEST_NOTE;
    assert!(has(&rows, note), "{rows:#?}");
    assert!(
        has(
            &rows,
            "Enter Open · n New · e Edit · s Save · x Delete · t Test · Esc Close"
        ),
        "{rows:#?}"
    );

    click(&mut h, cell_of(&rows, "Serial ports"));
    let rows = h.draw();
    assert!(has(&rows, "  /dev/ttyACM0"), "{rows:#?}");
    assert!(
        has(
            &rows,
            "Enter Open · s Save · t Test · r Refresh · Esc Close"
        ),
        "{rows:#?}"
    );
    click(&mut h, cell_of(&rows, "Saved links"));
    assert!(has(&h.draw(), "esp32"));

    // the tabs on the row under the top border; both tabs the same size
    let frame = |h: &mut Harness| {
        let rows = h.draw();
        let top = rows.iter().position(|r| r.contains("┌ Directory")).unwrap();
        let bottom = rows.iter().position(|r| r.contains("└ Enter")).unwrap();
        let width = rows[top].trim().chars().count();
        assert!(
            rows[top + 1].contains("Saved links │ Serial ports"),
            "{rows:#?}"
        );
        (top, bottom, width)
    };
    let saved = frame(&mut h);
    h.app.update(Action::Overlay(DialogAction::CycleNext));
    assert_eq!(frame(&mut h), saved);

    h.app
        .set_links(Err("invalid syntax in 'links.toml':\nline 2".into()));
    let rows = open(&mut h);
    assert!(has(&rows, "invalid syntax in 'links.toml':"), "{rows:#?}");
    assert!(has(&rows, "line 2"), "{rows:#?}");

    h.app.set_links(Ok(crate::configs::LinksConfig::default()));
    open(&mut h);
    h.app.update(Action::Overlay(DialogAction::CyclePrev));
    assert!(has(&h.draw(), "No saved link for this machine: n adds one"));
}

/// MAX-185: the form shows a row per field, the picked one marked with the cursor in it,
/// the line values between arrows; no hosts says every machine; a TCP address mutes the
/// line and says why; a click picks a field.
/// How: a new serial link, then a TCP address, then a click on the address row.
#[test]
fn link_form_popup() {
    use crate::overlays::LinkForm;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 30);
    let link = crate::configs::links::SavedLink::default();
    let mut form = LinkForm::new(link, &crate::configs::LinkDefaults::default());
    form.name = "esp32".to_string().into();
    let open = |h: &mut Harness, form: &LinkForm| {
        let overlay = Overlay::LinkForm(Box::new(form.clone()));
        h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
        h.draw()
    };
    let rows = open(&mut h, &form);
    for row in [
        "New link",
        "▶ Name      : esp32",
        "  For       : every machine",
        "  Baud rate : 115200",
        "  Data bits : < 8 >",
        "  Parity    : < None >",
        "  Flow ctrl : < None >",
        "Tab Next · Enter Save · Esc Cancel",
    ] {
        assert!(has(&rows, row), "{row}: {rows:#?}");
    }
    let (x, y) = cell_of(&rows, "▶ Name      : esp32");
    assert_eq!(cursor_cell(&mut h), (x + 19, y));
    assert!(!has(&rows, "bridge"), "{rows:#?}");

    form.address = "tcp://10.0.0.1:4000".to_string().into();
    let rows = open(&mut h, &form);
    assert!(
        has(&rows, "  A TCP link's bridge sets its line"),
        "{rows:#?}"
    );
    click(&mut h, cell_of(&rows, "  Address   :"));
    let Some(Overlay::LinkForm(form)) = h.app.overlay() else {
        panic!("no form");
    };
    assert_eq!(form.field, crate::overlays::LinkFormField::Address);
}

/// The directory's selected row is one bar in one color, its `●` and state included, and the
/// others keep their colors.
/// How: the device in use (a file stands for it) with another port: selected, then not.
#[test]
fn directory_selected_row_is_one_bar() {
    use ratatui::style::Modifier;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let current = h.app.link_config().address.clone();
    let ports = vec![current.to_string(), "/dev/ttyACM0".to_string()];
    let directory = crate::overlays::Directory::new(ports, &current);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Directory(
            Box::new(directory),
        ))));
    let path = std::env::temp_dir().join(format!("maxicom_bar_{}.raw", std::process::id()));
    std::fs::write(&path, b"").unwrap();
    let replay = crate::link::replay::Replay::open(&path, std::time::Duration::ZERO).unwrap();
    h.app.link_mut().set_replay(replay);
    let rows = h.draw();
    let _ = std::fs::remove_file(&path);

    let text = h.theme.palette.text;
    for word in ["●", "in use"] {
        let (x, y) = cell_of(&rows, word);
        let cell = &h.terminal.backend().buffer()[(x, y)];
        assert_eq!(cell.fg, text, "{word}");
        assert!(cell.modifier.contains(Modifier::REVERSED), "{word}");
    }

    h.app.update(Action::Overlay(DialogAction::Down));
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "●");
    let cell = &h.terminal.backend().buffer()[(x, y)];
    assert_eq!(cell.fg, h.theme.palette.text_good);
    assert!(!cell.modifier.contains(Modifier::REVERSED));
    let (x, y) = cell_of(&rows, "/dev/ttyACM0");
    assert!(
        h.terminal.backend().buffer()[(x, y)]
            .modifier
            .contains(Modifier::REVERSED)
    );
}

/// A hovered row of a list is one bar too: hover reverses each cell as it is, so the blank mark
/// column showed as a green block, and the `●` and state as blocks of their colors.
/// How: the device in use (a file stands for it) with another port selected, the pointer on
/// each row, then a button, which keeps its colors.
#[test]
fn directory_hovered_row_is_one_bar() {
    use ratatui::style::Modifier;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let current = h.app.link_config().address.clone();
    let ports = vec![current.to_string(), "/dev/ttyACM0".to_string()];
    let directory = crate::overlays::Directory::new(ports, &current);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Directory(
            Box::new(directory),
        ))));
    let path = std::env::temp_dir().join(format!("maxicom_hover_{}.raw", std::process::id()));
    std::fs::write(&path, b"").unwrap();
    let replay = crate::link::replay::Replay::open(&path, std::time::Duration::ZERO).unwrap();
    h.app.link_mut().set_replay(replay);
    let rows = h.draw();
    let _ = std::fs::remove_file(&path);
    let (mark, in_use) = (cell_of(&rows, "●"), cell_of(&rows, "in use"));
    h.app.update(Action::Overlay(DialogAction::Down));
    let rows = h.draw();
    let port = cell_of(&rows, "/dev/ttyACM0");
    let blank = (mark.0, port.1);
    h.app.update(Action::Overlay(DialogAction::Up));
    h.draw();

    let hover = |h: &mut Harness, at| {
        let event = mouse(MouseEventKind::Moved, at, KeyModifiers::NONE);
        let action = crate::inputs::handle_event(event, &h.app);
        h.app.update(action);
        h.draw();
    };
    let text = h.theme.palette.text;
    let check = |h: &Harness, at: (u16, u16)| {
        let cell = &h.terminal.backend().buffer()[at];
        assert_eq!(cell.fg, text, "{at:?}");
        assert!(cell.modifier.contains(Modifier::REVERSED), "{at:?}");
    };
    // the blank mark of the row without a device in use
    hover(&mut h, port);
    check(&h, blank);
    // the `●` and the state of the row in use, once it isn't the selected one
    h.app.update(Action::Overlay(DialogAction::Down));
    hover(&mut h, mark);
    check(&h, mark);
    check(&h, in_use);

    // a hint isn't a row: its key keeps its color
    let rows = h.draw();
    let key = cell_of(&rows, "Esc");
    hover(&mut h, key);
    let cell = &h.terminal.backend().buffer()[key];
    assert_ne!(cell.fg, text);
}

/// MAX-201: the form's color field shows a sample of the color typed, of the palette's when empty,
/// and says when it isn't a color. The Saved tab writes a link's name in its color, the
/// palette's without one, and its selected row is one bar.
/// How: the form with each color; the directory with two links, the second then selected.
#[test]
fn saved_link_colors_show() {
    use crate::overlays::LinkForm;
    use ratatui::style::Color;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 30);
    let link = crate::configs::links::SavedLink {
        address: "/dev/ttyUSB9".to_string(),
        ..Default::default()
    };
    let mut form = LinkForm::new(link, &crate::configs::LinkDefaults::default());
    let mut sample = |form: &LinkForm| {
        let overlay = Overlay::LinkForm(Box::new(form.clone()));
        h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
        let rows = h.draw();
        let (x, y) = cell_of(&rows, "██");
        (rows, h.terminal.backend().buffer()[(x, y)].fg)
    };
    let palette = h_palette_color("ttyUSB9");
    let (rows, color) = sample(&form);
    assert!(has(&rows, "  Color     : from the palette ██"), "{rows:#?}");
    assert_eq!(color, palette, "{rows:#?}");
    form.color = "#102030".to_string().into();
    let (rows, color) = sample(&form);
    assert!(has(&rows, "  Color     : #102030 ██"), "{rows:#?}");
    assert_eq!(color, Color::Rgb(0x10, 0x20, 0x30), "{rows:#?}");

    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 30);
    form.color = "not-one".to_string().into();
    let overlay = Overlay::LinkForm(Box::new(form.clone()));
    h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
    let rows = h.draw();
    assert!(has(&rows, "  Color     : not-one not a color"), "{rows:#?}");
    h.app.update(Action::Overlay(DialogAction::Close));

    let links = "[[link]]\nname = 'esp32'\naddress = '/dev/ttyUSB9'\ncolor = '#102030'\n\
                 [[link]]\nname = 'router'\naddress = 'tcp://10.0.0.1:4000'\n";
    h.app.set_links(Ok(toml::from_str(links).unwrap()));
    let directory = h.app.directory(Vec::new());
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Directory(
            Box::new(directory),
        ))));
    let rows = h.draw();
    let name_fg = |h: &Harness, rows: &[String], name: &str| {
        let (x, y) = cell_of(rows, name);
        h.terminal.backend().buffer()[(x, y)].fg
    };
    let address = "tcp://10.0.0.1:4000"
        .parse::<crate::link::Address>()
        .unwrap();
    let router = h_palette_color(&address.file_tag());
    assert_eq!(name_fg(&h, &rows, "router"), router, "{rows:#?}");
    // the first row is selected, one bar
    assert_eq!(
        name_fg(&h, &rows, "esp32"),
        h.theme.palette.text,
        "{rows:#?}"
    );
    h.app.update(Action::Overlay(DialogAction::Down));
    let rows = h.draw();
    assert_eq!(
        name_fg(&h, &rows, "esp32"),
        Color::Rgb(0x10, 0x20, 0x30),
        "{rows:#?}"
    );
    assert_eq!(
        name_fg(&h, &rows, "router"),
        h.theme.palette.text,
        "{rows:#?}"
    );
}

/// The default palette's color of a link's tag
fn h_palette_color(tag: &str) -> ratatui::style::Color {
    crate::configs::ThemeConfig::default()
        .palette
        .link_color(tag)
}

/// MAX-213: through the real keys, `n` opens the name's field in the session browser: the popup
/// keys `q` and `j` are typed there, the buttons are its Save and Cancel, the cursor is in it.
/// Enter names the app's own running session through its recording, and the list and the details
/// show the name. A past session named from the same keys shows it too.
/// How: a past session next to the app's running one, each named with the keys.
#[test]
fn session_browser_names_with_the_real_keys() {
    use crossterm::event::KeyCode;
    let dir =
        std::env::temp_dir().join(format!("maxicom_test_{}_browser_names", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let text = crate::capture::CaptureFormat::default();
    crate::capture::tests::write_test_session(&dir, "/dev/old", &text, b"x\r\n", b"");
    std::thread::sleep(std::time::Duration::from_millis(2));
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 30);
    h.app.start_session(Some(dir.clone()));
    open_session_list(&mut h);
    let rows = h.draw();
    assert!(has(&rows, "n Name"), "{rows:#?}");

    key_do(&mut h, KeyCode::Char('n'), KeyModifiers::NONE);
    for c in "qj".chars() {
        key_do(&mut h, KeyCode::Char(c), KeyModifiers::NONE);
    }
    let rows = h.draw();
    assert!(h.app.overlay().is_some(), "q closed it");
    assert!(has(&rows, "Session name: qj"), "{rows:#?}");
    assert!(has(&rows, "Enter Save"), "{rows:#?}");
    assert!(has(&rows, "Esc Cancel"), "{rows:#?}");
    let (x, y) = cell_of(&rows, "Session name: qj");
    assert_eq!(cursor_cell(&mut h), (x + 16, y));

    key_do(&mut h, KeyCode::Enter, KeyModifiers::NONE);
    let rows = h.draw();
    assert!(!has(&rows, "Session name:"), "{rows:#?}");
    assert!(has(&rows, "qj · "), "{rows:#?}");
    assert!(has(&rows, "Name    qj"), "{rows:#?}");
    let sessions = crate::capture::list_sessions(&dir).unwrap();
    assert_eq!(sessions[0].name(), Some("qj"));

    key_do(&mut h, KeyCode::Down, KeyModifiers::NONE);
    key_do(&mut h, KeyCode::Char('n'), KeyModifiers::NONE);
    key_do(&mut h, KeyCode::Char('z'), KeyModifiers::NONE);
    key_do(&mut h, KeyCode::Enter, KeyModifiers::NONE);
    let sessions = crate::capture::list_sessions(&dir).unwrap();
    assert_eq!(sessions[1].name(), Some("z"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-185: the link's popups name a saved link by its name, its address after it.
/// How: the app's `/dev/ttyUSB0` saved as `esp32`, the detached then the lost popup.
#[test]
fn link_popups_name_a_saved_link() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let text = "[[link]]\nname = 'esp32'\naddress = '/dev/ttyUSB0'\n";
    h.app.set_links(Ok(toml::from_str(text).unwrap()));
    for overlay in [Overlay::DeviceDetached, Overlay::DeviceDisconnected] {
        h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
        let rows = h.draw();
        assert!(has(&rows, "Port esp32 (/dev/ttyUSB0)"), "{rows:#?}");
        assert!(has(&rows, " LINE | esp32 |"), "{rows:#?}");
    }
}

/// MAX-307: the no device popup offers the past sessions, on `j` or a click on its hint,
/// between the directory and quit.
/// How: the popup drawn, its Sessions hint clicked; then `j` in it.
#[test]
fn no_device_popup_opens_the_sessions() {
    use crossterm::event::KeyCode::Char;
    let dir = std::env::temp_dir().join(format!(
        "maxicom_test_{}_no_device_sessions",
        std::process::id()
    ));
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app.set_sessions_dir(Some(dir));
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::NoDevice)));
    let rows = h.draw();
    for row in [
        "Pick one in the directory,",
        "or browse past sessions.",
        "Enter Directory · j Sessions · Esc Quit",
    ] {
        assert!(has(&rows, row), "{row}: {rows:#?}");
    }
    click(&mut h, cell_of(&rows, "Sessions"));
    assert!(matches!(h.app.overlay(), Some(Overlay::Sessions(_))));

    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::NoDevice)));
    key_do(&mut h, Char('j'), KeyModifiers::NONE);
    assert!(matches!(h.app.overlay(), Some(Overlay::Sessions(_))));
}

/// MAX-307: before a pick the status bar names no device, with one separator after it, and
/// neither the placeholder's line settings nor a saved placeholder's "raw TCP"; a picked
/// link keeps its name and line settings with their spaces.
/// How: the app on `/dev/ttyUSB0`, its bar read, then started in the directory; then on a
/// saved TCP link started in the directory.
#[test]
fn status_bar_says_no_device_before_a_pick() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let rows = h.draw();
    let bar = rows.last().unwrap();
    assert!(
        bar.starts_with(" LINE | /dev/ttyUSB0 | 115200 8N1 "),
        "{bar}"
    );
    h.app.start_in_directory(Vec::new(), None);
    let rows = h.draw();
    let bar = rows.last().unwrap();
    // one separator: the line settings' own is hidden with them
    assert!(bar.starts_with(" LINE | no device "), "{bar}");
    assert_eq!(bar.matches('|').count(), 3, "{bar}");
    for gone in ["ttyUSB0", "115200", "8N1"] {
        assert!(!bar.contains(gone), "{gone}: {bar}");
    }
    assert_eq!(h.app.line_settings(), None);

    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app = App::new(
        h.app.settings().clone(),
        KeyResolver::try_new(&KeyBindingsConfig::default()).unwrap(),
        LinkConfig {
            address: "tcp://127.0.0.1:9".parse().unwrap(),
            ..LinkConfig::default()
        },
    );
    let links = "[[link]]\nname = 'board'\naddress = 'tcp://127.0.0.1:9'\n";
    h.app.set_links(Ok(toml::from_str(links).unwrap()));
    h.app.start_in_directory(Vec::new(), None);
    let rows = h.draw();
    let bar = rows.last().unwrap();
    assert!(bar.starts_with(" LINE | no device "), "{bar}");
    for gone in ["board", "raw", "TCP"] {
        assert!(!bar.contains(gone), "{gone}: {bar}");
    }
}

/// MAX-307: the directory offers the past sessions at the end of its tabs' row, on `J` or a
/// click; `j` still moves down the rows.
/// How: two ports, `j`, the row read; a click on Sessions; the directory again and `J`.
#[test]
fn directory_opens_the_sessions() {
    use crossterm::event::KeyCode::Char;
    let dir = std::env::temp_dir().join(format!(
        "maxicom_test_{}_directory_sessions",
        std::process::id()
    ));
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app.set_sessions_dir(Some(dir));
    let current = h.app.link_config().address.clone();
    let open = |h: &mut Harness| {
        let ports = vec![current.to_string(), "/dev/ttyACM0".to_string()];
        let directory = crate::overlays::Directory::new(ports, &current);
        let overlay = Overlay::Directory(Box::new(directory));
        h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
    };
    open(&mut h);
    key_do(&mut h, Char('j'), KeyModifiers::NONE);
    let Some(Overlay::Directory(directory)) = h.app.overlay() else {
        panic!("no directory");
    };
    assert_eq!(directory.selected, 1);
    let rows = h.draw();
    let tabs = rows
        .iter()
        .find(|row| row.contains("Serial ports"))
        .unwrap();
    assert!(tabs.contains("J Sessions"), "{rows:#?}");
    click(&mut h, cell_of(&rows, "Sessions"));
    assert!(matches!(h.app.overlay(), Some(Overlay::Sessions(_))));

    open(&mut h);
    key_do(&mut h, Char('J'), KeyModifiers::SHIFT);
    assert!(matches!(h.app.overlay(), Some(Overlay::Sessions(_))));
}

/// MAX-185: the delete question names the link and its address, with its keys.
#[test]
fn delete_link_popup() {
    let link = crate::configs::links::SavedLink {
        name: "esp32".into(),
        address: "/dev/ttyUSB0".into(),
        ..Default::default()
    };
    let rows = popup_rows(Overlay::DeleteLink(link), &[]);
    for row in [
        "Delete link",
        "Delete the link 'esp32'?",
        "/dev/ttyUSB0",
        "Enter Delete · Esc Cancel",
    ] {
        assert!(has(&rows, row), "{row}: {rows:#?}");
    }
}

/// MAX-287 (step 5): the API popup names the client and shows its command as typed, what it
/// reaches and the time left, with its keys; it opens by itself for a client's command
/// under `ask`.
/// How: a client's `send` with an escape byte under `device = "ask"`.
#[test]
fn client_ask_popup() {
    use crate::commands::Origin;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app.settings_mut().api.device = crate::configs::Level::Ask;
    let client = Origin::Client {
        conn: 3,
        name: Some("script".to_string()),
    };
    let chain = crate::commands::parse("send \"reboot\\r\"").unwrap();
    let _ = h.app.queue_chain(client, chain);
    assert!(
        h.app
            .next_command_action(std::time::Instant::now())
            .is_none()
    );
    let rows = h.draw();
    for row in [
        " API ",
        "The API client 'script' wants to run",
        "send \"reboot\\r\"",
        "It reaches the device: refused in",
        "Enter Send · a Always · Esc Refuse",
    ] {
        assert!(has(&rows, row), "{row}: {rows:#?}");
    }
}

/// MAX-181: the directory warns what its test does, and shows each tested port's result
/// after its name; more ports than rows, a scrollbar in its right padding.
/// How: six ports with a test result each but the device in use; then 40 ports.
#[test]
fn directory_test_marks_and_scrollbar() {
    use crate::link::probe::ProbeState;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let current = h.app.link_config().address.clone();
    let ports = [
        "/dev/ttyACM0",
        "/dev/ttyACM1",
        "/dev/ttyACM2",
        "/dev/ttyACM3",
        "/dev/ttyACM4",
        "/dev/ttyACM5",
    ];
    let mut all = vec![current.to_string()];
    all.extend(ports.iter().map(|port| port.to_string()));
    let mut directory = crate::overlays::Directory::new(all, &current);
    let states = [
        None,
        Some(ProbeState::Free),
        Some(ProbeState::Busy(Some("minicom (1234)".into()))),
        Some(ProbeState::NoAccess(Some("dialout".into()))),
        Some(ProbeState::Busy(None)),
        Some(ProbeState::NoAnswer),
    ];
    for (port, state) in ports.iter().zip(states) {
        directory.tests.insert(port.to_string(), state);
    }
    let open = Overlay::Directory(Box::new(directory));
    h.app.update(Action::App(AppAction::OpenOverlay(open)));
    let rows = h.draw();
    let note = crate::ui::popups::directory::TEST_NOTE;
    assert!(has(&rows, note), "{rows:#?}");
    for (port, mark) in ports.iter().zip([
        "testing…",
        "free",
        "busy: minicom (1234)",
        "no access: join dialout",
        "busy",
        "no answer",
    ]) {
        assert!(has(&rows, &format!("{port}  {mark}")), "{port}: {rows:#?}");
    }
    assert!(has(&rows, "t Test"), "{rows:#?}");
    assert!(!rows.iter().any(|row| row.contains('▲')), "{rows:#?}");

    let many = (0..40).map(|i| format!("/dev/ttyS{i}")).collect();
    let directory = crate::overlays::Directory::new(many, &current);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Directory(
            Box::new(directory),
        ))));
    let rows = h.draw();
    assert!(rows.iter().any(|row| row.contains('▲')), "{rows:#?}");
    assert!(rows.iter().any(|row| row.contains('▼')), "{rows:#?}");
}

/// MAX-188: each tab is a table under its headers, the state in its own column lined up;
/// a column empty on every row isn't shown (no device or ID), the state's always is, as
/// wide as its longest fixed state, so a test ending doesn't narrow the popup. A device
/// longer than 30 columns is cut, `…` in its middle (MAX-279), and in full under the table
/// while its row is selected; a narrow screen cuts it more.
/// How: two ports, one with its USB details, one tested; the second selected; then no
/// details nor test; then the first at 50 columns.
#[test]
fn directory_columns() {
    use crate::link::{probe::ProbeState, serial::PortDetails};
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let current = h.app.link_config().address.clone();
    let ports = vec!["/dev/ttyACM0".to_string(), "/dev/ttyUSB1".to_string()];
    let mut directory = crate::overlays::Directory::new(ports.clone(), &current);
    let details = PortDetails {
        device: Some("Silicon Labs CP2102 USB to UART Bridge Controller".into()),
        id: Some("10c4:ea60".into()),
    };
    directory.details.insert("/dev/ttyUSB1".into(), details);
    (directory.tests).insert("/dev/ttyACM0".into(), Some(ProbeState::Free));
    let open = |h: &mut Harness, directory: crate::overlays::Directory| {
        let overlay = Overlay::Directory(Box::new(directory));
        h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
        h.draw()
    };
    let rows = open(&mut h, directory.clone());
    for row in [
        "  Port          Device                          ID         State",
        "  /dev/ttyACM0                                             free",
        "  /dev/ttyUSB1  Silicon Labs C…idge Controller  10c4:ea60",
    ] {
        assert!(has(&rows, row), "{row}: {rows:#?}");
    }
    let full = "Device  Silicon Labs CP2102 USB to UART Bridge Controller";
    assert!(!has(&rows, full), "{rows:#?}");
    h.app.update(Action::Overlay(DialogAction::Down));
    let rows = h.draw();
    assert!(has(&rows, full), "{rows:#?}");

    let plain = crate::overlays::Directory::new(ports, &current);
    let rows = open(&mut h, plain);
    assert!(has(&rows, "  Port          State"), "{rows:#?}");
    for gone in ["Device", "ID"] {
        assert!(!has(&rows, gone), "{gone}: {rows:#?}");
    }

    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 50, 24);
    let rows = open(&mut h, directory);
    assert!(has(&rows, "/dev/ttyUSB1  Si…ler  10c4:ea60"), "{rows:#?}");
}

/// MAX-312: a port's aliases show on its row, no row of their own: the first by its file
/// name and how many more, after the port they lead to. Saving a port offers its first
/// alias, a name kept across replugs; a port with none offers itself.
/// How: two ports, one with a udev rule's name and a `by-id` link, one with none; `s` on
/// each.
#[test]
fn directory_port_aliases() {
    use crate::overlays::OverlayResponse;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 24);
    let current = h.app.link_config().address.clone();
    let ports = vec!["/dev/ttyACM0".to_string(), "/dev/ttyUSB1".to_string()];
    let mut directory = crate::overlays::Directory::new(ports, &current);
    let aliases = vec![
        "/dev/myboard".to_string(),
        "/dev/serial/by-id/usb-FTDI_FT232R_A50285BI-if00-port0".to_string(),
    ];
    directory.aliases.insert("/dev/ttyUSB1".into(), aliases);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Directory(
            Box::new(directory.clone()),
        ))));
    let rows = h.draw();
    for row in [
        "  Port          Alias       State",
        "  /dev/ttyACM0",
        "  /dev/ttyUSB1  myboard +1",
    ] {
        assert!(has(&rows, row), "{row}: {rows:#?}");
    }
    // no row of its own: the alias is only in its port's row
    assert_eq!(rows.iter().filter(|row| row.contains("myboard")).count(), 1);
    assert!(!has(&rows, "/dev/myboard"), "{rows:#?}");

    let saved = |directory: &mut crate::overlays::Directory| {
        let s = crossterm::event::KeyEvent::from(crossterm::event::KeyCode::Char('s'));
        match directory.handle_action(DialogAction::HandleKey(s)) {
            OverlayResponse::NameLink(Some(address)) => address.to_string(),
            _ => panic!("nothing to save"),
        }
    };
    assert_eq!(saved(&mut directory), "/dev/ttyACM0");
    directory.handle_action(DialogAction::Down);
    assert_eq!(saved(&mut directory), "/dev/myboard");
}

/// MAX-312: the virtual ports have a third tab, after the serial ports, Tab and Shift-Tab
/// going round: each by its link, the pty and the program holding it; one with no link by its
/// pty. Enter opens one and `s` saves it by its link; with none, the tab says what shows
/// there.
/// How: socat's pty with a link and QEMU's without, the tabs cycled; Enter and `s` on the
/// first; then no virtual port.
#[test]
fn directory_virtual_ports_tab() {
    use crate::{link::local::VirtualPty, overlays::OverlayResponse};
    use crossterm::event::{KeyCode, KeyEvent};
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 24);
    let current = h.app.link_config().address.clone();
    let mut directory = crate::overlays::Directory::new(Vec::new(), &current);
    directory.virtuals = vec![
        VirtualPty {
            path: "/dev/pts/8".into(),
            link: Some("/tmp/maxicom-shell-test".into()),
            holder: "socat (184849)".into(),
        },
        VirtualPty {
            path: "/dev/pts/12".into(),
            link: None,
            holder: "qemu-system-arm (3000)".into(),
        },
    ];
    let open = |h: &mut Harness, directory: &crate::overlays::Directory| {
        let overlay = Overlay::Directory(Box::new(directory.clone()));
        h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
    };
    open(&mut h, &directory);
    let rows = h.draw();
    assert!(
        has(&rows, "Saved links │ Serial ports │ Virtual ports"),
        "{rows:#?}"
    );
    // round from the serial ports: on, back, and round the other way
    h.app.update(Action::Overlay(DialogAction::CycleNext));
    let rows = h.draw();
    for row in [
        "  Name                     Port        Program",
        "  /tmp/maxicom-shell-test  /dev/pts/8  socat (184849)",
        "  /dev/pts/12                          qemu-system-arm (3000)",
    ] {
        assert!(has(&rows, row), "{row}: {rows:#?}");
    }
    assert!(has(&rows, "r Refresh"), "{rows:#?}");
    let tab = |h: &Harness| match h.app.overlay() {
        Some(Overlay::Directory(directory)) => directory.tab,
        _ => panic!("no directory"),
    };
    use crate::overlays::DirectoryTab;
    for (forward, then) in [
        (true, DirectoryTab::Bridges),
        (true, DirectoryTab::Saved),
        (false, DirectoryTab::Bridges),
        (false, DirectoryTab::Virtual),
    ] {
        let cycle = if forward {
            DialogAction::CycleNext
        } else {
            DialogAction::CyclePrev
        };
        h.app.update(Action::Overlay(cycle));
        assert_eq!(tab(&h), then);
    }

    directory.tab = DirectoryTab::Virtual;
    let s = DialogAction::HandleKey(KeyEvent::from(KeyCode::Char('s')));
    assert!(matches!(
        directory.handle_action(s),
        OverlayResponse::NameLink(Some(address)) if address.to_string() == "/tmp/maxicom-shell-test"
    ));
    assert!(matches!(
        directory.handle_action(DialogAction::Confirm),
        OverlayResponse::Open(address) if address.to_string() == "/tmp/maxicom-shell-test"
    ));

    directory.virtuals.clear();
    open(&mut h, &directory);
    let rows = h.draw();
    let empty = "No virtual port: a socat or QEMU pty shows here, then r";
    assert!(has(&rows, empty), "{rows:#?}");
}

/// MAX-312: the TCP bridges listening here have the fourth tab: each by its address, what it
/// serves and its program, `listening`; Enter opens it and `s` saves it by its address. The
/// test never connects to one, nor to a saved link to it: a bridge serving one client would
/// end with the test's connection.
/// How: socat's bridge to `/dev/ttyUSB1` and a saved link to it, another saved link; the
/// tab drawn, Enter and `s`, then `t`.
#[test]
fn directory_tcp_bridges_tab() {
    use crate::{
        link::local::TcpBridge,
        overlays::{DirectoryTab, OverlayResponse},
    };
    use crossterm::event::{KeyCode, KeyEvent};
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 24);
    let links = "[[link]]\nname = 'bridge'\naddress = 'tcp://localhost:4444'\n\n\
                 [[link]]\nname = 'other'\naddress = 'tcp://localhost:9'\n";
    h.app.set_links(Ok(toml::from_str(links).unwrap()));
    let mut directory = h.app.directory(Vec::new());
    directory.bridges = vec![TcpBridge {
        address: "tcp://localhost:4444".into(),
        serves: Some("/dev/ttyUSB1".into()),
        holder: "socat (4242)".into(),
    }];
    directory.tab = DirectoryTab::Bridges;
    let overlay = Overlay::Directory(Box::new(directory.clone()));
    h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
    let rows = h.draw();
    let tabs = "Saved links │ Serial ports │ Virtual ports │ TCP bridges";
    assert!(has(&rows, tabs), "{rows:#?}");
    for row in [
        "  Address               Serves        Program       State",
        "  tcp://localhost:4444  /dev/ttyUSB1  socat (4242)  listening",
    ] {
        assert!(has(&rows, row), "{row}: {rows:#?}");
    }

    let s = DialogAction::HandleKey(KeyEvent::from(KeyCode::Char('s')));
    let bridge = "tcp://localhost:4444";
    assert!(matches!(
        directory.handle_action(s),
        OverlayResponse::NameLink(Some(address)) if address.to_string() == bridge
    ));
    assert!(matches!(
        directory.handle_action(DialogAction::Confirm),
        OverlayResponse::Open(address) if address.to_string() == bridge
    ));

    h.app.test_links();
    let Some(Overlay::Directory(tested)) = h.app.overlay() else {
        panic!("no directory");
    };
    assert!(!tested.tests.contains_key(bridge), "{:?}", tested.tests);
    assert!(
        tested.tests.contains_key("tcp://localhost:9"),
        "{:?}",
        tested.tests
    );
}

/// MAX-279: a long name, address and state are each cut in their middle, both ends shown
/// (a `by-id` path keeps its port suffix), so the popup keeps its width: the name and the
/// address at 30 columns, the state at 24. Under the table, each cut cell of the selected row
/// in full after its header, lined up; none for a row with nothing cut, the popup keeping
/// its size.
/// How: a saved link with a long name and a `by-id` address, its test a lock with no PID,
/// and a short one, the harness's port, selected first; then the first one.
#[test]
fn directory_long_cells_cut_in_the_middle() {
    use crate::link::probe::ProbeState;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 24);
    let address = "/dev/serial/by-id/usb-FTDI_FT232R_A50285BI-if00-port0";
    let links = format!(
        "[[link]]\nname = 'board-with-a-very-long-name-for-testing'\naddress = '{address}'\n\
         [[link]]\nname = 'lab'\naddress = '/dev/ttyUSB0'\n"
    );
    h.app.set_links(Ok(toml::from_str(&links).unwrap()));
    let mut directory = h.app.directory(vec![]);
    let held = "a lock with no PID, /run/lock/LCK..ttyUSB0 (remove it if stale)";
    let state = Some(ProbeState::Busy(Some(held.to_string())));
    directory.tests.insert(address.to_string(), state);
    let overlay = Overlay::Directory(Box::new(directory));
    h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
    let rows = h.draw();
    let row = "board-with-a-v…ame-for-testing  /dev/serial/by…85BI-if00-port0  \
               115200 8N1  busy: a loc…it if stale)";
    assert!(has(&rows, row), "{rows:#?}");
    let full = [
        "  Name     board-with-a-very-long-name-for-testing",
        &format!("  Address  {address}"),
        &format!("  State    busy: {held}"),
    ];
    for line in full {
        assert!(!has(&rows, line), "{line}: {rows:#?}");
    }
    let bottom = |rows: &[String]| rows.iter().rposition(|row| row.contains('┘'));
    let before = bottom(&rows);

    h.app.update(Action::Overlay(DialogAction::Up));
    let rows = h.draw();
    for line in full {
        assert!(has(&rows, line), "{line}: {rows:#?}");
    }
    assert_eq!(bottom(&rows), before, "the popup's size changed: {rows:#?}");
}

/// MAX-163: in the trigger browser, j/k and Up/Down move; l/Right arm the selected one and
/// h/Left disarm it, a second press changing nothing and saying nothing; Tab, Space and
/// Shift-Tab toggle it.
/// How: the default triggers, each key typed through the keymap, the armed ones and the
/// toasts read after each.
#[test]
fn trigger_browser_keys() {
    use crossterm::event::KeyCode::{BackTab, Char, Down, Left, Right, Tab, Up};
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 30);
    h.app.set_triggers(
        crate::configs::triggers::tests::two_examples()
            .compile()
            .unwrap(),
    );
    h.app.update(KeyBindingAction::Triggers.to_action(&h.app));
    let none = KeyModifiers::NONE;
    let toasts = |h: &Harness| h.app.notifications.active_toasts().len();
    let mut press = |code, mods| {
        key_do(&mut h, code, mods);
        assert!(matches!(h.app.overlay(), Some(Overlay::Triggers(_))));
        let armed: Vec<String> = h
            .app
            .armed_triggers()
            .iter()
            .map(|s| s.to_string())
            .collect();
        (armed, toasts(&h))
    };
    let (_, before) = press(Char('j'), none);
    assert_eq!(
        press(Char('l'), none),
        (vec!["u-boot".to_string()], before + 1)
    );
    assert_eq!(press(Right, none), (vec!["u-boot".to_string()], before + 1));
    assert_eq!(press(Char('h'), none).0, Vec::<String>::new());
    let (_, count) = press(Left, none);
    assert_eq!(count, before + 2);
    press(Char('k'), none);
    assert_eq!(press(Right, none).0, ["login"]);
    press(Down, none);
    assert_eq!(press(Tab, none).0, ["login", "u-boot"]);
    assert_eq!(press(Char(' '), none).0, ["login"]);
    assert_eq!(press(BackTab, KeyModifiers::SHIFT).0, ["login", "u-boot"]);
    press(Up, none);
    assert_eq!(press(Char('h'), none).0, ["u-boot"]);
}

/// MAX-220: a trigger's count at the end of its row once it fired, none before; the selected
/// one's mark and count in its config, `none` and `never` before.
/// How: a marking rearmed trigger and a plain one, the popup drawn, the first fed three times.
#[test]
fn trigger_browser_shows_marks_and_counts() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 30);
    let config: crate::configs::TriggersConfig = toml::from_str(
        "[crash]\nmatch = 'panic'\nrun = 'notify error crashed'\nmark = 'c'\narmed = true\n\
         rearm = true\n[plain]\nmatch = 'x'\nrun = 'send y'\n",
    )
    .unwrap();
    h.app.set_triggers(config.compile().unwrap());
    h.app.update(KeyBindingAction::Triggers.to_action(&h.app));
    let rows = h.draw();
    assert!(has(&rows, "Mark   'c on the line matched"), "{rows:#?}");
    assert!(has(&rows, "Fired  never"), "{rows:#?}");
    let row = |rows: &[String], name: &str| {
        let row = rows.iter().find(|row| row.contains(&format!("◎ {name}")));
        row.or_else(|| rows.iter().find(|row| row.contains(&format!("○ {name}"))))
            .unwrap()
            .clone()
    };
    assert!(
        row(&rows, "crash").contains("◎ crash  State"),
        "no count yet"
    );

    for _ in 0..3 {
        h.app.feed_rx(b"panic\r\n");
    }
    let rows = h.draw();
    // the list two columns wider for the count, the other row padded to it
    assert!(
        row(&rows, "crash").contains("◎ crash 3  State"),
        "{rows:#?}"
    );
    assert!(
        row(&rows, "plain").contains("○ plain    Match"),
        "{rows:#?}"
    );
    assert!(has(&rows, "Fired  3 times"), "{rows:#?}");
    h.app.update(Action::Overlay(DialogAction::Down));
    let rows = h.draw();
    assert!(has(&rows, "Mark   none"), "{rows:#?}");
}

/// MAX-167: the trigger browser is as big as its text and buttons, every trigger's config
/// in it: it doesn't change with the selection, and a longer rule widens it; the screen's
/// size at most. MAX-183: a name longer than 20 columns is cut in the list.
/// How: the default triggers, the popup's top border measured, a second row selected,
/// then a long `run` and a narrow screen.
#[test]
fn trigger_browser_fits_its_text() {
    let popup_width = |h: &mut Harness| {
        let rows = h.draw();
        let top = rows.iter().find(|row| row.contains("┌ Triggers")).unwrap();
        top.trim().chars().count()
    };
    let open = |h: &mut Harness, toml: &str| {
        let config: crate::configs::TriggersConfig = toml::from_str(toml).unwrap();
        h.app.set_triggers(config.compile().unwrap());
        h.app.update(KeyBindingAction::Triggers.to_action(&h.app));
    };
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 200, 40);
    h.app.settings_mut().triggers_path = Some("/t.toml".into());
    open(
        &mut h,
        &toml::to_string(&crate::configs::TriggersConfig::default()).unwrap(),
    );
    // the buttons are wider than the list (`○ u-boot`), the gap and `Match  "Hit any key
    // to stop autoboot"` (8 + 2 + 37): them, a space and a corner on each side
    let buttons = "Enter Toggle · a Toggle all · c Copy path · Esc Close";
    let width = popup_width(&mut h);
    assert_eq!(width, buttons.chars().count() + 4);
    let rows = h.draw();
    assert!(has(&rows, &format!("└ {buttons} ┘")), "{rows:#?}");
    let top = rows
        .iter()
        .position(|row| row.contains("┌ Triggers"))
        .unwrap();
    let bottom = top
        + rows[top..]
            .iter()
            .position(|row| row.contains('└'))
            .unwrap();
    let height = bottom - top + 1;
    // the config (6 rows with the mark and the count, MAX-220, 7 with where it comes from,
    // MAX-302) and its title, no padding on top (MAX-183)
    assert_eq!(height, 7 + 1 + 2 + 3);
    assert!(has(&rows, "From   the file or a profile"), "{rows:#?}");
    h.app.update(Action::Overlay(DialogAction::Down));
    assert_eq!(popup_width(&mut h), width);

    let long = "x".repeat(80);
    open(&mut h, &format!("[r]\nmatch = 'x'\nrun = 'send {long}'\n"));
    // the list as wide as its title (MAX-183)
    assert_eq!(popup_width(&mut h), 5 + 2 + 7 + 5 + 80 + 4);

    // a long name cut in the list at 20 columns, in full over its rule (MAX-183)
    let name = "a-very-long-trigger-name-for-the-board-x";
    open(&mut h, &format!("[{name}]\nmatch = 'x'\nrun = 'send y'\n"));
    let rows = h.draw();
    assert!(has(&rows, "○ a-very-long-trigger…  State"), "{rows:#?}");
    assert!(
        has(&rows, &format!("Rules{}{name}", " ".repeat(2 + 20 + 2 - 5))),
        "{rows:#?}"
    );
    assert_eq!(popup_width(&mut h), 2 + 20 + 2 + name.len() + 4);
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 60, 20);
    open(&mut h, &format!("[r]\nmatch = 'x'\nrun = 'send {long}'\n"));
    assert_eq!(popup_width(&mut h), 60);
}

/// The session browser opened, in its list view.
fn open_session_list(h: &mut Harness) {
    h.app.update(Action::App(AppAction::OpenSessions));
    h.app.update(Action::Overlay(DialogAction::Pick(
        PopupTarget::SessionView,
    )));
}

/// MAX-202: the browser opens on its tree, the newest device open: an arrow per group, its
/// count and size on the right, its details beside it, and the marks of what it holds. A click
/// on the selected group closes it. A list narrower than its full width counts with a bare
/// number.
/// How: two past sessions on another port and the app's own running session, without time
/// levels through `group_by`; at 120 then 80 columns.
#[test]
fn session_browser_tree_rows() {
    let dir =
        std::env::temp_dir().join(format!("maxicom_test_{}_browser_tree", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let text = crate::capture::CaptureFormat::default();
    crate::capture::tests::write_test_session(&dir, "/dev/other", &text, b"x\r\n", b"");
    crate::capture::tests::write_test_session(&dir, "/dev/other", &text, b"y\r\n", b"");
    std::thread::sleep(std::time::Duration::from_millis(2));
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 30);
    h.app.settings_mut().sessions.group_by = Vec::new();
    h.app.start_session(Some(dir.clone()));
    h.app.update(Action::App(AppAction::OpenSessions));
    let rows = h.draw();
    let row = |rows: &[String], text: &str| {
        let found = rows.iter().find(|row| row.contains(text));
        found
            .cloned()
            .unwrap_or_else(|| panic!("{text}: {rows:#?}"))
    };
    let device = row(&rows, "▾ ttyUSB0 115200 8N1 UTF8");
    assert!(device.contains('●'), "{rows:#?}");
    assert!(device.contains("1 session"), "{rows:#?}");
    let other = row(&rows, "▸ other 115200 8N1 UTF8");
    assert!(other.contains("2 sessions"), "{rows:#?}");
    assert!(!other.contains(['●', '○']), "{rows:#?}");

    // a click selects the group, with its details, a second one closes it
    click(&mut h, cell_of(&rows, "ttyUSB0 115200"));
    let rows = h.draw();
    assert!(has(&rows, "Group   ttyUSB0 115200 8N1 UTF8"), "{rows:#?}");
    assert!(has(&rows, "Holds   1 session"), "{rows:#?}");
    assert!(has(&rows, "Span    "), "{rows:#?}");
    assert!(has(&rows, "Size    "), "{rows:#?}");
    click(&mut h, cell_of(&rows, "ttyUSB0 115200"));
    let rows = h.draw();
    assert!(has(&rows, "▸ ttyUSB0 115200 8N1 UTF8"), "{rows:#?}");

    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app.settings_mut().sessions.group_by = Vec::new();
    h.app.start_session(Some(dir.clone()));
    h.app.update(Action::App(AppAction::OpenSessions));
    let rows = h.draw();
    let other = row(&rows, "▸ other");
    assert!(!other.contains("session"), "{rows:#?}");
    assert!(other.contains(" 2 "), "{rows:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-202: in the list view, a port too long for the row is cut with a `…`, its full name
/// in the details. The `…` is in its middle, so the row keeps the name's end (MAX-274).
/// How: a session on a long port name, at 80 columns.
#[test]
fn session_list_cuts_a_long_port() {
    let dir = std::env::temp_dir().join(format!("maxicom_test_{}_browser_cut", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let text = crate::capture::CaptureFormat::default();
    let port = "/dev/serial-by-id-usb-a-very-long-adapter-name";
    crate::capture::tests::write_test_session(&dir, port, &text, b"x\r\n", b"");
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app.start_session(Some(dir.clone()));
    open_session_list(&mut h);
    let rows = h.draw();
    assert!(has(&rows, "ser…name "), "{rows:#?}");
    assert!(!has(&rows, "adapter-name "), "{rows:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-202: `p` on a group from the browser replays it: the browser closes, the end of the group
/// is in view in terminal mode, with its toast, and the status bar's file names the sessions.
/// Meanwhile the loading popup says what loads, and how to stop it (MAX-272).
/// How: two past sessions on another port, a real draw, the group's row clicked then `p`, a
/// draw before the load's slices run, one after.
#[test]
fn session_browser_replays_a_group() {
    let dir =
        std::env::temp_dir().join(format!("maxicom_test_{}_browser_group", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let text = crate::capture::CaptureFormat::default();
    crate::capture::tests::write_test_session(&dir, "/dev/other", &text, b"older\r\n", b"");
    crate::capture::tests::write_test_session(&dir, "/dev/other", &text, b"newer\r\n", b"");
    std::thread::sleep(std::time::Duration::from_millis(2));
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 30);
    h.app.settings_mut().sessions.group_by = Vec::new();
    h.app.start_session(Some(dir.clone()));
    h.app.update(Action::App(AppAction::OpenSessions));
    let rows = h.draw();
    click(&mut h, cell_of(&rows, "other 115200"));
    let p =
        crossterm::event::KeyEvent::new(crossterm::event::KeyCode::Char('p'), KeyModifiers::NONE);
    h.app.dispatch(Action::Overlay(DialogAction::HandleKey(p)));
    assert_eq!(h.app.replay_group(), Some(2));
    // its reader counts the lines first (MAX-320)
    let rows = h.draw();
    assert!(has(&rows, "Loading 2 sessions"), "{rows:#?}");
    assert!(has(&rows, "Counting the lines to load"), "{rows:#?}");
    assert!(
        has(&rows, "[░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░]   0%"),
        "{rows:#?}"
    );
    // a slice out of time feeds one piece: once counted, the first session's
    let now = std::time::Instant::now();
    let past = now
        .checked_sub(std::time::Duration::from_secs(1))
        .unwrap_or(now);
    while h.app.group_load().is_some_and(|load| !load.is_counted()) {
        h.app.load_group_slice(past);
    }
    let rows = h.draw();
    assert!(has(&rows, "Line mode, session 1 of 2"), "{rows:#?}");
    assert!(has(&rows, "Esc Stop"), "{rows:#?}");
    while h.app.load_group_slice(std::time::Instant::now()) {}
    assert!(h.app.overlay().is_none());
    let rows = h.draw();
    assert!(has(&rows, "newer"), "{rows:#?}");
    assert!(has(&rows, "Loaded 2 sessions"), "{rows:#?}");
    assert!(has(&rows, "other · 2 sessions"), "{rows:#?}");
    assert!(!has(&rows, "file://"), "{rows:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-202: a selected group shows its details and its sessions' last lines, separators muted,
/// each session's timestamp dimmed by its own format; deleting it asks by name.
/// How: a session with timestamps and one without on another port, the group selected.
#[test]
fn session_browser_group_preview_and_question() {
    let dir = std::env::temp_dir().join(format!(
        "maxicom_test_{}_browser_gpreview",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let stamped = crate::capture::CaptureFormat {
        timestamp: Some("%H:%M".to_string()),
        tx_mark: None,
    };
    let plain = crate::capture::CaptureFormat::default();
    let write = crate::capture::tests::write_test_session;
    write(&dir, "/dev/other", &stamped, b"with stamp\r\n", b"");
    write(&dir, "/dev/other", &plain, b"12:00 no stamp\r\n", b"");
    std::thread::sleep(std::time::Duration::from_millis(2));
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 30);
    h.app.settings_mut().sessions.group_by = Vec::new();
    h.app.start_session(Some(dir.clone()));
    h.app.update(Action::App(AppAction::OpenSessions));
    let rows = h.draw();
    click(&mut h, cell_of(&rows, "other 115200"));
    let rows = h.draw();
    assert!(has(&rows, "Holds   2 sessions"), "{rows:#?}");
    assert!(has(&rows, "Last lines"), "{rows:#?}");
    assert!(has(&rows, "── end of session: other, "), "{rows:#?}");

    let modifier = |h: &Harness, (x, y): (u16, u16)| h.terminal.backend().buffer()[(x, y)].modifier;
    let (x, y) = cell_of(&rows, "with stamp");
    assert!(
        modifier(&h, (x - 6, y)).contains(ratatui::style::Modifier::DIM),
        "{rows:#?}"
    );
    let at = cell_of(&rows, "12:00 no stamp");
    assert!(
        !modifier(&h, at).contains(ratatui::style::Modifier::DIM),
        "{rows:#?}"
    );

    let d =
        crossterm::event::KeyEvent::new(crossterm::event::KeyCode::Char('d'), KeyModifiers::NONE);
    h.app.update(Action::Overlay(DialogAction::HandleKey(d)));
    let rows = h.draw();
    assert!(
        has(&rows, "Delete 2 sessions of other 115200 8N1 UTF8 ("),
        "{rows:#?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-202: the selected row is one bar as wide as the list, in one color, in both views, not
/// each column reversed in its own; the other rows keep their colors, and the mark of a running
/// session takes the main color, as the restored one does.
/// How: two sessions and the app's own, the tree then the list.
#[test]
fn session_browser_selected_row_is_one_bar() {
    use ratatui::style::Modifier;
    let dir = std::env::temp_dir().join(format!(
        "maxicom_test_{}_browser_bar_row",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let text = crate::capture::CaptureFormat::default();
    crate::capture::tests::write_test_session(&dir, "/dev/other", &text, b"x\r\n", b"");
    std::thread::sleep(std::time::Duration::from_millis(2));
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 30);
    h.app.settings_mut().sessions.group_by = Vec::new();
    h.app.start_session(Some(dir.clone()));
    h.app.update(Action::App(AppAction::OpenSessions));
    let colors = h.theme.session_browser;
    assert_eq!(colors.mark_running, h.theme.palette.main);
    assert_eq!(colors.mark_restored, h.theme.palette.main);

    let check = |h: &mut Harness, on: &str, other: &str| {
        let rows = h.draw();
        let buffer = h.terminal.backend().buffer().clone();
        let (x, y) = cell_of(&rows, on);
        let row = (buffer.area.x..buffer.area.right()).map(|x| &buffer[(x, y)]);
        let bar: Vec<_> = row
            .filter(|cell| cell.modifier.contains(Modifier::REVERSED))
            .collect();
        // the mark, the text and the padding, up to the column before the scrollbar
        assert_eq!(bar.len(), 52 - 1, "{rows:#?}");
        let colored = h.theme.palette.text;
        assert!(bar.iter().all(|cell| cell.fg == colored), "{rows:#?}");
        assert!(
            buffer[(x, y)].modifier.contains(Modifier::REVERSED),
            "{rows:#?}"
        );
        let (x, y) = cell_of(&rows, other);
        assert!(
            !buffer[(x, y)].modifier.contains(Modifier::REVERSED),
            "{rows:#?}"
        );
    };
    let rows = h.draw();
    click(&mut h, cell_of(&rows, "ttyUSB0 115200"));
    check(&mut h, "ttyUSB0 115200", "other 115200");
    h.app.update(Action::Overlay(DialogAction::Pick(
        PopupTarget::SessionView,
    )));
    let rows = h.draw();
    assert!(has(&rows, " other"), "{rows:#?}");
    check(&mut h, "ttyUSB0", " other");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-202: the browser opens on the live session: selected, with every group above it open.
/// During a replay it's the live link's paused session.
/// How: a past session on this device and the app's own, with the default levels; then a replay
/// started and the browser opened again.
#[test]
fn session_browser_opens_on_the_live_session() {
    let dir =
        std::env::temp_dir().join(format!("maxicom_test_{}_browser_focus", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let text = crate::capture::CaptureFormat::default();
    let port = LinkConfig::default().address.to_string();
    let past = crate::capture::tests::write_test_session(&dir, &port, &text, b"past\r\n", b"");
    std::thread::sleep(std::time::Duration::from_millis(2));
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 30);
    h.app.start_session(Some(dir.clone()));
    let check = |h: &mut Harness| {
        h.app.update(Action::App(AppAction::OpenSessions));
        let rows = h.draw();
        assert!(has(&rows, "State   running"), "{rows:#?}");
        let marked = rows
            .iter()
            .filter(|row| row.contains('●') && row.contains('▸'));
        assert_eq!(marked.count(), 0, "a group above it is closed: {rows:#?}");
    };
    check(&mut h);
    h.app.update(Action::Overlay(DialogAction::Close));
    h.app
        .start_replay(past.raw_path().unwrap().to_path_buf(), None);
    check(&mut h);
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-156: the browser shows a TCP session's address, and its line as `raw TCP` and the
/// encoding, as the status bar does.
/// How: a TCP session written, then selected with a click.
#[test]
fn session_browser_shows_a_tcp_session_without_line_settings() {
    let dir = std::env::temp_dir().join(format!("maxicom_test_{}_browser_tcp", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let text = crate::capture::CaptureFormat::default();
    let port = "tcp://192.168.1.50:4000";
    crate::capture::tests::write_test_session(&dir, port, &text, b"rx\r\n", b"");
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 30);
    h.app.start_session(Some(dir.clone()));
    open_session_list(&mut h);
    let rows = h.draw();
    click(&mut h, cell_of(&rows, "192.168.1.50_4000"));
    let rows = h.draw();
    assert!(has(&rows, port), "{rows:#?}");
    let line = rows.iter().find(|row| row.contains("Line ")).unwrap();
    assert!(line.contains("raw TCP UTF8"), "{rows:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-175: the session browser draws a scrollbar after its list when the sessions don't
/// all fit, its thumb following the selection; none when they fit.
/// How: 15 sessions in a short screen, then the selection moved to the last one; then 1
/// session (and the app's own).
#[test]
fn session_browser_scrollbar() {
    let dir = std::env::temp_dir().join(format!("maxicom_test_{}_browser_bar", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let text = crate::capture::CaptureFormat::default();
    for i in 0..15 {
        let port = format!("/dev/p{i:02}");
        crate::capture::tests::write_test_session(&dir, &port, &text, b"x\r\n", b"");
    }
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 20);
    h.app.start_session(Some(dir.clone()));
    open_session_list(&mut h);
    let rows = h.draw();
    let (bar_x, top) = cell_of(&rows, "▲");
    let thumb = |rows: &[String]| {
        (rows.iter().enumerate())
            .find(|(_, row)| row.chars().nth(bar_x as usize) == Some('█'))
            .map(|(y, _)| y)
            .unwrap()
    };
    let first = thumb(&rows);
    assert_eq!(first, top as usize + 1, "{rows:#?}");
    for _ in 0..15 {
        h.app.update(Action::Overlay(DialogAction::Down));
    }
    let rows = h.draw();
    assert!(thumb(&rows) > first, "{rows:#?}");
    let _ = std::fs::remove_dir_all(&dir);

    crate::capture::tests::write_test_session(&dir, "/dev/one", &text, b"x\r\n", b"");
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 20);
    h.app.start_session(Some(dir.clone()));
    open_session_list(&mut h);
    let rows = h.draw();
    assert!(
        has(&rows, "Session backups") && has(&rows, "one"),
        "{rows:#?}"
    );
    assert!(!has(&rows, "▲"), "{rows:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The session browser's preview shows the last lines as Clean does, without their escape
/// sequences; a port is one column after the size, its row a column short of the
/// scrollbar's.
/// How: a session whose text has a colored line, the browser at 120x30.
#[test]
fn session_preview_is_clean() {
    let dir =
        std::env::temp_dir().join(format!("maxicom_test_{}_clean_preview", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let text = crate::capture::CaptureFormat::default();
    let rx = b"\x1b[32mgreen\x1b[0m line\r\n";
    crate::capture::tests::write_test_session(&dir, "/dev/colored", &text, rx, b"");
    std::thread::sleep(std::time::Duration::from_millis(2));
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 30);
    h.app.start_session(Some(dir.clone()));
    open_session_list(&mut h);
    let mut rows = h.draw();
    if !has(&rows, "green line") {
        key_do(&mut h, crossterm::event::KeyCode::Down, KeyModifiers::NONE);
        rows = h.draw();
    }
    assert!(has(&rows, "green line"), "{rows:#?}");
    assert!(!has(&rows, "[32m"), "{rows:#?}");
    assert!(has(&rows, "B colored"), "{rows:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-202: only a session really restored is marked: a past session on this device that
/// wasn't restored has no mark, nor does its group, and the details say `past`.
/// How: a past session on this device, the app's session started without a restore.
#[test]
fn session_browser_marks_only_a_restored_session() {
    let dir =
        std::env::temp_dir().join(format!("maxicom_test_{}_browser_mark", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let text = crate::capture::CaptureFormat::default();
    let port = LinkConfig::default().address.to_string();
    crate::capture::tests::write_test_session(&dir, &port, &text, b"mine\r\n", b"");
    std::thread::sleep(std::time::Duration::from_millis(2));
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 30);
    h.app.start_session(Some(dir.clone()));
    open_session_list(&mut h);
    let rows = h.draw();
    assert!(!has(&rows, "○"), "{rows:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-148: the session browser lists the sessions with their marks (`●` running, `○`
/// the session restored into the history) and previews the selected one; a click selects a row,
/// and the buttons switch the view, delete one, and delete all once the question is answered.
/// How: a session on this device, one on another port, and the app's own running
/// session backup, in a temp folder.
#[test]
fn session_browser_lists_previews_and_deletes() {
    let dir = std::env::temp_dir().join(format!("maxicom_test_{}_browser_ui", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let text = crate::capture::CaptureFormat::default();
    let port = LinkConfig::default().address.to_string();
    crate::capture::tests::write_test_session(&dir, &port, &text, b"mine\r\n", b"");
    crate::capture::tests::write_test_session(&dir, "/dev/other", &text, b"theirs\r\n", b"");
    // the names are to the millisecond: the app's session backup must not get the same one
    std::thread::sleep(std::time::Duration::from_millis(2));
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 30);
    h.app.restore_last_session(Some(&dir), Some(true));
    h.app.start_session(Some(dir.clone()));
    open_session_list(&mut h);
    let rows = h.draw();
    assert!(has(&rows, "Session backups"), "{rows:#?}");
    // the app's own session backup runs, the past one on this port was restored
    let row_with = |rows: &[String], text: &str| -> String {
        rows.iter().find(|row| row.contains(text)).cloned().unwrap()
    };
    let row_has = |rows: &[String], parts: &[&str]| {
        rows.iter()
            .any(|row| parts.iter().all(|part| row.contains(part)))
    };
    assert!(row_has(&rows, &["●", "ttyUSB0"]), "{rows:#?}");
    assert!(row_has(&rows, &["○", "ttyUSB0"]), "{rows:#?}");
    let other = row_with(&rows, " other ");
    assert!(!other.contains(['●', '○', '?']), "{rows:#?}");

    click(&mut h, cell_of(&rows, " other "));
    let rows = h.draw();
    assert!(has(&rows, "/dev/other"), "{rows:#?}");
    assert!(has(&rows, "theirs"), "{rows:#?}");

    click(&mut h, cell_of(&rows, "Tree view"));
    let rows = h.draw();
    assert!(has(&rows, "List view"), "{rows:#?}");
    click(&mut h, cell_of(&rows, "List view"));
    let rows = h.draw();
    assert!(has(&rows, "Tree view"), "{rows:#?}");

    // Delete asks first, then its button answers
    click(&mut h, cell_on_row(&rows, "Delete all", "Delete "));
    let rows = h.draw();
    assert!(has(&rows, "Delete 1 session of "), "{rows:#?}");
    assert!(!has(&rows, "The running ones are kept"), "{rows:#?}");
    click(&mut h, cell_on_row(&rows, "Cancel", "Delete"));
    let rows = h.draw();
    assert!(!has(&rows, " other "), "{rows:#?}");
    assert!(has(&rows, "Deleted 1 session ("), "{rows:#?}");

    click(&mut h, cell_of(&rows, "Delete all"));
    let rows = h.draw();
    assert!(has(&rows, "Delete 1 session ("), "{rows:#?}");
    click(&mut h, cell_on_row(&rows, "Cancel", "Delete"));
    let rows = h.draw();
    assert!(!row_has(&rows, &["○", "ttyUSB0"]), "{rows:#?}");
    assert!(row_has(&rows, &["●", "ttyUSB0"]), "{rows:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-166: the browser's Replay button replays the selected session, with what its meta
/// says, and closes the browser. While the replay runs, the browser's Back to live button
/// and `L` through the keymap stop it, as `replay-stop` does; they aren't there before.
/// How: a past session on another port, selected, then a click on the button; the replay
/// started as the loop does, the browser opened again, a click on Back to live, then `L`.
#[test]
fn session_browser_replays_the_selected_session() {
    let dir = std::env::temp_dir().join(format!(
        "maxicom_test_{}_browser_replay_ui",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let text = crate::capture::CaptureFormat::default();
    crate::capture::tests::write_test_session(&dir, "/dev/other", &text, b"theirs\r\n", b"");
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 30);
    h.app.start_session(Some(dir.clone()));
    open_session_list(&mut h);
    let rows = h.draw();
    assert!(!has(&rows, "Back to live"), "{rows:#?}");
    click(&mut h, cell_of(&rows, " other "));
    let rows = h.draw();
    let at = cell_of(&rows, "Replay");
    let effects = [
        mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), at),
        mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), at),
    ];
    let replay = effects.into_iter().find_map(|effect| match effect {
        UpdateEffect::Replay { path, session, .. } => Some((path, session)),
        _ => None,
    });
    let (path, session) = replay.expect("no replay");
    assert!(path.extension().is_some_and(|ext| ext == "raw"));
    assert_eq!(
        session.as_ref().unwrap().address,
        "/dev/other".parse::<Address>().unwrap()
    );
    assert!(h.app.overlay().is_none());

    h.app.start_replay(path, session.as_ref());
    open_session_list(&mut h);
    let rows = h.draw();
    let at = cell_of(&rows, "Back to live");
    let effects = [
        mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), at),
        mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), at),
    ];
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, UpdateEffect::StopReplay)),
        "no stop"
    );
    assert!(h.app.overlay().is_none());

    open_session_list(&mut h);
    let shift = KeyModifiers::SHIFT;
    let effect = key_do(&mut h, crossterm::event::KeyCode::Char('L'), shift);
    assert!(matches!(effect, UpdateEffect::StopReplay));
    assert!(h.app.overlay().is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-153: a session row is colored as `lsd -l`: the date by the age of the last write,
/// the size by its magnitude, the port by its name, and the mark by its kind; the gaps
/// between them keep the text color. The preview's port, times and size take the same
/// colors.
/// How: one past session written now on this device, restored at the start, next to the app's
/// own running session backup.
#[test]
fn session_browser_row_colors() {
    let dir = std::env::temp_dir().join(format!(
        "maxicom_test_{}_browser_colors",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let port = LinkConfig::default().address.to_string();
    let text = crate::capture::CaptureFormat::default();
    crate::capture::tests::write_test_session(&dir, &port, &text, b"mine\r\n", b"");
    // the names are to the millisecond: the app's session backup must not get the same one
    std::thread::sleep(std::time::Duration::from_millis(2));
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 30);
    h.app.restore_last_session(Some(&dir), Some(true));
    h.app.start_session(Some(dir.clone()));
    open_session_list(&mut h);
    let rows = h.draw();
    let colors = h.theme.session_browser;
    let fg_at = |(x, y): (u16, u16)| h.terminal.backend().buffer()[(x, y)].fg;
    let (x, y) = cell_of(&rows, "○");
    assert_eq!(fg_at((x, y)), colors.mark_restored, "{rows:#?}");
    assert_eq!(fg_at((x + 2, y)), colors.date_hour, "{rows:#?}");
    // the size is all its files', the meta and times too (MAX-175)
    let sessions = crate::capture::list_sessions(&dir).unwrap();
    let past = sessions.iter().find(|session| !session.running).unwrap();
    let size_text = crate::overlays::sessions::size(past.size);
    let (size_x, _) = cell_on_row(&rows, "○", &size_text);
    assert_eq!(fg_at((size_x, y)), colors.size_small, "{rows:#?}");
    // the gaps and the size's padding aren't colored, so a reversed column ends with its
    // text
    let text = h.theme.palette.text;
    assert_eq!(fg_at((x + 1, y)), text, "{rows:#?}");
    assert_eq!(fg_at((x + 2 + 16, y)), text, "{rows:#?}");
    assert_eq!(fg_at((size_x - 1, y)), text, "{rows:#?}");
    let tag = cell_on_row(&rows, "○", "ttyUSB0");
    assert_eq!(
        fg_at(tag),
        h.theme.palette.link_color("ttyUSB0"),
        "{rows:#?}"
    );

    // the preview's port, times and size take the same colors as the row
    click(&mut h, (x, y));
    let rows = h.draw();
    let fg_at = |(x, y): (u16, u16)| h.terminal.backend().buffer()[(x, y)].fg;
    let after = |rows: &[String], name: &str| {
        let (x, y) = cell_of(rows, name);
        (x + 8, y)
    };
    let port = after(&rows, "Port    ");
    assert_eq!(
        fg_at(port),
        h.theme.palette.link_color("ttyUSB0"),
        "{rows:#?}"
    );
    let (times_x, times_y) = cell_on_row(&rows, "Session 20", "Session 20");
    let times = (times_x + 8, times_y);
    assert_eq!(fg_at(times), colors.date_hour, "{rows:#?}");
    let size = after(&rows, "Size    ");
    assert_eq!(fg_at(size), colors.size_small, "{rows:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-154: the session browser shows its folder, and its Copy buttons copy the folder's
/// path and the selected session's log path, to the clipboard and the paste buffer, the
/// browser staying open.
#[test]
fn session_browser_copies_paths() {
    let dir =
        std::env::temp_dir().join(format!("maxicom_test_{}_browser_copy", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let text = crate::capture::CaptureFormat::default();
    let session =
        crate::capture::tests::write_test_session(&dir, "/dev/past", &text, b"x\r\n", b"");
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 30);
    h.app.start_session(Some(dir.clone()));
    open_session_list(&mut h);
    let rows = h.draw();
    let folder = dir.display().to_string();
    assert!(has(&rows, &format!("Folder  {folder}")), "{rows:#?}");

    // a button answers on the press
    let press = |h: &mut Harness, at| match mouse_do(h, MouseEventKind::Down(MouseButton::Left), at)
    {
        UpdateEffect::CopyToClipboardAs { text, what } => (text, what),
        _ => panic!("no copy"),
    };
    let (text, what) = press(&mut h, cell_of(&rows, "Copy folder"));
    assert_eq!(
        (text.as_str(), what.as_str()),
        (folder.as_str(), "folder path")
    );
    assert!(matches!(h.app.overlay(), Some(Overlay::Sessions(_))));
    assert!(h.app.has_paste_buffer());

    click(&mut h, cell_of(&rows, " past "));
    let rows = h.draw();
    let (text, what) = press(&mut h, cell_of(&rows, "Copy path"));
    let log = session.text_path().unwrap().display().to_string();
    assert_eq!(
        (text.as_str(), what.as_str()),
        (log.as_str(), "session log path")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-154: on an 80-column terminal every button of the session browser shows, the
/// folder's under the folder line, and Reload reads the folder again with a toast.
#[test]
fn session_browser_buttons_fit_80_columns() {
    let dir = std::env::temp_dir().join(format!("maxicom_test_{}_browser_80", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app.start_session(Some(dir.clone()));
    h.app.update(Action::App(AppAction::OpenSessions));
    let rows = h.draw();
    for label in [
        "Delete all",
        "List view",
        "Close",
        "Copy path",
        "Copy folder",
    ] {
        assert!(has(&rows, label), "{label}: {rows:#?}");
    }
    let folder_row = cell_of(&rows, "Folder  ").1;
    assert_eq!(cell_of(&rows, "Copy folder").1, folder_row + 1, "{rows:#?}");

    click(&mut h, cell_of(&rows, "Reload"));
    let rows = h.draw();
    assert!(has(&rows, "Reloaded: 1 session"), "{rows:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-221: the browser's search, from its button: its field at the bottom naming what it
/// searches, then its hits instead of the sessions: what it found on the first line, a row per
/// hit with its device and line, the text found in the search match's colors.
/// How: two sessions holding `boot`, a click on Search (every session: the browser opens on its
/// own running session), `BOOT` pasted, Enter, the loop turned until the hits came.
#[test]
fn session_browser_search_shows_its_hits() {
    let dir = std::env::temp_dir().join(format!(
        "maxicom_test_{}_browser_search",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let text = crate::capture::CaptureFormat::default();
    crate::capture::tests::write_test_session(&dir, "/dev/a", &text, b"rst: boot a\r\n", b"");
    crate::capture::tests::write_test_session(&dir, "/dev/b", &text, b"rst: boot b\r\n", b"");
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 30);
    h.app.start_session(Some(dir.clone()));
    h.app.update(Action::App(AppAction::OpenSessions));
    let rows = h.draw();
    click(&mut h, cell_of(&rows, "Search"));
    h.app
        .update(Action::Overlay(DialogAction::Paste("BOOT".into())));
    let rows = h.draw();
    assert!(
        has(&rows, "Search every session, oldest first: BOOT"),
        "{rows:#?}"
    );
    h.app.update(Action::Overlay(DialogAction::Confirm));
    let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let mut rows = h.draw();
    while !has(&rows, "hits for") && std::time::Instant::now() < until {
        h.app.tick();
        rows = h.draw();
    }
    assert!(has(&rows, "2 hits for 'BOOT'"), "{rows:#?}");
    let (x, y) = cell_of(&rows, "rst: boot b");
    assert!(rows[usize::from(y)].contains("b  "), "{rows:#?}");
    let found = (x + 5, y);
    assert_eq!(bg_at(&h, found), Some(ratatui::style::Color::Yellow));
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-221: the session browser's scrollbars take the mouse, the sessions' and a search's
/// hits': `▼` scrolls a row, the thumb dragged to the bottom shows the last rows, `▲` scrolls
/// back up a row. The list keeps its selection in view: it comes along.
/// How: 15 sessions holding `boot` 3 times each, 120x20; the sessions' bar, then the hits'
/// (45) once every session is searched.
#[test]
fn session_browser_scrollbars_take_the_mouse() {
    let dir = std::env::temp_dir().join(format!(
        "maxicom_test_{}_browser_bar_mouse",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let text = crate::capture::CaptureFormat::default();
    let raw = b"boot 1\r\nboot 2\r\nboot 3\r\n";
    for i in 0..15 {
        let port = format!("/dev/p{i:02}");
        crate::capture::tests::write_test_session(&dir, &port, &text, raw, b"");
    }
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 20);
    h.app.start_session(Some(dir.clone()));
    open_session_list(&mut h);
    let browser = |h: &Harness| match h.app.overlay() {
        Some(Overlay::Sessions(browser)) => browser.clone(),
        _ => panic!("no browser"),
    };
    let hits = |h: &Harness| match browser(h).search {
        Some(crate::overlays::sessions::BrowserSearch::Hits(hits)) => Some(hits.selected),
        _ => None,
    };
    let press = |h: &mut Harness, at| mouse_do(h, MouseEventKind::Down(MouseButton::Left), at);
    let drag = |h: &mut Harness, at| mouse_do(h, MouseEventKind::Drag(MouseButton::Left), at);
    let release = |h: &mut Harness, at| mouse_do(h, MouseEventKind::Up(MouseButton::Left), at);

    // the sessions: the selection on the list's last row once it scrolls
    h.app.update(Action::Overlay(DialogAction::Home));
    h.draw();
    let bar = h
        .app
        .frame_map()
        .popup_scrollbar
        .expect("the sessions' scrollbar");
    let (x, top, bottom) = (bar.area.x, bar.area.y, bar.area.bottom() - 1);
    let view = bar.view;
    click(&mut h, (x, bottom));
    h.draw();
    assert_eq!(h.app.frame_map().popup_scrollbar.unwrap().position, 1);
    assert_eq!(browser(&h).selected, view);
    let (first, _) = h.app.frame_map().popup_scrollbar.unwrap().thumb();
    press(&mut h, (x, top + 1 + first as u16));
    drag(&mut h, (x + 3, bottom + 4));
    release(&mut h, (x + 3, bottom + 4));
    assert!(!h.app.is_scrollbar_held());
    h.draw();
    let last = browser(&h).rows().len() - 1;
    assert_eq!(browser(&h).selected, last);
    click(&mut h, (x, top));
    h.draw();
    assert_eq!(browser(&h).selected, last - 1);

    // the hits of every session
    let rows = h.draw();
    click(&mut h, cell_of(&rows, "Search"));
    h.app
        .update(Action::Overlay(DialogAction::Paste("boot".into())));
    let tab = crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Tab,
        crossterm::event::KeyModifiers::NONE,
    );
    h.app.update(Action::Overlay(DialogAction::HandleKey(tab)));
    h.app.update(Action::Overlay(DialogAction::Confirm));
    let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while hits(&h).is_none() && std::time::Instant::now() < until {
        h.app.tick();
        h.draw();
    }
    let rows = h.draw();
    assert!(has(&rows, "45 hits for 'boot'"), "{rows:#?}");
    assert_eq!(hits(&h), Some(0));
    let bar = h
        .app
        .frame_map()
        .popup_scrollbar
        .expect("the hits' scrollbar");
    let (x, top, bottom) = (bar.area.x, bar.area.y, bar.area.bottom() - 1);
    let view = bar.view;
    click(&mut h, (x, bottom));
    h.draw();
    assert_eq!(hits(&h), Some(view));
    click(&mut h, (x, bottom - 1));
    h.draw();
    assert_eq!(hits(&h), Some(44), "the track's bottom: the last hits");
    click(&mut h, (x, top));
    h.draw();
    assert_eq!(hits(&h), Some(43));
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-148: the restore dialog names the port, the session's times and size; a click on
/// Restore restores it, and a click outside doesn't answer it.
#[test]
fn restore_dialog_shows_the_session() {
    let dir = std::env::temp_dir().join(format!(
        "maxicom_test_{}_restore_dialog",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    crate::capture::tests::write_test_session(
        &dir,
        "/dev/ttyUSB0",
        &crate::capture::CaptureFormat::default(),
        b"old line\r\n",
        b"",
    );
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app.settings_mut().sessions.restore = crate::configs::settings::RestoreMode::Ask;
    h.app.restore_last_session(Some(&dir), None);
    let rows = h.draw();
    assert!(
        has(&rows, "Restore the last session on ttyUSB0?"),
        "{rows:#?}"
    );
    assert!(has(&rows, " → "), "{rows:#?}");
    assert!(has(&rows, "10B received"), "{rows:#?}");

    click(&mut h, (0, 0));
    assert!(matches!(h.app.overlay(), Some(Overlay::RestoreSession(_))));
    // the Restore hint, on the row of Skip (the text above says Restore too)
    let hint_row = cell_of(&rows, "Skip").1;
    let hint_col = rows[hint_row as usize].find("Restore").unwrap();
    let hint_col = rows[hint_row as usize][..hint_col].chars().count();
    click(&mut h, (hint_col as u16, hint_row));
    assert!(h.app.overlay().is_none());
    assert_eq!(h.app.line_mode.history()[0].text, "old line\r\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-148: a restored line without a time keeps the time column blank, its text lined up
/// with a timed live line, and a click and a drag on it work as on any line.
/// How: a session without timestamps restored, then a live line; timestamps shown.
#[test]
fn restored_line_without_time_lines_up_and_copies() {
    let dir = std::env::temp_dir().join(format!(
        "maxicom_test_{}_restored_click",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let session = crate::capture::tests::write_test_session(
        &dir,
        "/dev/ttyUSB0",
        &crate::capture::CaptureFormat::default(),
        b"restored words\r\n",
        b"",
    );
    // without its times, as a session before MAX-175
    std::fs::remove_file(session.times_path().unwrap()).unwrap();
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 70, 12, |settings| {
        settings.show_timestamps = true;
    });
    h.app.restore_session(&session).unwrap();
    h.feed(b"live words\r\n");
    // the restore starts the view on its separator (MAX-176): the line is a row above
    h.scroll(HistoryAction::ScrollUp(1));
    let rows = h.draw();
    let (restored_x, restored_y) = cell_of(&rows, "restored words");
    assert_eq!(restored_x, cell_of(&rows, "live words").0, "{rows:#?}");
    let gutter: String = rows[restored_y as usize]
        .chars()
        .take(restored_x as usize)
        .collect();
    assert!(!gutter.chars().any(|c| c.is_ascii_digit()), "{gutter:?}");

    click(&mut h, (restored_x + 3, restored_y));
    h.draw();
    assert_eq!(cursor_cell(&mut h), (restored_x + 3, restored_y));
    h.app.update(Action::CopyMode(CopyModeAction::Exit));

    let (x, y) = cell_of(&h.draw(), "words");
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), (x, y));
    mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), (x + 4, y));
    match mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (x + 4, y)) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "words"),
        _ => panic!("expected a yank"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A drag selects from the press, and the release yanks the selection and leaves copy
/// mode; a drag out of the history keeps to its edge.
#[test]
fn mouse_drag_selects_and_release_yanks() {
    let mut h = wrapped_lines();
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "alpha");
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), (x, y));
    mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), (x + 4, y));
    match mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (x + 4, y)) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "alpha"),
        _ => panic!("expected a yank"),
    }
    assert!(!h.app.line_mode.copy_state().active);

    // dragged to the right of the history: up to the row's last char shown
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "zeta");
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), (x, y));
    mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), (200, y));
    match mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (200, y)) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "zeta eta theta"),
        _ => panic!("expected a yank"),
    }

    // a click without a drag yanks nothing
    let rows = h.draw();
    let at = cell_of(&rows, "beta");
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), at);
    let release = mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), at);
    assert!(matches!(release, UpdateEffect::None));
    assert!(h.app.line_mode.copy_state().active);
}

/// MAX-138: in terminal mode the rows below the cursor and the last content never had any,
/// so a drag into them stops at the end of the last line, and the copy cursor doesn't go
/// down into them.
/// How: three lines on a 24-row grid; a drag from "one" to a blank row far below; copy
/// mode and Down 20 times.
#[test]
fn terminal_selection_stops_at_the_last_content() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 24, |s| {
        s.mode = Mode::Terminal;
    });
    h.draw();
    h.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, b"one\r\ntwo\r\n$ ");
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "one");
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), (x, y));
    mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), (5, 15));
    match mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (5, 15)) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "one\ntwo\n$"),
        _ => panic!("expected a yank"),
    }

    h.app.update(Action::CopyMode(CopyModeAction::Exit));
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    for _ in 0..20 {
        h.app.update(Action::CopyMode(CopyModeAction::MoveDown));
    }
    let last = h.app.terminal_mode.get_max_scrollback() + 2;
    assert_eq!(h.app.terminal_mode.copy_state().cursor.line_idx, last);
}

/// MAX-139: the default status bar fits by steps as the screen narrows: the full text, then
/// the compact forms, then without `prio` 4 (framing, time), 3 (port, RX/TX), 2 (baud), and
/// at last the right part cut from its left; the mode and the buttons stay, and the clicks
/// land on what is drawn.
/// How: line mode without borders at widths where each step starts, the last row read;
/// clicks on the baud rate at 30 columns and on `≡` at 11.
#[test]
fn status_bar_fits_by_steps() {
    let bar_at = |width| {
        let mut h = Harness::line_mode(LineDisplayMode::Pretty, width, 10);
        let rows = h.draw();
        (h, rows[9].clone())
    };
    let (_, full) = bar_at(69);
    for text in ["/dev/ttyUSB0", "8N1", "RX:    0 | TX:    0 | "] {
        assert!(full.contains(text), "{full:?}");
    }
    let (_, compact) = bar_at(68);
    assert!(compact.contains(" ttyUSB0 |") && !compact.contains("/dev/"));
    assert!(compact.contains("8N1"), "{compact:?}");
    let (_, without_4) = bar_at(50);
    assert!(!without_4.contains("8N1") && !without_4.contains("TX:    0 | "));
    assert!(without_4.contains("ttyUSB0") && without_4.contains("TX:"));
    let (mut h, without_3) = bar_at(30);
    assert!(!without_3.contains("ttyUSB0") && !without_3.contains("RX:"));
    assert!(without_3.contains(" LINE  115200"), "{without_3:?}");
    let baud = h.app.link_config().line.baud.to_string();
    let rows = h.draw();
    click(&mut h, status_cell(&rows, &baud));
    assert!(matches!(h.app.overlay(), Some(Overlay::LinkSettings(_))));

    let (_, without_2) = bar_at(15);
    assert!(without_2.starts_with(" LINE ") && !without_2.contains("115200"));
    assert!(without_2.ends_with("? ≡ "), "{without_2:?}");
    let (mut h, cut) = bar_at(11);
    assert_eq!(cut, " LINE  ? ≡ ");
    let rows = h.draw();
    click(&mut h, status_cell(&rows, "≡"));
    assert!(matches!(h.app.overlay(), Some(Overlay::Settings(_))));
}

/// MAX-274: a recording's `● REC` is at the default bar's right end, after a `|`, and goes after
/// RX/TX when the bar doesn't fit: wherever RX shows, it does; and on a narrow bar too.
/// How: a text recording started through its popup, the bar drawn at every width from 120
/// down to 40.
#[test]
fn status_bar_keeps_the_recording_longest() {
    let dir = std::env::temp_dir().join(format!("maxicom_test_{}_bar_rec", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("rec.log").display().to_string();
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 120, 10);
    let record = Overlay::FilePath(FilePathDialog::new(Stream::Text, path));
    h.app.update(Action::App(AppAction::OpenOverlay(record)));
    h.app.update(Action::Overlay(DialogAction::Confirm));
    assert!(h.app.recording().is_some());
    let mut narrow = false;
    for width in (40..=120).rev() {
        h.terminal.backend_mut().resize(width, 10);
        let bar = h.draw()[9].clone();
        if bar.contains("RX:") {
            // a `|` after TX and the time, before it
            assert!(bar.contains(" | ● REC"), "{width}: {bar:?}");
        } else {
            narrow |= bar.contains("● REC");
        }
    }
    assert!(narrow, "REC kept after RX/TX went");
    h.app.update(Action::App(AppAction::ToggleRecording));
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-166 then MAX-274: the default bar's replay block is at the right part's end and goes
/// after RX/TX when the bar doesn't fit: wherever RX shows, the replay's state shows too, and
/// on a wide screen the file name with them.
/// How: a replay of a long session file name in terminal mode, every width from 60 to 200.
#[test]
fn status_bar_replay_block_stays_longest() {
    let name = "20260101_000000000_ttyFAKE.raw";
    let mut full = false;
    for width in 60..=200 {
        let mut h = Harness::line_mode(LineDisplayMode::Pretty, width, 10);
        h.app
            .start_replay(std::path::PathBuf::from(format!("/tmp/{name}")), None);
        let bar = h.draw()[9].clone();
        if bar.contains("RX:") {
            assert!(bar.contains("▷ RUN"), "{width}: {bar:?}");
        }
        full |= bar.contains(name) && bar.contains("▷ RUN") && bar.contains("RX:");
    }
    assert!(full);
}

/// MAX-163: the center part goes in the middle of the room the left and right parts
/// leave, not of the row, and its click lands where it is drawn; it stays while it fits
/// there, a column from each.
/// How: a 10-column left, a 2-column center, a 4-column right, no borders; at 40 columns
/// the room is 11..35, so the center starts at 22 (the row's middle would be 19); at 18 it
/// just fits at 11, at 17 it goes.
#[test]
fn status_bar_center_between_the_parts() {
    let bar_at = |width| {
        let mut h = Harness::line_mode(LineDisplayMode::Pretty, width, 10);
        let mut config = h.app.settings().ui.status_bar.clone();
        config.left = "LLLLLLLLLL".to_string();
        config.center = "[CC](click=settings)".to_string();
        config.right = "RRRR".to_string();
        h.status_bar = CompiledStatusBar::new(&config, &h.theme);
        let rows = h.draw();
        (h, rows)
    };
    let (mut h, rows) = bar_at(40);
    let middle = " ".repeat(12);
    let right = " ".repeat(12);
    assert_eq!(rows[9], format!("LLLLLLLLLL{middle}CC{right}RRRR"));
    click(&mut h, (21, 9));
    assert!(h.app.overlay().is_none());
    click(&mut h, (23, 9));
    assert!(matches!(h.app.overlay(), Some(Overlay::Settings(_))));

    let (_, rows) = bar_at(18);
    assert_eq!(rows[9], "LLLLLLLLLL CC RRRR");
    let (_, rows) = bar_at(17);
    assert_eq!(rows[9], "LLLLLLLLLL   RRRR");
}

/// MAX-139: whatever the width, the bar's parts never write over each other, in every
/// layout: the mode and the `?` and `≡` buttons, never dropped, are always whole.
/// How: line and terminal mode, each layout (borders on for `border` and `box`), every width
/// from 120 down to 16.
#[test]
fn status_bar_parts_never_overlap() {
    use crate::configs::StatusBarLayout;
    for (mode, label) in [(Mode::Line, " LINE "), (Mode::Terminal, " TERM ")] {
        for layout in [
            StatusBarLayout::Line,
            StatusBarLayout::Band,
            StatusBarLayout::Border,
            StatusBarLayout::Box,
        ] {
            for width in (16..=120).rev() {
                let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, width, 16, |s| {
                    s.mode = mode;
                    s.ui.show_borders = layout != StatusBarLayout::Line;
                    s.ui.status_bar.layout = layout;
                });
                let rows = h.draw();
                let bar = rows.iter().rev().find(|row| row.contains(label));
                let bar = bar.unwrap_or_else(|| panic!("{layout:?} {width}: {rows:#?}"));
                // MAX-274: with borders drawn, `?` and `≡` are in the top border instead
                if h.app.show_borders() {
                    assert!(!bar.contains('≡'), "{mode:?} {layout:?} {width}: {bar:?}");
                } else {
                    assert!(bar.contains("? ≡"), "{mode:?} {layout:?} {width}: {bar:?}");
                }
            }
        }
    }
}

/// The smallest `<prefix>NN` number in the rows
fn first_number(rows: &[String], prefix: &str) -> usize {
    rows.iter()
        .filter_map(|row| {
            let at = row.find(prefix)? + prefix.len();
            row.get(at..at + 2)?.parse().ok()
        })
        .min()
        .unwrap()
}

/// Holds a drag on the history's top row for `ticks` drag scroll ticks, drawing between
/// them as the main loop does, then releases: the yanked text
fn drag_scroll_up(h: &mut Harness, from: (u16, u16), ticks: u64) -> String {
    let top = (from.0, h.app.frame_map().text_area.top());
    mouse_do(h, MouseEventKind::Down(MouseButton::Left), from);
    mouse_do(h, MouseEventKind::Drag(MouseButton::Left), top);
    let t0 = std::time::Instant::now();
    for tick in 0..ticks {
        let now = t0 + std::time::Duration::from_millis(60 * tick);
        assert!(h.app.drag_scroll(now), "tick {tick}");
        // too soon for the next one
        assert!(!h.app.drag_scroll(now));
        h.draw();
    }
    match mouse_do(h, MouseEventKind::Up(MouseButton::Left), top) {
        UpdateEffect::CopyToClipboard(text) => text,
        _ => panic!("expected a yank"),
    }
}

/// MAX-126: a drag held on the history's top row scrolls it up on a timer and the selection
/// follows onto the rows coming into view; inside the history, or once released, it stops.
/// In line and terminal mode.
/// How: drag scroll ticks at made-up times; the yank reaches lines above the first view.
#[test]
fn mouse_drag_at_the_edge_scrolls() {
    let mut h = wrapped_lines();
    let rows = h.draw();
    let first = first_number(&rows, "line ");
    let from = cell_of(&rows, "theta");
    let text = drag_scroll_up(&mut h, from, 6);
    assert!(text.contains(&format!("line {:02}", first - 1)), "{text}");
    assert!(!h.app.drag_scroll(std::time::Instant::now()));

    // held inside: no scroll
    h.draw();
    let area = h.app.frame_map().text_area;
    let (x, y) = (area.x + 1, area.y + area.height / 2);
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), (x, y));
    mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), (x, y - 1));
    assert!(!h.app.drag_scroll(std::time::Instant::now()));
    mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (x, y - 1));

    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
        s.mode = Mode::Terminal;
    });
    let bytes: String = (0..40).map(|i| format!("\r\nrow {i:02}")).collect();
    h.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, bytes.as_bytes());
    let rows = h.draw();
    let first = first_number(&rows, "row ");
    let last = cell_of(&rows, "row 39");
    let text = drag_scroll_up(&mut h, last, 3);
    // the selection is a tick behind: on the row the last scroll brought in
    assert!(text.starts_with(&format!("row {:02}", first - 2)), "{text}");
    assert!(text.ends_with("row 38\nr"), "{text}");
}

/// MAX-191: a button released outside the window never comes as a release, the next
/// event is a move with no button. That move ends what the press started: the drag
/// selection yanks and stops scrolling, the scrollbar and a held click target let go.
/// In line and terminal mode.
/// How: a press and a drag to the top row (it scrolls), then a `Moved` and no `Up`.
#[test]
fn move_without_button_ends_a_lost_release() {
    let moved = |h: &mut Harness, at| mouse_do(h, MouseEventKind::Moved, at);
    let lines = wrapped_lines();
    let mut terminal = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
        s.mode = Mode::Terminal;
    });
    let bytes: String = (0..40).map(|i| format!("\r\nrow {i:02}")).collect();
    terminal
        .app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, bytes.as_bytes());

    for (mut h, mode) in [(lines, "line"), (terminal, "terminal")] {
        h.draw();
        let area = h.app.frame_map().text_area;
        let (from, top) = ((area.x + 2, area.y + area.height / 2), (area.x + 2, area.y));
        mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), from);
        mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), top);
        assert!(h.app.drag_scroll(std::time::Instant::now()), "{mode}");
        h.draw();
        match moved(&mut h, (from.0, 0)) {
            UpdateEffect::CopyToClipboard(text) => {
                assert!(text.lines().count() > 2, "{mode}: {text:?}")
            }
            _ => panic!("{mode}: expected a yank"),
        }
        let later = std::time::Instant::now() + std::time::Duration::from_secs(1);
        assert!(!h.app.drag_scroll(later), "{mode}");
        // the next moves are hovers again
        assert!(matches!(moved(&mut h, from), UpdateEffect::None), "{mode}");
        assert!(matches!(moved(&mut h, top), UpdateEffect::None), "{mode}");
    }

    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |_| {});
    for i in 0..60 {
        h.app.feed_rx(format!("line {i:02}\r\n").as_bytes());
    }
    h.draw();
    let bar = h.app.frame_map().scrollbar.expect("a scrollbar");
    mouse_do(
        &mut h,
        MouseEventKind::Down(MouseButton::Left),
        (bar.area.x, bar.area.y),
    );
    assert!(h.app.is_scrollbar_held());
    moved(&mut h, (5, 5));
    assert!(!h.app.is_scrollbar_held());

    let mut h = wide_terminal(None);
    let right = status_cell(&h.draw(), "▶");
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), right);
    assert!(h.app.is_click_held());
    moved(&mut h, right);
    assert!(!h.app.is_click_held());
}

/// MAX-189: `side-grow` / `side-shrink` change the raw panel's share by 1 %, the `-5`
/// ones by 5 %, kept in 10..=85; the drawn panel follows. With the panel off they still
/// change it, and warn.
/// How: a 100-column history with the Hex panel at 40 %, the actions as keys run them.
#[test]
fn side_actions_resize_the_raw_panel() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 100, 12, |s| {
        s.raw_side.view = RawSideView::Hex;
    });
    let run = |h: &mut Harness, action: KeyBindingAction| {
        let action = action.to_action(&h.app);
        h.app.update(action);
        h.draw();
        let width = h.app.frame_areas().raw_side.map(|area| area.width);
        (h.app.settings().raw_side.split_percent, width)
    };
    h.draw();
    let width = |h: &Harness| h.app.frame_areas().raw_side.unwrap().width;
    let start = width(&h);
    assert_eq!(
        run(&mut h, KeyBindingAction::SideGrow5),
        (45, Some(start + 5))
    );
    assert_eq!(
        run(&mut h, KeyBindingAction::SideShrink),
        (44, Some(start + 4))
    );
    assert_eq!(run(&mut h, KeyBindingAction::SideGrow).0, 45);
    assert_eq!(run(&mut h, KeyBindingAction::SideShrink5).0, 40);
    assert_eq!(width(&h), start);
    for _ in 0..20 {
        run(&mut h, KeyBindingAction::SideGrow5);
    }
    assert_eq!(h.app.settings().raw_side.split_percent, 85);
    for _ in 0..20 {
        run(&mut h, KeyBindingAction::SideShrink5);
    }
    assert_eq!(run(&mut h, KeyBindingAction::SideShrink).0, 10);
    assert!(crate::app::tests::toasts(&h.app).is_empty());

    h.app.settings_mut().raw_side.view = RawSideView::Off;
    assert_eq!(run(&mut h, KeyBindingAction::SideGrow), (11, None));
    assert_eq!(crate::app::tests::toasts(&h.app), ["SideView is Off"]);
}

/// The terminal dump's first showing on the right sizes its panel to just fit 8 bytes a
/// line: a percent less cuts the line's text. Later, the size set stays, the panel turned off
/// and on again included; line mode keeps the config's.
/// How: 240 columns from 40 %: drawn, the line's whole text shows; a percent less, it doesn't;
/// back, resized by hand to 50 %, the panel off and on; line mode at 40 %
#[test]
fn dump_first_showing_fits_8_bytes() {
    let mut h = terminal_raw_on(240, &[b'a'; 300]);
    let rows = h.draw();
    let fitted = h.app.settings().raw_side.split_percent;
    assert!(fitted < 40, "{fitted}");
    assert_eq!(dump_bytes_per_line(&rows), 8);
    let line = "61 61 61 61 61 61 61 61  aaaaaaaa";
    assert!(shows(&rows, line), "{rows:#?}");
    h.app.settings_mut().raw_side.split_percent = fitted - 1;
    assert!(!shows(&h.draw(), line), "the text column is cut");

    h.app.settings_mut().raw_side.split_percent = 50;
    h.app.settings_mut().raw_side.view = RawSideView::Off;
    h.draw();
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.draw();
    assert_eq!(h.app.settings().raw_side.split_percent, 50);

    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 240, 12, |s| {
        s.raw_side.view = RawSideView::Hex;
    });
    h.draw();
    assert_eq!(h.app.settings().raw_side.split_percent, 40);
}

/// The dump's bytes a line, from the first two offsets drawn (each past a `│`)
fn dump_bytes_per_line(rows: &[String]) -> u64 {
    let offsets: Vec<u64> = rows
        .iter()
        .filter_map(|row| {
            row.split('│').find_map(|part| {
                let digits = part.get(..8)?;
                let hex = digits.chars().all(|c| c.is_ascii_hexdigit());
                (hex && part.get(8..10) == Some("  "))
                    .then(|| u64::from_str_radix(digits, 16).ok())?
            })
        })
        .collect();
    assert!(offsets.len() > 1, "{rows:#?}");
    offsets[1] - offsets[0]
}

/// The big steps (`Ctrl-a <` / `Ctrl-a >`) in terminal mode size the raw panel by the dump's
/// lines: growing, to the first size with 8 more bytes a line; shrinking, to the last size
/// below where a group just fits, no padding left (a percent less shows a group less). By 1 %
/// past the last group, up to 85.
/// How: 240 columns (16 bytes a line), Hex panel at 40 %; grow, a percent less, shrink twice,
/// then grow to 85
#[test]
fn side_big_steps_fit_the_dump_lines() {
    let mut h = terminal_raw_on(240, &[b'a'; 300]);
    past_dump_fit(&mut h);
    let step = |h: &mut Harness, action: Option<KeyBindingAction>| {
        if let Some(action) = action {
            let action = action.to_action(&h.app);
            h.app.update(action);
        }
        let rows = h.draw();
        (
            h.app.settings().raw_side.split_percent,
            dump_bytes_per_line(&rows),
        )
    };
    let set = |h: &mut Harness, percent| h.app.settings_mut().raw_side.split_percent = percent;
    let (start, before) = step(&mut h, None);
    assert_eq!((start, before), (40, 16));

    let (grown, bytes) = step(&mut h, Some(KeyBindingAction::SideGrow5));
    assert_eq!(bytes, before + 8);
    set(&mut h, grown - 1);
    assert_eq!(
        step(&mut h, None).1,
        before,
        "the first size with a group more"
    );
    set(&mut h, grown);
    step(&mut h, None);

    // back to the group less, with no padding: a percent less loses a group
    let (shrunk, bytes) = step(&mut h, Some(KeyBindingAction::SideShrink5));
    assert_eq!(bytes, before);
    assert!(shrunk <= start);
    set(&mut h, shrunk - 1);
    assert_eq!(step(&mut h, None).1, before - 8, "no padding left");
    set(&mut h, shrunk);
    let (_, bytes) = step(&mut h, Some(KeyBindingAction::SideShrink5));
    assert_eq!(bytes, before - 8);

    let mut last = 0;
    for _ in 0..80 {
        last = step(&mut h, Some(KeyBindingAction::SideGrow5)).0;
    }
    assert_eq!(last, 85);
}

/// MAX-189: the raw panel's border is a handle: a drag from it puts it under the pointer,
/// on the right (a column) and at the bottom (a row), in 10..=85 % of the split; the
/// release, or a move with no button (MAX-191), lets go. The pointer over it shows it.
/// In line and terminal mode.
/// How: press on the border, drags, then the border drawn where the pointer is.
#[test]
fn side_handle_drag_resizes_the_raw_panel() {
    use crate::configs::settings::RawSideOrientation;
    use ratatui::style::Modifier;
    let press = |h: &mut Harness, at| mouse_do(h, MouseEventKind::Down(MouseButton::Left), at);
    let drag = |h: &mut Harness, at| {
        mouse_do(h, MouseEventKind::Drag(MouseButton::Left), at);
        h.draw();
        h.app.frame_map().side_handle(SidePanel::Raw).unwrap().area
    };

    for mode in [Mode::Line, Mode::Terminal] {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 100, 30, |s| {
            s.mode = mode;
            s.raw_side.view = RawSideView::Hex;
        });
        h.draw();
        let handle = h
            .app
            .frame_map()
            .side_handle(SidePanel::Raw)
            .expect("a handle");
        let (x, y) = (handle.area.x, handle.area.y + 3);
        assert_eq!(handle.area.width, 1, "{mode:?}");
        press(&mut h, (x, y));
        assert!(h.app.is_side_handle_held(), "{mode:?}");
        for to in [x - 10, x + 7] {
            let area = drag(&mut h, (to, y));
            assert!(area.x.abs_diff(to) <= 1, "{mode:?} {to}: {area:?}");
        }
        // past the range's ends
        drag(&mut h, (0, y));
        assert_eq!(h.app.settings().raw_side.split_percent, 85, "{mode:?}");
        drag(&mut h, (99, y));
        assert_eq!(h.app.settings().raw_side.split_percent, 10, "{mode:?}");
        mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (99, y));
        assert!(!h.app.is_side_handle_held(), "{mode:?}");
        // after the release a drag doesn't move it
        drag(&mut h, (50, y));
        assert_eq!(h.app.settings().raw_side.split_percent, 10, "{mode:?}");
    }

    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 100, 30, |s| {
        s.raw_side.view = RawSideView::Hex;
        s.raw_side.orientation = RawSideOrientation::Bottom;
    });
    h.draw();
    let handle = h.app.frame_map().side_handle(SidePanel::Raw).unwrap().area;
    assert_eq!(handle.height, 1);
    let (x, y) = (handle.x + 5, handle.y);
    press(&mut h, (x, y));
    let area = drag(&mut h, (x, y - 4));
    assert!(area.y.abs_diff(y - 4) <= 1, "{area:?}");
    mouse_do(&mut h, MouseEventKind::Moved, (x, 0));
    assert!(!h.app.is_side_handle_held());

    // the hover
    let area = h.app.frame_map().side_handle(SidePanel::Raw).unwrap().area;
    mouse_do(&mut h, MouseEventKind::Moved, (area.x + 2, area.y));
    h.draw();
    let buffer = h.terminal.backend().buffer();
    assert!(
        buffer[(area.x + 9, area.y)]
            .modifier
            .contains(Modifier::REVERSED)
    );
}

/// MAX-126: in terminal mode with a grid taller than the view (24 rows shown in 11), the
/// copy cursor reaching the view's top row keeps the view; one row further moves the view
/// one row (MAX-143). The live view is panned into the grid, which the in-view check left
/// out: the view jumped to center the cursor.
/// How: copy mode from the remote cursor on the last row, moved up with keys.
#[test]
fn terminal_copy_cursor_on_the_top_row_keeps_the_view() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
        s.mode = Mode::Terminal;
    });
    let bytes: String = (0..40).map(|i| format!("\r\nrow {i:02}")).collect();
    h.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, bytes.as_bytes());
    let before = h.draw();
    let height = h.app.frame_areas().content.height as usize;
    assert!(before[0].starts_with("row 29"), "{before:#?}");

    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    for _ in 0..10 {
        h.app.update(Action::CopyMode(CopyModeAction::MoveUp));
    }
    let rows = h.draw();
    assert_eq!(before[..height], rows[..height]);
    assert_eq!(cursor_cell(&mut h).1, 0);

    h.app.update(Action::CopyMode(CopyModeAction::MoveUp));
    let rows = h.draw();
    assert!(rows[0].starts_with("row 28"), "{rows:#?}");
    assert_eq!(cursor_cell(&mut h).1, 0);
}

/// MAX-126: a double click yanks the word under it, a triple click the whole line, and a
/// drag after a double click extends by words; in terminal mode too.
/// How: quick clicks through the input path (well under the 400 ms limit).
#[test]
fn mouse_double_and_triple_click() {
    let mut h = wrapped_lines();
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "alpha");
    click(&mut h, (x + 1, y));
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), (x + 1, y));
    match mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (x + 1, y)) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "alpha"),
        _ => panic!("expected a yank"),
    }

    let rows = h.draw();
    let (x, y) = cell_of(&rows, "alpha");
    click(&mut h, (x, y));
    click(&mut h, (x, y));
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), (x, y));
    match mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (x, y)) {
        UpdateEffect::CopyToClipboard(text) => {
            assert!(text.starts_with("line "), "{text}");
            assert!(text.ends_with(" alpha beta gamma delta epsilon zeta eta theta"));
        }
        _ => panic!("expected a yank"),
    }

    let rows = h.draw();
    let (x, y) = cell_of(&rows, "alpha");
    click(&mut h, (x, y));
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), (x, y));
    mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), (x + 7, y));
    match mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (x + 7, y)) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "alpha beta"),
        _ => panic!("expected a yank"),
    }

    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
        s.mode = Mode::Terminal;
    });
    let mut bytes = b"\r\n".repeat(20);
    bytes.extend_from_slice(b"first row\r\nsecond row");
    h.app.terminal_mode.process_rx(TextEncoding::Utf8, &bytes);
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "second");
    click(&mut h, (x + 2, y));
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), (x + 2, y));
    match mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (x + 2, y)) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "second"),
        _ => panic!("expected a yank"),
    }
}

/// A click on a byte of the raw panel puts the raw copy cursor on it, ESC bytes included,
/// and a drag there yanks bytes (MAX-113, raw side of MAX-71).
#[test]
fn mouse_click_on_a_raw_byte() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.feed(b"\x1b[32mok\x1b[0m\r\nabc\r\n");
    let rows = h.draw();

    let (x, y) = cell_of(&rows, "6F 6B");
    click(&mut h, (x + 1, y));
    let rows = h.draw();
    assert_eq!(h.app.copy_side(), Some(CopySide::Raw));
    assert_eq!(under_cursor(&mut h, &rows), "6F");

    let (x, y) = cell_of(&rows, "5B 33");
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), (x, y));
    mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), (x + 9, y));
    match mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (x + 9, y)) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "5B 33 32 6D"),
        _ => panic!("expected a yank"),
    }

    // the panel panned by 2 bytes: the click counts them
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.feed(b"\x1b[32mok\x1b[0m and a line far wider than the raw panel\r\n");
    h.draw();
    h.app.update(Action::App(AppAction::SideView(
        crate::inputs::SideViewAction::PanRight(2),
    )));
    let rows = h.draw();
    assert_eq!(h.app.line_mode.line_bytes().pan_x(), 6);
    let (x, y) = cell_of(&rows, "6F 6B");
    click(&mut h, (x, y));
    let rows = h.draw();
    assert_eq!(under_cursor(&mut h, &rows), "6F");
}

/// Terminal mode: in copy mode a click puts the copy cursor on the grid cell; a drag yanks
/// the text.
#[test]
fn mouse_in_terminal_mode() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
        s.mode = Mode::Terminal;
    });
    let mut bytes = b"\r\n".repeat(20);
    bytes.extend_from_slice(b"first row\r\nsecond row");
    h.app.terminal_mode.process_rx(TextEncoding::Utf8, &bytes);
    let rows = h.draw();

    let (x, y) = cell_of(&rows, "second");
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    click(&mut h, (x + 3, y));
    h.draw();
    assert!(h.app.terminal_mode.copy_state().active);
    assert_eq!(cursor_cell(&mut h), (x + 3, y));
    h.app.update(Action::CopyMode(CopyModeAction::Exit));

    let (x, y) = cell_of(&rows, "first");
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), (x, y));
    mouse_do(
        &mut h,
        MouseEventKind::Drag(MouseButton::Left),
        (x + 2, y + 1),
    );
    match mouse_do(
        &mut h,
        MouseEventKind::Up(MouseButton::Left),
        (x + 2, y + 1),
    ) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "first row\nsec"),
        _ => panic!("expected a yank"),
    }
}

/// A click in the history while searching leaves the search for copy mode there; a click
/// below the history does nothing. MAX-215: the search runs in copy mode, which the click
/// keeps.
#[test]
fn mouse_click_while_searching_and_off_the_history() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 60, 12);
    h.feed(b"one\r\ntwo\r\n");
    search(&mut h, "two");
    let rows = h.draw();

    let (x, y) = cell_of(&rows, "one");
    let below = (x, y + 3);
    click(&mut h, below);
    assert!(h.app.is_search_active());

    click(&mut h, (x + 1, y));
    assert!(!h.app.is_search_active());
    assert!(h.app.line_mode.copy_state().active);
    h.draw();
    assert_eq!(cursor_cell(&mut h), (x + 1, y));
}

/// A click in a copy view the keys moved keeps that view, and in truncate mode the pan
/// counts: the cursor lands on the char shown under the click.
#[test]
fn mouse_click_keeps_the_copy_view_and_counts_the_pan() {
    let mut h = wrapped_lines();
    h.draw();
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    for _ in 0..8 {
        h.app.update(Action::CopyMode(CopyModeAction::MoveUp));
    }
    let centered = h.draw();
    let height = h.app.frame_areas().content.height as usize;
    let (x, y) = cell_of(&centered, "delta");
    click(&mut h, (x, y));
    let after = h.draw();
    assert_eq!(centered[..height], after[..height]);
    assert_eq!(cursor_cell(&mut h), (x, y));

    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 30, 8);
    h.app.settings_mut().line_mode.wrap_mode = crate::configs::WrapMode::Truncate;
    h.feed(b"0123456789abcdefghijklmnopqrstuvwxyz ABCDEFGHIJ\r\n");
    h.draw();
    h.scroll(HistoryAction::PanRight(10));
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "uvw");
    click(&mut h, (x + 1, y));
    h.draw();
    assert_eq!(h.app.line_mode.copy_state().cursor.char_idx, 31);
    assert_eq!(cursor_cell(&mut h), (x + 1, y));
}

/// 100 lines `line 00` to `line 99` in `mode`, drawn on a 40x12 screen, and the history's
/// height
fn numbered_lines(mode: Mode) -> (Harness, usize) {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 40, 12, |s| s.mode = mode);
    let lines: Vec<String> = (0..100).map(|i| format!("line {i:02}")).collect();
    match mode {
        Mode::Line => lines
            .iter()
            .for_each(|line| h.feed(format!("{line}\r\n").as_bytes())),
        Mode::Terminal => h
            .app
            .terminal_mode
            .process_rx(TextEncoding::Utf8, lines.join("\r\n").as_bytes()),
    }
    h.draw();
    let height = h.app.frame_areas().content.height as usize;
    (h, height)
}

/// Applies a copy action and draws: the number of the history's top line
fn copy_top(h: &mut Harness, action: CopyModeAction, height: usize) -> usize {
    h.app.update(Action::CopyMode(action));
    let rows = h.draw();
    first_number(&rows[..height], "line ")
}

/// MAX-143: in copy mode the view follows a cursor step by the fewest rows, in both modes:
/// a step out of the view moves it one row, a jump to the top or the bottom shows that end,
/// and a click leaves it where it is.
/// How: 100 numbered lines; from the live view, Up to the top row then once more, `gg`,
/// Down to the bottom row then once more, `G`, then a click.
#[test]
fn copy_view_follows_a_step_by_one_row() {
    for mode in [Mode::Line, Mode::Terminal] {
        let (mut h, height) = numbered_lines(mode);
        let live = 100 - height;
        assert_eq!(copy_top(&mut h, CopyModeAction::Enter, height), live);
        for _ in 1..height {
            assert_eq!(
                copy_top(&mut h, CopyModeAction::MoveUp, height),
                live,
                "{mode:?}"
            );
        }
        assert_eq!(cursor_cell(&mut h).1, 0);
        assert_eq!(copy_top(&mut h, CopyModeAction::MoveUp, height), live - 1);
        assert_eq!(cursor_cell(&mut h).1, 0, "{mode:?}");

        assert_eq!(copy_top(&mut h, CopyModeAction::JumpToTop, height), 0);
        for _ in 1..height {
            assert_eq!(
                copy_top(&mut h, CopyModeAction::MoveDown, height),
                0,
                "{mode:?}"
            );
        }
        assert_eq!(
            copy_top(&mut h, CopyModeAction::MoveDown, height),
            1,
            "{mode:?}"
        );
        assert_eq!(cursor_cell(&mut h).1 as usize, height - 1);

        assert_eq!(copy_top(&mut h, CopyModeAction::JumpToBottom, height), live);
        for _ in 0..3 {
            copy_top(&mut h, CopyModeAction::MoveUp, height);
        }
        let before = h.draw();
        let (x, y) = cell_of(&before, "line 90");
        click(&mut h, (x + 5, y));
        let after = h.draw();
        assert_eq!(before[..height], after[..height], "{mode:?}");
        assert_eq!(cursor_cell(&mut h), (x + 5, y));
    }
}

/// MAX-143: a cursor out of the view (the view scrolled away from it) is brought back
/// centered by the next move, in both modes.
/// How: 100 numbered lines, copy mode, Up to line 69, the history scrolled to the top,
/// then Up: the cursor (line 68) is on the middle row.
#[test]
fn copy_move_out_of_view_centers() {
    for mode in [Mode::Line, Mode::Terminal] {
        let (mut h, height) = numbered_lines(mode);
        h.app.update(Action::CopyMode(CopyModeAction::Enter));
        for _ in 0..30 {
            copy_top(&mut h, CopyModeAction::MoveUp, height);
        }
        h.scroll(HistoryAction::ScrollToTop);
        h.draw();
        let top = copy_top(&mut h, CopyModeAction::MoveUp, height);
        assert_eq!(top, 68 - height / 2, "{mode:?}");
        assert_eq!(cursor_cell(&mut h).1 as usize, height / 2);
    }
}

/// MAX-143: copy mode entered from a scrolled view puts the cursor at the start of the
/// view's bottom row, and the view doesn't move, in both modes; a wrapped entry's
/// continuation row too. A step then follows from there.
/// How: 100 numbered lines scrolled to the top, then wrapped lines with timestamps
/// scrolled up one row; Enter, then Up.
#[test]
fn copy_mode_from_a_scrolled_view_starts_on_its_bottom_row() {
    for mode in [Mode::Line, Mode::Terminal] {
        let (mut h, height) = numbered_lines(mode);
        h.scroll(HistoryAction::ScrollToTop);
        let before = h.draw();
        h.app.update(Action::CopyMode(CopyModeAction::Enter));
        let rows = h.draw();
        assert_eq!(before[..height], rows[..height], "{mode:?}");
        let bottom = cell_of(&rows, &format!("line {:02}", height - 1));
        assert_eq!(cursor_cell(&mut h), bottom, "{mode:?}");
        assert_eq!(copy_top(&mut h, CopyModeAction::MoveUp, height), 0);
        assert_eq!(cursor_cell(&mut h).1 as usize, height - 2, "{mode:?}");
    }

    let mut h = wrapped_lines();
    h.draw();
    h.scroll(HistoryAction::ScrollUp(1));
    let before = h.draw();
    let height = h.app.frame_areas().content.height as usize;
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    let rows = h.draw();
    assert_eq!(before[..height], rows[..height]);
    assert_eq!(cursor_cell(&mut h).1 as usize, height - 1, "{rows:#?}");
    assert!(h.app.line_mode.copy_state().cursor.char_idx > 0);
}

/// The copy cursor and the selection's anchor, in the current mode
fn copy_spot(h: &Harness) -> (LogicalPosition, Option<LogicalPosition>) {
    let state = match h.app.settings().mode {
        Mode::Line => h.app.line_mode.copy_state(),
        Mode::Terminal => h.app.terminal_mode.copy_state(),
    };
    (state.cursor, state.selection_anchor)
}

/// MAX-143: in copy mode the wheel, the scrollbar (arrow, track, thumb), `ctrl-y` /
/// `ctrl-e`, `shift-home` / `shift-end` and prefix + up move the view only: the cursor and
/// the selection stay. The next move brings the view back, centered on the cursor, and a
/// click still moves the cursor without moving the view; in both modes.
/// How: 100 numbered lines, a selection from line 94 to 92, each scroll through the input
/// path, the scroll offset and the copy cursor after each.
#[test]
fn copy_mode_scrolls_leave_the_cursor() {
    use crossterm::event::KeyCode::{Char, End, Home, Up};
    let (ctrl, shift) = (KeyModifiers::CONTROL, KeyModifiers::SHIFT);
    for mode in [Mode::Line, Mode::Terminal] {
        let (mut h, height) = numbered_lines(mode);
        let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
        copy(&mut h, CopyModeAction::Enter);
        for _ in 0..5 {
            copy(&mut h, CopyModeAction::MoveUp);
        }
        copy(&mut h, CopyModeAction::Select);
        copy(&mut h, CopyModeAction::MoveUp);
        copy(&mut h, CopyModeAction::MoveUp);
        h.draw();
        let spot = copy_spot(&h);
        let offset = |h: &mut Harness| {
            h.draw();
            h.app.scroll_status().offset_from_bottom
        };
        let start = offset(&mut h);
        let max = h.app.scroll_status().max_scroll;
        let text = (5, 2);
        let bar = h.app.frame_map().scrollbar.expect("a scrollbar");
        let (x, top) = (bar.area.x, bar.area.y);

        mouse_do(&mut h, MouseEventKind::ScrollUp, text);
        assert_eq!(offset(&mut h), start + 3, "{mode:?} wheel");
        key_do(&mut h, Char('y'), ctrl);
        assert_eq!(offset(&mut h), start + 4, "{mode:?} ctrl-y");
        key_do(&mut h, Char('e'), ctrl);
        assert_eq!(offset(&mut h), start + 3, "{mode:?} ctrl-e");
        click(&mut h, (x, top));
        assert_eq!(offset(&mut h), start + 4, "{mode:?} ▲");
        key_do(&mut h, Home, shift);
        assert_eq!(offset(&mut h), max, "{mode:?} shift-home");
        key_do(&mut h, End, shift);
        assert_eq!(offset(&mut h), 0, "{mode:?} shift-end");
        key_do(&mut h, Char('a'), ctrl);
        key_do(&mut h, Up, KeyModifiers::NONE);
        assert_eq!(offset(&mut h), 1, "{mode:?} prefix up");
        // the prefix stays for more scroll keys, and takes no click
        h.app.update(Action::App(AppAction::SetPrefix(false)));
        click(&mut h, (x, top + 1));
        assert_eq!(offset(&mut h), max, "{mode:?} track top");
        let (first, _) = h.app.frame_map().scrollbar.unwrap().thumb();
        let thumb = (x, top + 1 + first as u16);
        mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), thumb);
        mouse_do(
            &mut h,
            MouseEventKind::Drag(MouseButton::Left),
            (x, top + 3),
        );
        mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (x, top + 3));
        let dragged = offset(&mut h);
        assert!(
            dragged < max && dragged > start + 10,
            "{mode:?} thumb {dragged}"
        );
        assert_eq!(copy_spot(&h), spot, "{mode:?}");
        assert!(h.app.is_copy_mode_active());

        // the cursor (line 92) is out of view: `j` brings it back on the middle row
        key_do(&mut h, Char('j'), KeyModifiers::NONE);
        let rows = h.draw();
        assert_eq!(first_number(&rows[..height], "line "), 93 - height / 2);
        assert_eq!(cursor_cell(&mut h).1 as usize, height / 2, "{mode:?}");

        let (x, y) = cell_of(&rows, "line 90");
        click(&mut h, (x + 5, y));
        assert_eq!(h.draw()[..height], rows[..height], "{mode:?} click");
        assert_eq!(cursor_cell(&mut h), (x + 5, y));
    }
}

/// MAX-143: a search confirmed into copy mode brings the view back to the match, centered,
/// when it was scrolled away from it during the search; in both modes.
/// How: 100 numbered lines, search "line 50", scroll to the top, Enter.
#[test]
fn copy_mode_from_search_centers_a_scrolled_away_match() {
    for mode in [Mode::Line, Mode::Terminal] {
        let (mut h, height) = numbered_lines(mode);
        search(&mut h, "line 50");
        h.draw();
        h.scroll(HistoryAction::ScrollToTop);
        let rows = h.draw();
        assert_eq!(first_number(&rows[..height], "line "), 0, "{mode:?}");
        h.app.update(Action::Search(SearchModeAction::Confirm));
        let rows = h.draw();
        // the kept bar takes the view's last row (MAX-218), the match on its middle row
        let middle = (height - 1) / 2;
        assert_eq!(first_number(&rows[..height], "line "), 50 - middle);
        assert_eq!(cursor_cell(&mut h).1 as usize, middle, "{mode:?}");
    }
}

/// MAX-143: with entries taller than the view, a step brings the cursor's row into view by
/// the fewest rows, not its whole entry.
/// How: tall Hex entries, copy mode on the last one (`F`), Up to `E`'s first row (above the
/// view): it is the top row; Down back to `F`'s first row (below it): the bottom row.
#[test]
fn copy_step_with_tall_entries_shows_the_cursor_row() {
    let mut h = tall_hex_lines();
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    h.draw();
    h.app.update(Action::CopyMode(CopyModeAction::MoveUp));
    let rows = h.draw();
    assert_eq!(cursor_cell(&mut h).1, 0, "{rows:#?}");
    assert!(rows[0].contains("45 45"), "{rows:#?}");
    h.app.update(Action::CopyMode(CopyModeAction::MoveDown));
    let rows = h.draw();
    let height = h.app.frame_areas().content.height;
    assert_eq!(cursor_cell(&mut h).1, height - 1, "{rows:#?}");
    assert!(rows[height as usize - 1].contains("5A 5A"), "{rows:#?}");
}

/// A key through the input path, applied
fn key_do(h: &mut Harness, code: crossterm::event::KeyCode, mods: KeyModifiers) -> UpdateEffect {
    let event = Event::Key(crossterm::event::KeyEvent::new(code, mods));
    let action = crate::inputs::handle_event(event, &h.app);
    h.app.update(action)
}

/// MAX-129: Ctrl-C goes to the device. In terminal mode it is sent as ^C; in line mode it
/// clears what is typed first, then sends ^C with a toast. It no longer quits.
/// How: Ctrl-C through the default keymap in each mode, with and without typed text.
#[test]
fn ctrl_c_goes_to_the_device() {
    use crossterm::event::KeyCode::Char;
    let ctrl = KeyModifiers::CONTROL;
    let sent_etx =
        |effect: &UpdateEffect| matches!(effect, UpdateEffect::Transmit(b) if b == &[0x03]);

    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 24, |s| {
        s.mode = Mode::Terminal;
    });
    assert!(sent_etx(&key_do(&mut h, Char('c'), ctrl)));
    assert!(h.app.overlay().is_none());

    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    for ch in "ls".chars() {
        key_do(&mut h, Char(ch), KeyModifiers::NONE);
    }
    assert_eq!(h.app.line_mode.input().value(), "ls");
    assert!(matches!(
        key_do(&mut h, Char('c'), ctrl),
        UpdateEffect::None
    ));
    assert_eq!(h.app.line_mode.input().value(), "");
    assert!(h.app.notifications.active_toasts().is_empty());

    assert!(sent_etx(&key_do(&mut h, Char('c'), ctrl)));
    let toasts = h.app.notifications.active_toasts();
    assert!(toasts.iter().any(|t| t.message == "^C sent"));
    assert!(h.app.overlay().is_none());
}

/// MAX-274: the quit key leaves from anywhere, three presses at most: over a popup that closes
/// (the help, its filter typed in, the settings, a text field, the command line) it closes it,
/// then asks, then quits; over an alert that doesn't close, and where the keys aren't a popup's
/// (the history, the search bar, copy mode, a mark waiting for its letter, the prefix), it
/// asks at once. After the prefix, `q` asks too.
/// How: each context set up on a fresh app through the default keymap, then Ctrl-q until it
/// quits.
#[test]
fn quit_key_quits_from_anywhere() {
    use crossterm::event::KeyCode::Char;
    let ctrl = KeyModifiers::CONTROL;
    let none = KeyModifiers::NONE;
    let open = |h: &mut Harness, overlay| {
        h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
    };
    // what puts the keys in a context, from a fresh app, and whether that's a popup it closes
    type Setup = Box<dyn Fn(&mut Harness)>;
    let contexts: Vec<(&str, bool, Setup)> = vec![
        ("the history", false, Box::new(|_: &mut Harness| {})),
        (
            "help",
            true,
            Box::new(move |h: &mut Harness| open(h, Overlay::Help(HelpDialog::new()))),
        ),
        (
            "help filter",
            true,
            Box::new(move |h: &mut Harness| {
                open(h, Overlay::Help(HelpDialog::new()));
                key_do(h, Char('/'), KeyModifiers::NONE);
                key_do(h, Char('x'), KeyModifiers::NONE);
            }),
        ),
        (
            "settings",
            true,
            Box::new(move |h: &mut Harness| open(h, Overlay::Settings(SettingsDialog::new()))),
        ),
        (
            "text field",
            true,
            Box::new(move |h: &mut Harness| {
                let file = FilePathDialog::new(Stream::Text, "log.txt".into());
                open(h, Overlay::FilePath(file));
            }),
        ),
        (
            "command line",
            true,
            Box::new(|h: &mut Harness| {
                key_do(h, Char('a'), KeyModifiers::CONTROL);
                key_do(h, Char(':'), KeyModifiers::NONE);
                key_do(h, Char('s'), KeyModifiers::NONE);
            }),
        ),
        (
            "no device alert",
            false,
            Box::new(move |h: &mut Harness| open(h, Overlay::NoDevice)),
        ),
        (
            "search",
            false,
            Box::new(|h: &mut Harness| {
                key_do(h, Char('a'), KeyModifiers::CONTROL);
                key_do(h, Char('/'), KeyModifiers::NONE);
            }),
        ),
        (
            "copy mode",
            false,
            Box::new(|h: &mut Harness| {
                h.app.update(Action::CopyMode(CopyModeAction::Enter));
            }),
        ),
        (
            "mark",
            false,
            Box::new(|h: &mut Harness| {
                h.app.update(Action::CopyMode(CopyModeAction::Enter));
                key_do(h, Char(','), KeyModifiers::NONE);
                assert!(h.app.pending_mark().is_some());
            }),
        ),
        (
            "prefix",
            false,
            Box::new(|h: &mut Harness| {
                key_do(h, Char('a'), KeyModifiers::CONTROL);
            }),
        ),
    ];
    for (name, popup, setup) in contexts {
        let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
        h.feed(b"one\r\n");
        setup(&mut h);
        h.draw();
        if popup {
            assert!(
                !matches!(key_do(&mut h, Char('q'), ctrl), UpdateEffect::Quit),
                "{name}"
            );
            assert!(h.app.overlay().is_none(), "{name}");
        }
        assert!(
            !matches!(key_do(&mut h, Char('q'), ctrl), UpdateEffect::Quit),
            "{name}"
        );
        assert!(
            matches!(h.app.overlay(), Some(Overlay::ConfirmQuit)),
            "{name}"
        );
        assert!(
            matches!(key_do(&mut h, Char('q'), ctrl), UpdateEffect::Quit),
            "{name}"
        );
    }

    // the prefixed quit key asks too, in the search bar as elsewhere
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    key_do(&mut h, Char('a'), ctrl);
    key_do(&mut h, Char('/'), none);
    key_do(&mut h, Char('a'), ctrl);
    key_do(&mut h, Char('q'), none);
    assert!(matches!(h.app.overlay(), Some(Overlay::ConfirmQuit)));
}

/// MAX-125: quitting asks first, by key or by mouse: Esc or `n` cancels; Enter, `y`, the
/// quit key again or a click on Quit quits.
/// How: Ctrl-Q through the default keymap, answered each way.
#[test]
fn quit_asks_first() {
    use crossterm::event::KeyCode::{Char, Enter, Esc};
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let ctrl = KeyModifiers::CONTROL;
    let none = KeyModifiers::NONE;
    let is_quit = |effect| matches!(effect, UpdateEffect::Quit);

    assert!(!is_quit(key_do(&mut h, Char('q'), ctrl)));
    assert!(matches!(h.app.overlay(), Some(Overlay::ConfirmQuit)));
    assert!(!is_quit(key_do(&mut h, Esc, none)));
    assert!(h.app.overlay().is_none());

    key_do(&mut h, Char('q'), ctrl);
    assert!(!is_quit(key_do(&mut h, Char('n'), none)));
    assert!(h.app.overlay().is_none());

    for answer in [(Enter, none), (Char('y'), none), (Char('q'), ctrl)] {
        key_do(&mut h, Char('q'), ctrl);
        assert!(is_quit(key_do(&mut h, answer.0, answer.1)), "{answer:?}");
    }

    key_do(&mut h, Char('q'), ctrl);
    let rows = h.draw();
    assert!(rows.iter().any(|row| row.contains("Quit maxicom?")));
    let effect = mouse_do(
        &mut h,
        MouseEventKind::Down(MouseButton::Left),
        cell_of(&rows, "Quit ·"),
    );
    assert!(is_quit(effect));
}

/// MAX-130: a right-click opens the action menu at the pointer, moved back inside the
/// screen at its corner; a click or Enter runs a row as its key would ("Quit…" asks
/// first), and with another popup open a right-click does nothing. Its rows start right
/// after the left border, their keys short: `^A z`, not `Ctrl-a z`.
/// How: right-clicks in the history and at the bottom-right corner.
#[test]
fn right_click_menu() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let right_click = |h: &mut Harness, at| {
        mouse_do(h, MouseEventKind::Down(MouseButton::Right), at);
        h.draw()
    };

    let rows = right_click(&mut h, (10, 3));
    assert!(matches!(h.app.overlay(), Some(Overlay::ActionMenu(_))));
    assert_eq!(cell_of(&rows, "┌ Menu"), (10, 3));
    // the first row is selected, and shows its key
    assert!(rows[4].contains("│▶ Help"), "{:?}", rows[4]);
    assert!(rows[4].contains("^A z"), "{:?}", rows[4]);
    assert!(!has(&rows, "Ctrl-a"), "{rows:#?}");
    click(&mut h, cell_of(&rows, "Settings"));
    assert!(matches!(h.app.overlay(), Some(Overlay::Settings(_))));

    right_click(&mut h, (10, 3));
    assert!(matches!(h.app.overlay(), Some(Overlay::Settings(_))));
    h.app.close_overlay();

    right_click(&mut h, (10, 3));
    h.app.update(Action::Overlay(DialogAction::Confirm));
    assert!(matches!(h.app.overlay(), Some(Overlay::Help(_))));
    h.app.close_overlay();

    let rows = right_click(&mut h, (79, 23));
    let area = h.app.frame_map().popup.unwrap();
    assert_eq!((area.right(), area.bottom()), (80, 24));
    click(&mut h, cell_of(&rows, "Quit…"));
    assert!(matches!(h.app.overlay(), Some(Overlay::ConfirmQuit)));
}

/// MAX-230: a right click on a side panel puts its "Close" row first in the menu, selected:
/// "Close raw panel" turns the raw view off, "Close plot" the plot; on the history the menu
/// starts with Help, as before. MAX-235: the mode switch is on the history's menu only, not
/// on a panel's. In line and terminal mode.
/// How: the raw panel on the right and the plot at the bottom of 100x30; right clicks on
/// the history, the raw panel (Enter), the plot (a click on the row).
#[test]
fn right_click_closes_a_panel() {
    for mode in [Mode::Line, Mode::Terminal] {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 100, 30, |s| {
            s.mode = mode;
            s.raw_side.view = RawSideView::Hex;
        });
        h.app.set_plots(crate::configs::plots::tests::demo_plots());
        h.app.show_plot(Some("key-value"));
        h.app.notifications.dismiss_all();
        h.draw();
        let areas = h.app.frame_areas();
        let (raw, plot) = (areas.raw_side.unwrap(), areas.plot.unwrap());
        let right_click = |h: &mut Harness, at| {
            mouse_do(h, MouseEventKind::Down(MouseButton::Right), at);
            h.draw()
        };
        // the selected row, the menu's first
        let selected = |rows: &[String]| {
            rows.iter()
                .find(|row| row.contains("│▶ "))
                .cloned()
                .unwrap_or_default()
        };

        let rows = right_click(&mut h, (5, 3));
        assert!(selected(&rows).contains("│▶ Help"), "{mode:?}\n{rows:#?}");
        assert!(!has(&rows, "Close"), "{mode:?}\n{rows:#?}");
        assert!(has(&rows, "Switch to "), "{mode:?}\n{rows:#?}");
        h.app.close_overlay();

        let on_raw = (raw.x + 5, raw.y + 2);
        let rows = right_click(&mut h, on_raw);
        assert!(
            selected(&rows).contains("▶ Close raw panel"),
            "{mode:?}\n{rows:#?}"
        );
        assert!(!has(&rows, "Switch to "), "{mode:?}\n{rows:#?}");
        h.app.update(Action::Overlay(DialogAction::Confirm));
        assert_eq!(h.app.settings().raw_side.view, RawSideView::Off, "{mode:?}");
        assert!(h.app.plot().is_some(), "{mode:?}");
        h.draw();

        let on_plot = (plot.x + 20, plot.y + 3);
        let rows = right_click(&mut h, on_plot);
        assert!(
            selected(&rows).contains("▶ Close plot"),
            "{mode:?}\n{rows:#?}"
        );
        assert!(!has(&rows, "Switch to "), "{mode:?}\n{rows:#?}");
        click(&mut h, cell_of(&rows, "Close plot"));
        assert!(h.app.plot().is_none(), "{mode:?}");
    }
}

/// MAX-132: in terminal mode the menu has "Terminal size", which opens the resize popup on
/// the grid's size, as its key does.
/// How: a right-click in terminal mode, a click on the row.
#[test]
fn right_click_menu_opens_the_resize_popup() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 30, |s| {
        s.mode = Mode::Terminal;
    });
    h.draw();
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Right), (10, 3));
    let rows = h.draw();
    click(&mut h, cell_of(&rows, "Terminal size"));
    let (grid_rows, grid_cols) = h.app.terminal_mode.get_vt100_size();
    match h.app.overlay() {
        Some(Overlay::TerminalSize(d)) => {
            assert_eq!(d.rows_input.value(), grid_rows.to_string());
            assert_eq!(d.cols_input.value(), grid_cols.to_string());
        }
        _ => panic!("no resize popup"),
    }
}

/// MAX-260: the right-click menu has no mode switch when the other mode is disabled, and
/// has it when none is.
/// How: terminal mode with line disabled, a right-click; then none disabled, again
#[test]
fn right_click_menu_hides_a_disabled_mode() {
    use crate::configs::settings::DisabledMode;
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 30, |s| {
        s.mode = Mode::Terminal;
        s.disabled_mode = DisabledMode::Line;
    });
    h.draw();
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Right), (10, 3));
    let rows = h.draw();
    assert!(shows(&rows, "Search"), "{rows:#?}");
    assert!(!shows(&rows, "Switch to LINE"), "{rows:#?}");

    h.app.update(Action::Overlay(DialogAction::Close));
    h.app.settings_mut().disabled_mode = DisabledMode::None;
    h.draw();
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Right), (10, 3));
    assert!(shows(&h.draw(), "Switch to LINE"));
}

/// MAX-133: the settings popup has a "Terminal Mode" section with the size mode; its key
/// `S` and a click cycle it (auto, grow only, match view, fixed cols, fixed) and the grid
/// follows at once. Match View warns it can cut lines (MAX-282). `auto`, the default, is the
/// view's size in a window of its configured 80 columns: the scrollbar's column counted, no
/// pan by one column (MAX-282).
/// How: terminal mode at 80x24, the grid on a 100-column screen first; the popup, `S` (grow
/// only), a click (match view and its warning), a click (fixed cols: 80 columns).
#[test]
fn settings_popup_size_mode() {
    use crate::configs::TerminalDimensionMode::{FixedCols, GrowOnly, MatchView};
    use crossterm::event::KeyCode::Char;
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 100, 24, |s| {
        s.mode = Mode::Terminal;
    });
    h.draw();
    assert_eq!(h.app.terminal_mode.get_vt100_size().1, 99);
    h.terminal.backend_mut().resize(80, 24);
    h.draw();
    // the view is a column narrower than the screen: the scrollbar's
    assert_eq!(h.app.terminal_mode.get_vt100_size().1, 79);

    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Settings(
            SettingsDialog::new(),
        ))));
    let rows = h.draw();
    assert!(rows.iter().any(|row| row.contains("Terminal Mode")));
    let size_mode = cell_of(&rows, "Size Mode");
    assert!(rows[size_mode.1 as usize].contains("Auto"));

    key_do(&mut h, Char('s'), KeyModifiers::NONE);
    let rows = h.draw();
    assert_eq!(h.app.settings().terminal_mode.dimension_mode, GrowOnly);
    assert!(rows[size_mode.1 as usize].contains("Grow Only"));
    assert_eq!(h.app.terminal_mode.get_vt100_size().1, 79);

    click(&mut h, size_mode);
    let rows = h.draw();
    assert_eq!(h.app.settings().terminal_mode.dimension_mode, MatchView);
    assert!(rows[size_mode.1 as usize].contains("Match View"));
    let toast = h.app.notifications.active_toasts().last().unwrap();
    assert_eq!(toast.level, ToastLevel::Warn);
    assert!(toast.message.contains("can be cut"), "{}", toast.message);

    click(&mut h, size_mode);
    h.draw();
    assert_eq!(h.app.settings().terminal_mode.dimension_mode, FixedCols);
    assert_eq!(h.app.terminal_mode.get_vt100_size().1, 80);
    assert!(matches!(h.app.overlay(), Some(Overlay::Settings(_))));
}

/// MAX-282: `auto`'s smallest width is its 80 configured columns of window, the history's
/// frame counted: 78 columns beside the two borders (the scrollbar in the right one), 79
/// beside the scrollbar's own column without borders. In a narrower window the screen keeps
/// that width, wider it is the view.
/// How: a 60-column window with and without borders, then 120 columns.
#[test]
fn auto_smallest_width_counts_the_frame() {
    for (borders, smallest) in [(true, 78), (false, 79)] {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 60, 24, |s| {
            s.mode = Mode::Terminal;
            s.ui.show_borders = borders;
        });
        h.draw();
        assert_eq!(
            h.app.terminal_mode.get_vt100_size().1,
            smallest,
            "{borders}"
        );
        h.terminal.backend_mut().resize(120, 24);
        h.draw();
        let view = h.app.frame_areas().content.width;
        assert_eq!(h.app.terminal_mode.get_vt100_size().1, view, "{borders}");
    }
}

/// MAX-282: panned past the grid's width to a history line kept from a wider screen, the
/// shorter rows beside it are blank there, as they were on that screen; the outside of a
/// screen smaller than the view still shows the fill char.
/// How: a 180-char line and 30 short ones in a 200-column window, then 100 columns, the view
/// at the top and panned to the end; then `fixed` 24x80 in the 100-column window
#[test]
fn panned_past_the_grid_is_blank() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 200, 20, |s| {
        s.mode = Mode::Terminal;
        s.ui.show_borders = false;
    });
    h.draw();
    let mut bytes = format!("W {} END\r\n", "w".repeat(174));
    bytes.extend((0..30).map(|i| format!("short {i}\r\n")));
    h.app.feed_rx(bytes.as_bytes());
    h.draw();
    h.terminal.backend_mut().resize(100, 20);
    h.draw();
    h.scroll(HistoryAction::ScrollToTop);
    h.draw();
    h.scroll(HistoryAction::PanRight(200));
    let rows = h.draw();
    assert!(rows[0].contains(" END"), "{rows:#?}");
    assert!(rows.iter().all(|row| !row.contains('░')), "{rows:#?}");

    h.app.settings_mut().terminal_mode.dimension_mode =
        crate::configs::TerminalDimensionMode::Fixed;
    h.scroll(HistoryAction::ScrollToBottom);
    let rows = h.draw();
    assert_eq!(h.app.terminal_mode.get_vt100_size().1, 80);
    // past the 80 columns, before the scrollbar
    assert!(
        rows[0].trim_end_matches(['▲', '│']).ends_with("░░"),
        "{rows:#?}"
    );
}

/// MAX-163: `P` in the settings popup cycles `prefix_place` (inset, border, none) and the
/// row shows it; a click on the row cycles it too.
#[test]
fn settings_popup_prefix_place() {
    use crate::configs::settings::PrefixPlace::{Border, Inset, None};
    use crossterm::event::KeyCode::Char;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 30);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Settings(
            SettingsDialog::new(),
        ))));
    let rows = h.draw();
    let place = cell_of(&rows, "Prefix Place");
    assert!(rows[place.1 as usize].contains("Inset"), "{rows:#?}");

    key_do(&mut h, Char('p'), KeyModifiers::NONE);
    let rows = h.draw();
    assert_eq!(h.app.settings().line_mode.prefix_place, Border);
    assert!(rows[place.1 as usize].contains("Border"), "{rows:#?}");

    click(&mut h, place);
    assert_eq!(h.app.settings().line_mode.prefix_place, None);
    key_do(&mut h, Char('P'), KeyModifiers::NONE);
    assert_eq!(h.app.settings().line_mode.prefix_place, Inset);
}

/// MAX-130: in terminal mode a right-click on the grid opens the menu only while the
/// remote hasn't asked for the mouse (a shell); once it has (DECSET 1000, as htop or vim
/// do), the right-click is reported to it and no menu opens, while one on the status bar
/// still opens it.
/// How: right-clicks before and after the remote turns mouse reporting on.
#[test]
fn right_click_goes_to_a_remote_using_the_mouse() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 30, |s| {
        s.mode = Mode::Terminal;
    });
    let feed = |h: &mut Harness, bytes: &[u8]| {
        h.app.terminal_mode.process_rx(TextEncoding::Utf8, bytes);
        h.draw();
    };
    let right = MouseEventKind::Down(MouseButton::Right);
    feed(&mut h, b"$ ");
    let area = h.app.frame_areas().content;
    let grid = (area.x + 4, area.y + 2);

    mouse_do(&mut h, right, grid);
    assert!(matches!(h.app.overlay(), Some(Overlay::ActionMenu(_))));
    h.app.close_overlay();

    feed(&mut h, b"\x1b[?1000h\x1b[?1006h");
    match mouse_do(&mut h, right, grid) {
        UpdateEffect::Transmit(bytes) => assert_eq!(bytes, b"\x1b[<2;5;3M"),
        _ => panic!("expected a report to the remote"),
    }
    assert!(h.app.overlay().is_none());

    // the status bar, the last row
    mouse_do(&mut h, right, (2, 29));
    assert!(matches!(h.app.overlay(), Some(Overlay::ActionMenu(_))));
}

/// Drags over `len` chars from the cell of `text`, the release yanks them
fn yank(h: &mut Harness, text: &str, len: u16) {
    let rows = h.draw();
    let (x, y) = cell_of(&rows, text);
    mouse_do(h, MouseEventKind::Down(MouseButton::Left), (x, y));
    mouse_do(h, MouseEventKind::Drag(MouseButton::Left), (x + len - 1, y));
    let release = mouse_do(h, MouseEventKind::Up(MouseButton::Left), (x + len - 1, y));
    assert!(matches!(release, UpdateEffect::CopyToClipboard(_)));
}

/// MAX-144: in line mode a right-click on the TX input pastes the last yank into it, from
/// copy mode too (which it leaves, like a click there); before any yank, and elsewhere,
/// it opens the menu.
/// How: a right-click on the input before a yank, after one, in copy mode; one in the
/// history.
#[test]
fn right_click_pastes_into_the_prompt() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.feed(b"alpha beta\r\n");
    h.draw();
    let right = MouseEventKind::Down(MouseButton::Right);
    let area = h.app.frame_map().prompt.unwrap().text_area;
    let prompt = (area.x + 2, area.y);

    mouse_do(&mut h, right, prompt);
    assert!(matches!(h.app.overlay(), Some(Overlay::ActionMenu(_))));
    h.app.close_overlay();

    yank(&mut h, "alpha", 5);
    h.draw();
    assert!(matches!(
        mouse_do(&mut h, right, prompt),
        UpdateEffect::None
    ));
    assert!(h.app.overlay().is_none());
    assert_eq!(h.app.line_mode.input().value(), "alpha");

    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    h.draw();
    mouse_do(&mut h, right, prompt);
    assert!(!h.app.line_mode.copy_state().active);
    assert_eq!(h.app.line_mode.input().value(), "alphaalpha");

    let rows = h.draw();
    mouse_do(&mut h, right, cell_of(&rows, "beta"));
    assert!(matches!(h.app.overlay(), Some(Overlay::ActionMenu(_))));
}

/// MAX-212: a middle click pastes the last yank anywhere outside a popup: into the input in
/// line mode (from the history too), to the remote in terminal mode. Before a yank, or over
/// a popup, or with `middle_click_paste` off, it does nothing; a remote using the mouse gets
/// the click instead.
/// How: line mode, a middle click before and after yanking "alpha", one over the
/// right-click menu, one with the setting off; terminal mode, one on a row that isn't the cursor's, then with mouse reports on.
#[test]
fn middle_click_pastes() {
    let middle = MouseEventKind::Down(MouseButton::Middle);
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.feed(b"alpha beta\r\n");
    let rows = h.draw();
    let beta = cell_of(&rows, "beta");
    mouse_do(&mut h, middle, beta);
    assert_eq!(h.app.line_mode.input().value(), "");

    yank(&mut h, "alpha", 5);
    h.draw();
    mouse_do(&mut h, middle, beta);
    assert_eq!(h.app.line_mode.input().value(), "alpha");
    assert!(h.app.overlay().is_none());

    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Right), beta);
    assert!(matches!(h.app.overlay(), Some(Overlay::ActionMenu(_))));
    h.draw();
    mouse_do(&mut h, middle, beta);
    assert_eq!(h.app.line_mode.input().value(), "alpha");
    h.app.close_overlay();

    // the setting off: nothing
    h.app.settings_mut().ui.middle_click_paste = false;
    mouse_do(&mut h, middle, beta);
    assert_eq!(h.app.line_mode.input().value(), "alpha");

    let mut t = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 30, |s| {
        s.mode = Mode::Terminal;
    });
    t.draw();
    t.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, b"one\r\n$ ");
    yank(&mut t, "one", 3);
    let rows = t.draw();
    match mouse_do(&mut t, middle, cell_of(&rows, "one")) {
        UpdateEffect::Transmit(bytes) => assert_eq!(bytes, b"one"),
        _ => panic!("expected a paste"),
    }

    t.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, b"\x1b[?1000h\x1b[?1006h");
    let area = t.app.frame_areas().content;
    match mouse_do(&mut t, middle, (area.x + 4, area.y + 2)) {
        UpdateEffect::Transmit(bytes) => assert_eq!(bytes, b"\x1b[<1;5;3M"),
        _ => panic!("expected a report to the remote"),
    }
}

/// MAX-144: in terminal mode a right-click on the cursor's row sends the last yank to the
/// remote, as a paste; on another row it opens the menu.
/// How: a shell prompt under a line, "one" yanked; right-clicks on both rows.
#[test]
fn right_click_pastes_on_the_cursor_row() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 30, |s| {
        s.mode = Mode::Terminal;
    });
    h.draw();
    h.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, b"one\r\n$ ");
    let right = MouseEventKind::Down(MouseButton::Right);
    yank(&mut h, "one", 3);

    let rows = h.draw();
    let (_, prompt_row) = cell_of(&rows, "$ ");
    match mouse_do(&mut h, right, (20, prompt_row)) {
        UpdateEffect::Transmit(bytes) => assert_eq!(bytes, b"one"),
        _ => panic!("expected a paste"),
    }
    assert!(h.app.overlay().is_none());

    mouse_do(&mut h, right, cell_of(&rows, "one"));
    assert!(matches!(h.app.overlay(), Some(Overlay::ActionMenu(_))));
}

/// MAX-131: the search bar's hints run on a click like their keys, in the border or on
/// the last row. Under the pointer a hint lights up as one button, filled in the keys'
/// color: its key, its label, the space between and one on each side, not the next hint;
/// the border buttons take the hover style, each on its own cells.
/// How: a search opened with borders off then on; hover and clicks on its hints, then hover
/// on `[≡]`.
#[test]
fn search_hints_and_border_buttons_hover() {
    use crate::app::search::SearchModeKind;
    use ratatui::style::Modifier;
    let moved = |h: &mut Harness, at| {
        let event = mouse(MouseEventKind::Moved, at, KeyModifiers::NONE);
        let action = crate::inputs::handle_event(event, &h.app);
        h.app.update(action);
        h.draw();
    };
    let reversed = |h: &Harness, (x, y): (u16, u16)| {
        h.terminal.backend().buffer()[(x, y)]
            .modifier
            .contains(Modifier::REVERSED)
    };
    let lit = |h: &Harness, (x, y): (u16, u16)| {
        h.terminal.backend().buffer()[(x, y)].bg == h.theme.palette.secondary
    };

    for borders in [false, true] {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 100, 24, |s| {
            s.ui.show_borders = borders;
        });
        h.feed(b"hi there\r\n");
        h.app.update(Action::Search(SearchModeAction::Start(
            SearchDirection::Forward,
        )));
        let rows = h.draw();
        let mode = cell_of(&rows, "Mode");
        let (x, y) = mode;
        moved(&mut h, mode);
        // "Tab Mode" and a space on each side
        let key = x - 4;
        assert!(
            (key - 1..x + 5).all(|x| lit(&h, (x, y))),
            "borders {borders}"
        );
        assert!(!lit(&h, (key - 2, y)), "borders {borders}");
        assert!(!lit(&h, cell_of(&rows, "Cancel")), "borders {borders}");
        // the key's cell runs it as the label's does
        moved(&mut h, (key, y));
        assert!(lit(&h, mode), "borders {borders}");
        click(&mut h, mode);
        assert_eq!(h.app.line_mode.search().mode_kind, SearchModeKind::RawBytes);
        let rows = h.draw();
        click(&mut h, cell_of(&rows, "Cancel"));
        assert!(!h.app.line_mode.search().active, "borders {borders}");

        if borders {
            let rows = h.draw();
            let (x, y) = cell_of(&rows, "[≡]");
            moved(&mut h, (x + 1, y));
            assert!((x..x + 3).all(|x| reversed(&h, (x, y))));
            assert!(!reversed(&h, (x - 1, y)));
            assert!(!reversed(&h, (x + 3, y)));
        }
    }
}

/// MAX-131: a status bar block under the pointer takes the `hover` option, on its own
/// cells only, or its own `hover=` (the default `?` and `≡` have theirs); `hover = "none"`
/// turns it off, and a popup open stops it. The port is no button.
/// How: hover on `{mode}` with the default bar, a bar with `hover=(bg=red)` on a block and
/// `hover = "none"`, then a popup open.
#[test]
fn status_bar_hover() {
    use ratatui::style::{Color, Modifier};
    let moved = |h: &mut Harness, at| {
        let event = mouse(MouseEventKind::Moved, at, KeyModifiers::NONE);
        let action = crate::inputs::handle_event(event, &h.app);
        h.app.update(action);
        h.draw();
    };
    let cell = |h: &Harness, (x, y): (u16, u16)| h.terminal.backend().buffer()[(x, y)].clone();

    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let rows = h.draw();
    let (x, y) = status_cell(&rows, "LINE");
    moved(&mut h, (x + 1, y));
    // the block is " LINE ", one column each side of the text
    assert!((x - 1..x + 5).all(|x| cell(&h, (x, y)).modifier.contains(Modifier::REVERSED)));
    assert!(!cell(&h, (x + 5, y)).modifier.contains(Modifier::REVERSED));

    // the default buttons: help on the primary color, settings on the secondary; the port
    // isn't clickable
    let palette = h.theme.palette;
    for (text, bg) in [("?", palette.main), ("≡", palette.secondary)] {
        let at = status_cell(&rows, text);
        moved(&mut h, at);
        assert_eq!(cell(&h, at).bg, bg, "{text}");
    }
    click(&mut h, status_cell(&rows, "/dev/"));
    assert!(h.app.overlay().is_none());

    let mut config = h.app.settings().ui.status_bar.clone();
    config.right = "[ A ](click=help hover=(bg=red)) [ B ](click=settings)".to_string();
    config.hover = "none".to_string();
    h.status_bar = CompiledStatusBar::new(&config, &h.theme);
    let rows = h.draw();
    let a = status_cell(&rows, "A");
    moved(&mut h, a);
    assert_eq!(cell(&h, a).bg, Color::Red);
    let b = status_cell(&rows, "B");
    moved(&mut h, b);
    assert!(!cell(&h, b).modifier.contains(Modifier::REVERSED));
    assert_ne!(cell(&h, b).bg, Color::Red);

    moved(&mut h, a);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Settings(
            SettingsDialog::new(),
        ))));
    h.draw();
    assert_ne!(cell(&h, a).bg, Color::Red);
}

/// MAX-135: with borders on, the status bar is a footer inset one column each side; its
/// plain text is on the UI background unless the layout is `band`, with or without borders.
/// The mode pill in copy mode and the hover keep their bg, and clicks and hovers land on
/// the moved blocks.
/// How: line mode with borders, the cells around the bar, copy mode, a hover and a click on
/// `LINE`; then borders off, and `band` with each, `≡` in the bar only without borders.
#[test]
fn status_bar_inset_and_background() {
    use crate::configs::StatusBarLayout;
    let moved = |h: &mut Harness, at| {
        let event = mouse(MouseEventKind::Moved, at, KeyModifiers::NONE);
        let action = crate::inputs::handle_event(event, &h.app);
        h.app.update(action);
        h.draw();
    };
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 24, |s| {
        s.ui.show_borders = true;
        s.ui.status_bar.layout = StatusBarLayout::Line;
    });
    h.feed(b"one\r\n");
    let background = h.theme.ui.background.bg.unwrap();
    let band = h.theme.ui.status_bar.bg.unwrap();
    assert_ne!(background, band);

    let rows = h.draw();
    let y = 23;
    let last = rows[y].chars().count() as u16 - 1;
    for x in [0, last] {
        assert_eq!(rows[y].chars().nth(x as usize), Some(' '));
        assert_eq!(bg_at(&h, (x, y as u16)), Some(background));
    }
    // " LINE " starts in the second column
    assert_eq!(status_cell(&rows, "LINE"), (2, 23));
    assert_eq!(bg_at(&h, status_cell(&rows, "/dev/")), Some(background));

    // copy mode takes the badge, in its color (MAX-208)
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    let rows = h.draw();
    assert_eq!(status_cell(&rows, "COPY"), (2, 23));
    assert!(!rows[23].contains("LINE"), "{:?}", rows[23]);
    assert_eq!(
        bg_at(&h, status_cell(&rows, "COPY")),
        Some(ratatui::style::Color::Magenta)
    );
    h.app.update(Action::CopyMode(CopyModeAction::Exit));

    // MAX-274: with borders `?` and `≡` are in the top border, not in the bar: the hover is
    // the mode's, `reversed` by default
    let rows = h.draw();
    assert!(!rows[23].contains('≡'), "{:?}", rows[23]);
    let mode = status_cell(&rows, "LINE");
    moved(&mut h, mode);
    let reversed = h.terminal.backend().buffer()[mode].modifier;
    assert!(
        reversed.contains(ratatui::style::Modifier::REVERSED),
        "{reversed:?}"
    );
    click(&mut h, mode);
    assert_eq!(h.app.settings().mode, Mode::Terminal);

    h.app.settings_mut().mode = Mode::Line;
    for (borders, layout, line_x, bg) in [
        (false, StatusBarLayout::Line, 1, background),
        (false, StatusBarLayout::Band, 1, band),
        (true, StatusBarLayout::Band, 2, band),
    ] {
        let ui = &mut h.app.settings_mut().ui;
        ui.show_borders = borders;
        ui.status_bar.layout = layout;
        let rows = h.draw();
        assert_eq!(
            status_cell(&rows, "LINE"),
            (line_x, 23),
            "{borders} {layout:?}"
        );
        for x in [0, last] {
            assert_eq!(bg_at(&h, (x, 23)), Some(bg), "{borders} {layout:?}");
        }
        assert_eq!(bg_at(&h, status_cell(&rows, "/dev/")), Some(bg));
        assert_eq!(rows[23].contains('≡'), !borders, "{borders} {layout:?}");
    }
}

/// MAX-135: the `border` layout draws the status bar in the TX box's bottom border in line
/// mode, so the history gets its row; the border's `└─`, `─┘` and the dashes between the
/// parts stay, a space apart from the text, and the clicks work there. Borders off, it is
/// the `line` layout.
/// How: line mode at 80x24 with `line` then `border`: where the TX box starts, its bottom
/// row, a click on `LINE`; then borders off with each, and a click on `≡` (MAX-274: the bar
/// has `?` and `≡` only without borders).
#[test]
fn status_bar_in_the_tx_border() {
    use crate::configs::StatusBarLayout;
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 24, |s| {
        s.ui.show_borders = true;
        s.ui.status_bar.layout = StatusBarLayout::Line;
    });
    let tx_top = |rows: &[String]| cell_of(rows, "Transmit").1;
    let line_tx = tx_top(&h.draw());

    h.app.settings_mut().ui.status_bar.layout = StatusBarLayout::Border;
    let rows = h.draw();
    assert_eq!(tx_top(&rows), line_tx + 1);
    let bottom = &rows[23];
    assert!(bottom.starts_with("└─ LINE "), "{bottom:?}");
    assert!(bottom.ends_with(" ─┘"), "{bottom:?}");
    assert!(bottom.contains("8N1 ──"), "{bottom:?}");
    assert!(bottom.contains("── RX: "), "{bottom:?}");
    let background = h.theme.ui.background.bg;
    assert_eq!(bg_at(&h, status_cell(&rows, "/dev/")), background);

    // MAX-274: `?` and `≡` are in the top border with borders on, not in the bar
    assert!(!bottom.contains('≡'), "{bottom:?}");
    click(&mut h, status_cell(&rows, "LINE"));
    assert_eq!(h.app.settings().mode, Mode::Terminal);

    h.app.settings_mut().mode = Mode::Line;
    h.app.settings_mut().ui.show_borders = false;
    let border_rows = h.draw();
    h.app.settings_mut().ui.status_bar.layout = StatusBarLayout::Line;
    assert_eq!(border_rows, h.draw());
    // without borders the bar has them, and they click
    click(&mut h, status_cell(&border_rows, "≡"));
    assert!(matches!(h.app.overlay(), Some(Overlay::Settings(_))));
}

/// MAX-135: in terminal mode, the `border` layout draws the status bar in the history's
/// bottom border, without the pan arrows. MAX-218: a search keeps it there, the search bar
/// on the history's last row above it, and the remote isn't resized.
/// How: terminal mode with `border`, the last rows before, during and after a search, then
/// a click on `TERM` (MAX-274: no `≡` in the bar with borders).
#[test]
fn status_bar_in_the_history_border() {
    use crate::configs::StatusBarLayout;
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 24, |s| {
        s.mode = Mode::Terminal;
        s.ui.show_borders = true;
        s.ui.status_bar.layout = StatusBarLayout::Border;
    });
    let rows = h.draw();
    let bottom = &rows[23];
    assert!(bottom.starts_with("└─ TERM "), "{bottom:?}");
    assert!(bottom.ends_with(" ─┘"), "{bottom:?}");
    // MAX-274: `?` and `≡` are in the top border with borders on, not in the bar
    assert!(!bottom.contains('≡'), "{bottom:?}");
    let rx = status_cell(&rows, "RX:");

    let grid = h.app.terminal_mode.get_vt100_size();

    h.app.update(Action::Search(SearchModeAction::Start(
        SearchDirection::Forward,
    )));
    let rows = h.draw();
    assert!(
        squeeze(&rows[22]).starts_with("│ / (0/0)"),
        "{:?}",
        rows[22]
    );
    assert!(rows[23].starts_with("└─ SRCH "), "{:?}", rows[23]);
    assert_eq!(status_cell(&rows, "RX:"), rx);
    assert_eq!(h.app.terminal_mode.get_vt100_size(), grid);

    h.app.update(Action::Search(SearchModeAction::Cancel));
    let rows = h.draw();
    assert!(rows[23].starts_with("└─ TERM "), "{:?}", rows[23]);
    click(&mut h, status_cell(&rows, "TERM"));
    assert_eq!(h.app.settings().mode, Mode::Line);
}

/// MAX-139: the pan shows once, in the status bar's center as `◀ offset/max ▶`, the numbers
/// padded so the center doesn't move while panning, each arrow in the secondary color while
/// it can pan that way (muted else) and panning on a click; the history's border arrows are
/// only there when the bar has no pan variable. With the `border` layout too.
/// How: a 200-column line on a 200-column terminal in a 120-column screen panned right by 3,
/// `line` layout: the
/// history's bottom row and the bar; a click on `◀`; a bar without the pan; `border`; then
/// line mode with a 200-char line.
#[test]
fn the_pan_shows_once_in_the_status_bar() {
    use crate::configs::StatusBarLayout;
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 120, 24, |s| {
        s.mode = Mode::Terminal;
        s.terminal_mode.cols = 200;
        s.ui.show_borders = true;
        s.ui.status_bar.layout = StatusBarLayout::Line;
    });
    h.draw();
    let line = "x".repeat(200);
    (h.app.terminal_mode).process_rx(TextEncoding::Utf8, line.as_bytes());
    h.draw();
    h.scroll(HistoryAction::PanRight(3));
    let rows = h.draw();
    let max = h.app.pan_right_status().unwrap().0 + 3;
    assert!(
        !rows[22].contains('◀') && !rows[22].contains('▶'),
        "{:?}",
        rows[22]
    );
    let pan = format!("◀ {:>3}/{:<3} ▶", 3, max);
    assert!(rows[23].contains(&pan), "{:?}", rows[23]);
    let fg = |h: &Harness, (x, y): (u16, u16)| h.terminal.backend().buffer()[(x, y)].fg;
    let (left, right) = (status_cell(&rows, "◀"), status_cell(&rows, "▶"));
    assert_eq!(fg(&h, left), h.theme.palette.secondary);
    assert_eq!(fg(&h, right), h.theme.palette.secondary);

    // the same place once back at the left edge, the left arrow muted
    click(&mut h, left);
    assert!(h.app.pan_left_status().unwrap_or(0) < 3);
    h.scroll(HistoryAction::PanLeft(10));
    let rows = h.draw();
    assert_eq!(status_cell(&rows, "◀"), left);
    assert!(rows[23].contains(&format!("◀ {:>3}/{:<3} ▶", 0, max)));
    assert_eq!(fg(&h, left), h.theme.palette.text_muted);

    // a bar without a pan variable leaves it to the border
    let mut config = h.app.settings().ui.status_bar.clone();
    config.center = "[ mid ]()".to_string();
    h.status_bar = CompiledStatusBar::new(&config, &h.theme);
    h.scroll(HistoryAction::PanRight(3));
    let rows = h.draw();
    assert!(rows[22].starts_with("└ ◀ (3)"), "{:?}", rows[22]);

    h.status_bar = CompiledStatusBar::new(&h.app.settings().ui.status_bar.clone(), &h.theme);
    h.app.settings_mut().ui.status_bar.layout = StatusBarLayout::Border;
    let rows = h.draw();
    let bottom = &rows[23];
    assert_eq!(bottom.matches('◀').count(), 1, "{bottom:?}");
    assert!(bottom.contains(&pan), "{bottom:?}");

    // line mode, where the bar is in the TX box's border: the history's has no arrows
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 24, |s| {
        s.ui.show_borders = true;
        s.line_mode.wrap_mode = crate::configs::WrapMode::Truncate;
    });
    h.feed(format!("{}\r\n", "x".repeat(200)).as_bytes());
    h.draw();
    h.scroll(HistoryAction::PanRight(3));
    let rows = h.draw();
    let pans = rows.iter().filter(|row| row.contains('◀')).count();
    assert_eq!(pans, 1, "{rows:#?}");
    assert!(rows[23].contains("◀   3/"), "{:?}", rows[23]);
}

/// Terminal mode 200 columns wide on a 120x24 screen with borders, the status bar on a line
/// of its own with `center`, panned 10 columns
fn wide_terminal(center: Option<&str>) -> Harness {
    use crate::configs::StatusBarLayout;
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 120, 24, |s| {
        s.mode = Mode::Terminal;
        s.terminal_mode.cols = 200;
        s.ui.show_borders = true;
        s.ui.status_bar.layout = StatusBarLayout::Line;
        if let Some(center) = center {
            s.ui.status_bar.center = center.to_string();
        }
    });
    h.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, "x".repeat(190).as_bytes());
    h.draw();
    h.scroll(HistoryAction::PanRight(10));
    h
}

fn panned(h: &Harness) -> usize {
    h.app.pan_left_status().unwrap_or(0)
}

/// MAX-143: the history border's pan arrows are clickable: `◀ (n)` pans left, `(n) ▶`
/// right, a column each, with the hover on all of them; the wheel over them pans; in copy
/// mode the cursor stays.
/// How: a wide terminal with a status bar without the pan, clicks, hovers and wheel turns
/// on the arrows of the history's bottom border.
#[test]
fn border_pan_arrows_are_clickable() {
    let mut h = wide_terminal(Some("[ mid ]()"));
    let rows = h.draw();
    let left = cell_of(&rows, "◀ (10)");
    let hover = h.app.frame_map().hover_area(left.0, left.1);
    assert_eq!(hover.map(|area| (area.x, area.width)), Some((left.0, 6)));
    assert!(h.app.frame_map().hover_area(left.0 - 1, left.1).is_none());
    click(&mut h, left);
    assert_eq!(panned(&h), 9);

    let rows = h.draw();
    let right = cell_of(&rows, ") ▶");
    let (x, y) = (right.0 + 2, right.1);
    assert!(h.app.frame_map().hover_area(x, y).is_some());
    click(&mut h, (x, y));
    assert_eq!(panned(&h), 10);

    h.draw();
    mouse_do(&mut h, MouseEventKind::ScrollUp, left);
    assert_eq!(panned(&h), 6, "the wheel up pans left");
    h.draw();
    mouse_do(&mut h, MouseEventKind::ScrollDown, (x, y));
    assert_eq!(panned(&h), 10, "the wheel down pans right");

    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    let rows = h.draw();
    let spot = copy_spot(&h);
    click(&mut h, cell_of(&rows, "◀ (10)"));
    assert_eq!(panned(&h), 9);
    assert_eq!(copy_spot(&h), spot);
}

/// MAX-143: a pan arrow held keeps panning, after a while, until the release or until the
/// pointer leaves it: the border's and the status bar's; a jump (`{pan_offset}`) doesn't
/// repeat.
/// How: a press on each arrow, `click_repeat` before and after the delay, a drag on the
/// arrow then off it, the release.
#[test]
fn held_pan_arrows_repeat() {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let press = |h: &mut Harness, at| mouse_do(h, MouseEventKind::Down(MouseButton::Left), at);
    let drag = |h: &mut Harness, at| mouse_do(h, MouseEventKind::Drag(MouseButton::Left), at);

    let mut h = wide_terminal(Some("[ mid ]()"));
    let rows = h.draw();
    let left = cell_of(&rows, "◀ (10)");
    press(&mut h, left);
    assert_eq!(panned(&h), 9);
    assert!(!h.app.click_repeat(at(100)));
    assert!(h.app.click_repeat(at(400)));
    assert_eq!(panned(&h), 8);
    assert!(!h.app.click_repeat(at(420)), "every 50 ms");
    drag(&mut h, (left.0 + 3, left.1));
    assert!(h.app.click_repeat(at(450)));
    assert_eq!(panned(&h), 7, "still on the arrow");
    drag(&mut h, (left.0, left.1 - 1));
    assert!(!h.app.is_click_held());
    assert!(!h.app.click_repeat(at(1000)));
    mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), left);
    assert_eq!(panned(&h), 7);

    let mut h = wide_terminal(None);
    let rows = h.draw();
    let right = status_cell(&rows, "▶");
    press(&mut h, right);
    assert!(h.app.click_repeat(at(1000)));
    assert_eq!(panned(&h), 12);
    mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), right);
    assert!(!h.app.click_repeat(at(2000)));
    assert_eq!(panned(&h), 12);

    let rows = h.draw();
    press(&mut h, (status_cell(&rows, " 12/").0 + 2, 23));
    assert_eq!(panned(&h), 0);
    assert!(!h.app.is_click_held());
}

/// MAX-143: the border title's `SCROLL +n` goes back to the live view and `PAN +n` to the
/// left edge when clicked, with the hover; in copy mode the cursor stays.
/// How: line mode with borders and the title details, long numbered lines truncated,
/// scrolled and panned, in copy mode.
#[test]
fn title_scroll_and_pan_are_clickable() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 24, |s| {
        s.ui.show_borders = true;
        s.ui.title_details = true;
        s.line_mode.wrap_mode = crate::configs::WrapMode::Truncate;
    });
    for i in 0..60 {
        h.feed(format!("line {i:02} {}\r\n", "x".repeat(150)).as_bytes());
    }
    h.draw();
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    h.draw();
    h.scroll(HistoryAction::ScrollUp(3));
    h.scroll(HistoryAction::PanRight(10));
    // the title reads the scroll the last frame resolved
    h.draw();
    let rows = h.draw();
    let spot = copy_spot(&h);

    let pan = cell_of(&rows, "PAN +10");
    let hover = h.app.frame_map().hover_area(pan.0 + 6, pan.1);
    assert_eq!(hover.map(|area| (area.x, area.width)), Some((pan.0, 7)));
    click(&mut h, pan);
    assert_eq!(h.app.line_mode.x_offset(), 0);

    let rows = h.draw();
    assert!(!shows(&rows, "PAN +"), "{:?}", rows[0]);
    click(&mut h, cell_of(&rows, "SCROLL +3"));
    h.draw();
    let rows = h.draw();
    assert_eq!(h.app.scroll_status().offset_from_bottom, 0);
    assert!(shows(&rows, "LIVE"), "{:?}", rows[0]);
    assert_eq!(copy_spot(&h), spot);
}

/// MAX-143: the status bar's `{pan_offset}` goes back to the left edge when clicked, and the
/// wheel over a pan block (its arrows, its numbers) pans; over the history it scrolls.
/// How: the default center part, `◀ offset/max ▶`, in a wide terminal.
#[test]
fn status_bar_pan_block_clicks_and_wheel() {
    let mut h = wide_terminal(None);
    let rows = h.draw();
    let numbers = status_cell(&rows, " 10/");
    mouse_do(&mut h, MouseEventKind::ScrollUp, (numbers.0 + 2, numbers.1));
    assert_eq!(panned(&h), 6);
    let rows = h.draw();
    mouse_do(&mut h, MouseEventKind::ScrollDown, status_cell(&rows, "▶"));
    assert_eq!(panned(&h), 10);
    let rows = h.draw();
    click(&mut h, (status_cell(&rows, " 10/").0 + 2, 23));
    assert_eq!(panned(&h), 0);

    // over the history the wheel scrolls, the pan stays
    h.scroll(HistoryAction::PanRight(5));
    h.draw();
    mouse_do(&mut h, MouseEventKind::ScrollUp, (10, 5));
    assert_eq!(panned(&h), 5);
}

/// MAX-135: the `box` layout draws the status bar in a box of its own under the TX box,
/// 2 rows taller than `line`, its text inside on the UI background; clicks and hovers land
/// on it. Borders off, it is the `line` layout.
/// How: line mode at 80x24 with `line` then `box`: where the TX box starts, the last three
/// rows, a hover on `?` and a click on `≡`; then borders off with each.
#[test]
fn status_bar_box_layout() {
    use crate::configs::StatusBarLayout;
    let moved = |h: &mut Harness, at| {
        let event = mouse(MouseEventKind::Moved, at, KeyModifiers::NONE);
        let action = crate::inputs::handle_event(event, &h.app);
        h.app.update(action);
        h.draw();
    };
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 24, |s| {
        s.ui.show_borders = true;
        s.ui.status_bar.layout = StatusBarLayout::Line;
    });
    let tx_top = |rows: &[String]| cell_of(rows, "Transmit").1;
    let line_tx = tx_top(&h.draw());

    h.app.settings_mut().ui.status_bar.layout = StatusBarLayout::Box;
    let rows = h.draw();
    assert_eq!(tx_top(&rows), line_tx - 2);
    assert!(
        rows[21].starts_with("┌──") && rows[21].ends_with("──┐"),
        "{:?}",
        rows[21]
    );
    assert!(rows[22].starts_with("│ LINE "), "{:?}", rows[22]);
    assert!(rows[22].ends_with(" │"), "{:?}", rows[22]);
    assert!(
        rows[23].starts_with("└──") && rows[23].ends_with("──┘"),
        "{:?}",
        rows[23]
    );
    let background = h.theme.ui.background.bg;
    assert_eq!(bg_at(&h, cell_of(&rows, "/dev/")), background);

    // in the box's middle row, not the border buttons of the top row
    let bar_cell = |text: &str| {
        let x = rows[22].rfind(text).unwrap();
        (rows[22][..x].chars().count() as u16, 22)
    };
    // MAX-274: `?` and `≡` are in the top border, not in the box: the mode's hover and click
    assert!(!rows[22].contains('≡'), "{:?}", rows[22]);
    let mode = bar_cell("LINE");
    moved(&mut h, mode);
    let reversed = h.terminal.backend().buffer()[mode].modifier;
    assert!(
        reversed.contains(ratatui::style::Modifier::REVERSED),
        "{reversed:?}"
    );
    click(&mut h, mode);
    assert_eq!(h.app.settings().mode, Mode::Terminal);
    h.app.settings_mut().mode = Mode::Line;

    h.app.settings_mut().ui.show_borders = false;
    let box_rows = h.draw();
    h.app.settings_mut().ui.status_bar.layout = StatusBarLayout::Line;
    assert_eq!(box_rows, h.draw());
}

/// MAX-131: mouse moves don't cancel a pending prefix: a move over nothing (ignored) or a
/// hover between Ctrl-A and its key still lets the key run.
/// How: Ctrl-A, moves over the history and onto the status bar's `?`, then `o`.
#[test]
fn mouse_moves_keep_the_prefix() {
    use crossterm::event::KeyCode::Char;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let rows = h.draw();
    let moved = |h: &mut Harness, at| {
        let event = mouse(MouseEventKind::Moved, at, KeyModifiers::NONE);
        let action = crate::inputs::handle_event(event, &h.app);
        h.app.update(action);
    };
    key_do(&mut h, Char('a'), KeyModifiers::CONTROL);
    moved(&mut h, (5, 5));
    moved(&mut h, (6, 5));
    moved(&mut h, status_cell(&rows, "?"));
    assert!(h.app.is_prefix_active());
    key_do(&mut h, Char('o'), KeyModifiers::NONE);
    assert!(matches!(h.app.overlay(), Some(Overlay::Settings(_))));
}

/// MAX-131: the menu's selection follows the pointer, so Enter runs the row under it; in
/// the other popups the part under it is drawn in the hover style and the keyboard
/// selection stays; a move within the same part is ignored, so it doesn't redraw.
/// How: moves over the menu, the settings popup and the serial popup.
#[test]
fn hover() {
    use ratatui::style::Modifier;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let moved = |h: &mut Harness, at| {
        let action = crate::inputs::handle_event(
            mouse(MouseEventKind::Moved, at, KeyModifiers::NONE),
            &h.app,
        );
        let ignored = matches!(action, Action::Ignore);
        h.app.update(action);
        ignored
    };
    let reversed = |h: &Harness, (x, y): (u16, u16)| {
        h.terminal.backend().buffer()[(x, y)]
            .modifier
            .contains(Modifier::REVERSED)
    };

    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Right), (10, 3));
    let rows = h.draw();
    assert!(!moved(&mut h, cell_of(&rows, "Settings")));
    let rows = h.draw();
    assert!(rows[5].contains("▶ Settings"), "{:?}", rows[5]);
    h.app.update(Action::Overlay(DialogAction::Confirm));
    assert!(matches!(h.app.overlay(), Some(Overlay::Settings(_))));

    let rows = h.draw();
    let echo = cell_of(&rows, "Local Echo");
    // the mouse off the popup first: the menu's Settings row can be on Local Echo's
    moved(&mut h, (0, 0));
    assert!(!moved(&mut h, echo));
    h.draw();
    assert!(reversed(&h, echo));
    assert!(moved(&mut h, (echo.0 + 2, echo.1)));
    assert!(!moved(&mut h, (0, 0)));
    h.draw();
    assert!(!reversed(&h, echo));
    h.app.close_overlay();

    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::LinkSettings(
            LineSettingsDialog::new(&LinkConfig::default()),
        ))));
    let rows = h.draw();
    let before = match h.app.overlay() {
        Some(Overlay::LinkSettings(d)) => d.selected_field,
        _ => unreachable!(),
    };
    moved(&mut h, cell_of(&rows, "Parity"));
    h.draw();
    match h.app.overlay() {
        Some(Overlay::LinkSettings(d)) => assert_eq!(d.selected_field, before),
        _ => panic!("serial popup closed"),
    }
}

/// MAX-128: with borders on, the history border's top-right has `[?][≡][×]` inside its
/// corner: help, settings, and quit through the confirm popup; with borders off they are
/// neither drawn nor clickable.
/// How: each button clicked in line mode, then the same cell with borders off.
#[test]
fn border_buttons() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 24, |s| {
        s.ui.show_borders = true;
    });
    let rows = h.draw();
    assert!(rows[0].ends_with("[?][≡][×]┐"), "{:?}", rows[0]);

    let (x, y) = cell_of(&rows, "[?]");
    for (dx, expected) in [(1, "help"), (4, "settings"), (7, "quit")] {
        click(&mut h, (x + dx, y));
        let opened = match h.app.overlay() {
            Some(Overlay::Help(_)) => "help",
            Some(Overlay::Settings(_)) => "settings",
            Some(Overlay::ConfirmQuit) => "quit",
            _ => "none",
        };
        assert_eq!(opened, expected);
        h.app.close_overlay();
    }

    h.app.settings_mut().ui.show_borders = false;
    let rows = h.draw();
    assert!(!rows[0].contains("[?]"));
    click(&mut h, (x + 1, y));
    assert!(h.app.overlay().is_none());
}

/// MAX-137: the history's title is ` maxicom `; with `title_details` the mode (MAX-274: out of
/// the name, the status bar says it), sizes, scroll and prefix follow.
/// How: line then terminal mode at 120x24, details off then on, the prefix active.
#[test]
fn border_title_details() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 120, 24, |s| {
        s.ui.show_borders = true;
    });
    let title = |h: &mut Harness| {
        let rows = h.draw();
        rows[0]
            .trim_start_matches('┌')
            .split('─')
            .next()
            .unwrap()
            .to_string()
    };
    assert_eq!(title(&mut h), " maxicom ");
    h.app.settings_mut().ui.title_details = true;
    assert_eq!(title(&mut h), " maxicom [LINE | VIEW 118x19 | LIVE] ");
    h.app.update(Action::App(AppAction::SetPrefix(true)));
    assert_eq!(
        title(&mut h),
        " maxicom [LINE | VIEW 118x19 | LIVE] | PREFIX "
    );

    h.app.update(Action::App(AppAction::SetPrefix(false)));
    h.app.settings_mut().mode = Mode::Terminal;
    assert_eq!(
        title(&mut h),
        " maxicom [TERMINAL | VT 118x24 | VIEW 118x22 | LIVE] "
    );
    h.app.settings_mut().ui.title_details = false;
    assert_eq!(title(&mut h), " maxicom ");
}

/// MAX-275: the device's title goes after the name, in both modes; `show_device_title` off
/// leaves it out; the icon name shows with its setting, once when it's the title's text; it's
/// cut to the room left, the name and details kept; a char of unsure width shows as the marker.
/// How: OSC 0 then OSC 1 at 120 columns, the settings toggled, then 40 columns, then U+3248
#[test]
fn border_title_device_title() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 120, 24, |s| {
        s.ui.show_borders = true;
        s.mode = Mode::Terminal;
    });
    let title = |h: &mut Harness| {
        let rows = h.draw();
        rows[0]
            .trim_start_matches('┌')
            .split('─')
            .next()
            .unwrap()
            .to_string()
    };
    let osc = |h: &mut Harness, bytes: &[u8]| {
        h.app.terminal_mode.process_rx(TextEncoding::Utf8, bytes);
    };
    assert_eq!(title(&mut h), " maxicom ");
    osc(&mut h, b"\x1b]0;board shell\x07");
    assert_eq!(title(&mut h), " maxicom | board shell ");
    h.app.settings_mut().ui.show_device_icon_name = true;
    assert_eq!(title(&mut h), " maxicom | board shell ");
    osc(&mut h, b"\x1b]1;icon\x07");
    assert_eq!(title(&mut h), " maxicom | board shell | icon ");
    h.app.settings_mut().ui.show_device_title = false;
    assert_eq!(title(&mut h), " maxicom | icon ");
    h.app.settings_mut().ui.show_device_icon_name = false;
    assert_eq!(title(&mut h), " maxicom ");

    h.app.settings_mut().ui.show_device_title = true;
    h.app.settings_mut().mode = Mode::Line;
    assert_eq!(title(&mut h), " maxicom | board shell ");
    h.app.settings_mut().ui.title_details = true;
    assert_eq!(
        title(&mut h),
        " maxicom | board shell [LINE | VIEW 118x19 | LIVE] "
    );
    osc(&mut h, "\x1b]2;a\u{3248}b\x07".as_bytes());
    h.app.settings_mut().ui.title_details = false;
    assert_eq!(title(&mut h), " maxicom | a\u{25AF}b ");

    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 40, 24, |s| {
        s.ui.show_borders = true;
    });
    osc(&mut h, b"\x1b]2;a very long title from the board\x07");
    // 28 columns for the title: ` maxicom ` takes 9, ` | ` 3, the title the 16 left
    assert_eq!(title(&mut h), " maxicom | a very long titl ");
}

/// MAX-137: a title that doesn't fit loses whole details from the last one, then the
/// prefix, then everything but the name, and is gone without room for the name; it is never
/// cut inside a word, and the border buttons stay.
/// How: line mode with details and the prefix at each width from 120 down to 20; then the
/// exact titles at a few widths.
#[test]
fn border_title_fits_whole() {
    let title_at = |width| {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, width, 24, |s| {
            s.ui.show_borders = true;
            s.ui.title_details = true;
        });
        h.app.update(Action::App(AppAction::SetPrefix(true)));
        let rows = h.draw();
        assert!(rows[0].ends_with("[?][≡][×]┐"), "{width}: {:?}", rows[0]);
        let title = rows[0].trim_start_matches('┌').split('─').next().unwrap();
        title.to_string()
    };
    let full = " maxicom [LINE | VIEW 118x19 | LIVE] | PREFIX ";
    assert_eq!(title_at(120), full);
    for width in 20..=120 {
        let title = title_at(width);
        assert!(
            title.is_empty()
                || [" maxicom ", "] ", "] | PREFIX ", "maxicom | PREFIX "]
                    .iter()
                    .any(|end| title.ends_with(end)),
            "{width}: {title:?}"
        );
    }
    // 40 columns leave 28 for the title: the details go before the prefix, the mode last
    assert_eq!(title_at(40), " maxicom [LINE] | PREFIX ");
    assert_eq!(title_at(30), " maxicom | PREFIX ");
    assert_eq!(title_at(29), " maxicom ");
    assert_eq!(title_at(20), "");
}

/// MAX-136, MAX-181: the borders, the scrollbar and the status bar each hide on a screen
/// narrower or shorter than their `hide_*_below` size, the others staying; the settings are
/// left as they are, so a bigger screen brings them back. A `0` side never hides. The
/// border buttons aren't clickable while hidden.
/// How: line mode, borders below 50x14, scrollbar below 40x10, status bar below 30x6: each
/// size past one more of them, in width then in height; a `0` side; terminal mode below
/// them all.
#[test]
fn compact_screen() {
    use ratatui::layout::Rect;
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 24, |s| {
        s.ui.show_borders = true;
        s.ui.hide_borders_below = [50, 14];
        s.ui.hide_scrollbar_below = [40, 10];
        s.ui.hide_status_bar_below = [30, 6];
    });
    // borders, scrollbar, status bar
    let parts = |h: &mut Harness, w, rows| {
        h.terminal.backend_mut().resize(w, rows);
        let drawn = h.draw();
        let layout = ScreenLayout::compute(Rect::new(0, 0, w, rows), &h.app);
        (
            drawn[0].starts_with('┌'),
            layout.scrollbar_area.is_some(),
            layout.status_bar_area.is_some(),
        )
    };

    assert_eq!(parts(&mut h, 80, 24), (true, true, true));
    for (w, rows, shown) in [
        (45, 24, (false, true, true)),
        (35, 24, (false, false, true)),
        (25, 24, (false, false, false)),
        (80, 12, (false, true, true)),
        (80, 8, (false, false, true)),
        (80, 5, (false, false, false)),
    ] {
        assert_eq!(parts(&mut h, w, rows), shown, "{w}x{rows}");
    }
    let ui = &h.app.settings().ui;
    assert!(ui.show_borders && ui.show_status_bar && ui.show_scrollbar);

    // where `[≡]` is at 40 columns with borders
    parts(&mut h, 40, 24);
    click(&mut h, (33, 0));
    assert!(h.app.overlay().is_none());

    h.app.settings_mut().ui.hide_borders_below = [0, 14];
    assert_eq!(parts(&mut h, 45, 24), (true, true, true));
    assert_eq!(parts(&mut h, 80, 12), (false, true, true));

    h.app.settings_mut().mode = Mode::Terminal;
    parts(&mut h, 25, 5);
    assert_eq!(h.app.frame_areas().content, Rect::new(0, 0, 25, 5));
}

/// The default `[ui]` has no borders: the view starts at the top left corner, the status bar
/// is a band under it, filled edge to edge, and only the scrollbar takes a column.
/// How: terminal mode at 80x24, the cells of the first row and of the bar.
#[test]
fn default_look_has_no_borders_and_a_band() {
    use ratatui::layout::Rect;
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 24, |s| {
        s.mode = Mode::Terminal;
        s.ui = crate::configs::settings::UiConfig::default();
    });
    h.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, b"\x1b[1;1Hfirst");
    let rows = h.draw();
    assert!(rows[0].starts_with("first"), "{:?}", rows[0]);
    assert_eq!(h.app.frame_areas().content, Rect::new(0, 0, 79, 23));
    assert!(rows[23].contains("TERM") && rows[23].contains('≡'));
    let band = h.theme.ui.status_bar.bg.unwrap();
    let buf = h.terminal.backend().buffer();
    assert!((0..80).all(|x| buf[(x, 23)].bg == band));
    assert!((0..80).all(|x| buf[(x, 22)].bg != band));
}

/// MAX-181: with the borders on, terminal mode keeps them on 80x24 (a 78x22
/// view, the status bar in the bottom border) down to 60x16; below, the status bar is a
/// row of its own and the scrollbar a column, down to 30x6 and 40x10. A hidden status bar
/// shows over the view's last row while the prefix is on, the view keeping its size.
/// How: 80x24 and 60x16 with borders, then 59x24 and 80x15, 39x24, 29x24 with and without
/// the prefix.
#[test]
fn default_compact_thresholds() {
    use ratatui::layout::Rect;
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 24, |s| {
        s.mode = Mode::Terminal;
        s.ui = crate::configs::settings::UiConfig::default();
        s.ui.show_borders = true;
        s.ui.status_bar.layout = crate::configs::StatusBarLayout::Border;
    });
    let at = |h: &mut Harness, w, rows| {
        h.terminal.backend_mut().resize(w, rows);
        let drawn = h.draw();
        let layout = ScreenLayout::compute(Rect::new(0, 0, w, rows), &h.app);
        (
            drawn[0].starts_with('┌'),
            h.app.frame_areas().content,
            layout.status_bar_area,
        )
    };

    for (w, rows) in [(80, 24), (60, 16)] {
        let bar = Rect::new(2, rows - 1, w - 4, 1);
        let with_borders = (true, Rect::new(1, 1, w - 2, rows - 2), Some(bar));
        assert_eq!(at(&mut h, w, rows), with_borders, "{w}x{rows}");
    }
    for (w, rows) in [(59, 24), (80, 15)] {
        let bar = Rect::new(0, rows - 1, w, 1);
        let line_bar = (false, Rect::new(0, 0, w - 1, rows - 1), Some(bar));
        assert_eq!(at(&mut h, w, rows), line_bar, "{w}x{rows}");
    }
    let no_scrollbar = (
        false,
        Rect::new(0, 0, 39, 23),
        Some(Rect::new(0, 23, 39, 1)),
    );
    assert_eq!(at(&mut h, 39, 24), no_scrollbar);

    let view = Rect::new(0, 0, 29, 24);
    assert_eq!(at(&mut h, 29, 24), (false, view, None));
    h.app.update(Action::App(AppAction::SetPrefix(true)));
    let over = Some(Rect::new(0, 23, 29, 1));
    assert_eq!(at(&mut h, 29, 24), (false, view, over));
}

/// MAX-181 5b: while the prefix is on, a status bar the screen's size hides is drawn over
/// the view's last row, in the line layout, and it's clickable; the emulator keeps its
/// size, and the row comes back when the prefix ends. A status bar turned off in the
/// settings stays off.
/// How: terminal mode on 29x24, "last" on the bottom row; the prefix on, a click on `≡`,
/// the prefix off; then `show_status_bar = false` with the prefix.
#[test]
fn hidden_status_bar_over_the_view_with_the_prefix() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 29, 24, |s| {
        s.mode = Mode::Terminal;
        s.ui = crate::configs::settings::UiConfig::default();
    });
    h.draw();
    let size = h.app.terminal_mode.get_vt100_size();
    h.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, b"\x1b[24;1Hlast");
    assert!(h.draw()[23].starts_with("last"));

    h.app.update(Action::App(AppAction::SetPrefix(true)));
    let rows = h.draw();
    assert!(!rows[23].contains("last"), "{:?}", rows[23]);
    assert!(rows[23].contains('≡'), "{:?}", rows[23]);
    assert_eq!(h.app.terminal_mode.get_vt100_size(), size);
    assert_eq!(
        h.app.status_bar_layout(),
        crate::configs::StatusBarLayout::Line
    );
    let gear = rows[23].chars().position(|c| c == '≡').unwrap() as u16;
    click(&mut h, (gear, 23));
    assert!(matches!(h.app.overlay(), Some(Overlay::Settings(_))));
    h.app.close_overlay();

    h.app.update(Action::App(AppAction::SetPrefix(false)));
    assert!(h.draw()[23].starts_with("last"));

    h.app.settings_mut().ui.show_status_bar = false;
    h.app.update(Action::App(AppAction::SetPrefix(true)));
    assert!(h.draw()[23].starts_with("last"));
}

/// MAX-140: a `grow_only` grid taller than the view (the window shrank) shows its rows down
/// to the cursor, not its blank bottom: the prompt on the grid's first row stays on the
/// view's first row, the view follows the cursor down, and once the grid is full it is the
/// bottom view as before. Scrolling up reaches the top rows and back down the live view.
/// How: terminal mode grown to 49 rows on an 80x50 screen, then an 80x21 screen (20 rows of
/// view): a prompt, 25 lines, scroll up and down, then 60 lines.
#[test]
fn terminal_view_follows_the_cursor_in_a_taller_grid() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 50, |s| {
        s.mode = Mode::Terminal;
        s.terminal_mode.dimension_mode = crate::configs::TerminalDimensionMode::GrowOnly;
    });
    h.draw();
    assert_eq!(h.app.terminal_mode.get_vt100_size().0, 49);
    let feed = |h: &mut Harness, bytes: &[u8]| {
        h.app.terminal_mode.process_rx(TextEncoding::Utf8, bytes);
    };
    feed(&mut h, b"$ ");
    h.terminal.backend_mut().resize(80, 21);
    let rows = h.draw();
    assert_eq!(h.app.terminal_mode.get_vt100_size().0, 49);
    assert!(rows[0].starts_with("$ "), "{:?}", &rows[..3]);
    assert_eq!(cursor_cell(&mut h), (2, 0));

    for i in 1..=25 {
        feed(&mut h, format!("\r\nline {i:02}").as_bytes());
    }
    let rows = h.draw();
    assert!(rows[19].starts_with("line 25"), "{rows:#?}");
    assert!(rows[0].starts_with("line 06"), "{rows:#?}");
    assert_eq!(cursor_cell(&mut h), (7, 19));

    h.scroll(HistoryAction::ScrollToTop);
    let rows = h.draw();
    assert!(rows[0].starts_with("$ "), "{rows:#?}");
    h.scroll(HistoryAction::ScrollToBottom);
    let rows = h.draw();
    assert!(rows[19].starts_with("line 25"), "{rows:#?}");

    for i in 26..=60 {
        feed(&mut h, format!("\r\nline {i:02}").as_bytes());
    }
    let rows = h.draw();
    assert!(rows[19].starts_with("line 60"), "{rows:#?}");
    assert_eq!(cursor_cell(&mut h), (7, 19));
}

/// MAX-140: content the remote drew below the cursor stays in the live view while it fits
/// with the cursor.
/// How: a 49-row grid in a 20-row view, "menu" drawn on row 16, the prompt back on row 1.
#[test]
fn terminal_content_below_the_cursor_stays_in_view() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 50, |s| {
        s.mode = Mode::Terminal;
    });
    h.draw();
    h.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, b"\x1b[16;1Hmenu\x1b[1;1H$ ");
    h.terminal.backend_mut().resize(80, 21);
    let rows = h.draw();
    assert!(rows[0].starts_with("$ "), "{rows:#?}");
    assert!(rows[15].starts_with("menu"), "{rows:#?}");
    assert_eq!(cursor_cell(&mut h), (2, 0));
}

/// The cell of the last `text` in the status bar (the last row): the buttons are at its
/// end, after a port name that may hold the same letter
fn status_cell(rows: &[String], text: &str) -> (u16, u16) {
    let y = rows.len() - 1;
    let x = rows[y].rfind(text).unwrap();
    (rows[y][..x].chars().count() as u16, y as u16)
}

/// MAX-125: a click on a status bar block runs it, in its left, center and right parts:
/// `{mode}` switches mode, `{baud}` opens the serial popup, `?` help and `≡` settings by
/// their `click=`; a click between blocks does nothing.
/// How: the default status bar, and a center part with its own `click=`.
#[test]
fn status_bar_clicks() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let rows = h.draw();
    click(&mut h, status_cell(&rows, "LINE"));
    assert_eq!(h.app.settings().mode, Mode::Terminal);

    let rows = h.draw();
    let baud = h.app.link_config().line.baud.to_string();
    click(&mut h, status_cell(&rows, &baud));
    assert!(matches!(h.app.overlay(), Some(Overlay::LinkSettings(_))));
    h.app.close_overlay();

    for (text, help) in [("?", true), ("≡", false)] {
        let rows = h.draw();
        click(&mut h, status_cell(&rows, text));
        match h.app.overlay() {
            Some(Overlay::Help(_)) => assert!(help, "{text}"),
            Some(Overlay::Settings(_)) => assert!(!help, "{text}"),
            _ => panic!("{text}: no popup"),
        }
        h.app.close_overlay();
    }

    let mut config = h.app.settings().ui.status_bar.clone();
    config.center = "[ mid ](click=settings)".to_string();
    h.status_bar = CompiledStatusBar::new(&config, &h.theme);
    let rows = h.draw();
    let (x, y) = status_cell(&rows, "mid");
    click(&mut h, (x - 2, y));
    assert!(h.app.overlay().is_none());
    click(&mut h, (x + 3, y));
    assert!(matches!(h.app.overlay(), Some(Overlay::Settings(_))));
}

/// MAX-125: a click on a popup's key hint runs it as its key would: Apply and Cancel in
/// the forms (Cancel in the text input one, whose Apply would start a log), Close in Help,
/// Quit and Reattach in the alerts.
/// How: each popup opened, its hint label found in the drawn rows and clicked.
#[test]
fn mouse_clicks_on_popup_hints() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let open = |h: &mut Harness, overlay| {
        h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
        h.draw()
    };
    let press = |h: &mut Harness, at| {
        let effect = mouse_do(h, MouseEventKind::Down(MouseButton::Left), at);
        mouse_do(h, MouseEventKind::Up(MouseButton::Left), at);
        effect
    };
    let serial = || Overlay::LinkSettings(LineSettingsDialog::new(&LinkConfig::default()));

    let rows = open(&mut h, serial());
    click(&mut h, cell_of(&rows, "Parity"));
    click(&mut h, cell_of(&rows, "Parity"));
    let rows = h.draw();
    assert!(matches!(
        press(&mut h, cell_of(&rows, "Apply")),
        UpdateEffect::Reconfigure(_)
    ));
    assert!(h.app.overlay().is_none());

    let rows = open(&mut h, serial());
    assert!(matches!(
        press(&mut h, cell_of(&rows, "Cancel")),
        UpdateEffect::None
    ));
    assert!(h.app.overlay().is_none());

    let rows = open(&mut h, Overlay::Help(HelpDialog::new()));
    press(&mut h, cell_of(&rows, "Close"));
    assert!(h.app.overlay().is_none());

    // MAX-274: the settings' `[key] Change` before it doesn't move the Close target
    let rows = open(&mut h, Overlay::Settings(SettingsDialog::new()));
    press(&mut h, cell_of(&rows, "Change"));
    assert!(h.app.overlay().is_some());
    press(&mut h, cell_of(&rows, "Close"));
    assert!(h.app.overlay().is_none());

    let rows = open(
        &mut h,
        Overlay::FilePath(FilePathDialog::new(Stream::Text, "x".into()).with_session_backup()),
    );
    // the stream row switches the stream (MAX-147)
    press(&mut h, cell_of(&rows, " full "));
    assert!(matches!(
        h.app.overlay(),
        Some(Overlay::FilePath(dialog)) if dialog.stream == Stream::Full
    ));
    let rows = h.draw();
    assert!(has(&rows, "x/"), "{rows:#?}");
    // so does the include row, with a session backup
    press(&mut h, cell_of(&rows, "since session start"));
    assert!(matches!(
        h.app.overlay(),
        Some(Overlay::FilePath(dialog)) if dialog.include_session == Some(true)
    ));
    let rows = h.draw();
    assert!(has(&rows, "[x] since session start"), "{rows:#?}");
    press(&mut h, cell_of(&rows, "Cancel"));
    assert!(h.app.overlay().is_none());

    // the screenshot format row switches the format (MAX-147)
    let rows = open(
        &mut h,
        Overlay::Screenshot(ScreenshotDialog::new(
            ScreenshotFormat::Text,
            "shot",
            Screenshot::default(),
        )),
    );
    press(&mut h, cell_of(&rows, " ansi "));
    assert!(matches!(
        h.app.overlay(),
        Some(Overlay::Screenshot(dialog)) if dialog.format == ScreenshotFormat::Ansi
    ));
    let rows = h.draw();
    assert!(has(&rows, "shot.ans"), "{rows:#?}");
    press(&mut h, cell_of(&rows, "Cancel"));
    assert!(h.app.overlay().is_none());

    let rows = open(&mut h, Overlay::DeviceDisconnected);
    assert!(matches!(
        press(&mut h, cell_of(&rows, "Quit")),
        UpdateEffect::Quit
    ));

    let rows = open(&mut h, Overlay::DeviceDetached);
    assert!(matches!(
        press(&mut h, cell_of(&rows, "Reattach")),
        UpdateEffect::ToggleAttach
    ));
    // the last cell of an odd-width centered hint line: the paragraph's own centering
    let rows = open(&mut h, Overlay::DeviceDetached);
    let (x, y) = cell_of(&rows, "Quit");
    assert!(matches!(press(&mut h, (x + 3, y)), UpdateEffect::Quit));
}

/// A click in a popup picks the part under it: a help tab, a setting (toggled), a serial
/// field (a second click cycles it), a resize field. A click outside closes the popup, but
/// not a connection alert, where closing quits (MAX-113).
#[test]
fn mouse_clicks_in_popups() {
    use crate::link::serial::Parity;
    use crate::overlays::{HelpCategory, LineSettingField, ResizeField};
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    let open = |h: &mut Harness, overlay| {
        h.app.update(Action::App(AppAction::OpenOverlay(overlay)));
        h.draw()
    };

    // the tabs overflow below 80 columns (MAX-274): at 70 only the last one hides
    h.terminal.backend_mut().resize(70, 24);
    let rows = open(&mut h, Overlay::Help(HelpDialog::new()));
    click(&mut h, cell_of(&rows, "Search"));
    assert!(
        matches!(h.app.overlay(), Some(Overlay::Help(d)) if d.category == HelpCategory::Search)
    );
    // the tabs overflow the popup: the arrow picks the hidden one past it (MAX-12)
    assert!(!has(&rows, "Dialog"), "{rows:#?}");
    click(&mut h, cell_of(&rows, "▶"));
    assert!(
        matches!(h.app.overlay(), Some(Overlay::Help(d)) if d.category == HelpCategory::Dialog)
    );
    let rows = h.draw();
    assert!(has(&rows, "Dialog") && !has(&rows, "▶"), "{rows:#?}");
    let (x, y) = cell_of(&rows, "Copy");
    click(&mut h, (x + 3, y));
    assert!(
        matches!(h.app.overlay(), Some(Overlay::Help(d)) if d.category == HelpCategory::CopyMode)
    );
    let rows = h.draw();
    click(&mut h, cell_of(&rows, "◀"));
    assert!(
        matches!(h.app.overlay(), Some(Overlay::Help(d)) if d.category == HelpCategory::Prefix)
    );
    click(&mut h, (0, 0));
    assert!(h.app.overlay().is_none());
    h.terminal.backend_mut().resize(80, 24);

    let rows = open(&mut h, Overlay::Settings(SettingsDialog::new()));
    assert!(!h.app.settings().local_echo);
    click(&mut h, cell_of(&rows, "Local Echo"));
    assert!(h.app.settings().local_echo);
    assert!(h.app.overlay().is_some());

    let rows = open(
        &mut h,
        Overlay::LinkSettings(LineSettingsDialog::new(&LinkConfig::default())),
    );
    let parity = cell_of(&rows, "Parity");
    click(&mut h, parity);
    click(&mut h, parity);
    match h.app.overlay() {
        Some(Overlay::LinkSettings(d)) => {
            assert_eq!(d.selected_field, LineSettingField::Parity);
            assert_ne!(d.line.framing.parity, Parity::None);
        }
        _ => panic!("serial popup closed"),
    }

    let rows = open(&mut h, Overlay::TerminalSize(ResizeDialog::new(24, 80)));
    click(&mut h, cell_of(&rows, "Columns"));
    assert!(
        matches!(h.app.overlay(), Some(Overlay::TerminalSize(d)) if d.active_field == ResizeField::Cols)
    );

    open(&mut h, Overlay::DeviceDisconnected);
    click(&mut h, (0, 0));
    assert!(matches!(h.app.overlay(), Some(Overlay::DeviceDisconnected)));
}

/// MAX-134: in the serial popup, a click on a field's `<` or `>` selects it and steps its
/// value back or forth; a click elsewhere on the row still selects, then cycles.
/// How: the parity row's `>` twice and `<` once, from the baud rate selected; then the
/// stop bits' `<`.
#[test]
fn serial_popup_arrows() {
    use crate::link::serial::Parity;
    use crate::overlays::LineSettingField;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::LinkSettings(
            LineSettingsDialog::new(&LinkConfig::default()),
        ))));
    let rows = h.draw();
    // the arrows of a row: its first `<` and its last `>`
    let arrows = |rows: &[String], label: &str| {
        let y = cell_of(rows, label).1;
        let row: Vec<char> = rows[y as usize].chars().collect();
        let left = row.iter().position(|&c| c == '<').unwrap() as u16;
        let right = row.iter().rposition(|&c| c == '>').unwrap() as u16;
        ((left, y), (right, y))
    };
    let dialog = |h: &Harness| match h.app.overlay() {
        Some(Overlay::LinkSettings(d)) => d.clone(),
        _ => panic!("serial popup closed"),
    };
    let parity = dialog(&h).line.framing.parity;
    assert_eq!(parity, Parity::None);

    let (left, right) = arrows(&rows, "Parity");
    click(&mut h, right);
    assert_eq!(dialog(&h).selected_field, LineSettingField::Parity);
    assert_eq!(dialog(&h).line.framing.parity, Parity::Even);
    click(&mut h, right);
    assert_eq!(dialog(&h).line.framing.parity, Parity::Odd);
    click(&mut h, left);
    assert_eq!(dialog(&h).line.framing.parity, Parity::Even);

    let rows = h.draw();
    let (left, _) = arrows(&rows, "Stop Bits");
    let stop_bits = dialog(&h).line.framing.stop_bits;
    click(&mut h, left);
    assert_eq!(dialog(&h).selected_field, LineSettingField::StopBits);
    assert_ne!(dialog(&h).line.framing.stop_bits, stop_bits);
}

/// MAX-134: in the resize popup the sideways wheel (Shift + wheel too) steps the active
/// number, kept from 1 up, and only digits can be typed or pasted (4 at most).
/// How: Shift + wheel down and up, the side wheel, on the rows field at 24; a letter and a
/// digit typed, a mixed paste, then down to 1.
#[test]
fn resize_popup_wheel_and_digits() {
    use crossterm::event::KeyCode::Char;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::TerminalSize(
            ResizeDialog::new(24, 80),
        ))));
    let rows = h.draw();
    let at = cell_of(&rows, "Rows");
    let rows_value = |h: &Harness| match h.app.overlay() {
        Some(Overlay::TerminalSize(d)) => d.rows_input.value().to_string(),
        _ => panic!("resize popup closed"),
    };
    let wheel = |h: &mut Harness, kind, modifiers| {
        let action = crate::inputs::handle_event(mouse(kind, at, modifiers), &h.app);
        h.app.update(action);
    };

    wheel(&mut h, MouseEventKind::ScrollDown, KeyModifiers::SHIFT);
    assert_eq!(rows_value(&h), "25");
    wheel(&mut h, MouseEventKind::ScrollUp, KeyModifiers::SHIFT);
    wheel(&mut h, MouseEventKind::ScrollLeft, KeyModifiers::NONE);
    assert_eq!(rows_value(&h), "23");
    wheel(&mut h, MouseEventKind::ScrollRight, KeyModifiers::NONE);
    assert_eq!(rows_value(&h), "24");

    key_do(&mut h, Char('x'), KeyModifiers::NONE);
    key_do(&mut h, Char('0'), KeyModifiers::NONE);
    assert_eq!(rows_value(&h), "240");
    h.app
        .update(Action::Overlay(DialogAction::Paste("a1".to_string())));
    assert_eq!(rows_value(&h), "2401");

    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::TerminalSize(
            ResizeDialog::new(2, 80),
        ))));
    for _ in 0..3 {
        wheel(&mut h, MouseEventKind::ScrollLeft, KeyModifiers::NONE);
    }
    assert_eq!(rows_value(&h), "1");
}

/// MAX-141: sending returns to the live view, receiving never moves a scrolled one; the
/// `new_data` condition is on while data arrived scrolled up, unseen. Line mode: typing in
/// the TX box keeps the view, Enter returns. Terminal mode: a key or a paste returns, a key
/// that sends nothing doesn't. The default templates don't use it.
/// How: a bar showing `NEW` on `new_data`, 30 lines, scrolled up 3, then RX, keys, Enter,
/// paste, in each mode.
#[test]
fn sending_returns_receiving_doesnt() {
    use crate::inputs::{LineInputAction, TerminalAction};
    use crossterm::event::{KeyCode, KeyEvent};
    let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
    for mode in [Mode::Line, Mode::Terminal] {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 10, |s| {
            s.mode = mode;
        });
        let mut config = h.app.settings().ui.status_bar.clone();
        config.center = "[NEW](new_data?warn:hide)".to_string();
        h.status_bar = CompiledStatusBar::new(&config, &h.theme);
        for i in 0..30 {
            h.app.feed_rx(format!("line {i}\r\n").as_bytes());
        }
        let new_data = |h: &mut Harness| h.draw()[9].contains("NEW");
        let offset = |h: &Harness| h.app.scroll_status().offset_from_bottom;
        assert!(!new_data(&mut h), "{mode:?} live");
        h.scroll(HistoryAction::ScrollUp(3));
        assert!(!new_data(&mut h), "{mode:?} scrolled, nothing new");
        assert!(offset(&h) > 0, "{mode:?}");
        let shown = h.draw()[..9].to_vec();

        h.app.feed_rx(b"more\r\nand more\r\n");
        assert!(new_data(&mut h), "{mode:?} new data");
        assert_eq!(h.draw()[..9], shown, "{mode:?} the view stays");

        match mode {
            Mode::Line => {
                h.app
                    .update(Action::LineInput(LineInputAction::HandleKey(key(
                        KeyCode::Char('x'),
                    ))));
                assert!(new_data(&mut h) && offset(&h) > 0, "typing keeps it");
                h.app.update(Action::LineInput(LineInputAction::Submit));
            }
            Mode::Terminal => {
                let caps = h.app.update(Action::Terminal(TerminalAction::Key(key(
                    KeyCode::CapsLock,
                ))));
                assert!(matches!(caps, UpdateEffect::None));
                assert!(new_data(&mut h) && offset(&h) > 0, "nothing sent");
                h.app
                    .update(Action::Terminal(TerminalAction::Key(key(KeyCode::Char(
                        'x',
                    )))));
            }
        }
        assert!(!new_data(&mut h), "{mode:?} seen");
        assert_eq!(offset(&h), 0, "{mode:?} back live");

        if mode == Mode::Terminal {
            h.scroll(HistoryAction::ScrollUp(3));
            h.draw();
            assert!(offset(&h) > 0);
            h.app
                .update(Action::Terminal(TerminalAction::Paste("ls".to_string())));
            assert_eq!(offset(&h), 0, "a paste returns");
        }
    }

    let d = crate::configs::StatusBarConfig::default();
    for template in [&d.left, &d.center, &d.right] {
        assert!(!template.contains("new_data"));
    }
}

/// MAX-142: the history's scrollbar takes the mouse: `▲` / `▼` scroll a row and repeat
/// while held, a press on the track puts the thumb there (its top row: the top, its bottom
/// row: the live view), the thumb dragged moves the view, off the scrollbar's column and
/// past its ends too; the arrows and the thumb take the hover style.
/// How: 40 lines in line mode, 80x12 without borders, then 60 lines in terminal mode.
#[test]
fn scrollbar_mouse() {
    use ratatui::style::Modifier;
    use std::time::{Duration, Instant};
    for mode in [Mode::Line, Mode::Terminal] {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
            s.mode = mode;
        });
        for i in 0..60 {
            h.app.feed_rx(format!("line {i:02}\r\n").as_bytes());
        }
        h.draw();
        let bar = h.app.frame_map().scrollbar.expect("a scrollbar");
        let (x, top, bottom) = (bar.area.x, bar.area.y, bar.area.bottom() - 1);
        let offset = |h: &mut Harness| {
            h.draw();
            h.app.scroll_status().offset_from_bottom
        };
        let press = |h: &mut Harness, at| mouse_do(h, MouseEventKind::Down(MouseButton::Left), at);
        let release = |h: &mut Harness, at| mouse_do(h, MouseEventKind::Up(MouseButton::Left), at);

        click(&mut h, (x, top));
        assert_eq!(offset(&mut h), 1, "{mode:?} ▲");
        click(&mut h, (x, bottom));
        assert_eq!(offset(&mut h), 0, "{mode:?} ▼");

        // held, it repeats after a while
        press(&mut h, (x, top));
        assert!(!h.app.scrollbar_repeat(Instant::now()));
        assert!(
            h.app
                .scrollbar_repeat(Instant::now() + Duration::from_millis(400))
        );
        release(&mut h, (x, top));
        assert!(!h.app.is_scrollbar_held());
        assert_eq!(offset(&mut h), 2, "{mode:?} repeated");

        click(&mut h, (x, top + 1));
        let max = h.app.scroll_status().max_scroll;
        assert_eq!(offset(&mut h), max, "{mode:?} track top");
        assert!(
            h.draw().iter().any(|row| row.contains("line 00")),
            "{mode:?}"
        );
        click(&mut h, (x, bottom - 1));
        assert_eq!(offset(&mut h), 0, "{mode:?} track bottom");

        // the thumb, at the bottom while live, dragged
        let bar = h.app.frame_map().scrollbar.unwrap();
        let (first, _) = bar.thumb();
        let thumb = top + 1 + first as u16;
        press(&mut h, (x, thumb));
        mouse_do(
            &mut h,
            MouseEventKind::Drag(MouseButton::Left),
            (x, top + 3),
        );
        let middle = offset(&mut h);
        assert!(0 < middle && middle < max, "{mode:?} {middle}/{max}");
        mouse_do(
            &mut h,
            MouseEventKind::Drag(MouseButton::Left),
            (5, top + 3),
        );
        assert_eq!(offset(&mut h), middle, "{mode:?} off the column");
        mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), (5, 0));
        assert_eq!(offset(&mut h), max, "{mode:?} above");
        mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), (5, 11));
        assert_eq!(offset(&mut h), 0, "{mode:?} below");
        release(&mut h, (5, 11));
        assert!(!h.app.is_scrollbar_held());

        // the hover: the arrow, then the whole thumb
        let reversed = |h: &Harness, y| {
            h.terminal.backend().buffer()[(x, y)]
                .modifier
                .contains(Modifier::REVERSED)
        };
        let moved = |h: &mut Harness, at| {
            let event = mouse(MouseEventKind::Moved, at, KeyModifiers::NONE);
            let action = crate::inputs::handle_event(event, &h.app);
            h.app.update(action);
            h.draw();
        };
        moved(&mut h, (x, top));
        assert!(reversed(&h, top) && !reversed(&h, top + 1), "{mode:?}");
        let (first, length) = h.app.frame_map().scrollbar.unwrap().thumb();
        moved(&mut h, (x, top + 1 + first as u16));
        for row in 0..length as u16 {
            assert!(reversed(&h, top + 1 + first as u16 + row), "{mode:?} thumb");
        }
    }

    // line mode with entries 3 rows high: a press on the track lands on the exact row
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    for i in 0..20 {
        h.feed(format!("{i:02} {}\r\n", "x".repeat(150)).as_bytes());
    }
    h.draw();
    let bar = h.app.frame_map().scrollbar.unwrap();
    for row in 1..bar.area.height - 1 {
        click(&mut h, (bar.area.x, bar.area.y + row));
        h.draw();
        let (_, length) = bar.thumb();
        let first = row as isize - 1 - (length / 2) as isize;
        let expected = bar.max - bar.position_at(first);
        assert_eq!(
            h.app.scroll_status().offset_from_bottom,
            expected,
            "row {row}"
        );
    }

    // nothing to scroll: no scrollbar, a click there goes to the history as before
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.feed(b"one\r\n");
    h.draw();
    assert!(h.app.frame_map().scrollbar.is_none());
    click(&mut h, (79, 0));
    assert!(!h.app.is_scrollbar_held());
}

/// A click in the search bar's query moves its cursor to the clicked char, the end past
/// the text; a click on the bar's label leaves it. Without borders in line mode, and in the
/// history's bottom border in terminal mode.
/// How: "hello world" pasted in the query, clicks on "world", past its end and on
/// the "/" before it, the cursor's index and its cell on screen.
#[test]
fn mouse_click_in_the_search_query() {
    for (mode, borders) in [(Mode::Line, false), (Mode::Terminal, true)] {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
            s.mode = mode;
            s.ui.show_borders = borders;
        });
        h.feed(b"one\r\n");
        h.app
            .terminal_mode
            .process_rx(TextEncoding::Utf8, b"one\r\n");
        h.draw();
        h.app.update(Action::Search(SearchModeAction::Start(
            SearchDirection::Forward,
        )));
        h.app.update(Action::Search(SearchModeAction::Paste(
            "hello world".to_string(),
        )));
        let cursor = |h: &Harness| match mode {
            Mode::Line => h.app.line_mode.search().query.cursor(),
            Mode::Terminal => h.app.terminal_mode.search().query.cursor(),
        };
        let rows = h.draw();
        let world = cell_of(&rows, "world");
        click(&mut h, world);
        assert_eq!(cursor(&h), 6, "{mode:?}");
        h.draw();
        assert_eq!(cursor_cell(&mut h), world, "{mode:?}");

        click(&mut h, (world.0 + 5, world.1));
        assert_eq!(cursor(&h), 11, "{mode:?}");
        click(&mut h, cell_of(&rows, "/hello"));
        assert_eq!(cursor(&h), 11, "{mode:?}");
        assert!(h.app.is_search_active(), "{mode:?}");
    }
}

/// A click in the TX input moves its cursor to the clicked char (the end past the text),
/// and leaves copy mode for it.
#[test]
fn mouse_click_in_the_tx_input() {
    use crate::inputs::LineInputAction;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 60, 12);
    h.feed(b"one\r\n");
    h.app.update(Action::LineInput(LineInputAction::Paste(
        "hello world".into(),
    )));
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "world");

    click(&mut h, (x, y));
    assert_eq!(h.app.line_mode.input().cursor(), 6);
    h.draw();
    assert_eq!(cursor_cell(&mut h), (x, y));

    click(&mut h, (x + 30, y));
    assert_eq!(h.app.line_mode.input().cursor(), 11);

    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    h.draw();
    click(&mut h, (x + 1, y));
    assert!(!h.app.line_mode.copy_state().active);
    assert_eq!(h.app.line_mode.input().cursor(), 7);

    // an input wider than the prompt is scrolled: the click counts the scroll
    let long: String = (0..30).map(|i| format!("a{i:02} ")).collect();
    h.app.update(Action::LineInput(LineInputAction::ClearLine));
    h.app
        .update(Action::LineInput(LineInputAction::Paste(long.clone())));
    let rows = h.draw();
    click(&mut h, cell_of(&rows, "a27"));
    assert_eq!(h.app.line_mode.input().cursor(), long.find("a27").unwrap());
}

/// MAX-145: an input wider than the prompt shows a mark on each edge hiding text, `◀` on
/// the left and `▶` on the right, never on the cursor's cell; the prefix stays. The view
/// stays while the cursor moves in it, and scrolls by one when the cursor pushes past an
/// edge. A text that fits has none.
/// How: 100 digits in a 36-column prompt, the cursor at the end, moved left to the left
/// mark and once more, at the start, then 40 columns in; the input cleared to "abc".
#[test]
fn prompt_marks_hidden_text() {
    use crate::inputs::LineInputAction;
    use crossterm::event::KeyCode::{Home, Left, Right};
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 38, 12);
    let digits: String = (0..100).map(|i| char::from(b'0' + i % 10)).collect();
    h.app
        .update(Action::LineInput(LineInputAction::Paste(digits)));
    // the prompt's row from its prefix, and the cursor's column in the text
    let prompt = |h: &mut Harness| {
        let rows = h.draw();
        let area = h.app.frame_map().prompt.unwrap().text_area;
        assert_eq!(area.width, 36);
        let row: String = rows[area.y as usize]
            .chars()
            .skip(area.x as usize - 2)
            .take(area.width as usize + 2)
            .collect();
        (row, cursor_cell(h).0 - area.x)
    };

    // the mark, the last 34 digits, the cursor after them
    let (row, cursor) = prompt(&mut h);
    assert_eq!(row, "> ◀6789012345678901234567890123456789 ");
    assert_eq!(cursor, 35);

    // the view stays up to the left mark, then scrolls by one
    for _ in 0..34 {
        key_do(&mut h, Left, KeyModifiers::NONE);
    }
    let (row, cursor) = prompt(&mut h);
    assert_eq!(row, "> ◀6789012345678901234567890123456789 ");
    assert_eq!(cursor, 1);
    key_do(&mut h, Left, KeyModifiers::NONE);
    let (row, cursor) = prompt(&mut h);
    assert_eq!(row, "> ◀5678901234567890123456789012345678▶");
    assert_eq!(cursor, 1);

    key_do(&mut h, Home, KeyModifiers::NONE);
    let (row, cursor) = prompt(&mut h);
    assert_eq!(row, "> 01234567890123456789012345678901234▶");
    assert_eq!(cursor, 0);

    // on digit 40, in the last cell before the right mark
    for _ in 0..40 {
        key_do(&mut h, Right, KeyModifiers::NONE);
    }
    let (row, cursor) = prompt(&mut h);
    assert_eq!(row, "> ◀7890123456789012345678901234567890▶");
    assert_eq!(cursor, 34);

    h.app.update(Action::LineInput(LineInputAction::ClearLine));
    h.app
        .update(Action::LineInput(LineInputAction::Paste("abc".into())));
    let (row, _) = prompt(&mut h);
    assert_eq!(row.trim_end(), "> abc");
}

/// Terminal mode: once the remote program asks for the mouse (here DECSET 1000 + 1006),
/// events on the grid are sent to it as SGR reports; with copy mode on, scrolled into the
/// history, or before it asks, the mouse acts on maxicom (MAX-113).
#[test]
fn mouse_forwarded_to_a_remote_program() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 30, |s| {
        s.mode = Mode::Terminal;
    });
    let feed = |h: &mut Harness, bytes: &[u8]| {
        h.app.terminal_mode.process_rx(TextEncoding::Utf8, bytes);
        h.draw();
    };
    feed(&mut h, b"hello");
    let area = h.app.frame_areas().content;
    let at = (area.x + 4, area.y + 2);
    let press = MouseEventKind::Down(MouseButton::Left);
    let sent = |h: &mut Harness, kind| match mouse_do(h, kind, at) {
        UpdateEffect::Transmit(bytes) => Some(bytes),
        _ => None,
    };

    // maxicom's, a plain press waiting for a drag to enter copy mode
    assert_eq!(sent(&mut h, press), None);
    assert!(h.app.pending_press_side().is_some());
    mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), at);

    feed(&mut h, b"\x1b[?1000h\x1b[?1006h");
    assert_eq!(sent(&mut h, press).unwrap(), b"\x1b[<0;5;3M");
    let release = MouseEventKind::Up(MouseButton::Left);
    assert_eq!(sent(&mut h, release).unwrap(), b"\x1b[<0;5;3m");
    assert_eq!(
        sent(&mut h, MouseEventKind::ScrollUp).unwrap(),
        b"\x1b[<64;5;3M"
    );
    // not reported in this mode, and not acted on locally either
    let drag = MouseEventKind::Drag(MouseButton::Left);
    assert_eq!(sent(&mut h, drag), None);
    assert!(!h.app.terminal_mode.copy_state().active);

    // copy mode on: the mouse is maxicom's
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    h.draw();
    assert_eq!(sent(&mut h, press), None);
    h.app.update(Action::CopyMode(CopyModeAction::Exit));

    // scrolled into the history: the wheel scrolls it
    feed(&mut h, &b"line\r\n".repeat(40));
    h.app.update(Action::History(HistoryAction::ScrollUp(3)));
    h.draw();
    assert_eq!(sent(&mut h, MouseEventKind::ScrollUp), None);
    assert!(h.app.terminal_mode.vt100_screen().scrollback() > 0);
}

/// 60 numbered lines, mark a on "line 19" and b on "line 39" as they arrive, the live view
/// drawn: the harness and the history's text rows count (MAX-164)
fn marked_lines() -> (Harness, usize) {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 40, 12);
    for i in 0..60 {
        h.feed(format!("line {i:02}\r\n").as_bytes());
        match i {
            19 => assert_eq!(h.app.line_mode.add_mark('a'), Some(19)),
            39 => assert_eq!(h.app.line_mode.add_mark('b'), Some(39)),
            _ => {}
        }
    }
    h.draw();
    let height = h.app.frame_areas().content.height as usize;
    (h, height)
}

/// MAX-164: out of copy mode a mark jump only scrolls: the mark's line on the view's middle
/// row, no copy mode; an unset mark moves nothing.
/// How: from the live view, jump to a, then to b, then to the unset z.
#[test]
fn mark_jump_centers_the_view() {
    let (mut h, height) = marked_lines();
    assert_eq!(h.app.line_mode.jump_to_mark('a'), Some(19));
    let rows = text_rows(&mut h, height);
    assert_eq!(rows[height / 2], "a line 19", "{rows:#?}");
    assert!(!h.app.is_copy_mode_active());

    h.app.line_mode.jump_to_mark('b');
    let rows = text_rows(&mut h, height);
    assert_eq!(rows[height / 2], "b line 39", "{rows:#?}");

    assert_eq!(h.app.line_mode.jump_to_mark('z'), None);
    assert_eq!(text_rows(&mut h, height), rows);
}

/// MAX-164: in copy mode a mark jump moves the copy cursor to the start of the mark's line,
/// which the view shows centered.
/// How: copy mode from the live view, jump to a.
#[test]
fn mark_jump_moves_the_copy_cursor() {
    let (mut h, height) = marked_lines();
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    h.draw();
    h.app.line_mode.jump_to_mark('a');
    let cursor = h.app.line_mode.copy_state().cursor;
    assert_eq!((cursor.line_idx, cursor.char_idx), (19, 0));
    let rows = text_rows(&mut h, height);
    assert_eq!(rows[height / 2], "a line 19", "{rows:#?}");
}

/// MAX-164: previous / next mark walk the marks from the view's middle line, or from the copy
/// cursor in copy mode; past the last one nothing moves.
/// How: from the live view (middle around line 55) previous twice, once more, then next; in
/// copy mode from the live view's last line, previous twice, next twice.
#[test]
fn previous_and_next_mark() {
    let (mut h, height) = marked_lines();
    let walk = |h: &mut Harness, forward| {
        let letter = h.app.line_mode.jump_to_adjacent_mark(forward);
        (letter, text_rows(h, height)[height / 2].clone())
    };
    assert_eq!(walk(&mut h, false), (Some('b'), "b line 39".to_string()));
    assert_eq!(walk(&mut h, false), (Some('a'), "a line 19".to_string()));
    assert_eq!(walk(&mut h, false), (None, "a line 19".to_string()));
    assert_eq!(walk(&mut h, true), (Some('b'), "b line 39".to_string()));

    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    let line = |h: &Harness| h.app.line_mode.copy_state().cursor.line_idx;
    assert_eq!(h.app.line_mode.jump_to_adjacent_mark(false), Some('b'));
    assert_eq!(line(&h), 39);
    assert_eq!(h.app.line_mode.jump_to_adjacent_mark(false), Some('a'));
    assert_eq!(line(&h), 19);
    assert_eq!(h.app.line_mode.jump_to_adjacent_mark(true), Some('b'));
    assert_eq!(h.app.line_mode.jump_to_adjacent_mark(true), None);
    assert_eq!(line(&h), 39);
}

/// Terminal mode, 60 numbered lines, mark a on "line 19" and b on "line 39" as the cursor
/// reaches them, the live view drawn: the harness and the history's rows count (MAX-164)
fn terminal_marked_lines() -> (Harness, usize) {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 40, 12, |s| {
        s.mode = Mode::Terminal;
    });
    h.draw();
    for i in 0..60 {
        let sep = if i == 0 { "" } else { "\r\n" };
        let line = format!("{sep}line {i:02}");
        h.app
            .terminal_mode
            .process_rx(TextEncoding::Utf8, line.as_bytes());
        if matches!(i, 19 | 39) {
            let letter = if i == 19 { 'a' } else { 'b' };
            assert!(h.app.terminal_mode.add_mark(letter).is_some());
        }
    }
    h.draw();
    let height = h.app.frame_areas().content.height as usize;
    (h, height)
}

/// The terminal view's middle row: a jump centers its row there (MAX-164)
fn terminal_middle_row(h: &mut Harness, height: usize) -> String {
    let rows = text_rows(h, height);
    rows[(height - 1) / 2].clone()
}

/// MAX-164: in terminal mode, out of copy mode, a mark jump only scrolls: the mark's row on
/// the view's middle row, no copy mode; an unset mark moves nothing.
/// How: from the live view, jump to a, then to b, then to the unset z.
#[test]
fn terminal_mark_jump_centers_the_view() {
    let (mut h, height) = terminal_marked_lines();
    assert!(h.app.terminal_mode.jump_to_mark('a').is_some());
    assert_eq!(terminal_middle_row(&mut h, height), "line 19");
    assert!(!h.app.is_copy_mode_active());

    h.app.terminal_mode.jump_to_mark('b');
    assert_eq!(terminal_middle_row(&mut h, height), "line 39");

    let rows = text_rows(&mut h, height);
    assert_eq!(h.app.terminal_mode.jump_to_mark('z'), None);
    assert_eq!(text_rows(&mut h, height), rows);
}

/// MAX-164: in terminal copy mode a mark jump moves the copy cursor to the start of the mark's
/// row, which the view shows centered.
/// How: copy mode from the live view, jump to a.
#[test]
fn terminal_mark_jump_moves_the_copy_cursor() {
    let (mut h, height) = terminal_marked_lines();
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    h.draw();
    let a = h.app.terminal_mode.jump_to_mark('a').unwrap();
    let cursor = h.app.terminal_mode.copy_state().cursor;
    assert_eq!((cursor.line_idx, cursor.char_idx), (a, 0));
    assert_eq!(terminal_middle_row(&mut h, height), "line 19");
}

/// MAX-164: in terminal mode previous / next mark walk the marks from the view's middle row,
/// or from the copy cursor in copy mode; past the last one nothing moves.
/// How: from the live view previous twice, once more, then next; copy mode from the live
/// view, previous twice, next twice.
#[test]
fn terminal_previous_and_next_mark() {
    let (mut h, height) = terminal_marked_lines();
    let walk = |h: &mut Harness, forward| {
        let letter = h.app.terminal_mode.jump_to_adjacent_mark(forward);
        (letter, terminal_middle_row(h, height))
    };
    assert_eq!(walk(&mut h, false), (Some('b'), "line 39".to_string()));
    assert_eq!(walk(&mut h, false), (Some('a'), "line 19".to_string()));
    assert_eq!(walk(&mut h, false), (None, "line 19".to_string()));
    assert_eq!(walk(&mut h, true), (Some('b'), "line 39".to_string()));

    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    let marks = h.app.terminal_mode.marks().clone();
    let line = |h: &Harness| h.app.terminal_mode.copy_state().cursor.line_idx;
    assert_eq!(h.app.terminal_mode.jump_to_adjacent_mark(false), Some('b'));
    assert_eq!(Some(line(&h)), marks.get('b'));
    assert_eq!(h.app.terminal_mode.jump_to_adjacent_mark(false), Some('a'));
    assert_eq!(Some(line(&h)), marks.get('a'));
    assert_eq!(h.app.terminal_mode.jump_to_adjacent_mark(true), Some('b'));
    assert_eq!(h.app.terminal_mode.jump_to_adjacent_mark(true), None);
    assert_eq!(Some(line(&h)), marks.get('b'));
}

/// MAX-164: from a scrolled view (no copy mode) a mark goes on the line on the view's middle
/// row, what is looked at, not on the last line received.
/// How: the marked lines scrolled up 20 rows, mark c, then the line on the middle row.
#[test]
fn mark_from_a_scrolled_view_takes_its_middle_line() {
    let (mut h, height) = marked_lines();
    h.scroll(HistoryAction::ScrollUp(20));
    let middle = text_rows(&mut h, height)[height / 2].clone();
    let line = h.app.line_mode.add_mark('c').unwrap();
    assert_eq!(middle, format!("│ line {line:02}"));
    assert!(line < 59, "{line}");
}

/// MAX-164: in terminal mode, from a scrolled view (no copy mode) a mark goes on the row on
/// the view's middle row, not on the terminal cursor's.
/// How: the marked lines scrolled up 20 rows, mark c, then jump back to it from the live view.
#[test]
fn terminal_mark_from_a_scrolled_view_takes_its_middle_row() {
    let (mut h, height) = terminal_marked_lines();
    h.scroll(HistoryAction::ScrollUp(20));
    let middle = terminal_middle_row(&mut h, height);
    assert!(h.app.terminal_mode.add_mark('c').is_some());
    h.scroll(HistoryAction::ScrollToBottom);
    h.draw();
    h.app.terminal_mode.jump_to_mark('c');
    assert_eq!(terminal_middle_row(&mut h, height), middle);
    assert_ne!(middle, "line 59");
}

/// MAX-164: the marks popup lists the marks by line, each with its letter, its line's time
/// and text, the buttons in its bottom border; a click on another row selects it, a second
/// click jumps there: the popup closes, the line centered. Empty, it says how to add one.
/// How: the marked lines (a on 19, b on 39, both received now), the popup opened by its
/// action; then a fresh harness.
#[test]
fn marks_popup_lists_and_jumps() {
    let (mut h, height) = marked_lines();
    h.app.update(KeyBindingAction::Marks.to_action(&h.app));
    let rows = h.draw();
    let time = crate::clock::format(jiff::Timestamp::now(), "%H:%M");
    let row_a = rows.iter().find(|row| row.contains("a  ")).cloned();
    let row_a = row_a.expect("a row for a");
    assert!(
        row_a.contains("line 19") && row_a.contains(&time),
        "{rows:#?}"
    );
    assert!(has(&rows, "line 39"), "{rows:#?}");
    assert!(has(&rows, "Enter Jump · Delete Remove"), "{rows:#?}");

    click(&mut h, cell_of(&rows, "line 39"));
    assert!(h.app.overlay().is_some());
    click(&mut h, cell_of(&rows, "line 39"));
    assert!(h.app.overlay().is_none());
    assert_eq!(text_rows(&mut h, height)[height / 2], "b line 39");

    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 24);
    h.app.update(KeyBindingAction::Marks.to_action(&h.app));
    let rows = h.draw();
    assert!(
        has(&rows, "No mark yet: Ctrl-a , then a letter marks a line"),
        "{rows:#?}"
    );
}

/// MAX-164: the right-click menu has "Add mark" on a scrolled view or in copy mode only: it
/// marks the line clicked with the first free letter; opened off the history, the line a mark
/// takes anyway (in copy mode the cursor's). "Marks…" is there in any view while there are
/// marks, and opens the popup.
/// How: a right-click with no mark; the marked lines (a and b taken) on the live view, then
/// scrolled up on a history row; then in copy mode on the status bar.
#[test]
fn right_click_menu_adds_a_mark() {
    let right_click = |h: &mut Harness, at| {
        mouse_do(h, MouseEventKind::Down(MouseButton::Right), at);
        h.draw()
    };
    let mut none = Harness::line_mode(LineDisplayMode::Pretty, 40, 30);
    let rows = right_click(&mut none, (10, 3));
    assert!(
        !has(&rows, "Marks…") && !has(&rows, "Add mark"),
        "{rows:#?}"
    );

    let (mut h, height) = marked_lines();
    let rows = right_click(&mut h, (10, 3));
    assert!(!has(&rows, "Add mark"), "{rows:#?}");
    click(&mut h, cell_of(&rows, "Marks…"));
    assert!(matches!(h.app.overlay(), Some(Overlay::Marks(_))));
    h.app.close_overlay();

    h.scroll(HistoryAction::ScrollUp(20));
    let rows = text_rows(&mut h, height);
    let line: usize = rows[2]["│ line ".len()..].parse().unwrap();
    let rows = right_click(&mut h, (10, 2));
    assert!(has(&rows, "Marks…"), "{rows:#?}");
    click(&mut h, cell_of(&rows, "Add mark"));
    assert_eq!(h.app.line_mode.marks().get('c'), Some(line));
    let toasts = h.app.notifications.active_toasts();
    assert_eq!(toasts.last().unwrap().message, "mark c");

    let rows = right_click(&mut h, (10, 2));
    click(&mut h, cell_of(&rows, "Marks…"));
    assert!(matches!(h.app.overlay(), Some(Overlay::Marks(_))));
    h.app.close_overlay();

    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    h.draw();
    let cursor = h.app.line_mode.copy_state().cursor.line_idx;
    let rows = right_click(&mut h, (5, 11));
    click(&mut h, cell_of(&rows, "Add mark"));
    assert_eq!(h.app.line_mode.marks().get('d'), Some(cursor));
}

/// `prefix_rows`' lines with mark b on "short" and a on the wrapped line (MAX-164)
fn marked_prefix_rows(tweak: impl FnOnce(&mut SettingsConfig)) -> Vec<String> {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 40, 12, |s| {
        s.line_mode.prefix_place = crate::configs::settings::PrefixPlace::Border;
        tweak(s);
    });
    h.feed(b"short\r\n");
    h.feed(format!("{}\r\n", "word ".repeat(10)).as_bytes());
    h.feed(b"part");
    h.app.line_mode.add_mark_at('b', 0);
    h.app.line_mode.add_mark_at('a', 1);
    h.draw()
}

/// MAX-164: a mark's letter goes where the rows' markers are, next to the text: on the
/// prefix's first column (the bar after the timestamp, or the inset prefix's), with borders
/// too; else the left border's cell, or without borders the marks' own column. A wrapped row
/// keeps its `┆`. With `none` and no borders there is no such place: no letter, the text is
/// never covered. `[ui.marks] letters = false` shows none.
/// How: the prefix rows with marks, in each place.
#[test]
fn mark_letters_in_the_left_column() {
    let rows = marked_prefix_rows(|s| s.ui.show_borders = true);
    let short = rows.iter().position(|row| row.contains("short")).unwrap();
    assert!(rows[short].starts_with("bshort"), "{rows:#?}");
    assert!(rows[short + 1].starts_with("aword word"), "{rows:#?}");
    assert!(rows[short + 2].starts_with("┆word"), "{rows:#?}");

    let rows = marked_prefix_rows(|_| {});
    let short = rows.iter().position(|row| row.contains("short")).unwrap();
    assert!(rows[short].starts_with("bshort"), "{rows:#?}");
    assert!(rows[short + 1].starts_with("aword word"), "{rows:#?}");
    assert!(rows[short + 2].starts_with("┆word"), "{rows:#?}");

    let rows = marked_prefix_rows(|s| {
        s.line_mode.prefix_place = crate::configs::settings::PrefixPlace::None;
    });
    let short = rows.iter().position(|row| row.contains("short")).unwrap();
    assert!(rows[short].starts_with("short"), "{rows:#?}");
    assert!(rows[short + 1].starts_with("word word"), "{rows:#?}");

    let rows = marked_prefix_rows(|s| {
        s.show_timestamps = true;
        s.timestamp_format = String::from("%M:%S");
        s.refresh_timestamp_width();
    });
    let short = rows.iter().position(|row| row.contains("short")).unwrap();
    let after_time = |row: usize| rows[row].chars().skip(5).collect::<String>();
    assert!(after_time(short + 1).starts_with("aword"), "{rows:#?}");
    assert!(after_time(short + 2).starts_with("┆word"), "{rows:#?}");

    // with borders and timestamps: on the bar after the time, the border stays plain
    let rows = marked_prefix_rows(|s| {
        s.ui.show_borders = true;
        s.show_timestamps = true;
        s.timestamp_format = String::from("%M:%S");
        s.refresh_timestamp_width();
    });
    let short = rows.iter().position(|row| row.contains("short")).unwrap();
    assert!(rows[short + 1].starts_with('│'), "{rows:#?}");
    let after_time = |row: usize| rows[row].chars().skip(6).collect::<String>();
    assert!(after_time(short + 1).starts_with("aword"), "{rows:#?}");

    let rows = marked_prefix_rows(|s| {
        s.line_mode.prefix_place = crate::configs::settings::PrefixPlace::Inset;
        s.line_mode.inset_prefix = crate::configs::settings::InsetPrefix::default();
    });
    let short = rows.iter().position(|row| row.contains("short")).unwrap();
    assert!(rows[short + 1].starts_with("a word"), "{rows:#?}");

    let rows = marked_prefix_rows(|s| {
        s.ui.show_borders = true;
        s.ui.marks.letters = false;
    });
    let short = rows.iter().position(|row| row.contains("short")).unwrap();
    assert!(rows[short + 1].starts_with("│word word"), "{rows:#?}");
}

/// MAX-164: in terminal mode a mark's letter goes on the bar after the row's time, with
/// borders too; without timestamps in the left border's cell; with neither, none (the row's
/// first cell is tinted, `terminal_marks_tint_the_first_cell`).
/// How: three lines, b on the first, a on the cursor's; with borders, with timestamps, both.
#[test]
fn terminal_mark_letters_in_the_left_column() {
    let rows = |tweak: fn(&mut SettingsConfig)| {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 40, 12, |s| {
            s.mode = Mode::Terminal;
            tweak(s);
        });
        h.draw();
        h.app
            .terminal_mode
            .process_rx(TextEncoding::Utf8, b"one\r\ntwo\r\nthree");
        h.app.terminal_mode.add_mark('a');
        let one = h.app.terminal_mode.marks().get('a').unwrap() - 2;
        h.app.terminal_mode.add_mark_at('b', one);
        h.draw()
    };
    let shown = rows(|s| s.ui.show_borders = true);
    let one = shown.iter().position(|row| row.contains("one")).unwrap();
    assert!(shown[one].starts_with("bone"), "{shown:#?}");
    assert!(shown[one + 1].starts_with("│two"), "{shown:#?}");
    assert!(shown[one + 2].starts_with("athree"), "{shown:#?}");

    let shown = rows(|s| {
        s.show_timestamps = true;
        s.timestamp_format = String::from("%M:%S");
        s.refresh_timestamp_width();
    });
    let one = shown.iter().position(|row| row.contains("one")).unwrap();
    let after_time = |row: usize| shown[row].chars().skip(5).collect::<String>();
    assert!(after_time(one).starts_with("bone"), "{shown:#?}");
    assert!(after_time(one + 1).starts_with("│two"), "{shown:#?}");

    let shown = rows(|s| {
        s.ui.show_borders = true;
        s.show_timestamps = true;
        s.timestamp_format = String::from("%M:%S");
        s.refresh_timestamp_width();
    });
    let one = shown.iter().position(|row| row.contains("one")).unwrap();
    assert!(shown[one].starts_with('│'), "{shown:#?}");
    let after_time = |row: usize| shown[row].chars().skip(6).collect::<String>();
    assert!(after_time(one).starts_with("bone"), "{shown:#?}");

    let shown = rows(|_| {});
    let one = shown.iter().position(|row| row.contains("one")).unwrap();
    assert!(shown[one].starts_with("one"), "{shown:#?}");
}

/// MAX-164: a marked line taller than the view still shows its letter: on its first row shown,
/// the top wrapped row when its first one is above the view; the rows under keep their `┆`.
/// How: a line of 200 words marked from the live view, with borders: the view shows its last
/// rows only.
#[test]
fn mark_letter_on_the_first_row_shown() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 40, 12, |s| {
        s.line_mode.prefix_place = crate::configs::settings::PrefixPlace::Border;
        s.ui.show_borders = true;
    });
    h.feed(format!("{}\r\n", "word ".repeat(200)).as_bytes());
    h.draw();
    assert_eq!(h.app.line_mode.add_mark('a'), Some(0));
    let rows = h.draw();
    let top = h.app.frame_areas().content.y as usize;
    assert!(rows[top].starts_with("aword"), "{rows:#?}");
    assert!(rows[top + 1].starts_with("┆word"), "{rows:#?}");
    assert!(
        !rows.iter().any(|row| row.starts_with("│word")),
        "{rows:#?}"
    );
}

/// The letters on the history's scrollbar and their row in its track, top down (MAX-164)
fn scrollbar_letters(h: &mut Harness) -> Vec<(usize, char)> {
    let rows = h.draw();
    let area = h.app.frame_map().scrollbar.expect("a scrollbar").area;
    (1..area.height as usize - 1)
        .filter_map(|row| {
            let y = area.y as usize + row;
            let c = rows[y].chars().nth(area.x as usize)?;
            c.is_ascii_lowercase().then_some((row - 1, c))
        })
        .collect()
}

/// MAX-164: each mark shows as its letter on the scrollbar, where its line is in the whole
/// history, in both modes; `[ui.marks] scrollbar = false` shows none.
/// On the thumb a letter has the thumb's color behind it, no hole in the thumb.
/// How: the marked lines (a on line 19, b on 39, of 60 one-row lines): a about a third down
/// the track, b two thirds; b on the thumb once jumped to; then the switch off; then terminal
/// mode's.
#[test]
fn scrollbar_shows_the_marks() {
    let (mut h, _) = marked_lines();
    let track = h.app.frame_map().scrollbar.unwrap().track();
    assert_eq!(
        scrollbar_letters(&mut h),
        [('a', 19 * track / 60), ('b', 39 * track / 60)].map(|(c, r)| (r, c))
    );
    // on the thumb, in the thumb's color: b's line is in the view once jumped to
    h.app.line_mode.jump_to_mark('b');
    h.draw();
    let area = h.app.frame_map().scrollbar.unwrap().area;
    let (first, length) = h.app.frame_map().scrollbar.unwrap().thumb();
    let b_row = scrollbar_letters(&mut h)[1].0;
    assert!(
        (first..first + length).contains(&b_row),
        "{first} {length} {b_row}"
    );
    let cell = &h.terminal.backend().buffer()[(area.x, area.y + 1 + b_row as u16)];
    let thumb = ThemeConfig::default().ui.scrollbar_thumb.fg;
    assert_eq!(cell.style().bg, thumb);

    h.app.settings_mut().ui.marks.scrollbar = false;
    assert_eq!(scrollbar_letters(&mut h), []);

    let (mut h, _) = terminal_marked_lines();
    let letters = scrollbar_letters(&mut h);
    assert_eq!(letters.iter().map(|&(_, c)| c).collect::<String>(), "ab");
    assert!(letters[0].0 < letters[1].0, "{letters:?}");
}

/// MAX-164: the line a mark jump lands on flashes, in `ui.flash`'s colors, its rows only, in
/// both modes, the tick asking for frames meanwhile; `[ui.marks] flash = false` doesn't.
/// How: a jump to a in the marked lines, the middle row's cells and the next row's; then
/// terminal mode's; then the switch off.
#[test]
fn mark_jump_flashes_its_line() {
    use crate::inputs::MarkAction;
    let flash_bg = ThemeConfig::default().ui.flash.bg;
    let bg_at = |h: &Harness, x: u16, y: u16| h.terminal.backend().buffer()[(x, y)].style().bg;

    let (mut h, height) = marked_lines();
    h.app
        .update(Action::App(AppAction::Mark(MarkAction::Jump('a'))));
    let rows = h.draw();
    let content = h.app.frame_areas().content;
    let middle = content.y + (height / 2) as u16;
    assert!(rows[middle as usize].contains("line 19"), "{rows:#?}");
    assert_eq!(bg_at(&h, content.x + 3, middle), flash_bg);
    assert_ne!(bg_at(&h, content.x + 3, middle + 1), flash_bg);
    assert!(h.app.tick());

    let (mut h, height) = terminal_marked_lines();
    h.app
        .update(Action::App(AppAction::Mark(MarkAction::Jump('a'))));
    let rows = h.draw();
    let content = h.app.frame_areas().content;
    let middle = content.y + ((height - 1) / 2) as u16;
    assert!(rows[middle as usize].contains("line 19"), "{rows:#?}");
    assert_eq!(bg_at(&h, content.x + 3, middle), flash_bg);
    assert_ne!(bg_at(&h, content.x + 3, middle + 1), flash_bg);

    let (mut h, height) = marked_lines();
    h.app.settings_mut().ui.marks.flash = false;
    h.app
        .update(Action::App(AppAction::Mark(MarkAction::Jump('a'))));
    h.draw();
    let content = h.app.frame_areas().content;
    let middle = content.y + (height / 2) as u16;
    assert_ne!(bg_at(&h, content.x + 3, middle), flash_bg);
}

/// MAX-286: a mark a client adds keeps its name: its letter in the left column and on the
/// scrollbar is in the palette's `api` color, the flash of a jump to it on that color, the popup
/// shows its letter in that color and the name before its text, and the `marks` value names
/// it; the user's marks keep their colors.
/// How: the marked lines (a and b the user's) with borders, `mark c` from client `py` on the
/// live view (line 59), drawn; the popup; a jump to c; the value.
#[test]
fn a_client_mark_in_its_own_color() {
    use crate::commands::{Origin, value::Value};
    use crate::inputs::MarkAction;
    let theme = ThemeConfig::default();
    let client_fg = Some(theme.palette.api);
    let (mut h, _) = marked_lines();
    h.app.settings_mut().ui.show_borders = true;
    let py = Origin::Client {
        conn: 1,
        name: Some("py".to_string()),
    };
    let add = Action::App(AppAction::Mark(MarkAction::Add(Some('c'))));
    let (_, report) = h.app.update_from(&py, add);
    assert_eq!(
        report.notes,
        [crate::commands::report::Note::info("mark c")]
    );
    assert_eq!(h.app.line_mode.marks().get('c'), Some(59));
    let rows = h.draw();
    let buffer = h.terminal.backend().buffer().clone();
    let y = rows.iter().position(|row| row.contains("line 59")).unwrap() as u16;
    // the left column: the prefix's, before the text
    let x = rows[y as usize].chars().position(|c| c == 'c').unwrap() as u16;
    assert!(rows[y as usize].starts_with("│c line 59"), "{rows:#?}");
    assert_eq!(buffer[(x, y)].style().fg, client_fg);

    let area = h.app.frame_map().scrollbar.unwrap().area;
    let ticks: Vec<_> = (area.top()..area.bottom())
        .map(|y| &buffer[(area.x, y)])
        .filter(|cell| ["a", "b", "c"].contains(&cell.symbol()))
        .map(|cell| (cell.symbol().to_string(), cell.style().fg))
        .collect();
    assert_eq!(
        ticks,
        [
            ("a".to_string(), theme.ui.scrollbar_mark.fg),
            ("b".to_string(), theme.ui.scrollbar_mark.fg),
            ("c".to_string(), client_fg),
        ]
    );

    h.app.update(KeyBindingAction::Marks.to_action(&h.app));
    let rows = h.draw();
    assert!(has(&rows, "py: line 59"), "{rows:#?}");
    let (x, y) = cell_of(&rows, "py: line 59");
    let letter = &h.terminal.backend().buffer()[(x - 13, y)];
    assert_eq!(letter.symbol(), "c", "{rows:#?}");
    assert_eq!(letter.style().fg, client_fg);
    h.app.update(Action::App(AppAction::CloseOverlay));

    h.app
        .update(Action::App(AppAction::Mark(MarkAction::Jump('c'))));
    let rows = h.draw();
    let y = rows.iter().position(|row| row.contains("line 59")).unwrap() as u16;
    let content = h.app.frame_areas().content;
    let bg = h.terminal.backend().buffer()[(content.x + 3, y)].style().bg;
    assert_eq!(bg, client_fg);

    let Ok(Value::Map(views)) = crate::commands::query::marks(&mut h.app, &[]) else {
        panic!("marks is a map");
    };
    let Value::Map(line) = &views[0].1 else {
        panic!("the line view is a map");
    };
    let fields = |letter: &str| match &line.iter().find(|(l, _)| l == letter).unwrap().1 {
        Value::Map(fields) => fields.clone(),
        _ => panic!("a mark is a map"),
    };
    assert!(fields("c").contains(&("client".to_string(), Value::text("py"))));
    assert!(!fields("a").iter().any(|(name, _)| name == "client"));
}

/// MAX-286 (step 4b), MAX-298 (step 1): while a client is at work (here it read), the
/// history's box in line mode and the terminal's box in terminal mode take the comets' colors:
/// cells on its edge change color (its lines, title, buttons, scrollbar), the whole top row's
/// lines too, none inside it; in line mode the prompt's box below it as well, and the frame
/// asks for the next one; with `[ui] animations` off nothing changes and no frame is asked.
/// How: a 40x12 view with borders drawn without a client, then with one that just read, the
/// cells compared; in both modes; then animations off.
#[test]
fn active_client_runs_the_comets() {
    for mode in [Mode::Line, Mode::Terminal] {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 40, 12, |s| {
            s.ui.show_borders = true;
            s.mode = mode;
        });
        h.feed(b"hello\r\n");
        h.draw();
        let before = h.terminal.backend().buffer().clone();
        h.app.client_connected(1);
        h.app.client_read(1);
        h.app.notifications.dismiss_all();
        h.draw();
        let after = h.terminal.backend().buffer().clone();
        // the cells that kept their character but not their color (`API 1` takes some)
        let width = after.area.width as usize;
        let recolored: Vec<(u16, u16)> = (before.content.iter().zip(&after.content))
            .enumerate()
            .filter(|(_, (was, now))| was.symbol() == now.symbol() && was.fg != now.fg)
            .map(|(at, _)| ((at % width) as u16, (at / width) as u16))
            .collect();
        assert!(!recolored.is_empty(), "{mode:?}: no comet");
        let content = h.app.frame_areas().content;
        let around = Rect::new(content.x - 1, content.y - 1, 40, content.height + 2);
        // line mode: the prompt's box, the rest of the screen below the history's
        let prompt = (mode == Mode::Line)
            .then(|| Rect::new(0, around.bottom(), 40, after.area.height - around.bottom()));
        let on_edge = |&(x, y): &(u16, u16)| {
            let at = (x, y).into();
            (around.contains(at) && !content.contains(at))
                || prompt.is_some_and(|prompt| {
                    prompt.contains(at)
                        && (x == 0 || x == 39 || y == prompt.y || y == prompt.bottom() - 1)
                })
        };
        assert!(
            recolored.iter().all(on_edge),
            "{mode:?}: {recolored:?} {content:?}"
        );
        if let Some(prompt) = prompt {
            assert!(
                recolored.iter().any(|&(_, y)| y == prompt.y),
                "{mode:?}: no comet on the prompt's box {recolored:?}"
            );
        }
        // the whole top row, not only where a comet is
        let top = content.y - 1;
        let mut lines_on_top = (0..40u16).filter(|&x| after[(x, top)].symbol() == "─");
        assert!(
            lines_on_top.all(|x| recolored.contains(&(x, top))),
            "{mode:?}: {recolored:?}"
        );
        assert!(h.app.frame_map().animated.is_some());

        h.app.settings_mut().ui.animations = false;
        h.draw();
        let off = h.terminal.backend().buffer().clone();
        // the last row holds the status bar: its mode badge stays bold, unswept
        let bar = (width * (after.area.height as usize - 1))..;
        let same = (before.content.iter().zip(&off.content))
            .enumerate()
            .filter(|(at, _)| !bar.contains(at))
            .all(|(_, (was, now))| was.symbol() != now.symbol() || was.fg == now.fg);
        assert!(same, "{mode:?}: the comets with animations off");
        assert!(h.app.frame_map().animated.is_none());
    }
}

/// MAX-298 (step 3): a client's narration shows in a banner at the top of the view, centered,
/// with no border: its name and its text on one row lit by the `api` color, half a row of
/// margin over and under it; it's still and opens no popup. A text too long for it slides, the
/// frame asking for the next one, cut with the animations off; three banners at most; with `[ui]
/// narration_banner` off none shows.
/// How: a 60x16 line-mode view with borders, client `agent` narrating; a long text, with the
/// animations then without; four more clients narrating; the setting off.
#[test]
fn narration_banner() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 60, 16, |s| {
        s.ui.show_borders = true;
    });
    let narrate = |h: &mut Harness, conn: u64, text: &str| {
        let origin = Origin::Client { conn, name: None };
        let _ = h.app.set_narration(&origin, Some(text.to_string()));
    };
    h.app.client_connected(1);
    h.app.client_named(1, "agent", None);
    h.feed(format!("{}\r\n", "text ".repeat(100)).as_bytes());
    narrate(&mut h, 1, "memory test 2/3");
    h.app.notifications.dismiss_all();
    let rows = h.draw();
    // a blank column on each side, the view's text around
    for row in &rows[1..4] {
        let cells: Vec<char> = row.chars().collect();
        assert_eq!((cells[15], cells[43]), (' ', ' '), "{rows:#?}");
        assert!(cells[10..15].iter().any(|&c| c != ' '), "{rows:#?}");
    }
    let part = |row: &str| row.chars().skip(16).take(27).collect::<String>();
    assert_eq!(part(&rows[1]), "▄".repeat(27), "{rows:#?}");
    assert_eq!(part(&rows[2]), "  agent · memory test 2/3  ", "{rows:#?}");
    assert_eq!(part(&rows[3]), "▀".repeat(27), "{rows:#?}");
    assert!(h.app.frame_map().popup.is_none());
    assert!(h.app.frame_map().animated.is_none());
    // lit from end to end, the margin's half rows in the same color; nothing beside it
    let buf = h.terminal.backend().buffer().clone();
    let plain = buf[(15, 2)].bg;
    assert!((16..43).all(|x| buf[(x, 2)].bg != plain && buf[(x, 1)].fg == buf[(x, 2)].bg));
    assert!(
        (16..43).all(|x| buf[(x, 2)].bg == buf[(16, 2)].bg),
        "one color"
    );
    assert_eq!(buf[(43, 2)].bg, plain);

    let long = format!("flashing {} done", "the image ".repeat(8));
    narrate(&mut h, 1, &long);
    h.app.notifications.dismiss_all();
    let rows = h.draw();
    assert!(has(&rows, "agent · flashing the image"), "{rows:#?}");
    assert!(!has(&rows, "…"), "{rows:#?}");
    assert!(h.app.frame_map().animated.is_some());
    h.app.settings_mut().ui.animations = false;
    let rows = h.draw();
    assert!(has(&rows, "…  "), "{rows:#?}");
    assert!(h.app.frame_map().animated.is_none());
    h.app.settings_mut().ui.animations = true;
    narrate(&mut h, 1, "memory test 2/3");

    for conn in 2..=5 {
        h.app.client_connected(conn);
        narrate(&mut h, conn, &format!("step {conn}"));
    }
    h.app.notifications.dismiss_all();
    let rows = h.draw();
    assert!(has(&rows, "step 3") && !has(&rows, "step 4"), "{rows:#?}");

    h.app.settings_mut().ui.narration_banner = false;
    let rows = h.draw();
    assert!(!has(&rows, "memory test"), "{rows:#?}");
}

/// MAX-286 (step 5): the clients popup shows the `[api]` levels, then a row per client: its
/// label, when it connected, idle or its job, its last command; `d` asks under the list and
/// `y` disconnects it: the effect for the loop, its row gone, a note; empty, it says so.
/// How: client `py` that ran `mark a`, the popup opened by its action; `d`, then `y`; then a
/// fresh harness.
#[test]
fn clients_popup_lists_and_disconnects() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 24);
    h.app.client_connected(3);
    h.app.client_named(3, "py", None);
    h.app.client_ran(3, "mark a".to_string());
    h.app.notifications.dismiss_all();
    h.app.update(KeyBindingAction::Clients.to_action(&h.app));
    let rows = h.draw();
    assert!(has(&rows, "API clients"), "{rows:#?}");
    assert!(
        has(&rows, "Access: read on · control on · device off"),
        "{rows:#?}"
    );
    let row = rows
        .iter()
        .find(|row| row.contains("'py'"))
        .expect("py's row");
    assert!(
        row.contains("since ") && row.contains("· idle · mark a at "),
        "{row}"
    );
    assert!(has(&rows, "d Disconnect"), "{rows:#?}");

    key_do(
        &mut h,
        crossterm::event::KeyCode::Char('d'),
        KeyModifiers::NONE,
    );
    let rows = h.draw();
    assert!(
        has(&rows, "Disconnect 'py'? Its jobs are cancelled"),
        "{rows:#?}"
    );
    let effect = key_do(
        &mut h,
        crossterm::event::KeyCode::Char('y'),
        KeyModifiers::NONE,
    );
    assert!(matches!(effect, UpdateEffect::DisconnectClient(3)));
    let rows = h.draw();
    assert!(has(&rows, "No API client connected"), "{rows:#?}");
    assert!(has(&rows, "Disconnected API client 'py'"), "{rows:#?}");

    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 24);
    h.app.update(KeyBindingAction::Clients.to_action(&h.app));
    assert!(has(&h.draw(), "No API client connected"));
}

/// MAX-219: `scroll-to` centers the view on a line by its number, `history-since`'s in line
/// mode and `rows-since`'s in terminal mode, as a mark jump does; a number not kept is
/// refused, the view left where it was.
/// How: the marked lines of each mode, `scroll-to 19`, then `scroll-to 999`.
#[test]
fn scroll_to_centers_the_line() {
    let run = |h: &mut Harness, line: &str| {
        h.app
            .update(KeyBindingAction::CommandLine.to_action(&h.app));
        (h.app).update(Action::Overlay(DialogAction::Paste(line.to_string())));
        h.app.update(Action::Overlay(DialogAction::Confirm));
        let now = std::time::Instant::now();
        while let Some((caller, action)) = h.app.next_command_action(now) {
            h.app.update_for(&caller, action);
        }
    };
    let (mut h, height) = marked_lines();
    run(&mut h, "scroll-to 19");
    let rows = h.draw();
    let content = h.app.frame_areas().content;
    let middle = content.y as usize + height / 2;
    assert!(rows[middle].contains("line 19"), "{rows:#?}");
    run(&mut h, "scroll-to 999");
    // the error toast covers the rows above
    assert_eq!(h.draw()[middle..], rows[middle..]);
    let toasts = h.app.notifications.active_toasts();
    assert_eq!(
        toasts.last().unwrap().message,
        "scroll-to: line 999 isn't there: 0 to 59"
    );

    let (mut h, height) = terminal_marked_lines();
    let first = h.app.terminal_mode.rows_kept().start;
    run(&mut h, &format!("scroll-to {}", first + 19));
    let rows = h.draw();
    let content = h.app.frame_areas().content;
    let middle = content.y as usize + (height - 1) / 2;
    assert!(rows[middle].contains("line 19"), "{rows:#?}");
}

/// MAX-219: `select` enters copy mode with a selection, what a yank would copy: whole lines
/// for two line numbers (as `V`), from a column to a column with `line:col` (as `v`), ends in
/// either order, a column past its line's end clamped to it; terminal mode by row number.
/// Lines not there and positions that don't read are refused; `select-clear` leaves copy
/// mode.
/// How: the marked lines of each mode, a yank after each `select`.
#[test]
fn select_makes_the_selection() {
    let run = |h: &mut Harness, line: &str| {
        h.app
            .update(KeyBindingAction::CommandLine.to_action(&h.app));
        (h.app).update(Action::Overlay(DialogAction::Paste(line.to_string())));
        h.app.update(Action::Overlay(DialogAction::Confirm));
        let now = std::time::Instant::now();
        while let Some((caller, action)) = h.app.next_command_action(now) {
            h.app.update_for(&caller, action);
        }
    };
    let selected = |h: &mut Harness, line: &str| {
        run(h, line);
        assert!(h.app.is_copy_mode_active(), "{line}");
        match h.app.update(Action::CopyMode(CopyModeAction::Yank)) {
            UpdateEffect::CopyToClipboard(text) => text,
            _ => panic!("{line}: nothing selected"),
        }
    };
    let last_toast = |h: &Harness| {
        let toasts = h.app.notifications.active_toasts();
        toasts.last().unwrap().message.clone()
    };
    let (mut h, _) = marked_lines();
    assert_eq!(
        selected(&mut h, "select 19 21"),
        "line 19\nline 20\nline 21"
    );
    assert_eq!(
        selected(&mut h, "select 21:5 19:2"),
        "ne 19\nline 20\nline 2"
    );
    assert_eq!(selected(&mut h, "select 19:3 19:99"), "e 19");
    run(&mut h, "select 19 21; select-clear");
    assert!(!h.app.is_copy_mode_active());
    run(&mut h, "select 19 999");
    assert_eq!(last_toast(&h), "select: line 999 isn't there: 0 to 59");
    run(&mut h, "select 19 x:1");
    assert_eq!(last_toast(&h), "select: 'x:1' is not line or line:col");
    assert!(!h.app.is_copy_mode_active());

    let (mut h, _) = terminal_marked_lines();
    let row = h.app.terminal_mode.rows_kept().start + 19;
    assert_eq!(selected(&mut h, &format!("select {row} {row}")), "line 19");
}

/// MAX-215: the bar of a backward search says so, and counts from the newest match; its
/// cursor follows the query after the label. MAX-218: the label is `?`.
/// How: "hit" on two lines, a backward search, the bar's row and the cursor's cell.
#[test]
fn backward_search_bar() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.feed(b"hit one\r\nb\r\nhit two\r\n");
    h.app.update(Action::Search(SearchModeAction::Start(
        SearchDirection::Backward,
    )));
    h.app
        .update(Action::Search(SearchModeAction::Paste("hit".to_string())));
    let rows = h.draw();
    let (y, bar) = (rows.iter().enumerate())
        .find(|(_, row)| row.contains("?hit"))
        .unwrap();
    assert!(squeeze(bar).contains("?hit (2/2)"), "{bar:?}");
    let label_end = bar.find("?hit").unwrap() + "?".len();
    let query_end = bar[..label_end].chars().count() + "hit".len();
    let cursor = h.terminal.get_cursor_position().unwrap();
    assert_eq!((cursor.x as usize, cursor.y as usize), (query_end, y));
}

/// MAX-215: in copy mode after Enter the bar stays, showing the last search, its count and
/// the copy keys through its matches, without a cursor; a click on `n` goes to the next
/// match. Leaving copy mode takes the bar away.
/// How: "hit" on three lines, a forward search confirmed, the bar, a click on `n`, an exit.
#[test]
fn search_bar_kept_in_copy_mode() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.feed(b"hit one\r\nb\r\nhit two\r\nhit three\r\n");
    search(&mut h, "hit");
    h.app.update(Action::Search(SearchModeAction::Confirm));
    let rows = h.draw();
    let bar = rows
        .iter()
        .find(|row| squeeze(row).contains("/hit ("))
        .unwrap();
    assert!(
        squeeze(bar).contains("/hit (1/3) n/N Match · Esc Exit · / Search · ? Back"),
        "{bar:?}"
    );
    assert!(
        bar.contains("n/N Match · Esc Exit · / Search · ? Back"),
        "{bar:?}"
    );
    assert!(h.app.frame_map().search_query.is_none());

    click(&mut h, cell_of(&rows, "n/N"));
    let rows = h.draw();
    assert!(has_bar(&rows, "hit (2/3)"), "{rows:#?}");
    assert_eq!(h.app.line_mode.copy_state().cursor.line_idx, 2);

    h.app.update(Action::CopyMode(CopyModeAction::Exit));
    assert!(!has_bar(&h.draw(), "/hit ("));
}

/// The view's pan, in line or terminal mode (MAX-217)
fn pan_x(h: &Harness) -> usize {
    match h.app.settings().mode {
        Mode::Line => h.app.line_mode.scroller().offset_x,
        Mode::Terminal => h.app.terminal_mode.pan_offset_x(),
    }
}

/// A line wider than an 80 columns view: in line mode truncated, in terminal mode on a
/// 120 columns emulator, then the cursor on the next row (MAX-217)
fn wide_line_harnesses() -> [Harness; 2] {
    let mut line = "0123456789".repeat(11).into_bytes();
    line.extend_from_slice(b"\r\n");
    let mut lm = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    lm.app.settings_mut().line_mode.wrap_mode = crate::configs::WrapMode::Truncate;
    lm.feed(&line);
    lm.draw();
    let mut tm = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
        s.mode = Mode::Terminal;
        s.terminal_mode.cols = 120;
    });
    tm.app.terminal_mode.process_rx(TextEncoding::Utf8, &line);
    tm.draw();
    [lm, tm]
}

/// MAX-217: a copy cursor moved past the view's right edge pans the view, and leaving copy
/// mode gives back the pan it started with, also one set before.
/// How: the wide line's end with `$` in copy mode, then an exit, from no pan and from a pan
/// of 5, in both modes.
#[test]
fn copy_mode_exit_gives_back_the_pan() {
    for start in [0, 5] {
        for mut h in wide_line_harnesses() {
            let mode = h.app.settings().mode;
            h.scroll(HistoryAction::PanRight(start));
            h.draw();
            assert_eq!(pan_x(&h), start, "{mode:?}");
            h.app.update(Action::CopyMode(CopyModeAction::Enter));
            h.app.update(Action::CopyMode(CopyModeAction::MoveUp));
            h.app.update(Action::CopyMode(CopyModeAction::EndOfLine));
            h.draw();
            assert!(pan_x(&h) > start, "{mode:?}");

            h.app.update(Action::CopyMode(CopyModeAction::Exit));
            h.draw();
            assert_eq!(pan_x(&h), start, "{mode:?}");
        }
    }
}

/// MAX-217: `pan-home` brings a panned view back to its first column, in both modes.
/// How: the wide line panned right by 10, then `pan-home`.
#[test]
fn pan_home_goes_back_to_the_first_column() {
    for mut h in wide_line_harnesses() {
        let mode = h.app.settings().mode;
        h.scroll(HistoryAction::PanRight(10));
        h.draw();
        assert_eq!(pan_x(&h), 10, "{mode:?}");
        h.app.update(KeyBindingAction::PanHome.to_action(&h.app));
        h.draw();
        assert_eq!(pan_x(&h), 0, "{mode:?}");
    }
}

/// MAX-217: `pan-end` pans to the widest line's end, and its default key `Ctrl-a $` and
/// `Ctrl-a 0` for `pan-home` reach them, in both modes.
/// How: the wide line, `Ctrl-a $` then `Ctrl-a 0` through the keymap.
#[test]
fn pan_end_and_its_keys() {
    for mut h in wide_line_harnesses() {
        let mode = h.app.settings().mode;
        let prefixed = |h: &mut Harness, c| {
            h.app.update(Action::App(AppAction::SetPrefix(true)));
            let key = crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(c),
                KeyModifiers::NONE,
            );
            let event = Event::Key(key);
            let action = crate::inputs::handle_event(event, &h.app);
            h.app.update(action);
            h.draw();
        };
        prefixed(&mut h, '$');
        let end = pan_x(&h);
        assert!(end > 0, "{mode:?}");
        h.scroll(HistoryAction::PanRight(1));
        h.draw();
        assert_eq!(pan_x(&h), end, "{mode:?}");

        prefixed(&mut h, '0');
        assert_eq!(pan_x(&h), 0, "{mode:?}");
    }
}

/// MAX-218: past the match cap the bar counts `1000+`.
/// How: more lines with a match than the cap, a search.
#[test]
fn search_bar_counter_at_the_cap() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.feed(&b"a\r\n".repeat(crate::app::search::MAX_SEARCH_MATCHES + 5));
    search(&mut h, "a");
    assert!(has_bar(&h.draw(), "/a (1/1000+)"));
}

/// MAX-218: in terminal mode on a screen wider than the view, the border's pan arrows stay
/// out of the search bar, open or kept in copy mode, and come back when it closes.
/// How: a 120 columns screen in an 80 columns view with borders and no status bar (the
/// arrows in the history's bottom border, which the search bar takes), a search, Enter, an
/// exit.
#[test]
fn pan_arrows_stay_out_of_the_search_bar() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
        s.mode = Mode::Terminal;
        s.terminal_mode.cols = 120;
        s.ui.show_borders = true;
        s.ui.show_status_bar = false;
    });
    let mut line = "0123456789".repeat(11).into_bytes();
    line.extend_from_slice(b" hit\r\n");
    h.app.terminal_mode.process_rx(TextEncoding::Utf8, &line);
    let bottom = |h: &mut Harness| h.draw().last().unwrap().clone();
    assert!(bottom(&mut h).contains("▶"));

    search(&mut h, "hit");
    let open = bottom(&mut h);
    assert!(
        squeeze(&open).contains("/hit (") && !open.contains('▶'),
        "{open:?}"
    );
    h.app.update(Action::Search(SearchModeAction::Confirm));
    let kept = bottom(&mut h);
    assert!(
        squeeze(&kept).contains("/hit (") && !kept.contains('◀'),
        "{kept:?}"
    );
    assert!(!kept.contains('▶'), "{kept:?}");

    h.app.update(Action::CopyMode(CopyModeAction::Exit));
    assert!(bottom(&mut h).contains("▶"));
}

/// MAX-218: the bar opened again shows the last query dimmed, the cursor before it.
/// How: a search for "hit" confirmed, `/` again, the bar's text and the cursor's cell.
#[test]
fn search_bar_shows_the_last_query() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.feed(b"hit one\r\nhit two\r\n");
    search(&mut h, "hit");
    h.app.update(Action::Search(SearchModeAction::Confirm));
    h.app.update(Action::Search(SearchModeAction::Start(
        SearchDirection::Forward,
    )));
    let rows = h.draw();
    assert!(has_bar(&rows, "/hit (0/0)"), "{rows:#?}");
    let (x, y) = cell_of(&rows, "/hit");
    assert_eq!(cursor_cell(&mut h), (x + 1, y));
    let cell = &h.terminal.backend().buffer()[(x + 1, y)];
    assert_eq!(cell.fg, h.theme.palette.text_muted);
}

/// MAX-218: without borders the search bar takes a row of its own under the view, so a match
/// on the last row stays shown above it; in terminal mode the grid keeps its size (the remote
/// isn't resized), the view pans one row to show its bottom row.
/// How: lines with "hit" last (terminal mode: on the grid's bottom row, the cursor after it),
/// a search for it, then the bar closed.
#[test]
fn search_bar_takes_its_own_row_without_borders() {
    for mode in [Mode::Line, Mode::Terminal] {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| s.mode = mode);
        let mut text: Vec<u8> = (0..30)
            .flat_map(|i| format!("line {i}\r\n").into_bytes())
            .collect();
        match mode {
            Mode::Line => {
                text.extend_from_slice(b"hit\r\n");
                h.feed(&text);
            }
            Mode::Terminal => {
                text.extend_from_slice(b"hit");
                h.app.terminal_mode.process_rx(TextEncoding::Utf8, &text);
            }
        }
        h.draw();
        let grid = h.app.terminal_mode.get_vt100_size();

        search(&mut h, "hit");
        let rows = h.draw();
        let bar = rows.iter().position(|r| squeeze(r).contains("/hit ("));
        let shown = rows
            .iter()
            .position(|r| r.contains("hit") && !squeeze(r).contains("/hit ("));
        assert!(bar.is_some() && shown.is_some(), "{mode:?} {rows:#?}");
        assert_eq!(shown.unwrap() + 1, bar.unwrap(), "{mode:?} {rows:#?}");
        assert_eq!(h.app.terminal_mode.get_vt100_size(), grid, "{mode:?}");

        h.app.update(Action::Search(SearchModeAction::Cancel));
        h.app.update(Action::CopyMode(CopyModeAction::Exit));
        let rows = h.draw();
        assert!(!has_bar(&rows, "/hit ("), "{mode:?} {rows:#?}");
        assert_eq!(h.app.terminal_mode.get_vt100_size(), grid, "{mode:?}");
    }
}

/// MAX-218: a text search shows no kind tag, a byte search `[bytes]` dimmed; the `/` takes
/// the query's color.
/// How: a search for "hit", its `/` cell, then Tab and the tag's cell.
#[test]
fn search_bar_kind_tag_only_for_bytes() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.feed(b"hit one\r\n");
    search(&mut h, "hit");
    let rows = h.draw();
    assert!(
        has_bar(&rows, " /hit (1/1)") && !has(&rows, "[bytes]"),
        "{rows:#?}"
    );
    let slash = cell_of(&rows, "/hit");
    let cell = &h.terminal.backend().buffer()[slash];
    assert_eq!(cell.fg, h.theme.palette.secondary);

    h.app.update(Action::Search(SearchModeAction::Kind));
    let rows = h.draw();
    assert!(has(&rows, " [bytes] /"), "{rows:#?}");
    let tag = cell_of(&rows, "[bytes]");
    let cell = &h.terminal.backend().buffer()[tag];
    assert_eq!(cell.fg, h.theme.palette.text_muted);
}

/// MAX-218: `*` in copy mode searches the word under the cursor as plain text, from the
/// word's start: the matches kept as after Enter, the word in the search history, `n` going
/// on; on a blank the next word of the line is taken, on a line without one nothing but a
/// toast. `search-word-backward` goes the other way. In both modes.
/// How: "alpha err one", an empty line, "error two", "err three"; copy mode on line 0, `w` to
/// "err", `*`, `n`; then on the blank before "err"; then `search-word-backward` from line 3;
/// then on the empty line.
#[test]
fn star_searches_the_word_under_the_cursor() {
    use crate::configs::KeyBindingCopyAction;
    for mode in [Mode::Line, Mode::Terminal] {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| s.mode = mode);
        let text = b"alpha err one\r\n\r\nerror two\r\nerr three\r\n";
        match mode {
            Mode::Line => h.feed(text),
            Mode::Terminal => h.app.terminal_mode.process_rx(TextEncoding::Utf8, text),
        }
        h.draw();
        let cursor = |h: &Harness| {
            let c = match mode {
                Mode::Line => h.app.line_mode.copy_state().cursor,
                Mode::Terminal => h.app.terminal_mode.copy_state().cursor,
            };
            (c.line_idx, c.char_idx)
        };
        let copy = |h: &mut Harness, action| {
            h.app.update(Action::CopyMode(action));
        };
        let star = |h: &mut Harness, action: KeyBindingCopyAction| {
            h.app.update(action.to_action());
            h.draw()
        };

        copy(&mut h, CopyModeAction::Enter);
        copy(&mut h, CopyModeAction::JumpToTop);
        copy(&mut h, CopyModeAction::NextWord);
        copy(&mut h, CopyModeAction::MoveRight);
        assert_eq!(cursor(&h), (0, 7), "{mode:?}");
        let rows = star(&mut h, KeyBindingCopyAction::SearchWord);
        assert_eq!(cursor(&h), (2, 0), "{mode:?} plain text: error");
        assert!(has_bar(&rows, "/err (2/3)"), "{mode:?} {rows:#?}");
        assert!(!h.app.is_search_active() && h.app.is_copy_mode_active());
        copy(&mut h, CopyModeAction::MoveDown);
        h.app.update(KeyBindingCopyAction::SearchNext.to_action());
        assert_eq!(cursor(&h), (0, 6), "{mode:?} n goes on, around the end");

        // on the blank before "err": that word
        copy(&mut h, CopyModeAction::MoveLeft);
        assert_eq!(cursor(&h), (0, 5), "{mode:?}");
        star(&mut h, KeyBindingCopyAction::SearchWord);
        assert_eq!(cursor(&h), (2, 0), "{mode:?}");

        // backward from the last line's "err": the one above, "error"
        copy(&mut h, CopyModeAction::MoveDown);
        assert_eq!(cursor(&h), (3, 0), "{mode:?}");
        star(&mut h, KeyBindingCopyAction::SearchWordBackward);
        assert_eq!(cursor(&h), (2, 0), "{mode:?}");
        assert!(has_bar(&h.draw(), "?err ("), "{mode:?}");

        // on the empty line: no word, a toast, the search kept
        copy(&mut h, CopyModeAction::MoveUp);
        assert_eq!(cursor(&h), (1, 0), "{mode:?}");
        let rows = star(&mut h, KeyBindingCopyAction::SearchWord);
        assert!(has(&rows, "No word under the cursor"), "{mode:?} {rows:#?}");
        assert!(has_bar(&rows, "?err ("), "{mode:?} {rows:#?}");
        assert_eq!(cursor(&h), (1, 0), "{mode:?}");

        // the word is in the search history: Up in the bar
        h.app.update(KeyBindingCopyAction::Search.to_action());
        h.app
            .update(Action::Search(SearchModeAction::History(true)));
        let query = match mode {
            Mode::Line => h.app.line_mode.search().query_str().to_string(),
            Mode::Terminal => h.app.terminal_mode.search().query_str().to_string(),
        };
        assert_eq!(query, "err", "{mode:?}");
    }
}

/// MAX-218: from the live view, terminal copy mode starts on the remote cursor, unless its
/// row is blank (output ending in a newline, no prompt): then at the start of the last row
/// with content, also once the screen is full and that row went up into the scrollback.
/// `Ctrl-a ?` from there finds the newest line.
/// How: "one\r\ntwo\r\n", 30 lines each ending in a newline, a prompt "$ "; copy mode in
/// each; then a backward search for "two".
#[test]
fn terminal_copy_mode_enters_on_the_last_row_with_content() {
    let enter = |text: &[u8]| {
        let mut h =
            Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| s.mode = Mode::Terminal);
        h.app.terminal_mode.process_rx(TextEncoding::Utf8, text);
        h.draw();
        h.app.update(Action::CopyMode(CopyModeAction::Enter));
        let c = h.app.terminal_mode.copy_state().cursor;
        (h, (c.line_idx, c.char_idx))
    };
    assert_eq!(enter(b"one\r\ntwo\r\n").1, (1, 0));
    assert_eq!(enter(b"one\r\ntwo\r\n$ ").1, (2, 2));

    let full: Vec<u8> = (0..30)
        .flat_map(|i| format!("line {i}\r\n").into_bytes())
        .collect();
    let (mut h, (line, col)) = enter(&full);
    assert_eq!(col, 0);
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "line 29");
    assert_eq!(cursor_cell(&mut h), (x, y), "{line} {rows:#?}");

    let mut h =
        Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| s.mode = Mode::Terminal);
    h.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, b"one two\r\ntwo\r\n");
    h.draw();
    h.app.update(Action::Search(SearchModeAction::Start(
        SearchDirection::Backward,
    )));
    h.app
        .update(Action::Search(SearchModeAction::Paste("two".to_string())));
    let c = h.app.terminal_mode.copy_state().cursor;
    assert_eq!((c.line_idx, c.char_idx), (1, 0));
}

/// The (line, column) of the terminal search's matches
fn terminal_matches(h: &Harness) -> Vec<(usize, usize)> {
    let s = h.app.terminal_mode.search();
    s.matches.iter().map(|m| (m.line_idx, m.col_idx)).collect()
}

/// The world line of the terminal screen's top row
fn screen_top(h: &Harness) -> usize {
    let tm = &h.app.terminal_mode;
    tm.total_timeline_len() - tm.get_vt100_size().0 as usize
}

/// MAX-218: in terminal mode the matches kept after Enter follow the screen when it's
/// redrawn: a cleared screen's matches go, the new text's come, and the current match stays
/// the one the copy cursor is on.
/// How: 30 lines, "hit one" and "hit two" on the screen, a search confirmed; the screen
/// cleared and "x hit" written on its top row; then `n` and a line with "hit" added.
#[test]
fn terminal_kept_matches_follow_a_redrawn_screen() {
    use crate::configs::KeyBindingCopyAction;
    let mut h =
        Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| s.mode = Mode::Terminal);
    let mut text: Vec<u8> = (0..30)
        .flat_map(|i| format!("line {i}\r\n").into_bytes())
        .collect();
    text.extend_from_slice(b"hit one\r\nhit two\r\n");
    h.app.terminal_mode.process_rx(TextEncoding::Utf8, &text);
    h.draw();
    let top = screen_top(&h);
    search(&mut h, "hit");
    h.app.update(Action::Search(SearchModeAction::Confirm));
    h.draw();
    assert_eq!(terminal_matches(&h).len(), 2);

    h.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, b"\x1b[2J\x1b[Hx hit");
    let rows = h.draw();
    assert_eq!(terminal_matches(&h), [(top, 2)], "{rows:#?}");
    assert!(has_bar(&rows, "/hit (1/1)"), "{rows:#?}");

    // a new match below: the counter stays on the cursor's
    h.app.update(KeyBindingCopyAction::SearchNext.to_action());
    h.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, b"\r\nhit three");
    let rows = h.draw();
    assert_eq!(terminal_matches(&h), [(top, 2), (top + 1, 0)], "{rows:#?}");
    assert!(has_bar(&rows, "/hit (1/2)"), "{rows:#?}");
}

/// MAX-218: on the alternate screen (a full-screen app) a search finds only the screen's
/// matches, not copies of its top row for each scrollback line, and they follow its redraws.
/// How: 30 lines, then the alternate screen with "hit top"; a search, Enter, then the app
/// redraws with "hit" on its second row.
#[test]
fn terminal_search_on_the_alternate_screen() {
    let mut h =
        Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| s.mode = Mode::Terminal);
    let text: Vec<u8> = (0..30)
        .flat_map(|i| format!("line {i}\r\n").into_bytes())
        .collect();
    h.app.terminal_mode.process_rx(TextEncoding::Utf8, &text);
    h.app.terminal_mode.process_rx(
        TextEncoding::Utf8,
        b"\x1b[?1049h\x1b[2J\x1b[Hhit top\r\nsecond",
    );
    h.draw();
    let top = screen_top(&h);
    search(&mut h, "hit");
    h.draw();
    assert_eq!(terminal_matches(&h), [(top, 0)]);

    h.app.update(Action::Search(SearchModeAction::Confirm));
    h.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, b"\x1b[2J\x1b[Hnew stuff\r\nhit later");
    let rows = h.draw();
    assert_eq!(terminal_matches(&h), [(top + 1, 0)], "{rows:#?}");
}

/// MAX-218: a search confirmed on a match it reached around the history's end says so, as
/// `n` does; not from the live view, where `/` goes to the oldest match on purpose.
/// How: "hit" on the first of three lines; copy mode on the last, `/hit` Enter; `?hit`
/// Enter from that match; then `Ctrl-a /` from the live view.
#[test]
fn first_search_says_when_it_went_around() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.feed(b"hit a\r\nb\r\nc\r\n");
    h.draw();
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    h.app.update(Action::CopyMode(CopyModeAction::JumpToBottom));
    search(&mut h, "hit");
    h.app.update(Action::Search(SearchModeAction::Confirm));
    let rows = h.draw();
    assert!(has(&rows, "Search hit the end, went on"), "{rows:#?}");
    assert_eq!(h.app.line_mode.copy_state().cursor.line_idx, 0);
    h.app.update(Action::App(AppAction::DismissToast(None)));

    // backward from the match itself: the only one, behind it the other way
    h.app.update(Action::Search(SearchModeAction::Start(
        SearchDirection::Backward,
    )));
    h.app
        .update(Action::Search(SearchModeAction::Paste("hit".to_string())));
    h.app.update(Action::Search(SearchModeAction::Confirm));
    let rows = h.draw();
    assert!(has(&rows, "Search hit the top, went on"), "{rows:#?}");
    h.app.update(Action::App(AppAction::DismissToast(None)));

    h.app.update(Action::CopyMode(CopyModeAction::Exit));
    search(&mut h, "hit");
    h.app.update(Action::Search(SearchModeAction::Confirm));
    let rows = h.draw();
    assert!(!has(&rows, "Search hit"), "{rows:#?}");
}

/// MAX-218: the bar's counter and hints sit at its right end, so typing doesn't move them;
/// in the history's border too, before its corner. A query too long for them drops the
/// hints, the counter still at the end.
/// How: line mode without and with borders, `h` then `hit` typed: the hints' column; then a
/// 60 chars query.
#[test]
fn search_bar_hints_stay_while_typing() {
    for borders in [false, true] {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
            s.ui.show_borders = borders;
        });
        h.feed(b"hit one\r\n");
        h.draw();
        let bar = |h: &mut Harness| {
            let rows = h.draw();
            rows.into_iter()
                .find(|r| r.contains("Match"))
                .unwrap_or_default()
        };
        search(&mut h, "h");
        // the screen column, `─` being 3 bytes
        let column = |row: &str| row.find("Match").map(|at| row[..at].chars().count());
        let short = bar(&mut h);
        let at = column(&short).unwrap();
        h.app
            .update(Action::Search(SearchModeAction::Paste("it".to_string())));
        let longer = bar(&mut h);
        assert_eq!(column(&longer), Some(at), "{borders} {longer:?}");
        assert!(squeeze(&longer).contains("/hit (1/1)"), "{longer:?}");
        if borders {
            assert!(longer.ends_with("Tab Mode ──┘"), "{longer:?}");
        } else {
            assert!(longer.trim_end().ends_with("Tab Mode"), "{longer:?}");
        }

        h.app
            .update(Action::Search(SearchModeAction::Paste("x".repeat(60))));
        let rows = h.draw();
        let query = format!("/hit{} (0/0)", "x".repeat(60));
        assert!(
            has_bar(&rows, &query) && !has(&rows, "Match"),
            "{borders} {rows:#?}"
        );
    }
}

/// A `w` columns wide screen in Pretty `mode`, with the rules of `highlights_toml`
fn highlight_harness(
    mode: Mode,
    w: u16,
    highlights_toml: &str,
    tweak: impl FnOnce(&mut SettingsConfig),
) -> Harness {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, w, 12, |s| {
        s.mode = mode;
        tweak(s);
    });
    let config: crate::configs::HighlightConfig = toml::from_str(highlights_toml).unwrap();
    h.highlights = config.compile_rules();
    h
}

/// `text` (CRLF ended) drawn in `mode` with the rules of `highlights_toml`, 80 columns wide
fn highlighted(mode: Mode, highlights_toml: &str, text: &str) -> (Harness, Vec<String>) {
    let mut h = highlight_harness(mode, 80, highlights_toml, |_| {});
    let bytes = format!("{text}\r\n");
    match mode {
        Mode::Line => h.feed(bytes.as_bytes()),
        Mode::Terminal => h
            .app
            .terminal_mode
            .process_rx(TextEncoding::Utf8, bytes.as_bytes()),
    }
    let rows = h.draw();
    (h, rows)
}

/// The cells of `text` on screen (its first place, single-width chars)
fn cells_of<'a>(h: &'a Harness, rows: &[String], text: &str) -> Vec<&'a ratatui::buffer::Cell> {
    let (x, y) = cell_of(rows, text);
    let buffer = h.terminal.backend().buffer();
    (0..text.chars().count() as u16)
        .map(|i| &buffer[(x + i, y)])
        .collect()
}

/// Which chars of `text` on screen have `fg`: `#` for those, `.` for the others
fn lit_in(h: &Harness, rows: &[String], text: &str, fg: ratatui::style::Color) -> String {
    cells_of(h, rows, text)
        .iter()
        .map(|cell| if cell.fg == fg { '#' } else { '.' })
        .collect()
}

const MODES: [Mode; 2] = [Mode::Line, Mode::Terminal];

/// MAX-229 step 0: groups light their words in a drawn frame, in both modes: as written (case
/// kept, inside other words too) by default, any case and whole words only with the flags.
/// How: an `errors` group without flags and an `ok` group with both, over one line.
#[test]
fn highlight_groups_in_a_frame() {
    use ratatui::style::Color;
    let toml = r#"
[errors]
words = ["ERROR"]
fg = "Red"

[ok]
words = ["ok"]
ignore_case = true
whole_word = true
fg = "Green"
"#;
    let text = "ERRORS error OK token ok_x 0OK ok.";
    for mode in MODES {
        let (h, rows) = highlighted(mode, toml, text);
        assert_eq!(
            lit_in(&h, &rows, text, Color::Red),
            "#####.............................",
            "{mode:?}"
        );
        assert_eq!(
            lit_in(&h, &rows, text, Color::Green),
            ".............##................##.",
            "{mode:?}"
        );
    }
}

/// MAX-229 step 0: where two rules cover the same text, the later one in the file is drawn
/// over the earlier one, in both modes.
/// How: `FAIL` red then `FAILED` green over "FAILED", then the other order.
#[test]
fn later_highlight_over_earlier_in_a_frame() {
    use ratatui::style::Color;
    let fail_first = "FAIL = \"Red\"\nFAILED = \"Green\"\n";
    let failed_first = "FAILED = \"Green\"\nFAIL = \"Red\"\n";
    for mode in MODES {
        let (h, rows) = highlighted(mode, fail_first, "x FAILED");
        assert_eq!(lit_in(&h, &rows, "FAILED", Color::Green), "######");
        let (h, rows) = highlighted(mode, failed_first, "x FAILED");
        assert_eq!(lit_in(&h, &rows, "FAILED", Color::Red), "####..");
        assert_eq!(lit_in(&h, &rows, "FAILED", Color::Green), "....##");
    }
}

/// MAX-229 step 0: a rule only sets what it has: a fg-only bold rule keeps the background the
/// device sent and adds bold to the received style, in both modes.
/// How: "OK" on a blue background (ESC[44m), underlined (ESC[4m), drawn without rules and
/// with `OK` green and bold.
#[test]
fn highlight_keeps_what_the_rule_does_not_set() {
    use ratatui::style::{Color, Modifier};
    let text = "x \x1b[44;4mOK\x1b[0m y";
    for mode in MODES {
        let (plain, rows) = highlighted(mode, "", text);
        let received = cells_of(&plain, &rows, "OK")[0].clone();
        assert_ne!(received.bg, Color::Reset, "{mode:?}");
        assert!(received.modifier.contains(Modifier::UNDERLINED), "{mode:?}");

        let (h, rows) = highlighted(mode, "[OK]\nfg = \"Green\"\nbold = true\n", text);
        for cell in cells_of(&h, &rows, "OK") {
            assert_eq!((cell.fg, cell.bg), (Color::Green, received.bg), "{mode:?}");
            assert_eq!(
                cell.modifier,
                received.modifier | Modifier::BOLD,
                "{mode:?}"
            );
        }
    }
}

const ERROR_RED: &str = "[errors]\nwords = [\"ERROR\"]\nwhole_word = true\nfg = \"Red\"\n";

/// MAX-229 step 1: a word split by the wrap is lit on both rows (the rows were matched one by
/// one: neither part was).
/// How: "connect ERROR here" in char wrap, on a view that breaks it after "ERR".
#[test]
fn highlight_across_the_wrap() {
    use ratatui::style::Color;
    // "│ " + 11 columns + the scrollbar
    let mut h = highlight_harness(Mode::Line, 14, ERROR_RED, |s| {
        s.line_mode.wrap_mode = crate::configs::WrapMode::Char;
    });
    h.feed(b"connect ERROR here\r\n");
    let rows = h.draw();
    assert_eq!(lit_in(&h, &rows, "connect ERR", Color::Red), "........###");
    assert_eq!(lit_in(&h, &rows, "OR here", Color::Red), "##.....");
}

/// MAX-229 step 1: the pan's cuts don't change what is lit: the visible part of a word cut by
/// an edge is lit, the visible part of a longer word looking like it isn't.
/// How: truncate wrap, panned right by 7 (the "│ " prefix and 5 chars): "abc ERROR x" shows
/// "RROR x" (lit), "aaaNOERROR x" shows "ERROR x" (not lit); a line ending in "ERRORS" just
/// past the right edge shows "ERROR" (not lit).
#[test]
fn highlight_cut_by_the_pan() {
    use ratatui::style::Color;
    let mut h = highlight_harness(Mode::Line, 40, ERROR_RED, |s| {
        s.line_mode.wrap_mode = crate::configs::WrapMode::Truncate;
    });
    h.feed(b"abc ERROR x\r\naaaNOERROR x\r\n");
    h.feed(format!("{}\r\n", "z".repeat(200)).as_bytes());
    let rows = h.draw();
    let z_row = rows.iter().find(|row| row.contains('z')).unwrap();
    // the text columns, the prefix's included
    let text_width = z_row.chars().filter(|&c| c == 'z').count() + 2;
    // "ERRORS" with its last letter right past the edge once panned
    h.feed(format!("{}ERRORS\r\n", "y".repeat(text_width)).as_bytes());
    h.scroll(HistoryAction::PanRight(7));
    let rows = h.draw();
    assert_eq!(lit_in(&h, &rows, "RROR x", Color::Red), "####..");
    assert_eq!(lit_in(&h, &rows, "ERROR x", Color::Red), ".......");
    assert_eq!(lit_in(&h, &rows, "yERROR", Color::Red), "......");
}

/// MAX-229 step 1: search matches and the selection are drawn over a highlight's background,
/// and the time column and the prefix are not matched.
/// How: "ERROR" white on red, search "RR": the match in the search style; then the line
/// selected: in the selection's. Timestamps shown as the literal "ERROR", prefix "ERROR ",
/// a "│" bar between them.
#[test]
fn highlight_under_search_and_selection() {
    use ratatui::style::Color;
    let toml = "[ERROR]\nfg = \"White\"\nbg = \"Red\"\n";
    let mut h = highlight_harness(Mode::Line, 80, toml, |s| {
        s.show_timestamps = true;
        s.timestamp_format = "ERROR".to_string();
        s.refresh_timestamp_width();
        s.line_mode.inset_prefix.line = "ERROR ".to_string();
    });
    h.feed(b"x ERROR y\r\n");
    let rows = h.draw();
    let bgs = |h: &Harness, rows: &[String]| -> Vec<Color> {
        cells_of(h, rows, "ERROR│ERROR x ERROR")
            .iter()
            .map(|cell| cell.bg)
            .collect()
    };
    let plain = bgs(&h, &rows);
    assert!(plain[..14].iter().all(|&bg| bg != Color::Red), "{plain:?}");
    assert!(plain[14..].iter().all(|&bg| bg == Color::Red), "{plain:?}");

    search(&mut h, "RR");
    let rows = h.draw();
    let found = h_theme().search.search_match_active.bg.unwrap();
    assert_eq!(
        &bgs(&h, &rows)[14..],
        [Color::Red, found, found, Color::Red, Color::Red]
    );
    h.app.update(Action::Search(SearchModeAction::Cancel));

    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    h.app.update(Action::CopyMode(CopyModeAction::SelectLine));
    let rows = h.draw();
    let selected = h_theme().ui.selection.bg.unwrap();
    assert!(bgs(&h, &rows)[14..].iter().all(|&bg| bg == selected));
}

/// MAX-229 step 1: the line still being received is lit too.
/// How: a line, then "x ERROR" with no line end yet.
#[test]
fn highlight_in_the_partial_line() {
    use ratatui::style::Color;
    let mut h = highlight_harness(Mode::Line, 40, ERROR_RED, |_| {});
    h.feed(b"first\r\nx ERROR");
    let rows = h.draw();
    assert_eq!(lit_in(&h, &rows, "x ERROR", Color::Red), "..#####");
}

/// A terminal screen 80 wide with `ERROR_RED`, the grid `cols` wide (kept: a resize clears
/// vt100's wrap marks), `bytes` received
fn terminal_highlighted(cols: u16, bytes: &[u8]) -> Harness {
    let mut h = highlight_harness(Mode::Terminal, 80, ERROR_RED, |s| {
        s.terminal_mode.cols = cols;
        s.terminal_mode.dimension_mode = crate::configs::settings::TerminalDimensionMode::FixedCols;
    });
    h.app.terminal_mode.process_rx(TextEncoding::Utf8, bytes);
    h
}

/// MAX-229 step 2: a word the remote's wrap split over two grid rows is lit on both; a full
/// row ended by the remote (CRLF) isn't joined to the next one.
/// How: a 20 columns grid. "a"x16 " ERROR here" wraps after "ERR"; "b"x16 " ERR" fills its row
/// then CRLF, "OR there" comes next.
#[test]
fn terminal_highlight_across_the_wrap() {
    use ratatui::style::Color;
    let mut h = terminal_highlighted(
        20,
        format!(
            "{} ERROR here\r\n{} ERR\r\nOR there\r\n",
            "a".repeat(16),
            "b".repeat(16)
        )
        .as_bytes(),
    );
    let rows = h.draw();
    assert_eq!(lit_in(&h, &rows, "a ERR", Color::Red), "..###");
    assert_eq!(lit_in(&h, &rows, "OR here", Color::Red), "##.....");
    assert_eq!(lit_in(&h, &rows, "b ERR", Color::Red), ".....");
    assert_eq!(lit_in(&h, &rows, "OR there", Color::Red), "........");
}

/// MAX-229 step 2: the pan's cuts don't change what is lit, in terminal mode.
/// How: a 120 columns grid panned right by 5: "abc ERROR x" shows "RROR x" (lit),
/// "aaaNOERROR x" shows "ERROR x" (not lit); a row with "ERRORS" just past the right edge
/// shows "ERROR" (not lit).
#[test]
fn terminal_highlight_cut_by_the_pan() {
    use ratatui::style::Color;
    let mut h = terminal_highlighted(120, b"abc ERROR x\r\naaaNOERROR x\r\n");
    h.app.terminal_mode.process_rx(
        TextEncoding::Utf8,
        format!("{}\r\n", "z".repeat(100)).as_bytes(),
    );
    let rows = h.draw();
    let view_width = rows.iter().find(|row| row.contains('z')).unwrap();
    let view_width = view_width.chars().filter(|&c| c == 'z').count();
    let line = format!("{}ERRORS\r\n", "y".repeat(view_width));
    h.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, line.as_bytes());
    h.scroll(HistoryAction::PanRight(5));
    let rows = h.draw();
    assert_eq!(lit_in(&h, &rows, "RROR x", Color::Red), "####..");
    assert_eq!(lit_in(&h, &rows, "ERROR x", Color::Red), ".......");
    assert_eq!(lit_in(&h, &rows, "yERROR", Color::Red), "......");
}

/// MAX-229 step 2: wide chars take two cells: a match after them lands on its own cells, and a
/// matched wide char is lit on its first cell (the second isn't drawn: the glyph covers it).
/// How: "中文 ERROR" with `ERROR` red and `文` yellow.
#[test]
fn terminal_highlight_after_wide_chars() {
    use ratatui::style::Color;
    let mut h = terminal_highlighted(80, "中文 ERROR\r\n".as_bytes());
    h.highlights.push(KeywordHighlight {
        pattern: "文".to_string(),
        style: ratatui::style::Style::default().fg(Color::Yellow),
        ignore_case: false,
        whole_word: false,
        line_start: false,
    });
    let rows = h.draw();
    // a wide char's second cell shows as a space
    assert_eq!(lit_in(&h, &rows, "中 文  ERROR", Color::Red), ".....#####");
    assert_eq!(
        lit_in(&h, &rows, "中 文  ERROR", Color::Yellow),
        "..#......."
    );
}

const ESP_ERROR: &str = "[esp-error]\nline_start = [\"E (\"]\nfg = \"Red\"\n";

/// MAX-229 step 3: in line mode, a line starting with the prefix is lit on every row it wraps
/// to, the time column left alone; the next line isn't. The device's own colors are under the
/// rule, and their escape codes don't hide the prefix.
/// How: timestamps on, 20 columns, word wrap: a red-coded ESP error line over two rows, then a
/// plain line.
#[test]
fn line_start_in_line_mode() {
    use ratatui::style::Color;
    let mut h = highlight_harness(Mode::Line, 30, ESP_ERROR, |s| {
        s.show_timestamps = true;
        s.timestamp_format = "[T]".to_string();
        s.refresh_timestamp_width();
    });
    h.feed(b"\x1b[0;32mE (12) wifi: connect failed\x1b[0m\r\nE no\r\n");
    let rows = h.draw();
    assert_eq!(
        lit_in(&h, &rows, "[T]││ E (12) wifi: connect", Color::Red),
        "......####################"
    );
    assert_eq!(lit_in(&h, &rows, "failed", Color::Red), "######");
    assert_eq!(lit_in(&h, &rows, "E no", Color::Red), "....");
}

/// MAX-229 step 3: the line still being received is lit once the prefix has come.
/// How: "E (" then "1) up", no line end.
#[test]
fn line_start_in_the_partial_line() {
    use ratatui::style::Color;
    let mut h = highlight_harness(Mode::Line, 40, ESP_ERROR, |_| {});
    h.feed(b"first\r\nE ");
    let rows = h.draw();
    assert_eq!(lit_in(&h, &rows, "…E", Color::Red), "..");
    h.feed(b"(1) up");
    let rows = h.draw();
    assert_eq!(lit_in(&h, &rows, "…E (1) up", Color::Red), ".########");
}

/// MAX-229 step 3: in terminal mode, a line starting with the prefix at column 0 is lit on
/// all the rows the remote wrapped it to, whatever the pan; the next line isn't.
/// How: a 20 columns grid with a wrapped ESP error line and a plain line; then a 120 columns
/// grid panned right by 5.
#[test]
fn line_start_in_terminal_mode() {
    use ratatui::style::Color;
    let mut h = highlight_harness(Mode::Terminal, 80, ESP_ERROR, |s| {
        s.terminal_mode.cols = 20;
        s.terminal_mode.dimension_mode = crate::configs::settings::TerminalDimensionMode::FixedCols;
    });
    let bytes = b"\x1b[32mE (12) wifi: connect failed\x1b[0m\r\nnext E (\r\n";
    h.app.terminal_mode.process_rx(TextEncoding::Utf8, bytes);
    let rows = h.draw();
    let first_row = "E (12) wifi: connect";
    assert_eq!(lit_in(&h, &rows, first_row, Color::Red), "#".repeat(20));
    assert_eq!(lit_in(&h, &rows, " failed", Color::Red), "#######");
    assert_eq!(lit_in(&h, &rows, "next E (", Color::Red), "........");

    let mut h = highlight_harness(Mode::Terminal, 80, ESP_ERROR, |s| {
        s.terminal_mode.cols = 120;
    });
    let line = format!("E (1) {}\r\n", "x".repeat(100));
    h.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, line.as_bytes());
    h.draw();
    h.scroll(HistoryAction::PanRight(5));
    let rows = h.draw();
    // the prefix is out of view: the row starts on the space before the x
    assert_eq!(lit_in(&h, &rows, " xxx", Color::Red), "####");
}

/// MAX-237 step 1: highlights are drawn on every entry the view shows, whatever counted its
/// height first: entries counted outside the window (then scrolled to) and entries counted
/// again after a resize, in word and char wrap.
/// How: 40 wrapping lines with an "ERROR" each, fed at once, drawn at the bottom, resized
/// from 30 to 24 columns, then scrolled to the top.
#[test]
fn highlights_on_entries_counted_before_drawn() {
    use crate::configs::WrapMode;
    use ratatui::style::Color;
    for wrap_mode in [WrapMode::Word, WrapMode::Char] {
        let mut h = highlight_harness(Mode::Line, 30, ERROR_RED, |s| {
            s.line_mode.wrap_mode = wrap_mode;
        });
        for n in 0..40 {
            let line = format!("line {n:02} ERROR and a tail long enough to wrap\r\n");
            h.feed(line.as_bytes());
        }
        let rows = h.draw();
        assert_eq!(
            lit_in(&h, &rows, "39 ERROR", Color::Red),
            "...#####",
            "{wrap_mode:?}"
        );

        h.terminal.backend_mut().resize(24, 12);
        let rows = h.draw();
        assert_eq!(
            lit_in(&h, &rows, "39 ERROR", Color::Red),
            "...#####",
            "{wrap_mode:?}"
        );

        h.scroll(HistoryAction::ScrollToTop);
        let rows = h.draw();
        for n in ["00", "01"] {
            assert_eq!(
                lit_in(&h, &rows, &format!("{n} ERROR"), Color::Red),
                "...#####",
                "{wrap_mode:?} {rows:#?}"
            );
        }
    }
}

/// MAX-237 step 1: highlights never change the layout: with and without rules, the same
/// history draws the same text at every scroll position (so the same entry heights and scroll
/// status), before and after a resize, in word and char wrap.
/// How: rules on words, a whole line (`line_start`), any case and a background, over lines
/// with device colors, wide chars and words cut by the wrap; both harnesses paged from the
/// bottom to the top at 37 columns, then at 26.
#[test]
fn highlights_leave_heights_unchanged() {
    use crate::configs::WrapMode;
    let toml = r#"
[errors]
words = ["ERROR", "fail"]
ignore_case = true
fg = "Red"
bg = "Blue"

[esp-error]
line_start = ["E ("]
fg = "Yellow"

"wrap point" = "Green"
"#;
    let lines = [
        "E (12) wifi: connect \x1b[31mfailed\x1b[0m after three tries, ERROR 5",
        "short",
        "a wrap point inside a long sentence that keeps going, error and FAIL in it",
        "wide 漢字漢字漢字 ERROR 漢字漢字漢字漢字 then ascii text to the end",
        "nospacesatallERRORnospacesatallERRORnospacesatallERRORnospaces",
        "\x1b[44mE (1) colored from the start, a wrap point\x1b[0m and more words here",
    ];
    for wrap_mode in [WrapMode::Word, WrapMode::Char] {
        let build = |toml: &str| {
            let mut h = highlight_harness(Mode::Line, 37, toml, |s| {
                s.line_mode.wrap_mode = wrap_mode;
            });
            for round in 0..5 {
                for line in lines {
                    h.feed(format!("{round} {line}\r\n").as_bytes());
                }
            }
            h
        };
        let mut plain = build("");
        let mut lit = build(toml);
        for width in [37, 26] {
            plain.terminal.backend_mut().resize(width, 12);
            lit.terminal.backend_mut().resize(width, 12);
            plain.scroll(HistoryAction::ScrollToBottom);
            lit.scroll(HistoryAction::ScrollToBottom);
            let mut pages = 0;
            loop {
                let (plain_rows, lit_rows) = (plain.draw(), lit.draw());
                assert_eq!(plain_rows, lit_rows, "{wrap_mode:?} {width} cols");
                assert_eq!(
                    plain.app.scroll_status(),
                    lit.app.scroll_status(),
                    "{wrap_mode:?} {width} cols"
                );
                if plain.app.scroll_status().is_top() {
                    break;
                }
                plain.scroll(HistoryAction::ScrollUpPage);
                lit.scroll(HistoryAction::ScrollUpPage);
                pages += 1;
                assert!(pages < 100, "never reached the top");
            }
            assert!(pages > 3, "{wrap_mode:?} {width} cols: {pages} pages");
        }
    }
}

/// MAX-237 step 4: a line's blank end isn't part of its text, in both modes: a rule ending in
/// a space matches before a char, not before the end of the line; the same with a char that
/// isn't ASCII before the match (the terminal looks its cells up then).
/// How: `OK ` over "x OK" and "OK y", then over "é OK" and "é OK y".
#[test]
fn highlight_stops_at_the_line_end() {
    use ratatui::style::Color;
    let toml = "\"OK \" = \"Green\"\n";
    for mode in MODES {
        for lead in ["x", "é"] {
            let (h, rows) = highlighted(mode, toml, &format!("{lead} OK"));
            assert_eq!(lit_in(&h, &rows, " OK", Color::Green), "...", "{mode:?}");
            let (h, rows) = highlighted(mode, toml, &format!("{lead} OK y"));
            assert_eq!(
                lit_in(&h, &rows, " OK y", Color::Green),
                ".###.",
                "{mode:?} {lead}"
            );
        }
    }
}

/// MAX-240: the profiles popup: the folder on top, a row per profile sorted by name, the laid
/// ones with their place in the stack and `◉`, the others `○`, each with its description; an
/// off one says so, one that doesn't read says why; the note on the stack under the rows, the
/// buttons in the border. `K` typed reaches the popup: on a profile that isn't laid, it says so.
/// `l` (Right) on a laid profile does nothing, `h` (Left) takes it off, which the loop lays.
/// How: four rows, `proj` then `board` laid, drawn; then `K` on `arduino`, `l` and `h` on
/// `board`.
#[test]
fn profiles_popup() {
    use crate::{configs::profiles::Listed, overlays::ProfileBrowser};
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 24);
    let row = |name: &str, description: &str, enabled, error: Option<&str>| Listed {
        name: name.to_string(),
        description: description.to_string(),
        enabled,
        error: error.map(str::to_string),
    };
    let rows = vec![
        row("arduino", "Arduino boards", true, None),
        row("board", "My board", true, None),
        row("broken", "", true, Some("expected `=`")),
        row("old", "An old one", false, None),
        row("proj", "", true, None),
    ];
    h.app
        .set_profiles(vec!["proj".to_string(), "board".to_string()]);
    let browser = ProfileBrowser::new(rows, std::path::PathBuf::from("/conf/profiles"));
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Profiles(
            browser,
        ))));
    let rows = h.draw();
    for text in [
        "Folder  /conf/profiles",
        "   ○ arduino  Arduino boards",
        " 2 ◉ board    My board",
        "   ○ broken   doesn't read: expected `=`",
        "   ○ old      off (enabled = false) An old one",
        " 1 ◉ proj",
        "Laid in order: the higher number wins a clash",
        "Lay / take off",
        "K Move up",
        "J Move down",
        "Copy path",
    ] {
        assert!(has(&rows, text), "{text}: {rows:#?}");
    }

    key_do(
        &mut h,
        crossterm::event::KeyCode::Char('K'),
        KeyModifiers::SHIFT,
    );
    assert!(matches!(h.app.overlay(), Some(Overlay::Profiles(_))));
    let toasts = h.app.notifications.active_toasts();
    let last = toasts.last().map(|toast| toast.message.as_str());
    assert_eq!(last, Some("'arduino' isn't laid: lay it first"));

    let key =
        |h: &mut Harness, c| key_do(h, crossterm::event::KeyCode::Char(c), KeyModifiers::NONE);
    key(&mut h, 'j');
    assert!(matches!(key(&mut h, 'l'), UpdateEffect::None));
    let effect = key(&mut h, 'h');
    assert!(matches!(effect, UpdateEffect::LayProfiles(ref stack) if stack == &["proj"]));
}

/// The commands tab cuts a line longer than the popup with `…` in its last column, the
/// scrollbar's column left free: a named command's line, and an action's help.
/// How: a named command with a long line, at 80 columns, the tab drawn and scrolled to the end.
#[test]
fn help_commands_cut_with_an_ellipsis() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 30);
    let mut config = KeyBindingsConfig::default();
    let long = "send 'a very long line that goes on and on past the edge of the popup'";
    config.commands.insert(
        "long".to_string(),
        crate::configs::keybindings::NamedCommandConfig {
            run: long.to_string(),
            help: String::new(),
        },
    );
    h.app.key_resolver = KeyResolver::try_new(&config).unwrap();
    h.app
        .update(Action::App(AppAction::OpenOverlay(Overlay::Help(
            HelpDialog::new(),
        ))));
    h.app.update(Action::Overlay(DialogAction::CycleNext));
    h.app.update(Action::Overlay(DialogAction::CycleNext));
    let rows = h.draw();
    let row = rows
        .iter()
        .find(|row| row.contains(" long "))
        .expect("long");
    // a column left free before the scrollbar's
    assert!(
        row.contains("on and on past the") && row.contains("… │"),
        "{row}"
    );
    assert!(!row.contains("popup'"), "{row}");

    h.app.update(Action::Overlay(DialogAction::End));
    let rows = h.draw();
    // an action's help cut, whichever is shown there as commands are added
    let cut = rows
        .iter()
        .find(|row| row.contains('…') && !row.contains(" long "));
    assert!(cut.is_some(), "{rows:#?}");
}

/// MAX-250: the copy cursor and a selection are drawn on the partial RX line, in the text and
/// the raw panel, and stay on the same chars once its line end arrives.
/// How: "first", then "prompt> ab" not ended, Hex panel. Copy mode, down: the cursor is on the
/// "p". Select to the line end: "prompt> ab" and its bytes are selected (the selection's
/// ghost in the panel, MAX-262). "cd" and the line end
/// arrive: "prompt> ab" still selected, "cd" not.
#[test]
fn copy_cursor_and_selection_on_the_partial_line() {
    let selection = h_theme().ui.selection.bg;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.feed(b"first\r\nprompt> ab");
    h.draw();
    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::MoveDown);
    let rows = h.draw();
    assert_eq!(under_cursor(&mut h, &rows), "pr");

    copy(&mut h, CopyModeAction::Select);
    copy(&mut h, CopyModeAction::EndOfLine);
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "prompt> ab");
    assert_eq!(bg_at(&h, (x, y)), selection);
    assert_eq!(bg_at(&h, (x + 9, y)), selection);
    let ghost = h_theme().ui.selection_ghost.bg;
    let (x, y) = cell_of(&rows, "70 72");
    assert_eq!(bg_at(&h, (x, y)), ghost);
    assert_eq!(bg_at(&h, cell_of(&rows, "61 62")), ghost);

    h.feed(b"cd\r\n");
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "prompt> abcd");
    assert_eq!(bg_at(&h, (x, y)), selection);
    assert_eq!(bg_at(&h, (x + 9, y)), selection);
    assert_ne!(bg_at(&h, (x + 10, y)), selection);
}

/// MAX-250: the partial RX line is decoded with the encoding, like the line it becomes, so
/// copy mode's chars are the ones drawn.
/// How: "x" E9 "y" not ended, received as Latin1: drawn "xéy".
#[test]
fn partial_line_drawn_with_the_encoding() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.app.settings_mut().encoding = TextEncoding::Latin1;
    h.feed_as(TextEncoding::Latin1, b"first\r\nx\xE9y");
    let rows = h.draw();
    assert!(shows(&rows, "xéy"), "{rows:#?}");
}

/// MAX-250: a jump to a mark put on the line being received (a crash trigger's, MAX-220)
/// shows it, before its line end too: the view is built around the last entry.
/// How: 30 lines, "boot>" not ended and marked, view scrolled to the top, jump to the mark.
#[test]
fn mark_jump_to_the_partial_line() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    for i in 0..30 {
        h.feed(format!("line {i}\r\n").as_bytes());
    }
    h.feed(b"boot>");
    h.app.line_mode.mark_receiving('a');
    h.draw();
    h.scroll(HistoryAction::ScrollToTop);
    let rows = h.draw();
    assert!(!shows(&rows, "boot>"));
    h.app.line_mode.jump_to_mark('a');
    let rows = h.draw();
    assert!(shows(&rows, "boot>"), "{rows:#?}");
}

/// MAX-250: the mouse selects in the partial RX line like in an entry, on its wrapped rows
/// too: a click puts the copy cursor there, a drag from the last entry into it yanks across
/// both, a drag past the history's bottom right stops at its last char.
/// How: wrapped lines with timestamps, then "boot> one two three four five six seven" not
/// ended, which wraps. Click "two", drag "theta" to "seven", drag "one" to far below right.
#[test]
fn mouse_selects_in_the_partial_line() {
    let mut h = wrapped_lines();
    h.feed(b"boot> one two three four five six seven");
    let rows = h.draw();
    let partial_row = cell_of(&rows, "boot>").1;
    assert!(
        rows[partial_row as usize + 1].contains("seven"),
        "{rows:#?}"
    );

    let (x, y) = cell_of(&rows, "two");
    click(&mut h, (x + 1, y));
    h.draw();
    assert_eq!(cursor_cell(&mut h), (x + 1, y));
    assert_eq!(h.app.line_mode.copy_state().cursor.line_idx, 30);
    h.app.update(Action::CopyMode(CopyModeAction::Exit));

    let rows = h.draw();
    // the "theta" ending line 29, the row above the partial line
    let above = &rows[partial_row as usize - 1];
    let from = (
        above[..above.find("theta").unwrap()].chars().count() as u16,
        partial_row - 1,
    );
    let (x, y) = cell_of(&rows, "seven");
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), from);
    mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), (x + 4, y));
    match mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (x + 4, y)) {
        UpdateEffect::CopyToClipboard(text) => {
            assert_eq!(text, "theta\nboot> one two three four five six seven")
        }
        _ => panic!("expected a yank"),
    }

    let rows = h.draw();
    let from = cell_of(&rows, "one");
    let below = (200, 200);
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), from);
    mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), below);
    match mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), below) {
        UpdateEffect::CopyToClipboard(text) => {
            assert_eq!(text, "one two three four five six seven")
        }
        _ => panic!("expected a yank"),
    }
}

/// MAX-250: the raw panel pans to the raw copy cursor on the partial RX line, as on an entry.
/// How: Truncate, Hex panel, "first" then 100 "a" and "QQ" not ended. Copy mode (on the
/// partial line), raw side, line end: the panel panned and the cursor is drawn on the last
/// "Q" (51).
#[test]
fn raw_pan_follows_the_cursor_on_the_partial_line() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.app.settings_mut().line_mode.wrap_mode = crate::configs::WrapMode::Truncate;
    let mut bytes = b"first\r\n".to_vec();
    bytes.extend([b'a'; 100]);
    bytes.extend(b"QQ");
    h.feed(&bytes);
    h.draw();
    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    copy(&mut h, CopyModeAction::Enter);
    assert_eq!(h.app.line_mode.copy_state().cursor.line_idx, 1);
    copy(&mut h, CopyModeAction::ToggleSide);
    copy(&mut h, CopyModeAction::EndOfLine);
    let rows = h.draw();
    assert!(h.app.line_mode.line_bytes().pan_x() > 0);
    assert_eq!(under_cursor(&mut h, &rows), "51");
}

/// MAX-249 step 0: terminal mode's raw panel shows a valid multi-byte char as its bytes,
/// and a raw yank gives them; the invalid bytes fix must not change it.
/// How: "aé" on the grid's last row, Hex panel: 61 C3 A9 shown; copy mode, select the row
/// and yank raw.
#[test]
fn terminal_raw_panel_keeps_valid_utf8_bytes() {
    let mut h = terminal_raw("aé".as_bytes());
    let rows = h.draw();
    assert!(shows(&rows, "61 C3 A9"), "{rows:#?}");

    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::StartOfLine);
    copy(&mut h, CopyModeAction::Select);
    copy(&mut h, CopyModeAction::EndOfLine);
    match copy(&mut h, CopyModeAction::YankRaw) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "61 C3 A9"),
        _ => panic!("expected a yank"),
    }
}

/// MAX-249: terminal mode draws invalid UTF-8 as `�`, one cell each, and a copy gives it.
/// How: "a" F1 80 "b" on the grid's last row: the screen shows a�b; copy mode, select the
/// row and yank.
#[test]
fn terminal_draws_invalid_utf8() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
        s.mode = Mode::Terminal;
    });
    let mut bytes = b"\r\n".repeat(23);
    bytes.extend_from_slice(b"a\xF1\x80b");
    h.app.terminal_mode.process_rx(TextEncoding::Utf8, &bytes);
    let rows = h.draw();
    assert!(shows(&rows, "a\u{FFFD}b"), "{rows:#?}");

    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::StartOfLine);
    copy(&mut h, CopyModeAction::Select);
    copy(&mut h, CopyModeAction::EndOfLine);
    match copy(&mut h, CopyModeAction::Yank) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "a\u{FFFD}b"),
        _ => panic!("expected a yank"),
    }
}

/// A terminal harness `w` columns wide with the Hex raw panel and `bytes` received on the
/// grid's last row, from offset 48 (0x30): the start of a dump line
fn terminal_raw_on(w: u16, bytes: &[u8]) -> Harness {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, w, 12, |s| {
        s.mode = Mode::Terminal;
    });
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    let mut all = b"\r\n".repeat(24);
    all.extend_from_slice(bytes);
    h.device_rx(&all, false, false, true);
    h
}

fn terminal_raw(bytes: &[u8]) -> Harness {
    terminal_raw_on(80, bytes)
}

/// MAX-249 step 3: the raw panel shows invalid bytes as they were received, and a raw yank
/// gives them.
/// How: "a" F1 80 "b": the panel shows 61 F1 80 62; copy mode, select the row and yank raw.
#[test]
fn terminal_raw_panel_shows_invalid_bytes() {
    let mut h = terminal_raw(b"a\xF1\x80b");
    let rows = h.draw();
    assert!(shows(&rows, "61 F1 80 62"), "{rows:#?}");

    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::StartOfLine);
    copy(&mut h, CopyModeAction::Select);
    copy(&mut h, CopyModeAction::EndOfLine);
    match copy(&mut h, CopyModeAction::YankRaw) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "61 F1 80 62"),
        _ => panic!("expected a yank"),
    }
}

/// MAX-252 step 2: terminal mode's raw panel is a dump of the bytes received, 8 a line by
/// absolute offset: the offset, the bytes, their text (`.` for the others), each byte in its
/// class's color, ESC in its own; the offset column muted.
/// How: 160 columns (8 bytes fit, not 16), "a" F1 80 "b" ESC[0m from offset 0x30
#[test]
fn terminal_raw_panel_is_a_dump() {
    let theme = h_theme();
    let mut h = terminal_raw_on(160, b"a\xF1\x80b\x1b[0m");
    let rows = h.draw();
    assert!(
        shows(&rows, "00000028  0D 0A 0D 0A 0D 0A 0D 0A  ........"),
        "{rows:#?}"
    );
    let line = "00000030  61 F1 80 62 1B 5B 30 6D  a..b.[0m";
    assert!(shows(&rows, line), "{rows:#?}");

    let fg = |at: (u16, u16)| h.terminal.backend().buffer()[at].fg;
    let (x, y) = cell_of(&rows, line);
    assert_eq!(fg((x, y)), theme.palette.text_muted);
    assert_eq!(fg((x + 10, y)), theme.raw_inspector.byte_ascii, "61");
    assert_eq!(fg((x + 22, y)), theme.raw_inspector.byte_escape, "1B");
    assert_eq!(
        fg((x + 39, y)),
        theme.raw_inspector.byte_escape,
        "the ESC's '.'"
    );
    assert_ne!(
        theme.raw_inspector.byte_escape,
        theme.raw_inspector.byte_control
    );
}

/// MAX-265: line mode's raw panel colors each byte by what it is in the encoding: `U` and
/// `~` ASCII, the bytes of `é` a char's, the broken `F1 80` no char's.
/// How: "U~" C3 A9 F1 80 in UTF-8, Hex panel
#[test]
fn line_raw_panel_colors_bytes_by_class() {
    let theme = h_theme().raw_inspector;
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 80, 12);
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.feed(b"U~\xC3\xA9\xF1\x80\r\n");
    let rows = h.draw();
    let fg = |at: (u16, u16)| h.terminal.backend().buffer()[at].fg;
    let (x, y) = cell_of(&rows, "55 7E C3 A9 F1 80");
    let colors: Vec<_> = (0..6).map(|i| fg((x + 3 * i, y))).collect();
    let expected = [
        theme.byte_ascii,
        theme.byte_ascii,
        theme.byte_text,
        theme.byte_text,
        theme.byte_invalid,
        theme.byte_invalid,
    ];
    assert_eq!(colors, expected);
}

/// MAX-265: the dump colors each byte by what it is in the encoding, in both columns, and a
/// char cut by a line's end is seen whole: its bytes on both lines are a char's.
/// How: 160 columns (8 bytes a line), from offset 0x30: "U~" C3 A9 F1 80 "a" E2 | 82 AC "b"
/// (`€` across the line's end)
#[test]
fn dump_colors_bytes_by_class() {
    let theme = h_theme().raw_inspector;
    let mut h = terminal_raw_on(160, b"U~\xC3\xA9\xF1\x80a\xE2\x82\xACb");
    let rows = h.draw();
    let fg = |at: (u16, u16)| h.terminal.backend().buffer()[at].fg;
    let (x, y) = cell_of(&rows, "00000030  55 7E C3 A9 F1 80 61 E2  U~....a.");
    let digits: Vec<_> = (0..8).map(|i| fg((x + 10 + 3 * i, y))).collect();
    let chars: Vec<_> = (0..8).map(|i| fg((x + 35 + i, y))).collect();
    let expected = [
        theme.byte_ascii,
        theme.byte_ascii,
        theme.byte_text,
        theme.byte_text,
        theme.byte_invalid,
        theme.byte_invalid,
        theme.byte_ascii,
        theme.byte_text,
    ];
    assert_eq!(digits, expected);
    assert_eq!(chars, expected);
    let (x, y) = cell_of(&rows, "00000038  82 AC 62");
    assert_eq!(fg((x + 10, y)), theme.byte_text, "82");
    assert_eq!(fg((x + 13, y)), theme.byte_text, "AC");
}

/// MAX-252 step 2: the dump shows the live end; the wheel over the panel scrolls it alone (the
/// screen stays), and it stays on its bytes while more come; back down, it follows again.
/// How: 160 columns, 20 lines of 8 bytes ("line NN\n") on 11 rows, wheel up twice (3 lines a
/// notch), 5 more lines, wheel down 4 times and one more line
#[test]
fn terminal_dump_scrolls_on_its_own() {
    let mut h = terminal_raw_on(160, b"");
    let feed = |h: &mut Harness, range: std::ops::Range<usize>| {
        for i in range {
            let line = format!("line {i:02}\n");
            h.device_rx(line.as_bytes(), false, false, true);
        }
    };
    feed(&mut h, 0..20);
    let rows = h.draw();
    assert!(shows(&rows, "line 19."), "{rows:#?}");
    let screen_offset = h.app.terminal_mode.scroller().offset_y;

    let (x, y) = cell_of(&rows, "line 19.");
    mouse_do(&mut h, MouseEventKind::ScrollUp, (x, y));
    mouse_do(&mut h, MouseEventKind::ScrollUp, (x, y));
    let rows = h.draw();
    assert!(
        shows(&rows, "line 13.") && !shows(&rows, "line 14."),
        "{rows:#?}"
    );
    assert_eq!(h.app.terminal_mode.scroller().offset_y, screen_offset);

    // the dump's lines, from their offset, without the scrollbar (its thumb moves as the
    // bytes come)
    let dump = |rows: &[String]| -> Vec<String> {
        let bar: &[char] = &['▲', '▼', '█', '│', ' '];
        rows.iter()
            .filter_map(|row| row.find("000000").map(|at| row[at..].trim_end_matches(bar)))
            .map(str::to_owned)
            .collect()
    };
    let scrolled = dump(&rows);
    feed(&mut h, 20..25);
    assert_eq!(dump(&h.draw()), scrolled);

    // 4 notches go past the live top: it follows again
    for _ in 0..4 {
        mouse_do(&mut h, MouseEventKind::ScrollDown, (x, y));
    }
    feed(&mut h, 25..26);
    let rows = h.draw();
    assert!(shows(&rows, "line 25."), "{rows:#?}");
}

/// MAX-252: `Ctrl-a Shift-Up` / `Ctrl-a Shift-Down` (`scroll-side-up` / `scroll-side-down`)
/// scroll the dump a line and `Ctrl-a Shift-PageUp` / `Shift-PageDown` a page, the screen
/// staying; the prefix stays between them, another key ends it.
/// How: 160 columns, 20 lines of 8 bytes ("line NN\n", one a dump line); `Ctrl-a` once, 3 lines
/// up and back down, a page up and back down, Esc
#[test]
fn terminal_dump_scrolls_with_keys() {
    use crossterm::event::KeyCode::{Char, Down, Esc, PageDown, PageUp, Up};
    let mut h = terminal_raw_on(160, b"");
    for i in 0..20 {
        let line = format!("line {i:02}\n");
        h.device_rx(line.as_bytes(), false, false, true);
    }
    assert!(shows(&h.draw(), "line 19."));
    let screen_offset = h.app.terminal_mode.scroller().offset_y;
    // the prefix stays after a side scroll: the key again scrolls again
    key_do(&mut h, Char('a'), KeyModifiers::CONTROL);
    for _ in 0..3 {
        key_do(&mut h, Up, KeyModifiers::SHIFT);
    }
    let rows = h.draw();
    assert!(
        shows(&rows, "line 16.") && !shows(&rows, "line 17."),
        "{rows:#?}"
    );
    assert_eq!(h.app.terminal_mode.scroller().offset_y, screen_offset);

    for _ in 0..3 {
        key_do(&mut h, Down, KeyModifiers::SHIFT);
    }
    assert!(shows(&h.draw(), "line 19."));
    assert!(h.app.is_prefix_active());

    // a page: the rows shown but one; another key ends the prefix
    key_do(&mut h, PageUp, KeyModifiers::SHIFT);
    let rows = h.draw();
    assert!(
        !shows(&rows, "line 10.") && !shows(&rows, "line 19."),
        "{rows:#?}"
    );
    key_do(&mut h, PageDown, KeyModifiers::SHIFT);
    assert!(shows(&h.draw(), "line 19."));
    key_do(&mut h, Esc, KeyModifiers::NONE);
    assert!(!h.app.is_prefix_active());
}

/// MAX-252: in copy mode `Ctrl-y` / `Ctrl-e` scroll the view the cursor is in, the cursor
/// staying: the dump with the cursor in it, the screen otherwise.
/// How: the 20 lines of `terminal_dump_scrolls_with_keys`; copy mode, Tab into the dump,
/// `Ctrl-y` twice; Tab back to the screen, `Ctrl-y` once
#[test]
fn copy_mode_scrolls_the_view_of_its_cursor() {
    use crossterm::event::KeyCode::{Char, Tab};
    let mut h = terminal_raw_on(160, b"");
    for i in 0..20 {
        let line = format!("line {i:02}\n");
        h.device_rx(line.as_bytes(), false, false, true);
    }
    h.draw();
    let screen_offset = h.app.terminal_mode.scroller().offset_y;
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    key_do(&mut h, Tab, KeyModifiers::NONE);
    let cursor = |h: &Harness| h.app.terminal_mode.dump_copy().map(|copy| copy.cursor);
    let in_dump = cursor(&h);
    assert!(in_dump.is_some());

    key_do(&mut h, Char('y'), KeyModifiers::CONTROL);
    key_do(&mut h, Char('y'), KeyModifiers::CONTROL);
    let rows = h.draw();
    assert!(
        shows(&rows, "line 17.") && !shows(&rows, "line 18."),
        "{rows:#?}"
    );
    assert_eq!(cursor(&h), in_dump);
    assert_eq!(h.app.terminal_mode.scroller().offset_y, screen_offset);

    key_do(&mut h, Tab, KeyModifiers::NONE);
    key_do(&mut h, Char('y'), KeyModifiers::CONTROL);
    h.draw();
    assert_eq!(h.app.terminal_mode.scroller().offset_y, screen_offset + 1);
}

/// MAX-252 step 3: Tab puts the copy cursor in the dump, on the last byte shown; it moves by
/// byte and line, its selection is drawn in both columns (the cursor's char in the text column
/// as a ghost), `y` yanks the bytes in the view's
/// radix and `Y` as received; Tab goes back to the screen.
/// How: 160 columns, "a" F1 80 "b" ESC[0m from 0x30. Copy mode, Tab: on 6D; line start: 61;
/// select 3 bytes right; yank. Again with `Y`. Then Tab twice
#[test]
fn terminal_copy_mode_in_the_dump() {
    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    let mut h = terminal_raw_on(160, b"a\xF1\x80b\x1b[0m");
    h.draw();
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::ToggleSide);
    assert_eq!(h.app.copy_side(), Some(CopySide::Raw));
    let rows = h.draw();
    assert_eq!(under_cursor(&mut h, &rows), "6D");

    copy(&mut h, CopyModeAction::StartOfLine);
    copy(&mut h, CopyModeAction::Select);
    for _ in 0..3 {
        copy(&mut h, CopyModeAction::MoveRight);
    }
    let rows = h.draw();
    assert_eq!(under_cursor(&mut h, &rows), "62");
    let selection = h_theme().ui.selection_raw.bg;
    let (x, y) = cell_of(&rows, "61 F1 80 62 1B");
    assert_eq!(bg_at(&h, (x, y)), selection, "61");
    assert_eq!(bg_at(&h, (x + 2, y)), selection, "the space after 61");
    assert_ne!(bg_at(&h, (x + 12, y)), selection, "1B");
    let (x, y) = cell_of(&rows, "a..b.[0m");
    assert_eq!(bg_at(&h, (x, y)), selection, "a in the text column");
    let ghost = h_theme().ui.cursor_ghost.bg;
    assert_eq!(
        bg_at(&h, (x + 3, y)),
        ghost,
        "the cursor's b in the text column"
    );
    assert_ne!(bg_at(&h, (x + 4, y)), selection, "ESC in the text column");
    match copy(&mut h, CopyModeAction::Yank) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "61 F1 80 62"),
        _ => panic!("expected a yank"),
    }
    assert_eq!(h.app.copy_side(), None);

    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::ToggleSide);
    copy(&mut h, CopyModeAction::StartOfLine);
    copy(&mut h, CopyModeAction::Select);
    copy(&mut h, CopyModeAction::EndOfLine);
    match copy(&mut h, CopyModeAction::YankRaw) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "a\u{FFFD}b\x1b[0m"),
        _ => panic!("expected a yank"),
    }

    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::ToggleSide);
    copy(&mut h, CopyModeAction::ToggleSide);
    assert_eq!(h.app.copy_side(), Some(CopySide::Text));
}

/// MAX-277: a link's text is drawn in the `link` style, underlined by default, the text
/// around it not; once written over, it's drawn as plain text.
/// How: "a" then a link "link" then "b"; then a line end and "a" link "LINK" over it
#[test]
fn terminal_links_underlined() {
    use ratatui::style::Modifier;
    let mut h = terminal_raw_on(80, b"a\x1b]8;;http://x\x07link\x1b]8;;\x07b");
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "alinkb");
    let underlined = |h: &Harness, x| {
        let cell = &h.terminal.backend().buffer()[(x, y)];
        cell.style().add_modifier.contains(Modifier::UNDERLINED)
    };
    assert!(!underlined(&h, x), "a");
    for x in x + 1..x + 5 {
        assert!(underlined(&h, x), "{x}");
    }
    assert!(!underlined(&h, x + 5), "b");

    h.device_rx(b"\raLINK", false, false, true);
    h.draw();
    assert!(!underlined(&h, x + 1), "written over");
}

/// MAX-277: a plain click on a link's text copies its URI, said as the link copied; a click
/// beside it only focuses, as before. In copy mode, `gx` on a link copies it and copy mode
/// stays; off a link it copies nothing.
/// How: "a" then a link "link" then "b". Click the "i", then the "a". Copy mode, the cursor
/// on the "l": `g` `x`; on the "a": `g` `x`
#[test]
fn terminal_link_copied_by_click_and_gx() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 80, 12, |s| {
        s.mode = Mode::Terminal;
    });
    h.app.feed_rx(b"a\x1b]8;;http://x/y\x07link\x1b]8;;\x07b");
    let rows = h.draw();
    let (x, y) = cell_of(&rows, "alinkb");
    let is_link = |effect: UpdateEffect| {
        matches!(effect, UpdateEffect::CopyToClipboardAs { text, what }
            if text == "http://x/y" && what == "link")
    };

    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), (x + 2, y));
    let effect = mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (x + 2, y));
    assert!(is_link(effect));
    assert_eq!(h.app.copy_side(), None);
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), (x, y));
    let effect = mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (x, y));
    assert!(matches!(effect, UpdateEffect::None));

    let key = |h: &mut Harness, c| {
        let event = Event::Key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char(c),
            KeyModifiers::NONE,
        ));
        let action = crate::inputs::handle_event(event, &h.app);
        h.app.update(action)
    };
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    h.app.update(Action::CopyMode(CopyModeAction::StartOfLine));
    h.app.update(Action::CopyMode(CopyModeAction::MoveRight));
    key(&mut h, 'g');
    assert!(is_link(key(&mut h, 'x')));
    assert_eq!(h.app.copy_side(), Some(CopySide::Text));

    h.app.update(Action::CopyMode(CopyModeAction::MoveLeft));
    key(&mut h, 'g');
    assert!(matches!(key(&mut h, 'x'), UpdateEffect::None));
    assert_eq!(h.app.copy_side(), Some(CopySide::Text));
}

/// The screen cell of byte `offset`'s digits in the dump as last drawn, none when it isn't shown
fn dump_cell(h: &Harness, offset: u64) -> Option<(u16, u16)> {
    let map = h.app.frame_map();
    let crate::app::types::RawRows::Dump {
        top_line, width, ..
    } = map.raw_rows
    else {
        return None;
    };
    let width = width.max(1) as u64;
    let row = (offset / width).checked_sub(top_line)?;
    let col = ((offset % width) as usize * map.raw_stride).checked_sub(map.raw_pan_x)?;
    let (x, y) = (map.raw_area.x + col as u16, map.raw_area.y + row as u16);
    (row < u64::from(map.raw_area.height) && col < usize::from(map.raw_area.width))
        .then_some((x, y))
}

/// MAX-256 step 2: with the screen's copy cursor on a cell, the dump shows the bytes that wrote
/// it: the write it shows bright, the earlier writes there dimmer; they move with the cursor.
/// How: 160 columns, CR "10%" CR "20%" CR "30%" (after 48 bytes of CR LF: '1' 49, '2' 53, '3' 57);
/// copy mode, the line's start, then one char right
#[test]
fn screen_cursor_ghosts_in_the_dump() {
    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    let mut h = terminal_raw_on(160, b"\r10%\r20%\r30%");
    h.draw();
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::StartOfLine);
    h.draw();
    let theme = h_theme();
    let (shown, old) = (theme.ui.cursor_ghost.bg, theme.ui.cursor_ghost_old.bg);
    let bg = |h: &Harness, offset| bg_at(h, dump_cell(h, offset).unwrap());
    assert_eq!(bg(&h, 57), shown, "'3'");
    assert_eq!(bg(&h, 53), old, "'2'");
    assert_eq!(bg(&h, 49), old, "'1'");
    assert_ne!(bg(&h, 58), shown, "the '0' after");

    copy(&mut h, CopyModeAction::MoveRight);
    h.draw();
    assert_eq!(bg(&h, 58), shown, "'0' of 30%");
    assert_eq!(bg(&h, 54), old, "'0' of 20%");
    assert_ne!(bg(&h, 57), shown, "'3'");

    // off copy mode, no ghost
    copy(&mut h, CopyModeAction::Exit);
    h.draw();
    assert_ne!(bg(&h, 58), shown);
}

/// MAX-256 step 2: the dump follows the screen's copy cursor to its bytes, by the fewest lines,
/// when the cursor moves; bytes arriving don't move it back.
/// How: 160 columns, 60 lines "line NN" CR LF (9 bytes, after 48 of CR LF); copy mode, the
/// cursor put on "line 05" (byte 93); 10 more lines; then a line down ("line 06", byte 102)
#[test]
fn the_dump_follows_the_screen_cursor() {
    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    let lines: String = (0..60).map(|i| format!("line {i:02}\r\n")).collect();
    let mut h = terminal_raw_on(160, lines.as_bytes());
    h.draw();
    assert_eq!(dump_cell(&h, 93), None, "the dump shows the live end");
    copy(&mut h, CopyModeAction::Enter);
    h.app.terminal_mode.copy_state_mut().jump_to(24 + 5, 0);
    h.draw();
    let shown = h_theme().ui.cursor_ghost.bg;
    let cell = dump_cell(&h, 93).expect("the dump went to 'line 05'");
    assert_eq!(bg_at(&h, cell), shown);

    let more: String = (60..70).map(|i| format!("line {i:02}\r\n")).collect();
    h.device_rx(more.as_bytes(), false, false, true);
    h.draw();
    assert_eq!(dump_cell(&h, 93), Some(cell), "new bytes don't move it");

    copy(&mut h, CopyModeAction::MoveDown);
    h.draw();
    let cell = dump_cell(&h, 102).expect("'line 06' shown");
    assert_eq!(bg_at(&h, cell), shown);
}

/// MAX-256 step 2: with the byte trace off, the screen's copy cursor has no bytes in the dump.
/// How: CR "10%" CR "20%"; the trace turned off; copy mode on the '2'
#[test]
fn no_ghosts_without_the_byte_trace() {
    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    let mut h = terminal_raw_on(160, b"\r10%\r20%");
    h.app
        .update(Action::App(crate::inputs::AppAction::ToggleSetting(
            crate::overlays::SettingKey::ByteTrace,
        )));
    h.draw();
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::StartOfLine);
    h.draw();
    let theme = h_theme();
    for offset in [49, 53] {
        let bg = bg_at(&h, dump_cell(&h, offset).unwrap());
        assert_ne!(bg, theme.ui.cursor_ghost.bg, "{offset}");
        assert_ne!(bg, theme.ui.cursor_ghost_old.bg, "{offset}");
    }
}

/// The screen cell of world position `(line, col)` as last drawn, none when it isn't shown
fn screen_cell(h: &Harness, line: usize, col: usize) -> Option<(u16, u16)> {
    let map = h.app.frame_map();
    let row = map
        .text_rows
        .iter()
        .position(|row| row.as_ref().is_some_and(|row| row.line_idx == line))?;
    let first = match map.text_rows[row].as_ref()?.chars {
        crate::app::types::RowChars::Grid { first } => first,
        _ => 0,
    };
    let col = col.checked_sub(first)?;
    (col < usize::from(map.text_area.width))
        .then_some((map.text_area.x + col as u16, map.text_area.y + row as u16))
}

/// MAX-256 step 3: with the copy cursor in the dump, the screen shows the cell its byte drew:
/// as the cursor's ghost while the cell still shows it, dimmer once written over, none for a
/// byte that draws nothing. Tab lands each cursor on the other's traced place.
/// How: CR "10%" CR "20%" CR "30%" ('2' 53, CR 56, '3' 57, '0' 58); copy mode on the '3', Tab
/// (the dump cursor on 57); left 4 (on '2', written over); left (CR); right 6 (the '0' of
/// 30%), Tab back
#[test]
fn dump_cursor_ghost_on_the_screen() {
    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    let mut h = terminal_raw_on(160, b"\r10%\r20%\r30%");
    h.draw();
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::StartOfLine);
    let line = h.app.terminal_mode.copy_state().cursor.line_idx;
    copy(&mut h, CopyModeAction::ToggleSide);
    assert_eq!(
        h.app.terminal_mode.dump_copy().map(|copy| copy.cursor),
        Some(57)
    );
    h.draw();
    let theme = h_theme();
    let (shown, old) = (theme.ui.cursor_ghost.bg, theme.ui.cursor_ghost_old.bg);
    let cell0 = screen_cell(&h, line, 0).unwrap();
    assert_eq!(bg_at(&h, cell0), shown, "the '3'");

    for _ in 0..4 {
        copy(&mut h, CopyModeAction::MoveLeft);
    }
    h.draw();
    assert_eq!(bg_at(&h, cell0), old, "the '2', written over");

    copy(&mut h, CopyModeAction::MoveLeft);
    h.draw();
    assert_ne!(bg_at(&h, cell0), old, "the CR draws nothing");
    assert_ne!(bg_at(&h, cell0), shown);

    for _ in 0..6 {
        copy(&mut h, CopyModeAction::MoveRight);
    }
    h.draw();
    assert_eq!(
        bg_at(&h, screen_cell(&h, line, 1).unwrap()),
        shown,
        "the '0'"
    );
    copy(&mut h, CopyModeAction::ToggleSide);
    let cursor = h.app.terminal_mode.copy_state().cursor;
    assert_eq!((cursor.line_idx, cursor.char_idx), (line, 1));
}

/// MAX-256 step 3: the screen follows the dump's copy cursor to its byte's cell, out of view
/// before.
/// How: 160 columns, 60 lines "line NN" CR LF (9 bytes, after 48 of CR LF); copy mode in the
/// dump, its cursor put on 'l' of "line 05" (byte 93, world line 29)
#[test]
fn the_screen_follows_the_dump_cursor() {
    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    let lines: String = (0..60).map(|i| format!("line {i:02}\r\n")).collect();
    let mut h = terminal_raw_on(160, lines.as_bytes());
    h.draw();
    assert_eq!(
        screen_cell(&h, 29, 0),
        None,
        "the screen shows the live end"
    );
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::ToggleSide);
    h.app
        .terminal_mode
        .dump_mut()
        .cursor_to(&h.app.rx_bytes, 93);
    h.draw();
    let cell = screen_cell(&h, 29, 0).expect("the screen went to 'line 05'");
    assert_eq!(bg_at(&h, cell), h_theme().ui.cursor_ghost.bg);
}

/// MAX-256 step 4: a selection on the screen shows in the dump as the bytes that make it: the
/// selected chars' bytes and the sequences and line ends between them, not bytes that drew
/// other text. As the selection's ghost (MAX-262), the cursor's ghost on its end mixed with it.
/// How: (after 48 bytes of CR LF) "a" ESC[31m "cd" is "ab" ESC[31m "cd" ESC[0m CR LF "xy": 'a'
/// 48, 'b' 49, ESC[31m 50..55, 'c' 55, 'd' 56, ESC[0m 57..61, CR LF 61..63, 'x' 63, 'y' 64.
/// Select "bc"; then from 'd' a line down. Then "a" ESC[5G "b" ESC[3G "c": 'a' 48, 'b' 53, 'c' 58
/// on columns 0, 4, 2: select columns 0 to 2
#[test]
fn screen_selection_mirrors_in_the_dump() {
    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    let mut h = terminal_raw_on(160, b"ab\x1b[31mcd\x1b[0m\r\nxy");
    h.draw();
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::MoveUp);
    copy(&mut h, CopyModeAction::StartOfLine);
    copy(&mut h, CopyModeAction::MoveRight);
    copy(&mut h, CopyModeAction::Select);
    copy(&mut h, CopyModeAction::MoveRight);
    h.draw();
    let selected = h_theme().ui.selection_ghost.bg;
    // #5F3A5F and #4A4A5A averaged
    let ghost = Some(ratatui::style::Color::Rgb(0x54, 0x42, 0x5C));
    let bg = |h: &Harness, offset| bg_at(h, dump_cell(h, offset).unwrap());
    for offset in [49, 50, 54] {
        assert_eq!(bg(&h, offset), selected, "{offset}");
    }
    // the cursor's char: its ghost mixed with the selection's
    assert_eq!(bg(&h, 55), ghost, "'c'");
    for offset in [48, 56] {
        assert_ne!(bg(&h, offset), selected, "{offset}");
    }

    copy(&mut h, CopyModeAction::Select);
    copy(&mut h, CopyModeAction::MoveRight);
    copy(&mut h, CopyModeAction::Select);
    copy(&mut h, CopyModeAction::MoveDown);
    h.draw();
    for offset in [56, 59, 62, 63] {
        assert_eq!(bg(&h, offset), selected, "{offset}");
    }
    assert_eq!(bg(&h, 64), ghost, "'y', the cursor's");

    let mut h = terminal_raw_on(160, b"a\x1b[5Gb\x1b[3Gc");
    h.draw();
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::StartOfLine);
    copy(&mut h, CopyModeAction::Select);
    copy(&mut h, CopyModeAction::MoveRight);
    copy(&mut h, CopyModeAction::MoveRight);
    h.draw();
    assert_eq!(bg(&h, 48), selected, "'a'");
    assert_eq!(bg(&h, 58), ghost, "'c', the cursor's");
    assert_ne!(bg(&h, 53), selected, "'b' drew another cell");
}

/// MAX-256 step 4: a selection in the dump shows on the screen as the cells its bytes drew: in
/// the dump selection's ghost while they show them (MAX-262), dimmer once written over: still
/// selected.
/// How: CR "10%" CR "20%" CR "30%" ('2' 53, '0' 54, '3' 57, '0' 58); copy mode on the '3', Tab,
/// select "30" (the cursor's '0' mixed with its ghost, MAX-262); then the dump cursor 4 left
/// (on '2'), select "20"
#[test]
fn dump_selection_mirrors_on_the_screen() {
    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    let mut h = terminal_raw_on(160, b"\r10%\r20%\r30%");
    h.draw();
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::StartOfLine);
    let line = h.app.terminal_mode.copy_state().cursor.line_idx;
    copy(&mut h, CopyModeAction::ToggleSide);
    copy(&mut h, CopyModeAction::Select);
    copy(&mut h, CopyModeAction::MoveRight);
    h.draw();
    let theme = h_theme();
    let cell = |h: &Harness, col| bg_at(h, screen_cell(h, line, col).unwrap());
    let ghost = theme.ui.selection_raw_ghost;
    assert_eq!(cell(&h, 0), ghost.bg, "the '3'");
    // the dump cursor's ghost on the selection's end: #5F3434 and #4A4A5A averaged
    let mixed = Some(ratatui::style::Color::Rgb(0x54, 0x3F, 0x47));
    assert_eq!(cell(&h, 1), mixed, "the '0', the cursor's");

    copy(&mut h, CopyModeAction::Select);
    for _ in 0..5 {
        copy(&mut h, CopyModeAction::MoveLeft);
    }
    copy(&mut h, CopyModeAction::Select);
    copy(&mut h, CopyModeAction::MoveRight);
    h.draw();
    let written_over = h.terminal.backend().buffer()[screen_cell(&h, line, 0).unwrap()].style();
    assert_eq!(written_over.bg, ghost.bg, "the '2', written over");
    assert!(
        written_over
            .add_modifier
            .contains(ratatui::style::Modifier::DIM)
    );
    assert_ne!(cell(&h, 2), ghost.bg, "not selected: the '%'");
}

/// MAX-256 step 5: `Y` on a screen selection copies the bytes received for it, as the dump
/// shows them: the chars and the colors between them.
/// How: "ab" ESC[31m "cd": select "bc", `Y`
#[test]
fn screen_yank_raw_copies_the_bytes_received() {
    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    let mut h = terminal_raw_on(160, b"ab\x1b[31mcd");
    h.draw();
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::StartOfLine);
    copy(&mut h, CopyModeAction::MoveRight);
    copy(&mut h, CopyModeAction::Select);
    copy(&mut h, CopyModeAction::MoveRight);
    match copy(&mut h, CopyModeAction::YankRaw) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "62 1B 5B 33 31 6D 63"),
        _ => panic!("expected a yank"),
    }
    assert!(crate::app::tests::toasts(&h.app).is_empty());
}

/// MAX-256 step 5: `Y` works with the raw panel closed, in hex (the panel's default view): the
/// bytes received from the trace, and with the trace off the rebuilt bytes and the warning.
/// How: the panel off; "ab" ESC[31m "cd", select "bc", `Y`; then the trace off, "xyz", `Y`
#[test]
fn screen_yank_raw_without_the_raw_panel() {
    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    let mut h = terminal_raw_on(160, b"ab\x1b[31mcd");
    h.app.settings_mut().raw_side.view = RawSideView::Off;
    h.draw();
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::StartOfLine);
    copy(&mut h, CopyModeAction::MoveRight);
    copy(&mut h, CopyModeAction::Select);
    copy(&mut h, CopyModeAction::MoveRight);
    match copy(&mut h, CopyModeAction::YankRaw) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "62 1B 5B 33 31 6D 63"),
        _ => panic!("expected a yank"),
    }

    let mut h = terminal_raw_on(160, b"");
    h.app.settings_mut().raw_side.view = RawSideView::Off;
    h.app
        .update(Action::App(crate::inputs::AppAction::ToggleSetting(
            crate::overlays::SettingKey::ByteTrace,
        )));
    h.device_rx(b"xyz", false, false, false);
    h.draw();
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::StartOfLine);
    copy(&mut h, CopyModeAction::Select);
    copy(&mut h, CopyModeAction::EndOfLine);
    match copy(&mut h, CopyModeAction::YankRaw) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "78 79 7A"),
        _ => panic!("expected a yank"),
    }
    let warned = crate::app::tests::toasts(&h.app);
    assert!(
        warned
            .iter()
            .any(|toast| toast.ends_with("the byte trace is off")),
        "{warned:?}"
    );
}

/// MAX-256 step 5: without a trace for the selection, `Y` copies the bytes the screen rebuilds
/// from its cells, and warns they aren't the bytes received: the trace off, or bytes never
/// traced (here maxicom's own).
/// How: "abc" with the trace off, `Y` on it; then "xyz" fed as maxicom's own, `Y` on it
#[test]
fn screen_yank_raw_warns_without_the_trace() {
    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    let yank_row = |h: &mut Harness| {
        copy(h, CopyModeAction::Enter);
        copy(h, CopyModeAction::StartOfLine);
        copy(h, CopyModeAction::Select);
        copy(h, CopyModeAction::EndOfLine);
        match copy(h, CopyModeAction::YankRaw) {
            UpdateEffect::CopyToClipboard(text) => text,
            _ => panic!("expected a yank"),
        }
    };
    let mut h = terminal_raw_on(160, b"");
    h.app
        .update(Action::App(crate::inputs::AppAction::ToggleSetting(
            crate::overlays::SettingKey::ByteTrace,
        )));
    h.device_rx(b"abc", false, false, false);
    h.draw();
    assert_eq!(yank_row(&mut h), "61 62 63");
    let warned = crate::app::tests::toasts(&h.app);
    assert!(
        warned.iter().any(|toast| toast
            == "Copied the screen's bytes, not the ones received: the byte trace is off"),
        "{warned:?}"
    );

    let mut h = terminal_raw_on(160, b"");
    h.app.terminal_mode.process_rx(TextEncoding::Utf8, b"xyz");
    h.draw();
    assert_eq!(yank_row(&mut h), "78 79 7A");
    let warned = crate::app::tests::toasts(&h.app);
    assert!(
        warned.iter().any(|toast| toast
            == "Copied the screen's bytes, not the ones received: no byte trace for this selection"),
        "{warned:?}"
    );
}

/// MAX-256: the dump goes back live when the screen does: a key typed (the screen live already),
/// the screen scrolled back down to live; not on a scroll that leaves the screen live, nor while
/// copy mode's cursor is in the dump.
/// How: 160 columns, 60 lines; the dump scrolled up 10 lines; a key; both scrolled up, the screen
/// back down; the dump scrolled up, a scroll down on the live screen; copy mode in the dump on
/// an early byte, the screen sent live
#[test]
fn the_dump_goes_live_with_the_screen() {
    use crossterm::event::{KeyCode, KeyEvent};
    let lines: String = (0..60).map(|i| format!("line {i:02}\r\n")).collect();
    let mut h = terminal_raw_on(160, lines.as_bytes());
    h.draw();
    let live = |h: &Harness| {
        let (max, position) = h.app.terminal_mode.dump().scroll_position(&h.app.rx_bytes);
        position == max
    };
    assert!(live(&h));

    h.app
        .terminal_mode
        .dump_mut()
        .scroll_up(&h.app.rx_bytes, 10);
    assert!(!live(&h));
    let key = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE);
    h.app
        .update(Action::Terminal(crate::inputs::TerminalAction::Key(key)));
    assert!(live(&h), "a key typed");

    h.scroll(HistoryAction::ScrollUp(5));
    h.app
        .terminal_mode
        .dump_mut()
        .scroll_up(&h.app.rx_bytes, 10);
    h.scroll(HistoryAction::ScrollDown(5));
    assert!(live(&h), "the screen scrolled back down to live");

    h.app
        .terminal_mode
        .dump_mut()
        .scroll_up(&h.app.rx_bytes, 10);
    h.scroll(HistoryAction::ScrollDown(3));
    assert!(!live(&h), "the screen was live already");

    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    h.app.update(Action::CopyMode(CopyModeAction::ToggleSide));
    h.app
        .terminal_mode
        .dump_mut()
        .cursor_to(&h.app.rx_bytes, 93);
    h.draw();
    h.app.terminal_mode.scroll_to_bottom();
    h.draw();
    assert!(
        dump_cell(&h, 93).is_some(),
        "the dump keeps its copy cursor shown"
    );
}

/// MAX-256: following the other panel's cursor, a panel keeps the ghost in the middle half of
/// what it shows: it stays still while the ghost is there, else centers it, so the ghost is
/// never left on an edge and the panel moves less often than the cursor.
/// How: 160 columns, 60 lines "line NN" CR LF (9 bytes, after 48); copy mode on line 10 of the
/// text, 12 lines down; then in the dump from line 10's bytes, 12 dump lines down (a step on a
/// CR or LF has no ghost)
#[test]
fn followed_ghosts_stay_in_the_middle() {
    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    let lines: String = (0..60).map(|i| format!("line {i:02}\r\n")).collect();
    let mut h = terminal_raw_on(160, lines.as_bytes());
    h.draw();
    let in_middle = |row: u16, height: u16| (height / 4..height - height / 4).contains(&row);

    copy(&mut h, CopyModeAction::Enter);
    h.app.terminal_mode.copy_state_mut().jump_to(24 + 10, 0);
    h.draw();
    let mut tops = std::collections::HashSet::new();
    for step in 0..12 {
        copy(&mut h, CopyModeAction::MoveDown);
        h.draw();
        let line = 10 + step + 1;
        let (_, y) = dump_cell(&h, 48 + 9 * line).expect("the ghost shown");
        let area = h.app.frame_map().raw_area;
        assert!(
            in_middle(y - area.y, area.height),
            "step {step}: row {}",
            y - area.y
        );
        tops.insert(
            h.app
                .terminal_mode
                .dump()
                .scroll_position(&h.app.rx_bytes)
                .1,
        );
    }
    assert!(
        tops.len() < 6,
        "the dump moved at {} of 12 steps",
        tops.len()
    );

    copy(&mut h, CopyModeAction::Exit);
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::ToggleSide);
    h.app
        .terminal_mode
        .dump_mut()
        .cursor_to(&h.app.rx_bytes, 48 + 9 * 10);
    h.draw();
    let mut offsets = std::collections::HashSet::new();
    for step in 0..12 {
        copy(&mut h, CopyModeAction::MoveDown);
        h.draw();
        let cursor = h.app.terminal_mode.dump_copy().unwrap().cursor;
        // a CR or LF draws no cell: no ghost to follow
        let Some(((line, col), _)) =
            h.app
                .terminal_mode
                .written_at(&h.app.rx_bytes, cursor, TextEncoding::Utf8)
        else {
            continue;
        };
        let (_, y) = screen_cell(&h, line, col).expect("the ghost shown");
        let area = h.app.frame_map().text_area;
        assert!(
            in_middle(y - area.y, area.height),
            "step {step}: row {}",
            y - area.y
        );
        offsets.insert(h.app.terminal_mode.scroller().offset_y);
    }
    assert!(
        offsets.len() < 6,
        "the screen moved at {} of 12 steps",
        offsets.len()
    );
}

/// MAX-252 step 3: the dump follows its copy cursor: a jump to the first byte scrolls it there,
/// one to the last brings it back live.
/// How: 160 columns, 40 lines of 8 bytes on 11 rows; copy mode in the dump, `gg`, then `G`
#[test]
fn terminal_dump_follows_its_copy_cursor() {
    let copy = |h: &mut Harness, action| h.app.update(Action::CopyMode(action));
    let mut h = terminal_raw_on(160, &b"line 00\n".repeat(40));
    h.draw();
    copy(&mut h, CopyModeAction::Enter);
    copy(&mut h, CopyModeAction::ToggleSide);
    copy(&mut h, CopyModeAction::JumpToTop);
    let rows = h.draw();
    assert!(shows(&rows, "00000000  0D 0A"), "{rows:#?}");
    assert_eq!(under_cursor(&mut h, &rows), "0D");

    copy(&mut h, CopyModeAction::JumpToBottom);
    let rows = h.draw();
    assert!(!shows(&rows, "00000000"), "{rows:#?}");
    assert_eq!(under_cursor(&mut h, &rows), "0A");
}

/// MAX-252 step 3: a drag in the dump selects bytes and its release yanks them, from the digits
/// to a char of the text column; a plain click only focuses, as on the screen.
/// How: 160 columns, "a" F1 80 "b" ESC[0m from 0x30: a click on 61; a drag from 61 to the "b"
/// of the text column
#[test]
fn terminal_mouse_drag_in_the_dump() {
    let mut h = terminal_raw_on(160, b"a\xF1\x80b\x1b[0m");
    let rows = h.draw();
    let digits = cell_of(&rows, "61 F1");
    click(&mut h, digits);
    assert_eq!(h.app.copy_side(), None);

    let (x, y) = cell_of(&rows, "a..b.[0m");
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), digits);
    mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), (x + 3, y));
    assert_eq!(h.app.copy_side(), Some(CopySide::Raw));
    match mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), (x + 3, y)) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "61 F1 80 62"),
        _ => panic!("expected a yank"),
    }
}

/// MAX-252 step 4: in terminal mode a raw search goes over the bytes received, so it finds
/// F1 80 behind the screen's `\u{FFFD}`; its match is drawn in both columns of the dump, not on
/// the screen, and the copy cursor goes to it in the dump. Esc gives the screen's cursor back.
/// How: 160 columns, "a" F1 80 "b" ESC[0m from 0x30: `/`, raw kind, "F1 80"; Esc; again with
/// Enter
#[test]
fn terminal_raw_search_goes_over_the_bytes() {
    let search = |h: &mut Harness, action| h.app.update(Action::Search(action));
    let mut h = terminal_raw_on(160, b"a\xF1\x80b\x1b[0m");
    h.draw();
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    let screen_cursor = h.app.terminal_mode.copy_state().cursor;
    search(&mut h, SearchModeAction::Start(SearchDirection::Forward));
    search(&mut h, SearchModeAction::Kind);
    search(&mut h, SearchModeAction::Paste("F1 80".into()));
    assert_eq!(h.app.terminal_mode.search().matches_count(), 1);
    assert_eq!(h.app.copy_side(), Some(CopySide::Raw));
    // the frame's cursor is in the search bar while it's open
    let dump_cursor = h.app.terminal_mode.dump_copy().map(|copy| copy.cursor);
    assert_eq!(dump_cursor, Some(0x31));
    let rows = h.draw();
    let active = h_theme().search.search_match_active.bg;
    let (x, y) = cell_of(&rows, "61 F1 80 62");
    assert_eq!(bg_at(&h, (x + 6, y)), active, "80");
    assert_ne!(bg_at(&h, (x + 9, y)), active, "62");
    let (x, y) = cell_of(&rows, "a..b.[0m");
    assert_eq!(bg_at(&h, (x + 2, y)), active, "80's '.'");
    let (x, y) = cell_of(&rows, "a\u{FFFD}b");
    assert_ne!(bg_at(&h, (x + 1, y)), active, "the screen's \u{FFFD}");

    search(&mut h, SearchModeAction::Cancel);
    assert_eq!(h.app.copy_side(), Some(CopySide::Text));
    assert_eq!(h.app.terminal_mode.copy_state().cursor, screen_cursor);

    search(&mut h, SearchModeAction::Start(SearchDirection::Forward));
    search(&mut h, SearchModeAction::Paste("F1 80".into()));
    search(&mut h, SearchModeAction::Confirm);
    assert_eq!(h.app.copy_side(), Some(CopySide::Raw));
    let rows = h.draw();
    assert_eq!(under_cursor(&mut h, &rows), "F1");
}

/// MAX-252 step 4: `n` / `N` of a raw search move the dump's cursor, also from the screen,
/// which they leave for the dump; a text search from the dump goes back to the screen.
/// How: 160 columns, "xy xy" from 0x30: a raw search for 78 79 (`/` from the live view: the
/// oldest match), `n`, Tab to the screen, `n` (around the end); then `/xy`
#[test]
fn terminal_raw_search_steps_in_the_dump() {
    let search = |h: &mut Harness, action| h.app.update(Action::Search(action));
    let dump_cursor = |h: &Harness| h.app.terminal_mode.dump_copy().map(|copy| copy.cursor);
    let mut h = terminal_raw_on(160, b"xy xy");
    h.draw();
    search(&mut h, SearchModeAction::Start(SearchDirection::Forward));
    search(&mut h, SearchModeAction::Kind);
    search(&mut h, SearchModeAction::Paste("78 79".into()));
    search(&mut h, SearchModeAction::Confirm);
    assert_eq!(dump_cursor(&h), Some(0x30));

    search(&mut h, SearchModeAction::Repeat(false));
    assert_eq!(dump_cursor(&h), Some(0x33));
    h.app.update(Action::CopyMode(CopyModeAction::ToggleSide));
    assert_eq!(h.app.copy_side(), Some(CopySide::Text));
    search(&mut h, SearchModeAction::Repeat(false));
    assert_eq!(dump_cursor(&h), Some(0x30));
    let rows = h.draw();
    assert_eq!(under_cursor(&mut h, &rows), "78");

    search(&mut h, SearchModeAction::Start(SearchDirection::Forward));
    search(&mut h, SearchModeAction::Kind);
    search(&mut h, SearchModeAction::Paste("xy".into()));
    search(&mut h, SearchModeAction::Confirm);
    assert_eq!(h.app.copy_side(), Some(CopySide::Text));
    assert_eq!(h.app.terminal_mode.copy_state().cursor.char_idx, 0);
}

/// MAX-252 step 4: with the raw panel off there is no dump to show a raw search's matches:
/// it finds none and says why.
/// How: "xy" received, the panel off: `/`, raw kind, "78"
#[test]
fn terminal_raw_search_needs_the_panel() {
    let search = |h: &mut Harness, action| h.app.update(Action::Search(action));
    let mut h = terminal_raw_on(160, b"xy");
    h.app.settings_mut().raw_side.view = RawSideView::Off;
    h.draw();
    search(&mut h, SearchModeAction::Start(SearchDirection::Forward));
    search(&mut h, SearchModeAction::Kind);
    search(&mut h, SearchModeAction::Paste("78".into()));
    assert_eq!(h.app.terminal_mode.search().matches_count(), 0);
    let toasts = h.app.notifications.active_toasts();
    assert!(
        toasts
            .iter()
            .any(|t| t.message.starts_with("A raw search needs"))
    );
}

/// MAX-252 step 5: the dump has its own scrollbar in the panel's right column: `▲` / `▼`
/// scroll it a line and repeat while held, a press on the track puts the thumb there, the
/// thumb dragged moves the dump, off the column and past its ends too. The screen stays.
/// How: 160 columns, 40 lines of 8 bytes on top of the 6 lines of CRLF
#[test]
fn terminal_dump_scrollbar_mouse() {
    use std::time::{Duration, Instant};
    let mut h = terminal_raw_on(160, &b"line 00\n".repeat(40));
    h.draw();
    let bar = h.app.frame_map().dump_scrollbar.expect("a dump scrollbar");
    let raw = h.app.frame_map().raw_area;
    assert_eq!(bar.area.x, raw.right(), "right of the dump's body");
    let (x, top, bottom) = (bar.area.x, bar.area.y, bar.area.bottom() - 1);
    let position = |h: &mut Harness| {
        h.draw();
        h.app.terminal_mode.dump().scroll_position(&h.app.rx_bytes)
    };
    let (max, live) = position(&mut h);
    assert_eq!(live, max, "following the live end");
    let screen_offset = h.app.terminal_mode.scroller().offset_y;
    let press = |h: &mut Harness, at| mouse_do(h, MouseEventKind::Down(MouseButton::Left), at);
    let release = |h: &mut Harness, at| mouse_do(h, MouseEventKind::Up(MouseButton::Left), at);

    click(&mut h, (x, top));
    assert_eq!(position(&mut h), (max, max - 1), "▲");
    click(&mut h, (x, bottom));
    assert_eq!(position(&mut h), (max, max), "▼");

    press(&mut h, (x, top));
    assert_eq!(
        h.app.scrollbar_held(),
        Some(crate::inputs::ScrollbarId::Dump)
    );
    assert!(!h.app.scrollbar_repeat(Instant::now()));
    assert!(
        h.app
            .scrollbar_repeat(Instant::now() + Duration::from_millis(400))
    );
    release(&mut h, (x, top));
    assert!(!h.app.is_scrollbar_held());
    assert_eq!(position(&mut h), (max, max - 2), "repeated");

    click(&mut h, (x, top + 1));
    assert_eq!(position(&mut h), (max, 0), "track top");
    assert!(shows(&h.draw(), "00000000  0D 0A"));
    click(&mut h, (x, bottom - 1));
    assert_eq!(position(&mut h), (max, max), "track bottom");

    let bar = h.app.frame_map().dump_scrollbar.unwrap();
    let (first, _) = bar.thumb();
    press(&mut h, (x, top + 1 + first as u16));
    mouse_do(
        &mut h,
        MouseEventKind::Drag(MouseButton::Left),
        (x, top + 3),
    );
    let (_, middle) = position(&mut h);
    assert!(0 < middle && middle < max, "{middle}/{max}");
    mouse_do(
        &mut h,
        MouseEventKind::Drag(MouseButton::Left),
        (5, top + 3),
    );
    assert_eq!(position(&mut h), (max, middle), "off the column");
    mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), (5, 0));
    assert_eq!(position(&mut h), (max, 0), "above");
    mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), (5, 11));
    assert_eq!(position(&mut h), (max, max), "below");
    release(&mut h, (5, 11));
    assert!(!h.app.is_scrollbar_held());
    assert_eq!(h.app.terminal_mode.scroller().offset_y, screen_offset);
}

/// MAX-252 step 5: with every byte shown there's nothing to scroll: no dump scrollbar, its
/// column kept blank.
/// How: 160 columns, the 6 lines of CRLF and "ab"
#[test]
fn terminal_dump_scrollbar_only_to_scroll() {
    let mut h = terminal_raw_on(160, b"ab");
    let rows = h.draw();
    assert!(h.app.frame_map().dump_scrollbar.is_none());
    assert!(!rows.iter().any(|row| row.ends_with('▲')), "{rows:#?}");
}

/// MAX-252 step 5: the raw panel at the bottom: the dump fits more bytes a line (a multiple of
/// 8), its scrollbar in its right column; a drag in it selects and its release yanks; a drag
/// held past its top edge scrolls it up.
/// How: 160x24, the panel at the bottom; 40 lines of 8 bytes then "a" F1 80 "b"
#[test]
fn terminal_dump_at_the_bottom() {
    use std::time::{Duration, Instant};
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 160, 24, |s| {
        s.mode = Mode::Terminal;
    });
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.app.settings_mut().raw_side.orientation =
        crate::configs::settings::RawSideOrientation::Bottom;
    let mut all = b"line 00\n".repeat(40);
    all.extend_from_slice(b"a\xF1\x80b");
    h.device_rx(&all, false, false, true);
    let rows = h.draw();
    let bounds = h.app.terminal_mode.dump().bounds(&h.app.rx_bytes);
    assert!(
        bounds.width >= 32 && bounds.width.is_multiple_of(8),
        "{bounds:?}"
    );
    let raw = h.app.frame_map().raw_area;
    assert!(raw.width > 100 && raw.y > 8, "{raw:?}");
    let bar = h.app.frame_map().dump_scrollbar.expect("a dump scrollbar");
    assert_eq!((bar.area.x, bar.area.y), (raw.right(), raw.y));

    let digits = cell_of(&rows, "61 F1 80 62");
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), digits);
    let end = (digits.0 + 9, digits.1);
    mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), end);
    match mouse_do(&mut h, MouseEventKind::Up(MouseButton::Left), end) {
        UpdateEffect::CopyToClipboard(text) => assert_eq!(text, "61 F1 80 62"),
        _ => panic!("expected a yank"),
    }

    let (_, live) = h.app.terminal_mode.dump().scroll_position(&h.app.rx_bytes);
    mouse_do(&mut h, MouseEventKind::Down(MouseButton::Left), digits);
    let above = (digits.0, raw.y - 2);
    mouse_do(&mut h, MouseEventKind::Drag(MouseButton::Left), above);
    assert_eq!(h.app.copy_side(), Some(CopySide::Raw));
    h.app
        .drag_scroll(Instant::now() + Duration::from_millis(100));
    let (_, scrolled) = h.app.terminal_mode.dump().scroll_position(&h.app.rx_bytes);
    assert!(scrolled < live, "{scrolled} < {live}");
}

/// MAX-252 step 5: with a plot in the other place, the dump's scrollbar runs along the dump's
/// rows only, never into the plot.
/// How: terminal mode 160x30, 40 lines of 8 bytes; the raw panel on the right and the
/// key-value plot at the bottom, then the other way round
#[test]
fn terminal_dump_scrollbar_beside_a_plot() {
    use crate::configs::settings::{PlotSideConfig, RawSideOrientation};
    for (raw_place, plot_place) in [
        (RawSideOrientation::Right, RawSideOrientation::Bottom),
        (RawSideOrientation::Bottom, RawSideOrientation::Right),
    ] {
        let mut h = plot_harness(160, 30, b"");
        h.app.settings_mut().mode = Mode::Terminal;
        h.app.settings_mut().raw_side.orientation = raw_place;
        h.app.settings_mut().plot_side = PlotSideConfig {
            orientation: plot_place,
            split_percent: 30,
        };
        let all = b"line 00\n".repeat(40);
        h.device_rx(&all, false, false, true);
        let rows = h.draw();
        let bar = h.app.frame_map().dump_scrollbar.expect("a dump scrollbar");
        let raw = h.app.frame_map().raw_area;
        assert_eq!(
            (bar.area.y, bar.area.height),
            (raw.y, raw.height),
            "{raw_place:?}"
        );
        let at = |y: u16| rows[y as usize].chars().nth(bar.area.x as usize);
        assert_eq!(at(bar.area.y), Some('▲'), "{raw_place:?}");
        assert_eq!(at(bar.area.bottom() - 1), Some('▼'), "{raw_place:?}");
        // the plot's title, below the bar or right of it
        let (x, y) = cell_of(&rows, "key-value");
        assert!(
            y >= bar.area.bottom() || x > bar.area.x,
            "{raw_place:?} {rows:#?}"
        );
    }
}

/// MAX-254: in ASCII, line mode keeps the escape sequences, as terminal mode and the other
/// encodings do: the text is colored, its controls hidden, a byte from 80 up is `�`.
/// How: ESC[31m "red" ESC[0m NUL " ok" E9, received as ASCII.
#[test]
fn line_mode_ascii_keeps_colors() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 60, 6);
    h.app.settings_mut().encoding = TextEncoding::Ascii;
    h.feed_as(TextEncoding::Ascii, b"\x1b[31mred\x1b[0m\x00 ok\xE9\r\n");
    let rows = h.draw();
    assert!(shows(&rows, "red ok\u{FFFD}"), "{rows:#?}");
    let (x, y) = cell_of(&rows, "red");
    assert_eq!(
        h.terminal.backend().buffer()[(x, y)].fg,
        ratatui::style::Color::Red
    );
}

/// MAX-271: line mode draws a char of unsure width as the dimmed marker padded to its width, so
/// the rest of the row stays in the columns the layout counted; invisible chars aren't drawn.
/// How: a 1 → 2 char, a wide 2 → 1 char, a zero-width space, on one line
#[test]
fn line_mode_draws_unsure_chars_as_marker() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 40, 6);
    h.feed("a\u{3248}b \u{2630}c x\u{200B}y\r\n".as_bytes());
    let rows = h.draw();
    assert!(shows(&rows, "a\u{25AF}b \u{25AF} c xy"), "{rows:#?}");
    let (x, y) = cell_of(&rows, "a\u{25AF}");
    let buffer = h.terminal.backend().buffer();
    assert!(
        buffer[(x + 1, y)]
            .modifier
            .contains(ratatui::style::Modifier::DIM)
    );
    assert!(
        !buffer[(x, y)]
            .modifier
            .contains(ratatui::style::Modifier::DIM)
    );
}

/// MAX-271: `draw_unsure_width` and `draw_zero_width` draw line mode's text as received.
/// How: the same line with both settings on
#[test]
fn line_mode_draws_unsure_chars_when_asked() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 40, 6);
    h.app.settings_mut().ui.draw_unsure_width = true;
    h.app.settings_mut().ui.draw_zero_width = true;
    h.feed("a\u{3248}b x\u{200B}y\r\n".as_bytes());
    let rows = h.draw();
    assert!(shows(&rows, "a\u{3248}b"), "{rows:#?}");
    let (x, y) = cell_of(&rows, "a\u{3248}");
    let buffer = h.terminal.backend().buffer();
    assert!(
        !buffer[(x + 1, y)]
            .modifier
            .contains(ratatui::style::Modifier::DIM)
    );
}

/// MAX-270 step 0: a combining mark draws in its base char's cell and a wide char takes two
/// cells; the zero-width fix (step 1) must keep both.
/// How: "e" + combining acute, a wide char, "x"
#[test]
fn terminal_draws_combining_and_wide_chars() {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 20, 5, |s| {
        s.mode = Mode::Terminal;
    });
    h.app
        .terminal_mode
        .process_rx(TextEncoding::Utf8, "e\u{301}中x".as_bytes());
    let rows = h.draw();
    let buffer = h.terminal.backend().buffer();
    let symbols: Vec<&str> = (0..4).map(|x| buffer[(x, 0)].symbol()).collect();
    assert_eq!(symbols, ["e\u{301}", "中", " ", "x"], "{rows:?}");
}

/// MAX-276: the `notifications` command opens the history, no key bound to it by default:
/// newest last and selected, a time on each row; a text too long for its row is cut, and whole
/// under the list when selected. The room under the list stays when another row is selected.
/// The popup is 76 columns at most.
/// How: three notices (the last a long path), the toasts dismissed, the popup drawn on 100
/// columns, then Up.
#[test]
fn notifications_popup() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 30);
    let action = KeyBindingAction::Notifications;
    assert!(h.app.key_resolver.action_keys(action).is_empty());
    let long = format!("Received fw.bin into /home/user/{}/end", "deep/".repeat(30));
    h.app.show_note(Note::warn("busy"));
    h.app.show_note(Note::info("done"));
    h.app.show_note(Note::new(ToastLevel::Error, long.clone()));
    h.app.notifications.dismiss_all();
    h.app.update(action.to_action(&h.app));
    let rows = h.draw();
    let row = |text: &str| rows.iter().find(|row| row.contains(text)).unwrap();
    // the level's icon then the time
    let busy = row("busy");
    assert!(busy.contains("◆ ") && busy.contains(':'), "{rows:#?}");
    assert!(row("done").contains("i "), "{rows:#?}");
    assert!(has(&rows, "…"), "{rows:#?}");
    let deep = |rows: &[String]| rows.iter().filter(|row| row.contains("deep/")).count();
    // its row, then the text in full on lines of their own
    assert!(deep(&rows) > 2, "{rows:#?}");
    assert!(has(&rows, "/end "), "{rows:#?}");
    // 76 columns at most, on a wider screen
    let top_row = rows
        .iter()
        .find(|row| row.contains("Notifications"))
        .unwrap();
    assert_eq!(top_row.trim().chars().count(), 76, "{rows:#?}");
    let top = rows.iter().position(|row| row.contains("Notifications"));

    h.app.update(Action::Overlay(DialogAction::Up));
    let rows = h.draw();
    assert_eq!(deep(&rows), 1, "{rows:#?}");
    assert_eq!(
        rows.iter().position(|row| row.contains("Notifications")),
        top
    );
}

/// MAX-272: line mode counts a long history's heights a slice a frame: meanwhile the busy
/// indicator shows top left, the scrollbar counts what's left as one row each, and the app
/// asks for the next frames; once all are counted, the indicator goes and the scroll status
/// is the one counted in one go.
/// How: 1000 lines that wrap on two rows, with an accent so each is laid out; a slice of 0
/// (256 lines a frame), frames drawn until the count ends; then the same history counted in
/// one frame.
#[test]
fn line_heights_counted_over_frames() {
    let lines: String = (0..1000)
        .map(|i| format!("ligne é {i:04} {}\r\n", "x".repeat(40)))
        .collect();
    let harness = |slice: std::time::Duration| {
        let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 40, 10, |settings| {
            settings.line_mode.history_size = 2000;
        });
        h.app.line_mode.set_heights_slice(slice);
        h.feed(lines.as_bytes());
        h
    };

    let mut h = harness(std::time::Duration::ZERO);
    let rows = h.draw();
    assert!(has(&rows, "⠋ Counting lines"), "{rows:#?}");
    assert!(h.app.busy().is_some());
    assert!(h.app.tick(), "the next frames are asked for");
    let estimated = h.app.line_mode.scroll_status().max_scroll;
    let mut frames = 1;
    while h.app.busy().is_some() {
        h.draw();
        frames += 1;
        assert!(frames < 10, "the count never ends");
    }
    assert!(frames >= 4, "{frames} frames");
    let rows = h.draw();
    assert!(!has(&rows, "Counting lines"), "{rows:#?}");

    let mut at_once = harness(std::time::Duration::from_secs(60));
    at_once.draw();
    assert!(at_once.app.busy().is_none());
    let counted = at_once.app.line_mode.scroll_status();
    assert_eq!(h.app.line_mode.scroll_status(), counted);
    assert!(estimated < counted.max_scroll, "{estimated} {counted:?}");
}

/// MAX-165 (A1 step 5): `status` draws its answer: the query's name as the title, a
/// `name: value` row per line, the first one selected, the buttons in the border.
/// How: `status` run on a line mode harness, then drawn.
#[test]
fn status_popup() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 100, 30);
    let chain = crate::commands::parse("status").unwrap();
    h.app.update(Action::App(AppAction::QueueCommands(chain)));
    while let Some((_, action)) = h.app.next_command_action(std::time::Instant::now()) {
        h.app.dispatch(action);
    }
    let rows = h.draw();
    assert!(has(&rows, " status "), "{rows:#?}");
    assert!(has(&rows, "mode: line"), "{rows:#?}");
    assert!(has(&rows, "Copy all"), "{rows:#?}");
}

/// MAX-299: `select` says what it selected: its ends as clamped, by the numbers it takes,
/// its chars, a column past its line's end; a client also gets it as a value (mode, whole
/// lines, ends, text), the user only the note. Terminal mode numbers its rows.
/// How: the marked lines of each mode, `select` actions from the user and from a trigger.
#[test]
fn select_says_what_it_selected() {
    use crate::commands::{Origin, value::Value};
    let user = Origin::CommandLine;
    let trigger = Origin::Trigger("t".to_string());
    let select = |h: &mut Harness, origin: &Origin, from, to| {
        let action = Action::App(AppAction::Select(from, to));
        let (_, report) = h.app.update_from(origin, action);
        let notes: Vec<String> = report.notes.into_iter().map(|note| note.text).collect();
        (
            notes,
            report.answer.map(|answer| (answer.command, answer.value)),
        )
    };
    let text = |text: &str| Value::text(text);
    let (mut h, _) = marked_lines();
    let (notes, answer) = select(&mut h, &user, (19, Some(3)), (19, Some(99)));
    assert_eq!(
        notes,
        ["Selected 19:3 to 19:6, 4 chars (col 99 past the line end, cut to 6)"]
    );
    assert_eq!(answer, None);
    let (notes, answer) = select(&mut h, &trigger, (21, None), (19, None));
    assert_eq!(notes, ["Selected 19 to 21, 23 chars"]);
    let value = Value::Map(vec![
        ("mode".to_string(), text("line")),
        ("line_wise".to_string(), Value::Bool(true)),
        ("from".to_string(), text("19")),
        ("to".to_string(), text("21")),
        ("cut".to_string(), Value::Bool(false)),
        ("text".to_string(), text("line 19\nline 20\nline 21")),
    ]);
    assert_eq!(answer, Some(("select 19 21".to_string(), value)));

    let (mut h, _) = terminal_marked_lines();
    let first = h.app.terminal_mode.rows_kept().start;
    let (notes, _) = select(&mut h, &user, (19, Some(0)), (19, Some(3)));
    let row = first + 19;
    assert_eq!(notes, [format!("Selected {row}:0 to {row}:3, 4 chars")]);
}

/// MAX-299: the `selection` getter gives the value `select` answers, read any time; none (an
/// empty map) out of copy mode, in it without a selection, and on the raw side panel.
/// How: line mode's marked lines, `select` from a trigger, the getter, then copy mode left,
/// entered bare, and a selection moved to the raw side.
#[test]
fn selection_getter_reads_the_selection() {
    use crate::commands::{Origin, query, value::Value};
    let trigger = Origin::Trigger("t".to_string());
    let none = Value::Map(Vec::new());
    let (mut h, _) = marked_lines();
    let selection = |h: &mut Harness| query::selection(&mut h.app, &[]).unwrap();
    assert_eq!(selection(&mut h), none);
    let action = Action::App(AppAction::Select((19, Some(2)), (20, Some(3))));
    let (_, report) = h.app.update_from(&trigger, action);
    assert_eq!(selection(&mut h), report.answer.unwrap().value);
    h.app.update(Action::App(AppAction::SelectClear));
    assert_eq!(selection(&mut h), none);
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    assert!(h.app.is_copy_mode_active());
    assert_eq!(selection(&mut h), none);
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.app
        .update(Action::App(AppAction::Select((19, None), (20, None))));
    h.app.update(Action::CopyMode(CopyModeAction::ToggleSide));
    assert_eq!(h.app.line_mode.copy_state().side, CopySide::Raw);
    assert_eq!(selection(&mut h), none);
}

/// MAX-299: `select` places its selection in the view, even one shown already: its middle on
/// the middle row (a lone line where a jump centers it), its first line on the top row when
/// it is taller than the view; in both modes.
/// How: the marked lines of each mode, one line, five lines and thirty lines selected far up,
/// then a line already on the live view.
#[test]
fn select_places_the_selection() {
    let run = |h: &mut Harness, line: &str| {
        h.app
            .update(KeyBindingAction::CommandLine.to_action(&h.app));
        (h.app).update(Action::Overlay(DialogAction::Paste(line.to_string())));
        h.app.update(Action::Overlay(DialogAction::Confirm));
        let now = std::time::Instant::now();
        while let Some((caller, action)) = h.app.next_command_action(now) {
            h.app.update_for(&caller, action);
        }
    };
    // without `select`'s note over the rows
    let row_after = |h: &mut Harness, line: &str, height: usize, row: usize| {
        run(h, line);
        h.app.update(Action::App(AppAction::DismissToasts));
        text_rows(h, height)[row].clone()
    };
    let (mut h, height) = marked_lines();
    let middle = height / 2;
    let row = row_after(&mut h, "select 19 19", height, middle);
    assert!(row.ends_with("line 19"), "{row}");
    // five lines: two rows above the middle one
    let row = row_after(&mut h, "select 19 23", height, middle - 2);
    assert!(row.ends_with("line 19"), "{row}");
    let row = row_after(&mut h, "select 10 40", height, 0);
    assert!(row.ends_with("line 10"), "{row}");
    run(&mut h, "select-clear");
    h.app.line_mode.scroll_to_bottom();
    let row = row_after(&mut h, "select 54 54", height, middle);
    assert!(row.ends_with("line 54"), "{row}");

    let (mut h, height) = terminal_marked_lines();
    let first = h.app.terminal_mode.rows_kept().start;
    let middle = (height - 1) / 2;
    let select = |from: &str, to: &str| {
        let at = |end: &str| match end.split_once(':') {
            Some((l, c)) => format!("{}:{c}", first + l.parse::<u64>().unwrap()),
            None => (first + end.parse::<u64>().unwrap()).to_string(),
        };
        format!("select {} {}", at(from), at(to))
    };
    assert_eq!(
        row_after(&mut h, &select("19", "19"), height, middle),
        "line 19"
    );
    assert_eq!(
        row_after(&mut h, &select("19:0", "23:3"), height, middle - 2),
        "line 19"
    );
    assert_eq!(row_after(&mut h, &select("10", "40"), height, 0), "line 10");
    run(&mut h, "select-clear");
    h.app.terminal_mode.scroll_to_bottom();
    assert_eq!(
        row_after(&mut h, &select("54", "54"), height, middle),
        "line 54"
    );
}

/// A comment from `origin` on the byte at RX offset `anchor`, as `comment` adds it (MAX-297)
fn add_comment(h: &mut Harness, origin: &Origin, anchor: u64, text: &str) {
    let action = Action::App(AppAction::AddComment {
        anchor,
        text: text.to_string(),
    });
    let _ = h.app.update_from(origin, action);
}

fn claude() -> Origin {
    Origin::Client {
        conn: 1,
        name: Some("claude".to_string()),
    }
}

/// "boot", "mem ok" and the prompt received, a comment of the user's on "boot", a two-line
/// one of claude's on "mem ok", one of claude's on the prompt still partial (MAX-297)
fn commented_lines(w: u16, h: u16) -> Harness {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, w, h);
    h.app.feed_rx(b"boot\r\nmem ok\r\nprompt> ");
    add_comment(&mut h, &Origin::CommandLine, 0, "the board came up");
    let text = "memory tests: PASS (4 words, crc32 f7295159)\nsecond line";
    add_comment(&mut h, &claude(), 6, text);
    add_comment(&mut h, &claude(), 15, "on the prompt");
    h
}

/// MAX-297: comments are rows under their line, the partial line's too: the bar on each row,
/// a client's name on its first row, the rows after it indented past the name, a padding row
/// above and below; the bar in the source's color, the comment's background across the row,
/// not on the device's lines.
/// How: `commented_lines` on 40x16.
#[test]
fn comments_under_their_lines() {
    let mut h = commented_lines(40, 16);
    let rows = h.draw();
    assert_eq!(
        rows[..14],
        [
            "│ boot                                  ",
            "┃                                       ",
            "┃ the board came up                     ",
            "┃                                       ",
            "│ mem ok                                ",
            "┃                                       ",
            "┃ [claude] memory tests: PASS (4 words, ",
            "┃          crc32 f7295159)              ",
            "┃          second line                  ",
            "┃                                       ",
            "│…prompt>                               ",
            "┃                                       ",
            "┃ [claude] on the prompt                ",
            "┃                                       ",
        ]
    );
    let buffer = h.terminal.backend().buffer();
    let (theme, background) = (&h.theme, h.theme.ui.comment.bg);
    assert_eq!(buffer[(0, 1)].fg, theme.palette.main, "the user's bar");
    assert_eq!(buffer[(0, 7)].fg, theme.palette.api, "claude's bar");
    // the last text column, the scrollbar's after it
    for y in [1, 2, 3, 5, 6, 7, 8, 9, 11, 12, 13] {
        assert_eq!(Some(buffer[(38, y)].bg), background, "row {y}");
    }
    assert_ne!(Some(buffer[(38, 0)].bg), background);
}

/// MAX-297: with the history's borders, the bar goes beside the left border, or in its cell
/// with `comments.bar = "border"`, the text then on the view's first column and the comment's
/// background over the border cell.
/// How: borders shown, `commented_lines` without padding, the "boot" comment's row, the bar
/// inset then in the border.
#[test]
fn comment_bar_beside_or_in_the_border() {
    let mut h = commented_lines(40, 14);
    h.app.settings_mut().ui.show_borders = true;
    h.app.settings_mut().comments.padding = false;
    let row = |h: &mut Harness| {
        let rows = h.draw();
        let y = rows
            .iter()
            .position(|row| row.contains("the board"))
            .unwrap();
        (rows[y].clone(), y as u16)
    };
    let (inset, _) = row(&mut h);
    assert!(inset.starts_with("│┃ the board came up"), "{inset}");

    h.app.settings_mut().comments.bar = crate::configs::settings::CommentBar::Border;
    let (merged, y) = row(&mut h);
    assert!(merged.starts_with("┃the board came up"), "{merged}");
    let buffer = h.terminal.backend().buffer();
    assert_eq!(buffer[(0, y)].fg, h.theme.palette.main);
    assert_eq!(Some(buffer[(0, y)].bg), h.theme.ui.comment.bg);
}

/// MAX-297: a narrower view wraps the comments again, nothing cut: their rows follow the
/// width as the lines' do.
/// How: `commented_lines` drawn on 40 columns, then 26; the claude comment's rows read back.
#[test]
fn comments_wrap_again_on_resize() {
    let mut h = commented_lines(40, 16);
    h.app.settings_mut().comments.padding = false;
    h.draw();
    h.terminal.backend_mut().resize(26, 16);
    let rows = h.draw();
    let width = |row: &String| row.chars().count();
    assert!(rows.iter().all(|row| width(row) == 26), "{rows:#?}");
    let first = rows
        .iter()
        .position(|row| row.contains("[claude] memory"))
        .unwrap();
    assert_eq!(rows[first - 1].trim_end(), "│ mem ok");
    let comment: Vec<&str> = rows[first..]
        .iter()
        .take_while(|row| row.starts_with('┃'))
        .map(|row| row[row.char_indices().nth(11).unwrap().0..].trim_end())
        .collect();
    assert_eq!(
        comment,
        [
            "memory tests:",
            "PASS (4 words,",
            "crc32",
            "f7295159)",
            "second line"
        ]
    );
    assert!(
        rows.iter().any(|row| row.starts_with("│…prompt>")),
        "{rows:#?}"
    );
}

/// MAX-297: a comment's rows count in its line's height: the history scrolls through them a
/// row at a time, the top shows the first line and its comment; adding a comment to a line
/// counted already makes the history taller by its rows, its padding by 2.
/// How: 20 numbered lines on a view of 8 rows, max scroll read; a 3-line comment on line 00;
/// scrolled up a row at a time to the top; the padding turned on.
#[test]
fn comment_rows_count_in_the_scroll() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 40, 10);
    h.app.settings_mut().comments.padding = false;
    for i in 0..20 {
        h.app.feed_rx(format!("line {i:02}\r\n").as_bytes());
    }
    h.draw();
    let before = h.app.line_mode.scroll_status().max_scroll;
    add_comment(&mut h, &Origin::CommandLine, 0, "one\ntwo\nthree");
    h.draw();
    assert_eq!(h.app.line_mode.scroll_status().max_scroll, before + 3);

    let content = |rows: Vec<String>| -> Vec<String> {
        rows[..8]
            .iter()
            .map(|row| row.chars().take(39).collect())
            .collect()
    };
    let mut views = vec![content(h.draw())];
    loop {
        h.scroll(HistoryAction::ScrollUp(1));
        let view = content(h.draw());
        if &view == views.last().unwrap() {
            break;
        }
        views.push(view);
        assert!(views.len() < 100, "scrolling never reached the top");
    }
    for pair in views.windows(2) {
        assert_eq!(pair[1][1..], pair[0][..7]);
    }
    let top = views.last().unwrap();
    assert_eq!(top[0].trim_end(), "│ line 00");
    assert_eq!(top[1].trim_end(), "┃ one");
    assert_eq!(top[3].trim_end(), "┃ three");
    assert_eq!(top[4].trim_end(), "│ line 01");
    assert_eq!(views.len(), before + 3 + 1);

    h.app.settings_mut().comments.padding = true;
    h.draw();
    assert_eq!(h.app.line_mode.scroll_status().max_scroll, before + 5);
}

/// MAX-297: in truncate mode a pan moves the lines, not the comments: their bar stays on the
/// left.
/// How: a long line with a comment, panned right 4 columns.
#[test]
fn comments_are_not_panned() {
    let mut h = Harness::line_mode(LineDisplayMode::Pretty, 40, 8);
    h.app.settings_mut().line_mode.wrap_mode = crate::configs::WrapMode::Truncate;
    h.app.settings_mut().comments.padding = false;
    h.app
        .feed_rx(format!("start {}\r\n", "x".repeat(80)).as_bytes());
    add_comment(&mut h, &Origin::CommandLine, 0, "a note");
    h.draw();
    h.scroll(HistoryAction::PanRight(4));
    let rows = h.draw();
    assert!(rows[0].starts_with("art xxx"), "{rows:#?}");
    assert_eq!(rows[1].trim_end(), "┃ a note");
}

/// MAX-297: the raw panel keeps its rows beside their lines: blank beside a comment's.
/// How: `commented_lines` with the raw panel in Hex; the row of "mem ok" shows its bytes.
#[test]
fn raw_panel_beside_comments() {
    let mut h = commented_lines(100, 12);
    h.app.settings_mut().raw_side.view = RawSideView::Hex;
    h.app.settings_mut().comments.padding = false;
    let rows = h.draw();
    let mem = rows
        .iter()
        .position(|row| row.contains("│ mem ok"))
        .unwrap();
    assert!(rows[mem].contains("6D 65 6D 20 6F 6B"), "{rows:#?}");
    let comment = &rows[mem + 1];
    assert!(comment.contains("[claude] memory"), "{rows:#?}");
    assert!(
        !comment.contains(" 6D ") && !comment.contains(" 0D "),
        "{rows:#?}"
    );
    let prompt = rows.iter().position(|row| row.contains("prompt>")).unwrap();
    assert!(rows[prompt].contains("70 72 6F 6D 70 74"), "{rows:#?}");
}

/// MAX-297: copy mode steps from a line to the next over its comment, and a selection over
/// them copies the lines only.
/// How: `commented_lines`, copy mode on "boot", a line selected, down twice, yank.
#[test]
fn copy_mode_skips_comments() {
    let mut h = commented_lines(40, 12);
    h.draw();
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    h.app.update(Action::CopyMode(CopyModeAction::JumpToTop));
    h.draw();
    assert_eq!(h.app.line_mode.copy_state().cursor.line_idx, 0);
    h.app.update(Action::CopyMode(CopyModeAction::SelectLine));
    h.app.update(Action::CopyMode(CopyModeAction::MoveDown));
    h.draw();
    assert_eq!(h.app.line_mode.copy_state().cursor.line_idx, 1);
    let text = h.app.line_mode.selected_text(h.app.settings()).unwrap();
    assert_eq!(text, "boot\nmem ok");
}

/// MAX-297: a click on a comment collapses it to one row (its start, `…`, the rows hidden),
/// the padding going with it; a click on that row expands it again; the lines are untouched.
/// How: `commented_lines` on 40x16, claude's two-line comment clicked twice.
#[test]
fn click_folds_a_comment() {
    let mut h = commented_lines(40, 16);
    let rows = h.draw();
    let at = cell_of(&rows, "[claude] memory");
    click(&mut h, at);
    let rows = h.draw();
    let collapsed = rows.iter().position(|row| row.contains("(+2)")).unwrap();
    assert_eq!(
        rows[collapsed - 1..=collapsed + 1],
        [
            "│ mem ok                                ",
            "┃ [claude] memory tests: PASS (4… (+2)  ",
            "│…prompt>                               ",
        ]
    );
    assert_eq!(h.app.copy_side(), None, "no copy mode from it");

    click(&mut h, cell_of(&rows, "(+2)"));
    let rows = h.draw();
    assert!(has(&rows, "┃          second line"), "{rows:#?}");
    assert!(!has(&rows, "(+2)"), "{rows:#?}");
}

/// MAX-297: in copy mode `z` folds the comments of the cursor's line, `Z` all of them: both
/// collapse when one is expanded, else expand; `z` on a line without one says so.
/// How: `commented_lines` without padding, copy mode on "mem ok": z, z, Z, Z; then the
/// cursor on a new line with no comment: z.
#[test]
fn copy_mode_keys_fold_comments() {
    use crossterm::event::KeyCode;
    let mut h = commented_lines(40, 16);
    h.app.settings_mut().comments.padding = false;
    h.draw();
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    h.app.update(Action::CopyMode(CopyModeAction::JumpToTop));
    h.app.update(Action::CopyMode(CopyModeAction::MoveDown));
    h.draw();
    let collapsed =
        |h: &Harness| -> Vec<bool> { h.app.comments.iter().map(|c| c.collapsed).collect() };

    key_do(&mut h, KeyCode::Char('z'), KeyModifiers::NONE);
    assert_eq!(collapsed(&h), [false, true, false]);
    let rows = h.draw();
    assert!(
        has(&rows, "┃ [claude] memory tests: PASS (4… (+2)"),
        "{rows:#?}"
    );
    key_do(&mut h, KeyCode::Char('z'), KeyModifiers::NONE);
    assert_eq!(collapsed(&h), [false, false, false]);

    key_do(&mut h, KeyCode::Char('Z'), KeyModifiers::SHIFT);
    assert_eq!(collapsed(&h), [true, true, true]);
    key_do(&mut h, KeyCode::Char('Z'), KeyModifiers::SHIFT);
    assert_eq!(collapsed(&h), [false, false, false]);

    h.app.feed_rx(b"\r\nlast\r\n");
    h.app.update(Action::CopyMode(CopyModeAction::JumpToBottom));
    h.draw();
    key_do(&mut h, KeyCode::Char('z'), KeyModifiers::NONE);
    let toasts = h.app.notifications.active_toasts();
    assert_eq!(toasts.last().unwrap().message, "No comment on this line");
}

/// MAX-297: hidden comments take no row, the history as tall as its lines; shown again they
/// are back where they were.
/// How: `commented_lines` on 40x16, `show-comments` toggled off then on.
#[test]
fn hidden_comments_take_no_row() {
    let mut h = commented_lines(40, 16);
    let shown = h.draw();
    h.app.update(Action::App(AppAction::ToggleSetting(
        SettingKey::ShowComments,
    )));
    // the toast saying so off the rows
    h.app.notifications.dismiss_all();
    let rows = h.draw();
    assert!(!rows.iter().any(|row| row.starts_with('┃')), "{rows:#?}");
    assert_eq!(
        rows[..3],
        [
            "│ boot                                  ",
            "│ mem ok                                ",
            "│…prompt>                               ",
        ]
    );
    h.app.update(Action::App(AppAction::ToggleSetting(
        SettingKey::ShowComments,
    )));
    h.app.notifications.dismiss_all();
    assert_eq!(h.draw()[..14], shown[..14]);
}

// ---- MAX-297 split E: comments in terminal mode ----

/// Terminal mode on 40x12 (11 rows of view, no borders), `count` lines "line NN" received
/// through the app (the byte trace on), a comment of the user's under line 25: its LF, byte 233
fn terminal_commented(count: usize) -> Harness {
    let mut h = Harness::line_mode_with(LineDisplayMode::Pretty, 40, 12, |s| {
        s.mode = Mode::Terminal;
    });
    h.draw();
    let lines: String = (0..count).map(|i| format!("line {i:02}\r\n")).collect();
    h.app.feed_rx(lines.as_bytes());
    add_comment(&mut h, &Origin::CommandLine, 25 * 9 + 8, "about line 25");
    h
}

/// The view's rows without the scrollbar's column, their blank end cut
fn view_rows(h: &mut Harness) -> Vec<String> {
    let height = h.app.frame_areas().content.height as usize;
    text_rows(h, height)
}

/// MAX-297: the live view stays as the device drew it; scrolled up, the comment's rows (its
/// padding included) sit under its line, the lines above pushed out at the top, the bottom
/// line kept; its bar in the user's color, its background across the row.
/// How: `terminal_commented` with 60 lines, live, then scrolled up 34 (line 27 at the bottom,
/// in the history: the first step keeps line 60, the cursor's, at the bottom)
#[test]
fn terminal_comment_rows_when_scrolled() {
    let mut h = terminal_commented(60);
    let live: Vec<String> = (50..60).map(|i| format!("line {i:02}")).collect();
    assert_eq!(view_rows(&mut h)[..10], live[..]);

    h.app.terminal_mode.scroll_up(34);
    let scrolled = h.app.terminal_mode.vt100_screen().scrollback();
    assert!(scrolled > 0);
    assert_eq!(
        view_rows(&mut h),
        [
            "line 20",
            "line 21",
            "line 22",
            "line 23",
            "line 24",
            "line 25",
            "┃",
            "┃ about line 25",
            "┃",
            "line 26",
            "line 27",
        ]
    );
    let buffer = h.terminal.backend().buffer();
    assert_eq!(buffer[(0, 7)].fg, h.theme.palette.main);
    assert_eq!(Some(buffer[(30, 7)].bg), h.theme.ui.comment.bg);
    assert_ne!(Some(buffer[(30, 5)].bg), h.theme.ui.comment.bg);
    // vt100 back where the scroll put it, and the device's text never holds a comment
    assert_eq!(h.app.terminal_mode.vt100_screen().scrollback(), scrolled);
    let text = h.app.terminal_mode.all_text_lines().join("\n");
    assert!(!text.contains("about"));
}

/// MAX-297: copy mode shows the rows at the live end too; a click on one folds its comment,
/// a click on a line doesn't. Hidden, no rows.
/// How: `terminal_commented`, copy mode, a click on the comment's text row, then on line 24;
/// `show-comments` off
#[test]
fn terminal_comment_rows_in_copy_mode_and_folded() {
    let mut h = terminal_commented(30);
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    let rows = view_rows(&mut h);
    let at = rows
        .iter()
        .position(|row| row == "┃ about line 25")
        .unwrap();
    assert_eq!(rows[at - 2], "line 25");
    assert_eq!(
        rows.last().map(String::as_str),
        Some(""),
        "the cursor's line"
    );

    click(&mut h, (5, at as u16));
    assert!(h.app.comments.iter().all(|comment| comment.collapsed));
    let rows = view_rows(&mut h);
    let at = rows.iter().position(|row| row == "line 25").unwrap();
    assert!(rows[at + 1].starts_with("┃ about line 25"), "{rows:#?}");
    assert_eq!(rows[at + 2], "line 26", "one row, no padding");
    click(&mut h, (5, at as u16 - 1));
    assert!(h.app.comments.iter().all(|comment| comment.collapsed));

    h.app.settings_mut().comments.show = false;
    assert!(!view_rows(&mut h).iter().any(|row| row.contains('┃')));
}

/// MAX-297: on the live view, a row holding comments gets the bar in the left border's cell,
/// in the color of who wrote it. Scrolled up, the rows show from the
/// border's cell with `comments.bar = "border"`.
/// How: `terminal_commented` with borders, live; then scrolled up 3, the bar in the border
#[test]
fn terminal_live_bars_and_bar_in_the_border() {
    let mut h = terminal_commented(30);
    h.app.settings_mut().ui.show_borders = true;
    let rows = h.draw();
    let y = rows.iter().position(|row| row.contains("line 25")).unwrap();
    assert!(rows[y].starts_with("┃line 25"), "{}", rows[y]);
    assert_eq!(
        h.terminal.backend().buffer()[(0, y as u16)].fg,
        h.theme.palette.main
    );
    assert!(rows[y - 1].starts_with("│line 24"), "{}", rows[y - 1]);

    h.app.settings_mut().comments.bar = crate::configs::settings::CommentBar::Border;
    h.app.terminal_mode.scroll_up(3);
    let rows = h.draw();
    assert!(
        rows.iter().any(|row| row.starts_with("┃about line 25")),
        "{rows:#?}"
    );
}

/// The live view without borders: a row holding comments gets its bar on the `│` after the
/// time; without timestamps either, its first cell in the color of who wrote it, the device's
/// char kept. None on the alternate screen.
/// How: `terminal_commented`, with timestamps, without, then on the alternate screen
#[test]
fn terminal_live_bars_without_borders() {
    use ratatui::style::Color;
    let mut h = terminal_commented(30);
    let rows = h.draw();
    let y = row_with(&rows, "line 25");
    assert!(rows[y as usize].starts_with("line 25"), "{rows:#?}");
    let cell = h.terminal.backend().buffer()[(0, y)].clone();
    assert_eq!((cell.bg, cell.fg), (h.theme.palette.main, Color::Black));
    assert_ne!(bg_at(&h, (1, y)), Some(h.theme.palette.main));
    assert_ne!(bg_at(&h, (0, y - 1)), Some(h.theme.palette.main));

    h.app.settings_mut().show_timestamps = true;
    h.app.settings_mut().timestamp_format = String::from("%M:%S");
    h.app.settings_mut().refresh_timestamp_width();
    let rows = h.draw();
    let y = row_with(&rows, "line 25");
    let after_time = |y: u16| rows[y as usize].chars().skip(5).collect::<String>();
    assert!(after_time(y).starts_with("┃line 25"), "{rows:#?}");
    assert!(after_time(y - 1).starts_with("│line 24"), "{rows:#?}");
    assert_eq!(
        h.terminal.backend().buffer()[(5, y)].fg,
        h.theme.palette.main
    );

    h.app.settings_mut().show_timestamps = false;
    h.app.feed_rx(b"\x1b[?1049h\x1b[Hfull screen");
    h.draw();
    let height = h.app.frame_areas().content.height;
    assert!((0..height).all(|y| bg_at(&h, (0, y)) != Some(h.theme.palette.main)));
}

/// Terminal mode with neither borders nor timestamps: a marked row's first cell takes the
/// mark's color, the device's char kept, over a comment's color; `[ui.marks] letters = false`
/// tints none. The copy cursor and the selection are drawn over it.
/// How: `terminal_commented`, marks on lines 24 and 25 (the commented one); line 25 selected
#[test]
fn terminal_marks_tint_the_first_cell() {
    let mut h = terminal_commented(30);
    h.draw();
    h.app.terminal_mode.add_mark_at('a', 24);
    h.app.terminal_mode.add_mark_at('b', 25);
    let rows = h.draw();
    let y = row_with(&rows, "line 25");
    let mark = h.theme.ui.mark.fg;
    assert!(mark.is_some());
    assert!(rows[y as usize].starts_with("line 25"), "{rows:#?}");
    assert_eq!(bg_at(&h, (0, y)), mark);
    assert_eq!(bg_at(&h, (0, y - 1)), mark);
    assert_ne!(bg_at(&h, (1, y)), mark);
    assert_ne!(bg_at(&h, (0, y - 2)), mark);

    h.app.settings_mut().ui.marks.letters = false;
    h.draw();
    assert_eq!(bg_at(&h, (0, y)), Some(h.theme.palette.main));
    assert_ne!(bg_at(&h, (0, y - 1)), mark);
    h.app.settings_mut().ui.marks.letters = true;

    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    let rows = h.draw();
    let last = row_with(&rows, "line 24");
    while h.app.terminal_mode.copy_state().cursor.line_idx > 24 {
        h.app.update(Action::CopyMode(CopyModeAction::MoveUp));
    }
    h.app.update(Action::CopyMode(CopyModeAction::SelectLine));
    let rows = h.draw();
    let y = row_with(&rows, "line 24");
    let selected = h.theme.ui.selection_style(false).bg;
    assert_eq!(
        bg_at(&h, (0, y)),
        selected,
        "row {y}, was {last}: {rows:#?}"
    );
}

/// MAX-297: the comment rows wrap again when the view's width changes; a comment on the
/// alternate screen shows nowhere.
/// How: a long comment on line 25, scrolled up, at 40 then 24 columns; then the alternate
/// screen with a line and a comment on it, scrolled up
#[test]
fn terminal_comment_rows_wrap_again_and_not_on_the_alternate_screen() {
    let mut h = terminal_commented(30);
    h.app.update(Action::App(AppAction::ClearComments));
    let text = "a comment long enough to wrap on a narrow view";
    add_comment(&mut h, &Origin::CommandLine, 25 * 9 + 8, text);
    h.app.terminal_mode.scroll_up(3);
    let count = |h: &mut Harness| h.draw().iter().filter(|row| row.starts_with('┃')).count();
    assert_eq!(count(&mut h), 4);
    h.terminal.backend_mut().resize(24, 12);
    assert_eq!(count(&mut h), 5);

    let mut h = terminal_commented(30);
    h.app.update(Action::App(AppAction::ClearComments));
    let start = h.app.rx_bytes.end();
    h.app.feed_rx(b"\x1b[?1049h\x1b[Hon the alt screen\r\n");
    add_comment(&mut h, &Origin::CommandLine, start + 8 + 3 + 17 + 1, "alt");
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    assert!(!h.draw().iter().any(|row| row.contains('┃')));
}

/// The screen row showing `text`
fn row_with(rows: &[String], text: &str) -> u16 {
    let found = rows.iter().position(|row| row.contains(text));
    found.unwrap_or_else(|| panic!("{text} in {rows:#?}")) as u16
}

/// MAX-297: the overlays land on a line's row under a comment's rows: the copy cursor, the
/// selection (not on the comment's rows), a search match, a mark jump's flash, a mark's
/// letter in the border.
/// How: `terminal_commented` with 60 lines scrolled up 34 (line 26 on row 9, under the
/// comment's 3 rows): copy mode up to line 26, `V`; a search for "line 26"; mark `a` on line
/// 26 jumped to, borders shown
#[test]
fn terminal_overlays_under_comment_rows() {
    let mut h = terminal_commented(60);
    h.app.terminal_mode.scroll_up(34);
    h.draw();
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    h.app.update(Action::CopyMode(CopyModeAction::MoveUp));
    let rows = h.draw();
    assert_eq!(row_with(&rows, "line 26"), 9);
    assert_eq!(cursor_cell(&mut h), (0, 9));

    h.app.update(Action::CopyMode(CopyModeAction::SelectLine));
    h.draw();
    let selected = h.theme.ui.selection_style(false).bg;
    let buffer = h.terminal.backend().buffer();
    assert_eq!(buffer[(2, 9)].style().bg, selected);
    assert_ne!(
        buffer[(2, 8)].style().bg,
        selected,
        "the comment's padding row"
    );
    assert_ne!(buffer[(2, 5)].style().bg, selected, "line 25");
    h.app.update(Action::CopyMode(CopyModeAction::Exit));

    search(&mut h, "line 26");
    let rows = h.draw();
    let y = row_with(&rows, "line 26");
    assert!(
        rows[y as usize - 1].starts_with('┃'),
        "under the comment: {rows:#?}"
    );
    let active = h.theme.search.search_match_active.bg;
    assert_eq!(h.terminal.backend().buffer()[(0, y)].style().bg, active);
    h.app.update(Action::Search(SearchModeAction::Cancel));

    h.app.settings_mut().ui.show_borders = true;
    assert!(h.app.terminal_mode.add_mark_at('a', 26).is_some());
    h.app.update(Action::App(AppAction::Mark(
        crate::inputs::MarkAction::Jump('a'),
    )));
    let rows = h.draw();
    let y = row_with(&rows, "line 26");
    assert!(
        rows[y as usize - 1].contains("┃"),
        "under the comment: {rows:#?}"
    );
    assert!(rows[y as usize].starts_with('a'), "{}", rows[y as usize]);
    let marks = h.app.terminal_mode.marks();
    let origin = crate::app::types::FlashOrigin::Mark('a');
    let flash = crate::ui::common::flash_style(origin, marks, &h.theme).bg;
    assert_eq!(h.terminal.backend().buffer()[(20, y)].style().bg, flash);
}

/// MAX-297: with timestamps, each line's time stays on its row, the comment's rows drawn over
/// the gutter from its left edge.
/// How: `terminal_commented` with 60 lines and timestamps, scrolled up 34
#[test]
fn terminal_timestamps_beside_comment_rows() {
    let mut h = terminal_commented(60);
    h.app.settings_mut().show_timestamps = true;
    h.app.terminal_mode.scroll_up(34);
    let rows = h.draw();
    let comment = row_with(&rows, "about line 25") as usize;
    assert!(rows[comment].starts_with("┃ about line 25"), "{rows:#?}");
    for line in ["line 25", "line 26"] {
        let row = &rows[row_with(&rows, line) as usize];
        assert!(row.starts_with('['), "a time before {line}: {row}");
    }
}

/// MAX-297: in terminal copy mode `z` folds the comments of the cursor's line, found by the
/// cell each one goes under, `Z` all of them; a line without one says so.
/// How: `terminal_commented` with 30 lines and a second comment under line 27: copy mode on
/// line 25, `z` twice; on line 24, `z`; `Z`
#[test]
fn terminal_copy_mode_keys_fold_comments() {
    use crossterm::event::KeyCode;
    let mut h = terminal_commented(30);
    add_comment(&mut h, &claude(), 27 * 9 + 8, "about line 27");
    h.draw();
    h.app.update(Action::CopyMode(CopyModeAction::Enter));
    let collapsed =
        |h: &Harness| -> Vec<bool> { h.app.comments.iter().map(|c| c.collapsed).collect() };

    h.app.terminal_mode.go_to_row(25);
    key_do(&mut h, KeyCode::Char('z'), KeyModifiers::NONE);
    assert_eq!(collapsed(&h), [true, false]);
    let rows = h.draw();
    assert!(has(&rows, "┃ about line 25"), "{rows:#?}");
    key_do(&mut h, KeyCode::Char('z'), KeyModifiers::NONE);
    assert_eq!(collapsed(&h), [false, false]);

    h.app.terminal_mode.go_to_row(24);
    key_do(&mut h, KeyCode::Char('z'), KeyModifiers::NONE);
    let toasts = h.app.notifications.active_toasts();
    assert_eq!(toasts.last().unwrap().message, "No comment on this line");

    key_do(&mut h, KeyCode::Char('Z'), KeyModifiers::SHIFT);
    assert_eq!(collapsed(&h), [true, true]);
}

// ---- MAX-304: comments on the scrollbar ----

/// The comment ticks on the history's scrollbar, top down: their row in the track and their
/// color (MAX-304)
fn scrollbar_ticks(h: &mut Harness) -> Vec<(usize, Option<ratatui::style::Color>)> {
    h.draw();
    let area = h.app.frame_map().scrollbar.expect("a scrollbar").area;
    let buf = h.terminal.backend().buffer();
    (1..area.height - 1)
        .filter_map(|row| {
            let cell = &buf[(area.x, area.y + row)];
            (cell.symbol() == "┃").then(|| (usize::from(row - 1), cell.style().fg))
        })
        .collect()
}

/// MAX-304: each comment shows on the scrollbar as a bar where its line is in the whole
/// history, in its writer's color, in both modes; a mark's letter wins a cell they share;
/// hidden comments show none, and `[comments] scrollbar = false` none while they show.
/// How: `marked_lines` (a on line 19, b on 39) with a comment of the user's on line 19 and
/// one of claude's on line 55: only claude's shows, below b, on the thumb; then hidden; then
/// shown with the ticks off. Then
/// `terminal_commented`: the user's comment on line 25 of the terminal's lines.
#[test]
fn scrollbar_shows_the_comments() {
    let palette = ThemeConfig::default().palette;
    let (mut h, _) = marked_lines();
    // "line NN\r\n": line n's LF is byte 9 n + 8
    add_comment(&mut h, &Origin::CommandLine, 19 * 9 + 8, "on a");
    add_comment(&mut h, &claude(), 55 * 9 + 8, "on 55");
    let ticks = scrollbar_ticks(&mut h);
    assert_eq!(ticks.len(), 1, "{ticks:?}");
    assert_eq!(ticks[0].1, Some(palette.api));
    let letters = scrollbar_letters(&mut h);
    assert_eq!(letters.iter().map(|&(_, c)| c).collect::<String>(), "ab");
    assert!(letters[1].0 < ticks[0].0, "{letters:?} {ticks:?}");
    // on the thumb (the live view's), in the thumb's color behind it
    let area = h.app.frame_map().scrollbar.unwrap().area;
    let (first, length) = h.app.frame_map().scrollbar.unwrap().thumb();
    assert!(
        (first..first + length).contains(&ticks[0].0),
        "{first} {length}"
    );
    let cell = &h.terminal.backend().buffer()[(area.x, area.y + 1 + ticks[0].0 as u16)];
    assert_eq!(
        cell.style().bg,
        ThemeConfig::default().ui.scrollbar_thumb.fg
    );

    h.app.settings_mut().comments.show = false;
    assert_eq!(scrollbar_ticks(&mut h), []);
    let comments = &mut h.app.settings_mut().comments;
    (comments.show, comments.scrollbar) = (true, false);
    assert_eq!(scrollbar_ticks(&mut h), []);
    assert!(view_rows(&mut h).iter().any(|row| row.contains("on 55")));

    let mut h = terminal_commented(60);
    let ticks = scrollbar_ticks(&mut h);
    let track = h.app.frame_map().scrollbar.unwrap().track();
    let total = h.app.terminal_mode.total_timeline_len();
    assert_eq!(ticks, [(25 * track / total, Some(palette.main))]);
}
