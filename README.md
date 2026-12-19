<h1 align="center">
  <img src="docs/brand/maxicom-logo@4x.png" alt="maxicom" width="336">
</h1>

<p align="center">
  <b>A serial terminal for the console, in the spirit of minicom, written in Rust.</b>
</p>

<p align="center">
  It opens a serial port or a device over TCP (raw, telnet or RFC 2217): a terminal emulator
  for shells and full-screen programs, a line mode for logs, the raw bytes in hex beside them,
  live plots, and every session backed up. Scripts and AI agents can drive it through its API.
  minicom's keys and options work as they are.
  <br><br>
  Highly configurable and modular: keys, colors, highlights, triggers and the status bar, with
  per-device profiles laid on top, all reloaded live without a restart.
</p>

<p align="center">
  <a href="https://github.com/Pierre-Mollard/maxicom/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/Pierre-Mollard/maxicom/ci.yml?branch=main&style=flat-square&label=CI&logo=github"></a>
  <a href="https://github.com/Pierre-Mollard/maxicom/actions/workflows/docs.yml"><img alt="Tests" src="https://img.shields.io/endpoint?url=https%3A%2F%2Fpierre-mollard.github.io%2Fmaxicom%2Fbadges%2Ftests.json&style=flat-square"></a>
  <a href="https://crates.io/crates/maxicom"><img alt="crates.io version" src="https://img.shields.io/crates/v/maxicom?style=flat-square&logo=rust"></a>
  <a href="https://crates.io/crates/maxicom"><img alt="crates.io downloads" src="https://img.shields.io/crates/d/maxicom?style=flat-square"></a>
  <a href="https://github.com/Pierre-Mollard/maxicom/releases"><img alt="Latest release" src="https://img.shields.io/github/v/release/Pierre-Mollard/maxicom?style=flat-square"></a>
  <br>
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-b7410e?style=flat-square&logo=rust&logoColor=white">
  <img alt="Runs on Linux, macOS and Windows" src="https://img.shields.io/badge/runs%20on-Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-3b5bdb?style=flat-square">
  <a href="#license"><img alt="License: MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-2b47b5?style=flat-square"></a>
  <a href="https://pierre-mollard.github.io/maxicom/"><img alt="User guide" src="https://img.shields.io/badge/user%20guide-online-2f9e44?style=flat-square&logo=mdbook&logoColor=white"></a>
</p>

<p align="center">
  <a href="https://pierre-mollard.github.io/maxicom/"><b>User guide</b></a> (<a href="https://pierre-mollard.github.io/maxicom/fr/">en français</a>) ·
  <a href="#a-tour">A tour</a> ·
  <a href="#ai-agents">AI agents</a> ·
  <a href="#features">Features</a> ·
  <a href="#install">Install</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="docs/guide/extras.md">Extras</a> ·
  <a href="#documentation">Documentation</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/guide/images/looks-dark.gif">
    <source media="(prefers-color-scheme: light)" srcset="docs/guide/images/looks-light.gif">
    <img src="docs/guide/images/looks-dark.gif" alt="maxicom on a board's shell in one look after another: warm, cold, pastel, phosphor and light themes, status bars with Powerline arrows, shades and tabs, with and without borders, each named under it with its setting" width="100%">
  </picture>
  <br>
  <sub><b>Make it yours.</b> Each look above is a few lines of <a href="docs/guide/theme.md"><code>theme.toml</code></a> and <a href="docs/guide/settings.md"><code>config.toml</code></a>: the colors, the borders, and a <a href="docs/guide/status-bar.md">status bar</a> you write yourself, Powerline arrows included. <code>Ctrl-a r</code> reloads them, no restart.</sub>
</p>

**With or without borders.** maxicom starts without borders, as minicom does:
your device's text fills the window, with a status bar under it. Some images
below have the borders on: the line mode ones, where the boxes set the input
line apart from the log, and the AI agent demo, where they light up while the
agent works. For that look, change two settings in `config.toml`, then press
`Ctrl-a r`:

```toml
[ui]
show_borders = true

[ui.status_bar]
layout = "border"
```

**Extras for your board.** maxicom isn't tied to any board or vendor. For some
common ones, we offer ready-made files in the [`extras`](extras) folder, to
add if you want them: profiles with log colors, reset keys and crash notices,
and a script that flashes while maxicom stays open. See
[Extras](docs/guide/extras.md).

## A tour

Every screenshot below comes from the [user guide](https://pierre-mollard.github.io/maxicom/), where each feature has its own page.

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/guide/images/terminal-mode.png" alt="Terminal mode running a full-screen process viewer on a board" width="100%"><p align="center"><sub><b><a href="docs/guide/terminal-mode.md">Terminal mode</a>.</b> A full terminal emulator for shells and full-screen programs, with its scrollback.</sub></p></td>
    <td width="50%" valign="top"><img src="docs/guide/images/line-mode.png" alt="Line mode: a boot log with timestamps, and a line being typed in the input box" width="100%"><p align="center"><sub><b><a href="docs/guide/line-mode.md">Line mode</a>.</b> For logs: each line timestamped, an input box with its own history, the same data as terminal mode. Shown with the borders on.</sub></p></td>
  </tr>
  <tr>
    <td colspan="2"><img src="docs/guide/images/terminal-dump.png" alt="Terminal mode with the dump in hex: an address selected on the screen, its bytes and the color sequences around them lit in the dump" width="100%"><p align="center"><sub><b><a href="docs/guide/raw-side-panel.md">Raw side panel</a>.</b> The bytes in hex, octal or binary beside the text. In terminal mode, select something on the screen and the bytes that drew it light up in the dump.</sub></p></td>
  </tr>
  <tr>
    <td colspan="2"><img src="docs/guide/images/plots-live.gif" alt="A heater's PID loop logging: the setpoint, the temperature and the heater output charted live under the log as the lines come in" width="100%"><p align="center"><sub><b><a href="docs/guide/plots.md">Plots</a>.</b> The numbers your device prints (<code>temp=23.4</code>, the serial plotter format) charted live under the log.</sub></p></td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/guide/images/search.png" alt="A search for temp in line mode, its matches lit, the count in the search bar" width="100%"><p align="center"><sub><b><a href="docs/guide/search.md">Search</a>.</b> Every match lit, the count in the bar, forward and back through the history.</sub></p></td>
    <td width="50%" valign="top"><img src="docs/guide/images/copy-mode-tour.gif" alt="Copy mode on a boot log: a search for temp stepping through its matches, a search for timeout landing on the I2C error, the line marked e, then selected whole and copied" width="100%"><p align="center"><sub><b><a href="docs/guide/copy-mode-and-mouse.md">Copy mode</a>.</b> Move with vi keys, search, mark a line, select and copy, or use the mouse.</sub></p></td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/guide/images/directory.png" alt="The directory on the Saved links tab, after a test: in use, free, reachable, refused, not found" width="100%"><p align="center"><sub><b><a href="docs/guide/directory.md">Directory</a>.</b> Saved links and the system's ports in one table, each one tested: in use, free, reachable.</sub></p></td>
    <td width="50%" valign="top"><img src="docs/guide/images/session-browser.png" alt="The session browser: the sessions in a tree on the left, the selected one's device, times and last lines on the right" width="100%"><p align="center"><sub><b><a href="docs/guide/capture.md">Sessions</a>.</b> Every session backed up and restored at the next launch; browse them by device and date, and replay any.</sub></p></td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/guide/images/command-line.png" alt="The command line after typing re, with the matching commands and their help listed" width="100%"><p align="center"><sub><b><a href="docs/guide/command-line.md">Command line</a>.</b> <code>send</code>, <code>dtr</code>, <code>break</code>, <code>mash</code> and more, with completion and help; name a command line and bind it to a key.</sub></p></td>
    <td width="50%" valign="top"><img src="docs/guide/images/triggers-firing.gif" alt="A bootloader booting: one trigger stops the autoboot and marks the line a, another marks the fatal line k and shows an error, then the trigger browser with each rule's count" width="100%"><p align="center"><sub><b><a href="docs/guide/triggers.md">Triggers</a>.</b> Rules that watch what comes in and answer: stop at a boot prompt, log in, mark a crash.</sub></p></td>
  </tr>
  <tr>
    <td colspan="2"><img src="docs/guide/images/status-bar.png" alt="The default status bar with one trigger armed and a recording running" width="100%"><p align="center"><sub><b><a href="docs/guide/status-bar.md">Status bar</a>.</b> The link, its settings and what runs, in segments you pick and order.</sub></p></td>
  </tr>
</table>

## AI agents

An AI agent can work on your board through maxicom while you watch: it reads
the output, sends commands, marks lines and leaves comments under the ones it
explains. Below, OpenCode is asked why a board doesn't boot. The board is
U-Boot in QEMU. The agent restarts it, stops the autoboot, reads how it tries
to boot, and explains each line that matters, right where it is in the log.

<p align="center">
  <a href="https://pierre-mollard.github.io/maxicom/mcp.html"><img src="docs/guide/images/mcp-demo.gif" alt="OpenCode on the left, maxicom on the right on a U-Boot board in QEMU: the agent marks the fatal no kernel line, adds a trigger, restarts the board, stops the autoboot, reads the boot environment, scans for something to boot, and leaves a comment under each line it interprets, then sums up that the board needs a kernel" width="100%"></a>
  <br>
  <sub>A real session, four times faster, with the borders on: they light up while the agent works. <a href="https://pierre-mollard.github.io/maxicom/mcp.html">The full video</a> is in the guide, with how to set up <a href="docs/guide/mcp.md">Claude Code, OpenCode, Codex CLI or Pi</a>.</sub>
</p>

`maxicom mcp` is the MCP server the agent starts. Your `[api]` settings decide
what it may do: read only, change the view, or reach the device, with a popup
asking you when you want one. The status bar shows when an agent is at work.

## Features

- Two views of the same data: a terminal emulator for shells and full-screen
  programs, and a line mode for logs, with timestamps and an input box
- Scrollback, search, copy mode with vi keys, mouse selection
- A raw side panel with the bytes in hex, octal or binary, and in terminal
  mode which bytes drew each character on screen
- Live plots of the numbers your device prints (`temp=23.4`, the serial
  plotter format), next to the text
- Every session backed up and restored at the next launch; recordings and
  replays
- Saved links and a dialing directory, TCP links raw, telnet or RFC 2217
  (ser2net, ESP32 bridges, `esp_rfc2217_server`, QEMU), port locks shared with
  minicom and picocom
- A command line (`send`, `dtr`, `break`, `mash`...), named command lines on
  keys, triggers that answer boot prompts
- An API for your scripts and AI agents, off by default: `maxicom cli` from
  the shell, a Python client, `maxicom mcp` for Claude Code, Codex CLI or
  OpenCode, a headless mode for benches. Your permissions decide what they may
  do, and the screen shows when they act. Agents and you leave comments under
  the lines they explain
- minicom's keys and options: `maxicom -D /dev/ttyUSB0 -b 115200`, then
  `Ctrl-a z` for the help
- Keys, colors, highlights and the status bar all configurable, per-device
  profiles that add keys, triggers and plots while a link uses them, and
  every config file reloaded live with `Ctrl-a r`

## Install

Download a prebuilt binary for Linux, macOS or Windows from the
[releases page](https://github.com/Pierre-Mollard/maxicom/releases). The
Linux builds are static, so they run on any distribution, old ones like
RHEL 8 included. Or build it with Cargo:

```bash
cargo install maxicom
```

No system library needed. Per-OS notes (serial port groups, macOS port names,
Windows Terminal, WSL2): [Install](docs/guide/install.md).

### Shell completion

maxicom completes its options and their values on Tab, your saved links,
serial ports and profiles included. Add the line for your shell, then open
a new shell:

| Shell | Set up |
| --- | --- |
| bash | `eval "$(maxicom --completions bash)"` at the end of `~/.bashrc` |
| zsh | `eval "$(maxicom --completions zsh)"` in `~/.zshrc`, after `compinit` |
| fish | `maxicom --completions fish > ~/.config/fish/completions/maxicom.fish`, once |
| PowerShell | `maxicom --completions powershell \| Out-String \| Invoke-Expression` in your `$PROFILE` |

The release archives also hold the scripts as files, in a `completions`
folder. More in [Shell completion](docs/guide/shell-completion.md).

## Quick start

```bash
maxicom /dev/ttyUSB0            # COM3 on Windows; 115200 8N1 by default
maxicom /dev/ttyUSB0 -b 9600    # another baud rate
maxicom                         # pick a port in the directory
```

`Ctrl-a` is the prefix: `Ctrl-a z` lists the keys, `Ctrl-a m` switches
between terminal and line mode, `Ctrl-a q` quits. The ten things you'll do
most: [Quick start](docs/guide/quick-start.md).

## Documentation

The user guide is online at
[pierre-mollard.github.io/maxicom](https://pierre-mollard.github.io/maxicom/),
and [in French](https://pierre-mollard.github.io/maxicom/fr/). Its pages,
which GitHub also shows:

- [Introduction](docs/guide/introduction.md)
- [Install](docs/guide/install.md)
  - [Shell completion](docs/guide/shell-completion.md)
- [Quick start](docs/guide/quick-start.md)
- [Coming from minicom](docs/guide/coming-from-minicom.md)
- [Popups](docs/guide/popups.md)
- [Links](docs/guide/links.md)
  - [The directory](docs/guide/directory.md)
  - [Saved links](docs/guide/saved-links.md)
  - [TCP links](docs/guide/tcp-links.md)
  - [Port locks](docs/guide/locks.md)
- [Line mode](docs/guide/line-mode.md)
- [Terminal mode](docs/guide/terminal-mode.md)
- [Encoding and newlines](docs/guide/encoding-and-newlines.md)
- [Characters drawn differently](docs/guide/drawn-characters.md)
- [Copy mode and mouse](docs/guide/copy-mode-and-mouse.md)
- [Search](docs/guide/search.md)
- [Marks](docs/guide/marks.md)
- [Comments](docs/guide/comments.md)
- [Raw side panel](docs/guide/raw-side-panel.md)
- [Plots](docs/guide/plots.md)
- [Triggers](docs/guide/triggers.md)
- [Profiles](docs/guide/profiles.md)
- [Extras](docs/guide/extras.md)
- [Capture](docs/guide/capture.md)
- [File transfers](docs/guide/file-transfers.md)
- [Notifications](docs/guide/notifications.md)
- [Command line](docs/guide/command-line.md)
- [API](docs/guide/api.md)
  - [API protocol](docs/guide/protocol.md)
  - [Scripting](docs/guide/scripting.md)
  - [Headless](docs/guide/headless.md)
  - [AI agents (MCP)](docs/guide/mcp.md)
- [Settings](docs/guide/settings.md)
- [Keybindings](docs/guide/keybindings.md)
- [Theme](docs/guide/theme.md)
- [Highlights](docs/guide/highlights.md)
- [Status bar](docs/guide/status-bar.md)
- [Troubleshooting](docs/guide/troubleshooting.md)
- [Messages](docs/guide/messages.md)
- [What maxicom doesn't do](docs/guide/limits.md)
- [Security and data](docs/guide/security.md)

What changed in each version: [CHANGELOG.md](CHANGELOG.md).

Building on maxicom: [CONTRIBUTING.md](CONTRIBUTING.md).
What maxicom connects to, reads and writes:
[Security and data](docs/guide/security.md). Reporting a security issue:
[SECURITY.md](SECURITY.md).

### Author

Pierre Mollard

With [Claude Code](https://claude.com/claude-code) as pair programmer: a lot
of the code was written by Claude, and every line was reviewed by Pierre,
one item at a time.

<p>
  <img src="docs/images/claude-code-thumbs-up.svg" alt="A little orange pixel critter giving a thumbs up" width="112">
</p>

<sub>Claude, reporting for duty: tests green, clippy quiet, thumbs up.</sub>

### License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in maxicom by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
