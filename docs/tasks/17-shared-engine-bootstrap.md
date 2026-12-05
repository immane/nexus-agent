# One Engine, two transports: shared production Bootstrap and thin clients

**Status: owner-confirmed direction; migration not implemented.** Finish the
current [native Windows milestone](16-windows-native-port.md) first. This task
does not require waiting for Windows Stable. The wire revision, physical crate
layout, winning binary layout, final installer format and measured package sizes
are open until their respective gates below. Owner decisions D1–D5
([Decided assembly differences](#decided-assembly-differences)) are accepted.
Unified history through
per-session locking is an owner-confirmed direction for a later, separate
stage ([below](#unified-history-per-session-locking)); Stages 0–4 keep the
current two stores.

## Target and stopping point

Server and Headless are **transport adapters, not two agents**. Extract the
Server's production initialization into a common Bootstrap. Keep one execution
engine (`nxa-runtime` and its existing ports), one permission mechanism and one
semantic Command/Reply/Event contract. The desktop App, browser and TUI are
clients. The five surfaces to distribute are App, Web, Server, Headless and TUI;
this is neither five copies of the engine nor a requirement for one process.

```text
Desktop App (system webview) ─┐
Browser (same Web assets) ────┴─ HTTP + SSE ── Server adapter ─────┐
                                                                 ├─ Command / Reply / Event ─ Engine
TUI (terminal owner) ────────── private pipes ─ Headless adapter ─┘
                                             Interactive Mode

Both production entry points: launch options → Bootstrap → session/runtime assembly
One-shot Mode: one task → same execution semantics → report + exit (scripted today)
```

App continues to manage its local Server. TUI starts its own Headless child
on demand and manages its lifetime. Neither a running desktop app, a daemon,
a port nor an HTTP bearer token is a prerequisite for terminal use. This keeps
the terminal front end independently composable: a process can drive the
documented stdio protocol without a terminal renderer. Process separation is a
lifecycle boundary, not a replacement for tool authorization or OS sandboxing.

Keeping the direct `TUI → Runtime` call would avoid a process launch but leave
the terminal executable responsible for production assembly. Requiring
`TUI → HTTP Server` would reuse the network adapter but couple local terminal
startup and shutdown to server discovery, authentication and service lifetime.
Private stdio buys a thin, pipeable client at the cost of framing, flow control
and one child launch. Measure those costs before changing the default.

The first release of this migration does **not** attach TUI to a live Web run,
merge histories, require simultaneous editors, or equalize all frontend
features. Sharing an executable shares code, not an active run or permission
grant. Live handoff would require one process owning the session, rules for
subscription, approval/cancel authority, disconnect and reattachment. Treat
that as a separate product decision; opening the same store twice is not an
implementation of handoff.

## Current code and extraction boundary

| Starting point | What to extract or preserve |
| --- | --- |
| [Server startup](../../crates/nxa-server/src/main.rs) (`main`, `resolve_launch_options`) | Existing production source of truth: resolve user configuration and operational profiles/overlays, CLI overrides, limits, provider/tool settings, local/strict/container selection, workspace and image validation, and the explicitly selected storage backend. Today these steps are interleaved with CLI exits, auth, binding a listener, and starting connection threads. |
| [Server sessions](../../crates/nxa-server/src/server.rs) (`build_session`, `select_provider`, `session_tools`) | Real adapters, tool registrations, policy, instructions and `Runtime` are assembled **per session**, not just in `main`. Extract the production assembly here too. Preserve the timing of credential/model resolution; do not build a provider for every configured model at process launch. |
| [TUI composition](../../crates/nxa-tui/src/main.rs) (`SessionSlot`, `SessionRegistry`, `build_live_runtime_with_store`, `PerRunProvider`) and [delegation](../../crates/nxa-tui/src/delegation.rs) | Slots currently own runtime handles and event receivers. The binary also opens storage, resolves models and tools, reads Skills and project paths, records usage, and reconciles active slots on exit. These are real migration work, not just a rewrite of `submit`. |
| [Headless runner](../../crates/nxa-headless/src/lib.rs) | Existing one-task scripted runner with a machine-output contract. It is neither a bidirectional transport nor a production provider CLI. The non-TTY scripted transcript in `nxa-tui --demo` is a separate compatibility case. |
| [Web](../design/14-web-client.md) and [macOS launcher](../../packaging/macos/NXA/main.swift) | Already thin clients. The launcher manages the bundled server, credentials, login, health and restart; the browser uses the existing HTTP/SSE surface. No frontend rewrite is needed to extract Bootstrap. |

### Bootstrap owns construction, not transport

1. **Process initialization:** accept explicit launch options/profile, resolve
   and validate settings, open the selected store and return the initialized
   resources or a typed error. Preserve config precedence, missing-vs-invalid
   configuration behavior and private storage ownership. Keep `--check-config`
   and `--print-effective-config` usable without starting a service. Bootstrap
   does not print to stdout, call `process::exit`, bind a socket, read stdin,
   change terminal mode or assume a desktop launcher.
2. **Session construction:** from those resources and the admitted session
   options, assemble the actual provider binding, tool set, policy, approval
   handler availability, instructions and store handle; return the runtime
   handle and event streams. Keep concrete dependencies at this composition
   boundary. Do not make Headless construct an HTTP `Server` to get a runtime,
   make `nxa-runtime` depend on concrete providers, or turn `nxa-core` (domain
   types and contracts) into an executable. `nxa-engine` is a possible private
   artifact name, not a required rename.
3. **Transport adapters:** Server owns HTTP parsing, bearer/Host/Origin checks,
   routes/status codes, static assets, SSE delivery, listeners and connection
   limits. Headless owns invocation mode, pipe framing, request correlation,
   output and EOF. Both submit admitted commands; neither evaluates a second
   permission policy, sequences its own agent loop or fabricates outcomes.
   Keep Web-only admission/queue, attachments, plugin management, desktop
   login and project-catalog behavior intact during extraction. Share a
   concrete backend operation when a second caller needs it; do not expose
   every Web management route over stdio.
4. **Clients:** TUI owns drafts, focus, selection, input, keymaps, clipboard,
   formatting, scrollback, bounded presentation caches and terminal restoration.
   It can display an approval and send the user's choice, not execute the tool.
   Browser/desktop keep their own drafts, appearance, navigation and native
   window/picker behavior. Backend-owned data reaches the UI by command,
   snapshot or event, not through direct config, store or tool access.

This advances the [previous composition work](08-architecture-migration.md):
reuse existing strict/development tool constructors and the runtime; the new
reason for extracting more is a second **production transport**. Start with
ordinary functions/modules. Neither a new service framework nor a rewrite of
the provider/tool ports is a prerequisite.

### Shared tool contracts and platform limits

The Windows Beta slice is merged at `d7e8fa9`; packaged Windows acceptance
remains pending. Its tool wiring still duplicates contracts instead of owning
them once. This belongs to the Bootstrap boundary: changing a page size,
listing budget, search budget, preview limit or command-output cap must not
require coordinated edits in both the Unix and Windows adapters.

| Concern | Current drift |
| --- | --- |
| Read/list wire contract | `READ_SCHEMA`, `LIST_SCHEMA`, `read_page`, `read_text_page` and `READ_CHUNK_BYTES` exist in both [fs.rs](../../crates/nxa-tools/src/fs.rs) and [windows_read.rs](../../crates/nxa-tools/src/windows_read.rs). |
| Project browsing and preview | Image-size, scan and result limits are repeated in [project_image.rs](../../crates/nxa-tools/src/project_image.rs) and [windows_project/preview.rs](../../crates/nxa-tools/src/windows_project/preview.rs). |
| Defaults | [ToolsSettings](../../crates/nxa-config/src/settings.rs) and [fs.rs](../../crates/nxa-tools/src/fs.rs) both state the list/search defaults. Windows `host_list` caps at 4,096 although the shared setting allows 10,000. |
| Search | Windows Beta `host_search` treats `list_entry_limit` as its directory scan budget and adds a 32 MiB total-read cap ([search.rs](../../crates/nxa-tools/src/windows_project/search.rs)); Unix search does neither. |
| Command output | Windows MXC launch capture reuses the 16 KiB probe bound ([launcher.rs](../../crates/nxa-windows/src/mxc/launcher.rs)); Unix `host_exec` retains 64 KiB per stream and merges stderr ([exec.rs](../../crates/nxa-tools/src/exec.rs)). |
| Writes | Windows remains create-only and does not register `host_patch`. These are security capabilities, not limit values, and stay outside this extraction. |

Required ownership:

1. One shared contract owns schemas, argument validation, paging and the
   numeric hard caps/defaults used by all file tools. `ToolsSettings` remains
   the only operator-facing configuration; it validates and carries the shared
   values. Do not introduce a platform-specific config struct.
2. Platform adapters own mechanisms and true platform bounds only: NTFS
   handles and path semantics, Windows UTF-16 command-line and MXC request
   limits, Unix descriptors and sandbox launch. They accept limits/budgets
   from the contract or caller; they do not define product defaults.
3. Search budgets are explicit. `list_entry_limit` must not silently reduce
   search coverage on one platform. If Windows needs an additional total or
   scan ceiling, put it in the shared contract or document it as a capability,
   and apply it consistently.
4. Probe and launch capture limits are separate values. A probe bound must not
   become the command-output bound by accident.
5. Tests derive boundary values from the shared contract instead of repeating
   platform numbers.

Migration order:

1. Behavior-neutral extraction: move duplicated schemas, paging, preview
   constants and defaults; pass budgets into platform APIs. No user-visible
   limit or policy change in this step.
2. Limit alignment: fix launch capture, `host_list`, search coupling and total
   caps, and any other drift found by contract tests.
3. Keep existing-file replacement, `host_patch` and object-aware hard-link
   isolation as separate security work. Do not describe those gaps as
   configuration differences.

`nxa-config` cannot depend on `nxa-tools` (the dependency runs the other way),
so dependency-free numeric caps/defaults belong in `nxa-core`; the internal
`nxa-tools` contract can own schemas and paging and re-export the numeric
values. Container adapters already receive `ToolsSettings` and must consume
the same contract rather than adding a third copy.

### Decided assembly differences

A comparison of Server `session_tools`/`select_provider` with TUI
`resolve_live_adapter`/`build_live_runtime_with_store` found the differences
below. The owner accepted these resolutions. Stage 1 stays behavior-neutral
for Server; each resolution is applied when TUI joins Bootstrap in Stage 1b,
unless stated otherwise.

| ID | Difference | Decision | Consequence to verify |
| --- | --- | --- | --- |
| D1 | Server shares one `MutationOwnership` across its sessions ([server.rs](../../crates/nxa-server/src/server.rs) `session_tools`); TUI slots build development tools without it, so concurrent slots have no shared edit coordination. | Every backend process owns one table shared by all of its sessions/slots; Bootstrap always supplies it. It still does not coordinate separate processes. | A second concurrent TUI mutation of the same target is rejected explicitly instead of proceeding. |
| D2 | TUI admits only adapters with text, streaming, tool calls and sufficient context/output limits (`admit_adapter`); Server has no equivalent check at session creation. | Apply the admission check in the shared provider construction for both transports. TUI keeps its fixed run-independent capability declaration, which is intentional. | Server rejects an unsuitable model at session creation with a defined status; current OpenAI adapters still pass (pin with a test). |
| D3 | Server resolves the credential from the configured location (or Windows store), injects it into the adapter and fails before the session exists; it also enforces the Windows saved-key HTTPS/loopback rule. TUI checks only that a credential exists, then the main adapter re-resolves from the default location at send time, while Helper children resolve beside the configuration file. | One function resolves the credential from one source, applies the saved-key rule and injects the value. Server calls it at session creation; TUI calls it when a run is accepted. Validation order becomes the same on both paths. | With a non-default `--config`, the TUI main run uses the same credential source as its Helpers; record this as a fix. Server credential errors and timing are unchanged. |
| D4 | Server, TUI and `nxa config` each write the whole configuration document from their own in-memory copy. | Cross-process lock, then read latest, apply the intended change, save and refresh the in-memory copy. See [Storage and shared configuration](#storage-and-shared-configuration). | No lost update between recents and a concurrent provider edit. |
| D5 | Without an intermediate step, TUI keeps its own assembly until Stage 3. | Add Stage 1b: TUI calls Bootstrap in-process behind a TUI-side Backend interface before any stdio work. | Duplicated assembly is removed even if Stage 2 measurements block the stdio migration. |

Other differences are transport-specific inputs to Bootstrap, not drift, and
stay unchanged: Server's scripted provider for a session without a selected
provider, scripted-tool admission, TUI's deferred context-window discovery,
Server-only plugins, Helper enablement rules, project images, TUI local
reasoning display and diagnostics, and container/workspace preconditions.

## Compatibility matrix

| Surface | Behavior that must survive the change |
| --- | --- |
| CLI | Preserve `nxa`, `nxa tui`, `nxa server`, `nxa config`, `nxa headless "<task>"`, flags, help and failure exits. Bare `nxa` opens TUI in an interactive terminal and prints help otherwise. Do not change private executable paths during the Server extraction. |
| App/Web + Server | Keep loopback-only serving, auth required for real tools/configured providers, same-origin checks, one-use desktop login, current URL/assets, API bodies/statuses, SSE sequencing, one subscriber per session and snapshot recovery. Preserve health, project selection, queue/steer, `/btw`, eligible Helpers and plugins. Closing a browser tab does not cancel a run; quitting/restarting the owning launcher is a different operation. |
| Provider/model binding | Server binds provider/model at session creation; reject conflicting submissions and preserve existing idle rebind/restore behavior. TUI freezes the selection for the **accepted run**; a picker change before the first provider call or during streaming affects the next run only. Attribute usage/recents exactly once to the model actually used. Preserve profile-specific defaults, discovery and credential errors rather than forcing both through Server defaults. |
| Permissions and capabilities | With equivalent effective inputs both transports get the same read-only, development, strict, project/temp/external access, sandbox, tool-network and container decisions. Exact approvals, expiry, scope and live-session-only grants remain runtime-owned. Preserve host-approved capabilities: e.g. TUI Helpers require explicit collection; queue delivery, plugins or opted-in writable Helpers do not become TUI permissions just because Server supports them. A live selection must not fall back to a successful fake run. |
| Persistence | Server persistence remains opt-in (`--session-store`, currently `FileSessionStore`); desktop explicitly enables it. Production TUI keeps automatic private history (`DirectorySessionStore`), starts a new conversation, and restores/imports only on request. Preserve formats, legacy IDs, directories and project bindings until Stage 5's explicit migration; restore history only, never replay tools, resume interrupted work or restore approvals. Keep demo ephemeral. |

### Storage and shared configuration

On macOS the current TUI history is under `Library/Application Support/nxa/sessions`
(indexed `DirectorySessionStore`) and desktop history under
`Library/Application Support/nxa/desktop/sessions` (single-snapshot
`FileSessionStore`, `session-store.json`). Through Stage 4, keep the existing
[store selection and whole-store single-writer lock](../../crates/nxa-session/src/lib.rs).
One TUI child owns the store for its slots. A second process targeting a locked
store must get a clear failure, not silently switch to memory or break the
lock. Separate sessions/processes can still edit the same project; separate
histories do not isolate those filesystem effects.

In every stage, only backend processes open a store, and only through
Bootstrap. Clients reach history by command, snapshot or event. Unifying
history does not make any client a store owner, and does not require one
long-lived process to own all sessions.

Provider configuration is a different resource: Server, TUI (later its
Headless child) and [`nxa config`](../../scripts/config.sh) write the **same
file**. Each process writes the whole document from its own in-memory copy:
Server when recording model use or applying a Web provider edit, TUI when
recording recents or toggling reasoning display. The existing
[atomic replacement](../../crates/nxa-config/src/store.rs) prevents partial
reads, not lost updates, so a TUI finishing a run can already overwrite a
provider edit made in Web. Fix this as its own change, independent of the
stages (decision D4): every writer takes a cross-process lock, re-reads the
latest document, applies its intended change (for example `record_use`
rather than saving a snapshot), saves and refreshes its in-memory copy.
`nxa config` must take the same lock; a writer that skips it can still lose
updates. Implement the Windows configuration store separately. Cover recents
racing with a provider edit, credential-sidecar updates and partial failure.
Preserve private permissions, credential references and redacted diagnostics.
Do not slip a format or directory migration into this fix or the Bootstrap
extraction.

#### Unified history: per-session locking

Target: one history directory that the App's Server and the TUI's Headless
child can both open at the same time, with no daemon, port or running App
required for terminal use. Replace the whole-store writer lock with two locks:

1. **Session lock.** A process holds an OS lock for each session it has open
   for writing (an active slot or Server session) and releases it on close or
   process exit. Opening a session that another process holds fails with a
   clear "in use by another process" error, or opens an explicitly read-only
   view. Never break the lock, fall back to memory, or admit a second writer.
2. **Index lock.** Held briefly for creation, checkpoint publication,
   deletion, import and recovery: re-read the latest index from disk, apply
   the change, publish atomically, release. Never hold it during provider,
   tool or other unbounded work. Count the `MAX_SESSIONS` cap under this lock
   so concurrent creation cannot exceed it.

Required behavior:

- **Listing** is a read-only, possibly stale view of the index. A listed
  session that was deleted meanwhile produces a clear error on open.
- **Revisions.** A stale save from any process is rejected, never silently
  overwrites a newer session ([session store contract](../contracts/04-session-store.md)).
- **Delete and import** refuse sessions locked by any process, extending
  today's rule that an open TUI session cannot be deleted.
- **Recovery** is scoped per session. The current single `session-pending.json`
  journal and staging cleanup assume one writer; they must become per-session
  or run under the index lock. A process recovers or discards only operations
  whose session lock it holds, and never completes or discards another live
  process's in-flight publication.
- **Project bindings.** Server keeps Web project-catalog bindings in a
  `session-projects.json` sidecar beside its store, which today relies on the
  whole-store lock. TUI history records no catalog binding; its tools use the
  launch workspace. Protect and migrate the sidecar (or move bindings into
  session metadata) under the same locks, and define how each client lists
  and restores a session that has no binding it understands, instead of
  silently restoring it against the wrong project.
- **Scope.** This is shared history, not live sharing: no attaching to another
  process's running session, simultaneous editing of one session, or transfer
  of approvals and grants. Plain `nxa server` persistence stays opt-in.
- **Platform.** The private store and lock are Unix-only today. Windows stays
  unsupported until a private-directory/ACL implementation exists; do not
  widen platform support as part of this change.

Migration:

- Proposed target layout: the indexed directory format at the current TUI
  location. The desktop `session-store.json` is the same single-snapshot format
  that `:session import` already reads, so migrate it through that import path
  and keep the original file as an unchanged backup. The target directory is
  confirmed when this stage starts.
- Preserve session IDs, legacy IDs and project bindings. ID conflicts between
  the two histories and insufficient capacity reject the import before copying
  anything, as the existing import rules require; report them instead of
  renaming silently. An interrupted migration is retried idempotently.
- Older versions take an exclusive `session-store.lock` and assume they are
  the only writer. New processes therefore hold that file in shared mode, so
  an older opener fails while any new process runs, and publish the index with
  a new format `revision`, which older versions already reject. Document the
  upgrade and downgrade path.
- Update the [session store contract](../contracts/04-session-store.md) in the
  same change.

## Headless modes and stdio contract

| Mode | Invocation and lifetime | Compatibility |
| --- | --- | --- |
| **One-shot Mode** | Existing `nxa headless [--mode plan\|build\|<custom>] "<task>"`: submit once, drain the run, emit a bounded report, exit. | Preserve scripted, self-identifying, ephemeral wiring. Keep percent-encoded `rev=m0-test-1` records on stdout only, diagnostics/banner on stderr, truncation reporting and closed-pipe handling. Exit codes: `0` completed without denial, `1` failure/refusal/operational error, `2` usage, `3` completed with denial, `4` cancelled, `5` limit reached, `6` stdout closed. Without an approval handler, deny confirmation-required calls. A future real one-shot must be explicitly selected; an upgrade must never turn a script into a billable submission. |
| **Interactive Mode** | Proposed `nxa headless --stdio`: long-lived, bidirectional child, no TTY, HTTP listener or background service. One TUI can manage multiple session slots through it. | Production Bootstrap with the TUI launch profile. An attached interactive client can respond to a runtime-issued approval. Disconnect does not imply consent. `--mode plan/build` selects tool policy, not the transport or an approval handler. |

The [Command/Event contract](../contracts/03-command-events.md) is semantic
and currently in-process. **One contract does not require one encoding.** Keep
the existing HTTP/SSE mapping and one-shot report intact. Before shipping
Interactive Mode, specify and fixture-test a versioned stdio mapping:

- Define startup negotiation/readiness, framing, message size/queue limits,
  supported capabilities and explicit incompatibility errors. Distinguish
  request, correlated reply, sequenced event and bounded snapshot; stdout is
  protocol only, stderr is for redacted diagnostics. Do not serialize Rust
  `Debug`, reinterpret the one-shot transcript, or tunnel HTTP through pipes.
- Cover new/list/switch-view/restore flows without confusing a UI slot with a
  session ID. Submit, cancel, approve/deny and snapshot carry the required
  request/session/run/call/approval identities. IDs for correlation do not
  promise exactly-once delivery. Replies and events may race; use the host
  run ID, originating request and per-run sequence. Route each event to its
  owning slot; reject stale events rather than applying them to the visible
  conversation. Resolve gaps or an uncertain submission from retained state
  where possible, otherwise show uncertainty. Never automatically replay a
  possibly accepted submission, a write or an approval.
- Bound frames, pending requests, presentation bytes and events per session.
  Drain child stdout and stderr without blocking input. Keep control input
  responsive under an output flood; reserve space for approvals and terminal
  outcomes, and report truncation/undeliverable state. A snapshot is a bounded
  view, not an unlimited replay log. Preserve unknown usage and effect states.
- Define parent/child ownership for normal quit, parent death, malformed or
  partial frames, protocol mismatch, broken pipes and a stuck worker. On TUI
  exit or loss of its private control pipe, stop new dispatch, request
  cancellation of owned active slots, reconcile within a bound, close pipes
  and reap the owned child. Restore the terminal even on startup failure.
  A timeout does not prove worker termination or rollback; a child crash
  must not synthesize `RunFinished`. Do not apply this private-child policy
  to a browser SSE disconnect.

## Implementation order and exit gates

Keep these as separately verifiable changes. In particular, do not combine
the stable Server cutover, the TUI switch and a packaging rename.

**Platform conditionals follow the Windows baseline, not the other way
around.** In Stage 0, validate Task 16 on the existing entry points.
Once Server starts natively, prefer Server → Web for real frontend
acceptance. The read/list-only Server smoke check is a baseline, not
acceptance of Beta `host_exec`. Fix compilation, authorization, or
behavior defects found during acceptance, but do not make reorganizing
platform conditionals a prerequisite.

In Stage 1, as the Server's production assembly moves into Bootstrap,
concentrate platform-specific startup validation, tool registration,
and capability reporting at that boundary. Keep common HTTP/SSE,
session behavior, and portable tests shared. Use `cfg(unix)` for code
that really depends on Unix and an explicit Windows x64 MSVC target
guard for the native Windows implementation, rather than treating
`not(unix)` as Windows. Preserve the recorded behavior and unsupported
capabilities on each platform; no crate or directory move is required.

| Stage | Work | Exit gate |
| --- | --- | --- |
| 0. Windows milestone and baseline | Finish the current Windows slice on existing entry points: Server for Web/App, in-process TUI, scripted one-shot. Follow task 16's native validation and Mac size gate; no preparatory IPC or Windows Stable requirement. Record revision, supported workflows, unavailable capabilities and baseline measurements before refactoring. | Reproducible affected tests and platform baselines, or explicitly recorded blockers. Do not attribute an existing platform limitation to Bootstrap, or claim an untested platform passed. |
| 1. Extract, connect **only Server** | Move process and session assembly behind Bootstrap. Keep the `nxa-server` binary, launcher arguments, routes, storage and asset paths. Keep HTTP auth and desktop-specific validation in force before serving requests. Use a typed error mapped to existing CLI diagnostics/statuses. | Existing Server and Web regressions pass. Invalid config/root, missing credential/auth, locked/unavailable store, invalid container selection and port conflict fail as before. Packaged App opens, logs in, selects a project, streams, approves/cancels, restarts and reads saved history. No client or wire change required. |
| 1b. Connect TUI in-process | Replace TUI production assembly with calls to the same Bootstrap and apply [decisions D1–D3](#decided-assembly-differences). Add a TUI-side Backend interface (commands, replies, events) with an in-process implementation; slots hold backend identities instead of runtime handles where this step touches them. No stdio, process or wire change. | TUI behavior is unchanged except the recorded D1–D3 consequences. Server shows only the D2 admission change. PTY tests, demo/non-TTY behavior and terminal restoration pass. No second production assembly remains in the TUI binary. |
| 2. Add Interactive Headless end to end | Add the stdio adapter against the same production factory; leave One-shot and the default TUI untouched. Wire a non-default TUI path for one conversation through a real child with an offline provider fixture and controlled tools. | Handshake → create → submit → stream → approve/deny or cancel → snapshot → bounded shutdown works. Exercise invalid version, oversized/truncated frames, stalled consumer, duplicate/stale commands, crash and EOF during a tool. Compare HTTP and stdio replies, effects and terminal state for equivalent configurations, not raw bytes. Measure PTY first input, backend readiness and parent + child memory before committing to the full TUI migration. |
| 3. Move TUI ownership | Add a stdio implementation of the Stage 1b Backend interface and finish replacing runtime/store handles in slots with backend identities. Move model resolution/usage, history list/restore/import/delete, Skills lookup/preview and submission, project path completion, Plan/Build/custom modes, explicit Helper collection, local/container setup and runtime diagnostics behind the backend boundary. Preserve progress UI, editing while busy, approval focus, background slots and quit reconciliation. Shared config-write protection (D4) must already be merged. | Compare old/new with the same fixtures: switch slots during streaming/approval, switch model after acceptance, restore without replay/grants, deny writes in Plan, report failed persistence and preserve the draft on rejection. Existing demo/non-TTY behavior and terminal restoration pass. The production **TUI component** no longer depends on runtime/provider/tool/store implementations; verify dependencies even if the final dispatcher links both components. |
| 4. Switch and package | After parity and resource checks, make the pipe client the default and remove the in-process Backend implementation from the production TUI. Then compare packaging layouts below. Update launcher, config validator, install/upgrade/uninstall, manifests/checksums, help and documentation together at packaging cutover. | Installed artifacts dispatch all advertised entries using their own installation; no mixed versions, duplicate engine payload or orphan child on normal exit. Existing Web/App and one-shot workflows pass against the installed artifacts, not just a Cargo target. |
| 5. Unified history (separate change) | Requires both backends to open storage only through Bootstrap (Stage 1b); independent of Stage 4 packaging and may land before or after it. Implement [per-session locking](#unified-history-per-session-locking), then migrate the desktop history and point both backends at the shared directory. | Two processes create, save and restore different sessions concurrently. Opening a session held by the other process fails clearly or opens read-only. Delete/import of a held session is refused. A crash during publication in one process leaves the other running and recoverable without replay. Concurrent creation respects the capacity cap. Migration keeps a backup, retries idempotently, rejects conflicts before copying and blocks older versions clearly. Packaged App and TUI run at the same time against the shared history. |

If a stage fails, keep the last accepted entry point/package as the default.

### Progress

| Item | Status |
| --- | --- |
| Shared tool contract and limit alignment | Merged in #82 and #84. Search budgets on both platforms: 100,000 scanned entries and 256 MiB read in total. Windows MXC launch output is captured up to 64 KiB per stream |
| D4 configuration write coordination | Merged in #81. Python `flock` and the Rust lock were checked for mutual exclusion with live processes |
| TUI links `nxa-fakes` only with `demo` | Merged in #80 |
| Stage 1 | Merged in #83 (process initialization) and #85 (per-session tools and provider binding). Accepted on the packaged macOS App at `2de382a`: login, project selection, streaming, approval, cancel, restart with saved history, and a Web provider edit surviving a TUI run |
| Stage 1b | In progress |
For example, an oversized unified DMG blocks that packaging change, not a
verified Server-only extraction. Never silently fall back from failed stdio
initialization to an in-process agent or connect to an unrelated local server.

## Distribution experiment: one package per OS

**Shipping one package is a product goal; a single Rust executable is a
measurement question.** Compare two *feature-equivalent* layouts:

| Candidate | Installed contents and dispatch |
| --- | --- |
| A. Shared engine binary + thin TUI executable | Server and Headless are modes of a single backend artifact. TUI invokes its installation-paired companion with the interactive stdio selector. |
| B. Multicall Rust binary | Compile TUI, Server and both Headless modes into one binary. The TUI starts **its own executable** in `headless --stdio` mode using private pipes; the second process dispatches directly to Headless without terminal initialization or recursive TUI startup. Install the binary once; use subcommands/small launchers instead of copied aliases. |

Both keep the same process isolation and command semantics. A shared Rust
library alone does not deduplicate code statically linked into separate
executables. Conversely, full LTO, feature unification, the terminal renderer
and compression make the net savings uncertain. Do not copy the engine into
both the desktop bundle and a second CLI installation inside the same package.
Keep one copy of embedded Web assets. Resolve companions by trusted path from
the installed executable/bundle, not a `PATH` search or a fixed port.

- **macOS (current target: Apple Silicon).** Aim for one DMG with the native
  AppKit/WebKit launcher, embedded Web, engine modes and terminal access.
  Specify how a drag-installed app exposes an optional shell `nxa` entry
  without duplicating the backend. Test Finder launch, CLI invocation outside
  the bundle, paths with spaces, login, restart, trusted process identity and
  signature verification. The [existing script](../../scripts/package-macos-dmg.sh)
  packages only the launcher and Server, not today's TUI. A historical
  [full-LTO measurement](../measurements.md) was **1,196,760 bytes** for the
  DMG (about 1.14 MiB); the [README](../../README.md) reports a 3.47 MiB local
  installed app. Neither is a current five-surface baseline. Preserve the
  strict **less than 1,474,560 bytes** gate and task 16's **no growth versus
  matched baseline** requirement for the Windows work. Report any conflict
  with the desired five-surface payload rather than raising the cap or
  dropping features without a decision.
- **Windows 11 x64.** Aim for one Setup containing the platform launcher and
  CLI/backend. Follow task 16: first test a native x64 archive, then decide
  installer format/signing and verify clean install, upgrade, uninstall and
  preservation of user data. Reuse the same Web assets through the proposed
  WebView2 Evergreen launcher. Detect a missing runtime and explain the
  prerequisite; a small download is not a self-contained offline install
  on a machine without WebView2. Verify pipe inheritance/EOF, terminal
  restoration and owned-process cleanup natively. Do not bundle Windows
  libraries/assets in the DMG or change platform sandbox gates for size.
- **Linux.** Keep one native `.tar.gz` per supported architecture, with Web
  in the user's browser via `nxa server` and terminal use via `nxa tui`.
  No native GUI shell or shipped WebView required. Keep optional Docker,
  container images and user-installed plugins outside the payload. Declare
  and verify minimum glibc and system dependencies (including provider TLS
  support and Bubblewrap where required). Smoke-test the extracted install
  on intended distributions/architectures; a binary that starts is not
  proof of a working sandbox. No unsandboxed fallback.

Account for [`scripts/nxa`](../../scripts/nxa), the [native archive builder](../../scripts/package-release.py),
source/release installers, uninstaller and the config wizard's bundled
validator lookup. Keep the ordinary `nxa config` workflow functional on each
supported platform; do not assume the current Unix shell/Python dispatch
works unchanged on Windows. Package names and internal paths may change only
in the release slice, with compatibility and upgrade checks.

## Evidence required before switching defaults

- **Behavior:** use offline fixtures and the [testing guide](../testing.md).
  Run affected-package Cargo tests and Clippy sequentially; register relevant
  suites in their `tests/behavior.rs` entries. Run the embedded Web Node tests,
  one-shot stdout/stderr and exit-code regressions, TUI PTY tests, cross-transport
  approval/sequence/recovery fixtures, configuration-writer races, packaging
  tests (`python3 scripts/test-release.py`) and native installed-app smoke tests
  at the stage that touches each. No paid/live provider required.
- **Latency and resources:** compare against the original in-process TUI as
  well as both packaging candidates. Use the existing [PTY/readiness and stream
  tools](../../tools/perf/README.md). Measure spawn-to-first **echoed composer
  input** and spawn-to-backend **ready to accept a command** separately; drawing
  a prompt early proves neither. Record Server spawn-to-health, streaming under
  pressure, approval/cancel latency, idle CPU, bounded shutdown, and TUI **plus
  child** memory. Identify shared-page double counting if summing RSS. Record
  first-execution/security-scan and warm distributions separately. Historical
  warm TUI medians (32.3 ms macOS arm64; 12.4 ms Linux x86_64) are reference
  measurements, not a promise about a new process boundary.
- **Size:** rebuild baseline and both candidates from identified revisions on
  matched hosts with the same toolchain, target, features (including container
  where shipped), assets, signing and compression. Use the same size-focused
  profile for A/B (`opt-level = "s"`, full LTO, one codegen unit, stripped
  symbols on current macOS). Record per-file inventory, exact compressed
  download **and installed bytes**, prerequisites included/excluded, and
  launch/stream results. Do not compare a historical standard-release CLI
  archive directly to a size-optimized desktop DMG. If a comparable build
  or native validation is blocked, leave the gate open.

**Release decision:** choose the smallest measured layout that preserves the
five advertised workflows, platform gates and responsiveness. The architectural
decision (one Engine, shared Bootstrap, two transports, thin clients) remains
valid whichever binary layout wins.
