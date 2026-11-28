# Headless

`maxicom --headless` runs maxicom with no screen and no keyboard. It opens
the link, keeps the session backup, runs the triggers and the profiles as
usual, and it is driven only through the [API](api.md): `maxicom cli`,
`maxicom api` or a program on its socket.

This is for a bench nobody sits at: the computer the board is plugged into
keeps maxicom running, and you reach it from your own computer over SSH, as
[From another computer](api.md#from-another-computer) describes.

## Starting it

Give the link as usual, then put maxicom in the background with the shell,
`nohup` or a service manager. maxicom doesn't detach by itself:

```sh
maxicom --headless board &
nohup maxicom --headless /dev/ttyUSB0 > maxicom.log 2>&1 &
```

A headless maxicom needs a device: without one, the
[directory](directory.md) would wait for a pick nobody makes, so maxicom
exits at once with code 2. A recording works too:
`maxicom --headless --replay boot.raw` replays it for a test script to
read through the API, the same every time.

As a systemd user service, in `~/.config/systemd/user/maxicom.service`:

```ini
[Unit]
Description=maxicom on the board

[Service]
ExecStart=%h/.cargo/bin/maxicom --headless board
Restart=on-failure

[Install]
WantedBy=default.target
```

`systemctl --user enable --now maxicom` starts it, `journalctl --user -u
maxicom` shows its log.

## The API in headless

The API is the only way in, so `--headless` turns it on for the run even
when `[api] enabled` is `false` in `config.toml`, and says so in the log.
When the API can't start (its socket folder can't be used, for example),
nothing could reach maxicom: it says why and exits with code 1.

Nobody answers the API popup either, so a level at `ask` counts as `off`,
said once in the log. The [permissions](api.md#permissions) you want go in
the bench's `config.toml`, usually:

```toml
[api]
control = "on"
device = "on"   # off by default: sends, line levels, opening a link
```

## The log

What maxicom shows as notifications goes to its stderr instead, one line
each, as in the session's notices file: the time, the level, the text.

```text
maxicom: the API is on for this run, [api] enabled = false in the config
18:48:34 info    API listening on /run/user/1000/maxicom/maxicom-201795.sock
18:50:02 warn    Serial port lost
```

The lines starting with `maxicom:` come from the start, before the link
opens: what headless changed in the settings, or why it can't run. Nothing
goes to stdout. A program follows what happens through the API's
[events](protocol.md#events) rather than this log.

## Stopping it

`maxicom cli quit` stops it, from the bench or over SSH. With a screen,
`quit` opens a question that only you answer; in headless nobody could, so
a program's `quit` runs at once, as its `control` level allows. The CLI
then says `maxicom quit` and exits with code 6.

A signal stops it the same way:

| Signal | Sent by |
| --- | --- |
| SIGTERM | `kill`, `systemctl stop` |
| SIGINT | Ctrl-C, when maxicom runs in the foreground |
| SIGHUP | The terminal or the SSH session that started it closing |

Each ends maxicom cleanly, with exit code 0: the session backup closed, the
port's [lock](locks.md) released, the socket file removed. A signal that
was already ignored when maxicom started stays ignored: `nohup` ignores
SIGHUP so that maxicom outlives the SSH session, and a shell script ignores
SIGINT for the jobs it starts with `&`. On Windows, Ctrl-C, Ctrl-Break and
closing the console window stop it.

## What differs from a maxicom on screen

| | On screen | Headless |
| --- | --- | --- |
| Terminal size | The window's | `[terminal_mode] rows` and `cols` (24 × 80 by default), read at start: a change needs a restart |
| `sessions.restore = "ask"` | Asks you | Never restores, said in the log |
| `quit` | Asks you to confirm | Quits at once |
| Copies to the clipboard | Through your terminal (OSC 52) | Refused, with an error in the log: there is no terminal to copy into |
| Notifications | Toasts | Log lines on stderr |

Everything else works as on screen: the [triggers](triggers.md), the
[profiles](profiles.md) and their hooks, the [capture](capture.md), the
session backup and the [commands](command-line.md) a program runs.
