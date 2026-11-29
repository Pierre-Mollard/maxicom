//! The API's clients as the app knows them (MAX-286): who is connected, under which name,
//! what each ran and when it last read, told by the API server as its connections come and
//! go. The user sees them come and go as notices, one box per client name
use std::time::{Duration, Instant};

use jiff::Timestamp;

use super::App;
use crate::{
    commands::{Origin, jobs::Wait, query::wait_word, report::Note},
    notification::{API_SLOT, ToastLevel},
    overlays::ClientRow,
};

/// How long a client's command or read shows after it, so the quickest one is seen
const SHOWN_FOR: Duration = Duration::from_secs(1);

/// A connection of the API server, from its opening to its end: the name its `hello` gave,
/// when it opened, its last command and when, its last read; whether its coming was said
#[derive(Debug, Clone)]
pub struct Client {
    pub name: Option<String>,
    pub since: Timestamp,
    pub last_command: Option<(String, Instant)>,
    pub last_read: Option<Instant>,
    announced: bool,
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
            announced: false,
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

    /// A client acts (MAX-286): a job of one runs, but for a `wait-for` (that's reading), or
    /// one ran a command within `SHOWN_FOR`
    pub fn client_busy(&self) -> bool {
        let now = Instant::now();
        (self.jobs.running()).any(|job| {
            matches!(job.origin(), Origin::Client { .. })
                && !matches!(job.wait(), Some(Wait::Text { .. }))
        }) || (self.clients.values())
            .filter_map(|client| client.last_command.as_ref())
            .any(|(_, at)| now.duration_since(*at) < SHOWN_FOR)
    }

    /// A client reads (MAX-286): one read within `SHOWN_FOR`, or a `wait-for` of one runs
    pub fn client_reading(&self) -> bool {
        let now = Instant::now();
        (self.jobs.running()).any(|job| {
            matches!(job.origin(), Origin::Client { .. })
                && matches!(job.wait(), Some(Wait::Text { .. }))
        }) || (self.clients.values())
            .filter_map(|client| client.last_read)
            .any(|at| now.duration_since(at) < SHOWN_FOR)
    }

    /// Whether the clients' count, `client_busy` or `client_reading` changed since the last
    /// call, for a frame then: the bar shows a client gone or a signal ending without a key
    /// or a byte coming in
    pub fn client_signals_turned(&mut self) -> bool {
        let signals = (
            self.clients.len(),
            self.client_busy(),
            self.client_reading(),
        );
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
            if !self
                .notifications
                .shows(&key, &format!("{label} connected"))
            {
                self.notify_keyed(key, ToastLevel::Info, format!("{label} disconnected"));
            }
        }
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
