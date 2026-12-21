# Command line

`Ctrl-a :` opens a `:` prompt where you type commands. Enter runs the line.
Esc hides the completion list when one is shown, and closes the prompt
otherwise.

Every action of the [keybindings](keybindings.md#actions) is a command
(`toggle-local-echo`, `record`...), and the command line adds commands that
take arguments (`send`, `open`, `baud`...). Unlike a key's action, a command
waits its turn: see [Actions and commands](keybindings.md#actions-and-commands).
Several commands chain with `;`:

```text
dtr off; sleep 100; dtr on
```

If a line has an unknown command or a bad argument, nothing in it runs: the
error shows and the prompt stays open so you can fix it.

This page lists every command. Those that belong to a topic, like `baud` or
`replay`, are explained in its chapter too, linked from each section here.
The ones that exist only as commands, like `send`, `mash` or `dtr`, are
explained here.

![The command line after typing re, with the matching commands and their help listed](images/command-line.png)

## Writing arguments

- Quote an argument that has spaces.
- `"..."` understands the escapes `\r`, `\n`, `\t` and `\xNN`.
- `'...'` is taken literally.
- A path or an address keeps its `\` as typed, for Windows:
  `replay C:\Users\me\boot.raw`, `open \\.\COM10`. There, `\` still escapes
  a space.

## Completion

As you type, the completions of the word before the cursor are listed:
command names with their help, then the values the argument accepts. The
selected command's usage and full help show under the list.

- Tab, Shift-Tab, Up and Down put each completion in place in turn, and so do
  Ctrl-n and Ctrl-p.
- The mouse wheel scrolls the list.
- A single completion, or a click on one, is taken with a space after it.

An empty line, or a line recalled from the history, lists nothing until you
press Tab (which lists without picking) or type.

## History

When no completion list is shown, Up and Down (or Ctrl-p and Ctrl-n, as in a
shell) walk through the lines that ran, newest first, back to the line being
typed. Only the lines starting
with what you typed are shown: type `send`, then Up, to walk the `send`
lines.

`history_size` in `[command_line]` (default `100`) sets how many lines are
kept, and a reload applies it at once. The history lasts for the session
only.

## Commands

### Sending data

| Command | Does |
| --- | --- |
| `send <text>` | Sends the text as is, its escapes as bytes: `send AT\r`, `send "hello world\r\n"` |
| `send-hex <bytes>` | Sends bytes written in hex, without spaces: `send-hex 0d0a` |
| `send-line <text>` | Sends the text and the line ending Enter sends in line mode (`tx_eol`), in either mode: `send-line "ls -l"`. `send-line ""` sends the line ending alone. |
| `send-file <path> [line-delay-ms]` | Sends a file as it is, see below |
| `upload <xmodem\|xmodem-1k\|ymodem> <path>` | Sends a file to a receiver like U-Boot's `loady`, see below |
| `download <xmodem\|ymodem> [path]` | Receives files the device sends (`sb`, `sx`), see below |

#### Sending a file

`send-file` sends the file as is, paced to the baud rate and framing (10
bits a byte in 8N1, 12 in 8E2). With a delay, it waits that long after each
line, for a device without flow control.

`upload` sends it with XMODEM or YMODEM, to a receiver that checks each packet:
U-Boot's `loady` and `loadx`, `rx`, `rb`. It waits for the receiver to ask,
started before or after it.

`download` receives what the device sends with XMODEM or YMODEM, into
`[transfers] dir` or the folder given.

All show their progress on a row over the status bar, and `cancel` stops
them. The rest of the line waits for the file: `send-file a; send b` sends
`b` once the file went through. See [File transfers](file-transfers.md).

### Control lines and break

| Command | Does |
| --- | --- |
| `dtr on\|off` | Sets the DTR line |
| `rts on\|off` | Sets the RTS line. Refused with hardware flow control, since the driver drives RTS then. |
| `break [ms]` | Holds the line in break, 250 ms by default. The rest of the line waits for it to end. |

`true` / `false` and `1` / `0` work too.

### Port settings

| Command | Does |
| --- | --- |
| `baud <rate>` | Sets the baud rate |
| `framing <8N1>` | Sets the data bits, parity and stop bits |
| `flow none\|hw\|sw` | Sets the flow control |

They work like the [line settings popup](links.md#line-settings). On a
detached port, they are kept for when it opens.

The control lines, `break` and these three need a serial port or an
RFC 2217 link: a raw or telnet TCP link (whose bridge owns the lines and
settings) and a replay refuse them.

### While the port isn't open

When the port is detached, lost or reconnecting, `send`, `send-file`,
`upload`, `download` and the control lines are refused. `baud`, `framing` and
`flow` are kept for when it opens.

### Switching links

`open <name | address>` switches to another link, like picking it in the
[directory](directory.md). See [Switching links](links.md#switching-links).

```text
open board                      # a saved link, with its line settings
open /dev/ttyUSB1               # another port, current line settings kept
open tcp://192.168.1.50:4000    # a TCP link
open file://boot.raw            # a replay
```

- A saved name is looked for before a device.
- A bad address is refused before the line runs.
- It completes the saved links, the schemes and the serial ports the system
  lists, then paths after `file://` or a `/`.
- The rest of the line waits until the link is open:
  `open COM4; send AT\r`. With no answer after a while (twice the connect
  timeout), the rest of the line doesn't run.
- If the port fails to open, the previous link comes back, its screen as it
  was.
- Another device starts on a clean screen, with its last session restored
  and its own backup (see [Restore](capture.md#restore)). With
  `restore = "ask"`, the rest of the line waits for your answer.

`toggle-attach` detaches and attaches the link, like `Ctrl-a D`. In a line,
`attach` and `detach` are safer: they do nothing when the link is already
attached or detached, so they never do the opposite of what you meant.
`attach` (and `toggle-attach` when it attaches) waits for the link to open,
like `open`; when it can't, the rest of the line doesn't run.

### Replay

| Command | Does |
| --- | --- |
| `replay <path> [delay-ms]` | Plays a recording in the link's place, waiting `delay-ms` (0 to 10000, none by default) between buffers. Same as `open file://path`. |
| `replay-stop` | Goes back to the live link |
| `replay-pause` / `replay-resume` | Pauses / resumes |
| `replay-speed <delay-ms>` | Changes the delay |
| `replay-restart` | Plays it again from the top |
| `replay-at <session> <offset>` | Loads a session of the [session folder](capture.md#session-backup) up to the line at `offset` in its `.raw`, nothing after: a [search hit](#searching-the-sessions)'s `session` and `offset` |

See [Replay](capture.md#replay). A [group replay](capture.md#replaying-a-group)
is loaded at once, so only `replay-stop` applies to it, and so is
[a replay up to a hit](capture.md#replaying-up-to-a-search-hit).

### Searching the sessions

```text
search-sessions [filters] <text>...
search-sessions-back [filters] <text>...
search-sessions-page <forward|backward> <from> <count> [filters] <text>...
```

These search every session backup for the lines holding a text, as the
[session browser's search](capture.md#searching-the-sessions) does: the
bytes received, escape sequences taken out, case ignored. `search-sessions`
goes from the oldest session, from its start; `search-sessions-back` from the
newest, from its end. Both give the first 50 hits. `search-sessions-page`
gives `count` hits (500 at most) from the hit numbered `from`, for a program
going through many.

The words before the text narrow the sessions read:

| Filter | Keeps |
| --- | --- |
| `device:<port>` | The sessions of a device, by the name the hits give it: `ttyUSB0`, `COM3`, `192.168.1.20_2217`. Case is ignored |
| `since:<period>` | The sessions started from the first day of the period on |
| `until:<period>` | The sessions started up to the last day of the period |
| `in:<period>` | Both at once: the sessions started in the period |

A period is a day, `2026-11-19`, an ISO week, `2026-W47` (Monday to Sunday),
or a month, `2026-11`, in your local time. The text starts at the first word
that isn't a filter, so `brownout:` or `http://x` are searched as they are.

```text
search-sessions brownout
search-sessions device:ttyUSB0 since:2026-11 Guru Meditation
search-sessions-back in:2026-W48 rst:
```

Typed by you, the search reads the files while you go on: the rest of the
line runs at once, and the answer opens in a popup when it's done. A popup
already open keeps its place, and a toast says how many hits there are
instead. A new search of yours replaces one still running, and `cancel`
stops it.

From a [program](api.md) or a trigger, the line waits for the answer:
`text`, the filters given (`device`, `since`, `until`), `direction`, `from`,
`total` (the hits in all), `cut` (more hits after the ones given),
`sessions` (how many were read), and `hits`. Each hit has its `session` (the
session's folder name), its `name` when it has one, its `device`, `offset`
and `end` (where the line is in the session's `.raw`), its `time` (when it
came in, UTC, when known) and its `line`. `replay-at` with a hit's `session`
and `offset` shows it.

### Saved links

| Command | Does |
| --- | --- |
| `link-save [name]` | Saves the link in use to `links.toml`, under its address's name when none is given (`ttyUSB0`) |
| `link-delete <name>` | Deletes a saved link; the names complete |

Both refuse what the [directory](directory.md) refuses, and stop the rest of
the line. See [Saved links](saved-links.md).

### Naming the session

| Command | Does |
| --- | --- |
| `session-name [text]` | [Names](capture.md#naming-a-session) the running session, in quotes when it has spaces; without text, takes its name away |

Without a running session it refuses, and stops the rest of the line.

### Recording

| Command | Does |
| --- | --- |
| `record-start full\|text [path]` | Starts a recording without the dialog: `full` to the folder `path`, `text` to `path.log`. Without a path, the dialog's name in `capture.dir`. |
| `record-stop` | Stops the recording. Does nothing when none runs. |

Only one recording runs at a time: `record-start` refuses while one runs,
and stops the rest of the line. `record` opens the dialog, like `Ctrl-a l`.
See [Recordings](capture.md#recordings).

### Settings

| Command | Does |
| --- | --- |
| `set <setting> <value>` | Sets a setting to a value, named as `get` names them: `on\|off` for a switch, `set line-wrap char`. Does nothing when it's already so. The values complete. |
| `mode line\|terminal` | Switches to line or terminal mode. Does nothing when it's already so. |
| `encoding utf8\|ascii\|cp437\|latin1` | Sets how the received bytes are read |
| `resize <rows> <cols>` | Sets the terminal size, 1 to 9999 each, like the `Ctrl-a W` popup. `term-size` reads it. |

See [Setting a value directly](settings.md#setting-a-value-directly) and
[Text encoding](encoding-and-newlines.md#text-encoding).

### Reading the state

These commands read maxicom's state and change nothing. They are there for
scripts first, and you can run them too.

| Command | Does |
| --- | --- |
| `status` | Shows the link (its name, kind, state, baud, framing and flow control), DTR and RTS, the mode, the encoding, the bytes received and sent, the recording, the session backup, the file being sent, the profiles laid and the lines running |
| `get [setting]` | Shows a setting's value, or every setting's |
| `raw [from] [count]` | Shows the last bytes received as hex and text, 4096 by default, skipping `from` newest |
| `raw-since <offset> [count]` | Shows the bytes received from an offset on |
| `raw-time <offset>` | Shows when the byte at an offset came in, to the millisecond |
| `history [from] [count]` | Shows the last lines of line mode's history |
| `history-since <line> [count]` | Shows line mode's lines from a line number on, the way a script polls them |
| `partial-line` | Shows the line mode line still coming in |
| `comment-list` | Shows the [comments](comments.md): their line, who wrote them, their text |
| `history-size` | Shows how many lines the history holds, and how many its limit and Clear history dropped |
| `rows [text\|colors] [from] [count]` | Shows the last terminal rows that scrolled up into the scrollback |
| `rows-since <row> [count] [text\|colors]` | Shows the terminal rows that scrolled up from a row number on |
| `screen [text\|colors]` | Shows the terminal's screen, as text or with its colors |
| `term-size` | Shows the terminal's rows and columns |
| `cursor` | Shows the terminal cursor's row and column, and whether it shows |
| `matches <text> [line\|terminal] [count]` | Shows where a text is found, any case, as a search finds it |
| `matches-bytes <hex> [line\|terminal] [count]` | Shows where bytes are found, written in hex like `1b 5b` |
| `selection` | Shows copy mode's selection: its ends and its text |
| `commands [name]` | Lists every command with its help, or shows one in detail |
| `event-log [from] [count] [kind]...` | Shows the last [events](protocol.md#events), skipping `from` newest, only the kinds named |
| `event-log-since <seq> [count] [kind]...` | Shows the events after number `seq`, for a script that polls |

The answer opens in a popup, one line each. Enter or `c` copies the selected
line, `a` the whole answer. No key runs these by default: bind one in
`keymap.toml` if you use it often, see
[Actions and commands](keybindings.md#actions-and-commands). In a trigger's
or a profile's line they do nothing.

#### Bytes, lines and rows

What the device sent can be read three ways. Each is numbered, so a script
can follow it from where it stopped:

| What | Numbered by | The last ones | From a number on | Still changing |
| --- | --- | --- | --- | --- |
| The bytes received | Offset | `raw` | `raw-since` | Nothing: a byte is final |
| Line mode's lines | Line number | `history` | `history-since` | `partial-line` |
| The terminal rows that scrolled up | Row number | `rows` | `rows-since` | `screen` |

A number never changes and is never given twice. An offset counts every
byte received, a line number every line, a row number every row that
scrolled up, the dropped ones included: when the oldest go, past the limit or
with Clear history, the others keep their numbers. The count starts with the
device's screen: switching to another device or starting a replay counts
from 0 again.

Every answer starts the same way:

| Field | Is |
| --- | --- |
| `oldest` | The first number still kept |
| `newest` | The number the next one will get: `raw-since`, `history-since` or `rows-since` from it gives what comes next |
| `cut` | `true` when something before the first one given is left out: older ones kept but past `count`, or, from a number on, ones dropped before you asked |

Then `raw` gives `start`, the offset of its first byte, and the bytes, their
text escapes written the way `send` reads them (`\r`, `\x1b`). `history`
gives its lines, each with its number, its time when known and its text.
`rows` gives its rows, each with its number, its text, and `wrapped` when
the terminal cut a long line there and went on in the next row.

#### Finding a text

`matches` finds a text the way a search does, any case, without opening
the search: in line mode the lines as the display mode shows them, in
terminal mode the rows, the scrollback's then the screen's. It reads the
mode shown unless you name one, and is refused when that mode isn't fed.
`matches-bytes` finds bytes in the bytes each line came with, written in
hex as the search takes them (`1b 5b`, `1b5b` or `0x1b`); in terminal mode
it finds them in the rows' text.

It gives how many it found (`total`) and the newest `count` (50 by default,
500 at most), oldest first, `cut` when older ones are left out. Each has its
line number as `history-since` counts it (`line`) or its row number as
`rows-since` counts it (`row`), its column in characters from 0 (`col`), and
the text it was found in. The screen's rows are numbered after the
scrollback's, so a match there may not be in `rows` yet:

```text
matches error
matches-bytes '1b 5b 32 4a' terminal 5
```

#### Rows that scrolled up

`rows` and `rows-since` give only the rows that went up into the scrollback.
The rows still on the screen can be written again: `screen` reads them.
While a full-screen program uses the alternate screen, nothing scrolls up and
the scrollback can't be read under it: `rows` and `rows-since` give no rows
until it ends.

`colors` keeps the colors as escape sequences, as `screen colors` does. In
`rows-since`, it comes after the count: `rows-since 120 50 colors`.

#### The line still coming in

`partial-line` gives the line line mode hasn't seen the end of yet: the
number it gets once it ends, the time it started and its text so far. A
prompt waiting for your input is there, as its line ending never came. With
nothing coming in, its text is empty.

#### Which mode answers

The bytes are kept whatever the mode, so `raw` and `raw-since` always
answer. The other getters belong to one mode: `history`, `history-since`,
`partial-line` and `history-size` to line mode, `rows`, `rows-since`,
`screen` and `cursor` to terminal mode. When that mode doesn't receive the
bytes (turned off by `disabled_mode`, or hidden with
`dual_mode_buffering = "active_only"`), they fail and say why, rather than
show what it held before.

#### Settings by name

`get` names the settings the way `set` does, and gives the others' names
too. A setting with two values shows `true` or `false`. The others show the
value as `settings.toml` writes it, like `word` or `grow_only`.

| Name | Setting |
| --- | --- |
| `mode`, `encoding`, `local-echo`, `timestamps`, `mouse`, `answer-queries`, `byte-trace`, `add-cr`, `add-lf`, `show-comments` | As `mode`, `encoding` and `set` take them |
| `line-wrap`, `indent-wrap`, `prefix-place`, `display-mode`, `display-raw`, `tx-eol` | Line mode's wrapping, prefixes, display, raw view and line ending |
| `size-mode`, `backspace` | Terminal mode's size mode and Backspace byte |
| `plot` | The plot shown, `off` when none |

#### Lines and how many

`history` gives 50 lines by default and 500 at most. It counts from the
newest: `history 0 10` is the last 10 lines, and `history 10 10` the 10
before them. `history-since 120` gives the lines from number 120 on, 50 by
default too. `rows` and `rows-since` count the same way, with the format
first in `rows`: `rows text 0 10` is the last 10 rows.

`history-size` gives the lines the history holds, the ones its limit
dropped (`dropped`) and the ones Clear history took away (`cleared`).

`notifications` takes the same `[from] [count]` in a trigger's or a
profile's line, below.

#### DTR and RTS

`status` gives the level maxicom last set on each line since the link
opened: `on` or `off`, from the link's `dtr` and `rts` settings at the open,
or the `dtr` and `rts` commands since. `unset` means maxicom hasn't touched
it, so it's as the system left it. Under hardware flow control, RTS is the
driver's and stays `unset`. A `dtr` or `rts` setting changed while the link
is open counts from the next open.

#### Popups that answer

`marks`, `triggers`, `notifications`, `clients`, `profiles`, `help`,
`sessions` and `directory` open their popup for you. In a trigger's or a profile's line, where no popup can
open, they give their content instead, and the line goes on: the marks of
each mode (a client's with its name in `client`), each trigger with its
counts, its last fire and where it comes from, the notifications said, the
[API](api.md#the-clients-popup) clients connected, the profiles of the
folder with their description and whether each is on and laid.

`help` gives the keys by where they work, as the help's tabs list them:
`prefix`, `direct`, `copy-mode`, `search`, `line-mode`, `terminal-mode` and
`popups`. Each key has the key as you type it (`Ctrl-a h`, the prefix's
written with the prefix), the `name` of the action or the named command it
runs, and its `help`. So a script can tell you which key does what with
your own `keymap.toml`.

`sessions [filter]...` gives the session backups, the oldest first, kept by
the filters `search-sessions` takes: `device:`, `since:`, `until:` and
`in:`. Each has its `stem` (the folder's name, what `replay-at` takes), its
`name` when you gave it one, its `device`, its `start` and `end` as
[times](protocol.md#times) when known, its `size` in bytes, `running` while
it still records, and the `day`, `week` and `month` it started in, local as
the session browser groups them (`2026-12-01`, `2026-W49`, `2026-12`):

```text
sessions device:ttyUSB0 since:2026-W48
```

`directory` gives the saved links, the serial ports, the virtual ports and
the TCP bridges with their state, see
[the directory](directory.md#for-a-script).

#### The screen

`screen` reads the live screen, even while you've scrolled back. `screen
colors` keeps the colors as escape sequences; the popup shows them as
`␛[1m`, and copying keeps the real escapes.

### Search, selection and screenshots

| Command | Does |
| --- | --- |
| `search <text>` | Starts a search forward for the text in copy mode, the bar open on it |
| `scroll-to <line>` | Centers the view on a line by its number, as a mark jump does: `history-since`'s number in line mode, `rows-since`'s in terminal mode. In copy mode, the cursor moves there. A line no longer kept is refused. |
| `select <from> <to>` | Enters copy mode with a selection, to show something on screen, and brings it into view. A position is a line number (the whole line) or `line:col`: `select 120 125`, `select 120:4 121:10`. |
| `select-clear` | Leaves copy mode, its selection gone. Does nothing out of copy mode. |
| `screenshot <name>` | Saves the terminal at once, without the dialog. Terminal mode only. |

A bare screenshot name is saved in `screenshot.dir`. A `.ans` name keeps
the colors; anything else is text, and `.txt` is added to a name without an
extension. See [Search](search.md) and [Screenshots](capture.md#screenshots).

`scroll-to` and `select` number the lines as `history-since` does in line
mode and `rows-since` in terminal mode. In terminal mode the screen's rows
follow the scrollback's: its top row is `rows-since`'s `newest`, so the
screen can be selected too. Columns count from 0, in characters in line
mode and cells in terminal mode; a column past the end of its line stops
at its end. `select` takes the place of copy mode and of a selection you
were making; Esc leaves it as usual. Neither works on the alternate screen.

#### What `select` shows

`select` moves the view to its selection, even one already on screen: the
selection's middle goes on the view's middle row. A selection taller than
the view starts on its top row instead.

It then says what it selected, with the ends as `select` takes them and the
characters a copy would take, newlines included: `Selected 120:4 to 121:10,
40 chars`. A column past the end of its line says so: `Selected 19:3 to
19:6, 4 chars (col 99 past the line end, cut to 6)`.

`selection` reads the selection at any time, whether `select`, the keys or
the mouse made it:

| Field | Is |
| --- | --- |
| `mode` | `line` or `terminal`, the mode shown |
| `line_wise` | `true` when it takes whole lines |
| `from`, `to` | Its ends as `select` takes them: `120` for a whole line, `120:4` otherwise |
| `cut` | `true` when the text was cut after its first 500 lines |
| `text` | What a copy would take |

Out of copy mode, in copy mode without a selection, and on the raw side
panel, it shows `none`.

### Waiting and stopping

| Command | Does |
| --- | --- |
| `sleep <ms>` | The rest of the line waits that long, up to a minute. The screen stays live. |
| `cancel` | Stops the file being sent and a `mash`, and drops the commands waiting. In a trigger's line, only that trigger's. |
| `disconnect-clients` | Drops every program connected to the [API](settings.md#api): their commands are stopped and their connections closed. The API keeps listening, so a program can connect again. No key by default. |

Your lines run one after the other: a line run while another of yours is
waiting runs after it. A line starting with `cancel` is the exception: it
runs at once, so `cancel; send x` doesn't wait.

A command that takes a while holds the rest of its line until it is done:
`sleep`, `break`, `open` (until the link is open), `mash` and `wait-for`
(until their text comes in) and the file transfers, `send-file`, `upload`
and `download` (until the file went through).

A [trigger](triggers.md)'s line and a [profile](profiles.md)'s run beside
yours, not behind them. While your line waits on one of these, theirs goes
on, and the other way round. A command that fails stops only the rest of its
own line.

### Waiting for a prompt: `mash`

```text
mash <text> <until> [every-ms] [timeout-ms]
```

`mash` sends the text at once, then again every 50 ms (by default) until
`until` comes in, for at most 15 seconds. It's made for bootloaders that
only listen for a moment after a reset.

The rest of the line waits for `until`:

```text
mash ' ' '=> '; send "printenv\r"
```

The timeout, a key typed for the device, `cancel`, a detach or a lost link
stop it, and drop the rest of the line.

While it runs, the status bar shows `⟳ mash`; a click stops it.

With a reset first, on one key:

```text
dtr off; rts on; rts off; mash ' ' '=> '
```

### Waiting for the device: `wait-for`

```text
wait-for <text>...
wait-for-ms <ms> <text>...
wait-for-since <offset> <ms> <text>...
```

`wait-for` holds the rest of the line until one of the texts comes in, for
at most 10 seconds; `wait-for-ms` sets how long, up to 10 minutes. Only what
comes in after it starts counts, and a text cut between two reads is still
found. The texts take the same escapes as `send`.

```text
send "flash\r"; wait-for OK ERROR; send "reset\r"
```

A toast says which text came in. The timeout, `cancel`, a lost link or a
replay starting drop the rest of the line. Unlike `mash`, it sends nothing:
it only waits.

`wait-for-since` also counts the bytes received from a byte offset on, the
offsets `raw` and `raw-since` give. It searches the bytes kept since then
first, and ends at once when a text is there; otherwise it waits as
`wait-for-ms` does. This is for a script that resets a board, then waits for
its boot: it reads `newest` from `raw 0 1` before the reset, so the first
boot line can't come in between the reset and the wait.

```text
board-reset; wait-for-since 18240 5000 "rst:"
```

When the bytes from that offset are gone already, past the bytes kept, the
search starts from the oldest one kept, and a note says so.

### Triggers

`trigger on|off|toggle [name]` arms, disarms or toggles all the triggers,
or the one named. `trigger reset [name]` sets their counts back to zero. The
names complete. See [Triggers](triggers.md).

`trigger add <name> <match> <run> [options]` adds a trigger until you quit,
and `trigger remove <name>` removes it. See
[Adding triggers at runtime](triggers.md#adding-triggers-at-runtime).

### Plots

| Command | Does |
| --- | --- |
| `plot <name>` | Shows that plot. The names complete. |
| `plot off` | Hides it |
| `plot` | Shows the next plot, off after the last |
| `plot-freeze` | Freezes the chart, or gives it back live |
| `plots` | Shows the plots of `plots.toml`, the one shown, and each of its series' last value |

See [Plots](plots.md).

### Profiles

| Command | Does |
| --- | --- |
| `profile load <name>` | Lays the profile over the config, on top of the link's. Does nothing when it's already there. The names complete. |
| `profile unload <name>` | Takes it off. Does nothing when it isn't there. |
| `profile` | Says the profiles laid |

A profile loaded this way lasts until the link changes: it isn't saved in
`links.toml`. The session's backup remembers it, so its replay lays it too.
See [Profiles](profiles.md).

### Notifications

| Command | Does |
| --- | --- |
| `notify <info\|success\|warn\|error> <text>` | Shows a notification of yours: `notify warn "power-cycle the board"` |
| `notifications` | Opens the notifications said so far, to read one again |

It follows the rules of maxicom's own: see [Notifications](notifications.md).
It sends nothing to the device, so a [trigger](triggers.md) or a
[named command](keybindings.md#named-commands) can use it to tell you
something, like a boot that failed.

### API programs

Two commands are for the [API](api.md)'s programs: you or a trigger running
them get a warning.

| Command | Does |
| --- | --- |
| `busy on` | Shows the program busy between its calls |
| `busy off [level] [outcome]` | Says it is done, with how it went in the program's notification box: `busy off warn "2/3 panics recovered"` |
| `narrate <text>` | Shows what the program is doing in a popup at the top of the view: `narrate "memory test 2/3"` |
| `narrate off` | Takes the popup away |

See [Working on the board](api.md#working-on-the-board) and
[Narration](api.md#narration).

### Marks

| Command | Does |
| --- | --- |
| `mark [letter]` | Marks the line you're looking at; without a letter, waits for it as the next key |
| `jump-mark [letter]` | Jumps to a mark; without a letter, waits for it |
| `delete-mark <letter>` | Removes a mark |

See [Marks](marks.md).

### Comments

| Command | Does |
| --- | --- |
| `comment <text>` | Puts a comment under the last line received: `comment "reset here"` |
| `comment-at <line> <text>` | Puts a comment under a line, by its number |
| `comment-row <row> <text>` | Puts a comment under a terminal row, by the number `rows` gives it |
| `comments show\|hide\|collapse\|expand\|toggle\|clear` | Shows, hides, collapses, expands or removes every comment |

`\n` starts a new line in a comment. See [Comments](comments.md).

### Commands the link can't run

A command the link can't do, like anything that sends during a replay, stops
the line there and shows the error.

## Running a line from a key

A key doesn't take a command line: give the line a name in `[commands]` of
`keymap.toml`, then bind the name. The name works on the command line too.

For example, put a board in its bootloader with one key, and send Ctrl-c as a
byte with another:

```toml
[prefixed]
F6 = "bootloader"

[direct]
F5 = "ctrl-c"

[commands]
bootloader = { run = "dtr off; rts on; sleep 100; dtr on; rts off; sleep 50; dtr off", help = "Into the bootloader" }
ctrl-c = { run = "send-hex 03", help = "Send Ctrl-c" }
```

The key runs its line as if you typed it:

- it runs after a line of yours still waiting, unless it starts with `cancel`;
- it doesn't go in the history.

Which keys take a named command, and the rules a name follows, are in
[Named commands](keybindings.md#named-commands).

### The default keys running a command

| Key | Runs | Does |
| --- | --- | --- |
| `Ctrl-a f` | `break` | Sends a break |
| `Ctrl-a g` | `plot` | Shows the next plot |
| `Ctrl-a h` | `board-reset`: `dtr off; sleep 100; dtr on` | Pulses DTR, which resets most boards |
| `Ctrl-a L` | `replay-stop` | Goes back to the live link from a replay |
| `Ctrl-a U` | `u-boot-toggle`: `trigger toggle u-boot` | Toggles the `u-boot` trigger |
| `Ctrl-a ,` | `mark` | Marks a line, waiting for its letter |

`,` in copy mode is copy mode's own `mark` action: it marks the cursor's
line at once.

The help's Commands tab lists every command, and the named commands with the
line each one runs.

## Look

`layout` in `[command_line]` sets where the prompt shows:

- `"popup"` (default): a popup one row high, a third of the way down the
  window, so it and its completion list sit in the middle together;
- `"status_bar"`: over the status bar's row, or in the popup when the status
  bar is hidden.

Its colors are `[command_line]` in `theme.toml`: `border` (the popup's and
the list's), `prompt` (the `:`), `text`, and `selected` (the completion
picked in the list).
