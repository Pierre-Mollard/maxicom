# Status bar

The status bar is built from three templates, `left`, `center` and
`right`, in the `[ui.status_bar]` section of `config.toml`. They are written
in a small language of text, variables and styled blocks, so you can change
what the bar shows, its colors, and what a click on it does. `Ctrl-a r`
applies a change.

![The default status bar with one trigger armed and a recording running](images/status-bar.png)

## A first example

```toml
[ui.status_bar]
left = "[ {mode} ](bg=main fg=black bold) {port} [{baud}](primary)"
```

This shows the mode in a colored badge, the port as plain text, then the
baud rate in the accent color. Every part of the bar is built this way.

## Syntax

| Write | For | Example |
| --- | --- | --- |
| `plain text` | Text in the bar's base style (`status_bar` in the theme) | `RX:` |
| `{variable}` | A value maxicom fills in, see [Variables](#variables) | `{baud}` |
| `[content](style)` | Text and variables in a [style](#styles) | `[{baud}](primary)` |
| `[content](cond?yes:no)` | A style picked by a [condition](#conditions) | `[REC](rec?warn:hide)` |
| `(style1 style2)` | Several style items grouped, in a condition's branch | `rec?(fg=warn bold):hide` |
| `\` at the end of a line | Joins the next line, its indentation dropped | see below |

Plain text sits on the UI background, unless the layout is `band`.

## Several lines

A long template reads better with one block per line, each line but the
last ending with `\`.

Use a `'''` string: TOML keeps the `\` and the status bar joins the lines.
(In a `"""` string, TOML joins the lines itself.) The default config file is
written that way:

```toml
right = '''
[RX: {rx_bytes:4h}](muted prio=3)\
    [ | ](muted prio=3)\
    [TX: {tx_bytes:4h}](muted prio=3)\
    ...'''
```

The next line's indentation is dropped, but a space before the `\` stays,
as between `[{time}](...)` and `[| ](...)` below.

## The default

```toml
[ui.status_bar]
left = '''
[ {mode} ](client_active?(bold sweep=api):prefix?(bg=secondary fg=black bold):mark?(bg=good fg=black bold):search?(bg=search fg=black bold):copy_raw?(bg=selection_raw fg=black bold):copy?(bg=selection fg=black bold):(fg=primary bold))\
    [|](muted prio=3)\
    [ {port}](link prio=3)\
    [ |](device?muted:hide prio=3)\
    [ ](device?:hide prio=2)\
    [{baud}](primary prio=2)\
    [ ](device?:hide prio=4)\
    [{framing}](prio=4)\
    [ |](term?muted:hide prio=4)\
    [ {cursor_keys}](term?muted:hide prio=4)'''
center = '''
[◎ {trigger_count}](armed?primary:hide)\
    [ ](armed?muted:hide)\
    [∿ {plot}](plot?(frozen?(fg=warn bold):(fg=secondary)):hide prio=5)\
    [ ](plot?muted:hide prio=5)\
    [+CR](add_cr?(fg=warn bold):hide click=toggle-add-cr)\
    [ ](add_cr?muted:hide)\
    [+LF](add_lf?(fg=warn bold):hide click=toggle-add-lf)\
    [ ](add_lf?muted:hide)\
    [◀](wide?(pan_left?secondary:muted):hide click=pan-left)\
    [ ](wide?muted:hide)\
    [{pan_offset:>3}/{pan_max:<3}](wide?muted:hide)\
    [ ](wide?muted:hide)\
    [▶](wide?(pan_alert?(fg=warn bold):(pan_right?secondary:muted)):hide click=pan-right)'''
right = '''
[RX: {rx_bytes:4h}](muted prio=3)\
    [ | ](muted prio=3)\
    [TX: {tx_bytes:4h}](muted prio=3)\
    [ | ](muted prio=4)\
    [{time}](secondary prio=4) \
    [| ](clients?muted:rec?muted:mashing?muted:replaying?muted:has_scroll?muted:hide prio=3)\
    [API {clients}](clients?(client_active?(fg=api bold):api):hide prio=1)\
    [ ](clients?muted:hide prio=1)\
    [● REC](rec?(fg=warn bold):hide click=record prio=1)\
    [ ](rec?muted:hide prio=1)\
    [⟳ mash](mashing?(fg=secondary bold):hide click=cancel prio=1)\
    [ ](mashing?muted:hide prio=1)\
    [▷ {replay_state} {replay_percent:>3}%](replaying?(fg=secondary bold):hide prio=2)\
    [ ](replaying?muted:hide prio=2)\
    [« live](replaced?(fg=main bold):hide click=toggle-attach prio=1)\
    [ ](replaced?muted:hide prio=1)\
    [{scroll_pos_up}](has_scroll?muted:hide prio=2)\
    [ ](has_scroll?muted:hide prio=2)\
    [?](borders?hide:muted click=help hover=(bg=primary fg=black))\
    [ ](borders?hide:muted)\
    [≡](borders?hide:muted click=settings hover=(bg=secondary fg=black))\
    [ ](borders?hide:muted)'''
time_format = "%H:%M:%S"
hover = "reversed"
layout = "border"
```

What needs you sits at the right end: the [API](api.md) clients connected
(`API 2` in the palette's `api` color, in bold while one acts or reads), a recording (`● REC`), a `mash`
you can cancel, a replay and its `« live` button, after a `|` when one of
them or the scroll position shows. When the bar is too narrow,
those stay after RX / TX are gone (see [When it doesn't fit](#when-it-doesnt-fit)).
The center keeps the states you set: armed triggers, the plot, `+CR`, `+LF`
and the pan.

`?` and `≡` show only without borders: with borders, the top border has
`[?][≡][×]`.

## Variables

| Variable | Value | Example |
| --- | --- | --- |
| `{mode}` | `TERM` or `LINE`, `COPY` while copy mode is on, `SRCH` while you type a search, `MARK` while a mark waits for its letter | `TERM` |
| `{port}` | Device address, a saved link's name, or the device and count of a [group replay](capture.md#replaying-a-group); `no device` before a link is picked | `/dev/ttyUSB0`, `tcp://192.168.1.50:4000`, `board`, `ttyUSB0 · 12 sessions` |
| `{baud}` | Baud rate; `raw` or `telnet` for a raw or telnet TCP link | `115200` |
| `{framing}` | Serial framing; `TCP` for a raw or telnet TCP link | `8N1` |
| `{rx_bytes}` / `{tx_bytes}` | Received / transmitted bytes count | `1024` |
| `{time}` | Local time, in `time_format` | `21:45:00` |
| `{pan_left}` / `{pan_right}` | Left / right pan amount | `◀ (3)`, `!(2) ▶` |
| `{pan_offset}` | Columns panned from the left edge | `3` |
| `{pan_max}` | Columns the view can pan in all | `117` |
| `{scroll_pos}` / `{scroll_pos_up}` | Position: `All`, `Bot`, `Top`, `42%` / uppercase, always 3 columns (` 5%`, 1 to 99 between the ends) | `BOT` |
| `{scroll_percent}` | Numeric percent: 0..100 | `42` |
| `{scroll_offset}` | Lines scrolled away from tail | `15` |
| `{scroll_max}` | Total scrollback depth | `500` |
| `{copy_side}` | The copy cursor's panel, `TXT` or `RAW`, empty out of copy mode | `RAW` |
| `{cursor_keys}` | The cursor keys mode the remote set, `NOR` or `APP` (application: the arrows send `ESC O A`), empty in line mode | `APP` |
| `{send_file}` / `{send_percent}` | The file `send-file` or `upload` sends (empty when none) / how much is sent, 0..100 | `fw.hex` |
| `{send_rate}` | Its bytes a second so far, a number: `{send_rate:4h}` writes `11K` | `11520` |
| `{send_eta}` | The time left at that rate, empty until it's known | `0:05` |
| `{trigger_count}` | How many triggers are armed | `2` |
| `{trigger_names}` | The armed triggers' names | `login, u-boot` |
| `{replay_file}` | The file a replay reads, a group replay's count, empty when none | `boot.raw`, `12 sessions` |
| `{replay_state}` | `RUN`, `PAUSE`, `END`, empty when no replay | `PAUSE` |
| `{replay_percent}` | How much of the file it read, 0..100 | `42` |
| `{replay_read}` / `{replay_size}` | Bytes read / the file's size | `4096` |
| `{plot}` | The [plot](plots.md) shown, empty when none | `pid` |
| `{profiles}` | The link's profiles, in the order they're laid, empty when none | `board, proj` |
| `{device_title}` | The window title the device set, empty when none, see [Window title](terminal-mode.md#window-title) | `root@board: ~` |
| `{device_icon_name}` | The icon name the device set, empty when none | `board` |
| `{clients}` | How many [API](api.md) clients are connected, empty when none | `2` |

The default bar doesn't show `{copy_side}`: in copy mode the mode badge reads
`COPY`, and its color tells the panel instead. To show it, add this block
after `{mode}`'s:

```text
[ {copy_side} ](copy_raw?(fg=selection_raw bold):copy?(fg=selection bold):hide)
```

## Formats

`{name:spec}`, spec `[<>^][0][width][h]`:

| Write | For |
| --- | --- |
| `{rx_bytes:8}` | Pad to 8 columns (numbers right, text left) |
| `{port:<12}` | Align with `<`, `>` or `^` (center) |
| `{rx_bytes:08}` | Pad a number with zeros |
| `{rx_bytes:4h}` | Short size with a unit letter (`1.0K`, `12K`, `1.2M`), 4 columns |

A longer value is never cut; a malformed spec stays as written.

## The pan

The pan position shows in one place only: in the bar when a template uses a
pan variable, otherwise as arrows in the history's bottom border.

The default center part shows it as `◀ offset/max ▶`, padded so it doesn't
move while you pan.

## Conditions

A condition picks the style of a block: `[REC](rec?(fg=warn bold):hide)`
shows `REC` in the warning color while a recording runs, and hides it
otherwise. Conditions chain:
`prefix?(...):copy?(...):(...)`.

| Condition | Aliases | True when |
| --- | --- | --- |
| `prefix` | | The prefix (`Ctrl-a`) is active |
| `mark` | `mark_pending` | A [mark](marks.md) waits for its letter |
| `line` / `term` | `linemode` / `terminal` | Line / terminal mode |
| `copy` | `copymode` | Copy mode |
| `copy_raw` | `raw_cursor` | The copy cursor is in the raw side panel |
| `search` | | The search bar is open |
| `overlay` | `popup` | A popup is open |
| `focused` | | The window has the desktop's focus |
| `borders` | `border` | The borders are drawn: on, and the window not under `hide_borders_below` |
| `mouse` | | Mouse support is on |
| `rec` | `logging` | A recording runs |
| `session` | `backup` | The session backup runs |
| `line_settings` | `serial` | The link has line settings: a serial port or an RFC 2217 link, not a raw or telnet TCP link whose bridge sets them |
| `device` | `picked` | A device is picked, or a replay plays: not the `no device` wait of a start without one |
| `add_cr` / `add_lf` | | Add CR / add LF is on |
| `app_cursor` | `decckm` | Terminal mode, and the remote turned on the application cursor keys (`APP`) |
| `sending` | `send_file` | A file is being sent (`send-file`, `upload`) |
| `armed` | `trigger` | A trigger is armed |
| `mashing` | `mash` | `mash` is running |
| `replaying` | `replay` | A replay takes the link's place, ended or not |
| `replaced` | `live_behind` | That replay holds a live link's place, which `toggle-attach` (the default bar's `« live`) goes back to |
| `plot` | `plotting` | A [plot](plots.md) is shown |
| `frozen` | `plot_frozen` | The plot's chart is frozen |
| `profiles` | `profile` | The link has profiles |
| `device_title` | `title` | The device set a window title |
| `device_icon_name` | `icon_name` | The device set an icon name |
| `clients` | `client` | An [API](api.md) client is connected: a script, `maxicom cli`, an agent through `maxicom mcp` |
| `client_active` | | A client is at work: one of its commands runs (a `sleep`, a `send`, a `wait-for`, a command you're asked about), or it ran one, asked for a value or subscribed in the last second |
| `is_live` | `live`, `is_bottom`, `bottom`, `bot` | Following the live output |
| `is_top` | `top` | Scrolled to the top |
| `is_scrolled` | `scrolled`, `paused` | Scrolled up into the history |
| `scroll_up` / `scroll_down` | `can_scroll_up` / `can_scroll_down` | History above / below the view |
| `has_scroll` | | The history is taller than the view |
| `panned` | `pan`, `panning` | The view is panned |
| `pan_left` / `pan_right` | `can_pan_left` / `can_pan_right` | It can pan left / right |
| `pan_alert` | `pan_right_alert` | Unread content to the right |
| `wide` | `pannable` | The content is wider than the view |
| `new_data` | `unread`, `missed` | Data arrived while scrolled up |

## Styles

A block's style is one or more of the items below, separated by spaces:
`[{baud}](primary bold prio=2)`. In a condition, a branch with several items
is grouped in parentheses: `[REC](rec?(fg=warn bold):hide)`.

### Colors

A color alone sets the text color: `[{baud}](primary)`. With `fg=<color>`
and `bg=<color>` you set either one; `fg=none` and `bg=none` clear them.

| Colors | From |
| --- | --- |
| `main` (or `primary`), `secondary`, `ternary`, `text`, `muted`, `warn` (`warning`), `good` (`ok`, `success`), `unselected`, `api` | The theme's [palette](theme.md#palette) |
| `selection`, `selection_raw` | The background of `[ui.selection]` / `[ui.selection_raw]`, which the default mode badge takes in copy mode |
| `search` | The background of `[search.search_indicator]`, which the default mode badge takes while you type a search |
| `match`, `match_active` | The search highlights |
| `border` | The frame's color, for separators that blend into it |
| `bar` | The bar's background |
| `link` | The current link's color, as in the session browser: its [saved color](saved-links.md#its-color), or one of `[palette] links`: `[{port}](link)` |
| `black`, `red`, `green`, `yellow`, `blue`, `magenta`, `cyan`, `gray`, `darkgray`, `white` | Named colors |
| `#RRGGBB` | An exact color |

### Modifiers

`bold`, `dim`, `italic`, `underlined` (`underline`), `reversed` (`reverse`),
`crossed`, `slow_blink` (`sblink`), `rapid_blink` (`rblink`), and `reset`
(`default`).

`hide` (`hidden`, `none`) leaves the block out.

### Sweep

`sweep=<color>` draws the block on the bar's background and moves a cell of
that color from one end of the block to the other and back, slowing down as
it reaches each end, the cells it just left fading behind it, every cell
keeping 8% of the color at least. The text is in the bar's background color
on the bright cells and in the sweep's color on the others, so it reads all the
way. The sweep takes over the block's other colors: the default mode badge
sweeps in the palette's `api` color while an [API](api.md) client is at
work (`client_active`), over the prefix and copy mode colors too, so you see a
script or an agent at work at a glance; the badge's text still says `COPY`,
`SRCH` or `MARK`.

It takes any color above; the trail fades only when the color and the
bar's background are both `#RRGGBB`, else the head and the cell behind it
show and the rest stays plain.

The bar is drawn again 25 times a second only while a block sweeps.
`animations = false` in [`[ui]`](settings.md#ui) stops every sweep.

### Mouse

- `click=<action>` runs a keymap action when the block is clicked, for
  example `help`, `settings`, `quit` or `record`.
- `hover=<style>` styles the block while the mouse is over it, for example
  `hover=(bg=main fg=black)`. `hover=none` turns it off.

Blocks without `hover=` take `hover` from `[ui.status_bar]` (default
`"reversed"`, `"none"` for no hover).

`click=` and `hover=` aren't part of the style: they stay the same in both
branches of a condition.

The hover covers the whole block, spaces included. Put a block's spacing in
a block of its own with the same condition, as the default bar does, so the
hover takes the text only:

```text
[● REC](rec?(fg=warn bold):hide click=record)[ ](rec?muted:hide)
```

## When it doesn't fit

Give a block `prio=N` to say how important it is, `1` being the most
important. When the bar is too narrow, it tries, in order:

1. the compact forms: `{port}` as `ttyUSB0` (a saved link keeps its name),
   byte counts as `1.2K`, the pan as `◀3`, `{trigger_names}` and
   `{profiles}` as the first name and how many more;
2. dropping the blocks with the highest `prio`, then the next highest, and
   so on;
3. dropping the center part;
4. cutting the right part from its left.

Blocks without `prio=`, and plain text, always stay.

Blocks with the same `prio` go together, so give a separator the same
`prio` as the block it goes with.

## Clicks

### Default clicks

A block without `click=` runs what its first variable implies:

| Variable | A click |
| --- | --- |
| `{mode}` | Switch between LINE and TERM |
| `{baud}`, `{framing}` | Open the link settings (`{port}` does nothing) |
| `{copy_side}` | Switch the copy cursor's panel |
| `{pan_left}`, `{pan_right}` | Pan left / right |
| `{pan_offset}`, `{pan_max}` | Back to the left edge |
| `{send_file}`, `{send_percent}`, `{send_rate}`, `{send_eta}` | Stop sending the file |
| `{plot}` | Freeze / unfreeze the plot |
| `{clients}` | Open the [API clients](api.md#the-clients-popup) |
| `{scroll_pos}`, `{scroll_pos_up}`, `{scroll_percent}`, `{scroll_offset}` | Back to the live output |

A variable in plain text, outside `[...]`, is clickable on its own.

### Scroll and pan blocks

`click=` can run these scroll and pan actions: `scroll-up`, `scroll-down`,
`page-up`, `page-down`, `scroll-to-top`, `scroll-to-bottom`, `pan-left`,
`pan-right`, `pan-home` (back to the left edge) and `pan-end` (to the line
end).

- They only move the view. In copy mode, the copy cursor stays where it is.
- The step actions (`scroll-up`, `scroll-down`, `page-up`, `page-down`,
  `pan-left`, `pan-right`) repeat while you hold the button on their block,
  until the pointer leaves it.
- The mouse wheel over a block that pans pans the history.

A custom scroll block:

```text
[▲](click=page-up)[{scroll_percent:>3}%](muted)[▼](click=page-down)
```

### The history box's indicators

They react to clicks too:

- the bottom border's `◀ (n)` and `(n) ▶` pan;
- the title's `SCROLL +n` goes back to the live output;
- the title's `PAN +n` goes back to the left edge.

## Layout

`layout` in `[ui.status_bar]` sets where the bar is drawn:

| Layout | Where |
| --- | --- |
| `line` | A row of its own, plain text on the UI background |
| `band` | A row filled with the `status_bar` background |
| `border` (default) | In the bottom border of the last box: the input box in line mode, the history in terminal mode (a search bar then takes a row above it) |
| `box` | In a box of its own, 3 rows high |

`border` and `box` need borders; without them, they fall back to `line`.
With borders on, `line` and `band` are inset by one column on each side.

## Time format

`time_format` (default `"%H:%M:%S"`) is the strftime format of `{time}`.
