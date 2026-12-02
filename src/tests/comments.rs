//! Comments kept in the order of their bytes, and their text cleaned (MAX-297).

use super::*;

fn comment(anchor: u64, text: &str) -> Comment {
    let time = Timestamp::UNIX_EPOCH;
    Comment::new(anchor, CommentSource::User, text.to_string(), time)
}

fn texts(comments: &Comments) -> Vec<&str> {
    comments.iter().map(|c| c.text.as_str()).collect()
}

/// Comments are in the order of their bytes whatever the order they came in; on the same
/// byte, in the order they came.
/// How: comments on bytes 5, 2, 5, 9, 2.
#[test]
fn comments_follow_their_bytes() {
    let mut comments = Comments::default();
    for (anchor, text) in [(5, "a"), (2, "b"), (5, "c"), (9, "d"), (2, "e")] {
        comments.add(comment(anchor, text));
    }
    assert_eq!(texts(&comments), ["b", "e", "a", "c", "d"]);
}

/// The stream's dropped bytes take their comments; past the cap, the oldest byte's goes.
/// How: comments on 1, 3, 3, 7, dropped before 3; then the cap filled from byte 100 on and
/// one more on byte 50.
#[test]
fn comments_go_with_their_bytes_and_the_cap() {
    let mut comments = Comments::default();
    for anchor in [1, 3, 3, 7] {
        comments.add(comment(anchor, &anchor.to_string()));
    }
    comments.drop_before(3);
    assert_eq!(texts(&comments), ["3", "3", "7"]);

    let mut comments = Comments::default();
    for anchor in 100..100 + MAX_COMMENTS as u64 {
        comments.add(comment(anchor, "full"));
    }
    comments.add(comment(50, "older byte"));
    assert_eq!(comments.len(), MAX_COMMENTS);
    assert_eq!(texts(&comments)[0], "full", "the one on byte 50 went");
    comments.add(comment(5000, "newest"));
    assert_eq!(comments.iter().next().unwrap().anchor, 101);
    assert_eq!(comments.iter().last().unwrap().text, "newest");
}

/// A comment's text keeps its line breaks (`\r\n` and lone `\r` as one), tabs to the next
/// stop of 8, control chars shown as `^X` (C0, DEL) or U+FFFD (C1) instead of reaching the
/// terminal, no empty line at the end.
#[test]
fn comment_text_is_cleaned() {
    assert_eq!(clean("one\r\ntwo\rthree\n"), "one\ntwo\nthree");
    assert_eq!(clean("a\tb\n\tc"), "a       b\n        c");
    assert_eq!(clean("\x1b[31mred\x7f"), "^[[31mred^?");
    assert_eq!(clean("c1\u{9b}31m"), "c1\u{FFFD}31m");
    assert_eq!(clean("é\t|"), "é       |", "a tab counts chars, not bytes");
    assert_eq!(clean("\n\n"), "");
}

/// MAX-303: a reader's bookmark (a version it kept) gives the bytes whose comments changed
/// after it, in order: added, dropped by the stream or by the cap. Reading consumes nothing:
/// asked again from the same bookmark, the same answer; from the current version, nothing.
/// How: two comments added, one dropped, asked from version 0 twice, then from the current one
#[test]
fn changes_since_a_bookmark() {
    let mut comments = Comments::default();
    assert_eq!(comments.changes_since(0), Changes::None);
    comments.add(comment(4, "a"));
    comments.add(comment(9, "b"));
    comments.drop_before(5);
    assert_eq!(comments.changes_since(0), Changes::Bytes(vec![4, 9, 4]));
    assert_eq!(comments.changes_since(0), Changes::Bytes(vec![4, 9, 4]));
    assert_eq!(comments.changes_since(comments.version()), Changes::None);
}

/// MAX-303: two readers at different bookmarks each get what they haven't seen, whatever the
/// other read: the reason the log isn't consumed (line mode and terminal mode both read it).
/// How: reader A keeps the version after the first add, reader B starts at 0; one more add
#[test]
fn two_readers_catch_up_on_their_own() {
    let mut comments = Comments::default();
    comments.add(comment(4, "a"));
    let reader_a = comments.version();
    comments.add(comment(9, "b"));
    assert_eq!(comments.changes_since(reader_a), Changes::Bytes(vec![9]));
    assert_eq!(comments.changes_since(0), Changes::Bytes(vec![4, 9]));
}

/// MAX-303: the log keeps the last `MAX_CHANGES` changes: a bookmark older than that, a clear
/// after it, or a bookmark that isn't one of these comments' versions (kept from other
/// comments, swapped in by a replay) gives `All`; a recent bookmark still gets its bytes.
/// How: one more change than the log keeps, asked from 0 and from the version before the last;
/// a clear, asked from before it and from it; a bookmark past the last version
#[test]
fn a_reader_too_far_behind_gets_all() {
    let mut comments = Comments::default();
    for anchor in 0..=MAX_CHANGES as u64 {
        comments.add(comment(anchor, "x"));
    }
    assert_eq!(comments.changes_since(0), Changes::All);
    let before_last = comments.version() - 1;
    let last = MAX_CHANGES as u64;
    assert_eq!(
        comments.changes_since(before_last),
        Changes::Bytes(vec![last])
    );

    comments.clear();
    assert_eq!(comments.changes_since(before_last), Changes::All);
    assert_eq!(comments.changes_since(comments.version()), Changes::None);
    assert_eq!(comments.changes_since(comments.version() + 5), Changes::All);
}

/// MAX-297: the version changes with every change terminal mode must see, and only then.
/// How: an add, a drop, a fold, a clear, each also done once with nothing to change
#[test]
fn the_version_follows_the_changes() {
    let mut comments = Comments::default();
    let mut last = comments.version();
    let mut changed = |comments: &Comments| {
        let new = comments.version();
        std::mem::replace(&mut last, new) != new
    };
    comments.add(comment(4, "a"));
    comments.add(comment(9, "b"));
    assert!(changed(&comments), "added");
    comments.drop_before(4);
    assert!(!changed(&comments), "nothing dropped");
    comments.drop_before(5);
    assert!(changed(&comments), "dropped");
    comments.fold(|_| true, Fold::Expand);
    assert!(!changed(&comments), "already expanded");
    comments.fold(|_| true, Fold::Collapse);
    assert!(changed(&comments), "collapsed");
    comments.changes_since(0);
    assert!(!changed(&comments), "a reader's asking isn't a change");
    comments.clear();
    assert!(changed(&comments), "cleared");
    comments.clear();
    assert!(!changed(&comments), "nothing to clear");
}

/// A fold acts on the comments it picks: a toggle collapses them all when one is expanded,
/// else expands them all; only the ones it changes count as changed; ids follow the adds.
/// How: three comments; one collapsed by id; toggling the two on byte 5; expand all.
#[test]
fn folding_comments() {
    let mut comments = Comments::default();
    for anchor in [5, 5, 9] {
        comments.add(comment(anchor, "x"));
    }
    let ids: Vec<u64> = comments.iter().map(|c| c.id).collect();
    assert_eq!(ids, [0, 1, 2]);
    let collapsed =
        |comments: &Comments| -> Vec<bool> { comments.iter().map(|c| c.collapsed).collect() };
    let seen = comments.version();

    assert_eq!(comments.fold(|c| c.id == 1, Fold::Collapse), 1);
    assert_eq!(collapsed(&comments), [false, true, false]);
    assert_eq!(comments.fold(|c| c.anchor == 5, Fold::Toggle), 2);
    assert_eq!(
        collapsed(&comments),
        [true, true, false],
        "one was expanded"
    );
    assert_eq!(comments.fold(|c| c.anchor == 5, Fold::Toggle), 2);
    assert_eq!(collapsed(&comments), [false, false, false]);
    assert_eq!(
        comments.changes_since(seen),
        Changes::Bytes(vec![5, 5, 5, 5]),
        "1 collapsed, 0 collapsed, 0 and 1 expanded"
    );
    let seen = comments.version();
    assert_eq!(comments.fold(|_| true, Fold::Expand), 3);
    assert_eq!(
        comments.changes_since(seen),
        Changes::None,
        "nothing changed"
    );
    assert_eq!(comments.fold(|c| c.anchor == 7, Fold::Toggle), 0);
}

/// MAX-304: a comment's line in its session's file reads back as the same comment, on the
/// `.raw` offset it was saved with, for every kind of source; a client's line is the JSON
/// people read.
/// How: a comment from each source, multiline and collapsed, saved on offset 42.
#[test]
fn saved_comments_read_back() {
    let time = Timestamp::from_millisecond(1_764_700_000_123).unwrap();
    let sources = [
        CommentSource::User,
        CommentSource::Trigger("boot".to_string()),
        CommentSource::Profile("on_open".to_string()),
        CommentSource::Client(Some("claude".to_string())),
        CommentSource::Client(None),
    ];
    for source in sources {
        let mut comment = Comment::new(7, source, "first\nsecond".to_string(), time);
        comment.collapsed = true;
        let read = read_saved(&saved_line(&comment, 42)).unwrap();
        assert_eq!(
            read,
            Comment {
                anchor: 42,
                ..comment
            }
        );
    }

    let comment = Comment::new(
        0,
        CommentSource::Client(Some("claude".to_string())),
        "a \"b\"\nc".to_string(),
        time,
    );
    assert_eq!(
        saved_line(&comment, 42),
        r#"{"anchor":42,"from":"client","name":"claude","time":"2025-12-02T18:26:40.123Z","text":"a \"b\"\nc","collapsed":false}"#
    );
}

/// MAX-304: a line read back is checked as a command's text is (the file can be edited by
/// hand): its text cleaned, refused when it isn't a comment's line, names a source it doesn't
/// know or leaves out a trigger's name, has no time, or a text a command refuses.
/// How: one good line with an ESC and no `collapsed`, then lines broken one way each.
#[test]
fn saved_lines_are_checked() {
    let good = r#"{"anchor":3,"from":"user","time":"2025-12-02T18:26:40Z","text":"x\u001by\t"}"#;
    let read = read_saved(good).unwrap();
    // the tab to the next stop: "x^[y" takes 4 columns
    assert_eq!((read.anchor, read.text.as_str()), (3, "x^[y    "));
    assert!(!read.collapsed);

    let long = format!(
        r#"{{"anchor":3,"from":"user","time":"2025-12-02T18:26:40Z","text":"{}"}}"#,
        "x".repeat(MAX_TEXT + 1)
    );
    let broken = [
        "not json",
        r#"{"anchor":3,"from":"robot","time":"2025-12-02T18:26:40Z","text":"x"}"#,
        r#"{"anchor":3,"from":"trigger","time":"2025-12-02T18:26:40Z","text":"x"}"#,
        r#"{"anchor":3,"from":"user","time":"yesterday","text":"x"}"#,
        r#"{"anchor":3,"from":"user","text":"x"}"#,
        r#"{"anchor":3,"from":"user","time":"2025-12-02T18:26:40Z","text":" \n "}"#,
        &long,
    ];
    for line in broken {
        assert_eq!(read_saved(line), None, "{line}");
    }
}

/// MAX-304: a comment on a byte not received yet waits, unseen, and is added when its byte
/// comes, in the order of the bytes, with the next id; a clear drops the waiting ones too.
/// How: comments waiting on 9, 2, 5; bytes up to 3, then up to 10; then one waiting cleared.
#[test]
fn comments_wait_for_their_bytes() {
    let mut comments = Comments::default();
    for anchor in [9, 2, 5] {
        comments.wait(comment(anchor, &anchor.to_string()));
    }
    assert_eq!(comments.len(), 0);
    comments.arrive(3);
    assert_eq!(texts(&comments), ["2"]);
    let version = comments.version();
    comments.arrive(3);
    assert_eq!(comments.version(), version, "nothing new came");
    comments.arrive(10);
    assert_eq!(texts(&comments), ["2", "5", "9"]);
    let ids: Vec<_> = comments.iter().map(|comment| comment.id).collect();
    assert_eq!(ids, [0, 1, 2]);

    comments.wait(comment(20, "later"));
    assert_eq!(comments.clear(), 4);
    comments.arrive(30);
    assert_eq!(comments.len(), 0);
}
