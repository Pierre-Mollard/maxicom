"""Tests of the Python client people copy, examples/python/maxicom.py (MAX-158): its generators,
`expect`, `quote` and the options a script takes, against a real maxicom on a pty and a TCP
device. Linux and macOS; run by hand, from the repository:

    python3 -m unittest discover -s tools/api -v
"""

import argparse
import threading
import unittest

from harness import Device, Maxicom, binary, build, until
from maxicom import add_arguments, from_arguments, location_of, quote

DEVICE_ON = 'device = "on"\n'


def setUpModule():
    build()


class ClientTest(unittest.TestCase):
    def setUp(self):
        self.device = Device()
        self.maxicom = Maxicom(self.device.address, api=DEVICE_ON)
        self.client = self.maxicom.client()
        until(self.device.connected, "maxicom connected to the device")

    def tearDown(self):
        self.client.close()
        self.maxicom.stop()
        self.device.hang_up()

    def location(self):
        return location_of(self.maxicom.process.pid, self.maxicom.env)

    def test_rx_gives_the_bytes_from_now_on(self):
        """`rx` starts at the next byte, subscribed when called: bytes sent before the loop
        reads them are there, in order"""
        self.device.send(b"before\r\n")
        until(lambda: self.client.query("raw-since 0")["newest"] == 8, "the first bytes in")
        chunks = self.client.rx(timeout=5)
        self.device.send(b"one ")
        self.device.send(b"two")
        got = b""
        for chunk in chunks:
            got += chunk
            if len(got) >= 7:
                break
        self.assertEqual(got, b"one two")

    def test_rx_since_an_offset(self):
        """`rx(since)` starts at that offset: bytes from before the call"""
        self.device.send(b"hello")
        until(lambda: self.client.query("raw-since 0")["newest"] == 5, "the bytes in")
        self.assertEqual(next(self.client.rx(since=1, timeout=5)), b"ello")

    def test_rx_times_out(self):
        """No byte within `timeout`: `TimeoutError`"""
        with self.assertRaises(TimeoutError):
            next(self.client.rx(timeout=0.2))

    def test_lines_join_their_chunks(self):
        """`lines` gives whole lines, `\\r\\n` taken off, a line cut between two reads joined"""
        lines = self.client.lines(timeout=5)
        self.device.send(b"first\r\nsec")
        self.device.send(b"ond\r\nthird\n")
        self.assertEqual([next(lines) for _ in range(3)], ["first", "second", "third"])

    def test_generators_end_when_maxicom_quits(self):
        """A loop on `lines` or `events` ends when maxicom closes the connection"""
        lines = self.client.lines()
        events = self.client.events(["link-lost"])
        self.device.send(b"last\r\n")
        self.assertEqual(next(lines), "last")
        self.maxicom.stop()
        self.assertEqual(list(lines), [])
        self.assertEqual(list(events), [])

    def test_expect_keeps_what_follows(self):
        """`expect` gives the match, what came before it in `string`, and keeps what follows
        for the next one; a text pattern works on the bytes"""
        self.client.watch()
        self.device.send(b"booting\r\nready> 42 done")
        found = self.client.expect(r"ready> ")
        self.assertEqual(found.string[: found.start()], b"booting\r\n")
        self.assertEqual(self.client.expect(rb"(\d+)").group(1), b"42")
        self.assertEqual(self.client.pending(), b" done")

    def test_expect_waits_for_bytes_to_come(self):
        """A pattern cut between two reads is found once the rest comes"""
        self.client.watch()
        self.device.send(b"PA")
        sender = threading.Timer(0.3, self.device.send, [b"SS\r\n"])
        sender.start()
        self.assertEqual(self.client.expect("PASS|FAIL", timeout=5).group(), b"PASS")
        sender.join()

    def test_expect_times_out(self):
        """No match within `timeout`: `TimeoutError` naming the pattern, the bytes kept"""
        self.client.watch()
        self.device.send(b"nothing here")
        until(lambda: self.client.query("raw-since 0")["newest"] == 12, "the bytes in")
        with self.assertRaises(TimeoutError) as late:
            self.client.expect("never", timeout=0.3)
        self.assertIn("'never'", str(late.exception))
        self.assertEqual(self.client.pending(), b"nothing here")

    def test_events_as_they_come(self):
        """`events` subscribes at once: a setting changed after the call comes out of it, the
        other kinds left out"""
        events = self.client.events(["setting-changed"], timeout=5)
        self.client.run("set local-echo on; set local-echo off")
        first, second = next(events), next(events)
        self.assertEqual((first["setting"], first["value"]), ("local-echo", True))
        self.assertEqual((second["setting"], second["value"]), ("local-echo", False))

    def test_stream_notifications_keep_only_the_newest(self):
        """A stream's notifications aren't piled up: only its newest is kept"""
        self.client.call("subscribe", {"events": ["rx"]})
        for _ in range(5):
            self.device.send(b"x")
            until(lambda: self.client.query("raw-since 0")["newest"] > 0, "a byte in")
        until(lambda: self.client.query("raw-since 0")["newest"] == 5, "the bytes in")
        self.client.wait_for("rx", lambda params: params["newest"] == 5)
        self.assertEqual([n["method"] for n in self.client.taken()], [])

    def test_quote_makes_one_word(self):
        """Whatever the text holds, `quote` makes it one word that sends it as it is"""
        text = 'a "b" \\x41; c\\'
        self.client.run(f"send {quote(text)}")
        until(lambda: self.device.received() == text.encode(), "the text at the device")

    def test_from_arguments(self):
        """`--socket` and `--via` reach the same maxicom, introduced by the name given"""
        parser = argparse.ArgumentParser()
        add_arguments(parser)
        via = f"{binary()} api --socket {self.location()}"
        for argv in [["--socket", self.location()], ["--via", via]]:
            with from_arguments(parser.parse_args(argv), "script") as client:
                self.assertEqual(client.query("status")["state"], "open")
        with self.assertRaises(SystemExit):
            parser.parse_args(["--pid", "1", "--socket", "x"])


if __name__ == "__main__":
    unittest.main()
