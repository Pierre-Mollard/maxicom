/// HW I/O & Serial configuration
/// Using the 'serial2' crate
use std::{
    fmt::{self, Display, Write},
    io::ErrorKind,
    str::FromStr,
    time::Duration,
};

use super::{
    Address, LinkError,
    error::is_gone,
    lock::{LinkLock, held_by},
    probe::port_holder,
};
#[cfg(unix)]
use super::{lock::UucpLock, probe::Holder};
use serde::{Deserialize, Serialize};
use serial2::{
    CharSize as S2CharSize, FlowControl as S2FlowControl, Parity as S2Parity, SerialPort,
    StopBits as S2StopBits,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CharSize {
    Bits5,
    Bits6,
    Bits7,
    #[default]
    Bits8,
}

impl FromStr for CharSize {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "5" => Ok(Self::Bits5),
            "6" => Ok(Self::Bits6),
            "7" => Ok(Self::Bits7),
            "8" => Ok(Self::Bits8),
            _ => Err(format!("invalid char size '{s}': expected 5, 6, 7, or 8")),
        }
    }
}

impl From<CharSize> for S2CharSize {
    fn from(c: CharSize) -> Self {
        match c {
            CharSize::Bits5 => S2CharSize::Bits5,
            CharSize::Bits6 => S2CharSize::Bits6,
            CharSize::Bits7 => S2CharSize::Bits7,
            CharSize::Bits8 => S2CharSize::Bits8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StopBits {
    #[default]
    One,
    Two,
}

impl FromStr for StopBits {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "1" => Ok(Self::One),
            "2" => Ok(Self::Two),
            _ => Err(format!("invalid stop bits '{s}': expected 1 or 2")),
        }
    }
}

impl From<StopBits> for S2StopBits {
    fn from(s: StopBits) -> Self {
        match s {
            StopBits::One => S2StopBits::One,
            StopBits::Two => S2StopBits::Two,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Parity {
    #[default]
    None,
    Even,
    Odd,
}

impl FromStr for Parity {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "none" | "n" => Ok(Self::None),
            "even" | "e" => Ok(Self::Even),
            "odd" | "o" => Ok(Self::Odd),
            _ => Err(format!(
                "invalid parity '{s}': expected none (n), even (e), or odd (o)"
            )),
        }
    }
}

impl From<Parity> for S2Parity {
    fn from(p: Parity) -> Self {
        match p {
            Parity::None => S2Parity::None,
            Parity::Even => S2Parity::Even,
            Parity::Odd => S2Parity::Odd,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FlowControl {
    #[default]
    None,
    RtsCts,  // Hardware flow control
    XonXoff, // Software flow control
}

impl FromStr for FlowControl {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "none" => Ok(Self::None),
            "rtscts" | "hardware" | "hw" => Ok(Self::RtsCts),
            "xonxoff" | "software" | "sw" => Ok(Self::XonXoff),
            _ => Err(format!(
                "invalid flow control '{s}': expected none, rtscts, or xonxoff"
            )),
        }
    }
}

impl From<FlowControl> for S2FlowControl {
    fn from(f: FlowControl) -> Self {
        match f {
            FlowControl::None => S2FlowControl::None,
            FlowControl::RtsCts => S2FlowControl::RtsCts,
            FlowControl::XonXoff => S2FlowControl::XonXoff,
        }
    }
}

/// The bits of one character on the line, written `8N1`: the data bits (5 to 8), the parity
/// (`N`, `E`, `O`) and the stop bits (1 or 2)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Framing {
    pub char_size: CharSize,
    pub parity: Parity,
    pub stop_bits: StopBits,
}

impl Framing {
    /// The bits on the wire for one character: the start bit, the data bits, the parity bit if
    /// any and the stop bits; 10 for 8N1
    pub fn bits_per_char(&self) -> u32 {
        let data = match self.char_size {
            CharSize::Bits5 => 5,
            CharSize::Bits6 => 6,
            CharSize::Bits7 => 7,
            CharSize::Bits8 => 8,
        };
        let parity = match self.parity {
            Parity::None => 0,
            Parity::Odd | Parity::Even => 1,
        };
        let stop = match self.stop_bits {
            StopBits::One => 1,
            StopBits::Two => 2,
        };
        1 + data + parity + stop
    }

    pub fn compact_notation(&self) -> [char; 3] {
        let d = match self.char_size {
            CharSize::Bits5 => '5',
            CharSize::Bits6 => '6',
            CharSize::Bits7 => '7',
            CharSize::Bits8 => '8',
        };

        let p = match self.parity {
            Parity::None => 'N',
            Parity::Odd => 'O',
            Parity::Even => 'E',
        };

        let s = match self.stop_bits {
            StopBits::One => '1',
            StopBits::Two => '2',
        };

        [d, p, s]
    }
}

impl Display for Framing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let compact_bytes = self.compact_notation();
        f.write_char(compact_bytes[0])?;
        f.write_char(compact_bytes[1])?;
        f.write_char(compact_bytes[2])
    }
}

/// `8N1` and the like, in any case
impl FromStr for Framing {
    type Err = String;
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid =
            || format!("'{text}' isn't a framing like 8N1 (5-8 data bits, N/E/O, 1-2 stop)");
        let [data, parity, stop] = text.as_bytes() else {
            return Err(invalid());
        };
        let part = |byte: &u8| (*byte as char).to_string();
        let char_size = part(data).parse().map_err(|_| invalid())?;
        let parity = part(parity).parse().map_err(|_| invalid())?;
        let stop_bits = match stop {
            b'1' => StopBits::One,
            b'2' => StopBits::Two,
            _ => return Err(invalid()),
        };
        Ok(Self {
            char_size,
            parity,
            stop_bits,
        })
    }
}

/// What an open does to DTR or RTS (MAX-9): `keep` leaves the line as the OS put it, `on` and
/// `off` set it right after
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineLevel {
    #[default]
    Keep,
    On,
    Off,
}

impl LineLevel {
    /// The next one in a popup: keep, on, off, round
    pub fn next(self) -> Self {
        match self {
            Self::Keep => Self::On,
            Self::On => Self::Off,
            Self::Off => Self::Keep,
        }
    }

    pub fn prev(self) -> Self {
        self.next().next()
    }

    /// The level to set, none for `keep`
    pub fn level(self) -> Option<bool> {
        match self {
            Self::Keep => None,
            Self::On => Some(true),
            Self::Off => Some(false),
        }
    }
}

impl FromStr for LineLevel {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "keep" => Ok(Self::Keep),
            "on" => Ok(Self::On),
            "off" => Ok(Self::Off),
            _ => Err(format!(
                "invalid line level '{s}': expected keep, on, or off"
            )),
        }
    }
}

/// What maxicom sets on a serial port: its baud rate, framing and flow control (MAX-168), and
/// DTR and RTS on open (MAX-9)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineSettings {
    pub baud: u32,
    pub framing: Framing,
    pub flow_control: FlowControl,
    pub dtr: LineLevel,
    pub rts: LineLevel,
}

impl LineSettings {
    /// The characters the line carries a second at its baud rate and framing
    pub fn bytes_per_sec(&self) -> f64 {
        f64::from(self.baud) / f64::from(self.framing.bits_per_char())
    }

    /// DTR and RTS as asked after an open, one line at a time (MAX-9): RTS off before DTR
    /// moves and on after, as one line moved alone can reset a board. RTS is left to the
    /// driver under hardware flow control. For Windows and RFC 2217, which can't set both at
    /// once
    pub fn level_controls(&self) -> Vec<LineControl> {
        let dtr = self.dtr.level();
        let rts = (self.rts.level()).filter(|_| self.flow_control != FlowControl::RtsCts);
        let mut controls = Vec::new();
        if rts == Some(false) {
            controls.push(LineControl::Rts(false));
        }
        controls.extend(dtr.map(LineControl::Dtr));
        if rts == Some(true) {
            controls.push(LineControl::Rts(true));
        }
        controls
    }
}

/// 115200 8N1, no flow control, DTR and RTS as the OS puts them
impl Default for LineSettings {
    fn default() -> Self {
        Self {
            baud: 115_200,
            framing: Framing::default(),
            flow_control: FlowControl::None,
            dtr: LineLevel::Keep,
            rts: LineLevel::Keep,
        }
    }
}

/// A control line of a serial port, set by hand (MAX-12): DTR, RTS, or a break held this long
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineControl {
    Dtr(bool),
    Rts(bool),
    Break(Duration),
}

impl Display for LineControl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let on_off = |on| if on { "on" } else { "off" };
        match self {
            Self::Dtr(on) => write!(f, "DTR {}", on_off(*on)),
            Self::Rts(on) => write!(f, "RTS {}", on_off(*on)),
            Self::Break(duration) => write!(f, "break of {} ms", duration.as_millis()),
        }
    }
}

pub struct SerialDevice {
    port: SerialPort,
    // maxicom's locks on the port while open, when they could be taken (MAX-186)
    _lock: Option<LinkLock>,
    #[cfg(unix)]
    _uucp: Option<UucpLock>,
}

/// The serial ports the system lists, sorted, to complete `open`'s address (MAX-168); none
/// where it can't list them, or for a name that isn't UTF-8
pub fn port_names() -> Vec<String> {
    let ports = SerialPort::available_ports().unwrap_or_default();
    let mut names: Vec<String> = (ports.into_iter())
        .filter_map(|port| port.into_os_string().into_string().ok())
        .collect();
    names.sort_unstable();
    names
}

/// What the system tells of a port besides its name (MAX-188): its USB maker and product,
/// its `vid:pid`
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PortDetails {
    pub device: Option<String>,
    pub id: Option<String>,
}

/// The details of each of `ports` that has some, by name: Linux reads them in sysfs, the other
/// systems have none. Tests read none, so the boards plugged in don't change what they see
pub fn port_details(ports: &[String]) -> std::collections::HashMap<String, PortDetails> {
    #[cfg(target_os = "linux")]
    if !cfg!(test) {
        let root = std::path::Path::new("/sys/class/tty");
        return (ports.iter())
            .filter_map(|port| Some((port.clone(), sysfs_details(root, port)?)))
            .collect();
    }
    let _ = ports;
    std::collections::HashMap::new()
}

/// The other names of each of `ports` that has some, by port (MAX-312): udev's links on Linux,
/// a rule's own in `/dev` (`/dev/myboard`) first, then `/dev/serial/by-id` (the board, kept
/// across replugs), then `by-path` (the socket it's in); macOS has none of these folders,
/// Windows no links. Tests read none, so the boards plugged in don't change what they see
pub fn port_aliases(ports: &[String]) -> std::collections::HashMap<String, Vec<String>> {
    #[cfg(unix)]
    if !cfg!(test) {
        let dirs = ["/dev", "/dev/serial/by-id", "/dev/serial/by-path"];
        return aliases_in(&dirs.map(std::path::Path::new), ports);
    }
    let _ = ports;
    std::collections::HashMap::new()
}

/// The links in `dirs`, in that order and by name in each, that lead to one of `ports`, by
/// port; a link through `/proc` left out (`/dev/stdin` reads as a terminal). Nothing is
/// opened: the links are read and resolved
#[cfg(unix)]
pub fn aliases_in(
    dirs: &[&std::path::Path],
    ports: &[String],
) -> std::collections::HashMap<String, Vec<String>> {
    use std::{collections::HashMap, fs, path::PathBuf};
    let origins: HashMap<PathBuf, &String> = (ports.iter())
        .filter_map(|port| Some((fs::canonicalize(port).ok()?, port)))
        .collect();
    let mut aliases: HashMap<String, Vec<String>> = HashMap::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        let mut links: Vec<PathBuf> = (entries.flatten())
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_symlink()))
            .map(|entry| entry.path())
            .filter(|link| !fs::read_link(link).is_ok_and(|to| to.starts_with("/proc")))
            .collect();
        links.sort();
        for link in links {
            let origin = fs::canonicalize(&link).ok();
            if let Some(port) = origin.and_then(|target| origins.get(&target)) {
                let name = link.display().to_string();
                aliases.entry(port.to_string()).or_default().push(name);
            }
        }
    }
    aliases
}

/// A port's details under `root` (`/sys/class/tty`): its `device` link resolved, then the
/// first folder above with an `idVendor`, the USB device (two up for a ttyUSB, one for a
/// ttyACM); none for a port with no USB device (ttyS, a pty)
#[cfg(target_os = "linux")]
fn sysfs_details(root: &std::path::Path, port: &str) -> Option<PortDetails> {
    let name = std::path::Path::new(port).file_name()?;
    let device = std::fs::canonicalize(root.join(name).join("device")).ok()?;
    let usb = device
        .ancestors()
        .take(4)
        .find(|dir| dir.join("idVendor").is_file())?;
    let read = |file: &str| {
        let text = std::fs::read_to_string(usb.join(file)).ok()?;
        Some(text.trim().to_string()).filter(|text| !text.is_empty())
    };
    let product = read("product");
    // the product often starts with its maker's name already
    let device = match (read("manufacturer"), product) {
        (Some(maker), Some(product)) if product.starts_with(&maker) => Some(product),
        (Some(maker), Some(product)) => Some(format!("{maker} {product}")),
        (maker, product) => maker.or(product),
    };
    let id = read("idVendor").map(|vid| match read("idProduct") {
        Some(pid) => format!("{vid}:{pid}"),
        None => vid,
    });
    Some(PortDetails { device, id })
}

impl SerialDevice {
    /// Opens `device` with the line settings `line`
    pub fn open(device: &str, line: &LineSettings) -> Result<Self, LinkError> {
        let failed = |source| LinkError::OpenFailed {
            port: device.to_string(),
            baudrate: line.baud,
            source,
        };
        // a port another program holds is refused before the open, which would raise its
        // lines and may reset the board (MAX-186, MAX-268)
        let me = Some(std::process::id());
        if let Some(holder) = port_holder(device).filter(|holder| holder.pid != me) {
            return Err(failed(held_by(holder.label)));
        }
        // maxicom's UUCP lock file before the open, as the convention asks: its making is the
        // one atomic step, so a holder that took it since the check above is refused here,
        // and on any later error the file goes with `uucp`
        #[cfg(unix)]
        let uucp =
            UucpLock::take(device).map_err(|holder| failed(held_by(Holder::uucp(holder).label)))?;
        let mut port = SerialPort::open(device, line.baud).map_err(failed)?;

        // Platform-specific exclusivity lock
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            let fd = port.as_raw_fd();

            // a `flock` too, the one picocom, tio and pyserial take (MAX-186): every user sees
            // it in `/proc/locks`, those programs keep off the port, and it goes with the fd,
            // a crash included. Taken first: a port refused here is left without TIOCEXCL. A
            // file system without locks only loses that guard
            if unsafe { libc::flock(fd, libc::LOCK_EX | libc::LOCK_NB) } < 0
                && std::io::Error::last_os_error().raw_os_error() == Some(libc::EWOULDBLOCK)
            {
                return Err(failed(std::io::Error::from_raw_os_error(libc::EBUSY)));
            }

            // TIOCEXCL tells the kernel to return EBUSY for any following open()
            let res = unsafe { libc::ioctl(fd, libc::TIOCEXCL as _) };
            if res < 0 {
                return Err(failed(std::io::Error::last_os_error()));
            }
        }

        // short: the main loop idles in the input poll, a read only waits for late bytes
        port.set_read_timeout(Duration::from_millis(1))
            .map_err(LinkError::ConfigFailed)?;

        let mut dev = Self {
            port,
            _lock: LinkLock::take(&Address::Serial(device.to_string())),
            #[cfg(unix)]
            _uucp: uucp,
        };
        dev.reconfigure(line)?;
        dev.set_levels(line)?;
        Ok(dev)
    }

    /// DTR and RTS as `line` asks after an open (MAX-9), no call when both are `keep`; RTS left
    /// to the driver under hardware flow control. One line moved alone can reset a board (an
    /// auto-reset circuit pulls its reset pin while RTS is on and DTR off): on Unix both change
    /// in one `TIOCMSET`; on Windows, which sets them one by one, RTS goes off before DTR
    /// moves and on after. The open itself leaves both on (Unix) or off (Windows, `serial2`)
    fn set_levels(&mut self, line: &LineSettings) -> Result<(), LinkError> {
        let dtr = line.dtr.level();
        let rts = (line.rts.level()).filter(|_| line.flow_control != FlowControl::RtsCts);
        if dtr.is_none() && rts.is_none() {
            return Ok(());
        }
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            let fd = self.port.as_raw_fd();
            let failed = || LinkError::ControlFailed(std::io::Error::last_os_error());
            let mut bits: libc::c_int = 0;
            if unsafe { libc::ioctl(fd, libc::TIOCMGET as _, &mut bits) } < 0 {
                return Err(failed());
            }
            for (level, bit) in [(dtr, libc::TIOCM_DTR), (rts, libc::TIOCM_RTS)] {
                match level {
                    Some(true) => bits |= bit,
                    Some(false) => bits &= !bit,
                    None => {}
                }
            }
            if unsafe { libc::ioctl(fd, libc::TIOCMSET as _, &bits) } < 0 {
                return Err(failed());
            }
        }
        #[cfg(not(unix))]
        for control in line.level_controls() {
            self.control(control)?;
        }
        Ok(())
    }

    pub fn reconfigure(&mut self, line: &LineSettings) -> Result<(), LinkError> {
        let summary = format!(
            "{} baud, {:?}, {:?} parity, {:?} stop, {:?} flow",
            line.baud,
            line.framing.char_size,
            line.framing.parity,
            line.framing.stop_bits,
            line.flow_control
        );
        let mut settings = self
            .port
            .get_configuration()
            .map_err(LinkError::ConfigFailed)?;

        settings.set_raw();
        settings
            .set_baud_rate(line.baud)
            .map_err(|e| LinkError::ReconfigureFailed {
                summary: summary.clone(),
                rejected_fields: vec![format!("Baud rate {}", line.baud)],
                source: e,
            })?;

        settings.set_char_size(line.framing.char_size.into());
        settings.set_stop_bits(line.framing.stop_bits.into());
        settings.set_parity(line.framing.parity.into());
        settings.set_flow_control(line.flow_control.into());

        if let Err(err) = self.port.set_configuration(&settings) {
            // Read back what the hardware actually kept to find the culprit!
            let mut rejected = Vec::new();

            if let Ok(actual) = self.port.get_configuration() {
                let expected_char_size: serial2::CharSize = line.framing.char_size.into();
                let expected_stop_bits: serial2::StopBits = line.framing.stop_bits.into();
                let expected_parity: serial2::Parity = line.framing.parity.into();
                let expected_flow: serial2::FlowControl = line.flow_control.into();

                if actual.get_char_size().ok() != Some(expected_char_size) {
                    rejected.push(format!("Data bits ({:?})", line.framing.char_size));
                }
                if actual.get_stop_bits().ok() != Some(expected_stop_bits) {
                    rejected.push(format!("Stop bits ({:?})", line.framing.stop_bits));
                }
                if actual.get_parity().ok() != Some(expected_parity) {
                    rejected.push(format!("Parity ({:?})", line.framing.parity));
                }
                if actual.get_flow_control().ok() != Some(expected_flow) {
                    rejected.push(format!("Flow control ({:?})", line.flow_control));
                }
            }

            if rejected.is_empty() {
                rejected.push("Unsupported configuration combination".to_string());
            }

            return Err(LinkError::ReconfigureFailed {
                summary,
                rejected_fields: rejected,
                source: err,
            });
        }

        Ok(())
    }

    pub fn read(&self, buffer: &mut [u8]) -> Result<usize, LinkError> {
        match self.port.read(buffer) {
            // 0 bytes on Unix TTY indicates EOF / disconnect
            Ok(0) => Err(LinkError::InputClosed),

            Ok(bytes_read) => Ok(bytes_read),

            // Recoverable conditions -> return 0 bytes read
            Err(e) => match e.kind() {
                ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted => Ok(0),
                // an unplugged port fails its reads on Windows and macOS (MAX-199)
                _ if is_gone(&e) => Err(LinkError::InputClosed),
                _ => Err(LinkError::ReadFailed(e)),
            },
        }
    }

    /// Sets DTR or RTS, or starts a break: ending it is the caller's, `set_break(false)`
    pub fn control(&mut self, control: LineControl) -> Result<(), LinkError> {
        match control {
            LineControl::Dtr(on) => self.port.set_dtr(on),
            LineControl::Rts(on) => self.port.set_rts(on),
            LineControl::Break(_) => self.port.set_break(true),
        }
        .map_err(LinkError::ControlFailed)
    }

    pub fn end_break(&mut self) -> Result<(), LinkError> {
        self.port.set_break(false).map_err(LinkError::ControlFailed)
    }

    /// The line's settings as the port has them, for the tests on a pty
    #[cfg(all(test, target_os = "linux"))]
    pub fn settings(&self) -> std::io::Result<serial2::Settings> {
        self.port.get_configuration()
    }

    /// An unplugged port's write error is a lost link, as its read's is (MAX-199)
    pub fn write(&mut self, buffer: &[u8]) -> Result<(), LinkError> {
        self.port.write_all(buffer).map_err(|err| match err {
            err if is_gone(&err) => LinkError::InputClosed,
            err => LinkError::WriteFailed {
                bytes_attempted: buffer.len(),
                source: err,
            },
        })
    }
}

#[cfg(unix)]
impl Drop for SerialDevice {
    fn drop(&mut self) {
        use std::os::unix::io::AsRawFd;
        let fd = self.port.as_raw_fd();
        // Clear exclusive mode: the flag is the tty's, which outlives this fd while another
        // holds it open (a pty's master side, MAX-268)
        unsafe {
            libc::ioctl(fd, libc::TIOCNXCL as _);
        }
    }
}

#[cfg(test)]
#[path = "../tests/link/serial.rs"]
mod tests;
