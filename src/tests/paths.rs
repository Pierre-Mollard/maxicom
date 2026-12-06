use super::*;

/// `~` is the home folder only as the first part of a path.
#[test]
fn home_expansion() {
    let home = dirs::home_dir().unwrap();
    assert_eq!(
        expand_home(Path::new("~/logs/x.log")),
        home.join("logs/x.log")
    );
    assert_eq!(expand_home(Path::new("a/~/x")), Path::new("a/~/x"));
    assert_eq!(expand_home(Path::new("~x")), Path::new("~x"));
}

/// MAX-163: the home folder is written `~`, a path out of it as it is.
#[test]
fn home_shortened() {
    let home = dirs::home_dir().unwrap();
    assert_eq!(
        shorten_home(&home.join(".config/maxicom")),
        "~/.config/maxicom"
    );
    assert_eq!(shorten_home(&home), "~");
    assert_eq!(shorten_home(Path::new("/etc/x")), "/etc/x");
}

/// The sessions folder is made only its owner's, a new one and one already there with wider
/// permissions; its subfolders are left as they are.
/// How: a new folder under a temp one, then one widened to 755 again.
#[cfg(unix)]
#[test]
fn private_dir_is_the_owners_only() {
    use std::os::unix::fs::PermissionsExt;
    let base = std::env::temp_dir().join(format!("mx-{}-private", std::process::id()));
    let dir = base.join("cache/sessions");
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;

    create_private_dir(&dir).unwrap();
    assert_eq!(mode(&dir), 0o700);

    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    fs::create_dir(dir.join("one")).unwrap();
    fs::set_permissions(dir.join("one"), fs::Permissions::from_mode(0o755)).unwrap();
    create_private_dir(&dir).unwrap();
    assert_eq!(mode(&dir), 0o700);
    assert_eq!(mode(&dir.join("one")), 0o755);

    fs::remove_dir_all(&base).unwrap();
}
