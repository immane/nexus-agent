<p align="center" role="img" aria-label="nxa">
  <samp>
    🟩&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;████████&nbsp;&nbsp;&nbsp;&nbsp;██&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;██&nbsp;&nbsp;████████&nbsp;&nbsp;<br />
    &nbsp;&nbsp;&nbsp;🟩&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;██&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;██&nbsp;&nbsp;&nbsp;&nbsp;██&nbsp;&nbsp;██&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;██<br />
    &nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;🟩&nbsp;&nbsp;&nbsp;&nbsp;██&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;██&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;██&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;████████<br />
    &nbsp;&nbsp;&nbsp;🟩&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;██&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;██&nbsp;&nbsp;&nbsp;&nbsp;██&nbsp;&nbsp;██&nbsp;&nbsp;&nbsp;&nbsp;██&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;██<br />
    🟩&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;██&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;██&nbsp;&nbsp;██&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;██&nbsp;&nbsp;&nbsp;&nbsp;████████
  </samp>
</p>

<h3 align="center">Nano eXecution Agent.</h3>
<p align="center">Small by design.</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="License: MIT" /></a>
  <a href="docs/tasks/08-architecture-migration.md"><img src="https://img.shields.io/badge/Stage-0.4.0--beta.1-orange.svg" alt="Stage: Beta" /></a>
  <a href="https://github.com/immane/nxa/actions/workflows/ci.yml"><img src="https://github.com/immane/nxa/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
</p>

# nxa

One Rust runtime powers a native terminal, an Apple Silicon desktop app, and an
embedded Web client. Stream model responses, work in local projects, and pick up
saved conversations without adding a separate frontend build.

[Download](https://github.com/immane/nxa/releases) · [Quickstart](QUICKSTART.md) · [Documentation](docs/index.md) · [Testing](docs/testing.md)

> Optional standalone command tools for Git review, project checks, documentation
fetch, multi-language code navigation, and an MCP bridge live in
[`plugins/`](plugins/README.md).

## See it in action

<p align="center">
  <img src="docs/images/demo.gif" alt="nxa terminal demo" width="45%" /> &nbsp; <img src="docs/images/tui.png" alt="nxa terminal demo" width="45%" />
  <br />
  <strong>Terminal</strong> — A keyboard-first workspace for coding and reviewing changes.
</p>

<p align="center">
  <img src="docs/images/web.png" alt="nxa embedded web client" width="45%" /> &nbsp; <img src="docs/images/appearance.png" alt="nxa embedded web client" width="45%" />
  <br />
  <strong>Web &amp; macOS</strong> — A visual workspace for projects, conversations, and settings.
</p>

## Fast and small

| What we measured | Result |
| --- | --- |
| Warm TUI launch to composer input response, median | **32.3 ms** on macOS arm64 · **12.4 ms** on Linux x86_64 |
| Local macOS arm64 build (0.4.0-beta.2) | **1.14 MiB** DMG · **3.47 MiB** installed app bundle |

Startup figures come from 30 runs per reference host and exclude model latency.
The macOS first-execution security scan is reported separately. The DMG and
app bundle sizes were measured from the local beta build used for the download.
[Startup evidence](docs/tasks/04-m0-gates.md) · [Package sizes and compatibility measurements](docs/measurements.md)

## What you can do

- **Connect a model.** Stream with Chat Completions, OpenAI Responses, or
  Anthropic Messages. Web presets include OpenCode Go, DeepSeek, OpenAI, Ollama,
  Anthropic, and OpenRouter.
- **Work in a project.** Read, search, and edit files; run sandboxed local
  commands. Switch to read-only Plan mode for investigation.
- **Keep a conversation.** Restore saved history in the TUI or in Web/desktop
  with server persistence enabled. Restoring history never resumes execution
  or replays tool calls.
- **Keep working while the agent runs.** In Web/desktop, queue prompts, steer
  at the next safe model-request boundary, or ask a standalone `/btw` question.
  Eligible local sessions can delegate read-only exploration; the TUI collects
  helper results explicitly.
- **Extend with local tools.** Web and desktop can import JSON manifests of
  local commands under Settings → Plugins. Enabled tools run in the existing
  project sandbox; calls require approval by default, and session-based tools
  can be approved for one task or the live session.
- **Add code navigation and MCP tools.** Optional Node.js tools add Git review,
  project checks, documentation fetch, multi-language LSP navigation, and a
  bridge for selected stdio MCP tools, one-shot or session-based. They are not
  bundled or loaded automatically.
- **Use containers when needed.** Container execution is opt-in and experimental.
  Local execution is the default.

## Get started

- **macOS desktop:** download the Apple Silicon DMG and drag nxa to
  Applications. The app opens a built-in WebKit workspace using its local server.
- **Terminal:** build from source using the [Quickstart](QUICKSTART.md), or
  install a native CLI archive and run `nxa` (`nxa --help` lists commands).
  Use `nxa config` to set up a provider and model. The current preview ships
  a macOS build only.
- **Browser:** run `nxa server` and open `http://127.0.0.1:8471/`. Real project
  tools require explicit server configuration. See [Web setup](docs/design/14-web-client.md).

## Architecture

The core defines types and contracts. The runtime owns execution and policy;
frontends, providers, tools, and storage connect through narrow interfaces. The
headless frontend is a scripted test runner, not a live-model CLI.

```mermaid
flowchart TB
    Frontend["Rust TUI / headless / HTTP frontend"]
    Core["Domain core<br/>Types, transitions, contracts"]
    Runtime["Agent runtime<br/>Policy, lifecycle, cancellation"]
    Context["Context engine: nxa-context<br/>Estimation, safe reduction, memory projection"]
    Provider["Provider adapters<br/>Protocol and direct/relay routing"]
    Tools["Tool execution adapters"]
    Container["Container environment crate<br/>Gateway, worker, lifecycle"]
    Store["nxa-session<br/>TUI default; server opt-in"]
    Builtin["Built-in Rust coding tools"]
    Bridge["Command plugin adapter<br/>Manifest + sandboxed runtime"]
    Plugins["User-installed local commands<br/>checks, LSP, MCP bridge"]

    Frontend <-->|Commands / events| Runtime
    Frontend -. "optional composition" .-> Container
    Core --- Runtime
    Runtime --> Context
    Context --> Core
    Runtime <-->|Provider port| Provider
    Runtime <-->|Tool port| Tools
    Container -. "file and command executors" .-> Tools
    Runtime <-->|Store port| Store
    Tools -->|Direct calls| Builtin
    Tools --> Bridge
    Bridge -->|Bounded argv or stdin| Plugins
```

<details>
<summary>Container topology</summary>

```mermaid
flowchart LR
    Runtime["Runtime / frontend<br/>local or opt-in container tools"]
    ContainerTools["Feature-gated container adapters<br/>file tools + host_exec"]
    Session["Internal workload session<br/>lifecycle + quarantine"]
    Transport["Bounded Docker CLI transport"]
    Owner["Owner-only state record<br/>fail-closed on leftovers"]
    Daemon["Local Docker Engine<br/>or Docker Desktop VM"]
    Gateway["Gateway container<br/>nftables + DNS"]
    Workload["Workload container<br/>keeper + worker"]
    Workspace["Selected host workspace<br/>only user-data bind"]

    Runtime -->|"explicit container selection"| ContainerTools
    ContainerTools <--> Session
    Session --> Transport
    Session --> Owner
    Transport <--> Daemon
    Daemon --> Gateway
    Daemon --> Workload
    Workload -. "shares network namespace" .-> Gateway
    Workspace -->|"read/write bind"| Workload
```

</details>

<details>
<summary>Agent execution sequence</summary>

The sequence shows persistence enabled; the final checkpoint does not imply
crash-resumable execution.

```mermaid
sequenceDiagram
    autonumber
    participant UI as Frontend
    participant Runtime
    participant Provider
    participant Tool
    participant Store as Session store

    UI->>Runtime: Submit task
    Runtime-->>UI: RunStarted

    loop Model/tool cycle within limits
        Runtime->>Provider: Request bounded turn
        loop Stream fragments
            Provider-->>Runtime: Normalized deltas
            Runtime-->>UI: Batched text / previews
        end
        Provider-->>Runtime: Complete turn

        opt Complete turn requests tools
            loop Each call in declared order
                Runtime->>Runtime: Validate and authorize
                opt Approval required
                    Runtime-->>UI: ApprovalRequired
                    UI->>Runtime: Approve the exact call
                end
                opt Persistent side-effecting call
                    Runtime->>Store: Record operation intent
                    Store-->>Runtime: Durability acknowledged
                end
                Runtime->>Tool: Execute scoped call
                Tool-->>Runtime: Outcome and effect state
                Runtime->>Store: Record turn and outcome
                Runtime-->>UI: ToolFinished
            end
        end
    end

    Runtime->>Store: Save final checkpoint
    Store-->>Runtime: Persistence status
    Runtime-->>UI: RunFinished
```

</details>

### Extensions

Built-in tools run in process. Web and desktop can import local command-tool
manifests under **Settings → Plugins**. v2 manifests receive schema-validated
JSON on stdin, plugins run with a private `TMPDIR` and `HOME`, and macOS can
grant a v2 plugin one read-only runtime directory. Session-based tools can be
approved once, for the task, or for the live session. Grants are scoped to one
tool and are not restored from history.

The optional Node.js tools in [`plugins/`](plugins/README.md) add Git review,
project checks, documentation fetch, multi-language LSP navigation, and a
bridge for selected stdio MCP tools. The core does not implement general MCP
support, and there is no browser-code plugin API; browser automation is
available through a selected MCP service. See the
[plugin guide](docs/design/04-tool-plugins.md).

## Tests and evidence

- **CI:** workspace tests on macOS and Ubuntu, plus formatting, Clippy, docs,
  and offline benchmark-tool checks.
- **Separate checks:** Web regressions, Node command-plugin tests, offline
  release-packaging tests, and macOS launcher smoke tests. Docker checks that
  need a provisioned environment are opt-in. See the [testing guide](docs/testing.md).
- **Measured workloads:** [M0 reference evidence](docs/tasks/04-m0-gates.md),
  [SWE-bench run history](docs/research/agent-benchmarks.md), and the
  [16K context experiment](docs/tasks/10-small-context-optimization.md#2-evidence-and-limits-of-the-existing-experiments).
  These are scoped results, not an overall success rate.

## Safety and Trust

The server binds to loopback. Configured providers and real tools require
authentication; local command execution requires an OS sandbox. Development
mode allows project/temp operations and asks before external access;
`--strict-tools` also confirms mutations and commands. Plugin task and session
approvals are in-memory, scoped to one tool, and never restored from history.
Tool networking is on by default and can be disabled independently of provider
access. Cancellation is not rollback, and experimental container execution is
not an approved isolation boundary. See [Security](SECURITY.md) and the
[security design](docs/design/06-security.md).

## Project Status

**0.4.0-beta.2.** The scoped M0–M4 gates are complete for their recorded reference
environments. Production and security readiness are not claimed.
[Migration status](docs/tasks/08-architecture-migration.md) · [Contributing](CONTRIBUTING.md)

### Vision

Keep the execution core small and give models the evidence they need without
replaying an ever-growing transcript. Context estimation and compaction are
implemented; [Semantic IR and compiler-inspired memory](docs/research/task-context-compiler.md)
remain research.

## License

[MIT](LICENSE) · Copyright (c) 2026 Lam K.
