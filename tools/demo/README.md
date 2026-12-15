# The MCP demo

`demo.py` records the README's AI agent demo: OpenCode works on a U-Boot
board, emulated by QEMU, through maxicom and `maxicom mcp`. Unlike the
guide's screenshots (`tools/screenshots`), it's a real agent session,
recorded once and kept, not a script replayed after each UI change.

It makes three files in `docs/guide/images/`:

| File | What | Shown in |
| --- | --- | --- |
| `mcp-demo.gif` | The session, four times faster, 6 frames a second | README, "AI agents" |
| `mcp-demo.mp4` | The session in real time, H.264 | The guide's MCP page |
| `mcp-demo-poster.png` | The video's last frame, shown before it plays | The guide's MCP page |

## Requirements

Linux, with:

| Tool | For | Install |
| --- | --- | --- |
| Rust and cargo | Building maxicom (release) | [rustup.rs](https://rustup.rs) |
| Python 3.9+ | The script; standard library only | Your system's package |
| QEMU for arm64 | Running the board | `apt install qemu-system-arm` |
| U-Boot for QEMU | The board's firmware, `/usr/lib/u-boot/qemu_arm64/u-boot.bin` | `apt install u-boot-qemu` |
| OpenCode | The agent, with a model set up | [opencode.ai](https://opencode.ai) |
| tmux | The two panes | `apt install tmux` |
| `ss` | Waiting for QEMU to listen | `apt install iproute2` |
| asciinema 3 | Recording | [asciinema.org](https://asciinema.org) |
| agg | Drawing the recording | `cargo install --locked --git https://github.com/asciinema/agg` |
| ffmpeg | The video and its poster | `apt install ffmpeg` |
| JetBrains Mono | The font agg draws in | `apt install fonts-jetbrains-mono` |

The `agg` on crates.io is another project: install it from asciinema's
repository as above.

## Usage

From the repository's root:

```bash
python3 -I tools/demo/demo.py up        # set the stage and attach, to rehearse
python3 -I tools/demo/demo.py record    # the same, recorded, the prompt pasted
python3 -I tools/demo/demo.py down      # stop it all, which ends a recording
python3 -I tools/demo/demo.py render --to 142   # the GIF, the video and the poster
```

`up` and `record` attach your terminal to the demo's tmux window. Inside
tmux, put `TMUX=` before the command, or add `--no-attach`, which prints
how to attach. The window is 180x40: a bigger terminal shows dots around
it, which the recording doesn't have.

## A take

1. `record`. The prompt from `prompt.txt` is in OpenCode's input, joined on
   one line. Edit the file to ask something else.
2. Press Enter in OpenCode, and let the agent work. Don't touch maxicom
   unless you want it in the video.
3. Once the agent has answered, wait a few seconds, then `down` from
   another terminal.
4. Find where the answer ends: the time, in seconds of the take, of the
   last thing worth showing. `render --to` cuts there, and drops the still
   end of the take.

Each take is kept in `target/demo-takes/`, named by its date. `render`
takes the last one, or the one you name:

```bash
python3 -I tools/demo/demo.py render target/demo-takes/mcp-demo-20261215-194507.cast --to 142
```

The published files come from that take, rendered with that line.

## The stage

`up` and `record` set up everything in `target/demo/`, cleared each time:

- **The board.** QEMU's `virt` machine with the arm64 U-Boot, no disk and no
  network: its autoboot finds nothing and stops at `=> `. Its serial port
  is a TCP port on 127.0.0.1. QEMU waits for maxicom to connect before it
  starts, so maxicom shows the whole boot.
- **The relay.** maxicom reaches QEMU through `demo.py relay`, which sends
  a window title first (`U-Boot on QEMU arm64`, an OSC 2 sequence), then
  passes the bytes both ways. U-Boot sets no title, and maxicom shows the
  device's title on its box. The relay keeps one connection to QEMU for its
  whole life: QEMU doesn't notice a client leaving and would never take the
  next one, so a `detach` then `attach` in maxicom would find a dead board.
- **maxicom.** A home of its own (`target/demo/home`): the default config
  with the borders on, which light up while the agent works,
  the API on with every level at `on` so no popup stops the take, the QEMU
  port saved as the link `board`, and `highlights.toml` from this folder,
  colors for U-Boot's output.
- **OpenCode.** Its folder is `target/demo/project`, whose `opencode.json`
  points the `maxicom` MCP server at the release build. Your own OpenCode
  config still applies: model, theme, keys. It runs `--standalone`: an
  OpenCode running as a background service starts the MCP servers itself,
  from its own config and environment, which would miss the demo's.
- **One maxicom.** Both sides share a runtime folder of their own
  (`target/demo/run`), so `maxicom mcp` only finds the demo's maxicom, never
  yours. OpenCode doesn't pass its environment to the servers it starts:
  `opencode.json` gives the folder to `maxicom mcp` itself.
- **tmux.** A server of its own (`tmux -L maxicom-demo`), so nothing reaches
  your sessions: OpenCode on the left (45%), maxicom on the right. No status
  line, and the column between the panes drawn as blanks: maxicom's border
  is enough.

## Rendering

`render` works from the take's recording, an asciicast file:

- **The cut.** What comes before `--from` becomes the GIF's first screen,
  shown at once. The take ends at `--to`, or before tmux's
  `[server exited]` otherwise. `--from` only applies to the GIF: the video
  starts at the beginning.
- **The look.** agg draws it in the guide's tokyonight-night colors and
  JetBrains Mono. Pauses longer than `--idle` (1 s) are cut.
- **The video.** agg makes a GIF of the take at `--speed` and `--font-size`
  (1 and 14), which ffmpeg turns into an H.264 MP4 at 30 frames a second.
  Its last frame becomes the poster.
- **The GIF.** Faster, smaller and with fewer frames: `--gif-speed`,
  `--gif-font-size` and `--gif-fps` (4, 12 and 6). The agent's spinners
  change the picture all the time, so each frame counts: at speed 2 and
  30 frames a second, a two-minute take made a 6 MB GIF.

The cut recordings and the full GIF stay in `target/demo-takes/render/`.

## Why not the README's video

A video stored in the repository doesn't play in a GitHub README: GitHub
only plays the videos uploaded through its web editor. So the README shows
the GIF, linked to the guide's MCP page, where the MP4 plays in a `<video>`.
