#!/usr/bin/env python3
"""Checks a built package (or single files) for data that must not ship.

Looks for the builder's user name and home path, tokens, and internal scratch paths.
Exit code 1 when something is found, so a release step can stop on it.

    python tools/leakcheck.py dist/larp-zer0-universal-0.1
"""
import re
import sys
import pathlib

PATTERNS = {
    "windows-profile": re.compile(rb"C:[\\/]{1,2}Users[\\/]{1,2}[A-Za-z0-9_.-]+", re.I),
    "posix-home": re.compile(rb"/(?:home|Users)/[A-Za-z0-9_.-]+/"),
    # A bare `.cargo\registry` is not a leak: with --remap-path-prefix it reads
    # `/build\.cargo\registry`. A missing remap shows up in "windows-profile" above.
    "scratch": re.compile(rb"hermes[\\/]{1,2}cache[\\/]{1,2}scratch", re.I),
    "gh-token": re.compile(rb"gh[pousr]_[A-Za-z0-9]{20,}"),
    "github-pat": re.compile(rb"github_pat_[A-Za-z0-9_]{20,}"),
    "aws-key": re.compile(rb"AKIA[0-9A-Z]{12,}"),
    "slack-token": re.compile(rb"xox[bap]-[A-Za-z0-9-]{10,}"),
    "private-key": re.compile(rb"BEGIN (?:RSA|OPENSSH|EC|PGP) PRIVATE KEY"),
}


# Redistributables from NVIDIA/AMD/Intel/Microsoft ship unmodified; their embedded build paths
# are theirs, not ours.
VENDOR = ("nvngx_", "_nvngx", "amd_fidelityfx_", "libxess", "msvcp", "vcruntime", "sdl3", "d3d12core")


def scan(path: pathlib.Path) -> list[tuple[str, str]]:
    data = path.read_bytes()
    wide = data.replace(b"\x00", b"")  # UTF-16 strings, seen as narrow
    hits = []
    for name, rx in PATTERNS.items():
        m = rx.search(data) or rx.search(wide)
        if m:
            hits.append((name, m.group(0)[:80].decode("latin1", "replace")))
    return hits


def main(argv: list[str]) -> int:
    roots = [pathlib.Path(a) for a in argv[1:]] or [pathlib.Path(".")]
    files = []
    for root in roots:
        files.extend([root] if root.is_file() else sorted(p for p in root.rglob("*") if p.is_file()))
    bad = 0
    vendor = 0
    for f in files:
        # Third-party redistributables carry their own build paths (NVIDIA's NGX DLL has a
        # /home/... path of its build machine). They ship unmodified, so they are not ours to fix.
        if f.name.lower().startswith(VENDOR):
            vendor += 1
            continue
        hits = scan(f)
        if hits:
            bad += 1
            print(f"{f}")
            for name, sample in hits:
                print(f"    {name:16s} {sample}")
    print(f"{len(files)} files scanned, {bad} with findings, {vendor} vendor binaries skipped")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
