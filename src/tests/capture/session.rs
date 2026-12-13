//! The session store: the meta file, the lock, finding, listing, pruning and deleting.

use super::*;
use crate::capture::Recorder;
use crate::capture::tests::{device, record, temp_dir, write_test_session};
use crate::clock;
use std::time::SystemTime;

/// MAX-173: the device marker of a text recording names the port, its line settings when
/// known, and the encoding the text is decoded with from there.
/// How: a serial port, a TCP link (no line settings), a replay of a plain file (no device).
#[test]
fn device_markers() {
    let source = |address: &str| {
        let device = device(address);
        CaptureSource {
            address: device.address.clone(),
            device: Some(device),
        }
    };
    let utf8 = TextEncoding::Utf8;
    assert_eq!(
        source("/dev/ttyUSB1").marker(TextEncoding::Cp437),
        "── device: ttyUSB1, 115200 8N1, CP437 ──"
    );
    assert_eq!(
        source("tcp://10.0.0.2:4000").marker(utf8),
        "── device: 10.0.0.2:4000, UTF8 ──"
    );
    let plain = crate::capture::tests::source("file:///tmp/old.raw");
    assert_eq!(plain.marker(utf8), "── device: old.raw, UTF8 ──");
}

/// MAX-175: a replay plays a recording's `.raw`, found from its folder, its `.meta` or
/// itself (a `.raw` without a meta too); a `.log`, any other file and a folder without its
/// `.raw` aren't recordings.
/// How: a full recording's folder with its files, a stray `.raw`, a `.log`, an empty folder.
#[test]
fn recording_raw_from_a_folder_a_meta_or_itself() {
    let dir = temp_dir("recording_raw");
    put(&dir, "20260101_000000_x.raw", "x");
    put(&dir, "20260101_000000_x.meta", "");
    let folder = dir.join("20260101_000000_x");
    let raw = folder.join("20260101_000000_x.raw");
    assert_eq!(recording_raw(&folder).unwrap(), raw);
    assert_eq!(recording_raw(&raw.with_extension("meta")).unwrap(), raw);
    assert_eq!(recording_raw(&raw).unwrap(), raw);
    assert_eq!(
        recording_raw(&dir.join("other.raw")).unwrap(),
        dir.join("other.raw")
    );
    for not_one in [raw.with_extension("log"), dir.join("notes.txt")] {
        let err = recording_raw(&not_one).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput, "{not_one:?}");
    }
    fs::create_dir_all(dir.join("empty")).unwrap();
    assert!(recording_raw(&dir.join("empty")).is_err());
    let _ = fs::remove_dir_all(&dir);
}

/// The session tag keeps the last part of the address, safe for a file name.
/// How: an address of each kind.
#[test]
fn session_tags() {
    let tag = |text: &str| session_tag(&text.parse::<Address>().unwrap());
    assert_eq!(tag("/dev/ttyUSB0"), "ttyUSB0");
    assert_eq!(tag("COM3"), "COM3");
    // no ':' in a Windows file name (MAX-156)
    assert_eq!(tag("tcp://192.168.1.50:4000"), "192.168.1.50_4000");
    assert_eq!(tag("file:///tmp/my log.raw"), "my_log.raw");
}

/// MAX-147: pruning keeps the newest sessions (all files of each, the meta file with them,
/// MAX-148; the folder of each, MAX-175) and leaves other files.
/// How: 3 sessions that received something and a note, keep 2.
#[test]
fn prune_keeps_the_newest_sessions() {
    let dir = temp_dir("prune");
    fs::create_dir_all(&dir).unwrap();
    for name in [
        "20260101_000000_a.log",
        "20260101_000000_a.meta",
        "20260101_000000_a.raw",
        "20260102_000000_a.log",
        "20260102_000000_a.meta",
        "20260102_000000_a.raw",
        "20260103_000000_b.log",
        "20260103_000000_b.raw",
        "notes.txt",
    ] {
        put(&dir, name, "x");
    }
    prune_sessions(&dir, SessionLimits::keep(2), "20260103_000000_b").unwrap();
    assert_eq!(
        file_names(&dir),
        [
            "20260102_000000_a.log",
            "20260102_000000_a.meta",
            "20260102_000000_a.raw",
            "20260103_000000_b.log",
            "20260103_000000_b.raw",
            "notes.txt"
        ]
    );
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-163: past `max_size`, the oldest sessions go until the rest fits, whatever `keep`;
/// the current session counts but stays, even alone over the limit.
/// How: 4 sessions of 100 bytes (60 raw, 40 log), the newest current; 250 bytes, then 50.
#[test]
fn prune_keeps_the_folder_under_its_size() {
    let dir = temp_dir("prune_size");
    fs::create_dir_all(&dir).unwrap();
    for day in 1..=4 {
        put(&dir, &format!("2026010{day}_000000_a.raw"), [b'x'; 60]);
        put(&dir, &format!("2026010{day}_000000_a.log"), [b'x'; 40]);
    }
    let limits = |max| SessionLimits {
        keep: Some(10),
        max_size: Some(max),
    };
    prune_sessions(&dir, limits(250), "20260104_000000_a").unwrap();
    assert_eq!(
        file_names(&dir),
        [
            "20260103_000000_a.log",
            "20260103_000000_a.raw",
            "20260104_000000_a.log",
            "20260104_000000_a.raw"
        ]
    );
    prune_sessions(&dir, limits(50), "20260104_000000_a").unwrap();
    assert_eq!(
        file_names(&dir),
        ["20260104_000000_a.log", "20260104_000000_a.raw"]
    );
    let _ = fs::remove_dir_all(&dir);
}

/// The names of the files in `dir` and in its sessions' folders (MAX-175)
fn file_names(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            names.extend(file_names(&path));
        } else {
            names.push(path.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    names.sort();
    names
}

/// Where `name` goes in the session folder `dir`: a session file (`<stem>.log|raw|meta`)
/// in its stem's folder, anything else in `dir` (MAX-175)
fn at(dir: &Path, name: &str) -> PathBuf {
    match name.rsplit_once('.') {
        Some((stem, extension @ ("log" | "raw" | "meta"))) => session_file(dir, stem, extension),
        _ => dir.join(name),
    }
}

fn put(dir: &Path, name: &str, content: impl AsRef<[u8]>) {
    let path = at(dir, name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// MAX-148: empty sessions (an empty or missing `.raw`) are removed before counting, so
/// launches that received nothing don't push out the real ones; the session just started
/// stays, empty as it is.
/// How: 2 real sessions between 3 empty ones, keep 2, the newest empty one current.
#[test]
fn prune_removes_empty_sessions_first() {
    let dir = temp_dir("prune_empty");
    fs::create_dir_all(&dir).unwrap();
    for (name, content) in [
        ("20260101_000000_a.raw", "x"),
        ("20260101_000000_a.log", "x"),
        ("20260102_000000_a.raw", ""),
        ("20260102_000000_a.meta", "x"),
        ("20260103_000000_a.raw", "x"),
        ("20260104_000000_a.meta", "x"),
        ("20260104_000000_a.log", ""),
        ("20260105_000000_a.raw", ""),
    ] {
        put(&dir, name, content);
    }
    prune_sessions(&dir, SessionLimits::keep(2), "20260105_000000_a").unwrap();
    assert_eq!(
        file_names(&dir),
        ["20260103_000000_a.raw", "20260105_000000_a.raw"]
    );

    // with room for 3: both real sessions stay, the empty ones still go
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (name, content) in [
        ("20260101_000000_a.raw", "x"),
        ("20260102_000000_a.raw", ""),
        ("20260103_000000_a.raw", "x"),
        ("20260104_000000_a.raw", ""),
    ] {
        put(&dir, name, content);
    }
    prune_sessions(&dir, SessionLimits::keep(3), "20260104_000000_a").unwrap();
    assert_eq!(
        file_names(&dir),
        [
            "20260101_000000_a.raw",
            "20260103_000000_a.raw",
            "20260104_000000_a.raw"
        ]
    );
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-148: a session still running elsewhere (its `.raw` locked) is never pruned, empty
/// or old; once its lock is gone, it is. A session backup holds that lock while it runs.
/// How: an empty session locked as another maxicom would, keep 1; then a real session backup.
#[test]
fn prune_keeps_a_running_session() {
    let dir = temp_dir("prune_running");
    fs::create_dir_all(&dir).unwrap();
    let other = at(&dir, "20260101_000000_other.raw");
    put(&dir, "20260101_000000_other.raw", "");
    put(&dir, "20260102_000000_mine.raw", "");
    let lock = File::open(&other).unwrap();
    lock.try_lock().unwrap();
    prune_sessions(&dir, SessionLimits::keep(1), "20260102_000000_mine").unwrap();
    assert!(other.exists());
    drop(lock);
    prune_sessions(&dir, SessionLimits::keep(1), "20260102_000000_mine").unwrap();
    assert!(!other.exists());

    let mut recorder = Recorder::default();
    recorder
        .start_session(&dir, &device("x"), &CaptureFormat::default())
        .unwrap();
    let session = file_names(&dir)
        .into_iter()
        .find_map(|n| n.strip_suffix("_x.raw").map(|stem| format!("{stem}_x")))
        .unwrap();
    assert!(is_running(&dir.join(&session)));
    drop(recorder);
    assert!(!is_running(&dir.join(&session)));
    let _ = fs::remove_dir_all(&dir);
}

/// Writes a session of `stem` in `dir` as `start_session` would, with `raw` received.
fn write_session(dir: &Path, stem: &str, device: &CaptureDevice, raw: &[u8]) {
    fs::create_dir_all(dir).unwrap();
    let meta = RecordingMeta {
        version: SESSION_META_VERSION,
        started: 1_700_000_000,
        name: None,
        profiles: Vec::new(),
        device: device.clone(),
        text: CaptureFormat::default(),
        terminal: None,
    };
    put(
        dir,
        &format!("{stem}.meta"),
        toml::to_string(&meta).unwrap(),
    );
    put(dir, &format!("{stem}.log"), "");
    put(dir, &format!("{stem}.raw"), raw);
}

/// A meta file as maxicom wrote it before MAX-156 (version 1, the line settings at the top
/// of `[device]`), kept as text: later versions must read it the same
const META_V1: &str = r#"version = 1
started = 1700000000

[device]
host = "board-host"
port = "/dev/ttyUSB0"
baud = 115200
char_size = "bits8"
parity = "none"
stop_bits = "one"
encoding = "utf8"

[text]
timestamp = "[%H:%M:%S%.3f]"
tx_mark = "> "
"#;

/// MAX-156: a version 1 meta reads back as a serial session with its line settings, and a
/// serial session still writes the same file.
/// How: the saved v1 text, read then written again.
#[test]
fn meta_v1_still_reads() {
    let meta: RecordingMeta = toml::from_str(META_V1).unwrap();
    assert_eq!(meta.device.address.to_string(), "/dev/ttyUSB0");
    assert_eq!(toml::to_string(&meta).unwrap(), META_V1);
}

/// MAX-156: a TCP session has no line settings in its meta, reads back without them, and
/// restores only on the same address: never on a serial port, nor on another address.
/// How: a TCP session's meta text, then the last session for three devices.
#[test]
fn tcp_sessions_match_their_address_only() {
    let dir = temp_dir("tcp_sessions");
    let tcp = device("tcp://192.168.1.50:4000");
    assert_eq!(tcp.line, None);
    write_session(&dir, "20260101_000000_192.168.1.50_4000", &tcp, b"rx");
    let meta = fs::read_to_string(at(&dir, "20260101_000000_192.168.1.50_4000.meta")).unwrap();
    assert!(!meta.contains("baud") && !meta.contains("parity"), "{meta}");

    assert_eq!(
        found_stem(&dir, &tcp, None).as_deref(),
        Some("20260101_000000_192.168.1.50_4000")
    );
    assert_eq!(
        found_stem(&dir, &device("tcp://192.168.1.51:4000"), None),
        None
    );
    let serial = CaptureDevice {
        line: device("/dev/ttyUSB0").line,
        ..tcp.clone()
    };
    assert_eq!(found_stem(&dir, &serial, None), None);
    let _ = fs::remove_dir_all(&dir);

    // a real session backup names its files after the address, which reads back whole
    let dir = temp_dir("tcp_session");
    let session = crate::capture::tests::write_test_session(
        &dir,
        "tcp://192.168.1.50:4000",
        &CaptureFormat::default(),
        b"rx\n",
        b"",
    );
    assert_eq!(session.port_tag(), "192.168.1.50_4000");
    assert_eq!(session.meta.unwrap().device.line, None);
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-156: a meta whose line settings don't fit its kind of link is broken, not a session
/// of the other kind: a serial meta missing a line field (serde would read it as no line
/// settings), or a TCP meta with line settings.
/// How: the v1 text without `parity`, then with a `tcp://` port.
#[test]
fn meta_with_the_wrong_line_is_broken() {
    let dir = temp_dir("broken_line");
    fs::create_dir_all(&dir).unwrap();
    let cases = [
        (
            "20260101_000000_ttyUSB0",
            META_V1.replace("parity = \"none\"\n", ""),
        ),
        (
            "20260102_000000_192.168.1.50_4000",
            META_V1.replace("/dev/ttyUSB0", "tcp://192.168.1.50:4000"),
        ),
    ];
    for (stem, text) in &cases {
        put(&dir, &format!("{stem}.meta"), text);
        put(&dir, &format!("{stem}.raw"), "rx");
    }
    let sessions = list_sessions(&dir).unwrap();
    assert_eq!(sessions.len(), 2);
    assert!(sessions.iter().all(|session| session.meta.is_none()));
    let _ = fs::remove_dir_all(&dir);
}

fn found_stem(dir: &Path, device: &CaptureDevice, max_age: Option<Duration>) -> Option<String> {
    let session = find_last_session(dir, device, max_age)?;
    Some(session.raw_path()?.file_stem()?.to_str()?.to_string())
}

/// MAX-148: the last session found is the newest one on the same device that received
/// something; another host, port, baud or encoding, an empty session, an unknown meta
/// version or a broken meta file never match.
/// How: sessions from oldest to newest, each newer one failing one check.
#[test]
fn last_session_matches_the_device() {
    let dir = temp_dir("last_session");
    let mine = device("/dev/ttyUSB0");
    write_session(&dir, "20260101_000000_ttyUSB0", &mine, b"old");
    write_session(&dir, "20260102_000000_ttyUSB0", &mine, b"good");
    let other_host = CaptureDevice {
        host: format!("{}-other", mine.host),
        ..mine.clone()
    };
    write_session(&dir, "20260103_000000_ttyUSB0", &other_host, b"x");
    // ended an hour ago: another machine's session written lately runs there (MAX-321)
    backdate(&dir, "20260103_000000_ttyUSB0.raw", 3600);
    write_session(
        &dir,
        "20260104_000000_ttyUSB1",
        &device("/dev/ttyUSB1"),
        b"x",
    );
    let other_baud = CaptureDevice {
        line: mine.line.map(|line| CaptureLine { baud: 9600, ..line }),
        ..mine.clone()
    };
    write_session(&dir, "20260105_000000_ttyUSB0", &other_baud, b"x");
    let other_encoding = CaptureDevice {
        encoding: TextEncoding::Latin1,
        ..mine.clone()
    };
    write_session(&dir, "20260106_000000_ttyUSB0", &other_encoding, b"x");
    write_session(&dir, "20260107_000000_ttyUSB0", &mine, b"");
    write_session(&dir, "20260108_000000_ttyUSB0", &mine, b"x");
    let meta = at(&dir, "20260108_000000_ttyUSB0.meta");
    let next_version = fs::read_to_string(&meta)
        .unwrap()
        .replace("version = 1", "version = 2");
    fs::write(&meta, next_version).unwrap();
    write_session(&dir, "20260109_000000_ttyUSB0", &mine, b"x");
    put(&dir, "20260109_000000_ttyUSB0.meta", "not toml [");

    let session = find_last_session(&dir, &mine, None).unwrap();
    assert_eq!(
        session.raw_path(),
        Some(at(&dir, "20260102_000000_ttyUSB0.raw").as_path())
    );
    assert_eq!(
        session.text_path(),
        Some(at(&dir, "20260102_000000_ttyUSB0.log").as_path())
    );
    assert_eq!(session.raw_len, 4);
    assert_eq!(session.started.unwrap().as_second(), 1_700_000_000);
    assert_eq!(
        found_stem(&dir, &other_host, None).as_deref(),
        Some("20260103_000000_ttyUSB0")
    );
    assert_eq!(found_stem(&dir, &device("/dev/ttyACM0"), None), None);
    let _ = fs::remove_dir_all(&dir);
}

/// The file `name` of the session folder `dir` last changed `secs` ago
fn backdate(dir: &Path, name: &str, secs: u64) {
    File::options()
        .write(true)
        .open(at(dir, name))
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(secs))
        .unwrap();
}

/// MAX-148: `max_age` is checked on when the session last received (its raw file's time),
/// so a long session that started long ago still restores.
/// How: the raw file's time set 2 hours back, then 1 and 3 hours of max age.
#[test]
fn last_session_max_age_uses_the_last_write() {
    let dir = temp_dir("last_session_age");
    let mine = device("/dev/ttyUSB0");
    write_session(&dir, "20260101_000000_ttyUSB0", &mine, b"x");
    backdate(&dir, "20260101_000000_ttyUSB0.raw", 2 * 3600);
    let hours = |h: u64| Some(Duration::from_secs(h * 3600));
    assert_eq!(found_stem(&dir, &mine, hours(1)), None);
    assert_eq!(
        found_stem(&dir, &mine, hours(3)).as_deref(),
        Some("20260101_000000_ttyUSB0")
    );
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-148: the session's meta file holds the device, so its session is found again.
/// How: a session backup started and fed, then dropped, then looked up.
#[test]
fn session_is_found_again() {
    let dir = temp_dir("session_meta");
    let mine = device("/dev/ttyUSB0");
    let mut recorder = Recorder::default();
    let text = CaptureFormat {
        timestamp: Some("[%H:%M]".to_string()),
        tx_mark: None,
    };
    recorder.start_session(&dir, &mine, &text).unwrap();
    record(&mut recorder, b"hello\n");
    drop(recorder);
    let session = find_last_session(&dir, &mine, None).unwrap();
    assert_eq!(session.meta.as_ref().unwrap().text, text);
    let raw_path = session.raw_path().unwrap();
    assert!(raw_path.to_string_lossy().ends_with("_ttyUSB0.raw"));
    assert_eq!(session.raw_len, 6);
    let log = fs::read_to_string(session.text_path().unwrap()).unwrap();
    assert!(log.ends_with("] hello\n"), "{log:?}");
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-148: two session backups started in the same second on one port stay two sessions, the
/// second one newer: a relaunch never appends to the last session nor overwrites its meta.
#[test]
fn sessions_in_one_second_stay_apart() {
    let dir = temp_dir("same_second");
    let first = write_test_session(&dir, "/dev/x", &CaptureFormat::default(), b"one\r\n", b"");
    std::thread::sleep(Duration::from_millis(2));
    let second = write_test_session(&dir, "/dev/x", &CaptureFormat::default(), b"two\r\n", b"");
    assert_ne!(first.stem, second.stem);
    assert!(second.stem > first.stem);
    let sessions = list_sessions(&dir).unwrap();
    assert_eq!(sessions.len(), 2);
    assert_eq!(sessions[0].stem, second.stem);
    assert_eq!(sessions[0].port_tag(), "x");
    assert_eq!(sessions[1].raw_len, 5);
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-199: a session started after the clock went back (WSL2 steps it when it syncs with
/// Windows) is named 1 ms after the newest one, so it's still the last session; otherwise
/// it's named after now. Names from before the milliseconds (MAX-148) don't count.
/// Regression: the later session sorted first, and the restore took an older one.
/// How: a session named an hour ahead, then one started now; then `session_start` with no
/// folder, an older session only, and an old-style name far ahead.
#[test]
fn a_clock_gone_back_still_names_the_session_last() {
    let dir = temp_dir("clock_back");
    let ahead = clock::format(Timestamp::now() + SignedDuration::from_hours(1), STEM_TIME);
    put(&dir, &format!("{ahead}_x.raw"), "one\r\n");
    let second = write_test_session(&dir, "/dev/x", &CaptureFormat::default(), b"two\r\n", b"");
    let after =
        civil::DateTime::strptime(STEM_TIME, &ahead).unwrap() + SignedDuration::from_millis(1);
    assert!(
        second
            .stem
            .starts_with(&after.strftime(STEM_TIME).to_string()),
        "{} after {ahead}",
        second.stem
    );
    assert_eq!(list_sessions(&dir).unwrap()[0].stem, second.stem);
    let _ = fs::remove_dir_all(&dir);

    let now = Timestamp::now();
    assert_eq!(session_start(&dir, now), now);
    put(&dir, "20200101_120000000_x.raw", "old");
    assert_eq!(session_start(&dir, now), now);
    put(&dir, "29990101_120000_old.raw", "old");
    assert_eq!(session_start(&dir, now), now);
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-148: the session list has every session, the newest first, with its meta when it
/// has one (else the start comes from its name), its size (`.log` and `.raw`), its last
/// write and whether it runs; other files aren't sessions, and no folder is no session.
/// How: a session with a meta, one from before MAX-148, a running session backup and a note.
#[test]
fn sessions_are_listed() {
    let dir = temp_dir("list_sessions");
    assert!(list_sessions(&dir).unwrap().is_empty());
    let with_meta = write_test_session(
        &dir,
        "/dev/ttyUSB0",
        &CaptureFormat::default(),
        b"abc\r\n",
        b"",
    );
    put(&dir, "20200101_120000_old.log", "old\n");
    put(&dir, "20200101_120000_old.raw", "old\r\n");
    put(&dir, "notes.txt", "x");
    let mut running = Recorder::default();
    running
        .start_session(&dir, &device("live"), &CaptureFormat::default())
        .unwrap();

    let entries = list_sessions(&dir).unwrap();
    // the two new sessions may share their second: only the old one's place is sure
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[2].port_tag(), "old");
    let by_tag = |tag| entries.iter().find(|e| e.port_tag() == tag).unwrap();
    let (live, usb, old) = (by_tag("live"), by_tag("ttyUSB0"), by_tag("old"));
    assert!(live.running && !usb.running && !old.running);

    let meta = usb.meta.as_ref().unwrap();
    assert_eq!(meta.device.address.to_string(), "/dev/ttyUSB0");
    assert_eq!(meta.text, CaptureFormat::default());
    assert_eq!(usb.started, with_meta.started);
    assert_eq!(usb.ended, with_meta.ended);
    assert_eq!(usb.raw_len, 5);
    // all its files: the `.log`, the `.raw`, the `.meta` and the `.times` (MAX-175)
    let files_size = |session: &Session| -> u64 {
        let files = session.files.iter();
        files.map(|path| fs::metadata(path).unwrap().len()).sum()
    };
    assert_eq!(usb.size, files_size(usb));
    assert!(usb.size > 4 + 5);
    assert_eq!(usb.files.len(), 4);
    assert_eq!(usb.folder, usb.files[0].parent().unwrap());
    assert_eq!(usb.text_path(), with_meta.text_path());

    assert_eq!(old.meta, None);
    let old_start = clock::from_local(civil::date(2020, 1, 1).at(12, 0, 0, 0)).unwrap();
    assert_eq!(old.started, Some(old_start));
    assert_eq!(old.size, 4 + 5);
    drop(running);
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-148: deleting a session removes its files only, and is refused while it runs;
/// deleting all keeps the running ones and says what it did.
/// How: two past sessions, a running session backup and a note.
#[test]
fn sessions_are_deleted_but_running_ones() {
    let dir = temp_dir("delete_sessions");
    write_test_session(&dir, "/dev/a", &CaptureFormat::default(), b"aa\r\n", b"");
    write_test_session(&dir, "/dev/b", &CaptureFormat::default(), b"bbb\r\n", b"");
    put(&dir, "notes.txt", "x");
    let mut running = Recorder::default();
    running
        .start_session(&dir, &device("live"), &CaptureFormat::default())
        .unwrap();

    let entries = list_sessions(&dir).unwrap();
    let live = entries.iter().find(|e| e.running).unwrap();
    assert!(delete_session(live).is_err());
    assert!(live.files.iter().all(|path| path.exists()));

    let a = entries.iter().find(|e| e.port_tag() == "a").unwrap();
    delete_session(a).unwrap();
    assert!(a.files.iter().all(|path| !path.exists()));

    let entries = list_sessions(&dir).unwrap();
    let deleted: u64 = (entries.iter().filter(|e| !e.running))
        .map(|e| e.size)
        .sum();
    let done = std::sync::atomic::AtomicUsize::new(0);
    let report = delete_sessions(&entries, &done);
    assert_eq!((report.deleted, report.running), (1, 1));
    // the running one counted too: gone through, kept (MAX-320)
    assert_eq!(done.into_inner(), 2);
    assert_eq!(report.size, deleted);
    assert!(report.error.is_none());
    let left: Vec<_> = list_sessions(&dir).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].port_tag(), "live");
    assert!(dir.join("notes.txt").exists());
    drop(running);
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-202: with no `keep` (the default), only the size limits the folder, and pruning says
/// what the limits removed: how many, their size, the newest one. The empty sessions it
/// removes first aren't in the report, and nothing past the limits leaves an empty report.
/// How: 4 sessions of 100 bytes and an empty one, the newest current, no `keep`; no limit
/// at all, then 250 bytes.
#[test]
fn prune_reports_what_the_limits_removed() {
    let dir = temp_dir("prune_report");
    fs::create_dir_all(&dir).unwrap();
    for day in 1..=4 {
        put(&dir, &format!("2026010{day}_000000_a.raw"), [b'x'; 60]);
        put(&dir, &format!("2026010{day}_000000_a.log"), [b'x'; 40]);
    }
    put(&dir, "20260102_120000_a.raw", "");
    let limits = |max_size| SessionLimits {
        keep: None,
        max_size,
    };
    let report = prune_sessions(&dir, limits(None), "20260104_000000_a").unwrap();
    assert_eq!(report, PruneReport::default());
    assert_eq!(file_names(&dir).len(), 8);

    let report = prune_sessions(&dir, limits(Some(250)), "20260104_000000_a").unwrap();
    assert_eq!(
        report,
        PruneReport {
            removed: 2,
            size: 200,
            newest: Some("20260102_000000_a".to_string()),
        }
    );
    assert_eq!(report.newest_day().as_deref(), Some("2026-01-02"));
    assert_eq!(
        file_names(&dir),
        [
            "20260103_000000_a.log",
            "20260103_000000_a.raw",
            "20260104_000000_a.log",
            "20260104_000000_a.raw"
        ]
    );
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-202: by default the folder is limited by its size alone; `keep` 0 means no count
/// limit (it used to keep only the new session).
/// How: the default settings, then `keep` 5.
#[test]
fn default_limits_are_the_size_alone() {
    let mut sessions = crate::configs::settings::SessionsConfig::default();
    assert_eq!(
        sessions.limits(),
        SessionLimits {
            keep: None,
            max_size: Some(5 << 30),
        }
    );
    sessions.keep = 5;
    assert_eq!(sessions.limits().keep, Some(5));
}

/// MAX-213: a session's name is kept in its meta, which reads the same without one (a meta from
/// before, written with none too). Naming a finished session changes only that; a running one
/// is refused, as its recording rewrites its meta. Typed text keeps one printable line, and
/// nothing left takes the name away.
/// How: a session written and named, read back from the folder; then a running one.
#[test]
fn session_names() {
    let dir = temp_dir("session_names");
    let text = CaptureFormat::default();
    let session = write_test_session(&dir, "/dev/ttyUSB0", &text, b"data\r\n", b"");
    assert_eq!(session.name(), None);
    let meta = fs::read_to_string(folder_file(&session.folder, "meta")).unwrap();
    assert!(!meta.contains("name"), "{meta}");

    name_finished_session(&session, Some("boot test".into())).unwrap();
    let named = list_sessions(&dir).unwrap().remove(0);
    assert_eq!(named.name(), Some("boot test"));
    assert_eq!(
        named.meta.as_ref().map(|meta| &meta.device),
        session.meta.as_ref().map(|meta| &meta.device)
    );
    assert_eq!(named.ended, session.ended);
    name_finished_session(&named, None).unwrap();
    assert_eq!(list_sessions(&dir).unwrap().remove(0).name(), None);

    assert_eq!(
        clean_session_name("  boot\x1b[31m\ttest\n "),
        Some("boot[31mtest".to_string())
    );
    assert_eq!(clean_session_name(" \t "), None);

    let device = device("/dev/ttyUSB1");
    let mut recorder = Recorder::default();
    recorder.start_session(&dir, &device, &text).unwrap();
    let running = list_sessions(&dir).unwrap().remove(0);
    assert!(running.running);
    assert!(name_finished_session(&running, Some("no".into())).is_err());
    drop(recorder);
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-304: a session's `.comments` file is one of its files: its size counts in the
/// session's, for the browser and the pruning by size, and it goes with the session; the
/// temporary file a write renames over it isn't counted.
/// How: a session with a `.comments` file and a leftover `.comments.tmp`, listed, then pruned
/// by a size it doesn't fit.
#[test]
fn comments_file_is_a_session_file() {
    let dir = temp_dir("comments_file");
    let session = write_test_session(&dir, "/dev/a", &CaptureFormat::default(), b"x\r\n", b"");
    let comments = folder_file(&session.folder, "comments");
    fs::write(&comments, "{}\n").unwrap();
    fs::write(comments.with_extension("comments.tmp"), "{}\n").unwrap();
    let before = session.size;

    let listed = list_sessions(&dir).unwrap();
    assert!(listed[0].files.contains(&comments));
    assert_eq!(listed[0].size, before + 3);

    let limits = SessionLimits {
        keep: None,
        max_size: Some(1),
    };
    let report = prune_sessions(&dir, limits, "another").unwrap();
    assert_eq!((report.removed, report.size), (1, before + 3));
    assert!(!session.folder.exists());
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-320: a pipe in place of a session's `.meta` or `.raw` is no file of it: the listing
/// never opens it, which would wait for a writer forever, and the session still lists.
/// How: a session whose `.meta` and `.raw` are pipes, listed on a thread with a time limit.
#[cfg(unix)]
#[test]
fn pipes_never_block_the_listing() {
    let dir = temp_dir("pipes");
    let folder = dir.join("20261201_120000000_ttyUSB0");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder_file(&folder, "log"), "a line\n").unwrap();
    for extension in ["meta", "raw"] {
        let path = std::ffi::CString::new(
            folder_file(&folder, extension)
                .into_os_string()
                .into_encoded_bytes(),
        )
        .unwrap();
        // SAFETY: a valid C string for the path
        assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
    }
    let (done, listed) = std::sync::mpsc::channel();
    let listing = dir.clone();
    std::thread::spawn(move || done.send(list_sessions(&listing).unwrap()));
    let sessions = listed
        .recv_timeout(Duration::from_secs(5))
        .expect("the listing hangs");
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].meta, None);
    assert_eq!(sessions[0].raw_path(), None);
    assert!(!sessions[0].running);
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-321: where the session folder is shared and its locks aren't (a network drive with
/// `nolock`), another machine's session runs while its `.raw` changed in the last
/// `ALIVE_ELSEWHERE` (its backup touches it every minute): the listing says so, pruning keeps
/// it, a delete is refused. Once quiet longer, it's a finished session. This machine's own
/// sessions go by the lock alone.
/// How: another host's session and this host's, both just written, none locked; then the
/// other's `.raw` set 11 minutes back.
#[test]
fn another_machines_session_runs_while_alive() {
    let dir = temp_dir("alive_elsewhere");
    let mine = device("/dev/ttyUSB0");
    let theirs = CaptureDevice {
        host: format!("{}-other", mine.host),
        ..mine.clone()
    };
    write_session(&dir, "20260101_000000_ttyUSB0", &theirs, b"x");
    write_session(&dir, "20260102_000000_ttyUSB0", &mine, b"x");
    let running = |dir: &Path| -> Vec<(String, bool)> {
        let mut sessions: Vec<_> = (list_sessions(dir).unwrap().into_iter())
            .map(|session| (session.stem, session.running))
            .collect();
        sessions.sort();
        sessions
    };
    assert_eq!(
        running(&dir),
        [
            ("20260101_000000_ttyUSB0".to_string(), true),
            ("20260102_000000_ttyUSB0".to_string(), false),
        ]
    );
    let theirs_session = read_one_session(&dir, "20260101_000000_ttyUSB0").unwrap();
    assert!(delete_session(&theirs_session).is_err());
    prune_sessions(&dir, SessionLimits::keep(0), "none").unwrap();
    assert_eq!(
        running(&dir),
        [("20260101_000000_ttyUSB0".to_string(), true)]
    );

    backdate(&dir, "20260101_000000_ttyUSB0.raw", 11 * 60);
    assert_eq!(
        running(&dir),
        [("20260101_000000_ttyUSB0".to_string(), false)]
    );
    prune_sessions(&dir, SessionLimits::keep(0), "none").unwrap();
    assert!(running(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}
