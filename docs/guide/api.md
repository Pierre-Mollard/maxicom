# API

maxicom can be driven by other programs: a script that waits for a boot
prompt and answers it, a test bench that reads what the board printed, an AI
tool that sends a command and reads the reply. They connect to a local
socket and exchange JSON messages with the maxicom you see on screen.

The API uses the same commands as the [command line](command-line.md). A
program reads the state with the getters (`status`, `raw-since`,
`history-since`...), and runs commands the way you type them on the command
line. There is no second command set to learn. AI agents reach it through
`maxicom mcp`, see [AI agents (MCP)](mcp.md).

## Turning it on

The API is off by default. Turn it on in `config.toml`, then reload the
config (`Ctrl-a r`) or start maxicom again:

```toml
[api]
enabled = true
```

What a program may do once connected is up to you: see
[Permissions](#permissions) below and the
[`[api]` settings](settings.md#api).

## Where it listens

Each maxicom listens on its own socket, named after its process id:

| System | Socket |
| --- | --- |
| Linux | `$XDG_RUNTIME_DIR/maxicom/maxicom-<pid>.sock` |
| Linux without `$XDG_RUNTIME_DIR`, macOS | `maxicom-<uid>/maxicom-<pid>.sock` in the temporary folder (`/tmp`, or `$TMPDIR` on macOS) |
| Windows | The named pipe `\\.\pipe\maxicom-<pid>` |

Only your user can connect. On Linux and macOS the folder belongs to you and
nobody else can enter it; maxicom refuses to use a folder another user owns
or can write to. On Windows the pipe lets only your account in, and the
other way round, `maxicom cli` and `maxicom mcp` only talk to a pipe that a
process of your account serves: another user's pipe named like maxicom's is
left out.

To find the maxicoms running, run `maxicom cli list`, or list the socket
folder (or the pipes whose name starts with `maxicom-` on Windows). A socket
file left by a maxicom that was killed refuses the connection, and the next
maxicom to start removes it.

A program on another computer reaches the API through SSH; maxicom never
opens a network port. See [From another computer](#from-another-computer).

## From the shell: maxicom cli

`maxicom cli` drives a running maxicom from another terminal, a script or an
AI tool, one action per call, the way `tmux` commands do. It connects,
sends its request, prints the reply and exits with a code that says how it
went.

Flashing a board while maxicom keeps its screen:

```sh
maxicom cli detach && idf.py flash; maxicom cli attach
```

`detach` and `attach` reach the device, so they need `device = "on"` in
`[api]`, see [Permissions](#permissions). The
[`esp32-flash.sh`](extras.md#flashing-an-esp32) script does the same and
resets the board after, to copy and adapt, and
[`with-port.sh`](extras.md#lending-the-port-to-a-command) does it around any
command.

### Running a command line

Anything after `maxicom cli` that isn't one of its own actions is a command
line, run as you would type it on maxicom's
[command line](command-line.md):

```sh
maxicom cli status
maxicom cli get baud
maxicom cli 'send "reboot\r"; wait-for-ms 5000 login:'
```

The call waits for the line to end: a `sleep`, a `wait-for` or an `attach`
hold it. Then it prints what the commands said and the getters' values, as
the query popup shows them. With several getters, each value comes under
the getter as it ran, like `get local-echo`.

Ctrl-C while it waits closes the connection, and maxicom cancels the job.
To start a long line and go on, put the call in the background with the
shell's `&`.

### Quotes and several commands

Two readers go through what you type: your shell first, then maxicom's
command line. The shell splits the words and takes its own quotes off, and
an unquoted `;` ends the shell's command, not maxicom's:

```sh
maxicom cli get local-echo; get timestamps
```

Here maxicom only runs `get local-echo`. Then the shell runs a program
named `get` of its own, which most likely doesn't exist. `&`, `|`, `>` and
`#` are the shell's in the same way.

The simplest way to avoid surprises is the whole line in single quotes. The
shell then hands it over in one piece, and maxicom reads it exactly as you
would type it on its command line, `;`, double quotes and escapes included:

```sh
maxicom cli 'get local-echo; get timestamps'
maxicom cli 'send "reboot\r"; wait-for-ms 5000 login:'
```

Without the quotes, maxicom gets the words the shell split. It keeps each
one whole, even with a space in it, so a text quoted for the shell stays
one argument. A `;` separates two commands only when it is a word of its
own, quoted for the shell as `';'` or `\;`:

| You type | maxicom runs |
| --- | --- |
| `maxicom cli 'get local-echo; get timestamps'` | `get local-echo`, then `get timestamps` |
| `maxicom cli get local-echo ';' get timestamps` | The same two commands |
| `maxicom cli get local-echo; get timestamps` | `get local-echo` only: the shell runs `get timestamps` itself |
| `maxicom cli get local-echo\; get timestamps` | `get` with `local-echo;`, `get` and `timestamps`: refused, a `;` stuck to a word stays in it |
| `maxicom cli notify info "hello world"` | `notify info` with the text `hello world` |
| `maxicom cli notify info hello world` | `notify info` with `hello` and `world`: refused, too many arguments |
| `maxicom cli send 'reboot\r'` | `send` with `reboot` and a carriage return: the escape is maxicom's |

`--json` prints the reply as the API gives it, the `result` of
[`run`](protocol.md#run) or its `error`, on one line.

`-q` (or `--quiet`) leaves out what the commands say, such as `Narration
shown`, so a script's own output stays clean. The values you ask for, the
errors and the [exit codes](#exit-codes) stay. It changes nothing with
`--json`:

```sh
maxicom cli -q narrate "flashing"    # prints nothing
maxicom cli -q get baud              # prints 115200
```

### Choosing the maxicom

With one maxicom running, `maxicom cli` talks to it. With several, name one
with `--instance`, by its process id, its saved link's name or its address:

```sh
maxicom cli --instance board status
maxicom cli --instance /dev/ttyUSB1 status
maxicom cli --instance 48213 status
```

The options come before the action. `maxicom cli list` shows the maxicoms
running:

```text
  PID  LINK                  SINCE
48213  board (/dev/ttyUSB0)  2026-11-27 17:25:32
48377  tcp://10.0.0.7:4000   2026-11-27 18:02:10
```

A maxicom that takes the connection but doesn't answer within a second is
listed as `not answering`. With `--json`, `list` prints the `hello` of each
one in a JSON array, its socket's path in `location`.

`--socket <path>` skips the search and reaches the maxicom listening at that
path, the [bench as a local socket](#the-bench-as-a-local-socket) for example. The
`MAXICOM_SOCKET` variable does the same for every call. With neither,
`maxicom cli` looks for the maxicoms running on this computer, as above.

### Who calls

Each call is a connection of its own, but maxicom shows the calls you make
from one terminal as one client, named after it: `'maxicom-cli' (pts/10)`.
The scripts you run in that terminal are part of it. Calls made from no
terminal, by an agent, a cron job or SSH with a command, are all
`(no terminal)`.

`--caller <name>` gives another name, and so does the `MAXICOM_CALLER`
variable, for every call of a script:

```sh
export MAXICOM_CALLER=flash
maxicom cli detach && idf.py flash; maxicom cli attach
```

What a script says with [`narrate`](#narration) and
[`busy on`](#working-on-the-board) stays from one call to the next, until
it ends it or makes no call for `client_idle`. A script can clear it all when it
stops, whatever the reason:

```sh
trap 'maxicom cli drop' EXIT
maxicom cli narrate "erasing"
idf.py erase-flash
maxicom cli narrate "flashing"
idf.py flash
```

`maxicom cli drop` ends the caller's busy state and narration at once, and its next
call is said connected again. With `--caller <name>`, it drops that one, from
any terminal. It doesn't stop the caller's calls still running.

On Linux the name is the terminal's, or `shell` and a number for one that
isn't a pty, as on macOS. On Windows, every call without a name is
`(shared)`.

### Following the events

`maxicom cli events` prints the [events](protocol.md#events) as they
happen, one JSON object per line, until maxicom quits or you stop it. Name
kinds to get only those:

```sh
maxicom cli events link-lost link-opened | while read -r event; do
    notify-send "board" "$event"
done
```

When the program reading it stops, like `head`, `events` ends quietly.

### Reading the bytes received

`maxicom cli rx` writes the bytes received as they came, from the oldest
still kept. It ends by saying on stderr the offset to start from next time,
so a script can poll without getting a byte twice (`-q` leaves that out):

```sh
maxicom cli rx --since 1024
```

| Option | Does |
| --- | --- |
| `--since <offset>` | Starts from this offset. Bytes already gone are said on stderr |
| `--follow` | Then writes the new bytes as they come, until maxicom quits |
| `--hex` | Writes a hex dump, each line starting with its offset |

With `--json`, each page is printed as [`raw-since`](protocol.md#pages)
gives it, its `start` and `newest` offsets included.

### Exit codes

| Code | Means |
| --- | --- |
| 0 | Done |
| 1 | A command failed, a `wait-for` that timed out included |
| 2 | The call doesn't parse, or names an event kind that doesn't exist |
| 3 | No maxicom to talk to: none running, none matching `--instance`, or several |
| 4 | Refused by the levels in `[api]`, or by you in the ask popup |
| 5 | The job was cancelled in maxicom: your `cancel`, `disconnect-clients` |
| 6 | maxicom quit before the end of the call |

Ctrl-C gives the shell's usual 130.

## From another computer

maxicom can run on a bench, the computer the board is plugged into, and be
driven from your own computer. SSH carries everything: it logs you in and
encrypts the traffic, and maxicom never opens a network port. maxicom
doesn't start SSH either: you run `ssh`, and maxicom on the bench serves
what comes through it.

On the bench, the API must be on in its own `config.toml`, and its
[permissions](#permissions) are the ones that count: a command sent from
your computer is a program's command to the bench's maxicom, with the
bench's `read`, `control` and `device` levels.

There are two ways in: `maxicom cli` for you, one action at a time, and
`maxicom api` for programs that keep a session open. With nobody at the
bench's screen, run maxicom there with `--headless`: see
[Headless](headless.md).

### The CLI over SSH

Every `maxicom cli` call stands on its own, so ssh can run it on the bench
and bring back what it prints and its exit code:

```sh
ssh bench maxicom cli status
ssh bench maxicom cli rx --follow > boot.log
```

Mind the quotes. ssh joins its arguments with spaces and hands them to the
bench's shell, which reads them once more. A line in single quotes on your
side reaches the bench without them, and a `;` in it ends the bench's shell
command:

```sh
ssh bench maxicom cli 'get baud; status'      # the bench runs `status` itself
ssh bench "maxicom cli 'get baud; status'"    # one more pair of quotes: works
```

A small shell function on your computer does that quoting for you, so the
rules of [Quotes and several commands](#quotes-and-several-commands) stay
the same as on the bench (or skip the bench's shell altogether with
[a local socket](#the-bench-as-a-local-socket)):

```sh
# bash, in ~/.bashrc
bench() { ssh bench maxicom cli "$(printf '%q ' "$@")"; }
# zsh, in ~/.zshrc
bench() { ssh bench maxicom cli "${(q)@}"; }
```

```sh
bench status
bench 'send "reboot\r"; wait-for-ms 5000 login:'
bench rx --follow > boot.log
```

Each call opens its own SSH connection, a fraction of a second. SSH can
keep one open and share it between the calls, which then come back at
once. In `~/.ssh/config` on your computer:

```text
Host bench
    ControlMaster auto
    ControlPath ~/.ssh/cm-%C
    ControlPersist 10m
```

The first call opens the connection and leaves a socket at `ControlPath`;
the next ones go through it without logging in again, and it stays open 10
minutes after the last one. ssh replaces `%C` with a hash of the user, the
host and the port, so each destination gets a socket of its own, with a
short name: a socket path can't be longer than about 100 characters.
`ssh -O exit bench` closes a shared connection that hangs.

### Programs over SSH: maxicom api

`maxicom api` is for a program: a Python script, an AI tool's MCP server.
It finds the maxicom on the bench the way `maxicom cli` does (`--instance`
and `--socket` included), then passes bytes both ways: what the program
writes on its stdin goes to maxicom, maxicom's replies and notifications
come out on its stdout. The program starts it through ssh:

```sh
ssh bench maxicom api
```

What goes through is the API itself: [JSON-RPC messages](protocol.md), one
per line, which the program writes and reads. `maxicom api` doesn't read
them, so they must be valid requests, as on the socket.

It is one session, like one connection to the socket. Closing its stdin
ends it, and maxicom cancels the jobs the session started, as it does for a
program that disconnects. A request piped in with `echo` is cancelled at
once for that reason: to run one command, use `maxicom cli`.

| Exit code | Means |
| --- | --- |
| 0 | stdin closed, or the program reading stdout went away |
| 3 | No maxicom to reach, as for `maxicom cli` |
| 6 | maxicom quit |

The [Python client](#a-python-client) starts it for you with
`Client.command(["ssh", "bench", "maxicom", "api"])`.

### The CLI and programs together

The CLI calls and the programs' sessions all reach the same maxicom, each
as a program of its own. A script can keep a session open and follow the
events, while you send commands with `bench ...` from another terminal.
The session sees your calls' actions in its events, each with its cause,
and every connection's jobs run side by side with the bench user's own, as
[run](protocol.md#run) describes.

What belongs to a connection stays with it. A `cancel` stops only the jobs
of the call or the session it comes from. With `ask`, the bench's maxicom
asks about each CLI call on its own, as each is a new connection, while a
session's "always" lasts until it closes. To script the bench with nobody
at its screen, set the levels to `on` there: a question nobody answers is
refused after `ask_timeout`. A [headless](headless.md) maxicom treats `ask`
as `off`.

### The bench as a local socket

With a socket on your computer that leads to the bench, `maxicom cli` and
programs reach the bench's maxicom as if it ran here: `--socket` or
`MAXICOM_SOCKET` point them to it. [socat](http://www.dest-unreach.org/socat/)
makes one, starting `ssh bench maxicom api` for each connection:

```sh
socat UNIX-LISTEN:/tmp/bench.sock,fork EXEC:'ssh bench maxicom api' &
export MAXICOM_SOCKET=/tmp/bench.sock

maxicom cli status
maxicom cli 'get baud; status'
maxicom cli rx --follow > boot.log
```

Each call gets its own SSH session and its own `maxicom api` on the bench,
so it behaves as it does on the bench itself:

- The line travels inside the API's messages, so the bench's shell never
  reads it: the [quotes](#quotes-and-several-commands) work as for a local
  call, with no function to quote them again.
- `maxicom api` finds the bench's maxicom anew on each call: when maxicom
  starts again there, the socket still leads to it.
- Ctrl-C, `cancel` and the ask popup apply to that call alone.
- With the [shared connection](#the-cli-over-ssh) in `~/.ssh/config`, the
  calls don't log in again and come back at once.

socat is in most Linux distributions and in Homebrew; the socket needs a
Linux or macOS computer on your side, while the bench can be any. Stopping
socat (`kill %1`, or closing its terminal) takes the socket away.

ssh can also forward the bench's socket file itself, with no socat, on a
Linux or macOS bench:

```sh
sock=$(ssh bench maxicom cli --json list | jq -r '.[0].location')
ssh -fN -o StreamLocalBindUnlink=yes -L /tmp/bench.sock:"$sock" bench
```

That path holds the bench maxicom's process id, so this forward has to be
made again each time maxicom starts again there.

## The protocol

The messages are [JSON-RPC 2.0](https://www.jsonrpc.org/specification),
one per line: each is a JSON object on a single line, ended by a newline. A
program sends requests, each with a `method`, its `params` given by name and
an `id`; maxicom replies with the same `id`, and a `result` or an `error`:

```json
{"jsonrpc":"2.0","id":1,"method":"query","params":{"command":"get local-echo"}}
{"jsonrpc":"2.0","id":1,"result":false}
```

| Method | Does |
| --- | --- |
| `hello` | Says who this maxicom is, and what the program may do |
| `query` | Runs one getter and gives its value at once |
| `run` | Runs a command line as a job, and replies when the job ends |
| `send` | Sends raw bytes, given in base64 |
| `cancel` | Stops this connection's jobs |
| `subscribe` | Asks for notifications: events, bytes received and sent, new lines and rows |
| `unsubscribe` | Stops some notifications, or all |

[API protocol](protocol.md) specifies it all: the framing, every method
with its params and its result, the notifications, every event kind with
its fields, the values, the errors and the limits.

## In the TUI

While programs use the API, the screen shows what they do, so a script or
an agent never acts on your session behind your back. Everything they light
up is in the theme's [`api`](theme.md#palette) color, purple by default.

| You see | When |
| --- | --- |
| A notification with a purple border, `API client 'py' connected` | A program sends its first request after `hello` |
| `API 2` at the right end of the [status bar](status-bar.md) | Programs are connected, bold while one acts or reads |
| The mode badge sweeping, comets running around the history's box and the prompt's | A program is at work: its command runs, it ran one or read in the last second, or it said it is busy |
| A purple popup at the top of the view, starting with the program's name | The program narrates what it is doing |
| A notification in the program's box | It notified you, or said it is done and how it ended |
| A purple mark letter | A program set the mark |

### Connecting and leaving

A program shows up with its first request after `hello`, under the name
that `hello` gave, so a program that only checks maxicom is running shows
nothing. Each name has its notification box. `maxicom cli` connects for each
call, so it is said connected once per [caller](#who-calls), not for each
call, and leaving isn't said. A caller that made no call for `client_idle` in
[`[api]`](settings.md#api), ten minutes by default, is said again.

A program leaving while its box still shows adds nothing, whether the box
says it connected or shows something the program told you; one leaving
later, an agent's session for example, says `disconnected` in its box. A
`notify` from a program goes in its box too. Both go to
the [notification history](notifications.md#reading-them-again).

### At work

The status bar's `API 2` counts the programs connected and takes no room
while there are none. Its conditions are yours to use in your own bar:
`clients` and `client_active`, see [Conditions](status-bar.md#conditions).

While a program is at work, everything moves together: its command runs (a
`send`, a `sleep`, a `wait-for`, a command you're asked about), or it ran
one, asked for a value or subscribed in the last second. The mode badge
[sweeps](status-bar.md#sweep), over the prefix and copy mode colors too.
The history's box, or the terminal's box in terminal mode, turns the `api`
color, slowly brightening and dimming, with a bright comet on each side
swinging from corner to corner, over its title and scrollbar, in step with
the badge's sweep; in line mode the prompt's box below
it too. The boxes need the borders on.

The animations draw the screen 25 times a second while they show, and not
at all otherwise. `animations = false` in [`[ui]`](settings.md#ui) turns
them off; the `API 2` block and the colors stay.

### Working on the board

An agent works in bursts: a call, some seconds of thinking, the next call.
Between two calls the animations would stop, and you couldn't tell an agent
halfway through a test from one that is done. So a program can say it is
busy for as long as it is:

| Command | Does |
| --- | --- |
| `busy on` | Keeps the animations going between the program's calls |
| `busy off` | Says it is done: the animations stop with its last call |
| `busy off [level] <outcome>` | Says it is done and says how it went, in the program's notification box: `busy off warn "2/3 panics recovered"` |

The outcome's level is `info` when the first word isn't one of `info`,
`success`, `warn` or `error`. It stays in the program's box after it
leaves, and in the [notification history](notifications.md#reading-them-again).

maxicom ends this on its own when the program disconnects (a
`maxicom cli` call that ends [doesn't count](#who-calls)), or
when it makes no call for `client_idle` in [`[api]`](settings.md#api), ten
minutes by default, so a crashed agent doesn't stay shown busy. Its box
says so. The clients popup shows `busy` on the program's row, and
`query clients` gives `busy` for each one.

A busy program changes nothing else: you can type, send and run commands
as usual. To stop an agent, stop it where it runs (Esc in Claude Code), or
drop it with `d` in the clients popup.

### Narration

A program can also tell you what it is doing, in a few words:

| Command | Does |
| --- | --- |
| `narrate <text>` | Shows the text in a popup at the top of the view, after the program's name; a new `narrate` replaces it |
| `narrate off` | Takes the popup away |

The popup is centered over the history, or the terminal in terminal mode, on
a soft shade of the `api` color. It takes no key and no click: the view under
it works as usual. Each program narrating has its popup, three at most, one
under the other. The text is one line, 200 characters at most. When it's
longer than the popup, it stays still for 2 seconds, then slides by and comes
round again; with `animations = false` it is cut.

The popup also goes when the program says `busy off`, disconnects (a
`maxicom cli` call that ends [doesn't count](#who-calls)), or makes no call for `client_idle`. `narration_banner = false` in
[`[ui]`](settings.md#ui) hides it; the status bar still shows the program at
work. The clients popup shows the text on the program's row, and
`query clients` gives it as `narration`.

`busy` and `narrate` only need the `read` level: they change nothing but
what you see, and you or a trigger running them get a warning.

### Their marks

A mark a program sets, with `mark a` in a `run`, shows in the `api` color:
its letter, its tick on the scrollbar, the flash of a jump to it. The
[marks popup](marks.md#the-marks-popup) gives the program's name before the
line, and the `marks` value a `client` field. A mark you set again on the
same letter is yours.

### The clients popup

`clients` on the command line, or a click on the status bar's `API n`,
opens the programs connected right now. Its first line gives what every
program may do, from your [`[api]` levels](#permissions). Then one row per
program: its name (from its `hello`, with its caller if any, else `client`
and its connection's number), when it connected, `idle` or the job it runs and what that job
waits for, its last command and when, and what you let it do with Always.

On top of the [popup keys](popups.md), `d` (or Delete, or the Disconnect
button) asks before dropping the selected program: `y` or Enter drops it,
its commands are stopped and its connection closed, and `n` or Esc keeps
it. The others stay connected; `disconnect-clients` drops them all.

A program gets the same list as a value with `query clients`: each one's
`conn`, `name`, `caller`, `since`, `jobs` (`id` and `wait`), `last` and
`last_time`, and `always`.

## Permissions

You decide what programs may do, in the `[api]` section of `config.toml`.
A program can't change these settings: only you do, in that file. Each
command belongs to one of three kinds:

| Level | Covers | Default |
| --- | --- | --- |
| `read` | `query`, `subscribe` and `unsubscribe`: reading the state; `busy` and `narrate`, which only change what you see | `on` |
| `control` | Commands that change maxicom itself: the view, marks, settings, recording | `on` |
| `device` | Commands that reach the device or the link: sending, DTR and RTS, line settings, opening a link, replays, file transfers, triggers and profiles | `off` |

`off` refuses, `on` allows. `control` and `device` also take `ask`: each
command shows you the API popup, with the program's name and the command,
for you to allow it once, allow that program's commands of the same kind
until it disconnects, or refuse it. Each `maxicom cli` call is a connection
of its own, so with `ask` every call asks: to script maxicom, set the level
to `on`. With no answer within `ask_timeout`
(30 seconds by default), the command is refused. See
[Questions](popups.md#questions) for the popup's keys.

`set answer-queries` counts as `device`: with it on, maxicom answers the
device's queries by itself.

`trigger add` counts as what its command line reaches, `control` at least:
the trigger runs that line later on its own, so a trigger that sends needs
`device`. `trigger remove` counts as `control`. See
[Adding triggers at runtime](triggers.md#adding-triggers-at-runtime).

To know which level a command needs, query `commands` with its name: its
`access` says `read`, `control` or `device`. `hello` gives the program its
levels.

A reload applies new levels to the programs already connected.
`disconnect-clients` drops every program at once, and your own `cancel`
stops their jobs too, see
[Waiting and stopping](command-line.md#waiting-and-stopping).

## A Python client

maxicom's repository has a Python client, `examples/python/maxicom.py`, one
file with Python's standard library only. It finds the running maxicoms,
matches replies to requests, follows the bytes and the events as they come,
and waits for a regex in what the device sends:

```python
import maxicom

# or, another computer's: maxicom.Client.command(["ssh", "bench", "maxicom", "api"])
with maxicom.Client.connect() as client:
    client.call("hello", {"client": "bench"})
    client.watch()
    client.send(b"version\r")                   # needs device = "on" or "ask"
    print(client.expect(rb"v\d+\.\d+").group().decode())
```

[Scripting](scripting.md) explains it, with three demo scripts next to it.

`scripts/api_request.py` sends raw lines from a shell, to try things by
hand:

```sh
./scripts/api_request.py --list
./scripts/api_request.py hello
./scripts/api_request.py '{"jsonrpc":"2.0","id":1,"method":"run","params":{"command":"status"}}'
```
