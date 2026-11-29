//! The maxicoms' side of `maxicom mcp` (MAX-149): one API connection per maxicom running, by
//! its pid, opened on its first call and kept, as the `[api]` "Always" answer belongs to a
//! connection. The call threads share it, and their calls overlap: each one writes its request
//! to the maxicom, and the connection's reader thread, `mcp-maxicom <pid>`, hands each reply
//! from the maxicom to the call thread waiting for it, by our request id. A maxicom that quit
//! is reached again on the next call
use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader, Read, Write},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

use interprocess::local_socket::Stream;
use serde_json::{Value as Json, json};

use super::{Line, read_line};
use crate::api::{
    self, Running,
    client::{self, Found, Greeted, HELLO_WAIT},
    rpc::RpcError,
};

/// Why a tool has no maxicom when none runs
const NONE_RUNNING: &str = "no maxicom is running with its [api] enabled: ask the user to start one, e.g. `maxicom --headless`";

/// The maxicoms reached, by pid
#[derive(Default)]
pub struct Maxicoms {
    by_pid: Mutex<HashMap<u32, Arc<Maxicom>>>,
}

impl Maxicoms {
    /// The maxicoms running now, as `list_instances` gives them: each one's `hello` and
    /// `answering: true`, or its pid, its link from the lock files and `answering: false`
    /// when it doesn't answer
    pub fn list(&self, client: &str) -> Vec<Json> {
        let (answering, silent) = self.found(client);
        let answering = answering.into_iter().map(|found| {
            let mut hello = found.hello;
            hello["answering"] = json!(true);
            hello
        });
        let silent = (silent.into_iter())
            .map(|running| json!({ "pid": running.pid, "link": running.link, "answering": false }));
        answering.chain(silent).collect()
    }

    /// The maxicom `instance` names for a tool, by the CLI's rule (`client::pick`): its pid,
    /// its saved link's name or its address, else the only one running; why there's none
    /// else, for the model to read
    pub fn instance(&self, instance: Option<&str>, client: &str) -> Result<Arc<Maxicom>, String> {
        let (answering, silent) = self.found(client);
        if answering.is_empty() && silent.is_empty() {
            return Err(NONE_RUNNING.to_string());
        }
        client::pick(instance, answering, "`instance`").map(|found| found.connection)
    }

    /// The maxicoms running now: those that answer, with their `hello` (asked again on a kept
    /// connection, so its link is today's) and their connection, and those that don't answer
    /// in `HELLO_WAIT`. A new connection says `hello` as `client`. The connections of the
    /// maxicoms gone are dropped
    fn found(&self, client: &str) -> (Vec<Found<Arc<Maxicom>>>, Vec<Running>) {
        let running = api::running(
            api::socket_dir().as_deref(),
            crate::link::lock::lock_dir().as_deref(),
        );
        self.lock()
            .retain(|pid, _| running.iter().any(|running| running.pid == *pid));
        let (mut answering, mut silent) = (Vec::new(), Vec::new());
        for running in running {
            let Some((maxicom, greeted)) = self.reach(&running, client) else {
                silent.push(running);
                continue;
            };
            let hello = match greeted {
                Some(hello) => Ok(Ok(hello)),
                None => maxicom.call("hello", json!({ "client": client }), Some(HELLO_WAIT)),
            };
            match hello {
                Ok(Ok(hello)) => answering.push(Found {
                    pid: running.pid,
                    hello,
                    location: running.location,
                    connection: maxicom,
                }),
                Ok(Err(_)) | Err(Lost::TimedOut) => silent.push(running),
                // quit since it was listed
                Err(Lost::Gone) => {
                    self.lock().remove(&running.pid);
                }
            }
        }
        (answering, silent)
    }

    /// The connection to `running`: the one kept, else a new one saying `hello` as `client`,
    /// with that `hello`'s answer; none when it refuses the connection or doesn't answer
    fn reach(&self, running: &Running, client: &str) -> Option<(Arc<Maxicom>, Option<Json>)> {
        let kept = self.lock().get(&running.pid).cloned();
        if let Some(maxicom) = kept.filter(|maxicom| !maxicom.waiting.is_gone()) {
            return Some((maxicom, None));
        }
        let Greeted::Answered(found) = client::greet(running.clone(), client) else {
            return None;
        };
        let hello = found.hello.clone();
        let maxicom = match Maxicom::start(found) {
            Ok(maxicom) => Arc::new(maxicom),
            Err(err) => {
                eprintln!("maxicom mcp: no thread for maxicom {}: {err}", running.pid);
                return None;
            }
        };
        self.lock().insert(running.pid, Arc::clone(&maxicom));
        Some((maxicom, Some(hello)))
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<u32, Arc<Maxicom>>> {
        self.by_pid
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Why a call to a maxicom got no reply
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lost {
    /// the maxicom quit, or its connection broke
    Gone,
    /// no reply in the time given
    TimedOut,
}

/// One maxicom reached: the pipe to it, written by the call threads one request at a time,
/// and the calls waiting for its replies
pub struct Maxicom {
    to_maxicom: Mutex<Arc<Stream>>,
    waiting: Arc<Waiting>,
    last_id: AtomicU64,
}

impl Maxicom {
    /// The connection `greet` opened, shared with its reader thread, started on it with the
    /// bytes read past `hello`'s reply first
    fn start(found: Found<client::Connection>) -> io::Result<Self> {
        let last_id = found.connection.last_id;
        let reader = found.connection.reader;
        let early = reader.buffer().to_vec();
        let to_maxicom = Arc::new(reader.into_inner());
        let from_maxicom = FromMaxicom(Arc::clone(&to_maxicom));
        let from_maxicom = BufReader::new(io::Cursor::new(early).chain(from_maxicom));
        let waiting = Arc::new(Waiting::default());
        let reader_waiting = Arc::clone(&waiting);
        std::thread::Builder::new()
            .name(format!("mcp-maxicom {}", found.pid))
            .spawn(move || read_from_maxicom(from_maxicom, &reader_waiting))?;
        Ok(Self {
            to_maxicom: Mutex::new(to_maxicom),
            waiting,
            last_id: AtomicU64::new(last_id),
        })
    }

    /// `method` called with `params`: its reply, waiting at most `wait` (none: for ever)
    pub fn call(
        &self,
        method: &str,
        params: Json,
        wait: Option<Duration>,
    ) -> Result<Result<Json, RpcError>, Lost> {
        let id = self.last_id.fetch_add(1, Ordering::SeqCst) + 1;
        let (reply_to, reply) = mpsc::channel();
        self.waiting.lock().insert(id, reply_to);
        // gone before the insert: its reader thread won't drop the sender
        if self.waiting.is_gone() {
            self.waiting.lock().remove(&id);
            return Err(Lost::Gone);
        }
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let written = {
            let to_maxicom = (self.to_maxicom.lock()).unwrap_or_else(|p| p.into_inner());
            let mut stream: &Stream = &to_maxicom;
            writeln!(stream, "{request}").and_then(|()| stream.flush())
        };
        if written.is_err() {
            self.waiting.lock().remove(&id);
            return Err(Lost::Gone);
        }
        let replied = match wait {
            Some(wait) => reply.recv_timeout(wait).map_err(|err| match err {
                mpsc::RecvTimeoutError::Timeout => Lost::TimedOut,
                mpsc::RecvTimeoutError::Disconnected => Lost::Gone,
            }),
            None => reply.recv().map_err(|_| Lost::Gone),
        };
        if replied == Err(Lost::TimedOut) {
            self.waiting.lock().remove(&id);
        }
        replied
    }
}

/// The pipe from one maxicom: its stream as its reader thread reads it
struct FromMaxicom(Arc<Stream>);

impl Read for FromMaxicom {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        (&*self.0).read(buffer)
    }
}

/// The calls waiting for a reply from one maxicom, by our request id, shared with its reader
/// thread; gone once its connection ended, the senders then dropped
#[derive(Default)]
struct Waiting {
    replies: Mutex<HashMap<u64, mpsc::Sender<Result<Json, RpcError>>>>,
    gone: AtomicBool,
}

impl Waiting {
    fn lock(&self) -> MutexGuard<'_, HashMap<u64, mpsc::Sender<Result<Json, RpcError>>>> {
        self.replies
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn is_gone(&self) -> bool {
        self.gone.load(Ordering::SeqCst)
    }
}

/// The reader thread of one maxicom: each reply from it handed to the call waiting for it,
/// until the connection ends, which leaves every waiting call `Lost::Gone`
// TODO: (MAX-296) the notifications, for the event tools
fn read_from_maxicom(mut from_maxicom: impl BufRead, waiting: &Waiting) {
    let mut line = Vec::new();
    loop {
        line.clear();
        match read_line(&mut from_maxicom, &mut line) {
            Ok(Line::End) | Err(_) => break,
            Ok(Line::TooLong) => continue,
            Ok(Line::Read) => {}
        }
        let Ok(Json::Object(mut message)) = serde_json::from_slice::<Json>(&line) else {
            continue;
        };
        let Some(id) = message.get("id").and_then(Json::as_u64) else {
            continue;
        };
        let reply = match message.remove("error") {
            Some(error) => Err(RpcError::from_reply(&error)),
            None => Ok(message.remove("result").unwrap_or_default()),
        };
        if let Some(reply_to) = waiting.lock().remove(&id) {
            let _ = reply_to.send(reply);
        }
    }
    // gone first, then the senders dropped: a call inserting after sees it gone
    waiting.gone.store(true, Ordering::SeqCst);
    waiting.lock().clear();
}

#[cfg(test)]
#[path = "../tests/mcp/maxicoms.rs"]
mod tests;
