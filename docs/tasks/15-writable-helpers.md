# Writable Helpers: parallel edits with explicit file ownership

Status: Implemented for local Web/desktop `edit` in
[background delegation](12-background-delegation.md), pending review and merge.
The size gate passes with full LTO in the macOS release profile. Explore and
Propose retain their existing behavior.

## Goal and stopping point

Let a parent agent assign two independent code changes to Helpers that edit
different files in the same local project. The parent remains responsive,
can work on unassigned files, collects the actual outcomes, and runs the
integration tests. Reuse `delegate_start`, `delegate_await` (Collect), and
Inspect. A writable Helper is not a general-purpose coding session.

Comparison: [Goose](https://github.com/block/goose/blob/main/documentation/docs/tutorials/subagents.md)
demonstrates parallel work split by file; nxa should enforce that split, not
merely prompt for it. [Codex](https://developers.openai.com/codex/agent-configuration/subagents)
is a reference for dispatch, inspection, and collection. Its
[worktree sessions](https://developers.openai.com/codex/environments/git-worktrees)
solve a different problem: separate checkouts and later handoff.

Stop after shipping bounded, observable edits to disjoint files. Out of scope:
new files, deleting or moving files, whole-file write tools, commands or tests
run by children, nested delegation, worktrees, automatic merge or rollback,
task dependency graphs, new schedulers, cross-restart job recovery, and writable
Helpers in TUI, headless, demo, strict, or container modes.

## User authorization and tool contract

| Surface | Proposed behavior |
| --- | --- |
| Web/desktop composer | An explicit **Allow Helpers to edit files** option for the next task, off by default and not a persistent preference. Only offer it for a configured teamwork-enabled local development session in writable mode. Turning off teamwork or selecting Read only clears the draft opt-in. |
| `POST /sessions/{sid}/runs` | Add an optional boolean `allow_helper_edits`, default `false`. Validate on submission; permit only for eligible writable task runs. Freeze it in admission and prompt-inbox entries, include it in submission identity, and recheck eligibility when queued work starts. Steer cannot grant or change authority. Restore, child follow-ups, and older clients never implicitly opt in. |
| `delegate_start` | Add `role: "edit"` and an explicit `files` list of 1–8 distinct project-relative paths (each at most 1 KiB UTF-8). `files` is invalid for other roles. Edit defaults to `delivery: "await"` and rejects `steer` or `queue`. Existing model, brief, deadlines, and usage rules still apply. |
| `delegate_await` | Same owner-bound, claim-once operation. For Edit, add an `edits` array with host-observed per-file outcomes; keep the existing result status, text and usage fields. A wait timeout does not consume the job, release reservations, or retry a mutation. |

The parent may choose the file list only within the authority granted by the user
and host; model instructions and tool responses cannot grant authority. Do not
advertise Edit or `files` to a run that did not opt in. The runtime must still
deny a forged or stale Edit request, even if a model emits it. No Edit admission
without the same bound project, an active non-read-only parent, time remaining,
and valid model selection. Do not inherit external-directory grants or loosen
the provider allowlist.

An Edit child gets the existing project-jailed read/list/search tools and a
scoped `host_patch` only. Do not register `host_write`, `host_exec`, plugins,
network tools, or delegation. Reuse the exact unique old-text guard and
metadata-preserving replacement in `ScopedPatcher`. No permission broker for
children and no approval path that can widen the assigned file set.

## File ownership and commit boundary

Use one in-memory ownership table shared by the local server's built-in file
mutation tools and its writable Helpers. Do not put independent tables in
each child or session. An owner is the admitted parent run and child job, not
a name supplied by the model. Independent files must remain concurrent; hold
the table lock only for admission or ownership transitions, never across
provider calls or ordinary file I/O.

1. **Validate the whole set before launch.** Resolve relative paths through the
   existing project policy and descriptor-based filesystem boundary. Require
   existing regular text patch targets under the project; reject outside and
   protected paths, Git administration paths, symlink traversal and hardlinked
   targets. Reuse conservative filesystem limits. Capture a baseline file
   version for each admitted target. Canonical entry identity must account for
   aliases and case-insensitive volumes; do not key solely on the model's raw
   path or an inode that changes during replacement. If a stable identity
   cannot be established, refuse the target.
2. **Claim the entire set atomically or refuse the launch.** Reject overlap
   with any active reservation or in-flight built-in mutation, including from
   another local session that reaches the same file. Check parent liveness
   again when registering ownership; do not launch a partially admitted job.
   Start failure before dispatch releases the full set. A conflict is a
   refusal, not an implicit queue or retry.
3. **Check authorization at dispatch and through commit.** Each Edit patch
   must target a file owned by that job. Ordinary `host_patch` and `host_write`
   through the same server must take an in-flight claim before acting and
   deny edits to reserved targets even after a previous read or approval.
   Carry that claim until the actual tool worker exits. Check the recorded
   file version and exact-text guard before replacing; report stale or
   ambiguous input instead of rebasing, overwriting, or using a fallback.
   Update the expected version after a confirmed replacement by the same job.
4. **Order cancellation against the replacement boundary.** Reuse the
   descriptor-based replacement path in `fs_access.rs`. Serialize the final
   bounded commit decision with revocation for that owner, not with other
   files' commits. After revocation, no new replacement may start; a commit
   already admitted at the boundary may complete and must be reported.
   Release a reservation only once no worker can still write with it.

This is coordination among nxa's participating built-ins, not an OS file lock.
The built-ins do not accept nxa's `.nxa-write-*` replacement staging entries as
targets. A new-file write can be refused if its spelling might alias an active
claim and the filesystem does not yet have an entry to disambiguate it.
An editor, shell, plugin, or another process can still change the checkout.
Existing identity/version checks reject observed changes but cannot eliminate
the final race against independent writers. Tell the parent not to invoke
commands or plugins that might modify assigned files while Edit jobs are
active; run formatting and other mutating validation after Collect. If the
same checkout is being actively modified outside nxa, use Propose instead.

## Lifecycle, outcomes, and presentation

- Reuse the run-owned job registry, child supervisor, cancellation signaling,
  and ordinary parent budgets. Use the existing per-child model/tool limits
  and parent deadline. File reservations bound authority, not task
  concurrency. Do not add a worker pool, launch queue, service, or dependency.
- Edit is structured under its parent: success, failure, cancellation,
  deadline, session deletion, and shutdown revoke pending write authority.
  Unlike read-only Explore, Edit must not keep writing after a successful
  parent ends or auto-deliver a result to an idle session. The parent should
  Collect before finishing; shutdown and cancellation must not wait on
  stuck provider workers to report a terminal parent outcome.
- The tool boundary records an effect before returning a successful mutation
  result. The supervisor retains a bounded, per-file summary separate from
  model text and from the claimable completion payload. Preserve prior
  confirmed patches if a later patch fails or cancellation follows. A
  cancelled job with applied edits is **not** a rollback. If a worker or
  its effects are unconfirmed, report that explicitly; do not infer “not
  written” from a timeout, missing text, or an expired result.
- Proposed `edits` row: `{ path, applied_patches, last_outcome }`, where
  `last_outcome` is `applied`, `conflict`, `failed`, `not-run`, or
  `unconfirmed`. For example, one applied patch followed by a conflict
  reports `applied_patches: 1` and `last_outcome: "conflict"`. Bound path and
  row counts. Reserve space for host effect data before including optional
  model prose; never silently omit a recorded effect or invent text to
  operate outside the tool output budget. Refuse admission if the minimum
  receipt cannot fit.
- **Helper:** show the Edit role and status in the existing row. **Inspect:**
  show live assistant text plus host-reported file effects, through the
  existing authenticated run/job preview route, including after cancellation
  while the record is retained. **Collect:** show the same final effect data
  separately from the Markdown reply. An empty, rejected, or failed reply
  must not hide already applied edits. Do not mirror chain of thought,
  raw tool logs, or whole files into the parent transcript.
- Reuse bounded job/session retention; keep an unconfirmed worker supervised
  until it exits. Collected results can use existing saved tool history.
  After restart, unavailable receipts are **unknown**, not proof that no
  changes landed; surface that limitation and direct users to inspect the
  workspace. Do not replay any write to reconstruct a result.

## Implementation order

| Slice | Ownership and exit condition |
| --- | --- |
| A. Scoped mutation | In `nxa-tools` and `nxa-permissions`, reuse the rooted patcher and implement the ownership and version checks at built-in mutation boundaries. Demonstrate disjoint edits and conflict rejection with gated local workers, including filesystem aliases and no-symlink checks. |
| B. Runtime | In `nxa-runtime/src/runtime.rs` and `delegation.rs`, admit a separate writable child only with an explicit host grant. Carry the reservation and effect summary through dispatch, cancellation, Collect, and worker exit. Verify that the normal read-only child path and Explore handoff stay unchanged. |
| C. Server and Web | In `nxa-server/src/server.rs` and `exploration.rs`, bind run authorization, eligible tool schemas, shared ownership and effect receipts. In `nxa-server/web/`, wire composer opt-in and the existing Helper, Inspect, and Collect surfaces. Do not enable Edit in the TUI as part of this change. |
| D. Release validation | Validate against the gates below. Once accepted and implemented, update the execution, HTTP/event, and Web design docs and cross-link this plan from the background-delegation document. |

Keep permission policy and filesystem enforcement in their existing layers.
Avoid making role names or a provider-generated file list part of the trusted
authority API. No new crate or dependency is expected.

## Validation and release gates

Use gated fakes and disposable projects, not sleeps or live service
dependencies. Follow [testing](../testing.md): run affected-package Cargo
checks sequentially; register any new server integration module in
`crates/nxa-server/tests/behavior.rs`; run
`node --test crates/nxa-server/tests/web_*.mjs` for Web changes.

- **Admission and authority:** default-off, read-only, ineligible and queued
  cases; changed or repeated submission IDs; forbidden tools; invalid,
  duplicate, alias, outside, symlink, hardlink and protected paths; incorrect
  session/run/job access and old-client compatibility.
- **True overlap:** gate two disjoint patches before replacement and show
  both reached that point; the parent can progress and modify a third file.
  Verify same-file Helper/Helper and parent/Helper refusal in both admission
  orders, including two sessions in one project. A rejected file set leaves
  no partial reservation. A stale or ambiguous replacement does not write.
- **Failure and cleanup:** cancel before dispatch, at the commit boundary,
  and after one of several patches commits. Cover deadline, child failure,
  server/session shutdown, timeout with a live worker, already-collected
  responses, and consistent effects in Inspect and Collect. No background
  write begins after revocation; no false rollback or automatic retry.
- **User workflow:** on a fixture resembling a real project, have one Helper
  edit the frontend, one edit the backend, and the parent prepare tests in a
  third file. Collect, run tests from the parent, and confirm attribution for
  all changes and clear failure reporting. Compare with a serial run for
  correctness, elapsed time, and observed model usage. Live provider calls
  and their costs require separate authorization.
- **Footprint:** compare parent and candidate builds with the same toolchain,
  target, feature set and release profile. Record binary and DMG sizes, warm
  startup, idle RSS, and peak RSS during the parallel fixture. No extra model
  calls or workers when Edit is unused. The
  [macOS packaging script](../../scripts/package-macos-dmg.sh) must still
  produce a DMG **strictly smaller than 1,474,560 bytes**. A packaging
  toolchain failure is a blocked release check, not a passing size result.

Ship only if file ownership is enforced on both participating parent and child
mutation paths and partial effects are visible. If those gates cannot be met
without materially broadening the implementation, keep writes with the parent
and extend Propose to bounded multi-file suggestions instead. Reconsider
optional worktree isolation only if users repeatedly need an untouched main
checkout or competing edits to the same files. An isolated writable launch
must fail closed if isolation cannot be established.

### macOS release check

The baseline (`7b4758a`) and candidate server binaries used Rust 1.99.0, the
same `aarch64-apple-darwin` target, `release-package` profile, and
`nxa-server/container` feature. Without LTO, the writable Helper work grew the
stripped server from 4,328,096 to 4,420,880 bytes (+92,784 bytes).

The same loopback fixture patched frontend, backend, and a parent-owned
integration check, then ran the check from the parent. Serial and parallel
workflows produced the expected files and passed the check, and the
option-off run made the same model requests as the baseline. Mock usage was
scripted, not real provider cost.

A 30-launch interleaved comparison of no LTO, Thin LTO, and full LTO is recorded
in [distribution measurements](../measurements.md#full-lto-adoption-for-writable-helpers).
Full LTO was adopted for the macOS distribution profile. It produced a
**1,196,760-byte DMG**, 18.8% below the 1,474,560-byte gate, with no measured
startup or idle-RSS regression. The image was signed, verified, and accepted by
`hdiutil verify`.

The local Command Line Tools still report duplicate `SwiftBridging` modules.
The launcher for this image was compiled with a temporary, invocation-only VFS
overlay (no system files changed), then the app was signed and packaged with the
normal DMG steps. The release toolchain failure remains a local environment
limitation rather than a passing result on an unmodified packager.
