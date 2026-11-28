"""Tests of the demos in examples/python (MAX-158): each run as a script, the way you would, on
a real maxicom and a TCP device playing a board that answers what it's sent. Linux and macOS;
run by hand, from the repository:

    python3 -m unittest discover -s tools/api -v
"""

import os
import signal
import subprocess
import sys
import threading
import time
import unittest

from harness import REPO, Device, Maxicom, build, until
from maxicom import location_of

EXAMPLES = REPO / "examples" / "python"
DEVICE_ON = 'device = "on"\n'


def setUpModule():
    build()


class Board:
    """The device's side: when what maxicom sends from now on holds one of `answers`' keys,
    its answer is sent back, each key once and in order"""

    def __init__(self, device, answers):
        self.device = device
        self.answers = list(answers)
        self.stopped = False
        self.seen = len(device.received())
        self.thread = threading.Thread(target=self._answer, daemon=True)
        self.thread.start()

    def _answer(self):
        seen = self.seen
        while self.answers and not self.stopped:
            got = self.device.received()
            key, answer = self.answers[0]
            at = got.find(key, seen)
            if at < 0:
                time.sleep(0.01)
                continue
            seen = at + len(key)
            self.answers.pop(0)
            self.device.send(answer)

    def stop(self):
        self.stopped = True
        self.thread.join(2)


class ExamplesTest(unittest.TestCase):
    def setUp(self):
        self.device = Device()
        self.maxicom = Maxicom(self.device.address, api=DEVICE_ON, headless=True)
        self.maxicom.client().close()
        until(self.device.connected, "maxicom connected to the device")

    def tearDown(self):
        self.maxicom.stop()
        self.device.hang_up()

    def socket(self):
        return ["--socket", location_of(self.maxicom.process.pid, self.maxicom.env)]

    def script(self, name, *args, timeout=20):
        """The demo `name` run to its end: (exit code, stdout)"""
        done = subprocess.run(
            [sys.executable, str(EXAMPLES / name), *self.socket(), *args],
            capture_output=True,
            timeout=timeout,
            text=True,
        )
        return done.returncode, done.stdout

    def board(self, answers):
        board = Board(self.device, answers)
        self.addCleanup(board.stop)
        return board

    def test_boot_test_passes_and_fails(self):
        """Reset by its command line, the prompt waited for, the test sent: PASS gives 0 and
        FAIL 1, each with its result line"""
        for result, code in [(b"ALL PASS", 0), (b"2 FAIL", 1)]:
            self.board(
                [
                    (b"reset\r", b"boot log\r\nready> "),
                    (b"selftest\r", b"selftest\r\nrunning\r\n" + result + b"\r\nready> "),
                ]
            )
            got, out = self.script("boot_test.py", "--reset", 'send "reset\\r"', "selftest")
            self.assertEqual(got, code, out)
            self.assertTrue(out.startswith("PASS" if code == 0 else "FAIL"), out)

    def test_boot_test_times_out(self):
        """No prompt after the reset: exit code 3"""
        got, out = self.script(
            "boot_test.py", "--reset", 'send "reset\\r"', "--boot-timeout", "0.3", "selftest"
        )
        self.assertEqual(got, 3, out)
        self.assertTrue(out.startswith("TIMEOUT"), out)

    def test_boot_test_refused_by_the_levels(self):
        """Device access off: the reset is refused, exit code 4"""
        other = Device()
        self.addCleanup(other.hang_up)
        refusing = Maxicom(other.address, headless=True)
        self.addCleanup(refusing.stop)
        refusing.client().close()
        socket = location_of(refusing.process.pid, refusing.env)
        done = subprocess.run(
            [sys.executable, str(EXAMPLES / "boot_test.py"), "--socket", socket, "x"],
            capture_output=True,
            text=True,
            timeout=20,
        )
        self.assertEqual(done.returncode, 4, done.stdout)
        self.assertIn("refused", done.stdout)

    def test_log_watch_counts_and_notifies(self):
        """Lines counted by level and tag, colors taken off, a crash shown in maxicom (on
        stderr when headless); Ctrl-C prints the counts"""
        watcher = subprocess.Popen(
            [sys.executable, str(EXAMPLES / "log_watch.py"), *self.socket()],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        self.addCleanup(watcher.kill)
        self.assertEqual(watcher.stdout.readline(), "watching, Ctrl-C to stop\n")
        self.device.send(
            b"W (10) wifi: retry\r\n"
            b"\x1b[0;31mE (11) app: oops\x1b[0m\r\n"
            b"W (12) wifi: retry\r\n"
            b"I (13) app: fine\r\n"
            b"kernel panic at 0x40\r\n"
        )
        self.assertEqual(watcher.stdout.readline(), "crash: kernel panic at 0x40\n")
        until(lambda: "crash: kernel panic" in self.maxicom.log(), "the notification")
        watcher.send_signal(signal.SIGINT)
        out, err = watcher.communicate(timeout=10)
        self.assertEqual(watcher.returncode, 0, err)
        rows = [line.split() for line in out.splitlines()]
        header, counts = ["level", "tag", "count"], [["W", "wifi", "2"], ["E", "app", "1"]]
        self.assertEqual(rows, [header, *counts, ["crashes:", "1"]])

    def test_uboot_sets_saves_and_boots(self):
        """The autoboot stopped, each variable set, saved, then booted"""
        self.board(
            [
                (b"reset\r", b"U-Boot 2024.01\r\nHit any key to stop autoboot:  3 "),
                (b" ", b"\r\n=> "),
                (b"setenv bootdelay 5\r", b"setenv bootdelay 5\r\n=> "),
                (b"setenv bootargs console=ttyS0 quiet\r", b"setenv bootargs ...\r\n=> "),
                (b"saveenv\r", b"saveenv\r\nSaving Environment to MMC... OK\r\n=> "),
                (b"boot\r", b"boot\r\nStarting kernel ...\r\n"),
            ]
        )
        args = ["--reset", 'send "reset\\r"', "--save", "bootdelay=5"]
        got, out = self.script("uboot.py", *args, "bootargs=console=ttyS0 quiet")
        self.assertEqual(got, 0, out)
        self.assertEqual(out.splitlines(), ["set bootdelay", "set bootargs", "saved", "booted"])

    def test_uboot_refused_command(self):
        """U-Boot's error answer: exit code 1, what it said shown"""
        self.board(
            [
                (b"reset\r", b"Hit any key to stop autoboot:  1 "),
                (b" ", b"\r\n=> "),
                (b"setenv x\r", b"setenv x\r\n## Error: can't set\r\n=> "),
            ]
        )
        got, out = self.script("uboot.py", "--reset", 'send "reset\\r"', "x=")
        self.assertEqual(got, 1, out)
        self.assertIn("## Error: can't set", out)


if os.name == "nt":
    del ExamplesTest

if __name__ == "__main__":
    unittest.main()
