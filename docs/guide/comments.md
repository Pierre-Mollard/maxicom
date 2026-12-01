# Comments

A comment is a note between the lines of the history that doesn't come from
the device. Write one to remember what a line means, or let an
[AI agent](mcp.md) write one to tell you what it found, right under the line
that shows it.

![Two comments in line mode: the user's under the reset line, an agent's under the I2C timeout](images/comments.png)

Comments show in line mode. In terminal mode they are kept, and show again
when you switch back.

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
| A line restored from a past session | Its bytes aren't kept for comments |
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

### What sees comments

Only the view. A comment isn't a line of the history: line numbers, marks,
search, copy mode, the yank, the raw side panel, triggers, plots and the
getters (`history`, `partial-line`) see the device's lines only. A trigger
never fires on a comment's text, and copy mode steps over comments.

## Collapsing comments

A collapsed comment takes one row: the start of its text, then `…` and how
many rows it hides.

```text
┃ [claude] memory tests: PASS (4… (+2)
```

| How | Collapses or expands |
| --- | --- |
| A click on a comment | That comment |
| `z` in copy mode | The comments of the cursor's line |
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
comments. Comments last as long as maxicom runs: they aren't saved in the
session backup.

## Settings

In `[line_mode]` of [`config.toml`](settings.md#line_mode):

| Setting | Default | Does |
| --- | --- | --- |
| `show_comments` | `true` | Shows the comments; hidden, they are kept |
| `comment_padding` | `true` | A row above, between and below the comments of a line |
| `comment_bar` | `"inset"` | Where the bar goes: `inset` next to the history's left border, `border` in the border's cell, the text then starting at the first column |

The text and the background are the theme's
[`line_mode.comment`](theme.md#line_mode); the bar and the name take the
palette colors above.

## For programs and agents

`comment-list` gives every comment, in the order of their lines:

| Field | Is |
| --- | --- |
| `id` | The comment's number |
| `offset` | The offset of its byte, as [`raw-since`](command-line.md#bytes-lines-and-rows) counts them |
| `line` | The number of the line holding it, missing when that line is gone |
| `from` | `user`, `trigger`, `profile` or `client` |
| `name` | The trigger's, the hook's or the program's name |
| `time` | When it was written |
| `collapsed` | `true` when collapsed |
| `text` | Its text, its lines split by line breaks |

An agent writes comments with the [MCP](mcp.md) tool `run`
(`comment-at 42 "the sensor stopped answering here"`) and reads them back
with `query` `comment-list`.

## Commands

| Command | Does |
| --- | --- |
| `comment <text>` | Comments the last line received |
| `comment-at <line> <text>` | Comments a line by its number |
| `comments show\|hide` | Shows or hides every comment |
| `comments collapse\|expand\|toggle` | Collapses or expands every comment |
| `comments clear` | Removes every comment |
| `comment-list` | Lists the comments |

See [Command line](command-line.md#comments).
