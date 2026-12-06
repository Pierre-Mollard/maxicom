//! Path helpers shared by the config, the commands, the captures and the UI: `~` for the
//! home folder both ways, and the missing folders of a file to write

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Creates the missing folders of `path`, so a file can be written there
pub fn create_parent_dirs(path: &Path) -> io::Result<()> {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => fs::create_dir_all(parent),
        _ => Ok(()),
    }
}

/// Creates `dir` and its missing folders, `dir` itself only for its owner (700 on Unix), made
/// so if it was there already: it holds what the device sent, which other users mustn't read
/// (the session backups). The change is tried only: a filesystem without Unix permissions
/// (a Windows drive in WSL) refuses it, and the folder is used as it is. On Windows, the
/// user's own folders already are only theirs
pub fn create_private_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if fs::metadata(dir)?.permissions().mode() & 0o077 != 0 {
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        }
    }
    Ok(())
}

/// The path with the home folder written `~`, for a short display
pub fn shorten_home(path: &Path) -> String {
    match dirs::home_dir().and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// `~` at the start of a path is the home folder, as in a shell
pub fn expand_home(path: &Path) -> PathBuf {
    match (path.strip_prefix("~"), dirs::home_dir()) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => path.to_path_buf(),
    }
}

#[cfg(test)]
#[path = "tests/paths.rs"]
mod tests;
