//! The thread writing the capture files (MAX-321).

use super::*;

/// MAX-321: the last handle waits for the writer thread at most `LAST_WAIT`: a disk that
/// doesn't answer never holds a quit.
/// How: the thread held by a job waiting on the test, then its only handle dropped.
#[test]
fn the_last_handle_waits_a_bounded_time() {
    let writer = FileWriter::unwaited();
    let (gate, held) = mpsc::channel::<()>();
    writer.run(&Failure::default(), move |_| {
        let _ = held.recv();
        Ok(())
    });
    let started = Instant::now();
    drop(writer);
    let waited = started.elapsed();
    assert!(
        waited >= LAST_WAIT && waited < Duration::from_secs(2),
        "{waited:?}"
    );
    // the thread ends with it
    drop(gate);
}

/// MAX-321: `touch` sets a file's modification time to now, a recording's sign of life.
/// How: a temp file dated an hour back, handed to the writer, touched.
#[test]
fn touch_dates_a_file_now() {
    let path = std::env::temp_dir().join(format!("maxicom_test_{}_touch", std::process::id()));
    std::fs::write(&path, "x").unwrap();
    let file = std::fs::File::options().append(true).open(&path).unwrap();
    let hour_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
    file.set_modified(hour_ago).unwrap();
    let writer = FileWriter::new();
    let id = writer.adopt(file);
    writer.touch(id);
    let changed = std::fs::metadata(&path).unwrap().modified().unwrap();
    assert!(changed.elapsed().unwrap() < Duration::from_secs(60));
    let _ = std::fs::remove_file(&path);
}
