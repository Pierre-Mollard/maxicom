# Scripting

A script drives a running maxicom from the outside, through its
[API](api.md). It can reset a board, wait for its prompt, answer it and
read what came back, while you watch the same session on screen. There is
no language inside maxicom: write the script in the shell, in Python or in
anything that opens a socket.

The API is off by default. Turn it on with `enabled = true` in the `[api]`
section of `config.toml`. A script that sends to the device also needs
`device = "on"` there, or `ask` to say yes to each command yourself. See
[Permissions](api.md#permissions).

## Why no language inside maxicom

maxicom never starts another program, and doesn't run script files either.
The script is a program of yours that talks to maxicom:

- you write it in the language you already use, with its loops, its
  libraries and its debugger;
- it runs where you choose: next to maxicom, or on another computer over
  SSH;
- what it may do is set in `[api]`, and you see each of its actions on
  screen, where your own `cancel` stops it.

For what only needs a key, bind a [command line](command-line.md) to it:
`dtr off; rts on; sleep 100; rts off` resets a board on one key. For a
prompt to answer each time it comes, use a [trigger](triggers.md).

## Waiting for the device: `wait-for`

A command line can already wait. `wait-for` holds the rest of the line until
one of its texts comes in:

```text
send "flash\r"; wait-for-ms 30000 OK ERROR; send "reset\r"
```

It takes texts only, no patterns, and drops the rest of the line when none
comes in time. For more than that, write a script. See
[Waiting for the device](command-line.md#waiting-for-the-device-wait-for).

## From the shell

`maxicom cli` runs one command line in the maxicom running, and waits for
its end. A shell script chains them:

```sh
#!/bin/sh
# reset the board, wait for its login prompt, log in
maxicom cli 'board-reset; wait-for-ms 30000 "login:"' || exit 1
maxicom cli 'send "root\r"; wait-for "Password:" "# "'
```

The exit code says how each call went: 0 when the command line ran to its
end, others when it was refused, cancelled or timed out, as when no
`login:` came in. `maxicom cli rx --since OFFSET` writes the bytes received
from an offset on, and says on stderr the offset to start the next call
from. See [From the shell](api.md#from-the-shell-maxicom-cli) for every
option.

## The Python client

For a script that reads what comes in and decides, there is a Python client
in maxicom's repository: `examples/python/maxicom.py`. It is one file, with
Python's standard library only, for Linux, macOS and Windows. Copy it next
to your script, or put its folder on `PYTHONPATH`.

```python
import maxicom

with maxicom.Client.connect() as client:
    client.call("hello", {"client": "version-check"})
    client.watch()
    client.send(b"version\r")
    found = client.expect(rb"v(\d+)\.(\d+)", timeout=5)
    print("version", found.group(1).decode(), found.group(2).decode())
```

`Client.connect()` reaches the only maxicom running; give it `pid=` or
`socket=` when several run. The name given to `hello` is the one the
[ask popup](popups.md#questions) shows.

### Sending and running commands

| Method | Does |
| --- | --- |
| `send(data)` | Sends bytes to the device, exactly as given |
| `run(line)` | Runs a command line and waits for its end: its notes and its getters' values |
| `query(getter)` | Gives a getter's value: `query("status")`, `query("get local-echo")` |
| `notify(level, text)` | Shows you a notification in maxicom: `info`, `success`, `warn` or `error` |
| `call(method, params)` | Sends any request of the API and gives its result |

`run` takes a command line as you would type it. To put any text in one as
a single word, quote it with `maxicom.quote(text)`. A refused command raises
`maxicom.RpcError`, with the API's error `code`.

### Waiting for the device: `expect`

`expect(pattern, timeout)` waits for a regex in the bytes received and
gives the match. It reads the bytes from the moment you called `watch()`,
so call it before what makes the device answer:

```python
client.watch()
client.run("board-reset")
client.expect(r"=> ", timeout=30)        # the prompt, after the boot log
client.send(b"printenv\r")
found = client.expect(r"=> ")
print(found.string[: found.start()].decode())   # what came before the prompt
```

The match is on bytes. A text pattern is encoded in UTF-8, and its groups
come back as bytes. What came after the match stays for the next `expect`,
and `pending()` gives what is left. With nothing matching in time, it raises
`TimeoutError`.

### Following what comes in

These loop over what comes in, as it comes. Each subscribes when you call
it, so nothing that comes after the call is missed, even before the loop
starts reading.

| Method | Gives |
| --- | --- |
| `rx(since=None)` | The bytes received, in chunks: from the offset `since`, or from now |
| `lines(since=None)` | The lines received as text, without their `\r\n` |
| `events(kinds=None)` | The [events](protocol.md#events), of the kinds given or all of them |

```python
for event in client.events(["link-lost", "link-opened"]):
    print(event["time"], event["kind"])
```

The loop ends when maxicom quits. Each takes a `timeout` too: with nothing
new for that many seconds, it raises `TimeoutError`.

## The demos

Three scripts next to the client show it at work. Each one's `--help` lists
its options.

| Script | Does |
| --- | --- |
| `boot_test.py` | Resets the board, waits for its prompt, sends a test command and reads `PASS` or `FAIL`, for CI |
| `log_watch.py` | Counts the log lines by level and tag, and shows you a notification on a crash |
| `uboot.py` | Stops U-Boot's autoboot, sets its variables, saves them and boots |

```sh
./boot_test.py --reset board-reset --prompt '=> $' 'run selftest'
./log_watch.py --levels E,W --crash 'panic|watchdog'
./uboot.py --reset board-reset --save bootdelay=3 ipaddr=192.168.1.50
```

`boot_test.py` prints one line, `PASS`, `FAIL` or `TIMEOUT`, and its exit
code says the same for a CI job:

| Exit code | Means |
| --- | --- |
| 0 | Passed |
| 1 | Failed |
| 2 | Wrong options |
| 3 | Timed out: no prompt, or no result |
| 4 | No maxicom answered, or it refused a command |

`uboot.py` uses the same codes, 1 when U-Boot refused a command.
`log_watch.py` runs until Ctrl-C or until maxicom quits, then prints the
counts.

## From another computer

Every demo takes the same options to choose its maxicom:

| Option | Reaches |
| --- | --- |
| `--pid PID` | The maxicom of that process id |
| `--socket PATH` | The maxicom listening at that path, `$MAXICOM_SOCKET` by default |
| `--via COMMAND` | Another computer's maxicom, through a command: `--via 'ssh bench maxicom api'` |

With `--via`, the script runs the command and talks through its stdin and
stdout: maxicom itself still starts nothing. In your own scripts,
`maxicom.add_arguments(parser)` adds these options to an argparse parser,
and `maxicom.from_arguments(args, name)` gives the client they pick.
`Client.command(["ssh", "bench", "maxicom", "api"])` does the same as
`--via` without the options. See
[From another computer](api.md#from-another-computer).

A bench nobody sits at can run maxicom without a screen, for the scripts
only: see [Headless](headless.md).
