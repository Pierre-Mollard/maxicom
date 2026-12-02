//! Comments (MAX-297): text that isn't the device's, put between the received lines by the
//! user, a trigger, a profile hook or an API client (an agent saying which line shows the
//! bug), later a decoder (MAX-245).
//!
//! A comment is anchored on a received byte, by its offset in the RX stream (`RxStream`): it
//! goes under what holds that byte, the line in line mode, whatever the width, the wrap or a
//! rebuild. It isn't a line: line numbers, marks, search, the getters, triggers and plots
//! never see it. Comments go with the bytes received: dropped with the bytes they are on,
//! cleared with the screen

use std::{collections::VecDeque, fs, path::Path};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::commands::Origin;

/// The most comments kept: past it the oldest one goes
pub const MAX_COMMENTS: usize = 1000;

/// The most bytes in a comment's text, once cleaned
pub const MAX_TEXT: usize = 4096;

/// Columns between tab stops, for the tabs of a comment's text
const TAB_STOP: usize = 8;

/// The most changes the log keeps (MAX-303): a reader further behind is told everything
/// changed (`Changes::All`), and line mode then recounts every line's height
const MAX_CHANGES: usize = 64;

/// Who put a comment there, from the command's `Origin`: its bar's color, its `[name]`
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommentSource {
    /// By input, the command line or a key: no name shown, the bar's color says it's theirs
    User,
    Trigger(String),
    /// A profile hook (`on_open`, `on_load`), by its name: a name read back from a session's
    /// file (MAX-304) is shown as it is, a hook gone since included
    Profile(String),
    /// An API client, with the name its `hello` gave
    Client(Option<String>),
}

impl CommentSource {
    pub fn of(origin: &Origin) -> Self {
        match origin {
            Origin::Input | Origin::CommandLine | Origin::KeyBinding => Self::User,
            Origin::Trigger(name) => Self::Trigger(name.clone()),
            Origin::Profile(hook) => Self::Profile(hook.to_string()),
            Origin::Client { name, .. } => Self::Client(name.clone()),
        }
    }

    /// Its kind (`user`, `trigger`, `profile`, `client`) and its name, as a session's file
    /// keeps them (MAX-304)
    fn parts(&self) -> (&'static str, Option<&str>) {
        match self {
            Self::User => ("user", None),
            Self::Trigger(name) => ("trigger", Some(name)),
            Self::Profile(hook) => ("profile", Some(hook)),
            Self::Client(name) => ("client", name.as_deref()),
        }
    }

    /// Back from `parts`; none for a kind it doesn't know, or a trigger or a profile without
    /// its name
    fn from_parts(from: &str, name: Option<String>) -> Option<Self> {
        match from {
            "user" => Some(Self::User),
            "trigger" => name.map(Self::Trigger),
            "profile" => name.map(Self::Profile),
            "client" => Some(Self::Client(name)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    /// Its number, given by `Comments::add`: what a click on it names
    pub id: u64,
    /// The RX offset of the byte it is on
    pub anchor: u64,
    pub source: CommentSource,
    /// Cleaned (`clean`): its lines split by `\n`, no other control char
    pub text: String,
    pub time: Timestamp,
    /// Drawn on one row, its first words and how many rows are hidden
    pub collapsed: bool,
}

impl Comment {
    /// A new comment, expanded; its id is given when it is added
    pub fn new(anchor: u64, source: CommentSource, text: String, time: Timestamp) -> Self {
        Self {
            id: 0,
            anchor,
            source,
            text,
            time,
            collapsed: false,
        }
    }
}

/// What `Comments::fold` does to the comments it picks
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fold {
    Collapse,
    Expand,
    /// Collapses them all when one of them is expanded, else expands them all
    Toggle,
}

/// The comments a fold acts on
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoldTarget {
    All,
    /// The ones on the copy cursor's line
    CursorLine,
    /// The one clicked
    One(u64),
}

/// The comments, in the order of their bytes, the ones on the same byte in the order they came.
///
/// Changes are numbered and logged, never consumed (MAX-303): every change (a comment added,
/// dropped, folded, or all cleared) bumps `version` and logs the byte it was on, numbered with
/// the version it made. A reader keeps the version it last saw as a bookmark and asks
/// `changes_since(bookmark)`: the bytes logged after it, so each reader catches up on its own
/// schedule. Line mode recounts the heights of those bytes' lines; terminal mode rebuilds its
/// comment rows when anything changed. The log keeps the last `MAX_CHANGES`: a reader whose
/// bookmark is older than that is told everything changed
#[derive(Debug, Default)]
pub struct Comments {
    list: VecDeque<Comment>,
    /// The id the next comment added gets
    next_id: u64,
    /// The number of the last change, 0 before any
    version: u64,
    /// The last changes, oldest first: the version each one made and the byte it was on
    log: VecDeque<(u64, u64)>,
    /// The oldest version the log can still answer from: a bookmark before it missed changes
    /// the log no longer has (dropped past `MAX_CHANGES`, or all of them on a clear)
    log_from: u64,
    /// Comments on bytes not received yet, in the order of their bytes: a replay's, loaded at
    /// its start (MAX-304). Neither mode sees them until `arrive` adds them
    waiting: VecDeque<Comment>,
}

/// What changed since a reader's bookmark (`Comments::changes_since`): nothing, the bytes whose
/// comments changed (their lines to count again), or too much to say (every line)
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum Changes {
    /// The reader is up to date
    #[default]
    None,
    /// The bytes of the changed comments, in the order they changed, a byte as often as it did
    Bytes(Vec<u64>),
    /// Everything may have changed: a clear, or more changes than the log keeps
    All,
}

impl Comments {
    /// Adds `comment` after the ones on its byte or before it; past `MAX_COMMENTS`, the
    /// oldest byte's goes
    pub fn add(&mut self, mut comment: Comment) {
        comment.id = self.next_id;
        self.next_id += 1;
        let at = (self.list).partition_point(|old| old.anchor <= comment.anchor);
        self.record(comment.anchor);
        self.list.insert(at, comment);
        if self.list.len() > MAX_COMMENTS
            && let Some(dropped) = self.list.pop_front()
        {
            self.record(dropped.anchor);
        }
    }

    /// Keeps `comment` until its byte is received (`arrive`): a comment loaded before its
    /// byte, as a replay's are, isn't shown on the last byte received meanwhile (MAX-304)
    pub fn wait(&mut self, comment: Comment) {
        let at = (self.waiting).partition_point(|old| old.anchor <= comment.anchor);
        self.waiting.insert(at, comment);
    }

    /// Adds the comments waiting on bytes before RX offset `end`: their bytes came
    pub fn arrive(&mut self, end: u64) {
        while self
            .waiting
            .front()
            .is_some_and(|comment| comment.anchor < end)
        {
            if let Some(comment) = self.waiting.pop_front() {
                self.add(comment);
            }
        }
    }

    /// Drops the comments on bytes before RX offset `start`: the stream dropped them
    pub fn drop_before(&mut self, start: u64) {
        while self
            .list
            .front()
            .is_some_and(|comment| comment.anchor < start)
        {
            if let Some(dropped) = self.list.pop_front() {
                self.record(dropped.anchor);
            }
        }
    }

    /// Collapses or expands the comments `picked` says, as `fold` says; returns how many it
    /// picked
    pub fn fold(&mut self, picked: impl Fn(&Comment) -> bool, fold: Fold) -> usize {
        let collapse = match fold {
            Fold::Collapse => true,
            Fold::Expand => false,
            Fold::Toggle => (self.list.iter()).any(|comment| picked(comment) && !comment.collapsed),
        };
        // the bytes logged after the loop: `record` needs `self` while `list` is borrowed
        let mut changed = Vec::new();
        let mut count = 0;
        for comment in self.list.iter_mut().filter(|comment| picked(comment)) {
            count += 1;
            if comment.collapsed != collapse {
                comment.collapsed = collapse;
                changed.push(comment.anchor);
            }
        }
        changed.into_iter().for_each(|anchor| self.record(anchor));
        count
    }

    /// Drops them all, the waiting ones too; returns how many there were
    pub fn clear(&mut self) -> usize {
        let count = self.list.len() + self.waiting.len();
        self.waiting.clear();
        if count > 0 {
            self.list.clear();
            // one change for them all: the log can't name every byte, so it starts over and
            // every bookmark before this version gets `All`
            self.version += 1;
            self.log.clear();
            self.log_from = self.version;
        }
        count
    }

    /// Logs a change on byte `anchor` under a new version. Past `MAX_CHANGES`, the oldest
    /// entry goes and the log answers from the version after it only
    fn record(&mut self, anchor: u64) {
        self.version += 1;
        self.log.push_back((self.version, anchor));
        if self.log.len() > MAX_CHANGES
            && let Some((dropped, _)) = self.log.pop_front()
        {
            self.log_from = dropped;
        }
    }

    /// The version of the last change: a reader keeps it as its bookmark, to pass to
    /// `changes_since` next time (terminal mode keeps it in its comment rows' key)
    pub fn version(&self) -> u64 {
        self.version
    }

    /// What changed after the reader's bookmark `seen` (a `version` it kept): nothing when it
    /// is the current one; the bytes the log holds after it; everything when the log no
    /// longer reaches back to it, or when `seen` isn't one of this list's versions (newer than
    /// the last: a bookmark kept from other comments, which a replay or a switch can swap in)
    pub fn changes_since(&self, seen: u64) -> Changes {
        if seen == self.version {
            return Changes::None;
        }
        if seen < self.log_from || seen > self.version {
            return Changes::All;
        }
        // the log is in version order: the entries after the bookmark are its tail
        let from = self.log.partition_point(|&(version, _)| version <= seen);
        Changes::Bytes(self.log.range(from..).map(|&(_, anchor)| anchor).collect())
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Comment> {
        self.list.iter()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.list.len()
    }
}

/// A comment as its session's `.comments` file keeps it (MAX-304), a JSON line each: its byte
/// by its offset in the session's `.raw` (not the run's RX stream, which counts from another
/// start each run), who put it there, when, its text and whether it was collapsed
#[derive(Debug, Serialize, Deserialize)]
struct Saved {
    anchor: u64,
    from: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    /// RFC 3339, as people read it
    time: String,
    text: String,
    #[serde(default)]
    collapsed: bool,
}

/// `comment`'s line in its session's file, on `.raw` offset `anchor`, without its line end
pub fn saved_line(comment: &Comment, anchor: u64) -> String {
    let (from, name) = comment.source.parts();
    let saved = Saved {
        anchor,
        from: from.to_string(),
        name: name.map(str::to_string),
        time: comment.time.to_string(),
        text: comment.text.clone(),
        collapsed: comment.collapsed,
    };
    serde_json::to_string(&saved).unwrap_or_default()
}

/// The comments of a session's `.comments` file, in its order, each on the `.raw` offset it was
/// saved with (MAX-304). A line that isn't one is passed; a file that can't be read gives none
pub fn read_file(path: &Path) -> Vec<Comment> {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines().filter_map(read_saved).collect()
}

/// A comment read back from a line of its session's file, on the `.raw` offset it was saved
/// with, for the caller to map to the stream. Its text is cleaned again, as a command's (the
/// file can be edited by hand); none for a line that isn't one, or a text a command refuses
pub fn read_saved(line: &str) -> Option<Comment> {
    let saved: Saved = serde_json::from_str(line).ok()?;
    let source = CommentSource::from_parts(&saved.from, saved.name)?;
    let time = saved.time.parse().ok()?;
    let text = clean(&saved.text);
    if text.trim().is_empty() || text.len() > MAX_TEXT {
        return None;
    }
    let mut comment = Comment::new(saved.anchor, source, text, time);
    comment.collapsed = saved.collapsed;
    Some(comment)
}

/// A comment's text as it is kept and drawn: `\r\n` and lone `\r` as line breaks, tabs as
/// spaces to the next stop, other control chars shown (`^[`, U+FFFD for C1) instead of sent to
/// the user's terminal, no empty line at the end
pub fn clean(text: &str) -> String {
    let mut cleaned = String::with_capacity(text.len());
    let mut col = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() != Some(&'\n') {
                    cleaned.push('\n');
                    col = 0;
                }
            }
            '\n' => {
                cleaned.push('\n');
                col = 0;
            }
            '\t' => {
                let spaces = TAB_STOP - col % TAB_STOP;
                cleaned.extend(std::iter::repeat_n(' ', spaces));
                col += spaces;
            }
            c if c.is_ascii_control() => {
                cleaned.push('^');
                cleaned.push(char::from((c as u8) ^ 0x40));
                col += 2;
            }
            c if c.is_control() => {
                cleaned.push('\u{FFFD}');
                col += 1;
            }
            c => {
                cleaned.push(c);
                col += 1;
            }
        }
    }
    cleaned.truncate(cleaned.trim_end_matches('\n').len());
    cleaned
}

#[cfg(test)]
#[path = "tests/comments.rs"]
mod tests;
