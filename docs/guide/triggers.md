# Triggers

A trigger runs a command line as soon as a given text comes in. Use one to
stop U-Boot's autoboot with a space when it prints
`Hit any key to stop autoboot`, or to answer a login prompt with a user
name.

## The file

Triggers live in `triggers.toml`, one table per trigger, named by its table.
The default file has these three, disarmed:

```toml
[u-boot]
match = "Hit any key to stop autoboot"
run = "send ' '"

[login]
match = "login: "
run = 'send root\r'
rearm = true

[panic]
match = "Kernel panic"
run = 'notify error "the board panicked"'
rearm = true
silent = true
```

| Field | Means |
| --- | --- |
| `match` | The text to wait for. It takes the escapes of the command line: `'\x1b[7mBoot menu'`. |
| `run` | The [command line](command-line.md) to run. It runs beside your own lines, not behind them, see [Waiting and stopping](command-line.md#waiting-and-stopping) |
| `rearm` | `true` keeps the trigger armed after it fires |
| `armed` | `true` arms it at startup |
| `silent` | `true` fires it without its notice, see [Raising a notification](#raising-a-notification) |
| `mark` | A [mark](marks.md) letter, `a` to `z`, put on the line the text came in on, see [Marking the line](#marking-the-line) |

`triggers_path` in `config.toml` points to another file.

`run` can't hold a command that needs you there: one that opens a popup or a
mode (`settings`, `record`, `search`, copy mode...), or `mark` and
`jump-mark` without their letter, which would take your next key. It stops
the trigger's line with an error saying so. `marks`, `triggers`,
`notifications`, `clients`, `profiles`, `help`, `sessions` and
`directory` are fine: they open no popup there,
see
[Popups that answer](command-line.md#popups-that-answer).

### Raising a notification

`run` can also just tell you, with `notify`, without sending anything to the
device. The default file's `panic` trigger does, each time with `rearm`:

```toml
[panic]
match = "Kernel panic"
run = 'notify error "the board panicked"'
rearm = true
silent = true
```

`silent = true` leaves the trigger's own notice out, so the error is the only
notification. Arm it with `Ctrl-a T`, `trigger on panic`, or `armed = true`.

### Marking the line

`mark = "c"` puts mark `c` on the line the text came in on, so you can go
back to it later: `Ctrl-a '` then `c`, or `jump-mark c`. Each time the trigger
fires, the mark moves to the new line, so with `rearm` it's always the last
one.

```toml
[panic]
match = "Kernel panic"
run = 'notify error "the board panicked"'
mark = "c"
rearm = true
silent = true
```

The mark goes on the line where the text ends, even when more lines came in
the same read. A line still arriving gets it too: the
[marks popup](marks.md#the-marks-popup) lists it once the line is complete.
Both views get the mark when both receive the data, so it's there in line
mode and in terminal mode.

Running `mark c` from `run` isn't the same: it marks where the `mark`
command does, the last complete line, which may already be a later one.

## How matching works

`match` is searched in the received bytes as they arrive, not in whole
lines. This matters for U-Boot, which redraws its countdown on the same
line. A match still works when the text is split across two reads.

Only live bytes fire a trigger: never a replay, a restored session, or what
came in while the restore question was open.

## Armed and disarmed

A trigger fires only while it's armed, and only once: it disarms right
after, so the next boot goes on normally. `rearm = true` keeps it armed.

Triggers start disarmed unless they have `armed = true`.

When one fires, a notice says so, `Trigger u-boot: send ' '`, unless it has
`silent = true`.

## Counting

Each trigger counts how many times it fired, silent ones too. The
[trigger browser](#the-trigger-browser) shows the count at the end of its
row, and on the side as `Fired`.

The counts keep going when the link reconnects, on an attach, and when the
file or a profile is loaded again. They start again from zero when you
switch to another device. `trigger reset` sets them back to zero, or
`trigger reset <name>` one of them.

## The trigger browser

`Ctrl-a T` (or Triggers in the right-click menu) lists the triggers with
their state, `◎` armed and `○` disarmed, and how many times each fired. The
selected trigger's rule shows on the side, with its mark, its count and
where it comes from.

![The trigger browser: login armed, the selected u-boot rule on the side](images/triggers.png)

On top of the [popup keys](popups.md):

| Key | Does |
| --- | --- |
| Enter, Tab, Space, a click | Toggle the selected trigger |
| `l`, Right | Arm it |
| `h`, Left | Disarm it |
| `a` | Toggle them all: armed when none is, else all disarmed |
| `c` | Copy the file's path |

## Other ways to arm them

| Key or command | Does |
| --- | --- |
| `Ctrl-a U` | Toggles `u-boot` |
| `toggle-triggers` | Toggles them all (no key by default) |
| `trigger on\|off\|toggle [name]` | Arms, disarms or toggles all, or the one named |
| `trigger reset [name]` | Sets the counts back to zero, or the one named's |
| `trigger add <name> <match> <run> [options]` | Adds a trigger until you quit, see [Adding triggers at runtime](#adding-triggers-at-runtime) |
| `trigger remove <name>` | Removes an added trigger |

Since `trigger` is a command, one key can arm a trigger and reset the board:

```text
trigger on u-boot; dtr off; rts on; rts off
```

## Adding triggers at runtime

`trigger add` makes a trigger without touching `triggers.toml`. A test or a
program connected through the [API](api.md) or [MCP](mcp.md) can set up the
triggers it needs this way, even over SSH or from another user's maxicom:

```text
trigger add reset "resetting ..." 'notify info "board reset"' rearm silent mark=c
```

It takes a name, the text to match and the command line to run, then any of
these options:

| Option | Means |
| --- | --- |
| `rearm` | Stays armed after it fires, as `rearm = true` |
| `silent` | Fires without its notice, as `silent = true` |
| `mark=<letter>` | Puts that [mark](marks.md) on the line matched, as `mark = "c"` |
| `disarmed` | Starts disarmed: an added trigger is armed by default |

Put the command line in single quotes: they keep its own double quotes and
its `;` as they are. The match takes the command line's escapes in double
quotes, `"\x1b[7mBoot menu"`, and none in single quotes.

The rule is checked like one of the file, and an error says what's wrong
with it. A name taken by a trigger of the file or of a profile is refused.
Adding a name you added before replaces that trigger, its count starting
again.

An added trigger lasts until you quit. It is never written to a file, and it
stays through a reload of the config or a profile change, even when the file
gets a trigger of the same name: the added one wins. A program's triggers
stay when it disconnects too.

`trigger remove <name>` takes an added trigger away. A trigger of the file
can't be removed: `trigger off <name>` disarms it.

In the [trigger browser](#the-trigger-browser), `From` says where each one
comes from: the file or a profile, `trigger add`, or the program that added
it, in the API's color. The `triggers` value gives it as `from`: `config`,
`user` or `client`, a program's name in `client`.

### What a program may add

An added trigger runs its command line later, on its own. So a program
needs the access its line needs: a trigger that sends to the device needs
`device`, one that only calls `notify` needs `control`. See
[Permissions](api.md#permissions). Removing one needs `control`.

## In the status bar

`◎ 2` shows while two triggers are armed; a click opens the browser.

In your own [status bar](status-bar.md) template:

- `{trigger_count}` is how many are armed;
- `{trigger_names}` their names (the first one and how many more when the
  bar is short);
- `armed` is the condition.

## Errors and reloads

A rule that doesn't parse (an empty `match`, an unknown command, a misspelt
field) stops the file from loading, naming the rule. On a reload, the
running triggers stay.

A successful reload applies the file, but a trigger you armed or disarmed
while maxicom runs stays so, unless you changed its `armed` line in the
file: then the file wins. Its count and its last fire stay too. A profile
change keeps them the same way. The triggers added with `trigger add` stay
as they are.
