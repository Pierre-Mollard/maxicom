use std::{
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{self, Sender},
    },
    thread,
    time::{Duration, SystemTime},
};

use super::modem_rx::Event;

/// The file being written
struct Current {
    /// The name it was sent with, and the number its name took (0: none)
    name: String,
    index: usize,
    /// Its name once complete, when no file takes it meanwhile
    path: PathBuf,
    /// Where it's written meanwhile: `<path>.part`
    part: PathBuf,
    writer: BufWriter<File>,
    written: u64,
    mtime: Option<u64>,
}

/// Where a download's files go (MAX-162): the receiver's events applied to the disk. Each file
/// is written as `<name>.part`, given its name when complete, and never over an existing
/// file, one made during the download included (MAX-317): a name taken gets `.1`, `.2`... A
/// failed download leaves its `.part`
pub struct Download {
    folder: PathBuf,
    /// XMODEM's file name, as it sends none
    xmodem_name: Option<String>,
    current: Option<Current>,
    /// The files complete, with their sizes, not yet taken
    received: Vec<(PathBuf, u64)>,
    count: usize,
    /// The bytes of the files complete, for the summary at the end
    total: u64,
    /// The last file complete, with its size
    last: Option<(PathBuf, u64)>,
}

impl Download {
    pub fn new(folder: PathBuf, xmodem_name: Option<String>) -> Self {
        Self {
            folder,
            xmodem_name,
            current: None,
            received: Vec::new(),
            count: 0,
            total: 0,
            last: None,
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The file being written, else the XMODEM file to write
    pub fn name(&self) -> Option<String> {
        match &self.current {
            Some(current) => current.path.file_name().map(|n| n.to_string_lossy().into()),
            None => self.xmodem_name.clone(),
        }
    }

    /// The `.part` of the file being written, kept when the download stops
    pub fn partial(&self) -> Option<&Path> {
        self.current.as_ref().map(|current| current.part.as_path())
    }

    /// How many files are complete
    pub fn count(&self) -> usize {
        self.count
    }

    /// The bytes of the files complete
    pub fn total(&self) -> u64 {
        self.total
    }

    /// The last file complete, with its size
    pub fn last(&self) -> Option<&(PathBuf, u64)> {
        self.last.as_ref()
    }

    /// The files completed since the last call, with their sizes
    pub fn take_received(&mut self) -> Vec<(PathBuf, u64)> {
        std::mem::take(&mut self.received)
    }

    pub fn apply(&mut self, event: Event) -> io::Result<()> {
        match event {
            Event::File { name, mtime, .. } => {
                self.open(&name, mtime)?;
            }
            Event::Data(data) => {
                let current = self.current_or_xmodem()?;
                current.writer.write_all(&data)?;
                current.written += data.len() as u64;
            }
            Event::FileEnd => {
                // an XMODEM file with no data still gets its (empty) file
                self.current_or_xmodem()?;
                if let Some(current) = self.current.take() {
                    self.finish(current)?;
                }
            }
        }
        Ok(())
    }

    /// The file being written; XMODEM's, opened at its first data
    fn current_or_xmodem(&mut self) -> io::Result<&mut Current> {
        if self.current.is_none() {
            let name = self
                .xmodem_name
                .clone()
                .unwrap_or_else(|| "received.bin".into());
            self.open(&name, None)?;
        }
        Ok(self.current.as_mut().expect("opened above"))
    }

    /// `name` in the folder, or `name.1`, `name.2`... when it or its `.part` exists
    fn open(&mut self, name: &str, mtime: Option<u64>) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        let mut index = 0;
        loop {
            let candidate = numbered(name, index);
            let path = self.folder.join(&candidate);
            let part = self.folder.join(format!("{candidate}.part"));
            if !path.exists() {
                // `create_new` fails when the `.part` exists: the next name then
                match File::create_new(&part) {
                    Ok(file) => {
                        self.current = Some(Current {
                            name: name.to_string(),
                            index,
                            path,
                            part,
                            writer: BufWriter::new(file),
                            written: 0,
                            mtime,
                        });
                        return Ok(());
                    }
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(e),
                }
            }
            index += 1;
        }
    }

    /// Flushed, dated as the sender said, given its name
    fn finish(&mut self, current: Current) -> io::Result<()> {
        let file = current.writer.into_inner().map_err(|e| e.into_error())?;
        // the sender's date: one past what a `SystemTime` holds is left out (MAX-317), and one
        // the system can't set isn't worth failing the download for. The file keeps today's
        let date = (current.mtime)
            .and_then(|mtime| SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(mtime)));
        if let Some(date) = date {
            let _ = file.set_modified(date);
        }
        drop(file);
        let path = self.publish(&current.part, &current.name, current.index, current.path)?;
        self.received.push((path.clone(), current.written));
        self.last = Some((path, current.written));
        self.count += 1;
        self.total += current.written;
        Ok(())
    }

    /// The `.part` given its name without replacing a file made there during the download
    /// (MAX-317): linked to the name, which fails when the name is taken, the `.part` then
    /// removed; a name taken goes on to the next number. Where the disk makes no links (FAT,
    /// exFAT), renamed once the name is checked free, as before. `path` is `name` numbered
    /// `index`; where it went
    fn publish(
        &self,
        part: &Path,
        name: &str,
        mut index: usize,
        mut path: PathBuf,
    ) -> io::Result<PathBuf> {
        loop {
            match fs::hard_link(part, &path) {
                Ok(()) => {
                    // the file is in place: a `.part` left is only a second name of it
                    let _ = fs::remove_file(part);
                    return Ok(path);
                }
                Err(_) if !path.exists() => {
                    fs::rename(part, &path)?;
                    return Ok(path);
                }
                Err(_) => {
                    index += 1;
                    path = self.folder.join(numbered(name, index));
                }
            }
        }
    }
}

/// A download written by a thread of its own (MAX-321): the loop hands it the receiver's
/// events and reads what it said after the last one it applied, so a slow or stuck disk never
/// holds the loop. An error comes back at the next event
pub struct DownloadWriter {
    folder: PathBuf,
    events: Sender<Event>,
    said: Arc<Mutex<Said>>,
    /// The tests read the files right after: each event waited for, unless a test checks the
    /// waiting itself
    #[cfg(test)]
    waited: bool,
}

/// What the download said after the last event its thread applied, for the loop
#[derive(Default)]
pub struct Said {
    name: Option<String>,
    partial: Option<PathBuf>,
    received: Vec<(PathBuf, u64)>,
    count: usize,
    total: u64,
    last: Option<(PathBuf, u64)>,
    /// The events handed to the thread and not applied yet
    pub pending: usize,
    error: Option<io::Error>,
}

impl DownloadWriter {
    pub fn new(download: Download) -> Self {
        let folder = download.folder().to_path_buf();
        // XMODEM's name before its first data
        let said = Said {
            name: download.name(),
            ..Said::default()
        };
        let said = Arc::new(Mutex::new(said));
        let (events, todo) = mpsc::channel::<Event>();
        let shared = said.clone();
        thread::spawn(move || {
            let mut download = download;
            for event in todo {
                let applied = download.apply(event);
                let Ok(mut said) = shared.lock() else {
                    return;
                };
                said.name = download.name();
                said.partial = download.partial().map(Path::to_path_buf);
                said.received.extend(download.take_received());
                (said.count, said.total) = (download.count(), download.total());
                said.last = download.last().cloned();
                said.pending -= 1;
                if let Err(err) = applied {
                    said.error.get_or_insert(err);
                }
            }
        });
        Self {
            folder,
            events,
            said,
            #[cfg(test)]
            waited: true,
        }
    }

    /// A writer with no thread: what it's handed is never applied, its state for the test to
    /// change
    #[cfg(test)]
    pub fn stuck() -> (Self, Arc<Mutex<Said>>) {
        let said = Arc::new(Mutex::new(Said::default()));
        let writer = Self {
            folder: PathBuf::new(),
            events: mpsc::channel().0,
            said: said.clone(),
            waited: false,
        };
        (writer, said)
    }

    /// `event` handed to the thread; the error of one it applied before, if any
    pub fn apply(&mut self, event: Event) -> io::Result<()> {
        let mut said = self
            .said
            .lock()
            .map_err(|_| io::Error::other("download stopped"))?;
        if let Some(err) = said.error.take() {
            return Err(err);
        }
        said.pending += 1;
        drop(said);
        let _ = self.events.send(event);
        // the tests read the files right after; `a_stuck_download_never_holds_a_step` the wait
        #[cfg(test)]
        while self.waited && self.is_writing() {
            thread::yield_now();
        }
        Ok(())
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Whether the thread still has events to apply: the download isn't over until it did
    pub fn is_writing(&self) -> bool {
        self.said().is_some_and(|said| said.pending > 0)
    }

    pub fn name(&self) -> Option<String> {
        self.said()?.name.clone()
    }

    pub fn partial(&self) -> Option<PathBuf> {
        self.said()?.partial.clone()
    }

    pub fn take_received(&mut self) -> Vec<(PathBuf, u64)> {
        (self.said()).map_or_else(Vec::new, |mut said| std::mem::take(&mut said.received))
    }

    pub fn count(&self) -> usize {
        self.said().map_or(0, |said| said.count)
    }

    pub fn total(&self) -> u64 {
        self.said().map_or(0, |said| said.total)
    }

    pub fn last(&self) -> Option<(PathBuf, u64)> {
        self.said()?.last.clone()
    }

    fn said(&self) -> Option<std::sync::MutexGuard<'_, Said>> {
        self.said.lock().ok()
    }
}

/// `name`, or `name.<index>` past 0
fn numbered(name: &str, index: usize) -> String {
    match index {
        0 => name.to_string(),
        index => format!("{name}.{index}"),
    }
}

#[cfg(test)]
#[path = "../tests/transfer/download.rs"]
mod tests;
