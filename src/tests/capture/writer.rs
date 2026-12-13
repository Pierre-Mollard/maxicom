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
