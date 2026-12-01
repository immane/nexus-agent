# Architecture Migration Plan

> Historical naming: this record was produced before the project was renamed to
> nxa. Recorded host accounts, preserved artifact names, and measurements retain
> their original `nexus` spelling.

Status: Implementation and validation evidence is recorded below for the proposed plan based on the [architecture review](../review/ARCHITECTURE_REVIEW.md). This is consolidation of the working agent, not a rewrite, a new M0 lock, or evidence of production security readiness.

## Linux validation update — 2026-10-31

The references below to Linux being blocked for lack of an environment describe
the earlier status. On an Ubuntu 26.04.1 LTS x86_64 VM (Linux 7.0.0-38,
4 vCPUs, 7.3 GiB RAM), commit `938a9059ff6ce5f3fd7083c8e4843b42afd08420`
plus the Linux sandbox regression tests was checked as an unprivileged user
with Rust 1.99.0 and Bubblewrap 0.11.1:

- `cargo +1.99.0 test --workspace --locked -- --test-threads=1`: 2,607
  passed, 19 ignored, no failures (including doc tests).
- `cargo +1.99.0 clippy --workspace --all-targets --locked -- -D warnings`
  and `cargo +1.99.0 fmt --all --check`: passed.
- `cargo +1.99.0 test -p nxa-tools --locked --offline --test behavior linux_ --
  --ignored --test-threads=1`: four required-backend tests passed. They exercise
  strict project writes, outside read/write denial, loopback TCP denial, and
  development project `.env` masking and external write authorization, plus
  timeout followed by another command. They require an actual working backend.
  The last two tests were added after the workspace run; tools all-target Clippy
  and formatting were rerun successfully afterward.

An earlier root run from `/root` failed ten container workload tests because
that location is explicitly protected as a container workspace; the
unprivileged run from `/home/nexus-test/project` passed. These results provide
partial Linux evidence only. Credential variants, adversarial file/metadata
races, cancellation and descendant cleanup, injected
exec failures, container networking, and M0 performance baselines still need
their respective targeted evidence. Later records below supersede this
historical validation snapshot.

Later on 2026-10-31, a fresh Ubuntu 26.04.1 x86_64 VM with ext4 and Bubblewrap
0.11.1 reran the current workspace and the four required-backend sandbox tests
as an unprivileged user. Two additional Linux filesystem acceptance tests
verified preservation of user xattrs, uid/gid, and mode through write/patch,
and refusal without mutation for a non-UTF-8 xattr name. The filesystem tests
were run explicitly after the workspace run; tools all-target Clippy passed.
These checks do not establish ACL preservation, all inode flags, complete
filesystem race guarantees, or detached-descendant cleanup. M1.4's supported
process-group contract and non-goals are recorded below.

## Current Linux revalidation — 2026-11-02

The exact PR source commit `473019982bb4d1d7ff438ccff313a88281ae10de` was
exported to a new isolated directory on the Linux reference VM and tested as the
unprivileged `nexus-test` account. The pre-existing `/home/nexus-test/project`
snapshot was not modified. Environment: Ubuntu 26.04.1 x86_64, Linux
`7.0.0-38-generic`, ext4, rustc 1.99.0, cargo 1.99.0, Bubblewrap 0.11.1.
Machine-readable summary: [`evidence/migration-linux-validation-20261102.json`](evidence/migration-linux-validation-20261102.json). Logs for this final HEAD run are retained in the isolated directory recorded in that evidence file.

- `cargo fmt --all --check`: passed.
- `cargo test --workspace --locked --offline -- --test-threads=1`: 2,653
  passed, 0 failed, 26 ignored (including doc tests).
- `cargo test -p nxa-tools --locked --offline --test behavior linux_ --
  --ignored --test-threads=1`: 6 passed, 0 failed. This explicitly enabled
  four real-Bubblewrap tests (confinement/network denial, credential masking,
  approved external writes, timeout cleanup) and two Linux xattr/metadata
  acceptance tests.
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`:
  passed.

The default workspace run also exercised Linux exec pipe-drain/output-cap,
probe timeout/failure, deadline/cancellation, and cleanup ownership tests. The
six platform-acceptance tests above are the Linux-specific ignored tests; the
opt-in first-command timing measurement, low-value census/signature tests, and
live catalog test were not run. These results remove the Linux-environment
blocker for the tested M2 file/sandbox behavior and covered M1.4 paths. They do
not prove escaped descendants have terminated, cover every Linux filesystem or
distribution, or close the M1.4 lifecycle limitation.

## Goal and scope

Fix execution-contract and lifecycle defects first, then reduce duplicated ownership and implicit contracts without adding a framework. Preserve the existing crate graph, synchronous provider/tool ports where practical, one authoritative runtime execution path, and the working frontend behavior.

The five migration phases below are named **M1–M5** to avoid confusion with the historical M0 implementation stages in [Pipeline](01-pipeline.md). M1–M4 are the current consolidation work. M5 is conditional follow-up, activated only by concrete extension requirements; completing consolidation does not require implementing new providers or plugins.

The source review is static evidence, not a reproduced vulnerability or a complete audit. Before each task, re-read its implementation, callers, and tests in the current checkout. References in the review identify the reviewed version; line numbers may change. Confirm or refine findings with regression tests before changing behavior. If a finding no longer applies, record the evidence rather than implementing a speculative fix.

## Non-goals and invariants

- No agent rewrite, new application/service layer, general worker manager, permission DSL, generic provider registry, lifecycle hooks, or speculative plugin APIs.
- Do not create a crate per responsibility or convert all ports to async. Prefer existing modules, ordinary functions, and small private resource owners.
- Preserve exact approval binding to run/call/tool revision/arguments/scope/expiry/policy revision. Model output and plugin descriptions never grant permission.
- Keep dispatch-time checks for mutable cancellation, deadlines, approval validity, and resource state. Remove repeated immutable checks only when their validated contract is carried forward.
- Preserve strict and development behavior, read-only denial, denial without an approval handler, session-only directory grants, and no persisted/restored grants. [First-release defaults](../design/decisions/01-first-release-defaults.md) remain authoritative for accepted product choices.
- Preserve sandbox fail-closed behavior. Do not add unsandboxed fallbacks or claim that canonical paths, process groups, or loopback binding provide guarantees they do not.
- Preserve honest effect/evidence states, unknown usage, stale-run rejection, required terminal records, and worker quarantine. Cancellation is not rollback; do not replay uncertain side effects.
- Preserve frontend-specific output formats, terminal restoration, sanitization, approval focus, and bounded presentation retention unless an explicit compatibility decision changes them.
- No dependency upgrades, paid/live-provider calls, deployment, public service exposure, or machine security changes as part of routine migration. New dependencies or platform privileges need separate justification and authorization.
- Do not replace local persistence/configuration formats, implement session durability, or remove meaningful safety tests merely to simplify the architecture.

## Phase order and dependencies

| Phase | Focus | Entry condition | Exit condition |
| --- | --- | --- | --- |
| M1 | Correctness, bounded streaming, process and server lifecycle | Task-specific current-code review and regression fixture | Selected provider and usage agree; close/overflow/cleanup paths are bounded and honest |
| M2 | Tool policy and concrete filesystem/platform boundaries | M1 lifecycle foundations; platform/compatibility decisions accepted | Policy classification is host-owned, scopes agree, file guarantees and platform evidence are explicit |
| M3 | Configuration ownership and composition reuse | M1 run-selection fix and M2 tool-registration contract | One TUI config owner; shared wiring functions do not duplicate execution policy |
| M4 | Selective internal consolidation | Relevant M1–M3 contracts and tests stable | Less duplication and fewer unused contracts, with equivalent observable behavior |
| M5 | Extension contracts on demand | A real second protocol, concrete plugin, or transport replacement requirement | The requested extension fits existing boundaries and passes its own compatibility/security gate |

Recommended first slices: **M1.1 → M1.2 → M1.3 → M1.4**. M1.5–M1.7 can be separate scoped slices after their own prerequisites; do not postpone them until a large frontend refactor. M2/M3 independent preparation may overlap, but changes to shared contracts or files must be integrated sequentially. All Cargo commands against the shared target directory run sequentially.

Task dependencies are listed below. Stage gates are the default integration order, not a reason to bundle tasks into one large change. A blocked platform/security task remains an explicit blocker for its affected capability, not a fabricated passing gate.

## M1 — Fix concrete behavior and lifecycle defects

### M1.1 — Bind server submissions to the session's actual selection

**Findings:** P1.1. **Paths:** `crates/nxa-server/src/server.rs`, `json.rs`, server tests; affected API/setup documentation. **Dependencies:** none.

- Retain session-bound provider/model wiring. Store enough validated selection identity to compare a submit request against that binding; do not add a provider router or rebuild the runtime on each submit.
- Define omitted fields as using the session binding. Define equivalent provider-default/model selections explicitly; reject conflicting selections before accepting a run or recording usage.
- A demo session must not accept an explicit live selection while continuing to run fakes. Return an explicit mismatch error; changing the session's binding is not part of this task.
- Attribute usage to the actual bound model, not an unchecked submit label. Document request compatibility and error responses before changing the API.

**Acceptance/tests:** session A plus submit A succeeds; omitted selection uses A; submit B is rejected without minting a run or altering history; demo/live mismatch is rejected; unknown selection and unavailable credentials remain explicit failures. Assertions verify the adapter actually invoked and the model recorded, not just HTTP status.

### M1.2 — Make closed control transport terminal

**Findings:** P1.3; relevant P3 comments. **Paths:** `crates/nxa-runtime/src/runtime.rs`, `transport.rs`, runtime tests. **Dependencies:** none.

- Stop flusher scheduling after permanent channel closure. Keep saturation distinct from disconnection and define ownership of an event already removed from the outbox but not delivered.
- Preserve undelivered-terminal information in the existing outcome/snapshot contract. Do not silently mark a buffered terminal delivered or drop worker ownership.
- Use the smallest local state change that proves the invariant; a new transport state machine is not mandatory if existing state can express it clearly.

**Acceptance/tests:** fill the control channel, buffer events, then close its receiver before and after logical run completion. Verify no repeated flusher work, no false delivery claim, no duplicate terminal, and a stable observable outcome. Exercise normal drain and cancellation races with deterministic synchronization.

### M1.3 — Bound the provisional streaming and control pipeline

**Follow-up status:** The current worktree wires configured event channel capacities, accounts for provisional payloads, validates/skips replayed usage, and retires undeliverable control outbox ownership after permanent channel closure. Regression tests cover usage-prefix replay, configured capacities, and close-during-finalization. Linux/provider-live validation is not claimed.

**Findings:** P1.2, P2.5, P2.6. **Paths:** runtime `runtime.rs`, `protocol.rs`, `transport.rs`; OpenAI `provider.rs`; core provider/limit contracts only if necessary; associated tests. **Dependencies:** M1.2.

- Inventory every queue, retained identity set, usage update, and aggregate batch. Establish explicit event-count and byte ceilings, including the TLS pump, provisional stream, and control outbox.
- Enforce provisional identity and cumulative payload budgets before retaining/publishing input. Constrain usage update frequency without losing the authoritative final counters.
- Define overflow, receiver closure, cancellation, and producer termination behavior. If sink feedback requires a port change, update all implementations and callers in the same slice; otherwise use a clearly bounded local bridge. Do not add parallel public streaming APIs for compatibility without an actual caller need.
- Keep cancellation responsive while a producer encounters pressure. Do not replace unbounded sends with indefinite blocking sends.
- Reserve finite capacity for mandatory lifecycle/terminal records. Specify what happens when the reserve is exhausted; preserve explicit limit outcomes rather than silent control drops.
- Distinguish adapter hard ceilings, request budgets, and effective runtime budgets. Wire channel-capacity fields if configurable, or explicitly deprecate inactive fields. Do not silently raise the current output limits to accommodate the adapter's larger ceiling.
- Keep provisional presentation non-executable. Define its relationship to the authoritative batch, including mismatched/partial prefixes, invalid final batches, and completion races.

**Acceptance/tests:** fast producer/slow consumer, many tiny fragments, oversized fragments, many identities, changing usage, closed receiver, cancel under pressure, and join-versus-drain races. Record queue/retention high-water counts and bytes against declared ceilings using local fixtures. A bad/incomplete batch dispatches no tool; accepted text is not duplicated; final usage remains accurate. Show timeout/cancellation progress without wall-clock-dependent correctness assertions.

### M1.4 — Own exec cleanup on every exit path

**Implementation status: Complete within the supported process-lifecycle contract.** Unix exec pipes are polled nonblocking with a per-pipe drain quantum of 64 KiB; retained output remains capped at 64 KiB per stream. Cleanup grace is 250 ms and the startup probe timeout is 2 s. If pipe reads remain unconfirmed, ownership stays with the worker; the runtime may quarantine it rather than claim cleanup. A one-sided nonblocking-setup failure terminates the original process group, closes read ends without a potentially blocking read, and retains direct-child ownership until reaped. Injected setup/read/wait-error tests verify that failures are not treated as EOF or reaping. Deliberately detached descendants and sandbox escapes are explicitly outside the guarantee, as specified in [tool execution security](../design/06-security.md); their effects remain `Unknown/Uncertain`, and the executor does not claim they were terminated. The Linux and macOS descendant-held-pipe regressions and platform exec tests are recorded below.

**Findings:** P1.4. **Paths:** `crates/nxa-tools/src/exec.rs`, tool exec tests. **Dependencies:** none; validate together with M1.3 when both are integrated.

- Introduce only a private exec resource guard or equivalent local ownership. Cover child spawn, wait failure, pipe-reader failure, deadline, cancellation, and normal completion.
- Continue draining/discarding output after the retained-output budget is reached. Bound retention independently from process output volume.
- Keep deadline/cancellation checks active during pipe cleanup and sandbox probing. Define a finite cleanup grace period and report unconfirmed termination honestly.
- Do not assume direct-child exit or process-group signaling proves every descendant has stopped. Where bounded pipe-reader cleanup needs platform I/O support, select a concrete supported implementation rather than pretending a timed thread join cancels a blocking read.
- Keep the runtime quarantine behavior; no success or known-no-effect claim while relevant work remains unconfirmed.

**Acceptance/tests:** direct child exits with a descendant holding stdout/stderr; output exceeds the cap; cancellation during output; startup probe stalls; launch/wait/read failures. Use injected boundaries where actual OS failures cannot be reproduced reliably. Confirm bounded waiting, truncation, cleanup ownership, and honest effect states on supported platforms.

### M1.5 — Record TUI usage against the accepted run's model

**Implementation status: Verified with race fix.** TUI submission snapshots the live provider selection before runtime dispatch; a second submission cannot replace or clear an already-pending accepted run's snapshot. Accepted run IDs retain their selected model for terminal usage recording, independent of subsequent picker changes. Busy/rejected submissions clear only a snapshot they own and do not create usage attribution. TUI configuration save failures remain transcript notices and do not alter run outcomes.

**Findings:** P2.4. **Paths:** `crates/nxa-tui/src/main.rs`, TUI tests. **Dependencies:** none.

- Capture the actual selection consistently with run acceptance and the per-run provider binding, not merely the display label when the terminal event arrives.
- Resolve the acceptance-to-first-provider-call race: later selection changes must not alter an accepted run. Use the smallest explicit binding mechanism; any temporary restriction on model switching is a user-visible compatibility decision, not a hidden workaround.
- Preserve next-run selection changes and associate terminal use recording with the accepted identity. Do not introduce a full execution snapshot.

**Acceptance/tests:** accept A, select B before the first provider invocation and during streaming, complete A, then submit B. Verify actual invocations and recent attribution. Rejected/busy submits create no attribution; terminal duplicates do not record twice; failed config saves remain visible without changing the run outcome.

**Validation evidence:** `cargo fmt --all --check`; `cargo nextest run -p nxa-tui --locked --offline` (497 passed, 11 skipped); `cargo clippy -p nxa-tui --all-targets --locked --offline -- -D warnings` (passed). Regression coverage verifies the pre-provider selection snapshot and run-bound model attribution after the picker changes; no live-provider call was made.

### M1.6 — Bound server connections, sessions, and SSE lifecycle

**Implementation status: Verified.** The binary admits at most 64
connection threads and rejects additional sockets by closing them; the server
admits at most 128 sessions and rejects excess creation with `503` rather than
evicting session-owned runtime state, so at most 128 runtime runs can be active
(one per session). HTTP request reads have a 60-second wall-clock deadline
(30-second maximum per read), and socket writes have a
30-second timeout. SSE subscriber ownership is released through an RAII guard
on normal return, disconnect, and unwinding. Usage associations are capped at
128, and registration is serialized with terminal attribution to close the
completion-before-registration race; bound-model submissions are refused with
`503` at capacity. SSE rejects unknown/evicted run ids before taking receiver
ownership. Cross-run pending retention is capped at 4,096 events and 1 MiB per
session, plus one overflow event reserve capped at 2 MiB; once saturated, the
SSE stream closes with a backpressure comment and submissions are refused with
`409` until retained events are drained. Deferred terminal records are capped
at 128 per session and stop new run admission at the cap. Completion watchers
are capped at 128 per server; if the watcher cap is full, the bounded
association is reconciled on the next run or safe idle sweep. One minute
housekeeping performs a 30-minute idle sweep; it reclaims only sessions with
no in-flight request or subscriber and a finalized (or never-started) runtime.
A bounded-per-session completion watcher observes finalized runs; usage is also settled before a
newer run replaces its snapshot and during safe idle reclamation. It therefore
does not require a client to consume the terminal SSE frame. Unknown or active
runtime state is retained conservatively.

Regression coverage includes connection/session saturation, retained-event
count/byte ceilings, unknown-run subscriptions, expired/active session cleanup,
SSE timeout installation, and a completed bound-model run with no SSE reader.

**Findings:** P1.6. **Paths:** server `main.rs`, `http.rs`, `server.rs`, server tests. **Dependencies:** M1.2 for closed-stream integration; M1.1 for selection identity.

- Choose explicit finite limits for connections, sessions, active runs, pending events, and unconsumed usage associations. Reject excess admission rather than silently dropping an active session.
- Add write and total-request/idle bounds where necessary; a per-read timeout alone does not establish a total slow-client bound. Release subscriber ownership on all SSE exit paths.
- Define session cleanup so grants/history/subscriptions are session-owned. Never evict an active or quarantined runtime by merely discarding its handle. Disconnection must not fabricate cancellation or rollback.
- Do not make authoritative completion accounting depend indefinitely on a client reading the terminal SSE event. Define bounded attribution cleanup and handle completion-before-registration races.

**Acceptance/tests:** saturation and slow clients, client stops reading, invalid/unknown-run subscription, reconnect/closure, idle expiry, session cleanup while work remains active, and a run never streamed to completion. Verify limits and absence of orphaned subscribers or unbounded retained maps.

### M1.7 — Set the real-tool server trust contract

**Implementation status: Verified.** D2 is resolved for this slice:
the loopback server stays loopback-only; enabling real tools or configuring
a live provider requires `--auth-token-env NAME` and a 32-byte bearer token
encoded as 64 hexadecimal characters. Only the test-only fake demo may run
without a token. The credential is server-wide and grants route access,
including approval/denial; session IDs are not credentials. Host accepts only
the bound-port `127.0.0.1` or `localhost`; optional Origin must be same-origin
HTTP. No CORS or token-in-URL support is provided. This does not provide
encryption or isolate mutually untrusted same-user processes. `auth_flows::real_tool_http_requires_bearer_and_rejects_untrusted_host_or_origin`
verifies missing/invalid credentials, URL-token rejection, Host/Origin policy,
and successful same-origin access; parser coverage verifies duplicate
security/framing header rejection. Validation: `cargo fmt --all --check`,
`cargo nextest run -p nxa-server --locked --offline` (149 passed), and
`cargo clippy -p nxa-server --all-targets --locked --offline -- -D warnings`
passed.

**Findings:** P1.6. **Paths:** server entry/HTTP/route code and tests; security/setup documentation. **Dependencies:** explicit decision D2 below; M1.6 for integration.

- Keep loopback binding. Decide a minimal local caller/approver authorization mechanism before product-facing real-tool use; session identifiers are correlation identities, not credentials.
- Define unauthenticated access, authenticated submission/approval, browser Origin/Host handling, credential provisioning, and errors. Do not broaden network exposure or add OAuth/account infrastructure.
- Preserve the explicitly test-only demo profile only if its limitations and real-tool gating are clear. Any startup/auth compatibility change requires documented migration instructions.

**Acceptance/tests:** unauthorized submit/approve/cancel cannot act on real-tool runs; authorization never follows from a session ID; allowed/denied browser-origin and host cases are tested; credentials do not appear in URLs, logs, configuration examples, or responses. Pending design or tests block product security readiness, not silently pass it.

### M1 gate

**Implementation status: Complete within the documented support boundary.**
M1.1–M1.7 behavior and Linux/macOS reference checks for covered paths are
recorded above. M1.4 does not guarantee termination of deliberately detached
descendants or sandbox escapes; those outcomes remain uncertain and are not
automatically retried. This explicit non-goal does not imply process-group
signaling proves process-tree termination or production security readiness.

## M2 — Tighten permissions and concrete platform boundaries

### M2.1 — Make tool access classification host-owned

**Implementation status: Verified.** Classification is supplied by the host
through `ToolRegistration`, defaults to `Unknown`, and is not carried by
`ToolSpec` or returned by `ToolPort::describe`. Built-in host composition
assigns read/mutation/process categories explicitly. Read-only admission uses
the registered category rather than tool-name branches; automatic read access
still requires the host allowlist and validated resource authorization.
Regression tests cover self-described read claims versus host registration,
name/category disagreement, unknown tools, read-only denial, and no-handler
denial. Validation: `cargo fmt --all --check`; `cargo nextest run
-p nxa-runtime --locked --offline` (246 passed); affected-package nextest
and clippy checks reported passing during implementation; independent
`cargo clippy -p nxa-core -p nxa-runtime -p nxa-tools -p nxa-fakes
-p nxa-headless -p nxa-server -p nxa-tui -p nxa-openai
-p nxa-integration --all-targets --locked --offline -- -D warnings` passed.
The optional ignored/all-features suite was not run.

**Findings:** P2.1. **Paths:** runtime policy/registration, core tool contracts only where needed, concrete tool/fake registration and tests. **Dependencies:** M1; keep existing automatic behavior covered by tests.

- Introduce a minimal host-registration access category for current built-ins, including conservative unknown handling. Do not trust model-visible descriptions or arbitrary plugin declarations.
- Remove scattered name-based read-only classification; mutation/process calls remain denied in read-only mode even when development grants would otherwise allow them.
- Keep concrete built-in argument interpretation local and explicit. Eliminate duplicated name/field conventions only where a real shared owner exists; no generic per-tool resolver or prepared-call pipeline is required.

**Acceptance/tests:** tool classification is independent of display/name conventions; unknown tools cannot self-authorize; custom read/mutation fixtures exercise strict/development/read-only/no-handler paths; registration alone never grants scope. Automatic access still requires a valid resource authorization.

### M2.2 — Centralize file and exec scope agreement

**Implementation status: Verified.** Shared construction and exact matching
for canonical file, exec-directory, and exec-workspace scope forms now live in
`nxa-permissions`; runtime policy and the development file/exec adapters use
those helpers while preserving the existing serialized strings and opaque,
bounded `ApprovedScope`. A custom process registration without the concrete
built-in exec resource remains approval-gated. Validation: `cargo fmt --all
--check`; `cargo test -p nxa-permissions --locked --offline` (4 passed);
`cargo test -p nxa-runtime --lib --locked --offline` (140 passed);
`cargo test -p nxa-runtime --test cov_approval_dispatch --locked --offline
-- --test-threads=1` (13 passed); `cargo test -p nxa-tools --test behavior
--locked --offline -- --test-threads=1` (41 passed); and clippy for
`nxa-permissions`, `nxa-runtime`, and `nxa-tools` passed with warnings
denied. A combined nextest invocation timed out after compilation without
reporting results; the affected test suites were run sequentially via Cargo's
test harness instead. No Linux filesystem or sandbox claim is made here.

**Findings:** P2.2. **Paths:** permissions, runtime policy, tool development/exec modules, approval tests. **Dependencies:** M2.1.

- Use shared construction/checking for existing file and exec scope forms. Authorization data is never reconstructed from display text.
- Preserve bounded opaque approval scope and exact binding unless a concrete local typed representation proves simpler. Keep serialized compatibility where possible; a scope representation change invalidates incompatible pending grants explicitly.
- Recheck changed targets and session directory boundaries immediately before use. Do not broaden directory grants or persist them.

**Acceptance/tests:** malformed or mismatched scope, renamed/symlink-changed target, external write directory, protected path, expiry, stale run, and once/session approval cases remain fail-closed. UI sanitization cannot alter the authorized resource.

### M2.3 — Bind file access and define update consistency

**Implementation status: tested on macOS and the recorded Linux reference filesystem.** D3's main baseline and compatibility
defaults have been approved: descriptor-bound access, staged same-directory
replacement, no-clobber new files, multi-hardlink mutation refusal,
execution-time object binding, and best-effort external-writer detection. New
files use the existing `0666 & umask` creation behavior. Replacements preserve
ordinary mode bits and supported metadata; when metadata cannot be preserved,
replacement fails closed. Linux acceptance tests now verify user xattrs (including
empty/binary values), uid/gid/mode preservation, and refusal without mutation
for a non-UTF-8 xattr name. Same-directory rename guarantees atomic visibility
only; crash durability is not promised. The initial Unix descriptor walk and
writer/patch integration are implemented. Regressions cover parent-symlink
swaps, concurrent source changes during staging, no-clobber creation,
multi-hardlink refusal, in-root/out-of-root symlink behavior, and mode
preservation. The serialized macOS tools behavior suite and current Linux
workspace/file acceptance suite pass on their documented reference environments.
This does not establish ACL preservation, every inode flag, all filesystem race
guarantees, or behavior on every Linux filesystem/distribution.

**Findings:** P1.5. **Paths:** permissions, `crates/nxa-tools/src/fs.rs`, `development.rs`, filesystem tests; platform/security docs. **Dependencies:** M2.2 and accepted D3.

- Inventory read/list/search/write/patch check/use gaps. Choose narrow platform file-access code or a mature capability dependency for supported Linux/macOS guarantees; do not add repeated canonicalization as a claimed race fix.
- Define symlink, parent traversal, new-file, hardlink, metadata, permission, and file-identity behavior. Preserve current documented behavior or approve and document intentional differences.
- Separate access containment from update integrity. Assess version checks and temporary-file replacement for write/patch, with ownership/cleanup of temporary files and explicit partial-failure outcomes.
- Do not claim that compare-then-rename alone prevents all concurrent external writers. Test and document the supported conflict-detection guarantee; blocking filesystem I/O may still have platform limits.

**Acceptance/tests:** deterministically synchronized path/parent swaps, protected targets, special files, existing/new files, interruption/write failure, concurrent patch changes, permission preservation, and symlink/hardlink semantics. An unimplemented platform guarantee remains a declared blocker for that guarantee, not a success claim.

### M2.4 — Verify sandbox capability on both supported platforms

**Implementation status: macOS and Linux reference backends verified.** On macOS 26.3.1
(Darwin 25.3.0, arm64), `/usr/bin/sandbox-exec` is present and the serialized
tools behavior suite passed all 44 tests, including all six exec sandbox tests:
`cargo test -p nxa-tools --locked --offline --test behavior --
--test-threads=1`. An earlier parallel test run hit backend-availability
assertions; use the serialized invocation for this evidence. On the Linux
reference VM, Bubblewrap 0.11.1 was available and the four explicitly enabled
Linux tests passed after the M2.3 workspace validation. These results apply to
the recorded Ubuntu profile only.

**Findings:** P1 validation gap. **Paths:** `crates/nxa-tools/tests/exec_sandbox.rs`, `tests/behavior.rs`, CI workflow if authorized, platform documentation. **Dependencies:** M1.4; repeat relevant tests after M2.3.

- Maintain separate coverage for backend-unavailable denial and actual sandbox isolation. Add a Linux test lane/environment where the intended backend must be available.
- Verify allowed project writes, denied outside writes, denied network, protected credential paths, declared external write scope, and cancellation/descendant cleanup. State deliberate platform differences.
- Provision test environments explicitly; never change the operator's machine isolation/security settings to make tests pass. A missing required backend makes isolation validation blocked or failed, not passed via a denial test.

**Acceptance:** Linux and macOS evidence separately identifies backend/version/profile and tests actually executed. Fail-closed tests remain valid but are not counted as containment evidence. No paid endpoints or real secrets are used.

### M2 gate

**Implementation status: Verified on the recorded macOS and Linux reference
profiles, with scoped limitations.** Strict/development/read-only and exact
approval invariants, covered Linux file-race/metadata behavior (M2.3), and actual
Linux Bubblewrap isolation (M2.4) passed. This is not a guarantee for every
Linux filesystem/distribution, and does not resolve the separate M1.4 escaped-
descendant cleanup limitation. No general permission framework was introduced.

## M3 — Reduce configuration and composition duplication

### M3.1 — Give TUI user configuration one owner

**Implementation status: Verified.** The loaded `UserConfig` document and its
writeback path now live in one `Arc<Mutex<_>>` process owner shared by all TUI
slots. Per-slot model selection and run identity remain local. Recent-model
updates mutate and save under the same lock, preventing one slot from writing
a stale document over another; newly created sessions derive their boot model
from the current shared recents/favourites. Save failures remain notices and
keep the in-memory update.

**Findings:** P2.3. **Paths:** TUI session/frontend state in `main.rs`, config APIs only where necessary, TUI/config tests. **Dependencies:** M1.5.

- Own mutable user config once in the TUI process; slots retain local selected model/mode and presentation state. New sessions use the current shared config rather than a stale startup copy.
- Serialize recent/favourite updates against that owner. Preserve best-effort save behavior and surface errors without changing successful run outcomes.
- Do not imply atomic file replacement merges edits from other processes. State the existing cross-process save policy; add locking/merge semantics only if explicitly required.

**Acceptance/tests:** two sessions finish in either order and retain both updates; creating/switching sessions does not overwrite unrelated config; failed saves preserve in-memory changes; per-run attribution and next-run selection remain consistent.

**Validation evidence:** `cargo test -p nxa-tui --locked --offline` (504
passed, 11 ignored); `cargo clippy -p nxa-tui --all-targets --locked
--offline -- -D warnings` (passed). Added regressions cover serialized
writeback from two slots and a new session booting from the latest shared
recent model. No live provider call was made.

### M3.2 — Share concrete wiring functions, not an application layer

**Implementation status: Verified.** `nxa-tools` now owns shared strict and
development real-tool set construction. TUI and server still own runtime
policy, config, and concrete provider assembly; fake/headless wiring remains
entrypoint-specific. Provider selection resolution also remains frontend
specific: server sessions bind an explicit provider with an optional model
override, while TUI runs resolve the slot's selected model and credential at
run time; a common helper would obscure rather than remove those contracts.

**Findings:** P2.8 composition duplication; review target-boundary recommendations. **Paths:** tools constructors, config selection helpers, TUI/server entrypoints and tests. **Dependencies:** M1.1, M2.1–M2.2; M3.1 for TUI integration.

- Extract shared construction of current strict/development tool sets into `nxa-tools`. Keep runtime config and concrete provider assembly at the entrypoints.
- Put pure configured-provider/model reference resolution in config only where both callers genuinely need it. Config must not import a concrete provider or runtime policy implementation.
- Preserve frontend-specific credentials/readiness errors and approval-handler defaults. No fake fallback for an invalid live selection, and no new execution loop.

**Acceptance/tests:** equivalent supported configurations yield matching tool identities and permission behavior through both composition roots; custom modes and unknown references fail explicitly; fake/headless limitations remain documented. The runtime does not gain dependencies on concrete adapters or frontends.

**Validation evidence:** `cargo test -p nxa-tools --locked --offline --
--test-threads=1` (53 passed); `cargo test -p nxa-tui --locked --offline`
(504 passed, 11 ignored); `cargo test -p nxa-server --locked --offline`
(151 passed). No live provider or external endpoint was used. The default
parallel `nxa-tools` invocation had two sandbox probe availability failures;
the serialized run passed, consistent with the recorded macOS probe-cap
concurrency sensitivity in M2.4.

### M3.3 — Use truthful provider identity/capabilities for current runs

**Implementation status: Verified for current TUI adapters.** The TUI now
declares its wrapper capability contract explicitly instead of copying it
from `FakeProvider`. A live `OpenAiProvider` is checked at per-run resolution
against text, streaming, tool-call, and effective context/output budget
requirements before it can be bound. Current fake and OpenAI adapter
capabilities are pinned equal by a no-network test; deliberately limited
capability fixtures are rejected. Selection snapshots and model attribution
remain run-bound as established in M1.5.

**Findings:** P2.9 (existing dynamic capability claim), P2.4. **Paths:** TUI provider binding, runtime registration only if needed, provider tests. **Dependencies:** M1.5, M3.2.

- Stop using fake capabilities as a blanket claim for every real selection. Validate the current adapter's advertised capabilities at the actual binding boundary, with clear rejection if it cannot satisfy enabled tools/budgets.
- Retain the current single protocol implementation and fixed per-run selection. Do not add protocol/plugin registries or rebuild history as a workaround.
- If current adapter capabilities are intentionally identical, make the invariant explicit and tested rather than deriving production claims from a fake.

**Acceptance/tests:** a limited-capability adapter fixture cannot bypass admission through the wrapper; model changes affect only future runs; demo identity is explicit; existing conversation/history remains valid.

**Validation evidence:** `cargo test -p nxa-tui --locked --offline` (504
passed, 11 ignored); `cargo clippy -p nxa-tui --all-targets --locked
--offline -- -D warnings` (passed). The capability equality and limited-adapter
admission tests make no network requests.

### M3 gate

**Implementation status: Verified.** All three slices have targeted regression
coverage. TUI and server now call the same strict/development tool constructors;
they retain their own provider/configuration, runtime policy, and failure
contracts. Fake-only headless behavior remains explicit. Linux sandbox and
filesystem validation deferred under M2 are not inferred from macOS results
and remain a separate platform blocker, not an M3 claim.

TUI config has one mutable owner and accepted runs have one actual selection. Shared functions reduce existing duplication without introducing an application service/crate. Equivalent supported configuration is exercised across frontends; intentional differences (including fake-only headless behavior) remain explicit.

## M4 — Selective internal consolidation

### M4.1 — Unify ordered event consumption where it is actually shared

**Implementation status: Verified.** `nxa-runtime::transport::OrderedEventConsumer`
now owns the common bounded merge, run/sequence rejection, gap accounting, and
terminal cutoff. Saturation returns the unaccepted event without skipping a
sequence. The TUI explicitly retains its counted, best-effort presentation gap
policy and drains both queued channels before a terminal gap flush. Headless applies ordered events
before its existing bounded retention and flushes only after terminal plus the
already-queued data drain; a closed control channel without a terminal remains
an error, not a fabricated result; reorder saturation refuses an incomplete
report. Server SSE retains its own unacknowledged ordered events and terminal
in the session, separately from the foreign-run pending store. It writes and
acknowledges one event at a time, resuming after the last successful write and
flush; a new subscription starts at sequence zero. A failed/partial write is
retried on the replacement socket, not treated as client acknowledgment.
Read-ahead stops at 256 events or the 1 MiB encoded-byte budget and waits on
the other FIFO channel for the missing predecessor. Finite event reserves
cover an in-progress predecessor, retry, and terminal. At most two stream
states (a suspended run and a backlog-draining run) are retained per session;
admitting a third returns 409 rather than evicting unacknowledged events.
Channel closure without a terminal remains an incomplete
stream. Formatting, retention, and reconnection stay frontend-owned.

**Findings:** P2.7. **Paths:** runtime `transport.rs`, TUI merger, headless consumer, server SSE and related tests. **Dependencies:** M1.2–M1.3, M1.6; frontend contracts stable after M3.

- Define one bounded ordering helper for run/sequence rejection, cross-channel merge, gaps, terminal handling, and closure. Prefer the existing transport module; introduce no event framework or mandatory background service.
- Preserve each frontend's formatting and retention. Specify pre-terminal draining and outbox interactions so no predecessor is silently stranded and no nonexistent event is fabricated.
- Do not change public wire revision or event naming merely for internal consistency.

**Acceptance/tests:** reordered channels, duplicates, stale/post-terminal events, missing sequences, saturation, closure, and reconnect policies. Server output sequence is monotonic; TUI output is not duplicated; headless encoding/exit codes remain compatible. Cross-frontend tests exercise the same lifecycle fixtures.

**Validation evidence:** `cargo nextest run -p nxa-runtime -p nxa-tui
-p nxa-headless -p nxa-server --locked --offline` (1031 passed, 11 skipped).
Shared transport regressions cover reordering, duplicate/stale and
post-terminal rejection, ownership-preserving saturation, predecessor reserve,
gap flush, and reconnect start. SSE regressions cover partial write/flush
failure, queued successors and terminal retry, event/byte backpressure, and
bounded stream admission without eviction. TUI presentation gaps and explicit
headless saturation refusal are tested separately. Formatting and all-target
Clippy with `-D warnings` passed for these four packages. No wire revision or
event names changed; no live provider endpoint was used.

### M4.2 — Simplify development file-tool reuse

**Implementation status: Verified.** Development registrations now hold one
typed concrete filesystem operation each, built once against a descriptor-bound
root. The runtime-authorized target is resolved and exact-scope checked before
dispatch; the concrete operation receives that path and operation-specific
arguments directly. There is no per-call adapter construction, tool-name
redispatch, normalized-JSON rewrite, or reconstructed `ToolCall`. Descriptions
are explicit per-tool development contracts; schemas and tool identities are
copied unchanged. List/search keep protected-path filtering, while all
operations deny protected targets. The root descriptor is `/` so an approved
external/temp target can use the same operation; access remains behind the
private development adapter's exact scope check and descriptor-relative
no-follow walk.

**Validation evidence:** `cargo nextest run -p nxa-tools --locked --offline`
(56 passed), including strict/development operation parity, plus all-target
Clippy with `-D warnings`, formatting, and diff checks. Development tests cover
external-scope read/search/write/patch, exact scope refusal, protected
read/write, cancellation, and expired deadlines.

**Findings:** P2.8. **Paths:** tools `development.rs`, `fs.rs`, tool tests. **Dependencies:** M2.2–M2.3, M3.2.

- Replace descriptor reconstruction, per-call tool rebuilding, description rewriting, and JSON/call redispatch with direct reuse of concrete filesystem operation functions.
- Keep runtime authorization and adapter resource rechecks. Do not expose operations that let frontends bypass dispatch policy.
- Preserve tool IDs/schemas, outcomes, protected path handling, and output budgets. Changes to descriptions must remain truthful, not silently imply different permissions.

**Acceptance/tests:** strict and development paths perform equivalent allowed file operations, reject wrong scope/protected paths, preserve write/patch semantics, and observe cancellation/deadlines. No second session grant cache appears in tools.

### M4.3 — Remove unused contracts and split only cohesive modules

**Implementation status: Verified (public APIs preserved).** The live provider boundary
is `ProviderEvent` followed by runtime validation/admission/dispatch;
`InvocationOutcome` has no in-workspace production consumer, but remains public
and has API-specific core tests. By explicit user decision for this migration,
it and other supported public contracts are retained; no breaking API removal
is included. `CredentialRef` is used by config resolution and provider adapters.
`ToolContext::new`'s bool/elapsed snapshot constructor is retained for public
compatibility and fixture/fake callers; production runtime dispatch adds live
cancellation/deadline control with `with_control`. No unchecked/panic constructor was found in
the reviewed core contract set. TUI `map_key` is public and used by the actual
frontend, not merely tests. No module split was justified by this slice: it
would not reduce duplicated state or clarify ownership. Stale provider-event
documentation was corrected to name its actual `TurnFinished`/`Failed`
terminal variants. API retirement is explicitly out of scope for this migration.

**Findings:** P2.10, P3. **Paths:** core and its callers/tests; runtime/TUI private modules only where justified; affected docs. **Dependencies:** preceding behavioral contracts stable; accepted D4 for public API removals.

- Inventory real consumers of parallel completion types, credential references, legacy bool/elapsed contexts, panic constructors, and public test-only keymap APIs. Keep required compatibility where consumers exist.
- Prefer the working `ProviderEvent → validate_batch → admission → dispatch` contract; do not wire unused completion wrappers into it merely to match comments.
- Move useful regression coverage to retained contracts before retiring obsolete API-specific fixtures. Preserve low-value/ignored test policy; removal of a public fixture API requires an explicit compatibility decision, not deletion just to get green tests.
- Split files only around clear ownership, such as conversation retention, delivery, or exec cleanup. Do not rewrite the whole state machine or add a manager/trait per module.
- Update stale comments/manifests and architecture/contract docs in the same slice that settles their behavior.

**Acceptance:** all in-workspace callers compile; supported APIs and outputs are preserved or changes are approved/documented; safety tests remain; dependencies still point inward. New modules reduce duplicated state or clarify ownership, not just shorten files.

### M4 gate

**Implementation status: Verified for M4.1–M4.3 on the recorded macOS/Linux
reference environments.** The shared event-consumption, development file-tool
reuse, and compatibility-preserving contract review slices meet their recorded
acceptance criteria. Linux M2.3/M2.4 validation does not generalize to all Linux
environments. M1.4 is complete within its documented process-group support
boundary; deliberately detached descendants remain outside the contract. The
unused public `InvocationOutcome` contract is retained by the explicit
compatibility decision above, not silently retired. This gate closure is not
production security readiness.

**Current validation evidence:** `cargo nextest run --workspace --locked
--offline` (2,151 passed, 15 skipped) on macOS; Linux commands and results are
recorded in the 2026-11-02 section above. Affected-package all-target Clippy,
formatting, and diff checks passed on macOS; Linux workspace Clippy and formatting
also passed. The full optional/all-features ignored suite was not run.

## M5 — Deferred extensions and validation

M5.1 was implemented when concrete second protocols were requested. Its coverage
is limited to the configured OpenAI Responses and Anthropic Messages dialects
and offline fixtures; this is not live compatibility evidence for every service
or model. M5.2 and M5.3 remain **deferred** and are not prerequisites for current
migration completion.
M5.4 is a separately owner-approved deferred validation item, not an extension
trigger or evidence that macOS cold-start performance has passed.

| Task | Status | Trigger and finding | Required work and gate |
| --- | --- | --- | --- |
| M5.1 — Second provider protocol | Implemented; offline fixtures only | A requested second concrete protocol; remaining P2.9 | Distinguish protocol family from direct/relay routing. Declare actual capabilities and continuation compatibility; add transcript/tool-call/error tests. Change config revisions only with a documented migration. No registry/framework by default. |
| M5.2 — External tool transport | Deferred — not implemented | A requested concrete plugin/transport | Define host trust, credentials, resource/approval scope, bounded process/transport lifecycle, cancellation, and failure outcomes. All dispatch stays under runtime policy. A subprocess is not a sandbox; no compliance or untrusted-code containment claim without tests. |
| M5.3 — HTTP/TLS replacement evaluation | Deferred — not implemented | A concrete maintenance/correctness need in current transport | Compare a mature implementation against hand-written HTTP/chunked/SSE/OpenSSL code using dependency size, build/startup cost, cancellation, verified TLS, bounded buffering, and protocol regressions. Keep this separate from permission refactoring; select a dependency only with justification. |
| M5.4 — macOS cold-cache startup evidence | Deferred from M0 by owner, 2026-11-01; unverified | Suitable isolated macOS environment and accepted methodology | Measure default-build first-interactive startup with independently supported cold-cache methodology and report reference hardware, sample distribution, and limitations. Do not purge a user's system cache without authorization or treat warm results as cold. |

## Decisions required before behavior-changing implementation

| Decision | Proposed minimum | Must be resolved before |
| --- | --- | --- |
| D1 — Selection/error compatibility | Server sessions remain bound; conflicting submit fields are rejected; omitted selection uses the binding. TUI accepted runs keep their actual model despite later UI changes. | M1.1/M1.5 behavior changes; specify default-model equivalence and attribution rules |
| D2 — Real-tool server trust | **Resolved for M1.7:** loopback-only; real tools or configured providers require `--auth-token-env`; fake demo may be unauthenticated; same-origin HTTP only; one server-wide bearer credential grants submit/approval/control; no OAuth/accounts or public listener. | M1.7 implemented and verified; see task evidence above |
| D3 — File operation guarantees | A concrete supported platform access boundary plus separately specified update consistency; no universal capability framework. | M2.3; choose symlink/hardlink/permissions/identity semantics and residual concurrency limits |
| D4 — API retirement | **Resolved for M4.3:** preserve public contracts during this migration; no breaking API removals. Revisit removal only with a separate compatibility review and approval. | Any future M4.3 public API removal |
| D5 — Effective budgets | Finite explicit event/byte/cleanup/server bounds; distinguish configurable limits from hard ceilings and keep terminal reserve. | M1.3/M1.4/M1.6; record chosen values and evidence, no silent widening |

These are implementation review checkpoints, not permission to silently change accepted product defaults. Routine internal details can be resolved locally; material compatibility/security choices need confirmation or an accepted decision before coding them.

## Finding coverage

| Review finding | Migration tasks |
| --- | --- |
| P1.1 — Server selection | M1.1, M3.2 |
| P1.2 — End-to-end bounded streaming | M1.3 |
| P1.3 — Closed flusher | M1.2, M4.1 |
| P1.4 — Exec lifecycle | M1.4, M2.4 |
| P1.5 — File access/update races | M2.2–M2.3 |
| P1.6 — Server trust/resources | M1.6–M1.7 |
| P1 validation gap — Platform sandbox evidence | M2.4 |
| P2.1 — Name-based tool policy | M2.1 |
| P2.2 — Scope string protocol | M2.2 |
| P2.3 — Config copies | M3.1 |
| P2.4 — TUI usage attribution | M1.5, M3.1/M3.3; no second independent fix |
| P2.5 — Effective limits | M1.3 and D5 |
| P2.6 — Provisional/batch contract | M1.3 |
| P2.7 — Event ordering | M4.1 |
| P2.8 — Development wrapper/assembly | M3.2, M4.2 |
| P2.9 — Protocol/capability identity | M3.3 for current capabilities; M5.1 only for a requested second protocol |
| P2.10 — Parallel/legacy core models | M4.3 |
| P3 — Documentation drift | Each behavior-changing slice plus M4.3 |

## Validation and delivery workflow

For each task:

1. Review current code, applicable guidance, accepted requirements, callers, and tests; identify any compatibility decision. Do not treat draft proposals as implemented guarantees.
2. Add a targeted regression or characterization fixture before the fix where feasible. Use barriers/channels or injected I/O failures instead of timing-dependent correctness tests; any watchdog is a failure bound, not synchronization.
3. Make one focused implementation slice. Keep fixes separate from moves, renames, formatting churn, dependency changes, or unrelated frontend work.
4. Follow [Development tests](../testing.md). Register new tools/server/TUI integration modules in their `tests/behavior.rs` entrypoints. Run default-feature tests for affected packages and callers, then clippy, sequentially against the shared target directory.
5. For shared contract changes, include concrete adapters, fakes, and `nxa-integration` as applicable. Run Linux/macOS platform tests for affected OS behavior; report unavailable platforms as unverified.
6. Update affected contract/setup/security documentation and record results in the task status or existing evidence location. No extra report scaffolding is required.
7. Inspect the diff for accidental changes and sensitive data. Advance the gate only on evidence, not on implementation intent.

Typical affected-package commands (replace the package list for the slice; these are planned commands, not commands executed for this document):

```sh
cargo fmt --all --check
cargo nextest run -p nxa-runtime -p nxa-tools -p nxa-server -p nxa-tui --locked --offline
cargo clippy -p nxa-runtime -p nxa-tools -p nxa-server -p nxa-tui --all-targets --locked --offline -- -D warnings
```

Do not run redundant `cargo check` immediately before clippy. Optional/ignored tests follow `docs/testing.md`; the complete suite is appropriate for explicit final full validation or when changing its subject:

```sh
cargo nextest run --workspace --all-features --locked --offline --run-ignored all
```

For contract/core API changes, include applicable doctests as well; nextest does not replace them. For this plan-only edit, check document references, finding coverage, and the final diff instead of running application tests.

Every delivery records changed paths, regression names, commands/results, effective bounds where relevant, compatibility decisions, platform evidence, and unresolved limitations. Use status values **Not started**, **In progress**, **Blocked**, **Verified**, or **Deferred**. No tasks are marked verified in this plan.

## Migration safety and stop conditions

- Keep slices narrowly reversible and dependency-ordered; create commits only when requested. A rollback must not discard unrelated user work or weaken a verified security boundary to restore an older implementation.
- No session/config data migration is planned for M1–M4. If an implementation requires one, pause, define compatibility and recovery, and obtain approval rather than changing formats incidentally.
- Approval bindings from incompatible scope/policy changes must be rejected; they are never silently migrated or reused. Do not replay interrupted or uncertain operations during restart or rollback.
- Stop a slice when it requires a new public abstraction without concrete consumers, changes accepted permission defaults, introduces an unbounded fallback, cannot preserve required terminal/worker ownership, or depends on unapproved privileges/external cost.
- When local platform cleanup or race-free access cannot be guaranteed, report the limitation and block the corresponding guarantee. Do not infer support from passing fake or unavailable-backend tests.

## Related documents

- [Architecture review](../review/ARCHITECTURE_REVIEW.md)
- [Development tests](../testing.md)
- [Components and dependency boundaries](../design/01-components.md)
- [First-release defaults](../design/decisions/01-first-release-defaults.md)
- [M0 subset lock](06-m0-lock.md)
- [TUI stability backlog](07-tui-stability.md)
- [Engineering guidelines](../../AGENTS.md)
