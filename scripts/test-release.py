#!/usr/bin/env python3
"""Offline packaging and installation regression tests (no Cargo build)."""

import hashlib
import importlib.util
import json
import os
import platform
from pathlib import Path
import pty
import signal
import subprocess
import tarfile
import tempfile
import unittest
from unittest.mock import patch


def load(name):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(f"{name}.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


package = load("package-release")
installer = load("install-release")
SCRIPTS = Path(__file__).resolve().parent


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
        self.assertEqual({path.name for path in destination.iterdir()},
                         {"nxa", "nxa-tui", "nxa-server", "nxa-headless", "nxa-config"})
        self.assertEqual((destination / "nxa").stat().st_mode & 0o777, 0o755)
        self.assertEqual((destination / "nxa-tui").stat().st_mode & 0o777, 0o755)
        (root / "bin/nxa-headless").write_text("tampered")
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
        tui = root / "bin/nxa-tui"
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
        sibling = root / "bin/nxa-server"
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

    def test_uninstall_removes_launcher_and_companions_only(self):
        destination = self.root / "installed"
        installer.install(self.extract(), destination)
        unrelated = destination / "unrelated"
        unrelated.touch()
        result = subprocess.run(["sh", SCRIPTS / "uninstall.sh", destination], input="y\n",
                                capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(list(destination.iterdir()), [unrelated])

    def test_source_and_destination_symlinks_rejected(self):
        root = self.extract()
        destination = self.root / "installed"
        destination.mkdir()
        victim = self.root / "victim"
        victim.write_text("unchanged")
        (destination / "nxa-tui").symlink_to(victim)
        with self.assertRaisesRegex(ValueError, "symbolic-link destination"):
            installer.install(root, destination)
        self.assertEqual(victim.read_text(), "unchanged")
        (root / "bin/nxa-tui").unlink()
        (root / "bin/nxa-tui").symlink_to(victim)
        with self.assertRaisesRegex(ValueError, "regular release file"):
            installer.install(root, self.root / "rejected")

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
        (destination / "nxa-tui").hardlink_to(victim)
        installer.install(root, destination)
        self.assertEqual(victim.read_text(), "old binary")
        self.assertEqual((destination / "nxa-tui").read_text(), "test binary nxa-tui")

    def test_verified_bytes_survive_source_change(self):
        root = self.extract()
        original_mkdir = Path.mkdir

        def mutate_source(path, *args, **kwargs):
            (root / "bin/nxa-tui").write_text("changed after verification")
            return original_mkdir(path, *args, **kwargs)

        with patch.object(Path, "mkdir", mutate_source):
            installer.install(root, self.root / "installed")
        self.assertEqual((self.root / "installed/nxa-tui").read_text(), "test binary nxa-tui")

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
