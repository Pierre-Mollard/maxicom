use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

use serde::de::DeserializeOwned;

use crate::paths::expand_home;

pub mod comments;
pub mod duration;
pub mod highlights;
pub mod keybindings;
pub mod links;
pub mod plots;
pub mod profiles;
pub mod settings;
pub mod style;
pub mod theme;
pub mod triggers;
pub mod update;

// Re-exports
pub use highlights::{HighlightConfig, HighlightError, KeywordHighlight};
pub use keybindings::{
    KeyBindingAction, KeyBindingCopyAction, KeyBindingLineAction, KeyBindingSearchAction,
    KeyBindingTerminalAction, KeyBindingsConfig, KeyPattern, KeyResolver, KeymapFileError,
};
pub use links::LinksConfig;
pub use plots::{PlotsConfig, PlotsFileError};
pub use settings::{
    CommandLineLayout, DualBufferMode, Level, LineDisplayMode, LinkDefaults, Mode,
    PrefixWrapBehavior, QueryGroup, RawSideView, ReadLevel, SettingsConfig, SettingsError,
    StatusBarConfig, StatusBarLayout, TerminalDimensionMode, TerminalModeConfig, TextEncoding,
    WrapMode,
};
pub use theme::{ThemeConfig, ThemeError};
pub use triggers::{TriggersConfig, TriggersFileError};

const APP_DIR: &str = "maxicom";
const SESSION_DIR: &str = "sessions";
const CONFIG_FILE: &str = "config.toml";
const THEME_FILE: &str = "theme.toml";
const KEYMAP_FILE: &str = "keymap.toml";
const HIGHLIGHT_FILE: &str = "highlights.toml";
const TRIGGERS_FILE: &str = "triggers.toml";
const LINKS_FILE: &str = "links.toml";
const PLOTS_FILE: &str = "plots.toml";
const PROFILES_DIR: &str = "profiles";

/// The settings file given with `--config`, set once at startup (MAX-206)
static CONFIG_FILE_GIVEN: OnceLock<PathBuf> = OnceLock::new();

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub settings: SettingsConfig,
    pub theme: ThemeConfig,
    pub keybindings: KeyBindingsConfig,
    pub highlights: HighlightConfig,
    pub triggers: TriggersConfig,
    pub plots: PlotsConfig,
    /// A `links.toml` that doesn't load doesn't stop the app: its error, said in the app
    pub links: Result<LinksConfig, String>,
    /// What `unknown_keys_warning` found in the settings and the theme, said in the app
    pub warnings: Vec<String>,
}

/// `text` read as `T`, with the keys `T` doesn't read: a typo or a renamed key takes its default
/// without a word otherwise, as the settings use `#[serde(default)]` (MAX-209). A style's own
/// fields aren't checked. The one way a config file is read (MAX-248): `serde_ignored` wraps
/// the TOML deserializer in a type of its own, so reading the file with `toml::from_str` too
/// would compile each config type's deserialize code twice. Its errors are `toml::from_str`'s,
/// line and column included
pub fn read_toml<T: DeserializeOwned>(text: &str) -> Result<(T, Vec<String>), toml::de::Error> {
    let mut keys = Vec::new();
    let deserializer = toml::Deserializer::parse(text)?;
    // one callback type for every `T`: `serde_ignored` is generic over it, so a closure of its
    // own per `T` would compile a type found in two files (a profile's triggers) twice
    let mut found = |path: serde_ignored::Path| keys.push(path.to_string());
    let found: &mut dyn FnMut(serde_ignored::Path) = &mut found;
    let value = serde_ignored::deserialize(deserializer, found)?;
    // sorted, the TOML parser keeping the file's order (MAX-216)
    keys.sort();
    Ok((value, keys))
}

/// The keys of `text` that `T` doesn't read, none for a file that doesn't load: the loader says
/// why
fn unknown_keys<T: DeserializeOwned>(text: &str) -> Vec<String> {
    read_toml::<T>(text).map_or_else(|_| Vec::new(), |(_, keys)| keys)
}

/// A warning naming `keys`, the keys of the file at `path` that it doesn't read, none without
fn unknown_keys_warning(path: &Path, keys: &[String]) -> Option<String> {
    let name = path.file_name()?.to_string_lossy();
    (!keys.is_empty()).then(|| format!("Unknown keys in {name}: {}", keys.join(", ")))
}

impl AppConfig {
    /// Loads the main settings file, then loads the active theme and keymap paths referenced by it.
    pub fn load_or_create_default<P: AsRef<Path>>(path: P) -> Result<Self, ConfigsError> {
        let path = path.as_ref();

        let (settings, settings_unknown) =
            SettingsConfig::load_or_create_default(path).map_err(ConfigsError::Settings)?;

        let theme_path = Self::active_theme_path(&settings);
        let (theme, theme_unknown) =
            ThemeConfig::load_or_create_default(&theme_path).map_err(ConfigsError::Theme)?;

        let keybindings_path = Self::active_keybindings_path(&settings);
        let (keybindings, keybindings_unknown) =
            KeyBindingsConfig::load_or_create_default(&keybindings_path)
                .map_err(|err| ConfigsError::Keymap(Box::new(err)))?;

        let highlights_path = Self::active_highlight_path(&settings);
        let highlights = HighlightConfig::load_or_create_default(&highlights_path)
            .map_err(ConfigsError::Highlight)?;

        let triggers_path = Self::active_triggers_path(&settings);
        let triggers = TriggersConfig::load_or_create_default(&triggers_path)
            .map_err(ConfigsError::Triggers)?;

        let plots_path = Self::active_plots_path(&settings);
        let (plots, plots_unknown) =
            PlotsConfig::load_or_create_default(&plots_path).map_err(ConfigsError::Plots)?;

        let links =
            LinksConfig::load(&Self::active_links_path(&settings)).map_err(|err| err.to_string());

        // the folder to copy profiles into, empty at first (MAX-329): one that can't be
        // created is said, the rest still loads
        let profiles_dir = Self::profiles_dir_of(path);
        let profiles = (std::fs::create_dir_all(&profiles_dir).err()).map(|err| {
            format!(
                "Profiles folder {} not created: {err}",
                profiles_dir.display()
            )
        });

        let warnings = [
            unknown_keys_warning(path, &settings_unknown),
            unknown_keys_warning(&theme_path, &theme_unknown),
            unknown_keys_warning(&plots_path, &plots_unknown),
            unknown_keys_warning(&keybindings_path, &keybindings_unknown),
            profiles,
        ];

        Ok(AppConfig {
            settings,
            theme,
            keybindings,
            highlights,
            triggers,
            plots,
            links,
            warnings: warnings.into_iter().flatten().collect(),
        })
    }

    pub fn default_config_path() -> PathBuf {
        dirs::config_dir()
            .map(|p| p.join(APP_DIR).join(CONFIG_FILE))
            .unwrap_or_else(|| PathBuf::from(CONFIG_FILE))
    }

    /// Reads the settings from `path` instead of the default file, for the whole run: only
    /// the first call counts (MAX-206)
    pub fn use_config_file(path: PathBuf) {
        let _ = CONFIG_FILE_GIVEN.set(path);
    }

    /// The settings file in use: `--config`'s, else the default one
    pub fn config_path() -> PathBuf {
        (CONFIG_FILE_GIVEN.get().cloned()).unwrap_or_else(Self::default_config_path)
    }

    pub fn default_sessions_dir() -> Option<PathBuf> {
        dirs::cache_dir().map(|p| p.join(APP_DIR).join(SESSION_DIR))
    }

    pub fn default_theme_path() -> PathBuf {
        dirs::config_dir()
            .map(|p| p.join(APP_DIR).join(THEME_FILE))
            .unwrap_or_else(|| PathBuf::from(THEME_FILE))
    }

    pub fn default_keybindings_path() -> PathBuf {
        dirs::config_dir()
            .map(|p| p.join(APP_DIR).join(KEYMAP_FILE))
            .unwrap_or_else(|| PathBuf::from(KEYMAP_FILE))
    }

    pub fn default_highlights_path() -> PathBuf {
        dirs::config_dir()
            .map(|p| p.join(APP_DIR).join(HIGHLIGHT_FILE))
            .unwrap_or_else(|| PathBuf::from(HIGHLIGHT_FILE))
    }

    pub fn default_triggers_path() -> PathBuf {
        dirs::config_dir()
            .map(|p| p.join(APP_DIR).join(TRIGGERS_FILE))
            .unwrap_or_else(|| PathBuf::from(TRIGGERS_FILE))
    }

    pub fn default_links_path() -> PathBuf {
        dirs::config_dir()
            .map(|p| p.join(APP_DIR).join(LINKS_FILE))
            .unwrap_or_else(|| PathBuf::from(LINKS_FILE))
    }

    pub fn default_plots_path() -> PathBuf {
        dirs::config_dir()
            .map(|p| p.join(APP_DIR).join(PLOTS_FILE))
            .unwrap_or_else(|| PathBuf::from(PLOTS_FILE))
    }

    /// The folder of the config files
    pub fn config_dir() -> PathBuf {
        let path = Self::default_config_path();
        path.parent().map(Path::to_path_buf).unwrap_or_default()
    }

    /// The user's profiles (MAX-240): next to the settings file in use, so `--config` brings
    /// its own
    pub fn profiles_dir() -> PathBuf {
        Self::profiles_dir_of(&Self::config_path())
    }

    /// The profiles folder next to the settings file `config`
    pub fn profiles_dir_of(config: &Path) -> PathBuf {
        let dir = config.parent().map(Path::to_path_buf).unwrap_or_default();
        dir.join(PROFILES_DIR)
    }

    /// The config folder, then each config file put out of it (`--config`, a `*_path`
    /// setting), with what they are: what the help and the settings show and copy (MAX-163)
    pub fn config_paths(settings: &SettingsConfig) -> Vec<(&'static str, PathBuf)> {
        let dir = Self::config_dir();
        let files = [
            ("config file", Self::config_path()),
            ("theme file", Self::active_theme_path(settings)),
            ("keymap file", Self::active_keybindings_path(settings)),
            ("highlights file", Self::active_highlight_path(settings)),
            ("triggers file", Self::active_triggers_path(settings)),
            ("links file", Self::active_links_path(settings)),
            ("plots file", Self::active_plots_path(settings)),
        ];
        let moved = (files.into_iter()).filter(|(_, path)| path.parent() != Some(dir.as_path()));
        std::iter::once(("config folder", dir.clone()))
            .chain(moved)
            .collect()
    }

    /// A `*_path` setting, `~` the home folder as in a shell (MAX-163), else the default path
    pub fn active_theme_path(settings: &SettingsConfig) -> PathBuf {
        (settings.theme_path.as_deref()).map_or_else(Self::default_theme_path, expand_home)
    }

    pub fn active_keybindings_path(settings: &SettingsConfig) -> PathBuf {
        (settings.keybindings_path.as_deref())
            .map_or_else(Self::default_keybindings_path, expand_home)
    }

    pub fn active_highlight_path(settings: &SettingsConfig) -> PathBuf {
        (settings.highlights_path.as_deref())
            .map_or_else(Self::default_highlights_path, expand_home)
    }

    pub fn active_triggers_path(settings: &SettingsConfig) -> PathBuf {
        (settings.triggers_path.as_deref()).map_or_else(Self::default_triggers_path, expand_home)
    }

    pub fn active_links_path(settings: &SettingsConfig) -> PathBuf {
        (settings.links_path.as_deref()).map_or_else(Self::default_links_path, expand_home)
    }

    pub fn active_plots_path(settings: &SettingsConfig) -> PathBuf {
        (settings.plots_path.as_deref()).map_or_else(Self::default_plots_path, expand_home)
    }
}

#[derive(Debug)]
pub enum ConfigsError {
    Settings(SettingsError),
    Theme(ThemeError),
    Keymap(Box<KeymapFileError>),
    Highlight(HighlightError),
    Triggers(TriggersFileError),
    Plots(PlotsFileError),
    Profile(profiles::ProfileError),
}

impl std::fmt::Display for ConfigsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Settings(err) => write!(f, "{err}"),
            Self::Theme(err) => write!(f, "{err}"),
            Self::Keymap(err) => write!(f, "{err}"),
            Self::Highlight(err) => write!(f, "{err}"),
            Self::Triggers(err) => write!(f, "{err}"),
            Self::Plots(err) => write!(f, "{err}"),
            Self::Profile(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for ConfigsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Settings(err) => Some(err),
            Self::Theme(err) => Some(err),
            Self::Keymap(err) => Some(err),
            Self::Highlight(err) => Some(err),
            Self::Triggers(err) => Some(err),
            Self::Plots(err) => Some(err),
            Self::Profile(err) => Some(err),
        }
    }
}

#[cfg(test)]
#[path = "tests/configs.rs"]
mod tests;
