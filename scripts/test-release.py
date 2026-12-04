#!/usr/bin/env python3
"""Offline packaging and installation regression tests (no Cargo build)."""

import base64
import hashlib
import importlib.util
import io
import json
import os
import platform
from pathlib import Path
import pty
import signal
import struct
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile
from unittest.mock import patch


SCRIPTS = Path(__file__).resolve().parent


def load(name, path=None):
    spec = importlib.util.spec_from_file_location(name, path or SCRIPTS / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


package = load("package-release")
installer = load("install-release")
mxc = load("package-windows-mxc")
windows_package = load("package-windows", SCRIPTS.parent / "packaging/windows/package.py")
with patch.dict(sys.modules, {"package": windows_package}):
    windows_build = load("build-windows", SCRIPTS.parent / "packaging/windows/build.py")
PRIVATE = Path("libexec/nxa")


class WindowsMxcPackageTests(unittest.TestCase):
    EXECUTOR = "package/bin/x64/wxc-exec.exe"
    LICENSE = "package/LICENSE.md"
    IMAGE = b"synthetic executor"

    def source(self, entries=None):
        if entries is None:
            entries = [
                (self.EXECUTOR, self.IMAGE),
                (self.LICENSE, b"synthetic license"),
                ("package/bin/x64/mxc_ffi.dll", b"not part of this component"),
                ("package/bin/arm64/wxc-exec.exe", b"wrong target"),
            ]
        output = io.BytesIO()
        with tarfile.open(fileobj=output, mode="w:gz") as archive:
            for name, data in entries:
                item = tarfile.TarInfo(name)
                if data is None:
                    item.type, item.linkname = tarfile.SYMTYPE, "elsewhere"
                    archive.addfile(item)
                else:
                    item.size = len(data)
                    archive.addfile(item, io.BytesIO(data))
        return output.getvalue()

    def build(self, raw, pinned_source=None):
        pinned = raw if pinned_source is None else pinned_source
        integrity = "sha512-" + base64.b64encode(hashlib.sha512(pinned).digest()).decode("ascii")
        with patch.multiple(
            mxc,
            UPSTREAM_INTEGRITY=integrity,
            EXECUTOR_SHA256=hashlib.sha256(self.IMAGE).hexdigest(),
        ):
            return mxc.build_asset(raw)

    def test_asset_is_deterministic_and_contains_only_the_x64_image_and_license(self):
        source = self.source()
        asset = self.build(source)
        self.assertEqual(asset, self.build(source))
        with zipfile.ZipFile(io.BytesIO(asset)) as archive:
            self.assertEqual(archive.namelist(), ["LICENSE.md", "manifest.json", "wxc-exec.exe"])
            self.assertEqual(archive.read("wxc-exec.exe"), self.IMAGE)
            self.assertEqual(archive.read("LICENSE.md"), b"synthetic license")
            manifest = json.loads(archive.read("manifest.json"))
            self.assertEqual(manifest["target"], "x86_64-pc-windows-msvc")
            self.assertEqual(set(manifest["files"]), {"wxc-exec.exe", "LICENSE.md"})
            for path, metadata in manifest["files"].items():
                content = archive.read(path)
                self.assertEqual(metadata["bytes"], len(content))
                self.assertEqual(metadata["sha256"], hashlib.sha256(content).hexdigest())

    def test_refuses_modified_archive_or_incorrect_executor(self):
        source = self.source()
        with self.assertRaisesRegex(ValueError, "archive integrity mismatch"):
            self.build(source + b"tampered", source)
        wrong_image = self.source([(self.EXECUTOR, b"wrong"), (self.LICENSE, b"license")])
        with self.assertRaisesRegex(ValueError, "executor checksum mismatch"):
            self.build(wrong_image)

    def test_help_points_to_pinned_manual_downloads(self):
        help_text = subprocess.check_output(
            [sys.executable, "-B", SCRIPTS / "package-windows-mxc.py", "--help"], text=True
        )
        self.assertIn("https://registry.npmjs.org/@microsoft/mxc-sdk/-/mxc-sdk-1.1.0.tgz", help_text)
        self.assertIn("https://github.com/microsoft/mxc/releases/tag/v1.1.0", help_text)
        self.assertIn("different binaries; not accepted", help_text)
        self.assertIn("no automatic download", help_text)

    def test_refuses_missing_duplicate_and_link_entries(self):
        for entries, reason in [
            ([(self.EXECUTOR, self.IMAGE)], "missing"),
            ([(self.EXECUTOR, self.IMAGE)] * 2, "invalid"),
            ([(self.EXECUTOR, None), (self.LICENSE, b"license")], "invalid"),
        ]:
            with self.subTest(reason=reason), self.assertRaisesRegex(ValueError, reason):
                self.build(self.source(entries))


class WindowsPortablePackageTests(unittest.TestCase):
    REVISION = "1" * 40

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.stage = self.root / "stage"
        self.stage.mkdir()
        (self.root / "crates/nxa-server").mkdir(parents=True)
        (self.root / "crates/nxa-server/Cargo.toml").write_text('[package]\nversion = "1.0.0-beta.1"\n')
        (self.root / "packaging/windows").mkdir(parents=True)
        (self.root / "packaging/windows/START-HERE.txt").write_text("fixture instructions")
        (self.root / "LICENSE").write_text("fixture license")
        (self.stage / "nxa.exe").write_bytes(self.image(subsystem=2))
        (self.stage / "nxa-server.exe").write_bytes(self.image(subsystem=3))
        for notice in windows_package.SDK_NOTICES:
            (self.stage / notice).write_text(f"fixture {notice}")

    @staticmethod
    def image(*, machine=0x8664, subsystem=3):
        # Synthetic PE headers only. Never executed or shipped.
        image = bytearray(64 + 24 + 112 + 40)
        image[:2] = b"MZ"
        struct.pack_into("<I", image, 60, 64)
        image[64:68] = b"PE\0\0"
        struct.pack_into("<HH", image, 68, machine, 1)
        struct.pack_into("<HH", image, 84, 112, 0x0002)
        struct.pack_into("<H", image, 88, 0x020B)
        struct.pack_into("<H", image, 88 + 68, subsystem)
        return image

    def package(self, out="dist", revision=REVISION):
        return windows_package.create_archive(self.root, self.stage, self.root / out, revision)

    def test_fixed_portable_layout_does_not_ship_mxc_or_other_staged_files(self):
        (self.stage / "wxc-exec.exe").write_bytes(b"not part of the base package")
        (self.stage / "WebView2Loader.dll").write_bytes(b"statically linked instead")
        (self.stage / "not-for-release.dll").write_bytes(b"also excluded")
        package_path = self.package()
        self.assertEqual(package_path.name, "nxa-1.0.0-beta.1-x86_64-pc-windows-msvc.zip")
        prefix = package_path.stem + "/"
        expected = {"nxa.exe", "nxa-server.exe", "LICENSE", "START-HERE.txt", *windows_package.SDK_NOTICES}
        with zipfile.ZipFile(package_path) as archive:
            self.assertEqual(set(archive.namelist()), {prefix + name for name in expected | {"manifest.json"}})
            manifest = json.loads(archive.read(prefix + "manifest.json"))
            self.assertEqual(manifest["build_revision"], self.REVISION)
            self.assertEqual(set(manifest["files"]), expected)
            for name, entry in manifest["files"].items():
                data = archive.read(prefix + name)
                self.assertEqual(entry, {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()})
        digest = hashlib.sha256(package_path.read_bytes()).hexdigest()
        self.assertEqual(package_path.with_suffix(".zip.sha256").read_text().split(),
                         [digest, package_path.name])
        self.assertEqual(package_path.read_bytes(), self.package("repeat").read_bytes())
        with self.assertRaises(FileExistsError):
            self.package()

    def test_rejects_wrong_target_or_non_desktop_launcher_before_writing(self):
        launcher = self.stage / "nxa.exe"
        for image, reason in [
            (b"not a PE file", "Windows x64 PE"),
            (self.image(machine=0xAA64, subsystem=2), "Windows x64 PE"),
            (self.image(), "subsystem"),
        ]:
            with self.subTest(reason=reason):
                launcher.write_bytes(image)
                with self.assertRaisesRegex(ValueError, reason):
                    self.package()
                self.assertFalse((self.root / "dist").exists())

    def test_rejects_missing_or_duplicate_executables_and_invalid_revision(self):
        server = self.stage / "nxa-server.exe"
        server.unlink()
        with self.assertRaisesRegex(ValueError, "missing staged executable"):
            self.package()
        server.write_bytes(self.image(subsystem=2))
        with self.assertRaisesRegex(ValueError, "distinct launcher"):
            self.package()
        with self.assertRaisesRegex(ValueError, "Git revision"):
            self.package(revision="unknown")
        self.assertFalse((self.root / "dist").exists())

    def test_requires_redistribution_notices(self):
        (self.stage / windows_package.SDK_NOTICES[0]).unlink()
        with self.assertRaises(FileNotFoundError):
            self.package()
        self.assertFalse((self.root / "dist").exists())

    def test_native_build_stages_both_binaries_and_records_build_inputs(self):
        raw = WindowsBuildSdkTests.sample()
        expected_revision = self.REVISION
        calls = []

        def compile_fixture(command, **kwargs):
            calls.append(command)
            if command[:2] == ["cmake", "--build"]:
                image = Path(command[2]) / "Release/nxa.exe"
                image.parent.mkdir(parents=True)
                image.write_bytes(self.image(subsystem=2))
            if command[:2] == ["cargo", "build"]:
                self.assertIn("windows-beta", command)
                self.assertIn("--locked", command)
                self.assertIn("--offline", command)
                self.assertIn("+crt-static", kwargs["env"]["CARGO_ENCODED_RUSTFLAGS"])
                rust = Path(command[command.index("--target-dir") + 1])
                image = rust / windows_package.TARGET / "release/nxa-server.exe"
                image.parent.mkdir(parents=True)
                image.write_bytes(self.image(subsystem=3))

        with patch.multiple(
            windows_build,
            require_native_x64=lambda _: None,
            source_revision=lambda _: expected_revision,
            read_sdk=lambda _: raw,
            SDK_SHA256=hashlib.sha256(raw).hexdigest(),
        ), patch.object(windows_build.subprocess, "run", side_effect=compile_fixture):
            result = windows_build.build(self.root, self.root / "dist", Path("fixture.nupkg"), True)
        self.assertEqual([command[0] for command in calls], ["cmake", "cmake", "cargo"])
        with zipfile.ZipFile(result) as archive:
            manifest = json.loads(archive.read(result.stem + "/manifest.json"))
        self.assertEqual(manifest["build"]["server_features"], ["windows-beta"])
        self.assertEqual(manifest["build"]["webview2_sdk"]["sha256"], hashlib.sha256(raw).hexdigest())
        self.assertEqual(manifest["build_revision"], expected_revision)


class WindowsBuildSdkTests(unittest.TestCase):
    @staticmethod
    def sample():
        raw = io.BytesIO()
        with zipfile.ZipFile(raw, "w") as archive:
            for name in (*windows_build.SDK_BUILD_FILES, *windows_build.SDK_NOTICES):
                archive.writestr(name, name.encode())
            archive.writestr("build/native/arm64/WebView2LoaderStatic.lib", "not x64")
            archive.writestr("build/native/x64/WebView2Loader.dll", "not the static loader")
        return raw.getvalue()

    def test_only_pinned_build_inputs_and_notices_are_materialized(self):
        raw = self.sample()
        with tempfile.TemporaryDirectory() as tmp, patch.object(
            windows_build, "SDK_SHA256", hashlib.sha256(raw).hexdigest()
        ):
            root = Path(tmp)
            sdk, stage = root / "sdk", root / "stage"
            with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
                windows_build.materialize_sdk(raw + b"tampered", sdk, stage)
            self.assertFalse(sdk.exists())
            self.assertFalse(stage.exists())
            windows_build.materialize_sdk(raw, sdk, stage)
            files = {path.relative_to(sdk).as_posix() for path in sdk.rglob("*") if path.is_file()}
            self.assertEqual(files, set(windows_build.SDK_BUILD_FILES))
            self.assertEqual({path.name for path in stage.iterdir()}, set(windows_package.SDK_NOTICES))

    def test_non_windows_build_fails_before_fetching_or_creating_outputs(self):
        with patch.object(windows_build.platform, "system", return_value="Darwin"), patch.object(
            windows_build, "read_sdk"
        ) as fetch:
            with self.assertRaisesRegex(ValueError, "native Windows x64"):
                windows_build.build(Path("."), Path("dist"), None, False)
            fetch.assert_not_called()


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        (self.root / "scripts").mkdir()
        (self.root / "binaries").mkdir()
        (self.root / "LICENSE").write_text("test license")
        for name in ("config.sh", "install-release.py"):
            (self.root / "scripts" / name).write_text("test script")
        (self.root / "scripts/nxa").write_bytes((SCRIPTS / "nxa").read_bytes())
        for name in package.BINARIES:
            (self.root / "binaries" / name).write_text(f"test binary {name}")

    def archive(self, directory="dist"):
        architecture = "aarch64" if platform.machine() == "arm64" else platform.machine()
        target = f"{architecture}-apple-darwin" if platform.system() == "Darwin" else f"{architecture}-unknown-linux-gnu"
        return package.create_archive(self.root, self.root / "binaries",
                                      self.root / directory, "1.0-test", target, {})

    def extract(self):
        archive = self.archive()
        with tarfile.open(archive) as tar:
            tar.extractall(self.root / "extracted", filter="data")
        return next((self.root / "extracted").iterdir())

    def test_deterministic_archive_and_checksum(self):
        first, second = self.archive(), self.archive("second")
        self.assertEqual(first.read_bytes(), second.read_bytes())
        self.assertEqual(first.with_suffix(".gz.sha256").read_text().split()[0],
                         hashlib.sha256(first.read_bytes()).hexdigest())
        with self.assertRaises(FileExistsError):
            self.archive()

    def test_install_and_tamper_rejection_before_writes(self):
        root = self.extract()
        destination = self.root / "installed"
        installer.install(root, destination)
        self.assertEqual({path.name for path in destination.iterdir()}, {"nxa"})
        self.assertEqual({path.name for path in (destination.parent / PRIVATE).iterdir()},
                         {"nxa-tui", "nxa-server", "nxa-headless", "nxa-config"})
        self.assertEqual((destination / "nxa").stat().st_mode & 0o777, 0o755)
        self.assertEqual((destination.parent / PRIVATE / "nxa-tui").stat().st_mode & 0o777, 0o755)
        (root / PRIVATE / "nxa-headless").write_text("tampered")
        with self.assertRaisesRegex(ValueError, "checksum mismatch"):
            installer.install(root, self.root / "rejected")
        self.assertFalse((self.root / "rejected").exists())

    def test_tampered_launcher_rejected_before_writes(self):
        root = self.extract()
        (root / "bin/nxa").write_text("tampered")
        destination = self.root / "rejected"
        with self.assertRaisesRegex(ValueError, "checksum mismatch: nxa$"):
            installer.install(root, destination)
        self.assertFalse(destination.exists())

    def test_launcher_routes_to_siblings_and_preserves_arguments_and_exit_status(self):
        destination = self.root / "installed with spaces"
        companions = {"tui": self.root / "binaries/nxa-tui",
                      "server": self.root / "binaries/nxa-server",
                      "headless": self.root / "binaries/nxa-headless",
                      "config": self.root / "scripts/config.sh"}
        for command, path in companions.items():
            stub = f"#!/bin/sh\nprintf '%s\\n' {command} \"$@\"\nexit 17\n"
            path.write_text(stub)
        installer.install(self.extract(), destination)
        env = dict(os.environ, PATH=str(destination))
        for command in companions:
            with self.subTest(command=command):
                args = ["--flag", "two words", "", "*", "--help"]
                result = subprocess.run(["nxa", command, *args], env=env,
                                        capture_output=True, text=True, timeout=10)
                self.assertEqual(result.returncode, 17, result.stderr)
                self.assertEqual(result.stdout.splitlines(), [command, *args])

    def test_launcher_help_and_unknown_command(self):
        destination = self.root / "installed"
        installer.install(self.extract(), destination)
        for args in ([], ["--help"], ["-h"]):
            with self.subTest(args=args):
                result = subprocess.run([destination / "nxa", *args], capture_output=True,
                                        text=True, stdin=subprocess.DEVNULL, timeout=10)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertIn("Usage: nxa", result.stdout)
                self.assertIn("not a live-model client", result.stdout)
        result = subprocess.run([destination / "nxa", "unknown"], capture_output=True,
                                text=True, timeout=10)
        self.assertEqual(result.returncode, 2)
        self.assertEqual(result.stdout, "")
        self.assertIn("unknown command: unknown", result.stderr)

    def test_interactive_bare_launcher_execs_tui(self):
        root = self.extract()
        tui = root / PRIVATE / "nxa-tui"
        tui.write_text("#!/bin/sh\nprintf '%s:%s\\n' \"$$\" \"$#\" >&2\nkill -TERM \"$$\"\n")
        master, terminal = pty.openpty()
        try:
            with subprocess.Popen([root / "bin/nxa"], stdin=terminal, stdout=terminal,
                                  stderr=subprocess.PIPE, text=True) as proc:
                _, stderr = proc.communicate(timeout=10)
                self.assertEqual(proc.returncode, -signal.SIGTERM)
                self.assertEqual(stderr.strip(), f"{proc.pid}:0")
        finally:
            os.close(terminal)
            os.close(master)

    def test_missing_companion_does_not_fall_back_to_path(self):
        root = self.extract()
        sibling = root / PRIVATE / "nxa-server"
        other = self.root / "other"
        other.mkdir()
        alternate = other / sibling.name
        alternate.write_text("#!/bin/sh\nexit 0\n")
        alternate.chmod(0o755)
        sibling.unlink()
        env = dict(os.environ, PATH=str(other))
        result = subprocess.run([root / "bin/nxa", "server"], env=env,
                                capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 127)
        self.assertIn("nxa-server is missing", result.stderr)

    def test_installed_config_requires_its_private_validator(self):
        (self.root / "scripts/config.sh").write_bytes((SCRIPTS / "config.sh").read_bytes())
        destination = self.root / "installed"
        installer.install(self.extract(), destination)
        server = self.root / PRIVATE / "nxa-server"
        server.unlink()
        alternate = destination / server.name
        alternate.write_text("#!/bin/sh\nexit 0\n")
        alternate.chmod(0o755)
        config = self.root / "config.json"
        env = dict(os.environ, NXA_CONFIG=str(config),
                   PATH=f"{destination}{os.pathsep}{os.environ['PATH']}")
        result = subprocess.run([destination / "nxa", "config", "provider"], input="",
                                env=env, capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 1)
        self.assertIn("bundled validator is missing", result.stderr)
        self.assertFalse(config.exists())

    def test_uninstall_removes_launcher_and_companions_only(self):
        destination = self.root / "installed"
        installer.install(self.extract(), destination)
        unrelated = destination / "unrelated"
        unrelated.touch()
        previous = destination / "nxa-server"
        previous.touch()
        result = subprocess.run(["sh", SCRIPTS / "uninstall.sh", destination], input="y\n",
                                capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(set(destination.iterdir()), {unrelated, previous})
        self.assertFalse((destination.parent / PRIVATE).exists())

    def test_source_and_destination_symlinks_rejected(self):
        root = self.extract()
        destination = self.root / "installed"
        destination.mkdir()
        victim = self.root / "victim"
        victim.write_text("unchanged")
        private = destination.parent / PRIVATE
        private.mkdir(parents=True)
        (private / "nxa-tui").symlink_to(victim)
        with self.assertRaisesRegex(ValueError, "symbolic-link destination"):
            installer.install(root, destination)
        self.assertEqual(victim.read_text(), "unchanged")
        (root / PRIVATE / "nxa-tui").unlink()
        (root / PRIVATE / "nxa-tui").symlink_to(victim)
        with self.assertRaisesRegex(ValueError, "regular release file"):
            installer.install(root, self.root / "rejected")

    def test_install_and_uninstall_reject_symlinked_private_directory(self):
        root = self.extract()
        destination = self.root / "installed"
        (self.root / PRIVATE.parent).mkdir()
        victim = self.root / "victim"
        victim.mkdir()
        (victim / "nxa-tui").touch()
        (self.root / PRIVATE).symlink_to(victim, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "symbolic-link destination"):
            installer.install(root, destination)
        self.assertFalse(destination.exists())
        result = subprocess.run(["sh", SCRIPTS / "uninstall.sh", destination], input="y\n",
                                capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 1)
        self.assertTrue((victim / "nxa-tui").exists())

    def test_wrong_platform_rejected_before_install(self):
        root = self.extract()
        path = root / "manifest.json"
        manifest = json.loads(path.read_text())
        manifest["machine"] = "different-architecture"
        path.write_text(json.dumps(manifest))
        with self.assertRaisesRegex(ValueError, "platform does not match"):
            installer.install(root, self.root / "rejected")
        self.assertFalse((self.root / "rejected").exists())

    def test_replacement_does_not_modify_existing_hardlink(self):
        root = self.extract()
        destination = self.root / "installed"
        destination.mkdir()
        victim = self.root / "victim"
        victim.write_text("old binary")
        private = destination.parent / PRIVATE
        private.mkdir(parents=True)
        (private / "nxa-tui").hardlink_to(victim)
        installer.install(root, destination)
        self.assertEqual(victim.read_text(), "old binary")
        self.assertEqual((private / "nxa-tui").read_text(), "test binary nxa-tui")

    def test_verified_bytes_survive_source_change(self):
        root = self.extract()
        original_mkdir = Path.mkdir

        def mutate_source(path, *args, **kwargs):
            (root / PRIVATE / "nxa-tui").write_text("changed after verification")
            return original_mkdir(path, *args, **kwargs)

        with patch.object(Path, "mkdir", mutate_source):
            installer.install(root, self.root / "installed")
        self.assertEqual((self.root / PRIVATE / "nxa-tui").read_text(), "test binary nxa-tui")

    def test_dangling_checksum_symlink_does_not_get_followed(self):
        destination = self.root / "dist"
        destination.mkdir()
        archive = self.archive("initial")
        sidecar = destination / f"{archive.name}.sha256"
        victim = self.root / "missing"
        sidecar.symlink_to(victim)
        with self.assertRaises(FileExistsError):
            self.archive()
        self.assertFalse(victim.exists())

    def test_rust_python_architecture_mismatch_rejected(self):
        with patch.object(package.platform, "system", return_value="Darwin"), \
                patch.object(package.platform, "machine", return_value="x86_64"):
            with self.assertRaisesRegex(ValueError, "matching native Python"):
                package.create_archive(self.root, self.root / "binaries", self.root / "rejected",
                                       "1.0-test", "aarch64-apple-darwin", {})
            with self.assertRaisesRegex(ValueError, "matching native Python"):
                package.native_platform("aarch64-apple-darwin")
        self.assertFalse((self.root / "rejected").exists())

    def test_target_platform_mapping(self):
        for target, system, machine in (
            ("aarch64-apple-darwin", "Darwin", "arm64"),
            ("x86_64-apple-darwin", "Darwin", "x86_64"),
            ("aarch64-unknown-linux-gnu", "Linux", "aarch64"),
            ("x86_64-unknown-linux-gnu", "Linux", "x86_64"),
        ):
            with self.subTest(target=target), \
                    patch.object(package.platform, "system", return_value=system), \
                    patch.object(package.platform, "machine", return_value=machine):
                self.assertEqual(package.native_platform(target), (system, machine))


if __name__ == "__main__":
    unittest.main()
