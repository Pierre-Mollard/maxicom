use crossterm::event::{KeyCode, KeyModifiers};
use jiff::Timestamp;

use crate::{
    commands::{Access, jobs::JobId},
    inputs::DialogAction,
    overlays::{OverlayResponse, PopupTarget},
};

/// How far PageUp and PageDown move the selection
const PAGE: usize = 10;

/// An API client as the popup lists it (MAX-286): its connection, the name its `hello` gave
/// and its caller (MAX-323), when it connected, its jobs running with what each waits for, its last command and when,
/// what the user let it do always, whether it is busy and what it narrates (MAX-298)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientRow {
    pub conn: u64,
    pub name: Option<String>,
    pub caller: Option<String>,
    pub since: Timestamp,
    pub jobs: Vec<(JobId, &'static str)>,
    pub last: Option<(String, Timestamp)>,
    pub always: Vec<Access>,
    pub busy: bool,
    pub narration: Option<String>,
}

impl ClientRow {
    /// What the popup and the notices call it: its name, else its connection's number
    pub fn label(&self) -> String {
        match (&self.name, &self.caller) {
            (Some(name), Some(caller)) => format!("'{name}' ({caller})"),
            (Some(name), None) => format!("'{name}'"),
            (None, _) => format!("client {}", self.conn),
        }
    }
}

/// The API clients popup (MAX-286): the clients connected, as they were when it opened. `d`,
/// Delete or its button asks to disconnect the selected one, `y` or Enter does it (its jobs
/// cancelled) and the row goes, `n` or Esc keeps it
#[derive(Debug, Clone, Default)]
pub struct ClientBrowser {
    pub rows: Vec<ClientRow>,
    pub selected: usize,
    /// The row the question is about
    pub confirm: Option<usize>,
}

impl ClientBrowser {
    pub fn new(rows: Vec<ClientRow>) -> Self {
        Self {
            rows,
            selected: 0,
            confirm: None,
        }
    }

    /// The client of connection `from` goes on as `to`: its caller called again (MAX-324)
    pub fn moved(&mut self, from: u64, to: u64) {
        for row in self.rows.iter_mut().filter(|row| row.conn == from) {
            row.conn = to;
        }
    }

    pub fn handle_action(&mut self, action: DialogAction) -> OverlayResponse {
        if let Some(row) = self.confirm {
            return self.handle_confirm(row, action);
        }
        let last = self.rows.len().saturating_sub(1);
        match action {
            DialogAction::Close => return OverlayResponse::Close,
            DialogAction::Up => self.selected = self.selected.saturating_sub(1),
            DialogAction::Down => self.selected = (self.selected + 1).min(last),
            DialogAction::PageUp => self.selected = self.selected.saturating_sub(PAGE),
            DialogAction::PageDown => self.selected = (self.selected + PAGE).min(last),
            DialogAction::Home => self.selected = 0,
            DialogAction::End => self.selected = last,
            DialogAction::Pick(PopupTarget::ClientRow(idx)) => self.selected = idx.min(last),
            DialogAction::Pick(PopupTarget::ClientDisconnect) => self.ask(),
            DialogAction::HandleKey(key)
                if matches!(key.code, KeyCode::Char('d') | KeyCode::Delete)
                    && key.modifiers == KeyModifiers::NONE =>
            {
                self.ask();
            }
            _ => {}
        }
        OverlayResponse::Handled
    }

    /// The question about the selected row, when there is one
    fn ask(&mut self) {
        if self.selected < self.rows.len() {
            self.confirm = Some(self.selected);
        }
    }

    /// The question's answer: yes takes the row off and disconnects its client, no or Esc
    /// only closes the question
    fn handle_confirm(&mut self, row: usize, action: DialogAction) -> OverlayResponse {
        let yes = match action {
            DialogAction::Confirm | DialogAction::Pick(PopupTarget::ClientConfirm) => true,
            DialogAction::Close | DialogAction::Pick(PopupTarget::ClientCancel) => false,
            DialogAction::HandleKey(key) => match key.code {
                KeyCode::Char('y' | 'Y') => true,
                KeyCode::Char('n' | 'N') => false,
                _ => return OverlayResponse::Handled,
            },
            _ => return OverlayResponse::Handled,
        };
        self.confirm = None;
        if !yes || row >= self.rows.len() {
            return OverlayResponse::Handled;
        }
        let gone = self.rows.remove(row);
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        OverlayResponse::DisconnectClient(gone.conn)
    }
}

#[cfg(test)]
#[path = "../tests/overlays/clients.rs"]
mod tests;
