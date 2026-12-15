# Comments

A comment is a note between the lines of the history that doesn't come from
the device. Write one to remember what a line means, or let an
[AI agent](mcp.md) write one to tell you what it found, right under the line
that shows it.

![Two comments in line mode: the user's under the reset line, an agent's under the I2C timeout](images/comments.png)

Comments show in both modes. In terminal mode they leave the live screen as
the device drew it, and show between the rows once you scroll up or start
copy mode, see [In terminal mode](#in-terminal-mode).

## Adding a comment

`comment <text>` puts a comment under the last line received. When a line is
still coming in, like a prompt waiting for you, the comment goes under that
one, and stays with it once it ends.

`comment-at <line> <text>` puts it under the line with that number. Line
numbers are the ones `history` gives, see
[Bytes, lines and rows](command-line.md#bytes-lines-and-rows).

```text
comment the board came up after the second reset
comment-at 42 "this timeout is the sensor not answering"
comment "memory test: PASS\nall 4 words checked"
```

The words of a comment are joined with single spaces; quotes keep the
spacing as typed. `\n` starts a new line in the comment. A comment holds
4096 bytes at most.

`comment-at` refuses a line it can't put a comment under:

| The line | Why |
| --- | --- |
| Older than the history, or not there yet | No line has that number |
| A line you sent | It holds no byte from the device |
| A separator line (a restore's, a replay's) | It isn't from the device |
| Any, while line mode isn't receiving the bytes | `dual_mode_buffering = "active_only"` in terminal mode |

### Who writes comments

Anything that runs commands can add one:

- you, on the [command line](command-line.md) or with a
  [named command](keybindings.md#named-commands) on a key;
- a [trigger](triggers.md), to point at the line it fired on;
- a [profile](profiles.md) hook;
- a program or an agent through the [API](api.md), with the `control` level
  of `[api]`, which is on by default.

## How comments show

A comment sits under its line, on rows of its own:

- a `┃` bar on the left of every row, in the color of who wrote it;
- the name of the program or the trigger before the text: `[claude]`. Your
  own comments have no name;
- a background of its own across the whole row, so it never reads as the
  device's output;
- a padding row above and below, with the bar and the background, to set it
  apart from the lines.

| Written by | Bar color |
| --- | --- |
| You | The palette's `main` (cyan) |
| A trigger | `secondary` (yellow) |
| A profile hook | `ternary` (green) |
| A program or an agent | `api` (purple) |

A long comment wraps to the view, its rows after the first lined up after the
name. When the view changes width, comments wrap again like the lines do.

On the scrollbar, each comment shows as a `┃` where its line is in the whole
history, in the color of who wrote it, in both modes. A
[mark](marks.md)'s letter covers it when they share a cell. Hidden comments
show nothing there, and `scrollbar = false` in [`[comments]`](#settings)
turns these ticks off alone.

### What sees comments

Only the view. A comment isn't a line of the history: line numbers, marks,
search, copy mode, the yank, the raw side panel, triggers, plots and the
getters (`history`, `partial-line`) see the device's lines only. A trigger
never fires on a comment's text, and copy mode steps over comments.

## In terminal mode

The live screen stays exactly as the device drew it: a full-screen program
or the prompt never moves. A row holding comments gets the `┃` bar in the
left border's cell, in the color of who wrote the first one, so you know
there is something to read. Without [borders](settings.md#borders), the bar
goes after the time, and with the timestamps off too, the row's first
character takes that color behind it.

![Terminal mode in copy mode: your comment under the reset line, an agent's under the I2C timeout](images/comments-terminal.png)

Scroll up, or start [copy mode](copy-mode-and-mouse.md), and the comments
show under their rows, as in line mode: the bar, the name, the background,
the padding. They are drawn from the timestamps' left edge to the view's
right edge and never pan with the text.

Showing the comments never makes the screen jump. The first step up, like
copy mode at the live end, keeps every line where the live screen has it:
when the screen isn't full (after a `clear`, or at startup under the restored
session), a comment's rows take the blank rows under the prompt, pushing the
lines under the comment down. Each step up then adds a line at the top, as
without comments. Once no blank row is left, the view keeps its bottom row in
place instead: a comment's rows push the rows above it out at the top, and
each step shows the row above, its comments coming with it.

A comment taller than the view can't be scrolled through: collapse it. The
top of the history stays reachable, comments included.

A comment goes under the row of the last char drawn at or before its byte.
Its byte is mostly its line's end, which draws nothing, so the comment goes
under the line's last row when the line wrapped. Under a blank line, it goes
under the row above.

In terminal mode, `comment` puts a comment under the last row received;
`comment-at` takes line mode's line numbers, and `comment-row` the terminal's
row numbers (see [For programs and agents](#for-programs-and-agents)).

### Where terminal mode can't show one

Terminal mode places a comment with the
[byte trace](raw-side-panel.md#the-byte-trace), which says which cell each
byte drew. A comment doesn't show in terminal mode, and still shows in line
mode and in `comment-list`, when:

| Case | Why |
| --- | --- |
| `byte_trace` was off when its byte came | Nothing says where the byte drew |
| Its byte drew on the alternate screen | A full-screen program's screen has no history |
| Its row left the trace or the history | The trace keeps 16 runs a history row, the oldest go first |

A program that redraws its screen (a clear, cursor moves) can leave a
comment under a row that now shows other text: comments fit output that
scrolls, like a shell, a bootloader or a log.

## Collapsing comments

A collapsed comment takes one row: the start of its text, then `…` and how
many rows it hides.

```text
┃ [claude] memory tests: PASS (4… (+2)
```

| How | Collapses or expands |
| --- | --- |
| A click on a comment | That comment |
| `z` in copy mode | The comments of the cursor's line, in both modes |
| `Z` in copy mode | Every comment |
| `comments collapse`, `comments expand`, `comments toggle` | Every comment |

`z`, `Z` and `comments toggle` collapse them all when one of them is
expanded, and expand them all otherwise. Collapsed comments have no padding
rows between them.

## Hiding and clearing

`comments hide` hides every comment and `comments show` brings them back:
hidden, they take no rows and are kept. It's the `show-comments` setting, so
`set show-comments off` does the same, and `F` toggles it in the
[settings popup](settings.md#the-settings-popup).

`comments clear` removes every comment.

## When comments go

A comment belongs to a byte the device sent, the last one of its line. It
goes when that byte leaves the bytes kept (`rx_bytes`, 48 MB by default).
When its line leaves line mode's history first, the comment no longer shows
but is still listed by `comment-list`.

Switching to another device or starting a replay starts a new screen with no
comments; stopping the replay brings back the device's screen with its
comments.

### Kept with the session

The [session backup](capture.md#the-files-of-a-session) keeps the comments
on its bytes in its `.comments` file, so they outlive maxicom. The file is
written when the comments change, at most four times a second, and once more
when the session ends: when you quit, switch devices, or a new session
starts. When no comment is left, the file goes.

Only the comments on the session's own bytes are kept. A comment on a line
restored from an earlier session shows while maxicom runs, but no session
keeps it.

### Restored and replayed

A [restore](capture.md#restore) brings back the comments of the part of the
session it restores, as they were: the text, who wrote it, and whether it was
collapsed.

A [replay](capture.md#replay) shows each comment when its byte is played, so
the comments come in with the output they are on. Replaying a group of
sessions brings back each session's comments, and `replay-restart` brings
them back again from the start.

## Settings

In `[comments]` of [`config.toml`](settings.md#comments):

| Setting | Default | Does |
| --- | --- | --- |
| `show` | `true` | Shows the comments; hidden, they are kept |
| `padding` | `true` | A row above, between and below the comments of a line |
| `bar` | `"inset"` | Where the bar goes: `inset` next to the history's left border, `border` in the border's cell, the text then starting at the first column |
| `scrollbar` | `true` | Each comment's `┃` on the scrollbar |

The text and the background are the theme's
[`ui.comment`](theme.md#ui); the bar and the name take the
palette colors above.

## For programs and agents

`comment-list` gives every comment, in the order of their lines:

| Field | Is |
| --- | --- |
| `id` | The comment's number |
| `offset` | The offset of its byte, as [`raw-since`](command-line.md#bytes-lines-and-rows) counts them |
| `line` | The number of the line holding it, missing when that line is gone |
| `row` | The number of the terminal row it shows under, missing when terminal mode can't place it |
| `from` | `user`, `trigger`, `profile` or `client` |
| `name` | The trigger's, the hook's or the program's name |
| `time` | When it was written |
| `collapsed` | `true` when collapsed |
| `text` | Its text, its lines split by line breaks |

An agent writes comments with the [MCP](mcp.md) tool `run`
(`comment-at 42 "the sensor stopped answering here"`) and reads them back
with `query` `comment-list`.

### By terminal row

`comment-row <row> <text>` comments a terminal row by its number, as
[`rows` and `rows-since`](command-line.md#bytes-lines-and-rows) give it. The
live screen's rows are numbered on from the newest one that scrolled: its top
row is the number after it. That's the way to comment an older row when line
mode is turned off (`disabled_mode = "line"`), since `comment-at` takes line
mode's numbers.

The comment goes on the last byte that drew on the row, so it shows under
that row. A row the [byte trace](raw-side-panel.md#the-byte-trace) doesn't
have, or a blank one, is refused.

## Commands

| Command | Does |
| --- | --- |
| `comment <text>` | Comments the last line received |
| `comment-at <line> <text>` | Comments a line by its number |
| `comment-row <row> <text>` | Comments a terminal row by its number |
| `comments show\|hide` | Shows or hides every comment |
| `comments collapse\|expand\|toggle` | Collapses or expands every comment |
| `comments clear` | Removes every comment |
| `comment-list` | Lists the comments |

See [Command line](command-line.md#comments).
