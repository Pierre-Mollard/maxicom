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
    time::{Duration, Instant},
};

use base64::prelude::*;
use interprocess::local_socket::Stream;
use serde_json::{Value as Json, json};

use super::{Line, read_line};
use crate::{
    api::{
        self, Running,
        client::{self, Found, Greeted, HELLO_WAIT},
        rpc::RpcError,
    },
    commands::build::one_line,
};

/// Why a tool has no maxicom when none runs
const NONE_RUNNING: &str = "no maxicom is running with its [api] enabled: ask the user to start one, e.g. `maxicom --headless`";

/// How many chars the name an agent takes keeps at most (MAX-325): it shows in popups
pub const NAME_MAX: usize = 30;

/// The maxicoms reached, by pid, and the name the agent took for what it does (MAX-325): kept
/// here as each call says `hello` again, so every maxicom hears it
#[derive(Default)]
pub struct Maxicoms {
    by_pid: Mutex<HashMap<u32, Arc<Maxicom>>>,
    name: Mutex<Option<String>>,
}

impl Maxicoms {
    /// The agent takes `name`, on one line and cut to `NAME_MAX`; an empty one takes it back
    pub fn rename(&self, name: &str) {
        let name = one_line(&[name], NAME_MAX);
        *self.name.lock().unwrap_or_else(|p| p.into_inner()) = Some(name).filter(|n| !n.is_empty());
    }

    /// The name given to the maxicoms in `hello`: `agent`, the agent's own, then the one it
    /// took, never alone, as "maxicom mcp (claude-code: flash tests)"
    pub fn client_name(&self, agent: Option<&str>) -> String {
        let name = self.name.lock().unwrap_or_else(|p| p.into_inner());
        match (agent, name.as_deref()) {
            (Some(agent), Some(name)) => format!("maxicom mcp ({agent}: {name})"),
            (Some(agent), None) => format!("maxicom mcp ({agent})"),
            (None, Some(name)) => format!("maxicom mcp (unknown agent: {name})"),
            (None, None) => "maxicom mcp".to_string(),
        }
    }

    /// The maxicoms running now, as `list_instances` gives them: each one's `hello` and
    /// `answering: true`, or its pid, its link from the lock files and `answering: false`
    /// when it doesn't answer
    pub fn list(&self, agent: Option<&str>) -> Vec<Json> {
        let (answering, silent) = self.found(agent);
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
    /// else, for the model to read. With its `hello`, fresh
    pub fn instance(
        &self,
        instance: Option<&str>,
        agent: Option<&str>,
    ) -> Result<Found<Arc<Maxicom>>, String> {
        let (answering, silent) = self.found(agent);
        if answering.is_empty() && silent.is_empty() {
            return Err(NONE_RUNNING.to_string());
        }
        client::pick(instance, answering, "`instance`")
    }

    /// The maxicoms running now: those that answer, with their `hello` (asked again on a kept
    /// connection, so its link is today's) and their connection, and those that don't answer
    /// in `HELLO_WAIT`. Each `hello` gives `client_name`. The connections of the
    /// maxicoms gone are dropped
    fn found(&self, agent: Option<&str>) -> (Vec<Found<Arc<Maxicom>>>, Vec<Running>) {
        let client = &self.client_name(agent);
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
                Ok(Err(_)) | Err(Lost::TimedOut | Lost::Cancelled) => silent.push(running),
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
        let Greeted::Answered(found) = client::greet(running.clone(), client, None) else {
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
    /// the agent cancelled the call before it was sent
    Cancelled,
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
        self.request(method, params, wait, None)
    }

    /// `run {command}`, announced: its reply once its job ends. `cancel` stops it: the job is
    /// cancelled in maxicom as soon as its number is known, the reply then `CANCELLED`
    pub fn run(&self, command: &str, cancel: &Cancel) -> Result<Result<Json, RpcError>, Lost> {
        let params = json!({ "command": command, "announce": true });
        self.request("run", params, None, Some(cancel))
    }

    /// `send {bytes}`, announced: the bytes sent to the device as they are, its reply once
    /// they are written; `cancel` stops it as it stops `run`
    pub fn send(&self, bytes: &[u8], cancel: &Cancel) -> Result<Result<Json, RpcError>, Lost> {
        let params = json!({ "bytes": BASE64_STANDARD.encode(bytes), "announce": true });
        self.request("send", params, None, Some(cancel))
    }

    /// A request and its reply: what `call`, `run` and `send` share. With `cancel`, the call listens
    /// to it too while it waits
    fn request(
        &self,
        method: &str,
        params: Json,
        wait: Option<Duration>,
        cancel: Option<&Cancel>,
    ) -> Result<Result<Json, RpcError>, Lost> {
        let id = self.next_id();
        let (heard_by, heard) = mpsc::channel();
        if let Some(cancel) = cancel
            && !cancel.listen(heard_by.clone())
        {
            return Err(Lost::Cancelled);
        }
        self.waiting.lock().insert(id, heard_by);
        // gone before the insert: its reader thread won't drop the sender
        if self.waiting.is_gone() || self.write(id, method, params).is_err() {
            self.waiting.lock().remove(&id);
            return Err(Lost::Gone);
        }
        let deadline = wait.map(|wait| Instant::now() + wait);
        let (mut job, mut cancelled) = (None, false);
        let replied = loop {
            let next = match deadline {
                Some(deadline) => heard
                    .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    .map_err(|err| match err {
                        mpsc::RecvTimeoutError::Timeout => Lost::TimedOut,
                        mpsc::RecvTimeoutError::Disconnected => Lost::Gone,
                    }),
                None => heard.recv().map_err(|_| Lost::Gone),
            };
            match next {
                Ok(Heard::Reply(reply)) => break Ok(reply),
                Ok(Heard::Job(number)) => job = Some(number),
                Ok(Heard::Cancel) => cancelled = true,
                Err(lost) => break Err(lost),
            }
            // cancelled, its number known: stopped in maxicom, the reply still awaited
            if cancelled && let Some(number) = job.take() {
                let _ = self.write(self.next_id(), "cancel", json!({ "job": number }));
            }
        };
        if let Some(cancel) = cancel {
            cancel.stop_listening();
        }
        if replied.is_err() {
            self.waiting.lock().remove(&id);
        }
        replied
    }

    fn next_id(&self) -> u64 {
        self.last_id.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Writes a request to the maxicom, whole, under the lock the call threads share. A
    /// request nobody waits for (`cancel`) has its reply dropped by the reader thread
    fn write(&self, id: u64, method: &str, params: Json) -> io::Result<()> {
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let to_maxicom = (self.to_maxicom.lock()).unwrap_or_else(|p| p.into_inner());
        let mut stream: &Stream = &to_maxicom;
        writeln!(stream, "{request}").and_then(|()| stream.flush())
    }
}

/// What a call waiting on a maxicom hears
#[derive(Debug, PartialEq)]
pub enum Heard {
    /// its job's number, from the `job` notification of an announced `run`
    Job(u64),
    /// its reply
    Reply(Result<Json, RpcError>),
    /// the agent cancelled it
    Cancel,
}

/// The cancel of one agent's call (MAX-296): `notifications/cancelled` sets it, and tells the
/// call waiting on a maxicom, if one is
#[derive(Default)]
pub struct Cancel {
    state: Mutex<(bool, Option<mpsc::Sender<Heard>>)>,
}

impl Cancel {
    /// Cancels the call: the one waiting hears it, a later one doesn't start
    pub fn cancel(&self) {
        let mut state = self.lock();
        state.0 = true;
        if let Some(listener) = state.1.take() {
            let _ = listener.send(Heard::Cancel);
        }
    }

    /// `listener` told of the cancel from now on; false when it came already
    fn listen(&self, listener: mpsc::Sender<Heard>) -> bool {
        let mut state = self.lock();
        if state.0 {
            return false;
        }
        state.1 = Some(listener);
        true
    }

    fn stop_listening(&self) {
        self.lock().1 = None;
    }

    fn lock(&self) -> MutexGuard<'_, (bool, Option<mpsc::Sender<Heard>>)> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The pipe from one maxicom: its stream as its reader thread reads it
struct FromMaxicom(Arc<Stream>);

impl Read for FromMaxicom {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        (&*self.0).read(buffer)
    }
}

/// The calls waiting on one maxicom, by our request id, shared with its reader thread; gone
/// once its connection ended, the senders then dropped
#[derive(Default)]
struct Waiting {
    calls: Mutex<HashMap<u64, mpsc::Sender<Heard>>>,
    gone: AtomicBool,
}

impl Waiting {
    fn lock(&self) -> MutexGuard<'_, HashMap<u64, mpsc::Sender<Heard>>> {
        self.calls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn is_gone(&self) -> bool {
        self.gone.load(Ordering::SeqCst)
    }
}

/// The reader thread of one maxicom: each reply from it handed to the call waiting for it,
/// and each `job` notification to the call that announced it, until the connection ends,
/// which leaves every waiting call `Lost::Gone`. The events aren't followed: the `events`
/// tool polls the log (MAX-288)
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
        if message.get("method").and_then(Json::as_str) == Some("job") {
            let params = &message["params"];
            if let (Some(id), Some(job)) = (params["id"].as_u64(), params["job"].as_u64())
                && let Some(call) = waiting.lock().get(&id)
            {
                let _ = call.send(Heard::Job(job));
            }
            continue;
        }
        let Some(id) = message.get("id").and_then(Json::as_u64) else {
            continue;
        };
        let reply = match message.remove("error") {
            Some(error) => Err(RpcError::from_reply(&error)),
            None => Ok(message.remove("result").unwrap_or_default()),
        };
        if let Some(call) = waiting.lock().remove(&id) {
            let _ = call.send(Heard::Reply(reply));
        }
    }
    // gone first, then the senders dropped: a call inserting after sees it gone
    waiting.gone.store(true, Ordering::SeqCst);
    waiting.lock().clear();
}

#[cfg(test)]
#[path = "../tests/mcp/maxicoms.rs"]
mod tests;
