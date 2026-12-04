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
profile directory, an owned authenticated Server, one-use login, and
startup/close diagnostics. Review WebView2's system policy overrides
before release; the window layer already refuses inherited environment
overrides. No build step installs WebView2 on the user's machine.

The Server's Beta startup wiring is also pending. The read/list-only
validation Server is not a packaged Beta build. Keep MXC separate and run
the [combined native acceptance](../../docs/tasks/16-windows-native-port.md#separate-mxc-component-for-windows-beta)
from the packaged `nxa.exe` once both binaries are ready. Installer
format, upgrades, uninstall, and signing are separate release work.
