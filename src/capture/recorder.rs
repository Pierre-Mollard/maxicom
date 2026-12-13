use super::restore::times_line;
use super::session::{
    CaptureDevice, CaptureFormat, CaptureSource, RecordingMeta, STEM_TIME, TerminalSize,
    folder_file, lock_running, session_start, session_tag,
};
use super::writer::{Failure, FileWriter, MAX_QUEUED, take_failure};
use crate::app::types::RxLineSplitter;
use crate::clock;
use crate::comments::{self, Comments};
use crate::configs::TextEncoding;
use crate::paths::{create_parent_dirs, create_private_dir};
use jiff::Timestamp;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FLUSH_INTERVAL: Duration = Duration::from_millis(250);
/// How often a running session backup touches its `.raw`, written to or not: another machine
/// sharing the session folder sees it running from that, where locks aren't shared (MAX-321)
const HEARTBEAT: Duration = Duration::from_secs(60);
/// The most a file keeps in memory before it is handed to the writer thread, its time due or
/// not: a fast link doesn't make big batches (the old buffer's size)
const FLUSH_SIZE: usize = 64 * 1024;

/// Buffered log file: writes are batched in memory and handed to the writer thread at most
/// every `FLUSH_INTERVAL` (on write or on `flush_if_due` from the main loop), on stop and on
/// drop (MAX-321)
struct LogFile {
    writer: FileWriter,
    failure: Failure,
    /// The file's id on the writer thread
    id: u64,
    pending: Vec<u8>,
    last_flush: Instant,
    /// The bytes appended since it was opened (MAX-317)
    written: u64,
}

impl LogFile {
    /// Opened here, then written by the writer thread: a user's recording, whose file that
    /// doesn't open is said at once
    fn open(writer: &FileWriter, failure: &Failure, path: &Path) -> io::Result<Self> {
        create_parent_dirs(path)?;
        let file = open_append(path)?;
        Ok(Self::new(writer, failure, writer.adopt(file)))
    }

    /// Opened by the writer thread, its folders made first, the running lock taken when
    /// `lock` (the session backup's `.raw`): an error comes back through `failure`
    fn open_later(writer: &FileWriter, failure: &Failure, path: PathBuf, lock: bool) -> Self {
        let id = writer.open(failure, move || {
            create_parent_dirs(&path)?;
            let file = open_append(&path)?;
            if lock {
                lock_running(&file);
            }
            Ok(file)
        });
        Self::new(writer, failure, id)
    }

    fn new(writer: &FileWriter, failure: &Failure, id: u64) -> Self {
        Self {
            writer: writer.clone(),
            failure: failure.clone(),
            id,
            pending: Vec::new(),
            last_flush: Instant::now(),
            written: 0,
        }
    }

    /// `bytes` appended, counted
    fn write_all(&mut self, bytes: &[u8]) {
        self.written += bytes.len() as u64;
        self.pending.extend_from_slice(bytes);
        if self.pending.len() >= FLUSH_SIZE {
            self.flush();
        }
    }

    fn flush_if_due(&mut self) {
        if self.last_flush.elapsed() >= FLUSH_INTERVAL {
            self.flush();
        }
    }

    /// What it keeps handed to the writer thread
    fn flush(&mut self) {
        self.last_flush = Instant::now();
        if !self.pending.is_empty() {
            let bytes = std::mem::take(&mut self.pending);
            self.writer.append(&self.failure, self.id, bytes);
        }
    }
}

impl Drop for LogFile {
    fn drop(&mut self) {
        self.flush();
        self.writer.close(self.id);
    }
}

/// The file at `path` opened to append, created when missing. Readable too: Windows only locks
/// a handle that can read or write, and append alone can't
fn open_append(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .read(true)
        .open(path)
}

/// What a recording saves: the received lines as text in one file, or in full, a folder with
/// the files of a session: the received bytes as is with their times and meta, and the text
/// (MAX-175)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Text,
    Full,
}

impl Stream {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Full => "full",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Text => Self::Full,
            Self::Full => Self::Text,
        }
    }

    /// What the recording adds to its name: the text file's extension, or the full
    /// recording's folder `/` (MAX-175)
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Text => ".log",
            Self::Full => "/",
        }
    }
}

/// The files of a session (MAX-147) or of a full recording (MAX-175), `<stem>.log`, `.raw`,
/// `.times` and `.meta` in one folder: the text, the bytes received, when each chunk of them
/// was received (`times`, at `raw_len`), and the device and terminal size (`meta`, none when
/// the device is unknown). The session backup runs apart from the
/// user's recordings, which can start with its content; it is taken out of the recorder while
/// a replay sets the live link aside (MAX-171)
pub struct RecordingWriter {
    writer: FileWriter,
    /// The first error of its file work on the writer thread (MAX-321)
    failure: Failure,
    text: LogFile,
    raw: LogFile,
    times: LogFile,
    raw_len: u64,
    text_path: PathBuf,
    raw_path: PathBuf,
    /// The notification history's file, created at its first line (MAX-276)
    notices_path: PathBuf,
    /// The comments' file (MAX-304), created at the first comment it gets
    comments_path: PathBuf,
    /// The comments' version last written there, and when: their bookmark (MAX-303)
    comments_saved: Option<(u64, Instant)>,
    /// Written for the last time (`CommentsSave::Last`): what comes after is another screen's
    comments_closed: bool,
    timestamp: Option<String>,
    tx_mark: Option<String>,
    started: Timestamp,
    meta: Option<RecordingMeta>,
    rx_map: RxMap,
    /// When its `.raw` was last touched as a sign of life (MAX-321)
    beat: Instant,
}

/// Where the bytes of the RX stream are in a recording's `.raw` (MAX-304): runs of bytes in
/// both, `(rx, raw, len)` for `len` bytes from offset `rx` in the stream and `raw` in the file.
/// The two count alike within a run; a run ends where they stop doing so: a transfer's answers
/// are in the `.raw` and not in the stream (MAX-162), a restore's bytes are in the stream and
/// not in the `.raw` (MAX-148), and a session started mid-stream (a device change) has none
/// of the stream's bytes before it. A comment saved with its session is anchored on its byte's
/// `.raw` offset, found here. Read back, it goes where the part of the `.raw` read is pushed,
/// which a restore or a replay knows: no need to go the other way
#[derive(Debug, Default)]
pub struct RxMap {
    runs: Vec<(u64, u64, u64)>,
}

impl RxMap {
    /// `len` bytes from stream offset `rx` written at `.raw` offset `raw`: the last run grown
    /// when they follow it in both, else a new run. A stream counting from before the last run
    /// (another stream: a device switch gives a fresh one) starts the map over
    pub fn note(&mut self, rx: u64, raw: u64, len: u64) {
        if len == 0 {
            return;
        }
        if let Some(last) = self.runs.last_mut() {
            let (last_rx, last_raw, last_len) = *last;
            if last_rx + last_len == rx && last_raw + last_len == raw {
                last.2 += len;
                return;
            }
            if rx < last_rx + last_len {
                self.runs.clear();
            }
        }
        self.runs.push((rx, raw, len));
    }

    /// The `.raw` offset of the byte at stream offset `rx`; none for a byte the file doesn't
    /// have (received before it started, or restored)
    pub fn raw_of(&self, rx: u64) -> Option<u64> {
        let run = self.runs.partition_point(|&(start, _, _)| start <= rx);
        let (start, raw, len) = *self.runs.get(run.checked_sub(1)?)?;
        (rx < start + len).then(|| raw + (rx - start))
    }
}

/// When `Recorder::save_session_comments` writes the comments, if they changed (MAX-304)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentsSave {
    /// On the tick: at most every `FLUSH_INTERVAL`
    Due,
    /// At once: the screen is about to be set aside with the session (a replay), both come back
    Now,
    /// At once and for the last time: the session ends (a quit, a switch, a new session), the
    /// comments after it belong to another screen or another session
    Last,
}

/// The user's recording (MAX-175), one at a time, and what it records (MAX-173)
struct Recording {
    kind: RecordingKind,
    source: CaptureSource,
}

/// A text recording, its lines timed as the capture settings say at the moment (a reload
/// changes them), or a full one: a folder like a session's, which has the text too
enum RecordingKind {
    Text {
        file: LogFile,
        timestamp: Option<String>,
    },
    Full(Box<RecordingWriter>),
}

/// What changed in the writer thread's lag, for the app to say (MAX-321)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriterLag {
    /// It falls behind: stuck on a disk that doesn't answer, or too much to write
    Behind,
    /// It caught up, `lost` bytes received meanwhile not saved
    CaughtUp { lost: u64 },
}

/// What is received, fed whatever the mode shows, to the session backup and the user's
/// recording. The lines are cut even when nothing records text, so a recording started
/// mid-line still gets that whole line
#[derive(Default)]
pub struct Recorder {
    recording: Option<Recording>,
    session: Option<RecordingWriter>,
    lines: RxLineSplitter,
    line_buf: Vec<u8>,
    /// What comes in isn't saved while the writer thread has more than `MAX_QUEUED` bytes
    /// to write (`dropping`): `lost` counts them, `behind` says the app was told (MAX-321)
    dropping: bool,
    lost: u64,
    behind: bool,
    /// The writer thread, started with the first capture (MAX-321). Last, so the writers'
    /// last batches are handed to it before it is dropped
    writer: Option<FileWriter>,
}

impl Recorder {
    /// Starts recording text to the file at `path`, in place of the recording running if any,
    /// first copying in the session backup's text when `include_session`. The recording keeps
    /// `source` (MAX-173)
    pub fn start_text(
        &mut self,
        path: &Path,
        include_session: bool,
        source: CaptureSource,
    ) -> io::Result<()> {
        if include_session && let Some(session) = &self.session {
            refuse_backup_file(path, &session.text_path)?;
        }
        let mut file = LogFile::open(&self.file_writer(), &Failure::default(), path)?;
        if include_session && let Some(session) = &mut self.session {
            copy_file(&mut session.text, &mut file);
        }
        self.stop();
        let kind = RecordingKind::Text {
            file,
            timestamp: None,
        };
        self.recording = Some(Recording { kind, source });
        Ok(())
    }

    /// Starts a full recording in the folder `folder`, in place of the recording running if
    /// any, its files named after it, its text written as `text` says (MAX-175). With `include_session` each file starts with the
    /// session backup's, and the meta with the session's start. The meta says the device of
    /// `source` when known (a plain file replayed has none: no meta). The recording keeps
    /// `source` (MAX-173)
    pub fn start_full(
        &mut self,
        folder: &Path,
        include_session: bool,
        source: CaptureSource,
        text: &CaptureFormat,
    ) -> io::Result<()> {
        if folder.file_name().is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "no folder name",
            ));
        }
        let session = self.session.as_ref().filter(|_| include_session);
        // before anything is written: never over the session backup's own files
        if let Some(session) = &session {
            refuse_backup_file(&folder_file(folder, "raw"), &session.raw_path)?;
        }
        // nor after another recording's: its times would point into the bytes before them
        if ["log", "raw", "times"]
            .iter()
            .any(|ext| folder_file(folder, ext).exists())
        {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "a full recording with this name already exists",
            ));
        }
        let started = session.map_or_else(Timestamp::now, |s| s.started);
        let writer = self.file_writer();
        let mut full =
            RecordingWriter::create(&writer, folder, source.device.as_ref(), text, started)?;
        if let Some(session) = self.session.as_mut().filter(|_| include_session) {
            copy_file(&mut session.text, &mut full.text);
            copy_file(&mut session.raw, &mut full.raw);
            copy_file(&mut session.times, &mut full.times);
            full.raw_len = session.raw_len;
        }
        self.stop();
        let kind = RecordingKind::Full(Box::new(full));
        self.recording = Some(Recording { kind, source });
        Ok(())
    }

    /// What the recording records, while one runs (MAX-173)
    pub fn source(&self) -> Option<&CaptureSource> {
        self.recording.as_ref().map(|recording| &recording.source)
    }

    /// The device changed under a text recording: `marker` on a line of its own, and `source`
    /// is what it records from there (MAX-173). An RX line pending is written when it ends,
    /// after it
    pub fn mark_device(&mut self, marker: &str, source: CaptureSource) {
        if let Some(recording) = &mut self.recording
            && let RecordingKind::Text { file, .. } = &mut recording.kind
        {
            file.write_all(format!("{marker}\n").as_bytes());
            recording.source = source;
        }
    }

    /// Starts the session backup in a folder of its own in `dir` (MAX-175), named after now and
    /// the port, its text written as `text` says, with its meta file for a later restore. The
    /// app prunes the folder then, on a thread (MAX-320)
    pub fn start_session(
        &mut self,
        dir: &Path,
        device: &CaptureDevice,
        text: &CaptureFormat,
    ) -> io::Result<()> {
        let now = session_start(dir, Timestamp::now());
        // to the millisecond: a relaunch within the second must not append to the last
        // session and overwrite its meta (MAX-148)
        let stem = format!(
            "{}_{}",
            clock::format(now, STEM_TIME),
            session_tag(&device.address)
        );
        let writer = self.file_writer();
        let session =
            RecordingWriter::create_later(&writer, dir, &dir.join(&stem), device, text, now);
        self.session = Some(session);
        Ok(())
    }

    /// The writer thread, started with the first capture (MAX-321)
    fn file_writer(&mut self) -> FileWriter {
        self.writer.get_or_insert_with(FileWriter::new).clone()
    }

    /// Whether `bytes` come in can be saved: not while the writer thread has more than
    /// `MAX_QUEUED` bytes to write, they are counted as lost then, so the files miss a part
    /// but stay true (MAX-321)
    fn saves(&mut self, bytes: usize) -> bool {
        self.dropping = (self.writer.as_ref()).is_some_and(|writer| writer.queued() > MAX_QUEUED);
        if self.dropping {
            self.lost += bytes as u64;
        }
        !self.dropping
    }

    /// The writer thread fell behind, or caught up once half its queue is written (no back and
    /// forth around the cap): once each (MAX-321)
    pub fn lag_change(&mut self) -> Option<WriterLag> {
        let writer = self.writer.as_ref()?;
        let behind = writer.is_behind();
        if behind && !self.behind {
            self.behind = true;
            return Some(WriterLag::Behind);
        }
        if self.behind && !behind && writer.queued() <= MAX_QUEUED / 2 {
            self.behind = false;
            let lost = std::mem::take(&mut self.lost);
            return Some(WriterLag::CaughtUp { lost });
        }
        None
    }

    /// The session backup's first error on the writer thread, once: it records nothing more
    /// (MAX-321)
    pub fn take_session_failure(&mut self) -> Option<String> {
        take_failure(&self.session.as_ref()?.failure)
    }

    /// The writer thread `writer` in place of the one the recorder starts, for the tests
    #[cfg(test)]
    pub fn set_writer(&mut self, writer: FileWriter) {
        self.writer = Some(writer);
    }

    /// The device the session backup's meta says it records (MAX-173)
    pub fn session_device(&self) -> Option<&CaptureDevice> {
        self.session
            .as_ref()
            .and_then(|session| session.meta.as_ref())
            .map(|meta| &meta.device)
    }

    /// The terminal grid is now `size`: the metas of the session backup and of a full
    /// recording say it (MAX-178)
    pub fn set_terminal_size(&mut self, size: TerminalSize) {
        let full = match self.recording.as_mut().map(|recording| &mut recording.kind) {
            Some(RecordingKind::Full(full)) => Some(&mut **full),
            _ => None,
        };
        for writer in self.session.iter_mut().chain(full) {
            writer.set_terminal_size(size);
        }
    }

    /// The link's profile stack is now `profiles`: the metas of the session backup and of a
    /// full recording say it, for their replay (MAX-240)
    pub fn set_profiles(&mut self, profiles: &[String]) {
        let full = match self.recording.as_mut().map(|recording| &mut recording.kind) {
            Some(RecordingKind::Full(full)) => Some(&mut **full),
            _ => None,
        };
        for writer in self.session.iter_mut().chain(full) {
            writer.set_profiles(profiles);
        }
    }

    /// The session backup, for what changes in its meta (MAX-213)
    pub fn session_mut(&mut self) -> Option<&mut RecordingWriter> {
        self.session.as_mut()
    }

    /// The bytes the session backup running wrote to its files, none without one (MAX-317)
    pub fn session_size(&self) -> Option<u64> {
        let session = self.session.as_ref()?;
        Some(session.text.written + session.raw.written + session.times.written)
    }

    /// The session backup's name, its folder's: what pruning keeps (MAX-320)
    pub fn session_stem(&self) -> Option<String> {
        let folder = self.session_raw().and_then(Path::parent);
        (folder.and_then(Path::file_name)).map(|name| name.to_string_lossy().into_owned())
    }

    /// The `.raw` of the session backup running, none without one
    pub fn session_raw(&self) -> Option<&Path> {
        self.session.as_ref().map(RecordingWriter::raw_path)
    }

    pub fn has_session(&self) -> bool {
        self.session.is_some()
    }

    /// The session backup out of the recorder, flushed, which records nothing until it is set
    /// back with `set_session` (MAX-166). Its files stay open, and its lock with them, so no
    /// pruning removes it. The line being cut goes on: `end_line` first when the bytes will
    /// come from elsewhere
    pub fn take_session(&mut self) -> Option<RecordingWriter> {
        let mut session = self.session.take();
        if let Some(session) = &mut session {
            session.flush();
        }
        session
    }

    pub fn set_session(&mut self, session: Option<RecordingWriter>) {
        self.session = session;
    }

    /// Where the session backup's `.raw` has the RX stream's bytes (MAX-304); none without a
    /// session, or while a replay set it aside
    #[cfg(test)]
    pub fn session_rx_map(&self) -> Option<&RxMap> {
        self.session.as_ref().map(|session| &session.rx_map)
    }

    /// `comments` written to the session's `.comments` file (MAX-304) when they changed since
    /// it was last written, as `when` says. Nothing without a session, while a replay set it
    /// aside, or once it was written for the last time
    pub fn save_session_comments(
        &mut self,
        comments: &Comments,
        when: CommentsSave,
    ) -> io::Result<()> {
        let Some(session) = (self.session.as_mut()).filter(|session| !session.comments_closed)
        else {
            return Ok(());
        };
        let version = comments.version();
        let due = match session.comments_saved {
            None => true,
            Some((saved, _)) if saved == version => false,
            Some((_, at)) => when != CommentsSave::Due || at.elapsed() >= FLUSH_INTERVAL,
        };
        session.comments_closed = when == CommentsSave::Last;
        if due {
            session.write_comments(comments);
            session.comments_saved = Some((version, Instant::now()));
        }
        Ok(())
    }

    /// The line being cut written as it is to the text files, and the next one started: the
    /// bytes come from elsewhere from here (a replay starts or ends, another device), so a line
    /// never mixes two sources and none is dropped
    pub fn end_line(&mut self, encoding: TextEncoding) {
        let mut lines = std::mem::take(&mut self.lines);
        if lines.line().iter().any(|&b| !matches!(b, b'\r' | b'\n')) {
            self.write_rx_line(&mut lines, encoding);
        }
    }

    /// Stops the recording, if one runs
    pub fn stop(&mut self) {
        match self.recording.take().map(|recording| recording.kind) {
            Some(RecordingKind::Text { mut file, .. }) => file.flush(),
            Some(RecordingKind::Full(mut full)) => full.flush(),
            None => {}
        }
    }

    /// What the recording running saves
    pub fn recording(&self) -> Option<Stream> {
        self.recording
            .as_ref()
            .map(|recording| match recording.kind {
                RecordingKind::Text { .. } => Stream::Text,
                RecordingKind::Full(_) => Stream::Full,
            })
    }

    fn kind(&mut self) -> Option<&mut RecordingKind> {
        self.recording.as_mut().map(|recording| &mut recording.kind)
    }

    fn text_file(&mut self) -> Option<&mut LogFile> {
        match self.kind() {
            Some(RecordingKind::Text { file, .. }) => Some(file),
            _ => None,
        }
    }

    /// The writers of the session backup and of a full recording
    fn writers(&mut self) -> impl Iterator<Item = &mut RecordingWriter> {
        let full = match self.recording.as_mut().map(|recording| &mut recording.kind) {
            Some(RecordingKind::Full(full)) => Some(&mut **full),
            _ => None,
        };
        self.session.iter_mut().chain(full)
    }

    pub fn flush_if_due(&mut self) {
        if let Some(text) = self.text_file() {
            text.flush_if_due();
        }
        for writer in self.writers() {
            for file in writer.files() {
                file.flush_if_due();
            }
        }
    }

    /// Records received bytes: as is to the raw files with their time, and each line they end,
    /// without its EOL, to the text files, after its first byte's time when `timestamp_format`
    /// is given
    /// The raw bytes to the raw writers, their lines to the text ones, a lone CR ending one
    /// with `add_lf` (MAX-181). `rx` is where they start in the RX stream (MAX-304)
    pub fn record_rx(
        &mut self,
        add_lf: bool,
        encoding: TextEncoding,
        timestamp_format: Option<&str>,
        (rx, bytes): (u64, &[u8]),
    ) {
        let now = Timestamp::now();
        if self.saves(bytes.len()) {
            for writer in self.writers() {
                (writer.rx_map).note(rx, writer.raw_len, bytes.len() as u64);
                writer.record_raw(bytes, now);
            }
        }

        self.set_timestamp_format(timestamp_format);
        // taken out while the lines are written, as the writes borrow the recorder
        let mut lines = std::mem::take(&mut self.lines);
        for &b in bytes {
            if lines.ends_before(b, add_lf) {
                self.write_rx_line(&mut lines, encoding);
            }
            if lines.push(b, now) {
                self.write_rx_line(&mut lines, encoding);
            }
        }
        self.lines = lines;
        self.flush_if_due();
    }

    /// RX that isn't text, to the raw streams only: a transfer protocol's answers (MAX-162)
    pub fn record_raw_rx(&mut self, bytes: &[u8]) {
        if !self.saves(bytes.len()) {
            return;
        }
        let now = Timestamp::now();
        for writer in self.writers() {
            writer.record_raw(bytes, now);
        }
        self.flush_if_due();
    }

    fn write_rx_line(&mut self, lines: &mut RxLineSplitter, encoding: TextEncoding) {
        let timestamp = lines.take_timestamp();
        if self.writes_text() {
            let text = encoding.decode_cow(lines.line());
            self.write_text(timestamp, &text, Some(""), false);
        }
        lines.clear();
    }

    fn writes_text(&self) -> bool {
        self.recording.is_some() || self.session.is_some()
    }

    /// Records sent bytes as text, one line for each line they hold (CR, LF or CRLF ends one),
    /// at the time they are sent: to the text recording after `mark` (`> line`, `None` when
    /// TX isn't recorded), to the session backup and the full recording after their own mark.
    /// Raw stays what is received, to be replayed. An RX line still pending is written when it
    /// ends, after these
    pub fn record_tx(
        &mut self,
        encoding: TextEncoding,
        timestamp_format: Option<&str>,
        mark: Option<&str>,
        bytes: &[u8],
    ) {
        if !self.writes_text() || !self.saves(bytes.len()) {
            return;
        }
        self.set_timestamp_format(timestamp_format);
        let now = Timestamp::now();
        for line in tx_lines(bytes) {
            let text = encoding.decode_cow(line);
            self.write_text(now, &text, mark, true);
        }
        self.flush_if_due();
    }

    /// The text recording's format, `format` from now on
    fn set_timestamp_format(&mut self, format: Option<&str>) {
        let Some(RecordingKind::Text { timestamp, .. }) = self.kind() else {
            return;
        };
        match format {
            None => *timestamp = None,
            Some(format) if timestamp.as_deref() == Some(format) => {}
            Some(format) => *timestamp = Some(format.to_string()),
        }
    }

    /// Writes a text line to a text recording after `mark`, and to the session backup and a
    /// full recording after their own mark (a sent line when `tx`), each with its own
    /// timestamp format. A `None` mark leaves that file out. The line is built again only for a
    /// file written another way than the one before
    fn write_text(&mut self, time: Timestamp, text: &str, mark: Option<&str>, tx: bool) {
        // the writer thread too far behind: the line is lost with its bytes
        if self.dropping {
            return;
        }
        // the format and mark `line_buf` was built with
        let mut built: Option<(Option<String>, String)> = None;
        let mut write = |file: &mut LogFile, format: &Option<String>, mark: &str| {
            let key = (format.clone(), mark.to_string());
            if built.as_ref() != Some(&key) {
                build_line(&mut self.line_buf, format, time, mark, text);
                built = Some(key);
            }
            file.write_all(&self.line_buf);
        };
        let (text_file, full) = match self.recording.as_mut().map(|recording| &mut recording.kind) {
            Some(RecordingKind::Text { file, timestamp }) => (Some((file, &*timestamp)), None),
            Some(RecordingKind::Full(full)) => (None, Some(&mut **full)),
            None => (None, None),
        };
        if let (Some((file, timestamp)), Some(mark)) = (text_file, mark) {
            write(file, timestamp, mark);
        }
        for writer in self.session.iter_mut().chain(full) {
            let mark = if tx {
                writer.tx_mark.as_deref()
            } else {
                Some("")
            };
            if let Some(mark) = mark {
                write(&mut writer.text, &writer.timestamp, mark);
            }
        }
    }
}

impl RecordingWriter {
    /// The `.log`, `.raw` and `.times` files in `folder`, created with it, and the meta when
    /// `device` is known, started at `started`, the text written as `text` says. Opened here: a
    /// user's recording, whose files that don't open are said at once; written by `writer`
    fn create(
        writer: &FileWriter,
        folder: &Path,
        device: Option<&CaptureDevice>,
        text: &CaptureFormat,
        started: Timestamp,
    ) -> io::Result<Self> {
        let failure = Failure::default();
        let raw_path = folder_file(folder, "raw");
        create_parent_dirs(&raw_path)?;
        let meta = device.map(|device| RecordingMeta::new(started, device.clone(), text.clone()));
        if let Some(meta) = &meta {
            meta.write(&RecordingMeta::path_of(&raw_path))?;
        }
        let open = |extension| LogFile::open(writer, &failure, &folder_file(folder, extension));
        let files = [open("log")?, open("raw")?, open("times")?];
        Ok(Self::with_files(
            writer, failure, folder, meta, text, started, files,
        ))
    }

    /// The session backup's files in `folder`, in the session folder `dir`, as `create` makes
    /// them but by the writer thread, so a slow file system never holds a start (MAX-321): the
    /// folder only the user's (it holds what the device sent), the meta, then the files, the
    /// `.raw` locked while the session runs, so no pruning removes it, from this maxicom or
    /// another one (MAX-148; the OS drops the lock with the process, even killed). An error
    /// comes back through its failure
    fn create_later(
        writer: &FileWriter,
        dir: &Path,
        folder: &Path,
        device: &CaptureDevice,
        text: &CaptureFormat,
        started: Timestamp,
    ) -> Self {
        let failure = Failure::default();
        let meta = RecordingMeta::new(started, device.clone(), text.clone());
        let (dir, meta_path) = (
            dir.to_path_buf(),
            RecordingMeta::path_of(&folder_file(folder, "raw")),
        );
        let written = meta.clone();
        writer.run(&failure, move |_| {
            create_private_dir(&dir)?;
            create_parent_dirs(&meta_path)?;
            written.write(&meta_path)
        });
        let open = |extension, lock| {
            LogFile::open_later(writer, &failure, folder_file(folder, extension), lock)
        };
        let files = [open("log", false), open("raw", true), open("times", false)];
        Self::with_files(writer, failure, folder, Some(meta), text, started, files)
    }

    /// The writer of `folder`, with its `.log`, `.raw` and `.times` files
    fn with_files(
        writer: &FileWriter,
        failure: Failure,
        folder: &Path,
        meta: Option<RecordingMeta>,
        text: &CaptureFormat,
        started: Timestamp,
        [text_file, raw, times]: [LogFile; 3],
    ) -> Self {
        let path = |extension: &str| folder_file(folder, extension);
        Self {
            writer: writer.clone(),
            failure,
            text: text_file,
            raw,
            times,
            raw_len: 0,
            text_path: path("log"),
            raw_path: path("raw"),
            notices_path: path("notices"),
            comments_path: path("comments"),
            comments_saved: None,
            comments_closed: false,
            timestamp: text.timestamp.clone(),
            tx_mark: text.tx_mark.clone(),
            started,
            meta,
            rx_map: RxMap::default(),
            beat: Instant::now(),
        }
    }

    /// Its `.raw` touched every `HEARTBEAT`, a session backup's sign of life for another
    /// machine sharing the folder (MAX-321)
    pub fn beat_if_due(&mut self) {
        if self.beat.elapsed() >= HEARTBEAT {
            self.beat = Instant::now();
            self.writer.touch(self.raw.id);
        }
    }

    /// Its meta written again, by the writer thread after what was asked before (MAX-321)
    fn write_meta(&self) {
        if let Some(meta) = self.meta.clone() {
            let path = RecordingMeta::path_of(&self.raw_path);
            self.writer.run(&self.failure, move |_| meta.write(&path));
        }
    }

    /// The meta written again when the terminal grid is now `size` (MAX-178)
    fn set_terminal_size(&mut self, size: TerminalSize) {
        let Some(meta) = self
            .meta
            .as_mut()
            .filter(|meta| meta.terminal != Some(size))
        else {
            return;
        };
        meta.terminal = Some(size);
        self.write_meta();
    }

    /// The meta written again when the profile stack is now `profiles` (MAX-240)
    fn set_profiles(&mut self, profiles: &[String]) {
        let Some(meta) = (self.meta.as_mut()).filter(|meta| meta.profiles != profiles) else {
            return;
        };
        meta.profiles = profiles.to_vec();
        self.write_meta();
    }

    /// `line` appended to the `.notices` file, created with it (MAX-276). Handed to the writer
    /// thread at once: a few lines a minute at most, and they stay after a crash
    pub fn write_notice(&self, line: &str) {
        let (path, line) = (self.notices_path.clone(), line.to_string());
        self.writer.run(&self.failure, move |_| {
            let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
            writeln!(file, "{line}")
        });
    }

    /// The meta written again with `name` (MAX-213)
    pub fn set_name(&mut self, name: Option<String>) -> io::Result<()> {
        let Some(meta) = self.meta.as_mut() else {
            return Err(io::Error::other("the session has no meta file"));
        };
        meta.name = name;
        self.write_meta();
        Ok(())
    }

    /// The comments on bytes this session has, by their `.raw` offset, written whole to their
    /// file (a temporary one renamed over it, so a crash leaves the old or the new); the file
    /// removed when none is left. A comment on a byte the session doesn't have (restored, or
    /// received before it started) isn't written
    fn write_comments(&self, comments: &Comments) {
        let mut text = String::new();
        for comment in comments.iter() {
            if let Some(raw) = self.rx_map.raw_of(comment.anchor) {
                text.push_str(&comments::saved_line(comment, raw));
                text.push('\n');
            }
        }
        let path = self.comments_path.clone();
        // by the writer thread, after the bytes they're on (MAX-321)
        self.writer.run(&self.failure, move |_| {
            if text.is_empty() {
                return match fs::remove_file(&path) {
                    Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
                    result => result,
                };
            }
            let temporary = path.with_extension("comments.tmp");
            fs::write(&temporary, text)?;
            fs::rename(&temporary, &path)
        });
    }

    /// The bytes received at `time`: the time first, so a crash between the writes leaves
    /// bytes without a time, not a time past the bytes (MAX-175)
    fn record_raw(&mut self, bytes: &[u8], time: Timestamp) {
        let line = times_line(self.raw_len, time);
        self.times.write_all(line.as_bytes());
        self.raw.write_all(bytes);
        self.raw_len += bytes.len() as u64;
    }

    fn files(&mut self) -> [&mut LogFile; 3] {
        [&mut self.text, &mut self.raw, &mut self.times]
    }

    fn flush(&mut self) {
        for file in self.files() {
            file.flush();
        }
    }

    /// Its `.raw`: the session the browser marks as this maxicom's own
    pub fn raw_path(&self) -> &Path {
        &self.raw_path
    }
}

/// Refused when `path` is the session backup's file at `backup`: copying a file into itself
/// would never end
fn refuse_backup_file(path: &Path, backup: &Path) -> io::Result<()> {
    let same = fs::canonicalize(path).ok() == Some(fs::canonicalize(backup)?);
    if same {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "this is the session backup file",
        ));
    }
    Ok(())
}

/// What `from` holds so far, appended to `to` by the writer thread, which holds both
/// (MAX-321). Appends still go to the end, wherever this leaves the position
fn copy_file(from: &mut LogFile, to: &mut LogFile) {
    from.flush();
    to.flush();
    to.writer.copy(&to.failure, from.id, to.id);
}

/// The lines of sent bytes, without their EOL. A last part without EOL is a line too, as a
/// send is whole (a lone ^C)
fn tx_lines(bytes: &[u8]) -> Vec<&[u8]> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        if matches!(bytes[i], b'\r' | b'\n') {
            lines.push(&bytes[start..i]);
            if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                i += 1;
            }
            start = i + 1;
        }
        i += 1;
    }
    if start < bytes.len() {
        lines.push(&bytes[start..]);
    }
    lines
}

/// Builds a text line in `buf`, reused so a line costs no allocation: the time when a format
/// is set, `mark`, then `text` without its EOL and a single "\n". It is built once and
/// written to every text file
fn build_line(buf: &mut Vec<u8>, format: &Option<String>, time: Timestamp, mark: &str, text: &str) {
    buf.clear();
    if let Some(format) = format {
        // settings check the format: one jiff can't write leaves the time out
        if write!(buf, "{} ", clock::local(time).strftime(format)).is_err() {
            buf.clear();
        }
    }
    let text = text.strip_suffix('\n').unwrap_or(text);
    let text = text.strip_suffix('\r').unwrap_or(text);
    buf.extend_from_slice(mark.as_bytes());
    buf.extend_from_slice(text.as_bytes());
    buf.push(b'\n');
}

#[cfg(test)]
#[path = "../tests/capture/recorder.rs"]
mod tests;
