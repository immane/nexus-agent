#!/usr/bin/env python3
"""Verify an extracted nxa release and install its commands locally."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import tempfile


def install(root, destination):
    manifest = json.loads((root / "manifest.json").read_text())
    if manifest["schema"] != "nxa.release/2":
        raise ValueError("unsupported release manifest")
    if (manifest["system"], manifest["machine"]) != (platform.system(), platform.machine()):
        raise ValueError("release platform does not match this host")
    destination = destination.resolve()
    private = Path("libexec/nxa")
    paths = {private / name: destination.parent / private / name
             for name in ("nxa-tui", "nxa-server", "nxa-headless", "nxa-config")}
    paths[Path("bin/nxa")] = destination / "nxa"
    verified = {}
    # Verify every installed file before modifying the destination. Checksums
    # detect corruption, not authenticity: obtain the archive from a trusted source.
    for path, target in paths.items():
        source = root / path
        if source.is_symlink() or not source.is_file():
            raise ValueError(f"not a regular release file: {path.name}")
        metadata = manifest["files"][path.as_posix()]
        data = source.read_bytes()
        if len(data) != metadata["bytes"] or hashlib.sha256(data).hexdigest() != metadata["sha256"]:
            raise ValueError(f"release checksum mismatch: {path.name}")
        verified[target] = data
    for directory in (destination.parent / private.parent, destination.parent / private):
        if directory.is_symlink():
            raise ValueError(f"refusing symbolic-link destination: {directory}")
    for target in verified:
        if target.is_symlink():
            raise ValueError(f"refusing symbolic-link destination: {target}")
        if target.exists() and not target.is_file():
            raise ValueError(f"refusing non-file destination: {target}")
    for target, data in verified.items():
        target.parent.mkdir(parents=True, exist_ok=True)
        temporary = None
        try:
            with tempfile.NamedTemporaryFile(dir=target.parent, prefix=f".{target.name}-", delete=False) as file:
                temporary = Path(file.name)
                file.write(data)
                os.fchmod(file.fileno(), 0o755)
            os.replace(temporary, target)
        finally:
            if temporary is not None:
                temporary.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", nargs="?", type=Path, default=Path.home() / ".local/bin")
    args = parser.parse_args()
    install(Path(__file__).resolve().parent, args.destination.expanduser())
    print(f"Installed nxa to {args.destination}; add this directory to PATH.")


if __name__ == "__main__":
    main()
