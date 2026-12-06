//! The named pipe's permissions (MAX-74 step 2)
use super::*;

/// MAX-74 (step 2): this user's SID is read from the process token, and the pipe's descriptor
/// allows it alone, nothing inherited; Windows accepts the descriptor.
/// How: the SID's shape, the SDDL text, the descriptor built.
#[test]
fn owner_only_allows_this_user() {
    let sid = user_sid().unwrap();
    assert!(sid.starts_with("S-1-5-"), "{sid}");
    assert_eq!(owner_only_sddl(&sid), format!("D:P(A;;GA;;;{sid})"));
    owner_only().unwrap();
}

/// MAX-317 step 6: a client connects to a pipe served by this user's maxicom, its server
/// checked; what can't be checked, a handle that isn't a pipe's, is refused. Another user's
/// pipe needs two accounts: checked by hand on the released maxicom.
/// How: a server on a pipe of its own name, `connect` to it; a file's handle.
#[test]
fn pipe_served_by_this_user() {
    use std::os::windows::io::AsRawHandle;
    let name = format!("maxicom-test-{}-owner", std::process::id());
    let server = crate::api::Server::start(None, &name).unwrap();
    assert!(crate::api::connect(server.location()).is_ok());

    let file = std::env::temp_dir().join(format!("maxicom-owner-{}", std::process::id()));
    let handle = std::fs::File::create(&file).unwrap();
    assert!(!served_by_me(handle.as_raw_handle()));
    drop(handle);
    let _ = std::fs::remove_file(&file);
}
