//! The app's captures (MAX-172): the session backup it starts and switches, the past
//! session it restores at startup, the recordings the user starts, and the session browser.
//! `capture::Recorder` writes the files
use std::{
    io,
    ops::Range,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use jiff::Timestamp;

use super::App;
use crate::{
    app::{
        LineMode,
        types::{FlashOrigin, LogEntry},
    },
    capture::{
        CaptureDevice, CaptureFormat, CaptureSource, CommentsSave, PruneReport, RESTORE_RAW_TAIL,
        RecordingWriter, Session, Stream, TerminalSize, TimedChunk, clean_session_name,
        find_last_session, group_separator, prune_sessions, read_tail_bytes, read_times,
        restore_separator, session_name_notice, tail_lines_len, tail_start, timed_chunks,
        timed_ranges,
    },
    commands::{
        Origin,
        report::{Note, Report},
    },
    comments::{self, Comment},
    configs::{Mode, settings::RestoreMode},
    event::{Cause, Event},
    notification::ToastLevel,
    overlays::{ErrorDialog, FilePathDialog, Overlay, SessionBrowser},
    paths::expand_home,
};

/// The most kept while the restore dialog asks: past it, the dialog closes without a restore
const HELD_RX_MAX: usize = 4 << 20;
/// How long the last session may take to be found and read before the restore is given up, so
/// what comes in shows: a disk that doesn't answer never hides it (MAX-321)
const RESTORE_WAIT: Duration = Duration::from_secs(3);
/// What a group replay reads for each line line mode holds and each row terminal mode keeps:
/// past that it would be dropped anyway, so a big group costs no more than a small one (MAX-202).
/// Terminal mode's share is also capped at what the RX stream keeps, which it is fed from
/// (MAX-320)
const GROUP_LINE_BYTES: u64 = 256;
const GROUP_TERMINAL_BYTES_PER_ROW: u64 = 512;
/// Within those, the lines read for each line line mode holds and each row terminal mode keeps:
/// a line makes at least a row, but a full-screen program redraws rows in place, so terminal
/// mode gets twice its rows in lines (MAX-272)
const GROUP_TERMINAL_LINES_PER_ROW: usize = 2;
/// The most a group load feeds at once, so a slice ends soon after its time is up (MAX-272)
const GROUP_PIECE: usize = 64 * 1024;
/// A loop turn's share of a group load, a frame drawn between two (MAX-272)
const GROUP_SLICE: Duration = Duration::from_millis(25);
/// A byte fed to terminal mode costs about this many fed to line mode (measured MAX-272: 51 MB
/// in 1.05 s against 107 MB in 0.24 s), for the gauge and the time left
const TERMINAL_WEIGHT: u64 = 8;

impl App {
    /// Starts the session backup in `dir` when `sessions.enabled` is on. Without it, a toast
    /// says so and the app runs on (MAX-147)
    pub fn start_session(&mut self, dir: Option<PathBuf>) {
        // the session it replaces keeps its comments (MAX-304)
        self.save_comments(CommentsSave::Last);
        // the browser lists the past sessions even with the backup off
        self.sessions_dir.clone_from(&dir);
        let sessions = &self.settings.sessions;
        if !sessions.enabled {
            return;
        }
        self.session_checked = 0;
        let device = self.session_device();
        let text = self.capture_format();
        let result = match dir {
            Some(dir) => self.recorder.start_session(&dir, &device, &text),
            None => Err(std::io::Error::other("no cache folder")),
        };
        match result {
            // the oldest sessions past the limits removed, at least the new one kept (MAX-202)
            Ok(()) => self.prune_sessions(),
            Err(err) => {
                let error = err.to_string();
                self.emit(Event::BackupOff { error });
            }
        }
    }

    /// The sessions past `sessions` limits removed on a thread, the running one kept, so a slow
    /// file system never holds a start (MAX-320). One prune at a time: one asked meanwhile runs
    /// once it's done, for the session running then
    fn prune_sessions(&mut self) {
        // the last session to restore read first: a prune could remove it (MAX-148)
        if let Some(restoring) = &mut self.restoring {
            restoring.prune = true;
            return;
        }
        if let Some(pruning) = &mut self.pruning {
            pruning.again = true;
            return;
        }
        let (Some(dir), Some(stem)) = (self.sessions_dir.clone(), self.recorder.session_stem())
        else {
            return;
        };
        let limits = self.settings.sessions.limits();
        let (sender, done) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(prune_sessions(&dir, limits, &stem));
        });
        self.pruning = Some(Pruning { done, again: false });
    }

    /// The prune done, a toast saying what it removed: true when it is (MAX-320)
    pub fn poll_pruning(&mut self) -> bool {
        let Some(pruning) = &self.pruning else {
            return false;
        };
        let report = match pruning.done.try_recv() {
            Ok(report) => report.ok(),
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => None,
        };
        let again = pruning.again;
        self.pruning = None;
        if let Some(report) = report.filter(|report| report.removed > 0) {
            self.emit(Event::SessionsPruned {
                removed: report.removed,
                up_to: report.newest_day(),
                size: report.size,
            });
        }
        if again {
            self.prune_sessions();
        }
        true
    }

    /// Waits for the prunes running, for the tests (MAX-320)
    #[cfg(test)]
    pub fn wait_pruning(&mut self) {
        while self.pruning.is_some() {
            self.poll_pruning();
        }
    }

    /// The session folder kept within `sessions.max_size` while a session runs (MAX-317): an
    /// eighth of the size written (1 MiB to 64 MiB) and the older sessions are pruned as at a
    /// start; once the running one alone is past the size, a new one starts on the same link,
    /// as a device's new line settings start one, and the one it ends is pruned then as any
    /// other. Without a size limit, one session can't fill anything `keep` counts
    pub fn keep_sessions_in_size(&mut self) {
        let limits = self.settings.sessions.limits();
        let (Some(max), Some(size)) = (limits.max_size, self.recorder.session_size()) else {
            return;
        };
        let step = (max / 8).clamp(1 << 20, 64 << 20);
        if size < self.session_checked + step {
            return;
        }
        self.session_checked = size;
        if size > max {
            self.emit(Event::SessionRolled { size });
            self.save_comments(CommentsSave::Last);
            // ended first, its lock with it: the new one's start prunes it when it must
            drop(self.recorder.take_session());
            self.restart_session();
            return;
        }
        self.prune_sessions();
    }

    /// The comments written to the session backup's file when they changed, as `when` says
    /// (MAX-304). A failed write is tried again on the next change: the comments stay in the app
    pub fn save_comments(&mut self, when: CommentsSave) {
        let _ = self.recorder.save_session_comments(&self.comments, when);
    }

    /// The session folder, for a link that keeps no backup of its own (a replay): the browser
    /// and `search-sessions` read it (MAX-221)
    pub fn set_sessions_dir(&mut self, dir: Option<PathBuf>) {
        self.sessions_dir = dir;
    }

    /// The session folder the browser reads, none without one (MAX-306)
    pub fn sessions_dir(&self) -> Option<&std::path::Path> {
        self.sessions_dir.as_deref()
    }

    /// A new session backup: for the device switched to, after its restore (MAX-12, MAX-187),
    /// and for new line settings on the same port (MAX-173)
    pub fn restart_session(&mut self) {
        self.start_session(self.sessions_dir.clone());
    }

    /// `--restore` / `--no-restore`, kept for the devices switched to (MAX-187)
    pub fn set_restore_flag(&mut self, restore: Option<bool>) {
        self.restore_flag = restore;
    }

    /// `--headless` (MAX-293): a client's `quit` runs, without the popup that confirms it
    pub fn set_headless(&mut self) {
        self.headless = true;
    }

    pub fn is_headless(&self) -> bool {
        self.headless
    }

    /// The device switched to starts as at start on it (MAX-187): a clean screen, its last
    /// session restored, then its own session backup
    pub fn switch_session(&mut self) {
        // another board's crashes aren't this one's (MAX-220)
        for trigger in &mut self.triggers {
            trigger.reset_hits();
        }
        self.recorder.end_line(self.settings.encoding);
        // before the screen's clear takes them: the next ones are the new device's
        self.save_comments(CommentsSave::Last);
        self.clear_screen();
        self.restored_session = None;
        let dir = self.sessions_dir.clone();
        self.restore_last_session(dir.as_deref(), self.restore_flag);
        self.restart_session();
    }

    /// The session backup set aside while a replay replaces the live link (MAX-166): out of the
    /// recorder, its files kept open and locked, so no pruning removes it, and nothing recorded
    /// until `resume_session`
    pub fn pause_session(&mut self) -> Option<RecordingWriter> {
        self.recorder.take_session()
    }

    /// The running session named, or its name taken away when `name` leaves nothing: the live
    /// link's, paused while a replay runs. Its recording holds the meta, so it writes it, and a
    /// later write keeps the name (MAX-213). With what to say; why not else
    pub fn name_session(&mut self, name: &str) -> Result<Note, String> {
        let Some(session) = self.live_session_mut() else {
            return Err("no session running".to_string());
        };
        let name = clean_session_name(name);
        (session.set_name(name.clone())).map_err(|err| err.to_string())?;
        let notice = session_name_notice(name.as_deref());
        Ok(Note::new(ToastLevel::Success, notice))
    }

    /// The live link's session backup: the recorder's, or the one paused while a replay runs
    pub fn live_session_mut(&mut self) -> Option<&mut RecordingWriter> {
        let paused = (self.replay.as_mut())
            .and_then(|run| run.replaced.as_deref_mut())
            .and_then(|replaced| replaced.session.as_mut());
        self.recorder.session_mut().or(paused)
    }

    /// The session backup `pause_session` set aside records again, the live link back
    pub fn resume_session(&mut self, session: Option<RecordingWriter>) {
        self.recorder.set_session(session);
    }

    /// The captures follow the device, so their meta stays true (MAX-173): a new session backup
    /// when the line settings or the encoding changed since it started; when the recording's
    /// source changed (another address too), a full recording stops, a text recording gets a
    /// marker line. The session's address is `opened`'s: a new port gets its session once it
    /// is open. Their metas say the terminal grid's size (MAX-178) and the profile stack
    /// (MAX-240). Run before the received
    /// bytes are recorded, and on each tick for a change with nothing received after it
    pub fn follow_device(&mut self) {
        let changed =
            (self.recorder.source()).is_some_and(|source| !self.is_current_source(source));
        match self.recorder.recording().filter(|_| changed) {
            Some(Stream::Full) => {
                self.recorder.stop();
                self.emit(Event::RecordingStopped { cause: None });
            }
            Some(Stream::Text) => {
                let source = self.capture_source();
                let marker = source.marker(self.settings.encoding);
                self.recorder.mark_device(&marker, source);
            }
            None => {}
        }

        let config = self.link.config();
        let changed = self.recorder.session_device().is_some_and(|device| {
            device.address == config.address && !device.same_setup(config, self.settings.encoding)
        });
        if changed {
            // ended first: a new one that fails to start leaves none, not the stale one
            drop(self.recorder.take_session());
            self.restart_session();
        }

        let (rows, cols) = self.terminal_mode.get_vt100_size();
        self.recorder.set_terminal_size(TerminalSize { rows, cols });
        // the stack laid now: the last one of a session is its meta's (MAX-240)
        self.recorder.set_profiles(&self.profiles);
    }

    /// What a recording started now records: the link's address and device, a replay's device
    /// the one its meta gave, if any (MAX-173)
    fn capture_source(&self) -> CaptureSource {
        let device = if self.link_kind().keeps_sessions() {
            Some(self.session_device())
        } else {
            self.replay_device().cloned()
        };
        CaptureSource {
            address: self.link.config().address.clone(),
            device,
        }
    }

    /// Whether the link still gives what `source` says: the same address, and for a live link
    /// the same line settings and encoding (a replay's device comes from its file)
    fn is_current_source(&self, source: &CaptureSource) -> bool {
        let config = self.link.config();
        let same_setup = |device: &CaptureDevice| {
            !self.link_kind().keeps_sessions() || device.same_setup(config, self.settings.encoding)
        };
        source.address == config.address && source.device.as_ref().is_none_or(same_setup)
    }

    /// How a session's or a full recording's text is written: as the capture settings say when
    /// it starts, reloads aside
    fn capture_format(&self) -> CaptureFormat {
        let capture = &self.settings.capture;
        CaptureFormat {
            timestamp: capture
                .timestamp
                .then(|| self.settings.timestamp_format.clone()),
            tx_mark: capture.record_tx.then(|| capture.tx_mark.clone()),
        }
    }

    /// What this session runs on, for its backup and to find a past one to restore
    fn session_device(&self) -> CaptureDevice {
        CaptureDevice::new(self.link.config(), self.settings.encoding)
    }

    /// Restores the last session on this device found in `dir` when `restore` (`--restore` /
    /// `--no-restore`) or else `sessions.restore` says so, with a toast either way. With `ask`,
    /// a dialog asks first. The session is found and read on a thread, so a slow file system
    /// never holds a start (MAX-321); what is received meanwhile, and while the dialog asks,
    /// waits so it shows after it. To call before `start_session`, whose pruning waits for it
    /// (MAX-148)
    pub fn restore_last_session(&mut self, dir: Option<&Path>, restore: Option<bool>) {
        let sessions = &self.settings.sessions;
        let mode = match restore {
            Some(true) => RestoreMode::Always,
            Some(false) => RestoreMode::Never,
            None => sessions.restore,
        };
        let Some(dir) = dir.filter(|_| mode != RestoreMode::Never) else {
            return;
        };
        let (dir, device, max_age) = (dir.to_path_buf(), self.session_device(), sessions.max_age());
        // with `ask`, read once the answer is yes
        let ask = mode == RestoreMode::Ask;
        let (sender, found) = mpsc::channel();
        thread::spawn(move || {
            let found = find_last_session(&dir, &device, max_age).map(|session| {
                let read = (!ask).then(|| read_restore(&session));
                (session, read)
            });
            let _ = sender.send(found);
        });
        self.held_rx = Some(Vec::new());
        self.restoring = Some(Restoring {
            found,
            started: Instant::now(),
            prune: false,
        });
        // the tests restore at once; `restore_never_holds_the_start` the wait
        #[cfg(test)]
        while self.restoring.is_some() {
            self.poll_restore();
        }
    }

    /// The last session found, and read when no dialog asks: restored, or asked about; what
    /// came in meanwhile after it. A prune asked meanwhile runs then. True when it's done
    /// (MAX-321)
    pub fn poll_restore(&mut self) -> bool {
        let Some(restoring) = &self.restoring else {
            return false;
        };
        let found = match restoring.found.try_recv() {
            Ok(found) => found,
            Err(TryRecvError::Empty) if restoring.started.elapsed() < RESTORE_WAIT => return false,
            // too long: its thread left behind
            Err(TryRecvError::Empty) => {
                let error = "the disk didn't answer".to_string();
                self.emit(Event::RestoreFailed { error });
                None
            }
            // the thread gone: nothing to restore
            Err(TryRecvError::Disconnected) => None,
        };
        let prune = (self.restoring.take()).is_some_and(|restoring| restoring.prune);
        match found {
            Some((session, None)) => {
                self.open_overlay(Overlay::RestoreSession(Box::new(session)));
            }
            Some((session, Some(read))) => {
                let restored = read.and_then(|read| self.apply_restore(&session, read));
                self.report_restore(&session, restored);
                self.release_held_rx();
            }
            None => self.release_held_rx(),
        }
        if prune {
            self.prune_sessions();
        }
        true
    }

    /// Keeps `chunk` while the restore dialog is open, so the restored data comes before it.
    /// When the dialog was replaced by another popup, or too much came in, what was kept is
    /// fed without a restore, then `chunk` is not kept
    pub fn hold_rx(&mut self, chunk: &[u8]) -> bool {
        let Some(held) = &mut self.held_rx else {
            return false;
        };
        // the session still being found and read (MAX-321), or the dialog asking
        let reading = self.restoring.is_some();
        let waiting = reading || matches!(self.overlay, Some(Overlay::RestoreSession(_)));
        if waiting && held.len() + chunk.len() <= HELD_RX_MAX {
            held.extend_from_slice(chunk);
            return true;
        }
        if waiting {
            match reading {
                // its thread left behind: no restore comes
                true => self.restoring = None,
                false => self.close_overlay(),
            }
            self.emit(Event::RestoreOverflowed);
        }
        self.release_held_rx();
        false
    }

    pub fn release_held_rx(&mut self) {
        if let Some(held) = self.held_rx.take() {
            self.feed(&held, false);
        }
    }

    /// The answer of the restore dialog: the session first when `yes`, then what came in
    pub fn answer_restore(&mut self, session: &Session, yes: bool) {
        if yes {
            self.restore_now(session);
        }
        self.release_held_rx();
    }

    fn restore_now(&mut self, session: &Session) {
        let restored = self.restore_session(session);
        self.report_restore(session, restored);
    }

    /// A restore's toast, and the session marked as the one restored when it was
    fn report_restore(&mut self, session: &Session, restored: std::io::Result<()>) {
        match restored {
            Ok(()) => {
                self.restored_session = Some(session.stem.clone());
                let span = session.time_span();
                self.emit(Event::SessionRestored { span });
            }
            Err(err) => {
                let error = err.to_string();
                self.emit(Event::RestoreFailed { error });
            }
        }
    }

    /// Puts a past session in the history of both modes, before any live data (MAX-148): the
    /// end of its raw bytes, cut into lines in line mode as they were live (MAX-175) and
    /// through the terminal at the grid size the session ended on, when its meta says it
    /// (MAX-178), then a separator where the live data starts. A session is its raw bytes and
    /// its meta; its text is for people to read, never read back (MAX-172). Not recorded nor
    /// counted: the new session starts empty
    pub fn restore_session(&mut self, session: &Session) -> std::io::Result<()> {
        let read = read_restore(session)?;
        self.apply_restore(session, read)
    }

    /// `restore_session` on the part of the session read already (MAX-321)
    fn apply_restore(&mut self, session: &Session, read: RestoreRead) -> std::io::Result<()> {
        let RestoreRead {
            start,
            raw,
            times,
            comments,
        } = read;
        let Some(meta) = &session.meta else {
            return Err(std::io::Error::other("not a complete session"));
        };
        let chunks = timed_chunks(start, &raw, &times);
        let separator = restore_separator(session);
        let first = self.push_restored(&chunks);

        let (add_lf, encoding) = (self.settings.add_lf, self.settings.encoding);
        self.line_mode.restore_rx(add_lf, encoding, first, &chunks);
        // like a `clear`, the separator on the top row (MAX-176)
        self.line_mode.clear_view();
        let separator_line = LogEntry::restored(separator.clone(), None);
        self.line_mode.restore_entries([separator_line]);
        self.restore_terminal(meta.terminal, (first, &chunks), &separator);
        let read = start..start + raw.len() as u64;
        self.place_comments(comments, read, first);
        Ok(())
    }

    /// The comments a session saved in its file at `path` on the part of its `.raw` read back,
    /// `raw` (MAX-304), on the same bytes in the stream, where that part starts at `rx_start`:
    /// they show as they did, with new ids, each once its byte is received (a replay's come
    /// with their bytes). The new session doesn't write them: those bytes aren't its own
    fn load_comments(&mut self, path: Option<&Path>, raw: Range<u64>, rx_start: u64) {
        if let Some(path) = path {
            self.place_comments(comments::read_file(path), raw, rx_start);
        }
    }

    /// `load_comments` on comments read already: a group load's reader read them (MAX-320)
    fn place_comments(&mut self, comments: Vec<Comment>, raw: Range<u64>, rx_start: u64) {
        for mut comment in comments {
            if raw.contains(&comment.anchor) {
                comment.anchor = rx_start + (comment.anchor - raw.start);
                self.comments.wait(comment);
            }
        }
        self.comments.arrive(self.rx_bytes.end());
        self.comments.drop_before(self.rx_bytes.start());
    }

    /// The comments of the session a replay plays (MAX-304), from its `.raw`'s side file: it
    /// plays the `.raw` from its start on a fresh stream, so the two count alike. A recording
    /// that isn't a session has none
    pub fn load_replay_comments(&mut self, raw_path: &Path) {
        let path = raw_path.with_extension("comments");
        let path = Some(path.as_path()).filter(|path| path.is_file());
        self.load_comments(path, 0..u64::MAX, self.rx_bytes.start());
    }

    /// A restore's chunks into the RX stream once, for both modes (MAX-304), each at its time
    /// when known; returns the first one's offset, the others following it
    fn push_restored(&mut self, chunks: &[TimedChunk]) -> u64 {
        let first = self.rx_bytes.end();
        for chunk in chunks {
            let time = chunk.time.unwrap_or_else(Timestamp::now);
            self.rx_bytes.push_at(chunk.bytes, time);
        }
        first
    }

    /// A past session's chunks through the terminal, then `separator`, at the size the session
    /// ended on when it is known. The view's size applies once the UI is up, by the dimension
    /// mode. The chunks are in the RX stream from offset `first` on
    fn restore_terminal(
        &mut self,
        size: Option<TerminalSize>,
        (first, chunks): (u64, &[TimedChunk]),
        separator: &str,
    ) {
        if let Some(size) = size {
            self.terminal_mode.set_vt100_size(size.rows, size.cols);
        }
        let settings = &self.settings;
        // add CR / add LF as live, through all the chunks (MAX-181)
        let newlines = (settings.add_cr, settings.add_lf);
        let (encoding, trace) = (settings.encoding, settings.terminal_mode.byte_trace);
        // its markers come back with its bytes (MAX-253)
        self.sync_unhandled();
        let at = (&self.rx_bytes, first);
        (self.terminal_mode).restore(at, encoding, chunks, separator, newlines, trace);
    }

    /// Loads a group of sessions, oldest first, for a replay (MAX-202): the end of the group that
    /// line mode can hold on a new history of `lines`, then the end that terminal mode can, with
    /// a separator after each session. Only that is read, however big the group. One mode after
    /// the other: fed in turns, they fragment the heap, as measured in MAX-214. A toast says what
    /// doesn't fit. All at once, for the tests: the app loads it a slice a loop turn
    /// (`load_group_slice`, MAX-272)
    #[cfg(test)]
    pub fn load_group(&mut self, sessions: &[Session], lines: usize) {
        let mut load = self.start_group_load(sessions.to_vec(), lines);
        let later = Instant::now() + Duration::from_secs(3600);
        while !self.step_group_load(&mut load, later) {}
        self.end_group_load(&load);
    }

    /// The group load running, the loading popup's (MAX-272)
    pub fn group_load(&self) -> Option<&GroupLoad> {
        self.replay.as_ref()?.loading.as_deref()
    }

    /// A loop turn's slice of the group being loaded (MAX-272): true when it fed some. Its end
    /// closes the loading popup and says what was loaded
    pub fn load_group_slice(&mut self, now: Instant) -> bool {
        let Some(mut load) = self.replay.as_mut().and_then(|run| run.loading.take()) else {
            return false;
        };
        if !self.step_group_load(&mut load, now + GROUP_SLICE) {
            if let Some(run) = &mut self.replay {
                run.loading = Some(load);
            }
            return true;
        }
        if matches!(self.overlay, Some(Overlay::Loading)) {
            self.close_overlay();
        }
        self.end_group_load(&load);
        true
    }

    /// A group load on a new line mode history of `lines`, its files read by a thread of its
    /// own, so a slow file system never holds the loop (MAX-320): nothing read yet (MAX-272)
    pub fn start_group_load(&mut self, sessions: Vec<Session>, lines: usize) -> GroupLoad {
        let send_history = self.settings.line_mode.send_history_size;
        self.line_mode = LineMode::new(lines, send_history);
        let rows = self.settings.terminal_mode.history_size;
        // terminal mode's part is taken back from the stream: all of it must still be there
        let terminal_bytes =
            (rows as u64 * GROUP_TERMINAL_BYTES_PER_ROW).min(self.rx_bytes.capacity() as u64);
        // no room between the two: the reader reads one session ahead of the feeding
        let (sender, parts) = mpsc::sync_channel(0);
        let read = sessions.clone();
        thread::spawn(move || read_group(read, (lines, rows, terminal_bytes), sender));
        GroupLoad {
            in_stream: vec![None; sessions.len()],
            sessions,
            lines,
            parts,
            counted: false,
            line_tail: Vec::new(),
            terminal_tail: Vec::new(),
            stream_tail: Vec::new(),
            phase: Mode::Line,
            next: 0,
            feeding: None,
            ends: Vec::new(),
            done: 0,
            total: 0,
            started: Instant::now(),
            last_separator: None,
        }
    }

    /// Feeds `load` piece by piece until `until`, waiting for its reader within that time only:
    /// true once it is all loaded (MAX-272, MAX-320). The line part's sessions come from the
    /// reader, then terminal mode's part from the RX stream
    pub fn step_group_load(&mut self, load: &mut GroupLoad, until: Instant) -> bool {
        loop {
            if load.feeding.is_none() {
                if load.counted && load.phase == Mode::Line && load.next == load.stream_tail.len() {
                    load.phase = Mode::Terminal;
                    load.next = 0;
                }
                if load.phase == Mode::Terminal {
                    let Some(&(index, take)) = load.terminal_tail.get(load.next) else {
                        return true;
                    };
                    load.next += 1;
                    self.open_terminal_session(load, index, take);
                    continue;
                }
                let wait = until.saturating_duration_since(Instant::now());
                match load.parts.recv_timeout(wait) {
                    Ok(GroupRead::Tails { line, terminal }) => load.count(line, terminal),
                    Ok(GroupRead::Part(part)) => self.open_group_session(load, part),
                    Err(RecvTimeoutError::Timeout) => return false,
                    // the reader read the whole group
                    Err(RecvTimeoutError::Disconnected) => return true,
                }
                continue;
            }
            self.feed_group_piece(load);
            if Instant::now() >= until {
                return false;
            }
        }
    }

    /// The next session of the line part, as the reader read it: its bytes pushed in the RX
    /// stream for both modes, line mode fed its own end of them. One that couldn't be read is
    /// passed
    fn open_group_session(&mut self, load: &mut GroupLoad, part: SessionPart) {
        load.next += 1;
        let SessionPart {
            index,
            take,
            read,
            times,
            comments,
        } = part;
        let Some((start, raw)) = read else {
            load.done += take;
            return;
        };
        let chunks = timed_ranges(start, raw.len(), &times);
        let read = start..start + raw.len() as u64;
        // its comments come with those bytes (MAX-304)
        if let Some(comments) = comments {
            self.place_comments(comments, read.clone(), self.rx_bytes.end());
        }
        load.in_stream[index] = Some(InStream {
            rx_start: self.rx_bytes.end(),
            raw: read,
            times,
        });
        let line_from = (load.line_tail.iter())
            .find(|&&(line, _)| line == index)
            .map(|&(_, line_take)| (tail_start(start, &raw, line_take) - start) as usize);
        load.feeding = Some(Feeding {
            session: index,
            take,
            done_before: load.done,
            raw,
            chunks,
            chunk: 0,
            at: 0,
            line_from,
            rx_at: None,
        });
    }

    /// The next session of terminal mode's part: its last `take` bytes taken back from the RX
    /// stream, where the line part pushed them, cut after a line end as a read from the file is
    /// (MAX-320). One the line part couldn't read is passed
    fn open_terminal_session(&mut self, load: &mut GroupLoad, index: usize, take: u64) {
        let Some(InStream {
            rx_start,
            raw: pushed,
            times,
        }) = &load.in_stream[index]
        else {
            load.done += take;
            return;
        };
        let session = &load.sessions[index];
        if let Some(size) = session.meta.as_ref().and_then(|meta| meta.terminal) {
            self.terminal_mode.set_vt100_size(size.rows, size.cols);
        }
        // its markers come back with its bytes (MAX-253)
        self.sync_unhandled();
        let rx_of = |offset: u64| rx_start + (offset - pushed.start);
        let cut = pushed.end.saturating_sub(take).max(pushed.start);
        let mut raw = self.rx_bytes.bytes(rx_of(cut)..rx_of(pushed.end));
        let mut start = cut;
        // a cut inside what the line part pushed starts after its next line end
        if cut > pushed.start {
            let first_line = memchr::memchr(b'\n', &raw).map_or(raw.len(), |i| i + 1);
            raw.drain(..first_line);
            start += first_line as u64;
        }
        load.feeding = Some(Feeding {
            session: index,
            take,
            done_before: load.done,
            chunks: timed_ranges(start, raw.len(), times),
            raw,
            chunk: 0,
            at: 0,
            line_from: None,
            rx_at: Some(rx_of(start)),
        });
    }

    /// A piece of the session being fed, at most `GROUP_PIECE` bytes, its end once fed whole
    fn feed_group_piece(&mut self, load: &mut GroupLoad) {
        let Some(feeding) = &mut load.feeding else {
            return;
        };
        if let Some((range, time)) = feeding.chunks.get(feeding.chunk) {
            let from = feeding.at.max(range.start);
            let to = range.end.min(from + GROUP_PIECE);
            let chunk = TimedChunk {
                bytes: &feeding.raw[from..to],
                time: *time,
            };
            let settings = &self.settings;
            let (add_cr, add_lf, encoding) = (settings.add_cr, settings.add_lf, settings.encoding);
            let time = chunk.time.unwrap_or_else(Timestamp::now);
            if let Some(rx_at) = feeding.rx_at {
                // terminal mode's part: in the stream already
                let offset = rx_at + from as u64;
                // the trace of bytes the stream dropped already (a group bigger than it)
                // would point at nothing
                let trace = settings.terminal_mode.byte_trace && offset >= self.rx_bytes.start();
                let at = (&self.rx_bytes, offset);
                // add CR / add LF as live, through all the chunks (MAX-181)
                (self.terminal_mode).feed_restored(at, encoding, &chunk, (add_cr, add_lf), trace);
            } else {
                let offset = self.rx_bytes.push_at(chunk.bytes, time);
                // line mode's part of the piece, when it has one: the end of the bytes read
                if let Some(skip) = (feeding.line_from)
                    .filter(|&line_from| line_from < to)
                    .map(|line_from| line_from.saturating_sub(from))
                {
                    let line_chunk = TimedChunk {
                        bytes: &chunk.bytes[skip..],
                        ..chunk
                    };
                    let line_offset = offset + skip as u64;
                    (self.line_mode).feed_restored_rx(add_lf, encoding, &line_chunk, line_offset);
                }
            }
            // the comments of the bytes pushed, as `feed` does (MAX-304)
            self.comments.arrive(self.rx_bytes.end());
            self.comments.drop_before(self.rx_bytes.start());
            feeding.at = to;
            if to == range.end {
                feeding.chunk += 1;
            }
            load.done = feeding.done_before + to as u64;
            if feeding.chunk < feeding.chunks.len() {
                return;
            }
        }

        // the session's end
        let (index, line_fed) = (feeding.session, feeding.line_from.is_some());
        load.done = feeding.done_before + feeding.take;
        let separator = load.separator(index);
        if load.phase == Mode::Terminal {
            self.terminal_mode.end_restore(&separator);
        } else if line_fed {
            self.line_mode.end_restored_rx(self.settings.encoding);
            let separator = LogEntry::restored(separator, None);
            self.line_mode.restore_entries([separator]);
            (load.ends).push(self.line_mode.history().len() + self.line_mode.dropped_lines());
        }
        load.feeding = None;
    }

    /// A group loaded: its end in view, and a toast saying what didn't fit (MAX-202)
    pub fn end_group_load(&mut self, load: &GroupLoad) {
        let dropped = self.line_mode.dropped_lines();
        let (sessions, ends) = (&load.sessions, &load.ends);
        let rows = self.settings.terminal_mode.history_size;
        let loaded = Event::GroupLoaded {
            sessions: sessions.len(),
            unreadable: load.line_tail.len() - ends.len(),
            kept: ends.iter().filter(|&&end| end > dropped).count(),
            lines: load.lines,
            line_cut: dropped > 0 || tail_is_cut(sessions, &load.line_tail),
            terminal_rows: rows,
            terminal_cut: rows < ends.last().copied().unwrap_or(0)
                || tail_is_cut(sessions, &load.terminal_tail),
        };
        self.terminal_mode.show_restored_end();
        // a hit replay's last line, the hit's, flashes above its separator (MAX-221)
        if load.ends_on_hit() {
            let line = match self.settings.mode {
                Mode::Terminal => self.terminal_mode.line_above_separator(),
                Mode::Line => self.line_mode.history().len().checked_sub(2),
            };
            if let Some(line) = line {
                self.flash_line(line, FlashOrigin::Hit);
            }
        }

        self.emit(loaded);
    }

    /// Stops the recording, or opens the recording dialog on the mode's stream when none runs
    /// (MAX-175: one recording at a time, the dialog picks text or full)
    pub fn toggle_recording(&mut self) -> Option<Note> {
        match self.recorder.recording() {
            Some(stream) => {
                self.recorder.stop();
                Some(Note::info(format!("Stopped recording {}", stream.as_str())))
            }
            None => {
                self.open_capture_dialog(self.mode_stream());
                None
            }
        }
    }

    /// The recording started or stopped by `origin` published (MAX-288), `before` the one
    /// running before its action: nothing when it didn't change (a start refused, the dialog
    /// opened)
    pub fn publish_recording(&mut self, origin: &Origin, before: Option<Stream>) {
        let after = self.recording();
        if after == before {
            return;
        }
        if before.is_some() {
            let cause = Some(Cause::from(origin));
            self.emit(Event::RecordingStopped { cause });
        }
        if let Some(stream) = after {
            let (stream, cause) = (stream.as_str(), Cause::from(origin));
            self.emit(Event::RecordingStarted { stream, cause });
        }
    }

    /// The dialog on `stream`, the name made from `[capture]` now
    fn open_capture_dialog(&mut self, stream: Stream) {
        let capture = &self.settings.capture;
        let path = capture
            .path_for(&capture.name)
            .to_string_lossy()
            .into_owned();
        let mut dialog = FilePathDialog::new(stream, path);
        if self.recorder.has_session() {
            dialog = dialog.with_session_backup();
        }
        self.open_overlay(Overlay::FilePath(dialog));
    }

    /// The stream the recording dialog starts on in each mode: text in line mode, full in terminal
    /// mode
    fn mode_stream(&self) -> Stream {
        match self.settings.mode {
            Mode::Line => Stream::Text,
            Mode::Terminal => Stream::Full,
        }
    }

    /// The receiver's answers during a protocol transfer (MAX-162): kept by the raw streams,
    /// not text lines
    pub fn record_protocol_rx(&mut self, bytes: &[u8]) {
        self.recorder.record_raw_rx(bytes);
    }

    /// Records what was sent to the text streams, in line mode only: in terminal mode the keys
    /// go one by one and the remote echoes them, so the received text has them (MAX-147)
    pub fn record_tx(&mut self, bytes: &[u8]) {
        let settings = &self.settings;
        if settings.mode != Mode::Line {
            return;
        }
        let capture = &settings.capture;
        let timestamp_format = capture
            .timestamp
            .then_some(settings.timestamp_format.as_str());
        // the session backup records them as it started, whatever `record_tx` is now (MAX-148)
        let mark = capture.record_tx.then_some(capture.tx_mark.as_str());
        self.recorder
            .record_tx(settings.encoding, timestamp_format, mark, bytes);
    }

    /// Starts recording `stream` under the name `path`, as the recording dialog asked
    /// (MAX-175): text to `<path>.log`, a full recording to the folder `<path>`. A full one
    /// gets a meta file when its device is known, so its replay decodes and shows its line
    /// settings as a session's does: the live link's, or while replaying the replayed
    /// session's (a plain file's isn't). A failure opens the error popup
    pub fn start_capture(&mut self, path: &Path, stream: Stream, include_session: bool) -> Report {
        let path = expand_home(path);
        match stream {
            Stream::Text => {
                let mut file = path.into_os_string();
                file.push(Stream::Text.suffix());
                self.start_text_capture(Path::new(&file), include_session)
            }
            Stream::Full => {
                let source = self.capture_source();
                let text = self.capture_format();
                let result = (self.recorder).start_full(&path, include_session, source, &text);
                self.report_capture_start(result, stream)
            }
        }
    }

    /// Starts the text recording in the file `file` as it's named, as minicom's `-C` does
    /// (MAX-181)
    pub fn start_text_capture(&mut self, file: &Path, include_session: bool) -> Report {
        let file = expand_home(file);
        let source = self.capture_source();
        let result = (self.recorder).start_text(&file, include_session, source);
        self.report_capture_start(result, Stream::Text)
    }

    /// A recording started, or its failure shown in the error popup
    fn report_capture_start(&mut self, result: std::io::Result<()>, stream: Stream) -> Report {
        match result {
            Ok(()) => {
                let started = format!("Started recording {}", stream.as_str());
                Report::from(Note::new(ToastLevel::Success, started))
            }
            Err(e) => {
                let message = format!("Could not open file for writing: {e}");
                self.open_overlay(Overlay::Error(
                    ErrorDialog::new("Capture Failed", "Could not open file for writing")
                        .with_details(e),
                ));
                Report::shown(message)
            }
        }
    }

    /// The `.raw` of this maxicom's session backup: the live link's, or the one a replay
    /// paused while it runs, then with `true` (MAX-283)
    pub fn session_backup(&self) -> Option<(&Path, bool)> {
        if let Some(raw) = self.recorder.session_raw() {
            return Some((raw, false));
        }
        let paused = self.replaced_link()?.session.as_ref()?;
        Some((paused.raw_path(), true))
    }

    /// The session browser on the session folder, the session restored into the history marked
    /// (MAX-148, MAX-202)
    pub fn open_session_browser(&mut self) -> Option<Note> {
        let Some(dir) = self.sessions_dir.clone() else {
            return Some(Note::warn("No session folder"));
        };
        let max_size = self.settings.sessions.limits().max_size;
        let backup = self.session_backup();
        let live_raw = backup.map(|(raw, _)| raw.to_path_buf());
        let paused_raw = backup
            .filter(|&(_, paused)| paused)
            .map(|(raw, _)| raw.to_path_buf());
        let mut browser = SessionBrowser::new(dir, self.restored_session.clone())
            .with_max_size(max_size)
            .with_group_by(self.settings.sessions.group_by.clone())
            .with_focus(live_raw.as_deref())
            .with_own_session(live_raw.as_deref())
            .with_link_colors(self.link_colors());
        if self.replays_over_live_link() {
            browser = browser.with_live(paused_raw);
        }
        self.open_overlay(Overlay::Sessions(Box::new(browser)));
        None
    }
}

/// The end of a group that fits in `lines` lines and `bytes` bytes, oldest first: each
/// session's index with how much of its `.raw` to read (MAX-202). Lines are counted by their
/// `\n`, backwards from the newest session, so short lines cost what the history holds and not
/// a byte budget (MAX-272); the byte budget still caps data with few line ends
fn group_tail(sessions: &[Session], lines: usize, bytes: u64) -> Vec<(usize, u64)> {
    let (mut lines_left, mut bytes_left) = (lines, bytes);
    let mut tail = Vec::new();
    for (index, session) in sessions.iter().enumerate().rev() {
        if lines_left == 0 || bytes_left == 0 {
            break;
        }
        // its separator is a line too, and one alone says nothing
        lines_left -= 1;
        if lines_left == 0 {
            break;
        }
        let max = session.raw_len.min(bytes_left);
        // one that can't be read is said unreadable when it's loaded
        let (take, seen) = (session.raw_path())
            .and_then(|path| tail_lines_len(path, session.raw_len, lines_left, max).ok())
            .unwrap_or((max, 0));
        bytes_left -= take;
        lines_left = lines_left.saturating_sub(seen);
        tail.push((index, take));
    }
    tail.reverse();
    tail
}

/// What a group load's reader sends (MAX-320): the ends of the group once counted, then each
/// session's part in the order the load feeds them
enum GroupRead {
    Tails {
        line: Vec<(usize, u64)>,
        terminal: Vec<(usize, u64)>,
    },
    Part(SessionPart),
}

/// A session's part of a group load, read by its reader: its `.raw` from where it starts,
/// none when it couldn't be read, the times of its chunks and its saved comments
struct SessionPart {
    index: usize,
    take: u64,
    read: Option<(u64, Vec<u8>)>,
    times: Vec<(u64, Timestamp)>,
    comments: Option<Vec<Comment>>,
}

/// A group load's file work, on a thread of its own (MAX-320): the ends of the group that line
/// mode's `lines` and terminal mode's `rows` (at most `terminal_bytes`) hold, counted, then each
/// session's part of both read once, in the order the load feeds them. It ends once the load is
/// gone, when a send fails
fn read_group(
    sessions: Vec<Session>,
    (lines, rows, terminal_bytes): (usize, usize, u64),
    parts: SyncSender<GroupRead>,
) {
    let line = group_tail(&sessions, lines, lines as u64 * GROUP_LINE_BYTES);
    let terminal = group_tail(
        &sessions,
        rows.saturating_mul(GROUP_TERMINAL_LINES_PER_ROW),
        terminal_bytes,
    );
    let order = widest_tail(&line, &terminal);
    if parts.send(GroupRead::Tails { line, terminal }).is_err() {
        return;
    }
    for (index, take) in order {
        let part = read_part(&sessions[index], index, take);
        if parts.send(GroupRead::Part(part)).is_err() {
            return;
        }
    }
}

/// The last `take` bytes of `session`, the times of their chunks and its comments
fn read_part(session: &Session, index: usize, take: u64) -> SessionPart {
    let read =
        (session.raw_path()).and_then(|path| read_tail_bytes(path, session.raw_len, take).ok());
    let times = (read.as_ref()).map_or_else(Vec::new, |(start, _)| session_times(session, *start));
    SessionPart {
        index,
        take,
        read,
        times,
        comments: session.comments_path().map(comments::read_file),
    }
}

/// Both tails' sessions in order, each with the most either reads: tails of the same group, so
/// one holds the other's bytes (MAX-304)
fn widest_tail(one: &[(usize, u64)], other: &[(usize, u64)]) -> Vec<(usize, u64)> {
    let mut widest: std::collections::BTreeMap<usize, u64> = one.iter().copied().collect();
    for &(index, take) in other {
        let most = widest.entry(index).or_default();
        *most = (*most).max(take);
    }
    widest.into_iter().collect()
}

/// Whether `tail` leaves out a session of `sessions`, or the start of its oldest
fn tail_is_cut(sessions: &[Session], tail: &[(usize, u64)]) -> bool {
    let whole_oldest = tail
        .first()
        .is_none_or(|&(oldest, take)| take == sessions[oldest].raw_len);
    tail.len() < sessions.len() || !whole_oldest
}

/// The last session being found and read on a thread (MAX-321): the session with what was read
/// of it (nothing yet when a dialog asks first), none when there's none to restore; given up
/// past `RESTORE_WAIT` from `started`; `prune` when a prune waits for it
pub struct Restoring {
    found: Receiver<Option<(Session, Option<std::io::Result<RestoreRead>>)>>,
    started: Instant,
    prune: bool,
}

/// What a restore reads of a session: the end of its `.raw` from `start`, the times of its
/// chunks and its saved comments
pub struct RestoreRead {
    start: u64,
    raw: Vec<u8>,
    times: Vec<(u64, Timestamp)>,
    comments: Vec<Comment>,
}

/// What `restore_session` reads, for a thread to read it: a session from `find_last_session`
/// has its `.raw` and meta. Without its times (a session before MAX-175, a crash), the lines
/// have none
fn read_restore(session: &Session) -> std::io::Result<RestoreRead> {
    let (Some(raw_path), Some(_)) = (session.raw_path(), &session.meta) else {
        return Err(std::io::Error::other("not a complete session"));
    };
    let (start, raw) = read_tail_bytes(raw_path, u64::MAX, RESTORE_RAW_TAIL)?;
    let times = (session.times_path())
        .and_then(|path| read_times(path, start).ok())
        .unwrap_or_default();
    let comments = session.comments_path().map(comments::read_file);
    Ok(RestoreRead {
        start,
        raw,
        times,
        comments: comments.unwrap_or_default(),
    })
}

/// The session folder being pruned on a thread of its own (MAX-320): what it removed once done;
/// `again` when another prune was asked meanwhile
pub struct Pruning {
    done: Receiver<io::Result<PruneReport>>,
    again: bool,
}

/// A group replay being loaded (MAX-272): line mode's part of the group, then terminal mode's,
/// a session at a time, each fed a piece at a time so the loop draws between slices. The line
/// part also puts in the RX stream what terminal mode reads (MAX-304), so it reads the sessions
/// of both parts, and terminal mode's part takes its bytes back from there. Its reader thread
/// counts the group's ends and reads the sessions, once (MAX-320)
pub struct GroupLoad {
    sessions: Vec<Session>,
    lines: usize,
    parts: Receiver<GroupRead>,
    /// The ends are counted: the tails below are known
    counted: bool,
    /// Each mode's end of the group: session index, bytes to read
    line_tail: Vec<(usize, u64)>,
    terminal_tail: Vec<(usize, u64)>,
    /// What the line part reads: both tails' sessions, each with the most either reads. It
    /// puts those bytes in the RX stream once for both modes, line mode fed its own end of
    /// them (MAX-304)
    stream_tail: Vec<(usize, u64)>,
    /// Where the line part pushed each session's bytes; by session index
    in_stream: Vec<Option<InStream>>,
    /// The mode whose part is being fed: line mode's, then terminal mode's
    phase: Mode,
    /// The next entry of the tail being loaded
    next: usize,
    feeding: Option<Feeding>,
    /// Where each session read ends in line mode's history, for the toast
    ends: Vec<usize>,
    done: u64,
    total: u64,
    started: Instant,
    /// The line under the last session, in place of its end of session: a search hit's
    /// (MAX-221)
    last_separator: Option<String>,
}

impl GroupLoad {
    /// The load whose last session ends with `separator` (MAX-221)
    pub fn ending_with(self, separator: String) -> Self {
        Self {
            last_separator: Some(separator),
            ..self
        }
    }

    /// The group's ends counted by the reader: what each mode's part reads, and what the gauge
    /// counts
    fn count(&mut self, line: Vec<(usize, u64)>, terminal: Vec<(usize, u64)>) {
        self.stream_tail = widest_tail(&line, &terminal);
        self.total = (self.stream_tail.iter().chain(&terminal))
            .map(|&(_, take)| take)
            .sum();
        self.line_tail = line;
        self.terminal_tail = terminal;
        self.counted = true;
    }

    /// Whether the group's ends are counted yet: before, nothing is read (MAX-320)
    pub fn is_counted(&self) -> bool {
        self.counted
    }

    /// Waits for the reader to count the group's ends, its first word (MAX-320)
    #[cfg(test)]
    pub fn wait_counted(&mut self) {
        if let Ok(GroupRead::Tails { line, terminal }) = self.parts.recv() {
            self.count(line, terminal);
        }
    }

    /// The line under the session `index`
    fn separator(&self, index: usize) -> String {
        match &self.last_separator {
            Some(separator) if index + 1 == self.sessions.len() => separator.clone(),
            _ => group_separator(&self.sessions[index]),
        }
    }

    pub fn sessions(&self) -> usize {
        self.sessions.len()
    }

    /// A hit replay's load, its last line the hit's (MAX-221)
    fn ends_on_hit(&self) -> bool {
        self.last_separator.is_some()
    }

    /// The mode being loaded, the session of its part being read (from 1) and how many that
    /// part has: `(Line, 3, 12)`
    pub fn at(&self) -> (Mode, usize, usize) {
        let of = self.tail().len();
        (self.phase, self.next.clamp(1, of.max(1)), of)
    }

    /// The part being fed
    fn tail(&self) -> &[(usize, u64)] {
        match self.phase {
            Mode::Line => &self.stream_tail,
            Mode::Terminal => &self.terminal_tail,
        }
    }

    /// Bytes fed so far, of both modes' parts, and their sum
    pub fn progress(&self) -> (u64, u64) {
        (self.done, self.total)
    }

    /// How much is done, the gauge's: terminal mode's bytes weigh `TERMINAL_WEIGHT` each.
    /// Nothing before the ends are counted (MAX-320)
    pub fn percent(&self) -> u64 {
        if !self.counted {
            return 0;
        }
        let (done, total) = self.work();
        (done * 100).checked_div(total).unwrap_or(100)
    }

    /// The work done and the whole, bytes weighed by what they cost: terminal mode's part,
    /// loaded after line mode's, costs `TERMINAL_WEIGHT` times more per byte
    fn work(&self) -> (u64, u64) {
        let line_total = self.stream_tail.iter().map(|&(_, take)| take).sum::<u64>();
        let weigh =
            |bytes: u64| bytes.min(line_total) + bytes.saturating_sub(line_total) * TERMINAL_WEIGHT;
        (weigh(self.done), weigh(self.total))
    }

    /// Since the load started
    pub fn elapsed(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.started)
    }

    /// Bytes a second so far; none at the start
    pub fn rate(&self, now: Instant) -> Option<f64> {
        let secs = self.elapsed(now).as_secs_f64();
        (secs > 0.0 && self.done > 0).then(|| self.done as f64 / secs)
    }

    /// The time left at the rate so far, by the work: the rate in bytes drops in terminal
    /// mode's part
    pub fn eta(&self, now: Instant) -> Option<Duration> {
        let secs = self.elapsed(now).as_secs_f64();
        let (done, total) = self.work();
        let rate = (secs > 0.0 && done > 0).then(|| done as f64 / secs)?;
        Some(Duration::from_secs_f64(
            total.saturating_sub(done) as f64 / rate,
        ))
    }
}

/// The session of a group load being fed: its bytes read, cut where its chunks were received
/// A session's bytes the line part pushed in the RX stream, for terminal mode's part to take
/// back (MAX-320): where they start in the stream, what of the `.raw` they are, when its chunks
/// came in
#[derive(Clone)]
struct InStream {
    rx_start: u64,
    raw: Range<u64>,
    times: Vec<(u64, Timestamp)>,
}

struct Feeding {
    session: usize,
    take: u64,
    /// The load's bytes done when it started
    done_before: u64,
    raw: Vec<u8>,
    chunks: Vec<(Range<usize>, Option<Timestamp>)>,
    chunk: usize,
    /// The next byte to feed
    at: usize,
    /// In the line part, where line mode's end starts in `raw`; none for a session only
    /// terminal mode reads (MAX-304)
    line_from: Option<usize>,
    /// In the terminal part, where `raw` starts in the RX stream
    rx_at: Option<u64>,
}

/// When a session's chunks from raw offset `start` on were received, none when it isn't known
fn session_times(session: &Session, start: u64) -> Vec<(u64, Timestamp)> {
    (session.times_path())
        .and_then(|path| read_times(path, start).ok())
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "../tests/app/capture.rs"]
pub mod tests;
