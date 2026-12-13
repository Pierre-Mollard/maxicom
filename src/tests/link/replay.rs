//! Reading a replay: pause, delay, progress, restart.
use super::*;

/// What a read gives once the reader thread read something, or the file ended (MAX-321): the
/// loop reads again each turn, the tests until then
fn read_once_ready(replay: &mut Replay, buf: &mut [u8]) -> usize {
    let started = Instant::now();
    loop {
        let n = replay.read(buf).unwrap();
        if n > 0 || replay.is_finished() || started.elapsed() > Duration::from_secs(5) {
            return n;
        }
        thread::sleep(Duration::from_millis(1));
    }
}

fn replay_of(name: &str, bytes: &[u8]) -> (Replay, std::path::PathBuf) {
    let path = std::env::temp_dir().join(format!(
        "maxicom_test_{}_replay_{name}.raw",
        std::process::id()
    ));
    std::fs::write(&path, bytes).unwrap();
    (Replay::open(&path, Duration::ZERO).unwrap(), path)
}

/// A paused replay reads nothing until resumed; the progress counts what was read, to the
/// end; a restart reads it all again from the top.
/// How: a 10-byte file read 4 bytes at a time, paused once, then restarted.
#[test]
fn pause_progress_and_restart() {
    let (mut replay, path) = replay_of("controls", b"0123456789");
    let mut buf = [0; 4];
    assert_eq!(read_once_ready(&mut replay, &mut buf), 4);
    assert_eq!((replay.progress(), replay.percent()), ((4, 10), 40));
    replay.pause();
    assert_eq!(replay.read(&mut buf).unwrap(), 0);
    replay.resume();
    while read_once_ready(&mut replay, &mut buf) > 0 {}
    assert!(replay.is_finished());
    assert_eq!((replay.progress(), replay.percent()), ((10, 10), 100));

    replay.restart().unwrap();
    assert!(!replay.is_finished());
    assert_eq!(replay.progress(), (0, 10));
    assert_eq!(read_once_ready(&mut replay, &mut buf), 4);
    assert_eq!(&buf, b"0123");
    let _ = std::fs::remove_file(&path);
}

/// The delay waits between two buffers, and can change while it plays.
/// How: a long delay, a read refused, then no delay.
#[test]
fn delay_changes_while_playing() {
    let (mut replay, path) = replay_of("delay", b"ab");
    replay.set_delay(Duration::from_secs(60));
    let mut buf = [0; 1];
    assert_eq!(replay.read(&mut buf).unwrap(), 0);
    replay.set_delay(Duration::ZERO);
    assert_eq!(read_once_ready(&mut replay, &mut buf), 1);
    let _ = std::fs::remove_file(&path);
}

/// MAX-321: the file is read by a thread: while it has read nothing (a disk that doesn't
/// answer), a read gives nothing at once and the replay goes on; what it reads then is given
/// out in order, and its end ends the replay.
/// How: the reader swapped for a channel the test fills.
#[test]
fn a_stuck_reader_never_holds_a_read() {
    let (mut replay, path) = replay_of("stuck_reader", b"");
    let (chunks, ahead) = mpsc::sync_channel(AHEAD_CHUNKS);
    replay.ahead = Some(ahead);
    let mut buf = [0; 2];
    let started = Instant::now();
    assert_eq!(replay.read(&mut buf).unwrap(), 0);
    assert!(started.elapsed() < Duration::from_millis(100));
    assert!(!replay.is_finished());

    chunks.send(Ok(b"abc".to_vec())).unwrap();
    assert_eq!(replay.read(&mut buf).unwrap(), 2);
    assert_eq!(&buf, b"ab");
    assert_eq!(replay.read(&mut buf).unwrap(), 1);
    assert_eq!(buf[0], b'c');
    drop(chunks);
    assert_eq!(replay.read(&mut buf).unwrap(), 0);
    assert!(replay.is_finished());
    let _ = std::fs::remove_file(&path);
}
