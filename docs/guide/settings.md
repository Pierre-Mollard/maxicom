# Settings

## The files

maxicom's configuration is split into a few TOML files, all in the config
folder: `~/.config/maxicom/` on Linux, see
[Install](install.md#where-its-files-are) for the other systems.

| File | Holds | Chapter |
| --- | --- | --- |
| `config.toml` | The settings | This chapter |
| `keymap.toml` | The keys | [Keybindings](keybindings.md) |
| `theme.toml` | The colors | [Theme](theme.md) |
| `highlights.toml` | Words colored in the received text | [Highlights](highlights.md) |
| `triggers.toml` | Answers to boot prompts | [Triggers](triggers.md) |
| `links.toml` | The saved links, once one is saved | [Saved links](saved-links.md) |
| `plots.toml` | Numbers charted from the received lines | [Plots](plots.md) |

`theme_path`, `keybindings_path`, `highlights_path`, `triggers_path`,
`links_path` and `plots_path` in `config.toml` put a file elsewhere. `~` is your home
folder.

### Another settings file

`maxicom --config <file>` reads the settings from that file instead of
`config.toml`, for this run. It's handy for a setup per board or per use:
one file for a board at 115200 with the triggers armed, another for logs
in line mode.

```bash
maxicom --config ~/maxicom/board.toml
```

The other files still come from the config folder, unless the file's own
`*_path` settings point elsewhere, so a settings file can bring its own theme
or keys. When the file doesn't exist yet, it's created with the defaults,
ready to edit. `Ctrl-a r` reloads the same file, and the settings popup lists
it next to the config folder.

### Defaults

On the first start, maxicom writes each file with its defaults, except
`links.toml`, which is created on the first save.

The files stay short: a header, a link to the guide above each section, and
at the end of a line the values its key takes.

```toml
# https://pierre-mollard.github.io/maxicom/links.html#default-link
[link]
device = ""
baud = 115200
bits = 8 # 5 to 8
parity = "none" # values: none, even, odd
stop_bits = 1 # 1 or 2
flow = "none" # values: none, rtscts, xonxoff
dtr = "keep" # values: keep, on, off
rts = "keep" # values: keep, on, off
```

A setting left out of a file takes its default, so a file can hold only what
you change. Deleting a file brings back its defaults at the next start.

### Updating the files

Your files keep what they hold when you install a new version. Its new
settings still work, with their defaults, but they aren't listed in your
files, and a new default key doesn't reach a `keymap.toml` that has its
section.

`maxicom --write-config` brings the files up to date, then exits. With
`--config <file>`, it starts from that settings file.

```bash
maxicom --write-config
```

Each file gets the settings and comments of this version, and keeps your
values. The old file stays next to it as `config.toml.bak`, and the command
prints what it did to each file. A file already up to date isn't touched.

| What | Becomes |
| --- | --- |
| A value you set | Kept |
| A setting the file doesn't have | Added with its default, even in a file that held only your changes |
| A value at an old default | Kept, since it can't be told from a choice of yours. Delete the line to get the new default |
| A key the app doesn't know | Dropped and named in the output |
| Your own comments | Dropped, only the `.bak` has them |
| A new default key in `keymap.toml` | Added when its section uses neither the key nor its action, and named in the output. A default you removed on purpose can come back this way |

A file that doesn't load stops the command before anything is updated.
`links.toml` is left alone. A profile maxicom comes with that's missing from
the `profiles` folder is written again; the profiles already there are left
as they are.

### Resetting the files

`maxicom --reset-config` puts the files back to the defaults of this version,
your values gone, then exits. It lists the files and asks first:

```text
Reset these files to the defaults? [y/N]
```

Only `y` or `yes` goes on. Each file that differs from the defaults is kept
next to it as `.bak` first, a missing one is created, and the command prints
what it did to each.

It resets `config.toml` (or the file given with `--config`), `theme.toml`,
`keymap.toml`, `highlights.toml`, `triggers.toml` and `plots.toml`, at their
default places, and the profiles maxicom comes with, in the `profiles`
folder next to `config.toml`. `links.toml`, your saved links, and your own
profiles are left alone.

Nothing is loaded first, so it works when a file doesn't load and stops
maxicom. It also brings the defaults that `--write-config` can't, since that
keeps your values: new highlight groups, new example triggers.

### Errors

A file that doesn't load (a TOML error, an unknown value, a bad time format)
stops maxicom at startup, with the file and the reason.

During a reload, the running config stays, and a popup says what went
wrong.

### Unknown keys

A key that `config.toml`, `theme.toml` or `plots.toml` doesn't have, such as
a typo, doesn't stop maxicom: the setting just takes its default. A warning names it at startup
and on each reload.

```text
Unknown keys in config.toml: line_mode.history_sise, mdoe
```

The fields inside a theme style aren't checked this way.

## The settings popup

`Ctrl-a o` or `Ctrl-a s` (or `≡` in the status bar) shows the settings you
change most, with their value and their key.

Each key changes its setting at once, for this session only: `config.toml`
isn't written. A click on a setting does the same.

| Key | Setting | Key | Setting |
| --- | --- | --- | --- |
| `M` | Mode (line / terminal) | `E` | Local echo |
| `O` | Text encoding | `T` | Timestamps |
| `Z` | Mouse | `B` | Raw side panel view |
| `V` | The next [plot](plots.md) | `U` | Add CR |
| `A` | Add LF | `N` | Line Enter (`tx_eol`) |
| `W` | Line wrap | `I` | Wrap indent |
| `P` | Row marks (`prefix_place`) | `D` | Display mode |
| `S` | Dimension mode | `R` | Answer queries |
| `Y` | Byte trace | `X` | Backspace (DEL / BS) |
| `F` | [Comments](comments.md) shown | | |

Where it can, a setting has the letter of its key after the prefix: `M`,
`E`, `T`, `B`, `W`, `U` and `A` here are `Ctrl-a m`, `e`, `t`, `B`, `w`,
`u` and `a`, and `O` is `Ctrl-a O`. Mouse is the exception: `Ctrl-a M`
switches it, but the popup doesn't tell `m` from `M`, and `M` is the mode.

### Setting a value directly

A key flips its setting, so you need to know where it stands. The `set`
command gives the value you want instead, and does nothing when the setting
is already so. That suits a [named command](keybindings.md#named-commands) on a key:

```text
set local-echo on
set timestamps off
set size-mode fixed
```

| Setting | Values |
| --- | --- |
| `local-echo`, `timestamps`, `mouse`, `answer-queries`, `byte-trace`, `add-cr`, `add-lf`, `show-comments` | `on`, `off` |
| `line-wrap` | `word`, `char`, `truncate` |
| `indent-wrap` | `none`, `prefix`, `timestamp` |
| `prefix-place` | `inset`, `border`, `none` |
| `display-mode` | `pretty`, `clean`, `raw`, `hex`, `octal`, `binary` |
| `display-raw` | `off`, `hex`, `octal`, `binary`: opens the raw side panel in that base, `off` closes it |
| `size-mode` | `auto`, `grow_only`, `fixed_cols`, `match_view`, `fixed` |
| `tx-eol` | `crlf`, `cr`, `lf` |
| `backspace` | `del`, `bs` |

The values are the ones `get` gives, and complete on the command line. The
mode, the encoding and the plot have their own commands: `mode line|terminal`,
`encoding utf8|ascii|cp437|latin1` and `plot <name>|off`.

### Config paths

The popup also shows the config folder, and any file moved elsewhere.

- `C`, or a click on the folder, copies its path.
- A file's number (`1`, `2`...), or a click on it, copies the file's path.

### Layout

When the screen has room, the popup shows the settings in two columns:
General and Newlines, then Line Mode and Terminal Mode. On a narrower
screen it uses one column, and it scrolls when the screen is too short.

## Help

`Ctrl-a z` (or `?` in the status bar) lists the keys, in tabs:

| Tab | Lists |
| --- | --- |
| Prefixed | The keys after `Ctrl-a` |
| Direct | The keys without prefix |
| Commands | The [command line](command-line.md)'s commands, and the keys bound to a command line |
| Copy | Copy mode's keys |
| Search | The search bar's keys |
| Line | Line mode's keys |
| Term | Terminal mode's keys |
| Dialog | The [popup keys](popups.md) |

It shows the keymap in use, your changes included. Each tab starts with
where its keys work, and the key that gets you there.

On top of the popup keys:

| Key | Does |
| --- | --- |
| `/` | Filter: type a word to list the keys and commands of every tab holding it |
| `c` | Copy the config folder's path |

### Filtering the help

`/` opens a field under the list. As you type, the help lists every key and
command whose key, name or description holds the text, from all the tabs,
each under its tab's name. Case doesn't matter.

While you type, every key goes to the field. Enter keeps the filter and
gives the keys back to the list, so you can scroll the matches. Esc clears
the filter; a second Esc closes the help. Picking another tab clears it too.

## Reload

`Ctrl-a r` reads all the files again and applies them. Edit a file, reload,
and see the change without quitting.

Only what you edited moves. A setting you changed while maxicom runs, in the
settings popup, with `set` or a key, or with an option at start, keeps its
value through a reload, unless you also changed that setting in the file:
then the file's value wins. A list, like `answer_groups`, counts as one
value. Triggers follow the same rule, see
[Errors and reloads](triggers.md#errors-and-reloads).

### Settings that need a restart

A few settings are read at startup only. A reload tells you which of them
changed:

- `rx_bytes`;
- `line_mode.history_size`, `line_mode.send_history_size`;
- `terminal_mode.history_size`, `terminal_mode.rows`, `terminal_mode.cols`;
- `sessions.enabled`, `sessions.keep`, `sessions.max_size`.

`plot` is read at startup too, but a reload doesn't mention it: it only
picks the plot you start with, and the plot you're on stays.

A running session backup also keeps its text settings until the next
session.

## config.toml

The default file, section by section, with a link to where each setting is
explained.

Durations are written `"500ms"`, `"30s"`, `"4h"` or `"1d"` (a day is 24 hours; months and years have no fixed length and are refused).

Times and file names use strftime formats: `%Y-%m-%d` for the date,
`%H:%M:%S` for the time, `%.3f` for the milliseconds. The full list is
[jiff's](https://docs.rs/jiff/latest/jiff/fmt/strtime/index.html#conversion-specifications).

### Top level

| Setting | Default | |
| --- | --- | --- |
| `mode` | `"terminal"` | The mode at startup, `line` or `terminal`: [Introduction](introduction.md#two-modes) |
| `local_echo` | `false` | Show what you send: [Line mode](line-mode.md#local-echo), [Terminal mode](terminal-mode.md#local-echo) |
| `add_cr`, `add_lf` | `false` | Read a lone LF / CR as CR LF: [Encoding and newlines](encoding-and-newlines.md#received-newlines) |
| `encoding` | `"utf8"` | `utf8`, `ascii`, `cp437`, `latin1`: [Encoding and newlines](encoding-and-newlines.md#text-encoding) |
| `disabled_mode` | `"none"` | `none`, `line` or `terminal`: the mode you can't switch to, [Introduction](introduction.md#two-modes) |
| `dual_mode_buffering` | `"always_both"` | `always_both` or `active_only`: [Introduction](introduction.md#two-modes) |
| `rx_buffer_size` | `4096` | Bytes read from the link at once, 512 to 65536 |
| `rx_bytes` | `"48M"` | The bytes received kept, in any mode, for the raw side panel and `raw`: `K`, `M`, `G` or `T`, 64K at least. [Raw side panel](raw-side-panel.md#in-terminal-mode) |
| `show_timestamps` | `false` | Times before the lines / rows: [Line mode](line-mode.md#timestamps) |
| `timestamp_format` | `"[%H:%M:%S%.3f]"` | strftime format of those times |
| `inactivity_detach_timeout` | `"4h"` | Detach a link idle that long, `"0s"` never: [Links](links.md#idle-links) |
| `plot` | none | The plot shown at startup, by its name: [Plots](plots.md#showing-a-plot) |
| `theme_path`, `keybindings_path`, `highlights_path`, `triggers_path`, `links_path`, `plots_path` | none | Another place for that file |

### `[line_mode]`

See [Line mode](line-mode.md).

| Setting | Default | |
| --- | --- | --- |
| `tx_eol` | `"lf"` | What Enter adds: `lf`, `cr`, `crlf` |
| `display_mode` | `"pretty"` | `pretty`, `clean`, `raw`, `hex`, `octal`, `binary` |
| `wrap_mode` | `"word"` | `word`, `char`, `truncate` |
| `wrap_indent` | `"timestamp"` | `timestamp`, `prefix`, `none` |
| `history_size` | `250000` | Lines kept |
| `send_history_size` | `1000` | Sent lines kept for Up / Down |
| `shell_hint` | `true` | Tell once when the device looks like a shell: [Line mode](line-mode.md#the-shell-hint) |
| `show_partial_rx` | `true` | Show the line still coming in |
| `entry_spacing` | `0` | Blank rows between lines |
| `prefix_place` | `"border"` | Row marks: `border`, `inset`, `none` |
| `inset_prefix` | `{ line = "> ", wrap = "  ", partial = "… " }` | The marks of `inset` |
| `unfocused_cursor_glyph` | `"█"` | The input's cursor while unfocused |
| `prompt_prefix`, `prompt_vi_prefix` | `"> "`, `"< "` | The prompt, typing / in vi normal mode |
| `prompt_hidden_left`, `prompt_hidden_right` | `"◀"`, `"▶"` | The marks of text hidden past the input's edges |

### `[terminal_mode]`

See [Terminal mode](terminal-mode.md).

| Setting | Default | |
| --- | --- | --- |
| `dimension_mode` | `"auto"` | `auto`, `grow_only`, `match_view`, `fixed_cols`, `fixed` |
| `rows`, `cols` | `24`, `80` | The size of `fixed` (`cols` for `fixed_cols`), the smallest size of `auto` |
| `history_size` | `100000` | Scrollback lines kept |
| `empty_fill_char` | `"░"` | Fills the view outside the emulated screen |
| `unfocused_cursor_glyph` | `"█"` | The cursor while unfocused |
| `backspace` | `"del"` | What the Backspace key sends: `del` (`7f`) or `bs` (`08`), see [Backspace](terminal-mode.md#backspace) |
| `byte_trace` | `true` | Record which received bytes drew which cells, to connect the screen and the raw side panel, see [The byte trace](raw-side-panel.md#the-byte-trace). Takes up to 256 bytes per `history_size` row (about 25 MB by default) and a little time on a fast link (TCP, a replay); `false` records nothing and gives the memory back |
| `device_clipboard` | `false` | Let the device copy to your clipboard, see [Copying from the device](terminal-mode.md#copying-from-the-device) |
| `enq_answer` | `""` | Sent back on ENQ (the answerback), nothing when empty |
| `answer_groups` | `["status", "identity", "size", "modes", "focus"]` | Which queries are answered, none when empty, see [Answering the device's queries](terminal-mode.md#answering-the-devices-queries) |
| `notify_unhandled` | `[]` | A notification counting what the terminal received but didn't handle, for these groups, see [What the terminal doesn't handle](terminal-mode.md#what-the-terminal-doesnt-handle) |
| `mark_unhandled` | `[]` | A marker in the cell where something of these groups wasn't handled, see [Markers on the screen](terminal-mode.md#markers-on-the-screen) |

### `[comments]`

How the [comments](comments.md#settings) show.

| Setting | Default | |
| --- | --- | --- |
| `show` | `true` | Show the comments |
| `padding` | `true` | A row above, between and below a line's comments |
| `bar` | `"inset"` | Where a comment's bar goes: `inset`, `border` |
| `scrollbar` | `true` | A tick on the scrollbar for each comment |

### `[link]`

The device and line settings used when none are given. See
[Links](links.md#default-link).

| Setting | Default |
| --- | --- |
| `device` | `""` |
| `baud` | `115200` |
| `bits` | `8` |
| `parity` | `"none"` |
| `stop_bits` | `1` |
| `flow` | `"none"` |
| `dtr`, `rts` | `"keep"`, see [DTR and RTS on open](links.md#dtr-and-rts-on-open) |

### `[capture]`, `[sessions]`, `[screenshot]`

Recordings, session backups and their restore, and screenshots. See
[Capture](capture.md#settings), which lists them with their defaults.

### `[transfers]`

Where `download` puts what it receives. See
[Downloading](file-transfers.md#downloading).

| Setting | Default | |
| --- | --- | --- |
| `dir` | `""` | The folder, when the command names none. Empty: the folder maxicom was started in. `~` is your home folder. |
| `xmodem_name` | `"xmodem_%Y%m%d_%H%M%S.bin"` | An XMODEM file's name, as it comes with none, in strftime format |

### `[ui]`

| Setting | Default | |
| --- | --- | --- |
| `show_borders` | `false` | The boxes' borders, see [Borders](#borders) |
| `show_scrollbar` | `true` | The history's scrollbar |
| `show_status_bar` | `true` | The status bar |
| `title_details` | `false` | More in the history's title, see below |
| `show_device_title` | `true` | The window title the device set, in the history's title, see [Window title](terminal-mode.md#window-title) |
| `show_device_icon_name` | `false` | The icon name the device set, in the history's title, see [Window title](terminal-mode.md#window-title) |
| `mouse` | `true` | Mouse support: [Copy mode and mouse](copy-mode-and-mouse.md#mouse) |
| `set_window_title` | `true` | The link's name as the title of your terminal's window, see [The window's title](copy-mode-and-mouse.md#the-windows-title) |
| `middle_click_paste` | `true` | A middle click pastes the last copy, see [Middle-click paste](copy-mode-and-mouse.md#middle-click-paste) |
| `focus_effects` | `true` | The gray border and cursor while the window isn't focused, see [Cursor](terminal-mode.md#cursor) |
| `transfer_row` | `true` | The progress row while a file is sent, see [The progress row](file-transfers.md#the-progress-row) |
| `notify_copy` | `true` | A notification after each copy, see [Where the copy goes](copy-mode-and-mouse.md#where-the-copy-goes) |
| `animations` | `true` | The animations showing an [API](api.md) client at work, together: the status bar's [sweep](status-bar.md#sweep), and the history's box (and the line-mode prompt's) in the `api` color, breathing, with a comet on each side swinging from corner to corner in step with the sweep, over its title and scrollbar (borders on); `false` for none |
| `narration_banner` | `true` | A popup at the top of the view with what an [API](api.md) program says it is doing (`narrate`), after its name; `false` leaves only the status bar showing it at work |
| `draw_zero_width` | `false` | Send invisible characters (emoji joiners and selectors, soft hyphens) to your terminal, see [Invisible characters](drawn-characters.md#invisible-characters) |
| `draw_unsure_width` | `false` | Send the characters terminals disagree on the width of to your terminal, not as `▯`, see [Characters of uncertain width](drawn-characters.md#characters-of-uncertain-width) |
| `hide_borders_below` | `[60, 16]` | See below |
| `hide_scrollbar_below` | `[40, 10]` | See below |
| `hide_status_bar_below` | `[35, 6]` | See below |

`[ui.status_bar]` (`left`, `center`, `right`, `time_format`, `hover`,
`layout`) has its own chapter: [Status bar](status-bar.md).

#### Borders

maxicom starts without borders, as minicom does: the device's text fills the
window, over a status bar with a background of its own. With borders, each
part is in a box, which suits line mode: the input line stands apart from the
log. This guide's line mode screenshots and the [AI agent
video](mcp.md#an-agent-at-work) have them on. For that look, change these two
settings, then press `Ctrl-a r`:

```toml
[ui]
show_borders = true

[ui.status_bar]
layout = "border"   # the status bar in the bottom border
```

Borders take two columns and a row more, 78x22 left for the text in an 80x24
window instead of 79x23. They add:

- a title, and the `[?][≡][×]` buttons, in the top border;
- the gray border while the window isn't focused;
- the lights that run along the borders while an [API](api.md) client works;
- a place in the left border for the letters of your [marks](marks.md), the
  bars of [comments](comments.md#in-terminal-mode) and line mode's
  [row marks](line-mode.md#row-marks). Without borders, they go after the
  time, or in line mode in a column of their own; in terminal mode with the
  timestamps off, a row's first character is colored instead.

#### Title details

With borders, the history box's title only shows ` maxicom ` by default: the
status bar already says the mode.

With `title_details = true`, it also shows the alerts (`!`, `● REC`), the
mode, the emulator and view sizes, the scroll, the pan and the prefix, as in
` maxicom [LINE | VIEW 118x19 | LIVE] `. What doesn't
fit in the border is left out whole, never cut.

The device's [window title](terminal-mode.md#window-title) goes after the
name, in the room the rest leaves, cut to fit.

A click on `SCROLL +n` goes back to the live output, and a click on
`PAN +n` back to the left edge.

#### Small windows

`hide_borders_below`, `hide_scrollbar_below` and `hide_status_bar_below` each
take a `[cols, rows]` size. While the window is narrower or shorter than
that, the part isn't drawn, to leave the room to the content.

```toml
hide_borders_below = [60, 16]     # with show_borders = true; 80x24 keeps them
hide_scrollbar_below = [40, 10]
hide_status_bar_below = [35, 6]   # a row of its own once the borders go
```

The defaults hide the borders first and the status bar last. `0` turns a
side off.

The settings themselves don't change: a bigger window brings the parts back.

While the prefix is active, a status bar hidden this way shows over the
view's last row, so you can see the prefix and the link. The view keeps its
size. `show_status_bar = false` keeps it off for good.

### `[ui.marks]`

How the history's [marks](marks.md#how-marks-show) show.

| Setting | Default | |
| --- | --- | --- |
| `letters` | `true` | A mark's letter in the history's left column |
| `scrollbar` | `true` | The marks' letters on the scrollbar |
| `flash` | `true` | The line a jump lands on flashes, and a search hit's line after a [replay up to it](capture.md#replaying-up-to-a-search-hit) |

### `[raw_side]`

See [Raw side panel](raw-side-panel.md#size-and-position).

| Setting | Default | |
| --- | --- | --- |
| `view` | `"off"` | `off`, `hex`, `octal`, `binary` |
| `orientation` | `"right"` | `right` or `bottom` |
| `split_percent` | `40` | 10 to 85 |

### `[plot_side]`

Where a plot shows. See [Plots](plots.md#size-and-position).

| Setting | Default | |
| --- | --- | --- |
| `orientation` | `"bottom"` | `bottom` or `right` |
| `split_percent` | `35` | 10 to 85 |

### `[command_line]`

See [Command line](command-line.md#look).

| Setting | Default | |
| --- | --- | --- |
| `layout` | `"popup"` | `popup` or `status_bar` |
| `history_size` | `100` | Lines kept |

### `[api]`

A local socket that scripts and other programs use to talk to this
maxicom, described in [API](api.md). Only your user can connect to it. A
reload starts or stops it, and applies the levels below to the programs
already connected.

| Setting | Default | |
| --- | --- | --- |
| `enabled` | `false` | Listens on `maxicom-<pid>.sock` in the runtime folder (`$XDG_RUNTIME_DIR/maxicom`), else in `maxicom-<uid>` in the temporary folder (`/tmp`, `$TMPDIR` on macOS); on Windows, the pipe `\\.\pipe\maxicom-<pid>` |
| `read` | `"on"` | Reading the state: queries, events. `off` or `on` |
| `control` | `"on"` | Changing maxicom itself: the view, marks, settings. `off`, `ask` or `on` |
| `device` | `"off"` | Reaching the device: sending, DTR and RTS, line settings, opening a link, triggers and profiles. `off`, `ask` or `on` |
| `ask_timeout` | `"30s"` | How long an `ask` waits for your answer before refusing |
| `client_idle` | `"10m"` | How long a program that is busy (`busy on`) or narrating (`narrate`) may go without a call before maxicom ends that, so a crashed agent doesn't stay shown busy. A [caller](api.md#who-calls) is said connected again after it |

`off` refuses, `on` allows, and `ask` shows you what the program wants
to run, for you to allow or refuse ([Popups](popups.md#questions)). A program can't change these levels:
only you do, in this file. The `commands` query shows the level each
command needs, and `disconnect-clients` drops every program connected
([Command line](command-line.md#waiting-and-stopping)).
