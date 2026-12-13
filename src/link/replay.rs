//! A raw capture played back as if a device sent it: one buffer every `delay`, then nothing.
//! It can pause, change its delay and start again from the top, and says how far it read
//! (MAX-166). The file is read ahead by a thread of its own, so a slow file system never holds
//! the loop (MAX-321)
use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

/// What the reader thread reads at once
const AHEAD_CHUNK: usize = 64 * 1024;
/// How many chunks it reads ahead of the replay
const AHEAD_CHUNKS: usize = 4;

use super::LinkError;

/// What the replay controls do to the replay playing (MAX-166)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayControl {
    Pause,
    Resume,
    Delay(Duration),
    Restart,
}

pub struct Replay {
    path: PathBuf,
    /// The chunks the reader thread read, in order, closed at the file's end; none once
    /// loaded (MAX-321)
    ahead: Option<Receiver<io::Result<Vec<u8>>>>,
    /// The chunk being given out, from `at`
    chunk: Vec<u8>,
    at: usize,
    delay: Duration,
    last_chunk: Instant,
    finished: bool,
    paused: bool,
    read: u64,
    size: u64,
}

impl Replay {
    /// The file at `path`, opened here so one that doesn't open is said at once, then read by
    /// its thread
    pub fn open(path: &Path, delay: Duration) -> io::Result<Self> {
        let mut replay = Self::without_reader(path, delay)?;
        replay.ahead = Some(read_ahead(File::open(path)?));
        Ok(replay)
    }

    /// A replay with nothing left to read: what it plays was loaded at once (MAX-202)
    pub fn loaded(path: &Path) -> io::Result<Self> {
        let mut replay = Self::without_reader(path, Duration::ZERO)?;
        replay.finished = true;
        replay.read = replay.size;
        Ok(replay)
    }

    fn without_reader(path: &Path, delay: Duration) -> io::Result<Self> {
        let size = std::fs::metadata(path)?.len();
        Ok(Self {
            path: path.to_path_buf(),
            ahead: None,
            chunk: Vec::new(),
            at: 0,
            delay,
            last_chunk: Instant::now(),
            finished: false,
            paused: false,
            read: 0,
            size,
        })
    }

    /// Whether the whole file was read (MAX-166)
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Nothing more is read until `resume`
    pub fn pause(&mut self) {
        self.paused = true;
    }

    pub fn resume(&mut self) {
        self.paused = false;
    }

    /// The wait between two buffers from now on
    pub fn set_delay(&mut self, delay: Duration) {
        self.delay = delay;
    }

    /// Back to the top of the file, not finished, its pause and delay kept: opened again, read
    /// by a new thread
    pub fn restart(&mut self) -> io::Result<()> {
        self.ahead = Some(read_ahead(File::open(&self.path)?));
        (self.chunk, self.at) = (Vec::new(), 0);
        self.read = 0;
        self.finished = false;
        self.last_chunk = Instant::now();
        Ok(())
    }

    /// The bytes read so far, and the file's size when it was opened
    pub fn progress(&self) -> (u64, u64) {
        (self.read, self.size)
    }

    /// How much of the file was read, in percent; a whole empty file is 100
    pub fn percent(&self) -> u64 {
        if self.size == 0 {
            return if self.finished { 100 } else { 0 };
        }
        (self.read.min(self.size) * 100) / self.size
    }

    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, LinkError> {
        if self.finished || self.paused || self.last_chunk.elapsed() < self.delay {
            return Ok(0);
        }

        if buf.is_empty() {
            return Ok(0);
        }

        if self.at == self.chunk.len() {
            let Some(ahead) = &self.ahead else {
                return Ok(0);
            };
            match ahead.try_recv() {
                Ok(Ok(chunk)) => (self.chunk, self.at) = (chunk, 0),
                Ok(Err(e)) => return Err(LinkError::ReadFailed(e)),
                // nothing read yet: the next turn
                Err(TryRecvError::Empty) => return Ok(0),
                Err(TryRecvError::Disconnected) => {
                    self.finished = true;
                    return Ok(0);
                }
            }
        }
        let n = buf.len().min(self.chunk.len() - self.at);
        buf[..n].copy_from_slice(&self.chunk[self.at..self.at + n]);
        self.at += n;
        self.last_chunk = Instant::now();
        self.read += n as u64;
        Ok(n)
    }
}

/// `file` read by a thread of its own, `AHEAD_CHUNKS` chunks ahead of what was taken: the
/// chunks in order, an error last, closed at its end or once nobody takes them
fn read_ahead(mut file: File) -> Receiver<io::Result<Vec<u8>>> {
    let (sender, chunks) = mpsc::sync_channel(AHEAD_CHUNKS);
    thread::spawn(move || {
        loop {
            let mut chunk = vec![0; AHEAD_CHUNK];
            let sent = match file.read(&mut chunk) {
                Ok(0) => return,
                Ok(n) => {
                    chunk.truncate(n);
                    sender.send(Ok(chunk))
                }
                Err(e) => {
                    let _ = sender.send(Err(e));
                    return;
                }
            };
            if sent.is_err() {
                return;
            }
        }
    });
    chunks
}

#[cfg(test)]
#[path = "../tests/link/replay.rs"]
mod tests;
