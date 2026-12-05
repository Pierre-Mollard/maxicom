use super::*;

/// MAX-312: a pty is virtual when a process holds its master and none has it as its
/// controlling terminal, named by a link to it in the folders looked in, labeled with the
/// program holding it. A shell's pty (tmux's pane, socat's `exec:` side), a master on a
/// kernel without `tty-index` and a link to a pty gone give none.
/// How: a fake `/proc` as read on the user's machine: socat holding ptys 8 (link
/// `maxicom-shell-test`) and 9 (zsh's terminal), tmux holding 4 (bash's), QEMU holding 12
/// (no link), an old kernel's master; links to 8 and to 30, a plain file.
#[test]
fn virtual_ptys_are_free_masters() {
    use std::os::unix::fs::symlink;
    let dir = std::env::temp_dir().join(format!("maxicom_test_{}_ptys", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let proc = dir.join("proc");
    // a process: its name, the pty it has as its terminal, its fds on `ptmx` by tty-index
    let process = |pid: u32, comm: &str, terminal: Option<u32>, masters: &[(u32, Option<u32>)]| {
        let root = proc.join(pid.to_string());
        std::fs::create_dir_all(root.join("fd")).unwrap();
        std::fs::create_dir_all(root.join("fdinfo")).unwrap();
        std::fs::write(root.join("comm"), format!("{comm}\n")).unwrap();
        // major 136 + n / 256, minor n % 256, as the kernel packs them
        let tty_nr = terminal.map_or(0, |n| ((136 + n / 256) << 8) | (n % 256));
        let stat = format!("{pid} ({comm}) S 1 {pid} {pid} {tty_nr} -1 4194560 0 0");
        std::fs::write(root.join("stat"), stat).unwrap();
        for (fd, (target, index)) in masters.iter().enumerate() {
            let fd = (fd + 3).to_string();
            let path = if target % 2 == 0 {
                "/dev/ptmx"
            } else {
                "/dev/pts/ptmx"
            };
            symlink(path, root.join("fd").join(&fd)).unwrap();
            let info = match index {
                Some(index) => {
                    format!("pos:\t0\nflags:\t02\nmnt_id:\t1\nino:\t86\ntty-index:\t{index}\n")
                }
                None => "pos:\t0\nflags:\t02\nmnt_id:\t1\nino:\t86\n".to_string(),
            };
            std::fs::write(root.join("fdinfo").join(&fd), info).unwrap();
        }
    };
    process(184849, "socat", Some(4), &[(0, Some(8)), (1, Some(9))]);
    process(184850, "zsh", Some(9), &[]);
    process(2000, "tmux: server", None, &[(0, Some(4))]);
    process(2001, "bash", Some(4), &[]);
    process(3000, "qemu-system-arm", None, &[(0, Some(12))]);
    process(4000, "old-socat", None, &[(0, None)]);
    let tmp = dir.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    symlink("/dev/pts/8", tmp.join("maxicom-shell-test")).unwrap();
    symlink("/dev/pts/30", tmp.join("left-over")).unwrap();
    std::fs::write(tmp.join("notes.txt"), "").unwrap();

    let found = ptys_in(&proc, std::slice::from_ref(&tmp));
    let link = tmp.join("maxicom-shell-test").display().to_string();
    assert_eq!(
        found,
        [
            VirtualPty {
                path: "/dev/pts/8".into(),
                link: Some(link.clone()),
                holder: "socat (184849)".into(),
            },
            VirtualPty {
                path: "/dev/pts/12".into(),
                link: None,
                holder: "qemu-system-arm (3000)".into(),
            },
        ]
    );
    assert_eq!(found[0].address(), link);
    assert_eq!(found[1].address(), "/dev/pts/12");
    assert!(ptys_in(&dir.join("none"), &[]).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-312: the controlling terminal is the 7th field of `stat`, after a name that can hold
/// spaces and parentheses; ptys are majors 136 to 143, other terminals none.
#[test]
fn controlling_pty_reads_tty_nr() {
    let stat = |tty_nr: u32| format!("7 (tmux: (server)) S 1 7 7 {tty_nr} -1 0");
    assert_eq!(controlling_pty(&stat((136 << 8) | 8)), Some(8));
    // pty 300: major 137, minor 44
    assert_eq!(controlling_pty(&stat((137 << 8) | 44)), Some(300));
    // /dev/tty1, major 4
    assert_eq!(controlling_pty(&stat((4 << 8) | 1)), None);
    assert_eq!(controlling_pty(&stat(0)), None);
    assert_eq!(controlling_pty("garbage"), None);
}

/// MAX-312: a TCP bridge is a listening socket of a program that serves a serial port: found in
/// `net/tcp` and `net/tcp6` by its inode, in its process's fds; IPv4 and IPv6 of one program
/// one bridge, reached on `localhost` when it listens on any address or the loopback. A
/// listener of another program, or of socat serving no device, and a socket not listening
/// aren't one.
/// How: a fake `/proc` as the kernel writes it: socat `tcp-listen:4444` on `/dev/ttyUSB0` on
/// both families, QEMU `-serial telnet::5555,server`, an RFC 2217 server on 192.168.1.42,
/// a dev server, socat serving a shell, a connected socket.
#[test]
fn tcp_bridges_are_listening_serial_servers() {
    use std::os::unix::fs::symlink;
    let dir = std::env::temp_dir().join(format!("maxicom_test_{}_bridges", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let proc = dir.join("proc");
    std::fs::create_dir_all(proc.join("net")).unwrap();
    let head = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode";
    // address, port, state, inode; 127.0.0.1 is 0100007F, 192.168.1.42 is 2A01A8C0
    let row = |i: usize, address: &str, port: u16, state: &str, inode: u64| {
        format!(
            "   {i}: {address}:{port:04X} 00000000:0000 {state} 00000000:00000000 00:00000000 00000000  1000        0 {inode} 1 0000000000000000 100 0 0 10 0"
        )
    };
    let tcp = [
        head.to_string(),
        row(0, "00000000", 4444, "0A", 101),
        row(1, "0100007F", 5555, "0A", 201),
        row(2, "2A01A8C0", 4000, "0A", 301),
        row(3, "0100007F", 3000, "0A", 401),
        row(4, "0100007F", 7000, "0A", 501),
        row(5, "0100007F", 4444, "01", 102),
    ];
    std::fs::write(proc.join("net/tcp"), tcp.join("\n")).unwrap();
    let tcp6 = [
        "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode".to_string(),
        format!("   0: 00000000000000000000000000000000:{:04X} 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 103 1 0000000000000000 100 0 0 10 0", 4444),
    ];
    std::fs::write(proc.join("net/tcp6"), tcp6.join("\n")).unwrap();
    let process = |pid: u32, comm: &str, args: &[&str], inodes: &[u64]| {
        let root = proc.join(pid.to_string());
        std::fs::create_dir_all(root.join("fd")).unwrap();
        std::fs::write(root.join("comm"), format!("{comm}\n")).unwrap();
        std::fs::write(root.join("cmdline"), args.join("\0") + "\0").unwrap();
        for (fd, inode) in inodes.iter().enumerate() {
            symlink(
                format!("socket:[{inode}]"),
                root.join("fd").join((fd + 3).to_string()),
            )
            .unwrap();
        }
    };
    let socat = [
        "socat",
        "tcp-listen:4444,reuseaddr",
        "/dev/ttyUSB0,b115200,raw",
    ];
    process(100, "socat", &socat, &[101, 102, 103]);
    let qemu = [
        "qemu-system-arm",
        "-M",
        "virt",
        "-serial",
        "telnet::5555,server,nowait",
    ];
    process(200, "qemu-system-arm", &qemu, &[201]);
    let rfc = [
        "python3",
        "esp_rfc2217_server.py",
        "-p",
        "4000",
        "/dev/ttyACM0",
    ];
    process(300, "python3", &rfc, &[301]);
    process(400, "node", &["node", "server.js"], &[401]);
    process(
        500,
        "socat",
        &["socat", "tcp-listen:7000,fork", "exec:bash"],
        &[501],
    );

    let bridges = bridges_in(&proc);
    let bridge = |address: &str, serves: Option<&str>, holder: &str| TcpBridge {
        address: address.into(),
        serves: serves.map(Into::into),
        holder: holder.into(),
    };
    assert_eq!(
        bridges,
        [
            bridge("tcp://localhost:4444", Some("/dev/ttyUSB0"), "socat (100)"),
            bridge("telnet://localhost:5555", None, "qemu-system-arm (200)"),
            bridge(
                "rfc2217://192.168.1.42:4000",
                Some("/dev/ttyACM0"),
                "python3 (300)"
            ),
        ]
    );
    assert!(bridges_in(&dir.join("none")).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// MAX-312: what makes a listener a bridge, by program: QEMU's serial or socket chardev on
/// that port, not its gdb stub nor its monitor; socat listening on that port with a device
/// or a pty on its other side; ser2net always.
#[test]
fn bridge_of_reads_the_command_line() {
    let args = |args: &[&str]| args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
    let qemu = |rest: &[&str]| args(&[&["qemu-system-x86_64"], rest].concat());
    assert_eq!(
        bridge_of(
            "qemu-system-x86_64",
            &qemu(&["-serial", "tcp::4444,server=on"]),
            4444
        ),
        Some(("tcp", None))
    );
    let chardev = qemu(&[
        "-chardev",
        "socket,id=s0,port=4555,host=localhost,server=on,telnet=on",
    ]);
    assert_eq!(
        bridge_of("qemu-system-x86_64", &chardev, 4555),
        Some(("telnet", None))
    );
    assert_eq!(
        bridge_of("qemu-system-x86_64", &qemu(&["-gdb", "tcp::1234"]), 1234),
        None
    );
    let monitor = qemu(&["-monitor", "telnet::4444,server", "-serial", "stdio"]);
    assert_eq!(bridge_of("qemu-system-x86_64", &monitor, 4444), None);
    // listening on another port than this one
    let other = args(&["socat", "tcp-l:9000", "pty,raw,echo=0"]);
    assert_eq!(bridge_of("socat", &other, 9001), None);
    assert_eq!(
        bridge_of("socat", &other, 9000),
        Some(("tcp", Some("pty".into())))
    );
    let file = args(&["socat", "TCP4-LISTEN:4001", "FILE:/dev/ttyS0,raw"]);
    assert_eq!(
        bridge_of("socat", &file, 4001),
        Some(("tcp", Some("/dev/ttyS0".into())))
    );
    assert_eq!(
        bridge_of("ser2net", &args(&["ser2net", "-n"]), 2000),
        Some(("tcp", None))
    );
    assert_eq!(bridge_of("nginx", &args(&["nginx"]), 80), None);
}
