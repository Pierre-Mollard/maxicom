# Security and data

What maxicom does on your computer: what it connects to, what it reads and
writes, and what it lets the device and other programs do. To report a
vulnerability, see
[SECURITY.md](https://github.com/Pierre-Mollard/maxicom/blob/main/SECURITY.md).

## In short

- No telemetry, no update check, no account. maxicom works the same offline.
- It connects only to the TCP links you open, and to your saved TCP links
  when you test them in the directory. It never listens on a network port.
- It never starts another program.
- It sends the device only what you, your own configuration or a program
  you allowed asks for, plus the answers to the terminal's queries, which
  you can turn off.
- Other programs can drive it through a local API, off by default. Once on,
  only your own user reaches it, and reaching the device through it stays
  off until you allow it.
- It runs as your user: no root, no service, no driver.

## Network

maxicom has no HTTP client and no TLS in its code or its dependencies. Its
only connections are TCP:

| When | Connects to |
| --- | --- |
| You open a `tcp://`, `telnet://` or `rfc2217://` [link](tcp-links.md) | The address you gave, again every 500 ms while it's down |
| `t` in the [directory](directory.md#testing-the-ports-and-links) | Each saved TCP link once: connect, then close at once |

A host name needs a DNS lookup, through the system's resolver. That's all
the traffic maxicom makes: nothing at startup, nothing in the background.
The TCP bridges the directory finds on this machine are never connected to.

A TCP link carries the device's bytes as they are: no login and no
encryption. To reach a bridge over an untrusted network, go through your own
`ssh -L`, see [Through an SSH tunnel](tcp-links.md#through-an-ssh-tunnel).

The [API](api.md) isn't a network port, see
[Programs that drive maxicom](#programs-that-drive-maxicom).

## Programs

maxicom never starts another program: no shell, no browser, no clipboard
tool, no editor.

- A link in the device's output is copied, never opened, see
  [Links](terminal-mode.md#links).
- A copy goes to your clipboard through your terminal, as an escape
  sequence (OSC 52), see
  [The clipboard goes through your terminal](limits.md#the-clipboard-goes-through-your-terminal).
- [Named commands](keybindings.md#named-commands), [triggers](triggers.md)
  and [profiles](profiles.md) run maxicom's own commands, never shell
  commands.
- maxicom has no SSH. A program on another computer reaches it through an
  `ssh` you run, see [From another computer](api.md#from-another-computer).

## What it writes

| What | Where | Holds | Removed |
| --- | --- | --- | --- |
| Config files | The config folder, see [Where its files are](install.md#where-its-files-are) | Your settings, keys, theme, triggers, plots, highlights, profiles, and the saved links: their names, ports or addresses, and line settings | When you delete them; `--reset-config` keeps a `.bak` |
| Session backups | The sessions folder, in the cache folder | Everything the device sent, when, your comments and the notifications. In line mode the `.log` holds the lines you sent too (`record_tx`) | The oldest first, past 5 GiB in all by default, see [Cleaning up old sessions](capture.md#cleaning-up-old-sessions) |
| Recordings, screenshots, downloaded files | The folders you choose | What you asked for | Never by maxicom |
| Lock files | A folder shared by all users, see [Port locks](locks.md) | maxicom's PID, your user name, the machine, the link's address, the start time | When the link closes |
| The API socket, when the API is on | Your own runtime folder (Unix) | Nothing: other programs connect to it | When maxicom exits, or at the next start after a crash |

A session backup can hold what you'd rather not keep: anything the device
printed, and in line mode what you typed, a password included. So the
sessions folder is only yours: on Linux and macOS maxicom makes it mode 700,
and narrows it to that when it finds it wider, which covers the sessions
already in it. On Windows, the folder is in your own `AppData`, closed to
other users already. Recordings, screenshots and the config files are
written with your usual file permissions, like your other files.

To keep less, or nothing:

- `enabled = false` in `[sessions]` stops the session backup (read at
  startup);
- `max_size` and `keep` in `[sessions]` limit how much is kept, see
  [Capture settings](capture.md#settings);
- `D` in the [session browser](capture.md#keys) deletes every session but
  the running ones;
- to remove everything maxicom wrote, delete its config folder and its cache
  folder (`maxicom --cache-dir` prints the sessions folder). The lock files
  and the socket go by themselves.

## What it reads

maxicom reads its own config and cache folders, and the files you name. To
list ports, find who holds one and find other maxicoms, it reads the system
folders below, each only when that happens. It reads names, links and small
status files; it opens no device to do so, except the Windows test.

### Linux

| Folder | Read for | When |
| --- | --- | --- |
| `/sys/class/tty`, `/dev` | The serial ports, and each USB port's maker, model and serial number | The directory and the port list |
| `/dev`, `/dev/serial/by-id`, `/dev/serial/by-path` | The other names of each port (udev links) | The directory |
| `/tmp`, `$XDG_RUNTIME_DIR` | Links to virtual ports (socat's `link=`), not their subfolders | The directory |
| `/proc/<pid>/fd`, `/proc/<pid>/fdinfo`, `/proc/<pid>/comm` | Which program holds a port or a virtual port | The directory, its test, opening a port |
| `/proc/net/tcp`, `/proc/net/tcp6`, `/proc/<pid>/cmdline` | The TCP bridges listening on this machine, and what they serve | The directory |
| `/proc/locks` | Who holds a `flock` on a port | Its test, opening a port |
| `/etc/locks`, `/var/lock`, `/run/lock`, `/usr/spool/locks`, `/var/spool/locks`, `/var/spool/lock`, `/usr/spool/uucp`, `/var/spool/uucp`, and the `lockdev/` in each | Other programs' UUCP lock files | Its test, opening a port |
| `/run/lock/maxicom` or `/tmp/maxicom-locks` | The links other maxicoms hold | The directory, opening a link |
| `$XDG_RUNTIME_DIR/maxicom`, else `/tmp/maxicom-<uid>` | The other maxicoms of your user, for `maxicom cli` and MCP | A client looking for maxicom; maxicom's start with the API on |

`/proc` shows only what the system lets your user see: your own processes'
open files, everyone's listening sockets.

### macOS

| Folder | Read for | When |
| --- | --- | --- |
| `/dev` | The serial ports (`cu.*`, `tty.*`) and their other names | The directory and the port list |
| The UUCP lock folders, as on Linux | Other programs' lock files | Its test, opening a port |
| `/tmp/maxicom-locks` | The links other maxicoms hold | The directory, opening a link |
| `$TMPDIR/maxicom-<uid>` | The other maxicoms of your user | A client looking for maxicom; maxicom's start with the API on |

### Windows

| Place | Read for | When |
| --- | --- | --- |
| The registry key `HKLM\HARDWARE\DEVICEMAP\SERIALCOMM` | The serial ports | The directory and the port list |
| `%ProgramData%\maxicom\locks` | The links other maxicoms hold | The directory, opening a link |
| The pipe list `\\.\pipe\` | The other maxicoms | A client looking for maxicom |

On Windows the directory's test opens each serial port to know if it's free,
see [How a port is tested](directory.md#how-a-port-is-tested).

Tab on the command line lists the folder you're typing a path in.

## What the device can do

The device's bytes are untrusted: a board may run anything, or print a
binary by mistake. maxicom shows them through its own terminal emulator.
They never reach your terminal as they are, so a device can't change your
terminal's settings, title or clipboard by itself.

| The device can | By default |
| --- | --- |
| Get answers to the terminal's queries: the cursor position, the terminal's identity and size, its modes, focus | On, see [Answering the device's queries](terminal-mode.md#answering-the-devices-queries). Only for live data in terminal mode; `answer_groups = []` turns them off |
| Read your window title or clipboard | Never, see [Never answered](terminal-mode.md#never-answered) |
| Copy to your clipboard (OSC 52) | Off: `device_clipboard` in `[terminal_mode]` |
| Show a title in the history's box | On: `show_device_title` in `[ui]` |
| Show a link | Shown underlined, only copied when you click it |
| Get an answerback on ENQ | Off: `enq_answer` is empty |
| Send a file | Only after you start a [download](file-transfers.md#downloading). The name it gives is cut to a bare file name in your download folder (a Windows device name like `NUL` or `COM1` becomes `received.bin`), and an existing file is never replaced |

A device that crashes or hangs maxicom, or gets around the table above, is a
vulnerability: please [report it](https://github.com/Pierre-Mollard/maxicom/blob/main/SECURITY.md).

## What can send to the device

Nothing reaches the device unless one of these sends it:

| Who | What | Yours to set |
| --- | --- | --- |
| You | What you type, paste, or send with a command, a file upload | — |
| The terminal | The answers to its queries, above | `answer_groups` |
| Opening a link | DTR and RTS, which can reset a board | `dtr` and `rts`, see [DTR and RTS on open](links.md#dtr-and-rts-on-open) |
| [Triggers](triggers.md) | What their rule says, when its text comes | `triggers.toml`, and `trigger add` |
| [Profiles](profiles.md) | Their `on_load` lines when a link opens | The profiles you enable; the built-in ones start disabled |
| [Named commands](keybindings.md#named-commands) | Their command line, on their key | `keymap.toml` |
| [Programs and agents](api.md) | What they send | The `device` level of `[api]`, off by default |

maxicom never types a command on its own: a trigger, a profile or a program
only sends what you wrote or allowed.

## Programs that drive maxicom

The [API](api.md) and the [MCP server](mcp.md) let scripts and AI agents use
maxicom. The API is off by default: `enabled = true` in `[api]`, or
`--headless`, turns it on, see [Turning it on](api.md#turning-it-on).

- **Who can connect:** only your own user. On Unix the API is a socket in a
  folder only you can enter (mode 700, refused if another user owns it or
  can write to it), the socket itself mode 600. On Windows it's a named pipe
  whose security allows only you, and maxicom's clients (`maxicom cli`,
  `maxicom mcp`) check that the pipe they reach is served by a process of
  your account. Another user can't pose as your maxicom. There is no network
  port: from another computer, a program goes through your `ssh`.
- **What it may do:** three levels in `[api]`. `read` (the state) and
  `control` (maxicom itself: the view, marks, settings, recording) are on;
  `device` (sending, DTR and RTS, line settings, opening links, triggers,
  profiles, transfers) is off. `ask` shows you each command first. See
  [Permissions](api.md#permissions).
- **What you see:** the programs connected show in the status bar and the
  [clients popup](api.md#the-clients-popup), where you can disconnect one.
- **An AI agent** reaches maxicom through `maxicom mcp`, a client of the same
  API: it gets the same levels as any script, nothing more.

## What it needs

- **Your user, nothing more:** no root, no setuid, no service, no driver.
- **Serial ports:** being in the port's group, `dialout` on Debian, Ubuntu,
  Fedora and RHEL, `uucp` on Arch, see [Permissions](install.md#permissions).
  On Fedora and RHEL, the `lock` group lets maxicom write a UUCP lock file
  too; it works without, see [Port locks](locks.md).
- **Windows:** nothing, but administrator rights for the
  [installer](install.md#the-installer).

## Checking what you install

Each release has checksums, build attestations and an SBOM, and its `.rpm`
is signed. See [Check a download](install.md#check-a-download).
