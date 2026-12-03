//! Searching the session archive (MAX-221): the lines of the sessions' `.raw` holding a text,
//! read from the files, never loaded into the histories. A line is what a terminal draws:
//! cut at `\n`, and again at a lone `\r`, which starts it over (each state drawn is searched),
//! decoded with the session's encoding, its escape sequences taken out, then matched as the
//! live search does (case-insensitive)

use super::restore::read_times;
use super::session::Session;
use crate::app::search::{find_ascii_case_insensitive_iter, find_case_insensitive_iter};
use crate::clock;
use crate::configs::TextEncoding;
use crate::mcp::output::strip;
use jiff::civil::{Date, ISOWeekDate, Weekday};
use jiff::{Timestamp, ToSpan};
use std::borrow::Cow;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};

/// How many chars of a hit's line it keeps, around its first match
pub const HIT_TEXT: usize = 500;
/// A line longer than this is cut there, so a file without `\n` (binary data) isn't held
/// whole: a match across the cut is lost
const MAX_LINE: usize = 64 * 1024;
const READ_CHUNK: usize = 1 << 20;

/// Which way a search walks the archive
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// the oldest session first, each from its start
    Forward,
    /// the newest session first, each from its end
    Backward,
}

/// A line of a session holding the text searched: where it is in the session's `.raw`, its
/// first byte's chunk time when the `.times` says it, its text (its first `HIT_TEXT` chars
/// around the first match)
#[derive(Debug, Clone, PartialEq)]
pub struct SessionHit {
    pub stem: String,
    pub name: Option<String>,
    pub port: String,
    pub offset: u64,
    pub end: u64,
    pub time: Option<Timestamp>,
    pub text: String,
}

/// What a search found: the hits of `window` in the search's order, how many there are in
/// all, how many sessions were read
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchReport {
    pub hits: Vec<SessionHit>,
    pub total: usize,
    pub sessions: usize,
}

/// Which sessions a search reads (MAX-221): those of one device, by its port tag as the hits
/// name it (`ttyUSB0`, case ignored), started from `since` to `until`, both days included, in
/// local time as the browser groups them. None set reads them all
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionFilter {
    pub device: Option<String>,
    pub since: Option<Date>,
    pub until: Option<Date>,
}

/// The words a filter takes before a search's text, `device:ttyUSB0`
const FILTER_KEYS: [&str; 4] = ["device", "since", "until", "in"];

impl SessionFilter {
    /// The filter the first of `words` give, `key:value` each, and how many they are: the
    /// text starts after them. `since:` and `until:` take a period (its first and last day),
    /// `in:` both ends at once. Refused: a key given twice, an empty value, a period that
    /// isn't one, an end before the start
    pub fn from_words(words: &[&str]) -> Result<(Self, usize), String> {
        let mut filter = Self::default();
        let mut taken = 0;
        for word in words {
            let Some((key, value)) = word.split_once(':') else {
                break;
            };
            if !FILTER_KEYS.contains(&key) {
                break;
            }
            if value.is_empty() {
                return Err(format!("{key}: nothing after the ':'"));
            }
            let twice = || format!("{key}: given twice");
            match key {
                "device" => {
                    if filter.device.replace(value.to_string()).is_some() {
                        return Err(twice());
                    }
                }
                _ => {
                    let (first, last) = period(value).ok_or_else(|| {
                        format!(
                            "{key}: '{value}' isn't a day (2026-11-19), a week (2026-W47) or \
                             a month (2026-11)"
                        )
                    })?;
                    let since = matches!(key, "since" | "in").then_some(first);
                    let until = matches!(key, "until" | "in").then_some(last);
                    if (since.is_some() && filter.since.is_some())
                        || (until.is_some() && filter.until.is_some())
                    {
                        return Err(twice());
                    }
                    filter.since = filter.since.or(since);
                    filter.until = filter.until.or(until);
                }
            }
            taken += 1;
        }
        if let (Some(since), Some(until)) = (filter.since, filter.until)
            && until < since
        {
            return Err(format!("until: {until} is before since: {since}"));
        }
        Ok((filter, taken))
    }

    /// Whether the search reads `session`. With dates set, one with no start known is left
    /// out
    pub fn keeps(&self, session: &Session) -> bool {
        if let Some(device) = &self.device
            && !session.port_tag().eq_ignore_ascii_case(device)
        {
            return false;
        }
        if self.since.is_none() && self.until.is_none() {
            return true;
        }
        let Some(day) = session.started.map(|started| clock::local(started).date()) else {
            return false;
        };
        self.since.is_none_or(|since| day >= since) && self.until.is_none_or(|until| day <= until)
    }
}

/// The first and last day of the period `word` names: a day `2026-11-19`, an ISO week
/// `2026-W47` (Monday to Sunday), a month `2026-11`
fn period(word: &str) -> Option<(Date, Date)> {
    if let Ok(day) = word.parse::<Date>() {
        return Some((day, day));
    }
    if let Some((year, week)) = word.split_once("-W") {
        let monday = ISOWeekDate::new(year.parse().ok()?, week.parse().ok()?, Weekday::Monday);
        let monday = monday.ok()?.date();
        return Some((monday, monday.saturating_add(6.days())));
    }
    let (year, month) = word.split_once('-')?;
    let first = Date::new(year.parse().ok()?, month.parse().ok()?, 1).ok()?;
    Some((first, first.last_of_month()))
}

/// The lines holding `text` in `sessions` (given newest first, as `list_sessions` lists
/// them), walked in `direction`; the hits numbered `window` in that order are kept, the
/// others only counted. A session whose `.raw` can't be read is skipped. `stop` set ends it
/// early, with what it found so far
pub fn search_sessions(
    sessions: &[Session],
    text: &str,
    direction: Direction,
    window: Range<usize>,
    stop: &AtomicBool,
) -> SearchReport {
    let mut report = SearchReport::default();
    let ordered: Box<dyn Iterator<Item = &Session>> = match direction {
        Direction::Forward => Box::new(sessions.iter().rev()),
        Direction::Backward => Box::new(sessions.iter()),
    };
    for session in ordered {
        let Some(raw) = session.raw_path() else {
            continue;
        };
        let encoding = session
            .meta
            .as_ref()
            .map_or(TextEncoding::Utf8, |meta| meta.device.encoding);
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let Ok(mut lines) = matching_lines(raw, encoding, text, stop) else {
            continue;
        };
        report.sessions += 1;
        if direction == Direction::Backward {
            lines.reverse();
        }
        let first = report.total;
        report.total += lines.len();
        let kept = window.start.max(first)..window.end.min(report.total);
        if kept.is_empty() {
            continue;
        }
        let times = (session.times_path())
            .and_then(|path| read_times(path, 0).ok())
            .unwrap_or_default();
        for line in &lines[kept.start - first..kept.end - first] {
            let Ok(line_text) = hit_text(raw, line, encoding, text) else {
                continue;
            };
            report.hits.push(SessionHit {
                stem: session.stem.clone(),
                name: session.name().map(str::to_string),
                port: session.port_tag().to_string(),
                offset: line.start,
                end: line.end,
                time: time_at(&times, line.start),
                text: line_text,
            });
        }
    }
    report
}

/// `search_sessions` on a thread of its own (MAX-221): the sessions `sessions` gives, read
/// there too as listing a folder takes time, its report sent once done. `stop` set ends it
/// early
pub fn spawn_search(
    sessions: impl FnOnce() -> Vec<Session> + Send + 'static,
    text: String,
    direction: Direction,
    window: Range<usize>,
    stop: Arc<AtomicBool>,
) -> Receiver<SearchReport> {
    let (sender, done) = mpsc::channel();
    std::thread::spawn(move || {
        let report = search_sessions(&sessions(), &text, direction, window, &stop);
        // none waiting any more: the search was stopped
        let _ = sender.send(report);
    });
    done
}

/// Where the lines holding `text` are in the file at `raw`, in file order, read by chunks:
/// the lines whole in a chunk searched together (`Matcher::search_region`), a line across two
/// reads on its own. `stop` set stops it between two reads, as an error
fn matching_lines(
    raw: &Path,
    encoding: TextEncoding,
    text: &str,
    stop: &AtomicBool,
) -> io::Result<Vec<Range<u64>>> {
    let matcher = Matcher::new(text, encoding);
    let mut file = File::open(raw)?;
    let mut found = Vec::new();
    let mut buffer = vec![0; READ_CHUNK];
    // the line not ended yet, and where it starts in the file
    let mut carry: Vec<u8> = Vec::new();
    let mut carry_start = 0;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        let mut block = &buffer[..read];
        if !carry.is_empty()
            && let Some(at) = memchr::memchr(b'\n', block)
        {
            carry.extend_from_slice(&block[..at]);
            matcher.push_line(&carry, carry_start, &mut found);
            carry_start += carry.len() as u64 + 1;
            carry.clear();
            block = &block[at + 1..];
        }
        if carry.is_empty()
            && let Some(last) = memchr::memrchr(b'\n', block)
        {
            let region = &block[..=last];
            matcher.search_region(region, carry_start, &mut found);
            carry_start += region.len() as u64;
            block = &block[last + 1..];
        }
        carry.extend_from_slice(block);
        while carry.len() >= MAX_LINE {
            matcher.push_matches(&carry[..MAX_LINE], carry_start, &mut found);
            carry.drain(..MAX_LINE);
            carry_start += MAX_LINE as u64;
        }
    }
    // the last line, its `\n` not there (yet, in a running session)
    matcher.push_matches(&carry, carry_start, &mut found);
    Ok(found)
}

/// The text searched and what a line needs to hold it, worked out once for a session
struct Matcher<'a> {
    text: &'a str,
    encoding: TextEncoding,
    /// the encoding reads a byte from 20 to 7E as that ASCII char and a byte from A0 up as a
    /// char past ASCII that isn't a control: all but CP437 (its 7F and the bytes below 20
    /// are glyphs)
    plain_bytes: bool,
    /// the text holds a char that only a char past ASCII matches, whatever its case
    needs_non_ascii: bool,
}

impl<'a> Matcher<'a> {
    fn new(text: &'a str, encoding: TextEncoding) -> Self {
        let past_ascii = |c: char| !c.is_ascii() && c.to_lowercase().all(|l| !l.is_ascii());
        Self {
            text,
            encoding,
            plain_bytes: encoding != TextEncoding::Cp437,
            needs_non_ascii: text.chars().any(past_ascii),
        }
    }

    /// The parts holding the text in `region`, lines each ended by its `\n`, at `start` in
    /// the file, pushed in file order. When the bytes say it all (`plain_bytes`), an ASCII
    /// text is found in the whole region at once, on the bytes `strip_bytes` leaves, and a
    /// text needing a char past ASCII only in the lines `non_ascii_lines` gives. Else each line
    /// on its own
    fn search_region(&self, region: &[u8], start: u64, found: &mut Vec<Range<u64>>) {
        if self.plain_bytes && self.text.is_ascii() {
            let (kept, runs) = self.strip_bytes(region);
            let mut last_start = None;
            for at in find_ascii_case_insensitive_iter(&kept, self.text.as_bytes()) {
                let at = original_at(&runs, at);
                // the part holding it: between the `\r` or `\n` around it
                let part_start = memchr::memrchr2(b'\r', b'\n', &region[..at]).map_or(0, |i| i + 1);
                if last_start.replace(part_start) == Some(part_start) {
                    continue;
                }
                let part_end = at + memchr::memchr2(b'\r', b'\n', &region[at..]).unwrap_or(0);
                found.push(start + part_start as u64..start + part_end as u64);
            }
            return;
        }
        let lines: Box<dyn Iterator<Item = Range<usize>>> =
            match self.plain_bytes && self.needs_non_ascii {
                true => Box::new(non_ascii_lines(region).into_iter()),
                false => Box::new(region.split_inclusive(|&b| b == b'\n').scan(0, |at, line| {
                    let range = *at..*at + line.len() - 1;
                    *at += line.len();
                    Some(range)
                })),
            };
        for line in lines {
            self.push_line(&region[line.clone()], start + line.start as u64, found);
        }
    }

    /// The parts of `line` (without its `\n`, at `start` in the file) holding the text, a
    /// line longer than `MAX_LINE` cut in pieces
    fn push_line(&self, line: &[u8], mut start: u64, found: &mut Vec<Range<u64>>) {
        for piece in line.chunks(MAX_LINE) {
            self.push_matches(piece, start, found);
            start += piece.len() as u64;
        }
    }

    /// The parts of `line` (a line without its `\n`, at `start` in the file) holding the
    /// text: cut at each lone `\r`, a `\r` ending it (CRLF) dropped
    fn push_matches(&self, line: &[u8], start: u64, found: &mut Vec<Range<u64>>) {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let mut from = 0;
        for part in line.split(|&b| b == b'\r') {
            if !part.is_empty() && self.matches(part) {
                let at = start + from as u64;
                found.push(at..at + part.len() as u64);
            }
            from += part.len() + 1;
        }
    }

    /// Whether `part` holds the text. When the bytes say it all (`plain_bytes`), an ASCII
    /// text is matched on the bytes `strip_bytes` leaves, and a part all ASCII can't hold a
    /// text that needs more. Else the part is decoded and cleaned first
    fn matches(&self, part: &[u8]) -> bool {
        if self.plain_bytes && self.text.is_ascii() {
            let (kept, _) = self.strip_bytes(part);
            let mut found = find_ascii_case_insensitive_iter(&kept, self.text.as_bytes());
            return found.next().is_some();
        }
        if self.plain_bytes && self.needs_non_ascii && part.is_ascii() {
            return false;
        }
        has_match(&clean(part, self.encoding), self.text)
    }

    /// `bytes` as `clean` leaves each of their parts, for an ASCII text: the escape sequences
    /// and controls taken out by `mcp::output::strip`'s rules, a C1 control as the encoding
    /// spells it, on the bytes, a char past ASCII kept as its bytes, `\r` and `\n` kept and
    /// ending a sequence as a part's end would. An ASCII text then matches where it matches
    /// the cleaned parts. With the runs kept (where each starts in what is kept, and in
    /// `bytes`), none when nothing is taken out
    fn strip_bytes<'b>(&self, bytes: &'b [u8]) -> (Cow<'b, [u8]>, Vec<(usize, usize)>) {
        let c1_lead = match self.encoding {
            TextEncoding::Latin1 => 0x80..0xa0,
            TextEncoding::Utf8 => 0xc2..0xc3,
            _ => 0..0,
        };
        let special = |b: u8| {
            (b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r')) || b == 0x7f || c1_lead.contains(&b)
        };
        if !bytes
            .chunks(64)
            .any(|block| block.iter().fold(false, |any, &b| any | special(b)))
        {
            return (Cow::Borrowed(bytes), Vec::new());
        }
        let utf8 = self.encoding == TextEncoding::Utf8;
        let end_of_part = |b: &u8| matches!(b, b'\r' | b'\n');
        // the bytes of the char at `at`: a UTF-8 lead byte with its continuation bytes
        let char_len = |at: usize| match bytes[at] {
            lead if utf8 && lead >= 0xc0 => {
                let more = bytes[at + 1..]
                    .iter()
                    .take_while(|b| (0x80..0xc0).contains(*b));
                1 + more.count().min(3)
            }
            _ => 1,
        };
        let mut kept = Vec::with_capacity(bytes.len());
        let mut runs = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            // the next special byte: an ESC most often, the others checked 64 bytes at a time
            let esc = memchr::memchr(0x1b, &bytes[at..]).map_or(bytes.len(), |i| at + i);
            let other = (bytes[at..esc].chunks(64).enumerate())
                .find(|(_, block)| block.iter().fold(false, |any, &b| any | special(b)))
                .and_then(|(index, block)| {
                    let i = block.iter().position(|&b| special(b))?;
                    Some(at + index * 64 + i)
                });
            let run = other.unwrap_or(esc);
            if run > at {
                runs.push((kept.len(), at));
                kept.extend_from_slice(&bytes[at..run]);
            }
            at = run;
            let Some(&b) = bytes.get(at) else {
                break;
            };
            at += 1;
            match b {
                0x1b => match bytes.get(at) {
                    Some(b'[') => {
                        // parameters and intermediates, up to the final byte
                        at += 1;
                        while bytes
                            .get(at)
                            .is_some_and(|b| !(0x40..=0x7e).contains(b) && !end_of_part(b))
                        {
                            at += 1;
                        }
                        if bytes.get(at).is_some_and(|b| !end_of_part(b)) {
                            at += 1;
                        }
                    }
                    Some(b']' | b'P' | b'_' | b'^') => {
                        // a string, up to BEL or ST (ESC \)
                        at += 1;
                        while let Some(b) = bytes.get(at).filter(|b| !end_of_part(b)) {
                            at += 1;
                            if *b == 0x07 {
                                break;
                            }
                            if *b == 0x1b && bytes.get(at) == Some(&b'\\') {
                                at += 1;
                                break;
                            }
                        }
                    }
                    // ESC, intermediates (a charset's `(`), and one final char
                    Some(0x20..=0x2f) => {
                        while bytes.get(at).is_some_and(|b| (0x20..=0x2f).contains(b)) {
                            at += 1;
                        }
                        if bytes.get(at).is_some_and(|b| !end_of_part(b)) {
                            at += char_len(at);
                        }
                    }
                    // ESC and one more char
                    Some(b) if !end_of_part(b) => at += char_len(at),
                    _ => {}
                },
                // a C1 control in UTF-8: C2 then 80 to 9F; C2 before another byte is a char
                0xc2 if utf8 => match bytes.get(at) {
                    Some(0x80..0xa0) => at += 1,
                    _ => {
                        runs.push((kept.len(), at - 1));
                        kept.push(b);
                    }
                },
                _ => {}
            }
        }
        (Cow::Owned(kept), runs)
    }
}

/// Where the byte at `at` in what `strip_bytes` kept is in the bytes it was given
fn original_at(runs: &[(usize, usize)], at: usize) -> usize {
    match runs.partition_point(|&(kept, _)| kept <= at).checked_sub(1) {
        Some(run) => runs[run].1 + at - runs[run].0,
        None => at,
    }
}

/// The lines of `region` (each ended by its `\n`, not in the ranges) holding a byte past
/// ASCII: the only ones that can hold a text needing a char past ASCII, as cleaning a line
/// takes chars out and never puts one past ASCII in. Read by 64 bytes, most of them without one
fn non_ascii_lines(region: &[u8]) -> Vec<Range<usize>> {
    let mut lines: Vec<Range<usize>> = Vec::new();
    for (index, block) in region.chunks(64).enumerate() {
        if block.is_ascii() {
            continue;
        }
        for (i, &b) in block.iter().enumerate() {
            let at = index * 64 + i;
            if b < 0x80 || lines.last().is_some_and(|line| at < line.end) {
                continue;
            }
            let line_start = memchr::memrchr(b'\n', &region[..at]).map_or(0, |i| i + 1);
            let line_end = at + memchr::memchr(b'\n', &region[at..]).unwrap_or(0);
            lines.push(line_start..line_end);
        }
    }
    lines
}

/// A part of a line as it is searched: decoded, its escape sequences taken out
fn clean(bytes: &[u8], encoding: TextEncoding) -> String {
    strip(&encoding.decode_cow(bytes)).into_owned()
}

fn has_match(line: &str, text: &str) -> bool {
    find_case_insensitive_iter(line, text).next().is_some()
}

/// Where the line part holding `offset` ends in the file at `raw` (MAX-221): its next `\r`
/// or `\n`, the file's end, or `MAX_LINE` bytes on at most, as a search cuts its lines. A
/// search hit's replay stops there. Refused past the file's end
pub fn line_end(raw: &Path, offset: u64) -> io::Result<u64> {
    let mut file = File::open(raw)?;
    let len = file.metadata()?.len();
    if offset > len {
        return Err(io::Error::other(format!("the session has {len} bytes")));
    }
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = Vec::new();
    file.take(MAX_LINE as u64).read_to_end(&mut bytes)?;
    let part = memchr::memchr2(b'\r', b'\n', &bytes).unwrap_or(bytes.len());
    Ok(offset + part as u64)
}

/// The text of the hit at `line` in the file at `raw`, read again: at most `HIT_TEXT` chars,
/// from a little before its first match
fn hit_text(
    raw: &Path,
    line: &Range<u64>,
    encoding: TextEncoding,
    text: &str,
) -> io::Result<String> {
    let mut file = File::open(raw)?;
    file.seek(SeekFrom::Start(line.start))?;
    let mut bytes = vec![0; (line.end - line.start) as usize];
    file.read_exact(&mut bytes)?;
    let cleaned = clean(&bytes, encoding);
    let at = find_case_insensitive_iter(&cleaned, text)
        .next()
        .map_or(0, |(start, _)| start);
    let before = cleaned[..at].chars().count();
    let skip = before.saturating_sub(HIT_TEXT / 4);
    Ok(cleaned.chars().skip(skip).take(HIT_TEXT).collect())
}

/// The time of the chunk holding `offset`: the last one starting at or before it
fn time_at(times: &[(u64, Timestamp)], offset: u64) -> Option<Timestamp> {
    let after = times.partition_point(|&(at, _)| at <= offset);
    after.checked_sub(1).map(|i| times[i].1)
}

#[cfg(test)]
#[path = "../tests/capture/search.rs"]
mod tests;
