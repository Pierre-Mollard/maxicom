# Changelog

What changes in each version of maxicom. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Before 1.0, the
version number only tells how big a release is: the last number for a regular
release, the middle one for a big step. A release that needs something from
you says so in an "Upgrading" section.

## [Unreleased]

### Added

- `maxicom cli -q` (or `--quiet`) prints only the values asked for and the
  errors, not what the commands say, for scripts.
- Three new [extras](https://pierre-mollard.github.io/maxicom/extras.html):
  `with-port.sh` runs any command that needs the serial port, a flash tool
  for example, while maxicom stays open, `decode-backtrace.sh` shows the
  function, file and line behind the addresses of a crash, and
  `uboot-load.sh` loads a file into a board's memory through U-Boot.

### Changed

- `profile load` of a profile already in use, and `profile unload` of one
  that isn't, do nothing instead of failing, so a script can repeat them.

## [0.1.9] - 2026-12-19

### Upgrading

The API command `work` is now `busy`, since it says a program is busy, not
what to do. Scripts and agents that use it must change:

| Before | Now |
| --- | --- |
| `work start`, `work done [level] [outcome]` | `busy on`, `busy off [level] [outcome]` |
| The MCP tool `work`, with `working` | `busy`, with `busy` |
| The event `work`, with `at_work` | `busy`, with `busy` |
| `working` in `query clients` | `busy` |
| `work_idle` in `[api]` of `config.toml` | `client_idle` |

The `esp32` and `arduino` profiles no longer come with maxicom. If you have
them already, they stay in your `profiles` folder and work as before. On a new
computer, or for a newer version, copy them from the
[Extras](https://pierre-mollard.github.io/maxicom/extras.html).

### Added

- Extras: files offered in the repository's `extras` folder, not installed
  with maxicom. The `esp32` and `arduino` profiles are there, with a new
  script, `esp32-flash.sh`, that flashes an ESP32 while maxicom stays open.
- `maxicom cli --caller <name>` and the `MAXICOM_CALLER` variable name who
  makes the calls, the terminal they come from by default. The `hello` of
  the API takes it as `caller`, and `query clients` gives it.
- `narrate` and `busy on` last in `maxicom cli`: they stay from one call
  to the next of the same caller. `maxicom cli drop` ends them at once, as
  does the API's new `drop` method.
- The MCP tool `busy` takes a `name`, the agent's task: two sessions of the
  same agent show apart, as `maxicom mcp (claude-code: flash tests)`.
- maxicom sets the title of your terminal's window or tmux pane to the link,
  `maxicom: ttyUSB0`, and gives yours back when it quits. Turn it off with
  `set_window_title = false` in `[ui]`.
- The guide gives the tmux bindings that make tmux's copy mode key open
  maxicom's copy mode in its panes, over ssh too.

### Changed

- The `profiles` folder starts empty, and `--write-config` and
  `--reset-config` leave your profiles alone.
- The `maxicom cli` calls of one terminal show as one client: its connection
  is said once, not at each call, and no longer in the other maxicoms
  running. A program that only sent `hello` isn't said connected.
- Errors are red text by default, not white on a red background. A
  `highlights.toml` written before keeps its colors: for the new ones, put
  `fg = "Red"` in place of `fg` and `bg` in `[errors]`.
- The Detached popup stays up until the link is open again, and says why the
  last attach failed. The Connection Lost popup says which program holds the
  port.
- Typing while a link connects says it wasn't sent.
- Info notifications have a plain `i`, not the `ℹ` symbol some terminals draw as
  an emoji.

### Fixed

- A detached link could be reopened without an attach, taking the port from
  the program using it: after an `open` or a directory pick that failed, after
  a replay that stopped, or when the detach came while maxicom was connecting.
- Picking a port in the directory while another program had it could leave the
  normal screen with no link behind it and nothing saying so.

## [0.1.8] - 2026-12-15

### Upgrading

The default look changed (see Changed). A `config.toml` and a `theme.toml`
written before hold the old values and keep the old look. For the new one,
set `show_borders = false` in `[ui]` and `layout = "band"` in
`[ui.status_bar]`, and in `theme.toml` `bg = "#2D2F38"` in `[ui.status_bar]`.
Remove `left`, `center` and `right` from `[ui.status_bar]` in `config.toml`
for the new bar, and put `"115"` in place of `"141"` in `links` of
`theme.toml` for the new link color.

### Added

- The user guide in French, at
  [pierre-mollard.github.io/maxicom/fr](https://pierre-mollard.github.io/maxicom/fr/).
  A button at the top of each page switches between the two languages.

### Changed

- maxicom starts without borders, as minicom does: the device's text fills
  the window, over a status bar with a background of its own. The borders are
  two settings away, `show_borders = true` in `[ui]` and `layout = "border"`
  in `[ui.status_bar]`. See
  [Borders](https://pierre-mollard.github.io/maxicom/settings.html#borders).
- The status bar's default background is a soft gray, `#2D2F38` (was
  `#1E232D`), so the `band` layout shows on a dark terminal.
- The default status bar keeps its colors for what to notice: the time and the
  armed triggers are gray, the line settings white, `+CR`, `+LF` and the `?`
  and `≡` buttons yellow. A link is no longer given a purple close to the
  `api` color.
- What an agent or a program narrates shows in a popup with no border, on a
  soft purple, its name before its text. A text too long for it slides by,
  where it was cut.
- The mode badge's sweep is a soft light gliding across the badge, where a
  lit cell jumped from one letter to the next.
- Line mode without borders nor timestamps keeps a column on the left for the
  row marks (`┆` a wrapped row, `╎` the line still coming in) and the letters
  of your marks, which had nowhere to show. `prefix_place = "none"` in
  `[line_mode]` gives the column back to the text.
- Terminal mode without borders nor timestamps shows your marks and the
  comments: the row's first character takes their color behind it. With
  timestamps only, a comment's bar goes after the time.
- In line mode, a word longer than a row is cut beside the row's prefix, no
  longer leaving the prefix alone on its row.
- The session backup and the recordings are written by a thread of their
  own, so a slow or stuck disk (a network drive) no longer freezes the screen
  or stops maxicom reading the device. The backup's folder and files are made
  there too, so a start no longer waits for them.
- When the disk doesn't keep up (no answer for 5 s, or 32 MiB waiting), a
  warning says so; past 32 MiB what comes in isn't saved, so the memory never
  fills, and a notification says how much was lost once the disk answers. Two
  new events: `captures-behind` and `captures-caught-up`.
- A quit waits at most 5 s for the capture files to be written: a disk that
  doesn't answer no longer keeps maxicom from quitting, and the shell is told
  what wasn't written.
- The last session is found and read on a thread at start and on a device
  switch: the screen shows at once, what the device sends meanwhile comes
  after the restored part, and a disk that doesn't answer within 3 s gives up
  the restore instead of keeping maxicom from starting.
- A replay's file is read ahead by a thread: a slow or stuck disk makes the
  replay wait, never the screen.
- A session folder shared between machines (a home on NFS) keeps their
  running sessions safe even where locks aren't shared: a running backup
  touches its `.raw` every minute, and another machine's session counts as
  running while its `.raw` changed in the last 10 minutes, so no cleanup or
  delete removes it.
- File transfers do their disk work on a thread: `send-file` and `upload` read
  the file whole before its bytes flow, and a download writes its files as
  they come, so a slow or stuck disk no longer freezes the screen mid-transfer.
- A group replay reads its sessions on a thread of its own: the loading popup
  shows at once, `Counting the lines to load` first, the screen keeps moving
  and Esc stops it at any time, even on a session folder on a slow network
  drive. Before, the screen froze until the group was counted, and again
  while each session was read.
- A group replay reads each session once: terminal mode's part is taken from
  the received bytes the line part kept, no longer read from disk a second
  time. Terminal mode now gets at most `rx_bytes` of a group (48 MiB by
  default), the newest end; raise `rx_bytes` for more.
- The session browser reads the session folder on a thread of its own: it
  opens at once, `Reading the folder` with a spinner until its rows show, and
  the link keeps being read. On a slow network drive the screen used to freeze
  for seconds, the serial port not read meanwhile.
- The session browser's preview (the selected row's last lines) is read on a
  thread too: moving through the rows never waits on the disk. A slow read
  shows `Reading` with a spinner, and only the row selected last is read.
- Deleting sessions in the browser happens on its thread too: the rows stay
  while `Deleting 12 sessions, 3 done` counts, the toast says what was deleted
  as soon as it's done, then the folder is read again. A big group on a
  network drive used to freeze the screen until every session was gone.
- The session folder is cleaned up on a thread: at start, on a device switch
  and while a long session grows. maxicom no longer waits for it to check
  every session's files before its first frame (5 s on a slow network drive
  with 415 sessions), and the notification comes once it's done.
- Reading the session folder takes half the file calls: one per file, and at
  start (or on a device switch) only the device's own sessions are read to find
  the one to restore, no longer every session. `replay-at` reads its session
  alone. On a network drive this shortens the start and the browser's opening
  by seconds.

### Fixed

- A pipe or a device file in place of a session's `.meta` or `.raw` no longer
  freezes maxicom at start and in the session browser: only plain files are
  read.

## [0.1.7] - 2026-12-06

### Upgrading

The status bar conditions `client_busy` (`client_acting`) and
`client_reading` are now one, `client_active` (see Changed). A `config.toml`
written with 0.1.6 holds them in `left` and `right` of `[ui.status_bar]`:
delete the two to get the new default, or write `client_active` in place of
both.

Before a link is picked, the default status bar now hides the separator
after `{port}` with the new `device` condition (see Changed). In a
`config.toml` written with 0.1.6, the bar shows an extra `|` there: change
`[ |](muted prio=3)` after `{port}` in `left` to
`[ |](device?muted:hide prio=3)`.

Run [`maxicom --write-config`](https://pierre-mollard.github.io/maxicom/settings.html#updating-the-files)
to get the new `[comments]` section, `narration_banner` in `[ui]`,
`work_idle` in `[api]` and the theme's `comment` style in your files, and
`z` / `Z` in copy mode (collapse comments) in your `keymap.toml`.

### Added

- Comments: notes between the lines of the history that don't come from the
  device, in both modes. `comment <text>` puts one under the last line,
  `comment-at <line> <text>` under a given line, from the command line, a
  key, a trigger, a profile or an API program (an AI agent through MCP can
  write what it found under the line that shows it). Each has a `┃` bar in
  the color of who wrote it, its name, and a tick on the scrollbar. `z` and
  `Z` in copy mode collapse them, `comments` hides, shows or clears them.
  The session backup keeps them: a restore or a replay brings them back,
  each when its byte is played. In terminal mode they show once you scroll
  up or start copy mode, the live screen staying as the device drew it. New
  `[comments]` settings and theme `comment` style. See
  [Comments](https://pierre-mollard.github.io/maxicom/comments.html).
- `trigger add <name> <match> <run> [options]` adds a trigger until you
  quit, without touching `triggers.toml`, and `trigger remove <name>` removes
  it: a test or an agent sets up the triggers it needs. The triggers popup
  and the `triggers` query say where each trigger comes from. See
  [Adding triggers at runtime](https://pierre-mollard.github.io/maxicom/triggers.html#adding-triggers-at-runtime).
- `select <from> <to>` enters copy mode with a selection and brings it into
  view, to show something on screen; the `selection` getter reads copy
  mode's selection, its ends and its text, whoever made it.
- `matches <text>` and `matches-bytes <hex>` find where a text or bytes are,
  as a search does, without opening the search.
- `status` gives more: DTR and RTS, the encoding, the recording, the session
  backup, the file being sent, the profiles laid and the popup shown.
- `raw-time <offset>` gives when a byte came in, to the millisecond.
- The MCP `send` and `reset` tools give the offset they started at and can
  wait for an answer themselves; `wait_for` gives when its text came and how
  long after the start (`at`, `elapsed_ms`): a boot or an answer time in one
  call. See [MCP](https://pierre-mollard.github.io/maxicom/mcp.html).
- An event log: `event-log` and `event-log-since` give the last events, and
  the MCP `events` tool polls them, for programs that can't wait for
  notifications. Many more events are published: the link opening, opened,
  lost or failing, transfers stopped, sessions pruned, groups loaded,
  session actions, triggers added or armed, comments, config reloads, the
  terminal's modes, title and size, and the popup shown. See
  [Events](https://pierre-mollard.github.io/maxicom/protocol.html#events).
- `help`, `sessions [filter]...`, `directory` and `plots` give their content
  to a program, as `marks`, `triggers`, `notifications`, `clients` and
  `profiles` now do in a trigger's or a profile's line: the keys by where
  they work, the session backups, the saved links and ports, the plots with
  their last values.
- A `.deb` and an `.rpm` for Linux on each release, x86_64 and aarch64: the
  static binary, the shell completions and the docs, no dependency, so they
  install on Debian, Ubuntu, Fedora, openSUSE and RHEL 7 to 10. The `.rpm`
  is signed with maxicom's release key, `maxicom-rpm.asc` on the release. See
  [the packages](https://pierre-mollard.github.io/maxicom/install.html#debian-ubuntu-fedora-and-rhel-packages).
- A Windows installer on each release, `maxicom-x86_64-pc-windows-msvc.msi`:
  maxicom in Program Files and on the `PATH`, a newer one replacing it,
  silent installs with `msiexec /qn`. See
  [the installer](https://pierre-mollard.github.io/maxicom/install.html#the-installer).
- Each release carries an SBOM (`maxicom-sbom.cdx.json`, CycloneDX: every
  crate built in, with its version and license), and all its files are
  attested: `gh attestation verify` checks that a download was built by
  maxicom's release workflow at the release's tag. See
  [Check a download](https://pierre-mollard.github.io/maxicom/install.html#check-a-download).
- The directory finds more on Linux, without opening or connecting to
  anything:
  - a USB port's udev names (`/dev/serial/by-id/...`, your own rules'
    `/dev/myboard`) show on its row, and `s` saves the port under the one
    that survives a replug;
  - a Virtual ports tab lists the ptys that socat, QEMU (`-serial pty`) or
    Renode made, by their link in `/tmp` (socat's `link=`) and the program
    holding them; your own terminals are never listed;
  - a TCP bridges tab lists the bridges to a serial port listening on this
    machine (ser2net, socat `tcp-listen`, QEMU `-serial tcp`/`telnet`, an
    RFC 2217 server), with what each serves. They show `listening` and the
    test never connects to them: one serving a single client would end;
  - the `directory` query gives the aliases, the virtual ports and the
    bridges too.
- maxicom starts with no device given, no serial port and no saved link: on
  the "No device" popup, where `j` opens the session browser. You can read
  and replay past sessions with no board plugged in. The directory opens the
  session browser too, with `J` or a click on `J Sessions`.
- Search past sessions: `/` (oldest first) or `?` (newest first) in the
  session browser searches the selected session or group, Tab every session.
  A wheel turns while the files are read, then the hits are listed with
  their time, device and line. Enter loads that session up to the line found,
  which flashes. On a running session, the search starts on every session.
- `search-sessions`, `search-sessions-back` and `search-sessions-page` search
  the session backups from the command line, a trigger or a program, with
  `device:`, `since:`, `until:` and `in:` filters. Their answer gives each
  hit's session, place, time and line.
- `replay-at <session> <offset>` loads a session up to a search hit's line,
  nothing after it.
- The session browser's scrollbars, its sessions' and a search's hits', take
  the mouse as the history's does: the arrows, a click on the track, the
  thumb dragged.
- An API program can say it is at work: `work start` keeps the animations
  going between its calls, `work done [level] [outcome]` ends its work and
  leaves how it went in its notification box. maxicom ends it when the
  program disconnects or makes no call for `work_idle` (`[api]`, 10 minutes
  by default).
- `narrate <text>` shows what a program is doing in a box at the top of the
  view, under its name, until `narrate off`. `narration_banner = false` in
  `[ui]` hides it.
- MCP tools `work` and `narrate`, for an agent to say it is at work and what
  it is doing. See
  [Working on the board](https://pierre-mollard.github.io/maxicom/api.html#working-on-the-board).

### Changed

- A popup's key hints are buttons: the key and its action light up together
  under the mouse, filled in the `secondary` color, and a click anywhere on
  one runs it. The action reads in the text's color, the key in the accent.
- The command line popup sits a third of the way down the window, its
  completion list centered with it.
- A failed MCP `reset` names the named command it ran (`board-reset`,
  `bootloader`), why it failed and where that command is defined. A `run`
  stopped part way gives what the commands before it did, and an error in a
  named command starts with its name.
- Before a link is picked, the status bar says `no device` instead of the
  first port or saved link waiting behind, without its line settings. The
  new status bar condition `device` (`picked`) is true once a link is picked
  or a replay plays.
- A program's `notify` goes in its own notification box, and stays there
  when it disconnects.
- An API program at work shows everything at once: the mode badge's sweep,
  the comets around the history's box and, in line mode, around the
  prompt's box too, whether it acts or reads. The boxes take the `api`
  color itself, breathing, no longer a white tint, with a comet on each
  side swinging from corner to corner in step with the sweep; the sweep
  slows at each end and never fades out of the `api` color. See
  [In the TUI](https://pierre-mollard.github.io/maxicom/api.html#in-the-tui).

### Fixed

- A recording could load a profile from outside the profiles folder: its
  session file names the profiles to replay with, and a name like
  `../../Downloads/rec/evil` loaded that `.toml`, `on_load` included. A
  profile name is now a file name only, never a path; any other is left out
  as a profile not found.
- Another user could freeze maxicom, or fill its memory, with a file in a
  lock folder every user can write in (maxicom's own, `/run/lock`): a FIFO
  named as a lock blocked the port list and opening a port, and a lock file
  linked to `/dev/zero` was read without end. Lock files are now opened
  without waiting, never through a link, and read a few KB at most.
- A YMODEM sender giving a file a date far in the future crashed maxicom at
  the end of the download. Such a date is now left out, and the file keeps
  today's date.
- A device that never ended its line, or sent an escape sequence with
  parameters without end, grew maxicom's memory with every byte. A line is
  now cut every 64 KB, shown and recorded as lines of their own, and a
  sequence keeps 64 bytes of its parameters.
- An OSC sequence without end (`ESC ]` and bytes that never stop) grew the
  terminal's memory with every byte. One is now ended past 1 MB, the size
  of the longest OSC 52 copy maxicom takes, and the rest of it is left out.
- A reload of the config armed the triggers you had disarmed, and turned
  the query answers back on, which a program with only `control` access
  could do. A reload now keeps what you changed while maxicom runs (settings,
  options given at start, triggers armed or disarmed), and applies only what
  you changed in the files.
- A file made at a download's name while the download ran was replaced by
  it at the end. The download now takes the next free number instead.
- A program connected to the API that stopped reading, with its
  subscriptions still going, grew maxicom's memory without end. Past 64 MiB
  waiting for it, maxicom now closes its connection, and says so. At most 64
  programs can be connected at once.
- One session running for days could fill the disk: `sessions.max_size` was
  only checked when a session started. The older sessions are now removed
  as the session grows, and once it alone is past the size, a new session
  starts on the same link and the full one is removed.
- On Windows, `maxicom cli` and `maxicom mcp` trusted any pipe named like
  maxicom's: another user of the machine could make one, receive their
  commands and answer in maxicom's place. They now check that the pipe is
  served by a process of your account, and leave out any other.
- A YMODEM download could write outside the download folder on Windows,
  given a file name with a drive and no slash (`C:fw.bin`), or to a device
  given a device's name (`NUL`, `COM1`). The name is now cut after a `:` as
  well, and a device name is written as `received.bin`.
- The sessions folder is only yours on Linux and macOS (mode 700), made so
  when maxicom finds it open to other users: the session backups hold
  everything the device sent.
- Stopping a replay started before any link was picked opened the first
  port, which can reset a board. The link now waits for a pick again.
- The session browser said "No session folder" in a maxicom started on a
  replay (`--replay`): it lists the session backups there too.
- A group of sessions recorded in a terminal of another size than the window
  now ends with its last line in view: it used to stop some rows above it, a
  search hit's line out of view.

## [0.1.6] - 2026-11-30

### Upgrading

The default status bar changed (see Added): the mode badge sweeps while an
API program acts, and `API n` shows at the right end. A `config.toml`
written before holds the old `left` and `right` in `[ui.status_bar]`, and
`--write-config` keeps them as your values: delete the two to get the new
default, or copy them from
[The default](https://pierre-mollard.github.io/maxicom/status-bar.html#the-default).

Run [`maxicom --write-config`](https://pierre-mollard.github.io/maxicom/settings.html#updating-the-files)
to get `animations` in `[ui]` and the palette's new `api` color in your
files.

### Added

- [AI agents (MCP)](https://pierre-mollard.github.io/maxicom/mcp.html):
  `maxicom mcp` is an MCP server, for Claude Code, OpenCode, Codex CLI, Pi
  or another agent. The agent starts it, and it reaches the maxicoms running
  on the computer through their API: `list_instances`, `status`,
  `get_screen`, `read_output`, `wait_for` and `query` read, `send`, `reset`
  and `run` act, under your `[api]` permissions (with the defaults, the
  agent reads but can't reach the device). What the device says goes to the
  agent as data, in a block of its own, never as instructions. A call the
  agent cancels stops in maxicom too. The guide page sets it up for each
  agent, for a bench on another computer and for several maxicoms.
- You see what API programs do, in the theme's new `api` color (purple):
  `API 2` at the right end of the status bar while programs are connected,
  the mode badge sweeping while one's command runs, comets around the
  history's box while one reads or waits for the device, a notification box
  per program (`connected ×50` for a script calling again and again), and
  their marks in that color, with the program's name in the marks popup.
  `animations = false` in `[ui]` stops the sweep and the comets. See
  [In the TUI](https://pierre-mollard.github.io/maxicom/api.html#in-the-tui).
- `clients` opens the API programs connected, also from a click on
  `API n`: what each one runs and waits for, its last command, what you
  let it do, and `d` to drop one. `query clients` gives the same list to a
  program. New status bar variable `{clients}`, conditions `clients`,
  `client_busy` and `client_reading`, and the block style `sweep=<color>`.
  See [The clients popup](https://pierre-mollard.github.io/maxicom/api.html#the-clients-popup).
- `wait-for-since <offset> <ms> <text>...` waits for a text counting the
  bytes from an offset `raw` gave, so a board's first boot line can't come
  in between a reset and the wait. See
  [Waiting for the device](https://pierre-mollard.github.io/maxicom/command-line.html#waiting-for-the-device-wait-for).
- In the API, `run` and `send` take `announce`: a `job` notification gives
  the job's number at once, to `cancel` that job alone while others run.
  See [API protocol](https://pierre-mollard.github.io/maxicom/protocol.html).
- [Scripting](https://pierre-mollard.github.io/maxicom/scripting.html): a
  guide page on driving maxicom from your own scripts, and a Python client
  in `examples/python/maxicom.py`, the standard library only. It follows the
  bytes and the events as they come, waits for a regex in what the device
  sends (`expect`), and reaches another computer's maxicom with
  `--via 'ssh bench maxicom api'`. Three demos next to it: a boot test for
  CI, a log watcher, and a U-Boot script.
- [API protocol](https://pierre-mollard.github.io/maxicom/protocol.html): a
  guide page specifying the whole protocol for client writers: the framing,
  every method with its params and result, the notifications, every event
  kind with its fields, the values, the errors and the limits. The API page
  keeps how to use it, and points there.

### Fixed

- Two command-line examples in the guide sent a backslash and an `r`
  instead of a carriage return: `send "flash\r"` takes the escape, single
  quotes don't.
- On Linux, the program holding a port in use could go unnamed while other
  programs took and dropped locks: `/proc/locks` is read again when the
  port's line is missing.

## [0.1.5] - 2026-11-28

### Upgrading

The terminal's default size mode is now `auto` (see Changed). A
`config.toml` written before holds `dimension_mode = "grow_only"` in
`[terminal_mode]`, and `--write-config` keeps it as your value: delete it to
get the new default.

Run [`maxicom --write-config`](https://pierre-mollard.github.io/maxicom/settings.html#updating-the-files)
to get the new `[api]` section and `rx_bytes` in your `config.toml`.

### Added

- An API: other programs drive the maxicom you see on screen, through a
  local socket (a named pipe on Windows) that only your user can reach. They
  send JSON-RPC 2.0 messages, run the command line's commands, read the state
  with getters and follow events. Off by default, `[api] enabled = true` in
  `config.toml` turns it on. The API is new: its version is 1, and a change
  that breaks programs written for it gives the next one. See
  [API](https://pierre-mollard.github.io/maxicom/api.html).
- Permissions for the API: `read`, `control` and `device` in `[api]` each
  set to `off`, `ask` or `on` what programs may do. Reaching the device is
  `off` by default. With `ask`, a popup shows you the program and its
  command, to allow it once, for the rest of its connection, or refuse it.
  `disconnect-clients` drops every program connected. See
  [Permissions](https://pierre-mollard.github.io/maxicom/api.html#permissions).
- `maxicom cli` runs a command line in a running maxicom from another
  terminal or a script and exits with a code that says how it went:
  `maxicom cli detach && idf.py flash; maxicom cli attach`. `maxicom cli
  list` shows the maxicoms running, `--instance` picks one by its process
  id, its saved link or its address, `events` prints the events as they
  happen and `rx` writes the bytes received, `--follow` for the new ones.
  See [From the shell](https://pierre-mollard.github.io/maxicom/api.html#from-the-shell-maxicom-cli).
- `maxicom api` passes a program's API messages through its stdin and
  stdout, for a program on another computer: `ssh bench maxicom api`. maxicom
  never opens a network port. See
  [From another computer](https://pierre-mollard.github.io/maxicom/api.html#from-another-computer).
- `maxicom --headless` runs with no screen and no keyboard, driven through
  the API only, for a bench nobody sits at: notifications go to stderr, and
  SIGTERM, SIGINT or SIGHUP stop it cleanly. See
  [Headless](https://pierre-mollard.github.io/maxicom/headless.html).
- A small Python client in `tools/api`, with the standard library only.
- Getters, commands that read the state and change nothing, for scripts
  first: `get`, `raw` and `raw-since` for the bytes received, `history`,
  `history-since`, `partial-line` and `history-size` for line mode, `rows`,
  `rows-since`, `screen`, `term-size` and `cursor` for terminal mode, and
  `commands`. Bytes, lines and rows are numbered, so a script follows them
  from where it stopped. Their answer opens in a popup. See
  [Reading the state](https://pierre-mollard.github.io/maxicom/command-line.html#reading-the-state).
- `wait-for <text>...` holds the rest of a command line until one of the
  texts comes in, 10 seconds at most, and `wait-for-ms <ms> <text>...` sets
  how long: `send 'flash\r'; wait-for OK ERROR; send 'reset\r'`.
- `set` takes every setting's value, not only the switches:
  `set line-wrap char`, `set size-mode fixed`, `set tx-eol lf`. The values
  complete on the command line.
- New commands: `attach` and `detach`, which do nothing when the link is
  already so, `send-line <text>` with the line ending, `record-start` and
  `record-stop` without the dialog, `resize <rows> <cols>`, `scroll-to
  <line>`, `select <from> <to>` and `select-clear`.
- `rx_bytes` in `config.toml` sets how many bytes received are kept, 48 MB
  by default. They are kept in either mode: back in terminal mode, the raw
  side panel shows what came in line mode too. It was
  `terminal_mode.history_size` × 512 bytes.
- Tab completion in bash, zsh, fish and PowerShell: `maxicom --completions
  <shell>` prints the script. It completes the options and their values, your
  saved links, the serial ports, your profiles and plots, and for `maxicom
  cli` the maxicoms running and the command line's commands. The release
  archives hold the scripts in a `completions` folder. See the guide's Shell
  completion page.
- `status` shows the link, its settings and what runs in a popup: its name,
  kind, state and line settings, the mode, the encoding, the bytes received
  and sent, the recording, the file being sent and the profiles laid. A line
  or the whole answer copies from there.

### Changed

- A trigger's or a profile's command line no longer waits behind yours.
  While one waits on a `sleep`, an `open` or a `mash`, the others go on, and
  a command that fails stops only the rest of its own line. `cancel` in a
  trigger's line stops only that trigger's commands; yours still stops them
  all.
- An error from your own key or popup, like a refused baud rate or DTR, no
  longer drops the command line waiting.
- A `screenshot <name>` that can't be written, or a `replay-restart` that
  can't read its file, stops the rest of its command line.
- A command line waits for its file transfer: `send-file a; send b` sends `b`
  once `a` went through, and so do `upload` and `download`. `cancel` stops
  the file and drops what waits for it; a transfer that fails stops the rest
  of its line.
- An `open` with no answer after twice the connect timeout stops the rest of
  its command line, instead of the next command finding the link closed.
- A trigger's or a profile's command line can't run a command that needs you
  there: one opening a popup or a mode (`help`, `settings`, `record`,
  `search`, copy mode...), or `mark` / `jump-mark` without their letter. It
  stops that line with an error instead of taking your keys.
- The terminal's size mode is `auto` by default: the screen follows the
  window, never gets smaller than `rows` x `cols` (24 x 80), and never cuts a
  line, on the screen or in the history. The view pans to the lines wider
  than the screen. `grow_only` stays for full-screen programs drawn without
  the alternate screen. See
  [Dimension mode](https://pierre-mollard.github.io/maxicom/terminal-mode.html#dimension-mode).
- `{scroll_pos}` in the status bar is always 3 columns wide (` 5%`), so the
  bar no longer shifts while you scroll.
- A link can't be named `cli`, `api` or `mcp`, kept for maxicom's own
  commands; a device file with one of these names opens as `./cli`.

## [0.1.4] - 2026-11-22

### Upgrading

The default status bar changed (see Changed). A `config.toml` written before
holds the old `center` and `right` in `[ui.status_bar]`, and
`--write-config` keeps them as your values: delete the two to get the new
default, or copy them from
[The default](https://pierre-mollard.github.io/maxicom/status-bar.html#the-default).

In `[terminal_mode]`, `answer_queries` is gone: an empty `answer_groups = []`
answers no query (`R` in the settings popup still switches the answers for
the session), and `answerback` is now `enq_answer`. maxicom warns about the
old keys until you remove or rename them.

Run [`maxicom --write-config`](https://pierre-mollard.github.io/maxicom/settings.html#updating-the-files)
to get the new keys that scroll the raw side panel in your `keymap.toml`:
`Ctrl-a Shift-Up` / `Ctrl-a Shift-Down` and `Ctrl-a Shift-PageUp` /
`Ctrl-a Shift-PageDown`, and the redraw keys `Ctrl-a R` / `Ctrl-a Ctrl-l`. It
also swaps `Ctrl-a <` and `Ctrl-a >`, now grow and shrink: a `keymap.toml`
written before keeps them the old way round.

In `theme.toml`, `[raw_inspector]` drops `byte_sync` and `byte_ones`, and
`byte_other` is now `byte_control`: maxicom warns about these keys until you
remove or rename them. `byte_text` and `byte_invalid` are new.
`[terminal]` drops `timestamp_del_empty`: `timestamp_del` styles the `│`
after the times on every row, `DarkGray` like line mode's.

A new `focus` group in `answer_groups`: add it to a list you wrote yourself
to send the focus reports.

### Added

- `telnet://host:port` links speak telnet, for ser2net's telnet ports,
  serial device servers and console servers in telnet mode: the negotiation
  is answered and never shown, and a `0xFF` byte goes through as it is.
- `rfc2217://host:port` links set the remote port as a serial one: baud rate,
  framing, flow control, DTR and RTS on open, `dtr`, `rts` and `break`, from
  esptool's `esp_rfc2217_server`, pyserial's `rfc2217_server.py` or ser2net's
  `telnet(rfc2217)`. The ESP32 profile's reset keys work on a remote board.
  See [TCP links](https://pierre-mollard.github.io/maxicom/tcp-links.html).

- In line mode, a notification tells you once when the device looks like a
  shell, whose history and Tab completion only work in terminal mode: at once
  when it sends a terminal query, on Up or Down after it turned bracketed
  paste on or sent prompt marks, and on Tab. `shell_hint = false` in
  `[line_mode]` turns it off. See
  [The shell hint](https://pierre-mollard.github.io/maxicom/line-mode.html#the-shell-hint).
- Links from the device (OSC 8, as `ls --hyperlink` and gcc send) are
  underlined in terminal mode, with the new `link` entry of the theme's
  `[terminal]`. A click on one, or `gx` on it in copy mode, copies its
  address with a notification: maxicom never opens it.
- Focus reports: vim, neovim and tmux can ask to hear when your window gains
  or loses focus (`ESC [ ? 1004 h`), and maxicom tells them (`ESC [ I`,
  `ESC [ O`), live in terminal mode. They're in the new `focus` group of
  `answer_groups`, on by default.
- `mark_unhandled` in `[terminal_mode]`, with the same groups as
  `notify_unhandled`, puts a marker where something wasn't handled: a control
  byte's control picture (`␀`, `␡`), `◊` for a sequence. Empty by default.
- `notify_unhandled` in `[terminal_mode]` lists groups (`controls`, `c1`,
  `escape`, `csi`, `osc`, `strings`, `shell`) to count in a notification what
  the terminal received but didn't handle: `Unhandled: NUL ×9, CSI ?2027h`.
  Empty by default.
- The window title a program on the device sets shows in the history box's
  title, after the name; `show_device_title = false` in `[ui]` leaves it out.
  Its icon name too with `show_device_icon_name = true`. The status bar can
  show them with `{device_title}` and `{device_icon_name}`.
- `device_clipboard = true` in `[terminal_mode]` lets a program on the device
  copy to your clipboard (OSC 52), with a notification each time. Off by
  default.
- `Ctrl-a R` and `Ctrl-a Ctrl-l` (the `redraw` command) clear your terminal
  and draw the whole screen again, for leftovers your terminal kept.
- `disabled_mode = "line" | "terminal"` in `config.toml` turns a mode off:
  switching to it only warns, and it receives nothing. `"none"` by default.
- `notify_copy = false` in `[ui]` turns off the notification after each copy;
  a clipboard error still shows.
- `backspace = "del" | "bs"` in `[terminal_mode]`, and `O` in the settings
  popup: what the Backspace key sends, DEL as before or BS as minicom does,
  for a device that only erases on BS.
- In terminal mode, the byte trace: maxicom remembers which received bytes
  drew which cell of the screen. In copy mode, the raw side panel shows the
  bytes behind the screen's cursor (the char the cell shows, and the earlier
  ones written there, as a progress bar's), and the screen shows the cell the
  dump cursor's byte drew, written over or not. Each panel keeps the other's
  ghost in its middle, and Tab lands on it. A selection on one side shows on
  the other: on the screen, the dump shows the bytes that make it, colors and
  line ends included, and `Y` copies them, the bytes received rather than
  the ones the screen rebuilds (still copied, with a warning, without a
  trace). A new theme color, `cursor_ghost_old`, for the earlier and written
  over ones. `byte_trace` in `[terminal_mode]` (`Y` in the settings popup,
  `set byte-trace`) turns it off, for a fast link. See
  [The byte trace](https://pierre-mollard.github.io/maxicom/raw-side-panel.html#the-byte-trace).
- `Ctrl-a Shift-Up` / `Ctrl-a Shift-Down` (`scroll-side-up` /
  `scroll-side-down`) scroll the raw side panel a line, and
  `Ctrl-a Shift-PageUp` / `Ctrl-a Shift-PageDown` (`page-side-up` /
  `page-side-down`) a page: in terminal mode the dump on its own, in line mode
  the history with it. The prefix stays between them, as after `Ctrl-a Up`. In
  copy mode with the cursor in terminal mode's dump, `Ctrl-y` / `Ctrl-e`
  scroll the dump. See
  [In terminal mode](https://pierre-mollard.github.io/maxicom/raw-side-panel.html#in-terminal-mode).
- A `byte_escape` color in the theme's `[raw_inspector]`, for the ESC byte
  (`0x1B`) in the raw side panel.
- In line mode, copy mode and the mouse select in the line still coming in,
  before its line end, in the text and the raw side panel. A selection on it
  stays when the rest of the line arrives. See
  [The line still coming in](https://pierre-mollard.github.io/maxicom/copy-mode-and-mouse.html#the-line-still-coming-in).
- The `notifications` command opens the notifications said so far, to read
  again one that went by too fast, and copy its text. Each message is kept
  once, not each repeat, and also goes to a `.notices` file in the session's
  folder. No key opens it by default. See
  [Reading them again](https://pierre-mollard.github.io/maxicom/notifications.html#reading-them-again).

### Changed

- The help popup's rows are `key  help    name`: the key, what it does,
  and the action's name at the end, muted. A `/` filter lists the matching
  keys of every tab, and each key tab says where its keys work. The
  command line's Ctrl-n and Ctrl-p walk the history like Down and Up, and
  Esc hides its completion list before closing it.
- Cut texts keep their end (a port's suffix, a serial number), and a path
  keeps its file name. The settings popup's `[key] Change` hint leads its
  footer, and the error popups and search bar say `Close` and `Cancel`.
- The quit key works everywhere: over a popup (the help, a text field) it
  closes it, elsewhere (the search bar, copy mode, a mark waiting for its
  letter) it asks whether to quit, and pressed again it quits. Three
  `Ctrl-q` always leave maxicom; it got stuck in the help until Esc.
- A path too long for its place keeps its file name whole, cut between whole
  folders: `/srv/…/themes/dark.toml` in the settings popup, the session
  browser, the directory and the command line's completion. Other long text
  is cut in its middle and keeps its end (a port's suffix, a serial number).
- The default status bar keeps what needs you at its right end: `● REC`,
  `⟳ mash`, a replay and its `« live` button, then the scroll position. A
  narrow bar now drops RX / TX before them (the replay went first). `?` and
  `≡` show only without borders, as the top border has them; the new
  `borders` condition tells. See
  [The default](https://pierre-mollard.github.io/maxicom/status-bar.html#the-default).
- The help's tabs are `Direct`, `Term` and `Dialog` (were `Directs`,
  `Terminal`, `Dialogs`): all eight fit an 80-column screen. The directory
  says what `t` does in words, and only over a list it can test.
- The history box's title reads ` maxicom `: the status bar already says the
  mode. With `title_details = true`, the mode leads the details, as in
  ` maxicom [LINE | VIEW 118x19 | LIVE] `.
- The settings popup's keys follow the keys after the prefix where they can:
  Add CR is `U` (`Ctrl-a u`), Add LF `A` (`Ctrl-a a`) and the text encoding
  `O` (`Ctrl-a O`). The settings they pushed out moved: the query answers to
  `R`, Backspace to `X`, the mouse to `Z`. See
  [The settings popup](https://pierre-mollard.github.io/maxicom/settings.html#the-settings-popup).
- A [group replay](https://pierre-mollard.github.io/maxicom/capture.html#replaying-a-group)
  shows a popup while it loads, with a gauge, the speed and the time left, and
  Esc stops it and goes back to the live link. maxicom froze until the whole
  group was in.
- A group replay loads faster: each mode reads the lines its history holds,
  counted from the newest session back, instead of a fixed number of bytes
  per line. A group of short lines opens two to three times faster.
- Line mode redraws a long history much faster when something changes how
  its lines are laid out: a window resize, a side panel opened or resized,
  timestamps turned on or off, another display or wrap mode, and the first
  look after a group replay. A line that fits on one row is no longer laid
  out to count its rows: on a million lines, about 15 ms instead of almost
  2 s (100 ms for colored lines). Lines with non-ASCII characters are still
  measured one by one, now over several frames: maxicom keeps answering, and
  a small box top left says `Counting lines` until the scrollbar is right.
  See [Counting the rows](https://pierre-mollard.github.io/maxicom/line-mode.html#counting-the-rows).
- A `clear` in a restored session or in a group replay clears the screen but
  no longer erases the terminal's history: one session's `clear` wiped the
  sessions before it in terminal mode. Live, `clear` works as before. See
  [A clear in a session](https://pierre-mollard.github.io/maxicom/capture.html#a-clear-in-a-session).
- In copy mode with the raw side panel shown, the panel without the cursor
  shows the selection in a dimmer version of its color, the new
  `selection_ghost` and `selection_raw_ghost` in the theme's `[ui]`: the
  color tells which side the selection was made on, the brightness where
  the cursor is. It showed in the same color in both panels.
- In terminal mode, the raw side panel shows every byte received, in a dump
  like `xxd`'s: offsets, the bytes and their text, the same number of bytes
  on every line. It showed each screen row rebuilt by the emulator, so line
  ends, cursor moves, erases and text written over never showed, and colors
  came back in the emulator's own codes. The dump scrolls on its own, with
  its own scrollbar, instead of following the screen, and goes back live
  when the screen does; the history's scrollbar moves next to the history.
  Copy mode, the mouse and a byte search work in it. See
  [In terminal mode](https://pierre-mollard.github.io/maxicom/raw-side-panel.html#in-terminal-mode).
- From the live view, line mode's copy mode starts on the line still coming
  in, when there is one.
- In Hex, Octal and Binary, the line still coming in shows its last blanks
  and a carriage return waiting for its line feed, as the lines before it
  show their line end.
- The raw side panel colors bytes by what they are in the encoding, a char
  read whole even when a row cuts it: printable ASCII in white (it was
  cyan, and `U` and `~` showed red as sync bytes), the bytes of other chars
  in light blue, bytes that make no char (a broken UTF-8 char, `0xFF`) in
  light red, the other control bytes in gray. Line mode's Hex, Octal and
  Binary displays color them the same way. See
  [Byte colors](https://pierre-mollard.github.io/maxicom/raw-side-panel.html#byte-colors).
- `Ctrl-a <` grows the side panel and `Ctrl-a >` shrinks it, the way the
  border moves when the panel is on the right. In terminal mode, with the raw
  panel on the right, they size it by the dump's lines: growing, to just fit
  8 more bytes a line; shrinking, to just fit 8 bytes less, with no blank
  columns left. Past the last group of 8, by 1 %.
- In terminal mode, the raw side panel first opens at the size that just
  fits 8 bytes a line in the dump, instead of `split_percent`.
- Durations in `config.toml` and `plots.toml` read the same forms as before
  (`"500ms"`, `"2h 30m"`, `"1day"`, `"1week"`), a day being 24 hours, but
  months and years are refused: they have no fixed length. maxicom writes
  them its new way, `"1d"` rather than `"1day"`.
- In the strftime formats (`timestamp_format`, `time_format`, file names),
  `%Z` gives the time zone's abbreviation (`CET`) instead of its offset (use
  `%:z` for `+01:00`), and `%c` and `%x` write the date another way. The
  other specifiers write what they did.

### Fixed

- In terminal mode, the `│` after the timestamps is `DarkGray` on every row,
  as in line mode. It was yellow next to a time, gray next to an empty row.
- In copy mode, the cursor's ghost in the other panel mixes its color with
  the selection's under it, when both are RGB colors as the defaults are: the
  selection's last char looked unselected. In terminal mode, the screen
  cells of a dump selection written over since stay in the selection's
  color, dimmed. They turned gray.
- The plot panel's `◀` and `▶` stay in place from one plot to the next: the
  name is centered in the width of the longest one in `plots.toml`.
- In terminal mode, a program asking whether autowrap is on
  (`ESC [ ? 7 $ p`) hears "always on": maxicom can't turn it off, and the
  program can cut its lines itself. It heard "unknown".
- Local echo (`Ctrl-a e`) works in terminal mode: what you type, paste and
  send shows on the screen, as in minicom. It only worked in line mode.
- In terminal mode, invisible characters (soft hyphens, zero-width spaces,
  emoji joiners and selectors) no longer shift the rest of the row or leave
  stray characters on the screen: maxicom doesn't send them to your terminal,
  which placed them its own way. Copy and search still have them. An emoji
  with a selector shows in its plain form, a joined emoji as its parts;
  `draw_zero_width = true` in `[ui]` sends them as before, for a terminal
  that counts them as maxicom does. Line mode doesn't send them either now.
- Characters that terminals count at different widths no longer shift the
  rest of their row or leave pieces of earlier lines after a scroll (a `cat`
  of a binary file did it), in both modes: they show as a dimmed `▯`, a wide
  one followed by a blank. Copy and search still have them.
  `draw_unsure_width = true` in `[ui]` draws them as received, for a terminal
  that counts them as maxicom does. A new guide page,
  [Characters drawn differently](https://pierre-mollard.github.io/maxicom/drawn-characters.html),
  lists what is drawn differently and why.
- In terminal mode, a wide character panned into the view's last column shows
  as a blank: it spilled over the right border.
- In terminal mode, a `�` the device sends shows: it disappeared, so a `�`
  pasted to a shell never showed in its echo.
- The line still coming in is decoded with the `encoding` setting, as the
  lines before it: it was always read as UTF-8.
- In the raw side panel, the line still coming in wraps with its text: it
  was one row, out of step with the text's rows once the line wrapped.
- Jumping to a mark put on the line still coming in, by a trigger's `mark`,
  no longer crashes maxicom.
- In terminal mode, bytes that aren't valid text (invalid UTF-8, or from
  `80` up in `ascii`) show as `�`, one per broken character as in line mode,
  instead of disappearing. The raw side panel and a raw copy show them as
  received. See
  [Bytes that aren't valid text](https://pierre-mollard.github.io/maxicom/encoding-and-newlines.html#bytes-that-arent-valid-text).
- With the `ascii` encoding, line mode keeps the escape sequences and their
  colors, as terminal mode does: it showed each control byte, `ESC`
  included, as `�`.

## [0.1.3] - 2026-11-16

### Upgrading

Run [`maxicom --write-config`](https://pierre-mollard.github.io/maxicom/settings.html#updating-the-files)
to get `Ctrl-a P`, the new profiles popup, in your `keymap.toml`.

Three sections of your `keymap.toml` are renamed, after the help's tabs:
`[prefix_actions]` is now `[prefixed]`, `[direct_actions]` is `[direct]` and
`[dialog_actions]` is `[dialog]`. Rename them in your file: under the old
names, their keys aren't read, and maxicom says so in a warning.

A key can't run a command line any more: maxicom doesn't start, and the
message names the key. Give the line a name in the new `[commands]` section,
then bind the name, as in
[Named commands](https://pierre-mollard.github.io/maxicom/keybindings.html#named-commands).
The default `Ctrl-a h` and `Ctrl-a U` lines are now the named commands
`board-reset` and `u-boot-toggle`: write `h = "board-reset"` and
`U = "u-boot-toggle"`.

Do both before
[`maxicom --write-config`](https://pierre-mollard.github.io/maxicom/settings.html#updating-the-files):
it needs the file to load, and it drops the sections under the old names
(the old file stays next to it, as `.bak`).

A profile already in your `profiles` folder isn't updated by a new
version. To get the new `esp32` and `arduino` (line mode on load, the crash
triggers, the `board-reset` fix), delete them and run
[`maxicom --write-config`](https://pierre-mollard.github.io/maxicom/settings.html#updating-the-files).

A `center` status bar template saved in your `config.toml` keeps the armed
triggers in red: write `armed?primary:hide` in its `◎ {trigger_count}` block,
as in the [default](https://pierre-mollard.github.io/maxicom/status-bar.html#the-default).

### Added

- [Named commands](https://pierre-mollard.github.io/maxicom/keybindings.html#named-commands):
  `[commands]` in `keymap.toml` gives a command line a name and a help. A key
  runs it by its name, in both modes, line mode, terminal mode and copy mode,
  and so does the command line, where the name completes with its help.
  The defaults: `board-reset` (`Ctrl-a h`), `u-boot-toggle` (`Ctrl-a U`),
  and `ctrl-c` and `ctrl-d`, with no key.
- The help lists every key with what its action does, dimmed, in every tab,
  and the named commands with the line each one runs.
- The commands that run without arguments (`mark`, `plot`, `break`,
  `replay-stop`...) go on a key like an action, and the help lists them with
  the actions.
- Profiles: a file in the `profiles` folder next to `config.toml` adds keys,
  named commands, highlights, triggers and plots while a link uses it. A saved
  link names its profiles in `links.toml` or in the link form, and
  `--profile` gives them to any link; several stack, the later one winning.
  `profile load` and `profile unload` lay one or take it off while running,
  `profile` says them, and the profiles popup (`Ctrl-a P`) lists them all to
  add, take off or reorder. See
  [Profiles](https://pierre-mollard.github.io/maxicom/profiles.html). `{profiles}` shows them in the status bar, and a
  session's replay uses the profiles it was recorded with.
- Two profiles come with maxicom, written with the `profiles` folder:
  `esp32` (ESP-IDF log levels in color, an RTS reset on `Ctrl-a h`, the
  bootloader on `Ctrl-a H`, a crash notice) and `arduino` (the serial plotter
  plot). Delete one you don't want: it stays deleted. `--write-config` writes
  a missing one again, `--reset-config` writes them back. `enabled = false`
  in a profile turns it off without deleting it.
- A profile's `on_load` runs a command line when the profile is laid, for
  settings such as `mode line`, and `on_open` one when the link opens, such
  as a board reset. See
  [Running commands](https://pierre-mollard.github.io/maxicom/profiles.html#running-commands).
  The `esp32` and `arduino` profiles switch to line mode on load; `esp32`'s
  `on_open` reset is there, commented out.
- `mode line|terminal` switches the mode, and does nothing when it's already
  so.
- [DTR and RTS on open](https://pierre-mollard.github.io/maxicom/links.html#dtr-and-rts-on-open):
  `dtr` and `rts` in `[link]` and in saved links, `--dtr` and `--rts`, and two
  rows in the line settings popup and the link form. `keep` (the default)
  leaves each line as the system puts it, `on` and `off` set it on each open.
  On Linux and macOS both lines move together, so a board's auto-reset
  circuit doesn't see one line alone.
- A trigger's `mark = "c"` puts that mark on the line its text came in on, so
  `Ctrl-a '` then `c` goes back to it. See
  [Marking the line](https://pierre-mollard.github.io/maxicom/triggers.html#marking-the-line).
- Each trigger counts how many times it fired: the trigger browser shows it,
  `trigger reset [name]` sets it back to zero, and a switch to another device
  starts it again.
- The `esp32` profile notices and marks `c` on a panic, `abort()`, a stack
  overflow, the task watchdog and a brownout.

### Changed

- A key binds a name only: an action or a named command (see Upgrading).
- `keymap.toml`'s sections `[prefix_actions]`, `[direct_actions]` and
  `[dialog_actions]` are renamed `[prefixed]`, `[direct]` and `[dialog]`, and
  each one's comment says what its keys take. An unknown key in the file is
  now warned about, like in `config.toml`.
- In copy mode, `,` is copy mode's own `mark` action: it marks at once instead
  of waiting behind a line still running.
- The help popup grows up to 100 columns, for the actions' descriptions.
- The default `plots.toml` no longer has `serial-plotter`: it's the `arduino`
  profile's now. A `plots.toml` already written keeps it.
- The armed triggers in the status bar are in the main color, cyan by
  default, instead of red.
- In a status bar template, `line` and `term` are the mode shown, also while
  the prefix, copy mode, the search or a popup has the keys.
- The `esp32` profile colors ESP-IDF's info lines (`I (`) blue.

### Fixed

- In terminal mode, the cursor keys mode (`NOR`, `APP`) no longer disappears
  from the status bar while the prefix, copy mode, the search or a popup has
  the keys.
- The `esp32` profile's `board-reset` (`Ctrl-a h`) turns DTR off first: after
  an open both lines are on, and the reset only worked after a flash had
  left DTR off.

## [0.1.2] - 2026-11-14

### Upgrading

Run [`maxicom --write-config`](https://pierre-mollard.github.io/maxicom/settings.html#updating-the-files)
to get the new keys in your `keymap.toml`: `/`, `?`, `n`, `N` and `*` in copy
mode, Up / Down in the search bar, `Ctrl-a 0` / `Ctrl-a $`, and
`Ctrl-a g` / `Ctrl-a G` for the plots. A `center` status bar template saved
in your `settings.toml` doesn't show the plot: add the `∿ {plot}` block of the
[default](https://pierre-mollard.github.io/maxicom/status-bar.html#the-default).
`Ctrl-a ?` now searches backward and the help stays on `Ctrl-a z`; your file
keeps `"?" = "help"` until you change it to `"?" = "enter-search-backward"`.
A `left` status bar template saved in your `settings.toml` keeps the copy
color while you search: move its `search?(...)` before `copy_raw?` and
`copy?`, as in the [default](https://pierre-mollard.github.io/maxicom/status-bar.html#the-default).
Your `highlights.toml` keeps working as it is: the new groups are only in a
new file. To get them, delete it and maxicom writes the new default, or copy
the [default](https://pierre-mollard.github.io/maxicom/highlights.html#the-file).
Your `triggers.toml` keeps its rules: to get the new `panic` example, add it
from the [default](https://pierre-mollard.github.io/maxicom/triggers.html#the-file).
A `center` status bar template saved in your `settings.toml` keeps its
`⇡ {send_file} {send_percent}%` block, which the new progress row repeats:
remove it, or turn the row off with `ui.transfer_row = false`.

### Added

- [File transfers](https://pierre-mollard.github.io/maxicom/file-transfers.html)
  with XMODEM, XMODEM-1K and YMODEM, built in (no `sz` needed):
  `upload ymodem <file>` sends to U-Boot's `loady` / `loadx`, `rx`, `rb` and
  most bootloaders, the receiver started before or after. `download ymodem`
  receives what `sb` or `sx` sends, into the new `[transfers] dir` or a folder
  given: names, sizes and dates kept, a whole batch at once, nothing
  overwritten, a stopped file kept as `.part`. While a transfer runs the link
  is its own: keys and `send` wait, the protocol's bytes stay off the screen.
  ZMODEM and Kermit go through a detach and your own tools.
- [`maxicom --reset-config`](https://pierre-mollard.github.io/maxicom/settings.html#resetting-the-files)
  puts the config files back to the defaults, after a confirmation, each old
  file kept as `.bak`; `links.toml` is left alone. It works when a file
  doesn't load.
- `notify <info|success|warn|error> <text>` shows a
  [notification of yours](https://pierre-mollard.github.io/maxicom/notifications.html#your-own-notifications),
  from the command line, a key bound to a command line or a
  [trigger](https://pierre-mollard.github.io/maxicom/triggers.html#raising-a-notification)
  (`run = 'notify error "the board panicked"'`). It sends nothing to the
  device. A trigger with `silent = true` fires without its own notice, so its
  `notify` is the only one; the default `triggers.toml` has such a `panic`
  trigger, disarmed.
- A [progress row](https://pierre-mollard.github.io/maxicom/file-transfers.html#the-progress-row)
  over the status bar while a file is sent (`send-file` or `upload`): a
  gauge, the bytes, the rate, the time left, the retries, and a `✕` that
  stops it. `ui.transfer_row` turns it off; the status bar has
  `{send_rate}` and `{send_eta}`.
- [Plots](https://pierre-mollard.github.io/maxicom/plots.html): the numbers
  your device prints (`temp=23.4 hum=51`, the serial plotter format
  `temp:23.4,hum:51` or bare columns) charted live in a panel at the bottom
  by default (`[plot_side]`), with the raw side panel if it's on, with a
  legend, autoscale and a time or sample window. The plots are defined in
  the new `plots.toml`, which comes with four examples. `Ctrl-a g`
  (`plot`) goes from one to the next, `Ctrl-a G` (`plot-freeze`) freezes the
  chart while the data goes on, and `--plot <name>` or `plot = "<name>"` in
  `config.toml` shows one at startup. The status bar shows `∿ <name>`
  (`{plot}`), and the settings popup has a `V` row. The panel has its own
  [place and size](https://pierre-mollard.github.io/maxicom/plots.html#size-and-position),
  `[plot_side]`, and a `✕` and a right-click "Close plot" to hide it.
- A right click on the raw side panel offers "Close raw panel", first in the
  menu.
- [Highlight groups](https://pierre-mollard.github.io/maxicom/highlights.html#the-file):
  a table with a `words` list gives all of them one style, as
  `[errors] words = ["ERROR", "FAIL"]`. `ignore_case` and `whole_word` set
  how a group or a word matches, and the entries apply in the file's order,
  a later one drawn over an earlier one.
- [Whole-line highlights](https://pierre-mollard.github.io/maxicom/highlights.html#whole-lines):
  a table with `line_start = ["ERROR:", "[E]"]` in place of `words` colors
  every line that starts with one of them, on all its rows, for logs that
  begin with their level. The words are drawn over the colored line. The
  default file only shows an example in its header comment.

- [Search backward](https://pierre-mollard.github.io/maxicom/search.html#starting-a-search)
  with `Ctrl-a ?` (`enter-search-backward`): from the live view, the newest
  match first.
- Search from [copy mode](https://pierre-mollard.github.io/maxicom/search.html#starting-a-search):
  `/` and `?` search forward and backward from the cursor, which follows the
  match as you type; Esc puts it back, a selection kept.
- `n` / `N` in copy mode go to the
  [next match](https://pierre-mollard.github.io/maxicom/search.html#going-through-the-matches)
  of the last search, in its direction or the other way, a notification when
  they go around the history's end. After Enter the matches stay lit and the
  search bar stays in the bottom border with its count, until you leave copy
  mode.
- `*` in copy mode
  [searches the word under the cursor](https://pierre-mollard.github.io/maxicom/search.html#searching-the-word-under-the-cursor)
  (`search-word`, and `search-word-backward` with no key).
- Up / Down in the search bar walk the searches you ran, among those
  starting with what you typed (`history-prev` / `history-next` in
  `[search_mode]`).
- `Ctrl-a 0` and `Ctrl-a $` pan to the line start and end
  ([`pan-home`, and the new `pan-end`](https://pierre-mollard.github.io/maxicom/keybindings.html#actions)).

### Changed

- The default `highlights.toml` has three groups, case ignored and whole
  words only: errors (`ERROR`, `FAIL`, `FAILED`...) in white on red,
  warnings (`WARN`, `WARNING`) in yellow, and `OK`, `SUCCESS`, `PASS` in
  green. Two single words show the other forms: `INFO` in cyan, `TIMEOUT`
  in bold magenta.
- A search always runs in copy mode: `Ctrl-a /` and `Ctrl-a ?` enter it at
  the view, and Esc goes back to the live view.
- `Ctrl-a ?` searches backward; the help is on `Ctrl-a z`.
- The search bar is shorter: `/error (3/12)`, `?` for a search backward,
  `[bytes]` dimmed before a byte search only, `1000+` past the match cap, and
  `Enter Go` as Enter's hint. The count and the keys sit at the bar's right
  end, so they don't move as you type.
- The status bar reads `SRCH` while you type a search, on a light blue badge
  (`search_indicator`, green before, like the marks' badge); `COPY` again
  once Enter takes you to the match.
- The search bar opens empty, the last search dimmed in it: Enter searches it
  again, and Esc keeps it for `n` and `N`. Typing no longer adds to the last
  search.
- The default status bar no longer shows the file being sent: the new
  progress row does.
- [Notifications](https://pierre-mollard.github.io/maxicom/notifications.html)
  stay the time to read them, from 2 seconds for a short one to 10 for a
  long one, an error at least 6. A file transfer's messages follow each other
  in one notification, and so do the link's (connecting, connected, lost,
  reconnected), instead of piling up. A reconnect says "Reconnected to" as an
  attach does. While the progress row shows, no notification repeats that a
  transfer waits for the other side; a download names its files and gives the
  folder once, at the end. A full stack drops infos before warnings and
  errors, a message said again counts in its title (`×2`), the time starts
  when a notification first shows, and a `cancel` says `Cancelled: …` where a
  failure says `Stopped …: why`.
- Cycling a setting (the raw side panel's view, the encoding, Add CR...) or
  the plot, or copying again, updates one notification instead of adding one
  per press.
- The settings popup lists Mouse before Byte Inspect, so the raw side
  panel's row and the plot's sit together.
- The raw side panel's border joins the window's border (`┬` `┴` on the
  right, `├` at the bottom).

### Fixed

- Highlights are matched in each received line instead of each row of the
  screen: a word wrapped over two rows is lit on both, a word cut by the
  pan is lit on its visible part, and the part of a longer word left at an
  edge (`ERROR` of `NOERROR`) no longer lights up. In terminal mode the rows
  the device wrapped are joined. In line mode, search matches and the copy
  selection show over a highlight's background, and the time column is no
  longer matched. In both modes a line ends at its last character: a rule
  ending in a space doesn't match the blank end of a terminal row.
- In terminal mode, the raw side panel can be panned during a search: it no
  longer comes back to the match on every frame.
- Without borders, the history's scrollbar is in the history's last column:
  it no longer covers the raw side panel's.
- Leaving copy mode gives back the pan you had when you entered it, instead
  of leaving the view panned where the cursor took it.
- The pan arrows of the history's bottom border no longer draw over the
  search bar.
- Without borders, the search bar takes a row of its own under the history
  instead of covering its last row, which could hide the cursor or a match.
  In terminal mode the remote isn't resized: the view scrolls one row.
- In terminal mode with the status bar in the bottom border (the `border`
  layout), the search bar no longer hides it: it takes a row of its own
  above the border.
- In terminal mode, copy mode no longer starts on an empty row when the
  output ended with a newline (the bottom left of a full screen): it starts
  on the last line with text.
- In terminal mode, the matches of a search follow the screen when the device
  redraws it (a clear, a full-screen app): the old ones go, the new ones are
  lit.
- In a full-screen app (the alternate screen), a search no longer finds a
  copy of the screen's top line for each line of the history.
- A text search ignores the case of every letter, not only ASCII ones:
  `été` finds `ÉTÉ`.
- A search from copy mode that found its match around the history's end
  says so when you press Enter, as `n` and `N` do.
- On a view with an even number of rows, terminal mode puts a mark or a
  search match on the middle row, as line mode does, not one row above.

## [0.1.1] - 2026-11-08

### Upgrading

Coming from 0.1.0, your config files keep what 0.1.0 wrote in them. Run
[`maxicom --write-config`](https://pierre-mollard.github.io/maxicom/settings.html#updating-the-files)
to update them: it adds the new settings, the comments and the mark keys, and
saves the old files as `.bak`. It keeps your values, so a few things are left
to you:

- The history and session folder sizes stay at their old values, see Changed.
  Delete those lines to get the new defaults.
- The status bar stays as it was. Delete `left`, `center` and `right` from
  `[ui.status_bar]` to get the new one.
- In `theme.toml`, `mark_restorable` is now `mark_restored`, and
  `term_flash_fg_color` and `term_flash_bg_color` are now `flash` in `[ui]`.
  Set your colors again under the new names if you had changed them.

### Added

- The generated config files have
  [a few comments](https://pierre-mollard.github.io/maxicom/settings.html#defaults):
  a link to the guide above each section, and the values a key takes at the end
  of its line.
- `--write-config` [updates the config files](https://pierre-mollard.github.io/maxicom/settings.html#updating-the-files)
  to the current version and keeps your values.
- A warning names the [unknown keys](https://pierre-mollard.github.io/maxicom/settings.html#unknown-keys)
  of `config.toml` and `theme.toml`, such as a typo, which were silently ignored.
- [Size reports](https://pierre-mollard.github.io/maxicom/terminal-mode.html#size-reports-from-programs)
  for the programs that ask for them (mode 2048): maxicom sends the
  terminal's size on each change, so neovim 0.12 fits the screen over a
  serial line with no `resize` to run. They're part of the `size` group of
  the query answers.
- [Middle-click paste](https://pierre-mollard.github.io/maxicom/copy-mode-and-mouse.html#middle-click-paste)
  of the last copy, anywhere in the window (`middle_click_paste` in `[ui]`
  turns it off).
- `--config <file>` reads the settings from
  [another file](https://pierre-mollard.github.io/maxicom/settings.html#another-settings-file)
  than `config.toml`, for a setup per board.
- `focus_effects` in `[ui]`: off, the window keeps its focused look when it
  loses the focus.
- The status bar shows the cursor keys mode in terminal mode, `NOR` or `APP`
  as in minicom: `{cursor_keys}` and the `app_cursor` condition.
- [Marks](https://pierre-mollard.github.io/maxicom/marks.html) in the
  history, `a` to `z` as in vi: `Ctrl-a ,` then a letter marks a line,
  `Ctrl-a '` lists them and a letter jumps back, `Ctrl-a (` / `)` walk them.
  The same keys in copy mode, Add mark and Marks… in the right-click menu,
  the letters in the history's left column and on the scrollbar, the line
  flashing after a jump; `[ui.marks]` turns each part off. Commands `mark`,
  `jump-mark`, `delete-mark`, `marks`, `prev-mark`, `next-mark`. Marks
  aren't saved across runs, see
  [what maxicom doesn't do](https://pierre-mollard.github.io/maxicom/limits.html#marks).
- Keys in `[copy_mode]` can run a
  [command line](https://pierre-mollard.github.io/maxicom/command-line.html#binding-a-command-line-to-a-key),
  like the prefix's.
- The [session browser](https://pierre-mollard.github.io/maxicom/capture.html#session-browser)
  shows the sessions in a tree, by device, month, ISO week and day
  (`group_by` in `[sessions]`), and opens on the running session. `s` switches
  to the list of all the sessions.
- [Replay a whole group](https://pierre-mollard.github.io/maxicom/capture.html#replaying-a-group)
  of sessions, a day or a week, to scroll and search them together: `p` on a
  group. A notification says what doesn't fit in the histories. A group also
  has a preview, and `d` deletes it after a question.
- [Name a session](https://pierre-mollard.github.io/maxicom/capture.html#naming-a-session)
  with `n` in the session browser, or `session-name` for the running one. The
  name shows in the browser and in the restore and replay separators.
- A [saved link's color](https://pierre-mollard.github.io/maxicom/saved-links.html#its-color),
  `color` in `links.toml` or in the link's form. It shows in the directory, on
  its sessions in the session browser, and in the status bar's `link`.

### Changed

- Much bigger defaults, which you can lower on an older computer: line mode
  keeps 250,000 lines (`line_mode.history_size`, was 1,000), terminal mode
  100,000 rows (`terminal_mode.history_size`, was 2,500), and the session
  folder takes 5 GiB (`sessions.max_size`, was 200 MiB). A full
  [history](https://pierre-mollard.github.io/maxicom/line-mode.html#history-size)
  uses far more memory. A config file written by an earlier version keeps its
  old values.
- The size alone limits the session folder by default: `sessions.keep` is 0, no
  limit (was 200). A notification says which sessions a cleanup removed, and
  the session browser shows how full the folder is.
- The session browser's `●` mark takes the theme's main color, and `○` replaces
  `»`: it marks the session really restored into the history, not the one that
  would be. The theme entry `mark_restorable` is now `mark_restored`.
- The session browser's selected row is one bar across the list.
- The directory's selected row is one color, its `●` and state included, and a
  hovered row in the popups' lists too.
- `d` in the session browser asks before deleting a session.
- `s` in the session browser no longer sorts by device, as the tree groups by
  device.
- The status bar's mode badge reads `COPY` in copy mode, instead of `TERM`
  or `LINE` in the copy colors.
- The session browser's preview shows the lines in their colors, the
  timestamps dimmed.
- The theme's flash colors moved from `[terminal]` (`term_flash_fg_color`,
  `term_flash_bg_color`) to one `flash` style in `[ui]`, shared by the
  screenshot and the mark jumps.

## [0.1.0] - 2026-11-06

The first release. Everything below is described in the
[user guide](https://pierre-mollard.github.io/maxicom/).

### Added

- Serial ports on Linux, macOS and Windows, and devices over raw TCP
  (ser2net, ESP32 bridges, QEMU), with
  [port locks](https://pierre-mollard.github.io/maxicom/locks.html) shared
  with minicom and picocom.
- Two views of the same data: a
  [terminal emulator](https://pierre-mollard.github.io/maxicom/terminal-mode.html)
  for shells and full-screen programs, which answers the device's queries,
  and a [line mode](https://pierre-mollard.github.io/maxicom/line-mode.html)
  for logs, with timestamps and an input box.
- A [directory](https://pierre-mollard.github.io/maxicom/directory.html) of
  serial ports and
  [saved links](https://pierre-mollard.github.io/maxicom/saved-links.html),
  which tests who holds each port without opening it.
- Scrollback,
  [copy mode](https://pierre-mollard.github.io/maxicom/copy-mode-and-mouse.html)
  with vi keys, mouse selection, and
  [search](https://pierre-mollard.github.io/maxicom/search.html) by text or
  bytes.
- A [raw side panel](https://pierre-mollard.github.io/maxicom/raw-side-panel.html)
  with the received bytes in hex, octal or binary.
- A backup of every session, restored at the next launch, recordings,
  replays and screenshots, see
  [Capture](https://pierre-mollard.github.io/maxicom/capture.html).
- A [command line](https://pierre-mollard.github.io/maxicom/command-line.html)
  (`send`, `dtr`, `break`, `mash`...), keys bound to command lines, and
  [triggers](https://pierre-mollard.github.io/maxicom/triggers.html) that
  answer boot prompts.
- minicom's keys and options: `maxicom -D /dev/ttyUSB0 -b 115200`, then
  `Ctrl-a z` for the help, see
  [Coming from minicom](https://pierre-mollard.github.io/maxicom/coming-from-minicom.html).
- Configurable
  [settings](https://pierre-mollard.github.io/maxicom/settings.html),
  [keys](https://pierre-mollard.github.io/maxicom/keybindings.html),
  [colors](https://pierre-mollard.github.io/maxicom/theme.html) and
  [status bar](https://pierre-mollard.github.io/maxicom/status-bar.html),
  reloaded while it runs (`Ctrl-a r`).

[Unreleased]: https://github.com/Pierre-Mollard/maxicom/compare/v0.1.9...HEAD
[0.1.9]: https://github.com/Pierre-Mollard/maxicom/compare/v0.1.8...v0.1.9
[0.1.8]: https://github.com/Pierre-Mollard/maxicom/compare/v0.1.7...v0.1.8
[0.1.7]: https://github.com/Pierre-Mollard/maxicom/compare/v0.1.6...v0.1.7
[0.1.6]: https://github.com/Pierre-Mollard/maxicom/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/Pierre-Mollard/maxicom/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/Pierre-Mollard/maxicom/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/Pierre-Mollard/maxicom/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/Pierre-Mollard/maxicom/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/Pierre-Mollard/maxicom/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/Pierre-Mollard/maxicom/releases/tag/v0.1.0
