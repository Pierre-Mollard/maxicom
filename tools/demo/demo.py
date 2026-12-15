#!/usr/bin/env python3
"""demo.py up|record|down|render: the MCP demo's stage. OpenCode drives maxicom on a QEMU U-Boot.

A one-shot, unlike tools/screenshots/shots.py: a real agent session, recorded once. `up`
starts QEMU's arm64 U-Boot with its serial port on a local TCP port, then opens a tmux window
on a server of its own: OpenCode on the left, maxicom on the right, then attaches to it.
`record` does the same, recorded by asciinema, and pastes prompt.txt in OpenCode's input
for you to send. `down` stops all of it, which ends the recording. `render` makes the
take's video (up to --to), its poster and GIF (the part between --from and --to). See
README.md next to this file.

maxicom reaches QEMU through a relay of this script (`demo.py relay`), which sends a window
title first (OSC 2): U-Boot sets none, and maxicom shows the device's title on its box.

Everything lives in target/demo/:
- home/: maxicom's HOME, its default config with the API on, the link `board`, and
  highlights.toml (U-Boot's, from this folder).
- run/: the runtime folder of both sides, so `maxicom mcp` finds the demo's maxicom only.
- project/: OpenCode's folder. Its opencode.json points the `maxicom` MCP server at the
  dev build. OpenCode runs `--standalone`, its own server, and your own OpenCode config
  (model, theme) still applies.
Each take is kept in target/demo-takes/, which `up` doesn't clear.
"""

import argparse
import importlib.util
import json
import os
import shlex
import shutil
import signal
import socket
import subprocess
import sys
import threading
import time
from datetime import datetime

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
WORK = f"{REPO}/target/demo"
HOME, RUN, PROJECT = f"{WORK}/home", f"{WORK}/run", f"{WORK}/project"
TAKES = f"{REPO}/target/demo-takes"
IMAGES = f"{REPO}/docs/guide/images"
PROMPT = f"{HERE}/prompt.txt"
PIDS = [f"{WORK}/qemu.pid", f"{WORK}/relay.pid"]  # what `down` stops
BIN = f"{REPO}/target/release/maxicom"
UBOOT = "/usr/lib/u-boot/qemu_arm64/u-boot.bin"
SERVER = "maxicom-demo"  # a tmux server of its own: nothing reaches the user's sessions
COLS, ROWS = 180, 40
AGENT_SHARE = 45  # OpenCode's share of the window, in percent
TITLE = "U-Boot on QEMU arm64"  # the device's title, as the relay sets it


def shots():
    """tools/screenshots/shots.py as a module, for its config helpers (`prepare`)"""
    spec = importlib.util.spec_from_file_location("shots", f"{REPO}/tools/screenshots/shots.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    module.BIN = BIN
    return module


def tmux(*args, check=True):
    env = {k: v for k, v in os.environ.items() if k != "TMUX"}
    return subprocess.run(["tmux", "-L", SERVER, *args], capture_output=True, text=True,
                          check=check, env=env)


def need(program, hint):
    if not shutil.which(program):
        sys.exit(f"demo: {program} not found ({hint})")


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def background(name, argv, port):
    """`argv` started apart from this script, its output in target/demo/<name>.log, waited for
    until it listens on `port`"""
    process = subprocess.Popen(argv, stdin=subprocess.DEVNULL,
                               stdout=open(f"{WORK}/{name}.log", "w"),
                               stderr=subprocess.STDOUT, start_new_session=True)
    open(f"{WORK}/{name}.pid", "w").write(str(process.pid))
    for _ in range(50):
        # a connect would be QEMU's one client: look at the listening sockets instead
        out = subprocess.run(["ss", "-Hltn", f"sport = :{port}"], capture_output=True,
                             text=True).stdout
        if out.strip():
            return
        if process.poll() is not None:
            sys.exit(f"demo: {name} stopped, see {WORK}/{name}.log")
        time.sleep(0.1)
    sys.exit(f"demo: {name} doesn't listen on {port}, see {WORK}/{name}.log")


def start_qemu(port):
    """U-Boot with no disk and no network: its autoboot finds nothing and stops at `=> `.
    QEMU waits for its first client (the relay, when maxicom connects to it) before it
    starts, so maxicom shows the whole boot"""
    background("qemu", [
        "qemu-system-aarch64", "-M", "virt", "-cpu", "cortex-a57", "-m", "256",
        "-bios", UBOOT, "-display", "none", "-monitor", "none", "-nic", "none",
        "-serial", f"tcp:127.0.0.1:{port},server=on,wait=on"], port)


def relay(listen, qemu):
    """QEMU's serial port to each client of `listen` in turn, after the window title. The
    relay keeps one connection to QEMU, made when the first client comes: QEMU doesn't notice
    a client leaving, and would never take the next one. What U-Boot says with no client is
    lost, as on a serial line with nothing plugged in"""
    title = f"\x1b]2;{TITLE}\x07".encode()
    current = None  # the client QEMU's bytes go to

    def from_board(board):
        nonlocal current
        while data := board.recv(4096):
            try:
                if current:
                    current.sendall(data)
            except OSError:  # it left: the next one gets what follows
                current = None

    with socket.create_server(("127.0.0.1", listen)) as server:
        board = None
        while True:
            client, _ = server.accept()
            client.sendall(title)
            current = client
            if board is None:
                board = socket.create_connection(("127.0.0.1", qemu))
                threading.Thread(target=from_board, args=(board,), daemon=True).start()
            try:
                while data := client.recv(4096):
                    board.sendall(data)
            except OSError:
                pass
            current = None
            client.close()


def start_relay(qemu):
    port = free_port()
    background("relay", [sys.executable, "-I", os.path.abspath(__file__), "relay", str(port),
                         str(qemu)], port)
    return port


def maxicom_home(port):
    """maxicom's throwaway HOME: the defaults with the borders on, the API on with every
    level at `on` (no ask popup mid-take), the QEMU port saved as the link `board`, and
    highlights.toml for U-Boot"""
    config = {
        # the borders, which light up while the agent works
        **shots().BORDERS,
        ("api", "enabled"): "true",
        ("api", "control"): '"on"',
        ("api", "device"): '"on"',
    }
    links = f'[[link]]\nname = "board"\naddress = "tcp://127.0.0.1:{port}"\n'
    env = shots().prepare(HOME, config, links, None)
    shutil.copy(f"{HERE}/highlights.toml", f"{HOME}/.config/maxicom/highlights.toml")
    env["XDG_RUNTIME_DIR"] = RUN
    return env


def opencode_project():
    """OpenCode's folder: the `maxicom` MCP server is the dev build, laid over the user's own
    config, which keeps its model and theme. OpenCode doesn't hand its environment to the
    servers it starts: the runtime folder is given to it here"""
    os.makedirs(PROJECT, exist_ok=True)
    server = {"type": "local", "command": [BIN, "mcp"], "environment": {"XDG_RUNTIME_DIR": RUN}}
    config = {"$schema": "https://opencode.ai/config.json", "mcp": {"maxicom": server}}
    open(f"{PROJECT}/opencode.json", "w").write(json.dumps(config, indent=2) + "\n")


def command(env, argv):
    """`argv` run by the pane's shell with `env` set, the XDG folders of the user removed"""
    unset = [f"-u{k}" for k in os.environ if k.startswith("XDG_") and k not in env]
    sets = [f"{k}={v}" for k, v in env.items()]
    return shlex.join(["env", *unset, *sets, *argv])


def stage():
    """Everything up, nothing attached: QEMU, the relay, the tmux window"""
    need("qemu-system-aarch64", "apt install qemu-system-arm")
    if not os.path.exists(UBOOT):
        sys.exit(f"demo: {UBOOT} not found (apt install u-boot-qemu)")
    need("opencode", "https://opencode.ai")
    need("tmux", "apt install tmux")
    need("ss", "apt install iproute2")
    down(quiet=True)
    subprocess.run(["cargo", "build", "--release", "--quiet"], cwd=REPO, check=True)
    shutil.rmtree(WORK, ignore_errors=True)
    os.makedirs(RUN, mode=0o700)
    qemu = free_port()
    start_qemu(qemu)
    maxicom_env = maxicom_home(start_relay(qemu))
    opencode_project()

    # its own server, not the user's background service, which starts the MCP servers
    # itself, from its own config and environment
    agent = command({"XDG_RUNTIME_DIR": RUN}, ["opencode", "--standalone"])
    board = command({k: maxicom_env[k] for k in ("HOME", "XDG_RUNTIME_DIR")}, [BIN, "board"])
    tmux("-f", "/dev/null", "new-session", "-d", "-s", "demo", "-x", str(COLS), "-y", str(ROWS),
         "-c", PROJECT, agent)
    tmux("set-option", "-t", "=demo:", "status", "off")
    tmux("set-option", "-t", "=demo:", "window-size", "manual")
    # no divider line: maxicom draws its own border. tmux always keeps the column between
    # panes, drawn as blanks here
    tmux("set-option", "-w", "-t", "=demo:", "pane-border-lines", "spaces")
    tmux("set-option", "-w", "-t", "=demo:", "pane-border-indicators", "off")
    for option in ("pane-border-style", "pane-active-border-style"):
        tmux("set-option", "-w", "-t", "=demo:", option, "fg=default,bg=default")
    tmux("split-window", "-h", "-t", "=demo:", "-l", f"{100 - AGENT_SHARE}%",
         "-c", PROJECT, board)
    tmux("select-pane", "-t", "=demo:.0")
    print(f"demo: U-Boot on tcp://127.0.0.1:{qemu}, window {COLS}x{ROWS}")


def attach(now):
    """The user's terminal on the demo window. Outside the window's size, tmux fills a bigger
    terminal with dots, which no recording shows"""
    if now:
        env = {k: v for k, v in os.environ.items() if k != "TMUX"}
        os.execvpe("tmux", ["tmux", "-L", SERVER, "attach", "-t", "=demo"], env)
    print(f"demo: attach with `tmux -L {SERVER} attach -t =demo` (outside tmux, or with TMUX= "
          "before it)")


def up(now=True):
    stage()
    attach(now)


def record(now=True):
    """The stage, recorded: asciinema runs a tmux client of its own, headless at the window's
    exact size, which ends with the tmux server (`down`). The prompt is pasted in OpenCode's
    input, not sent: Enter is yours"""
    need("asciinema", "https://asciinema.org, 3.0 or newer")
    stage()
    os.makedirs(TAKES, exist_ok=True)
    cast = f"{TAKES}/mcp-demo-{datetime.now():%Y%m%d-%H%M%S}.cast"
    env = {k: v for k, v in os.environ.items() if k != "TMUX"}
    subprocess.Popen(
        ["asciinema", "rec", "--headless", "--window-size", f"{COLS}x{ROWS}", "--quiet",
         "--command", f"tmux -L {SERVER} attach -t =demo", cast],
        stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        env=env, start_new_session=True)
    time.sleep(3)  # OpenCode's input ready
    if os.path.exists(PROMPT):
        prompt = " ".join(open(PROMPT).read().split())  # one line: a newline would send it
        tmux("send-keys", "-t", "=demo:.0", "-l", prompt)
    print(f"demo: recording {cast}, `demo.py down` ends it")
    attach(now)


def down(quiet=False):
    tmux("kill-server", check=False)
    for pid in filter(os.path.exists, PIDS):
        try:
            os.killpg(int(open(pid).read()), signal.SIGTERM)
        except (ProcessLookupError, ValueError):
            pass
        os.remove(pid)
    if not quiet:
        print("demo: stopped")


# ---- render ----

# the guide's colors (tokyonight-night, as tools/screenshots draws them): background, text,
# then the 16 colors, as agg's custom theme takes them
THEME = ",".join(["1a1b26", "c0caf5",
                  "15161e", "f7768e", "9ece6a", "e0af68", "7aa2f7", "bb9af7", "7dcfff", "a9b1d6",
                  "414868", "ff899d", "9fe044", "faba4a", "8db0ff", "c7a9ff", "a4daff", "c0caf5"])
END = ("[server exited", "\x1b[?1049l")  # the tmux client leaving: not part of the demo


def cut(cast, start, stop):
    """`cast` (asciicast v3, each event's time counted from the one before) from `start` to
    `stop` seconds. The output before `start` is the first screen, shown at once; the end
    stops before the tmux client leaves"""
    lines = open(cast).read().splitlines()
    header = json.loads(lines[0])
    events, at, opening = [], 0.0, ""
    for line in lines[1:]:
        if not line.strip() or line.startswith("#"):
            continue
        interval, code, data = json.loads(line)
        at += interval
        if code == "o" and any(end in data for end in END):
            break
        if stop is not None and at > stop:
            break
        if code == "r":  # the window's size: fixed, the header has it
            continue
        if code != "o":
            continue
        if at < start:
            opening += data
            continue
        if opening:
            events.append([0.0, "o", opening])
            opening, interval = "", at - start
        events.append([interval, "o", data])
    if opening:
        events.append([0.0, "o", opening])
    header.pop("idle_time_limit", None)
    return "\n".join([json.dumps(header)] + [json.dumps(e) for e in events]) + "\n"


def agg(cast, gif, args, speed, fps, font_size):
    subprocess.run(["agg", "--quiet", "--theme", THEME, "--font-family", "JetBrains Mono",
                    "--font-size", str(font_size), "--idle-time-limit", str(args.idle),
                    "--speed", str(speed), "--fps-cap", str(fps),
                    "--last-frame-duration", "4", cast, gif], check=True)


def render(args):
    need("agg", "cargo install --locked --git https://github.com/asciinema/agg")
    need("ffmpeg", "apt install ffmpeg")
    takes = sorted(f for f in os.listdir(TAKES) if f.endswith(".cast")) \
        if os.path.isdir(TAKES) else []
    cast = args.cast or (takes and f"{TAKES}/{takes[-1]}")
    if not cast:
        sys.exit(f"demo: no take in {TAKES}: `demo.py record` first")
    # the cut casts and the full GIF, apart from the takes
    os.makedirs(f"{TAKES}/render", exist_ok=True)
    base = f"{TAKES}/render/{os.path.basename(cast).removesuffix('.cast')}"
    os.makedirs(args.out, exist_ok=True)

    # the video: the take from its start, through agg's GIF, which keeps every frame's colors
    # exact
    open(f"{base}.full.cast", "w").write(cut(cast, 0, args.stop))
    agg(f"{base}.full.cast", f"{base}.full.gif", args, args.speed, 30, args.font_size)
    subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", "-y", "-i", f"{base}.full.gif",
                    "-movflags", "+faststart", "-pix_fmt", "yuv420p", "-c:v", "libx264",
                    "-crf", "20", "-vf", "fps=30,scale=trunc(iw/2)*2:trunc(ih/2)*2",
                    f"{args.out}/mcp-demo.mp4"], check=True)
    # the video's poster: its last frame, the agent's work done
    subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", "-y", "-sseof", "-0.5", "-i",
                    f"{args.out}/mcp-demo.mp4", "-update", "1", "-frames:v", "1",
                    f"{args.out}/mcp-demo-poster.png"], check=True)
    # the GIF: the part shown in the README
    open(f"{base}.cut.cast", "w").write(cut(cast, args.start, args.stop))
    # faster, smaller and fewer frames: the agent's spinners change the picture all the time
    agg(f"{base}.cut.cast", f"{args.out}/mcp-demo.gif", args, args.gif_speed, args.gif_fps,
        args.gif_font_size)
    for name in ("mcp-demo.mp4", "mcp-demo-poster.png", "mcp-demo.gif"):
        size = os.path.getsize(f"{args.out}/{name}") / 1e6
        print(f"demo: {args.out}/{name}, {size:.1f} MB")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="The MCP demo: see README.md")
    actions = parser.add_subparsers(dest="action", required=True)
    for name in ("up", "record"):
        action = actions.add_parser(name)
        action.add_argument("--no-attach", action="store_true", help="print how to attach")
    actions.add_parser("down")
    action = actions.add_parser("render", help="the take's video and GIF")
    action.add_argument("cast", nargs="?", help="the take, by default the last one")
    action.add_argument("--from", dest="start", type=float, default=0.0,
                        help="where the GIF starts, in seconds of the take")
    action.add_argument("--to", dest="stop", type=float, help="where the video and GIF end")
    action.add_argument("--speed", type=float, default=1.0, help="the video's")
    action.add_argument("--idle", type=float, default=1.0, help="longest pause kept, seconds")
    action.add_argument("--font-size", type=int, default=14, help="the video's")
    action.add_argument("--gif-speed", type=float, default=4.0)
    action.add_argument("--gif-fps", type=int, default=6, help="the GIF's frame rate cap")
    action.add_argument("--gif-font-size", type=int, default=12)
    action.add_argument("--out", default=IMAGES)
    action = actions.add_parser("relay")  # started by up/record
    action.add_argument("listen", type=int)
    action.add_argument("qemu", type=int)
    args = parser.parse_args()
    if args.action in ("up", "record"):
        {"up": up, "record": record}[args.action](not args.no_attach)
    elif args.action == "down":
        down()
    elif args.action == "render":
        render(args)
    else:
        relay(args.listen, args.qemu)
