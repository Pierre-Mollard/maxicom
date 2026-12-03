//! `search-sessions` (MAX-221): a job waits for a search through the session archive, which
//! reads the files on a thread of its own while the app goes on. Each search is the app's,
//! by its number, which the job's `Wait::Search` holds; one whose job is gone is stopped
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};

use super::App;
use crate::capture::{
    Direction, SearchReport, Session, SessionFilter, line_end, list_sessions, spawn_search,
};
use crate::commands::{
    Origin,
    jobs::{Caller, Wait},
    query::utc,
    report::{Answer, Note, Report},
    value::Value,
};

/// A search asked for: its text, the sessions it reads, its direction, the hits it gives (by
/// their number in its order), and its command as it ran, for its answer
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRequest {
    pub query: &'static str,
    pub command: String,
    pub text: String,
    pub filter: SessionFilter,
    pub direction: Direction,
    pub window: Range<usize>,
}

/// A search running on its thread: what it was asked, its stop flag, where its report comes;
/// the user's waits in no job (it would hold their commands): its answer opens when it ends
#[derive(Debug)]
pub struct SessionSearch {
    id: u64,
    request: SearchRequest,
    stop: Arc<AtomicBool>,
    done: Receiver<SearchReport>,
    users: bool,
}

impl App {
    /// Starts `request` from `origin` on the session folder, on a thread. The chain of a
    /// trigger, a profile or a client waits for its end; the user's goes on at once, their
    /// search replacing one of theirs still running
    pub fn start_session_search(&mut self, origin: &Origin, request: SearchRequest) -> Report {
        let Some(dir) = self.sessions_dir.clone() else {
            return Report::failed(format!("{}: no session folder", request.query));
        };
        let users = origin.is_user();
        if users {
            self.stop_user_searches();
        }
        let id = self.next_search;
        self.next_search += 1;
        let stop = Arc::new(AtomicBool::new(false));
        let done = spawn_request(dir, &request, Arc::clone(&stop));
        let note = format!("Searching the sessions for '{}'", request.text);
        self.session_searches.push(SessionSearch {
            id,
            request,
            stop,
            done,
            users,
        });
        Report {
            notes: vec![Note::info(note).in_slot(SLOT)],
            wait: (!users).then_some(Wait::Search { search: id }),
            ..Report::default()
        }
    }

    /// The searches ended: each answers the job waiting for it, which goes on; the user's
    /// says what it found in place of its "Searching" note, and opens its answer unless a
    /// popup is open (it would take their keys). Whether one ended (the screen changed)
    pub fn poll_session_searches(&mut self) -> bool {
        let mut ended = Vec::new();
        self.session_searches
            .retain(|search| match search.done.try_recv() {
                Ok(report) => {
                    let found = found_text(&search.request, &report);
                    let answer = answer(&search.request, &report);
                    ended.push((search.id, search.users, Ok((answer, found))));
                    false
                }
                Err(TryRecvError::Empty) => true,
                Err(TryRecvError::Disconnected) => {
                    let failed = format!("{}: the search stopped", search.request.query);
                    ended.push((search.id, search.users, Err(failed)));
                    false
                }
            });
        let any = !ended.is_empty();
        for (id, users, outcome) in ended {
            if users {
                match outcome {
                    Ok((answer, found)) => {
                        self.show_note(Note::info(found).in_slot(SLOT));
                        if self.overlay.is_none() {
                            let report = Report {
                                answer: Some(answer),
                                ..Report::default()
                            };
                            self.present(&Caller::input(), report);
                        }
                    }
                    Err(failed) => self.notify_error(failed),
                }
                continue;
            }
            let report = match outcome {
                Ok((answer, _)) => Report {
                    answer: Some(answer),
                    ..Report::default()
                },
                Err(failed) => Report::failed(failed),
            };
            let Some(caller) = self.jobs.waiting(|wait| waits_for(wait, id)) else {
                continue;
            };
            if let Some(job) = caller.job {
                self.jobs.resume(job);
            }
            self.present(&caller, report);
        }
        any
    }

    /// The searches kept in step with their jobs: one whose job is gone (cancelled, failed)
    /// stopped and dropped. The user's have none
    pub fn sync_session_searches(&mut self) {
        let jobs = &self.jobs;
        self.session_searches.retain(|search| {
            let kept = search.users || jobs.waiting(|wait| waits_for(wait, search.id)).is_some();
            if !kept {
                search.stop.store(true, Ordering::Relaxed);
            }
            kept
        });
    }

    /// The session `stem` of the session folder and where the line part at `offset` in its
    /// `.raw` ends, for `replay-at` (MAX-221)
    pub fn session_hit(&self, stem: &str, offset: u64) -> Result<(Session, u64), String> {
        let dir = self.sessions_dir.as_deref().ok_or("no session folder")?;
        let sessions = list_sessions(dir).map_err(|e| e.to_string())?;
        let session = (sessions.into_iter())
            .find(|session| session.stem == stem)
            .ok_or_else(|| format!("no session {stem}"))?;
        let raw = session
            .raw_path()
            .ok_or_else(|| format!("{stem} has no .raw"))?;
        let end = line_end(raw, offset).map_err(|e| e.to_string())?;
        Ok((session, end))
    }

    /// The user's searches stopped and dropped: a new one replaces them, their `cancel` stops
    /// them. Whether one ran
    pub fn stop_user_searches(&mut self) -> bool {
        let before = self.session_searches.len();
        self.session_searches.retain(|search| {
            if search.users {
                search.stop.store(true, Ordering::Relaxed);
            }
            !search.users
        });
        self.session_searches.len() < before
    }
}

/// The notification box a search's notes share: its result replaces its "Searching" note
const SLOT: &str = "session-search";

/// What a search found, said to the user: `search-sessions: 15 hits for 'brownout' in 399
/// sessions`
fn found_text(request: &SearchRequest, report: &SearchReport) -> String {
    let hits = match report.total {
        0 => "no hit".to_string(),
        1 => "1 hit".to_string(),
        n => format!("{n} hits"),
    };
    let sessions = match report.sessions {
        1 => "1 session".to_string(),
        n => format!("{n} sessions"),
    };
    format!(
        "{}: {hits} for '{}' in {sessions}",
        request.query, request.text
    )
}

/// The thread searching the sessions of `dir` as `request` asks, its filter kept
fn spawn_request(
    dir: PathBuf,
    request: &SearchRequest,
    stop: Arc<AtomicBool>,
) -> Receiver<SearchReport> {
    let filter = request.filter.clone();
    let sessions = move || {
        let mut sessions = list_sessions(&dir).unwrap_or_default();
        sessions.retain(|session| filter.keeps(session));
        sessions
    };
    let (text, window) = (request.text.clone(), request.window.clone());
    spawn_search(sessions, text, request.direction, window, stop)
}

/// A search's answer: what it searched and in which sessions (the filters given), how many
/// hits in all and how many sessions read,
/// `cut` when hits are left after the ones given, then each hit: its session (stem, name),
/// device, place in the session's `.raw`, time and line
pub fn answer(request: &SearchRequest, report: &SearchReport) -> Answer {
    let hits = report.hits.iter().map(|hit| {
        let mut entries = vec![("session".to_string(), Value::text(&hit.stem))];
        if let Some(name) = &hit.name {
            entries.push(("name".to_string(), Value::text(name)));
        }
        entries.extend([
            ("device".to_string(), Value::text(&hit.port)),
            ("offset".to_string(), Value::Int(hit.offset as i64)),
            ("end".to_string(), Value::Int(hit.end as i64)),
        ]);
        if let Some(time) = hit.time {
            entries.push(("time".to_string(), Value::text(utc(time))));
        }
        entries.push(("line".to_string(), Value::text(&hit.text)));
        Value::Map(entries)
    });
    let direction = match request.direction {
        Direction::Forward => "forward",
        Direction::Backward => "backward",
    };
    let after = request.window.start + report.hits.len();
    let filter = &request.filter;
    let mut entries = vec![("text".to_string(), Value::text(&request.text))];
    if let Some(device) = &filter.device {
        entries.push(("device".to_string(), Value::text(device)));
    }
    if let Some(since) = filter.since {
        entries.push(("since".to_string(), Value::text(since.to_string())));
    }
    if let Some(until) = filter.until {
        entries.push(("until".to_string(), Value::text(until.to_string())));
    }
    entries.extend([
        ("direction".to_string(), Value::text(direction)),
        ("from".to_string(), Value::Int(request.window.start as i64)),
        ("total".to_string(), Value::Int(report.total as i64)),
        ("cut".to_string(), Value::Bool(after < report.total)),
        ("sessions".to_string(), Value::Int(report.sessions as i64)),
        ("hits".to_string(), Value::List(hits.collect())),
    ]);
    let value = Value::Map(entries);
    Answer {
        query: request.query,
        command: request.command.clone(),
        value,
    }
}

fn waits_for(wait: &Wait, id: u64) -> bool {
    matches!(wait, Wait::Search { search } if *search == id)
}

#[cfg(test)]
#[path = "../tests/app/session_search.rs"]
mod tests;
