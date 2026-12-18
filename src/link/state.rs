//! The link as the app holds it (MAX-168): its config, the device while it is open, the open
//! running and why, and the timers for it. Its own rules are here: a read that gets bytes is
//! activity, a lost link closes, a failed `open` goes back to the address that was open, a
//! detached link isn't reopened until an attach. `app::device` drives it and says what happens
use std::{
    mem,
    time::{Duration, Instant},
};

use super::{
    Address, ByteSource, LinkConfig, LinkError, LinkKind, Opener,
    replay::Replay,
    serial::{FlowControl, LineControl, LineLevel, LineSettings},
};

/// Between two tries to reopen a closed link
pub const REOPEN_EVERY: Duration = Duration::from_millis(500);

pub struct LinkState {
    config: LinkConfig,
    device: Option<ByteSource>,
    opener: Opener,
    open_for: OpenFor,
    /// When the break a `break` command started ends (MAX-12)
    break_until: Option<Instant>,
    /// DTR and RTS as maxicom last set them since the open (MAX-283): by the open's levels or
    /// the `dtr` / `rts` commands, `Keep` while untouched
    dtr: LineLevel,
    rts: LineLevel,
    last_rx_activity: Instant,
    last_reconnect_attempt: Instant,
    /// Detached by hand or when idle: not reopened until an attach. Only an open that worked ends
    /// it (MAX-327): neither one that runs or failed, nor a replay over it
    detached: bool,
}

/// Who started the open that runs, which decides what its result shows: a retry stays quiet
/// until it connects, the user's attach reports a failure, the start shows the popup. `open`
/// (MAX-12) and a saved link (MAX-185) went back to the `previous` port and line when it failed
pub enum OpenFor {
    Start,
    Attach,
    Retry,
    Open { previous: LinkConfig },
}

/// What new line settings did: set on the open port, kept for a detached one, refused by the
/// port, or nothing for a link that has none open
pub enum Reconfigured {
    Applied,
    Kept,
    Refused(LinkError),
    Ignored,
}

impl LinkState {
    pub fn new(config: LinkConfig) -> Self {
        let now = Instant::now();
        Self {
            config,
            device: None,
            opener: Opener::default(),
            open_for: OpenFor::Retry,
            break_until: None,
            dtr: LineLevel::Keep,
            rts: LineLevel::Keep,
            last_rx_activity: now,
            last_reconnect_attempt: now,
            detached: false,
        }
    }

    pub fn config(&self) -> &LinkConfig {
        &self.config
    }

    pub fn kind(&self) -> LinkKind {
        self.config.address.kind()
    }

    pub fn is_open(&self) -> bool {
        self.device.is_some()
    }

    /// Another maxicom on the same TCP address when the link connected (MAX-186)
    pub fn shared_with(&self) -> Option<&str> {
        self.device.as_ref().and_then(ByteSource::shared_with)
    }

    /// DTR and RTS as maxicom last set them since the open (MAX-283), `Keep` for one it
    /// didn't touch
    pub fn levels(&self) -> (LineLevel, LineLevel) {
        (self.dtr, self.rts)
    }

    /// Closed until an attach: by hand, idle, or a reattach that failed
    pub fn is_detached(&self) -> bool {
        self.detached
    }

    /// The whole config, a replay's live link put back (MAX-166)
    pub fn set_config(&mut self, config: LinkConfig) {
        self.config = config;
    }

    /// Another address for the link, its line settings kept: a replay's file (MAX-166)
    pub fn set_address(&mut self, address: Address) {
        self.config.address = address;
    }

    /// The link at start, with the device opened before the UI if any; its timers from now
    pub fn start(&mut self, device: Option<ByteSource>) {
        let now = Instant::now();
        if device.is_some() {
            self.opened();
        }
        self.device = device;
        self.last_reconnect_attempt = now;
        self.last_rx_activity = now;
    }

    /// One read of what is waiting, none when closed. Bytes are activity; a lost link closes,
    /// and a failed read too: read again, it fails again (MAX-199). The reopens retry it
    pub fn read(&mut self, buffer: &mut [u8]) -> Option<Result<usize, LinkError>> {
        let result = self.device.as_mut()?.read(buffer);
        match result {
            Ok(n) if n > 0 => self.last_rx_activity = Instant::now(),
            Err(LinkError::InputClosed | LinkError::ReadFailed(_)) => self.device = None,
            _ => {}
        }
        Some(result)
    }

    /// Writes to the device, none when closed; a lost link closes, as on a read (MAX-199)
    pub fn write(&mut self, bytes: &[u8]) -> Option<Result<(), LinkError>> {
        let result = self.device.as_mut()?.write(bytes);
        if let Err(LinkError::InputClosed) = result {
            self.device = None;
        }
        Some(result)
    }

    /// What is sent counts as activity, as what is received, for the idle detach
    pub fn note_activity(&mut self) {
        self.last_rx_activity = Instant::now();
    }

    /// Sets a control line, none when closed; a break ends at `now` + its duration
    pub fn control(&mut self, control: LineControl, now: Instant) -> Option<Result<(), LinkError>> {
        let result = self.device.as_mut()?.control(control);
        let level = |on| if on { LineLevel::On } else { LineLevel::Off };
        match (&result, control) {
            (Ok(()), LineControl::Break(duration)) => self.break_until = Some(now + duration),
            (Ok(()), LineControl::Dtr(on)) => self.dtr = level(on),
            (Ok(()), LineControl::Rts(on)) => self.rts = level(on),
            (Err(_), _) => {}
        }
        Some(result)
    }

    /// Ends the break once its time is up: its result then, none before
    pub fn end_break_if_due(&mut self, now: Instant) -> Option<Result<(), LinkError>> {
        if self.break_until.is_none_or(|until| now < until) {
            return None;
        }
        self.break_until = None;
        Some(self.device.as_mut()?.end_break())
    }

    /// Whether the replay read its whole file (MAX-166)
    pub fn is_replay_finished(&self) -> bool {
        self.replay().is_some_and(Replay::is_finished)
    }

    /// The replay playing, for its progress and its controls (MAX-166)
    pub fn replay(&self) -> Option<&Replay> {
        match &self.device {
            Some(ByteSource::Replay(replay)) => Some(replay),
            _ => None,
        }
    }

    pub fn replay_mut(&mut self) -> Option<&mut Replay> {
        match &mut self.device {
            Some(ByteSource::Replay(replay)) => Some(replay),
            _ => None,
        }
    }

    /// New line settings: set on the open port or RFC 2217 server (MAX-161), or kept for a
    /// detached one, which opens with them (MAX-12)
    pub fn reconfigure(&mut self, line: LineSettings) -> Reconfigured {
        let kind = self.kind();
        let result = match self.device.as_mut() {
            Some(ByteSource::Serial(dev)) => dev.reconfigure(&line),
            Some(ByteSource::Tcp(dev)) if kind.has_line_settings() => dev.reconfigure(&line),
            None if kind.reopens() => {
                self.config.line = line;
                return Reconfigured::Kept;
            }
            _ => return Reconfigured::Ignored,
        };
        match result {
            Ok(()) => {
                self.config.line = line;
                Reconfigured::Applied
            }
            Err(e) => Reconfigured::Refused(e),
        }
    }

    /// What went wrong with RFC 2217 since the last call (MAX-161)
    pub fn take_warnings(&mut self) -> Vec<String> {
        (self.device.as_mut()).map_or_else(Vec::new, ByteSource::take_warnings)
    }

    /// Starts opening the link for `why`: the open running is dropped, but an attach takes its
    /// result. Detached until it worked (MAX-327)
    pub fn begin_open(&mut self, why: OpenFor) {
        let attach = matches!(why, OpenFor::Attach);
        self.open_for = why;
        if attach {
            self.opener.start(&self.config);
        } else {
            self.opener.restart(&self.config);
        }
    }

    /// The link closes and `config` opens in its place, as a reconnect does; a failure goes
    /// back to the address and line that were open (MAX-12, MAX-185)
    pub fn switch_to(&mut self, config: LinkConfig) {
        self.cancel_open();
        let previous = mem::replace(&mut self.config, config);
        self.device = None;
        self.break_until = None;
        self.begin_open(OpenFor::Open { previous });
    }

    /// The open running dropped, the device it gets closed with it (MAX-327): one for another
    /// address goes back to the address and line before
    pub fn cancel_open(&mut self) {
        self.opener.cancel();
        if let OpenFor::Open { previous } = mem::replace(&mut self.open_for, OpenFor::Retry) {
            self.config = previous;
        }
    }

    /// An `open` or an attach runs, its result not there yet
    pub fn is_switching(&self) -> bool {
        matches!(self.open_for, OpenFor::Open { .. } | OpenFor::Attach)
    }

    /// A replay's file in place of the device, which closes (MAX-166)
    pub fn set_replay(&mut self, replay: Replay) {
        self.cancel_open();
        self.device = Some(ByteSource::Replay(replay));
        self.break_until = None;
    }

    pub fn close(&mut self) {
        self.device = None;
    }

    /// Closes the link until an attach: by hand, or idle. The open running is dropped, or its
    /// result would open the link again (MAX-327)
    pub fn detach(&mut self) {
        self.cancel_open();
        self.device = None;
        self.break_until = None;
        self.detached = true;
    }

    /// Detaches an open link quiet for `timeout` (none when zero); true when it did
    pub fn detach_if_idle(&mut self, timeout: Duration) -> bool {
        let idle = self.is_open()
            && self.kind().reopens()
            && !timeout.is_zero()
            && self.last_rx_activity.elapsed() >= timeout;
        if idle {
            self.detach();
        }
        idle
    }

    /// A closed link opens again every `REOPEN_EVERY` unless detached, then the result of the
    /// open running, with why it was started: an open device is in place, a failed `open` is
    /// back on its previous address and line. None while it runs, or when the link is open
    pub fn poll_open(&mut self) -> Option<(OpenFor, Result<(), LinkError>)> {
        if self.is_open() {
            return None;
        }
        if self.kind().reopens()
            && !self.detached
            && self.last_reconnect_attempt.elapsed() >= REOPEN_EVERY
        {
            self.last_reconnect_attempt = Instant::now();
            self.opener.start(&self.config);
        }
        let result = self.opener.finished()?;
        let why = mem::replace(&mut self.open_for, OpenFor::Retry);
        Some(match result {
            Ok(device) => {
                self.opened();
                self.detached = false;
                self.device = Some(device);
                self.last_rx_activity = Instant::now();
                (why, Ok(()))
            }
            Err(e) => {
                if let OpenFor::Open { previous } = &why {
                    self.config = previous.clone();
                }
                (why, Err(e))
            }
        })
    }

    /// A device just opened, with DTR and RTS as its line asks: under hardware flow control
    /// the driver has RTS, untouched
    fn opened(&mut self) {
        let line = &self.config.line;
        self.dtr = line.dtr;
        self.rts = match line.flow_control {
            FlowControl::RtsCts => LineLevel::Keep,
            _ => line.rts,
        };
    }
}

#[cfg(test)]
#[path = "../tests/link/state.rs"]
mod tests;
