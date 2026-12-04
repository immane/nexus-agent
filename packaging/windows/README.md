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
cmake --build target/windows-desktop --config Release --target nxa
```

This produces the `nxa.exe` launcher on native Windows. Build its
matching `nxa-server.exe` from the same revision:

```powershell
cargo build -p nxa-server --release --target x86_64-pc-windows-msvc --locked --features windows-beta
```

The launcher prompts for a project folder and asks the sibling Server for
`--windows-beta` explicitly. An unavailable or invalid MXC component blocks
startup; a pre-Beta read/list Server is not a substitute. Missing
Evergreen Runtime prompts for the official download page only. The
launcher never installs it or falls back to opening the workspace in a
regular browser. Process start, login and stop run off the window thread.

`nxa-tray` supplies the Windows notification icon and menu. The icon is the
existing green `>` from `docs/icons/nxa-icon.ico`, embedded in the final
executable rather than packaged as a loose runtime file. Closing the
workspace hides it while the tray is available. Use **Open nxa** to
restore it, **Open Project…** or **Restart Service** to change the owned
Server after confirmation, or **Quit nxa** to stop it and exit. The service
log item is disabled. If Explorer restarts and the icon cannot be restored,
the window is shown again.

`nxa-owned-server` starts the trusted package's sibling `nxa-server.exe`
without a shell or PATH lookup. It holds the package directory chain and
the image during launch, passes a fresh bearer through the child's private
stdin, and never puts it in an argument, environment variable, URL or log.
With `NXA_WINDOWS_DESKTOP_HANDOFF=2` and `--port 0`, the Server emits a
bounded `NXA_DESKTOP_READY_V2 <port>` record and the path of its bound
owner-only WebView2 profile on its stdout pipe. Version 1 (port only)
remains for the native Server fixture; the launcher requires version 2.
The owner accepts readiness only from its child and never adopts an
existing listener. It issues a one-use login via loopback HTTP without a
proxy or redirects. Only the one-use code goes in the workspace URL
fragment.

The child is assigned to a kill-on-close Windows job at creation. Before
restarting, confirm the owned Server exited; this is not confirmation of
graceful tool cancellation or descendant request cleanup. Validate the
combined launcher and MXC job behavior on Windows before shipping. The
current owner does not capture service logs; the window reports startup
and runtime failures without exposing child output.

Review WebView2's system policy overrides before release. The window
layer refuses inherited environment overrides and checks that the
created environment reports the expected private profile. No build step
installs WebView2 on the user's machine.

The pinned MXC GitHub Release asset is not published yet. Keep MXC separate and run
the [combined native acceptance](../../docs/tasks/16-windows-native-port.md#separate-mxc-component-for-windows-beta)
from the packaged `nxa.exe` once both binaries are ready. Installer
format, upgrades, uninstall, and signing are separate release work.
