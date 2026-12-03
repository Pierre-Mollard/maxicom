//! Searching the session archive: the lines found, their order, their parts and their times.

use super::*;
use crate::capture::session::{RecordingMeta, list_sessions};
use crate::capture::tests::{device, temp_dir};
use crate::capture::{CaptureFormat, restore::times_line};
use std::fs;
use std::path::PathBuf;

fn ms(millis: i64) -> Timestamp {
    Timestamp::from_millisecond(millis).unwrap()
}

/// A session `stem` in the session folder `dir` with `raw` received, its meta saying
/// `encoding` (none without one), its `.times` holding `times`
fn session(
    dir: &Path,
    stem: &str,
    raw: &[u8],
    encoding: Option<TextEncoding>,
    times: &[(u64, i64)],
) -> PathBuf {
    let folder = dir.join(stem);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(format!("{stem}.raw")), raw).unwrap();
    if let Some(encoding) = encoding {
        let mut device = device("/dev/ttyUSB0");
        device.encoding = encoding;
        let meta = RecordingMeta::new(ms(1_700_000_000_000), device, CaptureFormat::default());
        meta.write(&folder.join(format!("{stem}.meta"))).unwrap();
    }
    if !times.is_empty() {
        let lines: String = (times.iter())
            .map(|&(offset, millis)| times_line(offset, ms(millis)))
            .collect();
        fs::write(folder.join(format!("{stem}.times")), lines).unwrap();
    }
    folder
}

const OLD: &str = "20261201_100000000_ttyUSB0";
const NEW: &str = "20261202_100000000_ttyUSB0";

/// The hits' sessions, offsets and texts
fn found(report: &SearchReport) -> Vec<(&str, u64, &str)> {
    (report.hits.iter())
        .map(|hit| (hit.stem.as_str(), hit.offset, hit.text.as_str()))
        .collect()
}

/// MAX-221: forward walks the oldest session first from its start, backward the newest first
/// from its end; the window keeps some hits, the others only counted; case is ignored.
/// How: "error" in two sessions, one hit in the old one and two in the new one.
#[test]
fn both_directions_and_the_window() {
    let dir = temp_dir("search_directions");
    session(
        &dir,
        OLD,
        b"boot ok\nERROR one\n",
        Some(TextEncoding::Utf8),
        &[],
    );
    session(
        &dir,
        NEW,
        b"Error two\nok\nerror three",
        Some(TextEncoding::Utf8),
        &[],
    );
    let sessions = list_sessions(&dir).unwrap();

    let forward = search_sessions(
        &sessions,
        "error",
        Direction::Forward,
        0..50,
        &AtomicBool::new(false),
    );
    assert_eq!(
        found(&forward),
        [
            (OLD, 8, "ERROR one"),
            (NEW, 0, "Error two"),
            (NEW, 13, "error three")
        ]
    );
    assert_eq!((forward.total, forward.sessions), (3, 2));
    assert_eq!(forward.hits[0].port, "ttyUSB0");
    assert_eq!(forward.hits[0].end, 17);

    let backward = search_sessions(
        &sessions,
        "ERROR",
        Direction::Backward,
        0..50,
        &AtomicBool::new(false),
    );
    assert_eq!(
        found(&backward),
        [
            (NEW, 13, "error three"),
            (NEW, 0, "Error two"),
            (OLD, 8, "ERROR one")
        ]
    );

    let window = search_sessions(
        &sessions,
        "error",
        Direction::Forward,
        1..2,
        &AtomicBool::new(false),
    );
    assert_eq!(found(&window), [(NEW, 0, "Error two")]);
    assert_eq!(window.total, 3);

    let none = search_sessions(
        &sessions,
        "brownout",
        Direction::Forward,
        0..50,
        &AtomicBool::new(false),
    );
    assert_eq!((none.hits.len(), none.total, none.sessions), (0, 0, 2));
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-221: a line is cut at a lone `\r` (each state drawn is searched), a CRLF's `\r` is
/// dropped, escape sequences don't split a word, and control bytes don't show in the text.
/// How: a progress line drawn over, a colored word, a CRLF line.
#[test]
fn line_parts_as_a_terminal_draws_them() {
    let dir = temp_dir("search_parts");
    let raw = b"load 10%\rload 100%\nan \x1b[31mERR\x1b[0mOR here\r\nlast\r\n";
    session(&dir, OLD, raw, None, &[]);
    let sessions = list_sessions(&dir).unwrap();
    let search = |text| {
        search_sessions(
            &sessions,
            text,
            Direction::Forward,
            0..50,
            &AtomicBool::new(false),
        )
    };

    assert_eq!(found(&search("100%")), [(OLD, 9, "load 100%")]);
    assert_eq!(found(&search("load")).len(), 2);
    assert_eq!(found(&search("error")), [(OLD, 19, "an ERROR here")]);
    let last = search("last");
    assert_eq!(found(&last), [(OLD, 43, "last")]);
    assert_eq!(last.hits[0].end, 47);
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-221: a session is decoded with its meta's encoding before matching, which ignores the
/// case of chars past ASCII too; a session without a meta is UTF-8.
/// How: "café" in Latin1, in CP437 and in UTF-8 without a meta, searched as "CAFÉ".
#[test]
fn sessions_decoded_with_their_encoding() {
    let dir = temp_dir("search_encodings");
    session(&dir, OLD, b"caf\xe9\n", Some(TextEncoding::Latin1), &[]);
    session(&dir, NEW, b"caf\x82\n", Some(TextEncoding::Cp437), &[]);
    let third = "20261203_100000000_ttyUSB0";
    session(&dir, third, "café\n".as_bytes(), None, &[]);
    let sessions = list_sessions(&dir).unwrap();

    let report = search_sessions(
        &sessions,
        "CAFÉ",
        Direction::Forward,
        0..50,
        &AtomicBool::new(false),
    );
    assert_eq!(
        found(&report),
        [(OLD, 0, "café"), (NEW, 0, "café"), (third, 0, "café")]
    );
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-221: a hit takes the time of the chunk holding its first byte; none before the first
/// time, and none without a `.times`.
/// How: chunks at 0 and 10, hits at 0, 9 and 14; the same bytes without times.
#[test]
fn hits_take_their_chunk_time() {
    let dir = temp_dir("search_times");
    let raw = b"hit a\n\nhit b\nhit c\n";
    session(&dir, OLD, raw, None, &[(2, 1_000), (10, 2_000)]);
    session(&dir, NEW, raw, None, &[]);
    let sessions = list_sessions(&dir).unwrap();

    let report = search_sessions(
        &sessions,
        "hit",
        Direction::Forward,
        0..50,
        &AtomicBool::new(false),
    );
    let times: Vec<_> = (report.hits.iter())
        .map(|hit| (hit.stem.as_str(), hit.offset, hit.time))
        .collect();
    assert_eq!(
        times,
        [
            (OLD, 0, None),
            (OLD, 7, Some(ms(1_000))),
            (OLD, 13, Some(ms(2_000))),
            (NEW, 0, None),
            (NEW, 7, None),
            (NEW, 13, None),
        ]
    );
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-221: a line split between two reads of the file is found whole, and a hit in a long
/// line keeps `HIT_TEXT` chars from a little before its match.
/// How: a line across the first read's end; a 3000-char line with the text in its middle.
#[test]
fn lines_across_reads_and_long_lines() {
    let dir = temp_dir("search_reads");
    let mut raw = vec![b'.'; READ_CHUNK - 3];
    raw.extend_from_slice(b"\nneedle across\n");
    let long = format!("{}needle{}\n", "x".repeat(1500), "y".repeat(1500));
    raw.extend_from_slice(long.as_bytes());
    session(&dir, OLD, &raw, None, &[]);
    let sessions = list_sessions(&dir).unwrap();

    let report = search_sessions(
        &sessions,
        "needle",
        Direction::Forward,
        0..50,
        &AtomicBool::new(false),
    );
    let at = READ_CHUNK as u64 - 2;
    assert_eq!(report.hits[0].offset, at);
    assert_eq!(report.hits[0].text, "needle across");
    let text = &report.hits[1].text;
    assert_eq!(text.chars().count(), HIT_TEXT);
    assert!(text.starts_with(&"x".repeat(HIT_TEXT / 4)), "{text}");
    assert!(text[HIT_TEXT / 4..].starts_with("needle"), "{text}");
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-221: a line longer than `MAX_LINE` is cut into pieces, so a file without `\n` isn't
/// held whole; each piece is searched.
/// How: 2.5 × MAX_LINE bytes without `\n`, the text in the last piece.
#[test]
fn a_file_without_line_ends_is_cut() {
    let dir = temp_dir("search_no_lf");
    let mut raw = vec![b'.'; MAX_LINE * 2 + 10];
    raw.extend_from_slice(b"needle");
    raw.extend(vec![b'.'; MAX_LINE / 2]);
    session(&dir, OLD, &raw, None, &[]);
    let sessions = list_sessions(&dir).unwrap();

    let report = search_sessions(
        &sessions,
        "needle",
        Direction::Forward,
        0..50,
        &AtomicBool::new(false),
    );
    let starts: Vec<_> = report.hits.iter().map(|hit| hit.offset).collect();
    assert_eq!(starts, [MAX_LINE as u64 * 2]);
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-221: in a block, the lines the bytes alone can't search (an escape, a control, a byte
/// of a C1 control) are searched one by one and the others together, the hits in file order
/// and each once, also when a slow line holds the text as bytes too.
/// How: plain, colored, BEL and plain lines in UTF-8; a Latin1 C1 byte inside the word.
#[test]
fn region_mixes_plain_and_slow_lines() {
    let dir = temp_dir("search_region");
    let raw = b"error a\n\x1b[1merror b\x1b[0m\nbell\x07 error c\nerror d\rerror e\n";
    session(&dir, OLD, raw, Some(TextEncoding::Utf8), &[]);
    session(
        &dir,
        NEW,
        b"one ER\x85ROR\n",
        Some(TextEncoding::Latin1),
        &[],
    );
    let sessions = list_sessions(&dir).unwrap();

    let report = search_sessions(
        &sessions,
        "error",
        Direction::Forward,
        0..50,
        &AtomicBool::new(false),
    );
    assert_eq!(
        found(&report),
        [
            (OLD, 0, "error a"),
            (OLD, 8, "error b"),
            (OLD, 24, "bell error c"),
            (OLD, 38, "error d"),
            (OLD, 46, "error e"),
            (NEW, 0, "one ERROR"),
        ]
    );
    let _ = fs::remove_dir_all(&dir);
}

/// The parts of `region` holding `text`, found the plain way: each part decoded and cleaned
/// as text, then matched
fn reference(region: &[u8], encoding: TextEncoding, text: &str) -> Vec<Range<u64>> {
    let mut found = Vec::new();
    let mut at = 0;
    for line in region.split_inclusive(|&b| b == b'\n') {
        let body = &line[..line.len() - 1];
        let body = body.strip_suffix(b"\r").unwrap_or(body);
        let mut from = at;
        for part in body.split(|&b| b == b'\r') {
            if !part.is_empty() && has_match(&clean(part, encoding), text) {
                found.push(from as u64..(from + part.len()) as u64);
            }
            from += part.len() + 1;
        }
        at += line.len();
    }
    found
}

/// MAX-221: the byte paths (a block at once, a line on its own) find what decoding and
/// cleaning each part as text finds, on escapes and controls that cut a word or end early.
/// How: tricky lines in UTF-8, Latin1 and ASCII, searched for ASCII and non-ASCII texts,
/// both paths compared with `reference`.
#[test]
fn byte_paths_agree_with_text_cleaning() {
    let region: &[u8] = b"a\x1b]0;title\x07ERROR\n\
        ER\x1b]8;;http://x\x1b\\ROR\n\
        ER\x1b(BROR\n\
        ER\x1b(\xc3\xa9ROR\n\
        ER\x1bcROR\n\
        ER\xc2\x85ROR\n\
        ER\x85ROR\n\
        ER\xc2ROR\n\
        ER\x07ROR\n\
        ER\x1b[31\rROR\n\
        \x1b\nERROR\x1b\n\
        ER\x7fROR\n\
        caf\xc3\xa9 ER\x1b[1mROR\r\n\
        caf\xe9 \x1b[1mx\n";
    let encodings = [
        TextEncoding::Utf8,
        TextEncoding::Latin1,
        TextEncoding::Ascii,
    ];
    for encoding in encodings {
        for text in ["error", "ror", "title", "R\x1b", "café", "É E"] {
            let expected = reference(region, encoding, text);
            let matcher = Matcher::new(text, encoding);
            let mut by_block = Vec::new();
            matcher.search_region(region, 0, &mut by_block);
            assert_eq!(by_block, expected, "block, {encoding:?}, {text:?}");
            let mut by_line = Vec::new();
            let mut at = 0;
            for line in region.split_inclusive(|&b| b == b'\n') {
                matcher.push_line(&line[..line.len() - 1], at, &mut by_line);
                at += line.len() as u64;
            }
            assert_eq!(by_line, expected, "line, {encoding:?}, {text:?}");
        }
    }
}

/// MAX-221: a search stopped before it starts reads no session and finds nothing.
/// How: the stop flag set before the search.
#[test]
fn a_stopped_search_reads_nothing() {
    let dir = temp_dir("search_stopped");
    session(&dir, OLD, b"error\n", None, &[]);
    let sessions = list_sessions(&dir).unwrap();
    let stopped = AtomicBool::new(true);
    let report = search_sessions(&sessions, "error", Direction::Forward, 0..50, &stopped);
    assert_eq!(report, SearchReport::default());
    let _ = fs::remove_dir_all(&dir);
}

fn day(text: &str) -> Date {
    text.parse().unwrap()
}

/// MAX-221: the filter words before a search's text: a device, and periods (a day, an ISO
/// week across a new year, a month to its last day, a leap February) as the first or last day
/// of a range; the text starts at the first word that isn't one. Refused: a period that isn't
/// one, an empty value, a key twice, an end before the start.
/// How: `from_words` on word lists.
#[test]
fn filter_words_and_periods() {
    let words = ["device:ttyUSB0", "in:2026-W01", "brown", "since:2026-11"];
    let (filter, taken) = SessionFilter::from_words(&words).unwrap();
    assert_eq!(taken, 2);
    assert_eq!(filter.device.as_deref(), Some("ttyUSB0"));
    assert_eq!(
        (filter.since, filter.until),
        (Some(day("2025-12-29")), Some(day("2026-01-04")))
    );
    let range = |words: &[&str]| {
        let (filter, _) = SessionFilter::from_words(words).unwrap();
        (filter.since, filter.until)
    };
    assert_eq!(
        range(&["in:2026-12"]),
        (Some(day("2026-12-01")), Some(day("2026-12-31")))
    );
    assert_eq!(range(&["until:2028-02"]), (None, Some(day("2028-02-29"))));
    assert_eq!(
        range(&["since:2026-11", "until:2026-11-19"]),
        (Some(day("2026-11-01")), Some(day("2026-11-19")))
    );
    // not filters: the text starts there
    for words in [
        &["brownout:"][..],
        &["time:12"],
        &["http://x"],
        &["Device:x"],
    ] {
        assert_eq!(
            SessionFilter::from_words(words),
            Ok((SessionFilter::default(), 0))
        );
    }
    let refused = |words: &[&str]| SessionFilter::from_words(words).unwrap_err();
    assert_eq!(
        refused(&["since:2026-13"]),
        "since: '2026-13' isn't a day (2026-11-19), a week (2026-W47) or a month (2026-11)"
    );
    assert_eq!(refused(&["device:"]), "device: nothing after the ':'");
    assert_eq!(refused(&["device:a", "device:b"]), "device: given twice");
    assert_eq!(
        refused(&["in:2026-11", "since:2026-11-02"]),
        "since: given twice"
    );
    assert_eq!(
        refused(&["since:2026-11-20", "until:2026-11-19"]),
        "until: 2026-11-19 is before since: 2026-11-20"
    );
}

/// MAX-221: a filter keeps the sessions of its device (case ignored) started within its days,
/// local time, both ends included; a session with no start known goes when dates are set.
/// How: sessions on two ports over three days and one without a date, through several filters.
#[test]
fn a_filter_keeps_its_sessions() {
    let dir = temp_dir("search_filter");
    for stem in [
        "20261118_100000000_ttyUSB0",
        "20261119_235959000_ttyUSB1",
        "20261120_000000000_ttyUSB0",
        "nodate",
    ] {
        session(&dir, stem, b"x\n", None, &[]);
    }
    let sessions = list_sessions(&dir).unwrap();
    let kept = |words: &[&str]| {
        let (filter, _) = SessionFilter::from_words(words).unwrap();
        let mut stems: Vec<_> = (sessions.iter())
            .filter(|session| filter.keeps(session))
            .map(|session| &session.stem[..8.min(session.stem.len())])
            .collect();
        stems.sort();
        stems
    };
    assert_eq!(kept(&[]), ["20261118", "20261119", "20261120", "nodate"]);
    assert_eq!(kept(&["device:ttyusb0"]), ["20261118", "20261120"]);
    assert_eq!(kept(&["since:2026-11-19"]), ["20261119", "20261120"]);
    assert_eq!(kept(&["until:2026-11-19"]), ["20261118", "20261119"]);
    assert_eq!(kept(&["in:2026-11-19"]), ["20261119"]);
    assert_eq!(
        kept(&["device:ttyUSB0", "in:2026-W47"]),
        ["20261118", "20261120"]
    );
    let _ = fs::remove_dir_all(&dir);
}

/// MAX-221: the end of a search hit's line part: its next `\r` or `\n`, the file's end for a
/// last line without one; an offset past the file is refused.
/// How: offsets in `ab\r\ncd\ref\nlast`.
#[test]
fn a_hits_line_end() {
    let dir = temp_dir("search_line_end");
    let folder = session(&dir, OLD, b"ab\r\ncd\ref\nlast", None, &[]);
    let raw = folder.join(format!("{OLD}.raw"));
    assert_eq!(line_end(&raw, 0).unwrap(), 2);
    assert_eq!(line_end(&raw, 4).unwrap(), 6);
    assert_eq!(line_end(&raw, 7).unwrap(), 9);
    assert_eq!(line_end(&raw, 10).unwrap(), 14);
    assert_eq!(line_end(&raw, 14).unwrap(), 14);
    let refused = line_end(&raw, 15).unwrap_err();
    assert_eq!(refused.to_string(), "the session has 14 bytes");
    let _ = fs::remove_dir_all(&dir);
}
