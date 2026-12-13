# Capture

maxicom can keep what the device sends in several ways:

- **recordings** that you start and stop;
- a **session backup** of everything, made on its own, which comes back at
  the next launch;
- **replays** of both;
- **screenshots** of the terminal.

## What is what

| Kind | Made | Holds | Replayable |
| --- | --- | --- | --- |
| Session backup | On its own, every session | A folder of files: raw bytes, times, info, text | Yes |
| Full recording | By you | The same files as a session, in a folder you choose | Yes |
| Text recording | By you | A `.log` file of decoded lines, to read | No |

### The files of a session

A session, or a full recording, is a folder `<name>/` holding:

| File | Holds |
| --- | --- |
| `<name>.raw` | The bytes exactly as received |
| `<name>.times` | When each chunk of bytes came |
| `<name>.meta` | What they were received on: the device, the line settings, the encoding, the terminal's size, the link's profiles |
| `<name>.log` | The text, for you to read |
| `<name>.notices` | A session only: what the [notifications](notifications.md#in-the-sessions-folder) said, once there was one |
| `<name>.comments` | A session only: the [comments](comments.md#kept-with-the-session) on its bytes, once there was one |

The `.raw`, `.times` and `.meta` together let a session replay and restore
as it was: both modes are rebuilt from the `.raw`, and the `.comments` put
the comments back on their bytes. The `.log` and the `.notices` are never
read back.

A text recording is only the `.log`: decoded, split into lines, with times
and marks added. That's why it can't be replayed.

## Recordings

### Starting a recording

`Ctrl-a l` (or Record… in the right-click menu) opens the recording dialog.
Its stream follows the mode you're in: text in line mode, full in terminal
mode.

The name is filled in for you, without an extension. The stream adds it,
shown after the name: `.log` for text, `/` for a full recording's folder.

![The recording dialog, on a text recording](images/record-dialog.png)

On top of the [popup keys](popups.md):

| Key | Does |
| --- | --- |
| Enter | Starts recording |
| Tab | Switches between text and full |
| Shift-Tab | Includes everything since the session started |

With the session included, the recording first gets everything the session
backup holds, then goes on recording.

### Stopping

While a recording runs, `● REC` shows in the status bar. `Ctrl-a l` again,
or a click on `● REC`, stops it.

Only one recording runs at a time. A full recording includes the text, so
you don't need both.

From the command line or a script, `record-start` and `record-stop` do the
same without the dialog. See [Recording](command-line.md#recording).

### Text recordings

A text recording writes the received lines, decoded, one per line. With
`timestamp` on, each line starts with its time in `timestamp_format`.

In line mode, the lines you send are written too, after `tx_mark`.

If the device changes during the recording (another port, baud rate,
framing or encoding), it goes on, with a line marking the change:
`── device: ttyUSB1, 115200 8N1, UTF8 ──`.

### Full recordings

A full recording writes a folder like a session's: the received bytes, their
times, the text, and a `.meta`. You can replay it with
`maxicom --replay <folder>`, and the `.meta` makes the replay decode with
the right encoding and show the line settings it was recorded with.

During a replay, a full recording takes the replayed session's `.meta`. A
replayed file without one gives a recording without one.

With the session included, every file starts with the session's content,
and the `.meta` is the session's.

A full recording stops, with a notice, when the device changes: another
port, baud rate, framing or encoding, or a replay starting or ending.

## Session backup

Every session is recorded, raw and text, without you doing anything. Each
one gets its own folder:

```text
~/.cache/maxicom/sessions/<date>_<time>_<port>/
```

The time is to the millisecond. See [Install](install.md#where-its-files-are)
for the folder on other systems.

The backup is flushed every 250 ms, so a crash or a `kill` loses almost
nothing.

The backup and your recordings are written by a thread of their own: when
the disk is slow or stops answering (a network drive whose server went away),
maxicom keeps reading the device and the screen keeps moving. A recording's
file is still opened when you start it, so a name that can't be written is
said at once. If the backup's folder or files can't be made, a notification
says `Session backup off` with the reason.

What waits to be written is kept in memory, up to 32 MiB. When the disk hasn't
answered for 5 seconds, or more than that waits, a warning says the disk
doesn't keep up; past 32 MiB, what comes in isn't saved, so a stuck disk can't
fill the memory. Once the disk answers again, a notification says the captures
are written again, and how much was lost if anything was. The files skip what
was lost, they never mix it up.

When you quit, maxicom waits up to 5 seconds for what's left to be written.
If the disk still doesn't answer, it quits anyway and says on the shell that
the end of the backup or recording isn't written.

It doesn't light `● REC`, and it doesn't run during a replay. Your own
status bar can show it with the `session` condition, for example
`[◆](session?muted:hide)`. The default bar doesn't.

### Its text

The `.log` is written with `timestamp`, `timestamp_format`, `record_tx` and
`tx_mark` as they were when the session started. A reload changes these for
the recordings, never for a running backup.

### Cleaning up old sessions

When a session starts, maxicom removes:

1. the sessions that received nothing;
2. then the oldest ones, until all of them together fit in
   `sessions.max_size` (5 GiB by default), and at most `sessions.keep` are
   left when it is set (by default it is `0`, no limit: the size alone
   decides).

When old sessions are removed this way, a notification says how many, up to
which day, and their size. The session browser shows how full the folder is
next to its buttons.

The current session, and any still running in another maxicom, count in the
size but are never removed.

The cleanup runs on a thread of its own: maxicom starts and records at once,
even with a big session folder on a slow network drive, and the notification
comes when the cleanup is done.

A session that runs for days keeps the folder within `sessions.max_size`
too. As it grows, the oldest sessions are removed the same way, without
waiting for the next start. Once the current session alone is past
`sessions.max_size`, a new session starts on the same link, and the one it
ends is removed like any other. The newest output is always kept, and a
notification says `Session backup past 5.0GB: a new session started`. The
session browser then shows the run as several sessions, each with its own
comments.

### Recovering a session by hand

Open its `.log` to read it, or replay it:

```bash
maxicom --replay ~/.cache/maxicom/sessions/20261028_141500123_ttyUSB0
```

Its `.meta` gives the replay the encoding, the line settings and the link's
profiles. A profile that isn't found anymore is skipped with a warning, and
the replay runs without it.

## Restore

When you open a device, its last session can come back in the history. This
happens at startup and on each switch to another device (through the
directory, `open`, or a saved link).

Line mode gets the lines back, and terminal mode the screen and scrollback.
A separator line follows, before the live data:

```text
── restored: ttyUSB0, 2026-10-28 14:15 → 16:40 ──
```

![A restored session in line mode: the old lines, the separator, then the live ones](images/restore.png)

The terminal replays the session at the size it ended with, so wide lines
come back whole. Then `dimension_mode` sizes it to the view.

The [comments](comments.md#restored-and-replayed) on the part restored come
back with it.

The session is found and read on a thread of its own: maxicom shows its screen
at once, and what the device sends meanwhile waits so it comes after the
restored part. If the disk doesn't answer within 3 seconds (a network drive
whose server went away), the restore is given up with `Session not restored:
the disk didn't answer`, and what came in shows.

### Turning it on or off

`restore` in `[sessions]`:

| Value | Does |
| --- | --- |
| `always` (default) | Restores |
| `ask` | Asks each time |
| `never` | Doesn't restore |

`--restore` (restore without asking) and `--no-restore` decide for the whole
run, switches included.

Nothing is restored during a replay.

### Which session comes back

The last session of the same device: the same machine (hostname), port,
baud rate, data bits, parity, stop bits and encoding. It must also:

- have received something;
- not be running anymore;
- have ended within `restore_max_age` (`"0s"` means no limit).

Sessions from before the restore feature have no `.meta` and never come
back.

### The question

With `restore = "ask"`, Enter or `y` restores, and Esc or `n` skips. A click
outside the question doesn't answer it.

What arrives in the meantime waits, and shows after the restored part. If
more than 4 MiB arrives, the restore is skipped.

### What comes back

The last 1 MiB of the `.raw`, in both modes, cut into lines the way line
mode did live. Each line and row gets its time from the `.times`; a session
without one shows a blank time column.

The lines you sent in line mode were never received, so they don't come
back.

After the terminal part, any mode a full-screen program may have left on
(alternate screen, cursor keys, mouse reports, scroll region) is reset.

A `clear` in the session clears the screen but keeps what was above it: the
restore skips the erase of the scrollback (`ESC [ 3 J`) that a shell's
`clear` sends.

The restored part isn't backed up again or counted in RX. So the next launch
restores this session's own data, or the same old one again if this session
received nothing.

### Switching devices

A switch clears both modes and the RX / TX counts once the new device is
open, then restores as at startup. When you come back to the first device,
its own session comes back.

A device that fails to open leaves the screen as it was. New line settings
or a new encoding on the same port keep the history; only a new backup
starts.

## Session browser

`Ctrl-a j` (or Sessions… in the right-click menu) lists every backup on the
left, for any device, as a tree. It opens on the session running now, with the
groups above it open.

The folder is read on a thread of its own: on a slow network drive the browser
opens at once on `Reading the folder` and fills in when it's read, and a reload
(`r`) keeps the rows on show meanwhile. The link keeps being read. The
selected row's last lines are read the same way: when that takes a while, they
show `Reading` with a spinner. A delete runs there too, counting the sessions
done, says what it deleted, then reads the folder again.

Before a link is picked, the "No device" popup opens it with `j` and the
[directory](directory.md) with `J`. So you can start maxicom just to read
past sessions, with no board plugged in. See
[With nothing to pick](links.md#with-nothing-to-pick).

The right side shows what is selected. For a session, that's its device,
format, times, size and last lines. For a group, it's how many sessions it
holds, the time they span, their size, and the last lines of its newest
sessions one after the other.

![The session browser: the sessions in a tree on the left, the selected one's device, times and last lines on the right](images/session-browser.png)

### The tree

Sessions are grouped by device, then by month, week and day, the newest first:

```text
▾ ttyUSB0 115200 8N1 UTF8        43 sessions  38MB
  ▾ 2026-11                      31 sessions  27MB
    ▾ 2026-W45 (Nov 02–08)       12 sessions   9MB
      ▸ Sat 2026-11-07            7 sessions   4MB
        2026-11-06 10:00 → 11:30              1MB
```

A device group holds the sessions recorded on the same machine, address, line
settings and encoding. A session without a `.meta` stays alone at the top.

Weeks are ISO weeks, Monday to Sunday. A week belongs to the month of its
Thursday, so it never splits in two: a session from Monday, August 31 can show
under September when its week is mostly in September.

A group with a single child shows that child instead. A week of one day shows
the day, and a day of one session shows the session.

`sessions.group_by` picks the time levels, in any order. `["week", "day"]`
leaves months out, and `[]` puts the sessions right under their device. Without
a week level, months are calendar months. Nothing moves on disk: the tree is
only a way of showing the folder.

### Marks

| Mark | Means |
| --- | --- |
| `●` | Running; it can't be deleted |
| `○` | Restored into the history when the device opened |
| `?` | No `.meta`: from before the restore feature |

A group shows the mark of what it holds, so a closed one still tells you where
the running session is.

### Keys

On top of the [popup keys](popups.md):

| Key | Does |
| --- | --- |
| Enter | Open or close the selected group; replay the selected session |
| Right | Open the selected group |
| Left | Close the selected group, or go to the group above |
| `p` | Replay the selected session or group, see [Replaying a group](#replaying-a-group) |
| `d`, `Del` | Delete the selected session, or a group's sessions but the running ones, after a question |
| `D` | Delete all but the running ones, after a question |
| `s` | Switch between the tree and a list of all the sessions, newest first |
| `n` | [Name](#naming-a-session) the selected session |
| `/` | [Search](#searching-the-sessions) the selected session or group, the oldest first |
| `?` | Search it the newest first |

### Naming a session

A session has a date and a port, which is little to tell a day of tests on one
board apart. `n` gives the selected session a name, kept in its `.meta`. Enter
saves it, Esc leaves it as it was, and an empty name takes it away.

The name shows in the tree and the list, in the session's details, and in the
separators of a [restore](#restore) and of a
[group replay](#replaying-a-group):

```text
── restored: boot test, ttyUSB0, 2026-11-07 10:15 → 16:15 ──
```

For the session running now, `n` works too, and so does
[`session-name`](command-line.md#naming-the-session) from the command line. A
new session starts without a name, even on the same device.

Only a session has a name: a group is a view of the folder, not something on
disk. A session without a `.meta` can't have one, and a session running in
another maxicom is named from that maxicom, which keeps its `.meta` up to date.

### Searching the sessions

"When did the brownout first show up?" is a question for every session at
once. `/` searches the sessions of the selected row: a session, a day, a week,
a month or a device. `?` does the same, the newest session first, each from
its end. Tab in the field switches to every session in the folder and back.
On a running session, the one the browser opens on, the field starts on every
session, as its hits couldn't be replayed. The Search button under the folder
line opens the field too.

The search reads the `.raw` of each session, as it was received, and finds
the lines that hold the text you typed, case ignored. Escape sequences are
taken out first, so a word printed in two colors is still found. Only what
the device sent is searched, not what you typed.

A wheel turns while it reads. Esc stops it and goes back to the sessions.
When it's done, the hits take the place of the sessions:

```text
15 hits for 'brownout' in every session (399 sessions), oldest first

2026-11-19 23:58:38  ttyUSB0  E (1532) power: Brownout detector was triggered
2026-11-20 16:25:22  ttyUSB0  E (2210) power: Brownout detector was triggered
```

Each row shows when the line came in, the session's name (or its device when
it has none) and the line, the text found highlighted. The first 500 hits
are listed. Enter
[replays the session up to the hit](#replaying-up-to-a-search-hit), and Esc
goes back to the sessions.

The same search runs from the command line and from a program, with filters
by device and date: see
[Searching the sessions](command-line.md#searching-the-sessions).

## Replay

A replay plays a recording as if a device sent it. It takes:

- a recording's folder, its `.raw` or its `.meta`;
- any `.raw` file, even another tool's capture, played without a meta.

A `.log` is refused: its text isn't what was received. A session's
[comments](comments.md#restored-and-replayed) show as their bytes are played.

The file is read ahead by a thread of its own: on a slow disk the replay may
wait, but the screen and the keys never do.

### Starting one

| From | Write |
| --- | --- |
| The shell | `maxicom --replay <path>` |
| The command line | `replay <path>` or `open file://<path>` |

By default it plays as fast as it can, one buffer after the other.
`--delay <ms>`, or `replay <path> <ms>`, waits that long between two
buffers, to watch a boot scroll by.

### Controlling it

| Command | Does |
| --- | --- |
| `replay-pause` / `replay-resume` | Pauses / resumes |
| `replay-speed <ms>` | Changes the delay |
| `replay-restart` | Plays it again from the top, on a clean screen |
| `replay-stop` | Goes back to the live link |

Run them from the [command line](command-line.md), or bind them to keys.

While it plays, the status bar shows `▷ RUN 42%` (then `PAUSE` or `END`),
from `{replay_state}` and `{replay_percent}`.

### Replaying a group

`p` on a group in the [session browser](#session-browser) loads all its
sessions, oldest first, so you can scroll and search a day or a week
together. It isn't played at a pace: it opens already loaded, at its end. So
the commands above don't apply to it, apart from `replay-stop`. A group
holding the running session stops just before it.

#### While it loads

A big group takes a moment to load. A popup shows how it goes: which mode
is being filled and which session, a gauge, the bytes read, the speed and the
time left. Line mode's part loads first, then terminal mode's. Before that,
the popup says `Counting the lines to load` while maxicom finds how much of
the group the two modes can hold.

The sessions are read on a thread of their own, so the screen keeps moving
and Esc works at any time, even when the session folder is on a slow network
drive.

```text
┌ Loading 12 sessions ─────────────────────────┐
│       ⠹ Terminal mode, session 3 of 12       │
│                                              │
│    [███████████░░░░░░░░░░░░░░░░░░░]  37%     │
│          120M/322M  48M/s  ETA 0:01          │
│                                              │
│                   Esc Stop                   │
└──────────────────────────────────────────────┘
```

Esc stops the load and goes back to the live link, as `replay-stop` does.
Nothing of the group is kept: what was loaded so far is the older part.

A line after each session marks where it ends:

```text
── end of session: ttyUSB0, 2026-11-07 09:00 → 11:30 ──
```

The group opens in terminal mode, on its last lines. Terminal mode only keeps
its `history_size` rows, and at most `rx_bytes` of the group (48 MiB by
default): it is fed the received bytes kept, so each session is read once. For
a whole week, switch to line mode with
`Ctrl-a m`. For the replay, line mode gets a history of its own of 1,000,000
lines, or `line_mode.history_size` if that's more. Full-screen programs don't
draw in line mode, so read those parts in terminal mode.

A notification says when something doesn't fit:

| Notification | Means |
| --- | --- |
| `Loaded 12 sessions` | All of it is in both modes |
| `Loaded 12 sessions. Terminal mode keeps the last 100000 rows, line mode has them all` | Line mode has all of it, terminal mode the end |
| `Loaded the last 9 of 31 sessions: line mode holds 1000000 lines` | The oldest sessions aren't loaded |
| `Loaded 3 sessions without the start of the oldest: line mode holds 1000000 lines` | The oldest session is cut |

Only what the two modes can hold is read, counted in lines from the newest
session back, so a huge group takes no longer to open than a medium one. A
group of 105 MB of short lines opened in about half a second. Going back to
the live link frees the replay's histories for maxicom to reuse, but the
system may not get all that memory back until maxicom quits.

#### A clear in a session

A `clear` in one of the sessions clears the screen, but not the history above
it: the sessions before stay in terminal mode, as in line mode. A shell's
`clear` also erases the terminal's scrollback (`ESC [ 3 J`), and a group
replay skips that part. A [restore](#restore) does the same. Live, and in the
replay of a single session, `clear` erases the scrollback as usual.

### Replaying up to a search hit

Enter on a [search](#searching-the-sessions) hit loads that session alone,
from its start to the end of the line found, and nothing after it. The line
found is the last one, with a separator under it:

```text
E (1532) power: Brownout detector was triggered
── search hit above, the rest not loaded: ttyUSB0, 2026-11-19 23:57 → 23:59 ──
```

Like a group, it opens already loaded, in terminal mode. However long the
session, the line found is always kept, as it's the last thing loaded. It
flashes for a moment, as a mark's line does after a jump (`flash` in
[`[ui.marks]`](settings.md#uimarks) turns both off). Scroll up for what came
before it.

From the command line, `replay-at <session> <offset>` does the same with a
hit's `session` and `offset`, as a search's answer gives them.

### Back to the live link

A replay started from the app takes the live link's place, but the link
stays open behind it. To go back to it, use `Ctrl-a L`, a click on the
status bar's `« live`, or Back to live in the right-click menu.

Nothing is sent to a replay: commands that send are refused, and triggers
don't fire.

## Screenshots

Screenshots save the terminal's screen, in terminal mode only. In line mode,
the keys just say so.

| Key | The dialog opens on |
| --- | --- |
| `Ctrl-a k` (or Screenshot in the right-click menu) | `ansi`: `.ans`, with the colors |
| `Ctrl-a K` | `text`: `.txt`, the characters only |

The screen is taken at once, in both formats. A dialog then asks where to
save it: Enter saves to the path shown, Esc drops it, and Tab switches the
format.

The `screenshot <name>` command saves without the dialog, see
[Command line](command-line.md#search-selection-and-screenshots).

## Paths and names

These rules apply to recordings and screenshots:

- a leading `~` is your home folder;
- missing folders are created;
- an empty `dir` is the current folder;
- names are strftime templates, filled in when the dialog opens.

## Settings

All in `config.toml`, shown with their defaults:

- `[capture]` sets the recordings; its text settings also apply to the
  session backup.
- `[sessions]` sets the session backup and the restore.
- `[screenshot]` sets the screenshots.

```toml
[capture]
dir = ""                                 # recordings folder
name = "maxicom_%Y%m%d_%H%M%S"           # no extension: .log, or a folder
timestamp = true                         # time on each text line
record_tx = true                         # sent lines in the text files (line mode)
tx_mark = "> "                           # before each sent line, "" for none

[sessions]
enabled = true                           # session backup (read at startup)
keep = 0                                 # sessions kept, 0: no limit (the size alone)
max_size = "5G"                          # all sessions, K/M/G/T, "0": no limit
group_by = ["month", "week", "day"]      # the session browser's tree, in any order
restore = "always"                       # always, ask or never
restore_max_age = "1d"                   # since it ended, "0s": no limit

[screenshot]
dir = ""
name = "screen_%Y%m%d_%H%M%S"            # the format adds .txt or .ans
```
