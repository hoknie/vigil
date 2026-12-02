# vigild

> The daemon: it reads the host, compares, judges, keeps and reports — and answers the console.

## Why

`vigild` assembles the agent. It links the subject crates and asks each one for its collector, its
rules and its settings. What it owns is what a running process owns: the loaded configuration, the
identity of this host and installation, the clock, the watch round, the store, the reporters and
the socket.

On macOS it also runs under an ordinary account, with no `sudo`: the default places then lie under
the account's home (`~/.config/vigil`, `~/.local/state/vigil`, `~/Library/Logs/vigil`), `vigild
configure` writes a launchd job for the `gui/<uid>` domain, and each collector says what it cannot
read without root. Installed with Homebrew, the job is the `brew services` service of the formula:
`vigild configure` writes no launchd job and says `brew services start vigil`.

It runs in one process on plain threads. A watch round is a few reads and a few writes, and the
agent is a guest on the host, so the product carries no async runtime.

## What's inside

| | |
|---|---|
| **Start-up** | reads `vigil.yaml` and every collector block, refuses what it cannot honour with a reason, says what it will watch |
| **Identity** | `host_id`, a keyed hash of the machine id, and a persisted `install_id`; a move to another machine is reported once |
| **The round** | each collector on its own schedule: read, compare, judge, suppress, keep, report |
| **The agent itself** | `agent.*` findings: baseline ready, collector failing or recovered, budget, buffer, store |
| **The socket** | a `0600` unix socket, `/run/vigil/vigil.sock` on Linux, with three questions and three verbs — `kill`, `change`, `control` — each off until its collector's block switches it on |
| **Commands** | `vigild configure`, `vigild collector <name> enable\|disable`, `vigild diag`, `vigild suppress` |

## Diagnostics

Run `sudo vigild diag` on an installed host when the console cannot reach the agent or answers
arrive intermittently. Under a macOS account, use `vigild diag` as the account running the agent.
This is a live diagnostic command, not a run of the development test suite. It does not start or
restart the agent, run collectors, or change configuration. On Linux it invokes journalctl to read
the service journal; this execution path is reachable only from the explicit diagnostic command.

The socket comes from the normal configuration for this account. `--config PATH` selects another
configuration and `--socket PATH` overrides its socket. If the configuration cannot be read or
validated, the report records a warning and uses the explicit socket or the installation default.

Each of three rounds checks status, one finding, all findings, each enabled collector's snapshot,
and the same status/findings/snapshot batches used by the UI. A failure records its stage
(`connect`, `send`, `read`, `decode`, or `protocol`), query, original OS error when available,
timeout flag and received byte count. Successful replies record read and decode times and size.
Earlier failures remain in the report even if a later round succeeds. An agent-reported collector
problem is a warning; a refused protocol request fails its probe.

```sh
sudo vigild diag
sudo vigild diag --repeat 20 --json --output /tmp/vigil-diag.json
vigild diag --socket /path/to/vigil.sock --repeat 1 --timeout 10
sudo vigild diag --journal-lines 500
sudo vigild diag --no-journal
```

`--repeat` accepts 1–20 rounds, spaced at least 250 ms apart. `--timeout` accepts 1–30 seconds,
defaulting to 3, for connecting, sending a request batch and receiving each complete reply.
The deadline also bounds slow partial replies; a response is limited to 64 MiB. A failed status
probe skips the other queries in that round. Failed or incomplete batches are closed, and the next
case uses a fresh connection.

The report includes socket ownership and permissions, diagnostic and agent versions, collector
states and item counts. On Linux it also reads OS/kernel details and memory pressure, identifies
the socket peer through `SO_PEERCRED`, and reads selected process status, descriptor limits and
cgroup v2 PID/memory limits and counters. Missing or inaccessible observations are reported where
available; these observations are not themselves failed protocol probes. Protocol replies are
summarized without their findings, snapshot contents, host identity, configuration values or
process arguments. Paths, numeric IDs and operational metadata are included.

On Linux the report also includes the last 200 entries from `journalctl --unit=vigild.service`,
with timestamps, in a `journal` section. `--journal-lines N` selects 1–1000 entries and
`--no-journal` skips this collection. Journal messages can include hostnames, findings and other
details written by the service. Terminal control characters are removed from captured output.
The command runs without a pager or shell, using `/usr/bin/journalctl` or `/bin/journalctl`, with
a five-second deadline and limits of 256 KiB for stdout and 16 KiB for stderr. Partial output is
retained when a limit or timeout stops collection. The section records exit status, stderr,
truncation and timeout separately. Missing tools, denied access and collection failures add a
warning and do not stop the protocol checks or change their exit status. On macOS the section
is marked `not_supported` and no journal command is started. Use the agent log there.

Text is the default, with colored PASS/FAIL/WARN labels when stdout is a terminal. `--no-color`
or the `NO_COLOR` environment variable disables color; redirected output, saved files and JSON
contain no ANSI color codes. `--json` selects a versioned JSON report. `--output PATH` creates a new file
with mode `0600` and refuses to replace an existing file. Without it, the report goes to stdout.
Exit status is 0 when all protocol probes pass, 1 when a probe fails or the report cannot be
written, and 2 for invalid arguments. Passing probes mean the failure was not reproduced during
these rounds, not that an intermittent problem has been ruled out.

## Depends on

- `vigil-model` · `vigil-config` · `vigil-rules` · `vigil-collect` · `vigil-module`
- every crate under `crates/collectors/`
- `vigil-store` · `vigil-report`
- `clap`, `rustix`, `serde`, `serde_json`, `yaml_serde`, `sha2`

## Where it fits

```text
collectors/vigil-<subject> ──┐
vigil-config ────────────────┤
vigil-store ─────────────────┼──► vigild ──── unix socket ───► vigil
vigil-report ────────────────┘      │
                                    └──► NDJSON file · syslog
```
