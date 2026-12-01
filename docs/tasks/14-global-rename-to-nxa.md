# Global rename: Nexus Agent to nxa

Status: implemented locally on 2026-12-01. External repository rename, private
data migration, and publication remain operator actions; see the runbook and
verification notes below.

## 1. Objective and boundaries

Rename the project and its active, project-owned names to `nxa` in one Alpha
cutover. A new user should not encounter the old name while reading current
documentation, building, running, configuring, installing, or removing the
project. Development commands and internal package names follow the same naming.
The operator is expected to be the only existing user, but that assumption is
not permission to discard data or change an external service.

- **In scope:** source and file names, Cargo packages and Rust imports, current
  docs and media, runtime identifiers, platform defaults, release tooling,
  first-party plugin and benchmark tooling, and the repository slug.
- **Breaking by design:** no old command aliases, dual environment variable
  lookup, fallback URL scheme, automatic data migration, or compatibility
  installer for the old release format discriminator. Provide a documented
  manual cutover and keep the previous release available for rollback.
- **Not a rewrite:** do not change session/configuration data structures,
  API routes or public payload shapes, CLI options, default ports, approval
  rules, provider protocols, file permissions, or sandbox behavior beyond the
  named paths. Do not revise a third-party protocol field or dependency merely
  because it is adjacent to a project name.
- **Exact historical records stay exact:** do not rewrite prior Git history,
  tags, published attachments, release checksums, recorded benchmark evidence,
  archived diffs, or historical commands quoted as evidence. Update navigation,
  links, and prose that describes the current project, including in older task
  documents. Mark old names as historical where needed. Do not blanket-exclude
  the entire `docs/` tree. The rename plan and migration notes intentionally
  mention old names, and text already stored in a user's sessions is user data.

## 2. Naming contract

| Boundary | Old or current name | Target |
| --- | --- | --- |
| Product and wordmark | `Nexus Agent`, `Nexus`, `nexus-agent` | `nxa` (including visible titles) |
| GitHub and checkout | `immane/nexus-agent`, `nexus-agent/` | `immane/nxa`, `nxa/` |
| Workspace directories and packages | `crates/nexus-*`, `nexus-*` | `crates/nxa-*`, `nxa-*` |
| Rust library/import | `nexus_*` | `nxa_*` |
| Installed commands | `nexus-tui`, `nexus-server`, `nexus-headless`, `nexus-config` (some had already been renamed in the working tree) | `nxa-tui`, `nxa-server`, `nxa-headless`, `nxa-config` |
| Owned environment and log prefixes | `NEXUS_*`, `nexus-runtime:`, `nexus-server:` | `NXA_*`, `nxa-runtime:`, `nxa-server:` |
| macOS bundle | `Nexus Agent.app`, `Nexus Agent` executable, `NexusAgent.icns` | `nxa.app`, `nxa` executable, `nxa.icns` |
| Desktop integration | `dev.nexus-agent.desktop`, `nexus-agent://`, `nexus-login` fragment key | `dev.nxa.desktop`, `nxa://`, `nxa-login` |
| Browser-owned storage | `nexus.*`, `nexus-appearance` | `nxa.*`, `nxa-appearance` |
| Release artifacts | `nexus-agent-<version>-<target>.tar.gz`, `Nexus-Agent-macos-arm64.dmg` | `nxa-<version>-<target>.tar.gz` and matching `.sha256`, `nxa-macos-arm64.dmg` |
| Owned release/report discriminators | `nexus.release/1`, `nexus.perf.*` and other namespaced report schemas | Change namespace to `nxa` in active producers/consumers; keep numeric revisions for unchanged data shapes |
| Containers | `io.nexus-agent.*`, `nexus-gw-*`, `nexus-workload-*`, `/usr/local/bin/nexus-keeper` | `io.nxa.*`, `nxa-gw-*`, `nxa-workload-*`, `/usr/local/bin/nxa-keeper` |
| First-party auxiliary identities | `nexus-mcp-bridge`, `nexus-agent/...` User-Agent, owned temp/image names | `nxa-mcp-bridge`, `nxa/...`, matching `nxa` prefixes |

Rename generic identifiers only when they actually contain the old brand or are
one side of a branded boundary. For example, Cargo targets `container-worker`
and `container-keeper` are already brand-neutral; do not conflate them with
the installed image paths. Keep `x-opencode-session`, provider-specific
credential names, generic manifest keys such as `schema`, and PWA identity
fields (`id`, `start_url`, `scope`) unchanged.

## 3. Preparation and inventory

- [ ] Inspect `git status --short`, `git diff`, and untracked paths before
  editing. The surveyed working tree already contains `nxa-*` binary names,
  install-script edits, TUI work, deleted older screenshots, and new icon files
  under `docs/icons/` and `docs/images/`. Preserve those changes; confirm the
  intended artwork before replacing or deleting assets. Move files with their
  pending edits intact and include additions and deletions in final review.
- [ ] Inventory names and contents separately. Include `.github/`, `.config/`,
  untracked source and artwork, generated build inputs that are checked in,
  file extensions, and Markdown link fragments. Do not include actual secrets,
  untracked operator settings, Git internals, build output, or installed
  dependencies in a report.
- [ ] Classify each match: active owned name (rename); external protocol or
  third-party name (keep); historical fact (keep with context); migration
  reference (keep until obsolete). Recheck the inventory after every slice.
  A spelling-only search will not catch raster images or stale generated output.
- [ ] Identify the actual config and data roots used by the operator, including
  explicit path overrides, before scheduling the live cutover. Confirm where
  old binaries, the old App, and any local Docker images are installed. Keep
  private data and machine-specific details out of Git.
- [ ] Capture validation baselines for existing local changes where practical.
  Do not discard changes to get a clean baseline; record unavailable or
  pre-existing failures and distinguish them from rename failures.

## 4. Implementation slices

### A. Workspace and build graph

- [ ] Move all 15 current crate directories: `config`, `container`, `context`,
  `core`, `fakes`, `headless`, `integration`, `openai`, `permissions`, `runtime`,
  `server`, `session`, `tools`, `tui`, and `validation`, from `nexus-` to `nxa-`.
  Discover any new members before editing. The root workspace uses `crates/*`;
  do not add a synthetic package just to store a project name.
- [ ] Rename package names, explicit library names (including `nexus_tui`),
  workspace dependency keys/path and `package` overrides, Rust imports and
  re-exports, doc links, and features that reference dependency names.
  Check examples, `include_*` paths, build scripts, test fixtures, and workspace
  relative paths that resolve a crate directory.
- [ ] Update `-p`, `<package>/<feature>`, `--bin`, `CARGO_BIN_EXE_*`, and
  `target/.../<binary>` references according to whether they refer to a
  package, executable, or feature. Do not change `behavior` target names or
  test registration merely because the containing crate moved.
- [ ] Audit `.github/workflows/ci.yml`, `.config/nextest.toml`, Dockerfiles,
  `scripts/`, `plugins/checks/index.mjs`, `tools/`, and live docs. In particular,
  the CI exclusion must become `package(=nxa-container)` and still apply only
  to the explicitly provisioned gateway test.
- [ ] Let Cargo reconcile `Cargo.lock` using the existing lockfile and cached
  dependencies; review the diff before running locked checks. Local package
  names and edges should change, not third-party versions, sources, or
  checksums. Do not use an unconstrained dependency update. Stop if offline
  resolution fails instead of silently upgrading the dependency graph.

### B. Configuration, persistence, and runtime names

- [ ] Rename owned environment variable definitions, lookups, and examples
  together. Audit `NEXUS_CONFIG`, `NEXUS_BASE_CONFIG`,
  `NEXUS_DESKTOP_LAUNCHER`, `NEXUS_DESKTOP_SERVER_TOKEN`,
  `NEXUS_OPENSSL_EXECUTABLE`, benchmark/test variables, and values passed via
  `--auth-token-env`. `--auth-token-env` must still accept an operator-selected
  name; do not edit arbitrary environment names stored in user data.
- [ ] Update `crates/nxa-config/src/{store,settings}.rs`, `scripts/config.sh`,
  `crates/nxa-session/src/lib.rs`, TUI diagnostics, desktop support/log
  resolution, and server plugin catalog derivation together. Preserve CLI,
  environment, XDG, and fallback precedence and all existing validation.
- [ ] Update `crates/nxa-tools/src/exec.rs` and any related policy or tests
  that compare protected locations, temporary-directory patterns, and plugin
  scratch mounts. Update both writers and validators (for example, the macOS
  deny regex and the matching temporary-directory prefix). Check the new
  config, credentials and both macOS stores are not exposed to plugins.
  Review whether retained legacy backups are still protected; store them
  outside project and plugin grants. Do not weaken the sandbox to make a
  renamed path pass.
- [ ] Rename owned tracing/log labels and branded User-Agent strings in the
  provider, config script and benchmark launchers. Update consumers,
  including `tools/benchmarks/live_context_endurance.py` and its fixtures, not
  just producers. Keep wire semantics and required external headers intact.
- [ ] Add or revise tests for override precedence, Rust/script default-path
  agreement, private permissions, and reopening copied pre-rename session
  data. Keep the underlying configuration and session revisions unchanged.

### C. TUI, Web, PWA, and native desktop

- [ ] TUI and CLI: update title/splash, narrow and wide wordmarks, subtitle,
  help and quit strings, startup diagnostics, usage, and error text.
  Refresh PTY expectations and `demo.tape`. Verify no assertions are removed
  or loosened merely to pass.
- [ ] Web: update `crates/nxa-server/web/{index.html,app.js,manifest.webmanifest}`
  including page title, mobile title, PWA labels, settings/help, disconnected
  text, desktop sign-in, and recovery instructions. Keep PWA identity and
  service-worker behavior unchanged.
- [ ] Rename `nexus.*` storage and the `nexus-appearance` database with their
  test fixtures. A browser profile starts with fresh preferences and may need
  a fresh sign-in and session selection. Do not import a saved token or bulk
  copy WebKit/browser storage. Check that namespaced browser index/presentation
  changes do not break access to restored durable sessions.
- [ ] Move `packaging/macos/NexusAgent/main.swift` to an `NXA` source directory
  and update the Swift type and build inputs. Synchronize `Info.plist`,
  launcher, and packaging script for name, bundle ID, URL scheme, icon and
  executable. Keep the bundled `Contents/Resources/nxa-server` lookup intact.
- [ ] Change the scheme in the plist and in both Swift and Web; exercise
  `open-project`, `sign-in`, and `reveal-project`, including error handling.
  Change the Swift producer and Web readers of the login fragment together.
  Keep login/auth validation and one-time code handling unchanged; test
  recovery from an expired link. Expect a new macOS preferences domain under
  the new bundle ID; reselect the project rather than transferring all
  `UserDefaults` or browser data.
- [ ] Choose approved icon inputs. Update actual Web PNG files, the generated
  `.icns` resource, README links/alt text, and any current screenshot or demo
  that visibly shows the old brand. Inspect `docs/images/demo.gif`,
  `docs/images/demo.mp4`, and `docs/images/web.jpg` visually; text search and
  filenames alone do not validate them. Do not regenerate archived evidence.

### D. Containers, plugins, and research tooling

- [ ] Update container name generation, ownership prefixes/labels, record
  paths and validators, inspection queries, and cleanup helpers as one unit.
  Review `crates/nxa-container/src/{gateway,ownership,workload}.rs`,
  `containers/check-docker.sh`, and benchmark cleanup in
  `tools/benchmarks/swebench.py`; do not weaken identity checks.
- [ ] Update `containers/workload/Dockerfile` and benchmark image build inputs,
  runtime entrypoints, healthchecks, tests, and docs together. Audit
  `tools/benchmarks/local_profiles.json`, `swebench-task-image.Dockerfile`,
  and benchmark support paths/markers. Local first-party image tags are not
  migrated by source edits: rebuild when image contents changed, or retag an
  explicitly verified image only if its runtime contract still matches.
  Leave official third-party image names and digests untouched.
- [ ] Update plugin docs, generated manifest descriptions, local install
  examples, LSP install marker and readers, and MCP bridge client name plus
  both Node package manifests. Keep registered tool names and existing
  command-plugin protocol versions unchanged unless a project-owned name
  explicitly requires renaming. Re-export plugin manifests that contain
  an old absolute path; do not blindly edit arbitrary third-party commands.
- [ ] Rename the benchmark launcher and its test
  `run_nexus_swe_task.py` / `test_run_nexus_swe_task.py` to `nxa` variants;
  update Python imports, mock targets and invocation paths. Check
  `tools/benchmarks/{swebench,live_context_endurance}.py` and fixtures for
  `target/release/nxa-server`, and `tools/perf/` for `nxa-tui`. Check report
  schema writers, readers and assertions as a set; historical result files
  keep the old schema and must not be misidentified as new reports.
- Keep the preserved sibling benchmark data root `../nexus-benchmark-work/`
  and historical evidence directory names (`docs/research/evidence/nexus-*`)
  unchanged unless that operator-owned data is explicitly migrated. Source
  defaults and documentation links must continue to resolve to the existing
  data rather than silently pointing at a directory that does not exist.

### E. Installation, current documentation, and cutover

- [ ] Synchronize `scripts/{package-release.py,install-release.py,install.sh,uninstall.sh,package-macos-dmg.sh}`
  and `scripts/test-release.py`. Verify archive basename, top-level folder,
  checksum filename, manifest schema, command list, plist executable name,
  and signing paths. Do not skip validation or silently delete old installs.
  Old archives remain paired with their own historical installer.
- [ ] Update `README.md`, `QUICKSTART.md`, `CONTRIBUTING.md`, `SECURITY.md`,
  current `docs/` contracts/design/how-tos, `.github/ISSUE_TEMPLATE/` and repo
  URLs. Update `docs/testing.md` package and Node test paths. Audit links and
  anchors after file moves; clearly label old measured commands as historical.
- [ ] Prepare a short Alpha release note: breaking names, new commands,
  old-to-new data mapping, storage that resets, old artifact handling, and
  manual recovery. Keep deployment and publication separate from source edits.

## 5. Maintainer migration runbook

Use the actual resolved roots when overrides are present. Stop the old and new
processes before copying a store. Back up data privately and preserve directory
and file ownership and permissions (`0600` for credentials; keep private
directories owner-only). Do not print secret contents or put backups in the
repository, a workspace readable by plugins, or a shared directory.

| Before | After | Action |
| --- | --- | --- |
| `${XDG_CONFIG_HOME:-$HOME/.config}/nexus-agent/` | `${XDG_CONFIG_HOME:-$HOME/.config}/nxa/` | Copy the needed config, credentials, and plugin registration files. Review any configured paths and credential variable names. |
| `/etc/nexus-agent/base.jsonc` or custom override paths | `/etc/nxa/base.jsonc` or explicit operator-selected paths | Move/copy the optional machine base only if used and authorized; update exported variable names and service launch configuration. |
| `${XDG_STATE_HOME:-$HOME/.local/state}/nexus-agent/sessions` | `${XDG_STATE_HOME:-$HOME/.local/state}/nxa/sessions` | Copy the complete closed store, not isolated JSON files. |
| `~/Library/Application Support/nexus-agent/sessions` (macOS TUI) | `~/Library/Application Support/nxa/sessions` | Copy the TUI store separately. |
| `~/Library/Application Support/Nexus Agent/sessions` (macOS launcher) | `~/Library/Application Support/nxa/desktop/sessions` | Copy the desktop store separately. The two old stores must not collapse into the same destination. |
| Explicit server `--session-store` path | Same operator-selected path, or a deliberately chosen new one | Use only one running writer. Verify a copy first; never auto-merge a nonempty destination. |
| TUI diagnostics and `~/Library/Logs/Nexus Agent/server.log` | `nxa` state/log namespace and `~/Library/Logs/nxa/server.log` | Retain older logs as history if needed; let the new version create new active logs. |
| `${XDG_STATE_HOME:-$HOME/.local/state}/nexus-agent/container` and resources bearing old labels | New `nxa` state and resources | Reconcile owned resources under the old version before switching. Do not copy ownership records, hand-edit Docker labels, or use broad prune commands. |
| Old app defaults, Web/PWA data, and installed executable names | New bundle domain, new Web keys, and new commands | Reauthorize/reselect as needed. Keep the old installation out of the active launch path; do not assume `nxa.app` overwrites the old App. |

1. Preserve old binaries/archives and current work. If old container records
   cannot be reconciled with the exact old resource identities, pause cutover
   rather than treating a missing new-namespace record as cleanup success.
2. Validate the rename with a disposable profile first. When ready, copy data
   to empty new destinations with both versions stopped. Reopen a known session
   read-only first and confirm plugin settings and project selection before new
   writes. Keep old copies and verify uninstall does not touch private data.
3. After code, validation, and release artifacts are ready, separately confirm
   authorization and availability of `immane/nxa`. Rename the existing GitHub
   repository, point `origin` at its new URL, verify issue/docs/CI links and
   external hooks, then publish the new release. Do not recreate the repository
   or touch old releases/tags. Rename the local checkout last, after closing
   processes using the old location; reopen and verify local tooling from the
   new root.

## 6. Verification gates

Run Cargo commands serially against the shared target directory. Use the
existing toolchain; this plan does not authorize installing dependencies or
contacting live services when validation can be done locally.

| Gate | Evidence required |
| --- | --- |
| Build graph | `cargo metadata --locked --offline --no-deps --format-version 1` lists the `nxa-*` workspace packages and expected binaries; review `Cargo.lock` for unrelated changes. |
| Rust formatting, lint and tests | `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`, and `cargo nextest run --workspace --locked --offline`. Run the renamed existing CI matrix (macOS/Linux) for full feature coverage and existing ignored-test policy before claiming both platforms. Do not silently enable the Docker isolation check that requires explicit provisioning. |
| Web and plugins | `node --test crates/nxa-server/tests/web_*.mjs` and `node --test plugins/tests/*.test.mjs`. Run the existing MCP bridge tests (`node --test plugins/mcp-bridge/test/*.test.mjs`) with its locked dependencies available; otherwise report the missing prerequisite. |
| Scripts and harnesses | `python3 scripts/test-release.py`; `python3 scripts/test-config.py`; `python3 -B -m unittest discover -s tools/benchmarks -p 'test_*.py'`; `python3 -B -m unittest discover -s tools/perf -p 'test_*.py'`. No live model benchmarks required. |
| Native CLI archive | Run `python3 scripts/package-release.py --offline --output-dir "$OUT"` with `OUT` set to a fresh private directory. Verify checksum and top-level name, extract to a clean directory, install to a private temporary `bin`, and verify the four named commands with safe local smoke paths. Check with an isolated destination so old binaries in `PATH` cannot mask missing files. Test uninstall against disposable installs and ensure data survives. |
| Native macOS | Build to a fresh output directory on supported Apple Silicon. Lint plist, verify signature and size budget, mount the DMG, launch the new App, check visible names and embedded server, then exercise the three deep links and browser sign-in. Verify TUI and desktop do not acquire the same store. Record what was not tested on unavailable hosts. |
| Migration and safety | Reopen copied pre-rename stores, confirm unchanged session/config contents and private permissions, and verify protected paths remain denied to plugins. Exercise container ownership checks in fixtures; test actual lifecycle only with an explicitly provisioned local Docker environment. |
| Published surfaces | Preview docs and artwork. After authorized cutover, verify new repository URLs, Actions, download links, published filenames and checksums. Do not interpret redirects or old `target/` binaries as proof the new paths work. |

### Final residual audit

Use both file-name and text checks from the new checkout. These are candidate
lists for review, not commands to do a global replacement:

```sh
git ls-files --cached --others --exclude-standard | grep -i nexus
git grep -Il -i nexus
rg --hidden -l -i 'nexus' \
  -g '!.git/**' -g '!target/**' -g '!dist/**' -g '!**/node_modules/**' .
git diff --check
```

- [ ] Classify every remaining owned hit in the current tree or artifacts.
  Legitimate hits include this rename plan, migration notes, and exact
  historical evidence. No old project name is displayed by current product,
  CLI, docs, tooling, or freshly generated artifacts outside those exceptions.
- [ ] Examine icons, screenshots and video frames without relying on grep.
  Verify binaries and bundles come from this checkout, not stale build output.
- [ ] Review the final diff for accidental dependency updates, format or
  policy changes, lost user edits, secret or temporary files, unrelated asset
  deletion, and broken links. Report commands run, results, and blocked
  host-specific or external checks.

## 7. Stop conditions and recovery

- **Before live cutover:** stop if the workspace requires third-party updates,
  there is an unexplained old-name match in a current surface, a data-path
  collision is discovered, protected-path tests regress, or required release
  checks fail. Fix the slice before changing external names or personal data.
- **After a failed local cutover:** stop the new processes, keep any new state
  written under `nxa` separate, and relaunch the previous release with its
  original configuration and data paths. Do not overwrite or merge two
  stores as an automatic rollback. Keep both copies until reconciled.
- **After an external change:** do not delete releases, force-push, or rename
  again automatically. Report the discrepancy and decide separately whether
  to repair links/assets or request a repository rollback. A rollback of
  repository settings does not restore local data or undo an install.

## 8. Alpha release note (draft)

The project is now **nxa**. This is a breaking rename with no compatibility
shims: commands are `nxa-tui`, `nxa-server`, `nxa-headless`, and `nxa-config`;
configuration lives under `~/.config/nxa/`; environment overrides use `NXA_*`;
the desktop bundle is `nxa.app` with the `nxa://` URL scheme; and release
archives use `nxa-<version>-<target>`. Existing private data is not moved
automatically: copy the configuration, credentials, plugin catalog, and
session stores to the corresponding `nxa` paths while both versions are
stopped, after making a private backup. The macOS TUI and desktop stores keep
separate destinations (`.../nxa/sessions` and `.../nxa/desktop/sessions`).
Old benchmark evidence, released archives, and dependency names are unchanged.
Container state written by the previous name is not migrated; reconcile it
with the previous release before starting the renamed workload code.

## 9. Local validation record (2026-12-01)

Executed on macOS arm64 (Darwin 25.3.0) with the pinned toolchain:

| Command | Result |
| --- | --- |
| `cargo metadata --locked --offline --no-deps` | 15 `nxa-*` workspace packages resolve |
| `cargo check --workspace --all-targets --locked --offline` | passed |
| `cargo fmt --all --check` | passed |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | passed |
| `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --locked --offline` | passed |
| per-package `cargo nextest run` | core 496, validation 205, permissions 4, context 29, fakes 162, session 45, runtime 424, tools 95, openai 113, container 85, headless 123, tui 597, server 232, integration 156; all passed |
| `node --test crates/nxa-server/tests/web_*.mjs` | 157 passed |
| `node --test plugins/tests/*.test.mjs plugins/mcp-bridge/test/*.test.mjs` | 20 passed |
| `python3 scripts/test-release.py` | 9 passed |
| `PATH="$PWD/target/debug:$PATH" python3 scripts/test-config.py` | 18 passed |
| `python3 -B -m unittest discover -s tools/benchmarks -p 'test_*.py'` | 137 passed |
| `python3 -B -m unittest discover -s tools/perf -p 'test_*.py'` | 282 passed, 1 skipped |
| `python3 scripts/package-release.py --offline --output-dir /tmp/nxa-dist` | produced `nxa-0.3.1-alpha-aarch64-apple-darwin.tar.gz` (5,828,297 bytes) and matching `.sha256`; checksum verified |
| Extracted archive smoke | `nxa-tui`, `nxa-server`, `nxa-headless`, and `nxa-config` launch; `install.py` installed all four commands |

Notes:

- The full-workspace nextest list can pause for minutes while macOS performs
  first-execution security scans on freshly built test binaries. Per-package
  runs passed, and a second run of the affected tests passed without changes.
- Three `nxa-container` transport tests with 2-5 second deadlines failed only
  while parallel first-run scans were in progress; the same package passed with
  `-j 1`.
- One pre-existing TUI layout assertion assumed the former 91-cell banner. Its
  fallback sizes were reduced below the current 44-cell width so the test still
  exercises the intended branch.
- Swift typecheck is blocked on this host by a duplicate `SwiftBridging` module
  in the local Command Line Tools; this predates the rename. The macOS DMG,
  signing, and `nxa://` link checks were therefore not run locally.
- The README terminal and Web captures were regenerated with the renamed UI.
  `demo.tape` was left at the operator's previous working-tree version.
- Not performed here: GitHub repository rename and `origin` update, private
  data migration while the previous app processes were still running, and the
  local checkout directory rename.

Related: [Engineering guidelines](../../AGENTS.md),
[Development tests](../testing.md), [Quickstart](../../QUICKSTART.md),
[Configuration contract](../contracts/05-configuration.md).
