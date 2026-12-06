//! The named pipe's permissions on Windows (MAX-74): the user who runs maxicom, nobody else.
//! A pipe's default lets every user read it; Unix gets the same from the socket file's 0600.
//! A client checks the other way (MAX-317): the pipe it connected to is served by a process of
//! its own user, not another user's pipe named like maxicom's
use std::{io, ptr};

use interprocess::os::windows::security_descriptor::SecurityDescriptor;
use widestring::{U16CStr, U16CString};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, LocalFree},
    Security::{
        Authorization::ConvertSidToStringSidW, EqualSid, GetTokenInformation, TOKEN_QUERY,
        TOKEN_USER, TokenUser,
    },
    System::{
        Pipes::GetNamedPipeServerProcessId,
        Threading::{
            GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
};

/// The pipe's security descriptor: full access for this user alone (`P`: nothing inherited).
/// Clients from another machine are refused anyway, `interprocess`'s default
pub fn owner_only() -> io::Result<SecurityDescriptor> {
    let sddl = owner_only_sddl(&user_sid()?);
    let sddl = U16CString::from_str(&sddl).map_err(io::Error::other)?;
    SecurityDescriptor::deserialize(&sddl)
}

/// The descriptor as text, in Windows' SDDL: one ACE allowing (`A`) everything (`GA`) to `sid`
pub fn owner_only_sddl(sid: &str) -> String {
    format!("D:P(A;;GA;;;{sid})")
}

/// Whether the pipe `pipe`, a client's end, is served by a process of this user (MAX-317).
/// Another user can make a pipe named `maxicom-<n>`, open to all, for `maxicom cli` or MCP to
/// send it commands and trust its replies: its server is that user's process. False when
/// anything can't be read: another user's process token isn't readable by this one
pub fn served_by_me(pipe: HANDLE) -> bool {
    let mut pid = 0u32;
    // SAFETY: a pipe handle the caller holds open, `pid` written on success
    if unsafe { GetNamedPipeServerProcessId(pipe, &mut pid) } == 0 {
        return false;
    }
    // SAFETY: a plain open by pid, the handle closed below
    let server = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if server.is_null() {
        return false;
    }
    let theirs = process_user(server);
    // SAFETY: opened above, closed once
    unsafe { CloseHandle(server) };
    // SAFETY: the current process' pseudo handle, never closed
    let (Ok(theirs), Ok(mine)) = (theirs, process_user(unsafe { GetCurrentProcess() })) else {
        return false;
    };
    // SAFETY: both buffers hold a TOKEN_USER, its SID inside the same buffer
    unsafe { EqualSid(sid_of(&theirs), sid_of(&mine)) != 0 }
}

/// The SID in a `TOKEN_USER` buffer
fn sid_of(buffer: &[u64]) -> *mut core::ffi::c_void {
    // SAFETY: the caller's buffer holds a TOKEN_USER, u64 aligned
    unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid }
}

/// The user of `process`, a `TOKEN_USER` buffer, read from its token
fn process_user(process: HANDLE) -> io::Result<Vec<u64>> {
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: a process handle the caller holds, `token` written on success
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let user = token_user(token);
    // SAFETY: opened above, closed once
    unsafe { CloseHandle(token) };
    user
}

/// The SID of the user running this process, as text (`S-1-5-21-…`)
pub fn user_sid() -> io::Result<String> {
    // SAFETY: the current process' pseudo handle, never closed
    let buffer = process_user(unsafe { GetCurrentProcess() })?;
    let sid = sid_of(&buffer);
    let mut text = ptr::null_mut();
    // SAFETY: a valid SID; `text` is allocated by the call, freed below
    if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a nul-terminated string from the call above
    let sid = unsafe { U16CStr::from_ptr_str(text) }.to_string_lossy();
    // SAFETY: allocated by ConvertSidToStringSidW with LocalAlloc
    unsafe { LocalFree(text.cast()) };
    Ok(sid)
}

/// The token's user, in a buffer of the size the first call asks for
fn token_user(token: HANDLE) -> io::Result<Vec<u64>> {
    let mut size = 0u32;
    // SAFETY: a size query, no buffer: it fails and gives the size needed
    unsafe { GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut size) };
    if size == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
    // SAFETY: `buffer` holds `size` bytes at least
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size,
            &mut size,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(buffer)
}

#[cfg(test)]
#[path = "../tests/api/windows.rs"]
mod tests;
