//! The API's clients as the app knows them (MAX-286): who is connected, under which name,
//! what each ran and when it last read, told by the API server as its connections come and
//! go. The user sees them come and go as notices, one box per client name
use std::time::{Duration, Instant};

use jiff::Timestamp;

use super::App;
use crate::{
    commands::{Origin, query::wait_word, report::Note},
    configs::duration,
    notification::{API_SLOT, ToastLevel},
    overlays::ClientRow,
};

/// How long a client's command or read shows after it, so the quickest one is seen
const SHOWN_FOR: Duration = Duration::from_secs(1);

/// A connection of the API server, from its opening to its end: the name its `hello` gave,
/// when it opened, its last command and when, its last read, since when it is at work and what
/// it narrates (MAX-298); whether its coming was said, what it last said in its box
#[derive(Debug, Clone)]
pub struct Client {
    pub name: Option<String>,
    pub since: Timestamp,
    pub last_command: Option<(String, Instant)>,
    pub last_read: Option<Instant>,
    pub work: Option<Instant>,
    pub narration: Option<String>,
    /// The animation step its narration came at: a long one slides from its start
    narrated_at: u64,
    announced: bool,
    said: Option<String>,
}

impl Client {
    /// The box of its notices: one per name, the API's own for all the unnamed
    fn key(&self) -> String {
        match &self.name {
            Some(name) => format!("api:{name}"),
            None => API_SLOT.to_string(),
        }
    }

    /// What its notices call it
    fn label(&self) -> String {
        match &self.name {
            Some(name) => format!("API client '{name}'"),
            None => "An API client".to_string(),
        }
    }

    /// When it last called: its last command or read, else when it started its work
    fn last_call(&self) -> Option<Instant> {
        let command = self.last_command.as_ref().map(|(_, at)| *at);
        [command, self.last_read, self.work]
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
            since: Timestamp::now(),
            last_command: None,
            last_read: None,
            work: None,
            narration: None,
            narrated_at: 0,
            announced: false,
            said: None,
        };
        self.clients.insert(conn, client);
    }

    /// Its `hello` gave its name
    pub fn client_named(&mut self, conn: u64, name: &str) {
        if let Some(client) = self.clients.get_mut(&conn) {
            client.name = Some(name.to_string());
        }
        self.announce_client(conn);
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

    /// A client is at work (MAX-298): one of its jobs runs (a `wait-for` too), it ran a
    /// command or read within `SHOWN_FOR`, or it started its work. Acting and reading show the
    /// same, every animation together
    pub fn client_active(&self) -> bool {
        let now = Instant::now();
        let recent = |at: Instant| now.duration_since(at) < SHOWN_FOR;
        (self.jobs.running()).any(|job| matches!(job.origin(), Origin::Client { .. }))
            || (self.clients.values()).any(|client| {
                client.work.is_some()
                    || (client.last_command.as_ref()).is_some_and(|(_, at)| recent(*at))
                    || client.last_read.is_some_and(recent)
            })
    }

    /// `work start` / `work done [outcome]` from `origin` (MAX-298): the client shown at work
    /// until it says it's done, disconnects or goes `[api] work_idle` without a call. The
    /// outcome given when done stays in its box, how its work ended. Only a client works: the
    /// user and maxicom's own chains are told so
    pub fn set_work(
        &mut self,
        origin: &Origin,
        start: bool,
        outcome: Option<(ToastLevel, String)>,
    ) -> Note {
        let Origin::Client { conn, .. } = origin else {
            return Note::warn("work is for API clients: it shows one at work between its calls");
        };
        let Some(client) = self.clients.get_mut(conn) else {
            return Note::warn("No such API client");
        };
        let note = match (start, client.work) {
            (true, Some(_)) => Note::info("Already at work"),
            (true, None) => {
                client.work = Some(Instant::now());
                Note::info("At work: shown until `work done`")
            }
            // its narration goes with it
            (false, Some(_)) => {
                client.work = None;
                client.narration = None;
                Note::info("Work done")
            }
            (false, None) => {
                client.narration = None;
                Note::info("Not at work")
            }
        };
        if let Some((level, text)) = outcome {
            self.client_says(*conn, level, text);
        }
        note
    }

    /// Whether the client `origin` is at work (MAX-288); none when it isn't a client
    pub fn client_work(&self, origin: &Origin) -> Option<bool> {
        let Origin::Client { conn, .. } = origin else {
            return None;
        };
        Some(self.clients.get(conn)?.work.is_some())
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
    /// doing, in a banner over the view, until it narrates again, ends it, says its work is
    /// done, disconnects or goes `[api] work_idle` without a call. Only a client narrates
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
                let label = client
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("client {conn}"));
                Some((conn, label, text, client.narrated_at))
            })
            .collect();
        narrations.sort_by_key(|(conn, ..)| *conn);
        (narrations.into_iter())
            .map(|(_, label, text, at)| (label, text, at))
            .collect()
    }

    /// The work and narrations left `[api] work_idle` without a call ended at `now` (MAX-298),
    /// each said in its client's box. True when one was
    pub fn end_idle_work(&mut self, now: Instant) -> bool {
        let idle = self.settings.api.work_idle;
        let mut released = Vec::new();
        for client in self.clients.values_mut() {
            let quiet = client
                .last_call()
                .is_some_and(|at| now.duration_since(at) >= idle);
            if (client.work.is_some() || client.narration.is_some()) && quiet {
                client.work = None;
                client.narration = None;
                released.push((client.key(), client.label()));
            }
        }
        let any = !released.is_empty();
        let idle = duration::format(idle);
        for (key, label) in released {
            let text = format!("{label} made no call for {idle}: its work ended");
            self.notify_keyed(key, ToastLevel::Warn, text);
        }
        any
    }

    /// Whether the clients' count or `client_active` changed since the last call, for a frame
    /// then: the bar shows a client gone or its work ending without a key or a byte coming in
    pub fn client_signals_turned(&mut self) -> bool {
        let signals = (self.clients.len(), self.client_active());
        let turned = signals != self.client_signals;
        self.client_signals = signals;
        turned
    }

    /// The user dropped every client: their ends aren't said one by one, the drop's own note
    /// counts them
    pub fn clients_dropped(&mut self) {
        for client in self.clients.values_mut() {
            client.announced = false;
        }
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
                working: client.work.is_some(),
                narration: client.narration.clone(),
            })
            .collect()
    }

    /// The user dropped the client of `conn` from the clients popup (MAX-286): its jobs
    /// cancelled at once, gone from the list without its "disconnected" box, the note saying
    /// it instead; the loop closes its connection. None when it was gone already
    pub fn disconnect_client(&mut self, conn: u64) -> Option<Note> {
        let client = self.clients.get_mut(&conn)?;
        client.announced = false;
        let label = match &client.name {
            Some(name) => format!("'{name}'"),
            None => format!("client {conn}"),
        };
        self.client_gone(conn);
        Some(Note::info(format!("Disconnected API client {label}")).in_slot(API_SLOT))
    }

    /// A client's connection closed (MAX-284): its jobs cancelled, the mash one of them waited
    /// for stopped, its asks gone with them, and what the user let it do always forgotten.
    /// Its end is said in its box, unless the box still says it connected: a script's calls
    /// in a row make one "connected ×N" box, not one per call and end (MAX-286)
    pub fn client_gone(&mut self, conn: u64) {
        let _ = self.cancel(&Origin::Client { conn, name: None });
        self.allowed_always.retain(|(of, _)| *of != conn);
        self.sync_asks(Instant::now());
        if let Some(client) = self.clients.remove(&conn)
            && client.announced
        {
            let (key, label) = (client.key(), client.label());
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
    /// while the box shows
    fn announce_client(&mut self, conn: u64) {
        let Some(client) = self.clients.get_mut(&conn) else {
            return;
        };
        if client.announced {
            return;
        }
        client.announced = true;
        let (key, label) = (client.key(), client.label());
        self.notify_keyed(key, ToastLevel::Info, format!("{label} connected"));
    }
}

#[cfg(test)]
#[path = "../tests/app/clients.rs"]
mod tests;
