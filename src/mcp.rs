//! `maxicom mcp`: an MCP server over stdio (MAX-149), started by an AI client, the agent, as
//! its child process. Two sides: the agent's, stdio, here (JSON-RPC lines from the agent on
//! stdin, to it on stdout, nothing else there: the server's own messages go to stderr), and
//! the maxicoms', their API sockets (`maxicoms`). Each request of the agent runs on its own call
//! thread, so a long call doesn't hold the others; stdin closing ends the server
mod maxicoms;
pub mod output;
mod protocol;
mod tools;

use std::{
    collections::HashMap,
    io::{self, BufRead, Write},
    process::ExitCode,
    sync::{Arc, Mutex},
    thread::JoinHandle,
};

use serde_json::Value as Json;

use crate::api::rpc::{self, RpcError};

use maxicoms::Cancel;
use protocol::{Answer, Server};

/// `maxicom mcp` with `args`, the words after `mcp`
pub fn main(args: Vec<String>) -> ExitCode {
    match args.first().map(String::as_str) {
        None => {}
        Some("--help" | "-h") if args.len() == 1 => {
            print_help();
            return ExitCode::SUCCESS;
        }
        Some(arg) => {
            eprintln!("maxicom mcp: unknown argument '{arg}'");
            eprintln!("See maxicom mcp --help.");
            return ExitCode::from(2); // a usage error, as maxicom cli's
        }
    }
    let to_agent = Arc::new(ToAgent::new(io::stdout()));
    // the call threads still running end with the process
    let _call_threads = serve_agent(io::stdin().lock(), &to_agent);
    ExitCode::SUCCESS
}

/// The agent's side of stdio, its writing half: the lines to the agent, one message each,
/// written whole by the call threads that share it
pub struct ToAgent<W> {
    stdout: Mutex<W>,
}

impl<W: Write> ToAgent<W> {
    pub fn new(stdout: W) -> Self {
        Self {
            stdout: Mutex::new(stdout),
        }
    }

    /// Writes `line` and its newline: an agent gone (it quit) is left to stdin's end
    fn send(&self, line: &str) {
        let mut stdout = (self.stdout.lock()).unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = writeln!(stdout, "{line}").and_then(|()| stdout.flush());
    }
}

/// The agent's requests still running, by their id's JSON text, each with its cancel: a
/// request cancelled is taken out, its call told (MAX-296), and its call thread then sends no
/// reply
#[derive(Default)]
struct RunningCalls {
    ids: Mutex<HashMap<String, Arc<Cancel>>>,
}

impl RunningCalls {
    /// `id` running: its cancel, for its call
    fn start(&self, id: &Json) -> Arc<Cancel> {
        let cancel = Arc::new(Cancel::default());
        self.lock().insert(id.to_string(), Arc::clone(&cancel));
        cancel
    }

    /// Takes `id` out: whether it was still running, so its reply is due
    fn finish(&self, id: &Json) -> bool {
        self.lock().remove(&id.to_string()).is_some()
    }

    /// Takes `id` out and cancels its call: whether it was still running
    fn cancel(&self, id: &Json) -> bool {
        let cancel = self.lock().remove(&id.to_string());
        cancel.inspect(|cancel| cancel.cancel()).is_some()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<Cancel>>> {
        self.ids
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Reads the agent's requests from `from_agent` until its end, each one answered on its own
/// call thread through `to_agent`. Returns the call threads still running then, for the tests
/// to wait for
pub fn serve_agent<W: Write + Send + 'static>(
    mut from_agent: impl BufRead,
    to_agent: &Arc<ToAgent<W>>,
) -> Vec<JoinHandle<()>> {
    let mut call_threads: Vec<JoinHandle<()>> = Vec::new();
    let running = Arc::new(RunningCalls::default());
    let server = Arc::new(Server::default());
    let mut line = Vec::new();
    loop {
        line.clear();
        match read_line(&mut from_agent, &mut line) {
            Ok(Line::End) | Err(_) => break,
            Ok(Line::TooLong) => {
                let message = format!("a line is {} bytes at most", rpc::MAX_LINE);
                eprintln!("maxicom mcp: {message}");
                to_agent.send(&rpc::reply(&Json::Null, Err(RpcError::parse(message))));
                continue;
            }
            Ok(Line::Read) => {}
        }
        let text = line.trim_ascii();
        if text.is_empty() {
            continue;
        }
        let request = match rpc::parse(text) {
            Ok(request) => request,
            // the agent's reply to a request of ours: none sent yet
            Err(_) if is_response(text) => continue,
            Err(refusal) => {
                eprintln!("maxicom mcp: {}", refusal.error.message);
                to_agent.send(&rpc::reply(&refusal.id, Err(refusal.error)));
                continue;
            }
        };
        // a notification gets no reply
        let Some(id) = request.id.clone() else {
            if request.method == "notifications/cancelled" {
                cancel(&running, request.params.as_ref());
            }
            continue;
        };
        call_threads.retain(|call| !call.is_finished());
        let cancel = running.start(&id);
        let to_agent = Arc::clone(to_agent);
        let running = Arc::clone(&running);
        let server = Arc::clone(&server);
        // named by the agent's id, as a debugger lists it
        let spawned = std::thread::Builder::new()
            .name(format!("mcp-call {id}"))
            .spawn(move || {
                let answer = server.answer(&request, &cancel);
                if !running.finish(&id) {
                    return;
                }
                match answer {
                    Answer::Reply(reply) => to_agent.send(&rpc::reply(&id, reply)),
                    // held open, no reply: it carries no notification
                    Answer::Listening(acknowledged) => to_agent.send(&acknowledged),
                }
            });
        match spawned {
            Ok(call) => call_threads.push(call),
            Err(err) => eprintln!("maxicom mcp: no thread for a call: {err}"),
        }
    }
    call_threads
}

/// `notifications/cancelled`: the request it names gets no reply, and its job in maxicom is
/// cancelled (MAX-296). An unknown or ended one is ignored, as the spec says
fn cancel(running: &RunningCalls, params: Option<&Json>) {
    if let Some(id) = params.and_then(|params| params.get("requestId"))
        && running.cancel(id)
    {
        eprintln!("maxicom mcp: call {id} cancelled");
    }
}

/// What reading a line gave
enum Line {
    /// a line, its newline included unless the input ended there
    Read,
    /// a line longer than `rpc::MAX_LINE`, skipped up to its newline
    TooLong,
    /// the end of the input
    End,
}

/// Reads a line into `line`, at most `rpc::MAX_LINE` bytes kept: a longer one is skipped
fn read_line(input: &mut impl BufRead, line: &mut Vec<u8>) -> io::Result<Line> {
    let mut limited = io::Read::take(&mut *input, rpc::MAX_LINE as u64);
    if limited.read_until(b'\n', line)? == 0 {
        return Ok(Line::End);
    }
    if line.last() == Some(&b'\n') || line.len() < rpc::MAX_LINE {
        return Ok(Line::Read);
    }
    // the rest of the line, dropped as it comes
    loop {
        let buffer = input.fill_buf()?;
        match memchr::memchr(b'\n', buffer) {
            Some(end) => {
                input.consume(end + 1);
                return Ok(Line::TooLong);
            }
            None if buffer.is_empty() => return Ok(Line::TooLong),
            None => {
                let read = buffer.len();
                input.consume(read);
            }
        }
    }
}

/// Whether `text` is a JSON-RPC response: no method, a result or an error
fn is_response(text: &[u8]) -> bool {
    match serde_json::from_slice::<Json>(text) {
        Ok(Json::Object(object)) => {
            !object.contains_key("method")
                && (object.contains_key("result") || object.contains_key("error"))
        }
        _ => false,
    }
}

fn print_help() {
    println!(
        "\
maxicom mcp — an MCP server for AI agents, over stdio

Usage:
  maxicom mcp

  Started by an AI agent (Claude Code, OpenCode, Codex CLI, Pi...) as one of
  its MCP servers, for example:
    claude mcp add --scope user maxicom -- maxicom mcp
  It reaches the maxicoms running on this computer, started before or after
  it, with their [api] enabled; for a bench, the agent runs
  ssh bench maxicom mcp. Its messages go to stderr: stdout carries only the
  protocol.

Options:
  -h, --help               Print help
"
    );
}

#[cfg(test)]
#[path = "tests/mcp.rs"]
mod tests;
