"""Integration tests of `maxicom mcp` (MAX-149): the MCP server run as an agent runs it, its
stdin and stdout piped, in front of real headless maxicoms. Linux and macOS; run by hand,
from the repository:

    python3 -m unittest discover -s tools/api -v
"""

import json
import os
import queue
import shutil
import subprocess
import tempfile
import threading
import types
import unittest
from pathlib import Path

from harness import Device, Maxicom, binary, build, until

META = {
    "io.modelcontextprotocol/protocolVersion": "2026-07-28",
    "io.modelcontextprotocol/clientInfo": {"name": "test-agent", "version": "1"},
    "io.modelcontextprotocol/clientCapabilities": {},
}


def setUpModule():
    build()


class Agent:
    """`maxicom mcp` as an agent starts it, with `env`: requests written on its stdin, the
    lines it writes on stdout read by a thread"""

    def __init__(self, env):
        self.process = subprocess.Popen(
            [str(binary()), "mcp"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
        )
        self.lines = queue.Queue()
        self.ids = 0
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        for line in self.process.stdout:
            self.lines.put(json.loads(line))

    def request(self, method, params=None, timeout=10.0):
        """The reply to `method` with `params`, the other lines skipped"""
        self.ids += 1
        message = {"jsonrpc": "2.0", "id": self.ids, "method": method}
        if params is not None:
            message["params"] = params
        self.send(message)
        while True:
            line = self.lines.get(timeout=timeout)
            if line.get("id") == self.ids:
                return line

    def send(self, message):
        self.process.stdin.write((json.dumps(message) + "\n").encode())
        self.process.stdin.flush()

    def instances(self, modern=False):
        """`list_instances`'s instances, in the legacy shape or the modern one"""
        params = {"name": "list_instances", "arguments": {}}
        if modern:
            params["_meta"] = META
        reply = self.request("tools/call", params)
        result = reply["result"]
        structured = result["structuredContent"]
        assert json.loads(result["content"][0]["text"]) == structured
        return sorted(structured["instances"], key=lambda instance: instance["pid"])

    def query(self, command, instance=None):
        """`query`'s result: its structured value, or its error text with `isError`"""
        arguments = {"command": command}
        if instance is not None:
            arguments["instance"] = instance
        result = self.request("tools/call", {"name": "query", "arguments": arguments})["result"]
        if result["isError"]:
            return {"error": result["content"][0]["text"]}
        return result["structuredContent"]

    def close(self):
        """Its stdin closed, as an agent ends it: its exit code"""
        self.process.stdin.close()
        try:
            code = self.process.wait(5)
        except subprocess.TimeoutExpired:
            self.process.kill()
            code = self.process.wait()
        self.process.stdout.close()
        self.process.stderr.close()
        return code


class McpTest(unittest.TestCase):
    def setUp(self):
        # a runtime folder of its own, shared by the maxicoms of the test: none at the start
        self.run_dir = Path(tempfile.mkdtemp(prefix="mx-run-", dir="/tmp"))
        os.chmod(self.run_dir, 0o700)
        self.place = types.SimpleNamespace(env={"XDG_RUNTIME_DIR": str(self.run_dir)})
        self.env = dict(os.environ, XDG_RUNTIME_DIR=str(self.run_dir))
        self.agent = Agent(self.env)
        self.started = []

    def tearDown(self):
        self.agent.close()
        for maxicom, device in self.started:
            maxicom.stop()
            device.hang_up()
        shutil.rmtree(self.run_dir, ignore_errors=True)

    def sockets(self):
        folder = self.run_dir / "maxicom"
        return len(list(folder.glob("*.sock"))) if folder.exists() else 0

    def start_maxicom(self):
        """A headless maxicom in the test's runtime folder, once it listens"""
        before = self.sockets()
        device = Device()
        maxicom = Maxicom(device.address, headless=True, beside=self.place)
        self.started.append((maxicom, device))
        until(lambda: self.sockets() > before, "maxicom listening")
        return maxicom

    def initialize(self):
        reply = self.agent.request(
            "initialize",
            {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "test-agent", "version": "1"},
            },
        )
        self.agent.send({"jsonrpc": "2.0", "method": "notifications/initialized"})
        return reply

    def test_legacy_session_follows_the_maxicoms(self):
        """The legacy handshake, the tools, then the instances as maxicoms start and quit:
        none at the start, one started after the server, two, then one again"""
        self.assertEqual(self.initialize()["result"]["protocolVersion"], "2025-11-25")
        tools = self.agent.request("tools/list")["result"]["tools"]
        self.assertEqual([tool["name"] for tool in tools], ["list_instances", "query"])
        self.assertEqual(self.agent.instances(), [])

        first = self.start_maxicom()
        [instance] = self.agent.instances()
        self.assertEqual(instance["pid"], first.process.pid)
        self.assertTrue(instance["answering"])
        self.assertIn("access", instance)
        # asked again on the same connection
        self.assertEqual(self.agent.instances(), [instance])

        second = self.start_maxicom()
        pids = [instance["pid"] for instance in self.agent.instances()]
        self.assertEqual(pids, sorted([first.process.pid, second.process.pid]))

        first.stop()
        until(lambda: self.sockets() == 1, "first maxicom's socket gone")
        pids = [instance["pid"] for instance in self.agent.instances()]
        self.assertEqual(pids, [second.process.pid])

    def test_modern_requests(self):
        """The 2026-07-28 path: discover, then the tool with `_meta` on each request"""
        discover = self.agent.request("server/discover", {"_meta": META})["result"]
        self.assertEqual(discover["supportedVersions"], ["2026-07-28"])
        maxicom = self.start_maxicom()
        [instance] = self.agent.instances(modern=True)
        self.assertEqual(instance["pid"], maxicom.process.pid)

    def test_query_picks_the_instance(self):
        """`query` with none, one and two maxicoms: the CLI's rule, its refusals as tool
        errors for the model to read, a pid as a text or a number"""
        self.initialize()
        self.assertIn("ask the user to start one", self.agent.query("status")["error"])
        first = self.start_maxicom()
        answer = self.agent.query("get local-echo")
        self.assertEqual(answer["command"], "get local-echo")
        self.assertIn("value", answer)
        self.assertIn("error", self.agent.query("no-such-getter"))
        second = self.start_maxicom()
        several = self.agent.query("status")["error"]
        self.assertIn("several maxicoms match: pick one with `instance`", several)
        self.assertIn(str(second.process.pid), several)
        self.assertIn("value", self.agent.query("status", instance=str(first.process.pid)))
        self.assertIn("value", self.agent.query("status", instance=second.process.pid))
        self.assertIn("no maxicom running is 'nope'", self.agent.query("status", "nope")["error"])

    def test_stdin_end_exits(self):
        """Closing stdin ends the server, cleanly, its maxicom connections with it"""
        self.start_maxicom()
        self.initialize()
        self.assertEqual(len(self.agent.instances()), 1)
        self.assertEqual(self.agent.close(), 0)


if __name__ == "__main__":
    unittest.main()
