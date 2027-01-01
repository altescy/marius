# Agent connection probe

This integration test starts real ACP agents against a scripted model and
a synthetic notebook. It needs no provider account, notebook file or kernel.
The `agent-probe` feature enables the opt-in test target.

## Run

Use trusted executables on PATH. The probe was exercised on macOS with
OpenCode 2.7.0 and @agentclientprotocol/codex-acp 2.18.0 (Codex CLI 0.180.0).
The npm adapter needs Node on PATH even when the adapter itself is specified
by an absolute path. To stage it locally on macOS or Linux, run

```sh
npm install --prefix target/acp-adapter --no-save --ignore-scripts --no-audit --no-fund @agentclientprotocol/codex-acp@2.18.0
export PATH="$PWD/target/acp-adapter/node_modules/.bin:$PATH"
```

Run the HTTP access checks alone, one agent, or the entire suite.

```sh
cargo test --locked --features agent-probe --test agent_probe
cargo test --locked --features agent-probe --test agent_probe opencode -- --ignored
cargo test --locked --features agent-probe --test agent_probe codex -- --ignored
cargo test --locked --features agent-probe --test agent_probe -- --include-ignored --nocapture
```

To simulate waiting for a user to respond, set `MARIUS_PROBE_DELAY_SECS=65`
on the last command. This delays the two successful reads and extends the
test deadline. The agents can still impose their own timeouts.

## What passes through the connection

Each run starts a fresh process with a temporary home and working directory,
cleared environment and inherited PATH. A local Responses endpoint directs
the agent to invoke an advertised tool. It also answers ancillary requests
such as title generation. Both HTTP listeners bind to ephemeral loopback
ports. External agents can still have their own network and filesystem
access. Use the probe only with trusted installations.

1. The Rust ACP client negotiates v1 over stdio and checks HTTP MCP support.
2. It passes an MCP endpoint and a per-run authorization header in
   `session/new`. The MCP server rejects missing or incorrect credentials
   and requests with a browser Origin.
3. For a read, the test returns a fresh random string over a one-shot
   channel. The model echoes the tool result. The string must arrive in
   ACP message chunks before the turn ends.
4. Separate runs cancel an edit permission request before MCP dispatch
   and send `session/cancel` during a pending read. The agent must exit
   cleanly when the connection closes.

## Observations for the desktop integration

| Behavior | OpenCode | Codex ACP |
| --- | --- | --- |
| Model sees | `marius_read_cell` | `read_cell` in `mcp__marius` |
| Read approval | One ACP request under the fixture's explicit ask rule | No request for the read-only tool in read-only mode |
| Simulated edit | ACP permission includes the prefixed name | ACP permission can omit the name and title |
| Cancelling permission | Turn cancelled | Tool failure can reach the model and the turn can finish normally |
| Cancelling a pending read | Cancelled | Cancelled |

Treat agent permission prompts and notebook approval as separate decisions.
Enforce notebook access where Marius handles the MCP call. A completed
turn alone does not establish that an edit was applied. In particular,
do not infer an edit target from an ACP permission title.

The standalone fixture tests transport and tool dispatch. It cannot establish how a
real model chooses tools, whether an agent's built-in tools are isolated,
or how a live notebook should handle edits and execution.

## Exercise the desktop session

With the editor helpers and integration environment from [AGENTS.md](../../AGENTS.md)
staged, run the following on macOS or Linux with both agents on PATH.

```sh
for agent in opencode codex-acp; do
  MARIUS_TEST_PYTHON="$PWD/target/integration/bin/python" MARIUS_TEST_AGENT="$agent" \
    cargo test --locked --features agent-probe --bin marius agent_notebook_round_trip -- --ignored
done
```

This test drives the headless notebook panel with the real agent process,
the production ACP and MCP implementation and a local Python kernel. It
opens the model picker with an unsent draft, selects a model, then sends
the request. The scripted model checks the permission hint, lists both
cells and edits the first without a separate read. It checks the polling
hint on each run before continuing to the next operation. One case
grants session permission on the first run card. The other grants it from
the composer before sending. Both check that the second cell uses the first
cell's value and its approved output reaches the conversation. Preapproved
runs share an expandable group with both run cards inside. A run approved
on its own card keeps that decision visible. Both cases then revoke auto-run.
Model reasoning and provider sign-in are outside this test.
