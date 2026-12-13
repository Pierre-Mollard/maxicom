use crate::clock;
use crate::configs::TextEncoding;
use crate::link::Address;
use crate::link::{
    LinkConfig,
    serial::{Framing, LineSettings},
};
use jiff::{RoundMode, SignedDuration, Timestamp, Unit, ZonedDateTimeRound, civil};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

pub const SESSION_META_VERSION: u32 = 1;

/// How the text lines of a session or a full recording are written (MAX-148, MAX-175), taken
/// from the capture settings when it starts and kept in its meta file (the session browser
/// shows it): the timestamp format when it is on, and the mark before sent lines when they are
/// recorded. A reload changes the text recordings only, so one session never mixes two formats
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureFormat {
    pub timestamp: Option<String>,
    pub tx_mark: Option<String>,
}

/// What a session or a full recording was recorded on (MAX-148, MAX-175): a session restores
/// only on the same machine, address, line settings and encoding, as bytes from another baud
/// or encoding are garbage. `address` is the link's, which gives its kind (MAX-156), written
/// `port` in the file as before; `line` its line settings when maxicom sets them (a serial
/// port, not a TCP link): a new kind of link never changes the file. In the file the line
/// settings sit at the top of `[device]`, as before
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureDevice {
    pub host: String,
    #[serde(rename = "port")]
    pub address: Address,
    #[serde(flatten)]
    pub line: Option<CaptureLine>,
    pub encoding: TextEncoding,
}

/// What a recording records (MAX-173): the link's address, and the device its meta says when
/// it is known (a replay of a plain file has none)
#[derive(Debug, Clone, PartialEq)]
pub struct CaptureSource {
    pub address: Address,
    pub device: Option<CaptureDevice>,
}

impl CaptureSource {
    /// The line a text recording gets where the device changed to this one, its text decoded
    /// with `encoding` from there: `── device: ttyUSB1, 115200 8N1, UTF8 ──`, the line
    /// settings left out when unknown or none (MAX-173)
    pub fn marker(&self, encoding: TextEncoding) -> String {
        let line = (self.device.as_ref())
            .and_then(|device| device.line)
            .map(|line| format!("{} {}, ", line.baud, line.framing))
            .unwrap_or_default();
        format!("── device: {}, {line}{encoding} ──", self.address.tag())
    }
}

/// The line settings that change the bytes received: the baud rate and the framing. Flow
/// control doesn't, so it isn't here. In the file the framing's fields sit next to `baud`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureLine {
    pub baud: u32,
    #[serde(flatten)]
    pub framing: Framing,
}

impl CaptureLine {
    pub fn of(line: &LineSettings) -> Self {
        Self {
            baud: line.baud,
            framing: line.framing,
        }
    }
}

impl CaptureDevice {
    pub fn new(config: &LinkConfig, encoding: TextEncoding) -> Self {
        let line = config
            .address
            .kind()
            .has_line_settings()
            .then(|| CaptureLine::of(&config.line));
        Self {
            host: hostname(),
            address: config.address.clone(),
            line,
            encoding,
        }
    }

    /// Whether the bytes received on `config` decoded with `encoding` are the ones this device
    /// says: the same line settings and encoding. The address isn't compared (MAX-173)
    pub fn same_setup(&self, config: &LinkConfig, encoding: TextEncoding) -> bool {
        let line = (self.line.is_some()).then(|| CaptureLine::of(&config.line));
        self.line == line && self.encoding == encoding
    }

    /// Whether `line` is there exactly when the kind of link has line settings. serde reads
    /// a `line` it can't read whole (a missing or unknown field) as none, which would turn a
    /// broken serial meta into a link without line settings
    fn is_whole(&self) -> bool {
        self.line.is_some() == self.address.kind().has_line_settings()
    }
}

/// The terminal mode's grid size, rows and columns (MAX-178)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSize {
    pub rows: u16,
    pub cols: u16,
}

/// The `.meta` file of a session or a full recording, written when it starts, and again when
/// the terminal grid changes size: a restore replays the bytes at the size they ended on
/// (MAX-178), none in a meta written before, when the session is named (MAX-213), and when
/// the link's profile stack changes, which its replay lays again (MAX-240). A file of another
/// `version` is read as none, and never restores
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordingMeta {
    pub version: u32,
    pub started: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<String>,
    pub device: CaptureDevice,
    pub text: CaptureFormat,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<TerminalSize>,
}

impl RecordingMeta {
    pub fn new(started: Timestamp, device: CaptureDevice, text: CaptureFormat) -> Self {
        Self {
            version: SESSION_META_VERSION,
            started: started.as_second(),
            name: None,
            profiles: Vec::new(),
            device,
            text,
            terminal: None,
        }
    }

    /// The meta file of a `.raw`: the same name with `.meta`, as a session's or a raw
    /// recording's (MAX-163)
    pub fn path_of(raw: &Path) -> PathBuf {
        raw.with_extension("meta")
    }

    /// The meta in `path`; none when missing, broken or of another version
    pub fn read(path: &Path) -> Option<Self> {
        fs::read_to_string(path)
            .ok()
            .and_then(|meta| toml::from_str::<Self>(&meta).ok())
            .filter(|meta| meta.version == SESSION_META_VERSION && meta.device.is_whole())
    }

    pub fn write(&self, path: &Path) -> io::Result<()> {
        let meta = toml::to_string(self).map_err(io::Error::other)?;
        fs::write(path, meta)
    }
}

/// How many sessions the session folder keeps, and up to what size all together (MAX-163):
/// none for no limit, the size alone by default (MAX-202)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionLimits {
    pub keep: Option<usize>,
    pub max_size: Option<u64>,
}

#[cfg(test)]
impl SessionLimits {
    /// `keep` sessions, whatever their size
    pub const fn keep(keep: usize) -> Self {
        Self {
            keep: Some(keep),
            max_size: None,
        }
    }
}

/// What pruning removed to stay within the limits (MAX-202): how many sessions, their size
/// and the newest one's stem. The empty sessions it removes first lose nothing, so they
/// aren't in it
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PruneReport {
    pub removed: usize,
    pub size: u64,
    pub newest: Option<String>,
}

impl PruneReport {
    /// The day the newest session removed started, from its stem (`2026-10-12`)
    pub fn newest_day(&self) -> Option<String> {
        let stem = self.newest.as_deref()?;
        let day = civil::Date::strptime("%Y%m%d", stem.get(..8)?).ok()?;
        Some(day.to_string())
    }
}

/// The file with `extension` of the recording in `folder` (a session's, a full recording's):
/// its files are named after the folder, `<folder>/<name>.<extension>` (MAX-175)
pub fn folder_file(folder: &Path, extension: &str) -> PathBuf {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    folder.join(format!("{name}.{extension}"))
}

/// The file of the session `stem` in the session folder `dir` with `extension`: each session
/// has a folder of its own, named after it (MAX-175)
pub fn session_file(dir: &Path, stem: &str, extension: &str) -> PathBuf {
    folder_file(&dir.join(stem), extension)
}

/// The `.raw` a replay plays for `path` (MAX-175): a recording's folder (a session's, a full
/// recording's) gives the `.raw` named after it, a `.meta` the `.raw` beside it, a `.raw`
/// itself, with or without a meta (another tool's capture). Anything else isn't a recording, a
/// `.log` neither: its text can't be replayed as it was received
pub fn recording_raw(path: &Path) -> io::Result<PathBuf> {
    let not_one = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a recording (a .raw, its .meta or its folder)",
        )
    };
    if path.is_dir() {
        let raw = folder_file(path, "raw");
        return raw.is_file().then_some(raw).ok_or_else(not_one);
    }
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("raw") => Ok(path.to_path_buf()),
        Some("meta") => Ok(path.with_extension("raw")),
        _ => Err(not_one()),
    }
}

/// Removes the empty sessions in `dir`, then the oldest so `limits.keep` are left and their
/// files together fit `limits.max_size`, never `current` nor a session still running (MAX-148,
/// MAX-163): those count in the size but stay. A session is the folder of one stem with its
/// `.log`, `.raw` and `.meta` files; the stem starts with its date so the names sort by age.
/// Says what the limits removed (MAX-202)
pub fn prune_sessions(dir: &Path, limits: SessionLimits, current: &str) -> io::Result<PruneReport> {
    let mut sessions = session_files(dir)?;
    let removable = |stem: &str| stem != current && !is_running(&dir.join(stem));
    let remove = |stem: &str| fs::remove_dir_all(dir.join(stem));
    // a launch that received nothing leaves an empty session, which would fill `keep`
    sessions.retain(|stem, files| {
        let empty = file_of(files, "raw").is_none_or(|(_, raw)| raw.len() == 0);
        if !empty || !removable(stem) {
            return true;
        }
        let _ = remove(stem);
        false
    });
    let files_size = |files: &[SessionFile]| -> u64 { files.iter().map(|file| file.1.len()).sum() };
    let mut size: u64 = sessions.values().map(|files| files_size(files)).sum();
    let mut left = sessions.len();
    let mut report = PruneReport::default();
    // the oldest first
    for (stem, files) in &sessions {
        let too_many = limits.keep.is_some_and(|keep| left > keep);
        let too_big = limits.max_size.is_some_and(|max| size > max);
        if !too_many && !too_big {
            break;
        }
        if removable(stem) {
            let freed = files_size(files);
            if remove(stem).is_ok() {
                size = size.saturating_sub(freed);
                left -= 1;
                report.removed += 1;
                report.size += freed;
                report.newest = Some(stem.clone());
            }
        }
    }
    Ok(report)
}

/// A file of a session and what its one `metadata` call said (MAX-320)
type SessionFile = (PathBuf, fs::Metadata);

/// The session files in `dir` by stem, which starts with the date so they sort by age: the
/// `.log`, `.raw`, `.meta`, `.times`, `.notices` (MAX-276) and `.comments` (MAX-304) files in
/// the folder of each stem, the ones pruning and the browser count in its size. A folder with
/// none of them, and the files in `dir` itself, aren't sessions
fn session_files(dir: &Path) -> io::Result<BTreeMap<String, Vec<SessionFile>>> {
    let mut sessions = BTreeMap::new();
    for stem in session_stems(dir)? {
        let files = files_of(dir, &stem);
        if !files.is_empty() {
            sessions.insert(stem, files);
        }
    }
    Ok(sessions)
}

/// The names of the folders in `dir`, a session's each, from the folder's listing alone
fn session_stems(dir: &Path) -> io::Result<Vec<String>> {
    let mut stems = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if let (Some(stem), true) = (entry.file_name().to_str(), entry.file_type()?.is_dir()) {
            stems.push(stem.to_string());
        }
    }
    Ok(stems)
}

/// The files of the session `stem` in `dir`, one `metadata` call each (MAX-320). Only plain
/// files: a pipe or a device in their place would block a read
fn files_of(dir: &Path, stem: &str) -> Vec<SessionFile> {
    (["log", "raw", "meta", "times", "notices", "comments"].iter())
        .map(|extension| session_file(dir, stem, extension))
        .filter_map(|path| Some((fs::metadata(&path).ok()?, path)))
        .filter(|(metadata, _)| metadata.is_file())
        .map(|(metadata, path)| (path, metadata))
        .collect()
}

/// The file of `files` with `extension`
fn file_of<'a>(files: &'a [SessionFile], extension: &str) -> Option<&'a SessionFile> {
    (files.iter()).find(|(path, _)| path.extension().is_some_and(|ext| ext == extension))
}

/// The time at the start of a session's name, to the millisecond: it sorts as it reads
pub const STEM_TIME: &str = "%Y%m%d_%H%M%S%3f";

/// When a new session in `dir` starts, for its name: `now`, or 1 ms after the newest session
/// there when the clock went back past it, as WSL2's does when it syncs with Windows. A new
/// session sorts last, for the date order, the pruning and the restore's last session
/// (MAX-199)
pub fn session_start(dir: &Path, now: Timestamp) -> Timestamp {
    // from the names alone (MAX-320)
    let newest = session_stems(dir).ok().and_then(|stems| {
        (stems.into_iter())
            .filter_map(|stem| civil::DateTime::strptime(STEM_TIME, stem.get(..18)?).ok())
            .max()
    });
    let to_millis = ZonedDateTimeRound::new()
        .smallest(Unit::Millisecond)
        .mode(RoundMode::Trunc);
    let wall = clock::local(now).round(to_millis).map(|now| now.datetime());
    match newest {
        Some(newest) if wall.is_ok_and(|wall| newest >= wall) => newest
            .checked_add(SignedDuration::from_millis(1))
            .ok()
            .and_then(clock::from_local)
            .unwrap_or(now),
        _ => now,
    }
}

/// A session in the cache folder (MAX-148), what the restore and the session browser use: its
/// folder and files (MAX-175), its meta file when it has one (none before MAX-148), when it
/// started (from the meta, else from its name) and last received (the raw file's time, right
/// even after a crash), the size of its `.raw` and of all its files, and whether it is still
/// running, here or in another maxicom
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub stem: String,
    pub folder: PathBuf,
    pub files: Vec<PathBuf>,
    pub meta: Option<RecordingMeta>,
    pub started: Option<Timestamp>,
    pub ended: Option<Timestamp>,
    pub raw_len: u64,
    pub size: u64,
    pub running: bool,
}

/// The part of a session's name its address gives: the address's last part, kept to the
/// characters safe in a file name. "/dev/ttyUSB0" gives "ttyUSB0"; `Session::port_tag` reads
/// it back
pub fn session_tag(address: &Address) -> String {
    address.file_tag()
}

impl Session {
    /// The port's part of the name (`ttyUSB0`)
    pub fn port_tag(&self) -> &str {
        self.stem.splitn(3, '_').nth(2).unwrap_or(&self.stem)
    }

    /// The name it was given (MAX-213)
    pub fn name(&self) -> Option<&str> {
        self.meta.as_ref().and_then(|meta| meta.name.as_deref())
    }

    pub fn text_path(&self) -> Option<&Path> {
        self.file("log")
    }

    pub fn raw_path(&self) -> Option<&Path> {
        self.file("raw")
    }

    /// When each chunk of the raw bytes was received (MAX-175)
    pub fn times_path(&self) -> Option<&Path> {
        self.file("times")
    }

    /// The comments put on its bytes, when it got any (MAX-304)
    pub fn comments_path(&self) -> Option<&Path> {
        self.file("comments")
    }

    fn file(&self, extension: &str) -> Option<&Path> {
        self.files
            .iter()
            .find(|path| path.extension().is_some_and(|ext| ext == extension))
            .map(PathBuf::as_path)
    }

    /// When it started and ended, the end without its date on the same day
    pub fn time_span(&self) -> String {
        time_span(self.started, self.ended)
    }
}

/// A session's name as typed: one line of printable text, as it ends up in the separators, which
/// go through the terminal. None when nothing is left, which takes the name away (MAX-213)
pub fn clean_session_name(name: &str) -> Option<String> {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// What naming a session says
pub fn session_name_notice(name: Option<&str>) -> String {
    match name {
        Some(name) => format!("Session named '{name}'"),
        None => "Session name removed".to_string(),
    }
}

/// `name` in the meta of the finished session `entry`, refused while it is still running: its
/// recording rewrites the meta from what it holds (MAX-213)
pub fn name_finished_session(entry: &Session, name: Option<String>) -> io::Result<()> {
    if is_running(&entry.folder) {
        return Err(io::Error::other("the session is still running"));
    }
    let Some(meta) = &entry.meta else {
        return Err(io::Error::other("the session has no meta file"));
    };
    let meta = RecordingMeta {
        name,
        ..meta.clone()
    };
    meta.write(&folder_file(&entry.folder, "meta"))
}

/// `started → ended`, the end without its date on the same day
pub fn time_span(started: Option<Timestamp>, ended: Option<Timestamp>) -> String {
    let day = |time: Timestamp| clock::local(time).date();
    let ended = ended.map(|ended| match started {
        Some(started) if day(started) == day(ended) => clock::format(ended, "%H:%M"),
        _ => clock::format(ended, "%Y-%m-%d %H:%M"),
    });
    let started = started.map(|t| clock::format(t, "%Y-%m-%d %H:%M"));
    let or_unknown = |time: Option<String>| time.unwrap_or_else(|| "?".to_string());
    format!("{} → {}", or_unknown(started), or_unknown(ended))
}

/// The sessions in `dir`, the newest first. A missing folder has none
pub fn list_sessions(dir: &Path) -> io::Result<Vec<Session>> {
    let sessions = match session_files(dir) {
        Ok(sessions) => sessions,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut entries: Vec<_> = sessions
        .into_iter()
        .map(|(stem, files)| read_session(dir, stem, files))
        .collect();
    // the names start with the date, so they sort by age
    entries.sort_by(|a, b| b.stem.cmp(&a.stem));
    Ok(entries)
}

fn read_session(dir: &Path, stem: String, files: Vec<SessionFile>) -> Session {
    let folder = dir.join(&stem);
    // only a plain file is opened: a pipe would block (MAX-320)
    let meta = file_of(&files, "meta").and_then(|(path, _)| RecordingMeta::read(path));
    let started = match &meta {
        Some(meta) => Timestamp::from_second(meta.started).ok(),
        None => stem
            .get(..15)
            .and_then(|date| civil::DateTime::strptime("%Y%m%d_%H%M%S", date).ok())
            .and_then(clock::from_local),
    };
    let raw = file_of(&files, "raw").map(|(_, raw)| raw);
    let raw_len = raw.map_or(0, |raw| raw.len());
    // all its files, as pruning counts them (MAX-175)
    let size = files.iter().map(|(_, file)| file.len()).sum();
    let host = || meta.as_ref().map(|meta| meta.device.host.clone());
    // as `is_running`, from what was read already
    let running = raw.is_some_and(|raw| alive_elsewhere(raw, host) || is_locked(&folder));
    Session {
        running,
        ended: (raw.and_then(|raw| raw.modified().ok()))
            .and_then(|time| Timestamp::try_from(time).ok()),
        raw_len,
        size,
        meta,
        started,
        stem,
        folder,
        files: files.into_iter().map(|(path, _)| path).collect(),
    }
}

/// The session `stem` of `dir` alone, without listing the others (MAX-320); none when it has
/// no file
pub fn read_one_session(dir: &Path, stem: &str) -> Option<Session> {
    let files = files_of(dir, stem);
    (!files.is_empty()).then(|| read_session(dir, stem.to_string(), files))
}

/// Deletes the folder of `entry`, refused while it is still running
pub fn delete_session(entry: &Session) -> io::Result<()> {
    if is_running(&entry.folder) {
        return Err(io::Error::other("the session is still running"));
    }
    fs::remove_dir_all(&entry.folder)
}

/// What deleting several sessions did: the sessions deleted and their size, the running ones
/// left, and the first error
#[derive(Debug, Default)]
pub struct DeleteReport {
    pub deleted: usize,
    pub size: u64,
    pub running: usize,
    pub error: Option<io::Error>,
}

/// Deletes every session of `entries` but the running ones, `done` counting the sessions gone
/// through (MAX-320)
pub fn delete_sessions(entries: &[Session], done: &AtomicUsize) -> DeleteReport {
    let mut report = DeleteReport::default();
    for entry in entries {
        match delete_session(entry) {
            Ok(()) => {
                report.deleted += 1;
                report.size += entry.size;
            }
            Err(_) if entry.running => report.running += 1,
            Err(err) => {
                report.error.get_or_insert(err);
            }
        }
        done.fetch_add(1, Ordering::Relaxed);
    }
    report
}

/// How long another machine's session counts as running after its `.raw` last changed: its
/// backup touches it every minute (MAX-321). Room for the clocks of the machines and the server
const ALIVE_ELSEWHERE: Duration = Duration::from_secs(10 * 60);

/// Whether the session in `folder` is still running, here or in another maxicom: its session
/// backup holds the lock on its `.raw` (`lock_running`), or it's another machine's, alive
/// lately (`alive_elsewhere`)
fn is_running(folder: &Path) -> bool {
    let host = || RecordingMeta::read(&folder_file(folder, "meta")).map(|meta| meta.device.host);
    let raw = fs::metadata(folder_file(folder, "raw"));
    raw.is_ok_and(|raw| alive_elsewhere(&raw, host)) || is_locked(folder)
}

/// Whether the session backup in `folder` holds the lock on its `.raw`, in this maxicom or
/// another one
fn is_locked(folder: &Path) -> bool {
    File::open(folder_file(folder, "raw")).is_ok_and(|raw| running_lock_held(&raw))
}

/// Whether a session whose `.raw` is `raw` was recorded on another machine and changed within
/// `ALIVE_ELSEWHERE`: where the session folder is shared and its locks aren't (a network drive
/// mounted with `nolock`), the lock can't say it runs, its sign of life does (MAX-321). This
/// machine's own sessions go by the lock alone. `host`, from its meta, is read only for a
/// recent one
fn alive_elsewhere(raw: &fs::Metadata, host: impl FnOnce() -> Option<String>) -> bool {
    let recent = (raw.modified().ok())
        .and_then(|changed| changed.elapsed().ok())
        .is_some_and(|age| age < ALIVE_ELSEWHERE);
    recent && host().is_some_and(|host| host != this_host())
}

/// This machine's name, read once
fn this_host() -> &'static str {
    static HOST: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    HOST.get_or_init(hostname)
}

/// Marks the session whose `.raw` is `raw` as running, until the file is closed. Unix: the
/// whole file's lock, advisory so readers still read it. Windows locks are mandatory, a lock
/// on the whole file would keep every other handle from reading it (the session search, a
/// replay): there it locks a byte far past any data instead. A file system without locks
/// only loses that guard
pub fn lock_running(raw: &File) {
    #[cfg(not(windows))]
    let _ = raw.try_lock();
    #[cfg(windows)]
    let _ = windows_lock::try_lock(raw);
}

/// Whether another handle holds `lock_running`'s lock on `raw`
fn running_lock_held(raw: &File) -> bool {
    #[cfg(not(windows))]
    return matches!(raw.try_lock(), Err(fs::TryLockError::WouldBlock));
    #[cfg(windows)]
    return windows_lock::try_lock(raw).is_err_and(|err| {
        err.raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_LOCK_VIOLATION as i32)
    });
}

/// `lock_running` on Windows: one byte locked at `RUNNING_BYTE`, past any data read
#[cfg(windows)]
mod windows_lock {
    use std::{fs::File, io, os::windows::io::AsRawHandle};
    use windows_sys::Win32::{
        Storage::FileSystem::{LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx},
        System::IO::OVERLAPPED,
    };

    /// 2^62: no session gets that big, and locking past the end of a file is allowed
    const RUNNING_BYTE: u64 = 1 << 62;

    /// The exclusive lock on `RUNNING_BYTE`, failing at once when another handle holds it.
    /// The lock goes with the handle
    pub fn try_lock(file: &File) -> io::Result<()> {
        // SAFETY: a zeroed OVERLAPPED is valid, its offset set below; the handle is open
        // for as long as `file` lives, and the call is synchronous (no FILE_FLAG_OVERLAPPED)
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.Anonymous.Anonymous.Offset = RUNNING_BYTE as u32;
        overlapped.Anonymous.Anonymous.OffsetHigh = (RUNNING_BYTE >> 32) as u32;
        let locked = unsafe {
            LockFileEx(
                file.as_raw_handle(),
                LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
                0,
                1,
                0,
                &mut overlapped,
            )
        };
        if locked == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

/// The newest session in `dir` recorded on `device` that received something, isn't running
/// and ended within `max_age` of now when given. To call before `start_session`, whose
/// pruning could remove it
pub fn find_last_session(
    dir: &Path,
    device: &CaptureDevice,
    max_age: Option<Duration>,
) -> Option<Session> {
    let is_recent = |ended: Option<Timestamp>| {
        max_age.is_none_or(|max_age| {
            ended.is_some_and(|ended| {
                Duration::try_from(Timestamp::now().duration_since(ended))
                    .is_ok_and(|age| age <= max_age)
            })
        })
    };
    // newest first, only the device's by their names: its meta read, not every session's
    // (MAX-320)
    let tag = session_tag(&device.address);
    let mut stems = session_stems(dir).ok()?;
    stems.sort_unstable_by(|a, b| b.cmp(a));
    (stems.iter())
        .filter(|stem| stem.splitn(3, '_').nth(2) == Some(tag.as_str()))
        .filter_map(|stem| read_one_session(dir, stem))
        .find(|session| {
            session
                .meta
                .as_ref()
                .is_some_and(|meta| meta.device == *device)
                && session.raw_len > 0
                && !session.running
                && is_recent(session.ended)
        })
}

/// The machine's name, empty when it can't be read
pub fn hostname() -> String {
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        // the buffer is valid for its length, which bounds what is written
        let res = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
        if res != 0 {
            return String::new();
        }
        let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        String::from_utf8_lossy(&buf[..len]).into_owned()
    }
    #[cfg(not(unix))]
    {
        std::env::var("COMPUTERNAME").unwrap_or_default()
    }
}

#[cfg(test)]
#[path = "../tests/capture/session.rs"]
mod tests;
