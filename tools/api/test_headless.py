"""Integration tests of `maxicom --headless` (MAX-293): the real binary with no pty, driven
only by `maxicom cli`, against a TCP device. Linux and macOS; run by hand, from the
repository:

    python3 -m unittest discover -s tools/api -v
"""

import signal
import subprocess
import unittest
from pathlib import Path

from harness import Device, Maxicom, binary, build, until

# a client may reach the device and change maxicom: nobody would answer `ask`
OPEN = 'control = "on"\ndevice = "on"\n'


def setUpModule():
    build()


def cli(env, *args):
    """`maxicom cli ARGS` in `env`: its exit code, stdout and stderr, as text (a `\r\n` read
    as `\n`)"""
    done = subprocess.run(
        [str(binary()), "cli", *args], env=env, capture_output=True, text=True, timeout=10
    )
    return done.returncode, done.stdout, done.stderr


def held_by(pid):
    """The lock infos in maxicom's shared lock folder that name process `pid`"""
    infos = []
    for folder in [Path("/run/lock/maxicom"), Path("/tmp/maxicom-locks")]:
        for info in folder.glob("*.info") if folder.is_dir() else []:
            try:
                if f"pid={pid}\n" in info.read_text():
                    infos.append(info)
            except OSError:
                pass
    return infos


class HeadlessTest(unittest.TestCase):
    def start(self, api=OPEN, config="", address=True, args=(), enabled=True):
        """A headless maxicom, on a new device unless `address` is false, stopped at the end"""
        device = None
        if address:
            device = Device()
            self.addCleanup(device.hang_up)
        maxicom = Maxicom(
            device.address if device else None,
            api=api,
            config=config,
            args=args,
            headless=True,
            enabled=enabled,
        )
        self.addCleanup(maxicom.stop)
        until(lambda: maxicom.socket_files(), "headless maxicom listening")
        if device:
            until(device.connected, "maxicom connected to the device")
        return maxicom, device

    def test_driven_by_the_cli(self):
        """It answers the CLI as a maxicom on screen does: the bytes received, a send to the
        device, a getter; its notices go to stderr as log lines, nothing to stdout"""
        maxicom, device = self.start()
        device.send(b"boot ok\r\n")
        until(lambda: cli(maxicom.env, "rx")[1] == "boot ok\n", "the bytes received")
        self.assertEqual(cli(maxicom.env, "send", "reset")[0], 0)
        until(lambda: device.received() == b"reset", "the send on the device")
        code, out, _ = cli(maxicom.env, "status")
        self.assertEqual(code, 0)
        self.assertIn("state: open\n", out)
        self.assertEqual(cli(maxicom.env, "notify", "warn", "from the cli")[0], 0)
        until(lambda: "warn    from the cli" in maxicom.log(), "the notice logged")
        self.assertIn("info    API listening on", maxicom.log())
        self.assertEqual(bytes(maxicom.out), b"")

    def test_api_forced_on_ask_off(self):
        """With the API off in config.toml it still starts, said; a level at `ask` is off,
        said, and a send is refused at once instead of waiting for nobody"""
        maxicom, device = self.start(api='device = "ask"\n', enabled=False)
        log = maxicom.log()
        self.assertIn("the API is on for this run", log)
        self.assertIn('[api] device = "ask" is off', log)
        code, _, err = cli(maxicom.env, "send", "hi")
        self.assertEqual(code, 4)
        self.assertIn("device access is off", err)
        self.assertEqual(device.received(), b"")

    def test_size_from_the_settings(self):
        """The emulator takes `[terminal_mode] rows` and `cols`: a 50-character line wraps
        at 40 columns, the cursor two rows down"""
        config = "[terminal_mode]\nrows = 10\ncols = 40\n"
        maxicom, device = self.start(config=config)
        self.assertEqual(cli(maxicom.env, "mode", "terminal")[0], 0)
        device.send(b"x" * 50 + b"\r\n")
        until(lambda: "row: 2\n" in cli(maxicom.env, "cursor")[1], "the cursor two rows down")

    def test_quit_from_the_cli(self):
        """`quit` from a client with control access ends it, no popup to confirm: exit 0,
        its socket and its lock gone; the CLI says maxicom quit"""
        maxicom, _ = self.start()
        pid = maxicom.process.pid
        self.assertTrue(held_by(pid), "the link's lock")
        code, _, err = cli(maxicom.env, "quit")
        self.assertEqual((code, err), (6, "maxicom cli: maxicom quit\n"))
        self.assertEqual(maxicom.process.wait(5), 0)
        self.assertEqual(maxicom.socket_files(), [])
        self.assertEqual(held_by(pid), [])

    def test_stop_signals(self):
        """SIGTERM, SIGINT and SIGHUP each end it as `quit` does: exit 0, said in the log,
        no socket and no lock left"""
        for sig in [signal.SIGTERM, signal.SIGINT, signal.SIGHUP]:
            with self.subTest(sig.name):
                maxicom, _ = self.start()
                pid = maxicom.process.pid
                maxicom.process.send_signal(sig)
                self.assertEqual(maxicom.process.wait(5), 0)
                self.assertIn("stopped by a signal", maxicom.log())
                self.assertEqual(maxicom.socket_files(), [])
                self.assertEqual(held_by(pid), [])

    def test_no_device_refused(self):
        """Without a device the directory would wait for a pick nobody makes: refused, exit 2"""
        maxicom = Maxicom(None, headless=True)
        self.addCleanup(maxicom.stop)
        self.assertEqual(maxicom.process.wait(5), 2)
        until(lambda: "--headless needs a device" in maxicom.log(), "the reason")

    def test_replay(self):
        """A headless replay of a session recorded headless: the CLI reads its bytes, as a
        test script would"""
        maxicom, device = self.start()
        device.send(b"boot line\r\n")
        until(lambda: cli(maxicom.env, "rx")[1] == "boot line\n", "the bytes received")
        cache = Path(maxicom.env["XDG_CACHE_HOME"])
        self.assertEqual(cli(maxicom.env, "quit")[0], 6)
        maxicom.process.wait(5)
        sessions = sorted((cache / "maxicom" / "sessions").iterdir())
        self.assertEqual(len(sessions), 1, sessions)
        # the folder stays until the cleanups, after this replay
        replay, _ = self.start(address=False, args=["--replay", str(sessions[0])])
        until(lambda: cli(replay.env, "rx")[1] == "boot line\n", "the replayed bytes")


if __name__ == "__main__":
    unittest.main()
