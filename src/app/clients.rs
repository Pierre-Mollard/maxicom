//! The API's clients as the app knows them (MAX-286): who is connected, under which name,
//! what each ran and when it last read, told by the API server as its connections come and
//! go. The user sees them come and go as notices, one box per client name
use std::time::{Duration, Instant};

use jiff::Timestamp;

use super::App;
use crate::{
    commands::{Origin, query::wait_word, report::Note},
    configs::duration,
    event::{Cause, Event},
    notification::{API_SLOT, ToastLevel},
    overlays::{ClientRow, Overlay},
};

/// How long a client's command or read shows after it, so the quickest one is seen
const SHOWN_FOR: Duration = Duration::from_secs(1);

/// A connection of the API server, from its opening to its end: the name its `hello` gave, and
/// the caller when each call is a connection of its own (`maxicom cli`'s, MAX-323), when it opened, its last command and when, its last read, since when it
/// is busy and what it narrates (MAX-298); whether its call ended, its caller still narrating or busy
/// (MAX-324); whether its coming was said, what it last said in its box
#[derive(Debug, Clone)]
pub struct Client {
    pub name: Option<String>,
    pub caller: Option<String>,
    pub since: Timestamp,
    pub last_command: Option<(String, Instant)>,
    pub last_read: Option<Instant>,
    pub busy_since: Option<Instant>,
    pub narration: Option<String>,
    /// The animation step its narration came at: a long one slides from its start
    narrated_at: u64,
    away: bool,
    announced: bool,
    said: Option<String>,
}

impl Client {
    /// The box of its notices: one per name and caller, the API's own for all the unnamed
    fn key(&self) -> String {
        match (&self.name, &self.caller) {
            (Some(name), Some(caller)) => format!("api:{name} ({caller})"),
            (Some(name), None) => format!("api:{name}"),
            (None, _) => API_SLOT.to_string(),
        }
    }

    /// What its notices call it
    fn label(&self) -> String {
        match (&self.name, &self.caller) {
            (Some(name), Some(caller)) => format!("API client '{name}' ({caller})"),
            (Some(name), None) => format!("API client '{name}'"),
            (None, _) => "An API client".to_string(),
        }
    }

    /// When it last called: its last command or read, else when it got busy
    fn last_call(&self) -> Option<Instant> {
        let command = self.last_command.as_ref().map(|(_, at)| *at);
        [command, self.last_read, self.busy_since]
            .into_iter()
            .flatten()
            .max()
    }
}

impl App {
    /// A connection opened: a client, said only once it asks something, so a connection that
    /// only checks maxicom is alive shows nothing
    pub fn client_connected(&mut self, conn: u64) {
        let client = Client {
            name: None,
            caller: None,
            since: Timestamp::now(),
            last_command: None,
            last_read: None,
            busy_since: None,
            narration: None,
            narrated_at: 0,
            away: false,
            announced: false,
            said: None,
        };
        self.clients.insert(conn, client);
    }

    /// Its `hello` gave its name, and its caller if any. Not said yet: `maxicom cli` says
    /// `hello` to every maxicom to find the one it calls (MAX-323)
    pub fn client_named(&mut self, conn: u64, name: &str, caller: Option<&str>) {
        if let Some(client) = self.clients.get_mut(&conn) {
            client.name = Some(name.to_string());
            client.caller = caller.map(str::to_string);
        }
        self.join_caller(conn);
    }

    /// The call of `conn` takes over its caller's busy state and narration (MAX-324): those left by a
    /// call that ended, whose client goes, or those of another call still running. The last
    /// call to say something is the one shown
    pub fn join_caller(&mut self, conn: u64) {
        let Some(client) = self.clients.get(&conn) else {
            return;
        };
        if client.caller.is_none() {
            return;
        }
        let key = client.key();
        let others: Vec<u64> = (self.clients.iter())
            .filter(|&(&of, other)| of != conn && other.caller.is_some() && other.key() == key)
            .map(|(&of, _)| of)
            .collect();
        for of in others {
            let Some(other) = self.clients.get_mut(&of) else {
                continue;
            };
            let (busy_since, narration) = (other.busy_since.take(), other.narration.take());
            let narrated_at = other.narrated_at;
            let left = other.away.then(|| self.clients.remove(&of)).flatten();
            let Some(client) = self.clients.get_mut(&conn) else {
                return;
            };
            client.busy_since = client.busy_since.or(busy_since);
            if client.narration.is_none() && narration.is_some() {
                client.narration = narration;
                client.narrated_at = narrated_at;
            }
            if let Some(left) = left {
                client.since = client.since.min(left.since);
                client.last_command = client.last_command.take().or(left.last_command);
                client.last_read = client.last_read.or(left.last_read);
                // its row in the clients popup still drops it
                if let Some(Overlay::Clients(browser)) = &mut self.overlay {
                    browser.moved(of, conn);
                }
            }
        }
    }

    /// `drop` (MAX-324): the busy state and narration of the caller of `conn` ended at once, its next
    /// call said connected again; a client without a caller ends its own
    pub fn drop_caller(&mut self, conn: u64) -> Note {
        self.join_caller(conn);
        let Some(client) = self.clients.get_mut(&conn) else {
            return Note::warn("No such API client");
        };
        let (busy_since, narration) = (client.busy_since.take(), client.narration.take());
        let (key, name) = (client.key(), client.name.clone());
        let label = client.caller.clone().or(name.clone());
        let known = self.callers.remove(&key).is_some();
        let cause = Cause::from(&Origin::Client { conn, name });
        if busy_since.is_some() {
            let busy = false;
            let cause = cause.clone();
            self.emit(Event::Busy { busy, cause });
        }
        if narration.is_some() {
            self.emit(Event::Narrate { text: None, cause });
        }
        match label {
            Some(label) if known || busy_since.is_some() || narration.is_some() => {
                Note::info(format!("Dropped '{label}'"))
            }
            _ => Note::info("Nothing to drop"),
        }
    }

    /// It ran `command` (a `run` or a `send`)
    pub fn client_ran(&mut self, conn: u64, command: String) {
        if let Some(client) = self.clients.get_mut(&conn) {
            client.last_command = Some((command, Instant::now()));
        }
        self.announce_client(conn);
    }

    /// It read (a `query` or a `subscribe`)
    pub fn client_read(&mut self, conn: u64) {
        if let Some(client) = self.clients.get_mut(&conn) {
            client.last_read = Some(Instant::now());
        }
        self.announce_client(conn);
    }

    /// A client acts (MAX-298): one of its jobs runs (a `wait-for` too), it ran a
    /// command or read within `SHOWN_FOR`, or it said it is busy. Acting and reading show the
    /// same, every animation together
    pub fn client_active(&self) -> bool {
        let now = Instant::now();
        let recent = |at: Instant| now.duration_since(at) < SHOWN_FOR;
        (self.jobs.running()).any(|job| matches!(job.origin(), Origin::Client { .. }))
            || (self.clients.values()).any(|client| {
                client.busy_since.is_some()
                    || (client.last_command.as_ref()).is_some_and(|(_, at)| recent(*at))
                    || client.last_read.is_some_and(recent)
            })
    }

    /// `busy on` / `busy off [outcome]` from `origin` (MAX-298): the client shown busy between its
    /// calls until it says it's done, disconnects (a caller's call ending doesn't, MAX-324) or
    /// goes `[api] client_idle` without a call. The outcome given when done stays in its box.
    /// Only a client is busy: the user and maxicom's own chains are told so
    pub fn set_busy(
        &mut self,
        origin: &Origin,
        on: bool,
        outcome: Option<(ToastLevel, String)>,
    ) -> Note {
        let Origin::Client { conn, .. } = origin else {
            return Note::warn("busy is for API clients: it shows one busy between its calls");
        };
        let Some(client) = self.clients.get_mut(conn) else {
            return Note::warn("No such API client");
        };
        let note = match (on, client.busy_since) {
            (true, Some(_)) => Note::info("Already busy"),
            (true, None) => {
                client.busy_since = Some(Instant::now());
                Note::info("Busy: shown until `busy off`")
            }
            // its narration goes with it
            (false, Some(_)) => {
                client.busy_since = None;
                client.narration = None;
                Note::info("No longer busy")
            }
            (false, None) => {
                client.narration = None;
                Note::info("Not busy")
            }
        };
        if let Some((level, text)) = outcome {
            self.client_says(*conn, level, text);
        }
        note
    }

    /// Whether the client `origin` is busy (MAX-288); none when it isn't a client
    pub fn client_busy(&self, origin: &Origin) -> Option<bool> {
        let Origin::Client { conn, .. } = origin else {
            return None;
        };
        Some(self.clients.get(conn)?.busy_since.is_some())
    }

    /// What the client `origin` narrates (MAX-288); none when it isn't a client
    pub fn client_narration(&self, origin: &Origin) -> Option<Option<String>> {
        let Origin::Client { conn, .. } = origin else {
            return None;
        };
        Some(self.clients.get(conn)?.narration.clone())
    }

    /// `text` in the box of client `conn` (MAX-298): its `notify`, its outcome; kept there
    /// when it disconnects while the box still shows it. Shown as maxicom's own when the
    /// client is gone
    pub fn client_says(&mut self, conn: u64, level: ToastLevel, text: String) {
        let Some(client) = self.clients.get_mut(&conn) else {
            self.show_note(Note::new(level, text));
            return;
        };
        client.said = Some(text.clone());
        let key = client.key();
        self.notify_keyed(key, level, text);
    }

    /// `narrate <text>` / `narrate off` from `origin` (MAX-298): what the client says it is
    /// doing, in a banner over the view, until it narrates again, ends it, is no longer
    /// busy, disconnects (a caller's call ending doesn't, MAX-324) or goes `[api] client_idle`
    /// without a call. Only a client narrates
    pub fn set_narration(&mut self, origin: &Origin, text: Option<String>) -> Note {
        let Origin::Client { conn, .. } = origin else {
            return Note::warn("narrate is for API clients: it shows what one is doing");
        };
        let step = self.animation_step();
        let Some(client) = self.clients.get_mut(conn) else {
            return Note::warn("No such API client");
        };
        if text != client.narration {
            client.narrated_at = step;
        }
        let note = match (&text, &client.narration) {
            (Some(_), _) => "Narration shown",
            (None, Some(_)) => "Narration ended",
            (None, None) => "Not narrating",
        };
        client.narration = text;
        Note::info(note)
    }

    /// What the clients narrate (MAX-298), by connection: each one's label, text and the
    /// animation step it came at
    pub fn narrations(&self) -> Vec<(String, &str, u64)> {
        let mut narrations: Vec<_> = (self.clients.iter())
            .filter_map(|(&conn, client)| {
                let text = client.narration.as_deref()?;
                let label = match (&client.name, &client.caller) {
                    (Some(name), Some(caller)) => format!("{name} ({caller})"),
                    (Some(name), None) => name.clone(),
                    (None, _) => format!("client {conn}"),
                };
                Some((conn, label, text, client.narrated_at))
            })
            .collect();
        narrations.sort_by_key(|(conn, ..)| *conn);
        (narrations.into_iter())
            .map(|(_, label, text, at)| (label, text, at))
            .collect()
    }

    /// The busy clients and narrations left `[api] client_idle` without a call ended at `now` (MAX-298),
    /// each said in its client's box; a caller between two calls goes with them (MAX-324). True
    /// when one was
    pub fn end_idle_clients(&mut self, now: Instant) -> bool {
        let idle = self.settings.api.client_idle;
        let mut released = Vec::new();
        for client in self.clients.values_mut() {
            let quiet = client
                .last_call()
                .is_some_and(|at| now.duration_since(at) >= idle);
            if (client.busy_since.is_some() || client.narration.is_some()) && quiet {
                client.busy_since = None;
                client.narration = None;
                released.push((client.key(), client.label()));
            }
        }
        self.clients.retain(|_, client| {
            !client.away || client.busy_since.is_some() || client.narration.is_some()
        });
        let any = !released.is_empty();
        let idle = duration::format(idle);
        for (key, label) in released {
            let text = format!("{label} made no call for {idle}: no longer busy");
            self.notify_keyed(key, ToastLevel::Warn, text);
        }
        any
    }

    /// Whether the clients' count or `client_active` changed since the last call, for a frame
    /// then: the bar shows a client gone or no longer busy without a key or a byte coming in
    pub fn client_signals_turned(&mut self) -> bool {
        let signals = (self.clients.len(), self.client_active());
        let turned = signals != self.client_signals;
        self.client_signals = signals;
        turned
    }

    /// The user dropped every client: their ends aren't said one by one, the drop's own note
    /// counts them. Returns how many were callers between two calls, with no connection to
    /// close (MAX-324)
    pub fn clients_dropped(&mut self) -> usize {
        let before = self.clients.len();
        self.clients.retain(|_, client| !client.away);
        for client in self.clients.values_mut() {
            client.announced = false;
            client.busy_since = None;
            client.narration = None;
        }
        self.callers.clear();
        before - self.clients.len()
    }

    /// The clients as the clients popup and its value list them (MAX-286), by connection:
    /// each one's jobs running and what they wait for, its last command, its "Always" answers
    pub fn client_rows(&self) -> Vec<ClientRow> {
        let (now, at_now) = (Instant::now(), Timestamp::now());
        let then = |at: Instant| {
            let ago = jiff::SignedDuration::try_from(now.duration_since(at)).unwrap_or_default();
            at_now.checked_sub(ago).unwrap_or(at_now)
        };
        (self.clients.iter())
            .map(|(&conn, client)| ClientRow {
                conn,
                name: client.name.clone(),
                caller: client.caller.clone(),
                since: client.since,
                jobs: (self.jobs.running())
                    .filter(|job| matches!(job.origin(), Origin::Client { conn: of, .. } if *of == conn))
                    .map(|job| (job.id(), wait_word(job.wait())))
                    .collect(),
                last: (client.last_command.as_ref()).map(|(line, at)| (line.clone(), then(*at))),
                always: (self.allowed_always.iter())
                    .filter(|(of, _)| *of == conn)
                    .map(|&(_, access)| access)
                    .collect(),
                busy: client.busy_since.is_some(),
                narration: client.narration.clone(),
            })
            .collect()
    }

    /// The user dropped the client of `conn` from the clients popup (MAX-286): its jobs
    /// cancelled at once, gone from the list without its "disconnected" box, the note saying
    /// it instead; the loop closes its connection. None when it was gone already
    pub fn disconnect_client(&mut self, conn: u64) -> Option<Note> {
        self.join_caller(conn);
        let client = self.clients.get_mut(&conn)?;
        client.announced = false;
        client.busy_since = None;
        client.narration = None;
        let label = match (&client.name, &client.caller) {
            (Some(name), Some(caller)) => format!("'{name}' ({caller})"),
            (Some(name), None) => format!("'{name}'"),
            (None, _) => format!("client {conn}"),
        };
        let key = client.key();
        self.client_gone(conn);
        self.callers.remove(&key);
        Some(Note::info(format!("Disconnected API client {label}")).in_slot(API_SLOT))
    }

    /// A client's connection closed (MAX-284): its jobs cancelled, the mash one of them waited
    /// for stopped, its asks gone with them, and what the user let it do always forgotten.
    /// Its end is said in its box, unless the box still says it connected: a script's calls
    /// in a row make one "connected ×N" box, not one per call and end (MAX-286). A caller's
    /// isn't said: its next call is another connection (MAX-323), and it stays a client while
    /// it narrates or is busy (MAX-324)
    pub fn client_gone(&mut self, conn: u64) {
        let _ = self.cancel(&Origin::Client { conn, name: None });
        self.allowed_always.retain(|(of, _)| *of != conn);
        self.sync_asks(Instant::now());
        if let Some(mut client) = self.clients.remove(&conn) {
            let (key, label) = (client.key(), client.label());
            let announced = std::mem::take(&mut client.announced);
            if client.caller.is_some() {
                if announced {
                    self.callers.insert(key, Instant::now());
                }
                if client.busy_since.is_some() || client.narration.is_some() {
                    client.away = true;
                    self.clients.insert(conn, client);
                }
                return;
            }
            if !announced {
                return;
            }
            // its box still showing its coming or what it last said there (MAX-298)
            let shows = |text: &str| self.notifications.shows(&key, text);
            let showing =
                shows(&format!("{label} connected")) || client.said.as_deref().is_some_and(shows);
            if !showing {
                self.notify_keyed(key, ToastLevel::Info, format!("{label} disconnected"));
            }
        }
    }

    /// The client stopped reading and was cut (MAX-317): said in its box, which its going
    /// then leaves as it is
    pub fn client_too_slow(&mut self, conn: u64) {
        let Some(client) = self.clients.get_mut(&conn) else {
            return;
        };
        let (key, label) = (client.key(), client.label());
        let text = format!("{label} stopped reading: disconnected");
        client.said = Some(text.clone());
        client.announced = true;
        self.notify_keyed(key, ToastLevel::Warn, text);
    }

    /// The client's coming said in its box, once: `×N` counts the same name coming again
    /// while the box shows. A caller is said once for all its calls, until it goes `[api]
    /// client_idle` without one (MAX-323)
    fn announce_client(&mut self, conn: u64) {
        let Some(client) = self.clients.get_mut(&conn) else {
            return;
        };
        if client.announced {
            return;
        }
        client.announced = true;
        let (key, label) = (client.key(), client.label());
        if client.caller.is_some() {
            let now = Instant::now();
            let idle = self.settings.api.client_idle;
            (self.callers).retain(|_, last| now.duration_since(*last) < idle);
            // another call of its may still run, longer than that
            let calling = (self.clients.iter())
                .any(|(&of, other)| of != conn && other.announced && other.key() == key);
            if self.callers.insert(key.clone(), now).is_some() || calling {
                return;
            }
        }
        self.notify_keyed(key, ToastLevel::Info, format!("{label} connected"));
    }
}

#[cfg(test)]
#[path = "../tests/app/clients.rs"]
mod tests;
