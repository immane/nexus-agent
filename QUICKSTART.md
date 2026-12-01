# nxa — Quickstart

## Status snapshot

- See `git status` and `git log` for the current worktree and revision.
- Implementation stage: **0.4.0-beta.2**, built on the M0 runtime:
  Chat Completions, OpenAI Responses, and Anthropic Messages adapters
  (`nxa-openai`, HTTP or
  HTTPS through the system `openssl` TLS bridge) and development-mode file
  tools (`host_read`/`host_list`/`host_search`/`host_write`/`host_patch`) plus
  sandboxed `argv` execution (`host_exec`: no implicit shell, configurable network,
  `sandbox-exec` on macOS, `bwrap` on Linux) via `nxa-tools`, with shared
  project/temp/protected-path rules in `nxa-permissions`. Operations inside
  the project root and temp directories are automatic; other paths need
  approval, and `--strict-tools` restores project-jailed reads with per-call
  confirmation. Web and desktop also import authenticated local command-tool manifests
  (Settings → Plugins); each call keeps exact-call approval and runs through the
  same sandbox. No MCP or browser-code plugins.
  **Scoped M0 acceptance is complete (2026-11-02)**; see
  `docs/tasks/04-m0-gates.md` for first-execution separation, cold-cache deferral,
  and measurement limitations. This does not certify real-provider security or
  subsequent milestones.
- The [migration record](docs/tasks/08-architecture-migration.md) documents
  implemented M4 consolidation slices and passing default-feature macOS
  workspace tests. Linux filesystem/metadata and sandbox-isolation validation
  remain blocked; escaped-descendant cleanup is still limited. Continued
  macOS-only development is not cross-platform security acceptance.
- Responses and Messages are covered by offline fixtures, not universal live
  compatibility evidence. The TUI and server can use configured live providers;
  headless remains scripted. See [Testing](docs/testing.md) for routine checks
  and the optional suite. CI's Ubuntu/macOS jobs do not replace the outstanding
  platform-specific security evidence.

## Prerequisites

- Rust stable (`rust-toolchain.toml` selects the floating `stable` channel,
  not an exact version; includes `rustfmt` + `clippy`)
- `cargo-nextest` for the normal test workflow; `cargo test` is a fallback
- Python 3 (stdlib only) for `tools/perf`
- System `openssl` on `PATH` for HTTPS providers; OS sandbox support for
  `host_exec` (`sandbox-exec` on macOS, `bwrap` on Linux; no unsandboxed fallback)
- Xcode Command Line Tools on macOS if you want coverage (`llvm-cov`/`llvm-profdata`)
- `--locked --offline` checks need the toolchain and locked dependencies
  already installed/cached. Initial setup may need network access. Cargo's
  `--offline` does **not** prevent runtime model API requests or billing.

## Start from source

```sh
cargo run -p nxa-headless --locked --offline -- "hello"
# Interactive terminal; configure a provider/model below before submitting:
cargo run -p nxa-tui --locked --offline
```

### Build and install a native release archive

Packaging requires Python 3.11+ and the normal Rust build prerequisites. It
builds the current host target on Linux or macOS (no cross compilation), with
the same container features as `scripts/install.sh`, in a separate
`target/release-package` directory:

```sh
python3 scripts/package-release.py --offline
python3 scripts/test-release.py
```

Omit `--offline` only when dependency downloads are intended. The output is
`dist/nxa-<version>-<rust-host-target>.tar.gz` plus `.tar.gz.sha256`.
Existing output files are never overwritten; use `--output-dir PATH` for a new
build. Packaging rejects mismatched Python/Rust architectures (including mixed
Rosetta/native tooling) before building; platform labels come from the Rust
target. The archive contains `bin/nxa`, four private programs in `libexec/nxa/`,
`LICENSE`, `install.py`, and `manifest.json` with per-file checksums and build
provenance.
The manifest records commit, dirty state, tracked-diff hash, a content hash of
existing tracked files plus the release scripts, lockfile hash, compiler and
features. A dirty or untracked tree is explicitly marked and is
not a claim of an exact reproducible source snapshot. No publication, signing,
notarization, container images, or automatic downloads are performed.

After obtaining an archive from a trusted source, change into the directory
containing both the archive and its sidecar, then verify its checksum (macOS:
`shasum -a 256 -c FILE.tar.gz.sha256`; Linux: `sha256sum -c FILE.tar.gz.sha256`),
then extract and install without Cargo or root:

```sh
tar -xzf nxa-<version>-<rust-host-target>.tar.gz
cd nxa-<version>-<rust-host-target>
python3 install.py "$HOME/.local/bin"
```

The installer checks host OS/architecture and all five command checksums before
copying; it refuses symlink command destinations. It replaces existing regular
command files, but does not change configuration or history. Installation is
not transactional: a filesystem error during copying can leave a partial
installation. Python 3 is also needed by `nxa config`. Native runtime
dependencies (system OpenSSL and OS sandbox support, and compatible Linux
glibc) still apply. Checksums detect corruption, not authenticity. These local
artifacts are not signed or security-certified releases; container support
remains experimental and local execution remains the default. Extracted-install
smoke checks have been run on macOS arm64 and Linux x86_64 reference hosts;
other architectures and older OS/glibc versions have not been validated.

With the installation directory on `PATH`, use:

```sh
nxa --help
nxa config
nxa tui
nxa server --port 8471
nxa headless "hello"  # Scripted test runner, not a live-model client
```

In an interactive terminal, `nxa` alone opens the TUI. Otherwise it prints help.
Only `nxa` is installed in the command directory. Its private programs are
installed in `libexec/nxa/` beside that directory (by default,
`~/.local/libexec/nxa/`). Keep both directories together and add only the command
directory to `PATH`. Use a separate installation prefix for each copy of nxa.

For the experimental Apple Silicon menu-bar app and drag-to-Applications DMG,
run `scripts/package-macos-dmg.sh` on an arm64 Mac with matching Xcode/Swift and
Rust toolchains. It builds the bundled server with the `release-package` Cargo
profile, which strips symbol tables and favors size; use the ordinary release
profile when you need symbols for local diagnosis. The app starts the loopback
server and opens the workspace
in a built-in macOS WebKit window; no browser or Web App installation is needed.
**Open in Default Browser** is available in the menu bar when you want a
browser tab instead. Both paths sign in with a one-use login code. The launcher
keeps the server token in memory without using the macOS Keychain. Restarting
the service keeps the same token; quitting and relaunching generates a new
one. If an older browser tab loses access, use **Open in Default Browser**
again. **Open nxa** focuses the built-in window.
If the project is on an external volume, macOS may ask for file access again
after a new build; allow it in **System Settings → Privacy & Security →
Files and Folders**. Saved conversations are shared, but browser-local
appearance and background settings are separate. **About nxa** shows
the installed app version. The
menu can also restart the server, show logs, or quit (which stops the server).
Restart can stop a stale `nxa-server` owned by the
current user and listening on `127.0.0.1:8471`; other listeners are left alone.
Local tools are off until you choose **Open Project…** in the menu bar or in
Web Settings → Projects. Confirming a folder restarts the service, interrupts
active tasks, and remembers the folder as the startup workspace. Add or switch
additional project folders in the Web client without restarting.

New session project assignments are stored in `session-projects.json` beside
the local session store. To recover older assignments, open the original
browser at the same loopback address and port, then choose **Settings →
Projects → Preview saved session project import**. Verify the assignments
before importing, then quit and reopen the desktop app. The import only adds
matched assignments and does not copy chat history or credentials.
HTTPS model providers currently require OpenSSL with `s_client` hostname and
IP verification. The Apple Silicon app finds Homebrew's `openssl@3` without
relying on the shell's `PATH`; install it with `brew install openssl@3` if
needed. Certificate verification remains enabled.
App data and saved sessions live outside the app
bundle. This script currently produces an **unsigned, unnotarized** DMG for
local testing; it is not ready for direct public distribution.

### Experimental container mode

An explicit prototype path is available with container-enabled builds, including
the TUI and server installed by `scripts/install.sh`. This
does **not** provide a validated isolation boundary: native Linux host/LAN,
metadata, IPv6/DNS, and public-egress checks remain outstanding. Do not use it
with secrets or valuable workspace data. The workspace is live-mounted and
container tool calls can modify it. See [`containers/README.md`](containers/README.md)
and the [container design](docs/design/11-container-execution.md) before opting
in. TUI mode switching is disabled in container execution; the writable
workspace mount remains active for the lifetime of the session. Local mode
remains the default.

```sh
# Replace both references with the exact immutable repo@sha256:digest values
# for locally available, reviewed development images.
cargo run -p nxa-tui --features container --locked --offline -- \
  --execution container --tools-root "$PWD" \
  --gateway-image 'gateway@sha256:<64-hex-digest>' \
  --container-image 'worker@sha256:<64-hex-digest>'

# The server additionally requires --tools real and its normal auth token.
cargo run -p nxa-server --features container --locked --offline -- \
  --tools real --execution container --tools-root "$PWD" \
  --gateway-image 'gateway@sha256:<64-hex-digest>' \
  --container-image 'worker@sha256:<64-hex-digest>' \
  --auth-token-env NXA_SERVER_TOKEN
```

These are experimental startup options, not a supported secure deployment
recipe. Images must already be available locally; startup does not pull them.
In container mode, `host_exec` accepts exactly one of `argv` (direct execution,
no shell parsing) or `shell_command` (run as `/bin/bash -c` inside the workload).
For example, use `{"shell_command":"pytest -q tests | head -60"}` for a pipeline;
prefix the command with `set -o pipefail;` when the pipeline should fail if an
earlier stage fails. Shell commands keep the same workspace, container
authorization, deadline, cancellation and output limits as `argv`; they do not
add host access. Each call starts a new shell, so shell state is not carried
between calls. This does not change host development-mode `host_exec`, which
remains argv-only behind its mandatory OS sandbox.

## Everyday commands

```sh
cargo fmt --all --check
cargo nextest run -p nxa-runtime --locked --offline
cargo clippy -p nxa-runtime --all-targets --locked --offline -- -D warnings
# Fallback without nextest:
cargo test -p nxa-runtime --locked --offline
# Tools/TUI/server modules are registered in a shared behavior target:
cargo test -p nxa-tools --test behavior fs_patch --locked --offline
python3 -m unittest discover -s tools/perf -p 'test_*.py'
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --locked --offline
```

Select affected packages and run Cargo commands sequentially against the shared
target directory. Routine checks use default features and skip ignored tests;
the full optional suite is documented in [Testing](docs/testing.md).

## Layout

| Path | What |
|---|---|
| `crates/nxa-core` | Domain types, errors, limits, ports. Dependency-free |
| `crates/nxa-validation` | Closed M0 JSON/schema validator for tool arguments |
| `crates/nxa-config` | Revision-2 provider/protocol/model/mode config, favourites/recents, revision-1 migration, file persistence |
| `crates/nxa-context` | Pure context estimation/calibration, safe reduction planning, and untrusted memory projection; no provider/tool I/O |
| `crates/nxa-fakes` | Scripted deterministic provider/tool/store doubles (test-only) |
| `crates/nxa-tools` | Real file tools and sandboxed `host_exec`: `host_read`/`host_list`/`host_search`/`host_write`/`host_patch` plus mandatory-OS-sandbox `argv` execution; development adapters accept exact canonical runtime scopes |
| `crates/nxa-container` | Opt-in container gateway/workload lifecycle, Docker worker transport, container tool composition, and worker/keeper binaries; depends on `nxa-tools` for filesystem executors |
| `crates/nxa-permissions` | Shared canonical project/temp/protected-path rules for runtime policy and real adapters; session grants stay runtime-owned and non-persistent |
| `crates/nxa-openai` | Streaming Chat Completions, Responses, and Messages adapters over HTTP/HTTPS |
| `crates/nxa-runtime` | Single-active-run loop: policy, cancellation, quarantine, ordered events |
| `crates/nxa-server` | Loopback HTTP frontend: sessions, SSE streams, config-gated selection |
| `crates/nxa-tui` | TUI with configured live providers and opt-in scripted demo wiring |
| `crates/nxa-headless` | One-shot machine-output runner over scripted fakes |
| `crates/nxa-integration` | Cross-crate behavior and regression tests |
| `tools/perf` | stdlib-only startup/readiness measurement harnesses + their tests |
| `docs/` | Design, contracts, task gates; start at `docs/index.md` |

## Scripted runs and demo fallback

```sh
cargo run -p nxa-headless --locked --offline -- "hello"
cargo run -p nxa-tui --features demo --locked --offline -- --demo
```

Headless uses scripted provider/tools, has no approval handler, and emits
percent-encoded `key=value` records, not JSON. A leading `--mode plan` selects
read-only mode; the default is `build`. If runtime event delivery or report
retention truncates presentation data, headless reports the limitation on
stderr. If the finalized runtime snapshot cannot establish completeness, it
returns an operation error instead of presenting a complete report.
The TUI also warns when the finalized runtime snapshot reports potentially
incomplete content, or when completeness cannot be confirmed. A new submission
is deferred until the preceding run's terminal event and snapshot check have
been handled; the draft is retained. If the event stream closes before a run
reaches its terminal outcome, the TUI reports an error rather than claiming a
complete transcript. An incomplete or unconfirmed run is also summarized on
stderr after terminal restoration, even if its earlier notice was scrolled out
of view.

The TUI `demo` Cargo feature is disabled by default, including in release builds;
without it `--demo` is rejected. For performance measurements it can also be
enabled in a release build with `cargo build -p nxa-tui --release --features demo`.

The TUI uses real development tools rooted at the working directory, even with
`--demo`: project/temp operations apply for real. Demo fallback is available
only when no configured model is selected; `--demo` does not override a live
model or guarantee a side-effect-free run. Without `--demo`, an unconfigured
submission fails explicitly instead of returning a fake reply. Interactive live
TUI sessions use private local history storage; demo sessions are ephemeral.
Startup does not resolve provider credentials; the selected provider is validated
when a run is submitted. The interactive canned demo runs automatically only
when no model is selected. A selected model is never submitted automatically,
even if its credential is missing; manually submitting it can use the network.

## Use a configured model in the TUI

Configure a provider and model in the user configuration. Credentials can be
referenced by environment-variable name or stored separately by the config
helper. For environment references, export the variable **before starting the
TUI in the same shell**. No server is needed.

Configuration lookup uses `NXA_CONFIG` when nonempty, otherwise
`$XDG_CONFIG_HOME/nxa/config.json`, falling back to
`$HOME/.config/nxa/config.json` (also on macOS). The server additionally
accepts `--config PATH`, which takes precedence. The TUI intentionally has no
provider `--config` flag:

```sh
export NXA_CONFIG=/path/to/config.json
```

From the repository root, build and install `nxa` to `~/.local/bin` (or pass
another command directory). Installation requires Cargo, Python 3, and the
locked dependencies;
Cargo may use the network if they are not cached. The installed TUI and server
include experimental container support; local execution remains the default.

```sh
./scripts/install.sh
nxa config
nxa config provider
nxa config model
nxa
```

Cargo package names remain unchanged; for example,
`cargo run -p nxa-tui` still builds and launches the TUI from source.

Run `nxa config` for the interactive configuration menu. Provider presets
include DeepSeek, OpenCode Go, local Ollama, OpenAI, Anthropic, OpenRouter,
and custom endpoints.
Review the selected endpoint before supplying credentials. Deleting a provider
can also remove its associated models and their favourites/recent entries only
after confirmation; deletion of a stored key is a separate choice.
OpenCode Go requires an active subscription and an API key; nxa identifies
its requests and sends a session identifier to the official Go endpoint. Model
availability and account privacy settings remain subject to the service.

To remove the installed commands while retaining configuration and credentials,
run `./scripts/uninstall.sh` and confirm. Pass the same install directory if you
used a custom one: `./scripts/uninstall.sh /path/to/bin`.
If upgrading from a release that installed `nxa-tui`, `nxa-server`,
`nxa-headless`, and `nxa-config` directly into `bin`, remove those exact old
files manually after confirming they belong to that installation. Neither
installer nor the new uninstaller removes them automatically.

The helper uses the same `NXA_CONFIG`/XDG default path. It can save an API key
in a separate `$XDG_CONFIG_HOME/nxa/credentials.json` file (or
`$HOME/.config/nxa/credentials.json`), with file mode `0600`. Keys are
stored **in plaintext**, not encrypted; other processes running as the same
user, backups, and development tools with access to that path may read them.
Keep the credentials directory outside any workspace exposed to tools. The
helper can also retain an environment-variable reference instead. Python 3 is required at runtime;
the helper uses the installed `nxa-server` config validator before writing.
When editing a stored credential, leave the hidden API key prompt blank to keep
it, enter a new value to replace it, or enter `-` to delete it. A deleted key
must be replaced before that provider can authenticate. The credentials and
config files are saved separately; if the second save fails, the helper reports
that the credentials file was already updated.
Ensure the install directory is on `PATH`. Existing endpoint and token limits
can be cleared by entering `-`.
Avoid editing the same config concurrently; the helper detects changes made
while it is prompting, but cannot coordinate with other writers.
Provider and model entries can be selected by number or ID. When editing a
provider, the helper lists locally configured models and, if the endpoint and
credential environment variable are set, automatically requests the provider's
model list. This sends the credential to the configured endpoint, so use only a
trusted endpoint (HTTPS for remote services). Redirects are not followed;
unsupported or unavailable model-list APIs fall back to local/manual input.

Use the complete revision-2 example below. Revision 2 requires a provider
`protocol`: `chat_completions`, `openai_responses`, or `anthropic_messages`.
`adapter` (`direct` or `relay`) describes routing, not the protocol or an
implemented plugin system. Revision-1 files without `protocol` remain readable
as Chat Completions; saving writes revision 2. Missing config starts empty;
invalid config fails startup explicitly. Config saves do not create missing
parent directories, so create the chosen directory first.

### Layered operational settings

Runtime budgets are configured separately from the provider/model file, so TUI
usage saves cannot flatten operational overrides. Both TUI and server accept an
optional machine base (`/etc/nxa/base.jsonc`, or `NXA_BASE_CONFIG`),
`--base-config PATH` to select a different base, and repeatable
`--config-overlay PATH` flags. Layers merge built-in profile defaults → base →
overlays in command-line order. Use `--check-config` to validate or
`--print-effective-config` to inspect resolved values without starting the UI or
server. Operational input uses JSONC (JSON with `//` and `/* */` comments);
effective output is plain JSON. Comments are recognized only outside strings,
so string contents are preserved. Trailing commas and other JSON5 syntax are
not supported. The separate provider/model `config.json` remains strict JSON
and is unchanged.

Complete example: [`config/base.jsonc`](config/base.jsonc). It lists every
configurable runtime budget, provider deadline/retry default, tool budget,
server lifecycle setting, and TUI preference. Its values
match the existing TUI and ordinary server defaults. Choose it explicitly:

```sh
cargo run -p nxa-tui --locked --offline -- --base-config config/base.jsonc
```

For example, a partial overlay can contain:

```jsonc
{
  "revision": 1,
  "defaults": {
    "runtime": {
      "max_tool_output_bytes": 131072
    }
  },
  "profiles": {
    "tui": {
      "runtime": {
        // Override only the TUI turn budget.
        "max_model_turns_per_run": 96
      }
    }
  }
}
```

The TUI and server profiles list every configurable core budget: turn and tool-call
limits, run/tool/approval timeouts, retained context, argument assembly and
tool output byte limits, event channel capacities, and concurrent operations.
Only `tui` and `server` profiles belong in the shared `base.jsonc`.
[`config/benchmark.jsonc`](config/benchmark.jsonc) is an ordinary settings file
with the same schema, provided as an example for benchmark budgets. Use it with
`--benchmark-pilot --base-config config/benchmark.jsonc`; the benchmark profile
and ordinary TUI, server, and scripted headless runs also use these runtime
limits by default. TUI and server base files and overlays can override them;
headless remains fake-only. Snapshot summaries retain at most 512 tool
outcomes even though the run budget allows 4096 calls, and report truncation
when that bound is exceeded. This file does **not** select
container execution, real tools, images, or credentials. A benchmark pilot
requires a container-enabled build, explicit container/real-tool selection,
immutable gateway and workload image references, and an auth-token environment
variable. For example, after preparing the images and provider config:

```sh
cargo run -p nxa-server --features container --locked --offline -- \
  --benchmark-pilot \
  --base-config config/benchmark.jsonc \
  --config /path/to/provider-config.json \
  --execution container --tools real \
  --gateway-image 'GATEWAY@sha256:DIGEST' \
  --container-image 'WORKLOAD@sha256:DIGEST' \
  --auth-token-env NXA_BENCH_SMOKE_TOKEN
```

Set `NXA_BENCH_SMOKE_TOKEN` and the provider credential referenced by the
selected user config in the environment of the server process; never put secret
values in config files or command arguments. Replace the image placeholders
with valid immutable references. See the [benchmark run notes](docs/research/agent-benchmarks.md)
for image preparation and workspace requirements. There is no benchmark-specific
config option, environment variable, or reserved file name. Provider sections
include `connect_timeout_seconds` (10),
`context_discovery_timeout_seconds` (10), `fallback_call_timeout_seconds` (600),
and `retry_backoff_seconds` ([1, 2, 5, 10, 30, 60]). Frontend presentation
overrides belong in top-level `tui`, `defaults.tui`, or `profiles.tui.tui`; nested partial
overrides inherit previous values. Unknown fields, invalid types, duplicate
keys, and invalid inactive profiles fail validation. Each file is limited to
65,536 bytes, with bounded reads. Plain operational JSON remains valid;
existing operational TOML must be converted to JSONC. Filename extensions do
not select the parser; operational settings have no TOML dependency.
Within each layer, defaults apply first, then top-level `tui`, then the selected
profile. Theme colors accept `default`, snake-case ANSI names, `#RRGGBB`, or
`index:0` through `index:255`; see `config/base.jsonc` for all presentation keys.
The effective snapshot reports merged settings, not a relaxation of existing
tool/runtime safety caps (for example, the core 262,144-byte tool-output cap).

Server lifecycle settings belong in `defaults.server` or `profiles.server.server`:
`max_connections` defaults to 64 (range 1–64), `max_sessions` to 128 (1–128),
`session_idle_seconds` to 1800, and `session_cleanup_interval_seconds` to 60
(both durations accept 1–86,400 seconds). Settings are applied at startup;
they do not change bind/authentication policy or tool permissions. Idle cleanup
still retains sessions with active work, streams, or external owners. Expiry is
checked periodically, so an eligible idle session may remain until the next pass.

Existing startup options can also have defaults under `defaults.launch` or the
selected profile's `launch`: `execution` (`local` or `container`),
`strict_tools`, `tools_root`, `server_port`, `server_tools` (`fake` or `real`),
`session_store`, and `auth_token_env` (an environment-variable **name**, never
the token). Container image references remain in the provider/model config or
CLI because that is where they are already stored. An explicit CLI option wins;
otherwise launch settings apply, then the existing built-in behavior. For
example, setting `execution` to `container` and the two image references allows
TUI startup without repeating `--execution container`; `--execution local`
still forces local execution. These are startup-only defaults, not hot reload or
permission-policy overrides. `strict_tools: true` can tighten execution; config
cannot disable strict mode selected by `--strict-tools`.

Tool budgets belong in `defaults.tools` or `profiles.tui.tools` /
`profiles.server.tools`: `list_entry_limit` defaults to 10,000 entries (range
1–10,000), and `search_file_bytes` to 1,048,576 bytes per file (1–1,048,576).
These startup settings apply to both strict/development host tools and container
file tools; they do not change approval or filesystem scope. Listing may return
a truncated subset when the cap is exceeded; directory enumeration happens
before sorting, so the subset is not guaranteed to be the first sorted entries.
Search examines a bounded prefix and reports truncation; an incomplete final
UTF-8 character at the byte boundary is excluded from that prefix.
Container workers now require protocol version 2. Rebuild workload images from
this revision before using container tools; old images fail explicitly rather
than ignoring configured budgets (see [container build instructions](containers/README.md#build-and-checks)).

```sh
cargo run -p nxa-tui --locked --offline -- --tools-root /path/to/project
```

`--tools-root` names the project root (default: the working directory) and
real tools are live by default in development mode: reads, listings,
searches, writes, patches, and sandboxed `host_exec` inside the project or
temp directories need no approval, while file access to other paths parks on
an approval card (`a` allows once, `s` grants that directory for the
session, `d` denies). `host_exec` takes an `argv` array with no shell, reads
broadly except protected credential paths, writes only the project/temp
roots or a declared approved directory, and enables networking by default.
`--strict-tools` restores the strict policy: project-jailed reads with
per-call confirmation for writes and exec. `--demo` only affects provider
wiring and transcript fallback, not tool mode. File tools now bind access to
descriptors and stage same-directory replacements: new-file creation is
no-clobber, multi-hardlink mutations are refused, and supported metadata must
be preserved or replacement fails closed. Atomic visibility is not crash
durability; external-writer conflict detection is best-effort, not a universal
race guarantee. These filesystem changes have macOS evidence only; Linux
validation remains blocked. See the [migration record](docs/tasks/08-architecture-migration.md).

### Tool network access

**Migration:** local real tools previously denied networking. They now enable it
by default, in both development and strict modes. To retain the previous offline
  behavior, pass `--network disabled` to `nxa tui` or `nxa server`, or supply an
operational settings overlay before upgrading/restarting:

```json
{
  "revision": 1,
  "defaults": {
    "tools": { "network_access": false }
  }
}
```

```sh
nxa tui --network disabled
nxa server --network disabled --tools real --tools-root /absolute/project \
  --auth-token-env NXA_SERVER_TOKEN
# Or use the operational overlay, not the provider/model config.json:
nxa tui --config-overlay /absolute/offline.jsonc
```

`--network enabled|disabled` overrides the operational base/overlays. Duplicate
or invalid flags fail explicitly. `--print-effective-config` includes this CLI
override in `tools.network_access`. The policy is bound to new sessions at
startup; restarting or restoring a transcript does not revive old approvals.
There is no model-call network flag, live toggle, or unsandboxed retry.

Local online tools use host routing and can reach loopback, LAN/VPN, and metadata
services; Linux shares the host network namespace, including listener binding.
On macOS the added permission is outbound-only, not general inbound access.
Do not treat online local execution as hostile-code isolation or prevention of
source-code uploads. The filesystem sandbox, protected paths, cleared
environment, write scopes, deadlines, and approvals remain enforced. Strict
execution still prompts even when networking is enabled.

Container online mode keeps the existing experimental public-egress gateway,
host/LAN/metadata restrictions, and IPv6 denial. Offline mode creates that
gateway with `--network none`; workloads share the isolated namespace and retain
only local DNS readiness. It does not publish ports or use host networking.
Container security validation remains incomplete, particularly native Linux.

This is **tool offline mode**, not application-wide offline mode: provider
requests and discovery remain separate, and the Web server stays on
`127.0.0.1`. No provider/server tokens, SSH agent, or host proxy variables are
automatically passed to commands. Public dependency downloads may work while
authenticated registries, private Git, proxy-only environments, or external
cache directories still require separate support/approval. TLS verification is
not disabled. Cancelling a command cannot recall uploaded data or undo a remote
write; do not blindly retry uncertain network operations.

### Bounded file reads

`host_read` returns bounded UTF-8 **byte pages**, on both host and container
backends. Arguments are `path`, optional zero-based byte `offset` (default `0`),
and optional integer `limit` (default `8192`, range `4..16384` source bytes).
For example, `{"path":"CHANGELOG.md","offset":0,"limit":8192}` reads the
first page. When more bytes remain, the result has `truncated=true` and starts
with `[more; next_offset=N]`; continue with that exact `offset=N`. The header
is not file content. Pages may end mid-line, but never split UTF-8 characters
or skip unread bytes. Offsets are not line numbers; no line numbering or total
file size is reported. The output budget includes the continuation header and
may reduce the page size; a budget too small for a header plus one character
fails rather than emitting an unusable cursor. An offset inside a UTF-8
character is invalid; an offset at or beyond EOF returns empty content.
Reads do not snapshot the file, so concurrent edits can change later pages.
If later context compaction marks a result as a model-context projection, its
cursor still refers to the original page; re-read that page's original offset
to recover omitted middle content rather than treating the preview as complete.
Existing path scopes, protected-path restrictions, and jail checks still apply.

The TUI shows `host_read` and `host_list` as non-collapsible path/status rows,
including restored history. File contents and directory listings are not
displayed; the model still receives tool results and source-history persistence
is unchanged.

TUI presentation retains up to 512 KiB per entry and 4 MiB across entries,
including line bookkeeping. Longer entries show a truncation marker; older
entries may be removed when the aggregate budget is reached. Provider and tool
output budgets apply independently of these presentation limits.

Changing the environment in another shell does not change a running TUI's
credentials; restart it after changing credentials.

Completed exchanges are retained in memory for follow-up tasks within the
same session. `:session new` starts isolated context; `:session list` and
`:session switch <target>` manage up to 16 in-memory sessions. Retention is bounded
by context-item limits and 1 MiB per runtime; oldest complete exchanges are
evicted when necessary, never individual tool-call/result pairs. Failed,
cancelled, and limited runs are not retained—even if a tool already changed
a file. Cancellation is not rollback; reread affected files before relying
on their state. Restarting loses this history; disk restore is not implemented.

Use `:model` (or `:model set <id>`) to select a configured model. Startup prefers
the first recent, then favourite, then configured model. `Tab` in the composer
cycles `build`, read-only `plan`, and custom modes; `default_mode` initializes
the TUI. Headless defaults to `build` unless a leading `--mode` is supplied.
`:help` shows commands and keys; `:q` exits. Slash-prefixed text is not a session
command.

`Ctrl+R` toggles all provider-returned reasoning in the TUI. It is hidden by
default; the preference is saved in the user config and restored on next start.

The footer is the only run-status indicator: `idle`, `running`, tool execution,
approval waiting or the final outcome. Active model/tool work uses a cyan dot
spinner; waiting and finished states do not animate. It also shows the latest
task request's estimated input
tokens and percentage of its known context window (for example `~12.3K (12%)`),
then the version at the right edge. `~` marks an estimate, not a live token
count; missing input or window information is shown as `--`. Summary requests
do not replace the task estimate.

### TUI diagnostics

Interactive non-demo runs automatically retain metadata-only runtime diagnostics:

- macOS: `~/Library/Application Support/nxa/logs/tui-runtime.log`
- Linux/other Unix: `${XDG_STATE_HOME:-$HOME/.local/state}/nxa/logs/tui-runtime.log`

The current file and one rotated file (`tui-runtime.log.1`) each hold at most
1 MiB; older records are overwritten on rotation, with no age-based retention.
An empty `tui-runtime.lock` serializes writes/rotation across local TUI processes.
Directories are owner-only (0700), files owner-only (0600); unsafe existing log
paths cause startup to fail rather than following symlinks or broadening access.
Records over 4 KiB are refused. Later write failures produce a TUI notice and
fall back to stderr only when it is redirected, never to the TUI-owned terminal.

Records contain timestamps, host-generated run/turn identifiers, byte/count
metrics, context budgets, output-limit recovery decisions, and terminal outcome,
error category, source-persistence status, duration, and delivery metadata.
Provisional-stream limit records identify the exhausted budget and counters;
normal text or reasoning fragments are not limited by their individual count.
They do **not** contain prompts, response/reasoning text, tool arguments/results,
provider payloads, credentials, or error-message text. Logging does not change
retry policy or budgets. Logs are not conversation archives or saved terminal
checkpoints: “source history saved” in the completion line refers only to source
history, not a saved terminal outcome. `--demo` does not open the user's logs;
redirect stderr to retain its diagnostics. Noninteractive behavior is unchanged.

### Automatic context management

All three provider protocols accept the same optional configuration fields.
At the document root, `context_management` defaults to:

```json
{
  "trigger_percent": 65,
  "target_percent": 10,
  "strategy": "summarize"
}
```

Percentages are integers and must satisfy
`0 < target_percent < trigger_percent < 100`; `target_percent: 5` is supported.
The other strategy value is `"truncate"`. A model entry may supply its own
`context_management` object, replacing the global policy. Omitted fields in
that object use the built-in defaults, not individual global fields.

A model entry may set `context_window_tokens`, for example `94208` for a
92 × 1024-token window. A provider may set the same field for its
`default_model` only; selecting another model does not inherit that limit.
Explicit model limits take precedence. For the official OpenCode Go endpoint,
nxa can also discover the selected model's context window from the public
models.dev catalog, without sending provider credentials to the catalog. This
requires network access and catalog metadata can change; a failed lookup or an
unknown model leaves the window unknown. Discovered limits are held in memory,
not written into the user config; catalog metadata does not guarantee the
serving instance's effective limit. Set an explicit limit when the service
requires a different one. Ollama uses its own model metadata.
Catalog discovery uses `context_discovery_timeout_seconds` (10 seconds by
default); an explicit shorter timeout remains in effect. TUI diagnostics record
the lookup outcome, elapsed time and discovered window, without credentials or
response contents. Provider diagnostics never write directly to an interactive
terminal; additional request details are available when stderr is redirected.
Zero, explicit null, and invalid types are rejected.

TUI/server pass these settings through the provider interface; the runtime
snapshots them at admission. A known window enables automatic reduction before
model requests. `summarize` uses an additional tool-free model turn to replace
eligible completed history with derived memory; `truncate` removes eligible
history without an extra model call. The target is best-effort: current tasks,
recent exchanges, and evidence of uncertain tool effects take precedence over
the requested percentage. Required instructions and tool definitions also
consume the window, so a 5% target may not be reachable.
Uncertain execution records remain intact, but do not block removal of later
safe, paired exchanges or separate completed tasks. If safe history reduction
still leaves window pressure, the model-only request view shortens older tool
output bodies to a UTF-8-safe head/tail preview (up to 2 KiB plus an explicit
omission notice). Call identities/arguments, status, effects, evidence, and
provider-required reasoning remain unchanged; the latest complete tool group
is normally not shortened. If that still leaves less than the normal generation
reserve, the request view also shortens the latest complete tool group's output
bodies as an emergency fallback, with the same metadata and omission markers.
Emergency previews shrink from 2 KiB down to 128 bytes of head/tail text per
result as needed; the omission notice is additional to that budget.
Projected output is marked truncated, and unknown effects
remain unresolved, never permission to retry. The source records are not
rewritten by this projection. Unknown windows and opaque provider continuations
do not enable it. If the retained evidence still exhausts the window, the run
stops rather than silently discarding it.

Input occupancy is an estimate, not a tokenizer-exact measurement or cumulative
run usage. It includes instructions, runtime notes, conversation/reasoning, and
tool schemas. Output tokens have a separate ceiling from response/tool bytes;
runtime reserves generation headroom rather than always requesting the legacy
byte-derived token limit. Normal turns reserve up to one quarter of the window,
capped at 16,384 output tokens; internal summaries are capped at 2,048 output
tokens and 8 KiB of retained text. A single generation can still reach its
output limit.

The initial input estimate has a 25% safety margin, increased when final
per-request provider input usage shows underestimation. Summary calls consume
model turns, usage, and run time like normal requests; their text is internal
derived memory, not a new user-facing answer or execution evidence. If a safe
summary cannot fit, fails validation, or leaves too little budget for continuing,
the runtime may fall back to safe truncation with an explicit omission notice.
Cancellation, deadline expiry, and exhausted limits do not authorize another
model call. Memory is bounded and session-local, not durable storage.

Window provenance distinguishes configured, provider-reported, and
model-metadata values. Configured `context_window_tokens` always wins. For
Ollama endpoints (port `11434` or a hostname containing `ollama`), the adapter
makes one bounded, best-effort read-only Ollama `/api/show` request when no
window is configured:
it prefers the model's `num_ctx` parameter, then falls back to an architecture
`context_length` field. This does not load a model or change Ollama settings.
Other protocols/providers, unsupported metadata, and discovery failures leave
the window unknown; no model-name inference is used. The discovered value is
cached for that selected model in the TUI process but is not written to config.
Unknown windows retain byte/item protections and do not claim token occupancy.
No live benchmark runs are started by this feature.

## Test a real LLM (local Ollama, end to end)

The deterministic tests live in `cargo test -p nxa-openai --locked --offline` (loopback
mock, no external API). To run a live model, use an OpenAI-compatible
endpoint such as Ollama. HTTPS endpoints require the system `openssl`
executable; certificate and hostname verification remain enabled.

```sh
ollama pull llama3.1
export OLLAMA_API_KEY=dummy   # local Ollama ignores it; the credential gate still requires it set
export NXA_SERVER_TOKEN="$(openssl rand -hex 32)"
export NXA_CONFIG="$(mktemp)"
cat > "$NXA_CONFIG" <<'EOF'
{
  "revision": 2,
  "providers": [
    {
      "id": "ollama",
      "display_name": "Ollama (local)",
      "adapter": "direct",
      "protocol": "chat_completions",
      "endpoint": "http://localhost:11434/v1",
      "credential": {"env": "OLLAMA_API_KEY"},
      "default_model": "llama3.1"
    }
  ],
  "models": [
    {"id": "local", "provider": "ollama", "name": "llama3.1"}
  ],
  "favourites": ["local"],
  "recent": []
}
EOF
# TUI alternative: run this instead of the server in the same shell:
# cargo run -p nxa-tui --locked --offline -- --tools-root /path/to/project
cargo run -p nxa-server --locked --offline -- --port 8471 --config "$NXA_CONFIG" --auth-token-env NXA_SERVER_TOKEN
```

The temporary config is selected for this shell's runs; remove it after use,
or copy it into your chosen persistent config location. Live calls require
Ollama running locally. The server listens only on `127.0.0.1`; configured
providers or real tools require the 64-hex-character bearer token. This token
grants server-wide route access, including approvals; session IDs are not
credentials. Only the fake-only server demo may run without authentication.

Open `http://127.0.0.1:8471/` for the embedded web client (no separate
frontend install or build). It connects to `/health`, `/config`, and `/projects`
on load, lets you choose a configured model and project, creates a session on
the first message, and then uses the loopback HTTP and SSE APIs for the live
transcript, tool activity, approvals, cancellation, usage, and terminal outcome.
If no provider is configured, the model menu offers the test-only demo script.

Start a message with `/` to open composer commands. In a local project, type
`@` to browse its files and folders. Use the arrow keys to select a suggestion,
Enter to confirm, Tab to enter a selected folder, and Escape to close the menu.
Selecting a file inserts its project-relative path; it does not read the file
or attach its contents.

With a configured model selected, click **+**, use `/attach`, or paste a file
with Ctrl+V / Command+V when the browser exposes it as a clipboard file.
Attachments stay in the draft until Send or Steer. The server accepts up to
four UTF-8 text files (24 KiB total) and sends their contents as reference text
to the selected model; they can also remain in saved conversation history.
The composer accepts up to four PNG or JPEG images in the same message, with
individual previews. You can mix them with text files. Images up to 10 MiB
are sent unchanged; larger images are resized and converted to JPEG in the
browser before upload. The combined image upload limit is 20 MiB.
No model option is required: nxa sends images in the selected protocol's
native format. The service may ignore an image or reject a request if the
model does not support it; nxa does not silently resend without the image.
Use Send or Queue for images; Steer still accepts text only. Up to 192 KiB of
image data per message is retained for later turns. Remaining images are
available in the current run only; saved history shows attachment markers.
Ordinary text pastes are unchanged. Other binary documents are not supported.

Use `/skills` to browse and preview local user Skills in the authenticated Web
client or macOS app. In the TUI, use `:skills` to list them and
`:skills user:<name>` to preview one. Place each `SKILL.md` in `skills/<name>/` next to the nxa
configuration file. Previewing alone does not send a Skill to the model.
Choose **Use for next task** in the Web preview, or use `:skills use user:<name>`
in the TUI (`:skills clear` to remove it). The selected body is read when the
task starts and is supplied to that run only, not saved or automatically
replayed as conversation history. Web Skills use Send or Queue, not Steer.
Automatic selection and project Skills are not enabled.

Use the tool-mode badge beside the run status to select **Read only** for
planning without edits or commands. **Auto in project** uses the server's
existing development permissions; strict and container setups keep their own
default labels and rules. Changing the badge affects new submissions only,
not active or already queued runs.

Real local tools remain an explicit startup choice; the web page cannot switch
the server out of fake mode. Use, for example:

```sh
nxa server --tools real --tools-root /absolute/project \
  --auth-token-env NXA_SERVER_TOKEN
```

Open **Settings** to enter the 64-hex-character bearer token. Projects form a
tree in the left sidebar; expand a project to reach its sessions. The **+**
beside a project starts a new session in that project, while the **+** in the
Projects heading opens the project section in Settings, where roots are added or
removed. Use **Choose folder…** to open a native directory dialog on the computer
running the server; the path is read-only in the Web form and no files are
uploaded. The project name is optional and defaults to the folder name. Native
selection requires a macOS desktop session, or Linux with `zenity` or `kdialog`;
headless servers and unsupported platforms report an explicit error. Only one
dialog can be open at a time, with a two-minute timeout. Cancelling keeps the
current selection, and choosing a folder does not register it until **Add project**.
A project is an existing absolute directory used as the session's local
tool root. The server refuses the filesystem root, the user's home or an
ancestor, common system roots, and known credential directories. Projects are
stored in `projects.json` next to the configured `config.json`, with owner-only
permissions; removing a project is refused while a retained session still
references it. Starting a new session in a different project while a session
exists asks for confirmation first.

In **Settings → Providers / Models**, choose **Add** or **Edit** to open a
dedicated editor; **Cancel** returns to the list. Unsaved edits are protected
when replacing a draft or leaving the page. Advanced limits/thinking are
collapsed unless the edited entry already has overrides. A provider's **+ Model**
action opens a new model with that provider selected. Local IDs cannot be renamed,
and a new entry cannot silently overwrite an existing ID.

When adding a provider, pick an OpenCode Go, DeepSeek, OpenAI, Ollama,
Anthropic, or OpenRouter preset, or enter a custom connection. Presets fill
connection settings without contacting the service; review them and enter a
model ID your account or local installation supports. Local Ollama at the
preset loopback endpoint can be saved without a real API key. After saving,
**Add model to composer…** opens an editable model draft for the default
model (or opens that model if it already exists).

Providers support environment-variable credential references or an API key saved
privately on the server. Stored keys are never returned to the browser. Providers
can be deleted once all referencing models are reassigned; model deletion still
requires editing `config.json`. Configuration edits apply to new or restored
sessions. The composer model selector changes the next task's model in an existing
session when `--session-store` is enabled; active runs and project tools are unchanged.

After a successful connection, the bearer token is saved in same-origin browser
storage and reused on launch. Disconnect removes it; invalid saved credentials
are cleared on authentication failure. Same-origin scripts can read it, so use
only a trusted local browser profile. If storage is unavailable, the connection
works in memory only. **Settings → Appearance** offers clickable palette previews:
Graphite, Midnight, Forest, Ocean and Amethyst (dark), Paper, Sand, Blossom and
Lavender (light), or System to follow the device. Changes apply immediately and
are remembered in this browser; the radio cards also support arrow-key selection.
The static shell is public, but API authentication and Host/Origin checks remain
enforced. Assistant text renders a bounded Markdown subset (headings, emphasis,
lists, quotes, fenced code, tables, and safe links); raw HTML, images, and syntax
highlighting are not rendered. Start the server with `--session-store DIRECTORY`
to enable the saved-session project tree, transcript restore, and continuation
across reloads or server restarts. The browser remembers the current session id
and its provider/model/project binding; a different browser must select valid
bindings. An active run is not resumed or cancelled by closing the page. There is
no file browser. Assets are embedded uncompressed; release compression and
long-lived asset caching are not implemented.

In the server terminal, keep the generated token available through your
secret manager or another secret-safe channel. In the client terminal, read
it without echoing or putting it in shell history (then export it):

```sh
read -s NXA_SERVER_TOKEN
export NXA_SERVER_TOKEN
```

Session tools stay scripted fakes unless `--tools real` is also passed. This
creates a private, temporary curl config so the expanded credential is not
present in curl's command-line arguments. The trap removes the file on exit:

```sh
umask 077
AUTH_CONFIG=$(mktemp)
trap 'rm -f "$AUTH_CONFIG"; unset NXA_SERVER_TOKEN' EXIT
printf 'header = "Authorization: Bearer %s"\n' "$NXA_SERVER_TOKEN" > "$AUTH_CONFIG"
SID=$(curl -s --config "$AUTH_CONFIG" -X POST localhost:8471/sessions -d '{"provider":"ollama","model":"local"}' \
  | python3 -c "import json,sys; print(json.load(sys.stdin)['session'])")
RID=$(curl -s --config "$AUTH_CONFIG" -X POST localhost:8471/sessions/$SID/runs -d '{"input":"say hi in five words"}' \
  | python3 -c "import json,sys; print(json.load(sys.stdin)['run'])")
curl -sN --config "$AUTH_CONFIG" localhost:8471/sessions/$SID/runs/$RID/events
```

Expect the model's text, then a terminal `completed`. If a tool call requires
confirmation, an `approval-required` event appears: approve it with its
exact ids (`POST .../approve {"approval":"...","call":"..."}`) and the
run continues. External-path approvals additionally accept
`"scope":"session-directory"`, which grants the runtime-published directory
for that session only. Real file tools additionally need
`--tools real --tools-root <dir>` (development mode by default,
`--strict-tools` for the strict policy): project/temp operations are
automatic, other paths need approval, and paths to protected credential
files are refused.

Session provider/model selection is fixed at creation. The `model` field is a
configured model ID (`local` here), not arbitrary vendor text. Run submissions
may omit selection or repeat the binding; conflicting selections fail `400`.
The server does not expose the TUI/headless agent-mode selector.

API sanity check that does not invoke a model:

```sh
curl -s --config "$AUTH_CONFIG" -X POST localhost:8471/sessions -d '{"provider":"ghost"}'       # 400 unknown
```

To test the `503` credential gate, stop the server, unset `OLLAMA_API_KEY` in
its environment, restart it with the same config, and try to create the Ollama
session again. Session creation fails before any provider network request.

## Use a hosted model

Same configuration shape with an `https` endpoint; export the referenced
variable **before starting** (TUI or server) in the same shell. The value
is referenced by name only, never embedded in JSON. Replace the endpoint and
model placeholders with values supported by your service:

```json
{
  "revision": 2,
  "providers": [
    {
      "id": "hosted",
      "display_name": "Hosted provider",
      "adapter": "direct",
      "protocol": "chat_completions",
      "endpoint": "https://YOUR_PROVIDER_HOST/v1",
      "credential": {"env": "HOSTED_API_KEY"},
      "default_model": "YOUR_MODEL_NAME"
    }
  ],
  "models": [
    {"id": "hosted-model", "provider": "hosted", "name": "YOUR_MODEL_NAME"}
  ],
  "favourites": ["hosted-model"],
  "recent": []
}
```

Set `HOSTED_API_KEY` securely in the launching shell, then use
`:model set hosted-model` in the TUI; requests are billable. Follow-up tasks
reuse bounded context. Thinking/continuation data is protocol-specific;
unsupported replay is rejected, not silently rewritten.

For Responses or Messages, use `openai_responses` or `anthropic_messages` and
the corresponding service base URL/model. Chat Completions appends
`/chat/completions`; Responses and Messages append `/responses` or `/messages`
when the base ends in `/v1`, otherwise `/v1/responses` or `/v1/messages`.
Do not supply the complete request URL as the base. These adapters have offline
fixtures; verify the particular service/model before relying on compatibility.

## Perf harnesses

```sh
python3 tools/perf/startup.py <binary> --mode warm --json /tmp/perf.json -- --args
python3 tools/perf/readiness.py <binary> --help
```

Cold-cache runs need an explicit user-supplied `--purge-cmd`; without one they are labeled unprepared-cache, never genuinely cold. Cancel/input observations are observational markers only, not lifecycle proof. Details in `tools/perf/README.md`.

## Coverage (optional)

Coverage is measured on demand, not a published fixed percentage. Compile and
test with `RUSTFLAGS='-C instrument-coverage'`, directing `LLVM_PROFILE_FILE`
to a fresh private directory with a `%p.profraw` filename. Merge profiles with
`llvm-profdata`, then report against the corresponding instrumented test
executables with `llvm-cov`. Both LLVM tools must match the Rust compiler's
LLVM version; macOS `xcrun` tools are usable only when they match. Do not mix
profiles or executable artifacts from different builds. This is separate from
the routine default-feature test workflow.

## What NOT to expect

- Provider transport covers HTTP and HTTPS (HTTPS via the system `openssl`
  bridge) with protocol-specific streaming SSE; Gemini, external plugins,
  and durable history are not implemented (ephemeral store only).
- Recorded performance numbers are historical characterization, not acceptance evidence; PTY/idle/streaming baselines are still pending.
- No Linux security-readiness or complete descendant-cleanup claim: the
  migration record's platform blockers and cleanup limitations still apply.
- CI has Ubuntu/macOS checks; exact toolchain pinning is still open. Coverage
  tools must match the Rust compiler's LLVM version; Xcode tools may not match.
