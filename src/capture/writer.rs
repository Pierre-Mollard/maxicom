//! The capture files written on a thread of their own (MAX-321): a slow or stuck file system
//! (a network drive) never holds the loop, which reads the link. The recorder batches what it
//! writes in memory as before and hands each batch to this thread, with the other file work of
//! the session backup (its folder, meta, comments and notices), in the order it was asked
use std::{
    collections::HashMap,
    fs::File,
    io::{self, Seek, SeekFrom, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

/// The most bytes waiting for the writer thread: past it, what comes in isn't saved, so a disk
/// that stopped answering doesn't fill the memory
pub const MAX_QUEUED: u64 = 32 << 20;
/// How long one piece of file work may take before the writer thread is said to be stuck
const STUCK_AFTER: Duration = Duration::from_secs(5);
/// How long the last handle waits for the thread to write what's left (a quit): past it, what
/// isn't written is given up, so a disk that doesn't answer never holds a quit
const LAST_WAIT: Duration = if cfg!(test) {
    Duration::from_millis(200)
} else {
    Duration::from_secs(5)
};

/// The open files of the writer thread, by id
pub type Files = HashMap<u64, File>;

/// A piece of file work for the writer thread
type Job = Box<dyn FnOnce(&mut Files) -> io::Result<()> + Send>;

/// The first error of a session backup's or recording's file work, from the writer thread: it
/// stops being written once there is one
pub type Failure = Arc<Mutex<Option<String>>>;

/// The writer thread's handle, shared by the recorder and its writers. The thread ends once the
/// last handle is gone and it did all it was asked: dropping the last one waits for that
#[derive(Clone)]
pub struct FileWriter {
    inner: Arc<Inner>,
}

struct Inner {
    jobs: Option<Sender<(Job, Option<Failure>)>>,
    /// Closed by the thread once it ended
    ended: Mutex<mpsc::Receiver<()>>,
    /// The bytes handed to the thread and not written yet
    queued: Arc<AtomicU64>,
    /// When the job the thread is in started, in ms from `started` (0: none)
    busy_since: Arc<AtomicU64>,
    started: Instant,
    /// The tests read the files right after writing: each job waited for, unless a test
    /// checks the waiting itself (`FileWriter::unwaited`)
    #[cfg(test)]
    waited: bool,
}

/// The ids of the files the writer threads hold
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

impl FileWriter {
    pub fn new() -> Self {
        Self::start(true)
    }

    /// A writer whose jobs the tests don't wait for
    #[cfg(test)]
    pub fn unwaited() -> Self {
        Self::start(false)
    }

    #[cfg_attr(not(test), allow(unused_variables))]
    fn start(waited: bool) -> Self {
        let (jobs, todo) = mpsc::channel::<(Job, Option<Failure>)>();
        let busy_since = Arc::new(AtomicU64::new(0));
        let started = Instant::now();
        let busy = busy_since.clone();
        let (end, ended) = mpsc::channel::<()>();
        thread::spawn(move || {
            let _end = end;
            let mut files = Files::new();
            for (job, failure) in todo {
                // a failed writer is written no more: its next jobs would fail as well
                if failure.as_ref().is_some_and(failed) {
                    continue;
                }
                busy.store(millis_since(started) + 1, Ordering::Relaxed);
                let result = job(&mut files);
                busy.store(0, Ordering::Relaxed);
                if let (Err(err), Some(failure)) = (result, failure)
                    && let Ok(mut first) = failure.lock()
                {
                    first.get_or_insert(err.to_string());
                }
            }
        });
        Self {
            inner: Arc::new(Inner {
                jobs: Some(jobs),
                ended: Mutex::new(ended),
                queued: Arc::default(),
                busy_since,
                started,
                #[cfg(test)]
                waited,
            }),
        }
    }

    /// `job` done on the thread after what was asked before; its error kept in `failure`
    pub fn run(
        &self,
        failure: &Failure,
        job: impl FnOnce(&mut Files) -> io::Result<()> + Send + 'static,
    ) {
        self.send(Box::new(job), Some(failure.clone()));
    }

    /// A file opened already, written from now on by the thread: its id
    pub fn adopt(&self, file: File) -> u64 {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        self.send(
            Box::new(move |files: &mut Files| {
                files.insert(id, file);
                Ok(())
            }),
            None,
        );
        id
    }

    /// A file the thread opens with `open`: its id, before it is open
    pub fn open(
        &self,
        failure: &Failure,
        open: impl FnOnce() -> io::Result<File> + Send + 'static,
    ) -> u64 {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        self.run(failure, move |files| {
            files.insert(id, open()?);
            Ok(())
        });
        id
    }

    /// `bytes` appended to the file `id`, counted as queued until then
    pub fn append(&self, failure: &Failure, id: u64, bytes: Vec<u8>) {
        let queued = Queued::new(&self.inner.queued, bytes.len() as u64);
        self.run(failure, move |files| {
            let _queued = queued;
            match files.get_mut(&id) {
                Some(file) => file.write_all(&bytes),
                None => Ok(()),
            }
        });
    }

    /// The bytes handed to the thread and not written yet
    pub fn queued(&self) -> u64 {
        self.inner.queued.load(Ordering::Relaxed)
    }

    /// Whether the thread falls behind: stuck in one piece of file work for `STUCK_AFTER`
    /// (a disk that stopped answering), or with more than `MAX_QUEUED` bytes to write
    pub fn is_behind(&self) -> bool {
        let since = self.inner.busy_since.load(Ordering::Relaxed);
        let stuck = since > 0
            && millis_since(self.inner.started).saturating_sub(since - 1)
                >= STUCK_AFTER.as_millis() as u64;
        stuck || self.queued() > MAX_QUEUED
    }

    /// What the file `from` holds, appended to the file `to`, read through `from`'s own handle:
    /// on Windows the session `.raw` lock blocks reads from any other one
    pub fn copy(&self, failure: &Failure, from: u64, to: u64) {
        self.run(failure, move |files| {
            let (Some(mut reader), Some(mut target)) = (files.remove(&from), files.remove(&to))
            else {
                return Ok(());
            };
            let copied = reader
                .seek(SeekFrom::Start(0))
                .and_then(|_| io::copy(&mut reader, &mut target));
            files.insert(from, reader);
            files.insert(to, target);
            copied.map(|_| ())
        });
    }

    /// The file `id`'s modification time set to now, a sign of life of its recording: an error
    /// is let go, a missed beat costs nothing (MAX-321)
    pub fn touch(&self, id: u64) {
        self.send(
            Box::new(move |files: &mut Files| {
                if let Some(file) = files.get(&id) {
                    let _ = touch_now(file);
                }
                Ok(())
            }),
            None,
        );
    }

    /// The file `id` closed, after what was asked before
    pub fn close(&self, id: u64) {
        self.send(
            Box::new(move |files: &mut Files| {
                files.remove(&id);
                Ok(())
            }),
            None,
        );
    }

    /// Waits for the thread to do all it was asked so far, for the tests
    #[cfg(test)]
    pub fn wait(&self) {
        let (sender, done) = mpsc::channel();
        if let Some(jobs) = &self.inner.jobs {
            let signal: Job = Box::new(move |_| {
                let _ = sender.send(());
                Ok(())
            });
            let _ = jobs.send((signal, None));
        }
        let _ = done.recv();
    }

    fn send(&self, job: Job, failure: Option<Failure>) {
        if let Some(jobs) = &self.inner.jobs {
            let _ = jobs.send((job, failure));
        }
        #[cfg(test)]
        if self.inner.waited {
            self.wait();
        }
    }
}

impl Drop for Inner {
    /// The last handle gone (a quit): the thread does what is left, then ends. Waited for at
    /// most `LAST_WAIT`, then given up with a word on the shell, the TUI gone by then
    fn drop(&mut self) {
        drop(self.jobs.take());
        let ended = self
            .ended
            .get_mut()
            .map(|ended| ended.recv_timeout(LAST_WAIT));
        if let Ok(Err(RecvTimeoutError::Timeout)) = ended {
            eprintln!(
                "maxicom: the disk didn't answer for {} s: the end of the session backup or \
                 recording isn't written",
                LAST_WAIT.as_secs()
            );
        }
    }
}

/// Bytes counted as queued while it lives: dropped once written, or once its job is dropped
/// unrun (a failed writer's)
struct Queued {
    count: Arc<AtomicU64>,
    bytes: u64,
}

impl Queued {
    fn new(count: &Arc<AtomicU64>, bytes: u64) -> Self {
        count.fetch_add(bytes, Ordering::Relaxed);
        Self {
            count: count.clone(),
            bytes,
        }
    }
}

impl Drop for Queued {
    fn drop(&mut self) {
        self.count.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

/// `file`'s modification time set to now by the file system's clock where it has one: a
/// network drive's server sets it (`UTIME_NOW`), the time other machines compare theirs with
fn touch_now(file: &File) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        let times = [
            libc::timespec {
                tv_sec: 0,
                tv_nsec: libc::UTIME_OMIT,
            },
            libc::timespec {
                tv_sec: 0,
                tv_nsec: libc::UTIME_NOW,
            },
        ];
        // the two times are valid for the call, the file open
        if unsafe { libc::futimens(file.as_raw_fd(), times.as_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
    #[cfg(not(unix))]
    file.set_modified(std::time::SystemTime::now())
}

fn millis_since(started: Instant) -> u64 {
    started.elapsed().as_millis() as u64
}

/// Whether `failure` holds an error
pub fn failed(failure: &Failure) -> bool {
    failure.lock().is_ok_and(|first| first.is_some())
}

/// The error `failure` holds, once
pub fn take_failure(failure: &Failure) -> Option<String> {
    failure.lock().ok()?.take()
}

#[cfg(test)]
#[path = "../tests/capture/writer.rs"]
mod tests;
