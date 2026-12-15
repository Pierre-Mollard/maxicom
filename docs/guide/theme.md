# Theme

`theme.toml` holds every color of maxicom's interface. It lives in the
config folder, or where `theme_path` in `config.toml` points. `Ctrl-a r`
applies a change.

The theme doesn't color the device's output:

- the device's own colors, in terminal mode and in line mode's `pretty`
  display, come from the device and your terminal's palette;
- [highlights](highlights.md) add colors to words of the received text.

## Writing an entry

An entry is either a color, which sets the text color, or a table of style
fields:

```toml
[popup]
border = "LightBlue"      # a color alone

[ui.selection]            # a table
fg = "Black"
bg = "#FFB86C"
```

| Field | Takes |
| --- | --- |
| `fg`, `bg`, `underline_color` | A color |
| `bold`, `dim`, `italic`, `underlined`, `slow_blink`, `rapid_blink`, `reversed`, `hidden`, `crossed` | `true` or `false` |

Your terminal draws the styles, and not every terminal knows them all:
blinking is often turned off or not supported, `rapid_blink` most of all,
and the text then shows without it.

A few entries take a color only, not a table: those of `[palette]`,
`[raw_inspector]` and `[session_browser]`, and the terminal's flash colors.

An entry left out takes its default. A value that doesn't parse stops the
file from loading: maxicom doesn't start, and a reload keeps the running
theme.

## Colors

| Write | For |
| --- | --- |
| `Black`, `Red`, `Green`, `Yellow`, `Blue`, `Magenta`, `Cyan`, `Gray`, `DarkGray`, `LightRed`, `LightGreen`, `LightYellow`, `LightBlue`, `LightMagenta`, `LightCyan`, `White` | The 16 terminal colors; your terminal's palette decides how they look |
| `Reset` | The terminal's default color |
| `"#RRGGBB"` | An exact color |
| `"75"` | An index of the 256-color palette, as a string |

## Entries

### `[palette]`

The base colors the rest builds on. The [status bar](status-bar.md) uses
these names too (`main`, `secondary`...).

| Entry | Default | |
| --- | --- | --- |
| `main` | `Cyan` | The accent (`primary` in the status bar): the mode badge |
| `secondary` | `Yellow` | The second accent: what runs or is on (a plot, mash, file sent, replay, `+CR`), the `?` and `≡` buttons |
| `ternary` | `Green` | A third one |
| `text` | `White` | Text |
| `text_muted` | `#8C929E` | Secondary text: separators, counts, the status bar's time |
| `text_warn` | `Red` | Alerts (`warn`): `● REC`, text cut off |
| `text_good` | `Green` | Good states |
| `unselected` | `White` | Unselected items |
| `api` | `#B48CFF` | What [API](api.md) clients do: the status bar's `API` block and the mode badge's sweep, the API's notifications' border, the comets around the history's and prompt's boxes while one is at work, the marks they set (their letter, scrollbar tick, flash and row in the marks popup). Keep it a `#RRGGBB` color: the sweep's and the comets' trails fade only between RGB colors (while the comets run, the whole box takes `api` over the status bar's background) |
| `links` | 8 indexes | The colors given to links, one per port and the same at every launch (status bar `link`, session browser, directory), unless a [saved link](saved-links.md#its-color) has its own |

### `[ui]`

| Entry | Default | |
| --- | --- | --- |
| `background` | `Reset` on `Reset` | The app's background |
| `border_panel` / `border_panel_focused` | `DarkGray` / `Cyan` | A box's border, the focused box's |
| `border_app_unfocused` | `DarkGray` | The borders while the window isn't focused |
| `cursor_unfocused` | `DarkGray` | The cursor while the window isn't focused |
| `cursor_ghost` | `White` on `#4A4A5A` | The copy cursor's place in the other panel |
| `cursor_ghost_old` | `Gray` on `#2C2C36` | In terminal mode, the copy cursor's ghost in the other panel when written over: the earlier bytes of its cell, the cell its byte no longer shows, see [The byte trace](raw-side-panel.md#the-byte-trace) |
| `selection` / `selection_raw` | black on `Magenta` / on `Red` | The copy mode selection, in the text / in the raw panel |
| `selection_ghost` / `selection_raw_ghost` | `White` on `#5F3A5F` / on `#5F3434` | The same selection in the panel without the cursor |
| `hover` | reversed | What's under the mouse; a key hint (popups, search bar) lights up as a button instead, filled in the palette's `secondary` |
| `status_bar` | `White` on `#2D2F38` | The status bar's text; its background fills the `band` layout, the default |
| `scrollbar_thumb` / `scrollbar_track` | `DarkGray` / `#303038` | The scrollbar |
| `flash` | `DarkGray` on `White` | The flash when a screenshot is taken, and on a mark's line after a jump |
| `mark` / `scrollbar_mark` | `Yellow` bold / `Yellow` | A mark's letter in the history's left column / on the scrollbar |
| `comment` | `#9aa0ac` on `#252730` | A [comment](comments.md)'s text and the background of its rows; its bar and name take the color of who wrote it |

The selection colors match the copy mode badge: magenta in the text, red
while the cursor is in the raw side panel. The panel without the cursor
shows the selection in its `_ghost` look, and a cursor ghost on a selected
cell mixes its background with the selection's when both are RGB colors, see
[Colors](copy-mode-and-mouse.md#colors).

### `[line_mode]`

| Entry | Default | |
| --- | --- | --- |
| `line_prefix`, `line_indent_prefix`, `line_partial_prefix` | `DarkGray` | The row marks: a line, a wrapped row, the line coming in |
| `timestamp` | `Yellow` | The times |
| `prompt` / `history` | `Reset` bg | The input box, the history |

### `[terminal]`

| Entry | Default | |
| --- | --- | --- |
| `term_inside` / `term_outside` | `Reset` / `DarkGray` | The emulated screen, the view around it (`empty_fill_char`) |
| `timestamp` | `Yellow` | The times column |
| `timestamp_del` | `DarkGray` | The `│` after the times column, as line mode's `line_prefix` |
| `link` | underlined | The text of a [link](terminal-mode.md#links) the device drew |

### `[search]`

See [Search](search.md).

| Entry | Default | |
| --- | --- | --- |
| `search_match` | black on `Yellow` | The matches |
| `search_match_active` | black on `#FF8C00` | The current match |
| `search_indicator` | black on `LightBlue`, bold | The status bar's `SRCH` badge, while you type a search |

### `[raw_inspector]`

The byte kinds of the [raw side panel](raw-side-panel.md#byte-colors), also
used by line mode's Hex, Octal and Binary displays. `byte_any` is the text of
line mode's Raw display.

| Entry | Default |
| --- | --- |
| `byte_any` | `White` |
| `byte_ascii` | `White` |
| `byte_text` | `LightBlue` |
| `byte_invalid` | `LightRed` |
| `byte_whitespace` | `Yellow` |
| `byte_escape` | `LightMagenta` |
| `byte_null` | `DarkGray` |
| `byte_control` | `Gray` |

### `[popup]`

| Entry | Default |
| --- | --- |
| `border` | `Cyan` |
| `background` | `White` on `Reset` |
| `title` | `Cyan`, bold |

### `[notification]`

| Entry | Default | |
| --- | --- | --- |
| `border` | `DarkGray` | The frame |
| `info` | `White` | |
| `success` | `Green` | |
| `warn` | `Yellow` | |
| `error` | `Red` | |

### `[command_line]`

| Entry | |
| --- | --- |
| `border` | The popup's and the completion list's frame (default `LightGreen`) |
| `prompt` | The `:` |
| `text` | The typed text |
| `selected` | The completion picked in the list |

### `[session_browser]`

The colors of the [session browser](capture.md#session-browser), in the
spirit of `lsd -l`. The dates and sizes default to 256-color indexes, the
running and restored marks to `Cyan`.

| Entries | Color |
| --- | --- |
| `date_hour`, `date_day`, `date_week`, `date_month`, `date_older` | The date, fading with the age of the last write |
| `size_empty`, `size_small`, `size_medium`, `size_large`, `size_huge`, `size_giant` | The size, warming as it grows: `size_empty` for an empty session, then steps at 100 KiB, 1 MiB, 100 MiB and 1 GiB |
| `mark_running`, `mark_restored`, `mark_no_meta` | The marks: `●`, `○` and `?` |
