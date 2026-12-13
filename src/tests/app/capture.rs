//! Recordings, the session restore and its dialog, on an app with no real link.
use std::time::Duration;

use super::*;
use crate::{
    app::tests::{app, record_full_meta, run_line, set_line, texts, toasts},
    capture::RecordingMeta,
    comments::{Comment, CommentSource, Fold, FoldTarget, read_saved, saved_line},
    configs::DualBufferMode,
    inputs::{Action, AppAction, DialogAction},
    link::LinkConfig,
};

/// MAX-147: a text recording gets what is received in terminal mode too, even when line
/// mode isn't fed (it used to go quiet there).
/// How: `ActiveOnly` buffering in terminal mode, a text recording, one line received.
#[test]
fn text_recording_follows_rx_in_terminal_mode() {
    let mut app = app();
    app.settings.mode = Mode::Terminal;
    app.settings.dual_mode_buffering = DualBufferMode::ActiveOnly;
    app.settings.capture.timestamp = false;
    let path =
        std::env::temp_dir().join(format!("maxicom_test_{}_app_text.log", std::process::id()));
    let _ = std::fs::remove_file(&path);
    app.recorder
        .start_text(&path, false, app.capture_source())
        .unwrap();

    app.feed_rx(b"seen\r\n");
    app.recorder.stop();
    assert!(app.line_mode.history().is_empty());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "seen\n");
    let _ = std::fs::remove_file(&path);
}

/// MAX-147: sent lines are recorded in line mode after `capture.tx_mark`, not in terminal
/// mode nor with `capture.record_tx` off.
/// How: a text recording, one send in each case, then one with the mark "TX: " and one
/// with no mark.
#[test]
fn tx_is_recorded_in_line_mode_only() {
    let mut app = app();
    app.settings.capture.timestamp = false;
    let path = std::env::temp_dir().join(format!("maxicom_test_{}_app_tx.log", std::process::id()));
    let _ = std::fs::remove_file(&path);
    app.recorder
        .start_text(&path, false, app.capture_source())
        .unwrap();

    app.settings.mode = Mode::Line;
    app.record_tx(b"line\r\n");
    app.settings.mode = Mode::Terminal;
    app.record_tx(b"terminal\r");
    app.settings.mode = Mode::Line;
    app.settings.capture.record_tx = false;
    app.record_tx(b"off\r\n");
    app.settings.capture.record_tx = true;
    app.settings.capture.tx_mark = "TX: ".to_string();
    app.record_tx(b"marked\r\n");
    app.settings.capture.tx_mark = String::new();
    app.record_tx(b"bare\r\n");
    app.recorder.stop();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "> line\nTX: marked\nbare\n"
    );
    let _ = std::fs::remove_file(&path);
}

/// MAX-175: one recording at a time: `record` (the `REC` click) opens the dialog on the
/// mode's stream (text in line mode, full in terminal mode) when none runs, else stops it;
/// starting one stops the other, and `REC` is on with either.
/// How: `record` in each mode, then a text recording replaced by a full one, `record`.
#[test]
fn one_recording_at_a_time() {
    let mut app = app();
    let temp = |name: &str| {
        std::env::temp_dir().join(format!("maxicom_test_{}_{name}", std::process::id()))
    };
    let open_dialog = |app: &App| match app.overlay() {
        Some(Overlay::FilePath(dialog)) => Some(dialog.stream),
        _ => None,
    };
    for (mode, stream) in [(Mode::Line, Stream::Text), (Mode::Terminal, Stream::Full)] {
        app.settings.mode = mode;
        app.update(Action::App(AppAction::ToggleRecording));
        assert_eq!(open_dialog(&app), Some(stream));
        app.close_overlay();
    }

    app.recorder
        .start_text(&temp("act.log"), false, app.capture_source())
        .unwrap();
    assert_eq!(app.recording(), Some(Stream::Text));
    let text = CaptureFormat::default();
    app.recorder
        .start_full(&temp("act"), false, app.capture_source(), &text)
        .unwrap();
    assert_eq!(app.recording(), Some(Stream::Full));
    app.update(Action::App(AppAction::ToggleRecording));
    assert_eq!(app.recording(), None);
    assert!(app.overlay().is_none());
    let _ = std::fs::remove_file(temp("act.log"));
    let _ = std::fs::remove_dir_all(temp("act"));
}

/// MAX-219: `record-start` starts a recording without the dialog: text to `<path>.log`, full
/// to the folder `<path>`, the dialog's name in `[capture]`'s folder without a path. It
/// refuses while one runs, stopping its chain; `record-stop` stops it, and does nothing when
/// none runs.
/// How: a text recording to a temp path, a second start refused, the stop twice; then a full
/// one by its default name in a temp folder.
#[test]
fn record_start_and_stop() {
    let mut app = app();
    let dir = std::env::temp_dir().join(format!("maxicom_test_{}_rec", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let run = |app: &mut App, line: &str| {
        app.jobs.push(
            crate::commands::Origin::Input,
            crate::commands::parse(line).unwrap(),
        );
        while let Some((caller, action)) = app.next_command_action(std::time::Instant::now()) {
            app.dispatch_from(&caller, action);
        }
    };
    let last = |app: &App| toasts(app).last().cloned().unwrap_or_default();
    // forward slashes: a backslash escapes on the command line (Windows paths)
    let base = dir.join("act").display().to_string().replace('\\', "/");

    run(&mut app, &format!("record-start text {base}"));
    assert_eq!(app.recording(), Some(Stream::Text));
    assert!(dir.join("act.log").is_file());
    run(&mut app, "record-start full; send x");
    assert_eq!(app.recording(), Some(Stream::Text));
    assert_eq!(
        last(&app),
        "record-start: recording text already (record-stop stops it) (1 more not run)"
    );
    run(&mut app, "record-stop");
    assert_eq!(app.recording(), None);
    assert_eq!(last(&app), "Stopped recording text");
    run(&mut app, "record-stop");
    assert_eq!(last(&app), "Stopped recording text", "nothing more");

    app.settings.capture.dir = dir.clone();
    app.settings.capture.name = "default".to_string();
    run(&mut app, "record-start full");
    assert_eq!(app.recording(), Some(Stream::Full));
    assert!(dir.join("default").is_dir());
    assert!(app.overlay().is_none());
    run(&mut app, "record-stop");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-148: a restore puts the session's last lines in line mode, then the separator; the
/// terminal gets the raw bytes, back on the main screen. Nothing goes to the new session or
/// the stats. MAX-175: line mode is cut from the raw bytes, so a sent line isn't restored,
/// and the lines get their times from the session's `.times`; a last line not ended is
/// one too.
/// How: a session with "> " marks and times, ending in the alternate screen; an app with
/// its own session backup restores it.
#[test]
fn restore_fills_both_modes_and_records_nothing() {
    let base = std::env::temp_dir().join(format!("maxicom_test_{}_restore", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let text = CaptureFormat {
        timestamp: Some("[%H:%M:%S%.3f]".to_string()),
        tx_mark: Some("> ".to_string()),
    };
    let session = crate::capture::tests::write_test_session(
        &base.join("old"),
        "/dev/ttyUSB0",
        &text,
        b"one\r\ntwo\r\n\x1b[?1049h\x1b[?1hvim",
        b"cmd\r\n",
    );

    let mut app = app();
    app.terminal_mode.set_vt100_size(24, 80);
    app.start_session(Some(base.join("new")));
    app.restore_session(&session).unwrap();

    let history: Vec<_> = app.line_mode.history().iter().collect();
    let texts = texts(&app);
    assert_eq!(texts[..3], ["one", "two", "\x1b[?1049h\x1b[?1hvim"]);
    assert_eq!(texts[3], "── restored", "{texts:?}");
    assert!(history[..3].iter().all(|e| e.timestamp.is_some()));
    assert_eq!(history[3].timestamp, None);
    // the live view starts on the separator (MAX-176)
    let floor = app.line_mode.view_floor().map(|floor| floor.line_idx);
    assert_eq!(floor, Some(3));

    let screen = app.terminal_mode.vt100_screen();
    assert!(!screen.alternate_screen() && !screen.application_cursor());
    assert!(screen.contents().starts_with("── restored: ttyUSB0, "));
    let lines = app.terminal_mode.all_text_lines();
    let separator = lines
        .iter()
        .position(|l| l.starts_with("── restored"))
        .unwrap();
    assert_eq!(lines[separator - 2..separator], ["one", "two"], "{lines:?}");
    assert_eq!(app.stats.rx(), 0);

    drop(app);
    for entry in std::fs::read_dir(base.join("new")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext != "meta") {
            assert_eq!(std::fs::read(&path).unwrap(), b"", "{path:?}");
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// MAX-175: line mode restored shows what it showed live: the same entries, no blank or
/// repeated row for the lines sent in line mode (the session's `.log` has them, marked).
/// How: a shell-like exchange (an empty Enter, `ls`, zsh's mode resets) fed live to one
/// app and recorded with its sent lines in a session, restored in another.
#[test]
fn restored_line_mode_is_what_live_showed() {
    let dir = crate::capture::tests::temp_dir("restore_as_live");
    let rx: &[u8] = b"$ \x1b[?1l\x1b>\x1b[?2004l\r\r\n$ ls\x1b[?2004l\r\r\nfile\r\n";
    let mut live = app();
    live.feed_rx(rx);
    let session = crate::capture::tests::write_test_session(
        &dir,
        "/dev/ttyUSB0",
        &CaptureFormat {
            timestamp: None,
            tx_mark: Some("> ".to_string()),
        },
        rx,
        b"\r\nls\r\n",
    );
    let mut restored = app();
    restored.restore_session(&session).unwrap();
    let mut restored_texts = texts(&restored);
    assert_eq!(restored_texts.pop().as_deref(), Some("── restored"));
    assert_eq!(restored_texts, texts(&live));
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-304: a restore and a group load keep in the RX stream the bytes as received, add CR /
/// add LF applied on the way to the terminal only, as live: the stream holds the session's
/// `.raw` bytes, so an offset in it is one in the `.raw`. The terminal shows what live showed.
/// How: a device ending lines with a lone CR, add LF on; restored in one app, loaded as a
/// group of two in another, fed live to a third.
#[test]
fn restored_stream_is_the_raw_bytes() {
    let dir = crate::capture::tests::temp_dir("restored_stream_raw");
    let text = CaptureFormat::default();
    let (one, two): (&[u8], &[u8]) = (b"one\rtwo\r", b"three\rfour");
    let write = crate::capture::tests::write_test_session;
    let first = write(&dir.join("a"), "/dev/a", &text, one, b"");
    let second = write(&dir.join("b"), "/dev/a", &text, two, b"");
    let stream = |app: &App| app.rx_bytes.bytes(app.rx_bytes.start()..app.rx_bytes.end());
    let rows = |app: &mut App| {
        let mut rows = app.terminal_mode.all_text_lines();
        rows.retain(|row| !row.is_empty() && !row.starts_with("──"));
        rows
    };
    let with_add_lf = || {
        let mut app = app();
        app.settings.add_lf = true;
        app
    };

    let mut live = with_add_lf();
    live.settings.mode = Mode::Terminal;
    live.feed_rx(one);
    assert_eq!(rows(&mut live), ["one", "two"]);

    let mut restored = with_add_lf();
    restored.restore_session(&first).unwrap();
    assert_eq!(stream(&restored), one);
    assert_eq!(rows(&mut restored), rows(&mut live));

    let mut grouped = with_add_lf();
    grouped.load_group(&[first, second], 1000);
    assert_eq!(stream(&grouped), [one, two].concat());
    assert_eq!(rows(&mut grouped), ["one", "two", "three", "four"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-304: a group load puts each byte in the RX stream once, the most either mode reads:
/// line mode's lines hold their offsets in it, a session only terminal mode reads gives line
/// mode none, terminal mode shows all.
/// How: three sessions of two lines; a line history of 3 (its separator and the newest
/// session's two lines), terminal mode reading all three.
#[test]
fn group_load_streams_the_widest_tail_once() {
    let dir = crate::capture::tests::temp_dir("group_widest_tail");
    let text = CaptureFormat::default();
    let write = crate::capture::tests::write_test_session;
    let raws: [&[u8]; 3] = [b"a1\r\na2\r\n", b"b1\r\nb2\r\n", b"c1\r\nc2\r\n"];
    let sessions: Vec<_> = (raws.iter().enumerate())
        .map(|(i, raw)| write(&dir.join(i.to_string()), "/dev/a", &text, raw, b""))
        .collect();
    let mut app = app();
    app.load_group(&sessions, 3);

    let stream = app.rx_bytes.bytes(app.rx_bytes.start()..app.rx_bytes.end());
    assert_eq!(stream, raws.concat());
    assert_eq!(texts(&app)[..2], ["c1", "c2"]);
    let first = app.line_mode.first_line();
    // "c1\r\n" is bytes 16 to 19 of the stream
    assert_eq!(app.line_mode.last_rx_byte(first), Some(19));
    let lines: Vec<_> = (0..24).map(|at| app.line_mode.line_of_offset(at)).collect();
    let expected: Vec<_> = (0..24)
        .map(|at| match at {
            16..20 => Some(0),
            20..24 => Some(1),
            _ => None,
        })
        .collect();
    assert_eq!(lines, expected);
    let mut rows = app.terminal_mode.all_text_lines();
    rows.retain(|row| !row.is_empty() && !row.starts_with("──"));
    assert_eq!(rows, ["a1", "a2", "b1", "b2", "c1", "c2"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-320: a group load waits for its reader only within its slice: with nothing read, the
/// slice ends at its time, nothing fed; what the reader sends is fed by the next slices. Then
/// terminal mode's part comes from the RX stream: the load ends without the reader.
/// How: the reader's channel swapped for the test's, the ends and the parts sent by hand.
#[test]
fn group_load_waits_for_its_reader() {
    let dir = crate::capture::tests::temp_dir("group_waits");
    let text = CaptureFormat::default();
    let write = crate::capture::tests::write_test_session;
    let raws: [&[u8]; 2] = [b"a1\r\n", b"b1\r\n"];
    let sessions: Vec<_> = (raws.iter().enumerate())
        .map(|(i, raw)| write(&dir.join(i.to_string()), "/dev/a", &text, raw, b""))
        .collect();
    let mut app = app();
    let mut load = app.start_group_load(sessions.clone(), 100);
    let (reader, parts) = std::sync::mpsc::sync_channel(8);
    load.parts = parts;
    let started = Instant::now();
    assert!(!app.step_group_load(&mut load, started + Duration::from_millis(20)));
    assert!(started.elapsed() >= Duration::from_millis(20));
    assert!(!load.is_counted());

    let both = vec![(0, 4), (1, 4)];
    let tails = GroupRead::Tails {
        line: both.clone(),
        terminal: both,
    };
    reader.send(tails).unwrap();
    reader
        .send(GroupRead::Part(read_part(&sessions[0], 0, 4)))
        .unwrap();
    // a slice out of time feeds what was read, a piece
    assert!(!app.step_group_load(&mut load, Instant::now()));
    assert!(load.is_counted());
    assert_eq!(texts(&app)[..1], ["a1"]);

    reader
        .send(GroupRead::Part(read_part(&sessions[1], 1, 4)))
        .unwrap();
    assert!(!app.step_group_load(&mut load, Instant::now()));
    assert_eq!(load.phase, Mode::Line);
    // the reader still there, sending nothing more
    assert!(app.step_group_load(&mut load, Instant::now() + Duration::from_secs(60)));
    assert_eq!(load.phase, Mode::Terminal);
    drop(reader);
    app.end_group_load(&load);
    let mut rows = app.terminal_mode.all_text_lines();
    rows.retain(|row| !row.is_empty() && !row.starts_with("──"));
    assert_eq!(rows, ["a1", "b1"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-320: terminal mode's part of a group is capped at what the RX stream keeps, and taken
/// back from it: no file is read again. It starts on a whole line, the oldest sessions left to
/// line mode, which has them all.
/// How: three sessions of 39 KB, a stream of 64 KiB; the files removed once the line part is
/// read.
#[test]
fn group_terminal_part_comes_from_the_stream() {
    let dir = crate::capture::tests::temp_dir("group_terminal_stream");
    let text = CaptureFormat::default();
    let write = crate::capture::tests::write_test_session;
    let raws: Vec<Vec<u8>> = (0..3)
        .map(|i| {
            (0..3600)
                .flat_map(|n| format!("s{i} {n:06}\r\n").into_bytes())
                .collect()
        })
        .collect();
    let sessions: Vec<_> = (raws.iter().enumerate())
        .map(|(i, raw)| write(&dir.join(i.to_string()), "/dev/a", &text, raw, b""))
        .collect();
    let mut app = app();
    app.rx_bytes = crate::rx_stream::RxStream::new(64 * 1024);
    let mut load = app.start_group_load(sessions, 100_000);
    while load.phase == Mode::Line {
        app.step_group_load(&mut load, Instant::now() + Duration::from_millis(5));
    }
    std::fs::remove_dir_all(&dir).unwrap();
    while !app.step_group_load(&mut load, Instant::now() + Duration::from_secs(1)) {}
    app.end_group_load(&load);

    assert_eq!(
        texts(&app).len(),
        3 * 3600 + 3,
        "every line and a separator per session"
    );
    let mut rows = app.terminal_mode.all_text_lines();
    rows.retain(|row| !row.is_empty() && !row.starts_with("──"));
    assert!(
        rows[0].starts_with("s1 ") && rows[0].len() == 9,
        "{}",
        rows[0]
    );
    assert_ne!(rows[0], "s1 000000");
    assert_eq!(rows.last().unwrap(), "s2 003599");
    let fed: usize = rows.iter().map(|row| row.len() + 2).sum();
    assert!(fed <= 64 * 1024 && fed > 60 * 1024, "{fed}");
}

/// MAX-304: a line restored from a past session, by a restore or a group load, takes a comment
/// like a live one: `comment-at` puts it on the line's last byte, which line mode finds on that
/// line and terminal mode on that line's row (the byte is the same in both modes).
/// How: "one" and "two" restored, then loaded as a group of one; `comment-at` on "two" (line
/// 1, its LF at 9); the separator line refuses one.
#[test]
fn comment_on_a_restored_line_shows_in_both_modes() {
    let dir = crate::capture::tests::temp_dir("comment_restored");
    let text = CaptureFormat::default();
    let write = crate::capture::tests::write_test_session;
    let session = write(&dir, "/dev/a", &text, b"one\r\ntwo\r\n", b"");
    let check = |mut app: App| {
        assert!(run_line(&mut app, "comment-at 1 on two").is_empty());
        let comment = app.comments.iter().next().unwrap();
        assert_eq!(comment.anchor, 9);
        assert_eq!(app.line_mode.line_of_offset(comment.anchor), Some(1));
        let world = (app.terminal_mode.all_text_lines().iter())
            .position(|row| row == "two")
            .unwrap();
        let tm = &mut app.terminal_mode;
        let encoding = app.settings.encoding;
        let ids = tm.comments_on_line(&app.rx_bytes, encoding, &app.comments, world);
        assert_eq!(ids, [0]);
        assert_eq!(
            run_line(&mut app, "comment-at 2 x"),
            ["comment-at: line 2 holds no byte received (sent, a separator or not started)"]
        );
    };

    let mut restored = app();
    restored.settings.mode = Mode::Line;
    restored.restore_session(&session).unwrap();
    check(restored);
    let mut grouped = app();
    grouped.settings.mode = Mode::Line;
    grouped.load_group(std::slice::from_ref(&session), 100);
    check(grouped);
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-304: the session backup knows where each byte of the RX stream is in its `.raw`: not a
/// restored byte (restored after the session started, as the restore dialog does), not a
/// transfer's answer (in the `.raw` only), and the same map after a replay set the session
/// aside and gave it back; a session started mid-stream maps from its first byte.
/// How: a session started, a session of "old\r\n" restored into the stream (0..5), "ab" fed
/// (raw 0..2), "XY" recorded as a transfer's answer (raw 2..4), "cd" fed (raw 4..6), a replay
/// started and stopped, "ef" fed (raw 6..8); every byte read back from the `.raw` file. Then
/// a new baud rate, so a new session, and "gh" fed (stream 11..13, raw 0..2 of the new one).
#[test]
fn session_rx_map_follows_the_stream() {
    let dir = crate::capture::tests::temp_dir("session_rx_map");
    let old = crate::capture::tests::write_test_session(
        &dir.join("old"),
        "/dev/ttyUSB1",
        &CaptureFormat::default(),
        b"old\r\n",
        b"",
    );
    let mut app = app();
    app.start_session(Some(dir.join("new")));
    app.restore_session(&old).unwrap();
    app.feed_rx(b"ab");
    app.record_protocol_rx(b"XY");
    app.feed_rx(b"cd");
    let device = crate::capture::tests::device("/dev/ttyUSB1");
    app.start_replay(dir.join("old.raw"), Some(&device));
    app.feed_rx(b"replayed");
    assert!(app.recorder.session_rx_map().is_none());
    assert!(app.stop_replay());
    app.feed_rx(b"ef");

    let map = app.recorder.session_rx_map().unwrap();
    let raw: Vec<_> = (0..12).map(|rx| map.raw_of(rx)).collect();
    let expected: Vec<_> = [None; 5]
        .into_iter()
        .chain([0, 1, 4, 5, 6, 7].map(Some))
        .chain([None])
        .collect();
    assert_eq!(raw, expected);
    let raw_path = app.recorder.session_raw().unwrap().to_path_buf();
    // taken out flushed, then given back
    let session = app.recorder.take_session();
    app.recorder.set_session(session);
    let map = app.recorder.session_rx_map().unwrap();
    assert_eq!((0..12).map(|rx| map.raw_of(rx)).collect::<Vec<_>>(), raw);

    // new line settings start a new session mid-stream: its `.raw` starts at the next byte
    std::thread::sleep(Duration::from_millis(2));
    let mut line = app.link_config().line;
    line.baud = 9600;
    set_line(&mut app, line);
    app.feed_rx(b"gh");
    assert_ne!(app.recorder.session_raw().unwrap(), raw_path);
    let map = app.recorder.session_rx_map().unwrap();
    assert_eq!((map.raw_of(10), map.raw_of(11)), (None, Some(0)));

    // read once the old session ended: its lock on the `.raw` is mandatory on Windows, where
    // another handle can't read the file while the session runs
    let file = std::fs::read(&raw_path).unwrap();
    assert_eq!(file, b"abXYcdef");
    for rx in 5..11 {
        let offset = raw[rx as usize].unwrap() as usize;
        assert_eq!(app.rx_bytes.bytes(rx..rx + 1), [file[offset]], "byte {rx}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-304: the session backup writes its comments to `<stem>.comments`, each on its byte's
/// `.raw` offset, only the ones on bytes it has (not a restored line's); a change is written
/// on the tick at most every flush, at once when the session is set aside or ends; no
/// comment left removes the file. A switch writes the old session's last and leaves the new
/// one without.
/// How: a session started, "old\r\n" restored (stream 0..5), "boot\r\n" fed (raw 0..6),
/// a transfer's "XY" (raw 6..8), "ok\r\n" fed (stream 11..15, raw 8..12); comments on the
/// restored line and on "ok"; then a fold, a forced save, a clear, a switch.
#[test]
fn comments_saved_with_the_session() {
    let dir = crate::capture::tests::temp_dir("comments_saved");
    let old = crate::capture::tests::write_test_session(
        &dir.join("old"),
        "/dev/ttyUSB1",
        &CaptureFormat::default(),
        b"old\r\n",
        b"",
    );
    let mut app = app();
    app.settings.mode = Mode::Line;
    app.start_session(Some(dir.join("new")));
    app.restore_session(&old).unwrap();
    app.feed_rx(b"boot\r\n");
    app.record_protocol_rx(b"XY");
    app.feed_rx(b"ok\r\n");
    let path = app
        .recorder
        .session_raw()
        .unwrap()
        .with_extension("comments");
    let saved = |path: &Path| -> Vec<Comment> {
        let text = std::fs::read_to_string(path).unwrap();
        text.lines().map(|line| read_saved(line).unwrap()).collect()
    };

    // "old" is line 0, "boot" 1, the separator between them; "ok" 3
    assert_eq!(texts(&app)[..4], ["old", "── restored", "boot", "ok"]);
    assert!(run_line(&mut app, "comment-at 0 restored; comment-at 3 on ok").is_empty());
    app.save_comments(CommentsSave::Due);
    let written = saved(&path);
    assert_eq!(written.len(), 1, "the restored line's isn't the session's");
    // "ok\r\n"'s LF: stream 14, raw 11
    assert_eq!((written[0].anchor, written[0].text.as_str()), (11, "on ok"));

    let fold = Action::App(AppAction::FoldComments(FoldTarget::All, Fold::Collapse));
    app.update(fold);
    app.save_comments(CommentsSave::Due);
    assert!(
        !saved(&path)[0].collapsed,
        "within the flush, kept for the next tick"
    );
    app.save_comments(CommentsSave::Now);
    assert!(saved(&path)[0].collapsed);

    app.update(Action::App(AppAction::ClearComments));
    app.save_comments(CommentsSave::Now);
    assert!(!path.exists());

    run_line(&mut app, "comment-at 3 again");
    app.switch_session();
    assert_eq!(saved(&path)[0].text, "again");
    let new_path = app
        .recorder
        .session_raw()
        .unwrap()
        .with_extension("comments");
    assert_ne!(new_path, path);
    app.save_comments(CommentsSave::Now);
    assert!(!new_path.exists());
    assert_eq!(
        saved(&path)[0].text,
        "again",
        "the switch's empty screen didn't touch it"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-304: a restore brings back the comments its session saved, on the same bytes: each
/// `.raw` offset of the part read back moved to where that part sits in the stream, shown in
/// both modes as they were (text, source, folded), with new ids. A line that isn't a comment
/// and one on a byte not read back are passed; the new session doesn't write them.
/// How: a session of "one\r\ntwo\r\n" with comments on each LF (raw 4, 9), a broken line
/// and one past its end; restored after "x\r\n" was received (the part starts at stream 3);
/// then loaded again with only raw 5..10 read, at stream 1.
#[test]
fn restore_brings_back_the_comments() {
    let dir = crate::capture::tests::temp_dir("restore_comments");
    let mut session = crate::capture::tests::write_test_session(
        &dir.join("old"),
        "/dev/ttyUSB1",
        &CaptureFormat::default(),
        b"one\r\ntwo\r\n",
        b"",
    );
    let time = jiff::Timestamp::from_second(1_764_700_000).unwrap();
    let client = CommentSource::Client(Some("claude".to_string()));
    let mut folded = Comment::new(0, client, "on two".to_string(), time);
    folded.collapsed = true;
    let on_one = Comment::new(0, CommentSource::User, "on one".to_string(), time);
    let past = Comment::new(0, CommentSource::User, "past".to_string(), time);
    let lines = [
        saved_line(&on_one, 4),
        saved_line(&folded, 9),
        "not a comment".to_string(),
        saved_line(&past, 50),
    ];
    let path = session.raw_path().unwrap().with_extension("comments");
    std::fs::write(&path, lines.join("\n")).unwrap();
    session.files.push(path);

    let mut app = app();
    app.settings.mode = Mode::Line;
    app.start_session(Some(dir.join("new")));
    app.feed_rx(b"x\r\n");
    app.restore_session(&session).unwrap();
    let restored: Vec<_> = app.comments.iter().cloned().collect();
    assert_eq!(restored.len(), 2);
    assert_eq!(
        (restored[0].anchor, restored[0].text.as_str()),
        (7, "on one")
    );
    assert_eq!(
        restored[1],
        Comment {
            id: 1,
            anchor: 12,
            ..folded.clone()
        }
    );
    // "x" is line 0, "one" 1, "two" 2
    assert_eq!(app.line_mode.line_of_offset(7), Some(1));
    assert_eq!(app.line_mode.line_of_offset(12), Some(2));
    let world = (app.terminal_mode.all_text_lines().iter())
        .position(|row| row == "two")
        .unwrap();
    let encoding = app.settings.encoding;
    let tm = &mut app.terminal_mode;
    assert_eq!(
        tm.comments_on_line(&app.rx_bytes, encoding, &app.comments, world),
        [1]
    );

    app.save_comments(CommentsSave::Now);
    let new_path = app
        .recorder
        .session_raw()
        .unwrap()
        .with_extension("comments");
    assert!(
        !new_path.exists(),
        "the restored bytes aren't the new session's"
    );

    // raw 5..10 put at stream 1: "on two" (raw 9) on byte 5, received already
    app.load_comments(session.comments_path(), 5..10, 1);
    let anchors: Vec<_> = app.comments.iter().map(|comment| comment.anchor).collect();
    assert_eq!(anchors, [5, 7, 12]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-304: a replay of a session shows its comments as its bytes come: the `.raw` played
/// from its start counts as the stream, so each comment waits for its byte, unseen, then
/// shows in both modes; a replay restart brings them back the same way.
/// How: a session of "one\r\ntwo\r\n" with comments on each LF (4, 9), replayed and fed
/// "on", "e\r\n", "two\r\n"; then restarted.
#[test]
fn replay_shows_the_comments_as_their_bytes_come() {
    let dir = crate::capture::tests::temp_dir("replay_comments");
    let session = crate::capture::tests::write_test_session(
        &dir,
        "/dev/ttyUSB1",
        &CaptureFormat::default(),
        b"one\r\ntwo\r\n",
        b"",
    );
    let time = jiff::Timestamp::from_second(1_764_700_000).unwrap();
    let saved = |anchor, text: &str| {
        let comment = Comment::new(0, CommentSource::User, text.to_string(), time);
        saved_line(&comment, anchor)
    };
    let raw = session.raw_path().unwrap().to_path_buf();
    let lines = [saved(4, "on one"), saved(9, "on two")].join("\n");
    std::fs::write(raw.with_extension("comments"), lines).unwrap();

    let mut app = app();
    app.open_replay(raw.clone(), Duration::ZERO, None, &[])
        .unwrap();
    let shown = |app: &App| -> Vec<String> {
        app.comments
            .iter()
            .map(|comment| comment.text.clone())
            .collect()
    };
    app.feed_rx(b"on");
    assert!(shown(&app).is_empty(), "its byte isn't there yet");
    app.feed_rx(b"e\r\n");
    assert_eq!(shown(&app), ["on one"]);
    let world = (app.terminal_mode.all_text_lines().iter())
        .position(|row| row == "one")
        .unwrap();
    let encoding = app.settings.encoding;
    let tm = &mut app.terminal_mode;
    assert_eq!(
        tm.comments_on_line(&app.rx_bytes, encoding, &app.comments, world),
        [0]
    );
    app.feed_rx(b"two\r\n");
    assert_eq!(shown(&app), ["on one", "on two"]);
    assert_eq!(app.line_mode.line_of_offset(9), Some(1));

    run_line(&mut app, "replay-restart");
    assert!(shown(&app).is_empty());
    app.feed_rx(b"one\r\n");
    assert_eq!(shown(&app), ["on one"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-304: a group replay brings back each session's comments, each on its byte where that
/// session's bytes sit in the stream: shown in terminal mode for every session, in line mode
/// for the sessions it holds.
/// How: two sessions of two lines with a comment each ("a1"'s LF, raw 3; "b2"'s, raw 7); a
/// line history of 3 (the newest session alone), terminal mode reading both: stream 3 and 15.
#[test]
fn group_replay_brings_back_each_sessions_comments() {
    let dir = crate::capture::tests::temp_dir("group_comments");
    let time = jiff::Timestamp::from_second(1_764_700_000).unwrap();
    let sessions: Vec<_> = [(b"a1\r\na2\r\n", 3, "on a1"), (b"b1\r\nb2\r\n", 7, "on b2")]
        .iter()
        .enumerate()
        .map(|(i, (raw, anchor, text))| {
            let dir = dir.join(i.to_string());
            let text_format = CaptureFormat::default();
            let mut session =
                crate::capture::tests::write_test_session(&dir, "/dev/a", &text_format, *raw, b"");
            let comment = Comment::new(0, CommentSource::User, text.to_string(), time);
            let path = session.raw_path().unwrap().with_extension("comments");
            std::fs::write(&path, saved_line(&comment, *anchor)).unwrap();
            session.files.push(path);
            session
        })
        .collect();
    let mut app = app();
    app.load_group(&sessions, 3);

    let anchors: Vec<_> = (app.comments.iter())
        .map(|comment| (comment.anchor, comment.text.as_str()))
        .collect();
    assert_eq!(anchors, [(3, "on a1"), (15, "on b2")]);
    assert_eq!(
        app.line_mode.line_of_offset(3),
        None,
        "line mode holds b alone"
    );
    assert_eq!(app.line_mode.line_of_offset(15), Some(1));
    let rows = app.terminal_mode.all_text_lines();
    let world = |text: &str| rows.iter().position(|row| row == text).unwrap();
    let (a1, b2) = (world("a1"), world("b2"));
    let encoding = app.settings.encoding;
    let tm = &mut app.terminal_mode;
    assert_eq!(
        tm.comments_on_line(&app.rx_bytes, encoding, &app.comments, a1),
        [0]
    );
    assert_eq!(
        tm.comments_on_line(&app.rx_bytes, encoding, &app.comments, b2),
        [1]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-304: stopping a replay brings back the device's comments, its own stream's, as they
/// were; the replay's go with it, and the device's session file never gets them: the
/// session is set aside with its comments during the replay, written before it.
/// How: a live comment on "live" with a session backup, a replay of a session with a comment
/// fed whole and a comment added on it, the replay stopped, a save.
#[test]
fn stopping_a_replay_brings_back_the_devices_comments() {
    let dir = crate::capture::tests::temp_dir("replay_stop_comments");
    let replayed = crate::capture::tests::write_test_session(
        &dir.join("old"),
        "/dev/ttyUSB1",
        &CaptureFormat::default(),
        b"old\r\n",
        b"",
    );
    let time = jiff::Timestamp::from_second(1_764_700_000).unwrap();
    let comment = Comment::new(0, CommentSource::User, "on old".to_string(), time);
    let raw = replayed.raw_path().unwrap().to_path_buf();
    std::fs::write(raw.with_extension("comments"), saved_line(&comment, 4)).unwrap();

    let mut app = app();
    app.settings.mode = Mode::Line;
    app.start_session(Some(dir.join("new")));
    app.feed_rx(b"live\r\n");
    run_line(&mut app, "comment-at 0 on live");
    let texts = |app: &App| -> Vec<String> {
        app.comments
            .iter()
            .map(|comment| comment.text.clone())
            .collect()
    };

    app.open_replay(raw, Duration::ZERO, None, &[]).unwrap();
    app.feed_rx(b"old\r\n");
    run_line(&mut app, "comment added in the replay");
    assert_eq!(texts(&app), ["on old", "added in the replay"]);

    assert!(app.stop_replay());
    assert_eq!(texts(&app), ["on live"]);
    assert_eq!(app.comments.iter().next().unwrap().anchor, 5);
    app.save_comments(CommentsSave::Now);
    let path = app
        .recorder
        .session_raw()
        .unwrap()
        .with_extension("comments");
    let written = std::fs::read_to_string(path).unwrap();
    assert_eq!(written.lines().count(), 1);
    assert!(written.contains("on live"), "{written}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-178: the session meta says the terminal grid's size, rewritten when it changes, and
/// a restore replays the raw bytes at that size: a line wider than the app's grid comes
/// back whole, not cut at its width.
/// How: an app on an 80-column grid records a session, its grid widened to 120 columns
/// before a 100-column line comes in; another app on 80 columns restores it.
#[test]
fn restore_replays_at_the_recorded_terminal_size() {
    let dir = crate::capture::tests::temp_dir("restore_size");
    let wide = "x".repeat(100);
    let mut live = app();
    live.terminal_mode.set_vt100_size(24, 80);
    live.start_session(Some(dir.clone()));
    live.tick();
    live.terminal_mode.set_vt100_size(10, 120);
    live.feed_rx(format!("{wide}\r\n").as_bytes());
    let device = live.session_device();
    drop(live);
    let session = find_last_session(&dir, &device, None).unwrap();
    let size = session.meta.as_ref().and_then(|meta| meta.terminal);
    assert_eq!(
        size,
        Some(TerminalSize {
            rows: 10,
            cols: 120
        })
    );

    let mut restored = app();
    restored.terminal_mode.set_vt100_size(24, 80);
    restored.restore_session(&session).unwrap();
    assert_eq!(restored.terminal_mode.get_vt100_size(), (10, 120));
    let lines = restored.terminal_mode.all_text_lines();
    assert!(lines.contains(&wide), "{lines:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-175: a restore gives each line the time its first byte was received, and each
/// terminal row the time the cursor reached it, as live, read from the session's `.times`.
/// How: a session receiving "one" then "\r\ntwo\r\n", its `.times` set to 1 s and 2 s.
#[test]
fn restore_takes_the_times_of_the_chunks() {
    let dir = crate::capture::tests::temp_dir("restore_times");
    let session = crate::capture::tests::write_test_session(
        &dir,
        "/dev/ttyUSB0",
        &CaptureFormat::default(),
        b"one\r\ntwo\r\n",
        b"",
    );
    std::fs::write(session.times_path().unwrap(), "0 1000\n3 2000\n").unwrap();
    let second = |s| jiff::Timestamp::from_second(s).ok();

    let mut app = app();
    app.terminal_mode.set_vt100_size(24, 80);
    app.restore_session(&session).unwrap();
    let times: Vec<_> = app
        .line_mode
        .history()
        .iter()
        .map(|e| e.timestamp)
        .collect();
    assert_eq!(times, [second(1), second(2), None]);
    let lines = app.terminal_mode.all_text_lines();
    let row = |text: &str| lines.iter().position(|l| l == text).unwrap();
    let terminal = &app.terminal_mode;
    assert_eq!(terminal.get_timeline_timestamp(row("one")), second(1));
    assert_eq!(terminal.get_timeline_timestamp(row("two")), second(2));
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-172: a session is its raw bytes and its meta, its text a bonus: without its `.log`
/// it is still found and restored, both modes from the raw bytes (line mode too since
/// MAX-175).
/// How: a session written, its `.log` removed, then found and restored.
#[test]
fn session_without_text_restores_from_raw() {
    let dir = crate::capture::tests::temp_dir("restore_no_text");
    let port = LinkConfig::default().address.to_string();
    let session = crate::capture::tests::write_test_session(
        &dir,
        &port,
        &CaptureFormat::default(),
        b"from raw\r\n",
        b"",
    );
    std::fs::remove_file(session.text_path().unwrap()).unwrap();

    let mut app = app();
    app.terminal_mode.set_vt100_size(24, 80);
    app.settings.sessions.restore = RestoreMode::Always;
    app.restore_last_session(Some(&dir), None);
    assert_eq!(texts(&app), ["from raw", "── restored"]);
    let lines = app.terminal_mode.all_text_lines();
    let separator = lines
        .iter()
        .position(|l| l.starts_with("── restored"))
        .unwrap();
    assert_eq!(lines[separator - 1], "from raw", "{lines:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-202: the app remembers the session it really restored, for the browser's mark: none
/// when the restore is off or the dialog is answered no, and none after switching to a device
/// that restores nothing.
/// How: one past session, restored in each mode; then a switch with no session folder.
#[test]
fn the_restored_session_is_remembered() {
    let dir = crate::capture::tests::temp_dir("restored_remembered");
    let port = LinkConfig::default().address.to_string();
    let session = crate::capture::tests::write_test_session(
        &dir,
        &port,
        &CaptureFormat::default(),
        b"old\r\n",
        b"",
    );
    let mut never = app();
    never.settings.sessions.restore = RestoreMode::Never;
    never.restore_last_session(Some(&dir), None);
    assert_eq!(never.restored_session, None);

    let mut refused = app();
    refused.answer_restore(&session, false);
    assert_eq!(refused.restored_session, None);

    let mut app = app();
    app.answer_restore(&session, true);
    assert_eq!(app.restored_session, Some(session.stem.clone()));
    app.switch_session();
    assert_eq!(app.restored_session, None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-172: a full recording's meta starts when the recording does, or when the session
/// started when it includes the session.
/// How: a session backup started, then two metas written once the clock is a second later,
/// with and without the session.
#[test]
fn raw_recording_meta_starts_with_the_session_it_includes() {
    let dir = crate::capture::tests::temp_dir("meta_started");
    let mut app = app();
    app.start_session(Some(dir.join("sessions")));
    let sessions = crate::capture::list_sessions(&dir.join("sessions")).unwrap();
    let started = sessions[0].meta.as_ref().unwrap().started;
    // the metas keep whole seconds of the wall clock, which a fixed sleep doesn't
    // guarantee to pass (WSL2 steps it back at times): wait on the clock itself
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while jiff::Timestamp::now().as_second() <= started {
        assert!(
            std::time::Instant::now() < deadline,
            "the clock didn't move"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let read = |name: &str| RecordingMeta::read(&dir.join(name)).unwrap().started;
    record_full_meta(&mut app, &dir.join("with"), true);
    record_full_meta(&mut app, &dir.join("without"), false);
    assert_eq!(read("with/with.meta"), started);
    assert!(read("without/without.meta") > started);
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-173: the session backup follows the device: a new baud, framing or encoding starts
/// a new session whose meta says it, the bytes after the change in it; a new flow control
/// keeps the session (not in the meta). With nothing received, the tick starts it.
/// How: a session, "a" received; `flow` changed, "b"; `baud` and `framing`, "c"; the
/// encoding, then a tick. The sessions' meta and raw files read back in order.
#[test]
fn session_backup_follows_the_device() {
    let dir = crate::capture::tests::temp_dir("follow_device");
    let mut app = app();
    app.start_session(Some(dir.clone()));
    let line = |app: &App| app.link_config().line;
    // sessions are named to the millisecond: within one, the next takes over the files, so
    // the changes below wait a little
    app.feed_rx(b"a");

    let mut flow = line(&app);
    flow.flow_control = crate::link::serial::FlowControl::RtsCts;
    set_line(&mut app, flow);
    app.feed_rx(b"b");

    std::thread::sleep(Duration::from_millis(2));
    let mut new_line = line(&app);
    new_line.baud = 9600;
    new_line.framing = "7E1".parse().unwrap();
    set_line(&mut app, new_line);
    app.feed_rx(b"c");

    std::thread::sleep(Duration::from_millis(2));
    app.settings.encoding = crate::configs::TextEncoding::Cp437;
    app.tick();
    drop(app);

    let metas: Vec<_> = crate::capture::tests::session_paths(&dir)
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "meta"))
        .collect();
    let sessions: Vec<_> = metas
        .iter()
        .map(|path| {
            let device = RecordingMeta::read(path).unwrap().device;
            let raw = std::fs::read(path.with_extension("raw")).unwrap();
            let line = device.line.unwrap();
            let raw = String::from_utf8(raw).unwrap();
            (line.baud, line.framing.to_string(), device.encoding, raw)
        })
        .collect();
    use crate::configs::TextEncoding::{Cp437, Utf8};
    let framing = |f: &str| {
        f.parse::<crate::link::serial::Framing>()
            .unwrap()
            .to_string()
    };
    let default = LinkConfig::default().line;
    assert_eq!(
        sessions,
        [
            (
                default.baud,
                default.framing.to_string(),
                Utf8,
                "ab".to_string()
            ),
            (9600, framing("7E1"), Utf8, "c".to_string()),
            (9600, framing("7E1"), Cp437, String::new()),
        ]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-173: a full recording stops when what it records changes, with a toast: the baud,
/// the encoding, a replay starting or ending, another replay; a new flow control keeps it,
/// and a replay's own encoding toggle too (its device comes from its file). The bytes
/// after the change don't reach it.
/// How: a recording on the live link, `flow` then `baud` changed with "b" received; one
/// stopped by the encoding; one stopped by a replay; one during the replay, the encoding
/// toggled, then stopped by the end of the replay.
#[test]
fn full_recording_stops_when_the_device_changes() {
    let dir = crate::capture::tests::temp_dir("raw_follow");
    let mut app = app();
    // the toast is the last one: each start has its own before
    let stopped = |app: &App| {
        let last = toasts(app).pop();
        app.recording().is_none()
            && last.as_deref() == Some("Full recording stopped: the device changed")
    };
    let start = |app: &mut App, name: &str| {
        let _ = app.start_capture(&dir.join(name), Stream::Full, false);
        assert!(app.recording() == Some(Stream::Full));
    };

    start(&mut app, "baud");
    app.feed_rx(b"a");
    let mut line = app.link_config().line;
    line.flow_control = crate::link::serial::FlowControl::RtsCts;
    set_line(&mut app, line);
    app.tick();
    assert!(app.recording() == Some(Stream::Full));
    line.baud = 9600;
    set_line(&mut app, line);
    app.feed_rx(b"b");
    assert!(stopped(&app));
    assert_eq!(std::fs::read(dir.join("baud/baud.raw")).unwrap(), b"a");

    start(&mut app, "encoding");
    app.settings.encoding = crate::configs::TextEncoding::Cp437;
    app.tick();
    assert!(stopped(&app));

    start(&mut app, "replay");
    let session = crate::capture::tests::device("/dev/ttyUSB1");
    app.start_replay(dir.join("old.raw"), Some(&session));
    app.tick();
    assert!(stopped(&app));

    start(&mut app, "during");
    app.settings.encoding = crate::configs::TextEncoding::Utf8;
    app.tick();
    assert!(app.recording() == Some(Stream::Full));
    assert!(app.stop_replay());
    app.tick();
    assert!(stopped(&app));
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-181: minicom's `-C` records the text to the file as named, no `.log` added, where
/// the dialog's name gets one.
/// How: `-C`'s start on `boot.cap`, "a" received, then the dialog's start on `rec`.
#[test]
fn text_capture_to_the_named_file() {
    let dir = crate::capture::tests::temp_dir("text_named");
    let mut app = app();
    app.settings.capture.timestamp = false;
    let _ = app.start_text_capture(&dir.join("boot.cap"), false);
    assert_eq!(app.recording(), Some(Stream::Text));
    app.feed_rx(b"a\r\n");
    app.recorder.stop();
    let text = std::fs::read_to_string(dir.join("boot.cap")).unwrap();
    assert_eq!(text.lines().collect::<Vec<_>>(), ["a"]);
    assert!(!dir.join("boot.cap.log").exists());

    let _ = app.start_capture(&dir.join("rec"), Stream::Text, false);
    app.recorder.stop();
    assert!(dir.join("rec.log").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-173: a text recording keeps running through device changes, a marker line where
/// each happens, before the lines received after it; a new flow control gets none.
/// How: a text recording, "a" received; `flow` changed, "b"; `baud`, "c"; a replay of a
/// session started (nothing received, the tick sees it).
#[test]
fn text_recording_marks_device_changes() {
    let dir = crate::capture::tests::temp_dir("text_follow");
    let path = dir.join("rec.log");
    let mut app = app();
    let port = app.link_config().address.clone();
    app.settings.capture.timestamp = false;
    let _ = app.start_capture(&dir.join("rec"), Stream::Text, false);
    app.feed_rx(b"a\r\n");

    let mut line = app.link_config().line;
    line.flow_control = crate::link::serial::FlowControl::RtsCts;
    set_line(&mut app, line);
    app.feed_rx(b"b\r\n");
    line.baud = 9600;
    set_line(&mut app, line);
    app.feed_rx(b"c\r\n");

    let session = crate::capture::tests::device("/dev/ttyUSB1");
    app.start_replay(dir.join("old.raw"), Some(&session));
    app.tick();
    assert!(app.recording() == Some(Stream::Text));
    app.recorder.stop();

    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let marker = format!("── device: {}, 9600 8N1, UTF8 ──", port.tag());
    assert_eq!(
        lines,
        [
            "a",
            "b",
            marker.as_str(),
            "c",
            "── device: old.raw, 115200 8N1, UTF8 ──"
        ]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-148: the last session restores at startup with `always` or `--restore`, not with
/// `never`, `ask` (before its answer) or `--no-restore`, nor when older than
/// `restore_max_age`; `0` is no limit. A session restores again on the next launch.
/// How: one session on the app's port, then each case on a fresh app.
#[test]
fn last_session_restores_as_settings_say() {
    let dir =
        std::env::temp_dir().join(format!("maxicom_test_{}_restore_last", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let port = LinkConfig::default().address.to_string();
    let session = crate::capture::tests::write_test_session(
        &dir,
        &port,
        &CaptureFormat::default(),
        b"old line\r\n",
        b"",
    );
    let restored = |mode: RestoreMode, flag: Option<bool>, max_age: u64| {
        let mut app = app();
        app.settings.sessions.restore = mode;
        app.settings.sessions.restore_max_age = Duration::from_secs(max_age);
        app.restore_last_session(Some(&dir), flag);
        app.line_mode
            .history()
            .iter()
            .any(|e| e.text == "old line\r\n")
    };
    assert!(restored(RestoreMode::Always, None, 3600));
    assert!(restored(RestoreMode::Always, None, 3600), "a second launch");
    assert!(!restored(RestoreMode::Never, None, 3600));
    // `ask` asks first: nothing restored before the answer
    assert!(!restored(RestoreMode::Ask, None, 3600));
    assert!(restored(RestoreMode::Never, Some(true), 3600));
    assert!(!restored(RestoreMode::Always, Some(false), 3600));

    let two_hours_ago = std::time::SystemTime::now() - Duration::from_secs(2 * 3600);
    std::fs::File::options()
        .write(true)
        .open(session.raw_path().unwrap())
        .unwrap()
        .set_modified(two_hours_ago)
        .unwrap();
    assert!(!restored(RestoreMode::Always, None, 3600));
    assert!(restored(RestoreMode::Always, None, 0));

    let mut app = app();
    app.settings.sessions.restore = RestoreMode::Always;
    app.restore_last_session(None, None);
    assert!(app.line_mode.history().is_empty(), "no cache folder");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An app whose `ask` dialog is open on a session with "old line", and its folder.
pub fn asking_app(name: &str) -> (App, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("maxicom_test_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    crate::capture::tests::write_test_session(
        &dir,
        &LinkConfig::default().address.to_string(),
        &CaptureFormat::default(),
        b"old line\r\n",
        b"",
    );
    let mut app = app();
    app.settings.mode = Mode::Line;
    app.settings.sessions.restore = RestoreMode::Ask;
    app.restore_last_session(Some(&dir), None);
    assert!(matches!(app.overlay(), Some(Overlay::RestoreSession(_))));
    (app, dir)
}

/// MAX-321: the last session is found and read on a thread: until it answers, what comes in
/// waits and a prune waits too (it could remove that session); its answer restores it, what
/// came in shows after it, and the prune runs.
/// How: the restore's thread swapped for a channel the test answers, "live" received and a
/// session started meanwhile.
#[test]
fn restore_never_holds_the_start() {
    let dir = crate::capture::tests::temp_dir("restore_thread");
    let address = LinkConfig::default().address.to_string();
    let text = CaptureFormat::default();
    crate::capture::tests::write_test_session(&dir, &address, &text, b"old line\r\n", b"");
    let mut app = app();
    app.settings.mode = Mode::Line;
    let (answer, found) = std::sync::mpsc::channel();
    app.restoring = Some(Restoring {
        found,
        started: Instant::now(),
        prune: false,
    });
    app.held_rx = Some(Vec::new());
    app.feed_rx(b"live\r\n");
    assert!(app.line_mode.history().is_empty());
    app.start_session(Some(dir.clone()));
    assert!(app.restoring.as_ref().unwrap().prune, "the prune waits");
    assert!(app.pruning.is_none());
    assert!(!app.poll_restore());

    let device = app.session_device();
    let session = crate::capture::find_last_session(&dir, &device, None).unwrap();
    let read = read_restore(&session);
    answer.send(Some((session, Some(read)))).unwrap();
    assert!(app.poll_restore());
    let texts = texts(&app);
    assert_eq!(texts[0], "old line");
    assert!(texts[1].starts_with("── restored"), "{texts:?}");
    assert_eq!(texts[2], "live");
    assert!(app.pruning.is_some(), "the prune runs then");
    app.wait_pruning();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-321: a restore that doesn't answer within `RESTORE_WAIT` is given up, with a toast: what
/// came in shows, a disk that doesn't answer never hides it.
/// How: a restore's channel nobody answers, started `RESTORE_WAIT` ago.
#[test]
fn a_restore_that_never_answers_is_given_up() {
    let mut app = app();
    app.settings.mode = Mode::Line;
    let (_answer, found) = std::sync::mpsc::channel();
    let started = Instant::now().checked_sub(RESTORE_WAIT).unwrap();
    app.restoring = Some(Restoring {
        found,
        started,
        prune: false,
    });
    app.held_rx = Some(Vec::new());
    app.feed_rx(b"live\r\n");
    assert!(app.poll_restore());
    assert!(app.restoring.is_none());
    assert_eq!(texts(&app), ["live"]);
    let toasts = toasts(&app);
    assert!(
        toasts.contains(&"Session not restored: the disk didn't answer".to_string()),
        "{toasts:?}"
    );
}

/// MAX-148: with `ask`, what comes in while the dialog is open waits; Enter (or `y`)
/// restores the session first, then feeds it; Esc (or `n`) feeds it without a restore.
/// How: "live" received while asking, then each answer on a fresh app.
#[test]
fn ask_dialog_holds_rx_until_the_answer() {
    let key = |c| {
        DialogAction::HandleKey(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char(c),
            crossterm::event::KeyModifiers::NONE,
        ))
    };
    for (answer, restored) in [
        (DialogAction::Confirm, true),
        (key('y'), true),
        (DialogAction::Close, false),
        (key('n'), false),
    ] {
        let (mut app, dir) = asking_app("ask_answer");
        app.feed_rx(b"live\r\n");
        assert!(app.line_mode.history().is_empty());
        app.update(Action::Overlay(answer));
        assert!(app.overlay().is_none());
        let expected: &[&str] = if restored {
            &["old line", "── restored", "live"]
        } else {
            &["live"]
        };
        assert_eq!(texts(&app), expected);
        app.feed_rx(b"after\r\n");
        assert_eq!(texts(&app).last().unwrap(), "after");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// MAX-148: the held data is never stuck: when another popup replaced the dialog, or more
/// than the cap came in, it is fed without a restore (MAX-317: as lines of `LINE_MAX`).
#[test]
fn ask_dialog_never_keeps_rx_stuck() {
    let (mut app, dir) = asking_app("ask_stuck");
    app.feed_rx(b"held\r\n");
    app.open_overlay(Overlay::ConfirmQuit);
    app.feed_rx(b"next\r\n");
    assert_eq!(texts(&app), ["held", "next"]);

    let (mut app, _) = asking_app("ask_stuck");
    app.feed_rx(b"held\r\n");
    app.feed_rx(&vec![b'x'; HELD_RX_MAX]);
    assert!(app.overlay().is_none());
    app.feed_rx(b"\r\n");
    let texts = texts(&app);
    assert_eq!(texts[0], "held");
    assert_eq!(texts.len(), 1 + HELD_RX_MAX / crate::app::types::LINE_MAX);
    assert_eq!(texts[1..].concat(), "x".repeat(HELD_RX_MAX));
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-317 step 9: a session that runs on is kept within `sessions.max_size` too: as it
/// grows the older sessions are pruned, without waiting for the next start; once it alone is
/// past the size, a new session starts on the same link and the full one is pruned, only the
/// new one left. Each said by its event.
/// How: a past session of 1 MiB, a 2 MiB limit, then lines received 256 KiB at a time.
#[test]
fn session_kept_within_size_while_running() {
    use crate::configs::settings::ByteSize;
    let dir = crate::capture::tests::temp_dir("size_running");
    let text = CaptureFormat::default();
    let old = crate::capture::tests::write_test_session(
        &dir,
        "/dev/ttyUSB0",
        &text,
        &b"old line\r\n".repeat(100 << 10),
        b"",
    );
    std::thread::sleep(Duration::from_millis(2));
    let mut app = app();
    app.settings.sessions.max_size = ByteSize(2 << 20);
    app.start_session(Some(dir.clone()));
    app.wait_pruning();
    let first = app.recorder.session_raw().unwrap().to_path_buf();
    assert!(old.folder.exists());

    let chunk = b"a line of the device\r\n".repeat(256 << 10 >> 5);
    let kinds = |app: &App| -> Vec<&'static str> {
        (app.events.after(0))
            .map(|logged| logged.event.kind())
            .filter(|kind| kind.starts_with("session"))
            .collect()
    };
    let start = std::time::Instant::now();
    while !kinds(&app).contains(&"session-rolled") {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{:?}",
            kinds(&app)
        );
        app.feed_rx(&chunk);
        // pruned on a thread (MAX-320)
        app.wait_pruning();
    }
    assert_eq!(
        kinds(&app),
        ["sessions-pruned", "session-rolled", "sessions-pruned"]
    );
    assert!(!old.folder.exists(), "the past session pruned first");
    let now = app.recorder.session_raw().unwrap().to_path_buf();
    assert_ne!(now, first);
    assert!(!first.exists(), "the full session pruned after it");
    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
    assert_eq!(left.len(), 1, "{left:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-320: the folder is pruned on a thread: a start never waits for it, and a start while
/// a prune runs has its own prune once that one is done, the new session kept.
/// How: 2 past sessions, a 1 byte limit, a prune that answers when the test says.
#[test]
fn pruning_never_holds_a_start() {
    let dir = crate::capture::tests::temp_dir("prune_thread");
    let text = CaptureFormat::default();
    let past: Vec<_> = (0..2)
        .map(|_| {
            let session = crate::capture::tests::write_test_session(
                &dir,
                "/dev/ttyUSB0",
                &text,
                b"x\r\n",
                b"",
            );
            std::thread::sleep(Duration::from_millis(2));
            session
        })
        .collect();
    let mut app = app();
    app.settings.sessions.max_size = crate::configs::settings::ByteSize(1);
    let (answer, done) = std::sync::mpsc::channel();
    app.pruning = Some(Pruning { done, again: false });
    app.start_session(Some(dir.clone()));
    assert!(app.recorder.session_raw().is_some());
    assert!(app.pruning.as_ref().unwrap().again);
    assert!(!app.poll_pruning());
    assert!(past.iter().all(|session| session.folder.exists()));

    answer.send(Ok(PruneReport::default())).unwrap();
    assert!(app.poll_pruning());
    app.wait_pruning();
    assert!(past.iter().all(|session| !session.folder.exists()));
    assert!(app.recorder.session_raw().unwrap().exists());
    let toasts = toasts(&app);
    assert_eq!(toasts.len(), 1, "{toasts:?}");
    assert!(
        toasts[0].contains("removed the 2 oldest sessions"),
        "{toasts:?}"
    );
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-321: the session backup's files are made by the writer thread: when that fails, the
/// next tick says the backup is off, and it records no more.
/// How: a session folder under a plain file, where no folder can be made.
#[test]
fn backup_failing_on_the_writer_thread_is_off() {
    let dir = crate::capture::tests::temp_dir("backup_fails");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("file");
    std::fs::write(&file, "").unwrap();
    let mut app = app();
    app.start_session(Some(file.join("sessions")));
    assert!(
        app.recorder.has_session(),
        "started: the thread makes its files"
    );
    app.tick();
    assert!(!app.recorder.has_session());
    let toasts = toasts(&app);
    assert!(
        toasts.iter().any(|t| t.starts_with("Session backup off")),
        "{toasts:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-202: a session start that prunes sessions says what went, once; one that removes
/// nothing says nothing. MAX-288: its event gives how many, the newest's day and the size,
/// the toast built from them.
/// How: 2 past sessions; a start with no size limit, then one with a 1 byte limit; the
/// toast of fixed events.
#[test]
fn pruning_is_told_in_a_toast() {
    let dir = crate::capture::tests::temp_dir("prune_toast");
    let text = CaptureFormat::default();
    for _ in 0..2 {
        crate::capture::tests::write_test_session(&dir, "/dev/ttyUSB0", &text, b"x\r\n", b"");
        std::thread::sleep(Duration::from_millis(2));
    }
    let mut unlimited = app();
    unlimited.settings.sessions.max_size = crate::configs::settings::ByteSize(0);
    unlimited.start_session(Some(dir.clone()));
    unlimited.wait_pruning();
    assert_eq!(toasts(&unlimited), Vec::<String>::new());
    drop(unlimited);

    // the session above received nothing: removed as empty, not in the toast
    let mut tiny = app();
    tiny.settings.sessions.max_size = crate::configs::settings::ByteSize(1);
    tiny.start_session(Some(dir.clone()));
    // pruned on a thread (MAX-320): nothing said until it's done
    assert_eq!(toasts(&tiny), Vec::<String>::new());
    tiny.wait_pruning();
    let toasts = toasts(&tiny);
    assert_eq!(toasts.len(), 1, "{toasts:?}");
    assert!(
        toasts[0].starts_with("Session folder full: removed the 2 oldest sessions (up to "),
        "{toasts:?}"
    );
    let published = tiny.events.after(0).last().unwrap();
    assert!(
        matches!(
            &published.event,
            Event::SessionsPruned { removed: 2, up_to: Some(_), size } if *size > 0
        ),
        "{:?}",
        published.event
    );
    drop(tiny);

    let pruned = |removed| Event::SessionsPruned {
        removed,
        up_to: Some("2026-10-12".to_string()),
        size: 14 << 20,
    };
    let text = |event: Event| event.note().unwrap().text;
    assert_eq!(
        text(pruned(1)),
        "Session folder full: removed the oldest session (up to 2026-10-12, 14MB)"
    );
    assert_eq!(
        text(pruned(3)),
        "Session folder full: removed the 3 oldest sessions (up to 2026-10-12, 14MB)"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A line cut by a replay starting or stopping ends there in the text recording, before the
/// device marker, instead of being dropped or joined to the other source's bytes.
/// How: a text recording, "hal" received live, a replay started, "rep" received from it, the
/// replay stopped, then "live\r\n".
#[test]
fn text_recording_ends_the_line_cut_by_a_replay() {
    let dir = crate::capture::tests::temp_dir("text_cut_by_replay");
    let path = dir.join("rec.log");
    let mut app = app();
    app.settings.capture.timestamp = false;
    let _ = app.start_capture(&dir.join("rec"), Stream::Text, false);
    app.feed_rx(b"hal");
    let session = crate::capture::tests::device("/dev/ttyUSB1");
    app.start_replay(dir.join("old.raw"), Some(&session));
    app.feed_rx(b"rep");
    assert!(app.stop_replay());
    app.feed_rx(b"live\r\n");
    app.recorder.stop();

    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 5, "{lines:#?}");
    assert_eq!([lines[0], lines[2], lines[4]], ["hal", "rep", "live"]);
    assert!(lines[1].starts_with("── device: old.raw"), "{lines:#?}");
    assert!(lines[3].starts_with("── device: "), "{lines:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-276: the toasts said go to the session's `.notices` file, a repeat once; while a replay
/// runs, to the live link's session it paused. No session, no file and no error.
/// How: a session in a temp folder, a warning twice and an info, a replay and another info,
/// the file read back past the times; then an app without a session.
#[test]
fn notices_go_to_the_session_file() {
    let dir = crate::capture::tests::temp_dir("notices");
    let mut app = app();
    app.start_session(Some(dir.clone()));
    app.show_note(Note::warn("busy"));
    app.show_note(Note::warn("busy"));
    app.show_note(Note::info("done"));
    app.start_replay(PathBuf::from("/tmp/a.raw"), None);
    app.show_note(Note::info("while replaying"));
    let sessions = crate::capture::list_sessions(&dir).unwrap();
    let notices = sessions[0].raw_path().unwrap().with_extension("notices");
    let text = std::fs::read_to_string(notices).unwrap();
    let lines: Vec<&str> = text.lines().map(|line| &line[9..]).collect();
    assert!(lines.contains(&"warn    busy"), "{text}");
    assert_eq!(
        lines.iter().filter(|line| line.ends_with(" busy")).count(),
        1
    );
    assert!(lines.contains(&"info    done"), "{text}");
    assert!(lines.contains(&"info    while replaying"), "{text}");

    let mut none = super::tests::app();
    none.show_note(Note::info("nowhere"));
    assert_eq!(none.notifications.history().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-221: a loaded group ends with its last separator the view's last row, however the
/// window's size differs from the size the session was recorded at: the auto size mode
/// resizes the grid to the window after the load, so the end is put in view after it.
/// How: 60 lines recorded on a 42-row grid, loaded in a 28-row window, a 50-row one and a
/// 42-row one, a frame's viewport update after the load.
#[test]
fn group_load_ends_in_view_at_any_window_size() {
    let dir = crate::capture::tests::temp_dir("group_load_view");
    let raw: String = (0..60).map(|i| format!("line {i}\r\n")).collect();
    let mut session = crate::capture::tests::write_test_session(
        &dir,
        "/dev/a",
        &CaptureFormat::default(),
        raw.as_bytes(),
        b"",
    );
    let recorded = TerminalSize { rows: 42, cols: 80 };
    session.meta.as_mut().unwrap().terminal = Some(recorded);

    for window in [28, 50, 42] {
        let mut app = app();
        app.settings.mode = Mode::Terminal;
        let viewport = crate::app::ViewportSize::new(80, window);
        app.update_viewport(viewport);
        app.load_group(std::slice::from_ref(&session), 1000);
        app.update_viewport(viewport);

        let lines = app.terminal_mode.all_text_lines();
        let separator = (lines.iter())
            .rposition(|line| line.starts_with("── end of session"))
            .unwrap();
        assert_eq!(lines[separator - 1], "line 59", "{window} rows");
        let (_, bottom) = app.terminal_mode.visible_lines();
        assert_eq!(
            bottom, separator,
            "{window} rows: the separator last in view"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
