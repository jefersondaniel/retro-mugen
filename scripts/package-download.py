#!/usr/bin/env python3
"""Packs files into one of the archives a release offers.

Usage: scripts/package-download.py <archive> <file>[=<name in the archive>] ...

The archive holds one folder, named after it, with the files and the licences that must go with
every copy of the programs. Its ending chooses the format: `.zip`, or `.tar.gz`, which keeps a
program executable on Linux and macOS.
"""

import sys
import tarfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FONTS = ROOT / "crates/retro-mugen-engine-host/fonts"
LICENCES = [
    ROOT / "LICENSE",
    ROOT / "THIRD-PARTY-NOTICES.md",
    FONTS / "LiberationSans-LICENSE.txt",
    FONTS / "BIZUDGothic-LICENSE.txt",
]
# Read by all; run by all when it is a program.
PLAIN_MODE = 0o644
PROGRAM_MODE = 0o755


def is_program(name):
    """A file without an ending is a Linux or macOS program: the other files all have one."""
    return "." not in name and name != "LICENSE"


def write_zip(archive, folder, files):
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as out:
        for source, name in files:
            out.write(source, f"{folder}/{name}")


def write_tar(archive, folder, files):
    def for_anyone(entry):
        entry.uid = entry.gid = 0
        entry.uname = entry.gname = ""
        entry.mode = PROGRAM_MODE if is_program(Path(entry.name).name) else PLAIN_MODE
        return entry

    with tarfile.open(archive, "w:gz") as out:
        for source, name in files:
            out.add(source, f"{folder}/{name}", filter=for_anyone)


def main(arguments):
    if len(arguments) < 2:
        sys.exit(__doc__)
    archive = Path(arguments[0])
    files = []
    for argument in arguments[1:]:
        source, _, name = argument.partition("=")
        files.append((Path(source), name or Path(source).name))
    files += [(licence, licence.name) for licence in LICENCES]
    for source, _ in files:
        if not source.is_file():
            sys.exit(f"package-download: no file at {source}")

    archive.parent.mkdir(parents=True, exist_ok=True)
    if archive.name.endswith(".zip"):
        write_zip(archive, archive.name.removesuffix(".zip"), files)
    elif archive.name.endswith(".tar.gz"):
        write_tar(archive, archive.name.removesuffix(".tar.gz"), files)
    else:
        sys.exit(f"package-download: {archive.name} must end in .zip or .tar.gz")
    print(f"package-download: {archive} ({archive.stat().st_size / 1e6:.1f} MB)")


if __name__ == "__main__":
    main(sys.argv[1:])
