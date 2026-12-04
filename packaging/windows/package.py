#!/usr/bin/env python3
"""Package a staged Windows x64 launcher and Server as a portable ZIP."""

import argparse
import hashlib
import io
import json
from pathlib import Path
import re
import struct
import tomllib
import zipfile


TARGET = "x86_64-pc-windows-msvc"
BINARIES = ("nxa.exe", "nxa-server.exe")
SDK_NOTICES = ("WebView2Loader-LICENSE.txt", "WebView2Loader-NOTICE.txt")
MAX_IMAGE_BYTES = 128 * 1024 * 1024
MAX_NOTICE_BYTES = 64 * 1024


def read_image(path, *, require_gui):
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"missing staged executable: {path}")
    with path.open("rb") as source:
        image = source.read(MAX_IMAGE_BYTES + 1)
    if len(image) > MAX_IMAGE_BYTES:
        raise ValueError(f"staged executable exceeds the size limit: {path.name}")

    def unsupported():
        return ValueError(f"expected a Windows x64 PE executable: {path.name}")

    if len(image) < 64 or not image.startswith(b"MZ"):
        raise unsupported()
    pe = struct.unpack_from("<I", image, 60)[0]
    coff = pe + 4
    optional = coff + 20
    if pe < 64 or optional > len(image) or image[pe:coff] != b"PE\0\0":
        raise unsupported()
    machine, sections = struct.unpack_from("<HH", image, coff)
    optional_size, flags = struct.unpack_from("<HH", image, coff + 16)
    if (
        machine != 0x8664
        or sections == 0
        or not flags & 0x0002  # IMAGE_FILE_EXECUTABLE_IMAGE
        or flags & 0x2000  # IMAGE_FILE_DLL
        or optional_size < 112
        or optional + optional_size + sections * 40 > len(image)
        or struct.unpack_from("<H", image, optional)[0] != 0x020B  # PE32+
    ):
        raise unsupported()
    subsystem = struct.unpack_from("<H", image, optional + 68)[0]
    if subsystem not in (2, 3) or (require_gui and subsystem != 2):
        raise ValueError(f"unexpected Windows executable subsystem: {path.name}")
    return image


def create_archive(root, binary_dir, destination, revision, build_inputs=None):
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise ValueError("expected the full Git revision from the Windows build")
    manifest_path = root / "crates/nxa-server/Cargo.toml"
    version = tomllib.loads(manifest_path.read_text(encoding="utf-8"))["package"]["version"]
    if not re.fullmatch(r"[0-9]+(?:\.[0-9]+){2}(?:[-+][0-9A-Za-z.+-]+)?", version):
        raise ValueError("invalid nxa-server release version")

    name = f"nxa-{version}-{TARGET}"
    output = destination / f"{name}.zip"
    checksum = output.with_suffix(".zip.sha256")
    for path in (output, checksum):
        if path.exists() or path.is_symlink():
            raise FileExistsError(f"release output already exists: {path}")

    files = {leaf: read_image(binary_dir / leaf, require_gui=leaf == "nxa.exe") for leaf in BINARIES}
    if files["nxa.exe"] == files["nxa-server.exe"]:
        raise ValueError("expected distinct launcher and Server executables")
    for leaf in SDK_NOTICES:
        with (binary_dir / leaf).open("rb") as source:
            notice = source.read(MAX_NOTICE_BYTES + 1)
        if not 0 < len(notice) <= MAX_NOTICE_BYTES:
            raise ValueError(f"invalid WebView2 Loader notice: {leaf}")
        files[leaf] = notice
    files["LICENSE"] = (root / "LICENSE").read_bytes()
    files["START-HERE.txt"] = (root / "packaging/windows/START-HERE.txt").read_bytes()
    manifest = {
        "schema": "nxa.windows-portable/1",
        "version": version,
        "target": TARGET,
        "build_revision": revision,
        "files": {
            leaf: {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}
            for leaf, data in sorted(files.items())
        },
    }
    if build_inputs is not None:
        manifest["build"] = build_inputs
    files["manifest.json"] = (json.dumps(manifest, indent=2) + "\n").encode("utf-8")
    archive_data = io.BytesIO()
    with zipfile.ZipFile(archive_data, "w") as archive:
        for leaf, data in sorted(files.items()):
            entry = zipfile.ZipInfo(f"{name}/{leaf}")
            entry.create_system = 3
            entry.external_attr = (0o100755 if leaf in BINARIES else 0o100644) << 16
            archive.writestr(entry, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)

    data = archive_data.getbuffer()
    destination.mkdir(parents=True, exist_ok=True)
    with output.open("xb") as archive:
        archive.write(data)
    with checksum.open("x", encoding="ascii", newline="\n") as sidecar:
        sidecar.write(f"{hashlib.sha256(data).hexdigest()}  {output.name}\n")
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True, help="staged nxa.exe and nxa-server.exe")
    parser.add_argument("--build-revision", required=True, help="full Git revision from the build")
    parser.add_argument("--output-dir", type=Path, default=Path("dist"))
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    try:
        output = create_archive(root, args.bin_dir, args.output_dir, args.build_revision)
    except (OSError, ValueError) as error:
        parser.exit(1, f"Windows packaging failed: {error}\n")
    print(f"{output} ({output.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
