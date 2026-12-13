# Messages

This page lists the warnings and errors maxicom shows, what each one means,
and what to do about it. Search it for the words of a message you got. A
part in `<angle brackets>` is filled in: a port, a file, a reason.

Messages show up in three places:

- **on the shell**, when maxicom stops before its screen opens;
- **in a popup**, for a failure you need to see;
- **in a [notification](notifications.md)**, in the top right corner.
  They stay the time to read them, errors at least 6 seconds, see
  [How long they stay](notifications.md#how-long-they-stay).

A toggle also says its new state in a notification, like `Add CR On` or
`Display Mode is Hex`. Those aren't listed here.

## At startup, on the shell

maxicom prints these and exits.

| Message | Means | To do |
| --- | --- | --- |
| `Argument error: Unknown argument '<arg>'.` | An option maxicom doesn't know | `maxicom --help` lists them |
| `Argument error: Missing value for option '<option>'.` | An option that takes a value was last | Give its value: `-b 115200` |
| `Argument error: Invalid baud rate '<value>'`, `Invalid delay '<value>'` | A value that isn't a number | |
| `maxicom: could not open the device: <reason>` | The port given exists but doesn't open | See [Opening a link](#opening-a-link) below |
| `maxicom: could not open replay file <path>: not a recording (a .raw, its .meta or its folder)` | The path of `--replay` is a `.log` or another file | Give the recording's folder, `.raw` or `.meta`. See [Replay](capture.md#replay). |
| `maxicom: could not open replay file <path>: <reason>` | The file doesn't open | The reason comes from the system |
| `maxicom: invalid settings syntax in '<file>': …`, `invalid theme in …`, `invalid keybinding in …`, `invalid trigger in …`, `invalid plot in …` | A config file doesn't load. The message names the file, and the line or the culprit. | Fix it. See [Settings](settings.md#errors). |
| `maxicom: no cache folder on this system` | `--cache-dir` found no cache folder | |
| `maxicom: --headless needs a device: …` | `--headless` with no device given and none in `[link]` | Give one: `maxicom --headless -D <device>`. See [Headless](headless.md#starting-it). |
| `maxicom: --headless needs the API: …` | The API didn't start, its reason on the line before | See [Where it listens](api.md#where-it-listens) |

A port that doesn't exist at startup doesn't stop maxicom: it waits for
the port, behind a "Connection Lost" popup.

maxicom prints this one as it quits:

| Message | Means | To do |
| --- | --- | --- |
| `maxicom: the disk didn't answer for 5 s: the end of the session backup or recording isn't written` | The quit waited 5 seconds for the capture files, the disk didn't answer (a network drive whose server went away) | See [On a network drive](troubleshooting.md#on-a-network-drive) |

## Opening a link

These come back as a notification, in the [directory](directory.md)'s
test column, or on the shell at startup.

| Message | Means | To do |
| --- | --- | --- |
| `permission denied opening serial port '<port>'` | Your user can't open the port | On Linux, join the `dialout` group (`uucp` on Arch). See [Troubleshooting](troubleshooting.md#permission-denied-linux). |
| `serial port '<port>' is held by <holder>` | Another program has the port | Close it, or detach it there. See [Port locks](locks.md#when-a-port-is-already-held). |
| `serial port '<port>' is busy (already in use by another application)` | The system refused the port as busy, without naming the holder | Find the program that has it open |
| `failed to open serial port '<port>' at <baud> baud: <reason>` | Any other open failure | The reason comes from the system |
| `could not connect to '<address>': <reason>` | A TCP host refused, or can't be reached | Check the host and port. See [TCP links](tcp-links.md). |
| `<label> is open in <holder> too` | A TCP link another maxicom also has open (warning only) | Nothing, if the server takes several clients |
| `the server refuses RFC 2217: no line settings` | An `rfc2217://` server that doesn't speak RFC 2217, such as a plain telnet port | Use `telnet://`, or turn RFC 2217 on in the server. See [TCP links](tcp-links.md#line-settings-on-an-rfc-2217-link). |
| `Failed to reattach: <reason>` | `Ctrl-a D` couldn't open the port again; the link stays detached | Free the port, then `Ctrl-a D` again |

## While a link runs

| Message | Means | To do |
| --- | --- | --- |
| `Serial port lost`, `TCP connection lost` | The device went away; the Connection Lost popup shows | Nothing: it reopens when the device comes back |
| `Serial port detached` | `Ctrl-a D` closed it | `Ctrl-a D` opens it again |
| `Device idle for <n>s: port detached` | Nothing came in for `inactivity_detach_timeout` | `Ctrl-a D`. See [Idle links](links.md#idle-links). |
| `Serial port read error` | Reading failed; the link is treated as lost | |
| `break: <reason>` | The port refused the break | |
| `The port is detached: it opens with these settings` | New line settings while detached; they apply at the next attach | |
| `the server set <value>, asked <value>` | An RFC 2217 server answered a line setting or control line with another value than the one asked | Pick a value the remote port supports |
| Popup "Serial Conf Rejected" | The driver refused the new line settings, and the port kept its old ones. The details name the fields. | Pick settings the adapter supports |
| `A file transfer is running: cancel stops it` | A key typed during an `upload`, which owns the link; said once per upload | Wait for the end, or `cancel`. See [While it runs](file-transfers.md#while-it-runs). |

## Commands

A command that fails says why, prefixed with its name, and drops the rest
of its line: `(<n> more not run)` says how many commands were dropped.
See [Command line](command-line.md).

| Message | Means |
| --- | --- |
| `unknown command '<name>'` | No command has this name. Tab completes the names. |
| `<command>: missing argument <name>` | An argument is missing |
| `<command> takes no argument`, `takes <n> argument(s) at most` | Too many arguments |
| `<command>: bad argument <n>: <reason>` | An argument doesn't parse, like `'x' is not on/true/1 or off/false/0` or `odd number of hex digits` |
| `unclosed quote`, `bad escape '<text>'` | The line itself doesn't parse. See [Writing arguments](command-line.md#writing-arguments). |
| `a replay has no link to send to` | A command that sends, during a replay |
| `the port isn't open (detached or reconnecting)` | A command that needs the open port |
| `a TCP link has no <settings>, its bridge sets them` | `baud`, `dtr`, `break` and the like on a raw or telnet TCP link |
| `hardware flow control drives RTS (flow none first)` | `rts` with `flow rtscts` |
| `a file is being sent already (cancel stops it)` | A second `send-file`, `upload` or `download` |
| `<path> isn't a folder: YMODEM files come with their names` | `download ymodem` with a file path. See [Where the files go](file-transfers.md#where-the-files-go). |
| `a file transfer is running (cancel stops it)` | `send`, `send-hex`, `send-line` or `mash` during an `upload` or a `download`. See [While it runs](file-transfers.md#while-it-runs). |
| `a mash runs (cancel stops it)` | `upload` or `download` while a `mash` runs |
| `Stopped receiving <file>, kept as <part>: <why>` | A download stopped in a file, its partial file kept. See [When a download fails](file-transfers.md#when-a-download-fails). |
| `a mash runs already (cancel stops it)` | A second `mash` |
| `mash: '<text>' didn't come in` | The mash timed out |
| `Mash stopped: <why>` | A key was typed, the link closed, or a replay started |
| `wait-for: '<text>' didn't come in` | None of the texts of `wait-for` came in time |
| `wait-for: <why> before '<text>' came in` | The link closed, or a replay started, while `wait-for` waited |
| `Stopped sending <file> at <n>%: <why>` | The write failed, the link closed, a replay started, or an upload failed. See [When an upload fails](file-transfers.md#when-an-upload-fails). |
| `Cancelled: <file> at <n>%`, `Cancelled: <file>, kept as <part>` | Your `cancel` stopped a transfer; a download keeps its partial file. See [Stopping a transfer](file-transfers.md#stopping-a-transfer). |
| `no trigger named '<name>'`, `triggers.toml has no trigger` | `trigger` names no trigger. See [Triggers](triggers.md). |
| `no plot named '<name>'`, `plots.toml has no plot` | `plot` names no plot, or the file has none. See [Plots](plots.md). |
| `No plot shown` | `plot-freeze` with no plot shown |
| `screenshots are in terminal mode` | `screenshot` in line mode |
| `no replay runs`, `the replay isn't paused`, `the replay is finished …` | A replay command with nothing to act on |
| `a replay can't open a link (replay-stop ends it)` | `open` during a replay |
| `line <n> isn't there: <first> to <last>` | `scroll-to` or `select` on a line the history dropped, or not in yet |
| `'<text>' is not line or line:col` | A `select` position that doesn't read |
| `the alternate screen has no scrollback` | `scroll-to` or `select` while a full-screen program runs in terminal mode |
| `attach: a replay has no link`, `detach: a replay has no link` | `attach` or `detach` during a replay |
| `attach: no device picked yet`, `detach: no device picked yet` | `attach` or `detach` before a port is picked in the directory |

## Config files

| Message | Means | To do |
| --- | --- | --- |
| Popup "Config Reload Failed" | A file doesn't load; the running config stays. The details name the file and the line. | Fix it, then reload |
| `Config reloaded; restart to apply: <settings>` | Those settings are only read at startup | Restart maxicom. See [Reload](settings.md#reload). |
| `Keymap: unreachable <keys>` | Keys in `[line_mode]` or `[terminal_mode]` that the prefix or `[direct]` take first | Bind them to other keys. See [Keybindings](keybindings.md#sections). |
| `Unknown keys in <file>: <keys>` | Keys of `config.toml`, `theme.toml` or `plots.toml` the app doesn't read, such as a typo: each takes its default | Fix or delete them, see [Unknown keys](settings.md#unknown-keys) |
| `invalid link in '<file>': link #<n> '<name>': <problem>`, `invalid syntax in '<file>'` | `links.toml` doesn't load; maxicom runs without saved links | Fix the file. See [Saved links](saved-links.md). |
| `changed in the file meanwhile: not saved` | `links.toml` changed since the directory read it | Open the directory again and redo it |
| `No plot named '<name>' in plots.toml: plot off` | `--plot` or `plot` in `config.toml` names no plot of the file | Fix the name. See [Plots](plots.md#showing-a-plot). |
| `Plot <name> is gone from plots.toml: plot off` | A reload removed the plot shown | Pick another one with `Ctrl-a g` |

## Recordings and sessions

| Message | Means | To do |
| --- | --- | --- |
| Popup "Capture Failed" | The recording's file or folder can't be created | Check the path and its rights |
| `recording <stream> already (record-stop stops it)` | `record-start` while a recording runs | `record-stop` first |
| `Full recording stopped: the device changed` | Another port, line settings, encoding, or a replay | Start a new recording. See [Full recordings](capture.md#full-recordings). |
| `Session backup off: <reason>` | This session isn't backed up, usually because the cache folder can't be written | Check the folder: `maxicom --cache-dir` |
| `Session not restored: too much data came in while asking` | More than 4 MiB arrived while the restore question was up | See [The question](capture.md#the-question) |
| `Session not restored: the disk didn't answer` | The last session wasn't found and read within 3 seconds; what came in shows | See [On a network drive](troubleshooting.md#on-a-network-drive) |
| `Session not restored: <reason>` | The last session couldn't be read back | |
| `The disk doesn't keep up: the captures wait in memory, past 32MB what comes in isn't saved` | The session backup and the recording wait for a disk that didn't answer for 5 seconds, or more than 32 MiB waits | See [On a network drive](troubleshooting.md#on-a-network-drive) |
| `The captures are written again`, `The captures are written again: <size> received meanwhile weren't saved` | The disk answers again; what came in past the 32 MiB isn't in the files | |
| `No session folder` | The session browser found no cache folder | |
| `A running session can't be replayed` | In the session browser, on a `●` session | |
| `Session not deleted: <reason>` | The session browser couldn't remove its folder | |
| `Failed to save screenshot: <reason>` | The screenshot's file can't be written | Check the path |

## The screen

| Message | Means | To do |
| --- | --- | --- |
| `Terminal window too small (<c>x<r>). Minimum is 30x8` | The window is under 30 columns or 8 rows | Make it bigger |
| `Raw side panel hidden: …`, `Plot hidden: …` | The room left is under 50 columns for a panel on the right, 12 rows at the bottom; with both shown, the raw side panel goes first | Make the window bigger, or shrink the other panel |
| `Line wrap: line mode only` | `Ctrl-a w` in terminal mode, where the screen always wraps | See [Terminal mode](terminal-mode.md#screen-size) |
| `SideView is Off` | Resizing the side panel with neither the raw side panel nor a plot shown | `Ctrl-a B` or `Ctrl-a g` shows one |
| `Clipboard error: <reason>` | The copy couldn't be sent to your terminal | See [Troubleshooting](troubleshooting.md#a-copy-doesnt-reach-the-clipboard) |
