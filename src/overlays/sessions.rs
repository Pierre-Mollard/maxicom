use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::Instant,
};

use crossterm::event::KeyCode;
use ratatui::style::Color;
use tui_input::Input;

use crate::{
    capture::{
        DEFAULT_GROUP_BY, DeleteReport, Direction, GroupLevel, NodeKind, SearchReport, Session,
        SessionNode, clean_session_name, delete_sessions, group_separator, hostname, list_sessions,
        name_finished_session, read_tail_lines, session_list, session_name_notice, session_tree,
        spawn_search,
    },
    clock,
    commands::{query::MAX_COUNT, report::Note},
    configs::ThemeConfig,
    inputs::{DialogAction, dispatch_input_key, paste_into_input},
    link::Address,
    overlays::{OverlayResponse, PopupTarget, copy_path},
    ui::status_bar::write_human,
};

/// How many of the selected session's last text lines the preview keeps: the popup shows the
/// ones that fit
const PREVIEW_LINES: usize = 200;
/// How far PageUp and PageDown move the selection
const PAGE: usize = 10;
/// How many hits the browser's search lists at most, the getters' cap (MAX-221)
const SEARCH_HITS: usize = MAX_COUNT as usize;

/// The browser's search through the sessions (MAX-221): its text being typed, then running on
/// its thread, then its hits
#[derive(Debug, Clone)]
pub enum BrowserSearch {
    Typing(SearchPrompt),
    Running(RunningSearch),
    Hits(SearchHits),
}

/// The search's field: its text, its direction (`/` forward, `?` backward), and whether it
/// reads every session or the selected row's
#[derive(Debug, Clone)]
pub struct SearchPrompt {
    pub input: Input,
    pub direction: Direction,
    pub all: bool,
    pub scope: String,
}

/// A search running: what it searches, in how many sessions, since when; its thread stopped
/// when the browser lets it go (Esc, the browser closed)
#[derive(Debug, Clone)]
pub struct RunningSearch {
    pub text: String,
    pub direction: Direction,
    pub scope: String,
    pub sessions: usize,
    pub started: Instant,
    stop: Arc<AtomicBool>,
    done: Arc<Mutex<Receiver<SearchReport>>>,
}

impl Drop for RunningSearch {
    /// The last copy of it gone (the browser closed or went back to its sessions): its thread
    /// stops between two reads
    fn drop(&mut self) {
        if Arc::strong_count(&self.done) == 1 {
            self.stop.store(true, Ordering::Relaxed);
        }
    }
}

/// A search's hits, one selected
#[derive(Debug, Clone)]
pub struct SearchHits {
    pub text: String,
    pub direction: Direction,
    pub scope: String,
    pub report: SearchReport,
    pub selected: usize,
}

/// The session folder being read on a thread of its own (MAX-320): a slow file system never
/// holds the loop, the browser shows a spinner meanwhile. The sessions to delete are deleted
/// first, `deleting` their count and how many are done
#[derive(Debug, Clone)]
pub struct Listing {
    pub started: Instant,
    pub deleting: Option<(usize, Arc<AtomicUsize>)>,
    done: Arc<Mutex<Receiver<Listed>>>,
}

/// What the listing thread sends: what its delete did, once done, then the folder's sessions
#[derive(Debug)]
pub enum Listed {
    /// the delete done, the folder not read yet
    Deleted(DeleteReport),
    /// the folder read, the thread done
    Sessions(Vec<Session>),
}

impl Listing {
    fn start(dir: PathBuf, delete: Vec<Session>) -> Self {
        let (sender, done) = mpsc::channel();
        let count = Arc::new(AtomicUsize::new(0));
        let deleting = (!delete.is_empty()).then(|| (delete.len(), count.clone()));
        thread::spawn(move || {
            if !delete.is_empty() {
                let _ = sender.send(Listed::Deleted(delete_sessions(&delete, &count)));
            }
            let _ = sender.send(Listed::Sessions(list_sessions(&dir).unwrap_or_default()));
        });
        Self {
            started: Instant::now(),
            deleting,
            done: Arc::new(Mutex::new(done)),
        }
    }

    /// What the thread sent; none while it works (a thread gone read no session)
    fn take(&self) -> Option<Listed> {
        let received = self
            .done
            .lock()
            .map_or(Err(TryRecvError::Disconnected), |done| done.try_recv());
        match received {
            Ok(listed) => Some(listed),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Listed::Sessions(Vec::new())),
        }
    }
}

/// The selected row's last lines being read on a thread of its own (MAX-320): one read at a
/// time, the row selected meanwhile read next, the answer for a row no longer selected dropped
#[derive(Debug, Clone)]
pub struct PreviewRead {
    pub started: Instant,
    done: Arc<Mutex<Receiver<Vec<PreviewLine>>>>,
    next: Option<Vec<PreviewPart>>,
}

impl PreviewRead {
    fn start(parts: Vec<PreviewPart>, started: Instant) -> Self {
        let (sender, done) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(read_preview(parts));
        });
        Self {
            started,
            done: Arc::new(Mutex::new(done)),
            next: None,
        }
    }

    /// The lines once read; none while the thread reads (a thread gone gave none)
    fn take(&self) -> Option<Vec<PreviewLine>> {
        let received = self
            .done
            .lock()
            .map_or(Err(TryRecvError::Disconnected), |done| done.try_recv());
        match received {
            Ok(lines) => Some(lines),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Vec::new()),
        }
    }
}

/// A session of the selected row for its preview, newest first: its index, its `.log`, and the
/// separator under it in a group
#[derive(Debug, Clone)]
pub struct PreviewPart {
    index: usize,
    log: Option<PathBuf>,
    separator: Option<String>,
}

/// How the session browser shows the sessions: as the tree of groups, or newest first
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BrowserView {
    #[default]
    Tree,
    List,
}

impl BrowserView {
    fn other(self) -> Self {
        match self {
            Self::Tree => Self::List,
            Self::List => Self::Tree,
        }
    }
}

/// A row the browser shows: a node of the view, how deep it is, whether it is open, and the
/// row of its parent
#[derive(Debug, Clone, Copy)]
pub struct BrowserRow<'a> {
    pub node: &'a SessionNode,
    pub depth: usize,
    pub open: bool,
    pub parent: Option<usize>,
}

/// A line of the preview: a line of the `.log` of the session at this index, or a separator
/// between the sessions of a group (MAX-202)
#[derive(Debug, Clone, PartialEq)]
pub struct PreviewLine {
    pub text: String,
    pub session: Option<usize>,
}

/// The sessions a delete asks about (MAX-202): all of them, or those of the row named
#[derive(Debug, Clone, PartialEq)]
pub struct ConfirmDelete {
    pub sessions: Vec<usize>,
    pub group: Option<String>,
}

/// The session browser (MAX-148): the session backups of the cache folder as a tree or a list
/// (MAX-202), the selected row's details and last lines. Replays the selected session or group
/// (MAX-166), deletes it or all but the running ones once asked, copies the selected one's log
/// path or the folder's, and reads the folder again. `selected` is a row of `rows`, `open` the
/// keys of the open groups: they stay across a reload. `restored` is the session the history was filled from
/// restore at the next launch. `live` says a replay set the live link aside, which the browser
/// goes back to, and `live_raw` is that link's paused session (MAX-166). `own_raw` is this
/// maxicom's running session, paused or not, the one running session it can name, and `naming` the
/// name being typed for the selected session (MAX-213). `max_size` is the folder's size limit, for
/// its usage in the header (MAX-202). `link_colors` are this machine's saved colors, `host` this
/// machine (MAX-201). The preview is read when the selection changes, not on every frame
#[derive(Debug, Clone)]
pub struct SessionBrowser {
    pub dir: PathBuf,
    pub sessions: Vec<Session>,
    pub tree: Vec<SessionNode>,
    pub list: Vec<SessionNode>,
    pub group_by: Vec<GroupLevel>,
    pub open: HashSet<String>,
    pub view: BrowserView,
    pub selected: usize,
    pub restored: Option<String>,
    pub live: bool,
    pub live_raw: Option<PathBuf>,
    pub own_raw: Option<PathBuf>,
    pub max_size: Option<u64>,
    pub link_colors: Vec<(Address, Color)>,
    pub host: String,
    pub confirm_delete: Option<ConfirmDelete>,
    pub naming: Option<Input>,
    pub preview: Vec<PreviewLine>,
    /// The preview being read, `preview` shown until it is (MAX-320)
    pub preview_read: Option<PreviewRead>,
    pub search: Option<BrowserSearch>,
    /// The folder being read, the rows shown until it is, and the delete's toast for the app
    /// once done (MAX-320)
    pub listing: Option<Listing>,
    pub notice: Option<Note>,
    /// Read once at least: the first reading opens the groups down to `focus`
    listed: bool,
    focus: Option<PathBuf>,
}

impl SessionBrowser {
    pub fn new(dir: PathBuf, restored: Option<String>) -> Self {
        let mut browser = Self {
            dir,
            sessions: Vec::new(),
            tree: Vec::new(),
            list: Vec::new(),
            group_by: DEFAULT_GROUP_BY.to_vec(),
            open: HashSet::new(),
            view: BrowserView::default(),
            selected: 0,
            restored,
            live: false,
            live_raw: None,
            own_raw: None,
            max_size: None,
            link_colors: Vec::new(),
            host: hostname(),
            confirm_delete: None,
            naming: None,
            preview: Vec::new(),
            preview_read: None,
            search: None,
            listing: None,
            notice: None,
            listed: false,
            focus: None,
        };
        browser.reload();
        browser
    }

    /// The time levels of the tree, as `sessions.group_by` says
    pub fn with_group_by(mut self, group_by: Vec<GroupLevel>) -> Self {
        self.group_by = group_by;
        self.build();
        self
    }

    /// The session whose `.raw` is `raw` selected, the live one, with only the groups down to it
    /// open so it shows as a leaf (MAX-202). Without it, the newest device stays open and its row
    /// selected
    pub fn with_focus(mut self, raw: Option<&Path>) -> Self {
        if self.listed {
            self.focus_on(raw);
        } else {
            // once the folder is read
            self.focus = raw.map(Path::to_path_buf);
        }
        self
    }

    /// The first reading of the folder: down to the focus, else the newest device's groups
    /// open, its first row selected
    fn open_first(&mut self) {
        let focus = self.focus.take();
        if self.focus_on(focus.as_deref()) {
            return;
        }
        // the newest device's months at once: most folders have one device
        let first_group = self.tree.iter().find(|node| !node.children.is_empty());
        self.open.extend(first_group.map(|node| node.key.clone()));
        self.select(0);
    }

    /// `with_focus` on the sessions read: false, nothing changed, when `raw` isn't one
    fn focus_on(&mut self, raw: Option<&Path>) -> bool {
        let index = raw.and_then(|raw| {
            let is_it = |session: &Session| session.raw_path() == Some(raw);
            self.sessions.iter().position(is_it)
        });
        let Some(index) = index else {
            return false;
        };
        self.open.clear();
        let mut nodes = self.tree.as_slice();
        while let Some(node) = nodes.iter().find(|node| node.sessions.contains(&index)) {
            if node.children.is_empty() {
                break;
            }
            self.open.insert(node.key.clone());
            nodes = &node.children;
        }
        self.select(self.row_holding(index).unwrap_or(0));
        true
    }

    /// A replay set the live link aside: the browser can go back to it, and `raw` is its
    /// session's `.raw` (none without a session backup)
    pub fn with_live(mut self, raw: Option<PathBuf>) -> Self {
        self.live = true;
        self.live_raw = raw;
        self
    }

    /// This maxicom's running session, whose name goes through its recording (MAX-213)
    pub fn with_own_session(mut self, raw: Option<&Path>) -> Self {
        self.own_raw = raw.map(Path::to_path_buf);
        self
    }

    /// This machine's saved colors (MAX-201)
    pub fn with_link_colors(mut self, colors: Vec<(Address, Color)>) -> Self {
        self.link_colors = colors;
        self
    }

    /// A session's color: the one its address is saved with, when it was recorded on this
    /// machine (MAX-201), else the palette's by its port
    pub fn link_color(&self, session: &Session, theme: &ThemeConfig) -> Color {
        let device = session.meta.as_ref().map(|meta| &meta.device);
        let device = device.filter(|device| device.host.eq_ignore_ascii_case(&self.host));
        device
            .and_then(|device| {
                (self.link_colors.iter()).find(|(address, _)| *address == device.address)
            })
            .map_or_else(
                || theme.palette.link_color(session.port_tag()),
                |(_, color)| *color,
            )
    }

    /// The folder's size limit, none for no limit
    pub fn with_max_size(mut self, max_size: Option<u64>) -> Self {
        self.max_size = max_size;
        self
    }

    /// How full the folder is, and since when it holds sessions (MAX-202): `186MB / 200MB ·
    /// oldest 2026-10-13`, without the limit when there is none
    pub fn usage(&self) -> String {
        let used: u64 = self.sessions.iter().map(|session| session.size).sum();
        let mut usage = size(used);
        if let Some(max) = self.max_size {
            usage.push_str(&format!(" / {}", size(max)));
        }
        let oldest = (self.sessions.iter())
            .filter_map(|session| session.started)
            .min();
        if let Some(oldest) = oldest {
            usage.push_str(&format!(" · oldest {}", clock::format(oldest, "%Y-%m-%d")));
        }
        usage
    }

    /// The rows on show: the view's nodes, with the children of the open ones
    pub fn rows(&self) -> Vec<BrowserRow<'_>> {
        let nodes = match self.view {
            BrowserView::Tree => &self.tree,
            BrowserView::List => &self.list,
        };
        let mut rows = Vec::new();
        self.push_rows(nodes, 0, None, &mut rows);
        rows
    }

    fn push_rows<'a>(
        &'a self,
        nodes: &'a [SessionNode],
        depth: usize,
        parent: Option<usize>,
        rows: &mut Vec<BrowserRow<'a>>,
    ) {
        for node in nodes {
            let row = rows.len();
            let open = self.open.contains(&node.key);
            rows.push(BrowserRow {
                node,
                depth,
                open,
                parent,
            });
            if open {
                self.push_rows(&node.children, depth + 1, Some(row), rows);
            }
        }
    }

    pub fn selected_row(&self) -> Option<BrowserRow<'_>> {
        self.rows().get(self.selected).copied()
    }

    /// The session of the selected row, none on a group
    pub fn selected_session(&self) -> Option<&Session> {
        let row = self.selected_row()?;
        match row.node.kind {
            NodeKind::Session => self.sessions.get(*row.node.sessions.first()?),
            _ => None,
        }
    }

    /// The key of the selected row when it is a group
    fn selected_group(&self) -> Option<String> {
        let row = self.selected_row()?;
        (row.node.kind != NodeKind::Session).then(|| row.node.key.clone())
    }

    /// The deepest row on show holding the session at `index`: itself, or the closed group
    /// that hides it
    fn row_holding(&self, index: usize) -> Option<usize> {
        (self.rows().iter()).rposition(|row| row.node.sessions.contains(&index))
    }

    /// What deleting the sessions at `indexes` would remove: those not running, and their size
    pub fn deletable_in(&self, indexes: &[usize]) -> (usize, u64) {
        let sessions = indexes.iter().map(|&index| &self.sessions[index]);
        let deletable = sessions.filter(|session| !session.running);
        deletable.fold((0, 0), |(count, size), session| {
            (count + 1, size + session.size)
        })
    }

    /// Builds the views from the sessions
    fn build(&mut self) {
        self.tree = session_tree(&self.sessions, &self.group_by);
        self.list = session_list(&self.sessions);
    }

    /// Reads the folder again on a thread (MAX-320), the rows shown until it is read
    pub fn reload(&mut self) {
        self.read_folder(Vec::new());
    }

    /// Deletes `delete` on a thread, then reads the folder (MAX-320). A delete running reads it
    /// once done: nothing else starts meanwhile
    fn read_folder(&mut self, delete: Vec<Session>) {
        if self.is_deleting() {
            return;
        }
        self.listing = Some(Listing::start(self.dir.clone(), delete));
        // the tests read it at once; `listing_never_holds_the_browser` the wait
        #[cfg(test)]
        while self.listing.is_some() {
            self.poll();
        }
    }

    fn is_deleting(&self) -> bool {
        (self.listing.as_ref()).is_some_and(|listing| listing.deleting.is_some())
    }

    /// The folder read, its rows shown when it is, then the preview: true when the screen
    /// changes, the spinner turning meanwhile
    pub fn poll(&mut self) -> bool {
        let reading = self.listing.is_some() || self.preview_read.is_some();
        while let Some(listing) = &mut self.listing
            && let Some(listed) = listing.take()
        {
            match listed {
                // the toast at once, the rows once the folder is read
                Listed::Deleted(report) => {
                    listing.deleting = None;
                    self.notice = Some(deleted_note(report));
                }
                Listed::Sessions(sessions) => {
                    self.listing = None;
                    self.show(sessions);
                }
            }
        }
        self.poll_preview();
        self.poll_search() || reading
    }

    /// The preview read shown, unless another row was selected meanwhile: that one is read then
    fn poll_preview(&mut self) {
        let Some(read) = &mut self.preview_read else {
            return;
        };
        let Some(lines) = read.take() else {
            return;
        };
        match read.next.take() {
            Some(next) => *read = PreviewRead::start(next, read.started),
            None => {
                self.preview = lines;
                self.preview_read = None;
            }
        }
    }

    /// The sessions read, the groups staying open and the same row staying selected when it is
    /// still there, else the row holding its newest session
    fn show(&mut self, sessions: Vec<Session>) {
        let kept = self.selected_row().map(|row| {
            let newest = row.node.sessions.last();
            let stem = newest.map(|&index| self.sessions[index].stem.clone());
            (row.node.key.clone(), stem)
        });
        self.sessions = sessions;
        // its lines name sessions by their index in the old list
        self.preview.clear();
        self.build();
        if !self.listed {
            self.listed = true;
            self.open_first();
            return;
        }
        let kept = kept.and_then(|(key, stem)| {
            let same_key = self.rows().iter().position(|row| row.node.key == key);
            same_key.or_else(|| {
                let stem = stem?;
                let index = self.sessions.iter().position(|s| s.stem == stem)?;
                self.row_holding(index)
            })
        });
        self.select(kept.unwrap_or(self.selected));
    }

    fn select(&mut self, idx: usize) {
        self.selected = idx.min(self.rows().len().saturating_sub(1));
        let parts = self.preview_parts();
        match &mut self.preview_read {
            Some(read) => read.next = Some(parts),
            None => self.preview_read = Some(PreviewRead::start(parts, Instant::now())),
        }
    }

    /// What the selected row's preview reads: its sessions newest first, a separator under each
    /// in a group (MAX-202)
    fn preview_parts(&self) -> Vec<PreviewPart> {
        let Some(row) = self.selected_row() else {
            return Vec::new();
        };
        let group = row.node.kind != NodeKind::Session;
        (row.node.sessions.iter().rev())
            .map(|&index| {
                let session = &self.sessions[index];
                PreviewPart {
                    index,
                    log: session.text_path().map(Path::to_path_buf),
                    separator: group.then(|| group_separator(session)),
                }
            })
            .collect()
    }

    /// Tree to list and back, on the row holding the selected row's newest session
    fn switch_view(&mut self) {
        let newest = self.selected_row();
        let newest = newest.and_then(|row| row.node.sessions.last().copied());
        self.view = self.view.other();
        let kept = newest.and_then(|index| self.row_holding(index));
        self.select(kept.unwrap_or(0));
    }

    fn open_selected(&mut self) {
        self.open.extend(self.selected_group());
    }

    fn toggle_selected(&mut self) {
        if let Some(key) = self.selected_group()
            && !self.open.remove(&key)
        {
            self.open.insert(key);
        }
    }

    /// Closes the selected group when it is open, else goes to its parent
    fn close_selected(&mut self) {
        let Some(row) = self.selected_row() else {
            return;
        };
        let (key, open, parent) = (row.node.key.clone(), row.open, row.parent);
        if open {
            self.open.remove(&key);
        } else if let Some(parent) = parent {
            self.select(parent);
        }
    }

    pub fn handle_action(&mut self, action: DialogAction) -> OverlayResponse {
        if self.confirm_delete.is_some() {
            return self.handle_confirm(action);
        }
        if self.naming.is_some() {
            return self.handle_naming(action);
        }
        if self.search.is_some() {
            return self.handle_search(action);
        }
        let last = self.rows().len().saturating_sub(1);
        match action {
            DialogAction::Close => return OverlayResponse::Close,
            DialogAction::Up => self.select(self.selected.saturating_sub(1)),
            DialogAction::Down => self.select((self.selected + 1).min(last)),
            DialogAction::PageUp => self.select(self.selected.saturating_sub(PAGE)),
            DialogAction::PageDown => self.select((self.selected + PAGE).min(last)),
            DialogAction::Home => self.select(0),
            DialogAction::End => self.select(last),
            DialogAction::ScrollTo(first, view) => {
                self.select(selected_for_top(self.selected, first, view));
            }
            DialogAction::Right => self.open_selected(),
            DialogAction::Left => self.close_selected(),
            // a click selects, a click on the selected group opens or closes it
            DialogAction::Pick(PopupTarget::SessionRow(idx))
                if idx == self.selected && self.selected_group().is_some() =>
            {
                self.toggle_selected();
            }
            DialogAction::Pick(PopupTarget::SessionRow(idx)) => self.select(idx),
            DialogAction::Confirm if self.selected_group().is_some() => self.toggle_selected(),
            DialogAction::Confirm | DialogAction::Pick(PopupTarget::SessionReplay) => {
                return self.replay_selected();
            }
            DialogAction::Pick(PopupTarget::SessionBackToLive) => return self.back_to_live(),
            DialogAction::Pick(PopupTarget::SessionDelete) => return self.delete_selected(),
            DialogAction::Pick(PopupTarget::SessionDeleteAll) => return self.ask_delete_all(),
            DialogAction::Pick(PopupTarget::SessionName) => return self.ask_name(),
            DialogAction::Pick(PopupTarget::SessionView) => self.switch_view(),
            DialogAction::Pick(PopupTarget::SessionCopyLog) => return self.copy_log_path(),
            DialogAction::Pick(PopupTarget::SessionCopyFolder) => {
                return copy_path(&self.dir, "folder");
            }
            DialogAction::Pick(PopupTarget::SessionReload) => return self.reload_folder(),
            DialogAction::Pick(PopupTarget::SessionSearch) => self.ask_search(Direction::Forward),
            DialogAction::HandleKey(key) => match key.code {
                KeyCode::Char('/') => self.ask_search(Direction::Forward),
                KeyCode::Char('?') => self.ask_search(Direction::Backward),
                KeyCode::Char('p') => return self.replay_selected(),
                KeyCode::Char('L') => return self.back_to_live(),
                KeyCode::Char('d') | KeyCode::Delete => return self.delete_selected(),
                KeyCode::Char('D') => return self.ask_delete_all(),
                KeyCode::Char('n') => return self.ask_name(),
                KeyCode::Char('s') => self.switch_view(),
                KeyCode::Char('c') => return self.copy_log_path(),
                KeyCode::Char('C') => return copy_path(&self.dir, "folder"),
                KeyCode::Char('r') => return self.reload_folder(),
                _ => {}
            },
            _ => {}
        }
        OverlayResponse::Handled
    }

    /// Whether the search's field takes the keys typed (MAX-221)
    pub fn typing_search(&self) -> bool {
        matches!(self.search, Some(BrowserSearch::Typing(_)))
    }

    /// The search's field, in `direction`, on the selected row's sessions (MAX-221); on every
    /// session from a running session's row, as the browser opens on its own: that session's
    /// hits couldn't be replayed. Tab gives it alone
    fn ask_search(&mut self, direction: Direction) {
        let scope =
            (self.selected_row()).map_or("every session".to_string(), |row| match row.node.kind {
                NodeKind::Session => "this session".to_string(),
                _ => row.node.label.clone(),
            });
        self.search = Some(BrowserSearch::Typing(SearchPrompt {
            input: Input::default(),
            direction,
            all: self.selected_row().is_none()
                || self
                    .selected_session()
                    .is_some_and(|session| session.running),
            scope,
        }));
    }

    /// The search's keys (MAX-221). Typing: Enter starts it, Tab switches between the selected
    /// row and every session, Esc closes the field. Running: Esc stops it. Its hits: the moves,
    /// Enter replays the session up to the hit selected, Esc goes back to the sessions
    fn handle_search(&mut self, action: DialogAction) -> OverlayResponse {
        match &mut self.search {
            Some(BrowserSearch::Typing(prompt)) => match action {
                DialogAction::Confirm | DialogAction::Pick(PopupTarget::SessionConfirm) => {
                    self.start_search();
                }
                DialogAction::Close | DialogAction::Pick(PopupTarget::SessionCancel) => {
                    self.search = None;
                }
                DialogAction::CycleNext | DialogAction::Pick(PopupTarget::SessionSearchScope) => {
                    prompt.all = !prompt.all;
                }
                DialogAction::HandleKey(key) if key.code == KeyCode::Tab => {
                    prompt.all = !prompt.all
                }
                DialogAction::HandleKey(key) => {
                    dispatch_input_key(&mut prompt.input, key);
                }
                DialogAction::Paste(text) => paste_into_input(&mut prompt.input, &text),
                _ => {}
            },
            Some(BrowserSearch::Running(_)) => {
                if let DialogAction::Close | DialogAction::Pick(PopupTarget::SessionCancel) = action
                {
                    self.search = None;
                }
            }
            Some(BrowserSearch::Hits(hits)) => {
                let last = hits.report.hits.len().saturating_sub(1);
                let selected = &mut hits.selected;
                match action {
                    DialogAction::Close | DialogAction::Pick(PopupTarget::SessionCancel) => {
                        self.search = None;
                    }
                    DialogAction::Up => *selected = selected.saturating_sub(1),
                    DialogAction::Down => *selected = (*selected + 1).min(last),
                    DialogAction::PageUp => *selected = selected.saturating_sub(PAGE),
                    DialogAction::PageDown => *selected = (*selected + PAGE).min(last),
                    DialogAction::Home => *selected = 0,
                    DialogAction::End => *selected = last,
                    DialogAction::ScrollTo(first, view) => {
                        *selected = selected_for_top(*selected, first, view).min(last);
                    }
                    DialogAction::Pick(PopupTarget::SessionHit(idx)) if idx == *selected => {
                        return self.replay_hit();
                    }
                    DialogAction::Pick(PopupTarget::SessionHit(idx)) => *selected = idx.min(last),
                    DialogAction::Confirm | DialogAction::Pick(PopupTarget::SessionConfirm) => {
                        return self.replay_hit();
                    }
                    _ => {}
                }
            }
            None => {}
        }
        OverlayResponse::Handled
    }

    /// The text typed searched on its thread, in the selected row's sessions or in all of them;
    /// nothing typed closes the field
    fn start_search(&mut self) {
        let Some(BrowserSearch::Typing(prompt)) = self.search.take() else {
            return;
        };
        let text = prompt.input.value().to_string();
        if text.trim().is_empty() {
            return;
        }
        let sessions: Vec<Session> = match (prompt.all, self.selected_row()) {
            (false, Some(row)) => (row.node.sessions.iter())
                .map(|&index| self.sessions[index].clone())
                .collect(),
            _ => self.sessions.clone(),
        };
        let scope = match prompt.all {
            true => "every session".to_string(),
            false => prompt.scope,
        };
        let count = sessions.len();
        let stop = Arc::new(AtomicBool::new(false));
        let done = spawn_search(
            move || sessions,
            text.clone(),
            prompt.direction,
            0..SEARCH_HITS,
            Arc::clone(&stop),
        );
        self.search = Some(BrowserSearch::Running(RunningSearch {
            text,
            direction: prompt.direction,
            scope,
            sessions: count,
            started: Instant::now(),
            stop,
            done: Arc::new(Mutex::new(done)),
        }));
    }

    /// The running search's hits taken once its thread sent them (MAX-221). Whether a search
    /// runs or just ended: the wheel turns, the screen changes
    pub fn poll_search(&mut self) -> bool {
        let Some(BrowserSearch::Running(running)) = &self.search else {
            return false;
        };
        let received = match running.done.lock() {
            Ok(done) => done.try_recv(),
            Err(_) => Err(TryRecvError::Disconnected),
        };
        let report = match received {
            Ok(report) => report,
            Err(TryRecvError::Empty) => return true,
            // the thread gone without a report: nothing found
            Err(TryRecvError::Disconnected) => SearchReport::default(),
        };
        let hits = SearchHits {
            text: running.text.clone(),
            direction: running.direction,
            scope: running.scope.clone(),
            report,
            selected: 0,
        };
        self.search = Some(BrowserSearch::Hits(hits));
        true
    }

    /// The hit selected, its session replayed up to its line (MAX-221). Not a session still
    /// running, as a replay refuses it
    fn replay_hit(&self) -> OverlayResponse {
        let Some(BrowserSearch::Hits(hits)) = &self.search else {
            return OverlayResponse::Handled;
        };
        let Some(hit) = hits.report.hits.get(hits.selected) else {
            return OverlayResponse::Handled;
        };
        let Some(session) = self
            .sessions
            .iter()
            .find(|session| session.stem == hit.stem)
        else {
            return notify("This session is gone: reload the folder".to_string(), true);
        };
        if session.running {
            return notify("A running session can't be replayed".to_string(), true);
        }
        OverlayResponse::ReplayHit {
            session: Box::new(session.clone()),
            end: hit.end,
        }
    }

    /// The question before deleting all: yes deletes, no or Esc only closes the question
    fn handle_confirm(&mut self, action: DialogAction) -> OverlayResponse {
        let yes = match action {
            DialogAction::Confirm | DialogAction::Pick(PopupTarget::SessionConfirm) => true,
            DialogAction::Close | DialogAction::Pick(PopupTarget::SessionCancel) => false,
            DialogAction::HandleKey(key) => match key.code {
                KeyCode::Char('y' | 'Y') => true,
                KeyCode::Char('n' | 'N') => false,
                _ => return OverlayResponse::Handled,
            },
            _ => return OverlayResponse::Handled,
        };
        match self.confirm_delete.take() {
            Some(confirm) if yes => self.delete_confirmed(&confirm.sessions),
            _ => OverlayResponse::Handled,
        }
    }

    /// The name's field on the selected session, with its name (MAX-213). Only a session has one:
    /// a group is a view, its periods change as sessions are pruned. Nor one without a meta to
    /// keep it, or running in another maxicom, whose recording rewrites its meta
    fn ask_name(&mut self) -> OverlayResponse {
        let Some(session) = self.selected_session() else {
            return notify("Only a session has a name".to_string(), false);
        };
        let Some(meta) = &session.meta else {
            return notify("This session has no meta file for a name".to_string(), true);
        };
        if session.running && session.raw_path() != self.own_raw.as_deref() {
            return notify(
                "Name this session in the maxicom running it".to_string(),
                true,
            );
        }
        let name = meta.name.clone().unwrap_or_default();
        self.naming = Some(Input::new(name));
        OverlayResponse::Handled
    }

    /// The name typed: Enter or its button saves it, Esc or its button leaves it as it was
    fn handle_naming(&mut self, action: DialogAction) -> OverlayResponse {
        match action {
            DialogAction::Confirm | DialogAction::Pick(PopupTarget::SessionConfirm) => {
                return self.save_name();
            }
            DialogAction::Close | DialogAction::Pick(PopupTarget::SessionCancel) => {
                self.naming = None;
            }
            DialogAction::HandleKey(key) => {
                if let Some(input) = &mut self.naming {
                    dispatch_input_key(input, key);
                }
            }
            DialogAction::Paste(text) => {
                if let Some(input) = &mut self.naming {
                    paste_into_input(input, &text);
                }
            }
            _ => {}
        }
        OverlayResponse::Handled
    }

    /// The name typed in the selected session's meta, through the app for this maxicom's running
    /// session, whose recording holds it. Empty, it takes the name away
    fn save_name(&mut self) -> OverlayResponse {
        let Some(input) = self.naming.take() else {
            return OverlayResponse::Handled;
        };
        let Some(session) = self.selected_session() else {
            return OverlayResponse::Handled;
        };
        if session.running {
            return OverlayResponse::NameRunningSession(input.value().to_string());
        }
        let name = clean_session_name(input.value());
        let result = name_finished_session(session, name.clone());
        self.reload();
        match result {
            Ok(()) => notify(session_name_notice(name.as_deref()), false),
            Err(err) => notify(format!("Session not named: {err}"), true),
        }
    }

    /// The selected session's `.raw` to replay, with its meta's encoding and line settings. Not a
    /// session still running, here or in another maxicom: its session backup grows, and on Windows
    /// its lock keeps it from being read. The live link's own session, which a replay paused, goes
    /// back to it instead
    fn replay_selected(&self) -> OverlayResponse {
        let Some(session) = self.selected_session() else {
            return self.replay_selected_group();
        };
        if session.running {
            let raw = session.raw_path();
            if self
                .live_raw
                .as_deref()
                .is_some_and(|live| raw == Some(live))
            {
                return OverlayResponse::StopReplay;
            }
            return notify("A running session can't be replayed".to_string(), true);
        }
        match session.raw_path() {
            Some(path) => OverlayResponse::ReplaySession {
                path: path.to_path_buf(),
                device: session.meta.as_ref().map(|meta| meta.device.clone()),
            },
            None => notify(
                "This session has no raw capture to replay".to_string(),
                true,
            ),
        }
    }

    /// The finished sessions of the selected group with a `.raw`, oldest first, to load at once:
    /// a group with the running session stops just before it (MAX-202)
    fn replay_selected_group(&self) -> OverlayResponse {
        let Some(row) = self.selected_row() else {
            return OverlayResponse::Handled;
        };
        let sessions: Vec<Session> = (row.node.sessions.iter())
            .map(|&index| &self.sessions[index])
            .filter(|session| !session.running && session.raw_path().is_some())
            .cloned()
            .collect();
        if sessions.is_empty() {
            return notify(
                "This group has no finished session to replay".to_string(),
                true,
            );
        }
        OverlayResponse::ReplayGroup(sessions)
    }

    /// The replay stops and the live link it set aside comes back, as `replay-stop` does;
    /// nothing without one
    fn back_to_live(&self) -> OverlayResponse {
        if self.live {
            OverlayResponse::StopReplay
        } else {
            OverlayResponse::Handled
        }
    }

    /// The question before deleting the selected session or group: a delete can't be undone. A
    /// running session is refused at once, as there's nothing to ask
    fn delete_selected(&mut self) -> OverlayResponse {
        if self
            .selected_session()
            .is_some_and(|session| session.running)
        {
            return notify("A running session can't be deleted".to_string(), true);
        }
        self.ask_delete_selected()
    }

    /// Reads the folder again, for files changed or removed out of the app (MAX-154)
    fn reload_folder(&mut self) -> OverlayResponse {
        self.reload();
        notify(
            format!("Reloaded: {}", sessions(self.sessions.len())),
            false,
        )
    }

    fn copy_log_path(&self) -> OverlayResponse {
        match self.selected_session().and_then(Session::text_path) {
            Some(path) => copy_path(path, "session log"),
            None => notify("No session log to copy".to_string(), false),
        }
    }

    fn ask_delete_all(&mut self) -> OverlayResponse {
        self.ask_delete(ConfirmDelete {
            sessions: (0..self.sessions.len()).collect(),
            group: None,
        })
    }

    /// The question before deleting the selected row's sessions, naming it (MAX-202)
    fn ask_delete_selected(&mut self) -> OverlayResponse {
        let Some(row) = self.selected_row() else {
            return OverlayResponse::Handled;
        };
        let confirm = ConfirmDelete {
            sessions: row.node.sessions.clone(),
            group: Some(row.node.label.clone()),
        };
        self.ask_delete(confirm)
    }

    fn ask_delete(&mut self, confirm: ConfirmDelete) -> OverlayResponse {
        if self.is_deleting() {
            return notify("Still deleting".to_string(), false);
        }
        if self.deletable_in(&confirm.sessions).0 == 0 {
            return notify("No session to delete".to_string(), false);
        }
        self.confirm_delete = Some(confirm);
        OverlayResponse::Handled
    }

    /// Deletes on the listing thread (MAX-320): the rows stay until it's done, then a toast says
    /// what it did
    fn delete_confirmed(&mut self, indexes: &[usize]) -> OverlayResponse {
        let entries: Vec<Session> = (indexes.iter())
            .map(|&index| self.sessions[index].clone())
            .collect();
        self.read_folder(entries);
        OverlayResponse::Handled
    }
}

/// The selected row's last text lines, at most `PREVIEW_LINES`: a session's, or a group's,
/// oldest first, a separator after each session. Read from the newest back, so a big group costs
/// what the preview shows (MAX-202)
fn read_preview(parts: Vec<PreviewPart>) -> Vec<PreviewLine> {
    let mut left = PREVIEW_LINES;
    let mut read = Vec::new();
    for part in parts {
        if left == 0 {
            break;
        }
        let separators = usize::from(part.separator.is_some());
        let tail = (part.log.as_deref())
            .and_then(|log| read_tail_lines(log, left - separators).ok())
            .unwrap_or_default();
        let mut lines: Vec<PreviewLine> = String::from_utf8_lossy(&tail)
            .lines()
            .map(|line| PreviewLine {
                text: line.to_string(),
                session: Some(part.index),
            })
            .collect();
        lines.extend(part.separator.map(|text| PreviewLine {
            text,
            session: None,
        }));
        left = left.saturating_sub(lines.len());
        read.push(lines);
    }
    read.into_iter().rev().flatten().collect()
}

/// The toast of a delete: how many sessions and how much, the running ones kept, an error
fn deleted_note(report: DeleteReport) -> Note {
    let mut message = format!(
        "Deleted {} ({})",
        sessions(report.deleted),
        size(report.size)
    );
    if report.running > 0 {
        message.push_str(&format!(", {} running kept", report.running));
    }
    match report.error {
        Some(err) => Note::warn(format!("{message}; one failed: {err}")),
        None => Note::info(message),
    }
}

/// `n` sessions, `1 session`
pub fn sessions(n: usize) -> String {
    if n == 1 {
        "1 session".to_string()
    } else {
        format!("{n} sessions")
    }
}

/// A size as the status bar writes it, with its unit
pub fn size(bytes: u64) -> String {
    let mut out = String::new();
    write_human(&mut out, bytes);
    out.push('B');
    out
}

fn notify(message: String, warn: bool) -> OverlayResponse {
    OverlayResponse::HandledNotify { message, warn }
}

/// The selection that shows a list from row `first`, `view` rows shown (MAX-221): a list shows
/// its selection on its last row once scrolled, and from its first row while the selection is
/// in its first `view` rows, where it stays
fn selected_for_top(selected: usize, first: usize, view: usize) -> usize {
    match first {
        0 => selected.min(view.saturating_sub(1)),
        first => first + view.saturating_sub(1),
    }
}

#[cfg(test)]
#[path = "../tests/overlays/sessions.rs"]
mod tests;
