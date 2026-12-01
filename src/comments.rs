//! Comments (MAX-297): text that isn't the device's, put between the received lines by the
//! user, a trigger, a profile hook or an API client (an agent saying which line shows the
//! bug), later a decoder (MAX-245).
//!
//! A comment is anchored on a received byte, by its offset in the RX stream (`RxStream`): it
//! goes under what holds that byte, the line in line mode, whatever the width, the wrap or a
//! rebuild. It isn't a line: line numbers, marks, search, the getters, triggers and plots
//! never see it. Comments go with the bytes received: dropped with the bytes they are on,
//! cleared with the screen

use std::collections::VecDeque;

use jiff::Timestamp;

use crate::commands::Origin;

/// The most comments kept: past it the oldest one goes
pub const MAX_COMMENTS: usize = 1000;

/// The most bytes in a comment's text, once cleaned
pub const MAX_TEXT: usize = 4096;

/// Columns between tab stops, for the tabs of a comment's text
const TAB_STOP: usize = 8;

/// The most changes kept for the line mode to recount: past it, every line is recounted
const MAX_CHANGES: usize = 64;

/// Who put a comment there, from the command's `Origin`: its bar's color, its `[name]`
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommentSource {
    /// By input, the command line or a key: no name shown, the bar's color says it's theirs
    User,
    Trigger(String),
    Profile(&'static str),
    /// An API client, with the name its `hello` gave
    Client(Option<String>),
}

impl CommentSource {
    pub fn of(origin: &Origin) -> Self {
        match origin {
            Origin::Input | Origin::CommandLine | Origin::KeyBinding => Self::User,
            Origin::Trigger(name) => Self::Trigger(name.clone()),
            Origin::Profile(hook) => Self::Profile(hook),
            Origin::Client { name, .. } => Self::Client(name.clone()),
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

/// The comments, in the order of their bytes, the ones on the same byte in the order they came
#[derive(Debug, Default)]
pub struct Comments {
    list: VecDeque<Comment>,
    /// The id the next comment added gets
    next_id: u64,
    /// The bytes whose comments changed since the line mode last took them: their lines'
    /// heights are to count again
    changes: Changes,
    /// Bumped by every change: terminal mode compares it, `changes` is the line mode's to take
    version: u64,
}

/// What changed for the line mode's heights: the bytes whose comments changed, or too many to
/// say (every line to count again)
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum Changes {
    #[default]
    None,
    Bytes(Vec<u64>),
    All,
}

impl Changes {
    fn push(&mut self, anchor: u64) {
        match self {
            Self::None => *self = Self::Bytes(vec![anchor]),
            Self::Bytes(anchors) if anchors.len() < MAX_CHANGES => anchors.push(anchor),
            Self::Bytes(_) => *self = Self::All,
            Self::All => {}
        }
    }
}

impl Comments {
    /// Adds `comment` after the ones on its byte or before it; past `MAX_COMMENTS`, the
    /// oldest byte's goes
    pub fn add(&mut self, mut comment: Comment) {
        comment.id = self.next_id;
        self.next_id += 1;
        let at = (self.list).partition_point(|old| old.anchor <= comment.anchor);
        self.changes.push(comment.anchor);
        self.version += 1;
        self.list.insert(at, comment);
        if self.list.len() > MAX_COMMENTS
            && let Some(dropped) = self.list.pop_front()
        {
            self.changes.push(dropped.anchor);
        }
    }

    /// Drops the comments on bytes before RX offset `start`: the stream dropped them
    pub fn drop_before(&mut self, start: u64) {
        while let Some(dropped) = (self.list.front()).filter(|comment| comment.anchor < start) {
            self.changes.push(dropped.anchor);
            self.version += 1;
            self.list.pop_front();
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
        let mut count = 0;
        for comment in self.list.iter_mut().filter(|comment| picked(comment)) {
            count += 1;
            if comment.collapsed != collapse {
                comment.collapsed = collapse;
                self.changes.push(comment.anchor);
                self.version += 1;
            }
        }
        count
    }

    /// Drops them all; returns how many there were
    pub fn clear(&mut self) -> usize {
        let count = self.list.len();
        if count > 0 {
            self.list.clear();
            self.changes = Changes::All;
            self.version += 1;
        }
        count
    }

    /// The changes since the last call: the lines whose heights are to count again
    pub fn take_changes(&mut self) -> Changes {
        std::mem::take(&mut self.changes)
    }

    /// Changes with every comment added, dropped, folded or cleared (MAX-297): terminal mode
    /// compares it, as it can't take `take_changes`
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Comment> {
        self.list.iter()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.list.len()
    }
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
