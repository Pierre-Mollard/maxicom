//! Headless mode.

use super::*;

/// MAX-293: headless turns the API on and the `ask` levels off, each change said once; the
/// levels at `on` or `off` stay, and a config already fit says nothing.
/// How: the defaults (API off), then both levels at ask, then a config already fit.
#[test]
fn settings_laid_for_headless() {
    let mut settings = SettingsConfig::default();
    let said = lay_settings(&mut settings);
    assert!(settings.api.enabled);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("API is on"), "{said:?}");
    assert_eq!(settings.api.control, Level::On);
    assert_eq!(settings.api.device, Level::Off);

    settings.api.control = Level::Ask;
    settings.api.device = Level::Ask;
    let said = lay_settings(&mut settings);
    assert_eq!(
        (settings.api.control, settings.api.device),
        (Level::Off, Level::Off)
    );
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said[0].contains("control") && said[1].contains("device"),
        "{said:?}"
    );

    settings.api.device = Level::On;
    assert!(lay_settings(&mut settings).is_empty());
    assert_eq!(settings.api.device, Level::On);

    settings.sessions.restore = RestoreMode::Ask;
    let said = lay_settings(&mut settings);
    assert_eq!(settings.sessions.restore, RestoreMode::Never);
    assert!(
        said.len() == 1 && said[0].contains("sessions.restore"),
        "{said:?}"
    );
    settings.sessions.restore = RestoreMode::Always;
    assert!(lay_settings(&mut settings).is_empty());
}

/// MAX-293: with no screen, the emulator takes `[terminal_mode] rows` and `cols`, in the
/// default `auto` mode and in `fixed`.
/// How: an app sized by `size_view` in each mode, the emulator's size read.
#[test]
fn view_sized_from_the_settings() {
    use crate::configs::{Mode, settings::TerminalDimensionMode};
    for dimension_mode in [TerminalDimensionMode::Auto, TerminalDimensionMode::Fixed] {
        let mut app = crate::app::tests::app();
        let config = &mut app.settings_mut().terminal_mode;
        (config.rows, config.cols, config.dimension_mode) = (30, 100, dimension_mode);
        app.settings_mut().mode = Mode::Terminal;
        size_view(&mut app);
        let size = app.terminal_mode.get_vt100_size();
        assert_eq!(size, (30, 100), "{dimension_mode:?}");
    }
}
