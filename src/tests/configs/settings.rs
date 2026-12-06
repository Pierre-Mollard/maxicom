//! Settings derived at load time.

use super::*;

/// MAX-181: `[link]` reads minicom-like numbers and names, an empty or missing `device`
/// is none, and out-of-range bits, stop bits or baud fail the check.
/// How: a full section, an empty one, then three bad values through `SettingsConfig`.
#[test]
fn link_defaults_from_toml() {
    let parse = |toml: &str| toml::from_str::<LinkDefaults>(toml).unwrap();
    let link = parse(
        "device = \"COM7\"\nbaud = 9600\nbits = 7\nparity = \"even\"\n\
             stop_bits = 2\nflow = \"rtscts\"\ndtr = \"on\"\nrts = \"off\"",
    );
    assert_eq!(link.device(), Some("COM7"));
    let line = link.line();
    assert_eq!(
        (line.baud, line.framing.to_string(), line.flow_control),
        (9600, "7E2".to_string(), FlowControl::RtsCts)
    );
    assert_eq!((line.dtr, line.rts), (LineLevel::On, LineLevel::Off));
    let empty = parse("");
    assert_eq!(empty, LinkDefaults::default());
    assert_eq!(empty.device(), None);
    assert_eq!(empty.line(), LineSettings::default());

    for (toml, name) in [
        ("bits = 9", "link.bits"),
        ("stop_bits = 0", "link.stop_bits"),
        ("baud = 0", "link.baud"),
    ] {
        let settings = SettingsConfig {
            link: parse(toml),
            ..SettingsConfig::default()
        };
        let err = settings.validate().unwrap_err().to_string();
        assert!(err.starts_with(name), "{toml}: {err}");
    }
}

/// MAX-230: `[plot_side]` reads apart from `[raw_side]`, at the bottom on 35 % by default,
/// and its split out of 10..=85 fails the check as the raw panel's does.
#[test]
fn plot_side_from_toml() {
    use crate::configs::settings::{PlotSideConfig, RawSideOrientation};
    let settings: SettingsConfig =
        toml::from_str("[raw_side]\norientation = \"bottom\"\n[plot_side]\nsplit_percent = 50")
            .unwrap();
    assert_eq!(settings.raw_side.orientation, RawSideOrientation::Bottom);
    assert_eq!(
        settings.plot_side,
        PlotSideConfig {
            orientation: RawSideOrientation::Bottom,
            split_percent: 50,
        }
    );
    let settings: SettingsConfig = toml::from_str("[plot_side]\norientation = \"right\"").unwrap();
    assert_eq!(settings.plot_side.orientation, RawSideOrientation::Right);
    assert_eq!(settings.plot_side.split_percent, 35);

    for (percent, ok) in [(9, false), (10, true), (85, true), (86, false)] {
        let mut settings = SettingsConfig::default();
        settings.plot_side.split_percent = percent;
        let result = settings.validate().map_err(|err| err.to_string());
        assert_eq!(result.is_ok(), ok, "{percent}: {result:?}");
        if let Err(err) = result {
            assert!(err.starts_with("plot_side.split_percent"), "{err}");
        }
    }
}

/// MAX-151: the answer settings are on by default, groups by name; `colors` is no group
#[test]
fn answer_settings_parse() {
    let parse = |toml: &str| toml::from_str::<TerminalModeConfig>(toml);
    let config = parse("").unwrap();
    assert_eq!(config.answer_groups, QueryGroup::ALL);
    assert_eq!(config.enq_answer, "");

    let config = parse("answer_groups = [\"size\", \"modes\"]\nenq_answer = \"x\"").unwrap();
    assert_eq!(config.answer_groups, [QueryGroup::Size, QueryGroup::Modes]);
    assert_eq!(config.enq_answer, "x");
    assert!(
        parse("answer_groups = []")
            .unwrap()
            .answer_groups
            .is_empty()
    );
    assert!(parse("answer_groups = [\"colors\"]").is_err());
}

/// MAX-148: `restore_max_age` defaults to 24 hours; both read from the config, the age as
/// a human duration, `0` included. MAX-163: `sessions.restore` defaults to `always`.
#[test]
fn restore_settings_parse() {
    let sessions = SessionsConfig::default();
    assert_eq!(sessions.restore, RestoreMode::Always);
    assert_eq!(sessions.restore_max_age, Duration::from_secs(24 * 3600));
    let parse = |toml: &str| toml::from_str::<SessionsConfig>(toml).unwrap();
    let sessions = parse("restore = \"ask\"\nrestore_max_age = \"2h 30m\"");
    assert_eq!(sessions.restore, RestoreMode::Ask);
    assert_eq!(sessions.restore_max_age, Duration::from_secs(9000));
    assert!(parse("restore_max_age = \"0s\"").restore_max_age.is_zero());
    assert_eq!(parse("restore = \"never\"").restore, RestoreMode::Never);
}

/// MAX-163: `max_size` reads a number with a unit by 1024 (`B` and `iB` optional, any
/// case), a decimal, or bare bytes; `0` is no limit; it writes back in its biggest whole
/// unit; a bad unit or number fails the config.
#[test]
fn session_max_size_parses() {
    let parse = |toml: &str| toml::from_str::<SessionsConfig>(toml).map(|s| s.max_size.0);
    assert_eq!(parse("max_size = \"200M\""), Ok(200 << 20));
    assert_eq!(parse("max_size = \"200MB\""), Ok(200 << 20));
    assert_eq!(parse("max_size = \"512KiB\""), Ok(512 << 10));
    assert_eq!(parse("max_size = \"1.5gb\""), Ok(3 << 29));
    assert_eq!(parse("max_size = \"100\""), Ok(100));
    assert_eq!(parse("max_size = 100"), Ok(100));
    assert!(parse("max_size = \"200X\"").is_err());
    assert!(parse("max_size = \"big\"").is_err());

    let defaults = SessionsConfig::default();
    assert_eq!(defaults.limits().max_size, Some(5 << 30));
    assert_eq!(defaults.keep, 0);
    let unlimited = toml::from_str::<SessionsConfig>("max_size = \"0\"").unwrap();
    assert_eq!(unlimited.limits().max_size, None);

    for size in [200 << 20, 3 << 29, 1000, 0] {
        let text = ByteSize(size).to_string();
        assert_eq!(text.parse(), Ok(ByteSize(size)), "{text}");
    }
    assert_eq!(ByteSize(200 << 20).to_string(), "200M");
    assert_eq!(ByteSize(3 << 29).to_string(), "1536M");
}

/// MAX-163: the default status bar templates are written to the config file one block per
/// line, in `'''` literal strings where TOML keeps each `\`, and read back the same.
/// How: the default `[ui.status_bar]` written as the default config file is, then parsed.
#[test]
fn status_bar_templates_written_one_block_per_line() {
    let config = StatusBarConfig::default();
    let written = toml::to_string_pretty(&config).unwrap();
    assert!(
        written.contains("left = '''\n[ {mode} ](client_active?"),
        "{written}"
    );
    assert!(written.contains("\\\n    [|](muted prio=3)"), "{written}");
    assert!(
        written.contains("[ {cursor_keys}](term?muted:hide prio=4)'''"),
        "{written}"
    );
    assert_eq!(toml::from_str::<StatusBarConfig>(&written).unwrap(), config);
}

/// The cached timestamp width matches a formatted timestamp, and feeds the line gutter.
/// How: default format "[%H:%M:%S%.3f]" is 14 chars, plus the 2-char line prefix.
#[test]
fn timestamp_width_is_cached_from_format() {
    let mut settings = SettingsConfig::default();
    assert_eq!(settings.timestamp_width(), 14);
    settings.show_timestamps = true;
    assert_eq!(
        settings.line_gutter_width(),
        14 + settings.line_prefixes().line.chars().count()
    );
}

/// MAX-164: `[ui.marks]` turns each way marks show on or off on its own, all on by default.
/// How: the default settings, then a file turning the scrollbar ticks off only.
#[test]
fn marks_switches() {
    let marks = SettingsConfig::default().ui.marks;
    assert!(marks.letters && marks.scrollbar && marks.flash);
    let settings: SettingsConfig = toml::from_str("[ui.marks]\nscrollbar = false\n").unwrap();
    let marks = settings.ui.marks;
    assert!(marks.letters && !marks.scrollbar && marks.flash);
}

/// MAX-202: the big defaults of the histories and the session folder, see MAX-214.
#[test]
fn history_defaults() {
    let settings = SettingsConfig::default();
    assert_eq!(settings.line_mode.history_size, 250_000);
    assert_eq!(settings.terminal_mode.history_size, 100_000);
    assert_eq!(settings.sessions.max_size.0, 5 << 30);
}

/// MAX-254: ASCII keeps every byte below 80, the controls and ESC included, and only the bytes
/// from 80 up are `�`, as terminal mode reads them.
/// How: ESC[31m, NUL, DEL, tab and E9 decoded as ASCII.
#[test]
fn ascii_keeps_controls_and_marks_high_bytes() {
    let decoded = TextEncoding::Ascii.decode(b"\x1b[31ma\x00\x7F\tb\xE9");
    assert_eq!(decoded, "\x1b[31ma\x00\x7F\tb\u{FFFD}");
}

/// MAX-260: `disabled_mode` reads none, line or terminal; `mode` can't be the one it turns
/// off.
/// How: the default, then line disabled with `mode = "terminal"` and with `mode = "line"`
#[test]
fn disabled_mode_is_not_the_start_mode() {
    let parse = |toml: &str| toml::from_str::<SettingsConfig>(toml).unwrap();
    assert_eq!(SettingsConfig::default().disabled_mode, DisabledMode::None);
    let settings = parse("mode = \"terminal\"\ndisabled_mode = \"line\"\n");
    assert!(settings.validate().is_ok());
    assert!(!settings.mode_enabled(Mode::Line));
    let settings = parse("mode = \"line\"\ndisabled_mode = \"line\"\n");
    assert_eq!(
        settings.validate().unwrap_err().to_string(),
        "mode is \"line\", the mode disabled_mode turns off"
    );
}

/// MAX-287 (step 3): `[api]` levels: reading and changing maxicom allowed, reaching the device
/// off, by default; each level read from its word; `read` takes no `ask` (clients poll: a
/// popup per query would be useless).
/// How: an empty `[api]`, one with every level set, `read = "ask"`.
#[test]
fn api_levels_parse() {
    use crate::configs::settings::{ApiConfig, Level, ReadLevel};
    let parse = |toml: &str| toml::from_str::<ApiConfig>(toml);
    let api = parse("").unwrap();
    assert!(!api.enabled);
    assert_eq!(
        (api.read, api.control, api.device),
        (ReadLevel::On, Level::On, Level::Off)
    );
    let api = parse("read = \"off\"\ncontrol = \"ask\"\ndevice = \"on\"").unwrap();
    assert_eq!(
        (api.read, api.control, api.device),
        (ReadLevel::Off, Level::Ask, Level::On)
    );
    assert!(parse("read = \"ask\"").is_err());
}

/// MAX-317: a reload keeps what changed while running, value by value: a value the file
/// didn't change keeps the running one, a value the file changed takes the file's, a list
/// as one value, a value set to none while running stays none; with nothing changed while
/// running, the result is the file.
/// How: running settings with a toggle, a split, an emptied list and a path; files changing
/// the wrap mode and the list.
#[test]
fn kept_over_keeps_what_changed_while_running() {
    let before = SettingsConfig::default();
    let mut running = before.clone();
    running.local_echo = !before.local_echo;
    running.raw_side.split_percent = 33;
    running.terminal_mode.answer_groups = Vec::new();
    running.theme_path = Some(PathBuf::from("/tmp/dark.toml"));
    let mut file = before.clone();
    file.line_mode.wrap_mode = WrapMode::Truncate;
    file.terminal_mode.answer_groups = vec![QueryGroup::Size];

    let kept = SettingsConfig::kept_over(&running, &before, file.clone());
    assert_eq!(kept.local_echo, running.local_echo);
    assert_eq!(kept.raw_side.split_percent, 33);
    assert_eq!(kept.theme_path, running.theme_path);
    assert_eq!(kept.line_mode.wrap_mode, WrapMode::Truncate);
    assert_eq!(kept.terminal_mode.answer_groups, [QueryGroup::Size]);

    assert_eq!(
        SettingsConfig::kept_over(&before, &before, file.clone()),
        file
    );
    let mut none = running.clone();
    none.theme_path = None;
    let mut file_with = before.clone();
    file_with.theme_path = Some(PathBuf::from("/tmp/light.toml"));
    let before_with = file_with.clone();
    assert_eq!(
        SettingsConfig::kept_over(&none, &before_with, file_with).theme_path,
        None
    );
}
