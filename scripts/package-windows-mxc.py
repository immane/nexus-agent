#!/usr/bin/env python3
"""Build the standalone Windows x64 MXC release asset from a pinned npm archive."""

import argparse
import base64
import hashlib
import io
import json
from pathlib import Path
import tarfile
import zipfile


VERSION = "1.1.0"
TARGET = "x86_64-pc-windows-msvc"
UPSTREAM = f"https://registry.npmjs.org/@microsoft/mxc-sdk/-/mxc-sdk-{VERSION}.tgz"
MICROSOFT_RELEASE = f"https://github.com/microsoft/mxc/releases/tag/v{VERSION}"
UPSTREAM_INTEGRITY = (
    "sha512-tSOPZ14ddCiXHc4hVNQp5Yi22HSQEfXh58Z4O/tLzERi+23rfRmMrJoxVK5jZYhlll68u4eF/UlQSaXWyUMj4w=="
)
EXECUTOR_SHA256 = "6d466c6b0109bab4bcace6738e11f886d801ea977346db49707488fcbd3afc8a"
MAX_SOURCE_BYTES = 40 * 1024 * 1024
MAX_IMAGE_BYTES = 32 * 1024 * 1024
ASSET = f"nxa-mxc-{VERSION}-{TARGET}.zip"
MEMBERS = {
    "package/bin/x64/wxc-exec.exe": ("wxc-exec.exe", MAX_IMAGE_BYTES),
    "package/LICENSE.md": ("LICENSE.md", 16 * 1024),
}


def verify_source(raw):
    if len(raw) > MAX_SOURCE_BYTES:
        raise ValueError("upstream MXC archive exceeds the input limit")
    integrity = "sha512-" + base64.b64encode(hashlib.sha512(raw).digest()).decode("ascii")
    if integrity != UPSTREAM_INTEGRITY:
        raise ValueError("upstream MXC archive integrity mismatch")


def component_files(raw):
    verify_source(raw)
    files = {}
    # No extraction into a directory: copy only the expected regular files
    # under fixed output names, regardless of the other SDK entries.
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:gz") as source:
        for member in source:
            expected = MEMBERS.get(member.name)
            if expected is None:
                continue
            name, limit = expected
            if name in files or not member.isfile() or not 0 < member.size <= limit:
                raise ValueError(f"invalid upstream MXC member: {name}")
            with source.extractfile(member) as handle:
                data = handle.read(limit + 1)
            if len(data) != member.size:
                raise ValueError(f"incomplete upstream MXC member: {name}")
            files[name] = data
    if files.keys() != {name for name, _ in MEMBERS.values()}:
        raise ValueError("upstream MXC archive is missing the executor or license")
    if hashlib.sha256(files["wxc-exec.exe"]).hexdigest() != EXECUTOR_SHA256:
        raise ValueError("pinned MXC executor checksum mismatch")
    return files


def build_asset(raw):
    files = component_files(raw)
    manifest = {
        "schema": "nxa.mxc-component/1",
        "version": VERSION,
        "target": TARGET,
        "upstream": {"url": UPSTREAM, "integrity": UPSTREAM_INTEGRITY},
        "files": {
            name: {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}
            for name, data in sorted(files.items())
        },
    }
    files["manifest.json"] = (json.dumps(manifest, indent=2) + "\n").encode("utf-8")
    output = io.BytesIO()
    with zipfile.ZipFile(output, "w") as archive:
        for name, data in sorted(files.items()):
            # ZipInfo defaults to 1980-01-01; specify the creator and mode
            # explicitly for stable metadata across packaging hosts.
            entry = zipfile.ZipInfo(name)
            entry.create_system = 3
            entry.external_attr = 0o100644 << 16
            archive.writestr(entry, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
    return output.getvalue()


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog=(
            f"Manual download for this packer (use the npm archive):\n  {UPSTREAM}\n"
            f"Microsoft GitHub release (different binaries; not accepted):\n  {MICROSOFT_RELEASE}"
        ),
    )
    parser.add_argument("upstream_archive", type=Path, help="local upstream .tgz; no automatic download")
    parser.add_argument("--output-dir", type=Path, default=Path("dist"))
    args = parser.parse_args()
    try:
        with args.upstream_archive.open("rb") as upstream:
            raw = upstream.read(MAX_SOURCE_BYTES + 1)
        data = build_asset(raw)
        args.output_dir.mkdir(parents=True, exist_ok=True)
        path = args.output_dir / ASSET
        with path.open("xb") as asset:
            asset.write(data)
    except (OSError, ValueError, tarfile.TarError) as error:
        parser.exit(1, f"MXC packaging failed: {error}\n")
    print(f"{hashlib.sha256(data).hexdigest()}  {path}")
    print(f"{len(data)} bytes")


if __name__ == "__main__":
    main()
