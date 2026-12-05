use std::{cell::Cell, collections::HashMap};

use crossterm::event::KeyCode;

use crate::{
    configs::{KeyBindingAction, links::SavedLink},
    inputs::DialogAction,
    link::{
        Address, LinkConfig, LinkKind, Protocol,
        local::{self, TcpBridge, VirtualPty},
        probe::ProbeState,
        serial::{self, PortDetails},
    },
    overlays::{OverlayResponse, PopupTarget},
};

/// How far PageUp and PageDown move the selection
const PAGE: usize = 10;

/// The directory (MAX-181), as minicom's dialing directory, in four tabs (MAX-185): the saved
/// links of this machine, by name with their line settings, or why `links.toml` didn't load;
/// the serial ports the system lists; the virtual ports programs made (MAX-312, socat's or
/// QEMU's ptys, by their link); the TCP bridges to a serial port listening here (ser2net,
/// socat's `tcp-listen`, QEMU's `-serial tcp`), never tested by a connection: one serving a
/// single client would end with it. Each tab has its selection, on the link or the device
/// in use when listed. Enter, the button or a click on the selected row opens the selected
/// one: a port as `open` does (its line settings kept), a link with its own (a TCP link has
/// none). `opening` holds the address until it's open, which closes the directory, or its
/// error in `tests`. `s` saves the link in use from the saved links, the selected port from
/// the ports, in the link form filled from it; on the saved links `n` adds one and `e` edits
/// the selected one in the same form, `x` or Del deletes it, asked first. Tab, Shift-Tab, Left
/// and Right switch tabs. On the ports, the virtual ones and the bridges, `r` lists them
/// again, the selection kept on its name.
/// `t` tests the links of both tabs, each one's last result in `tests` by address (`None`
/// while it runs, MAX-186). The ports' `details` are read with the list (MAX-188), and their
/// `aliases`, udev's names for them, the stablest first (MAX-312). `width` is
/// the widest the popup was drawn: it doesn't shrink while open, as a state gets shorter
#[derive(Debug, Clone)]
pub struct Directory {
    pub tab: DirectoryTab,
    pub links: Result<Vec<(SavedLink, LinkConfig)>, String>,
    pub link_selected: usize,
    pub ports: Vec<String>,
    pub details: HashMap<String, PortDetails>,
    pub aliases: HashMap<String, Vec<String>>,
    pub selected: usize,
    pub virtuals: Vec<VirtualPty>,
    pub virtual_selected: usize,
    pub bridges: Vec<TcpBridge>,
    pub bridge_selected: usize,
    pub tests: HashMap<String, Option<ProbeState>>,
    pub opening: Option<String>,
    pub width: Cell<u16>,
}

/// A tab of the directory, in their order
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectoryTab {
    /// the links saved in `links.toml` for this machine
    Saved,
    /// the serial ports the system lists
    Ports,
    /// the virtual ports programs made (MAX-312)
    Virtual,
    /// the TCP bridges to a serial port listening on this machine (MAX-312)
    Bridges,
}

impl DirectoryTab {
    /// The tabs in their order
    pub const ALL: [DirectoryTab; 4] = [
        DirectoryTab::Saved,
        DirectoryTab::Ports,
        DirectoryTab::Virtual,
        DirectoryTab::Bridges,
    ];
}

impl Directory {
    pub fn new(ports: Vec<String>, current: &Address) -> Self {
        let mut directory = Self {
            tab: DirectoryTab::Ports,
            links: Ok(Vec::new()),
            link_selected: 0,
            ports: Vec::new(),
            details: HashMap::new(),
            aliases: HashMap::new(),
            selected: 0,
            virtuals: Vec::new(),
            virtual_selected: 0,
            bridges: Vec::new(),
            bridge_selected: 0,
            tests: HashMap::new(),
            opening: None,
            width: Cell::new(0),
        };
        directory.set_ports(ports, Some(&current.to_string()));
        directory.set_virtuals(local::virtual_ptys(), Some(&current.to_string()));
        directory.set_bridges(local::tcp_bridges(), Some(&current.to_string()));
        // no port listed: on the virtual ones, else the bridges, when there are some (MAX-312)
        if directory.ports.is_empty() {
            if !directory.virtuals.is_empty() {
                directory.tab = DirectoryTab::Virtual;
            } else if !directory.bridges.is_empty() {
                directory.tab = DirectoryTab::Bridges;
            }
        }
        directory
    }

    /// The saved links, the tab on them when there's one or an error to show
    pub fn with_links(
        mut self,
        links: Result<Vec<(SavedLink, LinkConfig)>, String>,
        current: &Address,
    ) -> Self {
        if links.as_ref().map_or(true, |links| !links.is_empty()) {
            self.tab = DirectoryTab::Saved;
        }
        let in_use = links
            .as_ref()
            .ok()
            .and_then(|links| (links.iter()).position(|(_, config)| config.address == *current));
        self.link_selected = in_use.unwrap_or(0);
        self.links = links;
        self
    }

    /// No port listed, no virtual one, no bridge and no link saved; a links file that fails
    /// to read isn't empty: the directory says why (MAX-307)
    pub fn is_empty(&self) -> bool {
        self.ports.is_empty()
            && self.virtuals.is_empty()
            && self.bridges.is_empty()
            && self.links.as_ref().is_ok_and(Vec::is_empty)
    }

    /// The rows of the tab shown
    fn len(&self) -> usize {
        match self.tab {
            DirectoryTab::Saved => self.links.as_ref().map_or(0, Vec::len),
            DirectoryTab::Ports => self.ports.len(),
            DirectoryTab::Virtual => self.virtuals.len(),
            DirectoryTab::Bridges => self.bridges.len(),
        }
    }

    /// The selection of the tab shown
    pub fn selection(&self) -> usize {
        match self.tab {
            DirectoryTab::Saved => self.link_selected,
            DirectoryTab::Ports => self.selected,
            DirectoryTab::Virtual => self.virtual_selected,
            DirectoryTab::Bridges => self.bridge_selected,
        }
    }

    fn select(&mut self, idx: usize) {
        let idx = idx.min(self.len().saturating_sub(1));
        match self.tab {
            DirectoryTab::Saved => self.link_selected = idx,
            DirectoryTab::Ports => self.selected = idx,
            DirectoryTab::Virtual => self.virtual_selected = idx,
            DirectoryTab::Bridges => self.bridge_selected = idx,
        }
    }

    /// The next tab, or the one before, round
    fn cycle_tab(&mut self, forward: bool) {
        let tabs = DirectoryTab::ALL;
        let at = tabs.iter().position(|tab| *tab == self.tab).unwrap_or(0);
        let step = if forward { 1 } else { tabs.len() - 1 };
        self.tab = tabs[(at + step) % tabs.len()];
    }

    /// The ports listed again, the selection on `keep` while it's there
    fn set_ports(&mut self, ports: Vec<String>, keep: Option<&str>) {
        let kept = keep.and_then(|name| ports.iter().position(|port| port == name));
        self.selected = kept.unwrap_or(self.selected.min(ports.len().saturating_sub(1)));
        self.details = serial::port_details(&ports);
        self.aliases = serial::port_aliases(&ports);
        self.ports = ports;
    }

    /// The virtual ports found again, the selection on the one opened by `keep` while it's
    /// there
    fn set_virtuals(&mut self, virtuals: Vec<VirtualPty>, keep: Option<&str>) {
        let kept = keep.and_then(|name| virtuals.iter().position(|pty| pty.address() == name));
        let last = virtuals.len().saturating_sub(1);
        self.virtual_selected = kept.unwrap_or(self.virtual_selected.min(last));
        self.virtuals = virtuals;
    }

    /// The bridges found again, the selection on the one `keep` opens while it's there
    fn set_bridges(&mut self, bridges: Vec<TcpBridge>, keep: Option<&str>) {
        let kept = keep.and_then(|name| bridges.iter().position(|bridge| bridge.address == name));
        let last = bridges.len().saturating_sub(1);
        self.bridge_selected = kept.unwrap_or(self.bridge_selected.min(last));
        self.bridges = bridges;
    }

    /// What the selected row of the ports, the virtual ports or the bridges opens: a port, a
    /// virtual one by its link, a bridge by its address
    fn selected_address(&self) -> Option<&str> {
        match self.tab {
            DirectoryTab::Saved => None,
            DirectoryTab::Ports => self.ports.get(self.selected).map(String::as_str),
            DirectoryTab::Virtual => {
                (self.virtuals.get(self.virtual_selected)).map(VirtualPty::address)
            }
            DirectoryTab::Bridges => {
                (self.bridges.get(self.bridge_selected)).map(|bridge| bridge.address.as_str())
            }
        }
    }

    pub fn handle_action(&mut self, action: DialogAction) -> OverlayResponse {
        let (selected, saved) = (self.selection(), self.tab == DirectoryTab::Saved);
        match action {
            DialogAction::Close => return OverlayResponse::Close,
            DialogAction::Up => self.select(selected.saturating_sub(1)),
            DialogAction::Down => self.select(selected + 1),
            DialogAction::PageUp => self.select(selected.saturating_sub(PAGE)),
            DialogAction::PageDown => self.select(selected + PAGE),
            DialogAction::Home => self.select(0),
            DialogAction::End => self.select(usize::MAX),
            DialogAction::CycleNext | DialogAction::Right => self.cycle_tab(true),
            DialogAction::CyclePrev | DialogAction::Left => self.cycle_tab(false),
            DialogAction::Pick(PopupTarget::DirectoryTab(tab)) => self.tab = tab,
            DialogAction::Confirm | DialogAction::Pick(PopupTarget::DirectoryOpen) => {
                return self.open_selected();
            }
            // a click selects, a click on the selected one opens it
            DialogAction::Pick(PopupTarget::DirectoryRow(idx)) if idx == selected => {
                return self.open_selected();
            }
            DialogAction::Pick(PopupTarget::DirectoryRow(idx)) => self.select(idx),
            DialogAction::Pick(PopupTarget::DirectorySave) => return self.save_selected(),
            DialogAction::Pick(PopupTarget::DirectoryNew) if saved => {
                return OverlayResponse::NewLink;
            }
            DialogAction::Pick(PopupTarget::DirectoryEdit) if saved => {
                return self.edit_selected();
            }
            DialogAction::Pick(PopupTarget::DirectoryDelete) if saved => {
                return self.delete_selected();
            }
            DialogAction::Pick(PopupTarget::DirectoryRefresh) if !saved => self.refresh(),
            DialogAction::Pick(PopupTarget::DirectoryTest) => return OverlayResponse::TestLinks,
            // the past sessions, `j` moving down the rows (MAX-307)
            DialogAction::Pick(PopupTarget::OpenSessions) => {
                return OverlayResponse::Run(KeyBindingAction::Sessions);
            }
            DialogAction::HandleKey(key) => match key.code {
                KeyCode::Char('s') => return self.save_selected(),
                KeyCode::Char('n') if saved => return OverlayResponse::NewLink,
                KeyCode::Char('e') if saved => return self.edit_selected(),
                KeyCode::Char('x') | KeyCode::Delete if saved => return self.delete_selected(),
                KeyCode::Char('r') if !saved => self.refresh(),
                KeyCode::Char('t') => return OverlayResponse::TestLinks,
                KeyCode::Char('J') => return OverlayResponse::Run(KeyBindingAction::Sessions),
                _ => {}
            },
            _ => {}
        }
        OverlayResponse::Handled
    }

    /// The link in use from the saved links, the selected port from the ports, by its first
    /// alias when it has one, a name that stays when the port's number changes, and a virtual
    /// one by its link (MAX-312)
    fn save_selected(&self) -> OverlayResponse {
        if self.tab == DirectoryTab::Saved {
            return OverlayResponse::NameLink(None);
        }
        let port = self.selected_address();
        let alias = port.and_then(|port| self.aliases.get(port)?.first().map(String::as_str));
        match alias.or(port).map(|name| name.parse()) {
            Some(Ok(address)) => OverlayResponse::NameLink(Some(address)),
            Some(Err(message)) => OverlayResponse::HandledNotify {
                message,
                warn: true,
            },
            None => OverlayResponse::Handled,
        }
    }

    fn edit_selected(&self) -> OverlayResponse {
        match self
            .links
            .as_ref()
            .ok()
            .and_then(|l| l.get(self.link_selected))
        {
            Some((link, _)) => OverlayResponse::EditLink(link.clone()),
            None => OverlayResponse::Handled,
        }
    }

    fn delete_selected(&self) -> OverlayResponse {
        match self
            .links
            .as_ref()
            .ok()
            .and_then(|l| l.get(self.link_selected))
        {
            Some((link, _)) => OverlayResponse::AskDeleteLink(link.clone()),
            None => OverlayResponse::Handled,
        }
    }

    /// The tab shown listed again: the ports, or the virtual ports
    fn refresh(&mut self) {
        let keep = self.selected_address().map(str::to_string);
        match self.tab {
            DirectoryTab::Saved => {}
            DirectoryTab::Ports => self.set_ports(serial::port_names(), keep.as_deref()),
            DirectoryTab::Virtual => self.set_virtuals(local::virtual_ptys(), keep.as_deref()),
            DirectoryTab::Bridges => self.set_bridges(local::tcp_bridges(), keep.as_deref()),
        }
    }

    fn open_selected(&mut self) -> OverlayResponse {
        if self.tab == DirectoryTab::Saved {
            let link = self
                .links
                .as_ref()
                .ok()
                .and_then(|l| l.get(self.link_selected));
            let Some((_, config)) = link.cloned() else {
                return OverlayResponse::Handled;
            };
            self.opening = Some(config.address.to_string());
            return match config.address.kind() {
                LinkKind::Tcp(Protocol::Raw | Protocol::Telnet) => {
                    OverlayResponse::Open(config.address)
                }
                _ => OverlayResponse::OpenLink(config),
            };
        }
        let port = self.selected_address().map(str::to_string);
        match port.as_deref().map(str::parse) {
            Some(Ok(address)) => {
                self.opening = port;
                OverlayResponse::Open(address)
            }
            Some(Err(err)) => OverlayResponse::HandledNotify {
                message: err,
                warn: true,
            },
            None => OverlayResponse::Handled,
        }
    }
}

#[cfg(test)]
#[path = "../tests/overlays/directory.rs"]
mod tests;
