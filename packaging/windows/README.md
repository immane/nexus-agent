# Windows x64 portable package

Build the application binaries with the native `x86_64-pc-windows-msvc`
toolchain. Stage the WebView2 desktop launcher as `nxa.exe` and its
matching embedded-Web server as `nxa-server.exe` in the same directory.
Then run from the repository root:

```powershell
python packaging/windows/package.py --bin-dir C:\path\to\stage `
    --build-revision <full-git-revision-from-the-build> --output-dir dist
```

The packer checks the staged files' PE architecture and subsystem, then
writes a versioned ZIP and SHA-256 sidecar. The archive includes a file
manifest, the project license, and `START-HERE.txt`. It does not build or
launch the binaries, attest their origin or capabilities, download anything,
or publish. Only supply the intended, trusted Beta build outputs. The base
package does not ship MXC or the WebView2 Evergreen Runtime.

## Desktop shell development

`workspace_view.cpp` is the WebView2 window layer, not an application
entry point. It requests the installed Evergreen Runtime, uses the x64
static loader, and permits top-level navigation only to the assigned
NXA HTTP loopback origin. It blocks frames, new windows, external
protocols, downloads, and permission grants. It adds no native bridge.

On Windows, use MSVC x64 and point CMake to an extracted
[`Microsoft.Web.WebView2` SDK](https://www.nuget.org/packages/Microsoft.Web.WebView2),
not the runtime:

```powershell
cmake -S packaging/windows -B target/windows-desktop -A x64 `
    -DNXA_WEBVIEW2_SDK=C:/path/to/extracted-sdk
cmake --build target/windows-desktop --config Release --target nxa-workspace-view
```

Before producing `nxa.exe`, connect the parent window, the private
profile directory, the tray actions, an owned authenticated Server,
one-use login, and startup/close diagnostics.

`nxa-tray` supplies the Windows notification icon and menu. The icon is the
existing green `>` from `docs/icons/nxa-icon.ico`, embedded in the final
executable rather than packaged as a loose runtime file. The launcher
will use **Open nxa** to restore the window and **Quit nxa** to exit, and
enable project, restart, and log actions only when supported. If Explorer
restarts and the icon cannot be restored, the window is shown again.

The Server's Windows launcher handoff emits a credential-free
`NXA_DESKTOP_READY_V1 <port>` record after successful startup, only with
`NXA_WINDOWS_DESKTOP_HANDOFF=1`, `--port 0`, and bearer authentication.
The launcher must read it from its own child's stdout pipe, not discover
an existing listener. `server_ready.h` checks this record; the future
process owner must impose a deadline and retain the child handle. Exchange
a one-use login code through the existing authenticated Server endpoints
before opening the workspace. Do not put the bearer in an argument,
navigation URL, or log.

Review WebView2's system policy overrides
before release; the window layer already refuses inherited environment
overrides. No build step installs WebView2 on the user's machine.

The Server's Beta startup wiring is also pending. The read/list-only
validation Server is not a packaged Beta build. Keep MXC separate and run
the [combined native acceptance](../../docs/tasks/16-windows-native-port.md#separate-mxc-component-for-windows-beta)
from the packaged `nxa.exe` once both binaries are ready. Installer
format, upgrades, uninstall, and signing are separate release work.
