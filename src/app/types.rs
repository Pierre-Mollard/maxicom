use jiff::Timestamp;
use ratatui::{layout::Rect, style::Style};

use crate::{
    app::selection::{CopySide, LogicalPosition},
    configs::{
        KeyBindingAction, KeyBindingCopyAction, KeyBindingSearchAction,
        settings::RawSideOrientation,
    },
    inputs::ScrollbarId,
    overlays::PopupTarget,
};

/// The longest line in progress, in bytes: a longer one is cut into lines of this size, so a
/// device that never ends its line (or a TCP peer, a replay) can't grow it without end (MAX-317)
pub const LINE_MAX: usize = 64 * 1024;

/// Received bytes cut into lines the way line mode shows them: LF ends a line, and a CR
/// followed by anything else starts it over (add LF makes a lone CR end it, MAX-181); a line
/// past `LINE_MAX` is cut. Shared by line mode and the recorder, so a recording has the same
/// lines whatever the mode (MAX-147)
#[derive(Debug, Default)]
pub struct RxLineSplitter {
    line: Vec<u8>,
    timestamp: Option<Timestamp>,
    pending_carriage_return: bool,
}

impl RxLineSplitter {
    pub fn push(&mut self, byte: u8, now: Timestamp) -> bool {
        self.push_at(byte, Some(now))
    }

    /// `push` for bytes received at `time`, none when it isn't known (a restored session's
    /// bytes without their times, MAX-175)
    pub fn push_at(&mut self, byte: u8, time: Option<Timestamp>) -> bool {
        if self.line.is_empty() {
            self.timestamp = time;
        }

        match byte {
            b'\r' => {
                self.pending_carriage_return = true;
                self.line.push(b'\r');
            }
            b'\n' => {
                self.line.push(b'\n');
                self.pending_carriage_return = false;
                return true;
            }
            byte => {
                if self.pending_carriage_return {
                    self.pending_carriage_return = false;
                    self.line.clear();
                    self.timestamp = time;
                }
                self.line.push(byte);
            }
        }
        false
    }

    /// The line received so far, with its EOL once ended
    #[inline]
    pub fn line(&self) -> &[u8] {
        &self.line
    }

    #[inline]
    pub fn timestamp(&self) -> Option<Timestamp> {
        self.timestamp
    }

    #[inline]
    pub fn clear(&mut self) {
        self.line.clear();
    }

    /// True when the line ends before `byte`, to take before `byte` is pushed:
    /// - with add LF, after a CR not followed by LF, which ends its line instead of starting
    ///   it over (MAX-181);
    /// - at `LINE_MAX` bytes, unless `byte` may end it (an LF, a first CR: the line keeps its
    ///   CRLF) or continues a char, so a UTF-8 char isn't cut in two, 3 more bytes at most
    ///   (MAX-317).
    pub fn ends_before(&self, byte: u8, add_lf: bool) -> bool {
        let at_cr = add_lf && self.pending_carriage_return && byte != b'\n';
        let len = self.line.len();
        let ending = byte == b'\n' || (byte == b'\r' && !self.pending_carriage_return);
        let continues_char = byte & 0xC0 == 0x80 && len < LINE_MAX + 3;
        let full = len >= LINE_MAX && !ending && !continues_char;
        at_cr || full
    }

    /// When the line started, now if nothing was received
    pub fn take_timestamp(&mut self) -> Timestamp {
        self.timestamp.take().unwrap_or_else(Timestamp::now)
    }
}

// we no longer cache the timestamp string because there is less lines to render
// and it cost alloc and space when in the 10 of thousands of lines
pub struct LogEntry {
    pub text: String,
    /// Bytes received, kept only when they differ from `text`'s UTF-8 (Latin1, CP437, ASCII or
    /// invalid UTF-8): what was on the wire for the raw panel, raw search and raw yank (#20)
    pub wire: Option<Box<[u8]>>,
    /// None for a line restored from a session without a time to read back (MAX-148)
    pub timestamp: Option<Timestamp>,
    /// The RX offset (`RxStream`) past this line's last byte (MAX-297), set when the line
    /// mode pushes it. A line not received (sent, echoed, restored, a separator) takes the
    /// end of the received line before it: it holds no byte, and the ends never go down
    pub rx_end: u64,
}

impl LogEntry {
    /// A line typed or echoed locally: its bytes are its text
    pub fn new(text: String, timestamp: Timestamp) -> Self {
        Self {
            text,
            wire: None,
            timestamp: Some(timestamp),
            rx_end: 0,
        }
    }

    /// A line restored from a session, with its time when it could be read back
    /// (MAX-148)
    pub fn restored(text: String, timestamp: Option<Timestamp>) -> Self {
        Self {
            text,
            wire: None,
            timestamp,
            rx_end: 0,
        }
    }

    /// A line decoded from the bytes received, at `timestamp` when it is known
    pub fn received(text: String, wire: &[u8], timestamp: Option<Timestamp>) -> Self {
        let wire = (wire != text.as_bytes()).then(|| wire.into());
        Self {
            text,
            wire,
            timestamp,
            rx_end: 0,
        }
    }

    /// The bytes received for this line
    pub fn wire_bytes(&self) -> &[u8] {
        self.wire.as_deref().unwrap_or(self.text.as_bytes())
    }

    /// For each byte offset of `text` (and its end), the offset of the received byte it was
    /// decoded from. One char per received byte for single byte encodings (Latin1, CP437,
    /// ASCII) and for UTF-8 made of ASCII and single invalid bytes; otherwise the received
    /// bytes are split the way `String::from_utf8_lossy` decoded them, one U+FFFD per invalid
    /// sequence
    pub fn text_to_wire_offsets(&self) -> Vec<usize> {
        let text = &self.text;
        let wire = self.wire_bytes();
        let mut offsets = Vec::with_capacity(text.len() + 1);
        if self.wire.is_none() {
            offsets.extend(0..=text.len());
        } else if text.chars().count() == wire.len() {
            for (wire_idx, ch) in text.chars().enumerate() {
                offsets.extend(std::iter::repeat_n(wire_idx, ch.len_utf8()));
            }
            offsets.push(wire.len());
        } else {
            let mut wire_idx = 0;
            for chunk in wire.utf8_chunks() {
                offsets.extend(wire_idx..wire_idx + chunk.valid().len());
                wire_idx += chunk.valid().len();
                if !chunk.invalid().is_empty() {
                    offsets.extend(std::iter::repeat_n(wire_idx, '\u{FFFD}'.len_utf8()));
                    wire_idx += chunk.invalid().len();
                }
            }
            offsets.push(wire.len());
        }
        offsets
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ViewportSize {
    pub cols: usize,
    pub rows: usize,
    /// The columns the history's own frame takes beside the view, its borders and scrollbar:
    /// `auto`'s smallest width counts them, so an 80-column window doesn't pan one column
    /// (MAX-282)
    pub frame_cols: u16,
}

impl ViewportSize {
    pub fn new(cols: u16, rows: u16) -> Self {
        Self {
            cols: cols as usize,
            rows: rows as usize,
            frame_cols: 0,
        }
    }
}

/// Where the last frame drew the history, the raw side panel (MAX-113) and the plot
/// (MAX-230), for the mouse
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameAreas {
    pub content: Rect,
    pub raw_side: Option<Rect>,
    pub plot: Option<Rect>,
}

impl FrameAreas {
    /// The side panel drawn under a screen cell
    pub fn panel_at(&self, x: u16, y: u16) -> Option<SidePanel> {
        let at = ratatui::layout::Position::new(x, y);
        if self.raw_side.is_some_and(|area| area.contains(at)) {
            Some(SidePanel::Raw)
        } else if self.plot.is_some_and(|area| area.contains(at)) {
            Some(SidePanel::Plot)
        } else {
            None
        }
    }
}

/// What the last frame showed where, for mouse clicks (MAX-113): per screen row of the history
/// its line and where its chars are, per row of the raw panel its line and its bytes. Rows
/// showing nothing a copy cursor can go to are `None`
#[derive(Debug, Default)]
pub struct FrameMap {
    pub text_area: Rect,
    pub text_rows: Vec<Option<TextRow>>,
    /// Per screen row of the history, the comment it draws (MAX-297)
    pub comment_rows: Vec<Option<u64>>,
    pub raw_area: Rect,
    pub raw_rows: RawRows,
    /// Raw panel pan (columns) and width of one byte (columns), as drawn
    pub raw_pan_x: usize,
    pub raw_stride: usize,
    /// The open popup's area, and the parts of it a click picks
    pub popup: Option<Rect>,
    pub popup_targets: Vec<(Rect, PopupTarget)>,
    /// The cells of the popup's key hint buttons, hovered filled (see `popups::button_hover`)
    pub popup_buttons: Vec<Rect>,
    /// The TX input's text, as drawn
    pub prompt: Option<PromptMap>,
    /// The search bar's query, as drawn
    pub search_query: Option<PromptMap>,
    /// The command line's text, as drawn (MAX-12)
    pub command_line: Option<PromptMap>,
    /// The history's scrollbar, as drawn
    pub scrollbar: Option<ScrollbarMap>,
    /// The terminal raw panel dump's scrollbar, as drawn (MAX-252)
    pub dump_scrollbar: Option<ScrollbarMap>,
    /// The open popup's list's scrollbar, as drawn (MAX-221)
    pub popup_scrollbar: Option<ScrollbarMap>,
    /// The side panels' borders, the raw panel's and the plot's (MAX-230)
    pub side_handles: Vec<SideHandle>,
    /// The status bar blocks, border buttons and search bar hints a click runs, in drawing
    /// order (MAX-125, MAX-128)
    pub click_targets: Vec<ClickTarget>,
    /// The toasts as drawn, over everything, with their ids: a click dismisses one (MAX-197)
    pub toasts: Vec<(Rect, u64)>,
    /// The animation step drawn, when an animation shows (MAX-286)
    pub animated: Option<u64>,
}

/// A panel beside the history: the raw bytes or the plot, both shown when in different places
/// (MAX-230)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidePanel {
    Raw,
    Plot,
}

/// A side panel's border, as drawn (MAX-189): a drag on it resizes the panel, its share of
/// `split` taken from the pointer
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SideHandle {
    pub panel: SidePanel,
    pub area: Rect,
    pub split: Rect,
    pub orientation: RawSideOrientation,
}

impl SideHandle {
    pub fn new(side: SidePanel, panel: Rect, split: Rect, orientation: RawSideOrientation) -> Self {
        let area = match orientation {
            RawSideOrientation::Right => Rect::new(panel.x, panel.y, 1, panel.height),
            RawSideOrientation::Bottom => Rect::new(panel.x, panel.y, panel.width, 1),
        };
        Self {
            panel: side,
            area: area.intersection(panel),
            split,
            orientation,
        }
    }

    /// The panel's share of the split, in percent, with its border under the pointer
    pub fn percent_at(&self, x: u16, y: u16) -> u16 {
        let (panel, whole) = match self.orientation {
            RawSideOrientation::Right => (self.split.right().saturating_sub(x), self.split.width),
            RawSideOrientation::Bottom => {
                (self.split.bottom().saturating_sub(y), self.split.height)
            }
        };
        if whole == 0 {
            return 0;
        }
        ((u32::from(panel) * 100 + u32::from(whole) / 2) / u32::from(whole)) as u16
    }
}

/// What a line flashes for, its color: a jump to a mark (MAX-164), or a search hit replayed
/// up to (MAX-221)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlashOrigin {
    /// a jump to this mark, in its owner's color
    Mark(char),
    /// a search hit, the last line a hit replay loaded
    Hit,
}

/// A part a click runs, outside the popups, drawn in `hover` under the pointer (MAX-131)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClickTarget {
    pub area: Rect,
    pub action: ClickAction,
    pub hover: Option<Style>,
}

/// What a click on a status bar block, a border button or a search bar hint runs (MAX-125)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickAction {
    /// An action of the keymap, by its name in `click=<action>` or implied by a variable
    Run(KeyBindingAction),
    /// The copy cursor's panel (`{copy_side}`), a copy mode action
    ToggleSide,
    /// A search bar hint (MAX-131)
    Search(KeyBindingSearchAction),
    /// A hint of the search bar kept in copy mode (MAX-215)
    Copy(KeyBindingCopyAction),
    /// The plot panel's `✕` (MAX-230)
    ClosePlot,
}

/// The history's scrollbar as drawn (MAX-142): its column, `▲` on top and `▼` at the bottom
/// with the track between them, the positions it goes through (`0` the top, `max` the live view),
/// the one it shows and the rows the view shows. The thumb is placed as ratatui's `Scrollbar`
/// places it, so a pointer lands where it is drawn
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollbarMap {
    pub area: Rect,
    pub max: usize,
    pub position: usize,
    pub view: usize,
}

impl ScrollbarMap {
    pub fn track(&self) -> usize {
        self.area.height.saturating_sub(2) as usize
    }

    /// The thumb's first row in the track and its length
    pub fn thumb(&self) -> (usize, usize) {
        let track = self.track();
        let max_position = self.max.saturating_sub(1);
        let max_viewport = max_position + self.view;
        if track == 0 || max_viewport == 0 {
            return (0, track);
        }
        let round = |n: usize, d: usize| (n + d / 2) / d;
        let length = round(self.view * track, max_viewport).clamp(1, track);
        let first = round(self.position.min(max_position) * track, max_viewport);
        (first.min(track - length), length)
    }

    /// The position that draws the thumb from track row `first` (out of the track: its end);
    /// the thumb at the bottom is the live view
    pub fn position_at(&self, first: isize) -> usize {
        let track = self.track();
        let (_, length) = self.thumb();
        let first = first.clamp(0, (track - length) as isize) as usize;
        if track == 0 || first + length >= track {
            return self.max;
        }
        let max_viewport = self.max.saturating_sub(1) + self.view;
        ((first * max_viewport + track / 2) / track).min(self.max)
    }

    /// The cells of the arrow or the thumb under a screen cell, for the hover
    pub fn part_at(&self, x: u16, y: u16) -> Option<Rect> {
        if !self.area.contains(ratatui::layout::Position::new(x, y)) {
            return None;
        }
        let row = y - self.area.y;
        if row == 0 || row + 1 == self.area.height {
            return Some(Rect::new(x, y, 1, 1));
        }
        let (first, length) = self.thumb();
        let in_track = row as usize - 1;
        (first..first + length)
            .contains(&in_track)
            .then(|| Rect::new(x, self.area.y + 1 + first as u16, 1, length as u16))
    }
}

/// Where an input's text is drawn (the TX input, the search query): its area (after a prefix)
/// and how many columns of it are scrolled out on the left
#[derive(Debug, Clone, Copy)]
pub struct PromptMap {
    pub text_area: Rect,
    pub scroll: usize,
}

impl PromptMap {
    /// The column (counted from the text's start, scroll included) under a cell of its row
    pub fn column(&self, x: u16, y: u16) -> Option<usize> {
        let area = self.text_area;
        if y < area.top() || y >= area.bottom() || x >= area.right() {
            return None;
        }
        // a click on the prompt prefix goes to the text's start
        Some(x.saturating_sub(area.left()) as usize + self.scroll)
    }
}

#[derive(Debug)]
pub struct TextRow {
    pub line_idx: usize,
    pub chars: RowChars,
}

#[derive(Debug)]
pub enum RowChars {
    /// One char per column, the first column showing char `first` (the vt100 grid)
    Grid { first: usize },
    /// Where each char shown starts (column in the area) and its index, in order; `first` is
    /// the row's first char, for a row showing none (an empty line, or panned past its end)
    Cols {
        first: usize,
        cols: Vec<(u16, usize)>,
    },
}

/// The raw panel's rows as drawn, each mode's own way: line mode's per screen row (the history
/// line shown and its bytes, `None` for a row showing none); terminal mode's dump as its shape
/// (MAX-252), its lines being arithmetic: line `top_line` on the first row, `width` bytes a
/// line up to offset `end`, the text column from column `text_col`
#[derive(Debug)]
pub enum RawRows {
    Lines(Vec<Option<RawRow>>),
    Dump {
        top_line: u64,
        width: usize,
        end: u64,
        text_col: usize,
    },
}

impl Default for RawRows {
    fn default() -> Self {
        Self::Lines(Vec::new())
    }
}

#[derive(Debug)]
pub struct RawRow {
    pub line_idx: usize,
    pub byte_start: usize,
    pub byte_count: usize,
}

impl FrameMap {
    pub fn clear(&mut self) {
        self.text_area = Rect::default();
        self.text_rows.clear();
        self.comment_rows.clear();
        self.raw_area = Rect::default();
        self.raw_rows = RawRows::default();
        self.popup = None;
        self.popup_targets.clear();
        self.popup_buttons.clear();
        self.prompt = None;
        self.search_query = None;
        self.command_line = None;
        self.scrollbar = None;
        self.dump_scrollbar = None;
        self.popup_scrollbar = None;
        self.side_handles.clear();
        self.click_targets.clear();
        self.toasts.clear();
        self.animated = None;
    }

    /// The toast drawn under a screen cell (MAX-197)
    pub fn toast_at(&self, x: u16, y: u16) -> Option<u64> {
        let at = ratatui::layout::Position::new(x, y);
        let toast = self.toasts.iter().find(|(area, _)| area.contains(at));
        toast.map(|&(_, id)| id)
    }

    /// The click action under a screen cell
    pub fn click_target(&self, x: u16, y: u16) -> Option<ClickAction> {
        self.click_target_at(x, y).map(|target| target.action)
    }

    /// The part a click runs under a screen cell: of the ones drawn last there, the status
    /// bar's right part over its center over its left
    pub fn click_target_at(&self, x: u16, y: u16) -> Option<ClickTarget> {
        let at = ratatui::layout::Position::new(x, y);
        self.click_targets
            .iter()
            .rev()
            .find(|target| target.area.contains(at))
            .copied()
    }

    /// The popup part under a screen cell
    pub fn popup_target(&self, x: u16, y: u16) -> Option<PopupTarget> {
        self.popup_target_at(x, y).map(|(_, target)| target)
    }

    /// The popup part under a screen cell, with its cells
    pub fn popup_target_at(&self, x: u16, y: u16) -> Option<(Rect, PopupTarget)> {
        let at = ratatui::layout::Position::new(x, y);
        self.popup_targets
            .iter()
            .find(|(area, _)| area.contains(at))
            .copied()
    }

    /// The cells of the clickable part under a screen cell (MAX-131): of the popup when one is
    /// open, else a status bar block, border button or search bar hint
    pub fn hover_area(&self, x: u16, y: u16) -> Option<Rect> {
        if self.popup.is_some() {
            return (self.popup_target_at(x, y).map(|(area, _)| area))
                .or_else(|| self.popup_scrollbar?.part_at(x, y));
        }
        self.click_target_at(x, y)
            .map(|target| target.area)
            .or_else(|| self.scrollbar_part_at(x, y))
            .or_else(|| self.side_handle_at(x, y).map(|handle| handle.area))
    }

    /// A scrollbar as drawn
    pub fn scrollbar_of(&self, id: ScrollbarId) -> Option<ScrollbarMap> {
        match id {
            ScrollbarId::History => self.scrollbar,
            ScrollbarId::Dump => self.dump_scrollbar,
            ScrollbarId::Popup => self.popup_scrollbar,
        }
    }

    /// The scrollbar under a screen cell, and its row there: the popup's over the others
    pub fn scrollbar_at(&self, x: u16, y: u16) -> Option<(ScrollbarId, u16)> {
        [ScrollbarId::Popup, ScrollbarId::History, ScrollbarId::Dump]
            .into_iter()
            .find_map(|id| {
                let bar = self.scrollbar_of(id)?;
                bar.area
                    .contains(ratatui::layout::Position::new(x, y))
                    .then(|| (id, y - bar.area.y))
            })
    }

    /// The cells of a scrollbar's arrow or thumb under a screen cell, for the hover
    pub fn scrollbar_part_at(&self, x: u16, y: u16) -> Option<Rect> {
        (self.scrollbar?.part_at(x, y)).or_else(|| self.dump_scrollbar?.part_at(x, y))
    }

    /// The side panel border under a cell
    pub fn side_handle_at(&self, x: u16, y: u16) -> Option<SideHandle> {
        let at = ratatui::layout::Position::new(x, y);
        self.side_handles
            .iter()
            .find(|handle| handle.area.contains(at))
            .copied()
    }

    /// The side panel's border, as drawn
    pub fn side_handle(&self, panel: SidePanel) -> Option<SideHandle> {
        self.side_handles
            .iter()
            .find(|handle| handle.panel == panel)
            .copied()
    }

    /// The TX input column (counted from the text's start, scroll included) under a cell
    pub fn prompt_column(&self, x: u16, y: u16) -> Option<usize> {
        self.prompt?.column(x, y)
    }

    /// The command line's column under a cell, in its popup only (MAX-12)
    pub fn command_line_column(&self, x: u16, y: u16) -> Option<usize> {
        let in_popup = self
            .popup
            .is_some_and(|area| area.contains(ratatui::layout::Position::new(x, y)));
        self.command_line?.column(x, y).filter(|_| in_popup)
    }

    /// The search query's column under a cell: on the query only, the bar's labels before it
    /// aren't a prefix of it
    pub fn search_column(&self, x: u16, y: u16) -> Option<usize> {
        let area = self.search_query?.text_area;
        area.contains(ratatui::layout::Position::new(x, y))
            .then(|| (x - area.x) as usize)
    }

    /// The comment under a screen cell of the history, its bar in the left border too
    /// (MAX-297)
    pub fn comment_at(&self, x: u16, y: u16) -> Option<u64> {
        let area = self.text_area;
        let columns = area.x.saturating_sub(1)..area.right();
        if !columns.contains(&x) || !(area.y..area.bottom()).contains(&y) {
            return None;
        }
        self.comment_rows
            .get(usize::from(y - area.y))
            .copied()
            .flatten()
    }

    /// The text position under a screen cell. `clamp` (a drag) brings a cell out of the
    /// history to the nearest row and char shown; without it such a cell has none
    pub fn text_position(&self, x: u16, y: u16, clamp: bool) -> Option<LogicalPosition> {
        let (col, row) = cell_in(self.text_area, x, y, clamp)?;
        let text_row = pick_row(&self.text_rows, row, clamp)?;
        let char_idx = match &text_row.chars {
            RowChars::Grid { first } => first + col,
            RowChars::Cols { first, cols } => {
                // the last char starting at or before the column, else the first one shown
                let shown = cols.partition_point(|&(start, _)| start as usize <= col);
                match shown
                    .checked_sub(1)
                    .and_then(|idx| cols.get(idx))
                    .or(cols.first())
                {
                    Some(&(_, char_idx)) => char_idx,
                    None => *first,
                }
            }
        };
        Some(LogicalPosition {
            line_idx: text_row.line_idx,
            char_idx,
            preferred_col: char_idx,
            byte_idx: 0,
        })
    }

    /// The position under a screen cell of the text or the raw panel, `clamp` as for the text
    pub fn copy_position(
        &self,
        side: CopySide,
        x: u16,
        y: u16,
        clamp: bool,
    ) -> Option<LogicalPosition> {
        match side {
            CopySide::Text => self.text_position(x, y, clamp),
            CopySide::Raw => self.raw_position(x, y, clamp),
        }
    }

    /// The raw position (byte) under a screen cell of the raw panel, `clamp` as for the text
    pub fn raw_position(&self, x: u16, y: u16, clamp: bool) -> Option<LogicalPosition> {
        let (col, row) = cell_in(self.raw_area, x, y, clamp)?;
        let stride = self.raw_stride.max(1);
        let col = col + self.raw_pan_x;
        let (line_idx, byte_idx) = match &self.raw_rows {
            RawRows::Lines(rows) => {
                let raw_row = pick_row(rows, row, clamp)?;
                let byte = (col / stride).min(raw_row.byte_count.saturating_sub(1));
                (raw_row.line_idx, raw_row.byte_start + byte)
            }
            &RawRows::Dump {
                top_line,
                width,
                end,
                text_col,
            } => {
                let width = width.max(1) as u64;
                // the rows from the top down to the last line with bytes
                let lines = end.div_ceil(width).saturating_sub(top_line);
                let row = match row as u64 {
                    row if row < lines => row,
                    _ if clamp && lines > 0 => lines - 1,
                    _ => return None,
                };
                let line = top_line + row;
                // a char of the text column is its byte too
                let byte = if col >= text_col {
                    col - text_col
                } else {
                    col / stride
                };
                let offset = (line * width + (byte as u64).min(width - 1)).min(end - 1);
                (line as usize, offset as usize)
            }
        };
        Some(LogicalPosition {
            line_idx,
            char_idx: 0,
            preferred_col: byte_idx,
            byte_idx,
        })
    }
}

/// The cell's column and row in `area`, or with `clamp` the nearest cell of it
fn cell_in(area: Rect, x: u16, y: u16, clamp: bool) -> Option<(usize, usize)> {
    if area.is_empty() {
        return None;
    }
    let inside = area.contains(ratatui::layout::Position::new(x, y));
    if !inside && !clamp {
        return None;
    }
    let col = x.clamp(area.left(), area.right() - 1) - area.left();
    let row = y.clamp(area.top(), area.bottom() - 1) - area.top();
    Some((col as usize, row as usize))
}

/// The row's map, or with `clamp` the nearest row above showing something (else below)
fn pick_row<T>(rows: &[Option<T>], row: usize, clamp: bool) -> Option<&T> {
    if let Some(Some(found)) = rows.get(row) {
        return Some(found);
    }
    if !clamp {
        return None;
    }
    let above = rows[..row.min(rows.len())].iter().rev().flatten().next();
    above.or_else(|| rows.iter().skip(row).flatten().next())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusTarget {
    Terminal,
    LineInput,
    LineHistory,
    Overlay,
}

#[cfg(test)]
#[path = "../tests/app/types.rs"]
mod tests;
