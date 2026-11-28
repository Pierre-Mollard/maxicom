//! `maxicom --headless` (MAX-293): the same maxicom with no screen and no keyboard, driven
//! only through the API, for a bench nobody sits at
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Instant,
};

use crate::{
    IDLE_WAIT, MAX_EVENTS_PER_FRAME, Runtime,
    app::{App, types::ViewportSize},
    configs::{Level, SettingsConfig, settings::RestoreMode},
};

/// Set when a stop signal came, the loop ending at its next pass
static STOPPING: AtomicBool = AtomicBool::new(false);

/// The loop without a UI: the link, the commands, the API, and a sleep as the idle wait, none
/// while RX flows or a group of sessions loads. Not the line counting's: it moves a slice per
/// frame drawn, so it would never end here. A stop signal ends it as `quit` does: the session
/// backup closed, the lock and the socket removed by the drops after it
pub fn run(app: &mut App, runtime: &mut Runtime) -> io::Result<()> {
    size_view(app);
    catch_stop_signals();
    loop {
        if STOPPING.load(Ordering::Relaxed) {
            eprintln!("maxicom: stopped by a signal");
            return Ok(());
        }
        let rx_received = match runtime.poll_link(app) {
            Ok(pass) => pass.rx_received,
            Err(e) => {
                eprintln!("Serial read error: {e:?}");
                return Ok(());
            }
        };
        if !rx_received && app.group_load().is_none() {
            thread::sleep(IDLE_WAIT);
        }
        // a chain paused by a `sleep` or a `break` goes on once its time is up (MAX-12)
        for _ in 0..MAX_EVENTS_PER_FRAME {
            let Some(next) = app.next_command_action(Instant::now()) else {
                break;
            };
            if !runtime.run_chain(app, next, None)? {
                return Ok(());
            }
        }
        runtime.serve(app);
    }
}

/// SIGTERM, SIGINT and SIGHUP stop the loop, each one unless it was ignored when maxicom
/// started: `nohup` ignores SIGHUP, a shell script SIGINT for a job it puts in the background,
/// and the job must outlive them
#[cfg(unix)]
fn catch_stop_signals() {
    extern "C" fn on_signal(_: libc::c_int) {
        STOPPING.store(true, Ordering::Relaxed);
    }
    let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        // SAFETY: sigaction structs zeroed then filled, the handler only stores an atomic
        unsafe {
            let mut old: libc::sigaction = std::mem::zeroed();
            libc::sigaction(signal, std::ptr::null(), &mut old);
            if old.sa_sigaction == libc::SIG_IGN {
                continue;
            }
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = handler;
            libc::sigemptyset(&mut action.sa_mask);
            libc::sigaction(signal, &action, std::ptr::null_mut());
        }
    }
}

/// Ctrl-C, Ctrl-Break and the console closed stop the loop. Windows ends the process once the
/// handler returns for a closing console, so the handler waits there for the loop to end, in
/// the few seconds Windows gives
#[cfg(windows)]
fn catch_stop_signals() {
    use windows_sys::Win32::System::Console::{
        CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler,
    };
    unsafe extern "system" fn on_event(event: u32) -> windows_sys::core::BOOL {
        STOPPING.store(true, Ordering::Relaxed);
        if event != CTRL_C_EVENT && event != CTRL_BREAK_EVENT {
            thread::sleep(std::time::Duration::from_secs(4));
        }
        1
    }
    // SAFETY: a handler that only stores an atomic and sleeps
    unsafe {
        SetConsoleCtrlHandler(Some(on_event), 1);
    }
}

/// The view's size with no screen to take it from: `[terminal_mode] rows` and `cols`, which
/// every dimension mode then gives the emulator, `auto` wider for wider lines. At start only:
/// a reload keeps them until a restart
pub fn size_view(app: &mut App) {
    let config = &app.settings().terminal_mode;
    let view = ViewportSize::new(config.cols, config.rows);
    app.update_viewport(view);
}

/// The settings a run without a UI needs, laid over the config's, at start and after a
/// reload: the API on, as nothing else reaches maxicom, a level at `ask` off and a restore
/// at `ask` never, as nobody answers. What changed, one line each to say on stderr
pub fn lay_settings(settings: &mut SettingsConfig) -> Vec<String> {
    let mut changed = Vec::new();
    let api = &mut settings.api;
    if !api.enabled {
        api.enabled = true;
        changed.push("the API is on for this run, [api] enabled = false in the config".into());
    }
    for (name, level) in [("control", &mut api.control), ("device", &mut api.device)] {
        if *level == Level::Ask {
            *level = Level::Off;
            changed.push(format!(
                "[api] {name} = \"ask\" is off: nobody answers in headless"
            ));
        }
    }
    if settings.sessions.restore == RestoreMode::Ask {
        settings.sessions.restore = RestoreMode::Never;
        changed.push("sessions.restore = \"ask\" is never: nobody answers in headless".into());
    }
    changed
}

#[cfg(test)]
#[path = "tests/headless.rs"]
mod tests;
