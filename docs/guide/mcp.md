# AI agents (MCP)

`maxicom mcp` lets an AI agent such as Claude Code, OpenCode, Codex CLI or
Pi read what your maxicom shows. It is an MCP server: the agent starts it
as a program of its own and talks to it over its stdin and stdout, in the
Model Context Protocol that these agents share. `maxicom mcp` then reaches
the maxicoms running on the computer through their [API](api.md).

maxicom itself starts nothing: the agent starts `maxicom mcp`, and you
start maxicom as usual, with its `[api]` enabled. They can start in any
order, and maxicoms can come and go while the agent runs.

## Setting it up

Each agent keeps a list of its MCP servers. Add `maxicom mcp` to it once;
the agent starts it with each session.

### Claude Code

```sh
claude mcp add --scope user maxicom -- maxicom mcp
```

`--scope user` makes it available in every project. Without it, Claude
Code adds the server to the current project only. `/mcp` in a session shows
it and its tools.

### OpenCode

In `~/.config/opencode/opencode.json`, or a project's `opencode.json`:

```json
{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "maxicom": {
      "type": "local",
      "command": ["maxicom", "mcp"]
    }
  }
}
```

`opencode mcp list` checks that it connects.

### Codex CLI

In `~/.codex/config.toml`:

```toml
[mcp_servers.maxicom]
command = "maxicom"
args = ["mcp"]
```

### Pi

```sh
pi mcp add maxicom -- maxicom mcp
```

`pi mcp list` checks that it connects and shows its tools.

### Another agent

Any agent that runs MCP servers over stdio works the same way: its command
is `maxicom`, with the single argument `mcp`. `maxicom mcp` speaks both the
current revision of the protocol (2026-07-28) and the older handshake most
agents still use (2025-11-25 and 2025-06-18).

## A bench on another computer

When the board is plugged into another computer, have the agent run
`maxicom mcp` there over SSH. The agent's command becomes `ssh`, with the
bench's name and `maxicom mcp` as its arguments:

```sh
claude mcp add --scope user bench -- ssh bench maxicom mcp
```

SSH must log in without a question: a key, with no password prompt. If the
bench's shell doesn't find `maxicom` in a command run over SSH, give its
full path, such as `ssh bench .cargo/bin/maxicom mcp`. A
[headless](headless.md) maxicom suits a bench nobody sits at.

## Several maxicoms

`maxicom mcp` sees every maxicom running on its computer. Each one is an
instance, known by its pid and its link. The `list_instances` tool shows
them all.

The other tools take an optional `instance`: a pid, a saved link's name or
a link's address, as `maxicom cli --instance` takes them (see
[Choosing the maxicom](api.md#choosing-the-maxicom)). With a single
maxicom running, the agent can leave it out. With several, a tool without
it answers which ones run, and the agent asks again with one of them.

## The tools

| Tool | What it gives |
| --- | --- |
| `list_instances` | The maxicoms running: pid, link, saved link name and address, when each one started, what it lets the agent do, and whether it answers |
| `query` | One value, as a [getter](command-line.md#reading-the-state) gives it: `status`, `screen`, `get local-echo`... `commands` lists them all |

A tool that fails says why, for the agent to read: no maxicom running,
several running without an `instance`, a refusal from your permissions.

## Permissions

The agent is a program on the API like any other, under the
[permissions](api.md#permissions) you set in `[api]`. It connects to each
maxicom once and keeps that connection while its session lasts, so an
"allow until it disconnects" answer in the API popup covers the rest of
the agent's session.

The popup names the agent: `maxicom mcp (claude-code)`, with the name the
agent gives itself.

## When it doesn't connect

The agent shows the server's messages in its MCP logs: `maxicom mcp` writes
them on its stderr, never on its stdout, which carries only the protocol.

| What you see | Why |
| --- | --- |
| The server connects, `list_instances` is empty | No maxicom runs on that computer, or its `[api] enabled` is `false` |
| An instance with `answering: false` | That maxicom took the connection but didn't answer within a second: busy, or stuck |
| The server doesn't start | The agent doesn't find `maxicom`: give its full path as the command |
