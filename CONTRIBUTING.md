# Contributing to nxa

Thanks for helping improve nxa. The project is in beta: one Rust runtime powers
the terminal UI, embedded Web client, and Apple Silicon desktop app. The
[project status](README.md#project-status) and
[migration record](docs/tasks/08-architecture-migration.md) describe what has
been validated. Reference-environment results do not establish production or
security readiness.

## Before opening an issue

- Check the [Quickstart](QUICKSTART.md), the relevant
  [design or contract](docs/index.md), and existing issues first.
- Use the [issue forms](https://github.com/immane/nxa/issues/new/choose) for
  bug reports, feature requests, and performance regressions. For bugs, include
  the version or commit, OS and architecture, affected frontend, and expected
  versus actual behavior. For performance regressions, include the workload
  and baseline and distinguish warm from cold measurements.
- Redact tokens, private source, paths, and personal data from reports and
  attachments. Report suspected vulnerabilities privately through the
  [security policy](SECURITY.md), not the issue tracker.

## Development setup

Install [Rust stable](rust-toolchain.toml) with `rustfmt` and `clippy`, a native
linker (`cc`), and `cargo-nextest`. The workspace uses Rust edition 2024 and
commits `Cargo.lock`. Python 3 is needed for Unix TUI integration tests and
the repository's Python tooling. Install Node.js for the Web tests or the
optional command plugins; the embedded Web client has no Node.js build step.

```sh
git clone https://github.com/immane/nxa.git
cd nxa
cargo build --workspace --locked
cargo run -p nxa-headless --locked --offline -- "hello"
```

The first build may download dependencies. Once the cache is populated,
use `--locked --offline` for routine checks. The headless smoke test uses
scripted fixtures and needs no provider credentials. Cargo's `--offline` flag
does not block network calls made by nxa itself. See the
[Quickstart](QUICKSTART.md#prerequisites) for live-provider and OS sandbox
requirements.

## Where to make changes

| Area | Starting point |
| --- | --- |
| Shared execution, approvals, limits, and cancellation | [`nxa-runtime`](crates/nxa-runtime) and its ports in [`nxa-core`](crates/nxa-core) |
| Built-in tools, filesystem policy, and optional containers | [`nxa-tools`](crates/nxa-tools), [`nxa-permissions`](crates/nxa-permissions), [`nxa-container`](crates/nxa-container) |
| Provider protocols, configuration, and saved sessions | [`nxa-openai`](crates/nxa-openai), [`nxa-config`](crates/nxa-config), [`nxa-session`](crates/nxa-session) |
| Terminal, loopback HTTP/SSE, embedded Web, and macOS launcher | [`nxa-tui`](crates/nxa-tui), [`nxa-server`](crates/nxa-server), [`web/`](crates/nxa-server/web), [`packaging/macos/`](packaging/macos) |
| Optional standalone command tools and MCP bridge | [`plugins/`](plugins/README.md), outside the Cargo workspace |

Keep the runtime as the authority for authorization, resource limits, and
cancellation. A model suggestion, streamed preview, or tool result is not
authorization. Preserve existing scope and fail-closed behavior, and update
the relevant documentation when commands, configuration, public behavior, or
safety properties change. Distinguish what ships from what a draft proposes.

## Validate changes

Follow the [testing guide](docs/testing.md). Run Cargo commands sequentially
against the shared target directory. For a Rust change, select the affected
packages; for example:

```sh
cargo fmt --all -- --check
cargo nextest run -p nxa-runtime --locked --offline
cargo clippy -p nxa-runtime --all-targets --locked --offline -- -D warnings
```

Add deterministic regression tests for changed behavior, especially failure
paths and trust boundaries. In TUI, server, tools, and container crates, register
new integration modules in that crate's `tests/behavior.rs`.

- **Embedded Web:** `node --test crates/nxa-server/tests/web_*.mjs`.
- **Command plugins and MCP bridge:** see [plugin tests](plugins/README.md#test).
- **Release packaging:** `python3 -B scripts/test-release.py`. For native app
  changes, also use the [macOS launcher smoke test](docs/testing.md#macos-launcher-smoke-test)
  on a suitable host.
- **Docs only:** check the affected content, examples, and links.

Local checks normally use default features and skip ignored tests.
[CI](.github/workflows/ci.yml) runs a broader Rust suite on macOS and Ubuntu;
Docker checks that need a provisioned environment and live-provider tests are
opt-in. For benchmark work, follow the
[benchmark workflow](tools/benchmarks/README.md): run approved live SWE-bench
jobs in the background, preserve logs and artifacts, and record interruptions
without automatically retrying. Hosted inference may incur uncapped costs.
Distinguish agent completion from official resolution and do not treat benchmark
success as isolation evidence.

## Pull requests

Open a focused pull request against `main`. Include:

1. A short problem statement and the user-visible behavior change.
2. The affected crates or documentation and any compatibility/safety impact.
3. The exact validation commands run and their results; call out checks that
   were skipped or blocked.
4. Screenshots or a short recording for visible TUI, Web, or desktop changes, after
   checking that they contain no secrets or private paths.

Use English commit messages, preferably in the project's Conventional Commit
style (for example, `fix(server): ...` or `docs: ...`). Leave out unrelated
formatting or dependency updates, generated build output, credentials, and
machine-local configuration.
