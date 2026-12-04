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

The launcher and the Server's Beta startup wiring are not implemented
yet. The read/list-only validation Server is not a packaged Beta build.
Keep MXC separate and run the [combined native acceptance](../../docs/tasks/16-windows-native-port.md#separate-mxc-component-for-windows-beta)
from the packaged `nxa.exe` once both binaries are ready. Installer
format, upgrades, uninstall, and signing are separate release work.
