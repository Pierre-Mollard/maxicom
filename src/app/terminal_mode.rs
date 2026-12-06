use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    ops::Range,
    time::{Duration, Instant},
};

use crossterm::event::KeyEvent;
use jiff::Timestamp;
use ratatui::text::Line;
use terminput::Encoding;
use terminput_crossterm::to_terminput_key;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{
    app::{
        UpdateEffect, ViewportSize,
        data_processing::build_display_to_raw_byte_map,
        marks::Marks,
        scroller::ViewportScroller,
        search::{SearchHost, SearchModeKind, SearchState, SearchView},
        selection::{
            CopyActionResult, CopyModeState, CopySide, LogicalPosition, Reveal, TextSource,
        },
        term_answers::{Answer, focus_report, size_report},
    },
    capture::{Screenshot, TimedChunk},
    comments::{Comment, Comments},
    configs::{
        LineDisplayMode, SettingsConfig, TerminalDimensionMode, TextEncoding,
        settings::{BackspaceByte, RawSideView, UnhandledGroup},
    },
    glyphs::invalid_bytes::{self, InvalidBytes, shown_string},
    inputs::{
        CopyModeAction, SideViewAction, TerminalAction, ViPending,
        local_dispatchers::dispatch_copy_key_vi,
    },
    overlays::MarkRow,
    raw_side::terminal::{
        Cell, Dump, DumpCopy, DumpResult, Write,
        tokens::{Effect, Kind, Token, Tokenizer},
        writes::Run,
    },
    rx_stream::RxStream,
    terminal::{
        DropKind, Dropped, Hyperlink, OscGuard, TerminalParser, new_parser, vt100_dim, vt100_size,
    },
    ui::layout::TermLayout,
};

/// The modes a restored session may have left set, reset (MAX-148): the scroll region,
/// application cursor keys and keypad, mouse reports, bracketed paste, origin and insert modes,
/// colors, and the cursor shown (autowrap can't be turned off, MAX-270). The scroll region and origin mode move the
/// cursor home, so `TerminalMode::restore` puts it back after
const RESTORE_RESET: &str = concat!(
    "\x1b[r",
    "\x1b[?1l\x1b>",
    "\x1b[?9l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1005l\x1b[?1006l",
    "\x1b[?2004l",
    "\x1b[?6l\x1b[4l",
    "\x1b[0m\x1b[?25h",
);

/// What told that the device is a shell, weakest first (MAX-255): prompt marks (OSC 133),
/// bracketed paste turned on (`?2004h`, bash and zsh at each prompt), a query (it expects a
/// terminal to answer)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ShellSignal {
    PromptMarks,
    BracketedPaste,
    Query,
}

impl ShellSignal {
    /// What the device did, for the hint (MAX-255)
    pub fn told(self) -> &'static str {
        match self {
            Self::PromptMarks => "it sent prompt marks",
            Self::BracketedPaste => "it turned bracketed paste on",
            Self::Query => "it sent a terminal query",
        }
    }
}

/// The earlier writes on the copy cursor's cell shown in the dump, past the one it shows: a
/// progress bar's cell can have thousands (MAX-256)
const OLD_GHOSTS: usize = 32;

/// The screen copy cursor's bytes in the dump, newest first, found for a cursor and the bytes
/// kept: `(line, column, stream end)` (MAX-256)
#[derive(Debug, Clone)]
struct Ghosts {
    at: (usize, usize, u64),
    bytes: Vec<Range<u64>>,
}

/// The dump copy cursor's cell on the screen, found for a cursor byte and the bytes kept:
/// `(offset, stream end)` (MAX-256)
#[derive(Debug, Clone, Copy)]
struct TraceCell {
    at: (u64, u64),
    cell: Option<((usize, usize), bool)>,
}

/// The screen copy selection's bytes in the dump, found for a selection and the bytes kept:
/// `(start, end, stream end)` (MAX-256)
#[derive(Debug, Clone)]
struct MirrorBytes {
    at: ((usize, usize), (usize, usize), u64),
    bytes: Vec<Range<u64>>,
}

/// The dump copy selection's cells on the screen, found for its bytes, the bytes kept and the
/// world lines shown (MAX-256)
#[derive(Debug, Clone)]
struct MirrorCells {
    at: (Range<u64>, u64, Range<usize>),
    cells: Vec<((usize, usize), bool)>,
}

/// Why `Y` on the screen copied the bytes vt100 rebuilds from its cells, not the ones received
/// (MAX-256): the byte trace is off, or none of the selection is traced (bytes dropped, text
/// moved)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UntracedYank {
    TraceOff,
    NotTraced,
}

/// How bytes reach the emulator (MAX-256): the device's, with the bytes received and their
/// offset there to trace (none when the byte trace is off: their runs aren't recorded) and add
/// CR / add LF; or maxicom's own (a restore's reset, the separator, `clear`), which aren't
/// received bytes
#[derive(Debug, Clone, Copy)]
enum Feed<'a> {
    Device {
        trace: Option<(&'a RxStream, u64)>,
        add_cr: bool,
        add_lf: bool,
    },
    Own,
}

/// A row that scrolled into the scrollback (MAX-290): its absolute number, its text, and
/// whether the terminal wrapped it into the next row (a long line cut at the screen's width)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScrolledRow {
    pub number: u64,
    pub text: String,
    pub wrapped: bool,
}

/// A link's cells on the screen, as (screen row, columns) (MAX-277)
pub type LinkCells = Vec<(u16, Range<u16>)>;

/// Terminal mode's view of the comments (MAX-297, grouped by MAX-303): where each one goes,
/// and the rows it draws there.
///
/// A comment only knows its byte (`Comment::anchor`). Terminal mode places it with the byte
/// trace, under the cell of the last char drawn at or before that byte (`cell`): for a line's
/// LF, which draws nothing, the line's last char. That cell is found once per comment: a
/// traced cell never moves (its row is absolute, counted from the first row ever), and a byte
/// that wasn't traced when it came never will be, so `None` is kept too. The comments are then
/// grouped by that row and drawn (`update_rows`), again only when the comments or their look
/// changed; the view's layout reads how many rows each line has, the render draws them.
///
/// Both caches are keyed by comment id or absolute row, so neither cares about the scroll or
/// rows leaving the history: a world line is looked up as `first_row + line`, and a row gone
/// is just never asked for again (the next rebuild leaves it out)
#[derive(Debug, Default)]
struct TermComments {
    /// The cell each comment goes under, by its id; `None` when its byte wasn't traced
    cells: HashMap<u64, Option<Cell>>,
    /// The comments' version `cells` was last pruned at: the ids of comments gone are dropped
    /// once per change of the comments, not once per frame
    cells_seen: u64,
    /// The drawn rows of the comments on each main screen row, by its absolute number, each
    /// with its comment's id (a click on it folds that comment)
    rows: BTreeMap<u64, Vec<(Line<'static>, u64)>>,
    /// What `rows` were built for: the comments' version (their bookmark, MAX-303), the hash of
    /// the look (width, bar, padding), and whether comments are shown
    rows_key: Option<(u64, u64, bool)>,
}

impl TermComments {
    /// The cell `comment` goes under, from the cache or else from the trace
    /// (`Dump::last_written_to`), then kept
    fn cell(
        &mut self,
        dump: &Dump,
        rx: &RxStream,
        encoding: TextEncoding,
        comment: &Comment,
    ) -> Option<Cell> {
        *(self.cells)
            .entry(comment.id)
            .or_insert_with(|| dump.last_written_to(rx, comment.anchor, encoding))
    }

    /// Forgets the cells of the comments gone, when the comments changed since the last time
    fn prune_cells(&mut self, comments: &Comments) {
        if self.cells_seen == comments.version() {
            return;
        }
        self.cells_seen = comments.version();
        let kept: HashSet<u64> = comments.iter().map(|comment| comment.id).collect();
        self.cells.retain(|id, _| kept.contains(id));
    }

    /// Builds `rows` again when `key` changed: each comment placed on its cell's row (main
    /// screen only, rows from `first_row` on), the comments of a row drawn together by `draw`
    /// in the order of their bytes. Nothing while comments are hidden
    fn update_rows(
        &mut self,
        (dump, rx, encoding): (&Dump, &RxStream, TextEncoding),
        comments: &Comments,
        first_row: u64,
        (look, shown): (u64, bool),
        draw: impl Fn(&[&Comment]) -> Vec<(Line<'static>, u64)>,
    ) {
        // the comments' version is this cache's bookmark (MAX-303): it rebuilds every row
        // anyway, so "changed since" is all it needs, not which bytes `changes_since` names
        let key = (comments.version(), look, shown);
        if self.rows_key == Some(key) {
            return;
        }
        self.rows_key = Some(key);
        self.prune_cells(comments);
        self.rows.clear();
        if !shown {
            return;
        }
        let mut by_row: BTreeMap<u64, Vec<&Comment>> = BTreeMap::new();
        for comment in comments.iter() {
            let cell = self.cell(dump, rx, encoding, comment);
            if let Some(cell) = cell.filter(|cell| !cell.alternate && cell.row >= first_row) {
                by_row.entry(cell.row).or_default().push(comment);
            }
        }
        self.rows = (by_row.into_iter())
            .map(|(row, list)| (row, draw(&list)))
            .collect();
    }

    /// The comment rows under absolute row `row`, none when it has no comment
    fn rows_at(&self, row: u64) -> &[(Line<'static>, u64)] {
        self.rows.get(&row).map_or(&[], Vec::as_slice)
    }
}

/// Where a view is anchored (MAX-297, blank rows first): on its first world line, filled
/// downward (`TermLayout::from_top`), or on its last one, filled upward (`TermLayout::lay_out`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewAnchor {
    /// The view starts on this line: comment rows push the lines under them down
    Top(usize),
    /// The view ends on this line: comment rows push the lines above them out at the top
    Bottom(usize),
}

impl ViewAnchor {
    /// The same view once `evicted` rows left the history: world lines count from the oldest
    /// row kept, so every line's number went down by as much
    fn after_eviction(self, evicted: usize) -> Self {
        match self {
            Self::Top(line) => Self::Top(line.saturating_sub(evicted)),
            Self::Bottom(line) => Self::Bottom(line.saturating_sub(evicted)),
        }
    }
}

/// How the scroll offset (`scroller.offset_y`, 0 = the live view, more = further up) maps to
/// the view shown, and back (MAX-303). Every conversion between the two goes through here, so
/// a caller can't count one way and convert back the other.
///
/// Without comment rows (or on the alternate screen) the offset counts the grid's rows up from
/// the live view's last one, blank rows under the cursor included, as terminal mode always
/// has: each view ends on a line, `offset` rows above that last row.
///
/// With comment rows, the views come in two runs (MAX-297, blank rows first), so that showing
/// the comments never makes the content jump:
/// - first, views filled from the top: the live view's own first line (copy mode at the live
///   end, or the first step up), then a line higher each step. Comment rows push the lines
///   under them down into the blank rows under the content; the lines above them stay put.
///   This lasts `steps` views (`TermLayout::top_steps`): while everything down to `floor` (the
///   last line with content) still fits with a blank row to spare.
/// - then views ending on `floor`, then on a line higher each step, comment rows pushing the
///   lines above them out at the top, as line mode does.
///
/// ```text
///  10 rows, the live view from line 38, last content line 40 (7 blank rows), 4 comment rows
///  under 37: `steps` = 3
///  offset 0       live view: the grid as drawn, no comment rows
///  offset 0 (copy mode) or 1   view from 38    (the content where the live view has it)
///  offset 2       view from 37    (its 4 comment rows take 4 of the blank rows)
///  offset 3       view from 36    (one blank row left)
///  offset 4       view ending on 40   (from 35: the lines down to 40 fill the view)
///  offset 5       view ending on 39
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScrollCount {
    /// No comment rows: `total` is the world lines down to the live view's last row
    /// (`scrollback + live_rows`), blank rows included
    Grid { total: usize },
    /// Comment rows: `top` is the live view's first line, `floor` the last line with content
    /// or the cursor, `steps` how many views are filled from the top before the views end on
    /// the floor, `copy` whether copy mode is on (its live end shows the first laid view
    /// already at offset 0, where the live view shows none)
    Content {
        top: usize,
        floor: usize,
        steps: usize,
        copy: bool,
    },
}

impl ScrollCount {
    /// The view at `offset`. With comment rows the offset counts views, the first one at
    /// offsets 0 and 1 both (0 shows it in copy mode, 1 is the first step up from live)
    fn anchor_of(self, offset: usize) -> ViewAnchor {
        match self {
            Self::Grid { total } => {
                ViewAnchor::Bottom(total.saturating_sub(1).saturating_sub(offset))
            }
            Self::Content {
                top, floor, steps, ..
            } => {
                let view = offset.saturating_sub(1);
                match view < steps {
                    true => ViewAnchor::Top(top - view),
                    false => ViewAnchor::Bottom(floor.saturating_sub(view - steps)),
                }
            }
        }
    }

    /// The offset of the view `anchor` names: the inverse of `anchor_of`. With comment rows, a
    /// view no longer filled from the top (the floor moved down: what it would show no longer
    /// fits) becomes the first view ending on the floor, the nearest one showing it; a view
    /// ending at or below the floor is that one too
    fn offset_of(self, anchor: ViewAnchor) -> usize {
        match self {
            Self::Grid { total } => {
                let (ViewAnchor::Top(line) | ViewAnchor::Bottom(line)) = anchor;
                total.saturating_sub(1).saturating_sub(line)
            }
            Self::Content {
                top,
                floor,
                steps,
                copy,
            } => {
                let view = match anchor {
                    ViewAnchor::Top(line) => (top.saturating_sub(line)).min(steps),
                    ViewAnchor::Bottom(line) => steps + floor.saturating_sub(line),
                };
                match view == 0 && copy {
                    true => 0,
                    false => view + 1,
                }
            }
        }
    }

    /// With comment rows, the offset of the last view up: the view filled from line 0 when the
    /// views filled from the top reach it, else the view ending on `top_view_bottom` (the last
    /// line under line 0 that fits, `TermLayout::bottom_for_top(0)`)
    fn last_offset(self, top_view_bottom: usize) -> usize {
        match self {
            Self::Grid { total } => total.saturating_sub(1),
            Self::Content { top, steps, .. } if steps > top => self.offset_of(ViewAnchor::Top(0)),
            Self::Content { .. } => self.offset_of(ViewAnchor::Bottom(top_view_bottom)),
        }
    }
}

pub struct TerminalMode {
    vt100_parser: TerminalParser,
    max_content_scrollback: usize,
    max_history_lines: usize,
    search_state: SearchState,
    copy_state: CopyModeState,
    scroller: ViewportScroller,
    pan_offset_y: usize,
    /// The grid rows down to the cursor or the lowest row with content (MAX-140)
    live_bottom: usize,
    /// The grid columns up to the rightmost cell with content, measured when a shrink needs it
    /// and forgotten when the grid changes (MAX-140)
    content_cols: Option<u16>,
    /// The last `pan_reach`: its view (vt100's scrollback, `pan_offset_y`, view height, the
    /// width it measured past) and its columns, forgotten when the grid changes (MAX-282)
    pan_reach: Option<((usize, usize, usize, usize), usize)>,
    vi_pending_copy: Option<ViPending>,
    flash_until: Option<Instant>,
    row_timestamps: VecDeque<Option<Timestamp>>,
    /// The world lines' text a search reads, and the first line data may have changed since,
    /// re-read when the search next needs it: the rows above it went up into the scrollback,
    /// which doesn't change (MAX-218)
    search_text: Option<Vec<String>>,
    search_text_from: Option<usize>,
    /// Data came while the matches were shown: they're found again on the next frame
    search_stale: bool,
    /// The restore separator's world row, until the grid first takes the view's size: a
    /// taller grid pulls rows back from the scrollback and would move it down (MAX-176)
    restored_separator: Option<usize>,
    /// A group load's end to put in view again once the grid takes the view's size: it was
    /// loaded at the recorded size, which the rows scrolled counted (MAX-221)
    end_in_view: bool,
    /// The world row of the last restore separator's first row, kept (MAX-221): the line above
    /// it is a hit replay's hit
    last_separator: Option<usize>,
    /// The last byte from the device was a CR, for add CR / add LF across chunks (MAX-181)
    rx_after_cr: bool,
    /// Restored bytes being fed, and the start of an erase of the scrollback they ended on:
    /// a restore keeps every session's rows (MAX-272)
    restoring: bool,
    held_erase: Vec<u8>,
    /// Invalid UTF-8 as stand-ins vt100 draws, a char cut between two reads kept (MAX-249)
    invalid_bytes: InvalidBytes,
    /// Every OSC ended at `OSC_MAX` on its way to vt100 (MAX-317)
    osc_guard: OscGuard,
    /// The device's bytes as received, the raw side panel's dump (MAX-252)
    dump: Dump,
    /// The device's bytes cut into tokens while collecting what vt100 drops with the byte trace
    /// off: DEL, SO / SI and strings have no callback (MAX-264). With the offset of the next
    /// read: a token cut between two reads keeps its start
    drop_tokenizer: Option<(Tokenizer, u64)>,
    /// What only the tokenizer finds (DEL, SO, SI, strings) is collected too (MAX-264)
    drop_tokens: bool,
    /// The groups whose dropped items get a marker in their cell (MAX-253)
    mark_groups: Vec<UnhandledGroup>,
    /// The screen scrolled up from live when last reconciled: going back down sends the dump
    /// live too (MAX-256)
    screen_scrolled: bool,
    /// The screen copy cursor's bytes in the dump, as last found (MAX-256)
    trace_ghosts: Option<Ghosts>,
    /// The screen copy cursor the dump last followed to its bytes
    trace_followed: Option<(usize, usize)>,
    /// The dump copy cursor's cell on the screen, as last found (MAX-256)
    trace_cell: Option<TraceCell>,
    /// The dump copy cursor the screen last followed to its cell
    trace_followed_byte: Option<u64>,
    /// The screen copy selection's bytes in the dump, as last found (MAX-256)
    mirror_bytes: Option<MirrorBytes>,
    /// The dump copy selection's cells on the screen, as last found (MAX-256)
    mirror_cells: Option<MirrorCells>,
    /// `Y` on the screen copied the rebuilt bytes, and why: the app warns (MAX-256)
    untraced_yank: Option<UntracedYank>,
    /// `gx` asked for the link under the copy cursor, none when there was none (MAX-277)
    link_asked: Option<Option<String>>,
    /// Copy mode as a search found it when it opened, given back by Esc (MAX-252)
    search_from: Option<(CopyModeState, DumpCopy)>,
    /// The pan when copy mode started, given back when it ends (MAX-217)
    copy_pan: Option<usize>,
    /// Copy mode held the live view when rows arrived: leaving it goes back live (MAX-193)
    copy_held: bool,
    /// The marks on world rows (MAX-164)
    marks: Marks,
    /// The strongest sign the device is a shell, from its live bytes (MAX-255)
    shell_signal: Option<ShellSignal>,
    /// Where the comments go and the rows they draw (MAX-297): built by the render, read by
    /// the view's layout for their counts
    term_comments: TermComments,
}

impl TerminalMode {
    pub fn new(max_history_lines: usize, rows: u16, cols: u16) -> Self {
        let vt100_parser = new_parser(rows, cols, max_history_lines);
        let search_state = SearchState::default();
        let copy_state = CopyModeState::default();
        let scroller = ViewportScroller::default();

        TerminalMode {
            vt100_parser,
            max_content_scrollback: 0,
            max_history_lines,
            search_state,
            copy_state,
            scroller,
            pan_offset_y: 0,
            live_bottom: 1,
            content_cols: None,
            pan_reach: None,
            vi_pending_copy: None,
            flash_until: None,
            row_timestamps: VecDeque::from(vec![None; rows as usize]),
            search_text: None,
            search_text_from: None,
            search_stale: false,
            restored_separator: None,
            end_in_view: false,
            last_separator: None,
            rx_after_cr: false,
            restoring: false,
            held_erase: Vec::new(),
            invalid_bytes: InvalidBytes::default(),
            osc_guard: OscGuard::default(),
            dump: Dump::new(max_history_lines),
            drop_tokenizer: None,
            drop_tokens: false,
            mark_groups: Vec::new(),
            screen_scrolled: false,
            trace_ghosts: None,
            trace_followed: None,
            trace_cell: None,
            trace_followed_byte: None,
            mirror_bytes: None,
            mirror_cells: None,
            untraced_yank: None,
            link_asked: None,
            search_from: None,
            copy_pan: None,
            copy_held: false,
            marks: Marks::default(),
            shell_signal: None,
            term_comments: TermComments::default(),
        }
    }

    /// The device's bytes, with minicom's add CR / add LF when on (MAX-181): `raw_bytes`, the
    /// read just pushed to `rx` as received (MAX-252, MAX-290), and with `trace` which cells
    /// they drew (MAX-256)
    pub fn process_device_rx(
        &mut self,
        rx: &RxStream,
        encoding: TextEncoding,
        raw_bytes: &[u8],
        add_cr: bool,
        add_lf: bool,
        trace: bool,
    ) {
        let offset = rx.end() - raw_bytes.len() as u64;
        self.dump.trim(rx.start());
        let feed = Feed::Device {
            trace: trace.then_some((rx, offset)),
            add_cr,
            add_lf,
        };
        let asked = self.vt100_parser.callbacks().answers.len();
        self.vt100_parser.callbacks_mut().prompt_marks = false;
        self.process_rx_at(encoding, raw_bytes, Some(Timestamp::now()), feed);
        self.note_shell_signal(asked);
    }

    /// The strongest sign in the chunk just read kept, when stronger (MAX-255): its answers
    /// past `asked`, bracketed paste left on, prompt marks. A restore's chunks don't count
    fn note_shell_signal(&mut self, asked: usize) {
        let events = self.vt100_parser.callbacks();
        let query = (events.answers.get(asked..).unwrap_or_default().iter())
            .any(|answer| matches!(answer, Answer::Reply(..)));
        let signal = if query {
            Some(ShellSignal::Query)
        } else if self.vt100_parser.screen().bracketed_paste() {
            Some(ShellSignal::BracketedPaste)
        } else {
            events.prompt_marks.then_some(ShellSignal::PromptMarks)
        };
        self.shell_signal = self.shell_signal.max(signal);
    }

    /// The strongest sign the device is a shell seen on this link, if any (MAX-255)
    pub fn shell_signal(&self) -> Option<ShellSignal> {
        self.shell_signal
    }

    /// Local echo (MAX-270): bytes sent shown on the screen as maxicom's own, not in the stream.
    /// Enter's CR shows as CR LF, as minicom does, and a DEL (Backspace) as BS: the cursor goes
    /// back, the next char writes over
    pub fn echo(&mut self, sent: &[u8]) {
        let mut shown = Vec::with_capacity(sent.len() + 1);
        let mut bytes = sent.iter().peekable();
        while let Some(&byte) = bytes.next() {
            match byte {
                b'\r' if bytes.peek() != Some(&&b'\n') => shown.extend_from_slice(b"\r\n"),
                0x7f => shown.push(0x08),
                _ => shown.push(byte),
            }
        }
        self.process_rx(TextEncoding::Utf8, &shown);
    }

    /// Local echo of a paste: its text with the line breaks sent, without paste markers
    pub fn echo_paste(&mut self, text: &str) {
        self.echo(&terminal_paste_bytes(text, false));
    }

    /// Bytes not from the device (maxicom's own, tests'): not in the stream, nothing recorded
    pub fn process_rx(&mut self, encoding: TextEncoding, raw_bytes: &[u8]) {
        self.process_rx_at(encoding, raw_bytes, Some(Timestamp::now()), Feed::Own);
    }

    /// Bytes to the emulator: add CR / add LF applied, invalid bytes as stand-ins shown `�` like
    /// line mode, vt100 drops its own (MAX-249)
    fn feed(&mut self, encoding: TextEncoding, raw_bytes: &[u8], (add_cr, add_lf): (bool, bool)) {
        let raw_bytes = add_newlines(raw_bytes, add_cr, add_lf, &mut self.rx_after_cr);
        let utf8_bytes = match encoding {
            TextEncoding::Utf8 => self.invalid_bytes.utf8(&raw_bytes),
            TextEncoding::Ascii => invalid_bytes::ascii(&raw_bytes),
            TextEncoding::Latin1 | TextEncoding::Cp437 => encoding.to_utf8_bytes(&raw_bytes),
        };
        let (guard, parser) = (&mut self.osc_guard, &mut self.vt100_parser);
        if self.restoring {
            let kept = keep_scrollback(&mut self.held_erase, &utf8_bytes);
            guard.feed(&kept, |bytes| parser.process(bytes));
        } else {
            guard.feed(&utf8_bytes, |bytes| parser.process(bytes));
        }
    }

    /// What the device set of the terminal and its size, compared after each chunk to
    /// publish what changed (MAX-288)
    pub fn modes(&self) -> TerminalModes {
        let screen = self.vt100_parser.screen();
        TerminalModes {
            switches: [
                ("cursor-keys", screen.application_cursor()),
                ("alternate-screen", screen.alternate_screen()),
            ],
            title: self.vt100_parser.callbacks().title.clone(),
            size: self.get_vt100_size(),
        }
    }

    /// The window title the device set last (OSC 0 / 2), until a link switch (MAX-275)
    pub fn device_title(&self) -> Option<&str> {
        self.vt100_parser.callbacks().title.as_deref()
    }

    /// The icon name the device set last (OSC 0 / 1), a second title (MAX-275)
    pub fn device_icon_name(&self) -> Option<&str> {
        self.vt100_parser.callbacks().icon_name.as_deref()
    }

    /// The groups marked in their cell (MAX-253)
    pub fn marked_groups(&self) -> &[UnhandledGroup] {
        &self.mark_groups
    }

    /// Mark the dropped items of these groups from now on, in the cell where they came: the
    /// caller collects, with the tokenizer, while it isn't empty (MAX-253)
    pub fn mark_dropped(&mut self, groups: &[UnhandledGroup]) {
        self.mark_groups = groups.to_vec();
    }

    /// Whether what vt100 doesn't use is collected, and what only the tokenizer finds (MAX-264)
    pub fn collecting_dropped(&self) -> (bool, bool) {
        (self.vt100_parser.callbacks().collect, self.drop_tokens)
    }

    /// Collect what vt100 doesn't use from now on, with `tokens` what only the tokenizer finds
    /// (DEL, SO, SI, strings: with the byte trace off, a tokenizer of its own runs for them),
    /// or stop and forget it (MAX-264)
    pub fn collect_dropped(&mut self, on: bool, tokens: bool) {
        let events = self.vt100_parser.callbacks_mut();
        events.collect = on;
        events.dropped.clear();
        self.drop_tokens = on && tokens;
        self.drop_tokenizer = None;
    }

    /// What vt100 didn't use since the last call, while collecting (MAX-264). The callbacks'
    /// items keep their order, and so do the tokenizer's, but not the two between them
    pub fn take_dropped(&mut self) -> Vec<Dropped> {
        std::mem::take(&mut self.vt100_parser.callbacks_mut().dropped)
    }

    /// While collecting with the byte trace off: the read fed cut at what only the tokenizer
    /// finds, from a tokenizer of its own (the dump's only runs with the trace)
    fn feed_noting_drops(
        &mut self,
        encoding: TextEncoding,
        raw_bytes: &[u8],
        newlines: (bool, bool),
    ) {
        if !self.drop_tokens {
            self.feed(encoding, raw_bytes, newlines);
            return;
        }
        let (tokenizer, offset) = self
            .drop_tokenizer
            .get_or_insert_with(|| (Tokenizer::new(encoding), 0));
        if tokenizer.encoding() != encoding {
            *tokenizer = Tokenizer::new(encoding);
        }
        let start = *offset;
        *offset += raw_bytes.len() as u64;
        let mut tokens = Vec::new();
        tokenizer.feed(raw_bytes, start, &mut tokens);
        let mut done = 0;
        for token in &tokens {
            let listed = self.vt100_parser.callbacks().dropped.len();
            done = self.note_dropped(token, encoding, raw_bytes, start, done, newlines);
            (done, _) = self.mark_token(token, encoding, raw_bytes, start, done, newlines, listed);
        }
        self.feed(encoding, &raw_bytes[done..], newlines);
    }

    /// When `token` is what only the tokenizer finds (DEL, SO, SI, a DCS / SOS / PM / APC
    /// string) and it's collected: the bytes before it fed, from `done`, so the callbacks'
    /// items come first, then it listed with the bytes of this read (`offset` is the read's
    /// first byte). Where the feed is up to
    fn note_dropped(
        &mut self,
        token: &Token,
        encoding: TextEncoding,
        raw_bytes: &[u8],
        offset: u64,
        done: usize,
        newlines: (bool, bool),
    ) -> usize {
        let kind = match token.kind {
            Kind::Control(0x0E | 0x0F | 0x7F) => DropKind::Control,
            Kind::Sequence(Effect::String) => DropKind::String,
            _ => return done,
        };
        if !self.drop_tokens {
            return done;
        }
        // a string can start in an earlier read: its bytes there are fed already
        let start = (token.start.saturating_sub(offset) as usize).max(done);
        self.feed(encoding, &raw_bytes[done..start], newlines);
        let end = (token.end.saturating_sub(offset) as usize).min(raw_bytes.len());
        let bytes = raw_bytes.get(start..end).unwrap_or_default().to_vec();
        let events = self.vt100_parser.callbacks_mut();
        events.dropped.push(Dropped { kind, bytes });
        start
    }

    /// While marking, a control or sequence `token` fed through from `done`, then a marker for
    /// each item of a marked group it dropped (listed from `listed` on), where the cursor is:
    /// straight to vt100, never sent, not in the dump (MAX-253). Where the feed is up to, and
    /// whether a marker was drawn (the cursor moved)
    #[allow(clippy::too_many_arguments)]
    fn mark_token(
        &mut self,
        token: &Token,
        encoding: TextEncoding,
        raw_bytes: &[u8],
        offset: u64,
        done: usize,
        newlines: (bool, bool),
        listed: usize,
    ) -> (usize, bool) {
        if self.mark_groups.is_empty()
            || !matches!(token.kind, Kind::Control(_) | Kind::Sequence(_))
        {
            return (done, false);
        }
        let end = (token.end.saturating_sub(offset) as usize).clamp(done, raw_bytes.len());
        self.feed(encoding, &raw_bytes[done..end], newlines);
        let markers: String = (self.vt100_parser.callbacks().dropped.get(listed..))
            .unwrap_or_default()
            .iter()
            .filter(|dropped| self.mark_groups.contains(&dropped.group()))
            .map(crate::glyphs::marker)
            .collect();
        if !markers.is_empty() {
            self.vt100_parser.process(markers.as_bytes());
        }
        (end, !markers.is_empty())
    }

    /// `feed` for the bytes received from `offset` in `rx`, cut where a printable run starts:
    /// the cursor there is the cell its first char goes to, recorded with the run (MAX-256).
    /// After a run and only styles (colors), the next run starts where it ended: no cut needed
    fn feed_runs(
        &mut self,
        rx: &RxStream,
        encoding: TextEncoding,
        raw_bytes: &[u8],
        offset: u64,
        newlines: (bool, bool),
    ) {
        let tokens = self.dump.tokens(encoding, raw_bytes, offset);
        let (rows, cols) = self.get_vt100_size();
        let wide = u64::from(cols.max(1));
        let mut done = 0;
        // where the next char goes when known without asking vt100: (row, column, alternate)
        let mut next: Option<(u64, u64, bool)> = None;
        // nothing to note nor mark: no work on each token (MAX-253)
        let watching = self.drop_tokens || !self.mark_groups.is_empty();
        for token in &tokens {
            if watching {
                let listed = self.vt100_parser.callbacks().dropped.len();
                done = self.note_dropped(token, encoding, raw_bytes, offset, done, newlines);
                let marked;
                (done, marked) =
                    self.mark_token(token, encoding, raw_bytes, offset, done, newlines, listed);
                // a marker took a cell: where the next run starts is vt100's to say
                if marked {
                    next = None;
                }
            }
            match token.kind {
                Kind::Text => {}
                Kind::Sequence(Effect::Style) => continue,
                _ => {
                    next = None;
                    continue;
                }
            }
            let (row, col, alternate) = match next {
                Some(at) => at,
                None => {
                    // a run can start in an earlier read: its bytes there are fed already
                    let start = token.start.saturating_sub(offset) as usize;
                    self.feed(encoding, &raw_bytes[done..start], newlines);
                    done = start;
                    // a broken char before the run, still held back, is drawn first; held
                    // bytes of a run that started in an earlier read are its first char
                    if token.start >= offset {
                        let broken = self.invalid_bytes.flush();
                        if !broken.is_empty() {
                            self.vt100_parser.process(&broken);
                        }
                    }
                    self.cursor_cell()
                }
            };
            let run = Run {
                start: token.start,
                end: token.end,
                row,
                col: col as u16,
                alternate,
            };
            let cells = self.dump.record(rx, run, encoding, cols);
            // past the row's end the next char wraps, as vt100 places it; the cursor waits past
            // the last cell when a row is just full
            let (mut row, mut col) = (row, col + u64::from(cells));
            while col > wide {
                row += 1;
                col -= wide;
            }
            // the alternate screen scrolls its grid rows: past its bottom, ask vt100
            let fits = !alternate || row < u64::from(rows);
            next = fits.then_some((row, col, alternate));
        }
        self.feed(encoding, &raw_bytes[done..], newlines);
    }

    /// The cursor as a run's first cell: an absolute row on the main screen (rows evicted so far,
    /// the history's rows, the cursor's), a grid row on the alternate one
    fn cursor_cell(&self) -> (u64, u64, bool) {
        let screen = self.vt100_parser.screen();
        match self.vt100_parser.callbacks().cursor_cell(screen) {
            Some((row, col)) => (row, u64::from(col), false),
            None => {
                let (row, col) = screen.cursor_position();
                (u64::from(row), u64::from(col), true)
            }
        }
    }

    /// The absolute number of world line 0, the oldest row kept on the main screen (MAX-290):
    /// every row before it, evicted from the scrollback or cleared. A row's number is this plus
    /// its world line: scrolling doesn't change it, and it is never given twice
    pub fn first_row(&self) -> u64 {
        self.vt100_parser.callbacks().rows_gone
    }

    /// The numbers of the rows kept that scrolled into the scrollback (MAX-290): final, unlike
    /// the screen's below them, which the device can still rewrite (`live_screen`). On the
    /// alternate screen, the main scrollback as last counted
    pub fn rows_kept(&self) -> Range<u64> {
        let first = self.first_row();
        first..first + self.max_content_scrollback as u64
    }

    /// The rows of `numbers` that scrolled into the scrollback and are kept (MAX-290): each with
    /// its text (its colors as escapes when `styled`) and whether it wraps into the next. None
    /// on the alternate screen: vt100 doesn't read the main scrollback under it
    pub fn scrolled_rows(&mut self, numbers: Range<u64>, styled: bool) -> Vec<ScrolledRow> {
        if self.vt100_screen().alternate_screen() {
            return Vec::new();
        }
        let kept = self.rows_kept();
        let first = kept.start;
        let numbers = numbers.start.max(kept.start)..numbers.end.min(kept.end);
        let sb = self.max_content_scrollback;
        let read = |screen: &vt100::Screen, view_row: usize| {
            let text = if styled {
                screen.rows_formatted(0, WHOLE_ROW).nth(view_row)
            } else {
                (screen.rows(0, WHOLE_ROW).nth(view_row)).map(|text| text.trim_end().to_string())
            };
            let wrapped = screen.row_wrapped(view_row as u16);
            (shown_string(text.unwrap_or_default()), wrapped)
        };
        (numbers.filter_map(|number| {
            let world_row = usize::try_from(number - first).ok()?;
            let (text, wrapped) = with_world_row(&mut self.vt100_parser, sb, world_row, read)?;
            Some(ScrolledRow {
                number,
                text,
                wrapped,
            })
        }))
        .collect()
    }

    /// The cell a world position is, as the writes count rows (MAX-256): on the alternate
    /// screen a grid row, else an absolute row
    fn cell_at(&self, line_idx: usize, col: usize) -> Cell {
        let alternate = self.vt100_screen().alternate_screen();
        let row = if alternate {
            line_idx.saturating_sub(self.max_content_scrollback) as u64
        } else {
            self.vt100_parser.callbacks().rows_gone + line_idx as u64
        };
        Cell {
            row,
            col: col.min(usize::from(u16::MAX)) as u16,
            alternate,
        }
    }

    /// A cell's world position, none when it isn't kept or its screen isn't shown
    fn line_of(&self, cell: Cell) -> Option<(usize, usize)> {
        let alternate = self.vt100_screen().alternate_screen();
        let rows = self.get_vt100_size().0 as usize;
        let line = if cell.alternate {
            let row = usize::try_from(cell.row).ok().filter(|&row| row < rows)?;
            self.max_content_scrollback + row
        } else {
            let rows_gone = self.vt100_parser.callbacks().rows_gone;
            let line = usize::try_from(cell.row.checked_sub(rows_gone)?).ok()?;
            (line < self.max_content_scrollback + rows).then_some(line)?
        };
        (alternate == cell.alternate).then_some((line, usize::from(cell.col)))
    }

    /// Whether a cell still shows the char a write put there: an erase, a scroll region or an
    /// insert moves or removes it without telling (MAX-256)
    fn still_shows(&mut self, write: &Write) -> bool {
        let Some((line, col)) = self.line_of(write.cell) else {
            return false;
        };
        self.shows_on_line(line, &[(col, write.ch)])[0]
    }

    /// `still_shows` for chars on one world line, `(column, char)` each: the line read once
    fn shows_on_line(&mut self, line: usize, chars: &[(usize, char)]) -> Vec<bool> {
        let sb = self.max_content_scrollback;
        with_world_row(&mut self.vt100_parser, sb, line, |screen, view_row| {
            (chars.iter())
                .map(|&(col, ch)| {
                    // a `�` received shows as its stand-in (MAX-249)
                    let cell = screen.cell(view_row as u16, col as u16);
                    cell.is_some_and(|cell| invalid_bytes::shown(cell.contents()).starts_with(ch))
                })
                .collect()
        })
        .unwrap_or_else(|| vec![false; chars.len()])
    }

    /// The bytes making the screen copy selection (MAX-256), in byte order: of each selected
    /// cell, the bytes of the char it shows now (none for a cell showing no traced char), joined
    /// across the gaps that draw nothing (escape sequences, colors, line ends) but not across
    /// bytes that drew other text. Empty off copy mode, in the dump, without a selection
    pub fn selection_bytes(&mut self, rx: &RxStream, encoding: TextEncoding) -> Vec<Range<u64>> {
        let state = &self.copy_state;
        if !state.active || state.side != CopySide::Text {
            return Vec::new();
        }
        let Some((start, end)) = state.normalized_selection() else {
            return Vec::new();
        };
        let at = (
            (start.line_idx, start.char_idx),
            (end.line_idx, end.char_idx),
            rx.end(),
        );
        if let Some(found) = self.mirror_bytes.as_ref().filter(|found| found.at == at) {
            return found.bytes.clone();
        }
        let (first, last) = (
            self.cell_at(start.line_idx, 0),
            self.cell_at(end.line_idx, 0),
        );
        let rows = first.row..=last.row;
        let writes = (self.dump).newest_writes_on(rx, rows, first.alternate, encoding);
        let mut pieces = Vec::new();
        for line in start.line_idx..=end.line_idx {
            let row = self.cell_at(line, 0).row;
            // a whole line ends at its last write: a history row can be wider than the grid
            // (MAX-282)
            let row_end = (writes.keys())
                .filter(|&&(at, _)| at == row)
                .map(|&(_, col)| usize::from(col))
                .max();
            let Some(row_end) = row_end else {
                continue;
            };
            let from = if line == start.line_idx {
                start.char_idx
            } else {
                0
            };
            let to = if line == end.line_idx {
                end.char_idx.min(row_end)
            } else {
                row_end
            };
            let found: Vec<&Write> = (from..=to)
                .filter_map(|col| writes.get(&(row, col as u16)))
                .collect();
            let chars: Vec<_> = (found.iter())
                .map(|write| (usize::from(write.cell.col), write.ch))
                .collect();
            let shown = self.shows_on_line(line, &chars);
            let still_shown = found.iter().zip(shown).filter(|&(_, shown)| shown);
            pieces.extend(still_shown.map(|(write, _)| write.bytes.clone()));
        }
        pieces.sort_by_key(|piece| piece.start);
        let mut bytes: Vec<Range<u64>> = Vec::new();
        for piece in pieces {
            match bytes.last_mut() {
                Some(last)
                    if piece.start <= last.end || !self.dump.draws_in(last.end..piece.start) =>
                {
                    last.end = last.end.max(piece.end);
                }
                _ => bytes.push(piece),
            }
        }
        self.mirror_bytes = Some(MirrorBytes {
            at,
            bytes: bytes.clone(),
        });
        bytes
    }

    /// The cells the dump copy selection's bytes drew (MAX-256), on the world `lines` given
    /// (the ones shown), each with whether it still shows its char (else written over). Empty
    /// off copy mode, on the screen, without a selection
    pub fn selection_cells(
        &mut self,
        rx: &RxStream,
        encoding: TextEncoding,
        lines: Range<usize>,
    ) -> Vec<((usize, usize), bool)> {
        let Some(copy) = self.dump_copy() else {
            return Vec::new();
        };
        let Some(selected) = copy.selection(&self.dump.bounds(rx)) else {
            return Vec::new();
        };
        let at = (selected.clone(), rx.end(), lines.clone());
        if let Some(found) = self.mirror_cells.as_ref().filter(|found| found.at == at) {
            return found.cells.clone();
        }
        let mut by_line: std::collections::BTreeMap<usize, Vec<(usize, char)>> =
            std::collections::BTreeMap::new();
        for write in self.dump.written_in(rx, selected, encoding) {
            if let Some((line, col)) = self.line_of(write.cell)
                && lines.contains(&line)
            {
                by_line.entry(line).or_default().push((col, write.ch));
            }
        }
        let mut cells = Vec::new();
        for (line, chars) in by_line {
            let shown = self.shows_on_line(line, &chars);
            cells.extend((chars.iter().zip(shown)).map(|(&(col, _), shown)| ((line, col), shown)));
        }
        self.mirror_cells = Some(MirrorCells {
            at,
            cells: cells.clone(),
        });
        cells
    }

    /// The bytes behind a world position (MAX-256): the write it shows now, then the earlier
    /// writes there, newest first, `max` in all. None when the newest write recorded there isn't
    /// what it shows (moved by a scroll region, erased): no bytes rather than wrong ones
    pub fn writes_at(
        &mut self,
        rx: &RxStream,
        line_idx: usize,
        col: usize,
        encoding: TextEncoding,
        max: usize,
    ) -> Option<Vec<Write>> {
        let cell = self.cell_at(line_idx, col);
        let writes = self.dump.writes_to(rx, cell, encoding, max);
        let shown = writes.first()?;
        self.still_shows(&shown.clone()).then_some(writes)
    }

    /// The bytes behind the screen copy cursor (MAX-256), newest first: the write it shows,
    /// then the earlier ones on its cell, `OLD_GHOSTS` at most; none off copy mode, in the
    /// dump, or when the cell shows no write traced. And whether the cursor moved since the
    /// last call: the dump follows it then, to the bytes it shows (copy mode only, new bytes
    /// don't move it)
    pub fn trace_ghosts(
        &mut self,
        rx: &RxStream,
        encoding: TextEncoding,
    ) -> (Vec<Range<u64>>, bool) {
        let state = &self.copy_state;
        if !state.active || state.side != CopySide::Text {
            return (Vec::new(), false);
        }
        let (line, col) = (state.cursor.line_idx, state.cursor.char_idx);
        let key = (line, col, rx.end());
        let ghosts = match &self.trace_ghosts {
            Some(found) if found.at == key => found.bytes.clone(),
            _ => {
                let writes = self.writes_at(rx, line, col, encoding, 1 + OLD_GHOSTS);
                let bytes: Vec<_> = writes.into_iter().flatten().map(|w| w.bytes).collect();
                self.trace_ghosts = Some(Ghosts {
                    at: key,
                    bytes: bytes.clone(),
                });
                bytes
            }
        };
        let moved = self.trace_followed != Some((line, col));
        self.trace_followed = Some((line, col));
        if moved && let Some(shown) = ghosts.first() {
            self.dump.keep_in_middle(rx, shown.start);
        }
        (ghosts, moved)
    }

    /// The cell the dump copy cursor's byte drew (MAX-256), as a world position, and whether it
    /// still shows that byte's char (else written over); none off copy mode, on the screen's
    /// side, for a byte that draws nothing or a cell no longer kept. When the dump cursor moved
    /// since the last call, the screen follows it to that cell (copy mode only)
    pub fn trace_cell(
        &mut self,
        rx: &RxStream,
        encoding: TextEncoding,
    ) -> Option<((usize, usize), bool)> {
        let offset = self.dump_copy()?.cursor;
        let key = (offset, rx.end());
        let cell = match &self.trace_cell {
            Some(found) if found.at == key => found.cell,
            _ => {
                let cell = self.written_at(rx, offset, encoding);
                self.trace_cell = Some(TraceCell { at: key, cell });
                cell
            }
        };
        if self.trace_followed_byte != Some(offset) {
            self.trace_followed_byte = Some(offset);
            if let Some(((line, col), _)) = cell {
                // kept in the middle half of the rows shown, else centered, as the dump does;
                // the pan as for the copy cursor
                let (top, bottom) = self.visible_lines();
                let margin = (bottom - top + 1) / 4;
                if !(top + margin..=bottom - margin).contains(&line) {
                    self.scroll_to_target_line(line, self.scroller.view_height);
                }
                self.reveal_at(line, col, Reveal::Edge);
            }
        }
        cell
    }

    /// The link `gx` asked for since the last call (MAX-277): `Some(None)` when the copy
    /// cursor wasn't on one
    pub fn take_link_asked(&mut self) -> Option<Option<String>> {
        self.link_asked.take()
    }

    /// The URI of the link shown at a world position (MAX-277), none when no live link's text
    /// is there
    pub fn link_at(&self, line_idx: usize, col: usize) -> Option<String> {
        let top_line = self
            .max_content_scrollback
            .saturating_sub(self.vt100_screen().scrollback());
        let row = u16::try_from(line_idx.checked_sub(top_line)?).ok()?;
        let col = u16::try_from(col).ok()?;
        let shown = self.shown_links();
        let (link, _) = shown.into_iter().find(|(_, cells)| {
            (cells.iter()).any(|(at, cols)| *at == row && cols.contains(&col))
        })?;
        Some(link.uri.clone())
    }

    /// Why the last `Y` on the screen copied the screen's rebuilt bytes, not the ones received
    /// (MAX-256), once
    pub fn take_untraced_yank(&mut self) -> Option<UntracedYank> {
        self.untraced_yank.take()
    }

    /// Where byte `offset` drew (MAX-256): its world position and whether it still shows there.
    /// None for a byte that draws nothing, or a cell no longer kept or on the screen not shown
    pub fn written_at(
        &mut self,
        rx: &RxStream,
        offset: u64,
        encoding: TextEncoding,
    ) -> Option<((usize, usize), bool)> {
        let write = self.dump.written(rx, offset, encoding)?;
        let at = self.line_of(write.cell)?;
        Some((at, self.still_shows(&write)))
    }

    /// The comments' rows on each main screen row (MAX-297), built again when the comments
    /// changed or `look` did (the hash of what draws them: width, bar, padding), drawn by
    /// `draw`: see `TermComments::update_rows`. Called by the render before anything lays the
    /// view out
    pub fn update_comment_rows(
        &mut self,
        rx: &RxStream,
        encoding: TextEncoding,
        comments: &Comments,
        look: (u64, bool),
        draw: impl Fn(&[&Comment]) -> Vec<(Line<'static>, u64)>,
    ) {
        let first_row = self.first_row();
        let trace = (&self.dump, rx, encoding);
        (self.term_comments).update_rows(trace, comments, first_row, look, draw);
    }

    /// The ids of the comments under world line `line` (MAX-297): the ones whose cell is on it,
    /// shown or hidden
    pub fn comments_on_line(
        &mut self,
        rx: &RxStream,
        encoding: TextEncoding,
        comments: &Comments,
        line: usize,
    ) -> Vec<u64> {
        let mut ids = Vec::new();
        for comment in comments.iter() {
            let cell = self.term_comments.cell(&self.dump, rx, encoding, comment);
            if cell.and_then(|cell| self.line_of(cell)).map(|(at, _)| at) == Some(line) {
                ids.push(comment.id);
            }
        }
        ids
    }

    /// The numbers of the main screen's rows kept (MAX-304): the scrolled ones (`rows_kept`),
    /// then the screen's, numbered on from them
    pub fn rows_shown(&self) -> Range<u64> {
        let kept = self.rows_kept();
        kept.start..kept.end + u64::from(self.get_vt100_size().0)
    }

    /// The last byte that drew on row `row`, numbered as `rows_shown` (MAX-304): what a
    /// comment on that row is anchored on. None for a row the trace doesn't have
    pub fn last_byte_on_row(&self, rx: &RxStream, encoding: TextEncoding, row: u64) -> Option<u64> {
        self.dump.last_byte_on_row(rx, row, encoding)
    }

    /// The row a comment shows under in terminal mode, numbered as `rows_shown` (MAX-304); none
    /// when terminal mode can't place it or its row is gone
    pub fn comment_row(
        &mut self,
        rx: &RxStream,
        encoding: TextEncoding,
        comment: &Comment,
    ) -> Option<u64> {
        let cell = self.term_comments.cell(&self.dump, rx, encoding, comment)?;
        (!cell.alternate && cell.row >= self.first_row()).then_some(cell.row)
    }

    /// The world line of each comment terminal mode can place (MAX-304), in the order of their
    /// bytes: the scrollbar's ticks. Main screen cells only, as the comment rows
    pub fn comment_lines<'c>(
        &mut self,
        rx: &RxStream,
        encoding: TextEncoding,
        comments: &'c Comments,
    ) -> Vec<(usize, &'c Comment)> {
        let mut lines = Vec::new();
        for comment in comments.iter() {
            let cell = self.term_comments.cell(&self.dump, rx, encoding, comment);
            if let Some((line, _)) = cell
                .filter(|cell| !cell.alternate)
                .and_then(|cell| self.line_of(cell))
            {
                lines.push((line, comment));
            }
        }
        lines
    }

    /// The comment rows under world line `line`, each with its comment's id (MAX-297)
    pub fn comment_rows_at(&self, line: usize) -> &[(Line<'static>, u64)] {
        self.term_comments.rows_at(self.first_row() + line as u64)
    }

    /// Where world line `line` is in the grid once vt100 is scrolled back so it shows: see the
    /// free `grid_window`, with this history's length
    pub fn grid_window(&self, line: usize) -> (usize, u16) {
        grid_window(self.max_content_scrollback, line)
    }

    /// vt100 scrolled back by `rows`, to draw the view's lines a run at a time (MAX-297): the
    /// render puts the scroll's back after
    pub fn set_grid_scrollback(&mut self, rows: usize) {
        self.vt100_parser.screen_mut().set_scrollback(rows);
    }

    /// Bytes to the emulator, received at `time` (none when it isn't known: the rows the cursor
    /// goes through get no time then, MAX-175)
    fn process_rx_at(
        &mut self,
        encoding: TextEncoding,
        raw_bytes: &[u8],
        time: Option<Timestamp>,
        feed: Feed,
    ) {
        self.scroller.on_rx_received();

        let started_on_main = !self.vt100_parser.screen().alternate_screen();
        let cursor_row_before = self.vt100_parser.screen().cursor_position().0 as usize;
        let view_before = self.scroll_count().anchor_of(self.scroller.offset_y);
        let lines_before = self.max_content_scrollback;

        match feed {
            Feed::Device {
                trace: Some((rx, offset)),
                add_cr,
                add_lf,
            } => self.feed_runs(rx, encoding, raw_bytes, offset, (add_cr, add_lf)),
            Feed::Device {
                trace: None,
                add_cr,
                add_lf,
            } => self.feed_noting_drops(encoding, raw_bytes, (add_cr, add_lf)),
            // maxicom's own bytes (an echo, a restore's resets) aren't the device's: what vt100
            // drops of them isn't listed (MAX-264)
            Feed::Own => {
                let listed = self.vt100_parser.callbacks().dropped.len();
                self.feed(encoding, raw_bytes, (false, false));
                self.vt100_parser.callbacks_mut().dropped.truncate(listed);
            }
        }
        let events = self.vt100_parser.callbacks_mut();
        let evicted = std::mem::take(&mut events.evicted);
        events.rows_gone += evicted as u64;
        self.search_text_changed(started_on_main, lines_before, evicted);
        self.update_live_bottom();
        self.content_cols = None;
        self.pan_reach = None;

        // the alternate screen has no scrollback and leaves the main one as it is: its rows are
        // synced once the remote is back on the main screen
        if self.vt100_parser.screen().alternate_screen() {
            return;
        }

        let scrollback_before = self.max_content_scrollback;
        self.refresh_max_scrollback();
        let scrollback = self.max_content_scrollback;
        let rows = self.get_vt100_size().0 as usize;
        let cursor_row = scrollback + self.vt100_parser.screen().cursor_position().0 as usize;

        let mut stamp_from = cursor_row;
        if started_on_main {
            // rows pushed into scrollback come in at the bottom, evicted ones leave at the top
            let pushed = (scrollback + evicted).saturating_sub(scrollback_before);
            self.row_timestamps
                .extend(std::iter::repeat_n(None, pushed));
            let evicted = evicted.min(self.row_timestamps.len());
            self.row_timestamps.drain(..evicted);
            self.rebase_line_refs(evicted);
            // the row the cursor started on moved up with the evicted rows
            stamp_from = (scrollback_before + cursor_row_before).saturating_sub(evicted);
        }
        // one slot per world row whatever happened above (back from the alternate screen, or a
        // case not tracked), so the range below can't go past the end
        self.row_timestamps.resize(scrollback + rows, None);

        // a view scrolled up stays on the rows it shows: its offset, counted from the live
        // view's last row, grows by the rows that came in below it (MAX-141). Copy mode holds
        // the live view too, so the selection doesn't move (MAX-193)
        let held = started_on_main && self.scroller.offset_y == 0 && self.copy_state.active;
        self.copy_held |= held;
        if started_on_main && (self.scroller.offset_y > 0 || held) {
            let view = view_before.after_eviction(evicted);
            self.scroller.offset_y = self.scroll_count().offset_of(view);
            self.reconcile_both_vertical_scroll();
        }

        // every row the cursor went through gets this chunk's time, if it has none yet
        let Some(time) = time else {
            return;
        };
        let last_slot = self.row_timestamps.len().saturating_sub(1);
        let first = stamp_from.min(cursor_row).min(last_slot);
        let last = stamp_from.max(cursor_row).min(last_slot);
        for slot in self.row_timestamps.range_mut(first..=last) {
            slot.get_or_insert(time);
        }
    }

    /// The view's size, and the grid's from it; `bar_rows` under the view, which the search bar
    /// takes, are still the grid's: the remote isn't resized, the view pans to the rows hidden
    /// (MAX-218)
    pub fn update_viewport(
        &mut self,
        viewport: ViewportSize,
        bar_rows: u16,
        dim_mode: TerminalDimensionMode,
        conf_rows: u16,
        conf_cols: u16,
    ) {
        self.scroller.update_view_size(viewport.cols, viewport.rows);

        let avail_h = viewport.rows as u16 + bar_rows;
        let avail_w = viewport.cols as u16;

        if avail_h > 0 && avail_w > 0 {
            let (cur_rows, cur_cols) = self.get_vt100_size();

            match dim_mode {
                TerminalDimensionMode::GrowOnly => {
                    let target_rows = cur_rows.max(avail_h);
                    let target_cols = cur_cols
                        .max(avail_w)
                        .max(self.pulled_back_cols(target_rows));
                    if (target_rows, target_cols) != (cur_rows, cur_cols) {
                        self.set_vt100_size(target_rows, target_cols);
                    }
                }
                TerminalDimensionMode::FixedCols => {
                    let target_rows = self.rows_to_keep(avail_h);
                    let target_cols = conf_cols;
                    if (target_rows, target_cols) != (cur_rows, cur_cols) {
                        self.set_vt100_size(target_rows, target_cols);
                    }
                }

                // vt100 resizes the main screen with the alternate one, and the main one can't
                // be measured while a full-screen program has the alternate one: the size
                // waits for the program to leave it (MAX-282)
                TerminalDimensionMode::Auto if self.vt100_parser.screen().alternate_screen() => {}
                // the configured size at least: lines readable in a narrow view, the size most
                // devices draw for (MAX-282). Its columns count the history's frame: in a window
                // of the configured width the screen is the view, no pan by a column
                TerminalDimensionMode::Auto => {
                    let min_cols = conf_cols.saturating_sub(viewport.frame_cols);
                    let target_rows = self.rows_to_keep(avail_h.max(conf_rows));
                    let target_cols = (self.cols_to_keep(avail_w.max(min_cols)))
                        .max(self.pulled_back_cols(target_rows));
                    if (target_rows, target_cols) != (cur_rows, cur_cols) {
                        self.set_vt100_size(target_rows, target_cols);
                    }
                }

                // `auto` without the rows pulled back from the scrollback: they are cut
                TerminalDimensionMode::MatchView => {
                    let target_rows = self.rows_to_keep(avail_h);
                    let target_cols = self.cols_to_keep(avail_w);
                    if (target_rows, target_cols) != (cur_rows, cur_cols) {
                        self.set_vt100_size(target_rows, target_cols);
                    }
                }

                TerminalDimensionMode::Fixed => {
                    if (conf_rows, conf_cols) != (cur_rows, cur_cols) {
                        self.set_vt100_size(conf_rows, conf_cols);
                    }
                }
            }
        }

        self.restore_separator_on_top();
        if std::mem::take(&mut self.end_in_view) {
            self.scroll_to_restored_end();
        }
        self.reconcile_both_vertical_scroll();
        // from the rows shown once the vertical scroll is set
        self.clamp_pan_x(viewport.cols);
    }

    /// Once the grid has the view's size after a restore: the separator back on the top row if
    /// growing the grid pulled rows down from the scrollback, the lines after it under it
    /// (MAX-176)
    fn restore_separator_on_top(&mut self) {
        let Some(world_row) = self.restored_separator.take() else {
            return;
        };
        let Some(row) = world_row.checked_sub(self.max_content_scrollback) else {
            return;
        };
        let cursor_row = self.vt100_parser.screen().cursor_position().0;
        self.push_rows_up((row as u16).min(cursor_row));
    }

    /// A loaded group's end in view: its last separator as the view's last row, not the empty
    /// screen under it. Done again once the grid takes the view's size (MAX-202, MAX-221)
    pub fn show_restored_end(&mut self) {
        self.scroll_to_restored_end();
        self.end_in_view = true;
    }

    /// The separator `end_restore` wrote ends on the row above the cursor's, which every
    /// resize moves with it
    fn scroll_to_restored_end(&mut self) {
        let cursor_row = self.vt100_parser.screen().cursor_position().0;
        let separator = self.max_content_scrollback + usize::from(cursor_row.saturating_sub(1));
        self.scroll_to_bottom_line(separator);
    }

    /// The world row of the line above the last restore separator: a hit replay's hit
    /// (MAX-221)
    pub fn line_above_separator(&self) -> Option<usize> {
        self.last_separator?.checked_sub(1)
    }

    /// The `clear` command, like a shell's but the history kept: the rows above the cursor's go
    /// up into the scrollback, the cursor's row (a prompt) on top (MAX-176)
    pub fn clear_view(&mut self) {
        self.scroll_to_bottom();
        let cursor_row = self.vt100_parser.screen().cursor_position().0;
        self.push_rows_up(cursor_row);
    }

    /// `up` rows into the scrollback, line feeds on the bottom row pushing the screen up, the
    /// cursor going up with its row. Not on the alternate screen: it has no scrollback
    fn push_rows_up(&mut self, up: u16) {
        let screen = self.vt100_parser.screen();
        let (cursor_row, cursor_col) = screen.cursor_position();
        if up == 0 || screen.alternate_screen() {
            return;
        }
        let rows = self.get_vt100_size().0;
        let cursor_time = self.cursor_row_time();
        let feeds = "\n".repeat(up as usize);
        let moves = format!(
            "\x1b[{rows};1H{feeds}\x1b[{};{}H",
            cursor_row - up + 1,
            cursor_col + 1
        );
        self.process_rx(TextEncoding::Utf8, moves.as_bytes());
        // the cursor didn't go through a row: its own keeps the time it had
        let slot =
            self.max_content_scrollback + self.vt100_parser.screen().cursor_position().0 as usize;
        if let Some(time) = self.row_timestamps.get_mut(slot) {
            *time = cursor_time;
        }
    }

    fn cursor_row_time(&self) -> Option<Timestamp> {
        let row = self.vt100_parser.screen().cursor_position().0 as usize;
        self.get_timeline_timestamp(self.max_content_scrollback + row)
    }

    pub fn row_has_content(&self, row: u16) -> bool {
        grid_row_has_content(self.vt100_parser.screen(), row)
    }

    /// Whether each of world lines `lines` holds a char, as `row_has_content` tells (MAX-297)
    pub fn lines_with_content(&mut self, lines: Range<usize>) -> Vec<bool> {
        let mut found = Vec::with_capacity(lines.len());
        self.read_windows(lines, |screen, first, count| {
            let rows = first..first + count as u16;
            found.extend(rows.map(|row| grid_row_has_content(screen, row)));
        });
        found
    }

    /// The text of world lines `lines`, as vt100's row text has it (MAX-297)
    pub fn line_texts(&mut self, lines: Range<usize>) -> Vec<String> {
        let mut texts = Vec::with_capacity(lines.len());
        self.read_windows(lines, |screen, first, count| {
            let rows = screen.rows(0, WHOLE_ROW).skip(usize::from(first));
            texts.extend(rows.take(count).map(shown_string));
        });
        texts
    }

    /// Reads world lines `lines` a grid at a time (MAX-297): vt100 scrolled back so the next
    /// ones are in its grid, `read` given the screen, their first grid row and how many there
    /// are; vt100's scroll put back after
    fn read_windows(
        &mut self,
        lines: Range<usize>,
        mut read: impl FnMut(&vt100::Screen, u16, usize),
    ) {
        let kept = self.vt100_parser.screen().scrollback();
        let grid_rows = self.get_vt100_size().0 as usize;
        let mut line = lines.start;
        while line < lines.end.min(self.world_lines()) {
            let (scrollback, first) = self.grid_window(line);
            self.set_grid_scrollback(scrollback);
            let count = (lines.end - line).min(grid_rows - usize::from(first));
            read(self.vt100_parser.screen(), first, count);
            line += count;
        }
        self.set_grid_scrollback(kept);
    }

    fn rebase_line_refs(&mut self, evicted: usize) {
        if evicted == 0 {
            return;
        }
        self.search_state.rebase_after_eviction(evicted);
        self.copy_state.rebase_after_eviction(evicted);
        self.restored_separator = self
            .restored_separator
            .and_then(|row| row.checked_sub(evicted));
        self.last_separator = (self.last_separator).and_then(|row| row.checked_sub(evicted));
        self.marks.rebase_after_eviction(evicted);
    }

    pub fn total_timeline_len(&self) -> usize {
        self.row_timestamps.len()
    }

    pub fn get_timeline_timestamp(&self, global_idx: usize) -> Option<Timestamp> {
        self.row_timestamps.get(global_idx).copied().flatten()
    }

    pub fn clear_history(&mut self) {
        let (rows, cols) = self.get_vt100_size();

        // what the device set stays: the collecting, its titles; the rows gone keep counting,
        // the cleared ones with them (the scrollback's and the screen's), so the absolute rows
        // go on past every row they gave before (MAX-290)
        let old = std::mem::replace(
            &mut self.vt100_parser,
            new_parser(rows, cols, self.max_history_lines),
        );
        // the main screen's scrollback as last counted: the alternate screen has none of its own
        let cleared = self.max_content_scrollback + usize::from(rows);
        let old = old.callbacks();
        let events = self.vt100_parser.callbacks_mut();
        events.collect = old.collect;
        events.rows_gone = old.rows_gone + (old.evicted + cleared) as u64;
        events.title = old.title.clone();
        events.icon_name = old.icon_name.clone();
        self.row_timestamps = VecDeque::from(vec![None; rows as usize]);
        self.forget_search_text();
        self.restored_separator = None;
        self.end_in_view = false;
        self.last_separator = None;
        self.marks.clear();

        self.max_content_scrollback = 0;
        self.pan_offset_y = 0;
        self.live_bottom = 1;
        self.content_cols = None;
        self.pan_reach = None;

        self.scroller.scroll_to_bottom();
        self.scroller.max_scroll_y = 0;
        self.scroller.offset_x = 0;
        self.scroller.pan_right_explored = 0;
    }

    #[inline]
    pub fn marks(&self) -> &Marks {
        &self.marks
    }

    /// For a client's mark to keep its owner (MAX-286)
    pub fn marks_mut(&mut self) -> &mut Marks {
        &mut self.marks
    }

    /// Puts mark `letter` on the copy cursor's row in copy mode, on the terminal cursor's from
    /// the live view, else on the view's middle row; returns that world row, none when the
    /// letter isn't `a`..`z` (MAX-164)
    pub fn add_mark(&mut self, letter: char) -> Option<usize> {
        let row = if self.copy_state.active {
            self.copy_state.cursor.line_idx
        } else if self.scroller.offset_y == 0 {
            self.max_content_scrollback + self.vt100_screen().cursor_position().0 as usize
        } else {
            self.view_middle_row()
        };
        self.marks.set(letter, row).then_some(row)
    }

    /// Puts mark `letter` on the cursor's row, where the bytes are being received (MAX-220)
    pub fn mark_cursor_row(&mut self, letter: char) {
        let row = self.max_content_scrollback + self.vt100_screen().cursor_position().0 as usize;
        self.marks.set(letter, row);
    }

    /// Puts mark `letter` on world row `row`, none when there's no such row (MAX-164)
    pub fn add_mark_at(&mut self, letter: char, row: usize) -> Option<usize> {
        let exists = row < self.max_content_scrollback + self.get_vt100_size().0 as usize;
        (exists && self.marks.set(letter, row)).then_some(row)
    }

    pub fn remove_mark(&mut self, letter: char) -> Option<usize> {
        self.marks.remove(letter)
    }

    /// The marks as the popup lists them, by row: each row's time and its text with its
    /// styles' escape sequences, for the popup to show as Pretty does (MAX-164)
    pub fn mark_rows(&mut self) -> Vec<MarkRow> {
        let marks = self.marks.sorted();
        marks
            .into_iter()
            .map(|(letter, row)| {
                let text = read_vt100_world_line_formatted(
                    &mut self.vt100_parser,
                    self.max_content_scrollback,
                    row,
                );
                MarkRow {
                    letter,
                    line: row,
                    time: self.get_timeline_timestamp(row),
                    text: shown_string(text.unwrap_or_default()),
                    owner: self.marks.owner(letter).clone(),
                }
            })
            .collect()
    }

    /// Goes to mark `letter`'s row: the copy cursor moves to its start in copy mode, else the
    /// view is centered on it. None when the mark isn't set
    pub fn jump_to_mark(&mut self, letter: char) -> Option<usize> {
        let row = self.marks.get(letter)?;
        self.go_to_row(row);
        Some(row)
    }

    /// Goes to the closest mark below (`forward`) or above the copy cursor in copy mode, else
    /// the view's middle row; returns its letter, none when there's none that way
    pub fn jump_to_adjacent_mark(&mut self, forward: bool) -> Option<char> {
        let from = if self.copy_state.active {
            self.copy_state.cursor.line_idx
        } else {
            self.view_middle_row()
        };
        let (letter, row) = if forward {
            self.marks.next(from)
        } else {
            self.marks.prev(from)
        }?;
        self.go_to_row(row);
        Some(letter)
    }

    fn view_middle_row(&self) -> usize {
        let (top, bottom) = self.visible_lines();
        (top + bottom) / 2
    }

    /// Goes to world row `row` as a mark jump does: `scroll-to` too (MAX-219)
    pub fn go_to_row(&mut self, row: usize) {
        if self.copy_state.active {
            let cursor = &mut self.copy_state.cursor;
            cursor.line_idx = row;
            cursor.char_idx = 0;
            cursor.preferred_col = 0;
            cursor.byte_idx = 0;
            self.reveal_copy_cursor(Reveal::Center);
        } else {
            let (width, height) = (self.scroller.view_width, self.scroller.view_height);
            self.center_on_target_match(row, 0, width, height);
        }
    }

    #[inline]
    /// The links the device drew on the rows vt100 shows now (MAX-277), with their cells on
    /// them as (screen row, columns): the ones whose cells shown still show their text, char by
    /// char from the link's start (a wide char on two cells, wrapped to the next row when it
    /// doesn't fit, a line end to the next row's start). None on the alternate screen
    pub fn shown_links(&self) -> Vec<(&Hyperlink, LinkCells)> {
        let screen = self.vt100_screen();
        if screen.alternate_screen() {
            return Vec::new();
        }
        let (rows, cols) = self.get_vt100_size();
        let events = self.vt100_parser.callbacks();
        let top_line = self
            .max_content_scrollback
            .saturating_sub(screen.scrollback());
        let top = events.rows_gone + top_line as u64;
        let on_screen = |row: u64| {
            (row.checked_sub(top))
                .and_then(|row| u16::try_from(row).ok())
                .filter(|&row| row < rows)
        };
        let mut shown = Vec::new();
        for link in &events.links {
            if link.end.0 < top || link.start.0 >= top + u64::from(rows) {
                continue;
            }
            let (mut row, mut col) = link.start;
            let mut cells = LinkCells::new();
            let mut alive = true;
            for ch in link.text.chars() {
                if ch == '\n' {
                    (row, col) = (row + 1, 0);
                    continue;
                }
                let width = ch.width().unwrap_or(0) as u16;
                if width == 0 {
                    continue;
                }
                if col + width > cols {
                    (row, col) = (row + 1, 0);
                }
                if let Some(screen_row) = on_screen(row) {
                    let contents = screen.cell(screen_row, col).map(vt100::Cell::contents);
                    let first = contents.and_then(|contents| contents.chars().next());
                    if first.unwrap_or(' ') != ch {
                        alive = false;
                        break;
                    }
                    match cells.last_mut() {
                        Some((last, range)) if *last == screen_row && range.end == col => {
                            range.end = col + width;
                        }
                        _ => cells.push((screen_row, col..col + width)),
                    }
                }
                col += width;
            }
            if alive && !cells.is_empty() {
                shown.push((link, cells));
            }
        }
        shown
    }

    pub fn vt100_screen(&self) -> &vt100::Screen {
        self.vt100_parser.screen()
    }

    #[inline]
    pub fn pan_offset(&self) -> usize {
        self.scroller.offset_x
    }

    #[inline]
    pub fn pan_offset_x(&self) -> usize {
        self.scroller.offset_x
    }

    #[inline]
    pub fn pan_offset_y(&self) -> usize {
        self.pan_offset_y
    }

    #[inline]
    pub fn scrollback_offset(&self) -> usize {
        self.scroller.offset_y
    }

    /// The columns the pan reaches (MAX-282), at least `floor` (the view's width: only the
    /// columns past it make a pan): the widest content of the rows shown, a scrollback row kept
    /// from a wider grid included, and the remote's cursor when its row is shown. The grid's
    /// blank columns past them aren't panned to. Kept until the grid or the view changes
    fn pan_reach(&mut self, floor: usize) -> usize {
        let screen = self.vt100_parser.screen();
        let key = (
            screen.scrollback(),
            self.pan_offset_y,
            self.scroller.view_height,
            floor,
        );
        if let Some((at, reach)) = self.pan_reach
            && at == key
        {
            return reach;
        }
        let (grid_rows, grid_cols) = vt100_size(screen);
        let first = self.pan_offset_y.min(usize::from(grid_rows)) as u16;
        let shown = first..grid_rows.min(first.saturating_add(self.scroller.view_height as u16));
        let floor_col = u16::try_from(floor).unwrap_or(u16::MAX);
        let content = shown_content_end(screen, shown.clone(), grid_cols, floor_col);
        let (cursor_row, cursor_col) = screen.cursor_position();
        // scrolled back, the cursor's row is that many rows lower in the view; after the last
        // column (a wrap pending) it is past the grid
        let cursor = u16::try_from(usize::from(cursor_row) + screen.scrollback())
            .ok()
            .filter(|row| !screen.hide_cursor() && shown.contains(row))
            .map_or(0, |_| (cursor_col + 1).min(grid_cols));
        let reach = floor.max(usize::from(content.max(cursor)));
        self.pan_reach = Some((key, reach));
        reach
    }

    /// The columns a row without a cell there is drawn blank in: the grid's, and past it the
    /// content the pan reaches, a history row kept from a wider screen (MAX-282). Beyond, the
    /// outside of the screen
    pub fn blank_cols(&self) -> u16 {
        let grid_cols = self.get_vt100_size().1;
        if self.scroller.max_pan_x == 0 {
            return grid_cols;
        }
        let reach = self.scroller.view_width + self.scroller.max_pan_x;
        grid_cols.max(u16::try_from(reach).unwrap_or(u16::MAX))
    }

    fn clamp_pan_x(&mut self, visible_cols: usize) {
        let max_pan = self.pan_reach(visible_cols) - visible_cols;
        self.scroller.max_pan_x = max_pan;
        self.scroller.offset_x = self.scroller.offset_x.min(max_pan);
    }

    pub fn pan_to_right(&mut self, cols: usize, visible_cols: usize) {
        self.scroller.pan_right(cols);
        self.clamp_pan_x(visible_cols);
    }

    pub fn pan_to_left(&mut self, cols: usize, visible_cols: usize) {
        self.scroller.pan_left(cols);
        self.clamp_pan_x(visible_cols);
    }

    pub fn can_pan_right(&self) -> Option<(usize, usize)> {
        self.scroller.can_pan_right()
    }

    pub fn can_pan_left(&self) -> Option<usize> {
        self.scroller.can_pan_left()
    }

    /// Updates `live_bottom` from the screen as the remote left it, whatever the view is
    /// scrolled to HACK: move scrollback to get line number then reset it
    fn update_live_bottom(&mut self) {
        let scrolled = self.vt100_parser.screen().scrollback();
        self.vt100_parser.screen_mut().set_scrollback(0);
        let rows = self.get_vt100_size().0;
        let cursor = self.vt100_parser.screen().cursor_position().0;
        let last = (cursor + 1..rows)
            .rev()
            .find(|&row| self.row_has_content(row))
            .unwrap_or(cursor);
        self.live_bottom = last as usize + 1;
        self.vt100_parser.screen_mut().set_scrollback(scrolled);
    }

    /// The rows a view of `rows` can shrink the grid to without losing any: vt100 drops the rows
    /// below the cursor first, so never fewer than the content there; the rows above the cursor
    /// go to scrollback. The grid shrinks the rest of the way once that content is gone (MAX-140)
    fn rows_to_keep(&self, rows: u16) -> u16 {
        let cursor = self.vt100_parser.screen().cursor_position().0 as usize;
        if self.live_bottom > cursor + 1 {
            rows.max(self.live_bottom as u16)
        } else {
            rows
        }
    }

    /// The columns a view of `cols` can shrink the grid to without losing any: vt100 cuts every
    /// row at the new width, so never fewer than the rightmost cell with content; the pan shows
    /// the rest (MAX-140) HACK: use scroll back then reset to get line number
    fn cols_to_keep(&mut self, cols: u16) -> u16 {
        let (rows, grid_cols) = self.get_vt100_size();
        if cols >= grid_cols {
            return cols;
        }
        if self.content_cols.is_none() {
            // the grid as the remote left it, whatever the view is scrolled to
            let scrolled = self.vt100_parser.screen().scrollback();
            self.vt100_parser.screen_mut().set_scrollback(0);
            let screen = self.vt100_parser.screen();
            let widest = (0..rows)
                .filter_map(|row| {
                    (0..grid_cols)
                        .rev()
                        .find(|&col| screen.cell(row, col).is_some_and(|c| c.has_contents()))
                })
                .max()
                .map_or(0, |col| col + 1);
            self.content_cols = Some(widest);
            self.vt100_parser.screen_mut().set_scrollback(scrolled);
        }
        cols.max(self.content_cols.unwrap_or(0))
    }

    /// The columns a grid of `rows` needs for the scrollback rows it pulls back on screen, up to
    /// their last cell with text (0 when it isn't taller): vt100 pulls the last ones back when
    /// the grid grows taller and cuts them to the grid's width (MAX-282). Only on the frames
    /// the grid grows taller
    fn pulled_back_cols(&mut self, rows: u16) -> u16 {
        let (grid_rows, grid_cols) = self.get_vt100_size();
        let screen = self.vt100_parser.screen();
        let pulled = usize::from(rows.saturating_sub(grid_rows)).min(self.max_content_scrollback);
        if pulled == 0 || screen.alternate_screen() {
            return 0;
        }
        // scrolled back by `pulled` rows, the view's top rows are the ones pulled back
        let scrolled = screen.scrollback();
        self.vt100_parser.screen_mut().set_scrollback(pulled);
        let screen = self.vt100_parser.screen();
        let cols = shown_content_end(screen, 0..pulled as u16, grid_cols, 0);
        self.vt100_parser.screen_mut().set_scrollback(scrolled);
        cols
    }

    /// The grid rows the live view ends at: down to the cursor or the lowest row with content,
    /// and at least the view's height. The rows below are blank, so a grid taller than the view
    /// (`grow_only` after the window shrank) shows the cursor, not its blank bottom (MAX-140)
    fn live_rows(&self) -> usize {
        let grid_rows = self.get_vt100_size().0 as usize;
        self.live_bottom
            .max(self.scroller.view_height)
            .min(grid_rows)
    }

    pub fn max_screen_pan_y(&self) -> usize {
        self.live_rows().saturating_sub(self.scroller.view_height)
    }

    /// The scroll up to the top of the history. Without comment rows, the grid's own: its pan
    /// and its history. With them, the offset of the last view up (`ScrollCount::last_offset`),
    /// at least 1, the first step up, which shows the comments even when everything fits
    pub fn max_vertical_scroll(&self) -> usize {
        match self.comment_counts() {
            Some(counts) => {
                let (rows, lines) = (self.view_rows(), self.world_lines());
                let top_view_bottom = TermLayout::bottom_for_top(0, rows, lines, counts);
                self.scroll_count().last_offset(top_view_bottom).max(1)
            }
            None => self.max_grid_scroll(),
        }
    }

    /// How the scroll is counted now (MAX-303): by views while comment rows exist on the main
    /// screen, filled from the top while the blank rows under the content give room, then
    /// ending on the content's last line (MAX-297, blank rows first); by the grid's rows
    /// otherwise
    fn scroll_count(&self) -> ScrollCount {
        match self.comment_counts() {
            Some(counts) => {
                // the live view's first line: the grid's rows down to its last, as many as
                // the view shows
                let top = self.live_total().saturating_sub(self.view_rows());
                let floor = self.content_floor();
                ScrollCount::Content {
                    top,
                    floor,
                    steps: TermLayout::top_steps(top, floor, self.view_rows(), counts),
                    copy: self.copy_state.active,
                }
            }
            None => self.grid_count(),
        }
    }

    /// The last line of the grid's view showing the view `anchor` names: the view's own last
    /// line, or for a view filled from the top, its first line and the view's rows under it
    /// (the lines a view filled from the top shows are always among those)
    fn grid_bottom(&self, anchor: ViewAnchor) -> usize {
        match anchor {
            ViewAnchor::Top(line) => line + self.view_rows().saturating_sub(1),
            ViewAnchor::Bottom(line) => line,
        }
    }

    /// The grid's counting, whatever the comments: `reconcile_both_vertical_scroll` uses it to
    /// turn the view's bottom line into the scroll vt100 understands
    fn grid_count(&self) -> ScrollCount {
        ScrollCount::Grid {
            total: self.live_total(),
        }
    }

    /// The world lines down to the live view's last row: the history kept, then the grid's
    /// rows down to the cursor or the last content, at least the view's height (`live_rows`)
    fn live_total(&self) -> usize {
        self.max_content_scrollback + self.live_rows()
    }

    /// The last world line with content or the cursor (MAX-297): the blank grid rows under it
    /// never had any, the copy cursor stops above them too
    fn content_floor(&self) -> usize {
        let rows = self.get_vt100_size().0 as usize;
        (self.max_content_scrollback + self.live_bottom.min(rows)).saturating_sub(1)
    }

    /// The scroll the grid takes: its pan, and the history on the main screen
    fn max_grid_scroll(&self) -> usize {
        let max_pan_y = self.max_screen_pan_y();
        if self.vt100_parser.screen().alternate_screen() {
            max_pan_y
        } else {
            max_pan_y + self.max_content_scrollback
        }
    }

    // for 2D terminal mode the metrics and clamping is handled within the emulator
    pub fn reconcile_both_vertical_scroll(&mut self) {
        let max_pan_y = self.max_screen_pan_y();
        let max_total = self.max_vertical_scroll();

        self.scroller.max_scroll_y = max_total;
        self.scroller.clamp();

        // vt100 only knows the grid's counting. While comment rows are laid out, the offset
        // counts views: the view it names is turned into the grid offset whose window holds
        // its lines, so what reads vt100's scroll (links, the plain drawing path) reads about
        // the lines shown (MAX-297, MAX-303)
        let offset = match self.laid_counts() {
            Some(_) => {
                let view = self.scroll_count().anchor_of(self.scroller.offset_y);
                let bottom = ViewAnchor::Bottom(self.grid_bottom(view));
                (self.grid_count().offset_of(bottom)).min(self.max_grid_scroll())
            }
            None => self.scroller.offset_y,
        };
        let (y_offset, vt_scrollback) = if offset <= max_pan_y {
            // In the active screen: pan from bottom to top
            let y = max_pan_y - offset;
            (y as u16, 0)
        } else {
            // Past the active screen: camera is at top (y=0), vt100 scrolls history
            let history_offset = offset - max_pan_y;
            (0, history_offset.min(self.max_content_scrollback))
        };

        self.pan_offset_y = y_offset as usize;
        self.vt100_parser.screen_mut().set_scrollback(vt_scrollback);

        // the screen scrolled back down to live: the dump goes back live with it
        let scrolled = self.scroller.offset_y > 0;
        if self.screen_scrolled && !scrolled {
            self.dump_back_live();
        }
        self.screen_scrolled = scrolled;
    }

    /// The dump back to its live end, as the screen goes live (MAX-256); not while copy mode's
    /// cursor is in it, which the screen follows
    fn dump_back_live(&mut self) {
        if self.dump_copy().is_none() {
            self.dump.follow();
        }
    }

    pub fn scroll_up(&mut self, lines: usize) {
        self.scroller.max_scroll_y = self.max_vertical_scroll();
        self.scroller.scroll_up(lines);
        self.reconcile_both_vertical_scroll();
    }

    pub fn scroll_down(&mut self, lines: usize) {
        self.scroller.max_scroll_y = self.max_vertical_scroll();
        self.scroller.scroll_down(lines);
        self.reconcile_both_vertical_scroll();
    }

    /// A page up: the lines shown but one, so the top one ends at the bottom
    pub fn scroll_up_page(&mut self) {
        self.scroll_up(self.page_rows());
    }

    pub fn scroll_down_page(&mut self) {
        self.scroll_down(self.page_rows());
    }

    /// The lines a page scrolls: the view's rows but one, or with comment rows the world lines
    /// shown but one (MAX-297)
    fn page_rows(&self) -> usize {
        let rows = match self.laid_counts() {
            Some(_) => self.layout().device_rows(),
            None => self.scroller.view_height,
        };
        rows.saturating_sub(1)
    }

    /// The screen back live (a key typed, a paste, `Shift-End`...): the dump too
    pub fn scroll_to_bottom(&mut self) {
        self.scroller.scroll_to_bottom();
        self.reconcile_both_vertical_scroll();
        self.dump_back_live();
    }

    /// To `rows` above the live view (MAX-142)
    pub fn scroll_to_row(&mut self, rows: usize) {
        self.scroller.max_scroll_y = self.max_vertical_scroll();
        self.scroller.scroll_to(rows);
        self.reconcile_both_vertical_scroll();
    }

    pub fn scroll_to_top(&mut self) {
        self.scroller.max_scroll_y = self.max_vertical_scroll();
        self.scroller.scroll_to_top();
        self.reconcile_both_vertical_scroll();
    }

    pub fn scroll_to_target_line(&mut self, target_line_idx: usize, view_height: usize) {
        self.scroll_to_bottom_line(self.bottom_for_middle(target_line_idx, view_height));
    }

    /// The bottom line of the view centered on world line `line`: `h / 2` rows above it, the
    /// comment rows between counted (MAX-297)
    fn bottom_for_middle(&self, line: usize, view_height: usize) -> usize {
        match self.comment_counts() {
            Some(counts) => {
                let shown = (self.get_vt100_size().0 as usize).min(view_height);
                TermLayout::bottom_for_middle(line, shown, self.world_lines(), counts)
            }
            None => line + self.rows_below_middle(view_height),
        }
    }

    /// The bottom line of the view whose first world line is `top` (MAX-297)
    fn bottom_for_top(&self, top: usize) -> usize {
        match self.comment_counts() {
            Some(counts) => {
                TermLayout::bottom_for_top(top, self.view_rows(), self.world_lines(), counts)
            }
            None => top + self.view_rows().saturating_sub(1),
        }
    }

    /// The rows under a centered line: `h / 2` above it, as line mode centers, so an even
    /// view puts it on the lower of its two middle rows (MAX-218)
    fn rows_below_middle(&self, view_height: usize) -> usize {
        let shown = (self.get_vt100_size().0 as usize).min(view_height);
        shown.saturating_sub(1) - shown / 2
    }

    /// Scrolls so the view's last world line is `line_idx` (clamped), with its comment rows
    /// under it
    fn scroll_to_bottom_line(&mut self, line_idx: usize) {
        if self.live_total() == 0 {
            return;
        }
        let target_offset = self.scroll_count().offset_of(ViewAnchor::Bottom(line_idx));

        self.scroller.max_scroll_y = self.max_vertical_scroll();
        self.scroller.scroll_to(target_offset);
        self.reconcile_both_vertical_scroll();
    }

    pub fn refresh_max_scrollback(&mut self) {
        self.max_content_scrollback = self.vt100_parser.screen().scrollback_len();
        self.scroller.max_scroll_y = self.max_vertical_scroll();
    }

    pub fn set_vt100_size(&mut self, rows: u16, cols: u16) {
        let (old_rows, old_cols) = self.get_vt100_size();
        if (old_rows, old_cols) == (rows, cols) || rows == 0 || cols == 0 {
            return;
        }

        self.forget_search_text();
        let scrollback_before = self.max_content_scrollback;
        let cursor_row_before = self.vt100_parser.screen().cursor_position().0 as usize;
        // the parser's `set_size` (not the screen's) reports the rows it evicts
        self.vt100_parser.set_size(vt100_dim(rows), vt100_dim(cols));
        let events = self.vt100_parser.callbacks_mut();
        let evicted = std::mem::take(&mut events.evicted);
        events.rows_gone += evicted as u64;
        // the remote app asked for each new size (mode 2048), sent with the answers (MAX-159)
        if events.size_reports {
            events.answers.push(size_report(rows, cols));
        }
        self.update_live_bottom();
        self.content_cols = None;
        self.pan_reach = None;
        // in the alternate screen the main rows can't be measured: the next RX on the main
        // screen fixes the slot count (see `process_rx`)
        if self.vt100_parser.screen().alternate_screen() {
            return;
        }
        self.refresh_max_scrollback();
        let scrollback = self.max_content_scrollback;

        // since vt100 0.18 a smaller height pushes the top rows into scrollback (evicting the
        // oldest when it is full) and drops rows at the bottom; a taller one pulls rows back from
        // scrollback and adds rows at the bottom. The world rows keep their order, only the
        // scrollback/screen boundary moves
        if rows < old_rows {
            let evicted = evicted.min(self.row_timestamps.len());
            self.row_timestamps.drain(..evicted);
            self.rebase_line_refs(evicted);
        } else {
            // the cursor moved down by the rows inserted at the top. Those not pulled back from
            // scrollback are blank rows vt100 adds for scrollback it no longer holds (evicted)
            let cursor_row = self.vt100_parser.screen().cursor_position().0 as usize;
            let inserted = cursor_row.saturating_sub(cursor_row_before);
            let pulled = scrollback_before.saturating_sub(scrollback);
            let blank = inserted.saturating_sub(pulled);
            let at = scrollback.min(self.row_timestamps.len());
            for _ in 0..blank {
                self.row_timestamps.insert(at, None);
            }
            // they stand where the last rows evicted were, above every row kept: they take
            // those rows' numbers, so the rows kept keep theirs (MAX-290). On the alternate
            // screen they can't be counted (see above): a grow past the scrollback left then
            // moves the main screen's numbers (a history smaller than the grow only)
            let events = self.vt100_parser.callbacks_mut();
            events.rows_gone = events.rows_gone.saturating_sub(blank as u64);
        }
        self.row_timestamps.resize(scrollback + rows as usize, None);
    }

    /// Return (rows, cols)
    pub fn get_vt100_size(&self) -> (u16, u16) {
        vt100_size(self.vt100_parser.screen())
    }

    #[cfg(test)]
    pub fn get_max_scrollback(&self) -> usize {
        self.max_content_scrollback
    }

    pub fn is_new_content_missed(&self) -> bool {
        self.scroller.new_content_missed
    }

    pub fn all_text_lines(&mut self) -> Vec<String> {
        self.text_lines_from(0)
    }

    /// The text of the world lines from `from` on. The alternate screen has no scrollback: the
    /// main one's lines read blank then, so the screen's rows keep their world line (MAX-218)
    fn text_lines_from(&mut self, from: usize) -> Vec<String> {
        let max_sb = self.max_content_scrollback;
        let rows = self.get_vt100_size().0;
        let current_sb = self.vt100_parser.screen().scrollback();
        let alternate = self.vt100_parser.screen().alternate_screen();

        let mut lines = Vec::with_capacity((max_sb + rows as usize).saturating_sub(from));

        let mut sb = max_sb - from.min(max_sb);
        while sb > 0 {
            if alternate {
                lines.push(String::new());
            } else {
                self.vt100_parser.screen_mut().set_scrollback(sb);
                if let Some(first_row) = self.vt100_parser.screen().rows(0, WHOLE_ROW).next() {
                    lines.push(shown_string(first_row));
                }
            }
            sb -= 1;
        }

        self.vt100_parser.screen_mut().set_scrollback(0);
        let screen_from = from.saturating_sub(max_sb);
        for row in self
            .vt100_parser
            .screen()
            .rows(0, WHOLE_ROW)
            .skip(screen_from)
        {
            lines.push(shown_string(row));
        }

        self.vt100_parser.screen_mut().set_scrollback(current_sb);

        lines
    }

    pub fn update_action_terminal(
        &mut self,
        action: TerminalAction,
        backspace: BackspaceByte,
    ) -> UpdateEffect {
        match action {
            TerminalAction::MouseReport(bytes) => UpdateEffect::Transmit(bytes),
            // the emulator's size, where the lines wrap, as the query answers say (MAX-151)
            TerminalAction::AutoResizeRemoteToEmulator => {
                let (rows, cols) = self.get_vt100_size();
                let cmd =
                    format!("stty rows {rows} cols {cols}; export LINES={rows} COLUMNS={cols}\n");
                UpdateEffect::Transmit(cmd.into_bytes())
            }
            // taken by the app, which has the capture settings and the dialog (MAX-147)
            TerminalAction::Screenshot(_) => UpdateEffect::None,
            TerminalAction::AutoResizeEmulatorToViewer => {
                self.set_vt100_size(
                    self.scroller.view_height as u16,
                    self.scroller.view_width as u16,
                );
                self.scroller.offset_x = 0;
                self.scroller.max_pan_x = 0;
                UpdateEffect::None
            }
            // what is sent to the remote brings the view back to the live screen, as typing
            // there blind is no use; what it sends never moves a scrolled view (MAX-141)
            TerminalAction::Key(key_event) => {
                let application_cursor = self.vt100_screen().application_cursor();
                match encode_terminal_key(key_event, application_cursor, backspace) {
                    Some(bytes) => {
                        self.scroll_to_bottom();
                        UpdateEffect::Transmit(bytes)
                    }
                    None => UpdateEffect::None,
                }
            }
            TerminalAction::Paste(text) => {
                self.scroll_to_bottom();
                let bracketed = self.vt100_screen().bracketed_paste();
                UpdateEffect::Transmit(terminal_paste_bytes(&text, bracketed))
            }
        }
    }

    pub fn handle_copy_action(
        &mut self,
        rx: &RxStream,
        action: CopyModeAction,
        settings: &SettingsConfig,
    ) -> Option<String> {
        if let CopyModeAction::HandleKey(key) = action {
            // `gx`: the link under the cursor, as vim's (it opens it, maxicom copies it)
            if self.vi_pending_copy == Some(ViPending::Goto)
                && key.code == crossterm::event::KeyCode::Char('x')
                && self.dump_copy().is_none()
            {
                self.vi_pending_copy = None;
                let cursor = self.copy_state.cursor;
                self.link_asked = Some(self.link_at(cursor.line_idx, cursor.char_idx));
                return None;
            }
            let line_text = self.copy_line_text();
            if let Some(sub_action) = dispatch_copy_key_vi(
                &mut self.vi_pending_copy,
                &line_text,
                self.copy_state.cursor.char_idx,
                key,
            ) {
                return self.handle_copy_action(rx, sub_action, settings);
            }
            return None;
        }
        let raw_view = settings.raw_side.view;
        if action == CopyModeAction::ToggleSide {
            self.toggle_dump_side(rx, raw_view, settings.encoding);
            return None;
        }
        // copy mode starting (a key or a mouse press): its pan comes back when it ends
        if !self.copy_state.active {
            self.copy_pan = Some(self.scroller.offset_x);
        }
        // the dump's side (MAX-252), until a press on the screen
        let on_dump = match action {
            CopyModeAction::MousePress(_, side, _) => side == CopySide::Raw,
            _ => self.dump_copy().is_some(),
        };
        if on_dump {
            return self.dump_copy_action(rx, action, raw_view);
        }

        if action == CopyModeAction::Enter {
            self.copy_held = false;
            let (c_row, c_col) = self.vt100_screen().cursor_position();
            let max_col = self.get_vt100_size().1.saturating_sub(1) as usize;
            // entering copy mode leaves the view where it is (MAX-143): on the remote cursor
            // from the live view, else on the start of the view's bottom row
            let cursor_line = self.max_content_scrollback + (c_row as usize);
            if self.scroller.offset_y > 0 {
                self.copy_state.enter_at(self.visible_lines().1, 0);
            } else if let Some(line) = self.last_line_with_content(cursor_line) {
                // a cursor on a blank row (output ended with a newline): the start of the
                // last row with content instead (MAX-218)
                self.copy_state.enter_at(line, 0);
            } else {
                self.copy_state
                    .enter_at(cursor_line, (c_col as usize).min(max_col));
            }
            return None;
        }
        // `Y` on the screen: the bytes received for the selection, in the raw panel's view (hex
        // with the panel closed), from the byte trace; without it, the screen's rebuilt bytes and
        // a warning (MAX-256)
        let raw_view = match (action == CopyModeAction::YankRaw, raw_view) {
            (true, RawSideView::Off) => RawSideView::Hex,
            _ => raw_view,
        };
        if action == CopyModeAction::YankRaw && self.copy_state.selection_anchor.is_some() {
            let traced = match settings.terminal_mode.byte_trace {
                true => self.selection_bytes(rx, settings.encoding),
                false => Vec::new(),
            };
            if !traced.is_empty() {
                let text = (traced.into_iter())
                    .map(|bytes| Dump::yank_text(rx, bytes, false, raw_view))
                    .collect::<Vec<_>>()
                    .join("\n");
                self.copy_state.exit();
                self.copy_mode_ended();
                return Some(text);
            }
            self.untraced_yank = Some(match settings.terminal_mode.byte_trace {
                true => UntracedYank::NotTraced,
                false => UntracedYank::TraceOff,
            });
        }
        let reveal = Reveal::for_move(&action, self.copy_cursor_shown());

        // adapter for the TextSource trait
        let mut source = TerminalModeTextSource {
            parser: &mut self.vt100_parser,
            max_content_scrollback: self.max_content_scrollback,
            live_bottom: self.live_bottom,
            raw_view,
            view_height: self.scroller.view_height,
        };

        let result = self.copy_state.apply_action(action, &mut source);
        if !self.copy_state.active {
            self.copy_mode_ended();
        }
        match result {
            CopyActionResult::Moved => {
                self.reveal_copy_cursor(reveal);
                None
            }
            CopyActionResult::Yanked(text) => Some(text),
            _ => None,
        }
    }

    /// The world lines on screen, first and last, comment rows between them (MAX-297)
    pub fn visible_lines(&self) -> (usize, usize) {
        match self.laid_counts() {
            Some(_) => self.layout().lines(),
            None => self.grid_lines(),
        }
    }

    /// The view laid out (MAX-297): the world lines shown with the comment rows under them,
    /// filled from the view's first line or from its last as the scroll says (`ScrollCount`:
    /// blank rows under the content take comment rows first, the content never jumps).
    /// Without comment rows, or on the live view, the grid's rows as they are
    pub fn layout(&self) -> TermLayout {
        let (rows, lines) = (self.view_rows(), self.world_lines());
        match self.laid_counts() {
            Some(counts) => match self.scroll_count().anchor_of(self.scroller.offset_y) {
                ViewAnchor::Top(top) => TermLayout::from_top(top, rows, lines, counts),
                ViewAnchor::Bottom(bottom) => TermLayout::lay_out(bottom, rows, lines, counts),
            },
            None => {
                let (top, bottom) = self.grid_lines();
                TermLayout::lay_out(bottom, bottom - top + 1, lines, |_| 0)
            }
        }
    }

    /// The number of rows each world line's comments take (MAX-297); none on the alternate screen or
    /// without comment rows
    fn comment_counts(&self) -> Option<impl Fn(usize) -> usize + '_> {
        if self.term_comments.rows.is_empty() || self.vt100_screen().alternate_screen() {
            return None;
        }
        let first = self.first_row();
        Some(move |line: usize| self.term_comments.rows_at(first + line as u64).len())
    }

    /// `comment_counts` while the view shows comment rows: scrolled up or in copy mode, not on
    /// the live view, which stays as the device drew it (MAX-297)
    fn laid_counts(&self) -> Option<impl Fn(usize) -> usize + '_> {
        let live = self.scroller.offset_y == 0 && !self.copy_state.active;
        self.comment_counts().filter(|_| !live)
    }

    /// The world lines there are: the history kept and the grid
    fn world_lines(&self) -> usize {
        self.max_content_scrollback + self.get_vt100_size().0 as usize
    }

    /// The view's rows the grid fills: its height, or the grid's when shorter
    fn view_rows(&self) -> usize {
        (self.get_vt100_size().0 as usize).min(self.scroller.view_height)
    }

    /// The grid rows on screen, first and last, as the scroll shows them without comments
    fn grid_lines(&self) -> (usize, usize) {
        let (grid_rows, _) = self.get_vt100_size();
        let current_sb = self.vt100_screen().scrollback();
        // on the live screen the view starts `pan_offset_y` rows into a grid taller than it: a
        // cursor on its top rows was taken as out of view and the view jumped (MAX-126)
        let top_visible = if current_sb > 0 {
            self.max_content_scrollback.saturating_sub(current_sb)
        } else {
            self.max_content_scrollback + self.pan_offset_y
        };
        let effective_h = (grid_rows as usize).min(self.scroller.view_height);
        (top_visible, top_visible + effective_h.saturating_sub(1))
    }

    fn copy_cursor_shown(&self) -> bool {
        let (top, bottom) = self.visible_lines();
        (top..=bottom).contains(&self.copy_state.cursor.line_idx)
    }

    /// Brings the view to the copy cursor (MAX-143): a step out of the view moves it by the
    /// fewest rows, a jump centers it; the pan follows the cursor's column the same way
    fn reveal_copy_cursor(&mut self, reveal: Reveal) {
        let cursor = self.copy_state.cursor;
        self.reveal_at(cursor.line_idx, cursor.char_idx, reveal);
    }

    /// Brings the view to a world position, as `reveal_copy_cursor` does to the copy cursor
    fn reveal_at(&mut self, cursor_row: usize, cursor_col: usize, reveal: Reveal) {
        let view_h = self.scroller.view_height;
        let view_w = self.scroller.view_width; // or passed-in visible columns width

        let (top_visible, bottom_visible) = self.visible_lines();
        let shown = (top_visible..=bottom_visible).contains(&cursor_row);
        match reveal {
            Reveal::Area => self.reveal_selection(view_h),
            _ if shown => {}
            Reveal::Edge if cursor_row < top_visible => {
                self.scroll_to_bottom_line(self.bottom_for_top(cursor_row));
            }
            Reveal::Edge => self.scroll_to_bottom_line(cursor_row),
            Reveal::Center => self.scroll_to_target_line(cursor_row, view_h),
        }

        // the pan reaches the copy cursor, on a row's content or the remote's cursor
        let reach = self.pan_reach(view_w).max(cursor_col + 1);
        if view_w > 0 && reach > view_w {
            let max_pan_x = reach - view_w;
            // the next frame clamps the pan to it before it measures the rows shown
            self.scroller.max_pan_x = max_pan_x;

            if cursor_col < self.scroller.offset_x {
                self.scroller.offset_x = cursor_col;
            } else if cursor_col >= self.scroller.offset_x + view_w {
                self.scroller.offset_x = (cursor_col + 1).saturating_sub(view_w).min(max_pan_x);
            }
        } else {
            self.scroller.offset_x = 0;
        }
    }

    /// Places the selection (MAX-299): its middle on the middle row (the lower of two, as a
    /// centered line), its first row on the top row when it is taller than the view
    fn reveal_selection(&mut self, view_height: usize) {
        let cursor = self.copy_state.cursor.line_idx;
        let anchor = self
            .copy_state
            .selection_anchor
            .map_or(cursor, |at| at.line_idx);
        let (from, to) = (anchor.min(cursor), anchor.max(cursor));
        let shown = (self.get_vt100_size().0 as usize).min(view_height);
        let rows = to - from + 1;
        // its middle line centered, or its first line on top (MAX-297: comments between)
        let bottom = if rows / 2 >= shown / 2 {
            self.bottom_for_top(from)
        } else {
            self.bottom_for_middle(from + rows / 2, view_height)
        };
        self.scroll_to_bottom_line(bottom);
    }

    /// After data: the search text's lines from the first one it may have changed are to be
    /// read again, all of them when the remote went to or from the alternate screen; shown
    /// matches are found again on the next frame (MAX-218). Without a search open or kept, the
    /// text is dropped, as big as the history
    fn search_text_changed(&mut self, started_on_main: bool, lines_before: usize, evicted: usize) {
        let on_main = !self.vt100_parser.screen().alternate_screen();
        let searching = self.search_state.active || self.search_state.kept;
        if started_on_main != on_main || !searching {
            self.forget_search_text();
            return;
        }
        self.search_stale |= self.search_state.shows_matches();
        let Some(text) = self.search_text.as_mut() else {
            return;
        };
        let evicted = evicted.min(text.len());
        text.drain(..evicted);
        let from = lines_before.saturating_sub(evicted);
        let earlier = self.search_text_from.map(|f| f.saturating_sub(evicted));
        self.search_text_from = Some(earlier.map_or(from, |f| f.min(from)));
    }

    /// Every line of the search text to read again (a new grid, a new size), the shown matches
    /// found again on the next frame
    fn forget_search_text(&mut self) {
        self.search_text = None;
        self.search_text_from = None;
        self.search_stale |= self.search_state.shows_matches();
    }

    /// Once a frame: the matches shown found again when data came (MAX-218). The current one
    /// stays the copy cursor's, unless the bar is open: then it follows the query as typed
    pub fn refresh_stale_matches(&mut self, rx: &RxStream, raw_view: RawSideView) {
        if !self.search_stale {
            return;
        }
        let typing = self.search_state.active;
        self.searching(rx).update_search_matches(raw_view);
        if !typing {
            let cursor = self.match_cursor();
            self.search_state.select_at(cursor);
            // the view stays where it is: only typing jumps to a match
            self.search_state.target_jump = None;
        }
    }

    pub fn handle_side_view_action(
        &mut self,
        rx: &RxStream,
        action: SideViewAction,
        raw_view: RawSideView,
    ) {
        let page = self.dump.page();
        match action {
            SideViewAction::PanLeft(bytes) => self.dump.pan_left(bytes, raw_view),
            SideViewAction::PanRight(bytes) => self.dump.pan_right(bytes, raw_view),
            SideViewAction::ScrollUp(lines) => self.dump.scroll_up(rx, lines),
            SideViewAction::ScrollDown(lines) => self.dump.scroll_down(rx, lines),
            SideViewAction::PageUp => self.dump.scroll_up(rx, page),
            SideViewAction::PageDown => self.dump.scroll_down(rx, page),
        }
    }

    /// The search over the screen and the scrollback, or over `rx` for a raw search
    pub fn searching<'a>(&'a mut self, rx: &'a RxStream) -> TerminalSearch<'a> {
        TerminalSearch { mode: self, rx }
    }

    #[inline]
    pub fn search(&self) -> &SearchState {
        &self.search_state
    }

    #[inline]
    pub fn search_mut(&mut self) -> &mut SearchState {
        &mut self.search_state
    }

    #[inline]
    pub fn copy_state(&self) -> &CopyModeState {
        &self.copy_state
    }

    pub fn copy_state_mut(&mut self) -> &mut CopyModeState {
        &mut self.copy_state
    }

    /// The selection's text, what a yank copies (MAX-299)
    pub fn selected_text(&mut self) -> Option<String> {
        let mut source = TerminalModeTextSource {
            parser: &mut self.vt100_parser,
            max_content_scrollback: self.max_content_scrollback,
            live_bottom: self.live_bottom,
            raw_view: RawSideView::Off,
            view_height: self.scroller.view_height,
        };
        self.copy_state.selected_text(&mut source)
    }

    /// When world line `line` is blank, the last line above it with content (MAX-218)
    fn last_line_with_content(&mut self, line: usize) -> Option<usize> {
        let mut has_content = |idx| {
            read_vt100_world_line_text(&mut self.vt100_parser, self.max_content_scrollback, idx)
                .is_some_and(|text| !text.trim().is_empty())
        };
        if has_content(line) {
            return None;
        }
        (0..line).rev().find(|&idx| has_content(idx))
    }

    /// The text of the copy cursor's line
    pub fn copy_line_text(&mut self) -> String {
        read_vt100_world_line_text(
            &mut self.vt100_parser,
            self.max_content_scrollback,
            self.copy_state.cursor.line_idx,
        )
        .unwrap_or_default()
    }

    #[inline]
    pub fn scroller(&self) -> &ViewportScroller {
        &self.scroller
    }

    #[inline]
    #[cfg(test)]
    pub fn dump(&self) -> &Dump {
        &self.dump
    }

    #[inline]
    pub fn dump_mut(&mut self) -> &mut Dump {
        &mut self.dump
    }

    /// The pan showing the dump cursor's byte in a body `cols` wide, while copy mode is there
    pub fn pan_to_dump_cursor(&mut self, raw_view: RawSideView, cols: usize) {
        if self.dump_copy().is_some() {
            self.dump.pan_to_cursor(raw_view, cols);
        }
    }

    /// The search's matches are in the dump: a raw search goes over the bytes received
    /// (MAX-252), a text search over the screen and the scrollback
    pub fn dump_search(&self) -> bool {
        self.search_state.mode_kind == SearchModeKind::RawBytes
    }

    /// Copy mode's cursor in the dump, while it's on the raw side
    pub fn dump_copy(&self) -> Option<&DumpCopy> {
        let state = &self.copy_state;
        (state.active && state.side == CopySide::Raw).then_some(self.dump.copy())
    }

    /// Copy mode switching to the dump: its cursor on the bytes the screen cursor's cell shows
    /// (MAX-256), else on the last byte of the bottom line shown (no bytes: it stays on the
    /// screen); back to the screen, on the dump cursor's cell when it still shows its byte, else
    /// where the screen cursor was. Neither side keeps the other's selection, neither view jumps
    fn toggle_dump_side(&mut self, rx: &RxStream, raw_view: RawSideView, encoding: TextEncoding) {
        let state = &mut self.copy_state;
        if !state.active || raw_view == RawSideView::Off {
            return;
        }
        state.selection_anchor = None;
        state.line_select = false;
        if state.side == CopySide::Raw {
            let cursor = self.dump.copy().cursor;
            if let Some(((line, col), true)) = self.written_at(rx, cursor, encoding) {
                self.copy_state.jump_to(line, col);
                self.trace_followed = Some((line, col));
            }
            self.copy_state.side = CopySide::Text;
            return;
        }
        let cursor = state.cursor;
        let traced = self.writes_at(rx, cursor.line_idx, cursor.char_idx, encoding, 1);
        if let Some(shown) = traced.and_then(|writes| writes.into_iter().next()) {
            self.dump.set_copy(DumpCopy::at(shown.bytes.start));
            self.dump.reveal(rx, shown.bytes.start);
            self.trace_followed_byte = Some(shown.bytes.start);
            self.copy_state.side = CopySide::Raw;
        } else if self.dump.start_copy(rx) {
            self.copy_state.side = CopySide::Raw;
        }
    }

    /// A copy action on the dump's side (MAX-252): a press there starts it, a press on the
    /// screen leaves it for the screen's copy mode
    fn dump_copy_action(
        &mut self,
        rx: &RxStream,
        action: CopyModeAction,
        raw_view: RawSideView,
    ) -> Option<String> {
        if let CopyModeAction::MousePress(..) = action {
            self.copy_state.active = true;
            self.copy_state.side = CopySide::Raw;
            self.copy_state.selection_anchor = None;
        }
        let text = match self.dump.copy_action(rx, action) {
            DumpResult::Yank { bytes, as_received } => {
                Some(Dump::yank_text(rx, bytes, as_received, raw_view))
            }
            DumpResult::Exited => None,
            DumpResult::Moved | DumpResult::None => return None,
        };
        self.copy_state.exit();
        self.copy_mode_ended();
        text
    }

    /// Out of copy mode (Esc, a yank), a view it held goes back live (MAX-193), and the
    /// matches kept after a search are no longer shown (MAX-215)
    fn copy_mode_ended(&mut self) {
        self.search_state.kept = false;
        self.trace_ghosts = None;
        self.trace_followed = None;
        self.trace_cell = None;
        self.trace_followed_byte = None;
        self.mirror_bytes = None;
        self.mirror_cells = None;
        if let Some(pan) = self.copy_pan.take() {
            self.scroller.offset_x = pan;
        }
        if std::mem::take(&mut self.copy_held) {
            self.scroll_to_bottom();
        }
    }

    /// Replays a past session's received chunks, each row at the time of the chunk that reached
    /// it when known (MAX-175), then resets the modes they may have left set (the alternate
    /// screen, application cursor keys, mouse reports, bracketed paste, a scroll region, a
    /// hidden cursor, colors) so the keys and the mouse work. Then, like a `clear`, the screen
    /// goes up into the scrollback and `separator` is written dimmed on the top row, the cursor
    /// under it (MAX-176). With `trace`, which cells the chunks drew is recorded (MAX-256).
    /// `newlines` is add CR / add LF, applied as live (MAX-181). The chunks are in the RX stream
    /// already, one after the other from the offset `at` gives (MAX-304)
    pub fn restore(
        &mut self,
        (rx, first): (&RxStream, u64),
        encoding: TextEncoding,
        chunks: &[TimedChunk],
        separator: &str,
        newlines: (bool, bool),
        trace: bool,
    ) {
        let mut offset = first;
        for chunk in chunks {
            self.feed_restored((rx, offset), encoding, chunk, newlines, trace);
            offset += chunk.bytes.len() as u64;
        }
        self.end_restore(separator);
    }

    /// A piece of `restore`, for a session fed across loop turns (MAX-272), its chunk kept with
    /// the bytes received in `rx` (MAX-290)
    /// An erase of the scrollback (`ESC[3J`, the end of a shell's `clear`) is skipped: one
    /// session's clear doesn't wipe the sessions before it, the screen's erase stays (MAX-272)
    /// The chunk is in the stream at `offset` as it was received, add CR / add LF applied on the
    /// way to the emulator only, as live: the stream holds the session's `.raw` bytes (MAX-304)
    pub fn feed_restored(
        &mut self,
        (rx, offset): (&RxStream, u64),
        encoding: TextEncoding,
        chunk: &TimedChunk,
        (add_cr, add_lf): (bool, bool),
        trace: bool,
    ) {
        self.dump.trim(rx.start());
        let feed = Feed::Device {
            trace: trace.then_some((rx, offset)),
            add_cr,
            add_lf,
        };
        self.restoring = true;
        self.process_rx_at(encoding, chunk.bytes, chunk.time, feed);
        self.restoring = false;
    }

    /// The end of `restore`: the resets, the separator on the top row
    pub fn end_restore(&mut self, separator: &str) {
        // a session ending on the start of an erase: those bytes weren't one
        let held = std::mem::take(&mut self.held_erase);
        self.vt100_parser.process(&held);
        // a restored session's copy is old: it never reaches the clipboard (MAX-275), and what
        // it dropped isn't news (MAX-264)
        self.take_device_copy();
        self.take_dropped();
        // leaving it restores a saved cursor, so only when the session is in it
        if self.vt100_parser.screen().alternate_screen() {
            self.process_rx_at(TextEncoding::Utf8, b"\x1b[?1049l", None, Feed::Own);
        }
        let (row, col) = self.vt100_parser.screen().cursor_position();
        let mut reset = String::from(RESTORE_RESET);
        reset.push_str(&format!("\x1b[{};{}H", row + 1, col + 1));
        // the cursor's line is kept: a new one only when the cursor isn't at the start of one
        if col > 0 {
            reset.push_str("\r\n");
        }
        self.process_rx_at(TextEncoding::Utf8, reset.as_bytes(), None, Feed::Own);

        // the rows up to the cursor's and the last one with text go into the scrollback, line
        // feeds on the bottom row pushing them up
        let rows = self.get_vt100_size().0;
        let cursor_row = self.vt100_parser.screen().cursor_position().0;
        let below_text = (0..rows)
            .rev()
            .find(|&row| self.row_has_content(row))
            .map_or(0, |last| last + 1);
        let mut end = format!("\x1b[{rows};1H");
        end.push_str(&"\n".repeat(cursor_row.max(below_text) as usize));
        end.push_str("\x1b[1;1H\x1b[2m");
        end.push_str(separator);
        end.push_str("\x1b[0m\r\n");
        self.process_rx_at(TextEncoding::Utf8, end.as_bytes(), None, Feed::Own);
        // on the top row: its world row is the first after the scrollback
        self.restored_separator = Some(self.max_content_scrollback);
        self.last_separator = self.restored_separator;
        // the queries of a past session are not answered (MAX-151), and the size and focus
        // reports its app asked for are not this run's to send (MAX-159, MAX-277)
        self.take_answers();
        let events = self.vt100_parser.callbacks_mut();
        events.size_reports = false;
        events.focus_reports = false;
    }

    /// The window gained or lost focus: a report queued with the answers when the remote app
    /// asked for them (mode 1004, MAX-277), taken with no RX like the size reports
    pub fn report_focus(&mut self, focused: bool) {
        let events = self.vt100_parser.callbacks_mut();
        if events.focus_reports {
            events.answers.push(focus_report(focused));
        }
    }

    /// The replies to the queries received since the last call, to send or drop (MAX-151)
    pub fn take_answers(&mut self) -> Vec<Answer> {
        std::mem::take(&mut self.vt100_parser.callbacks_mut().answers)
    }

    /// The base64 text of the device's last OSC 52 copy since the last call (MAX-275)
    pub fn take_device_copy(&mut self) -> Option<Vec<u8>> {
        self.vt100_parser.callbacks_mut().clipboard.take()
    }

    /// The screen as it is now, and a flash to show it was taken
    pub fn screenshot(&mut self) -> Screenshot {
        self.trigger_flash();
        let screen = self.vt100_parser.screen();
        Screenshot {
            text: shown_string(screen.contents()),
            ansi: shown_string(screen.contents_formatted()),
        }
    }

    /// The live screen as text, or with its styles as escape sequences (MAX-283): whatever the
    /// view scrolled back to, put back after. No flash, unlike a screenshot
    pub fn live_screen(&mut self, styled: bool) -> String {
        let scrolled = self.vt100_parser.screen().scrollback();
        self.vt100_parser.screen_mut().set_scrollback(0);
        let screen = self.vt100_parser.screen();
        let contents = if styled {
            screen.contents_formatted()
        } else {
            screen.contents()
        };
        self.vt100_parser.screen_mut().set_scrollback(scrolled);
        shown_string(contents)
    }

    /// The cursor on the live screen (MAX-283): its row and column from 0, and whether the
    /// remote shows it
    pub fn cursor(&self) -> (u16, u16, bool) {
        let screen = self.vt100_parser.screen();
        let (row, col) = screen.cursor_position();
        (row, col, !screen.hide_cursor())
    }

    pub fn trigger_flash(&mut self) {
        self.flash_until = Some(Instant::now() + Duration::from_millis(120));
    }

    pub fn has_pending_flash(&self) -> bool {
        self.flash_until.is_some()
    }

    pub fn is_flashing(&mut self) -> bool {
        if let Some(until) = self.flash_until {
            if Instant::now() < until {
                return true;
            } else {
                self.flash_until = None;
            }
        }
        false
    }

    pub fn center_on_target_match(
        &mut self,
        target_row: usize,
        target_col: usize,
        view_w: usize,
        view_h: usize,
    ) {
        let total = self.live_total();
        if total == 0 || target_row >= total {
            return;
        }

        let bottom = self.bottom_for_middle(target_row, view_h);
        let target_scroll_y = self.scroll_count().offset_of(ViewAnchor::Bottom(bottom));

        self.scroller.max_scroll_y = self.max_vertical_scroll();
        self.scroller.scroll_to(target_scroll_y);
        self.reconcile_both_vertical_scroll();

        let reach = self.pan_reach(view_w).max(target_col + 1);
        if view_w > 0 && reach > view_w {
            let max_pan_x = reach - view_w;
            self.scroller.max_pan_x = max_pan_x;
            let half_w = view_w / 2;
            self.scroller.offset_x = target_col.saturating_sub(half_w).min(max_pan_x);
        }
    }
}

/// The width that reads a row whole with `rows()` / `rows_formatted()`: a scrollback row kept
/// from a wider grid is longer than the grid (MAX-282)
pub const WHOLE_ROW: u16 = u16::MAX;

/// The column after the last cell with text on visible rows `rows`, `floor` at least, past the
/// grid's width for a scrollback row kept from a wider grid (MAX-282). A `cell()` costs about
/// 10 ns, a frame 200 to 500 µs: each row's last `TAIL_CELLS` are read from its end, which
/// settles a full row and raises the floor; the first row still open is read whole from its end
/// (rows tend to be alike, it raises the floor for the others), then vt100's row text from that
/// floor on (its gaps as spaces, ending at its last cell with text) only when a row may still go
/// past it. The text costs on the cells with text past the floor only
fn shown_content_end(
    screen: &vt100::Screen,
    rows: std::ops::Range<u16>,
    grid_cols: u16,
    floor: u16,
) -> u16 {
    const TAIL_CELLS: u16 = 16;
    let last_text = |row: u16, cols: std::ops::Range<u16>| {
        cols.rev().find_map(|col| {
            let cell = screen.cell(row, col)?;
            (cell.has_contents()).then(|| col + 1 + u16::from(cell.is_wide()))
        })
    };
    let mut end = floor;
    let mut first_open = None;
    for row in rows.clone() {
        let mut len = grid_cols;
        while len < u16::MAX && screen.cell(row, len).is_some() {
            len += 1;
        }
        if len <= end {
            continue;
        }
        let tail = len.saturating_sub(TAIL_CELLS).max(end);
        match last_text(row, tail..len) {
            Some(found) => end = end.max(found),
            None if tail > end => {
                first_open.get_or_insert((row, tail));
            }
            None => {}
        }
    }
    let Some((row, tail)) = first_open else {
        return end;
    };
    if let Some(found) = last_text(row, end..tail) {
        end = end.max(found);
    }
    let from = end;
    (screen.rows(from, WHOLE_ROW))
        .skip(usize::from(rows.start))
        .take(rows.len())
        .map(|text| from.saturating_add(u16::try_from(text.width()).unwrap_or(u16::MAX)))
        .fold(end, u16::max)
}

// HACK: there is no function to fetch string content from history so sb everywhere
pub fn read_vt100_world_line_text(
    parser: &mut TerminalParser,
    max_sb: usize,
    world_row: usize,
) -> Option<String> {
    // vt100's own row text, like search and the selection read it: the gaps a tab or a cursor
    // move leave are spaces, so a char index is a screen column (#33); a stand-in is one `�`
    with_world_row(parser, max_sb, world_row, |screen, view_row| {
        shown_string(screen.rows(0, WHOLE_ROW).nth(view_row).unwrap_or_default())
    })
}

/// vt100's formatted row (its text with the escape sequences of its styles), stand-ins in it:
/// [`raw_row`] gives the bytes the raw side panel shows (MAX-71)
pub fn read_vt100_world_line_formatted(
    parser: &mut TerminalParser,
    max_sb: usize,
    world_row: usize,
) -> Option<String> {
    with_world_row(parser, max_sb, world_row, |screen, view_row| {
        screen
            .rows_formatted(0, WHOLE_ROW)
            .nth(view_row)
            .unwrap_or_default()
    })
}

/// A row as the raw side panel shows it, from vt100's formatted row: its bytes, invalid bytes
/// as they were received (MAX-249), and for each byte of its text as shown (`rows()` through
/// [`shown_string`]) and its end, the raw byte it comes from. The map is built on the shown
/// text, valid UTF-8, then carried on to the bytes received, as line mode does (#20)
pub fn raw_row(formatted: &str) -> (Cow<'_, [u8]>, Vec<usize>) {
    let shown_text = invalid_bytes::shown(formatted);
    let map = build_display_to_raw_byte_map(shown_text.as_bytes(), LineDisplayMode::Pretty);
    match invalid_bytes::received(formatted) {
        None => (Cow::Borrowed(formatted.as_bytes()), map),
        Some((bytes, offsets)) => {
            let map = map.into_iter().map(|byte| offsets[byte]).collect();
            (Cow::Owned(bytes), map)
        }
    }
}

/// Whether grid row `row` of the screen as scrolled holds a char
fn grid_row_has_content(screen: &vt100::Screen, row: u16) -> bool {
    let cols = vt100_size(screen).1;
    (0..cols).any(|col| {
        screen
            .cell(row, col)
            .is_some_and(|cell| cell.has_contents())
    })
}

/// How far to scroll vt100 back so world line `line` is in its grid, and the grid row it is
/// then on, with a history of `max_sb` rows (MAX-303: the one place that knows this).
///
/// vt100 scrolled back by `s` rows shows the world lines from `max_sb - s` on its grid rows
/// from 0: a line of the history (`line < max_sb`) is brought to row 0 by scrolling back
/// `max_sb - line`, the lines after it on the rows under it; a line of the screen needs no
/// scrollback, it is on row `line - max_sb`. Example with 50 history rows: line 20 is
/// `(30, 0)`, line 55 is `(0, 5)`
fn grid_window(max_sb: usize, line: usize) -> (usize, u16) {
    let scrollback = max_sb.saturating_sub(line);
    (scrollback, (line + scrollback - max_sb) as u16)
}

/// `read` given the screen scrolled back so world row `world_row` shows, and the grid row it
/// is on; vt100's scroll put back after. None past the last world row. A free function, not a
/// method, so that `TerminalModeTextSource` (which holds the parser, not `TerminalMode`) uses
/// it too
fn with_world_row<T>(
    parser: &mut TerminalParser,
    max_sb: usize,
    world_row: usize,
    read: impl FnOnce(&vt100::Screen, usize) -> T,
) -> Option<T> {
    let rows = vt100_size(parser.screen()).0;
    let total_world = max_sb + rows as usize;

    if world_row >= total_world {
        return None;
    }

    let current_sb = parser.screen().scrollback();
    let (target_sb, view_row) = grid_window(max_sb, world_row);

    if current_sb != target_sb {
        parser.screen_mut().set_scrollback(target_sb);
    }

    // `rows()` / `rows_formatted()` are lazy but build every row before `view_row`: one row for
    // history (always at the top), a screen at most
    let value = read(parser.screen(), view_row as usize);
    if current_sb != target_sb {
        parser.screen_mut().set_scrollback(current_sb);
    }

    Some(value)
}

/// The erases of the scrollback a restore skips: ED 3 and DECSED 3 (MAX-272)
const SCROLLBACK_ERASES: [&[u8]; 2] = [b"\x1b[3J", b"\x1b[?3J"];

/// `bytes` without the erases of the scrollback, `held` the start of one cut at the end of the
/// previous bytes: put back in front. Bytes ending on the start of one are held in turn
pub fn keep_scrollback<'a>(held: &mut Vec<u8>, bytes: &'a [u8]) -> Cow<'a, [u8]> {
    if held.is_empty() && memchr::memchr(0x1b, bytes).is_none() {
        return Cow::Borrowed(bytes);
    }
    let mut all = std::mem::take(held);
    all.extend_from_slice(bytes);
    let mut kept = Vec::with_capacity(all.len());
    let mut at = 0;
    while at < all.len() {
        let rest = &all[at..];
        if rest[0] == 0x1b {
            if let Some(erase) = SCROLLBACK_ERASES.iter().find(|e| rest.starts_with(e)) {
                at += erase.len();
                continue;
            }
            // the start of one, cut by the end of the bytes
            if SCROLLBACK_ERASES
                .iter()
                .any(|e| e.len() > rest.len() && e.starts_with(rest))
            {
                held.extend_from_slice(rest);
                break;
            }
        }
        kept.push(rest[0]);
        at += 1;
    }
    Cow::Owned(kept)
}

/// minicom's add CR (a lone LF made CR LF) and add LF (a CR made CR LF) for the emulator, the
/// device's own CR LF left as one line break: its LF is dropped when add LF already put one.
/// `after_cr` carries the last byte's CR across chunks. CR and LF are the same byte in every
/// encoding the app reads (MAX-181)
fn add_newlines<'a>(
    bytes: &'a [u8],
    add_cr: bool,
    add_lf: bool,
    after_cr: &mut bool,
) -> Cow<'a, [u8]> {
    if !add_cr && !add_lf {
        if let Some(&last) = bytes.last() {
            *after_cr = last == b'\r';
        }
        return Cow::Borrowed(bytes);
    }
    let mut out = Vec::with_capacity(bytes.len() + bytes.len() / 8);
    for &byte in bytes {
        match byte {
            b'\r' if add_lf => out.extend_from_slice(b"\r\n"),
            b'\n' if *after_cr => {
                if !add_lf {
                    out.push(b'\n');
                }
            }
            b'\n' if add_cr => out.extend_from_slice(b"\r\n"),
            _ => out.push(byte),
        }
        *after_cr = byte == b'\r';
    }
    Cow::Owned(out)
}

/// Bytes sent to the remote for a key typed in terminal mode (legacy xterm encoding). When the
/// remote turned on application cursor mode (DECCKM, `ESC[?1h`), unmodified arrows, Home and End
/// are sent as `ESC O x` instead of `ESC [ x`, like xterm does. Modified ones (`ESC[1;5A`) are the
/// same in both modes. Backspace's DEL is the `backspace` setting's byte (MAX-270)
fn encode_terminal_key(
    key_event: KeyEvent,
    application_cursor: bool,
    backspace: BackspaceByte,
) -> Option<Vec<u8>> {
    let key_event = to_terminput_key(key_event).ok()?;
    let mut buf = [0u8; 32];
    let len = terminput::Event::Key(key_event)
        .encode(&mut buf, Encoding::Xterm)
        .ok()?;
    let mut bytes = buf[..len].to_vec();
    if application_cursor
        && let [
            0x1b,
            introducer @ b'[',
            b'A' | b'B' | b'C' | b'D' | b'H' | b'F',
        ] = bytes.as_mut_slice()
    {
        *introducer = b'O';
    }
    if key_event.code == terminput::KeyCode::Backspace
        && let Some(last @ 0x7f) = bytes.last_mut()
    {
        *last = backspace.byte();
    }
    Some(bytes)
}

/// Paste sent to the remote in one write. Line breaks are sent as `\r`, like the Enter key, and
/// the text is wrapped in paste markers when the remote asked for them (`ESC[?2004h`)
fn terminal_paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len() + 12);
    if bracketed {
        bytes.extend_from_slice(b"\x1b[200~");
    }
    let mut prev_cr = false;
    for &b in text.as_bytes() {
        match b {
            b'\n' if prev_cr => {}
            b'\n' => bytes.push(b'\r'),
            _ => bytes.push(b),
        }
        prev_cr = b == b'\r';
    }
    if bracketed {
        bytes.extend_from_slice(b"\x1b[201~");
    }
    bytes
}

struct TerminalModeTextSource<'a> {
    pub parser: &'a mut TerminalParser,
    pub max_content_scrollback: usize,
    pub live_bottom: usize,
    pub raw_view: RawSideView,
    pub view_height: usize,
}

impl<'a> TextSource for TerminalModeTextSource<'a> {
    /// The rows down to the cursor or the last one with content: the blank rows below never had
    /// any, so the copy cursor and a selection stop above them (MAX-138)
    fn total_lines(&mut self) -> usize {
        let (rows, _) = vt100_size(self.parser.screen());
        self.max_content_scrollback + self.live_bottom.min(rows as usize)
    }

    fn get_line_text(&mut self, line_idx: usize) -> Option<String> {
        read_vt100_world_line_text(self.parser, self.max_content_scrollback, line_idx)
    }

    fn get_line_raw_bytes(&mut self, line_idx: usize) -> Option<Vec<u8>> {
        let formatted =
            read_vt100_world_line_formatted(self.parser, self.max_content_scrollback, line_idx)?;
        Some(raw_row(&formatted).0.into_owned())
    }

    /// The map of the row's raw bytes, built on its formatted text: its bytes received are not
    /// UTF-8 when it holds invalid bytes (MAX-249)
    fn get_line_raw_map(&mut self, line_idx: usize, _raw_bytes: &[u8]) -> Vec<usize> {
        let formatted =
            read_vt100_world_line_formatted(self.parser, self.max_content_scrollback, line_idx);
        raw_row(&formatted.unwrap_or_default()).1
    }

    #[inline]
    fn raw_view(&mut self) -> RawSideView {
        self.raw_view
    }

    fn view_height(&mut self) -> usize {
        self.view_height
    }
}

/// The search host's work, given the bytes received a raw search goes over (MAX-252, MAX-290)
impl TerminalMode {
    fn search_and_copy(&mut self) -> (&mut SearchState, &mut CopyModeState) {
        (&mut self.search_state, &mut self.copy_state)
    }

    /// From the screen and the scrollback's text, only the lines data may have changed read
    /// again (MAX-218)
    fn find_matches(&mut self, rx: &RxStream, view: SearchView) {
        self.search_stale = false;
        if self.dump_search() {
            // no dump to show them in: no match, the app warns (MAX-252)
            let bytes = match view.raw_view {
                RawSideView::Off => (&[][..], &[][..]),
                _ => rx.slices(rx.start()..rx.end()),
            };
            (self.search_state).update_matches_from_bytes(bytes, rx.start(), view.raw_view);
            return;
        }
        match (self.search_text.is_some(), self.search_text_from.take()) {
            (false, _) => self.search_text = Some(self.all_text_lines()),
            (true, Some(from)) => {
                let fresh = self.text_lines_from(from);
                if let Some(text) = self.search_text.as_mut() {
                    text.truncate(from);
                    text.extend(fresh);
                }
            }
            (true, None) => {}
        }
        let text = self.search_text.as_deref().unwrap_or_default();
        self.search_state
            .update_matches_from_strings(text, view.raw_view);
    }

    fn center_copy_cursor(&mut self, rx: &RxStream) {
        if self.copy_state.side == CopySide::Raw {
            let cursor = self.dump.copy().cursor;
            self.dump.cursor_to(rx, cursor);
        } else {
            self.reveal_copy_cursor(Reveal::Center);
        }
    }

    /// Copy mode kept as it was, for Esc; the origin is its cursor on the side of the
    /// matches, none from the other side: `/` starts at the oldest match, `?` at the newest
    /// (MAX-252)
    fn search_origin(&mut self, opening: bool) -> Option<LogicalPosition> {
        if opening {
            let copy = &self.copy_state;
            self.search_from = copy.active.then(|| (copy.clone(), *self.dump.copy()));
        }
        let (copy, dump) = self.search_from.as_ref()?;
        match (copy.side, self.dump_search()) {
            (CopySide::Text, false) => Some(copy.cursor),
            (CopySide::Raw, true) => Some(LogicalPosition {
                line_idx: dump.cursor as usize,
                ..LogicalPosition::default()
            }),
            _ => None,
        }
    }

    /// The dump cursor's offset for a raw search, even from the screen
    fn match_cursor(&mut self) -> (usize, usize) {
        let cursor = self.copy_state.cursor;
        if self.dump_search() {
            (self.dump.copy().cursor as usize, 0)
        } else {
            (cursor.line_idx, cursor.char_idx)
        }
    }

    /// A raw match moves the dump cursor, a text match the screen's: copy mode switches to
    /// the match's side, neither side keeping the other's selection (MAX-252)
    fn cursor_to_match(&mut self, rx: &RxStream, row: usize, col: usize) {
        let to_dump = self.dump_search();
        let state = &mut self.copy_state;
        if (state.side == CopySide::Raw) != to_dump {
            state.selection_anchor = None;
            state.line_select = false;
            state.side = if to_dump {
                CopySide::Raw
            } else {
                CopySide::Text
            };
            self.dump.set_copy(DumpCopy::default());
        }
        if to_dump {
            self.dump.cursor_to(rx, row as u64);
        } else {
            self.copy_state.jump_to(row, col);
        }
    }

    fn back_to_origin(&mut self) -> bool {
        let Some((copy, dump)) = self.search_from.clone() else {
            return false;
        };
        self.copy_state = copy;
        self.dump.set_copy(dump);
        true
    }
}

/// Terminal mode's search (MAX-218), with the bytes received a raw search goes over (MAX-252,
/// MAX-290)
pub struct TerminalSearch<'a> {
    mode: &'a mut TerminalMode,
    rx: &'a RxStream,
}

impl SearchHost for TerminalSearch<'_> {
    fn search_and_copy(&mut self) -> (&mut SearchState, &mut CopyModeState) {
        self.mode.search_and_copy()
    }

    fn find_matches(&mut self, view: SearchView) {
        self.mode.find_matches(self.rx, view);
    }

    fn center_copy_cursor(&mut self) {
        self.mode.center_copy_cursor(self.rx);
    }

    fn search_origin(&mut self, opening: bool) -> Option<LogicalPosition> {
        self.mode.search_origin(opening)
    }

    fn match_cursor(&mut self) -> (usize, usize) {
        self.mode.match_cursor()
    }

    fn cursor_to_match(&mut self, row: usize, col: usize) {
        self.mode.cursor_to_match(self.rx, row, col);
    }

    fn back_to_origin(&mut self) -> bool {
        self.mode.back_to_origin()
    }
}

/// The terminal's state as the device sets it (MAX-288): its switches by name (`cursor-keys`
/// application or normal, the alternate screen), the title it set last, its rows and
/// columns. Mouse reporting, bracketed paste, focus and size reports aren't in it: shells
/// switch bracketed paste at each prompt, and a client does nothing with them
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TerminalModes {
    pub switches: [(&'static str, bool); 2],
    pub title: Option<String>,
    pub size: (u16, u16),
}

#[cfg(test)]
#[path = "../tests/app/terminal_mode.rs"]
mod tests;
