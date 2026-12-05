//! What runs on this machine and opens like a port (MAX-312): the virtual ptys a program made
//! (socat, QEMU's `-serial pty`, Renode), and the TCP bridges serving a serial port (ser2net,
//! socat's `tcp-listen`, QEMU's `-serial tcp`, an RFC 2217 server), found in `/proc` and never
//! opened nor connected to: an open can't tell a pty from a shell's, a connection can end a
//! bridge that serves one client, and the rule is to read only.

#[cfg(unix)]
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
};

/// A virtual pty: its slave, the link naming it when there's one, and the program holding its
/// master, `socat (1234)`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualPty {
    pub path: String,
    pub link: Option<String>,
    pub holder: String,
}

impl VirtualPty {
    /// What opens it: its link, a name its sessions keep, else its slave
    pub fn address(&self) -> &str {
        self.link.as_deref().unwrap_or(&self.path)
    }
}

/// The virtual ptys of this machine's processes that can be read, the user's own, by their
/// number: on Linux (macOS has no `/proc`, Windows no ptys). Their links are looked for in
/// `/tmp` and `$XDG_RUNTIME_DIR`, not deeper. Tests read none, so what runs on the machine
/// doesn't change what they see
pub fn virtual_ptys() -> Vec<VirtualPty> {
    #[cfg(unix)]
    if !cfg!(test) {
        let mut dirs = vec![PathBuf::from("/tmp")];
        dirs.extend(std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from));
        return ptys_in(Path::new("/proc"), &dirs);
    }
    Vec::new()
}

/// The virtual ptys in `proc`, named by a link in `dirs`. A pty is virtual when a process holds
/// its master (an fd on `ptmx` whose `fdinfo` gives its number, `tty-index`) and none has it as
/// its controlling terminal: a shell's, a tmux pane's, an ssh session's always is one. A kernel
/// without `tty-index` gives none
#[cfg(unix)]
pub fn ptys_in(proc: &Path, dirs: &[PathBuf]) -> Vec<VirtualPty> {
    let mut masters = BTreeMap::new();
    let mut controlling = HashSet::new();
    let Ok(entries) = std::fs::read_dir(proc) else {
        return Vec::new();
    };
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|pid| pid.parse::<u32>().ok())
        else {
            continue;
        };
        let dir = entry.path();
        if let Ok(stat) = std::fs::read_to_string(dir.join("stat"))
            && let Some(index) = controlling_pty(&stat)
        {
            controlling.insert(index);
        }
        let Ok(fds) = std::fs::read_dir(dir.join("fd")) else {
            continue;
        };
        for fd in fds.flatten() {
            let is_master = std::fs::read_link(fd.path())
                .is_ok_and(|target| target.file_name().is_some_and(|name| name == "ptmx"));
            let info = dir.join("fdinfo").join(fd.file_name());
            if let Some(index) = is_master.then(|| tty_index(&info)).flatten() {
                masters.entry(index).or_insert_with(|| holder(&dir, pid));
            }
        }
    }
    let links = pty_links(dirs);
    (masters.into_iter())
        .filter(|(index, _)| !controlling.contains(index))
        .map(|(index, holder)| VirtualPty {
            path: format!("/dev/pts/{index}"),
            link: links.get(&index).cloned(),
            holder,
        })
        .collect()
}

/// The pty a process's `stat` gives as its controlling terminal, by number: its `tty_nr`
/// (the 7th field, after the name in parentheses, which may hold spaces), majors 136 to 143
#[cfg(unix)]
fn controlling_pty(stat: &str) -> Option<u32> {
    let rest = &stat[stat.rfind(')')? + 1..];
    let tty: u32 = rest.split_whitespace().nth(4)?.parse().ok()?;
    let major = (tty >> 8) & 0xfff;
    let minor = (tty & 0xff) | ((tty >> 12) & 0xfff00);
    (136..=143)
        .contains(&major)
        .then(|| (major - 136) * 256 + minor)
}

/// The pty number of a `ptmx` fd, its `fdinfo`'s `tty-index`
#[cfg(unix)]
fn tty_index(fdinfo: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(fdinfo).ok()?;
    let line = text
        .lines()
        .find_map(|line| line.strip_prefix("tty-index:"))?;
    line.trim().parse().ok()
}

/// A process as the directory names it, `socat (1234)`, as `probe::process_label`, read in its
/// own `proc` folder
#[cfg(unix)]
fn holder(dir: &Path, pid: u32) -> String {
    let name = std::fs::read_to_string(dir.join("comm")).ok();
    match name.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => format!("{name} ({pid})"),
        _ => format!("pid {pid}"),
    }
}

/// The links in `dirs` to a pty, by its number, the first by name in the first folder kept:
/// read, not followed, so a link to a pty gone is just one more number
#[cfg(unix)]
fn pty_links(dirs: &[PathBuf]) -> HashMap<u32, String> {
    let mut links = HashMap::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut found: Vec<(PathBuf, PathBuf)> = (entries.flatten())
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_symlink()))
            .filter_map(|entry| Some((entry.path(), std::fs::read_link(entry.path()).ok()?)))
            .collect();
        found.sort();
        for (link, target) in found {
            let index = (target.to_str())
                .and_then(|target| target.strip_prefix("/dev/pts/"))
                .and_then(|index| index.parse::<u32>().ok());
            if let Some(index) = index {
                links
                    .entry(index)
                    .or_insert_with(|| link.display().to_string());
            }
        }
    }
    links
}

/// A TCP bridge to a serial port listening on this machine: what opens it
/// (`tcp://localhost:4444`, `telnet://` or `rfc2217://` as the program speaks), what it
/// serves when its command line says (`/dev/ttyUSB0`, `pty`), the program
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TcpBridge {
    pub address: String,
    pub serves: Option<String>,
    pub holder: String,
}

/// The TCP bridges of this machine's processes that can be read, the user's own: on Linux
/// (macOS has no `/proc`, Windows none of this). Tests read none
pub fn tcp_bridges() -> Vec<TcpBridge> {
    #[cfg(unix)]
    if !cfg!(test) {
        return bridges_in(Path::new("/proc"));
    }
    Vec::new()
}

/// The TCP bridges in `proc`: the sockets listening in `net/tcp` and `net/tcp6`, each found in
/// the fds of the process holding it, kept when that program and its command line say it
/// serves a serial port (`bridge_of`); a listener of any other program isn't one (an IDE, a
/// database, a dev server), and a program not named isn't guessed at
#[cfg(unix)]
pub fn bridges_in(proc: &Path) -> Vec<TcpBridge> {
    let mut listening: HashMap<u64, (String, u16)> = HashMap::new();
    for table in ["net/tcp", "net/tcp6"] {
        if let Ok(text) = std::fs::read_to_string(proc.join(table)) {
            listening.extend(text.lines().skip(1).filter_map(listener));
        }
    }
    let Ok(entries) = std::fs::read_dir(proc) else {
        return Vec::new();
    };
    let mut bridges = Vec::new();
    let mut seen = HashSet::new();
    let mut pids: Vec<(u32, PathBuf)> = (entries.flatten())
        .filter_map(|entry| Some((entry.file_name().to_str()?.parse().ok()?, entry.path())))
        .collect();
    pids.sort();
    for (pid, dir) in pids {
        let Ok(fds) = std::fs::read_dir(dir.join("fd")) else {
            continue;
        };
        let sockets = fds.flatten().filter_map(|fd| {
            let target = std::fs::read_link(fd.path()).ok()?;
            let inode = target
                .to_str()?
                .strip_prefix("socket:[")?
                .strip_suffix(']')?;
            listening.get(&inode.parse().ok()?)
        });
        let sockets: Vec<_> = sockets.cloned().collect();
        if sockets.is_empty() {
            continue;
        }
        let comm = std::fs::read_to_string(dir.join("comm")).unwrap_or_default();
        let cmdline = std::fs::read(dir.join("cmdline")).unwrap_or_default();
        let args: Vec<String> = (cmdline.split(|byte| *byte == 0))
            .filter(|arg| !arg.is_empty())
            .map(|arg| String::from_utf8_lossy(arg).into_owned())
            .collect();
        for (host, port) in sockets {
            let Some((scheme, serves)) = bridge_of(comm.trim(), &args, port) else {
                continue;
            };
            let address = format!("{scheme}://{host}:{port}");
            // a program listening on both IPv4 and IPv6 is one bridge
            if seen.insert(address.clone()) {
                let holder = holder(&dir, pid);
                bridges.push(TcpBridge {
                    address,
                    serves,
                    holder,
                });
            }
        }
    }
    bridges
}

/// A row of `net/tcp` or `net/tcp6` in LISTEN (`0A`): its socket's inode, the host to reach
/// it by (`localhost` for any address or the loopback, else the address itself) and its port
#[cfg(unix)]
fn listener(row: &str) -> Option<(u64, (String, u16))> {
    let fields: Vec<&str> = row.split_whitespace().collect();
    if fields.get(3) != Some(&"0A") {
        return None;
    }
    let (address, port) = fields.get(1)?.split_once(':')?;
    let port = u16::from_str_radix(port, 16).ok()?;
    let inode = fields.get(9)?.parse().ok()?;
    Some((inode, (host_of(address)?, port)))
}

/// The host of a hex address in `net/tcp` (4 bytes) or `net/tcp6` (16), each 32-bit word
/// written in the machine's order, little-endian on the machines maxicom runs on
#[cfg(unix)]
fn host_of(hex: &str) -> Option<String> {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    let words: Vec<u32> = (0..hex.len() / 8)
        .map(|i| u32::from_str_radix(&hex[i * 8..i * 8 + 8], 16).ok())
        .collect::<Option<_>>()?;
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    let ip = match bytes.len() {
        4 => IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(bytes).ok()?)),
        16 => IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(bytes).ok()?)),
        _ => return None,
    };
    Some(match ip {
        ip if ip.is_unspecified() || ip.is_loopback() => "localhost".to_string(),
        IpAddr::V4(ip) => ip.to_string(),
        IpAddr::V6(ip) => format!("[{ip}]"),
    })
}

/// Whether the program `comm` with `args`, listening on `port`, is a bridge to a serial port:
/// the scheme it speaks there and what it serves, when its command line says.
/// - ser2net: raw TCP (its config file is root's, what it serves isn't read);
/// - socat with `tcp-listen:<port>` and a device or a pty on its other side;
/// - QEMU with `-serial tcp:...:<port>` or `telnet:`, or a `-chardev socket` on that port (not
///   `-gdb` nor `-monitor`);
/// - an RFC 2217 server (pyserial's, esptool's `esp_rfc2217_server`), the device it serves
#[cfg(unix)]
fn bridge_of(comm: &str, args: &[String], port: u16) -> Option<(&'static str, Option<String>)> {
    let lower: Vec<String> = args.iter().map(|arg| arg.to_ascii_lowercase()).collect();
    if comm == "ser2net" {
        return Some(("tcp", None));
    }
    if args.iter().any(|arg| arg.contains("rfc2217_server")) {
        let device = args
            .iter()
            .rev()
            .find(|arg| arg.starts_with("/dev/"))
            .cloned();
        return Some(("rfc2217", device));
    }
    if comm == "socat" {
        let listens = lower.iter().any(|arg| {
            let Some((kind, rest)) = arg.split_once(':') else {
                return false;
            };
            let listen = [
                "tcp-listen",
                "tcp4-listen",
                "tcp6-listen",
                "tcp-l",
                "tcp4-l",
                "tcp6-l",
            ];
            let at = rest.split(',').next().and_then(|at| at.parse::<u16>().ok());
            listen.contains(&kind) && at == Some(port)
        });
        // its keywords in any case, its path as written
        let device = (lower.iter().zip(args)).skip(1).find_map(|(arg, written)| {
            let prefix = ["file:", "open:", "gopen:"]
                .iter()
                .find(|prefix| arg.starts_with(*prefix))
                .map_or(0, |prefix| prefix.len());
            let path = written[prefix..].split(',').next()?;
            if path.starts_with("/dev/") {
                Some(path.to_string())
            } else {
                path.eq_ignore_ascii_case("pty").then(|| "pty".to_string())
            }
        });
        return (listens && device.is_some()).then_some(("tcp", device));
    }
    if comm.starts_with("qemu-system") {
        let on_port = format!(":{port}");
        let socket_port = format!("port={port}");
        return lower.windows(2).find_map(|pair| {
            let (flag, value) = (pair[0].as_str(), pair[1].as_str());
            let telnet = value.starts_with("telnet:") || value.contains("telnet=on");
            let serial = flag == "-serial"
                && (value.starts_with("tcp:") || value.starts_with("telnet:"))
                && value.split(',').next()?.ends_with(&on_port);
            let chardev = flag == "-chardev"
                && value.starts_with("socket")
                && value.split(',').any(|option| option == socket_port);
            (serial || chardev).then_some((if telnet { "telnet" } else { "tcp" }, None))
        });
    }
    None
}

#[cfg(all(test, unix))]
#[path = "../tests/link/local.rs"]
mod tests;
