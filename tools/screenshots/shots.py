#!/usr/bin/env python3
"""shots.py [NAME...]: the guide's screenshots, made by driving maxicom in tmux.

Each scenario runs maxicom on fake devices (ptys fed by threads, a TCP listener) with a
throwaway HOME under target/screenshots/, on a tmux server of its own, sends keys, captures
the pane in color, then renders it: tokyonight-night colors, freeze, the bottom trimmed,
1400 px wide, into docs/guide/images/<name>.png. See README.md next to this file.
"""

import os
import pty
import random
import re
import shutil
import socket
import subprocess
import sys
import threading
import time
from datetime import datetime, timedelta

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
WORK = f"{REPO}/target/screenshots"  # every run's HOME is a folder in it, never the real one
IMAGES = f"{REPO}/docs/guide/images"
BIN = f"{REPO}/target/debug/maxicom"
SERVER = "maxicom-shots"  # a tmux server of its own: nothing reaches the user's sessions
COLS, ROWS = 100, 28
# the past sessions are this machine's, as restore and the browser's groups need: its name
# is shown as SHOWN_HOST in the images (`as_bench`)
HOST = socket.gethostname()
SHOWN_HOST = "bench"


# ---- tmux, only ever on the SERVER server, exact targets ----

def tmux(*args, check=True):
    return subprocess.run(["tmux", "-L", SERVER, *args], capture_output=True, text=True,
                          check=check)


def alive():
    return tmux("has-session", "-t", "=shots", check=False).returncode == 0


def keys(*names):
    if not alive():
        raise RuntimeError("the maxicom session is gone")
    for name in names:
        tmux("send-keys", "-t", "=shots:", name)
        time.sleep(0.25)


def text(literal):
    tmux("send-keys", "-t", "=shots:", "-l", literal)
    time.sleep(0.4)


# ---- fake devices ----

class Pty:
    """A fake serial port: its feed is written once `start` is called, what comes in is read.
    A number in the feed is a pause, in seconds"""

    def __init__(self, feed=(), every=0.08):
        self.master, slave = pty.openpty()
        self.path = os.ttyname(slave)
        self.slave = slave
        self.feed, self.every = list(feed), every
        self.done = threading.Event()

    def start(self):
        threading.Thread(target=self._write, daemon=True).start()
        threading.Thread(target=self._drain, daemon=True).start()

    def _write(self):
        for chunk in self.feed:
            if isinstance(chunk, (int, float)):
                time.sleep(chunk)
                continue
            data = chunk if isinstance(chunk, bytes) else (chunk + "\r\n").encode()
            os.write(self.master, data)
            time.sleep(self.every)
        self.done.set()

    def _drain(self):
        while True:
            try:
                os.read(self.master, 4096)
            except OSError:
                time.sleep(0.2)


def tcp_listener():
    """A port that accepts and keeps connections: a test reads it as reachable"""
    server = socket.socket()
    server.bind(("127.0.0.1", 0))
    server.listen()

    def serve():
        held = []
        while True:
            conn, _ = server.accept()
            held.append(conn)

    threading.Thread(target=serve, daemon=True).start()
    return server.getsockname()[1]


def closed_port():
    probe = socket.socket()
    probe.bind(("127.0.0.1", 0))
    port = probe.getsockname()[1]
    probe.close()
    return port


# ---- feeds ----

G, Y, R, N = "\x1b[0;32m", "\x1b[0;33m", "\x1b[0;31m", "\x1b[0m"
ESP_BOOT = [
    "ets Jul 29 2019 12:21:46",
    "rst:0x1 (POWERON_RESET),boot:0x13 (SPI_FAST_FLASH_BOOT)",
    "load:0x3fff0030,len:7112",
    "entry 0x40080674",
    f"{G}I (29) boot: ESP-IDF v5.2.1 2nd stage bootloader{N}",
    f"{G}I (29) boot: compile time Oct 28 2026 14:02:11{N}",
    f"{G}I (412) cpu_start: Pro cpu start user code{N}",
    f"{G}I (418) cpu_start: cpu freq: 240000000 Hz{N}",
    f"{G}I (431) heap_init: At 3FFAE6E0 len 00001920 (6 KiB): DRAM{N}",
    f"{G}I (512) wifi:mode : sta (24:6f:28:a1:3c:90){N}",
    f"{Y}W (1523) wifi:Haven't to connect to a suitable AP now!{N}",
    f"{G}I (2104) wifi:connected with lab-iot, aid = 3, channel 6{N}",
    f"{G}I (3120) esp_netif_handler: sta ip: 192.168.1.42{N}",
    f"{G}I (3125) app: sensor ready, sampling every 1000 ms{N}",
    f"{G}I (4125) app: temp=21.4C hum=48%{N}",
    f"{R}E (5130) i2c: i2c_master_cmd_begin(1480): I2C bus timeout{N}",
    f"{Y}W (5131) app: sensor read failed, retrying{N}",
    f"{G}I (6126) app: temp=21.5C hum=47%{N}",
    f"{G}I (7126) app: temp=21.5C hum=47%{N}",
]
ESP_MORE = [f"{G}I ({8126 + 1000 * i}) app: temp=21.{5 + i % 3}C hum=4{7 - i % 2}%{N}"
            for i in range(4)]

def pid_feed(samples=300):
    """A heater's PID loop logging each step: the setpoint steps up then down, the temperature
    overshoots and settles, the output saturates then eases. Other log lines come between
    them, which the plot's `line_contains` skips"""
    rng = random.Random(7)
    temp, integral, prev = 22.0, 0.0, 0.0
    delayed = [0.0] * 8  # the heater's dead time, in steps
    lines = ESP_BOOT[:14]
    for i in range(samples):
        setpoint = 40.0 if i < 40 else 65.0 if i < 170 else 50.0
        err = setpoint - temp
        integral = max(-400.0, min(400.0, integral + err))
        out = max(0.0, min(100.0, 4.0 * err + 0.3 * integral + 2.0 * (err - prev)))
        prev = err
        delayed.append(out)
        temp += 0.03 * delayed.pop(0) - 0.035 * (temp - 22.0) + rng.gauss(0, 0.12)
        ms = 4200 + 100 * i
        lines.append(f"{G}I ({ms}) pid: setpoint={setpoint:.1f} temp={temp:.2f}C "
                     f"out={out:.0f}%{N}")
        if i % 60 == 30:
            lines.append(f"{G}I ({ms + 40}) mqtt: published heater/state (42 bytes){N}")
    return lines


PLOTS = """[pid]
separator = "="
keys = ["setpoint", "temp", "out"]
line_contains = "pid:"
window = 300
colors = { setpoint = "Yellow", temp = "LightRed" }
"""

PROMPT = "\x1b[1;32mroot@gateway\x1b[0m:\x1b[1;34m~\x1b[0m# "
BD, CY = "\x1b[1;34m", "\x1b[1;36m"
SHELL = [
    "",
    "Welcome to Buildroot 2026.02",
    "gateway login: root",
    "Password:",
    PROMPT + "uname -a",
    "Linux gateway 6.6.52 #1 SMP PREEMPT Tue Oct 28 14:02:11 CET 2026 armv7l GNU/Linux",
    PROMPT + "ip -br -c addr",
    "lo               UNKNOWN        \x1b[35m127.0.0.1\x1b[0m/8 \x1b[34m::1\x1b[0m/128",
    "\x1b[36meth0            \x1b[0m \x1b[32mUP            \x1b[0m \x1b[35m192.168.1.42\x1b[0m/24"
    " \x1b[34mfe80::2c1:41ff:fe0a:91b2\x1b[0m/64",
    "\x1b[36mwlan0           \x1b[0m \x1b[31mDOWN          \x1b[0m",
    PROMPT + "ls --color /",
    f"{CY}bin{N}  {BD}dev{N}  {BD}etc{N}  {BD}home{N}  {CY}lib{N}  {BD}media{N}  {BD}mnt{N}  "
    f"{BD}opt{N}  {BD}proc{N}  {BD}root{N}  {BD}run{N}  {CY}sbin{N}  {BD}sys{N}  "
    f"\x1b[30;42mtmp{N}  {BD}usr{N}  {BD}var{N}",
    PROMPT + "dmesg | tail -4",
    "\x1b[32m[    2.114233]\x1b[0m cp210x 1-1:1.0: cp210x converter detected",
    "\x1b[32m[    2.118410]\x1b[0m usb 1-1: cp210x converter now attached to ttyUSB0",
    "\x1b[32m[    3.402117]\x1b[0m IPv4: ADDRCONF(NETDEV_CHANGE): eth0: link becomes ready",
    "\x1b[32m[   12.990054]\x1b[0m random: crng init done",
    PROMPT + "uptime",
    " 14:22:05 up 3 days,  2:41,  1 user,  load average: 0.08, 0.03, 0.01",
    PROMPT.encode(),
]


def top_screen(cols=99, rows=26):
    """A full-screen process viewer, drawn with cursor moves, for terminal mode"""
    out = ["\x1b[?1049h\x1b[H\x1b[2J"]

    def at(row, line):
        out.append(f"\x1b[{row};1H{line}")

    def meter(label, used, kernel, total_width, right):
        inner = total_width - len(label) - 2
        bar_n = used + kernel
        shown = right.rjust(inner - bar_n) if inner - bar_n > len(right) else ""
        return (f"\x1b[36m{label}\x1b[1;37m[\x1b[0;32m{'|' * used}\x1b[31m{'|' * kernel}"
                f"\x1b[90m{shown}\x1b[1;37m]\x1b[0m")

    half = 46
    at(1, "  " + meter("0", 14, 4, half, "23.4%") + "   \x1b[36mTasks: \x1b[1;37m38\x1b[0;36m, "
       "\x1b[1;37m52\x1b[0;36m thr; \x1b[1;32m1\x1b[0;36m running\x1b[0m")
    at(2, "  " + meter("1", 6, 2, half, "9.8%") + "   \x1b[36mLoad average: \x1b[1;37m0.42 "
       "\x1b[0;37m0.31 \x1b[90m0.18\x1b[0m")
    at(3, "  " + meter("Mem", 12, 0, half, "212M/1.94G") + "   \x1b[36mUptime: "
       "\x1b[1;37m3 days, 02:41:12\x1b[0m")
    at(4, "  " + meter("Swp", 0, 0, half, "0K/0K"))
    header = "    PID USER       PRI  NI  VIRT   RES   SHR S  CPU% MEM%   TIME+  Command"
    at(6, "\x1b[30;42m" + header.ljust(cols) + "\x1b[0m")
    procs = [
        (412, "root", "S", 11.2, 2.1, "1:22.41", "/usr/bin/sensor-daemon --rate 1000"),
        (377, "mosquitto", "S", 2.0, 0.6, "0:41.07", "/usr/sbin/mosquitto -c /etc/mosquitto.conf"),
        (1022, "root", "R", 1.3, 0.2, "0:00.85", "top"),
        (298, "root", "S", 0.7, 0.3, "0:12.30", "/usr/sbin/dropbear -R"),
        (1, "root", "S", 0.0, 0.1, "0:03.12", "/sbin/init"),
        (211, "root", "S", 0.0, 0.1, "0:00.44", "/sbin/syslogd -n"),
        (214, "root", "S", 0.0, 0.0, "0:00.21", "/sbin/klogd -n"),
        (256, "root", "S", 0.0, 0.1, "0:01.77", "udhcpc -i eth0 -b"),
        (301, "root", "S", 0.0, 0.0, "0:00.09", "/usr/sbin/crond -f"),
        (318, "ntp", "S", 0.0, 0.2, "0:02.58", "/usr/sbin/ntpd -g -n"),
        (1004, "root", "S", 0.0, 0.1, "0:00.31", "-sh"),
    ]
    for i, (pid, user, state, cpu, mem, cputime, cmd) in enumerate(procs):
        line = (f"{pid:7d} {user:<9.9s}   20   0 {pid * 13 % 9000 + 2100:5d}K "
                f"{pid * 7 % 4000 + 900:5d}K {pid * 3 % 2000 + 400:5d}K {state} "
                f"{cpu:5.1f} {mem:4.1f} {cputime:>8s}  {cmd}")
        if i == 0:
            at(7 + i, "\x1b[30;46m" + line.ljust(cols) + "\x1b[0m")
        else:
            color = "\x1b[1;32m" if state == "R" else ""
            at(7 + i, f"{color}{line}\x1b[0m")
    fkeys = ["Help", "Setup", "Search", "Filter", "Tree", "SortBy", "Nice -", "Nice +",
             "Kill", "Quit"]
    bar = "".join(f"\x1b[0mF{n + 1}\x1b[30;46m{label:<6s}" for n, label in enumerate(fkeys))
    at(rows, bar + "\x1b[30;46m" + " " * 8 + "\x1b[0m")
    at(rows, "")
    return ["".join(out).encode()]


# ---- sessions written by hand, for the session browser and the restore ----

def session(cache, started, port, lines, ended=None, meta=True, baud=115200):
    """A past session folder; its end is the .raw's modified time"""
    tag = re.sub(r"[^A-Za-z0-9.-]", "_", port.rstrip("/").split("/")[-1])
    stem = f"{started:%Y%m%d_%H%M%S}{started.microsecond // 1000:03d}_{tag}"
    folder = f"{cache}/maxicom/sessions/{stem}"
    os.makedirs(folder, exist_ok=True)
    raw = "".join(line + "\r\n" for line in lines).encode()
    open(f"{folder}/{stem}.raw", "wb").write(raw)
    ms = int(started.timestamp() * 1000)
    open(f"{folder}/{stem}.times", "w").write(f"0 {ms}\n")
    plain = [re.sub(r"\x1b\[[0-9;]*m", "", line) for line in lines]
    stamp = started.strftime("[%H:%M:%S.%f")[:-3] + "]"
    open(f"{folder}/{stem}.log", "w").write("".join(f"{stamp} {line}\n" for line in plain))
    if meta:
        open(f"{folder}/{stem}.meta", "w").write(
            f'version = 1\nstarted = {int(started.timestamp())}\n\n[device]\nhost = "{HOST}"\n'
            f'port = "{port}"\n'
            + ("" if port.startswith("tcp://") else
               f'baud = {baud}\nchar_size = "bits8"\nparity = "none"\nstop_bits = "one"\n')
            + 'encoding = "utf8"\n\n[text]\n'
            f'timestamp = "[%H:%M:%S%.3f]"\ntx_mark = "> "\n\n[terminal]\nrows = 25\ncols = 98\n')
    end = (ended or started + timedelta(minutes=40)).timestamp()
    os.utime(f"{folder}/{stem}.raw", (end, end))


# ---- config ----

def set_key(toml, section, key, value):
    """`key = value` in `[section]` (None: the top level), replaced or added. A value written
    over several lines (between ''') is replaced whole, and its lines, which can start with
    `[` (a status bar template), are never read as a section"""
    lines = toml.split("\n")
    # each key's first and last line, and where each section starts, outside the long values
    keys, sections, i = [], {None: 0}, 0
    while i < len(lines):
        line = lines[i]
        last = i
        if line.count("'''") == 1:
            last = next(j for j in range(i + 1, len(lines)) if "'''" in lines[j])
        if re.match(r"\[[^\]]+\]\s*$", line):
            sections[line.strip()[1:-1]] = i + 1
            keys.append((None, i, i))
        else:
            keys.append((line, i, last))
        i = last + 1
    start = sections[section]
    for line, first, last in keys:
        if first < start:
            continue
        if line is None:  # the next section
            break
        if re.match(rf"{re.escape(key)}\s*=", line):
            lines[first:last + 1] = [f"{key} = {value}"]
            return "\n".join(lines)
    lines.insert(start, f"{key} = {value}")
    return "\n".join(lines)


def prepare(run, config, links, triggers, plots=None, theme=None, highlights=None):
    env = {k: v for k, v in os.environ.items() if not k.startswith("XDG_")}
    env["HOME"] = run
    # the first start writes the default files
    subprocess.run([BIN, "--cache-dir"], env=env, capture_output=True, check=True)
    path = f"{run}/.config/maxicom/config.toml"
    toml = open(path).read()
    toml = set_key(toml, "capture", "dir", '"~/captures"')  # HOME is the run folder
    toml = set_key(toml, "screenshot", "dir", '"~/captures"')
    for (section, key), value in config.items():
        toml = set_key(toml, section, key, value)
    open(path, "w").write(toml)
    if links:
        open(f"{run}/.config/maxicom/links.toml", "w").write(links)
    if triggers:
        open(f"{run}/.config/maxicom/triggers.toml", "w").write(triggers)
    if plots:
        open(f"{run}/.config/maxicom/plots.toml", "w").write(plots)
    if theme:
        open(f"{run}/.config/maxicom/theme.toml", "w").write(theme)
    if highlights:
        open(f"{run}/.config/maxicom/highlights.toml", "w").write(highlights)
    return env


# ---- render ----

class Host:
    """The terminal maxicom runs in, as a picture draws it: its 16 colors, its default text and
    background, as RRGGBB"""

    def __init__(self, palette, fg, bg):
        self.palette, self.bg_hex = palette, bg
        self.fg, self.bg = ["2", *channels(fg)], ["2", *channels(bg)]


def channels(h):
    return [str(int(h[0:2], 16)), str(int(h[2:4], 16)), str(int(h[4:6], 16))]


# tokyonight-night's, every picture's but a light theme's
NIGHT = Host(["15161e", "f7768e", "9ece6a", "e0af68", "7aa2f7", "bb9af7", "7dcfff", "a9b1d6",
              "414868", "ff899d", "9fe044", "faba4a", "8db0ff", "c7a9ff", "a4daff", "c0caf5"],
             "c0caf5", "1a1b26")
# tokyonight-day's colors on a cream background, for a light theme (MAX-309)
DAY = Host(["e9e9ed", "f52a65", "587539", "8c6c3e", "2e7de9", "9854f1", "007197", "6172b0",
            "a1a6c5", "f52a65", "587539", "8c6c3e", "2e7de9", "9854f1", "007197", "3760bf"],
           "3760bf", "fdf6e3")


def rgb(n, ground, host):
    return [ground, "2", *channels(host.palette[n])]


def state_sgr(state):
    """The SGR of `state`, whole: freeze ignores reverse video and keeps the previous background
    on 49, so the colors are written out, swapped while reversed. The UI's background is left
    out: freeze draws each background half a character too wide, which would cut into the next
    colored one"""
    fg, bg = state["fg"], state["bg"]
    if state["reverse"]:
        fg, bg = bg, fg
    background = [] if bg == state["host"].bg else ["48"] + bg
    return "\x1b[" + ";".join(["0", *state["attrs"], "38", *fg, *background]) + "m"


def recolor_sgr(match, state):
    """One SGR read into `state`, with the theme's colors, and written back whole"""
    p, i = match.group(1).split(";"), 0
    undone = {"22": ["1", "2"], "23": ["3"], "24": ["4"], "25": ["5"], "29": ["9"]}
    while i < len(p):
        v = p[i]
        ground = {"38": "fg", "48": "bg"}.get(v)
        if ground and i + 2 < len(p) and p[i + 1] == "5" and int(p[i + 2]) < 16:
            state[ground] = rgb(int(p[i + 2]), v, state["host"])[1:]
            i += 3
            continue
        if ground and i + 1 < len(p) and p[i + 1] in ("2", "5"):
            n = 5 if p[i + 1] == "2" else 3
            state[ground] = p[i + 1:i + n]
            i += n
            continue
        if v.isdigit() and (30 <= int(v) <= 37 or 40 <= int(v) <= 47):
            state["fg" if int(v) < 40 else "bg"] = rgb(int(v) % 10, "", state["host"])[1:]
        elif v.isdigit() and (90 <= int(v) <= 97 or 100 <= int(v) <= 107):
            state["fg" if int(v) < 100 else "bg"] = rgb(int(v) % 10 + 8, "",
                                                        state["host"])[1:]
        elif v == "39":
            state["fg"] = state["host"].fg
        elif v == "49":
            state["bg"] = state["host"].bg
        elif v == "7":
            state["reverse"] = True
        elif v == "27":
            state["reverse"] = False
        elif v in undone:
            state["attrs"] = [a for a in state["attrs"] if a not in undone[v]]
        elif v in ("", "0"):
            state.update(fg=state["host"].fg, bg=state["host"].bg, reverse=False, attrs=[])
        elif v not in state["attrs"]:
            state["attrs"].append(v)
        i += 1
    return state_sgr(state)


def recolor(ansi, host=NIGHT):
    """The capture with the theme's colors. tmux only writes a color when it changes, so a line
    can start in the color of the line before: each line starts with the colors in use"""
    state = {"fg": host.fg, "bg": host.bg, "reverse": False, "attrs": [], "host": host}
    lines = []
    for line in ansi.rstrip("\n").split("\n"):
        start = state_sgr(state)
        lines.append(start + re.sub(r"\x1b\[([0-9;]*)m", lambda m: recolor_sgr(m, state), line))
    return "\n".join(lines)


def trim_and_scale(src, dst, width=1400):
    """Crops the extra bottom freeze adds, so it matches the top margin"""
    probe = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
                            "stream=width,height", "-of", "csv=p=0", src],
                           capture_output=True, text=True, check=True)
    w, h = map(int, probe.stdout.strip().split(","))
    raw = subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", "-i", src, "-f",
                          "rawvideo", "-pix_fmt", "rgb24", "-"], capture_output=True,
                         check=True).stdout
    bg = raw[0:3]

    def busy(y):
        row = raw[y * w * 3:(y + 1) * w * 3]
        return any(row[x:x + 3] != bg for x in range(0, len(row), 6))

    top = next(y for y in range(h) if busy(y))
    bottom = next(y for y in range(h - 1, -1, -1) if busy(y))
    height = min(h, bottom + 1 + top)
    subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", "-y", "-i", src, "-vf",
                    f"crop={w}:{height}:0:0,scale={width}:-1", dst], check=True)


def as_user_home(ansi, run):
    """The run folder, shown in full by a popup, as /home/me: same width, so the box stays"""
    sessions = f"{run}/.cache/maxicom/sessions"

    def fix(match):
        token = match.group(0)
        # a popup cuts a long path: the session browser's folder, cut, is shown whole
        full = sessions if sessions.startswith(token) else token
        shown = full.replace(run, "/home/me")
        return shown[:len(token)].ljust(len(token))
    return re.sub(re.escape(REPO) + r"[^ │\x1b]*", fix, ansi)


# monospace fonts with the braille block, for the plot's dots: Windows Terminal's (WSL), the
# Debian / Ubuntu package fonts-cascadia-code, macOS; SHOTS_BRAILLE_FONT names another file
BRAILLE_FONTS = ["/mnt/c/Windows/Fonts/CascadiaMono.ttf",
                 "/usr/share/fonts/truetype/cascadia-code/CascadiaMono.ttf",
                 os.path.expanduser("~/Library/Fonts/CascadiaMono.ttf")]
# freeze's own font, installed for librsvg to draw the SVG with
MONO_FONTS = ["/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf",
              os.path.expanduser("~/.local/share/fonts/JetBrainsMono-Regular.ttf"),
              os.path.expanduser("~/Library/Fonts/JetBrainsMono-Regular.ttf"),
              "/Library/Fonts/JetBrainsMono-Regular.ttf"]
FONT_SIZE = 14
# the cell freeze lays its backgrounds on, read in its SVG: narrower than the font's characters
# (8.4 px for JetBrains Mono at 14), so a background drifts left of its text by a cell every
# 125 columns
FREEZE_CELL = 25 / 3
PAD = 10
LINE_HEIGHT = 1.2


def font_file(env, candidates, missing):
    given = os.environ.get(env)
    path = given or next((f for f in candidates if os.path.exists(f)), None)
    if not path or not os.path.exists(path):
        raise RuntimeError(missing)
    return path


def font_family(path):
    """A font file's family name; a variable font lists it once per instance"""
    return subprocess.run(["fc-query", "-f", "%{family[0]}\n", path], capture_output=True,
                          text=True, check=True).stdout.split("\n")[0]


def char_width(path):
    """A monospace font's character width in em: its OS/2 average width, every character's in
    a monospace font, over its head's units per em"""
    data = open(path, "rb").read()
    tables = {}
    for i in range(int.from_bytes(data[4:6], "big")):
        entry = data[12 + 16 * i:28 + 16 * i]
        tables[entry[:4]] = int.from_bytes(entry[8:12], "big")
    units = int.from_bytes(data[tables[b"head"] + 18:tables[b"head"] + 20], "big")
    width = int.from_bytes(data[tables[b"OS/2"] + 2:tables[b"OS/2"] + 4], "big")
    return width / units


def on_text_grid(svg, advance):
    """freeze's backgrounds, and the canvas, moved from its cell to the font's: each lines up
    with its text in every column. freeze draws each background half a cell too wide, into
    the next one, the one on its left drawn last: each is cut back to its cells, or a row whose
    every cell changes color (Powerline arrows, shades) shifts at each change (MAX-309)"""
    scale = advance / FREEZE_CELL

    def fix(match):
        tag = match.group(0)
        x = float(re.search(r' x="([0-9.]+)px"', tag).group(1))
        if x == 0:  # the canvas
            return tag
        cells = float(re.search(r' width="([0-9.]+)px"', tag).group(1)) / FREEZE_CELL
        width = max(cells - 0.5, 0) * advance if cells >= 1 else cells * advance
        tag = re.sub(r' x="[0-9.]+px"', f' x="{PAD + (x - PAD) * scale:.3f}px"', tag)
        return re.sub(r' width="[0-9.]+px"', f' width="{width:.3f}px"', tag)

    svg = re.sub(r"<rect[^>]*>", fix, svg)
    old = float(re.search(r'<svg width="([0-9.]+)"', svg).group(1))
    new = f"{PAD + (old - PAD) * scale:.2f}"
    svg = svg.replace(f'<svg width="{old:.2f}"', f'<svg width="{new}"', 1)
    return svg.replace(f'<rect width="{old:.2f}"', f'<rect width="{new}"', 1)


def freeze_svg(ans, png, run, font, grid=None, host=NIGHT):
    """freeze's SVG in `font`, its backgrounds on the font's grid (see FREEZE_CELL), drawn by
    ffmpeg's librsvg, which finds the font through a fontconfig file of the run's. With `grid`,
    `(cols, rows)`, the canvas is exactly that many cells and the padding: freeze sizes it to
    the longest line, so frames of a GIF would be scaled differently"""
    svg = png[:-4] + ".svg"
    subprocess.run(["freeze", ans, "--language", "ansi", "--theme", "tokyonight-night", "-o",
                    svg, "--window=false", "--padding", str(PAD), "--margin", "0",
                    "--font.size", str(FONT_SIZE), "--line-height", str(LINE_HEIGHT)],
                   stdin=subprocess.DEVNULL, capture_output=True, check=True, timeout=60)
    text = open(svg).read().replace('font-family="JetBrains Mono"',
                                    f'font-family="{font_family(font)}"')
    text = on_text_grid(text, char_width(font) * FONT_SIZE)
    # the canvas in the host's background, which the cells in it leave to the canvas
    text = re.sub(r'(<rect width="[0-9.]+" height="[0-9.]+" fill=")#[0-9a-fA-F]{6}"',
                  rf'\g<1>#{host.bg_hex}"', text, count=1)
    if grid:
        old = re.search(r'<svg width="([0-9.]+)" height="([0-9.]+)"', text).groups()
        size = (f"{2 * PAD + grid[0] * char_width(font) * FONT_SIZE:.2f}",
                f"{2 * PAD + grid[1] * FONT_SIZE * LINE_HEIGHT:.2f}")
        for tag in ("<svg", "<rect"):
            text = text.replace(f'{tag} width="{old[0]}" height="{old[1]}"',
                                f'{tag} width="{size[0]}" height="{size[1]}"', 1)
    open(svg, "w").write(text)
    conf = f"{run}/fonts.conf"
    open(conf, "w").write(
        '<?xml version="1.0"?>\n<!DOCTYPE fontconfig SYSTEM "fonts.dtd">\n<fontconfig>\n'
        '  <include ignore_missing="yes">/etc/fonts/fonts.conf</include>\n'
        f'  <dir>{os.path.dirname(font)}</dir>\n  <cachedir>{run}/fontcache</cachedir>\n'
        '</fontconfig>\n')
    subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", "-y", "-width", "2800",
                    "-keep_ar", "1", "-i", svg, png], env={**os.environ, "FONTCONFIG_FILE": conf},
                   check=True, timeout=120)


def as_bench(ansi):
    """This machine's name, in the sessions maxicom records and the past ones the script
    writes, as SHOWN_HOST: the same width, so the popup's columns stay"""
    real = HOST
    shown = SHOWN_HOST[:len(real)].ljust(len(real))
    # a word of its own, or right after a color's escape sequence
    word = rf"(?:(?<=\x1b\[[0-9;]m)|(?<=[0-9;]{{2}}m)|(?<![\w.-])){re.escape(real)}(?![\w.-])"
    return re.sub(word, shown, ansi) if real else ansi


def whole_bar(ansi):
    """The status bar's last blank, which tmux trims, given back when the bar has a background:
    without it the band stops inside its last character"""
    lines = ansi.rstrip("\n").split("\n")
    if "48;" in lines[-1]:
        lines[-1] += " "
    return "\n".join(lines) + "\n"


def render(name, ansi, run, rows=None, braille=False, out=None, grid=None, host=NIGHT):
    ansi = whole_bar(as_bench(as_user_home(ansi, run)))
    if rows:
        ansi = "\n".join(ansi.rstrip("\n").split("\n")[rows[0]:rows[1]])
    if grid:
        # the pane's rows, one fewer than the session's: tmux's own status line takes one
        grid = (grid[0], len(ansi.removesuffix("\n").split("\n")))
    open(f"{run}/{name}.ans", "w").write(ansi)
    open(f"{run}/{name}.tn.ans", "w").write(recolor(ansi, host))
    png = f"{run}/{name}.png"
    if braille:
        # freeze's font has no braille and freeze doesn't fall back: another font's
        font = font_file("SHOTS_BRAILLE_FONT", BRAILLE_FONTS,
                         "no monospace font with braille: install fonts-cascadia-code, or "
                         "set SHOTS_BRAILLE_FONT to one")
        freeze_svg(f"{run}/{name}.tn.ans", png, run, font)
    else:
        try:
            font = font_file("SHOTS_MONO_FONT", MONO_FONTS, "no JetBrains Mono")
            freeze_svg(f"{run}/{name}.tn.ans", png, run, font, grid, host)
        except RuntimeError:
            print(f"{name}: JetBrains Mono not found (fonts-jetbrains-mono, or set "
                  "SHOTS_MONO_FONT): freeze's PNG, its backgrounds off their text on the right")
            subprocess.run(["freeze", f"{run}/{name}.tn.ans", "--language", "ansi", "--theme",
                            "tokyonight-night", "-o", png, "--window=false", "--padding",
                            str(PAD), "--margin", "0", "--font.size", str(FONT_SIZE),
                            "--line-height", str(LINE_HEIGHT)], stdin=subprocess.DEVNULL,
                           capture_output=True, check=True, timeout=60)
    out = out or f"{IMAGES}/{name}.png"
    os.makedirs(os.path.dirname(out), exist_ok=True)
    if grid:
        # the canvas is the grid already: the same margins all around, nothing to crop
        subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", "-y", "-i", png, "-vf",
                        "scale=1400:-1", out], check=True)
    else:
        trim_and_scale(png, out)


# ---- scenarios ----

# maxicom starts without borders, and so do the images, but for the line mode ones, where the
# boxes set the input apart from the history, and the MCP demo (tools/demo), where they light up
BORDERS = {("ui", "show_borders"): "true", ("ui.status_bar", "layout"): '"border"'}
LINE = {(None, "mode"): '"line"', (None, "show_timestamps"): "true", **BORDERS}


def esp_link(devices):
    return f'[[link]]\nname = "esp32"\naddress = "{devices[0].path}"\n'


def scenario(name, devices, steps, *, config=None, links=None, triggers=None, plots=None,
             args=None, restore=False, rows=None, fixtures=None, size=(COLS, ROWS),
             braille=False, theme=None, out=None, grid=False, host=NIGHT, highlights=None):
    run = f"{WORK}/{name}"
    if not os.path.isabs(run) or not run.startswith(f"{REPO}/target/"):
        sys.exit(f"refusing: {run} isn't under target/")  # it becomes HOME
    shutil.rmtree(run, ignore_errors=True)
    os.makedirs(f"{run}/rec")
    SNAPS.clear()
    env = prepare(run, config or {}, links(devices) if callable(links) else links, triggers,
                  plots, theme, highlights)
    if fixtures:
        fixtures(f"{run}/.cache", devices)
    argv = [BIN, *(args(devices) if callable(args) else args or ["esp32"])]
    if not restore:
        argv.append("--no-restore")
    envs = "-u XDG_CONFIG_HOME -u XDG_CACHE_HOME -u XDG_DATA_HOME HOME=" + run
    tmux("kill-server", check=False)
    tmux("new-session", "-d", "-s", "shots", "-x", str(size[0]), "-y", str(size[1]),
         f"cd {run} && env {envs} {' '.join(argv)}; echo EXIT=$?; sleep 60")
    time.sleep(1.5)
    for dev in devices:
        dev.start()
    try:
        for step in steps:
            step(devices)
        if not alive():
            raise RuntimeError("the maxicom session is gone")
        ansi = tmux("capture-pane", "-e", "-p", "-t", "=shots:").stdout
        # maxicom quit (a config it refused): the pane shows why, then the exit code
        if "EXIT=" in ansi:
            said = re.sub(r"\x1b\[[0-9;]*m", "", ansi).strip()
            raise RuntimeError(f"maxicom quit:\n{said}")
    finally:
        tmux("send-keys", "-t", "=shots:", "C-q", check=False)
        time.sleep(0.3)
        tmux("kill-server", check=False)
    if SNAPS:
        film_gif(name, run, braille, size if grid else None, host)
    else:
        render(name, ansi, run, rows, braille, out, size if grid else None, host)
    plain = re.sub(r"\x1b\[[0-9;]*m", "", ansi)
    open(f"{run}/{name}.txt", "w").write(plain)
    print(f"{name}: done")


SNAPS = []  # the frames the running scenario's `snap` steps took: (capture, seconds shown)


def palette_gif(pngs, holds, gif):
    """`gif` of `pngs` (all the same size), each shown its `holds` seconds, looping. One
    palette for all frames, no dithering: a flat UI keeps its edges"""
    # next to the frames, under target/
    listing = f"{os.path.dirname(pngs[0])}/{os.path.basename(gif)}.frames.txt"
    # the last frame's delay comes from the next one's time: the file once more, which stays
    # as a last frame of 40 ms, the same picture
    with open(listing, "w") as f:
        for png, hold in zip(pngs + pngs[-1:], holds + holds[-1:]):
            f.write(f"file '{png}'\nduration {hold}\n")
    shape = ("split[a][b];[a]palettegen=stats_mode=full:reserve_transparent=0[p];"
             "[b][p]paletteuse=dither=none")
    subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", "-y", "-f", "concat", "-safe",
                    "0", "-i", listing, "-vf", shape, "-loop", "0", gif], check=True)


def film_gif(name, run, braille, grid, host, width=1000):
    """docs/guide/images/<name>.gif of the scenario's SNAPS: each rendered as a screenshot,
    padded at the bottom to the tallest in the first one's corner color (braille frames are
    sized by their text), scaled to `width`"""
    pngs = []
    for i, (ansi, _) in enumerate(SNAPS):
        pngs.append(f"{run}/frame-{i:03d}.out.png")
        render(f"frame-{i:03d}", ansi, run, None, braille, pngs[-1], grid, host)
    heights = [int(subprocess.run(
        ["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=height",
         "-of", "csv=p=0", png], capture_output=True, text=True, check=True).stdout)
        for png in pngs]
    corner = subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", "-i", pngs[0], "-vf",
                             "crop=1:1:0:0", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
                            capture_output=True, check=True).stdout.hex()
    sized = []
    for png in pngs:
        sized.append(png.replace(".out.png", ".sized.png"))
        subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", "-y", "-i", png, "-vf",
                        f"pad=iw:{max(heights)}:0:0:0x{corner},scale={width}:-1", sized[-1]],
                       check=True)
    gif = f"{IMAGES}/{name}.gif"
    palette_gif(sized, [hold for _, hold in SNAPS], gif)
    print(f"{name}: {len(sized)} frames, {os.path.getsize(gif) // 1024} KiB")


# the caption band under each frame of a GIF
BAND_HEIGHT, BAND_SIZE = 60, 22
# one GIF per page it's shown on: the band in the page's own background, so it looks
# transparent, its text in colors for it (a transparent GIF can't: its 1-bit alpha leaves the
# letters' smoothed edges blended toward one background). GitHub's light and dark, the
# guide's tokyonight day and night (docs/theme/tokyonight.css). `suffix`, band, title, setting
VARIANTS = [("-light", "ffffff", "1f2328", "0969da"), ("-dark", "0d1117", "e6edf3", "4493f8"),
            ("-day", "e1e2e7", "3760bf", "387068"), ("-night", "1a1b26", "c0caf5", "73daca")]


def animate(name, frames, hold=2.0, width=1400):
    """docs/guide/images/<name><suffix>.gif for each of VARIANTS, from `frames`, each
    `(make, title, setting)`: `make` makes one PNG at the path it is given (a `scenario` with
    its `out`), shown `hold` seconds with a band under it, `title` on its left in a sans font,
    `setting` on its right in the mono one. The frames are made once for all the variants.
    One palette for all frames, no dithering: a flat UI keeps its edges. The frames are padded
    at the bottom to the tallest, in the first frame's corner color, before they're put
    together: a size changing in the stream rebuilds ffmpeg's filters, and the palette drops
    the frames before it"""
    folder = f"{WORK}/{name}"
    if not folder.startswith(f"{REPO}/target/"):
        sys.exit(f"refusing: {folder} isn't under target/")
    shutil.rmtree(folder, ignore_errors=True)
    os.makedirs(folder)
    sans = os.environ.get("SHOTS_SANS_FONT") or subprocess.run(
        ["fc-match", "-f", "%{file}", "sans:bold"], capture_output=True, text=True,
        check=True).stdout
    mono = font_file("SHOTS_MONO_FONT", MONO_FONTS, "no JetBrains Mono")
    pngs = []
    for i, (make, _, _) in enumerate(frames):
        png = f"{folder}/{i:02d}.png"
        make(png)
        pngs.append(png)
    heights = []
    for png in pngs:
        probe = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0",
                                "-show_entries", "stream=height", "-of", "csv=p=0", png],
                               capture_output=True, text=True, check=True)
        heights.append(int(probe.stdout.strip()))
    corner = subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", "-i", pngs[0], "-vf",
                             "crop=1:1:0:0", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
                            capture_output=True, check=True).stdout.hex()
    tall = max(heights) * width // 1400
    for suffix, band_bg, band_title, band_setting in VARIANTS:
        padded = []
        for png, (_, title, setting) in zip(pngs, frames):
            stem = png[:-4]
            open(f"{stem}.title.txt", "w").write(title)
            open(f"{stem}.setting.txt", "w").write(setting)
            text = f"fontsize={BAND_SIZE}:y={tall}+({BAND_HEIGHT}-th)/2:y_align=font"
            band = (f"scale={width}:-1,pad={width}:{tall}:0:0:0x{corner},"
                    f"pad={width}:{tall + BAND_HEIGHT}:0:0:0x{band_bg},"
                    f"drawtext=fontfile={sans}:textfile={stem}.title.txt:"
                    f"fontcolor=0x{band_title}:x=28:{text},"
                    f"drawtext=fontfile={mono}:textfile={stem}.setting.txt:"
                    f"fontcolor=0x{band_setting}:x=w-tw-28:{text}")
            padded.append(f"{stem}{suffix}.png")
            subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", "-y", "-i", png, "-vf",
                            band, padded[-1]], check=True)
        gif = f"{IMAGES}/{name}{suffix}.gif"
        palette_gif(padded, [hold] * len(padded), gif)
        print(f"{name}{suffix}: {len(pngs)} frames, {os.path.getsize(gif) // 1024} KiB")


def wait(seconds):
    return lambda devices: time.sleep(seconds)


def fed(extra=0.4):
    def step(devices):
        for dev in devices:
            dev.done.wait(30)
        time.sleep(extra)
    return step


def press(*names):
    return lambda devices: keys(*names)


def typed(literal):
    return lambda devices: text(literal)


def snap(hold):
    """A step: the screen as it is now, a frame of the scenario's GIF shown `hold` seconds"""
    return lambda devices: SNAPS.append(
        (tmux("capture-pane", "-e", "-p", "-t", "=shots:").stdout, hold))


def film(seconds, every):
    """Steps: a frame every `every` seconds for `seconds`, each shown as long: real time"""
    return [snap(every), wait(every)] * round(seconds / every)


def keyed(hold, *names):
    """Steps: `names` pressed one by one, a frame after each"""
    return [step for name in names for step in (press(name), snap(hold))]


def agent_comment(command):
    """A step: `command` run by an API client saying `hello` as `claude`, like an agent's
    comment (MAX-297). It reaches the scenario's maxicom by its pid, the child of the tmux
    pane's shell, never one of the user's maxicoms: its socket is where theirs are, as only
    the config, cache and data folders are moved"""
    def step(devices):
        sys.path.insert(0, f"{REPO}/examples/python")
        import maxicom as api
        shell = tmux("list-panes", "-t", "=shots:", "-F", "#{pane_pid}").stdout.split()[0]
        child = subprocess.run(["pgrep", "-P", shell], capture_output=True, text=True,
                               check=True)
        pid = int(child.stdout.split()[0])
        client = api.Client.connect(pid=pid, env=os.environ, timeout=5)
        try:
            client.call("hello", {"client": "claude"})
            client.run(command)
        finally:
            client.close()
        time.sleep(0.4)
    return step


def esp(every=0.08, more=False):
    return Pty(ESP_BOOT + (ESP_MORE if more else []), every)


def directory_links(devices):
    esp32, nucleo = devices
    return (f'[[link]]\nname = "esp32"\naddress = "{esp32.path}"\n\n'
            f'[[link]]\nname = "nucleo-f401"\naddress = "{nucleo.path}"\nbaud = 921600\n\n'
            f'[[link]]\nname = "gateway console"\naddress = "tcp://127.0.0.1:{tcp_listener()}"\n\n'
            f'[[link]]\nname = "router"\naddress = "tcp://127.0.0.1:{closed_port()}"\n\n'
            f'[[link]]\nname = "lab psu"\naddress = '
            f'"/dev/serial/by-id/usb-FTDI_FT232R_USB_UART_A50285BI-if00-port0"\nbaud = 9600\n')


def browser_sessions(cache, devices):
    now = datetime.now().replace(second=12, microsecond=345000)
    esp32 = devices[0].path
    plain_boot = [re.sub(r"\x1b\[[0-9;]*m", "", line) for line in ESP_BOOT]
    session(cache, now - timedelta(days=3, hours=2), "/dev/ttyACM0", [
        "U-Boot 2024.01 (Jan 08 2026 - 10:12:44 +0100)", "DRAM:  512 MiB",
        "Hit any key to stop autoboot:  0", "Starting kernel ..."])
    session(cache, now - timedelta(days=2, hours=5), "tcp://192.168.1.50:4000",
            ["gateway login: root", "root@gateway:~# uptime",
             " 14:22:05 up 3 days,  2:41,  1 user,  load average: 0.08, 0.03, 0.01"])
    session(cache, now - timedelta(days=1, hours=7), esp32, plain_boot[:12])
    session(cache, now - timedelta(hours=3), esp32, plain_boot, ended=now - timedelta(hours=2))
    session(cache, now - timedelta(days=9), "/dev/ttyUSB1", ["OK", "AT+GMR", "1.7.4.0"],
            meta=False)


def restore_session(cache, devices):
    now = datetime.now()
    session(cache, now - timedelta(hours=1, minutes=12), devices[0].path, ESP_BOOT[-10:],
            ended=now - timedelta(minutes=25))


TRIGGERS = """[u-boot]
match = "Hit any key to stop autoboot"
run = "send ' '"

[login]
match = "login: "
run = 'send root\\r'
rearm = true
armed = true

[wifi-retry]
match = "Haven't to connect to a suitable AP"
run = "send 'wifi reconnect\\r'"
"""

# a bootloader's boot, stopped by a trigger, then a boot that finds no kernel (MAX-308)
UBOOT = [
    0.6, "U-Boot 2025.10 (Oct 07 2026 - 20:58:59 +0000)", "", "DRAM:  256 MiB",
    "Core:  51 devices, 14 uclasses, devicetree: board", "Flash: 64 MiB",
    "Loading Environment from Flash... OK", "Net:   eth0: ethernet@9000000", 0.4,
    "Hit any key to stop autoboot:  2", 1.0, "=> ", 1.2,
    "=> printenv bootcmd", "bootcmd=bootflow scan -lb", 0.6, "=> boot",
    "Scanning for bootflows in all bootdevs", "Scanning bootdev 'mmc@0.bootdev':",
    "fatal: no kernel available", "No more bootdevs", "(0 bootflows, 0 valid)", "=> ",
]
# the default highlights, errors in red text instead of white on red: for the animated ones
SOFT_HIGHLIGHTS = """INFO = "Cyan"

[errors]
words = ["ERROR", "ERR", "FAIL", "FAILED", "FAILURE", "FATAL", "PANIC"]
ignore_case = true
whole_word = true
fg = "#f7768e"
bold = true

[warnings]
words = ["WARN", "WARNING"]
ignore_case = true
whole_word = true
fg = "Yellow"
bold = true

[ok]
words = ["OK", "SUCCESS", "PASS", "PASSED"]
ignore_case = true
whole_word = true
fg = "Green"

[TIMEOUT]
fg = "Magenta"
bold = true
"""

UBOOT_TRIGGERS = """[autoboot]
match = "Hit any key to stop autoboot"
run = "send ' '"
mark = "a"
armed = true

[no-kernel]
match = "no kernel available"
run = 'notify error "no kernel: check the boot device"'
mark = "k"
armed = true
silent = true
"""


def look(name, title, setting, **options):
    """One frame of the looks GIF (MAX-309): the board's shell, the same in every frame, under
    `options` (config, theme, size...), with its caption: `title`, and the `setting` it shows"""
    make = lambda png: scenario(name, [Pty(SHELL, 0.05)], [fed(0.6)], links=esp_link, out=png,
                                grid=True, **options)
    return (make, title, setting)


def theme(bg, fg, main, secondary, ternary, muted, warn, border, bar, selection, host=NIGHT):
    """A whole look: its theme.toml in RGB (the screenshots turn the 16 basic colors into the
    tokyonight palette, so a named color wouldn't show as written), and the terminal it's shown
    in, `host`'s colors on its background: tmux trims a row's trailing blanks, which the
    canvas fills"""
    text = f"""[palette]
main = "{main}"
secondary = "{secondary}"
ternary = "{ternary}"
text = "{fg}"
text_muted = "{muted}"
text_warn = "{warn}"
text_good = "{ternary}"
unselected = "{fg}"

[ui]
border_panel = "{border}"
border_panel_focused = "{main}"
border_app_unfocused = "{border}"
scrollbar_thumb = "{muted}"
scrollbar_track = "{bar}"

[ui.background]
fg = "{fg}"
bg = "{bg}"

[ui.status_bar]
fg = "{fg}"
bg = "{bar}"

[ui.selection]
fg = "{bg}"
bg = "{selection}"

[terminal]
term_outside = "{border}"

[terminal.term_inside]
fg = "{fg}"
bg = "{bg}"

[line_mode.history]
bg = "{bg}"

[line_mode.prompt]
bg = "{bg}"

[popup]
border = "{main}"

[popup.background]
fg = "{fg}"
bg = "{bg}"
"""
    return {"theme": text, "host": Host(host.palette, fg[1:], bg[1:])}


WARM = theme("#282828", "#ebdbb2", "#fabd2f", "#fe8019", "#b8bb26", "#a89984", "#fb4934",
             "#504945", "#3c3836", "#d3869b")
COLD = theme("#2e3440", "#d8dee9", "#88c0d0", "#81a1c1", "#a3be8c", "#7b88a1", "#bf616a",
             "#4c566a", "#3b4252", "#b48ead")
PASTEL = theme("#1e1e2e", "#cdd6f4", "#cba6f7", "#f5c2e7", "#a6e3a1", "#9399b2", "#f38ba8",
               "#45475a", "#313244", "#f9e2af")
PHOSPHOR = theme("#0a140a", "#33ff66", "#33ff66", "#99ff99", "#66cc66", "#1f8f3f", "#ccff33",
                 "#145c26", "#0f2a15", "#33ff66")
# in a light terminal too: the device's colors are the terminal's
LIGHT = theme("#fdf6e3", "#586e75", "#268bd2", "#b58900", "#859900", "#93a1a1", "#dc322f",
              "#93a1a1", "#eee8d5", "#d33682", host=DAY)

BAR = "ui.status_bar"
TOML_LONG = "'" * 3  # a TOML string over several lines opens and closes with it
# badges side by side, each a block of color
BADGES_LEFT = (TOML_LONG + "[ {mode} ](bg=main fg=black bold)\\\n"
               "    [ {port} ](bg=secondary fg=black)\\\n"
               "    [ {baud} {framing} ](bg=ternary fg=black)" + TOML_LONG)
BADGES_RIGHT = (TOML_LONG + "[ RX {rx_bytes:4h} ](bg=#414868 fg=white)\\\n"
                "    [ TX {tx_bytes:4h} ](bg=#565f89 fg=white)\\\n"
                "    [ {time} ](bg=main fg=black bold)" + TOML_LONG)

def seg(text, style):
    """One part of a status bar template"""
    return f"[{text}]({style})"


def bar(left, right, center=(), borders=False):
    """A status bar of `left`, `center` and `right` parts on a band, for config: TOML basic
    strings, where escapes like U+E0B0 write the Powerline glyphs (JetBrains Mono has the
    arrows, not the rounded or slanted Nerd Font caps)"""
    quoted = lambda parts: '"' + "".join(parts) + '"'
    return {(BAR, "left"): quoted(left), (BAR, "center"): quoted(center),
            (BAR, "right"): quoted(right), (BAR, "layout"): '"band"',
            ("ui", "show_borders"): "true" if borders else "false"}


ARROW, ARROW_LEFT, THIN, THIN_LEFT = r"\uE0B0", r"\uE0B2", r"\uE0B1", r"\uE0B3"
TAIL = "#414868"  # the counts' block, between the accents and the bar
# text on the colored blocks in RGB: `black` and `white` are the terminal's, a light one
# turns them around
INK, PAPER = "#15161e", "#e6e6e6"
# Powerline: each block's arrow takes the next one's background
POWERLINE = bar(
    [seg(" {mode} ", f"bg=main fg={INK} bold"), seg(ARROW, "fg=main bg=secondary"),
     seg(" {port} ", f"bg=secondary fg={INK}"), seg(ARROW, f"fg=secondary bg={TAIL}"),
     seg(" {baud} {framing} ", f"bg={TAIL} fg={PAPER}"), seg(ARROW, f"fg={TAIL} bg=bar")],
    [seg(ARROW_LEFT, f"fg={TAIL} bg=bar"),
     seg(" RX {rx_bytes:4h}  TX {tx_bytes:4h} ", f"bg={TAIL} fg={PAPER}"),
     seg(ARROW_LEFT, f"fg=main bg={TAIL}"), seg(" {time} ", f"bg=main fg={INK} bold")])
# thin arrows between plain parts, one background
THIN_ARROWS = bar(
    [seg(" {mode} ", "fg=main bold"), seg(THIN, "muted"), seg(" {port} ", "secondary"),
     seg(THIN, "muted"), seg(" {baud} {framing} ", "text")],
    [seg(" RX {rx_bytes:4h} ", "text"), seg(THIN_LEFT, "muted"),
     seg(" TX {tx_bytes:4h} ", "text"), seg(THIN_LEFT, "muted"), seg(" {time} ", "fg=main bold")])
# blocks fading into the bar, as tmux themes do
SHADES = bar(
    [seg(" {mode} ", f"bg=main fg={INK} bold"), seg("▓▒░", "fg=main bg=bar"),
     seg(" {port} ", "secondary"), seg(" {baud} {framing}", "muted")],
    [seg("RX {rx_bytes:4h}  TX {tx_bytes:4h} ", "muted"), seg("░▒▓", "fg=secondary bg=bar"),
     seg(" {time} ", f"bg=secondary fg={INK} bold")])
# tabs as in a tmux window list: the mode the current one, the rest dim, apart
TAB = "#3a3c50"
TABS = bar(
    [seg(" {mode} ", f"bg=main fg={INK} bold"), seg(" ", ""),
     seg(" {port} ", f"bg={TAB} fg=secondary"), seg(" ", ""),
     seg(" {baud} {framing} ", f"bg={TAB} fg=muted")],
    [seg(" RX {rx_bytes:4h}  TX {tx_bytes:4h} ", f"bg={TAB} fg=muted"), seg(" ", ""),
     seg(" {time} ", f"bg=ternary fg={INK} bold")])

# the link in the middle, where the scroll is on the right
CENTERED = bar(
    [seg(" {mode} ", f"bg=main fg={INK} bold")],
    [seg("{scroll_pos_up}", "muted"), seg(" {time} ", "fg=main bold")],
    [seg("{port}", "fg=secondary bold"), seg("  {baud} {framing}", "muted")], borders=True)
# what's armed and what goes through: the triggers' names, the counts with arrows
WATCHING = bar(
    [seg(" {mode} ", "fg=main bold"), seg(" {port} ", "secondary")],
    [seg("↓ {rx_bytes:4h}", "text"), seg("  ↑ {tx_bytes:4h}", "muted"),
     seg("  {scroll_pos_up}", "muted"), seg("  {time} ", "fg=main")],
    [seg("◎ {trigger_names}", "armed?(fg=ternary bold):hide")], borders=True)
# armed, never firing on the shell's lines: the bar shows their names
QUIET_TRIGGERS = """[u-boot]
match = "Hit any key to stop autoboot"
run = "send ' '"
armed = true

[panic]
match = "Kernel panic"
run = "notify warn panic"
armed = true
"""

LOOKS = [
    look("looks-default", "Default", "out of the box"),
    look("looks-powerline", "Powerline arrows", "[ui.status_bar] left, right with \uE0B0 \uE0B2",
         **WARM, config=POWERLINE),
    look("looks-cold", "Cold theme", 'theme.toml, borders, layout = "box"',
         **COLD, config={(BAR, "layout"): '"box"', ("ui", "show_borders"): "true"}),
    look("looks-shades", "Shades", "[ui.status_bar] left, right with ▓▒░ ░▒▓",
         config=SHADES),
    look("looks-pastel", "Pastel theme", "theme.toml", **PASTEL),
    look("looks-thin", "Thin arrows", "[ui.status_bar] left, right with \uE0B1 \uE0B3",
         **COLD, config=THIN_ARROWS),
    look("looks-warm", "Warm theme", 'theme.toml, borders, layout = "border"',
         **WARM, config=BORDERS),
    look("looks-tabs", "Tabs", "[ui.status_bar] left, right: blocks apart, as tmux's",
         **PASTEL, config=TABS),
    look("looks-light", "Light theme", "theme.toml", **LIGHT),
    look("looks-watching", "Triggers and counts", "{trigger_names}, {rx_bytes:4h}, {scroll_pos_up}",
         **WARM, config=WATCHING, triggers=QUIET_TRIGGERS),
    look("looks-phosphor", "Phosphor theme", 'theme.toml, [ui.status_bar] layout = "line"',
         **PHOSPHOR, config={(BAR, "layout"): '"line"'}),
    look("looks-centered", "Centered", '[ui.status_bar] center = "{port} {baud} {framing}"',
         **PASTEL, config=CENTERED),
    look("looks-borders", "Borders",
         '[ui] show_borders = true, [ui.status_bar] layout = "border"',
         **COLD, config=BORDERS),
    look("looks-powerline-light", "Powerline, light", "theme.toml, the same template",
         **LIGHT, config=POWERLINE),
    look("looks-badges", "Badges", "[ui.status_bar] left, right: your own template",
         **PHOSPHOR, config={(BAR, "left"): BADGES_LEFT, (BAR, "center"): "''",
                             (BAR, "right"): BADGES_RIGHT, (BAR, "layout"): '"line"'}),
    look("looks-minimal", "Minimal status bar", '[ui.status_bar] left = "{mode} {port}"',
         **LIGHT, config={(BAR, "left"): '"[{mode}](main bold) {port}"', (BAR, "center"): "''",
                          (BAR, "right"): '"[{time}](muted)"'}),
    look("looks-bare", "Bare", '[ui] show_scrollbar = false, layout = "line"',
         config={("ui", "show_scrollbar"): "false", (BAR, "layout"): '"line"'}),
]

SCENARIOS = {
    "looks": lambda: animate("looks", LOOKS),
    "line-mode": lambda: scenario(
        "line-mode", [esp()], [fed(), typed("AT+GMR")], config=LINE, links=esp_link),
    "terminal-mode": lambda: scenario(
        "terminal-mode", [Pty(top_screen(), 0.05)], [fed(0.6)], links=esp_link),
    "raw-side-panel": lambda: scenario(
        "raw-side-panel", [esp()], [fed()], config={**LINE, ("raw_side", "view"): '"hex"'},
        links=esp_link, size=(130, ROWS)),
    # terminal mode's dump next to the screen, an IP address selected in copy mode: its bytes
    # lit in the dump, the color sequences around them too (MAX-267)
    "terminal-dump": lambda: scenario(
        "terminal-dump", [Pty(SHELL, 0.05)],
        [fed(0.6), press("C-a", "<"), press("C-a", "b"), press(*["k"] * 11),
         press("0", "w", "w", "v"), press(*["l"] * 11), wait(0.5)],
        config={("raw_side", "view"): '"hex"'}, links=esp_link, size=(170, 30)),
    "directory": lambda: scenario(
        # the last row selected: its address cut in the middle, in full under the table
        "directory", [esp(), Pty()],
        [fed(), press("C-a", "d"), press("t"), wait(2.8), press("Down", "Down", "Down", "Down"),
         wait(0.4)],
        links=directory_links),
    "session-browser": lambda: scenario(
        "session-browser", [esp()], [fed(), press("C-a", "j"), wait(0.6)],
        config=LINE, links=esp_link, fixtures=browser_sessions),
    "settings-popup": lambda: scenario(
        "settings-popup", [esp()], [fed(), press("C-a", "o"), wait(0.5)], config=LINE,
        links=esp_link),
    "status-bar": lambda: scenario(
        "status-bar", [Pty(SHELL, 0.05)],
        [fed(), press("C-a", "l"), wait(0.5), press("Enter"), wait(0.5), press("C-a", "U"),
         wait(4.5)],
        links=esp_link, rows=(-1, None)),
    "search": lambda: scenario(
        "search", [esp()], [fed(), press("C-a", "/"), typed("temp"), press("C-p"), wait(0.5)],
        config=LINE, links=esp_link),
    "command-line": lambda: scenario(
        "command-line", [esp()], [fed(), press("C-a", ":"), typed("re"), wait(0.5)],
        config=LINE, links=esp_link),
    "copy-mode": lambda: scenario(
        "copy-mode", [esp()],
        [fed(), press("C-a", "b"), press("k", "k", "k", "0", "v", "j", "e", "e"), wait(0.4)],
        config=LINE, links=esp_link),
    # added: one per chapter that shows a popup or a state the text describes
    "help": lambda: scenario(
        "help", [esp()], [fed(), press("C-a", "z"), wait(0.5)], config=LINE, links=esp_link),
    "triggers": lambda: scenario(
        "triggers", [esp()], [fed(), press("C-a", "T"), press("Down"), wait(0.5)],
        config=LINE, links=esp_link, triggers=TRIGGERS),
    "record-dialog": lambda: scenario(
        "record-dialog", [esp()], [fed(), press("C-a", "l"), wait(0.5)], config=LINE,
        links=esp_link),
    "line-settings": lambda: scenario(
        "line-settings", [esp()], [fed(), press("C-a", "p"), wait(0.5)], config=LINE,
        links=esp_link),
    "restore": lambda: scenario(
        "restore", [Pty(ESP_MORE, 0.3)], [fed(0.6), press("PPage"), wait(0.4)], config=LINE,
        links=esp_link,
        restore=True, fixtures=restore_session),
    # a comment of the user's under the reset, an agent's under the I2C timeout (MAX-297)
    "comments": lambda: scenario(
        "comments", [esp()],
        [fed(), press("C-a", ":"), typed("comment-at 1 power-on reset: the board was just "
                                         "plugged in"), press("Enter"), wait(0.4),
         agent_comment('comment-at 15 "The I2C bus timed out: the sensor did not answer.'
                       '\\nCheck the SDA and SCL wiring and the 4.7k pull-ups."'),
         # the toast of the client connecting off the picture
         press("C-a", "n"), wait(0.4)],
        config={**LINE, ("api", "enabled"): "true"}, links=esp_link, size=(COLS, 32)),
    # the same comments in terminal mode, shown by copy mode at the live end; the boot log is
    # shorter than the screen, the blank rows below it push nothing out (MAX-297)
    "comments-terminal": lambda: scenario(
        "comments-terminal", [esp()],
        [fed(), press("C-a", ":"), typed("comment-at 1 power-on reset: the board was just "
                                         "plugged in"), press("Enter"), wait(0.4),
         agent_comment('comment-at 15 "The I2C bus timed out: the sensor did not answer.'
                       '\\nCheck the SDA and SCL wiring and the 4.7k pull-ups."'),
         press("C-a", "n"), wait(0.4), press("C-a", "b"), wait(0.4)],
        config={("api", "enabled"): "true"}, links=esp_link, size=(COLS, 32)),
    # the animated ones (MAX-308): docs/guide/images/<name>.gif
    "plots-live": lambda: scenario(
        "plots-live", [Pty(pid_feed(), 0.02)], [wait(0.6), *film(6.0, 0.25), snap(2.0)],
        config={("plot_side", "split_percent"): "50"}, links=esp_link, plots=PLOTS,
        args=["esp32", "--plot", "pid"], size=(110, 32), braille=True,
        highlights=SOFT_HIGHLIGHTS),
    "copy-mode-tour": lambda: scenario(
        "copy-mode-tour", [esp()],
        # searched backward from the live end, never wrapping: the I2C error marked `e`, then
        # copied whole
        [fed(), snap(1.2), press("C-a", "b"), snap(0.8), press("?"), snap(0.5), typed("temp"),
         snap(0.8), press("Enter"), snap(0.9), *keyed(0.8, "n", "N"), press("?"),
         typed("timeout"), snap(0.8), press("Enter"), snap(0.9), press("C-a", ","), snap(0.6),
         press("e"), snap(1.0), press("V"), snap(0.9), press("y"), snap(2.2)],
        config=LINE, links=esp_link, highlights=SOFT_HIGHLIGHTS),
    "triggers-firing": lambda: scenario(
        "triggers-firing", [Pty(UBOOT, 0.12)],
        [*film(7.5, 0.3), snap(1.5), press("C-a", "T"), snap(1.2), press("Down"), snap(2.5)],
        config=LINE, links=esp_link, triggers=UBOOT_TRIGGERS, highlights=SOFT_HIGHLIGHTS),
    "plots": lambda: scenario(
        "plots", [Pty(pid_feed(), 0.02)], [fed(0.8)],
        config={("plot_side", "split_percent"): "50"},
        links=esp_link, plots=PLOTS,
        args=["esp32", "--plot", "pid"], size=(110, 32), braille=True),
}

if __name__ == "__main__":
    names = sys.argv[1:] or list(SCENARIOS)
    subprocess.run(["cargo", "build", "--quiet"], cwd=REPO, check=True)
    failed = []
    for name in names:
        try:
            SCENARIOS[name]()
        except Exception as err:  # one bad scenario doesn't stop the others
            print(f"{name}: FAILED: {err}")
            failed.append(name)
    sys.exit(1 if failed else 0)
