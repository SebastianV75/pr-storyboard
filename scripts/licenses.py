#!/usr/bin/env python3
"""Writes the license texts that must travel with a download.

    scripts/licenses.py FOLDER TARGET...

FOLDER gets THIRD_PARTY.txt, with every crate linked into the app for those targets and the
bundled fonts, and rust-standard-library.html. It fails if a crate has no license text, or a
license nobody has checked yet, so neither can slip into a release.
"""
import json
import os
import re
import shutil
import subprocess
import sys

# Licenses that allow shipping the app under MIT, as long as their text goes along.
ACCEPTED = {"MIT", "Apache-2.0", "BSD-3-Clause", "Zlib", "Unlicense", "Unicode-3.0", "OFL-1.1", "Apache-2.0 WITH LLVM-exception"}
NOTICE = re.compile(r"(.*[-_])?(LICEN[CS]E|COPYING|UNLICENSE|NOTICES?|OFL)([-_.].*)?", re.IGNORECASE)
SKIP = {"src", "tests", "benches", "examples", "target"}


def run(*command):
    return subprocess.run(command, check=True, stdout=subprocess.PIPE, encoding="utf-8").stdout


def notices(folder, deep):
    """The license files of a folder, also in its subfolders if `deep`."""
    found = []
    for path, folders, files in os.walk(folder):
        folders[:] = sorted(d for d in folders if d not in SKIP) if deep else []
        found += [os.path.join(path, f) for f in sorted(files) if NOTICE.fullmatch(f)]
    return found


def workspace(folder):
    """The root of the git checkout a crate comes from: its license covers the crate."""
    while not os.path.exists(os.path.join(folder, "Cargo.lock")):
        parent = os.path.dirname(folder)
        if parent == folder:
            sys.exit(f"No workspace above {folder}")
        folder = parent
    return folder


def main(out, targets):
    linked = set()
    for target in targets:
        tree = run("cargo", "tree", "--locked", "-e", "normal", "--target", target, "--prefix", "none", "-f", "{p}")
        linked |= {tuple(line.split()[:2]) for line in tree.splitlines() if line}

    texts = {}  # license text -> what it covers, so shared texts are written once
    crates = []
    packages = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1"))["packages"]
    for p in sorted(packages, key=lambda p: (p["name"], p["version"])):
        if (p["name"], "v" + p["version"]) not in linked or p["source"] is None:
            continue
        name = f"{p['name']} {p['version']}"
        terms = p["license"] or ""
        unknown = set(re.split(r"\s+(?:OR|AND)\s+|[()/]", terms)) - ACCEPTED - {""}
        if not terms or unknown:
            sys.exit(f"{name}: check its license first: {terms or 'none given'}")
        folder = os.path.dirname(p["manifest_path"])
        git = p["source"].startswith("git+")
        files = notices(folder, git) + (notices(workspace(folder), False) if git else [])
        if not files:
            sys.exit(f"{name}: no license text in {folder}")
        crates.append(f"{name} ({terms})")
        for f in files:
            with open(f, encoding="utf-8") as text:
                texts.setdefault(text.read().strip(), []).append(name)
    fonts = notices("assets/fonts", False)
    if len(fonts) != 2:
        sys.exit("Expected the licenses of Inter and IBM Plex Mono in assets/fonts")
    for f in fonts:
        with open(f, encoding="utf-8") as text:
            texts.setdefault(text.read().strip(), []).append(os.path.basename(f).split("-")[0] + " font")

    os.makedirs(out, exist_ok=True)
    with open(os.path.join(out, "THIRD_PARTY.txt"), "w", encoding="utf-8") as f:
        f.write("Twoup is under the MIT License. It includes the work below, under these terms.\n\n")
        f.write("Fonts: Inter and IBM Plex Mono (OFL-1.1)\n")
        f.write("Rust standard library (MIT OR Apache-2.0): see rust-standard-library.html\n")
        f.write("".join(c + "\n" for c in crates))
        for text, names in texts.items():
            f.write("\n" + "=" * 80 + "\n" + ", ".join(dict.fromkeys(names)) + "\n" + "=" * 80 + "\n\n" + text + "\n")
    rust = run("rustc", "--print", "sysroot").strip()
    shutil.copyfile(os.path.join(rust, "share/doc/rust/COPYRIGHT-library.html"), os.path.join(out, "rust-standard-library.html"))
    print(f"Licenses of {len(crates)} crates and {len(fonts)} fonts")


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2:])
