"""A client of maxicom's API (MAX-74, MAX-284, MAX-158): finds a running maxicom, sends
JSON-RPC 2.0 requests on its socket and follows what it pushes: events and the bytes received.

    import maxicom
    client = maxicom.Client.connect()         # the only maxicom running, or pid=...
    client.query("status")
    client.watch()                            # expect() sees the bytes from here on
    client.send(b"version\\r")
    print(client.expect(rb"v(\\d+\\.\\d+)").group(1))
    for event in client.events(["link-lost", "link-opened"]):
        print(event["kind"])

    client = maxicom.Client.connect(socket="/tmp/bench.sock")             # a forwarded socket
    client = maxicom.Client.command(["ssh", "bench", "maxicom", "api"])   # another computer's

A script takes `--pid`, `--socket` or `--via 'ssh bench maxicom api'` with `add_arguments` and
`from_arguments`, as the demos next to this file do.

Newline-delimited JSON, one message a line. Python's standard library only; Linux, macOS and
Windows (the pipe \\\\.\\pipe\\maxicom-<pid>). Copy this file next to your script, or put its
folder on `PYTHONPATH`. `scripts/api_request.py` and the integration tests in `tools/api` use it
too (MAX-158).
"""

import base64
import itertools
import json
import os
import re
import shlex
import socket
import subprocess
import sys
import threading
import time
import warnings
from pathlib import Path

# the socket to reach in place of the ones running here, as `maxicom cli` reads it (MAX-292)
SOCKET_VAR = "MAXICOM_SOCKET"
PREFIX = "maxicom-"
SUFFIX = ".sock"
PIPES = "\\\\.\\pipe\\"
# the most `raw-since` gives at once (src/commands/query.rs)
MAX_RAW = 64 * 1024
# the notifications that only say where a stream is now: the last one says it all
STREAMS = ("rx", "tx", "history", "rows")


def quote(text):
    """`text` as one word of a command line, whatever it holds: `notify info ` + quote(text).
    Not for a path, whose `\\` maxicom keeps as typed"""
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


def socket_dir(env=None):
    """maxicom's socket folder (src/api.rs): `maxicom` in the runtime folder, else
    `maxicom-<uid>` in the temporary folder, for a maxicom started with `env` (this process's
    environment by default)"""
    env = os.environ if env is None else env
    runtime = env.get("XDG_RUNTIME_DIR")
    if runtime and sys.platform.startswith("linux"):
        return Path(runtime) / "maxicom"
    return Path(env.get("TMPDIR") or "/tmp") / f"maxicom-{os.geteuid()}"


def location_of(pid, env=None):
    """Where the maxicom of `pid` started with `env` listens, whether it does or not"""
    if os.name == "nt":
        return f"{PIPES}{PREFIX}{pid}"
    return str(socket_dir(env) / f"{PREFIX}{pid}{SUFFIX}")


def alive(path):
    """A socket file a maxicom listens on: a dead one's refuses the connect"""
    probe = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    try:
        probe.connect(str(path))
        return True
    except OSError:
        return False
    finally:
        probe.close()


def running():
    """(pid, location) of each maxicom found, by pid"""
    found = []
    if os.name == "nt":
        names = [name for name in os.listdir(PIPES) if name.startswith(PREFIX)]
        found = [(name[len(PREFIX):], PIPES + name) for name in names]
    else:
        folder = socket_dir()
        if folder.is_dir():
            for path in folder.iterdir():
                name = path.name
                if name.startswith(PREFIX) and name.endswith(SUFFIX) and alive(path):
                    found.append((name[len(PREFIX):-len(SUFFIX)], str(path)))
    return sorted((int(pid), location) for pid, location in found if pid.isdigit())


class NotFound(Exception):
    """No maxicom to talk to, or several and none picked"""


def pick(pid=None):
    """The location of the maxicom to talk to: `pid`, else the only one running"""
    found = running()
    if pid is not None:
        for each in found:
            if each[0] == pid:
                return each[1]
        raise NotFound(f"no maxicom with pid {pid} has its API on: {[p for p, _ in found]}")
    if len(found) == 1:
        return found[0][1]
    if not found:
        raise NotFound("no maxicom with its API on ([api] enabled = true in config.toml)")
    listed = "\n".join(f"  {p}  {location}" for p, location in found)
    raise NotFound(f"several maxicoms run, pick one with its pid:\n{listed}")


class Connection:
    """A Unix socket, or a Windows pipe opened as a file: lines in, lines out"""

    def __init__(self, location, timeout=None):
        if os.name == "nt":
            self.file = open(location, "r+b", buffering=0)
            self.reader = open(self.file.fileno(), "rb", closefd=False)
            self.sock = None
        else:
            self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            self.sock.settimeout(timeout)
            try:
                self.sock.connect(location)
            except OSError:
                self.sock.close()
                raise
            self.file = self.sock.makefile("wb", buffering=0)
            self.reader = self.sock.makefile("rb")

    def send(self, line):
        self.file.write(line.encode() + b"\n")

    def receive(self):
        """A line, or None when maxicom closed the connection"""
        line = self.reader.readline()
        if not line:
            # the reader thread's file, closed by it
            self.reader.close()
            return None
        return line.decode(errors="replace").rstrip("\n")

    def close(self):
        if self.sock is not None:
            try:
                self.sock.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            self.file.close()
            self.sock.close()
        else:
            self.file.close()

    def why(self):
        """Why the connection ended, when something said so: nothing for a socket"""
        return None


class CommandConnection:
    """A command's stdin and stdout, as `ssh bench maxicom api` gives them (MAX-292): lines in,
    lines out, like a socket. What it writes on stderr is kept, to say why it ended"""

    def __init__(self, argv, env=None):
        self.process = subprocess.Popen(
            argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env
        )
        self.errors = []
        self.error_reader = threading.Thread(target=self._read_errors, daemon=True)
        self.error_reader.start()

    def _read_errors(self):
        for line in self.process.stderr:
            self.errors.append(line.decode(errors="replace").rstrip("\n"))

    def send(self, line):
        """A line written; a command already ended (ssh refused, no maxicom there) takes
        nothing, and the reader says why"""
        try:
            self.process.stdin.write(line.encode() + b"\n")
            self.process.stdin.flush()
        except BrokenPipeError:
            pass

    def receive(self):
        """A line, or None when the command closed its stdout (maxicom quit, ssh ended)"""
        line = self.process.stdout.readline()
        return line.decode(errors="replace").rstrip("\n") if line else None

    def close(self):
        """stdin closed, which ends the session; the command waited for a moment, then
        stopped"""
        try:
            self.process.stdin.close()
        except OSError:
            pass
        try:
            self.process.wait(2)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()
        self.process.stdout.close()
        self.process.stderr.close()

    def why(self):
        """What the command said on stderr, once it ended: `no maxicom is running`... Its
        stderr can end a moment after its stdout: waited for, a second at most"""
        self.error_reader.join(1)
        return "\n".join(self.errors) or None


class RpcError(Exception):
    """A JSON-RPC error reply: its `code`, `message` and `data`"""

    def __init__(self, error):
        self.code = error.get("code")
        self.data = error.get("data")
        super().__init__(f"{self.code}: {error.get('message')}")


class Client:
    """One connection, its replies matched to their requests by id, its notifications kept in
    order until taken. A reader thread reads every line as it comes. The connection is a
    socket (`connect`) or a command's pipes (`command`)"""

    def __init__(self, connection):
        self.connection = connection
        self.ids = itertools.count(1)
        self.lock = threading.Condition()
        self.replies = {}
        self.notifications = []
        self.closed = False
        # expect()'s bytes: the offset of the next one to read, and those not matched yet
        self.watched = None
        self.buffer = bytearray()
        threading.Thread(target=self._read, daemon=True).start()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()

    @classmethod
    def connect(cls, pid=None, env=None, timeout=10.0, socket=None):
        """The maxicom at the path `socket` (MAX-292), else the one of `pid` started with
        `env`, else at `$MAXICOM_SOCKET`, else the only one running; waited for until
        `timeout`: a maxicom just started listens a moment later"""
        deadline = time.monotonic() + timeout
        while True:
            try:
                if socket is not None:
                    location = socket
                elif pid is not None:
                    location = location_of(pid, env)
                else:
                    location = os.environ.get(SOCKET_VAR) or pick()
                return cls(Connection(location))
            except (NotFound, OSError):
                if time.monotonic() > deadline:
                    raise
                time.sleep(0.05)

    @classmethod
    def command(cls, argv, env=None):
        """A session through a command's stdin and stdout (MAX-292), the bridge of another
        computer's maxicom: `["ssh", "bench", "maxicom", "api"]`. The command is started
        here; closing the client closes its stdin, which ends the session"""
        return cls(CommandConnection(argv, env))

    def _read(self):
        while True:
            try:
                line = self.connection.receive()
            except OSError:
                line = None
            with self.lock:
                if line is None:
                    self.closed = True
                    self.lock.notify_all()
                    return
                message = json.loads(line)
                if "id" in message:
                    self.replies[message["id"]] = message
                else:
                    if message.get("method") in STREAMS:
                        # only the newest of a stream is kept: a script that never reads them
                        # doesn't fill up
                        method = message["method"]
                        self.notifications = [
                            kept for kept in self.notifications if kept.get("method") != method
                        ]
                    self.notifications.append(message)
                self.lock.notify_all()

    def _wait(self, ready, timeout, what):
        """The value `ready` gives under the lock, once it gives one; `TimeoutError` past
        `timeout` (None: no limit), `ConnectionError` when maxicom closed first"""
        deadline = None if timeout is None else time.monotonic() + timeout
        with self.lock:
            while True:
                value = ready()
                if value is not None:
                    return value
                if self.closed:
                    why = self.connection.why()
                    said = f": {why}" if why else ""
                    raise ConnectionError(
                        f"maxicom closed the connection, waiting for {what}{said}"
                    )
                if deadline is None:
                    self.lock.wait()
                    continue
                left = deadline - time.monotonic()
                if left <= 0:
                    raise TimeoutError(f"no {what} in {timeout} s")
                self.lock.wait(left)

    def request(self, method, params=None, timeout=5.0):
        """The whole reply to `method` (its `result` or its `error`)"""
        number = next(self.ids)
        message = {"jsonrpc": "2.0", "id": number, "method": method}
        if params is not None:
            message["params"] = params
        try:
            self.connection.send(json.dumps(message))
        except OSError as error:
            raise ConnectionError(f"maxicom closed the connection, sending {method}") from error
        return self._wait(lambda: self.replies.pop(number, None), timeout, f"reply to {method}")

    def call(self, method, params=None, timeout=5.0):
        """The result of `method`; its error raised as `RpcError`"""
        reply = self.request(method, params, timeout)
        if "error" in reply:
            raise RpcError(reply["error"])
        return reply["result"]

    def query(self, command, timeout=5.0):
        """A getter's value: `query {command}`"""
        return self.call("query", {"command": command}, timeout)

    def run(self, command, timeout=5.0):
        """A command line run as a job of this connection: `run {command}`, its reply when
        the job ends (its notes and its queries' values)"""
        return self.call("run", {"command": command}, timeout)

    def send(self, data, timeout=5.0):
        """Raw bytes sent as this connection's `send`: `send {bytes}`, base64"""
        encoded = base64.b64encode(data).decode("ascii")
        return self.call("send", {"bytes": encoded}, timeout)

    def notify(self, level, text):
        """A notification of yours shown in maxicom: `level` info, success, warn or error"""
        return self.run(f"notify {level} {quote(text)}")

    def wait_for(self, method, match=lambda params: True, timeout=5.0):
        """The params of the first notification `method` that `match` takes, taken off the
        ones kept; those before it stay"""

        def first():
            for i, message in enumerate(self.notifications):
                if message.get("method") == method and match(message.get("params")):
                    return self.notifications.pop(i)["params"]
            return None

        return self._wait(first, timeout, f"'{method}' notification")

    def event(self, kind, match=lambda params: True, timeout=5.0):
        """The first `event` notification of `kind` that `match` takes"""
        return self.wait_for("event", lambda p: p["kind"] == kind and match(p), timeout)

    def events(self, kinds=None, since=None, timeout=None):
        """The `event` notifications' params, as they come: of `kinds` (every kind when None),
        those after the event number `since` first. Subscribed at once, read as the loop goes.
        The loop ends when maxicom closes the connection; `TimeoutError` after `timeout`
        seconds without one (None: no limit)"""
        params = {} if kinds is None else {"events": list(kinds)}
        if since is not None:
            params["since"] = since
        self.call("subscribe", params)
        wanted = None if kinds is None else set(kinds)

        def one_wanted(params):
            return wanted is None or params["kind"] in wanted

        def follow():
            while True:
                try:
                    yield self.wait_for("event", one_wanted, timeout)
                except ConnectionError:
                    return

        return follow()

    def rx(self, since=None, timeout=None):
        """The bytes received, in chunks as they come: from the offset `since`, else from now.
        Subscribed at once, read as the loop goes. The loop ends when maxicom closes the
        connection; `TimeoutError` after `timeout` seconds without a byte (None: no limit).
        Bytes gone before they were read (past maxicom's `rx_bytes`) are warned about"""
        offset = self.watch_rx(since)

        def follow(offset):
            while True:
                deadline = None if timeout is None else time.monotonic() + timeout
                try:
                    start, data = self._bytes_from(offset, deadline)
                except ConnectionError:
                    return
                offset = start + len(data)
                yield data

        return follow(offset)

    def lines(self, since=None, timeout=None):
        """The lines received, as text without their `\\r\\n`, as they come: `rx` split on
        `\\n`. Starting from now, the first can be the end of a line"""
        chunks = self.rx(since, timeout)

        def split():
            rest = b""
            for chunk in chunks:
                *whole, rest = (rest + chunk).split(b"\n")
                for line in whole:
                    yield line.rstrip(b"\r").decode(errors="replace")

        return split()

    def watch(self, since=None):
        """`expect` reads the bytes from now on (or from the offset `since`), the ones it had
        left dropped. Call it before what makes the device answer, so the answer isn't
        missed; the first `expect` calls it otherwise"""
        self.watched = self.watch_rx(since)
        self.buffer = bytearray()

    def expect(self, pattern, timeout=10.0):
        """The first match of `pattern` (a regex, as text or bytes) in the bytes received since
        `watch` that no `expect` took yet: a `re.Match` on bytes. What came before it is
        `match.string[:match.start()]`; what comes after it stays for the next `expect`.
        `TimeoutError` past `timeout` seconds (None: no limit)"""
        if self.watched is None:
            self.watch()
        regex = _bytes_regex(pattern)
        deadline = None if timeout is None else time.monotonic() + timeout
        while True:
            found = regex.search(bytes(self.buffer))
            if found:
                del self.buffer[: found.end()]
                return found
            try:
                start, data = self._bytes_from(self.watched, deadline)
            except TimeoutError:
                raise TimeoutError(f"{regex.pattern!r} didn't come in {timeout} s") from None
            self.watched = start + len(data)
            self.buffer += data

    def pending(self):
        """The bytes `expect` read and no match took yet"""
        return bytes(self.buffer)

    def watch_rx(self, since):
        """`rx` followed, and the offset to read from: `since`, else the next byte's"""
        newest = self.call("subscribe", {"events": ["rx"]})["rx"]
        return newest if since is None else since

    def _bytes_from(self, offset, deadline):
        """(start, bytes) received from `offset` on, some, waited for until `deadline` (None:
        no limit). `start` is past `offset` when those between are gone"""
        while True:
            page = self.query(f"raw-since {offset} {MAX_RAW}")
            start = page["start"]
            if start > offset:
                warnings.warn(f"maxicom: the bytes from {offset} to {start} are gone", stacklevel=3)
            data = base64.b64decode(page["bytes"])
            if data:
                return start, data
            offset = start
            left = None if deadline is None else max(deadline - time.monotonic(), 0)
            self.wait_for("rx", lambda params: params["newest"] > start, left)

    def taken(self):
        """Every notification kept, taken off"""
        with self.lock:
            notifications, self.notifications = self.notifications, []
            return notifications

    def close(self):
        self.connection.close()


def _bytes_regex(pattern):
    """`pattern` compiled for bytes: a text one encoded in UTF-8, its flags kept"""
    if isinstance(pattern, re.Pattern):
        if isinstance(pattern.pattern, bytes):
            return pattern
        return re.compile(pattern.pattern.encode(), pattern.flags & ~re.UNICODE)
    if isinstance(pattern, str):
        pattern = pattern.encode()
    return re.compile(pattern)


def add_arguments(parser):
    """`--pid`, `--socket` and `--via` on an argparse parser: which maxicom a script talks to"""
    group = parser.add_argument_group("which maxicom").add_mutually_exclusive_group()
    group.add_argument("--pid", type=int, help="the maxicom of this process id")
    group.add_argument(
        "--socket",
        metavar="PATH",
        help=f"the maxicom listening at PATH (default: ${SOCKET_VAR}, else the only one running)",
    )
    group.add_argument(
        "--via",
        metavar="COMMAND",
        help="a command bridging another computer's maxicom: 'ssh bench maxicom api'",
    )


def from_arguments(args, name, timeout=2.0):
    """The client `add_arguments`' options pick, introduced to maxicom as `name` (the name its
    ask popup shows). `NotFound`, `OSError` or `ConnectionError` when none answers"""
    if args.via:
        client = Client.command(shlex.split(args.via))
    else:
        client = Client.connect(pid=args.pid, socket=args.socket, timeout=timeout)
    try:
        client.call("hello", {"client": name})
    except BaseException:
        client.close()
        raise
    return client
