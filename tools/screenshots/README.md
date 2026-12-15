# Guide screenshots

`shots.py` makes the screenshots of the user guide (`docs/guide/images/*.png`),
and the animation at the top of the README and of the guide's introduction
(`looks-*.gif`).
It drives the real maxicom in a hidden tmux window, against fake devices, then
renders the screen as a PNG.

Because every picture comes from a script, they can all be redone after a UI
change, and they all look the same: same window size, same colors, same font.

## Requirements

Linux or macOS (the fake serial ports are ptys), with:

| Tool | For | Install |
| --- | --- | --- |
| Rust and cargo | Building maxicom | [rustup.rs](https://rustup.rs) |
| Python 3.8+ | The script; standard library only | Your system's package |
| tmux | Running maxicom in a hidden window, and capturing it | `apt install tmux` |
| [freeze](https://github.com/charmbracelet/freeze) | Rendering the captured text as an image | See below |
| ffmpeg (with ffprobe) | Drawing freeze's SVG (librsvg), cropping and scaling the images, the animation's captions (`drawtext`, libfreetype) and the GIFs | `apt install ffmpeg` |
| JetBrains Mono | The font the images are drawn in | `apt install fonts-jetbrains-mono` |
| A sans-serif font | The animation's caption titles, found with `fc-match sans:bold` (`SHOTS_SANS_FONT` names another file) | Any, DejaVu Sans on most systems |

freeze comes from Charm's apt repository (Debian, Ubuntu):

```bash
sudo mkdir -p /etc/apt/keyrings
curl -fsSL https://repo.charm.sh/apt/gpg.key | sudo gpg --dearmor -o /etc/apt/keyrings/charm.gpg
echo "deb [signed-by=/etc/apt/keyrings/charm.gpg] https://repo.charm.sh/apt/ * *" | sudo tee /etc/apt/sources.list.d/charm.list
sudo apt update && sudo apt install freeze
```

On macOS: `brew install freeze tmux ffmpeg font-jetbrains-mono`.

## Usage

From the repository's root:

```bash
python3 -I tools/screenshots/shots.py                    # every screenshot
python3 -I tools/screenshots/shots.py line-mode restore  # only these
python3 -I tools/screenshots/shots.py looks              # the README's animation
```

It builds maxicom (`cargo build`), then writes each image to
`docs/guide/images/<name>.png`. A run of all of them takes about two minutes.

A scenario that fails says why and the others go on. The script exits with an
error if one failed.

## What it does

For each scenario:

1. **A throwaway home.** `target/screenshots/<name>/` becomes `HOME`, and the
   `XDG_*` variables are unset. maxicom writes its default config files there,
   which the scenario then adjusts: `mode = "line"` with the borders on (`LINE`), a `links.toml`, a
   `triggers.toml`, past sessions in the cache.
2. **Fake devices.** A pty plays the role of a serial port, fed line by line
   by a thread: an ESP32 boot log, a board's shell, a full-screen process
   viewer. The fake port is saved as the link `esp32`, so the status bar shows
   that name instead of `/dev/pts/N`. The directory scenario also opens TCP
   ports, one listening and one closed.
3. **maxicom in tmux.** maxicom runs at 100x28 in a detached session of a tmux
   server of its own (`tmux -L maxicom-shots`). The script sends keys to it,
   like `Ctrl-a d` then `t`, and captures the pane with its colors
   (`tmux capture-pane -e`).
4. **Render.**
   - The 16 basic colors are rewritten to the tokyonight-night palette, as RGB.
   - `freeze` writes the text as an SVG, without a window frame.
   - Its backgrounds are moved onto the font's grid (see
     [Backgrounds](#good-to-know) below), and ffmpeg draws the SVG with
     librsvg.
   - ffmpeg crops the extra space freeze leaves at the bottom, and scales the
     image to 1400 px wide.

The capture and its plain-text version stay in `target/screenshots/<name>/`
(`<name>.ans`, `<name>.txt`), handy to check a scenario without opening the
image.

## Your own setup is never touched

- maxicom runs with a `HOME` under `target/`, so your config files, saved links
  and session backups aren't read or written. The script refuses to run if that
  folder isn't under `target/`.
- The tmux server is a separate one: your tmux sessions can't receive its keys.
- Recordings made by a scenario go to `~/captures` of the throwaway home.

## The scenarios

| Name | Shows | Used in |
| --- | --- | --- |
| `help` | The help popup | Introduction |
| `settings-popup` | The settings popup | Popups |
| `directory` | The directory after a test, a long `by-id` address cut and in full under the table | The directory |
| `line-settings` | The line settings popup | Links |
| `line-mode` | An ESP32 boot log with timestamps, a line being typed | Line mode |
| `terminal-mode` | A full-screen process viewer | Terminal mode |
| `copy-mode` | A selection in copy mode | Copy mode and mouse |
| `search` | A search and its matches | Search |
| `raw-side-panel` | The hex panel next to the text, at 130 columns | Raw side panel |
| `terminal-dump` | Terminal mode's dump at 16 bytes a line, an address selected and its bytes lit, at 170 columns | Raw side panel, README |
| `command-line` | The completion list | Command line |
| `triggers` | The trigger browser | Triggers |
| `record-dialog` | The recording dialog | Capture |
| `restore` | A restored session and its separator | Capture |
| `session-browser` | The session browser with past sessions | Capture |
| `status-bar` | The status bar alone, with a recording and a trigger armed | Status bar |
| `plots` | A heater's PID loop plotted next to its log, at 130 columns | Plots |
| `looks` | The animation: the board's shell in 17 looks, see [The looks animation](#the-looks-animation) | README, Introduction |
| `plots-live` | `plots` animated: the curves filling in as the log comes, a GIF | README's tour |
| `copy-mode-tour` | Copy mode animated: a search backward, its matches, a mark, a whole line copied, a GIF | README's tour |
| `triggers-firing` | A bootloader's boot: one trigger stops the autoboot, another marks the failure and shows an error, then the trigger browser, a GIF | README's tour |

The README's MCP demo isn't one of them: it's a real agent session,
recorded once by [tools/demo](../demo/README.md).

## With or without borders

maxicom starts without borders, and the images show it that way, with two
exceptions. Each one says so where it's shown:

- **Line mode** (`LINE` holds `BORDERS`): the boxes set the input line apart
  from the history.
- **The MCP demo** ([tools/demo](../demo/README.md)): the borders light up
  while the agent works.

Some of the looks have them too, named in their captions.

## Adding a scenario

Add an entry to `SCENARIOS` at the end of `shots.py`:

```python
"my-shot": lambda: scenario(
    "my-shot", [esp()], [fed(), press("C-a", "o"), wait(0.5)],
    config=LINE, links=esp_link),
```

- The devices: `esp()` for the boot log, `Pty(lines, every)` for your own feed
  (each line is sent with CR LF; `bytes` are sent as they are; a number is a
  pause, in seconds).
- The steps run in order: `fed()` waits for every device to finish its feed,
  `press(...)` sends tmux key names (`C-a`, `Enter`, `PPage`), `typed("text")`
  types text, and `wait(seconds)` waits.
- The options: `config` sets keys of `config.toml` as
  `{(section, key): "toml value"}`, with `None` for the top level. There are
  also `links`, `triggers`, `plots` (the text of `plots.toml`), `theme` (the text of
  `theme.toml`), `highlights` (the text of `highlights.toml`), `args` (in place of `esp32`), `fixtures` (past sessions), `size`, `rows`
  (a slice of the screen's rows, like `(-1, None)` for the bottom row only),
  `restore=True` to let maxicom restore, and `braille=True` for a screen with a plot
  (see below). The animation's frames use three more: `out` (where the PNG goes, in
  place of `docs/guide/images/<name>.png`), `grid=True` (see below) and `host` (the
  terminal's colors, see below).

If maxicom quits, for a config file it refuses, the scenario fails and shows
what maxicom said, instead of rendering the error.

Then reference the image in the guide:

```markdown
![What it shows, in a sentence](images/my-shot.png)
```

## Animated scenarios

A scenario becomes a GIF when its steps take frames: `docs/guide/images/<name>.gif`
in place of the PNG, 1000 px wide, dark only. There's no caption band, so the
same GIF suits every page, like the PNGs.

| Step | Takes |
| --- | --- |
| `snap(hold)` | The screen as it is now, a frame shown `hold` seconds |
| `film(seconds, every)` | A frame every `every` seconds for `seconds`, each shown as long: the GIF plays in real time |
| `keyed(hold, *keys)` | The keys pressed one by one, a frame after each |

```python
"my-film": lambda: scenario(
    "my-film", [esp()], [fed(), snap(1.2), press("C-a", "b"), snap(0.8),
                         *keyed(0.4, "k", "k"), snap(2.0)],
    config=LINE, links=esp_link, highlights=SOFT_HIGHLIGHTS),
```

- **Frames.** Each one is rendered as a screenshot, then padded at the
  bottom to the tallest (a braille frame is as tall as its text), and
  scaled. `palette_gif` puts them together, as for the looks.
- **The highlights.** The three in the README pass `SOFT_HIGHLIGHTS`: the
  default highlights with the errors in red text, not white on red.
- **Timing.** Keep a frame up long enough to read what changed. The last
  one is held longer, as the GIF loops on it.
- **The clock.** On WSL2 the system clock can step back about 1.6 s now and
  then. A line-mode frame taken across one shows a time going backwards.
  Check that the times in `target/screenshots/<name>/.cache/maxicom/sessions/*/*.times`
  only go up, and run the scenario again if not.

## The looks animation

`looks` makes `docs/guide/images/looks-*.gif`: a board's shell (`SHELL`),
the same in every frame, under 17 looks, each held 2 seconds,
looping. There's one GIF per page it's shown on, see below:

| GIF | Shown on | Picked by |
| --- | --- | --- |
| `looks-light.gif` / `looks-dark.gif` | The README, GitHub's light / dark theme | A `<picture>` tag and the system's `prefers-color-scheme` |
| `looks-day.gif` / `looks-night.gif` | The guide's introduction, its Light and Rust / Navy, Coal and Ayu themes | The `on-light` / `on-dark` classes in `docs/theme/tokyonight.css`, and `loading="lazy"` so the hidden one isn't downloaded |

- **The looks.** `LOOKS` lists them, each `look(name, title, setting,
  **options)`: the scenario's options (a `config`, a `theme`...), and the
  caption, a title and the setting it shows. `theme(...)` writes a whole
  `theme.toml` from a few RGB colors, and gives the host terminal the
  same background. `bar(left, right, center)` writes a status bar template
  from `seg(text, style)` parts.
- **The same size.** A frame is rendered with `grid=True`: freeze's canvas
  is set to the terminal's cells and padding, not to its longest line, so
  every frame has the same scale and margins. Its rows are counted in the
  capture: tmux's own status line takes one row of the session.
- **The captions.** A band under each frame, drawn by ffmpeg's `drawtext`
  once the frames are made: the title in a sans font on the left, the
  setting in JetBrains Mono on the right. It's outside the capture, so it
  doesn't look like part of the terminal.
- **A GIF per page.** The band is painted in the page's own color (GitHub's
  white or `#0d1117`, the guide's tokyonight day or night) with text colors
  for it: on its page it looks transparent. A transparent GIF can't do that:
  its transparency is all or nothing, so the letters' smoothed edges would be
  blended toward one background. `VARIANTS` holds the colors; the frames are
  made once for all four.
- **The GIFs.** ffmpeg makes one palette for all the frames, without
  dithering, so the flat colors keep their edges. Each GIF ends with the
  last frame again for 40 ms: a GIF frame's delay comes from the next one's
  time, so the last needs a frame after it.
- **The host colors.** The device's own colors (the prompt, `ls`) are the
  terminal's, not maxicom's. A theme's frame is drawn in a terminal of the
  theme's background, its cells left to the canvas so a row fills to its
  end (tmux trims a row's trailing blanks). The light theme uses
  tokyonight-day's 16 colors.
- **Powerline glyphs.** JetBrains Mono has the Powerline arrows (U+E0B0 to
  U+E0B3), the shades and the half blocks, not the Nerd Font rounded or
  slanted caps. The templates write them as TOML escapes (`\uE0B0`), and the
  text on colored blocks in RGB: `black` and `white` are the terminal's,
  and a light one turns them around.

To add a look, add a `look(...)` to `LOOKS`, run `shots.py looks`, and check
`target/screenshots/looks/*-dark.png`, one per frame.

## Good to know

- **The colors.** tmux writes the basic colors as 256-color codes, which freeze
  draws with dull xterm colors, and freeze draws the default text and
  background with its theme's dim colors. That's why the script rewrites every
  basic color, the default text and the default background as RGB before
  rendering. The palette is tokyonight-night's, from the
  [tokyonight.nvim](https://github.com/folke/tokyonight.nvim) terminal themes.
- **Long paths.** Popups that show a path in full (the session browser's
  folder) would show `target/screenshots/...`. The script shows it as
  `/home/me/...` in the image, with the same width so the popup's border stays.
- **The machine's name.** maxicom writes this machine's name in the sessions it
  records, and the session browser shows it. The past sessions the script writes
  carry it too: maxicom restores only a session of this machine, and groups
  another machine's apart. The script shows the name as `bench` in the images,
  at the same width.
- **Backgrounds.** freeze lays the backgrounds (a selection, a highlighted row) on a
  cell of 8.33 px, but draws the text in JetBrains Mono, whose characters are 8.4 px wide
  at its size: a background drifts left of its text by a cell every 125 columns, visible
  on the right of a wide shot. The script scales the backgrounds' positions and widths to
  the font's width, read from the font file, then draws the SVG with that font: it must
  be installed (`fonts-jetbrains-mono`, or `SHOTS_MONO_FONT=/path/to/JetBrainsMono-Regular.ttf`).
  Without it, the script says so and falls back to freeze's own PNG, drift included.
  freeze also draws each background half a cell too wide, into the next one: the script
  cuts each back to its cells. Without that, a row whose every cell changes color, like a
  Powerline status bar, shifts at each change.
- **Braille, for the plots.** freeze's font has no braille, which the plot's lines are
  drawn with, and freeze doesn't fall back to another font: they come out as boxes. A
  scenario with `braille=True` swaps the SVG's font for Cascadia Mono (it has braille),
  its backgrounds moved onto that font's grid in the same way. The font
  is Windows Terminal's under WSL (`/mnt/c/Windows/Fonts`), `fonts-cascadia-code` on
  Debian and Ubuntu, `~/Library/Fonts` on macOS, or any monospace font with braille
  given as `SHOTS_BRAILLE_FONT=/path/to/font.ttf`. Without one, that scenario fails and
  says so.
- **The fake ports are ptys.** Where maxicom shows a port's path or name (the
  directory, the session browser, the restore separator), it reads
  `/dev/pts/N` or `N`, where a board would give `ttyUSB0`.

## Note

omg Claude thanks for this -- Pierre
