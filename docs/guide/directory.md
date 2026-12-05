# The directory

The directory lists everything you can open: your saved links, the serial
ports the system sees, the virtual ports that programs like socat or QEMU
made, and the TCP bridges to a serial port running on this machine. Open it
with `Ctrl-a d`, the `directory` command, or Directory in the right-click
menu.

![The directory on the Saved links tab, after a test: in use, free, reachable, refused, not found; the selected row's long address cut in the middle, in full under the table](images/directory.png)

## The tabs

| Tab | Columns |
| --- | --- |
| Saved links | Name, Address, Line (the line settings), State |
| Serial ports | Port (its path), Alias, Device, ID, State |
| Virtual ports | Name, Port, Program, State |
| TCP bridges | Address, Serves, Program, State |

A saved link's name shows in [its color](saved-links.md#its-color).

Switch tabs with Tab and Shift-Tab, Left / Right, or a click on the tab.

The directory opens on Saved links when you have at least one, with the link
in use selected. Otherwise it opens on Serial ports, or, when no serial port
is listed, on Virtual ports or TCP bridges if they have something. `●` marks
the link in use.

On Linux, a USB port's Device is its maker and product
(`Silicon Labs CP2102 USB to UART Bridge Controller`), and its ID the
`vid:pid` (`10c4:ea60`), both read from sysfs. On-board UARTs and other
systems leave them empty.

The State column shows `in use`, `opening…`, or the result of a
[test](#testing-the-ports-and-links).

A column that is empty on every row is hidden. On a narrow screen, the
address or the device column is shortened.

A long name, address, device or state is shortened in its middle, so both
its start and its end show: the end of a `by-id` path or a device name often
holds the serial number or the part that tells two boards apart.

```text
board-with-a-v…ame-for-testing  /dev/serial/by…85BI-if00-port0
```

The selected row's shortened cells are written in full under the table, one
per line after their column's name.

## Aliases

On Linux, udev gives a USB port other names that don't change when you
replug it. The Alias column shows them on the port's own row, the first by
its file name, then how many more (`myboard +1`):

1. a name from your own udev rule, in `/dev` (`/dev/myboard`);
2. `/dev/serial/by-id/...`, named after the board and its serial number;
3. `/dev/serial/by-path/...`, named after the USB socket it's in.

`s` saves a port under its first alias, so the saved link still finds the
board after a replug, when `ttyUSB0` may have become `ttyUSB1`. A link
opened through an alias marks its port in use.

## Virtual ports

Programs like socat, QEMU (`-serial pty`) or Renode make a pty that acts as
a serial port. The Virtual ports tab lists them, on Linux:

```bash
socat -d -d pty,raw,echo=0,link=/tmp/board exec:'zsh -l',pty,stderr,setsid,ctty,sane
```

```text
  Name         Port        Program
  /tmp/board   /dev/pts/8  socat (184849)
```

A pty is listed when a program holds its other end and no process has it as
its terminal: your shells, tmux panes and ssh sessions are never listed.
Its name is a link to it at the top of `/tmp` or `$XDG_RUNTIME_DIR`, like
socat's `link=`; without one, the row shows the pty (`/dev/pts/12`).
Enter and `s` use the link, so a saved link and the sessions keep that name.

Only your own programs can be read. On a kernel too old to tell which pty a
program holds, the tab stays empty.

## TCP bridges

A program serving a serial port over TCP on this machine shows on the TCP
bridges tab, on Linux, with what it serves when its command line says:

| Program | Listed when | Opens as |
| --- | --- | --- |
| ser2net | always | `tcp://` |
| socat | `tcp-listen:<port>` with a device or a pty on its other side | `tcp://` |
| QEMU | `-serial tcp:...` or `telnet:...`, or a `-chardev socket` on that port (not `-gdb` nor `-monitor`) | `tcp://` or `telnet://` |
| An RFC 2217 server | pyserial's `rfc2217_server.py`, esptool's `esp_rfc2217_server` | `rfc2217://` |

Other programs listening, a database or a dev server, aren't listed. A
bridge listening on any address or the loopback opens on `localhost`.

A bridge's state is `listening`, as it was found, and the test never
connects to it, nor to a saved link to it: socat without `fork` serves one
client and ends with it, so a test would end the bridge.

Bridges on other machines can't be found: their address is yours to give,
see [TCP links](tcp-links.md).

## Opening a link

Select a row and press Enter:

- a saved link opens with its own line settings;
- a serial port, a virtual port or a TCP bridge opens like the `open`
  command, a port with the current line settings.

The directory stays open, showing `opening…` on the row, until the link is
open. If it fails, the row says why, and the link you were using comes back
with its line settings.

## Keys

On top of the [popup keys](popups.md):

| Tab | Key | Does |
| --- | --- | --- |
| Saved links | `n` | Create a new saved link |
| Saved links | `e` | Edit the selected link |
| Saved links | `s` | Save the link in use |
| Saved links | `x`, `Del` | Delete the selected link, after a question |
| Serial ports, Virtual ports, TCP bridges | `s` | Save the selected one as a link, a port by its first alias |
| Serial ports, Virtual ports, TCP bridges | `r` | List them again (USB ports come and go) |
| All | `t` | Test the ports and the saved links |
| All | `J` | Open the [session browser](capture.md#session-browser) |

`J Sessions` at the end of the tabs' row opens it on a click too. `j` moves
down the list, as in every popup.

`n`, `e` and `s` open the saved link form, see
[Saved links](saved-links.md#editing-in-the-app).

## Testing the ports and links

`t` tests every saved link, every serial port and every virtual port, and
writes the result in the State column. Each address is tested once: a saved
link on a listed port shares the port's result. The link in use isn't
tested, nor are the [TCP bridges](#tcp-bridges) found here.

A test that gets no answer within 2 seconds shows `no answer`.

### Serial ports

| Result | Means |
| --- | --- |
| `free` | Nothing holds the port |
| `busy` | Another program holds it, named when known: `busy: picocom (1234)`, `busy: maxicom 4242 (pierre)` |
| `in use` | This maxicom has it open, under another name of the same device |
| `no access: join dialout` | You lack the permission; the group named is the one that owns the port |
| `not found` | The port is gone (unplugged) |
| `no lock` | macOS only: no lock holds it (see below) |

### TCP links

| Result | Means |
| --- | --- |
| `reachable` | The connection was accepted |
| `refused` | Nothing listens on that port |
| `unreachable` | The host can't be reached |
| `unknown host` | The name doesn't resolve |

The test connects once and closes at once. Keep in mind that the device sees
a connection, and a bridge that takes a single client may drop the one it
has.

### How a port is tested

Opening a port raises DTR and RTS, which resets boards with an auto-reset
circuit (ESP32, Arduino). So on Linux and macOS, the test never opens a
port. It looks, in order, at:

1. maxicom's own [locks](locks.md);
2. the UUCP lock files that minicom and lockdev write, minicom's naming
   included (`LCK..pts_3`);
3. `/proc/locks`, for the `flock` taken by picocom, tio, pyserial and
   maxicom;
4. the open files of the processes in `/proc`, for your own processes only;
5. the port's permissions.

The first three show any user's program. A port held by another user's
program without a lock (screen, cu) can't be seen without root, and shows
`free`.

macOS has no `/proc`, so a port that no lock holds shows `no lock` rather
than `free`.

On Windows, only opening the port tells whether it's free. The test opens it
with its settings unchanged, which may reset a board. A port held by another
maxicom is found by its lock instead, without opening it.

## For a script

In a trigger's or a profile's line, or for a program through the
[API](api.md), `directory` opens nothing and gives the tabs instead:

- `links`, the saved links of this machine, each with its `name`,
  `address`, `kind`, its `baud` and `framing` when it has them, and its
  `state`;
- `ports`, the serial ports, each with its `port`, its `aliases`, its USB
  `device` and `id` when known, and its `state`;
- `virtual`, the virtual ports, each with its `address` (its link, else its
  pty), its `pty`, its `program` and its `state`;
- `bridges`, the TCP bridges, each with its `address`, what it `serves`
  when known, its `program`, and the state `listening`.

When `links.toml` didn't load, `links_error` says why in place of `links`.

The serial and virtual ports are tested as above. The TCP links aren't: their test waits
for an answer, so their `state` is `unprobed`. A state is one word: `free`,
`in-use`, `busy`, `no-access`, `missing`, `no-lock` or `error`, with a
`detail` for who holds the port, the group to join, or the error.
