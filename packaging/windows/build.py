#!/usr/bin/env python3
"""Build and package the Windows x64 Beta from a clean, native checkout."""

import argparse
import ctypes
import hashlib
import io
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tempfile
from urllib.request import HTTPRedirectHandler, build_opener
import zipfile

from package import MAX_NOTICE_BYTES, TARGET, create_archive


SDK_VERSION = "1.0.4314.35"
SDK_FILE = f"microsoft.web.webview2.{SDK_VERSION}.nupkg"
SDK_URL = f"https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/{SDK_VERSION}/{SDK_FILE}"
SDK_SHA256 = "90778deb1b77e36292828b4b5833c9255c27533f40e0ddd55891ae718944edc4"
MAX_SDK_BYTES = 16 * 1024 * 1024
SDK_BUILD_FILES = (
    "build/native/include/WebView2.h",
    "build/native/include/WebView2EnvironmentOptions.h",
    "build/native/x64/WebView2LoaderStatic.lib",
)
SDK_NOTICES = {
    "LICENSE.txt": "WebView2Loader-LICENSE.txt",
    "NOTICE.txt": "WebView2Loader-NOTICE.txt",
}


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


def read_sdk(source):
    if source is None:
        with build_opener(NoRedirect()).open(SDK_URL, timeout=30) as response:
            return response.read(MAX_SDK_BYTES + 1)
    with source.open("rb") as stream:
        return stream.read(MAX_SDK_BYTES + 1)


def materialize_sdk(raw, sdk, stage):
    if len(raw) > MAX_SDK_BYTES or hashlib.sha256(raw).hexdigest() != SDK_SHA256:
        raise ValueError("WebView2 SDK size or SHA-256 mismatch")
    # The archive is pinned before the ZIP parser sees it. Copy only the
    # named x64 build inputs and redistribution notices, not an SDK tree.
    with zipfile.ZipFile(io.BytesIO(raw)) as archive:
        for name in (*SDK_BUILD_FILES, *SDK_NOTICES):
            matches = [entry for entry in archive.infolist() if entry.filename == name]
            limit = MAX_NOTICE_BYTES if name in SDK_NOTICES else MAX_SDK_BYTES
            if len(matches) != 1 or not 0 < matches[0].file_size <= limit:
                raise ValueError(f"unexpected WebView2 SDK entry: {name}")
            data = archive.read(matches[0])
            target = stage / SDK_NOTICES[name] if name in SDK_NOTICES else sdk / name
            target.parent.mkdir(parents=True, exist_ok=True)
            with target.open("xb") as output:
                output.write(data)


def output(args, root):
    return subprocess.check_output(args, cwd=root, text=True).strip()


def require_native_x64(root):
    if platform.system() != "Windows":
        raise ValueError("build on native Windows x64; no Mac cross-compiler is needed")
    # Architecture of the OS and whether this Python is running under
    # emulation, not just the architecture reported by the current shell.
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.GetCurrentProcess.restype = ctypes.c_void_p
    machine = kernel.IsWow64Process2
    machine.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_ushort), ctypes.POINTER(ctypes.c_ushort)]
    machine.restype = ctypes.c_int
    process, native = ctypes.c_ushort(), ctypes.c_ushort()
    if not machine(kernel.GetCurrentProcess(), ctypes.byref(process), ctypes.byref(native)):
        raise ctypes.WinError(ctypes.get_last_error())
    if (process.value, native.value) != (0, 0x8664):
        raise ValueError("use native Windows x64 and x64 Python, not an emulated toolchain")
    if f"host: {TARGET}" not in output(["rustc", "-vV"], root).splitlines():
        raise ValueError(f"use a native {TARGET} Rust toolchain")


def source_revision(root):
    if output(["git", "status", "--porcelain", "--untracked-files=normal"], root):
        raise ValueError("Windows package builds require a clean source checkout")
    return output(["git", "rev-parse", "HEAD"], root)


def build(root, destination, sdk_archive, offline):
    require_native_x64(root)
    revision = source_revision(root)
    with tempfile.TemporaryDirectory(prefix="nxa-windows-") as temporary:
        work = Path(temporary)
        sdk, stage = work / "sdk", work / "stage"
        materialize_sdk(read_sdk(sdk_archive), sdk, stage)

        desktop = work / "desktop"
        subprocess.run(
            ["cmake", "-S", str(root / "packaging/windows"), "-B", str(desktop), "-A", "x64",
             f"-DNXA_WEBVIEW2_SDK={sdk.as_posix()}", "-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded",
             "-DBUILD_TESTING=OFF"],
            cwd=root, check=True,
        )
        subprocess.run(
            ["cmake", "--build", str(desktop), "--config", "Release", "--target", "nxa"],
            cwd=root, check=True,
        )

        rust = work / "rust"
        command = ["cargo", "build", "-p", "nxa-server", "--release", "--target", TARGET,
                   "--locked", "--features", "windows-beta", "--target-dir", str(rust)]
        if offline:
            command.append("--offline")
        # Keep the portable package independent of a separately installed
        # Visual C++ redistributable. Do not change other platform builds.
        env = os.environ.copy()
        env["CARGO_ENCODED_RUSTFLAGS"] = "-Ctarget-feature=+crt-static"
        subprocess.run(command, cwd=root, check=True, env=env)

        shutil.copyfile(desktop / "Release/nxa.exe", stage / "nxa.exe")
        shutil.copyfile(rust / TARGET / "release/nxa-server.exe", stage / "nxa-server.exe")
        if source_revision(root) != revision:
            raise ValueError("source revision changed during the Windows build")
        return create_archive(root, stage, destination, revision, build_inputs={
            "webview2_sdk": {"version": SDK_VERSION, "sha256": SDK_SHA256},
            "server_features": ["windows-beta"],
            "static_crt": True,
        })


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--webview2-sdk-archive", type=Path, help=f"local {SDK_FILE}")
    source.add_argument("--fetch-build-sdk", action="store_true", help="fetch the pinned NuGet build SDK, not the Runtime")
    parser.add_argument("--output-dir", type=Path, default=Path("dist"))
    parser.add_argument("--offline", action="store_true", help="require a local SDK and use cached Cargo dependencies")
    args = parser.parse_args()
    if args.offline and args.fetch_build_sdk:
        parser.error("--offline requires --webview2-sdk-archive")
    root = Path(__file__).resolve().parents[2]
    try:
        result = build(root, args.output_dir.resolve(), args.webview2_sdk_archive, args.offline)
    except (OSError, ValueError, subprocess.CalledProcessError, zipfile.BadZipFile) as error:
        parser.exit(1, f"Windows build failed: {error}\n")
    print(f"{result} ({result.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
