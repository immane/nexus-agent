# Development tests

## Normal workflow

Command-plugin regressions cover v1 positional arguments, v2 schema validation
and complete approval previews, literal JSON stdin, concurrent input/output,
deadline handling, and catalog import/revocation. Run the focused Rust tests
with `cargo nextest run -p nxa-tools -p nxa-server --lib --locked --offline
-E 'test(plugins::tests)'`. The macOS sandbox checks use local commands, not a
provider or a real MCP service. Web Node tests cover manifest review and
displaying complete structured approvals without interpreting their content.
Session-mode tests additionally cover per-registration isolation, state reuse,
revocation, idle expiry, timeout, and mismatched response frames. Run
`cargo test -p nxa-tools --locked --offline --lib exec::session::tests` on
macOS for the focused lifetime tests. The optional Node bridge tests exercise
a fake stdio MCP service; see [browser session setup](../plugins/README.md#keep-a-browser-open-across-approved-calls)
for a real Playwright smoke check.

Tool-network regression tests cover configuration inheritance/CLI overrides and
macOS sandboxed TCP/UDP loopback connectivity/denial in strict and development
modes, including a spawned child and IPv6 TCP when available. The UDP test uses
`cc` to build a project-local client. They use a reachable local control service,
not public endpoints. Linux sandbox variants remain ignored
until explicitly provisioned; run `network_policy_reaches_live_service` with
`--run-ignored all` on such a host. The container offline namespace/readiness
check is also opt-in: see [container network checks](../containers/README.md#tool-network-selection).
The `--network disabled` flag disables tool networking, not provider requests.

Release packaging has offline stdlib-only regression tests:
`python3 scripts/test-release.py`. These cover archive determinism, checksums,
installation, tampering, symlink rejection, and CLI dispatch without compiling
Rust. An actual native artifact requires
`python3 scripts/package-release.py --offline` and an extracted-install smoke
test on each intended platform; unit tests alone do not establish binary
compatibility.

Run checks for the affected packages, **sequentially**. Concurrent Cargo builds,
tests, and clippy commands share the target directory lock and do not accelerate
validation. Avoid checking the same code immediately before clippy (which already
checks it).

The local Skill reader's unit tests (`cargo test -p nxa-tools --locked
--offline --lib skills::tests`) cover metadata-only discovery, independent
user and project IDs, explicit project enablement, and descriptor-scoped
body and reference access. For frontend smoke checks, open `/skills` in the
authenticated Web client, or enter `:skills` then `:skills user:<name>` in the
TUI command line. Close the preview with Escape and confirm the draft and
transcript are unchanged. Previewing a Skill must not start a run.

With real tools in development mode, switch the Web tool-mode chip from
**Auto in project** to **Read only**, submit a task that proposes a write, and
confirm the write is denied while normal reads continue. Switch back to Auto
for the next task. Check that an active run and its queued prompt keep the mode
recorded at submission, and that Steer rejects a mode change. Strict, fake, and
container configurations keep their existing static labels.

Cancellation/storage regressions in `nxa-runtime` cover completed writes after
cancellation or deadline expiry, saved tool outcomes followed by another run in
the same session without replay, and blocked writers that remain protected even
after late completion. Server tests assert storage refusals return HTTP 503 with
an explicit diagnostic and mint no run. These tests use local stores and gated
workers, not live providers.

Small-context runtime regressions include metadata-only budget diagnostics for
pre-reduction, protected-floor, summary-candidate, retained-view, and final
request stages. `cargo nextest run -p nxa-runtime budget_ --locked --offline`
covers disjoint payload-byte accounting, previewed versus original results,
task/summary generation caps, unknown windows, and exclusion of private payload
text from diagnostics. These are heuristic estimates, not exact provider token
counts. `planning_output_reserve_tokens` is the task policy's headroom, including
on summary diagnostic lines; `request_max_output_tokens` is the separate cap on
that particular request. The retained view may be larger than the final
previewed request. Public event and persistence formats are unchanged.
For unknown windows, detailed budget diagnostics require a host-owned diagnostic
writer. The default scripted headless runner retains its existing stderr
contract; `nxa-headless` CLI tests cover separate and merged streams and a
closed stdout pipe without relaxing their output assertions.

Runtime output-projection regressions cover a 128 KiB old warning log under large
and unknown windows, an untouched latest complete non-command exchange,
preserved unknown effects/arguments/reasoning, unchanged source records, no
extra summary calls, opaque continuation bypass, stable first-exposure command
bounds, deduplicated diagnostic lines, and emergency truncation provenance.
`host_archive` coverage verifies exact bounded references, invalid or path-like
arguments, missing records, range and search reads, long-line truncation,
active-session binding, cross-session refusal, store reopen, original-source
retention, and end-to-end retrieval without re-execution.
Server JSON tests keep cache counters independent from input and preserve null
for unknown values. Runtime usage tests verify terminal cache merging. A
synthetic multi-turn replay compares
cumulative estimates, not measured provider usage. Prompt-cache regressions in
`nxa-openai::provider::prompt_cache_tests` compare the encoded system message,
tool definitions, and message prefix across growing transcripts for Chat
Completions and Anthropic Messages, and `nxa-context`/`nxa-runtime` tests
assert that per-turn estimates do not enter the note and that normal requests do
not rewrite already-sent tool output. DeepSeek's alternate
`prompt_cache_hit_tokens` counter is covered beside native cache fields; none of
these tests measures a live provider's cache hit rate. Existing reduction fixtures
retain non-output pressure so their uncertainty-pinning and actual compaction
assertions remain exercised.

The opt-in provider `task_reasoning_effort` setting has offline coverage in
`nxa-config`'s `task_reasoning_effort` test target, `nxa-openai`'s
`reasoning_effort_tests`, and the existing server configuration integration
module. These verify strict configuration roundtrips, preserved historical
reasoning, explicit summary-hint precedence, unchanged generation caps, endpoint
rejection before network I/O, and preservation/clearing through configuration
updates. They verify request encoding, not a live model's compliance or repair
quality. Benchmark launcher tests separately verify experiment metadata.
Layered-thinking regressions additionally cover model/provider/global precedence,
canonical inheritance, atomic rejection of incompatible model/provider changes,
global HTTP updates, inherited unsupported-adapter rejection in both Server and
TUI resolution, and per-run TUI snapshots. Web Node tests cover hydration without
writes, explicit setting/clearing, authentication, busy state and save errors.

```sh
cargo fmt --all --check
cargo nextest run -p nxa-tools -p nxa-container -p nxa-tui -p nxa-server --locked --offline
cargo clippy -p nxa-tools -p nxa-container -p nxa-tui -p nxa-server --all-targets --locked --offline -- -D warnings
```

Use only the relevant `-p` arguments. To test one integration module, use its
name (for example `cargo nextest run -p nxa-tools fs_patch --locked --offline`).
TUI, server, tools, and container integration tests share one `behavior` target
per package instead of linking an executable for every source file. New
integration modules in these packages must be added to `tests/behavior.rs`;
automatic test target discovery is disabled in their manifests.
The embedded Web client's regressions run separately with Node.js:
`node --test crates/nxa-server/tests/web_*.mjs`. They exercise settings
navigation, tool argument presentation, literal code content, bounded
replacement diffs, streaming/final output, disclosure states, and the install
prompt flow, project-tree saved-session grouping and rendering, live-thinking
disclosure and bounded streaming previews, and busy-state wiring with a small DOM
double. Provider settings coverage includes stored-token create/update, no
secret echo, deletion through the authenticated route, a conflict when a model
still references the provider, and enabled/disabled selection enforcement.
Editor regressions cover separate list/create/edit states, unsaved draft protection,
duplicate-ID refusal, cross-editor save locking, failure preservation, and deletion
dependency hints. Palette tests cover the radio-card inventory, restored selection,
immediate application/persistence, system fallback, and unavailable browser storage.
Connection-liveness tests use an injected clock and fake HTTP responses to cover the
two-failure threshold, the quiet single failure, recovery that reloads saved
sessions, a foreground-run snapshot check, timeout abort, and pausing while the
page is hidden or unloaded. They do not run a live server.
The opt-in live context-endurance regression starts a real server using the default
configured provider, grows a saved session past the local 1 MiB byte budget,
restarts the server, and resumes the same session:
`python3 tools/benchmarks/live_context_endurance.py`. It makes real model requests,
so it is not part of the default suite; its report records run outcomes, request
estimates, context reductions, and preserved source-history size. Offline helpers
run with `python3 -B -m unittest discover -s tools/benchmarks -p 'test_*.py'`.

Background delegation has offline coverage in `nxa-runtime` (job claims,
parent cancellation on both sides of completion, out-of-order results, and
next-boundary steering), `nxa-session`/`nxa-openai` (typed child-result
provenance, saved-history round trips, Chat Completions replay, and explicit
protocol rejection elsewhere), `nxa-tools` (project-only read/list/search
jails), and `nxa-config` (model/thinking allowlist resolution). The loopback
`nxa-server` tests exercise `delegate_start`/`delegate_await`, explicit
`queue` delivery waking an idle session with a read-only tool-free follow-up,
and Propose returning a valid exact replacement or rejecting a stale one
without modifying the file. Helper preview tests cover incremental text before
completion, run and authentication checks, and the Web card and Markdown dialog
updating without replacing a completed reply with a stale poll. The TUI binary
tests verify that registrations require explicit collection (no delivery field)
and that the awaited result channel is driven by the TUI's current-thread
runtime. A manual live TUI run
has exercised parent/child Chat Completions inference and explicit await;
those tests do not run a live provider automatically, measure concurrency
capacity, or verify restart recovery; unconsumed child results are in-memory
only. `nxa-headless` remains fake/test-only and does not register delegation.

Writable Helper regressions use `-E 'test(helper)'` in `nxa-tools`,
`nxa-runtime`, and the server's `behavior` target.
Gated workers exercise descriptor-bound reservations, two independent commits,
alias and stale-file refusal, and revocation before and after commit admission.
The loopback Web fixture uses distinct frontend/backend files and a parent-owned
integration check, observes conflicts across sessions, and reads Edit effects
after a child reply fails. Run the Web Node tests for the opt-in, Inspect, and
Collect presentation. These mocks do not replace release footprint checks or
measure live provider usage.

Thinking also has a stylesheet contract
check for the clipped preview and bounded expanded panel; these do not replace
browser layout checks. Navigation tests cover direct session selection, restore
loading and failure cleanup, conflicting-action guards, and next-task model
switching with preserved session/project identity and explicit storage errors.
Project tests cover omitted/blank default names, authenticated native-picker
gating, serialized dialogs, safe result validation, cancellation, timeouts and
unavailable desktop tools. Node tests cover read-only folder selection, optional
names, preserved custom names/drafts, stale replies and overlapping-submit guards.
Picker tests use injected results and local subprocess fixtures, not interactive
desktop dialogs; the actual macOS/Linux desktop integration needs manual checking.

To check macOS first-click behavior, leave the nxa workspace visible and make
another app active. Without first clicking the title bar, click a session, the
Settings button, a menu trigger, or the composer. Switch away again before each
check. The first click should activate nxa and perform the action once (or put
the caret in the composer). Verify that the title bar still drags the window
and that actions with confirmation still prompt. Browser and Node tests do not
exercise this native window activation path.

`nxa-openai`'s `runtime_keeps_wire_prefix_stable_as_occupancy_and_calibration_change`
regression captures loopback HTTP requests from the real runtime and adapter,
with a known window and usage-driven estimator calibration, rather than using
a hard-coded runtime note. It checks the generated system, tools, and message
prefix. Server saved-session
listing, history, restore, and continuation are covered by the server test
suite with a reopened file store.
The default Unix TUI suite also requires Python 3 for its pseudo-terminal
credential-startup regression; it uses an isolated FIFO and loopback listener.
The default `input_pressure` regression also uses Python 3, a real PTY and a
loopback-only SSE provider. It verifies that an 80-character burst (larger than
one input batch) appears intact while output continues, then checks draft
clearing and cancellation. Its ten-second watchdog is a functional deadlock
bound, not the 100 ms performance acceptance threshold. No live service or
user credentials are used.
On Linux the fixture also rejects native-readiness fallback and checks that the
observer does not change stdin's `O_NONBLOCK` bit. Linux-only `input_ready` unit
tests cover cancelled waits, stale readiness, later input, batch cooldown and
hangup errors. Native readiness requires the Linux Tokio I/O driver; other
platforms retain the periodic input path.

The default `credential_env` regression (macOS and Linux) also needs `cc`,
which Rust already requires as its linker. It compiles a temporary shim and
preloads it into the TUI (`DYLD_INSERT_LIBRARIES` / `LD_PRELOAD`) to record
the names, never the values, passed to libc `getenv`. Startup must not look up
the selected or an unselected provider's credential variable; a submission to
a loopback listener must look up the selected one. On macOS the shim also
records `open`, `connect` and process-creation calls: startup must open the
configuration but no `credentials.json`, internet connection or process. Calls
that bypass these libc entry points are not observed.

The TUI has an opt-in real-terminal rendering regression (Unix and Python 3):

```sh
cargo nextest run -j 1 -p nxa-tui --features demo session_commands_preserve_the_terminal_screen --run-ignored all --locked --offline
```

It connects stdout and stderr to the same pseudo-terminal and checks incremental
rendering at three sizes while opening commands, creating/listing/switching
sessions, and opening/closing help. It uses `--demo` with an empty configuration;
it does not call live providers or open the user's session store. Runtime
diagnostics must not write directly to a terminal owned by the TUI. Interactive
non-demo runs write bounded, metadata-only local logs automatically (see
[Quickstart diagnostics](../QUICKSTART.md#tui-diagnostics)). Demo runs do not open
the user's log directory; redirect stderr to retain their runtime diagnostics.
The `demo` feature is disabled by default. Run `cargo nextest run -p nxa-tui
--features demo --locked --offline` as well when changing demo behavior; the
default suite separately checks that `--demo` is rejected without the feature.

Development/test builds retain line-table debug information, debug assertions,
overflow checks, and incremental compilation. Dependencies omit debug information.
The test profile inherits these dev settings. Full local-variable/type debugging
is available with `cargo build --profile debugging` (or
`cargo test --profile debugging`). Release settings are unchanged. The first
build after changing profiles must rebuild cached artifacts; subsequent runs
reuse the new profile.

## Low-value category

Low value means **low additional regression coverage in everyday development**,
not permission to remove the test. These tests are preserved:

| Tests | Why optional | Default behavior |
| --- | --- | --- |
| TUI `cov_keys`, `cov_keys_edges` | Exhaustive census of the published **test-only** keymap; the executable's actual key handling is tested separately | `low_value` target requires `low-value-tests`; not compiled or run normally |
| TUI `terminal_entry_points_keep_their_signatures` | Compile-time signature pin, not terminal cleanup behavior | Ignored with a `low-value:` reason |
| TUI `crate_root_reexports_alias_the_decision_builders` | Root/module aliases, not approval binding behavior | Ignored with a `low-value:` reason |
| Fakes `root_reexports_alias_their_defining_modules` | Re-export aliases, not fake execution behavior | Ignored with a `low-value:` reason |
| Core `root_reexports_alias_defining_modules`, `root_traits_alias_defining_modules`, `root_constants_alias_defining_modules` | Re-export/type aliases; actual public API callers already compile | Ignored with a `low-value:` reason |
| Nine pre-existing TUI `keys::tests` checks | Already marked redundant with the optional keymap census | Remain ignored |

Do **not** classify all `cov_*` tests as low value. Approval/stale-grant checks,
filesystem confinement, cancellation, deadlines, quarantine, output budgets,
protocol validation, terminal restoration, and observable rendering regressions
remain in the default suite. Ignoring individual checks avoids running them but
does not avoid compiling their containing target; feature gating avoids both.

Run the low-value and ignored checks explicitly:

```sh
cargo nextest run --workspace --all-features --locked --offline --run-ignored all
```

The macOS/Linux CI suite includes ignored tests except two checks that need
external fixtures:

- `nxa-container`'s `gateway::tests::offline_gateway_and_shared_namespace_have_no_external_routes`
  needs a Docker daemon and a cached gateway image (`NXA_TEST_GATEWAY_IMAGE`).
  Run the [container network check](../containers/README.md#tool-network-selection)
  separately on a provisioned host.
- `nxa-windows`'s `mxc::component::tests::verifies_the_real_candidate_without_launching_it`
  needs the exact MXC release ZIP (`NXA_MXC_COMPONENT_ZIP`). Use the
  [Windows MXC release verification job](../packaging/windows/README.md) once
  the asset is published. Synthetic archive-verification tests still run in
  the shared suite.

The unfiltered command above includes both and requires their fixtures.
The **Windows native tests (x64)** job runs default native regressions
separately. Run ignored Windows acceptance probes only with their documented
fixtures and host requirements.

Routine local
validation does not enable `low-value-tests` or run ignored checks. Compile the
optional target when changing the test-only keymap or doing a complete review.

## macOS launcher smoke test

On a test macOS account with the previous nxa Keychain item still
present, launch the rebuilt app. It should open the built-in window and sign in
without a Keychain prompt. From the menu bar, choose **Restart Service** and
verify that the built-in window can still load saved sessions without signing
in again. Then quit and relaunch the app; verify that the window signs in
without a Keychain prompt and that saved sessions are still available. Close
the window, then choose **Open nxa** and verify it reuses the same
workspace. Verify the sidebar background extends under the system window
buttons and that the right-hand header aligns with those buttons. Verify
that the green button enters and exits native full screen. In full screen,
move the pointer to the top edge and verify the system chrome does not cover
the workspace. In windowed mode, drag next to the window buttons and from
the session title text and the gap beside it. Check that the
sidebar toggle, Settings, and New session button remain clickable. Check
with the sidebar closed, a narrow window, and a non-default interface size. Check file
selection and confirmation dialogs in the built-in window. Open the model
menu and a usage breakdown to verify the WebKit popover path. Try **Open in
Default Browser** and verify it signs in without adding a title-bar inset
to the Web layout. With a project on an external drive, verify the built-in
window explains the startup delay until access is allowed.

With the desktop window focused, verify Command-comma opens Settings and
Command-A/X/C/V/Z and Shift-Command-Z work in the composer. Check
Control-Command-F, Command-M, Command-W and Command-Q. Closing the window
should leave the service and status-bar menu running; **Open nxa** should
restore the application menus when reopening the window.

With a local mock provider and an isolated session store, select a small UTF-8
file with **+** and paste another with Command-V if WebKit exposes it as a
clipboard file. If a Finder copy exposes no file, use the picker; plain text
paste must still work. Check that removing a file does not upload it. Confirm
that Send and Steer deliver the file text only when the prompt is delivered,
that a queued file appears in the follow-up rather than the active request, and
that saved history retains the accepted text. Try a non-UTF-8 file and confirm
the error leaves the draft editable. Synthetic browser paste events exercise
the Web handler but do not verify Finder's native clipboard behavior.

In the packaged macOS app, copy a small area with Control-Shift-Command-4
and paste it into the composer with Command-V. Check that a thumbnail appears.
In Finder, copy a small UTF-8 file and paste it into the composer; check that
it appears by name and that the file path was not inserted as text. Then use
**+** to select a PNG or JPEG under 10 MiB in the system file picker. Confirm
that cancelling the picker leaves the draft unchanged, and that Send delivers
the selected image as native image content to the local mock.
Repeat with a PNG over 10 MiB: the mock should receive a smaller JPEG, and
the original file should remain unchanged. Verify a later turn does not resend
image bytes if the uploaded attachment was over 192 KiB.
Select several images and text files at once. Remove one image from the draft
and check that the remaining images reach the mock as ordered native parts in
one user message, with the text files included as reference text.

For image recovery, have the local mock reject an image request with HTTP 400.
**Edit without image** should restore the original text without submitting it.
An existing unsent draft must not be overwritten. After restarting the server
and restoring that session, confirm the transcript still records the attachment
while the next model request does not include the unacknowledged image.

## Measuring slowness

Separate compilation, test discovery, and test execution. A nextest test summary
does not include build/discovery time. Use `cargo test --no-run --timings` to
inspect Cargo's report under `target/cargo-timings/`, and time `cargo nextest list`
separately. Compare the same package selection and cache state; do not label a
warm-cache number as a clean-build speedup. Do not delete the target cache merely
to measure a normal incremental workflow.

### macOS first-launch delay

If Cargo reports a completed build but nextest pauses before listing/running
tests, check [nextest's macOS notes](https://nexte.st/docs/installation/macos/).
XProtect/Gatekeeper can inspect freshly linked executables, so the same command
may be fast on its second invocation. This workspace reproduced long discovery
pauses after relinking, but has not proven the OS scanner to be the sole cause.
Reducing executable count helps reduce the work; Cargo profile settings alone
cannot eliminate an OS-level delay.

The documented **operator opt-in**, not a repository setting, is to enable
Developer Tools for the application actually launching Cargo (terminal, IDE, or
agent host). On systems where the pane is absent, the official instructions use
`sudo spctl developer-mode enable-terminal`, then System Settings → Privacy &
Security → Developer Tools, followed by restarting that application. This exempts
its child processes from some XProtect/Gatekeeper checks: understand that security
tradeoff first. Do not disable Gatekeeper globally, remove quarantine attributes,
or silently grant this permission from automation. No system security setting is
changed by this repository's test configuration.
