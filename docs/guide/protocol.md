# API protocol

This page is the full specification of the protocol behind maxicom's
[API](api.md): how a program connects, the messages it sends and gets back,
every method, every notification and every error. It is written for someone
building a client. To use the API from the shell or from Python, start
with [API](api.md) and [Scripting](scripting.md), which hide all of this.

## At a glance

| Part | What it is |
| --- | --- |
| Transport | A local socket: a Unix socket file, a named pipe on Windows. `maxicom api` gives the same bytes on its stdin and stdout |
| Encoding | UTF-8 JSON |
| Framing | One message per line, ended by a newline (`\n`) |
| Protocol | [JSON-RPC 2.0](https://www.jsonrpc.org/specification), without batches, with `params` given by name |
| Version | 1, given by `hello` in `api` |
| Directions | The program sends requests; maxicom replies, and sends notifications to the programs that subscribed |

A session looks like this, `→` for what the program sends and `←` for what
maxicom sends:

```text
→ {"jsonrpc":"2.0","id":1,"method":"hello","params":{"client":"bench"}}
← {"jsonrpc":"2.0","id":1,"result":{"api":1,"version":"0.1.5","pid":4242,"link":"tcp://192.168.1.40:4000","name":null,"address":"tcp://192.168.1.40:4000","since":"2026-11-28T22:50:01.416Z","access":{"read":"on","control":"on","device":"on"}}}
→ {"jsonrpc":"2.0","id":2,"method":"subscribe","params":{"events":["rx"]}}
← {"jsonrpc":"2.0","id":2,"result":{"last":1,"oldest":1,"rx":13,"tx":0,"history":1,"rows":0,"events":["rx"]}}
→ {"jsonrpc":"2.0","id":3,"method":"run","params":{"command":"send \"version\\r\"; wait-for-ms 2000 v1."}}
← {"jsonrpc":"2.0","id":3,"result":{"job":0,"notes":["Waiting for 'v1.'","wait-for: 'v1.' came in"],"values":[{"query":"wait-for","command":"wait-for-ms 2000 \"v1.\"","value":"v1."}]}}
← {"jsonrpc":"2.0","method":"rx","params":{"newest":32}}
→ {"jsonrpc":"2.0","id":4,"method":"query","params":{"command":"raw-since 13"}}
← {"jsonrpc":"2.0","id":4,"result":{"oldest":0,"newest":32,"cut":false,"start":13,"bytes":"dmVyc2lvbg0KdjEuNC4yDQo+IA=="}}
```

The program says who it is, starts following the bytes received from
offset 13, sends `version` and waits for the answer, then reads the 19
bytes that came in: `version\r\nv1.4.2\r\n> `.

## Transport

### The socket

Each maxicom with `[api] enabled = true` listens on a socket of its own,
named after its process id. On Linux and macOS it is the socket file
`maxicom-<pid>.sock` in maxicom's socket folder; on Windows, the named pipe
`\\.\pipe\maxicom-<pid>`. [Where it listens](api.md#where-it-listens) gives
the folder on each system.

Only the user running maxicom can connect: the socket folder is theirs
alone, and the pipe lets only their account in. There is no other
authentication, and no network port.

To find the maxicoms running, list the socket folder and connect to each
`maxicom-<pid>.sock`: a file that refuses the connection is a dead
maxicom's, and is left for the next maxicom to remove. On Windows, list the
pipes whose name starts with `maxicom-`.

### Through `maxicom api`

`maxicom api` connects to a maxicom and copies bytes both ways, between the
socket and its own stdin and stdout. A program that runs it, often through
SSH (`ssh bench maxicom api`), speaks the same protocol on its pipes as it
would on the socket, byte for byte. See
[Programs over SSH](api.md#programs-over-ssh-maxicom-api) for its options
and exit codes.

### Connections

Each connection is a session of its own. What a session holds lives as long
as its connection:

| A session holds | Set by |
| --- | --- |
| The program's name | `hello` with `client` |
| What it follows | `subscribe` and `unsubscribe` |
| Its jobs, running or waiting | `run` and `send` |
| What you allowed it until it disconnects | Your "always" in the ask popup |

When the connection closes, from either side, its jobs are cancelled and
the rest is forgotten, except a [caller's](#drop) `busy` and `narrate`. A
program that reconnects starts a new session; it
can get the events it missed with `subscribe` and `since`.

maxicom closes a connection when a line isn't JSON or is too long (see
[Framing](#framing)), when you run `disconnect-clients`, and when it quits.
A program sees the end of its input then.

Two limits keep a program from growing maxicom's memory:

- **A program that stops reading.** maxicom keeps what it has to write to a
  program while the program doesn't read it, up to 64 MiB. Past that, it
  closes the connection and says so in a notification. A program that
  reads, even slowly, never gets near it.
- **64 connections at once.** One more is closed as soon as it comes. A
  program that connects for each request, as `maxicom cli` does, is never
  near it either.

`hello` isn't required: a program can send any request first. It is still
the place to start, to check the version and learn what the levels allow.

## Framing

Each message is one line: a JSON value, then a newline. The program writes
it in one go or in pieces, maxicom reads up to the newline.

| On a line | maxicom |
| --- | --- |
| `\r\n` at the end, or spaces around the JSON | Takes them off |
| Nothing, or only spaces | Skips the line |
| Bytes that aren't UTF-8, or text that isn't JSON | Replies with an error -32700 and closes the connection: the stream is out of step |
| More than 1 MiB without a newline | Replies with an error -32700 and closes the connection |

maxicom writes each of its messages on one line, with no space between the
JSON tokens and a single `\n` at the end. A text in it never holds a raw
newline: JSON writes it `\n`.

## Messages

### Requests

A request is a JSON object:

| Member | Type | Is |
| --- | --- | --- |
| `jsonrpc` | string | Always `"2.0"` |
| `method` | string | The method's name, see [Methods](#methods) |
| `params` | object | The method's parameters, by name. Left out when it takes none |
| `id` | string, number or `null` | Any value of yours: the reply carries it back. Left out for a notification |

Members maxicom doesn't know are ignored, at the top and in `params`.

### Replies

Each request with an `id` gets exactly one reply, with the same `id` and
either a `result` or an `error`:

```json
{"jsonrpc":"2.0","id":7,"result":{"events":["link-lost"]}}
{"jsonrpc":"2.0","id":8,"error":{"code":-32601,"message":"no method 'stats'"}}
```

An error is an object with a `code`, a number (see [Errors](#errors)), and a
`message`, a text meant for people. A `run` whose line stopped part way has
`data` too when the commands before gave something: its `job`, `notes` and
`values`, as its result would. No other error has `data`.

An error about the line itself, when maxicom can't tell which request it
was, has `"id": null`. A request whose `id` is `null` is answered with
`"id": null` too: give each request its own id to tell replies apart.

### Notifications from the program

A request with no `id` is a notification: it gets no reply, not even an
error. Some methods still do their work:

| Method sent as a notification | maxicom |
| --- | --- |
| `hello` | Keeps the `client` name, answers nothing |
| `query`, `subscribe` | Does nothing: they are only there for their reply |
| `run`, `send` | Runs the job; nothing says when it ends |
| `cancel`, `unsubscribe` | Does it |

### Notifications from maxicom

maxicom sends notifications to the sessions that subscribed: the events,
and the news that a stream moved on. A `run` or a `send` with `announce`
gets one more, its job's number. They have a `method` and `params`, and no
`id`:

```json
{"jsonrpc":"2.0","method":"rx","params":{"newest":1199}}
```

See [Notifications](#notifications) for each of them.

### Order

- Match each reply to its request by `id`. Replies don't always come in the
  order of the requests: a `run` or a `send` replies when its job ends, which
  can be much later, and an error about a line itself (not JSON, not a
  request) can come before the replies to the lines sent before it.
- The other requests on one connection are answered in the order they came.
- maxicom handles the requests on each pass of its loop, about every 10 ms.
  In a pass, it replies first, then sends the replies of the jobs that
  ended, then the events, then the streams' notifications.
- The reply to `subscribe` comes before the events it sends again for
  `since`.
- The events come in the order of their `seq`, and each one once.

### Differences from JSON-RPC 2.0

| JSON-RPC 2.0 | maxicom |
| --- | --- |
| Batches: an array of requests | Refused with -32600: one request per line |
| `params` by position (an array) | Refused with -32602 |
| An error's `data` | Only a stopped `run`'s, what ran before |
| A notification gets no reply | The same, even when it fails |
| The transport is left open | Newline-delimited JSON on a local socket |

## Methods

| Method | Does | Level |
| --- | --- | --- |
| [`hello`](#hello) | Says who this maxicom is and what the program may do | None: always answers |
| [`query`](#query) | Runs one getter and gives its value at once | `read` |
| [`run`](#run) | Runs a command line as a job, replies when it ends | Each command's |
| [`send`](#send) | Sends raw bytes to the device | `device` |
| [`cancel`](#cancel) | Stops this session's jobs | None |
| [`drop`](#drop) | Ends the program's `busy` and `narrate` | None |
| [`subscribe`](#subscribe) | Asks for events and streams | `read` |
| [`unsubscribe`](#unsubscribe) | Stops some of them, or all | `read` |

The levels are the ones you set in `[api]`, see
[Permissions](api.md#permissions). A method refused by them gets the error
111. Any other method name gets -32601.

### hello

Says who this maxicom is, and gives the program its levels.

| Param | Type | Required | Is |
| --- | --- | --- | --- |
| `client` | string | no | The program's name: the ask popup and the events it causes show it. A later `hello` replaces it |
| `caller` | string | no | Who makes the calls, for a program that connects for each one, as `maxicom cli` does: the connections with the same `client` and `caller` are shown to you as one |

| Result | Type | Is |
| --- | --- | --- |
| `api` | number | The protocol's version, 1 |
| `version` | string | maxicom's version, like `"0.1.5"` |
| `pid` | number | Its process id |
| `link` | string | The link it uses, as the status bar names it |
| `name` | string or `null` | The saved link's name, `null` when the link isn't saved |
| `address` | string | The link's address: a device, `tcp://host:port`... |
| `since` | string | When this maxicom started, a [time](#times) |
| `access` | object | `read` (`"on"` or `"off"`), `control` and `device` (`"on"`, `"ask"` or `"off"`) |

Errors: -32602 when `client` or `caller` isn't a string.

### query

Runs one getter and gives its value. A query runs at once, outside the job
queue: it never waits and changes nothing.

| Param | Type | Required | Is |
| --- | --- | --- | --- |
| `command` | string | yes | One getter with its arguments, written as on the command line: `"raw-since 1180 4096"` |

The result is the getter's value as JSON, see [Values](#values). The
getters and what each gives are listed in
[Reading the state](command-line.md#reading-the-state). The commands that
open a popup of content for you, `marks`, `triggers`, `notifications` and
`clients`,
give that content as their value.

```json
{"jsonrpc":"2.0","id":2,"method":"query","params":{"command":"get local-echo"}}
{"jsonrpc":"2.0","id":2,"result":false}
```

Errors: -32602 when `command` is missing or not a string; 101 to 106 when
the line doesn't parse; 107 when the getter can't answer (a line mode
getter while the terminal mode isn't fed, for one); 108 for a command of
`[commands]` given arguments; 110 when the line isn't one getter, like
`"status; get local-echo"` or `"set local-echo on"`; 111 when `read` is
off.

### run

Runs a command line as a job of this session, the way the command line
runs what you type, and replies when the job ends.

| Param | Type | Required | Is |
| --- | --- | --- | --- |
| `command` | string | yes | A command line: one command or several separated by `;` |
| `announce` | boolean | no | `true`: a [`job`](#job) notification gives the job's number as soon as it is queued. `false` by default |

The line is parsed first. If it doesn't parse, the reply is an error at
once and nothing runs. Otherwise the job goes into the queue, which runs the
jobs one after the other, the oldest first, yours and the triggers' too.
Several `run` can be in flight on one connection, each with its own `id`.
Each command is held by the level of its kind as it comes up: it runs, it
is refused, or the ask popup shows it to you.

| Result | Type | Is |
| --- | --- | --- |
| `job` | number or `null` | The job's number, for `cancel`. `null` when there was nothing to run |
| `notes` | array of strings | What the commands said, the way they would in a toast |
| `values` | array of objects | Each getter's value in the line, in order |

Each entry of `values` has `query`, the getter's name (`"get"`), `command`,
the getter as it ran (`"get local-echo"`), and `value`, its value. A
`wait-for` is one of them: its value is the text that came in, and so is a
`search-sessions`, with its hits
([Searching the sessions](command-line.md#searching-the-sessions)). A `select`
is one too: its value is the [selection](#the-selection) it made, its
`command` the `select` of the ends it took, past-the-end columns cut.

```json
{"jsonrpc":"2.0","id":3,"method":"run","params":{"command":"set local-echo on; get local-echo"}}
{"jsonrpc":"2.0","id":3,"result":{"job":1,"notes":[],"values":[{"query":"get","command":"get local-echo","value":true}]}}
```

A line with nothing to run, like `" ; "`, replies at once with `"job":
null`. A line starting with `cancel` first cancels this session's jobs,
then runs the rest; when nothing is left, the reply gives `cancel`'s notes
with `"job": null`.

When the job stops before its end, the reply is an error. Its message names
the command and why, and how many commands were left: `"send: device access
is off in [api] (1 more not run)"`. A command of a named command (from
`[commands]`) has that name first: `"board-reset: dtr: a TCP link has no
control lines, its bridge sets them (2 more not run)"`.

When the commands before it gave notes or values, the error's `data` holds
them, as the result would: `{"job": 4, "notes": [...], "values": [...]}`.

| Code | The job stopped because |
| --- | --- |
| 107 | A command failed: the link couldn't do it, a file wasn't there, a `wait-for` timed out |
| 111 | A command was refused by the levels, or needs you at the keyboard (`settings`, `mark` without a letter) |
| 112 | You refused a command in the ask popup, or didn't answer within `ask_timeout` |
| 113 | It was cancelled: by this session's `cancel`, by yours, by `disconnect-clients` |

Errors at once: -32602 when `command` is missing or not a string, or when
`announce` isn't a boolean; 101 to 106 and 108 when the line doesn't parse.

The job's number comes with the reply, once the job ended. To cancel one
job while others of the session run, ask for its number at once with
`announce`, then send `cancel` with it:

```json
{"jsonrpc":"2.0","id":7,"method":"run","params":{"command":"wait-for-ms 60000 OK","announce":true}}
{"jsonrpc":"2.0","method":"job","params":{"id":7,"job":4}}
{"jsonrpc":"2.0","id":8,"method":"cancel","params":{"job":4}}
{"jsonrpc":"2.0","id":8,"result":{"notes":["Cancelled job 4"]}}
{"jsonrpc":"2.0","id":7,"error":{"code":113,"message":"cancelled"}}
```

A job of a program never shows a toast or opens a popup, except `notify`,
which is there for that.

### send

Sends raw bytes to the device, given in base64. It is the same job as a
`run` of a single `send` command: held by the `device` level, queued with
the others, replied to once the bytes are written.

| Param | Type | Required | Is |
| --- | --- | --- | --- |
| `bytes` | string | yes | The bytes, base64 with padding (RFC 4648) |
| `announce` | boolean | no | As for `run` |

The result is `run`'s: `{"job": 3, "notes": [], "values": []}`. Its errors
are `run`'s too, and -32602 when `bytes` is missing or isn't base64.

### cancel

Stops this session's jobs: the one running and the ones waiting, or only
one.

| Param | Type | Required | Is |
| --- | --- | --- | --- |
| `job` | number | no | The job to stop. Left out: all of this session's |

| Result | Type | Is |
| --- | --- | --- |
| `notes` | array of strings | What was stopped, as `cancel` says it: `"Cancelled job 3"` |

Each `run` or `send` waiting on a job cancelled gets its reply, the error
113. A program can only cancel its own jobs.

Errors: -32602 when `job` isn't a number, or isn't one of this session's
jobs still running or waiting.

### drop

Ends the program's `busy` and `narrate` at once. They outlive the
connection of a program that gave a `caller` in its [`hello`](#hello), until
its next connection with the same `client` and `caller` changes them, or
until it makes no call for `client_idle`. `drop` ends them, and the caller's
next call is said connected again. It takes no parameter.

| Result | Type | Is |
| --- | --- | --- |
| `notes` | array of strings | `"Dropped 'flash'"`, or `"Nothing to drop"` |

### subscribe

Adds event kinds and streams to what this session follows.

| Param | Type | Required | Is |
| --- | --- | --- | --- |
| `events` | array of strings | no | [Event kinds](#events) and [streams](#streams). Left out: every kind and every stream |
| `since` | number | no | An event's `seq`: the events kept after it are sent again, for the kinds this call adds |

Each call adds to what the session follows already; `[]` adds nothing and
only gives where things stand.

| Result | Type | Is |
| --- | --- | --- |
| `last` | number | The `seq` of the last event so far, 0 when none |
| `oldest` | number | The `seq` of the oldest event kept. Past `last` when none is kept |
| `rx` | number | The offset the next byte received will get |
| `tx` | number | The count of bytes sent on this link, see [Pages](#pages) for when it starts again |
| `history` | number | The number the next line of line mode will get |
| `rows` | number | The number the next terminal row to scroll up will get |
| `events` | array of strings | Everything this session follows now: the kinds, then the streams |

maxicom keeps the last 1000 events. With `since`, the reply comes first,
then an `event` notification for each event kept after `since` of the kinds
just added, oldest first. Kinds the session followed already aren't sent
again: it got them when they happened. An event older than `oldest` is
gone; compare `since` with `oldest` to know whether some were missed.

The stream fields are where to start reading: `raw-since` from `rx`,
`history-since` from `history`, `rows-since` from `rows`.

Errors: -32602 when `events` isn't an array of strings, names something
that isn't a kind or a stream, or when `since` isn't a number; 111 when
`read` is off.

### unsubscribe

Takes event kinds and streams off what this session follows.

| Param | Type | Required | Is |
| --- | --- | --- | --- |
| `events` | array of strings | no | What to stop following. Left out: everything |

| Result | Type | Is |
| --- | --- | --- |
| `events` | array of strings | What the session still follows |

Errors: `subscribe`'s for `events`; 111 when `read` is off.

## Notifications

### job

The job of a `run` or a `send` sent with `announce` was queued. Only the
session that sent it gets this, and only when it asked:

| Param | Type | Is |
| --- | --- | --- |
| `id` | number or string | The `id` of the `run` or `send` |
| `job` | number | The job's number, for `cancel` |

It comes before the request's reply. A line with nothing to run gets no
job, so no notification: its reply comes at once.

### event

An event happened in the session. Its `params` are the event, see
[Events](#events):

```json
{"jsonrpc":"2.0","method":"event","params":{"seq":5,"time":"2026-11-28T09:14:02.551Z","kind":"link-lost","link":"serial"}}
```

### Streams

A stream's notification only says that it moved on; the getters give what
is new. Each is sent at most once per pass of the loop, with where the
stream is at that moment, so a burst of bytes gives one notification, not
one per byte.

| Method | Params | Then read |
| --- | --- | --- |
| `rx` | `newest`: the offset the next byte received will get | `raw-since <offset>` |
| `tx` | `sent`: the count of bytes sent on this link | Nothing: it is only a count |
| `history` | `newest`: the number the next line of line mode will get | `history-since <line>` |
| `rows` | `newest`: the number the next terminal row to scroll up will get | `rows-since <row>` |

The last notification says it all: a program can drop the older ones it
hasn't handled yet. A program that follows a stream keeps the number it
read up to, and on each notification reads from there until `newest`. See
[Pages](#pages), which also says when the numbers start again from 0.

## Events

Every event's params have these fields, then the kind's own:

| Field | Type | Is |
| --- | --- | --- |
| `seq` | number | The event's number, from 1, one more for each event of the session |
| `time` | string | When it happened, a [time](#times) |
| `kind` | string | What happened, one of the kinds below |

`seq` counts every event, whether a program follows its kind or not, so
gaps in what a session gets are normal.

A program that can't wait for notifications reads the same events with the
getters `event-log [from] [count] [kind]...` (the last ones) and
`event-log-since <seq> [count] [kind]...` (the ones after `seq`), through
`query`: 50 by default, 500 at most, oldest first, only the kinds named
when some are. Their value has `oldest` and `last` as `subscribe` gives
them, `cut`, and `events`, each one as its `event` notification's params,
a field that is `null` there left out. `event-log`'s `cut` says older ones
were left out; `event-log-since`'s that some after `seq` are gone. Poll on
from the last event's `seq`, or from `last` when none came.

### The cause

The events of actions that reach the device or the link have a `cause`:
who did it.

| Field | Type | Is |
| --- | --- | --- |
| `kind` | string | `input` (a key typed), `command-line`, `key-binding`, `trigger`, `profile`, `client` (a program), `link` (what opening the link sets by itself), or `config` (what a reload of the config files set) |
| `name` | string | The trigger's name, the profile's, the program's. Left out for the others, and for a program that gave no name |

### Events with a cause

| Kind | Fields |
| --- | --- |
| `line-settings` | `baud` (number), `framing` (string, like `"8N1"`), `flow` (`"none"`, `"rtscts"` or `"xonxoff"`) |
| `line-level` | `line` (`"dtr"` or `"rts"`), `on` (boolean) |
| `break-sent` | `ms` (number): how long the break is held |
| `link-detached` | None |
| `link-opening` | `label` (string): the link being opened. What comes of it is its own event, with this `cause` |
| `setting-changed` | `setting` (string, as `get` names it), `value` (boolean or string, as `get` gives it) |
| `replay-started` | `path` (string), `sessions` (number): sessions loaded at once, `path` the newest's |
| `replay-stopped` | None |
| `replay-control` | `control` (`"pause"`, `"resume"`, `"delay"` or `"restart"`), `delay_ms` (number, for `delay` only) |
| `transfer-started` | `direction` (`"send"` or `"receive"`), `name` (string), `size` (number or `null`), `protocol` (string or `null`) |
| `mash-started` | `until` (string): the text that ends it |
| `recording-started` | `stream` (`"text"` or `"full"`) |
| `triggers-armed` | `armed` (array of strings): the triggers armed after |
| `triggers-reset` | `name` (string): the trigger whose count went back to 0, left out for all of them |
| `trigger-added` | `name` (string), `armed` (boolean): added with `trigger add`, or one of that name replaced |
| `trigger-removed` | `name` (string) |
| `comment-added` | `offset` (number): the byte it comes after, as `raw-since` counts; `text` (string) |
| `comments-cleared` | `count` (number) |
| `link-saved`, `link-deleted` | `name` (string): the saved link of `links.toml` |
| `session-named` | `name` (string): left out when the name was taken away |
| `profiles-laid` | `profiles` (array of strings): the stack laid. Its cause is `link` when a saved link opened with its profiles |
| `busy` | `busy` (boolean): a program says it is busy, or done |
| `narrate` | `text` (string): what a program says it is doing, left out when it stopped |
| `config-reloaded` | `settings` (array of strings): the settings the files changed, each said first by its `setting-changed` with the cause `config` |

Each of these also has `cause`, as above. They come only when the action took
effect: a `trigger on` with no trigger, a recording that didn't start, a
link that couldn't be saved publish nothing.

### The link

| Kind | Fields |
| --- | --- |
| `link-opened` | `label` (string), `how` (`"connected"`, `"reconnected"` or `"switched"`); `cause`, as above: the `link-opening`'s, left out for the start and the retries after a loss |
| `link-shared` | `label` (string), `holder` (string): who else holds it |
| `link-not-opened` | `error` (string); `cause` when someone's replay stop reopened the link |
| `reattach-failed` | `error` (string); `cause`: who attached |
| `open-failed` | `error` (string), `back` (string or `null`): the link it went back to; `cause`: who opened |
| `link-lost` | `link` (string): its kind, `"serial"`, `"tcp"` or `"replay"`, as `status` gives it; `reason` (string): the error that closed it, left out for a plain close (the device or the server hung up) |
| `link-idle` | `secs` (number): how long nothing came in |
| `write-failed` | `link` (string): its kind, as `link-lost`; `error` (string) |
| `read-failed` | `link` (string): its kind, as `link-lost`; `error` (string) |
| `break-failed` | `error` (string) |
| `link-warning` | `text` (string): what the far end said wrong |

### Transfers and mash

| Kind | Fields |
| --- | --- |
| `sent` | `name` (string), `size` (number), `protocol` (string, `null` for a raw send) |
| `file-received` | `name` (string), `size` (number): one file of a download |
| `received-file` | `name` (string), `size` (number), `folder` (string): a download ended with one file |
| `received-files` | `count` (number), `size` (number), `folder` (string): it ended with several |
| `nothing-received` | None |
| `transfer-stopped` | `direction` (`"send"` or `"receive"`), `name` (string, empty for a YMODEM download stopped before its first file), `percent` (number): how far a send got, `kept` (string): the partial file a download keeps, left out when there is none; `why` (string). A user's `cancel` gives `why` `"cancelled"` and its `cause` |
| `mash-done` | `until` (string) |
| `mash-stopped` | `why` (string) |

### The session

| Kind | Fields |
| --- | --- |
| `trigger-fired` | `name` (string), `run` (string): its command line, `silent` (boolean) |
| `unhandled` | `kinds` (array of `[string, number]` pairs: a kind of bytes the terminal ignored and its count), `more` (number): kinds left out |
| `device-copied` | `base64_len` (number) |
| `device-copy-failed` | `error` (string) |
| `shell-seen` | `key` (string): the key that switches to terminal mode |
| `replay-finished` | None |
| `session-restored` | `span` (string): when the session ran |
| `restore-failed` | `error` (string) |
| `restore-overflowed` | None |
| `sessions-pruned` | `removed` (number): the oldest sessions removed; `up_to` (string): the day the newest of them started, like `"2026-10-12"`, left out when its name doesn't say it; `size` (number): the bytes they took |
| `backup-off` | `error` (string) |
| `session-rolled` | `size` (number): the bytes the session backup reached past `sessions.max_size`, a new one started |
| `captures-behind` | None: the thread writing the session backup and the recording falls behind (a disk that doesn't answer); past 32 MiB waiting, what comes in isn't saved |
| `captures-caught-up` | `lost` (number): the bytes received while it was behind that weren't saved |
| `recording-stopped` | `cause`, as above, when someone stopped it; left out when a full recording stopped as the device changed |
| `group-loaded` | `sessions` (number): the sessions asked; `unreadable` (number): the ones not read; `kept` (number): the ones with lines still in line mode's history; `lines` (number): what line mode's history holds; `line_cut` (boolean): line mode misses something; `terminal_rows` (number): what terminal mode keeps; `terminal_cut` (boolean): terminal mode misses something. Its toast warns when `line_cut` or `unreadable` |
| `config-warning` | `text` (string) |
| `screen-warning` | `text` (string) |

### The terminal

What the device sets in terminal mode, and the terminal's size, come as
they change: compared after each chunk received, so a mode turned on and
off within one chunk says nothing. They have no `cause`.

| Kind | Fields |
| --- | --- |
| `terminal-mode` | `mode` (string), `on` (boolean). The modes: `cursor-keys` (the application cursor keys, `APP` in the status bar), `alternate-screen` (a full-screen program runs: its output doesn't come as lines). Mouse reporting, bracketed paste, focus and size reports have none: shells switch bracketed paste at each prompt |
| `title` | `title` (string): the window title the device set, left out when it cleared it |
| `term-size` | `rows` (number), `cols` (number): the terminal's new size, from the window, the auto size, `resize` or a restore |

### The popup

The popup shown comes as it changes: compared after each action and each
tick, so one opened and closed within one action says nothing. It has no
`cause`. What the user looks at otherwise (scrolling, copy mode, the
selection, the search bar) has no event: read the numbered streams, or ask
`selection`.

| Kind | Fields |
| --- | --- |
| `popup` | `popup` (string): the popup shown, left out when it closed. A popup replacing another comes as one event. `restore` (the restore question) and `client-ask` (a program's command waiting for the user's answer) hold the jobs until the user answers |

The popups by name: `help`, `settings`, `terminal-size`, `line-settings`,
`file-path`, `screenshot`, `device-disconnected`, `device-detached`,
`no-device`, `error`, `confirm-quit`, `menu`, `restore`, `sessions`,
`command-line`, `triggers`, `profiles`, `marks`, `notices`, `clients`,
`query`, `directory`, `link-form`, `delete-link`, `loading`, `client-ask`.
`status` gives the one shown too.

A future version can add kinds and fields within the same `api` version:
ignore the ones you don't know.

## Values

### Types

A getter's value becomes JSON this way:

| Value | JSON |
| --- | --- |
| A text | A string |
| A number | A number: an integer, or with a fraction for a measure (a plot's value, `plots`) |
| An on/off | A boolean |
| A list | An array |
| Named values | An object, its members in the getter's order |
| Bytes | A string, base64 with padding |

### Times

A time is a string in UTC, to the millisecond: `"2026-11-28T09:14:02.551Z"`
(RFC 3339).

### Pages

`raw`, `history` and `rows`, and their `-since` forms, give a page of a
stream. Bytes have offsets, lines and rows have numbers. They count from 0
and grow as things come in; `clear-history` and the bytes dropped past
`rx_bytes` don't change them, so a number keeps meaning the same byte, line
or row. Every page has:

| Field | Type | Is |
| --- | --- | --- |
| `oldest` | number | The oldest still kept |
| `newest` | number | The one the next will get: a `-since` from it gives what comes next |
| `cut` | boolean | Some before the first given are left out: dropped before you asked, or past `count` |

Then the page's own content:

| Getter | Fields |
| --- | --- |
| `raw`, `raw-since` | `start` (number): the first byte's offset, `bytes` (string, base64) |
| `history`, `history-since` | `entries`: each with `line` (number), `time` (a time, when known), `text` (string) |
| `rows`, `rows-since` | `entries`: each with `row` (number), `text` (string), `wrapped` (boolean) |

`matches` and `matches-bytes` aren't pages: they give `total` (number),
`cut` (boolean) and `matches`, each with `line` (number, as `history-since`
counts) in line mode or `row` (number, as `rows-since` counts) in terminal
mode, `col` (number, in characters from 0) and `text` (string, the line or
row it was found in).

`raw-since <offset> [count]` gives up to `count` bytes from `offset` on,
4096 by default and 65536 at most. When `offset` is older than `oldest`, it
starts at `oldest` with `cut` true: the bytes between are gone. When it is
`newest` or past it, the page is empty. To read everything new, call it
from your offset until `start` plus the bytes' length reaches `newest`.
`history-since` and `rows-since` work the same way, by numbers, 50 entries
by default and 500 at most.

`raw-time <offset>` gives when the byte at `offset` came in, as a
[time](#times): the time of the read that brought it, so the bytes of one
read share it. Reads less than a millisecond apart share the first one's
time. A byte no longer kept, or not come yet, is an error.

### The status

`status` gives an object, its members in this order:

| Field | Type | Is |
| --- | --- | --- |
| `link` | string | The link, as the status bar names it |
| `kind` | string | `"serial"`, `"tcp"` or `"replay"` |
| `state` | string | `"open"`, `"closed"` or `"replay"` |
| `baud` | number | The baud rate. A replay gives the session's, when it was recorded from a serial port |
| `framing` | string | Like `"8N1"`, as the `framing` command takes it. Present with `baud` |
| `flow` | string | `"none"`, `"rtscts"` or `"xonxoff"`. Not on a replay |
| `dtr`, `rts` | string | `"on"`, `"off"` or `"unset"`, see [DTR and RTS](command-line.md#dtr-and-rts). Not on a replay |
| `mode` | string | `"line"` or `"terminal"` |
| `encoding` | string | `"utf8"`, `"ascii"`, `"cp437"` or `"latin1"`, as `get encoding` gives it |
| `rx`, `tx` | number | The bytes received and sent |
| `recording` | string | `"text"`, `"full"` or `"none"` |
| `session` | object or string | The session backup: `stem`, `folder`, `state` (`"running"`, or `"paused"` by a replay); `"none"` without one |
| `transfer` | string | The file going through and how far, like `"fw.bin at 40%"`, or `"none"` |
| `profiles` | array | The names of the profiles laid |
| `popup` | string | The popup shown by its name, see [The popup](#the-popup), or `"none"` |
| `jobs` | array | Each line running: `id`, `origin`, `name` (a trigger's, a profile's or a client's), `next` (its command due), `left`, `wait` |

A raw or telnet TCP link has no `baud`, `framing`, `flow`, `dtr` or `rts`.

### The selection

`selection`, and `select` in a `run`'s `values`, give copy mode's
selection:

| Field | Type | Is |
| --- | --- | --- |
| `mode` | string | `"line"` or `"terminal"` |
| `line_wise` | boolean | It takes whole lines |
| `from`, `to` | string | Its ends as `select` takes them: `"120"` for a whole line, `"120:4"` otherwise, so they can go back into a `select` |
| `cut` | boolean | The text was cut after its first 500 lines |
| `text` | string | What a copy would take, its lines joined by `\n` |

The numbers are the ones of `history-since` in line mode and `rows-since`
in terminal mode, where the screen's rows follow the scrollback's. Out of
copy mode, in copy mode without a selection, and on the raw side panel,
`selection` gives an empty object, `{}`.

### When the numbers start again

The streams belong to what maxicom shows. They start again from 0, with
`tx`, when that changes for something else:

| When | Said by the event |
| --- | --- |
| A replay starts in place of the link | `replay-started` |
| A replay restarts | `replay-control` with `"restart"` |
| maxicom switches to another device | `link-opened` with `"switched"` |
| A replay stops: the live link's streams come back where they were | `replay-stopped` |

So a notification's `newest` can be smaller than the one before. A program
that keeps its own number finds out with the page: a `-since` past
`newest` gives an empty page whose `start` is `newest`. Take the page's
`start` as your number each time, plus what it gave, and you follow the new
stream from where it is. The event numbers, `seq`, never start again.

## Errors

| Code | Means | From |
| --- | --- | --- |
| -32700 | The line isn't UTF-8 JSON, or is longer than 1 MiB. The connection closes | Any line |
| -32600 | Not a request: not an object, a batch, `jsonrpc` not `"2.0"`, `method` not a string, `params` neither an object nor an array, `id` neither a string, a number nor `null` | Any line |
| -32601 | No such method | Any request |
| -32602 | Wrong params: given by position, of the wrong type, missing, bad base64, a job that isn't yours | Every method |
| 101 | An unclosed quote in the command line | `query`, `run` |
| 102 | A bad escape in the command line | `query`, `run` |
| 103 | An unknown command | `query`, `run` |
| 104 | A missing argument | `query`, `run` |
| 105 | Too many arguments | `query`, `run` |
| 106 | A bad argument | `query`, `run` |
| 107 | A command failed while it ran | `query`, `run`, `send` |
| 108 | A command of `[commands]` given arguments | `query`, `run` |
| 110 | `query` given something that isn't one getter | `query` |
| 111 | Refused by the levels in `[api]`, or a command that needs you at the keyboard | `query`, `subscribe`, `unsubscribe`, `run`, `send` |
| 112 | You refused the command, or didn't answer in time | `run`, `send` |
| 113 | The job was cancelled | `run`, `send` |

The codes from 101 come with the same message the command line would show
you. They are stable within an `api` version; the messages aren't.

## Limits

| Limit | Value |
| --- | --- |
| A line, its newline included | 1 MiB |
| Events kept for `since` | The last 1000 |
| Bytes in one `raw` or `raw-since` page | 65536 (4096 by default) |
| Entries in one `history` or `rows` page | 500 (50 by default) |
| Bytes received kept | `rx_bytes` in `config.toml` |
| Waiting for your answer to the ask popup | `ask_timeout` in `[api]`, 30 seconds by default |
| How often maxicom handles requests and sends notifications | Every pass of its loop, about 10 ms |

## Versioning

`hello` gives the protocol's version in `api`, 1 today. A change that can
break a program written for a version gives the next one: a method, a
field or an error code removed or changed in meaning. New methods, new
event kinds, new fields and new getters can come within the same version,
so ignore what you don't know. Check `api` before anything else.
