//! The client side of the API (MAX-149, moved from `maxicom cli`): what `maxicom cli` and
//! `maxicom mcp` share to reach a running maxicom. A connection a request at a time, the
//! maxicoms found by their sockets and their `hello`, and the rule picking one of them
use std::{
    io::{self, BufRead, BufReader, Write},
    time::Duration,
};

use interprocess::local_socket::{Stream, prelude::*};
use serde_json::{Map, Value as Json, json};

use crate::api::{self, Running, rpc::RpcError};

/// How long a maxicom has to answer `hello`: one that doesn't is left out
pub const HELLO_WAIT: Duration = Duration::from_secs(1);

/// A connection to a maxicom: a request at a time, its reply read past the notifications
pub struct Connection {
    pub reader: BufReader<Stream>,
    pub last_id: u64,
}

impl Connection {
    pub fn open(location: &str) -> io::Result<Self> {
        Ok(Self {
            reader: BufReader::new(api::connect(location)?),
            last_id: 0,
        })
    }

    /// How long a read waits, none for ever (not on Windows pipes, which wait for ever)
    pub fn wait_at_most(&self, wait: Option<Duration>) {
        let _ = self.reader.get_ref().set_recv_timeout(wait);
    }

    /// `method` called with `params`: its reply's result, or its error. The connection ending
    /// first is `UnexpectedEof`
    pub fn call(&mut self, method: &str, params: Json) -> io::Result<Result<Json, RpcError>> {
        self.last_id += 1;
        let id = json!(self.last_id);
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        (self.reader.get_mut()).write_all(format!("{request}\n").as_bytes())?;
        loop {
            let mut message = self.next()?;
            if message.get("id") != Some(&id) {
                continue;
            }
            return Ok(match message.remove("error") {
                Some(error) => Err(RpcError::from_reply(&error)),
                None => Ok(message.remove("result").unwrap_or_default()),
            });
        }
    }

    /// The next message: a reply or a notification, a line that isn't one skipped. The
    /// connection ending first is `UnexpectedEof`
    pub fn next(&mut self) -> io::Result<Map<String, Json>> {
        loop {
            let mut line = String::new();
            if self.reader.read_line(&mut line)? == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            if let Ok(Json::Object(message)) = serde_json::from_str(&line) {
                return Ok(message);
            }
        }
    }
}

/// A maxicom that answered `hello`: its pid, its `hello`, its socket and what reaches it
pub struct Found<C> {
    pub pid: u32,
    pub hello: Json,
    pub location: String,
    pub connection: C,
}

impl<C> Found<C> {
    /// Whether `id` names it: its pid, its saved link's name or its address
    pub fn is(&self, id: &str) -> bool {
        self.pid.to_string() == id
            || self.hello["name"].as_str() == Some(id)
            || self.hello["address"].as_str() == Some(id)
    }

    /// Its line in a list: its pid and its link
    pub fn line(&self) -> String {
        let link = self.hello["link"].as_str().unwrap_or("?");
        format!("  {:>7}  {link}", self.pid)
    }
}

/// The maxicoms running, by pid: those that answer `hello`, each with its connection, and
/// those that take the connection but don't answer in `HELLO_WAIT` (busy, or stuck). One that
/// refuses the connect is left out: gone, or another user's pipe (Windows). With `socket`,
/// the one at that path only, its pid from its `hello` (MAX-292): an error when nothing is
/// there. `client` is the name given in `hello`, `caller` who makes its calls (MAX-323)
pub fn found(
    socket: Option<&str>,
    client: &str,
    caller: Option<&str>,
) -> Result<(Vec<Found<Connection>>, Vec<Running>), String> {
    let running = match socket {
        Some(path) => vec![Running {
            pid: 0,
            location: path.to_string(),
            link: None,
        }],
        None => api::running(
            api::socket_dir().as_deref(),
            crate::link::lock::lock_dir().as_deref(),
        ),
    };
    let (mut answering, mut silent) = (Vec::new(), Vec::new());
    for running in running {
        match greet(running, client, caller) {
            Greeted::Answered(found) => answering.push(found),
            Greeted::Silent(running) => silent.push(running),
            Greeted::Refused => {}
        }
    }
    match socket {
        Some(path) if answering.is_empty() && silent.is_empty() => {
            Err(format!("no maxicom answers at {path}"))
        }
        _ => Ok((answering, silent)),
    }
}

/// What saying `hello` to a maxicom gave
pub enum Greeted {
    /// it answered in `HELLO_WAIT`, its connection open
    Answered(Found<Connection>),
    /// it took the connection but didn't answer in time
    Silent(Running),
    /// it refused the connection: gone, or another user's pipe
    Refused,
}

/// Connects to `running` and says `hello` as `client`, for `caller` if any (MAX-149: one maxicom at a time, for
/// `maxicom mcp`'s connection per pid)
pub fn greet(running: Running, client: &str, caller: Option<&str>) -> Greeted {
    let Ok(mut connection) = Connection::open(&running.location) else {
        return Greeted::Refused;
    };
    connection.wait_at_most(Some(HELLO_WAIT));
    let mut params = json!({ "client": client });
    if let Some(caller) = caller {
        params["caller"] = json!(caller);
    }
    let hello = connection.call("hello", params);
    connection.wait_at_most(None);
    match hello {
        Ok(Ok(hello)) => Greeted::Answered(Found {
            pid: (hello["pid"].as_u64()).map_or(running.pid, |pid| pid as u32),
            hello,
            location: running.location,
            connection,
        }),
        _ => Greeted::Silent(running),
    }
}

/// The maxicom `id` names (`Found::is`), else the only one running; why there's none to pick
/// else, the ones to pick from listed. `option` is how the caller names a maxicom:
/// `--instance` for the CLI, `instance` for an MCP tool (MAX-149)
pub fn pick<C>(id: Option<&str>, found: Vec<Found<C>>, option: &str) -> Result<Found<C>, String> {
    let listed = |found: &[Found<C>]| {
        let lines: Vec<String> = found.iter().map(Found::line).collect();
        lines.join("\n")
    };
    let (mut matching, others): (Vec<_>, Vec<_>) =
        (found.into_iter()).partition(|found| id.is_none_or(|id| found.is(id)));
    match (matching.len(), id) {
        (1, _) => Ok(matching.remove(0)),
        (0, None) => Err("no maxicom is running, or its [api] isn't enabled".to_string()),
        (0, Some(id)) if others.is_empty() => Err(format!(
            "no maxicom is running, so none is '{id}', or its [api] isn't enabled"
        )),
        (0, Some(id)) => Err(format!(
            "no maxicom running is '{id}': pick one by its pid, its link's name or its \
             address:\n{}",
            listed(&others)
        )),
        (_, _) => Err(format!(
            "several maxicoms match: pick one with {option}, by its pid, its link's name or \
             its address:\n{}",
            listed(&matching)
        )),
    }
}

#[cfg(test)]
#[path = "../tests/api/client.rs"]
mod tests;
