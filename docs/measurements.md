# Distribution and compatibility measurements

These are local measurements, not published release sizes or a platform support
matrix. Figures recorded before the project was renamed to `nxa` keep their
original measurements; current binary and artifact names are used in this
document. See [M0 gates](tasks/04-m0-gates.md) for accepted startup and runtime
evidence, and [GitHub Releases](https://github.com/immane/nxa/releases)
for current downloads and checksums.

## macOS desktop package size

Local Apple Silicon builds of `0.3.0-alpha` compare the previous packaging
settings against the size-focused `release-package` profile. Both include the
same server features, including optional container support.

| Artifact | Previous build | Size-optimized build | Reduction |
| --- | ---: | ---: | ---: |
| `.app` on disk (`du -sk`) | 5,960 KiB | 4,124 KiB | 30.8% |
| Bundled `nxa-server` | 5,738,256 bytes | 3,913,024 bytes | 31.8% |
| DMG | 2,715,501 bytes | 1,468,701 bytes | 45.9% |
| App ZIP | 2,219,141 bytes | 1,671,112 bytes | 24.7% |

The [macOS packaging script](../scripts/package-macos-dmg.sh) builds the server
with `opt-level = "s"`, full LTO, one codegen unit, and symbol stripping, and
strips local symbols from the Swift launcher. The DMG uses LZMA (`ULMO`), which
needs macOS 10.15 or later; the bundle targets macOS 13. Current packaging uses
HFS+ inside the DMG and rejects images of 1,474,560 bytes or more. CLI archives
still use the standard `release` profile.

The local command-plugin preview measured **1,314,257 bytes** as HFS+/ULMO
with the unchanged launcher reused from the previous macOS preview. The image
verified and mounted on macOS 26.3.1 arm64, and the mounted app passed
strict signature verification. At that time, a newly compiled Swift launcher
was not measured because the local Command Line Tools reported duplicate
`SwiftBridging` modules.

A `opt-level = "z"` build was also measured: about 90 KB smaller than this one
on every artifact, but demo-session round trips were 8–20% slower in both fresh
and long sessions. It was not adopted.

In 25 interleaved server launches per build, median time from process start to
loopback `/health` went from 3.6 ms to 4.1 ms (p95: 5.2 ms to 4.9 ms). The
optimized build had a 725.8 ms first-run sample. This measures server readiness,
not when the WebKit workspace becomes interactive.

### Full LTO adoption for writable Helpers

The writable Helpers candidate was measured on Apple Silicon macOS 26.3.1 with
rustc 1.99.0, the `aarch64-apple-darwin` target, the `release-package` profile,
and the same `nxa-server/container` feature set. Each clean build used a fresh
target directory and `CARGO_PROFILE_RELEASE_PACKAGE_LTO`; all three kept
`opt-level = "s"`, one codegen unit, and symbol stripping. The DMGs were built
by placing each server binary into the same signed app template, then signing,
verifying, and creating HFS+/ULMO images.

| LTO | `nxa-server` | DMG | Clean build (one sample) | Build peak RSS |
| --- | ---: | ---: | ---: | ---: |
| disabled | 4,420,880 B | 1,401,445 B | 29.6 s | 464 MiB |
| `thin` | 4,154,384 B | 1,348,977 B | 23.8 s | 603 MiB |
| `fat` | 3,286,512 B | 1,196,760 B | 35.9 s | 724 MiB |

Thirty launches per build were interleaved in randomized order. Warm startup is
the time from process spawn to loopback `/health`; the first launch after each
build was excluded because of first-execution security scanning. Helper,
Collect, and search timings came from one warm server per build and an offline
loopback model, so no live provider or paid request participated.

| LTO | Warm startup p50 / p95 | Idle RSS p50 | Helper workflow p50 / p95 | Search p50 / p95 |
| --- | ---: | ---: | ---: | ---: |
| disabled | 4.25 / 5.30 ms | 3,248 KiB | 52.07 / 173.96 ms | 7.17 / 21.13 ms |
| `thin` | 4.54 / 6.42 ms | 3,096 KiB | 53.70 / 80.45 ms | 6.37 / 10.54 ms |
| `fat` | 4.47 / 5.21 ms | 2,848 KiB | 47.71 / 138.30 ms | 7.12 / 14.92 ms |

Full LTO was adopted because it produced the smallest binary and DMG without a
measured startup or RSS regression. The final 1,196,760-byte DMG is 14.6% smaller
than the same build without LTO and 18.8% below the 1,474,560-byte gate. Workflow and
search p95 values varied between samples, so this run does not establish that
one configuration is faster in those paths. Clean build time was sampled once
per configuration; Thin LTO finishing first in this run is not a general claim.

The local Swift compiler still reports duplicate `SwiftBridging` modules. The
launcher for these images was compiled with a temporary, invocation-only VFS
overlay for that duplicate module map; no system toolchain files were changed.
This is a local packaging workaround, not a change to the packaging script's
requirements.

## Native CLI archives at M0 close

These local `0.2.4-alpha` archives used rustc 1.99.0, locked dependencies, the
standard release profile, and the `nxa-tui/container` and
`nxa-server/container` features. They differ from the default-feature TUI
startup builds. Sizes below are in bytes.

| Artifact / installed file | macOS arm64 | Linux x86_64 |
| --- | ---: | ---: |
| `nxa-tui` | 5,935,488 | 6,935,392 |
| `nxa-server` | 4,253,344 | 4,805,376 |
| `nxa-headless` | 2,456,624 | 2,808,864 |
| `nxa-config` | 26,191 | 26,191 |
| Four installed commands | 12,671,647 | 14,575,823 |
| Complete `.tar.gz` archive | 4,700,780 | 5,173,727 |

The archives include the offline installer, license, and checksum/provenance
manifest. The source trees were dirty; these are not published, signed,
notarized, or reproducible-build claims. Extracted installation and command
smoke checks passed on the two reference hosts. Per-file hashes and build
metadata: [macOS](tasks/evidence/distribution-release-macos-m0-close.json) ·
[Linux](tasks/evidence/distribution-release-linux-m0-close.json).

## Raspberry Pi 3 compatibility probe

Recorded on **2026-11-10** on one Raspberry Pi 3 Model B+ Rev 1.3 (4× ARMv7,
1.4 GHz configured, 927 MiB RAM, 802 MiB available), running Raspbian GNU/Linux 9
(Stretch), Linux 4.14.34-v7+, glibc 2.24, Python 3.5.3, and GCC 6.3.0. The custom
`0.3.0-alpha` build used rustc 1.99.0 and `armv7-unknown-linux-musleabihf` with
default features (no container support). `nxa-config` is a shell script.

| Installed command | Bytes |
| --- | ---: |
| `nxa-tui` | 6,083,936 |
| `nxa-server` | 4,717,064 |
| `nxa-headless` | 2,718,328 |
| `nxa-config` | 26,191 |
| Total | 13,545,519 |

| Measurement | Samples | Result |
| --- | ---: | --- |
| Server spawn → `/health` | 3 | 44.0 ms first; 14.2 / 14.4 ms subsequent |
| TUI `--check-config` | 3 | 6.8–7.1 ms |
| TUI `--help` | 3 | 5.9–6.1 ms |
| Headless scripted one-shot | 3 | 8.5–16.4 ms; peak RSS 4,512–4,524 KiB |
| Server idle RSS / VmHWM | 1 | 3,668 / 4,192 KiB; 6 threads |
| TUI idle RSS / VmHWM | 1 | 3,404 / 3,404 KiB; 1 thread |
| Server idle CPU | 10 s | 0.0% (process-specific sampling) |
| Loopback `/health` | 20 | p50 5.13 ms; max 35.87 ms |
| LAN `/health` through proxy | 20 | p50 34.00 ms; max 151.23 ms (Wi-Fi) |
| LAN proxy RSS / VmHWM | 1 | 12,964 / 13,176 KiB; 1 thread |
| Tetris Python test server RSS | 1 | 12,876 KiB; 2 threads |

Provider-dominated runs took 7.711 s (2 turns, 1 tool call), 16.230 s (7 turns,
10 tool calls), and 134.865 s (11 turns, 13 tool calls). A later run was
cancelled after 63.167 s. The session store was 212 KiB and the workspace 48 KiB.
The board was at 600 MHz (idle scaling) and 56.4 °C; background kernel/fbcp
activity made system load unsuitable as an agent CPU metric.

Stretch is end-of-life. This was not a supported deployment baseline, a
controlled benchmark, or a test of container mode, TUI interactivity, or
long-session memory growth. `host_exec` needed a locally built bubblewrap 0.3.3
and a `/usr/bin/true` compatibility symlink; otherwise it failed closed. The
LAN test used a separate header-rewriting proxy because the server accepts only
loopback Host/Origin. LAN HTTP was unencrypted and did not provide a secure
context for PWA installation.
