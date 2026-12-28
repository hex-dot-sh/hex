#!/usr/bin/env python3
"""Writes the licences of what is inside `hex` and its runtime (REL6).

  scripts/licenses.py THIRD-PARTY-LICENSES

The crates come from cargo, for all targets together, with the licence
files of their sources. LLVM, zstd and Rust's own library are not crates of
ours; their files come from this machine (HEX_LLVM_LICENSE, HEX_ZSTD_LICENSE
name others). A crate that offers no licence of ALLOWED stops the script:
somebody has to read that licence first.
"""
import html
import json
import os
import pathlib
import re
import subprocess
import sys

TARGETS = ["aarch64-apple-darwin", "x86_64-apple-darwin",
           "aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu",
           "aarch64-unknown-linux-musl", "x86_64-unknown-linux-musl",
           "x86_64-pc-windows-gnu"]
ALLOWED = {"MIT", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "ISC", "BSD-2-Clause",
           "BSD-3-Clause", "0BSD", "Zlib", "Unicode-3.0", "Unlicense", "BSL-1.0"}
# Licences a crate names by file, read by a person.
READ = {"cfg_block": "Apache-2.0"}
ROOT = pathlib.Path(__file__).resolve().parent.parent


def run(*command):
    done = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    if done.returncode != 0:
        sys.exit(f"licenses.py: {' '.join(command)}:\n{done.stderr}")
    return done.stdout


def allowed(expression):
    """Whether an SPDX expression can be met with ALLOWED licences alone."""
    text = expression.replace("/", " OR ")
    parts = re.split(r"(\(|\)|\bOR\b|\bAND\b)", text)
    code = []
    for part in (p.strip() for p in parts):
        if part in ("(", ")"):
            code.append(part)
        elif part in ("OR", "AND"):
            code.append(part.lower())
        elif part:
            code.append(str(part in ALLOWED))
    return bool(eval(" ".join(code), {"__builtins__": {}}))


def files_of(folder):
    names = re.compile(r"^(licen[sc]e|copying|notice|copyright|unlicense)", re.I)
    found = [f for f in sorted(folder.iterdir()) if f.is_file() and names.match(f.name)]
    return [(f.name, f.read_text(errors="replace").strip()) for f in found]


def machine_file(variable, *paths):
    for path in filter(None, [os.environ.get(variable), *paths]):
        if pathlib.Path(path).is_file():
            return pathlib.Path(path).read_text(errors="replace").strip()
    sys.exit(f"licenses.py: no licence file at {paths}; name it in {variable}")


used = set()
for target in TARGETS:
    for package in ("hex-cli", "hex-runtime"):
        out = run("cargo", "tree", "--locked", "-p", package, "-e", "normal", "--prefix", "none",
                  "--target", target, "--format", "{p}")
        used |= {tuple(line.split()[:2]) for line in out.splitlines() if line.strip()}

crates, wrong = [], []
for package in json.loads(run("cargo", "metadata", "--locked", "--format-version", "1"))["packages"]:
    if (package["name"], "v" + package["version"]) not in used or package["source"] is None:
        continue
    licence = package["license"] or READ.get(package["name"], "")
    if not licence or not allowed(licence):
        wrong.append(f"{package['name']} {package['version']}: {licence or 'names no licence'}")
    crates.append((package, licence))
if wrong:
    sys.exit("licenses.py: read these licences before a release:\n  " + "\n  ".join(wrong))

rust = pathlib.Path(run("rustc", "--print", "sysroot").strip()) / "share/doc/rust/COPYRIGHT-library.html"
rust_text = re.sub(r"<(style|title)[^>]*>.*?</\1>", "", rust.read_text(), flags=re.S)
rust_text = html.unescape(re.sub(r"<[^>]+>", "", rust_text))
rust_text = re.sub(r"[ \t]+\n", "\n", rust_text)
rust_text = re.sub(r"\n{3,}", "\n\n", rust_text).strip()

sections = [
    ("LLVM 19 (in hex)", "Apache-2.0 WITH LLVM-exception",
     [("LICENSE.TXT", machine_file("HEX_LLVM_LICENSE", "/opt/homebrew/opt/llvm@19/LICENSE.TXT",
                                   "/usr/local/opt/llvm@19/LICENSE.TXT"))]),
    ("Zstandard (in hex, through LLVM)", "BSD-3-Clause",
     [("LICENSE", machine_file("HEX_ZSTD_LICENSE", "/opt/homebrew/opt/zstd/LICENSE",
                               "/usr/local/opt/zstd/LICENSE"))]),
    ("SQLite (in the runtime)", "public domain",
     [("", "The authors of SQLite have given it to the public domain; see\n"
           "https://sqlite.org/copyright.html.")]),
    ("The Rust standard library and what it uses", "MIT OR Apache-2.0, and others", [("COPYRIGHT-library", rust_text)]),
]
for package, licence in sorted(crates, key=lambda c: (c[0]["name"], c[0]["version"])):
    files = files_of(pathlib.Path(package["manifest_path"]).parent)
    if not files:
        by = ", ".join(package["authors"]) or "its authors"
        files = [("", f"Its source has no licence file. It says {licence}, by {by};\n"
                      f"see {package['repository'] or 'https://crates.io/crates/' + package['name']}.\n"
                      "The terms of MIT and Apache-2.0 are in LICENSE-MIT and LICENSE-APACHE.")]
    sections.append((f"{package['name']} {package['version']}", licence, files))

# The same text comes once; later sections name the first that has it.
seen, out = {}, [
    "Hex is MIT OR Apache-2.0 (LICENSE-MIT, LICENSE-APACHE). `hex`, and the programs it",
    "builds through libhex_runtime.a, contain the software below, under these licences.", "",
    *(f"  {title}: {licence}" for title, licence, _ in sections), ""]
for title, licence, files in sections:
    out += ["=" * 78, title, f"Licence: {licence}", ""]
    for name, text in files:
        key = " ".join(text.split())
        if key in seen:
            out += [f"{name}: the same text as in \"{seen[key]}\" above.", ""]
        else:
            seen[key] = title
            out += [text, ""]
pathlib.Path(sys.argv[1]).write_text("\n".join(out))
print(f"{len(crates)} crates and {len(sections) - len(crates)} other parts in {sys.argv[1]}")
