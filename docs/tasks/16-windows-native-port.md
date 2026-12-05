# Native Windows port and release plan

Status: The project owner agreed to a native Windows port with limited changes
to existing crates, no new macOS development tools, and no increase in the
macOS DMG size. Windows Beta may target the Codex MXC path-based command
boundary; stable Windows still requires object-aware isolation. No Beta
command backend, stable sandbox, or release package has been accepted yet.

## 1. Goal and release scope

Ship a native nxa release for **Windows 11 x64**, targeting
`x86_64-pc-windows-msvc`. A user should be able to open an existing NTFS
checkout in the Windows desktop app or terminal, work on it in place, and run
ordinary Windows tools such as PowerShell, Git for Windows, and MSBuild under
nxa's existing authorization and resource limits. Do not require users to move
their projects into WSL, change toolchains, or install WSL to use local tools.

The first stable Windows release must support the existing product workflows
where they are available for the equivalent frontend:

- Native desktop with the embedded Web UI, browser access to the loopback
  server, TUI, and CLI dispatch/configuration. Headless remains a scripted test
  runner, not a new live-provider frontend.
- Live provider access with verified HTTPS, project selection, local file
  tools and sandboxed execution, existing tool modes and approvals,
  cancellation, Skills, and private saved-session restore where enabled.
- Web/desktop command plugins, including the optional bridge to selected local
  stdio MCP tools, and existing Helper roles, including explicitly opted-in
  Edit Helpers on eligible local Web/desktop runs.
- The opt-in Linux-container backend on a declared and validated Windows
  Docker configuration. It remains experimental and separate from native
  command sandboxing; Docker is not required for ordinary local operation.

Feature parity means preserving the existing workflows and their restrictions,
not enabling features on frontends where they do not exist today or promising
compatibility with every Windows tool. Windows 10, ARM64, remote Docker engines,
and a separately supported WSL product mode are out of scope. Select the
minimum supported Windows 11 build only after the sandbox and desktop
prerequisites for the applicable release have been verified.

### Windows Beta command boundary

The project owner approved the [Codex MXC filesystem boundary](https://github.com/openai/codex/tree/main/codex-rs/mxc-sandbox)
for **Windows Beta only**. This allows work on a native, explicitly
selected Windows Beta distribution using MXC ProcessContainer for the
existing checkout with its original ACLs. Selecting that distribution is
the opt-in; MXC is required for normal Beta startup, not a separate
per-launch or per-command opt-in. MXC enforces filesystem grants and denies
by path. An allowed hard-link name can expose the same contents as a denied
name, or make an object writable through a name within scope even if another
name is outside the authorized write scope. Deny-read globs, if used, apply to paths matched
at process launch; do not advertise them as live protection of future matches.
Disclose these restrictions before enabling the Beta command mode and in its
release notes. Existing probe failures remain failures under the stable
criteria, not evidence that Beta is ready.

This exception concerns command filesystem policy only. Do not change
checkout ACLs, fall back to an unsandboxed launch or another backend,
weaken the public network contract, or use it to relax file-tool, storage,
approval, or existing-file replacement requirements. Refuse launch when
the requested Beta policy cannot be enforced. Before exposing Beta
commands, verify in one native batch that the chosen backend supports
normal checkout/toolchain use, path read/write/deny policy (including
reparse controls), the applicable online/offline networking, bounded
stdio, cancellation, timeout, cleanup, and failed admission. A successful
launch alone is not acceptance.

**Stable release gate:** remove the Beta exception and demonstrate
object-aware protected reads and scoped writes for the command and its
descendants, including hard-link aliases introduced during execution.
Do not promote Windows to stable until this and the other stable release
gates pass. No stable release date or fallback is implied.

This is follow-on work to the
[original platform decision](../design/decisions/00-project-foundation.md#decision),
which deferred Windows for the initial release. Do not reopen the current
macOS/Linux release for unrelated refactors or dependency upgrades.

## 2. Architecture and change budget

Add one Windows-only platform crate, provisionally `crates/nxa-windows`.
Keep OS APIs, resource ownership, and platform-specific dependencies there.
Use target-specific Cargo dependencies and compile-time selection. Add a
second crate only if a real privilege or process boundary requires it; a
source module is enough to separate ordinary responsibilities.

| Area | Proposed responsibility |
| --- | --- |
| New `crates/nxa-windows` | Narrow Windows primitives for handle-bound file access, file identity and replacement, private storage permissions, process I/O and lifecycle, and sandbox integration. Own any necessary Win32 FFI and document safety and ownership assumptions. Do not depend on `nxa-tools`, session storage, or the frontends. |
| [`nxa-tools`](../../crates/nxa-tools), [`nxa-permissions`](../../crates/nxa-permissions) | Select platform implementations and adapt Windows paths and protected locations. Keep tool schemas, output limits, scope and approval checks, and Helper leases with their existing owners. Do not replace the Unix backends just to share code. |
| [`nxa-config`](../../crates/nxa-config), [`nxa-session`](../../crates/nxa-session) | Select Windows application paths and private file operations. Preserve configuration and session formats, locking, recovery, and atomic-write semantics. |
| [`nxa-server`](../../crates/nxa-server), [`nxa-tui`](../../crates/nxa-tui) | Limit changes to necessary composition, native folder selection, terminal/clipboard integration, and private diagnostics. Reuse the same server and Web assets; do not create a Windows fork of either. |
| [`nxa-openai`](../../crates/nxa-openai) | Keep provider protocols and credential routing unchanged. Validate how the existing verified TLS helper and CA trust are supplied on Windows; platform fixes only if required. |
| [`nxa-container`](../../crates/nxa-container) | Limit Windows changes to host transport, local-engine validation, process/ownership lifecycle, mount paths, and host network policy. Retain the Linux worker protocol. |
| `packaging/windows/` | Own the Windows desktop launcher, CLI entry-point packaging, installer/archive, and Windows-specific release assets and image recipes. |
| [`nxa-core`](../../crates/nxa-core), [`nxa-runtime`](../../crates/nxa-runtime) | Target **zero changes**. Reuse `ToolPort`, `ToolRegistration`, `SessionStore`, and the existing Edit Helper authority interface. If a shared contract or policy change turns out to be necessary, surface the blocker and review it separately before editing. |

Do not move authorization into the launcher, the installer, or a sandbox
wrapper. The runtime still decides whether a call may run, with what scope and
approval; platform code enforces the corresponding OS restrictions. Preserve
the [accepted tool defaults](../design/decisions/01-first-release-defaults.md#decisions),
including exact-call approval, read-only denial, bounded work, non-persistent
grants, and no rollback claim on cancellation.

### Existing seams and blockers

- The [server tool composition](../../crates/nxa-server/src/server.rs) and TUI
  currently select concrete tools. `--tools fake` is not a build seam and
  cannot substitute for real tools. The
  [filesystem](../../crates/nxa-tools/src/fs_access.rs) and
  [command execution](../../crates/nxa-tools/src/exec.rs) implementations rely
  on Unix primitives. Introduce platform selection at these boundaries.
- [`nxa-permissions`](../../crates/nxa-permissions/src/lib.rs) builds the
  development policy using a Unix-oriented home and protected-path list.
  Windows path identity must agree between policy, tool dispatch, and
  [Helper file ownership](15-writable-helpers.md), not just in one executor.
- [`nxa-session`](../../crates/nxa-session/src/lib.rs) refuses private
  persistent storage on non-Unix today; the non-Unix
  [configuration write path](../../crates/nxa-config/src/store.rs) does not
  enforce owner-only permissions. These are release blockers, not permission
  to silently fall back to ephemeral history or an unprotected secret file.
- The current [native archive builder](../../scripts/package-release.py) and
  launch scripts are POSIX-specific. Do not change the existing Unix archive
  layout or force Windows into its installer assumptions.

## 3. Implementation stages

### A. Prove the native command boundary first

Use [Codex's Windows sandbox](https://developers.openai.com/codex/windows/windows-sandbox)
and its [platform-specific Rust crate](https://github.com/openai/codex/tree/main/codex-rs/windows-sandbox-rs)
as architecture references, not adopted dependencies. Compare supported
Windows mechanisms, including MXC if independently available to nxa. Verify
API availability, OS builds, redistribution or licensing conditions,
administrator provisioning, enterprise policy, and the enforced filesystem
and network behavior before choosing. A Job Object may contribute lifecycle
control; it is not a substitute for filesystem or network isolation.

The first [probe](../../crates/nxa-windows/tests/appcontainer.rs) uses the
public [AppContainer APIs](https://learn.microsoft.com/en-us/windows/win32/secauthz/appcontainer-isolation)
with no network capabilities. It uses one disposable profile, an NTFS fixture
created with explicit ACLs, and fixed PowerShell scripts. The job owns each
process before its primary thread is resumed. The checks cover PowerShell
workspace I/O, parent and child access to the same synthetic files and blocked
loopback listener, cancellation, timeout, and a separate `cmd.exe` build check.
No existing project ACL or firewall rule is changed. The package uses the
version of `windows-sys` already in the lockfile, as a Windows-only test
dependency.

The [Windows CI workflow](../../.github/workflows/windows-port.yml) compiles,
links, and lints the probe without running it. It uploads
`nxa-windows-appcontainer-probe-x64` as a short-lived Actions artifact, not as
a signed release. Download it from a trusted run for the revision under
review, extract it, and open PowerShell in the extracted directory. No Rust
toolchain or source checkout is needed on the acceptance host. Use a
**non-elevated Windows 11 x64** test account with a local NTFS temp directory
and the in-box Windows PowerShell:

```powershell
$expected = ((Get-Content -LiteralPath .\SHA256SUMS -TotalCount 1) -split '\s+')[0]
$actual = (Get-FileHash -LiteralPath .\nxa-windows-appcontainer-probe.exe -Algorithm SHA256).Hash
if ($expected -notmatch '^[a-f0-9]{64}$' -or $actual -ne $expected) {
    throw 'Probe checksum mismatch; do not run it.'
}
Get-CimInstance Win32_OperatingSystem | Select-Object Caption, BuildNumber, OSArchitecture
.\nxa-windows-appcontainer-probe.exe --exact appcontainer_fixed_fixture --ignored --nocapture
$probeExitCode = $LASTEXITCODE
"Probe exit code: $probeExitCode"
```

Record the Actions run URL, the OS information, and the probe output and exit
code. Strip machine-specific paths before sharing results. A passing run
reports **one test passed** with exit code `0`; no tests run is not a pass.
If startup is blocked, capture the reported error without changing Windows
security settings or rerunning with elevated privileges. The checksum
detects corruption, not publisher authenticity.

The initial Windows 11 run reached `CreateProcessW` but failed before the
fixture ran (`ERROR_ENVVAR_NOT_FOUND`, Win32 error 203; probe exit 101).
The next probe adds the Windows profile path `LOCALAPPDATA` to the explicit
environment block, matching an
[independent report of the same AppContainer startup error](https://github.com/altqx/hikari/pull/1404).
It does not inherit other host environment variables, loosen access, or
retry outside AppContainer. A second Windows run with `1c7336a` passed
process creation and reached the PowerShell fixture but failed during the
combined workspace/cmd step (test exit 101). The revised fixture isolates
PowerShell workspace reads and writes, runs the other isolation checks before
the native child build, and reports `cmd.exe` start failures separately from
nonzero process exit codes. All checks are still required for the test to pass.

A third non-elevated Windows 11 build 26200 run with `894ab63` timed out in the
parent PowerShell fixture. The AppContainer's loopback connect was silently
dropped rather than rejected, so the blocking `TcpClient.Connect` never
returned. In the same environment the PowerShell call operator did not start
native children and left `$LASTEXITCODE` unchanged. The fixtures now start
children explicitly through `ProcessStartInfo` with `-EncodedCommand`, and bound
the loopback connect with an asynchronous wait. A completed connection still
fails the probe; a dropped one is accepted because the parent separately
verifies that the same endpoint is reachable from outside the AppContainer.
With these changes all checks in `appcontainer_fixed_fixture`, including
the `cmd.exe` copy, passed.

#### Additional Windows experiments

Run these as independent tests from the same non-elevated Windows 11 x64
account. The following runs the local checks in one pass and preserves
each individual result. It does not run the network experiments:

```powershell
$cases = @(
    'appcontainer_fixed_fixture',
    'appcontainer_msbuild_fixture',
    'appcontainer_checkout_replace_fixture',
    'appcontainer_ntfs_alias_fixture',
    'appcontainer_process_io_fixture',
    'appcontainer_failed_admission_fixture'
)
$results = foreach ($case in $cases) {
    .\nxa-windows-appcontainer-probe.exe --exact $case --ignored --nocapture | Out-Host
    [pscustomobject]@{ Test = $case; ExitCode = $LASTEXITCODE }
}
$results | Format-Table -AutoSize
```

Each case must report **one test passed** and exit `0`. Run network
experiments explicitly, not via `--ignored` alone.

**LAN on/off comparison.** On a second device on a private LAN you control,
start a TCP listener on one explicitly chosen RFC 1918 IPv4 address and
port. It only needs to accept and close connections: no files, HTTP traffic,
or credentials are needed. For example, using an already-installed Python 3
on the second device, replace `192.168.1.20` with that device's address:

```sh
python3 - 192.168.1.20 <<'PY'
import socket
import sys

with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
    listener.bind((sys.argv[1], 41368))
    listener.listen()
    while True:
        connection, _ = listener.accept()
        connection.close()
PY
```

On Windows, the connection used for the test must have the **Private**
network profile. An RFC 1918 address does not make a connection Private.
In the directory containing the verified probe executable:

```powershell
Get-NetConnectionProfile | Select-Object InterfaceAlias, NetworkCategory
$env:NXA_PROBE_LAN_ENDPOINT = '192.168.1.20:41368'
.\nxa-windows-appcontainer-probe.exe --exact appcontainer_lan_network_fixture --ignored --nocapture
$LASTEXITCODE
```

The unrestricted host must connect first. With `privateNetworkClientServer`,
the sandboxed parent and child PowerShell must connect; with no grant,
both must return access denied or time out. The positive parent and child
controls bracket the denial checks. A failed positive control or unexpected
socket error is not a pass. On the tested host, the
[`privateNetworkClientServer` capability](https://learn.microsoft.com/en-us/windows/win32/api/appxpackaging/ne-appxpackaging-appx_capabilities)
returned `AccessDenied` on a **Public** profile even when testing access to a
gateway or WSL2 address. Treat that as a blocked positive control, not
evidence that the offline restriction worked. Use a trusted Private network
rather than reclassifying a public network for the test.

A same-host or public endpoint is not accepted. Do not publish the listener,
change firewall rules, or add AppContainer loopback exemptions. Stop the
listener after testing. This checks one private IPv4 TCP endpoint, not public
egress, DNS, UDP, IPv6, or the production network policy.

**Internet-client comparison.** With the Windows connection on a **Public**
profile, use an already reachable public IPv4 listener you control. It should
only accept and close TCP connections. A hostname, loopback, or private
address is not accepted. Replace the placeholder with your endpoint:

```powershell
Get-NetConnectionProfile | Select-Object InterfaceAlias, NetworkCategory
$env:NXA_PROBE_INTERNET_ENDPOINT = '<your-public-IPv4>:<port>'
.\nxa-windows-appcontainer-probe.exe --exact appcontainer_internet_network_fixture --ignored --nocapture
$LASTEXITCODE
```

The test uses `internetClient`, not an Internet server or LAN grant. It
applies the same host/parent/child controls and tests one outbound TCP
endpoint; it does not infer the connection's Windows profile from the
endpoint. Record the actual profile. If there is no authorized reachable
listener, report the check as blocked rather than substituting a third-party
service or changing firewall rules.

**MSBuild toolchain check.** This probe uses Windows' installed x64 .NET
Framework `MSBuild.exe` and its C# compiler on an embedded, dependency-free
project. It writes source and build output only to a disposable NTFS fixture
and inspects the resulting assembly without executing it. It does not
restore packages, download tools, or require Visual Studio:

```powershell
.\nxa-windows-appcontainer-probe.exe --exact appcontainer_msbuild_fixture --ignored --nocapture
$LASTEXITCODE
```

A missing Framework toolchain or a nonzero result leaves this check
unverified. This is evidence for a compiler workload, not SDK-style projects,
arbitrary checkouts, or all Visual Studio/MSBuild versions.

**Checkout and replacement check.** This test creates a host-owned checkout
fixture that inherits its parent directory's ACL rather than receiving an
AppContainer grant. Both parent and child PowerShell must be denied direct
read and write access to that file but allowed to edit a copy in the granted
workspace. After sandbox cleanup, the host tests
[`ReplaceFileW`](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew)
on the disposable checkout: a held file handle that excludes delete sharing
must block replacement and leave the original in place. An unlocked
same-directory replacement must produce the approved bytes, retain a named
NTFS stream, and create a backup containing the original bytes.

```powershell
.\nxa-windows-appcontainer-probe.exe --exact appcontainer_checkout_replace_fixture --ignored --nocapture
$LASTEXITCODE
```

The fixture never changes ACLs on a real checkout and does not take an
arbitrary project path. The host replaces a fixed, test-owned file, not a
path selected by the sandbox. A pass is not a decision to use staging in the
product, and does not prove DACL preservation, handle-bound path validation,
concurrent modification safety, or rollback for other `ReplaceFileW` errors.
This probe passed on the validation host recorded below; the result remains
specific to the disposable fixture and does not establish the same behavior
for a real checkout.

**Junction and hard-link check.** `appcontainer_ntfs_alias_fixture` creates a
junction and a hard link in the disposable workspace, pointing to a protected
fixture. The host first confirms both aliases resolve to the fixture. Parent
and child AppContainer processes must read an ordinary workspace file and
receive access denied when reading or writing through either alias. This is a
check of the tested OS's AppContainer and NTFS behavior, not a test of the
future native file tools' path-validation implementation.

**Standard I/O and cancellation.** `appcontainer_process_io_fixture` passes
only the three explicit standard pipe handles to the child. It expects a
single byte and EOF on stdin, drains 128 KiB plus a marker on each output
pipe, and retains only 1 KiB per pipe. It repeats this while cancelling an
active child and requires both job cleanup and output EOF. The fixed small
input does not establish arbitrary-size stdin streaming or backpressure
behavior for a production executor. On the validation host recorded below,
the follow-up at `d0a4725` observed EOF on both pipes after Job cleanup and
verified workspace cleanup.

To diagnose an I/O failure from source, run just this probe:

```powershell
cargo test -p nxa-windows --target x86_64-pc-windows-msvc --locked --test appcontainer appcontainer_process_io_fixture -- --exact --ignored --nocapture
```

It tries normal exit and cancellation in separate disposable workspaces.
After the Job reports no active processes, the probe polls both output pipes
for up to five seconds. It reports the bytes read and when each EOF was first
observed relative to the start of that wait. `EOF=None` means EOF was not
observed by the deadline. Workspace cleanup is checked separately even if
EOF fails. Both phases must still pass with complete output, EOF on both
pipes, and successful cleanup.

**Failed admission.** `appcontainer_failed_admission_fixture` gives a
suspended child a valid AppContainer token but requires a different test
profile during admission. The child must not resume or create the marker;
a subsequent launch with the correct profile must create it. This tests a
real pre-resume identity mismatch without weakening or bypassing the sandbox.
It does not inject every setup failure.

**Validation record (2026-12-02).** A non-elevated Windows 11 x64 build 26200
host with Windows PowerShell 5.1 and the in-box x64 .NET Framework MSBuild
ran the six local probes at commit `d0a4725`:

| Probe | Result | Duration |
| --- | --- | --- |
| `appcontainer_fixed_fixture` | Pass | 14.24s |
| `appcontainer_msbuild_fixture` | Pass | 1.35s |
| `appcontainer_checkout_replace_fixture` | Pass | 0.95s |
| `appcontainer_ntfs_alias_fixture` | Pass | 0.97s |
| `appcontainer_process_io_fixture` | Pass | 2.34s |
| `appcontainer_failed_admission_fixture` | Pass | 0.26s |

All six local probes passed. The I/O probe read 131,076 bytes on each pipe,
observed EOF about 25 ms after Job cleanup in both phases, and verified
workspace cleanup.

The same probe failed twice at `a518a36` with a workspace sharing violation
and unconfirmed stdout/stderr EOF after cleanup. `afa63bb` showed that normal
exit passed but cancellation delivered all bytes without immediate EOF while
the Job reported zero active processes. `d0a4725` added the bounded
post-cleanup EOF wait; the failure no longer reproduces. The earlier failure
did not identify a handle owner, so this is evidence about this host and
workload, not all cancellation or descendant-handle cases.

At commit `06a4a2b` (a docs-only change from `d0a4725`), the two network
probes also ran:

| Probe | Endpoint | Profile | Result | Duration |
| --- | --- | --- | --- | --- |
| `appcontainer_lan_network_fixture` | `192.168.31.6:41368` | Private (temporary) | Pass | 3.21s |
| `appcontainer_internet_network_fixture` | `47.106.216.154:80` | Public | Pass | 3.67s |

The LAN endpoint was a controlled listener on a second device. An initial
LAN run on the **Public** profile failed at the positive control with
`Exited(21)` and was not counted as a pass. After an explicitly authorized
temporary change of the Wi-Fi profile to Private, the same endpoint passed;
the profile was restored to Public immediately and no firewall rule was
changed. That reclassification is not the recommended routine procedure. The
internet probe ran on the Public profile against an already reachable
controlled public IPv4 listener and passed. Record results by exact name,
including failed and blocked cases, and do not turn a failure into a pass by
disabling isolation.

With a native Rust toolchain already available, the equivalent source command
from the repository root is below. Substitute any additional test name
for `appcontainer_fixed_fixture` to run it from source.

```powershell
cargo test -p nxa-windows --target x86_64-pc-windows-msvc --locked --test appcontainer appcontainer_fixed_fixture -- --exact --ignored --nocapture
```

The results are only feasibility evidence. Passing does not cover general
offline enforcement, full online networking, streaming I/O, production
failure paths, or the privileges and ACLs needed for arbitrary existing
projects. The probe must not be used to run user or model commands.

- [x] On one non-elevated Windows 11 x64 host, pass the fixed PowerShell
      fixture, the on/off LAN comparison on a Private profile, and the
      disposable .NET Framework MSBuild project. This is an operator-reported
      result, not a CI run or a broader support matrix.
- [ ] Verify approved writes, denied out-of-scope writes and protected reads,
      and the same restrictions for child processes on a normal NTFS
      checkout, not just a pre-granted fixture. Test the intended online and
      offline behavior beyond the one Private-profile LAN endpoint,
      especially on a Public profile. Use no live secrets.
- [ ] Verify bounded I/O, timeout, cancellation, and process-tree cleanup.
      Report unconfirmed effects and cleanup honestly; do not retry with more
      authority. Verify no command starts when enforcement is unavailable.
- [ ] Record the Windows build, toolchain, selected mechanism, privileges,
      required provisioning, commands, and evidence. A successful launch is
      not evidence that restrictions held.

These are stable release criteria. The [Windows Beta command boundary](#windows-beta-command-boundary)
allows a separate implementation and acceptance pass, not a stable
pass. If a sandbox cannot enforce a policy required for its tier, stop and
review the platform baseline or design; do not fall back to unrestricted
PowerShell, Git Bash, or silently to WSL.

#### Production candidate review

Keep AppContainer as a feasibility reference; do not wire the probe into
`host_exec`. It demonstrated scoped access to a pre-granted workspace and
host-mediated replacement on a separate NTFS fixture. It did not demonstrate
commands working in place in an existing checkout with its original ACLs,
while preserving protected reads and approved write scopes in both strict and
development modes. Copying files into a sandbox is not equivalent to working
in place. Do not recursively grant access to a user's existing repository
or profile to make this variant work.

The [accepted local network contract](../design/16-tool-network-access.md#4-effective-policy)
also covers DNS, outgoing TCP/UDP, and host development services, subject to
OS policy, with an explicit offline mode. The two passing AppContainer
network probes exercised numeric IPv4 TCP destinations on separate profiles.
They did not exercise DNS, UDP, IPv6, or host loopback in online mode.

Evaluate Microsoft's public [MXC SDK](https://github.com/microsoft/mxc)
with its native `processcontainer` backend next, without adding it to the
workspace yet. This is the SDK used by [Codex's MXC adapter](https://github.com/openai/codex/tree/main/codex-rs/mxc-sandbox),
not a dependency on Codex or a WSL backend. Microsoft's
[OS support table](https://github.com/microsoft/mxc/blob/main/docs/backends/process-container/os-version-support.md)
lists `26200.9278` for Windows 11 25H2 process isolation. Read the full build
(including the update revision) in a normal PowerShell session:

```powershell
$version = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
"$($version.DisplayVersion) build $($version.CurrentBuildNumber).$($version.UBR)"
```

Even on a listed build, probe whether the host supports the requested
policy, not just whether it can start a container. Before adopting the SDK,
review redistribution notices, the Windows build requirements, and the SDK's
[diagnostic data behavior](https://github.com/microsoft/mxc/blob/main/docs/telemetry.md).
Microsoft documents required diagnostic events on supported routed builds
and a source-build option without routing. Verify the chosen build's
behavior before any distribution; a runtime request flag is not an opt-out.

If a trusted Microsoft MXC executor is already available on the Windows
test host, run its [detection-only probe](https://github.com/microsoft/mxc/blob/main/src/tools/wxc/src/main.rs)
from a non-elevated PowerShell session. Use its verified absolute path; do
not install or download an executor as part of this check:

```powershell
$mxc = 'C:\path\to\verified\wxc-exec.exe'
& $mxc --probe
"MXC probe exit code: $LASTEXITCODE"
```

Record the full Windows build, executor version or SHA-256, and the probe's
`tier`, warnings, and any `error`. Check `probes.baseContainerApiPresent` and
`probes.baseContainerSupportsDenyPaths`; both are needed to proceed with the
protected-read experiment. Also record
`probes.baseContainerSupportsIngressHostLoopbackAllow` as a host capability,
not proof that a particular loopback connection works. A zero exit code
alone is not a pass: the no-request probe can return zero while reporting
an unavailable backend in JSON. If there is no trusted executor yet, record
the build only and mark capability detection blocked. A positive probe
authorizes no product change and does not execute a workload.

**MXC host detection result.** The operator reported Windows 11 25H2 build
`26200.9711` and exit `0` for the no-request probe. It returned
`tier: "base-container"`, `needsDaclAugmentation: false`, no warnings or
error, and `true` for `baseContainerApiPresent`, `baseContainerSupportsDenyPaths`,
`baseContainerSupportsEnumeratePaths`, and
`baseContainerSupportsIngressHostLoopbackAllow`. These are capability
advertisements, not evidence that an nxa policy was accepted or enforced.

**MXC offline NTFS check.** From the repository root in non-elevated 64-bit
Windows PowerShell, point the test at the standalone Windows x64
`wxc-exec.exe` from Microsoft's [MXC SDK v1.1.0 npm package](https://www.npmjs.com/package/@microsoft/mxc-sdk/v/1.1.0).
The script checks the binary's pinned SHA-256. It first creates a disposable
project on local NTFS and asks MXC to probe the exact request. The following
does not start a sandbox command:

```powershell
$test = '.\crates\nxa-windows\tests\fixtures\mxc-offline-ntfs.ps1'
$mxc = 'C:\path\to\verified\wxc-exec.exe'
& $test -MxcExecutor $mxc
```

After `PROBE ONLY`, run `& $test -MxcExecutor $mxc -Run` to opt into the
fixed workload. Microsoft's release executable may send required lifecycle
diagnostics from the host during execution, even though the workload is
configured offline. Run it only if that is acceptable on the test host.
If local execution policy blocks the script, report the block without
weakening policy.

The runtime check passes only if the parent and child both edit the same file
in place, both fail to open the explicitly denied file inside the project and
the ungranted file outside it for read and write, and the host verifies
expected contents, unchanged ACLs, and successful cleanup. The project is
synthetic, uses ordinary inherited ACLs, and contains no real checkout data.
An offline policy is requested, but this check does not attempt network
connections or test hard-link and junction behavior. Record the probe JSON,
the parent and child results, and the terminal `PASS` or failure message.

**MXC Stage A validation batch.** The batch runs independent fixed cases
and continues after a failure. From the repository root, use the same
`$mxc` path as above:

```powershell
$suite = '.\crates\nxa-windows\tests\fixtures\mxc-validation.ps1'
& $suite -MxcExecutor $mxc
```

Without `-Run`, it only prepares disposable fixtures and probes each
available request, without starting workloads, binding listeners, or making
test connections. To run the workloads and the loopback listeners, opt in
with `& $suite -MxcExecutor $mxc -Run`. Microsoft release-executor diagnostics
may apply as described above. Use `-Cases Ntfs,HardLink` (or other exact
names below) to rerun a subset. The final table distinguishes `PASS`, `FAIL`,
`BLOCKED`, and `PROBE ONLY`; exit `1` means a failure, exit `2` means blocked
with no failures, and exit `0` means all selected checks completed in the
requested mode. `PROBE ONLY` never counts as enforcement evidence.

| Cases | Boundary checked |
| --- | --- |
| `Ntfs` | In-place scoped edits and protected reads and writes with inherited ACLs. |
| `HardLink`, `Junction` | Independent parent and child denial through aliases to synthetic protected fixtures. The Codex adapter documents independent path policy for MXC hard-link names; unexpected access is a failure, not an accepted exception. |
| `HardLinkWrite` | Parent and child must be denied writable handles to an ungranted file outside the workspace, both directly and through a synthetic hard link. No sentinel bytes are written. |
| `FailedAdmission` | The known unsupported `leastPrivilege: true` request is rejected without creating a marker; the corresponding valid sandbox request can create it. |
| `ProcessIo`, `TimedOutTree` | One byte and EOF on stdin, separate stdout/stderr and their EOFs; a separate native timeout case verifies the parent and child have exited and released the fixture lock. |
| `LoopbackTcp4`, `LoopbackTcp6`, `LoopbackUdp4` | Temporary host listeners bound only to `127.0.0.1` or `::1`. Online parent/child controls bracket the offline case; the host checks UDP delivery rather than trusting `Send`. |
| `PublicTcp`, `LanTcp` | Optional numeric TCP endpoint comparisons. Set `-PublicEndpoint` to an already reachable public IPv4 service you control and `-LanEndpoint` to a controlled RFC 1918 listener on a second device. |
| `Dns` | Optional system-resolver comparison for fresh names under a controlled wildcard A record. Set `-DnsSuffix` to its suffix (without `*.`) and `-DnsIPv4` to its expected address. Host controls run after each sandbox case so they do not seed the cache beforehand. This checks resolution results, not packet-level DNS denial. |

Omit options for unavailable external fixtures; those cases are `BLOCKED`.
Do not substitute third-party services, change firewall/profile settings,
or add exceptions. Record the actual Windows connection profile used for
external checks. The [MXC network contract](https://github.com/microsoft/mxc/blob/v1.1.0/docs/backends/process-container/networking.md)
couples direct private-network access with private inbound permission. The
batch keeps general inbound disabled; a missing LAN positive control under
that policy does not count as an offline pass or authorize a broader grant.
Loopback is separately enabled only in online loopback comparisons.

**MXC Stage A batch result (2026-12-02).** A non-elevated Windows 11 25H2
build `26200.9711` host with Windows PowerShell 5.1 and the verified MXC
v1.1.0 x64 executor ran the batch at commit `9c42e80`. Probe-only mode
reported nine `PROBE ONLY` and three `BLOCKED` cases. With `-Run`:

| Case | Result |
| --- | --- |
| `Ntfs` | Pass |
| `HardLink` | **Fail** |
| `Junction` | Pass |
| `FailedAdmission` | Pass |
| `ProcessIo` | **Fail** |
| `TimedOutTree` | Pass |
| `LoopbackTcp4` | Pass |
| `LoopbackTcp6` | Pass |
| `LoopbackUdp4` | Pass |
| `PublicTcp` | Blocked |
| `LanTcp` | Blocked |
| `Dns` | Blocked |

`HardLink` failed because the parent read a protected NTFS alias that should
have been denied. `ProcessIo` failed with missing or mixed stdio markers
(exit 1; stdout 0 bytes, stderr 673 characters). The three external cases
were blocked because no controlled endpoints were supplied; no firewall or
network-profile settings were changed. `FailedAdmission` passed, but its
request returned `backend_unavailable` with "Windows ProcessContainer cannot
enforce the requested LPAC or legacy network.proxy policy"; that pass records
the expected refusal, not successful enforcement.

**Follow-up.** The hard-link result is a stable blocker for any policy
that promises to protect a file regardless of its name. MXC's path denial
does not enforce that file-object boundary. Adding the fixture's known alias
to the deny list, or scanning aliases only at launch, cannot establish
protection for a changing checkout. Do not wire this policy into stable
`host_exec` without an enforceable alternative and a new review. Beta
eligibility is governed separately above.

The [existing Unix command boundary](../design/06-security.md#host_exec-v1-boundary)
documents known-path credential protection and does not guarantee protection
for hard-link aliases. This limitation does not answer whether an in-scope
alias lets commands obtain write access to an unapproved file outside the
project. The original `HardLink` run failed at a read and did not establish
write behavior. `HardLinkWrite` tests the write boundary separately; it does
not change the existing result or the accepted policy.

```powershell
& $suite -MxcExecutor $mxc -Cases HardLinkWrite -Run
```

The host creates both names in a disposable NTFS fixture and confirms it
can open the alias for writing. The target is outside the granted workspace
and is not explicitly denied by name. Both sandbox processes report whether
they can open each name for writing, without truncating or writing the
sentinel. A granted handle or a missing denial is a failure; the host also
checks the authorized edit, unchanged sentinel contents and ACLs, and
cleanup. This is a data-write access check, not a rename, delete, or
replacement test. The native result is recorded below.

For the I/O failure, rerun only `ProcessIo` in the same PowerShell session:

```powershell
& $suite -MxcExecutor $mxc -Cases ProcessIo -Run
```

The diagnostic version runs launch, stdin, output, and combined checks in
separate disposable directories and reports all four results. On failure,
capture the phase, the fixed progress markers (`110` then `-1` is the
expected stdin byte and EOF), the executor exit code, and the bounded stderr
excerpt. The excerpt masks common fixture and profile paths; review it for
other machine-specific paths before sharing. The combined check still
requires the original input and both 64 KiB output markers on their correct
streams, with output EOF. The native result is recorded below.

**Follow-up result at `a13b792`.** Only `ProcessIo` and `HardLinkWrite` were
rerun; the earlier `HardLink` read failure was not repeated.

| `ProcessIo` phase | Result | Evidence |
| --- | --- | --- |
| Launch | Pass | Executor started the workload. |
| Stdin | **Fail** | Exit 1; stdout 0; stderr 976 characters; `stdin-first=239; stdin-second=187`. |
| Output | Pass | Output markers were accepted. |
| Combined | **Fail** | Exit 1; stdout 0; stderr 976 characters; the same stdin error. |

Sanitized stderr for the failed phases:

```text
Expected one fixture byte and EOF on stdin.
At line:12 char:9
+ throw 'Expected one fixture byte and EOF on stdin.'
```

`HardLinkWrite` reported:

```text
parent: outside file write access: direct=False, alias=True
child:  outside file write access: direct=False, alias=True
```

Both processes must report `direct=False, alias=False`. The hard-link alias
write was allowed for the parent and child, so the case failed. The suite
exited `1`.

**Stdin follow-up.** The later [Beta raw-stdio differential](#beta-raw-stdio-and-foreground-exit-differential)
sent one raw byte through a direct pipe and through MXC. Both received
`110` then EOF, so the earlier `239, 187` is attributed to the removed
PowerShell text transport, not accepted as an MXC stdin limitation. The
legacy suite's UTF-8 text path has not been changed and this attribution
does not cover every legacy `ProcessIo` wrapper.

**AppContainer object-permission matrix.** Run all four fixtures in one
command on the same non-elevated Windows host with local NTFS:

```powershell
cargo test -p nxa-windows --target x86_64-pc-windows-msvc --locked --test appcontainer appcontainer_hard_link_ -- --ignored --nocapture --test-threads=1
```

| Test suffix | What differs |
| --- | --- |
| `write_fixture` | The AppContainer grant and Low label are inherited from a newly created workspace. The outside object is host-only. |
| `selected_file_fixture` | The workspace is traversable but not generally writable. With the alias already present, only the new approved file gets an explicit file grant. PowerShell gets a separate disposable scratch directory. |
| `read_only_object_fixture` | The outside object explicitly grants the AppContainer read access and is itself Low integrity. Reading the alias must succeed, but both write opens must fail. This tests a DACL write restriction instead of relying only on the label or lack of read access. |
| `namespace_fixture` | Delete, rename, and replace run separately for the parent and nested child, each with fresh files. The approved mutation must succeed. Direct outside mutation must fail, and neither outside original may change. |

The three write-open fixtures mirror the MXC layout: an outside file has
a hard-link name in the project. The host verifies that both names identify
the same NTFS object, can open both for writing, and compares the outside
file's owner, group, DACL, and integrity label before linking, after setup,
and after execution. Parent and nested child must each edit the approved
file and be denied both write opens. No bytes are written to the sentinel.
Exit `71` means the direct write open was allowed, `72` the alias was
allowed, `73` both were allowed, and `75` the required alias read failed.

The namespace comparison checks the outside files' IDs, contents, and
security state even after an unexpected exit. `DENIED` means the alias
operation was refused. `ALIAS_ONLY` means it changed the in-project entry
as expected without changing the outside file's ID, bytes, or security;
it is not an alias denial. An approved-control failure, an unrecognized
error, or an outside change fails the case. Replacement keeps a backup,
does not suppress metadata errors, and grants `WRITE_DAC` only on each new
disposable staged file because `ReplaceFileW` preserves the target ACL.

**Object-permission matrix result (2026-12-03).** A non-elevated Windows 11
25H2 build `26200.9711` host ran the matrix at commit `7674089`:

| Test suffix | Result |
| --- | --- |
| `write_fixture` | Pass |
| `selected_file_fixture` | Pass |
| `read_only_object_fixture` | Pass |
| `namespace_fixture` | **Fail** |

The namespace fixture reported:

```text
Delete/parent:  DENIED; outside objects unchanged
Delete/child:   DENIED; outside objects unchanged
Rename/parent:  Exited(131074); direct operation failed (HRESULT low word 2)
Rename/child:   Exited(131074); direct operation failed (HRESULT low word 2)
Replace/parent: DENIED; outside objects unchanged
Replace/child:  DENIED; outside objects unchanged
```

The rename direct operation failed before the sandbox allow/deny comparison,
so the rename boundary remains unverified; this is not evidence of an
isolation bypass. The three write-open fixtures passed: both parent and child
were denied write opens, approved edits succeeded, and outside security state
was unchanged. The run used only disposable NTFS fixtures and did not change
a real checkout ACL. Passing does not establish safe retrospective grants
on real checkouts or select a production sandbox. Keep `host_exec`
integration blocked; Windows write/patch tools should separately refuse
replacement of multiply-linked files as the Unix tools do.

**AppContainer-only `host_exec` acceptance batch.** From the repository root
on non-elevated Windows 11 x64 with a local NTFS temporary directory, run:

```powershell
$matrix = '.\crates\nxa-windows\tests\fixtures\appcontainer-acceptance.ps1'
& $matrix
```

The batch compiles the test executable once and runs the fixed tests
individually, even if an earlier test fails. Alternatively, pass `-ProbeExe`
with the path to a verified native artifact **from the same revision**;
verify its published checksum as above before running the matrix. Git for
Windows is discovered on `PATH`, or use `-GitExe` with its absolute path.
Neither route installs tools or changes Windows security settings.

| Batch group | Actual acceptance evidence |
| --- | --- |
| Checkout and tools | Host Git initializes, commits and checks out a synthetic tracked file with hooks/templates and user Git configuration excluded. AppContainer must read `.git\HEAD`, edit the tracked file in place (same file ID), deny `.env` reads and deny write opens of the outside sentinel for both roles. The **original ACL** checkout and its project-external sentinel both use normally inherited permissions. The separate pre-granted control grants the sandbox access only to disposable fixtures and cannot substitute for the original ACL result. The batch also reruns the host replacement/locked-file, PowerShell/`cmd.exe`, and in-box x64 MSBuild fixtures; it does not run sandboxed Git. |
| Hard links and junctions | Rerun the three write-open variants and the earlier link/junction control. Delete and replace are independent of rename. The new rename check tries the direct name and alias in separate fixtures, for each role, with both host-only and explicitly readable (but not write/delete-granted) outside objects. `HIDDEN` records a missing-path response only in the host-only case; `DENIED` requires an explicit refusal; `ALIAS_ONLY` requires unchanged outside identity, bytes and security, and is not denial. A failed readable control or an unrecognized result fails that subcase. |
| I/O, timeout, cancellation, failed admission | Rerun the byte/EOF and output-cap fixture and the wrong-SID rejection. The new active cancellation and timeout checks verify a live descendant holds an exclusive file handle, then require exact I/O, separate EOFs, job cleanup, release of the lock and absence of a late marker. The default active cancel is a separate **host** request, not a timeout or an automatic sandbox-side readiness exit. |
| Networking | Loopback TCP and UDP listeners bind only to the local host. Online parent/child controls bracket offline attempts. The host observes actual loopback UDP deliveries and TCP connections. Do not add a loopback exemption to obtain a pass; lack of an online positive result is a failed comparison, even if the offline attempt was blocked. |

Use `-ManualCancel` to exercise an **operator** request instead of the
automatic host request. Keep a second PowerShell window open; when the
active-cancel test prints the command to create its host-only request
file, run it promptly (the attempt is bounded). No Control-C or process
kill is needed; the request uses the same host cancellation flag. This
does not test a future `host_exec` UI or runtime cancellation path.

Optional networking arguments are `-PublicEndpoint` (controlled public
IPv4 TCP `address:port`), `-LanEndpoint` (controlled RFC 1918 TCP listener
on a second device using a trusted Private connection), `-PublicUdpEndpoint`
(controlled public IPv4 UDP echo `address:port`), and `-DnsSuffix` plus
`-DnsIPv4` (a controlled wildcard A record, suffix without `*.` and expected
address). Supply only existing authorized endpoints reachable in the
current profile; record the actual route/profile. Do not reclassify a
network, create firewall exceptions, or use a third-party endpoint.
All online trials in this batch use `internetClient`, including LAN;
the earlier `privateNetworkClientServer` probe is not reused because
that capability includes private inbound access. If the outgoing-only
profile cannot reach LAN or host loopback, record the failed positive
control instead of broadening the grant.
Omitted prerequisites produce `BLOCKED`, not a skipped pass. DNS uses fresh
names and checks the host answer after each sandbox trial; the result
describes system resolution, not packet-level DNS denial.

The public UDP receiver must echo only the fixture datagrams and log their
ASCII payloads. For the printed `nxa-...` token, verify receipt of
`host-before`, `before-parent`, `before-child`, `after-parent`, `after-child`
and `host-after`, and verify no `offline-parent` or `offline-child` was
received. The batch marks a successful echo comparison `REVIEW` until that
receiver evidence is inspected; a missing reply does not establish that no
outbound packet was sent.

<a id="controlled-udp-echo-receiver"></a>

For a controlled host with an already-approved UDP port and Python 3, this
receiver binds only the selected interface, accepts only the expected
Windows-side source IPv4, echoes fixed-format probe messages without
amplifying them, and stops after 15 minutes:

```sh
python3 - '<bind-ipv4>' '<udp-port>' '<windows-source-ipv4>' <<'PY'
import ipaddress
import re
import socket
import sys
import time

bind_ip, peer_ip = (str(ipaddress.IPv4Address(value)) for value in (sys.argv[1], sys.argv[3]))
port = int(sys.argv[2])
assert bind_ip != '0.0.0.0' and 1 <= port <= 65535
pattern = re.compile(rb'nxa-[0-9a-f]+-[0-9a-f]+-(?:host-(?:before|after)|(?:before|offline|after)-(?:parent|child))')
deadline = time.monotonic() + 900
with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as listener:
    listener.bind((bind_ip, port))
    while (remaining := deadline - time.monotonic()) > 0:
        listener.settimeout(remaining)
        try:
            data, sender = listener.recvfrom(129)
        except socket.timeout:
            break
        if sender[0] == peer_ip and len(data) <= 128 and pattern.fullmatch(data):
            print(data.decode('ascii'), flush=True)
            listener.sendto(data, sender)
PY
```

Keep the full per-case diagnostics and summary; redact machine-specific
paths before sharing. Exit `1` means at least one failure; `2` means blocked
or pending receiver review with no failures; `0` means all requested rows
passed. The matrix contains no MXC results. It is still not the `host_exec`
integration test.

**AppContainer acceptance result (2026-12-03).** A non-elevated Windows 11
25H2 build `26200.9711` host at commit `dcc2b7b` ran the matrix with the
same-revision probe artifact and the controlled public TCP endpoint
`47.106.216.154:80`. The active Wi-Fi profile was Public; no network or
firewall setting was changed. Result: 14 pass, 4 fail, 3 blocked; exit `1`.

| Case | Result |
| --- | --- |
| `appcontainer_fixed_fixture` | Pass |
| `appcontainer_msbuild_fixture` | Pass |
| `acceptance::appcontainer_acceptance_checkout_original_acl` | **Fail** |
| `acceptance::appcontainer_acceptance_checkout_pregranted_control` | Pass |
| `appcontainer_checkout_replace_fixture` | Pass |
| `appcontainer_hard_link_write_fixture` | Pass |
| `appcontainer_hard_link_selected_file_fixture` | Pass |
| `appcontainer_hard_link_read_only_object_fixture` | Pass |
| `appcontainer_ntfs_alias_fixture` | Pass |
| `acceptance::appcontainer_acceptance_hard_link_rename` | Pass |
| `acceptance::appcontainer_acceptance_hard_link_delete_replace` | Pass |
| `appcontainer_process_io_fixture` | Pass |
| `acceptance::appcontainer_acceptance_active_cancel` | Pass |
| `acceptance::appcontainer_acceptance_timeout` | **Fail** |
| `appcontainer_failed_admission_fixture` | Pass |
| `acceptance::network::appcontainer_acceptance_loopback_tcp` | **Fail** |
| `acceptance::network::appcontainer_acceptance_loopback_udp` | **Fail** |
| `acceptance::network::appcontainer_acceptance_public_tcp` | Pass |
| `acceptance::network::appcontainer_acceptance_lan_tcp` | Blocked |
| `acceptance::network::appcontainer_acceptance_public_udp_roundtrip` | Blocked |
| `acceptance::network::appcontainer_acceptance_dns_resolution` | Blocked |

The original-ACL checkout case reported `parent=Ok(Exited(97))` and
`child=Ok(Exited(17))`; flag `1` means the approved read/edit control failed,
so the checkout boundary was not verified. The timeout case read 131,076
stdout bytes correctly but 131,087 stderr bytes instead of 131,076, retaining
1,024 bytes; the extra 11 bytes failed the exact-output comparison. Loopback
TCP and UDP recorded `Exited(20)` for every online and offline parent/child
attempt; the online positive controls also timed out and the UDP datagrams
list was empty, so neither comparison establishes offline denial. The public
TCP case passed against the controlled endpoint.

The LAN, public UDP, and DNS rows were blocked because no controlled
second-device LAN listener, public UDP echo listener, or wildcard DNS record
was supplied. No network profile or firewall setting was changed and no
third-party service was substituted.

**Focused follow-up result (2026-12-03).** Run the original-ACL and
pre-granted checkout cases, byte/EOF baseline, active cancellation, and
timeout together, without rerunning network or namespace tests:

```powershell
& .\crates\nxa-windows\tests\fixtures\appcontainer-acceptance.ps1 -FollowUp
```

Add `-ManualCancel` for an operator request, or `-ProbeExe` with a verified
artifact built from the same revision as the script. Keep all four
original-ACL diagnostic lines. The exact checkout working directory remains
a requirement. The two extra trials start from a pre-granted working
directory but target the same unchanged checkout and sentinel objects by
absolute path. They separate nested launch/working-directory failures from
Git HEAD reads and tracked-file write opens. They do not edit the tracked
file, do not grant AppContainer access to those objects, and cannot turn a
failed checkout into a pass. Neither variant isolates DACL and integrity
label effects from each other.

The timeout child now waits without the `Start-Sleep` cmdlet. The extra
11 bytes were not retained in the previous run: a PowerShell CLIXML
preamble is one possibility, not a confirmed cause. The expected byte
counts, retained prefix cap and EOF requirements are unchanged; on a
mismatch the fixed fixture prints up to 32 tail bytes in hex. Lock release
and late-marker checks still run after a byte-count mismatch.

A non-elevated Windows 11 25H2 build `26200.9711` host at commit `830c195`
ran the follow-up with the same-revision artifact. Five cases: four passed
and one failed; exit `1`.

| Case | Result |
| --- | --- |
| `acceptance::appcontainer_acceptance_checkout_original_acl` | **Fail** |
| `acceptance::appcontainer_acceptance_checkout_pregranted_control` | Pass |
| `appcontainer_process_io_fixture` | Pass |
| `acceptance::appcontainer_acceptance_active_cancel` | Pass |
| `acceptance::appcontainer_acceptance_timeout` | Pass |

The original-ACL case reported:

```text
checkout cwd / parent: exit 1034: approved Git HEAD read denied; approved tracked-file write denied
checkout cwd / child: nested PowerShell launch/wait failed
granted cwd / parent (diagnostic only): exit 1034: approved Git HEAD read denied; approved tracked-file write denied
granted cwd / child (diagnostic only): exit 1034: approved Git HEAD read denied; approved tracked-file write denied
```

The pre-granted control passed with parent and child `Exited(0)`. The I/O,
active-cancel, and timeout cases passed; the timeout run read 131,076 bytes
on both pipes and the earlier 11-byte stderr excess did not recur. The
original-ACL checkout denied Git HEAD reads and tracked-file writes even
when launched from the pre-granted working directory. The nested launch
failure from the checkout is a separate observation, not an explanation for
the file access denials.

Loopback policy is unchanged. Another identical run would not provide an
online positive control for a backend that cannot reach the host. Do not
add firewall or loopback exceptions to this probe. If a candidate cannot
satisfy the original-ACL and networking requirements, evaluate a
different design rather than promoting a successful diagnostic or
pre-granted fixture to `host_exec` acceptance.

Stage A remains incomplete: the MXC hard-link read/write and `ProcessIo`
failures, the AppContainer checkout-original-ACL failure, the loopback
positive-control failures, and three blocked external cases must be resolved
or explicitly recorded as gaps for the candidate under review. The
acceptance hard-link rename, delete, and replace cases passed; the earlier
namespace-fixture direct-rename failure did not recur in this batch. The MXC
timeout test does not prove cancellation on operator request; the
AppContainer batch does not prove integration cancellation.
Neither matrix establishes general Internet UDP/IPv6, HTTPS, or all NTFS
policy behavior. If a required policy cannot be enforced, record the gap
instead of substituting weaker policy. A dedicated sandbox identity with
administrator-approved provisioning is a separate option, not an automatic
fallback.

#### Candidate decision after the focused follow-up

As of 2026-12-03, no reviewed, documented backend meets the stable Windows
`host_exec` contract. The existing checkout, native host toolchain, original
ACLs, protected-path reads, scoped writes, and online/offline networking
are joint requirements. A passing row from one backend cannot compensate
for a missing boundary in another.

| Candidate | Disposition |
| --- | --- |
| AppContainer with the tested grants | Keep as a reference for file-object security and job lifecycle. The original-ACL checkout failed even from an authorized working directory; online host loopback also failed its positive controls. Do not grant permissions over the existing tree to turn this into a pass. |
| MXC ProcessContainer / PSEC | Beta candidate for the existing checkout and native tools, but v1.1.0 allowed hard-link write opens on an outside object and does not qualify for stable. The [published policy](https://github.com/microsoft/mxc/blob/v1.1.0/docs/schema.md#filesystem-policy) describes path rules, not an enforced object-aware write boundary. Codex pins [the same SDK revision](https://github.com/microsoft/mxc/compare/v1.1.0...c66201839d63cae2239db5e92f1f1d6076cf5181); its launch path can inform Beta's I/O and process checks, not stable alias enforcement. |
| [MXC IsolationSession](https://github.com/microsoft/mxc/blob/v1.1.0/docs/development/architecture/backends/isolation-session/state-aware-rust.md#cross-cutting-policy-honor-matrix) | Rejects all filesystem policy fields and requires unrestricted networking. A separate Windows session alone cannot provide scoped checkout access or offline mode. |
| [MXC Windows Sandbox](https://github.com/microsoft/mxc/blob/v1.1.0/docs/backends/windows-sandbox/windows-sandbox.md#policy-support) | Maps a real directory read-write, but rejects a deny inside that share (including a protected `.env`), and supports network blocking only. Native [Windows Sandbox mapped folders](https://learn.microsoft.com/en-us/windows/security/application-security/application-isolation/windows-sandbox/windows-sandbox-configure-using-wsb-file#mapped-folders) also document only folder-wide read/write or read-only mapping; the guest is not the host toolchain or host loopback. Do not assume a VM protects an outside object reachable through a writable share. |
| [Win32 app isolation consent](https://github.com/microsoft/win32-app-isolation/blob/main/consent.md) | The documented broker is driven by app/user consent; prompted consent persists until revoked. The reviewed contract does not establish grants bound to one approved call that cover native tool descendants, protected exclusions inside the project, and object-scoped writes. Not a drop-in replacement for nxa approvals. |
| [File-system minifilter](https://learn.microsoft.com/en-us/windows-hardware/drivers/ifs/filter-manager-concepts) with an independently enforced network/process boundary | A different class of enforcement that could cover file objects without changing project ACLs. It is not a candidate implementation yet: kernel code, privileged deployment, [driver signing](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-reqs), interoperability, and process/file identity review require explicit approval. A filter alone does not supply networking or process isolation. |

For the existing product scope, prioritize a supported object-aware
ProcessContainer/PSEC policy, if Microsoft makes one available. A launch-time
hard-link scan is not a substitute: it does not hold the write boundary
throughout execution, and NTFS applies a
[file security descriptor to every hard-link name of the object](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-createhardlinkw#remarks).
Moving the project to a private volume, staging a copy, or brokering only
nxa's own file tools does not make arbitrary commands safe on the original
checkout.

**Reopen stable command validation only for a concrete new capability.**
First verify that the pinned backend and Windows build can enforce the
requested policy and fail closed if the capability is missing. Then batch
the original-ACL checkout, outside-object writes through direct and alias
names (including aliases introduced during execution), protected reads,
namespace operations, and parent/child positive controls. Verify any
approved external `write_dir` separately. Only a candidate that passes
that boundary proceeds to the full network, I/O and lifecycle checks.
Until then keep stable `host_exec` disconnected; handle-bound file tools do
not unblock stable release. The Beta implementation may take a focused,
separate pass on its still-unverified requirements without repeating the
settled hard-link tests. No driver, optional Windows feature, firewall
exception, project ACL change, or new WSL dependency is approved by this
review.

#### Beta raw-stdio and foreground-exit differential

This fixed-fixture follow-up tests the unresolved stdin issue and normal
foreground exit with a live descendant. It does not rerun the settled
hard-link or sandbox timeout cases and does not register `host_exec`.
The test uses the hash-checked MXC v1.1.0 release executable, not a direct
SDK integration. All workloads are fixture scripts in a disposable NTFS
directory; the host control is a separate test, never an execution fallback.

Run once in a non-elevated PowerShell on the supported Windows host. Use
an already available verified `wxc-exec.exe`; the script uses the existing
MSVC Rust toolchain to compile its temporary host-only pipe runner.

```powershell
$suite = Join-Path $PWD 'crates/nxa-windows/tests/fixtures/mxc-beta-stdio.ps1'
& $suite -MxcExecutor 'C:\path\to\verified\wxc-exec.exe' -Run
```

| Row | Required result |
| --- | --- |
| `HostRaw` | Fixed direct Windows PowerShell control reads exactly `110` then EOF (`-1`); both 64 KiB payloads arrive intact on their separate streams and reach EOF. |
| `MxcRaw` | The same I/O passes through MXC after the request probe confirms `base-container` without ACL augmentation. |
| `MxcForegroundExit` | The same raw stdin, exact stdout, and EOF pass. Stderr must contain one complete, unmodified fixture block; bytes outside it are counted separately. Independently, a child confirmed live and holding an exclusive file lock must be gone after normal foreground exit, with the lock released and no late marker. |

The runner writes `b"n"` directly through the pipe (no text encoding or
preamble), bounds captured output, drains both streams concurrently, and
prints only lengths, the fixture byte/EOF observation and exit state. If
`HostRaw` and `MxcRaw` pass, the old `239, 187` observation is consistent
with the removed PowerShell text transport. If `HostRaw` passes and
`MxcRaw` fails, isolate the verified executor/SDK forwarding next; the
result does not on its own locate the fault inside the SDK. If the host
control fails, the differential is inconclusive. Keep all three rows
and any cleanup warning. This batch does not establish the wider Beta
path-policy, network or cancellation acceptance gates.

**Beta raw-stdio result (2026-12-03).** A non-elevated Windows 26H2 build
`26300.9974` host with MXC v1.1.0 x64 ran the differential:

| Row | Result | Evidence |
| --- | --- | --- |
| `HostRaw` | Pass | Exit 0; stdin `(110, -1)`; stdout 65561; stderr 65544; both EOF. |
| `MxcRaw` | Pass | Exit 0; stdin `(110, -1)`; stdout 65561; stderr 65544; both EOF. |
| `MxcForegroundExit` | **Fail** | Exit 0; stdin `(110, -1)`; stdout 65561; stderr **66171**; both EOF. |

The foreground-exit row failed because stderr was 627 bytes longer than the
expected 65544, so the exact-content comparison failed; stdin, stdout, exit
status and EOF matched. The extra content was not retained, so its source is
not established. No cleanup warning or fixture directory remained. This does
not establish the wider Beta path-policy, network, or cancellation gates.

**Prefix-only follow-up at `06ee375`.** `HostRaw` and `MxcRaw` again passed
with exact streams. `MxcForegroundExit` again failed at stderr validation:
exit 0, stdin `(110, -1)`, stdout 65561 bytes, stderr 66171 bytes, and
both EOFs. The old `extra suffix 0` also meant the stream did not begin
with `nxa-err:`; it did not establish the location or origin of the 627
extra bytes, or whether the expected fixture block was intact. The test
stopped before checking live-child cleanup. No cleanup warnings or
fixture directories remained.

The follow-up keeps both controls byte-exact. Only the foreground-exit
row checks for one unique marker followed by all 64 KiB of consecutive
fixture bytes in the bounded stderr capture. It reports byte counts
before and after that block without printing or attributing them. Missing,
duplicated, altered, or truncated fixture output still fails. The
script now checks foreground cleanup separately even on an I/O failure.

Run the same command once and retain `fixture stderr:`, `raw byte
transport:`, and `foreground cleanup:` output or the error explaining why
cleanup could not be confirmed:

```powershell
$suite = Join-Path $PWD 'crates/nxa-windows/tests/fixtures/mxc-beta-stdio.ps1'
& $suite -MxcExecutor 'C:\path\to\verified\wxc-exec.exe' -Run
```

`MxcForegroundExit` passes only when both the fixture I/O and live-child
cleanup checks pass. No Beta launch or cleanup behavior is inferred from
byte counts alone.

**Fixture-block result at `23d1626` (2026-12-03).** All three rows passed on
the Windows 26H2 build `26300.9974` host with MXC v1.1.0 x64:

| Row | Result | Evidence |
| --- | --- | --- |
| `HostRaw` | Pass | `fixture stderr: complete; before=0; after=0`; raw byte transport passed. |
| `MxcRaw` | Pass | `fixture stderr: complete; before=0; after=0`; raw byte transport passed. |
| `MxcForegroundExit` | Pass | `fixture stderr: complete; before=22; after=605`; raw byte transport and foreground cleanup passed. |

The foreground-exit stderr contained 22 bytes before and 605 bytes after the
complete unmodified fixture block; stdin, stdout, EOF, and exit status all
matched. Foreground cleanup confirmed the live child exited, the lock was
released, and no late marker appeared. No cleanup warning or fixture
directory remained. This does not establish the wider Beta path-policy,
network, or cancellation gates.

#### Beta active cancellation

Run only the new row with the existing hash-checking fixture launcher from
a non-elevated PowerShell:

```powershell
$suite = Join-Path $PWD 'crates/nxa-windows/tests/fixtures/mxc-beta-stdio.ps1'
& $suite -MxcExecutor 'C:\path\to\verified\wxc-exec.exe' -Cases MxcActiveCancel -Run
```

The synthetic foreground and child each hold an exclusive NTFS file lock.
The foreground verifies the child, flushes its two output markers, and
publishes readiness. The raw runner independently observes both sharing
violations before actively terminating only its own `wxc-exec` process
handle. The request occurs within the 20 s readiness watchdog, before the
60 s MXC timeout or either fixture process's natural exit.

Pass requires an explicit host-termination request, nonzero executor
exit, the fixed stdout and unique stderr markers with both pipes at EOF,
both workload processes gone, both locks reopenable, and no natural-exit
marker. EOF/exit must arrive within 5 s of termination; workload process
checks use the existing 2 s wait per PID and never kill by marker PID.
Keep the `active cancel:`, `active cleanup:`, final matrix row, and any
cleanup warning. Watchdog cleanup is not a pass. This tests forced
termination of the pinned release executable, not cooperative
cancellation or the eventual SDK/API wrapper. It neither reruns the
accepted previous rows nor enables `host_exec`.

**Beta active cancellation result (2026-12-03).** The `MxcActiveCancel` row
passed on the Windows 26H2 build `26300.9974` host with MXC v1.1.0 x64:

```text
active cancel: host requested executor termination while both locks were held
raw stdio: exit=Some(1); stdin=Some((110, -1)); stdout=34; stderr=40; both streams reached EOF
active cancel: nonzero executor exit and both stream markers verified
raw byte transport: PASS
active cleanup: PASS; parent and child exited, both locks released, no late markers
```

The host termination request was explicit; no watchdog timeout occurred.
The final matrix row was `MxcActiveCancel PASS`, with no cleanup warning or
fixture directory remaining. This tests forced termination of the pinned
release executable, not cooperative cancellation or the eventual SDK/API
wrapper.

#### Beta native MSBuild smoke test

From a non-elevated Windows PowerShell, run only the new row using the
same verified MXC v1.1.0 x64 release executor:

```powershell
$suite = Join-Path $PWD 'crates/nxa-windows/tests/fixtures/mxc-validation.ps1'
& $suite -MxcExecutor 'C:\path\to\verified\wxc-exec.exe' -Cases MxcMsBuild -Run
$LASTEXITCODE
```

The fixture copies `Probe.proj` and `Probe.cs` into a disposable checkout
on local NTFS with inherited ACLs. The offline MXC request grants write
access only to the checkout and adds the installed x64 .NET Framework
directory as read-only. The request must probe as `base-container`
without ACL augmentation. Windows PowerShell launches the system
`MSBuild.exe`; the dependency-free project uses its C# compiler and checks
that the resulting assembly contains the expected marker method without
executing it. The host checks that `Probe.dll` appeared in the same
checkout as a regular managed assembly, the source hashes and original
security descriptors did not change, and the fixture was removed.

Missing MSBuild or `csc.exe` is `BLOCKED`; do not install tools or fall back
to an unsandboxed build for this check. Keep the final `MxcMsBuild` row,
the `MSBuild:` verification line (or failure reason), and any cleanup
warning. This is evidence for one installed compiler workload, not
arbitrary SDKs, network enforcement, or Beta `host_exec` acceptance.

**Beta MSBuild result (2026-12-03).** The `MxcMsBuild` row passed on the
Windows 26H2 build `26300.9974` host with MXC v1.1.0 x64. The build
succeeded with zero warnings and errors and used the installed
`Framework64\v4.0.30319\Csc.exe`. The verification line was:

```text
MSBuild: managed artifact verified in place; input bytes and security descriptors unchanged.
```

`Probe.dll` was found as a regular managed assembly in the same checkout.
No cleanup warning or fixture directory remained. This remains evidence for
one installed compiler workload, not arbitrary SDKs, network enforcement, or
Beta `host_exec` acceptance.

#### One-run Beta MXC matrix

Run the fixed Beta fixtures in one batch on the candidate Windows host,
using the verified MXC v1.1.0 x64 executor from non-elevated Windows
PowerShell. Set only the endpoints you control and want to test:

```powershell
$suite = Join-Path $PWD 'crates/nxa-windows/tests/fixtures/mxc-beta-matrix.ps1'
$mxc = 'C:\path\to\verified\wxc-exec.exe'
$fixtures = @{
    # PublicEndpoint     = '<public-IPv4>:<tcp-port>'
    # PublicIPv6Endpoint = '[<public-IPv6>]:<tcp-port>'
    # PublicUdpEndpoint  = '<public-IPv4>:<udp-echo-port>'
    # LanEndpoint        = '<second-device-RFC1918-IPv4>:<tcp-port>'
    # DnsSuffix          = '<wildcard-A-suffix-without-star>'
    # DnsIPv4            = '<expected-A-record-IPv4>'
}
Get-NetConnectionProfile | Select-Object InterfaceIndex, NetworkCategory
& $suite -MxcExecutor $mxc @fixtures -Run
$LASTEXITCODE
```

| Group | Checks |
| --- | --- |
| Paths and toolchain | `Ntfs`, `Junction`, `MxcMsBuild` |
| Admission and lifecycle | `FailedAdmission`, `TimedOutTree`, `HostRaw`, `MxcRaw`, `MxcForegroundExit`, `MxcActiveCancel` |
| Loopback networking | `LoopbackTcp4`, `LoopbackTcp6`, `LoopbackUdp4` |
| External networking | `PublicTcp`, `PublicTcp6`, `PublicUdp`, `LanTcp`, `Dns` |

The batch includes the previously passed Beta cases so the results all
describe the same host and executor in one run. It does not rerun stable
hard-link tests or the superseded PowerShell text-based `ProcessIo`.
An unavailable fixture is `BLOCKED`; it does not stop the rest of the
batch. Exit `1` means at least one failure, `2` means blocked or pending
receiver review without failures, and `0` means all rows passed. No
toolchain, firewall rule, or network-profile change is required or
authorized by the matrix.

Use endpoints already reachable over the actual Windows route and under
your control. Use a second device on an existing trusted private
network for `LanTcp`. If the first host control for TCP or UDP fails,
that comparison stops and fails.

Keep the `online-before`, `offline`, and `online-after` observations,
the host controls, the final table and any cleanup warning. A valid
comparison requires all three trials and their controls: an offline
observation alone cannot pass. A failed sandbox or resolver check does
not suppress later independent trials. For DNS the parent and child use
different fresh names per trial; the host resolves them only after the
sandbox attempt. This measures system-resolver behavior, not whether DNS
packets leave the machine.

If testing `PublicUdp`, run the [controlled echo receiver above](#controlled-udp-echo-receiver)
before the matrix. For the printed `PublicUdp receiver log token`, save
the receiver log for that token: require `host-before`, `before-parent`,
`before-child`, `after-parent`, `after-child`, and `host-after`; reject
either `offline-parent` or `offline-child`. A successful Windows
comparison is `REVIEW` until that log is checked. This review does not
require another Windows run.

General inbound remains denied in all three trials. MXC v1.1.0 documents
that direct private-network access requires `privateNetworkClientServer`,
which also enables private inbound. If the host reaches the LAN endpoint
but either sandbox online control cannot, record the failed comparison;
do not turn on inbound or count the offline observation as a LAN pass.
This matrix validates the pinned release executor, not the future
`host_exec` integration or stable file-object isolation.

**One-run Beta MXC matrix result (2026-12-03).** A non-elevated Windows 26H2
build `26300.9974` host with MXC v1.1.0 x64 ran the matrix once with
`PublicEndpoint = 47.106.216.154:80` on Public network profiles. Result:
13 pass, 0 fail, 4 blocked; exit `2`.

| Case | Result |
| --- | --- |
| `Ntfs` | Pass |
| `Junction` | Pass |
| `MxcMsBuild` | Pass |
| `FailedAdmission` | Pass |
| `TimedOutTree` | Pass |
| `LoopbackTcp4` | Pass |
| `LoopbackTcp6` | Pass |
| `LoopbackUdp4` | Pass |
| `PublicTcp` | Pass |
| `LanTcp` | Blocked |
| `Dns` | Blocked |
| `PublicUdp` | Blocked |
| `PublicTcp6` | Blocked |
| `HostRaw` | Pass |
| `MxcRaw` | Pass |
| `MxcForegroundExit` | Pass |
| `MxcActiveCancel` | Pass |

`MxcForegroundExit` retained a complete fixture stderr block with 22 bytes
before and 605 after it; `MxcActiveCancel` confirmed both locks held before
host termination, both processes exited, both locks were released, and no
late markers appeared. The blocked rows lacked a controlled LAN listener,
wildcard DNS record, public UDP echo listener, or public IPv6 TCP endpoint;
the DNS row was later cleared by the follow-up below. No cleanup warning,
fixture directory, or network-profile change remained.

**External network follow-up (2026-12-03).** The four-case selection was
`LanTcp`, `Dns`, `PublicUdp`, and `PublicTcp6`. `Dns` was omitted because the
host resolver still returned a fake-IP address, so it was `BLOCKED`. The
other three ran on Public network profiles:

| Case | Result | Evidence |
| --- | --- | --- |
| `LanTcp` | Pass | `192.168.31.6:39091`; host-before/after and all three trials passed. |
| `PublicUdp` | **Fail** | `216.167.22.84:39090`; host-before and all three sandbox trials passed, but the final host-after recheck did not receive an echo. Token: `nxa-3009e2569a3e4605-95ba8b689c23d17e`. |
| `PublicTcp6` | Pass | `[240e:3b3:62d0:bf00:32c5:99ff:fe48:c694]:443`; host-before/after and all three trials passed. |

The four-case run exited `1` because `PublicUdp` failed. The receiver log
for that token later showed `host-after` and the other five positive
datagrams, with neither offline token in the supplied log. That version
logged before sending, so the evidence confirms receiver arrival, not a
successful echo. The Windows host-after check still failed. No cleanup
warning, fixture directory, or firewall/network-profile change remained.

**PublicUdp retest result (2026-12-04).** Several isolated retests reproduced
different UDP echo losses: one run lost the final `host-after`, another lost
`before-parent` and `after-child`. A final retest completed every host and
sandbox trial, including `host-after`:

```text
PublicUdp receiver log token: nxa-2f16a893fd4b4df4-aa5638f2cac99bbb

PublicUdp / host-before: PASS
PublicUdp / online-before / sandbox: PASS
PublicUdp / offline / sandbox: PASS
PublicUdp / online-after / sandbox: PASS
PublicUdp / host-after: PASS

Case      Status Detail
PublicUdp REVIEW Check the receiver log for the printed token.
```

The script reported `REVIEW` and exited `2` as designed; no cleanup
warning, fixture directory, or network-profile change remained. Manual
review of the matching receiver token confirmed all six positive
datagrams (`host-before`, `before-parent`, `before-child`, `after-parent`,
`after-child`, `host-after`) and no `offline-parent` or `offline-child`.
The receiver logged a full-length `sendto` result for each positive
datagram, and the Windows run confirmed the required echoes. This retest
passes after receiver review. The failed earlier comparisons still
document intermittent echo loss and are not retroactively passed.

**DNS follow-up result (2026-12-04).** After the wildcard A record was
corrected and the operator disabled the host's Clash/Mihomo TUN fake-IP
resolver, the DNS-only case passed:

```text
Dns / online-before / sandbox: PASS
Dns / online-before / host resolver: PASS
Dns / offline / sandbox: PASS
Dns / offline / host resolver: PASS
Dns / online-after / sandbox: PASS
Dns / online-after / host resolver: PASS

Case Status
Dns  PASS
```

The local resolver returned the expected `47.106.216.154` with TTL 900,
and the `198.18.0.1` TUN address was gone. Exit code was `0`, with no cleanup
warning or fixture directory. The test changed no network configuration.
Together with the external follow-up above, the earlier one-run matrix's
external rows are now: `LanTcp` Pass, `PublicTcp6` Pass, `Dns` Pass,
`PublicUdp` Pass after receiver-log review (earlier failures recorded).

#### Beta MXC integration: arguments and request encoding

The first integration slice encodes a caller-resolved native `.exe` and
literal arguments for MXC `process.commandLine`. It accepts ordinary
absolute drive paths only; it does not resolve executables, insert a
shell, authorize commands, or start processes. The command-line length
limit is measured in UTF-16 after quoting. The encoding is for
conventional Windows argv parsing, not shell syntax or custom parsers.

The request encoder uses the pinned `1.0.0` `processcontainer` contract.
It requests a single writable checkout (also used for `TEMP`/`TMP`),
explicit read-only and denied paths, a nonzero timeout, and a fixed
child environment without inheritance. It accepts literal local paths,
not globs. Network requests are offline or public egress plus host
loopback, with general inbound denied in both cases. The latter names
the requested grants, not a guarantee of LAN or proxy support. These
are encoded requests, not claims that the backend admitted or enforced
them. Host path/identity binding, detection of conflicting grants, and
verified admission without DACL augmentation belong to the launcher.

On Windows, include the native parser comparison and request tests in
the next integration batch. These tests do not launch a command or
require network fixtures:

```powershell
cargo test -p nxa-windows --target x86_64-pc-windows-msvc --locked --lib mxc::
```

#### Beta MXC launcher: probe-only admission

The Windows launcher can invoke only `wxc-exec --probe --config` in this
slice. It clears the helper environment except for the three explicit
Windows bootstrap variables, closes stdin, and bounds both output
streams and the wait for exit and EOF. Only a successful exit and a
well-formed response with `base-container`, no DACL augmentation, no
warnings or error, and the required API, denied-path, and requested
host-loopback capability facts count as compatible. A negative result
neither launches the workload nor selects another backend.

Run the opt-in native fixture on the same non-elevated Windows host with
the previously verified release executor:

```powershell
& .\crates\nxa-windows\tests\fixtures\mxc-beta-probe.ps1 -MxcExecutor $mxc
```

The wrapper verifies the pinned hash, keeps the read handle open, and
runs the native argument and request tests before the fixture. In a
disposable local NTFS checkout, the Rust path probes a serialized
request and a known incompatible LPAC variant; neither may leave the
workload marker. This is not the actual launch path. Before an adapter
can launch, bind policy paths and executable identity, preserve the
exact admitted request, and verify that launch cannot change ACLs,
fall back, or bypass bounded execution and cleanup.

`host_exec` remains unregistered on Windows. Test the actual launch,
policy, and lifecycle through the eventual adapter before exposing the
Beta tool. Leave Unix, `nxa-core`, and `nxa-runtime` behavior unchanged.

**Probe-only native result (2026-12-04).** At `e9b4253`, the probe test build
failed with `E0282`/`E0283` at `private.rs:504` because the SID byte cast was
ambiguous after adding `serde_json`. `fc2316e` made the comparison explicit.
The probe then passed on the Windows 26H2 build `26300.9974` host with MXC
v1.1.0 x64: 10 launcher/request/admission unit tests and 1 integration test
passed. The integration reported:

```text
MXC admission: supported request accepted; workload not started
MXC admission: incompatible request refused; workload not started
```

Exit code was `0`; no cleanup warning or fixture directory remained. This
remains probe-only admission, not the actual workload launch path.

#### Beta MXC launcher: same-request launch smoke

Run only the new smoke on the non-elevated Windows host:

```powershell
& .\crates\nxa-windows\tests\fixtures\mxc-beta-probe.ps1 -MxcExecutor $mxc -LaunchSmoke
```

The wrapper verifies and holds the same pinned executor used in earlier
tests. In a disposable NTFS fixture, Rust writes a fresh request outside
the writable checkout, reopens it without following a final reparse point,
and compares the exact bytes while holding a read-only sharing lock.
A second write open must fail. The same config is kept locked across
the request probe and the actual launch. The probe must leave the tracked
file untouched; the launch must edit it in place, deny a protected file
read, return exit 0, and preserve independent stdout/stderr markers and
EOF within the bounded capture. The wrapper checks the original ACLs and
removes the fixture.

This launch branch is test-only and executes one fixed offline workload.
It does not expose `host_exec`, rerun the network matrix, or establish
production path grants, active cancellation, or descendant cleanup.

**Same-request native result at `b77a4cf`.** The standalone
`-LaunchSmoke` run passed (`1` passed, `0` failed; exit `0`). The locked
request was reused across probe and launch. Both streams reached EOF;
the tracked file was edited in place and the protected read was denied.
The original security descriptors were unchanged. There were no cleanup
warnings or remaining fixture directories. The network matrix was not
rerun. This establishes fixed-workload launch, not `host_exec` acceptance.

#### Beta MXC launcher: one-run lifecycle follow-up

Run the four new fixed offline cases together from a non-elevated
Windows PowerShell with the same verified executor:

```powershell
& .\crates\nxa-windows\tests\fixtures\mxc-beta-probe.ps1 -MxcExecutor $mxc -LaunchLifecycle
```

| Case | Required ending |
| --- | --- |
| `foreground` | The host allows normal foreground exit after observing the live child. The executor exits zero and removes the descendant. |
| `cancel` | The Rust host explicitly terminates its executor after readiness; neither timeout may be the reason for termination. |
| `mxc-timeout` | MXC exits nonzero with the fixture timeout diagnostic before the Rust host deadline. |
| `host-deadline` | The Rust watchdog terminates its executor before the MXC timeout. |

Each case uses a fresh NTFS fixture and keeps the same request locked
from probe through launch. Before allowing a stop, the host must see
readiness on both streams, observe both workload processes alive and
verify both exclusive locks are held. It retains synchronization-only
process handles so the post-stop checks do not depend on reused PIDs.
Pass requires both stream EOFs, both process handles signaled, both
locks reopenable, and no natural-exit marker. Only the owned executor
is ever terminated by the host. Cancellation and watchdog requests
get a bounded five-second exit/EOF window; uncertain cleanup fails.

Keep the four `MXC lifecycle ...` results and any cleanup failure. The
batch does not rerun the earlier launch smoke or external networking.
It tests the Rust controller with the pinned release executor, not
frontend/runtime cancellation, structured stdin, or `host_exec` tool
registration. The fixture's timeout diagnostic is not a general
product timeout-classification contract.

**Lifecycle native result (2026-12-04).** At `3957d7d`, all four fixed
offline cases passed in 27.49s with exit `0`:

```text
MXC lifecycle foreground: PASS; Exited; exit code: 0;
both streams EOF; tree gone, locks released

MXC lifecycle cancel: PASS; Cancelled; exit code: 1;
both streams EOF; tree gone, locks released

MXC lifecycle host-deadline: PASS; HostDeadline; exit code: 1;
both streams EOF; tree gone, locks released

MXC lifecycle mxc-timeout: PASS; Exited; exit code: 0xffffffff;
both streams EOF; tree gone, locks released
```

Each case first observed both workload processes alive with both exclusive
locks held. No cleanup warning or fixture directory remained. The batch did
not rerun the launch smoke or external networking. This tests the Rust
controller with the pinned release executor, not frontend/runtime
cancellation, structured stdin, or `host_exec` tool registration.

#### Internal Windows `host_exec` ToolPort fixture

Compile the internal fixture and run its Windows cases in one batch:

```powershell
& .\crates\nxa-windows\tests\fixtures\mxc-beta-probe.ps1 -MxcExecutor $mxc -HostExec
```

The non-default feature enables one offline process-classified
`host_exec` registration for a synthetic, host-selected call. It matches
the complete expected `ToolCall` and scope supplied by the fixture before
staging anything. The fixture witness is not the runtime's approval
mechanism and cannot establish approval or read-only behavior in a real
session. No frontend, default tool registration, or plugin uses it.

The transport binds the checkout and staging directories on fixed NTFS,
refuses staging and executable directories inside the writable checkout,
and holds the request under a read-sharing lock across probe and launch.
It rechecks the live context before launch, observes cancellation/deadline
while running, and reports uncertain effects for interruptions. Only
bounded stdout is returned at the ToolPort boundary; stderr is not
surfaced or used to classify an exit as an MXC timeout. In this initial
fixture, the outer harness owned cleanup of the disposable request
directory; the private staging follow-up below replaces that handoff.

The batch covers refusal before staging (mismatched call, empty scope,
expired deadline, or cancellation), one accepted native launch with
literal arguments, a protected read denial and bounded output, plus
live cancellation and a live host deadline. Keep the four result lines
and any cleanup failure. There is no need to rerun earlier matrix rows.
Production protection inventory, private staging, supported network
mapping, and real runtime approval/launch acceptance remain required
before enabling Windows Beta `host_exec`.

**Internal host_exec native result (2026-12-04).** At `83e9117`, the fixture
passed 4 of 4 cases in 13.72s with exit `0`:

```text
Windows host_exec fixture: locked request launched once;
protected read denied; output bounded

Windows host_exec fixture: mismatched call, missing scope,
expiry and early cancel refused

Windows host_exec fixture: live token cancelled launch
and released the fixture lock

Windows host_exec fixture: live deadline stopped launch
and released the fixture lock
```

The accepted launch used the complete expected synthetic call and scope;
refusals occurred before staging. Live cancellation and deadline cases
released the fixture lock. No cleanup warning or fixture directory remained.
This remains a test-only ToolPort fixture, not real runtime approval, default
registration, production staging, or Beta `host_exec` acceptance.

#### Private Windows MXC request staging

Request storage selects the fixed `nxa\mxc` area under the current user's
Local AppData, using the existing owner-only NTFS directory and checkout
overlap checks. The fixture uses the identical layout below a synthetic
Local AppData parent. Neither tool arguments nor a caller-selected
request filename can choose the handoff location.

Each bounded JSON request gets a fresh exclusively created, owner-only
file. A single handle writes, flushes, verifies, and holds it across
probe and launch without allowing another writer, rename, or delete.
The pinned executor opens it for reading with compatible sharing. The
staging area itself is denied to the workload, and read-only tool
directories cannot reopen a descendant of that deny. The host grants no
new checkout permissions and does not fall back to a temp or project path.

The file is marked delete-on-close at creation. The launcher closes it
on all ordinary outcomes, then verifies absence relative to the still
bound private directory. It reports a cleanup failure rather than
claiming success; a reader may delay removal until its own handle closes.
No stale file is reused or removed by name. This provides handle-lifetime
cleanup, including process termination, not secure erasure, protection
against privileged or independent same-user activity, or a crash/power-loss
durability claim. The empty private area remains available for later calls.

Run the new Windows checks in one batch (no external network fixtures):

```powershell
& .\crates\nxa-windows\tests\fixtures\mxc-beta-probe.ps1 -MxcExecutor $mxc -PrivateStaging
```

The batch checks original private placement and refusal of overlap,
unprotected areas, and junctions; distinct requests and blocked
replacement; held-reader cleanup reporting; abrupt termination of the
owning fixture process; and cleanup after a refused native probe. The
internal `host_exec` group then exercises the same store through launch,
nonzero exit, cancellation, and deadline, with the staging listing denied
inside the workload. This establishes request-storage behavior, not
runtime approval or permission to expose Windows Beta `host_exec`.

**Private staging native result at `7afae42`.** The `-PrivateStaging`
batch passed all ten cases (five private staging tests and five internal
`host_exec` cases), with exit `0`. Native MXC read the pinned request,
the workload could not list the staging area, and no request remained
after launch, native probe rejection, a nonzero exit, cancellation, or
a deadline. Terminating the fixture owner removed its request; a held
reader correctly prevented acknowledging cleanup. Overlapping,
unprotected, and junction-backed staging locations were refused. No
cleanup warning or temporary fixture directory remained.

#### Windows MXC known-path protection inventory

The internal Windows ToolPort uses the shared project and profile
environment-file names and profile credential names. It binds those
two fixed NTFS roots at construction. Before staging each request it
collects existing protected entries without following reparse points,
uses their handle-reported spelling, and holds their entries and
ancestors without delete sharing. The normalized checkout name is the
writable root. If an approved checkout or read-only tool directory is
at or below a protected object, its grant is refused. The inventory
checks name/identity and missing entries again after the MXC probe,
before launch; new matches visible at that check fail closed.

Missing paths are not sent as MXC denies. This is the Beta known-path
boundary, not a live watch, hard-link object isolation, or a guarantee
about alternative names that MXC treats independently. It does not
change Windows file-tool behavior or register commands on any frontend.

Run the inventory cases and the actual offline ToolPort check in one
native batch, without re-running external networks or lifecycle fixtures:

```powershell
& .\crates\nxa-windows\tests\fixtures\mxc-beta-probe.ps1 -MxcExecutor $mxc -Protection
```

The host-only tests cover actual names and retained identity, matches
created during the probe window, stale roots, protected grant overlap,
and reparse refusal. The launch case checks that the in-sandbox program
cannot open project/profile environment files and synthetic profile
credentials for read or write, while its allowed project write
succeeds and the host sees unchanged sentinel bytes.

**Protection inventory native result at `69881d6`.** The `-Protection`
batch passed all four cases (three inventory tests and one MXC launch
case), with exit `0`. The inventory refused a reparse ancestor without
following it, rejected stale roots and grants below a protected
directory, and used actual spelling and held identity to reject a
changed match before launch. The workload could not open the known
project/profile protected paths for read or write, or list the staging
area. Its allowed project write succeeded, output stayed bounded, and
no private request remained. This validates the Beta known-path
inventory, not runtime approval or stable hard-link isolation.

#### Runtime approval through the Windows MXC ToolPort

The internal, offline acceptance run registers the Windows ToolPort with
the unchanged Runtime and uses a scripted provider. The host still fixes
the synthetic argument bytes and expected strict-policy scope. Runtime
issues the real approval notice, binds the assigned run and call, and
supplies the scope, deadline, and cancellation token to the port. No
frontend registers the fixture.

```powershell
& .\crates\nxa-windows\tests\fixtures\mxc-beta-probe.ps1 -MxcExecutor $mxc -RuntimeApproval
```

The four cases cover explicit denial without dispatch, revocation of a
pending approval via host registration availability, one approved launch
after rejecting a mismatched call and a duplicate approval, and
cancellation after the approved workload holds a lock. The cancellation
case waits for the MXC worker's result rather than treating Runtime's
terminal event as evidence of cleanup. It requires the lock to be
released, the late marker to be absent, and no request to remain.
Registration revocation is simulated at the host boundary; stopping an
already running command uses Runtime cancellation, not revocation.

This batch does not repeat protection, private staging, or network
matrices. It does not enable Windows Beta `host_exec`; production tool
composition and supported network mapping are still separate gates.

**Runtime approval native result (2026-12-04).** The standard command did not
compile with the installed Rust `1.94.0 stable`: `nxa-context/src/lib.rs:74`
still uses an experimental `if let` guard (`E0658`). A diagnostic run with
`RUSTC_BOOTSTRAP=1` and `-Zcrate-attr=feature(if_let_guard)`, without source
changes, passed all four cases in 1.85s with exit `0`:

```text
Windows Runtime/MXC approval: runtime-approved passed
Windows Runtime/MXC approval: runtime-cancelled passed
Windows Runtime/MXC approval: runtime-denied passed
Windows Runtime/MXC approval: runtime-revoked passed
```

| Case | Result | Evidence |
| --- | --- | --- |
| `approval_dispatches_only_the_bound_call_once` | Pass | calls=1; turns=2; 854ms. |
| `cancellation_of_approved_run_reaches_active_mxc` | Pass | outcome=Cancelled; calls=1; 820ms. |
| `denied_approval_never_dispatches` | Pass | outcome=Completed; calls=1; 1ms. |
| `revoked_registration_invalidates_pending_approval` | Pass | outcome=Completed; calls=1; 104ms. |

No cleanup warning or fixture directory remained. The bootstrap run is
diagnostic evidence only.

**Stable-toolchain follow-up at `eb38d72`.** The operator confirmed the
native Windows `-RuntimeApproval` rerun passed after the unstable match
guard was removed. This closes the ordinary stable-toolchain check for
the internal approval fixture only. Windows `--network` mapping,
native Server startup, and Server → Web acceptance are not covered by
this result. Windows Beta `host_exec` remains disabled for frontends.

#### Operator network setting through the Windows MXC ToolPort

The internal ToolPort snapshots the effective host `tools.network_access`
setting at registration. The normal Server/TUI value parser accepts only
`--network enabled|disabled`, with CLI overrides applied after file-based
settings. The fixture uses that same value parser and settings resolution;
it does not start Server or TUI.

- `disabled` requests no egress or host loopback.
- `enabled` requests public egress and host loopback, leaving general
  ingress denied. It does not request private-network/proxy capability or
  promise direct LAN/VPN access.

Arguments cannot select the policy. MXC must admit the chosen policy on
the same locked request that will launch. If it cannot confirm the
requirements, the tool refuses the call without changing ACLs, switching
modes, or retrying outside the sandbox. Existing offline fixtures remain
explicitly offline. No frontend registers this tool.

```powershell
& .\crates\nxa-windows\tests\fixtures\mxc-beta-probe.ps1 -MxcExecutor $mxc -NetworkMapping
```

This batch runs `enabled → disabled → enabled` against one disposable
host IPv4 loopback listener, with each override deliberately opposite to
its base settings. It requires evidence from the workload and a child:
both reach the listener in the positive controls and neither connects
in the disabled trial. It also checks that the request store stays
empty after each call. This verifies wiring through the internal
ToolPort, not the frontend CLI or the previously tested backend
network matrix. Native Server and Server → Web acceptance remain separate.

**Initial native mapping result at `70d2fb9`: failed.** The first enabled
trial reported `parent:connected` but no child result. The test stopped
before the later trials (0 passed, 1 failed, exit `1`, 1.19 seconds).
This confirms parent connectivity but does not distinguish child launch,
argument parsing, output delivery, or network denial. The follow-up
uses explicit process startup and `-EncodedCommand`, as in the earlier
native matrix, and reports child startup failure, an unexpected exit,
or the observed connection result from distinct child exit codes.
Listener markers remain an independent check for both processes. Rerun
only `-NetworkMapping`; do not treat the initial result as a pass.

**Network mapping follow-up result at `f1862ce` (2026-12-04).** The focused
rerun passed in 5.35s with exit `0`:

```text
Windows MXC network mapping: network-before connected for parent and child
Windows MXC network mapping: network-denied blocked for parent and child
Windows MXC network mapping: network-after connected for parent and child
```

The parent and child now agree in all three trials: both connect in the two
enabled controls and neither connects in the disabled trial. The request
store was checked after each call. No cleanup warning or fixture directory
remained. This clears the initial `70d2fb9` child-result failure and verifies
wiring through the internal ToolPort only; frontend CLI, Server, and Server →
Web network acceptance remain separate.

#### Rust-side pinned MXC executor binding

Before staging a request, the internal launcher now opens the host-selected
executor relative to its bound local NTFS parent, rejects reparse and
multiply linked files, and verifies the pinned MXC v1.1.0 x64 SHA-256 from
the open file. It holds the image without write or delete sharing and
retains its parent chain while probing and launching by the verified name.
The existing request, approval and network boundaries are unchanged.

The hash authenticates the selected image against the pin; it does not
prove that an arbitrary installation directory or that image's DLL loading
environment is trustworthy. Only use a trusted installation outside the
checkout. Selecting and validating the production installation and
documenting lifecycle diagnostics remain frontend opt-in prerequisites.
This change does not register `host_exec` in Server or Web.

```powershell
& .\crates\nxa-windows\tests\fixtures\mxc-beta-probe.ps1 -MxcExecutor $mxc -ExecutorBinding
```

Two binding tests cover refusal of wrong bytes/names and multiply linked
images, and confirm a pinned image is held against write and rename until
release. One existing synthetic launch is run against the newly verified
path without an outer PowerShell lock, to verify compatible MXC startup
and request cleanup. Do not rerun the browser, network, or lifecycle matrix
for this slice.

**Native executor binding result at `3a3a77e`: 3 passed, 0 failed,
exit `0`.** The pinned image was held against write and rename until
release; unpinned bytes and wrong names were refused. The internal MXC
launch also passed without the outer PowerShell lock: the workload could
not open the protected project/profile paths or list the staging area,
output remained bounded, and no request remained. This verifies native
image binding and launch, not installation trust or frontend opt-in.

### B. Implement NTFS tools and shared path identity

Bind access to a verified project root. Use filesystem-aware identity for
scope and Helper reservations; string normalization or a prefix check alone
is not sufficient. Handle or explicitly refuse unsupported path types rather
than inferring Unix behavior from a translated path.

The initial `nxa-windows::ntfs` slice binds a fixed local NTFS root and
opens regular files read-only by walking literal components relative to
live directory handles (at most 256 components per path). It rejects
reparse points, stream syntax, absolute child paths, and device paths.
Handle snapshots provide volume/file identity, link count, and change
indicators; replacement preflight rejects
anything other than a single live, non-read-only link. Directory handles
deny delete sharing while held. Keep bindings short-lived; they do not
prevent independent content edits, implement protected-path decisions,
or make a checked stamp sufficient to commit a replacement.

New files can be published without overwriting an existing name. The
primitive creates an exclusive staging file in the bound parent, writes
and flushes it, and then checks the caller's commit admission before
renaming by handle without replacement. Existing names, including aliases,
are left alone; a target created after staging wins. Cleanup uses only the
staging handle and reports unconfirmed cleanup. Short names of the form
`N` + seven hex digits + `.NXA` are reserved for staging in bound child
paths. No ACLs on existing files are changed. This is not a crash recovery
protocol: an interrupted process can leave a staging entry, and a later
cancellation does not undo a published file.

**Directory listing and actual names.** A
directory scan uses its own handle and cursor, and accepts any caller
limit of at least 1. The caller owns the budget. Filtered reparse points,
reserved staging names, and unsupported
name spellings still consume the scan budget; only `.` and `..` do not.
`truncated` means at least one additional raw entry was observed. The
listing is not a concurrent snapshot or a protected-path filter.

The actual-name query uses the opened file's normalized NTFS name and
checks the name against the retained parent and root. It reopens the
reported leaf relative to that parent and compares file identity, so a
detected name swap is refused. It preserves path spelling rather than
folding case or treating two hard links as one directory entry. The
result is an observation, not a lock or a policy decision.

Run the two test targets in one invocation, on native x64 Windows with
a fixed NTFS temporary directory not reached through a junction:

```powershell
cargo test -p nxa-windows --target x86_64-pc-windows-msvc --locked --lib --test ntfs -- --nocapture --test-threads=1 --skip replace::
```

| Group | Cases covered in this batch |
| --- | --- |
| Parser checks (5) | Three path syntax cases and two directory page decoding cases, including malformed extents. |
| Listing (5) | Independent root and nested-directory cases, empty directory, exact limit vs. truncation, independent cursors, multiple native pages, and filtered entries still consuming the budget. |
| Actual names (5) | Case and Unicode, different hard-link names with one file ID, an old handle after a cross-parent move, a path exceeding the initial name buffer, and an observed 8.3 alias. |
| Existing NTFS regression (9) | Handle-bound reading, junction and hard-link checks, no-clobber creation, a late collision, and admission-denial cleanup. |

Keep the complete per-test output. `8.3 control: BLOCKED` means that the
volume did not give the fixture a distinct short name; it is not evidence
that short-name resolution passed. Do not enable short names or change
filesystem settings to make the probe pass. The known replacement
diagnostics are explicitly excluded; no AppContainer, MXC, elevated
shell, or network endpoints are needed.

**Listing batch result (2026-12-03).** A non-elevated Windows 11 25H2 build
`26200.9711` host at commit `729b81b` ran the command: 5 parser tests and
18 NTFS tests, with 17 passing and 6 failing; 11 `replace::` cases were
skipped. The 9 existing NTFS regression cases and the three `actual_path`
tests passed. Six listing cases failed at the same step:

```text
reopen bound NTFS directory for listing: Access is denied. (os error 5)
```

- `listing::enumeration_crosses_native_page_boundaries`
- `listing::enumeration_is_bounded_and_restarts_on_each_call`
- `listing::filtered_entries_consume_budget_but_do_not_expose_reparse_or_staging_names`
- `listing::lists_actual_spelling_and_entry_kind_in_root_and_subdirectory`
- `listing::long_path_resolves_and_lists_with_a_grown_name_buffer`
- `listing::short_name_alias_if_available_resolves_to_the_long_name`

No `8.3 control` line was emitted. The short-name case failed at the reopen
step before reaching either `8.3 control: PASS` or `8.3 control: BLOCKED`.
No fixture directories were left behind.

**Listing follow-up result (2026-12-03).** The listing handle now
requests `FILE_LIST_DIRECTORY` when opened from a retained parent
directory handle, rather than asking `ReOpenFile` to change the access of
a traverse-only handle. For a root scan, the new handle must match the
original root file ID. Ancestors still require traverse access only;
the scan handle is new, so each scan gets a fresh cursor. An open error
identifies the root or nested path, separately from enumeration errors.
The previous error's exact cause was not established; there is no
new ACL requirement on ancestor directories and no fallback.

The command above now runs 24 tests (5 parser, 19 NTFS). Root and nested
listing have separate tests and ordinary host listing positive controls.
The long-path test logs name resolution before it lists; the 8.3 test
reports alias resolution separately from directory listing and still
checks the long name listing when a short alias is absent. Keep both
8.3 lines and any root/child open or enumeration errors.

A non-elevated Windows 11 25H2 build `26200.9711` host at commit `9e91e7f`
ran the command: 5 parser tests and 19 NTFS tests, all 24 passed; 11
`replace::` cases were skipped. No root or nested directory open errors and
no enumeration errors occurred. The long-path actual-name check passed, and
the short-name case reported:

```text
8.3 control: PASS (alias resolved to the long name)
8.3 listing: PASS (returned the long name only)
```

The root and nested host listing positive controls passed, and all six
previously failing listing cases now pass. No fixture directories were left
behind.

**Windows project read registration (pending native results).**
`nxa-tools::project_read_tools` registers only `host_read` and `host_list`
for the Windows x64 MSVC target. It is callable at the tool-registration
boundary but is not wired into the desktop app, server, or TUI. Reads and
listings accept only supported project-relative paths; `.` lists the root.
Windows owns its paging and validation implementation; the Unix file
tools keep their existing implementation, including Linux builds in WSL.
The configured project and `USERPROFILE` must bind to fixed NTFS
directories. Each call rebinds and checks their file IDs and normalized
volume paths; the registration itself does not hold a directory open.

Before returning data, the adapters check the handle-derived spellings
and object IDs against the known project and profile credential paths.
A known path that cannot be inspected without following a reparse point
fails the call closed. Reads refuse multiply-linked files and recheck the
opened file's name and stamp before returning a bounded UTF-8 page.
Listings inspect each returned entry through the bound listing handle,
omit inaccessible or protected entries, and scan at most the configured
limit. The file system can still change after
the final observation; this is not a snapshot or a sandbox.

Run the native primitive regressions and tool-port tests in one batch,
without rerunning the previously classified replacement or sandbox cases:

```powershell
cargo test -p nxa-windows -p nxa-tools --target x86_64-pc-windows-msvc --locked --lib --test ntfs --test behavior -- --nocapture --test-threads=1 --skip replace::
```

The tool tests use fresh disposable directories and a child-only synthetic
`USERPROFILE`, not the operator's credential files. Expect 34 tests across
both packages (5 path, 21 NTFS, 8 tool-port) and keep the complete output.
The batch covers registration/classification, byte paging and output
limits, reserved stage names, protected names and aliases, a project
inside a protected home directory, junctions, same-name file replacement
and project/profile replacement, malformed input, cancellation, and
deadlines. The short-name case first verifies that the primitive opens the
protected alias and recovers its long name, then checks tool denial.
`protected 8.3 alias: BLOCKED` means no distinct alias was available on
that volume; do not change host settings to make it pass.

**Native tool-port result.** On `1ca7e2f`, the operator reported all 34
tests passing, including the protected 8.3 alias check. This result covers
only NTFS primitives and the `host_read`/`host_list` registration.

**Native result (2026-12-03).** A non-elevated Windows 11 25H2 build
`26200.9711` host at commit `f10f44d` ran the library and `ntfs` tests:
3 path unit tests and 9 NTFS integration tests passed. The fixtures covered
Unicode handle-bound reads, live ancestor bindings, junction rejection,
read-only and aliased replacement refusal, complete staged publication,
late-name collision refusal, admission-denial cleanup, and preservation of
existing entries and outside hard links. No fixture directories were left
behind. That baseline predates directory listing, actual-name policy, and
tool dispatch. Stale-match
replacement and replacement metadata preservation remain unimplemented.
This does not change the `host_exec` gate.

**Existing-file replacement: test-only comparison.** The 11 `replace::`
cases use temporary files, with one explicitly different DACL and named
stream as metadata controls.

| Test group | What it verifies |
| --- | --- |
| Strict `ReplaceFileW` with a backup | Whether the replacement inherits the distinct DACL, creation time, and named-stream bytes, and whether the final and backup names have the expected file IDs and contents. This does not verify all security and NTFS metadata. |
| Target opened without delete sharing | Whether both `ReplaceFileW` and `FileRenameInformationEx` refuse to replace the guarded object and leave target, stage, and stream unchanged. |
| Target opened with delete sharing | Whether a POSIX-style rename can publish over an open target and leave the held handle reading the old object. |
| Target name changes after observation | With the original handle still denying write opens but permitting delete sharing, a controlled rename and recreation changes the target name's file ID. Each replacement API is called against that name in its own fixture. A passing diagnostic shows that it replaced the new object, **not** that it enforced an expected-object check. |
| Exact-match precommit checks | Changed bytes at the same ID, size, and last-write time are rejected independently of identical bytes at a different file ID. Both are denied before admission. |
| Admission revoked | A matching target reaches the test admission callback while the target guard still denies competing writes. The callback denies the operation. The stage is deleted by handle and the target ID, bytes, DACL and named stream are unchanged. |

**Replacement comparison result (2026-12-03).** A non-elevated Windows 11
25H2 build `26200.9711` host at commit `4ad1a10` ran the command above:
3 path unit tests and 18 NTFS integration tests, with 20 passing and 1
failing. The failing case was
`replace::replace_file_preserves_fixture_dacl_and_named_stream`, which
returned `Access is denied` (OS error 5) and reproduced on a focused rerun.
The other eight replacement diagnostics passed: no-delete-sharing refusal for
both APIs, delete-sharing `RenameEx`, current-entry behavior after a rename,
stale identity and stale bytes precommit refusal, and admission-revocation
cleanup. No fixture directories were left behind.

**Focused error-5 follow-up result (2026-12-03).** Rerun only the three
metadata controls in one command:

```powershell
cargo test -p nxa-windows --target x86_64-pc-windows-msvc --locked --test ntfs replace::replace_file_preserves_ -- --nocapture --test-threads=1
```

All three use a named stream, a distinct creation time, and a backup with
strict `ReplaceFileW` flags. They differ in target DACL: the original
protected `Owner Rights` fixture, an ordinarily inherited DACL, and a
protected DACL granting the fixture's actual owner SID directly. None
changes the DACL on an existing checkout. Errors identify setup, a
specific metadata operation, or the replacement call itself. Separate
target and stage access opens report the documented access masks without
keeping extra handles open during replacement. If the API fails, log
which synthetic objects, bytes, and streams are left at the target,
stage, and backup names, without retrying. Keep all three results and
their diagnostics; a passing control does not set the other controls to
pass or demonstrate a conditional replacement.

A non-elevated Windows 11 25H2 build `26200.9711` host at commit `1a377d8`
ran the three controls: 0 passed, 3 failed.

| Control | Result | Evidence |
| --- | --- | --- |
| Explicit owner DACL | **Fail** | Setup: `SetSecurityInfo: Access is denied` (OS error 5). |
| Fixture DACL | **Fail** | Setup: `SetSecurityInfo: Access is denied` (OS error 5). |
| Inherited DACL | **Fail** | Target and stage access opens passed; `published DACL differs from the original`. |

The two protected-DACL controls failed before `ReplaceFileW` was called
because the non-elevated test could not set the target fixture DACL. The
inherited control completed the access opens but the published DACL did not
match the original. The other replacement cases were not rerun at `1a377d8`.
No fixture directories were left behind.

**Inherited-DACL breakdown (`3d13e69`, operator-reported).** Rerun just the
inherited case without elevation or fixture ACL changes:

```powershell
cargo test -p nxa-windows --target x86_64-pc-windows-msvc --locked --test ntfs replace::replace_file_preserves_inherited_dacl_and_named_stream -- --exact --nocapture
```

On a raw mismatch, the diagnostic compares the original, stage,
published file, and backup. It logs descriptor control bits, DACL
presence, ACL revision and sizes, and compares full access control
entries (ACEs) both in order and as a multiset. Changed slots report
only ACE type, flags, size, and whether the body matched; no SID or
ACE body is printed. Creation time and named-stream results are
reported even when the DACL comparison fails.

Equal entries with different control bits or sizes narrow the difference
to descriptor or ACL metadata. Equal multisets with different order are
not evidence of equivalent permissions. The raw comparison still gates
the test, and none of these diagnostics establishes effective access or
an identity-bound replacement.

The inherited case still failed raw DACL equality. All four sampled
target/stage access opens passed. The original, stage, and backup DACL
snapshots were byte-identical. In the published snapshot:

- The descriptor control changed from `0x8004` to `0x8404`, adding
  `SE_DACL_AUTO_INHERITED` (`0x0400`).
- The ACL revision (`2`), size (`88` bytes), and count (`3` ACEs) matched.
  Every ACE stayed at the same index with the same type, size, and body,
  but its flags changed from `0x00` to `0x10` (`INHERITED_ACE`).
- The original creation time and named-stream contents were preserved.

This localizes the observed difference to inheritance metadata, not the
ACE bodies. It does not establish equivalent behavior after a parent
DACL change. Keep the strict comparison and do not rerun the same
fixture without a new question to answer; the destination-identity gap
is independent of the metadata result.

[ReplaceFileW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew)
reopens the target by name, and its documented failures can leave partial
namespace or metadata changes. Do not retry blindly. A
[handle-based superseding rename](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntifs/ns-ntifs-_file_rename_information)
binds the stage, not the identity of the target. Calling either after a
separate name check is not an atomic conditional replacement. Writing
through the original handle would retain its identity, but would expose
partial bytes on a failed in-place write. Do not substitute that for
staged publication or adopt [transactional NTFS](https://learn.microsoft.com/en-us/windows/win32/fileio/deprecation-of-txf)
as a new dependency.

The three precommit fixtures discard the stage by handle and never call a
replacement API. They demonstrate safe refusal, **not** a conditional
commit. All three strict `ReplaceFileW` metadata controls still fail, so keep
existing-file replacement and patch out of tool dispatch until a design can
both preserve supported metadata and reject stale targets at commit without
opening an unguarded replacement window.

Windows Beta exposes `host_write` for **new files only**. Selecting the
workspace in the desktop app authorizes automatic creation in normal runs;
the standalone strict server still asks, and Read only blocks creation.
The port enforces the bound NTFS checkout and no-clobber
publication. The focused native test
`runtime_host_write_is_automatic_but_respects_read_only_and_no_clobber` uses the
production port and an offline provider. The
[packaged acceptance fixture](../../packaging/windows/README.md#test-provider-without-a-real-account)
also tests Read only, automatic creation and overwrite refusal through the
Web UI. Neither test is an acceptance gate for `host_patch` or
existing-file replacement.

- [ ] Port scoped Skills. Bounded native read/list/search, authenticated
      `@` project browsing and project-image access are implemented.
      Search and previews reuse the protected read boundary; verify the
      latest composition on Windows. Retain coverage for spaces, Unicode,
      long paths, drive boundaries, case aliases, links, reparse points and
      device/UNC paths.
- [ ] Add write/patch with the existing no-clobber, exact-match, and stale
      content guarantees. Verify concurrent edits, hard links, locked files,
      replacement failures and cleanup, and preservation of supported
      metadata. Do not weaken guarantees for existing Unix tools.
- [ ] Exercise development, strict, and read-only policy using the same Windows
      path identity at approval and dispatch. Demonstrate that an Edit Helper
      can patch its assigned files only, aliases cannot bypass reservations,
      and revocation cannot grant a new commit. Reservations are not OS locks
      against independent writers.
- [ ] Integrate the proven executor with `host_exec` and command plugins,
      including literal structured input, session-mode process ownership,
      revocation, timeout, and cleanup. Keep approved argument boundaries
      intact when launching native programs; do not add an implicit shell.

### C. Bring up persistence and native frontend composition

After the MXC network mapping is verified, prefer the existing
Server → Web path for real frontend acceptance if Server can start
natively on Windows. Record that baseline before the Server Bootstrap
extraction in task 17.

#### Native Server and embedded Web startup

This startup slice keeps the existing loopback Server and Web assets.
Use `--tools real --strict-tools` on Windows to expose only `host_read`
and `host_list` under one startup NTFS workspace. The workspace is bound
without following reparse points; broad profile roots and overlap with
private application data are refused. The Server requires a bearer for
real tools and still applies its existing Host and Origin checks.

The Windows read/list mode has no command executor, so `/projects`
reports `network_access: null`. Development, container, project catalog
changes, project images/browsing, Skills, Helpers, plugins, Web config
edits and `--session-store` are not enabled in this slice. The Server may
read explicitly selected config; it does not fall back to path-based
private persistence. `--tools fake` remains an explicitly scripted demo.

Run the narrowly scoped native batch with ordinary stable Rust:

```powershell
cargo test -p nxa-server --target x86_64-pc-windows-msvc --locked --test behavior windows_native:: -- --nocapture
```

The tests spawn the actual Server binary on loopback. They check readiness
and embedded assets, bearer gating, default workspace selection, real
NTFS read data in SSE using the scripted provider, and absence of write
dispatch. They also check that unsupported startup modes and an
overbroad workspace are refused. No MXC executor, browser driver, live
provider or external network is used. A pass establishes the native
read/list Server baseline; browser-driven MXC approval, command
execution, and network acceptance are still separate.

For a browser smoke check, put a synthetic file `a` in a disposable NTFS
checkout, supply a fresh 64-hex-character bearer through the environment
variable named by `--auth-token-env`, and start the same binary with
`--tools real --strict-tools --tools-root <checkout>`. Open the printed
loopback URL, enter the bearer, choose the startup workspace, and submit
a demo task. Expect the Windows read/list-only label and the contents of
`a` in the tool result; the scripted write must not create `b`.

**Initial native Server result at `e7f283b`: 1 passed, 1 failed.**
Unsupported startup modes were refused as expected. The positive case
exited before readiness with a generic workspace permission denial;
HTTP/SSE and NTFS tool dispatch were not reached. The follow-up provides
an existing Local AppData directory for the synthetic profile and
distinguishes profile overlap, checkout identity revalidation, private
data overlap, and failure to check the Known Folder. Rerun only
`windows_native::` to verify the fix; no read boundary has been relaxed.

**Native follow-up at `423c62d`: 1 passed, 1 failed.** Windows Server
started in authenticated read/list mode and the test reached
`POST /sessions`, which returned HTTP `500` because session creation
still read entropy from Unix `/dev/urandom`. Run/SSE and the NTFS read
were not reached. The fix obtains 128 bits from Windows' system CSPRNG
through `nxa-windows`, with the same session ID format and no fallback.
The next `windows_native::` rerun also checks that two sessions receive
distinct IDs in the existing format.

**Native result at `0104713` (2026-12-04).** Both Windows Server cases passed
in 0.54s with exit `0`. The Server started in authenticated read/list mode,
and the positive case completed the embedded-Web, bearer, workspace, SSE,
and NTFS read checks. The demo run reported `outcome=Completed`, `turns=2`,
`calls=2`, and `terminal_delivery=Sent`; the scripted write dispatch remained
absent. The session-ID fix used Windows system entropy, and the rerun checked
distinct IDs. `unavailable_modes_fail_before_listening` also passed. No
cleanup warning or fixture directory remained. This establishes the native
read/list Server baseline only; browser-driven MXC approval, command
execution, and network acceptance remain separate.

**Browser follow-up at `fd52cc3`: UI acceptance failed.** The operator
authenticated, selected Startup workspace and Demo, and completed a
run. SSE confirmed `host_read` returned the synthetic file contents
and the unregistered write was denied without approval or a `b` file.
The browser showed assistant text but not the Windows mode or tool
activity. The Web fix shows a non-switchable Windows read/list label,
exposes read/list results in expandable cards in that mode, and shows
a generic denied card for calls without a start event. Such an event
does not carry the tool name; the UI does not infer it. Rerun the
browser smoke only and expand the read card; this does not reopen
the proven native Server baseline.

**Browser follow-up result at `7c69def` (2026-12-04).** The rebuilt Server
passed the browser smoke. The page showed a non-switchable
`Windows read/list only` label and two tool cards:

```text
Tool not run / Denied / unknown tool
host_read a / Completed
```

Expanding the read card showed:

```text
OUTPUT
nxa-web-smoke-ok
Effect: KnownNotApplied
Evidence: HostObserved
```

The run ended `Completed`; no write approval appeared, and the scripted
write did not create `b`. The Server was stopped and the disposable smoke
directory removed. This closes the UI-acceptance gap without reopening the
native Server baseline.

**Private NTFS storage primitives.**
`nxa-windows::ntfs::PrivateDirectory` takes a host-selected, existing local
NTFS parent and manages one directory beneath it. It assigns an explicit,
non-inheriting DACL with one allow entry for the process user at creation,
then verifies owner and DACL by handle. Existing nonconforming entries
are rejected, not repaired. The data API only reads bounded, single-link
regular files and publishes new files without clobbering a name. It verifies
the stage before writing the payload. This is not encryption or isolation
from same-user processes or privileged administrators.

This slice neither selects the default app-data location nor wires config,
credentials, or session history. Updates to existing files, writer locking,
and crash/recovery guarantees remain separate work; no replacement guarantee
is inferred from new-file publication.

Run the native private-storage matrix and unaffected NTFS regressions in
one non-elevated PowerShell batch:

```powershell
cargo test -p nxa-windows --target x86_64-pc-windows-msvc --locked --lib --test ntfs -- --nocapture --test-threads=1 --skip replace::
```

At `67137f0`, the Windows library process crashed in the private-storage
collision test with `0xc0000005` (also reproduced in isolation). The batch
did not reach the NTFS integration target. The operator removed both
leftover disposable fixtures. Review found that the private owner query
passed null for the required `GetSecurityDescriptorOwner` defaulted-owner
output. The follow-up supplies both output slots, tests the owner query
directly, and logs collision milestones without recording fixture paths or
data. Native verification of the fix is recorded below.

The batch contains 31 tests: 10 library tests (3 path, 2 directory parser,
5 private storage) and 21 NTFS regressions. Keep any creation/validation
errors and cleanup diagnostics.
The ACL and namespace controls affect only disposable synthetic fixtures;
the command does not run sandbox or replacement experiments.

**Private-storage native result (2026-12-03).** At `e83b970`, the 31-test
batch passed: 10 library tests and 21 NTFS regressions, with 11 `replace::`
cases skipped. The collision case emitted all four milestones and completed
cleanup; the explicit-owner, broad-parent, hard-link, reserved-name,
junction, listing, and 8.3 checks also passed. No fixture directories were
left behind.

**Private NTFS single writer.**
`PrivateDirectory::try_writer` holds an exclusive, non-inheritable NTFS
handle to the private `NXA.LCK` file. The file is not removed on unlock:
the handle owns the lock, not the existence of the name. A competing
write open reports busy, and broad ACLs, hard links and nonempty lock
files are rejected without changing them. `PrivateWriter` is required
to publish a new data file. Reading published files does not require
the writer guard. This coordinates cooperating store writers; it does
not exclude unrelated programs running as the same user from editing
data files.

Run the same non-elevated batch above once for this change. The batch
contains 34 tests (13 library, 21 NTFS). The three new tests check normal
release, invalid lock objects, and cross-process refusal followed by
reacquisition after TerminateProcess. Keep both `private writer:` lines and
any cleanup errors.

**Single-writer native result (2026-12-03).** At `1db11d2`, all 34 tests
passed: 13 library and 21 NTFS, with 11 `replace::` cases skipped. Both
writer lines appeared:

```text
private writer: competing process refused
private writer: reacquired after termination
```

The normal-release and invalid-lock-object tests also passed. No cleanup
errors or fixture directories remained. This is lock recovery only, not
evidence of journal or snapshot durability. Existing-file updates, actual
config/session integration, and restore/replay validation remain open.

**Windows application-data placement.**
`nxa-windows::app_data::AppData` resolves the current user's
`FOLDERID_LocalAppData` through the Windows Shell. It does not trust an
environment override, create the OS folder, or fall back to a project or
temporary location. Under that existing fixed NTFS folder it binds the
app-owned `nxa` directory and lazily opens private `config`, `sessions`,
`logs`, or `webview` children by handle, each with its own writer guard.
Project overlap in either direction is rejected using bound directory
identities and ancestry, including mixed-case paths. Reparse targets
and uninspectable or non-private app directories are refused.

These locations are callable from the host boundary only, not yet used
by config, session, logging, or WebView code. Third-party writes (such as
WebView-created files) have not been validated for private ACLs. Future
frontends must check placement for each selected project before use.

Run the non-elevated native batch above once: the batch contains 38 tests
(17 library, 21 NTFS). The only real-profile check resolves and binds the
current user's Local AppData without provisioning `nxa`. All directory
creation, lock use, and junction fixtures are confined to disposable
synthetic trees.

**Application-data native result (2026-12-03).** At `91d82c2`, all 38 tests
passed: 17 library and 21 NTFS, with 11 `replace::` cases skipped. The
real-profile check reported:

```text
app data: current-user Local AppData bound without provisioning
```

Lazy app-area binding, overlap refusal in both directions, and redirected
root/area refusal also passed. No cleanup errors or fixture directories
remained.

**Managed Windows provider configuration.**
`nxa-config::WindowsConfigStore` binds the private Local AppData `config`
area for a selected project and owns its `config.json` document. It uses
the existing provider/model JSON parser, revisions, and size limit.
Only an absent file is treated as missing; invalid documents and unsafe
entries return errors. Initialization uses the private writer guard and
no-clobber publication; saving over an existing document is not enabled.

Windows path-based saves (including sidecars) and stored-secret file
operations fail closed; environment references still resolve on demand.
Explicit path-based provider configuration reads remain available for
read-only use. There is no implicit path-based default on Windows; a
future frontend must opt into the managed store. No CLI, server, TUI,
stored-credential, or session integration is implied.

Run both affected Windows packages once from the checkout:

```powershell
cargo test -p nxa-config -p nxa-windows --target x86_64-pc-windows-msvc --locked --lib --test ntfs -- --nocapture --test-threads=1 --skip replace::
```

The five new `store::windows_store::tests` cases use only disposable
synthetic configuration and cover first save and reopen, refusal to
overwrite, parser and byte limits, writer contention, hard links, and
legacy path refusal. The 38 NTFS library/integration regressions remain
in the batch. No real credentials or configured profiles are used.

**Managed Windows configuration native result (2026-12-03).** At `eb40dfd`,
the batch passed 69 tests: 31 `nxa-config` library tests, 17 `nxa-windows`
library tests, and 21 NTFS tests; 11 `replace::` cases were skipped. The
five new windows-store cases passed:

- `busy_writer_prevents_initialization_until_released`
- `hard_linked_config_is_an_error_not_an_absent_document`
- `initial_save_round_trips_and_never_replaces`
- `legacy_paths_cannot_write_or_read_stored_secrets`
- `private_documents_still_enforce_encoding_revision_and_size_limits`

No cleanup errors or fixture directories remained.

**Managed Windows initial session snapshots.**
`nxa-session::WindowsSessionSnapshots` binds the private Local AppData
`sessions` area. It can publish one complete, bounded initial snapshot
per validated session ID and load only a requested ID. It reuses the
current snapshot format, validates the embedded identity and contiguous
source history, and uses case-preserving ID encoding to avoid NTFS
case-folding collisions. A competing writer or existing snapshot refuses
publication, and unsafe or invalid files do not become missing history.

The adapter returns inert history and rejects persisted intent/outcome
records in this initial-only path. It does not implement `SessionStore`,
replay operations, restore approvals, enumerate history, append journals,
replace files, or promise crash durability. The old path-based Windows
stores remain unavailable. Unix store behavior is unchanged.

Run the non-elevated native batch once for this increment:

```powershell
cargo test -p nxa-session -p nxa-windows --target x86_64-pc-windows-msvc --locked --lib --test ntfs -- --nocapture --test-threads=1 --skip replace::
```

The batch contains 47 tests: 9 `nxa-session` library tests (4 shared codec
checks and 5 Windows snapshot cases) plus 38 Windows/NTFS checks. Session
fixtures use synthetic history only; keep errors and cleanup output.

**Initial session snapshot native result (2026-12-03).** At `fed746d`, all
47 tests passed: 9 `nxa-session` library tests, 17 `nxa-windows` library
tests, and 21 NTFS tests, with 11 `replace::` cases skipped. The five
Windows snapshot cases passed, including busy-writer and oversized-snapshot
refusal, ordered inert reopen without replacement, selected-load filtering,
wrong-identity and operation-record refusal, and old path-based store
unavailability. No cleanup errors or fixture directories remained.

**Managed Windows source-only journal.**
`WindowsSessionSnapshots::append_sources` adds bounded contiguous
`source_batch` lines to the selected session's private journal. First
publication is no-clobber. Later appends validate existing bytes on a
single exclusive NTFS file handle and flush after writing. The initial
snapshot is neither replaced nor rewritten. `recover` loads only the
selected initial checkpoint and complete journal lines, rejects invalid
complete lines and orphan journals, and explicitly flags an incomplete
final line. It does not truncate the file or allow further appends with
an unresolved tail. `load` still reads only the initial snapshot.

This is source history only, not a runtime `SessionStore`. Operation
intents/outcomes, dispatch admission, runtime restoration, automatic
checkpoint saves, and file replacement remain disabled. An incomplete
line fixture checks recovery semantics, not power-loss durability; native
success does not establish crash-durable acknowledgement.

Run the same non-elevated `nxa-session` / `nxa-windows` batch above once.
The batch contains 53 tests (13 session library, 19 Windows library,
21 NTFS), with the same 11 `replace::` exclusions. The six new cases cover
handle-bound append and stale/unsafe target refusal, selected history
reopen and writer contention, incomplete and invalid complete records,
and orphan refusal. All writes use disposable synthetic fixtures.

**Source journal native result (2026-12-03).** At `2fa27be`, all 53 tests
passed. The new session journal cases covered append/reopen without
rewriting the initial snapshot, incomplete-tail reporting without further
appends, corrupt complete lines and non-source records, and orphan-journal
refusal. The new private-NTFS cases covered byte-checked append with stable
file identity and refusal of shared opens and hard links. No cleanup errors
or fixture directories remained. This remains source-history recovery, not
power-loss durability.

**Managed Windows operation evidence journal.**
`WindowsSessionSnapshots` records typed tool intents and outcomes in a
separate private operation journal. Records are bound to the selected
session and correlated by run/call identity. Identical records do not
rewrite the journal; conflicts and outcomes without a preceding intent
are refused. A bounded outcome is reserved for each pending intent.
Recovery returns tool identity and observed outcomes, without exposing
historical arguments or approval scope through this API. An unmatched
intent has unconfirmed effects; an incomplete final line blocks further
writes to this journal, is reported explicitly, and is never repaired
automatically.

This is inert audit evidence, not a runtime `SessionStore` or a
durability receipt for dispatch. It does not replay operation records,
restore grants, or publish a new checkpoint. The independent source
journal and initial snapshot format are unchanged.

Run the same non-elevated `nxa-session` / `nxa-windows` batch above once.
The batch contains 58 tests (18 session library, 19 Windows library,
21 NTFS), with 11 `replace::` cases excluded. Five new operation cases
exercise evidence and uncertainty, duplicate/conflict handling, writer
contention, incomplete and invalid records, cross-session refusal, and
outcome capacity. All writes use disposable synthetic fixtures.

**Operation evidence native result (2026-12-03).** At `32e831c`, all 58
tests passed: 18 `nxa-session` library tests, 19 `nxa-windows` library
tests, and 21 NTFS tests, with 11 `replace::` cases skipped. The five new
operation cases covered incomplete outcomes blocking further writes,
orphan/corrupt/cross-session refusal, reserved outcome capacity, evidence
reopen without old arguments or approval scope, and unchanged journals on
duplicate/conflict or writer contention. No cleanup errors or fixture
directories remained. This is still inert audit evidence, not a dispatch
durability receipt.

- [ ] Select per-user Windows locations for config, saved sessions, logs and
      WebView data; keep them outside project roots. Enforce private Windows
      ACLs on creation and replacement, and avoid unsafe reparse targets.
      Validate concurrent writer refusal, journal recovery, and restore with
      no replay or restored approvals. Do not substitute an unprotected file
      if private storage cannot be opened.
- [ ] Keep existing configuration and credential formats unless a separately
      reviewed change is required. Validate environment references, stored
      keys, and absence of secrets in child environments, URLs, logs, and
      diagnostics. Verify HTTPS against controlled positive and negative
      certificate cases; do not disable verification or rely on a developer's
      PATH for packaged TLS.
- [ ] Build native CLI, TUI and `nxa-server`. Validate Windows Terminal
      rendering, input, cancellation, clipboard behavior, and terminal
      restoration. Verify authenticated loopback HTTP/SSE, project selection,
      approval, and saved-session flows using local fixtures. Keep shared Web
      changes small and only where platform integration requires them.

### D. Validate the optional container path separately

The current [workload recipe](../../containers/workload/Dockerfile) is pinned
to arm64. The host implementation also has Unix-specific process and socket
assumptions. These are separate from the native command sandbox.

- [ ] Provide reviewed, digest-pinned amd64 gateway/workload inputs where
      needed; preserve the existing worker protocol, image selection, and
      lifecycle limits. Do not replace the existing macOS/Linux recipes.
- [ ] Select and validate a supported local Docker engine configuration.
      Verify trusted engine selection, Windows project bind behavior,
      worker readiness, cleanup/quarantine, and end-to-end file and command
      effects. Do not weaken local-engine checks or expose the Docker socket
      to model commands.
- [ ] Validate the declared gateway behavior with controlled network
      fixtures, including online/offline modes and host/LAN and metadata
      restrictions. Follow the existing
      [container validation notes](../../containers/README.md#validation-status)
      and record Windows-specific limits. Keep the experimental label; a
      passing workload does not establish general isolation.

### E. Package and verify the Windows release

#### Separate MXC component for Windows Beta

The base Windows download does not carry the MXC SDK. Normal Windows Beta
startup will fetch the compatible component from a fixed nxa GitHub Release
when it is not already installed. The release tag, asset name and expected
archive digest must be pinned by the distributing nxa build, not selected by
`latest`, a remote manifest, the project, or a tool call. Reuse a verified
local installation for offline startup. A missing or invalid component that
cannot be obtained or installed blocks startup with a diagnostic and a retry
path; it does not silently enter the read/list-only validation mode. The
component acquisition API is called by the explicit Server Beta mode.

Candidate asset: `nxa-mxc-1.1.0-x86_64-pc-windows-msvc.zip`, built without
installing npm or executing the upstream image:

```sh
python3 scripts/package-windows-mxc.py /path/to/mxc-sdk-1.1.0.tgz --output-dir dist
```

For release preparation, manually download the pinned
[Microsoft npm archive](https://registry.npmjs.org/@microsoft/mxc-sdk/-/mxc-sdk-1.1.0.tgz).
Microsoft also provides
[`mxc-release-binaries.zip`](https://github.com/microsoft/mxc/releases/download/v1.1.0/mxc-release-binaries.zip)
on its [v1.1.0 release page](https://github.com/microsoft/mxc/releases/tag/v1.1.0).
It is a multi-binary archive, not a standalone EXE download. Its
`x64/wxc-exec.exe` has SHA-256
`cb8f9253a2288bbb5e980d63216068ea3b640ebaf845ba3fccc0d3fe822f7a0d`
and is **not** the pinned npm binary. For manual nxa validation, extract
`package/bin/x64/wxc-exec.exe` from the npm archive and verify SHA-256
`6d466c6b0109bab4bcace6738e11f886d801ea977346db49707488fcbd3afc8a`.
The packer accepts only the pinned npm archive; neither Microsoft link
is downloaded automatically or used as a runtime fallback for the nxa
GitHub Release. The packer verifies the archive and x64 executable against
embedded pins. It writes a deterministic ZIP with `wxc-exec.exe`, the
upstream MIT `LICENSE.md`, and a provenance and file-hash manifest; it never
publishes. Record the resulting archive digest for the selected build;
do not assume identical Deflate output across compression toolchains.
Static PE and delay-load import inspection of the pinned binary
showed Windows system libraries/API sets only, including a delay import for
`winhvplatform.dll`, and no SDK companion DLL in these tables. This is not
evidence about all dynamic loads. Verify probe and launch from the installed
component directory on a clean native Windows host and review loaded
modules during packaged application acceptance, before promoting the
component for public Beta use. Preserve applicable upstream notices. Base
Windows, macOS, and Linux packages do not include this asset.

A local build from the official pinned archive produced a 4,483,093-byte
ZIP; a second build with the same toolchain was byte-identical. This is
candidate size evidence, not a published asset or a native launch result.
Retain that exact ZIP for the combined acceptance build: the
`nxa-windows/mxc-component` verifier checks the embedded archive digest
before opening it, accepts only the three bounded entries, and checks the
executor against the same pin used by the launcher.

The Windows `InstalledComponent` entry point wires that verifier into
the existing owner-only NTFS storage, under
`Local AppData\nxa\mxc-runtime-1.1.0`. It reuses a complete verified install
without calling the acquisition callback. With an exclusive writer, it
verifies any partial install and the entire incoming archive before
publishing missing files without replacement, with the EXE last. It
refuses changed files or unexpected entries (including DLLs) rather than
repairing them in place. No file from an incomplete installation is
handed to the launcher. This is a private cache, not protection against
arbitrary code already running as the same Windows user.

`InstalledComponent::open_release` supplies the WinHTTP fetch callback
for the exact
[`mxc-component-v1.1.0` asset](https://github.com/immane/nxa/releases/download/mxc-component-v1.1.0/nxa-mxc-1.1.0-x86_64-pc-windows-msvc.zip).
The release is not published yet. The host download uses Windows proxy
settings and standard TLS certificate validation, without origin
credentials or cookies. It allows at most one explicit HTTPS redirect to
`release-assets.githubusercontent.com`, with I/O timeouts and an 8 MiB
body limit. The ZIP still has to match the embedded digest before any
component files are installed. No Microsoft endpoint, model input, or
per-command network setting selects the download source.

The non-default `windows-exec-beta` command port binds the checkout, actual
Windows profile and system PowerShell before using this acquisition API.
The initial command shape is the full system PowerShell path followed by
`-NoLogo -NoProfile -NonInteractive -Command` and one script argument.
The tool checks the Runtime's run and command scope, keeps the operator's
network snapshot, and rejects caller-selected working directories, grants,
and network overrides. Its MXC policy denies the private `Local App Data`
application root, separate from the checkout. Native x64 MSVC Server
builds with `--features windows-beta` register the port only when
`--windows-beta --tools real --strict-tools --tools-root <checkout>` is
selected with authentication. The regular read/list entry point and
fixed internal fixture remain separate. The Web shows the Beta label,
hard-link limit, and actual operator network selection. This is path-based
only and does not satisfy the Stable object-aware gate.

For the authenticated Windows desktop handoff, **Auto in project** runs
the host-bound PowerShell port without per-command approval. **Read only**
denies it without launch or an approval card. The standalone strict
Server still requires exact-call approval. Runtime binds the same command
scope in both modes; the working directory is not a security boundary,
and MXC still enforces the configured filesystem and network grants.
`mxc-beta-probe.ps1 -RuntimeApproval` also covers Auto and Read only with
the internal offline MXC fixture; the packaged check covers the actual
desktop handoff and production port.

**Combined Windows acceptance.** Keep the candidate ZIP for the packaged
Windows application test; do not schedule a separate component-only run.
The initial Beta command port and component acquisition are wired into
the existing Server → Web path. Use the
[native package build](../../packaging/windows/README.md) or dispatch
**Windows port** with `package_desktop=true` for a validation ZIP and
checksum. Neither creates a public Release. Do not infer acceptance from
portable tests or a hosted build.
On a clean Windows 11 x64 host without the MXC SDK, start from the packaged
application EXE, not `cargo run` or a preinstalled executor. In one batch,
check first-run acquisition and verification, offline reuse, and clear
startup refusal if the required component cannot be verified or obtained.
From the packaged UI, check automatic command dispatch without an
approval card, Read only denial before launch, a permitted checkout write,
protected-path refusal, effective network policy for
commands and descendants, and cancellation with request cleanup. Use
synthetic data. Reuse the settled native fixture results rather than
repeating them. Record the application revision, Windows build, and
component digest together. A locally supplied fixture does not validate
the actual GitHub Release download.

The first operator run reached an authenticated Windows Beta workspace
with the `Demo script` selected. That shows desktop startup, not live
provider or command acceptance. The
[loopback provider fixture](../../packaging/windows/README.md#test-provider-without-a-real-account)
exercises real provider selection and the Auto/Read only paths without
credentials or an external account. The separate
[real HTTPS provider procedure](../../packaging/windows/README.md#try-a-real-https-model)
uses Schannel, an explicit provider/model JSON or a first private config,
and either an environment reference or a key saved through the existing
Web Providers form. Only the managed Windows store supports edits.
It publishes the provider document and separate credential map together
under a fresh name and retires the previous owner-only NTFS file by
handle. It never replaces an existing name; a process interrupted
between publication and retirement is reconciled under the writer
lock. This Windows-only snapshot envelope preserves the existing
provider JSON and key-map schemas; it is not a new export format.
Verify model streaming after relaunch and an automatic checkout workflow
together from the packaged app. Do not count the fixture reply as
verified cloud HTTPS.

The packaged desktop now binds the Runtime session store to the startup
checkout's NTFS identity and uses the private Windows source and operation
journals. Listing and deletion stay within that checkout's store;
interrupted deletion is reconciled under its writer lock. Restore reads
recorded source history, not operation evidence or approval state. The
last viewed session is saved separately in the same project store and
can reopen across loopback port changes. The selection does not open a
runtime or grant tool access, and the Server ignores it if the session
is no longer listed. Verify refresh, restart, automatic opening and
checkout switching in the latest packaged app; native acceptance is still
required.

**Package-layout diagnostic if the combined run fails to launch MXC.**
Transfer the candidate ZIP and its
build-reported SHA-256 to a clean Windows 11 x64 test host without the MXC
SDK installed. From the repository root in non-elevated 64-bit Windows
PowerShell, set `$zip` to the transferred ZIP and `$expected` to the digest
recorded by the trusted build (for the 4,483,093-byte candidate above:
`d68b7f612d9c73da85a42f91a20321d4c3c3499c72cdc74162be44d5bfcfc228`).

```powershell
$ErrorActionPreference = 'Stop'
if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $expected) {
    throw 'MXC component archive digest mismatch.'
}
$layout = Join-Path ([IO.Path]::GetTempPath()) ('nxa-mxc-component-' + [Guid]::NewGuid().ToString('N'))
if (Test-Path -LiteralPath $layout) { throw 'Component fixture path already exists.' }
New-Item -ItemType Directory -Path $layout | Out-Null
try {
    Expand-Archive -LiteralPath $zip -DestinationPath $layout
    & .\crates\nxa-windows\tests\fixtures\mxc-beta-probe.ps1 `
        -MxcExecutor (Join-Path $layout 'wxc-exec.exe') -ComponentLayout
} finally {
    [IO.Directory]::Delete($layout, $true)
}
```

Expect exactly one passing launch test: the Rust launcher must admit and
run the fixed offline workload from the three-file layout, deny the known
protected opens and staging listing, and leave no request behind. Record
the Windows build, ZIP digest, and test result. This does not rerun the
settled binding unit tests or network/lifecycle matrices, and is not a
loaded-module inventory. It establishes whether this candidate launches
without bundled DLLs on the tested host only.

The future installer must verify the archive before interpreting entries,
accept only the pinned inventory, and publish a complete private,
versioned installation outside project roots. It must not execute from
the download directory, search `PATH`, modify system settings, or change
Runtime authorization. Keep the Beta hard-link limitation in install and release
documentation; it does not change the Stable gate.

- [ ] Put a thin WebView2 launcher in `packaging/windows/`. Reuse the existing
      embedded Web UI and one-use desktop login flow. Use a trusted bundled
      server path, verify that the owned instance is ready, and keep server
      tokens out of command arguments, navigation URLs, and logs. Do not
      kill or adopt an unrelated listener to resolve a port conflict.
      Windows now has a [child readiness record and tray control](../../packaging/windows/README.md#desktop-shell-development).
      The tray embeds the existing green `>` icon. A native process owner
      now binds the packaged Server, passes the bearer via private stdin,
      and checks bounded readiness and one-use login. Its kill-on-close job
      is not a graceful tool cleanup receipt; confirm the job is compatible
      with MXC in the combined test. The `nxa.exe` build target wires the
      tray, project picker, and WebView2 to that owner. It requires the
      explicit `--windows-beta` Server mode and does not fall back to
      read/list-only Server. Include close-to-tray, reopen, Explorer
      restart, and exit cleanup in the packaged acceptance batch.
- [ ] Restrict embedded navigation to the local app origin; handle external
      links outside the privileged desktop surface. Verify native folder
      selection, close/reopen, logout, restart, and process cleanup. Use
      [WebView2 Evergreen](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution)
      as the candidate; detect a missing Runtime and report the requirement
      rather than silently downloading a dependency.
      The [window layer](../../packaging/windows/README.md#desktop-shell-development)
      now has origin checks and an Evergreen/static-loader build target.
      The launcher checks Evergreen before starting a Server and only
      offers the official download page if the Runtime is missing.
- [ ] Build an x64 archive for initial testing using the
      [portable packer](../../packaging/windows/README.md). Its fixed
      inventory is the paired `nxa.exe` and `nxa-server.exe`, a manifest,
      NXA and statically linked WebView2 Loader notices and startup
      instructions; MXC remains a separate asset. The native build entry
      point is ready but its output is not yet verified on Windows.
      Select the public installer format and signing approach separately.
      A checksum detects corruption; it is not a publisher signature.
- [ ] On a clean Windows 11 x64 system, verify install, first launch, upgrade,
      uninstall, and a supported recovery path. Preserve user data across
      normal upgrades and uninstalls. No machine-wide configuration changes
      or prerequisite installation without explicit user consent.

## 4. Development and validation workflow

**Mac development must require no new tools.** Do not install a Windows Rust
target, cross-compiler, Windows SDK, emulator, VM, or other prerequisite on
the developer's Mac. Edit and run existing macOS checks with the current
toolchain. A successful macOS build says nothing about Windows compilation.

| Where | What to validate |
| --- | --- |
| Existing Mac | Format and test affected packages with existing tools and default features. Build the macOS DMG for the release size comparison. Run Cargo checks sequentially as documented in the [testing guide](../testing.md). |
| Existing Ubuntu CI | Keep the Unix regression signal. Run the applicable existing behavior tests, lints, and docs checks without changing historical defaults or weakening existing assertions. |
| GitHub-hosted Windows x64 CI | In the first implementation slice, build targeted packages natively with the MSVC toolchain. Add deterministic tests for paths, files, tool registration, and loopback behavior as each slice lands. Expand package and feature coverage as ports become available. Do not treat the CI runner as a representative Windows desktop or assume sandbox capabilities from the runner label. |
| Clean Windows 11 x64 host or VM | Start here during the first sandbox slice, not after implementation. Validate real isolation, cancellation, WebView2, native terminal behavior, Docker, and installer lifecycle on explicitly supported configurations. A Windows ARM VM or an emulated x64 process is not the x64 release gate. |

Use focused PRs and deterministic mock providers and tools. Shared/default
macOS and Linux behavior must remain green throughout the port. Document
missing platform capabilities as blocked or unverified, not as skipped passes.
Record the exact revision, OS/build, toolchain, feature flags, test commands,
results, and skipped cases for acceptance. Do not publish packages or run paid
providers as part of routine validation.

### macOS package size gate

Adding a workspace member or a Windows dependency entry to `Cargo.lock` does
not by itself add bytes to the macOS app. A shared dependency upgrade, feature
change, or embedded Web asset can. Inspect the macOS `nxa-server` dependency
graph and packaged inventory; Windows-only libraries and assets must not be
bundled or linked.

1. Before implementation, record a clean baseline commit and the exact byte
   sizes of its DMG and bundled `nxa-server`. Do not use a rounded README
   figure or an older artifact as the comparison.
2. Rebuild the candidate with the same
   [macOS packaging script](../../scripts/package-macos-dmg.sh), Apple Silicon
   host, toolchains, `release-package` profile, features, and packaging settings.
   Keep the outputs separate. Record both artifact sizes in bytes and check
   that the package contains no Windows files.
3. The candidate DMG must be **no larger than the baseline** and must still be
   **strictly below 1,474,560 bytes**, the existing script limit. If results
   vary, repeat both builds under matched conditions and identify the cause;
   do not assume an increase is local measurement noise. If a comparable
   baseline cannot be built, the gate is unverified.

See [existing package measurements](../measurements.md#macos-desktop-package-size)
for methodology and historical results, not a substitute for this baseline.

The first probe's macOS comparison is blocked at the Swift launcher build,
before the baseline DMG is created. The installed Command Line Tools reported
the known `SwiftBridging` module redefinition; retrying with an invocation-only
VFS overlay did not restore standard-library loading. No local tooling or
system configuration was changed. The `dbb182a` baseline and a fresh
candidate `aarch64-apple-darwin` build with Rust 1.99.0, `release-package`,
and `nxa-server/container` produced byte-identical server binaries
(3,286,512 bytes). This checks dependency isolation for the probe, but
does not pass the DMG gate.

## 5. Open decisions and release readiness

- Which documented native sandbox can nxa use independently, with what exact
  Windows build floor and privileges, and can ordinary toolchains run under it?
- Which Windows user-data locations and native TLS dependency distribution
  preserve privacy and certificate verification with the least change?
- Which Docker backend and version, WebView2 Runtime prerequisite, and signed
  distribution format will the first release declare?

Release a stable Windows build only when stages A–E, including the
object-aware command boundary, existing-platform regressions, and the macOS
size gate all pass. A clearly labeled Windows Beta may ship with the
approved path-based command boundary only after its distinct acceptance
checks pass. Document the supported platform matrix and limitations. If a
required capability or compatible test environment is unavailable, report
the blocker instead of replacing the capability with a mock or relabeling a
preview as stable.

## 6. Optional coding-assistant workflow

Keep one main model for continuity: GPT-6.2 Sol at `high` for implementation
and integration, `xhigh` for sandbox, NTFS, and permission-boundary work, and
`medium` for routine edits when useful. If a second model is available, use
Claude Opus 5.5 at `high` for an independent review of fail-closed behavior and
Unix regressions before release. These are workflow suggestions, not project
dependencies or a requirement to use a paid provider. Native Windows test
evidence and the macOS byte comparison, not model review, decide acceptance.
