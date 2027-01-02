"""Build times of docs/bench/blood.md: the same generated project in Hex and
Blood (bench/tools `gen-project` and gen_project.py), the languages in turn.

    python3 -I bench/blood/build.py <hex> <hex project> <blood> <blood project> <work dir> [rounds]

- clean: Hex without `target/`; Blood with a cache that has built another
  program, so only its standard library is there (as `hex` ships its
  runtime built).
- no change: the same build again.
- one line: one constant in one function of `part0` changed.
- check: `blood check` and `hex check`. A `hex` without that command is given
  a type error in `main`, where a build stops after every module has been
  checked; it has no row for one changed line.
"""

import os
import pathlib
import re
import shutil
import statistics
import subprocess
import sys
import time

hex_bin, hex_dir, blood_bin, blood_dir, work = sys.argv[1:6]
rounds = int(sys.argv[6]) if len(sys.argv) > 6 else 3
hex_dir, blood_dir, work = map(pathlib.Path, (hex_dir, blood_dir, work))
work.mkdir(parents=True, exist_ok=True)
warm, cache = work / "warm-cache", work / "cache"
env = {
    **os.environ,
    "HOME": str(work / "home"),
    "BLOOD_TOOLCHAIN": "local",
    "BLOOD_CACHE_DIR": str(cache),
    "HEX_RUNTIME_LIB": str(pathlib.Path(hex_bin).parent / "libhex_runtime.a"),
}
has_check = subprocess.run([hex_bin, "help", "check"], capture_output=True).returncode == 0
results: dict[tuple[str, str], list[tuple[float, float, float]]] = {}
counter = 1  # the generated projects hold `+ 1`


def timed(row, language, command, cwd, fails=False):
    before = time.monotonic()
    done = subprocess.run(
        ["/usr/bin/time", "-l", *map(str, command)], cwd=cwd, env=env, capture_output=True, text=True
    )
    wall = time.monotonic() - before
    if (done.returncode != 0) != fails:
        sys.exit(f"{row} {language}: {done.stdout[-2000:]}{done.stderr[-2000:]}")
    user, system = re.search(r"([\d.]+) user\s+([\d.]+) sys", done.stderr).groups()
    rss = int(re.search(r"(\d+)\s+maximum resident", done.stderr).group(1)) / 1048576
    if row:
        results.setdefault((row, language), []).append((wall, float(user) + float(system), rss))


def edit(language):
    """A new constant in `step0` of `part0`."""
    global counter
    counter += 1
    if language == "hex":
        path, pattern, new = hex_dir / "src/part0.hex", r"3 \* x \+ \d+", f"3 * x + {counter}"
    else:
        path, pattern, new = blood_dir / "part0.blood", r"3 \* x \+ \d+", f"3 * x + {counter}"
    text, n = re.subn(pattern, new, path.read_text(), count=1)
    assert n == 1
    path.write_text(text)


def clean(language):
    if language == "hex":
        shutil.rmtree(hex_dir / "target", ignore_errors=True)
    else:
        shutil.rmtree(cache, ignore_errors=True)
        shutil.copytree(warm, cache, symlinks=True)


def build(row, language, release):
    if language == "hex":
        command = [hex_bin, "build", *(["--release"] if release else [])]
        timed(row, language, command, hex_dir)
    else:
        command = [blood_bin, "build", "--release" if release else "--dev", "-o", work / "big"]
        timed(row, language, command, blood_dir)


def check(row, language):
    if language == "blood":
        return timed(row, language, [blood_bin, "check"], blood_dir)
    if has_check:
        return timed(row, language, [hex_bin, "check"], hex_dir)
    main = hex_dir / "src/main.hex"
    good = main.read_text()
    main.write_text(good.replace("  Ok()\n", '  Ok(1 + "")\n'))
    timed(row, language, [hex_bin, "build"], hex_dir, fails=True)
    main.write_text(good)


# The caches: Blood's standard library built in both modes, by another program.
if not warm.exists():
    (work / "home").mkdir(exist_ok=True)
    small = work / "small"
    small.mkdir(exist_ok=True)
    (small / "package.blood").write_text('Package { name: "small", version: "0.1.0", entry: "small.main" }\n')
    (small / "main.blood").write_text(
        "namespace small\n\npub fn main() fails { std.sys.IoError } {\n"
        "    provide { std.sys.Host } {\n        let xs: Vec<i64> = []\n        for i in 0..3i64 { xs.push(i) }\n"
        '        std.sys.Stdio.write_out("${xs.len()} ${1.5f64}\\n")?\n    }\n}\n'
    )
    for mode in ("--dev", "--release"):
        timed(None, "blood", [blood_bin, "build", mode, "-o", work / "small-out"], small)
    shutil.copytree(cache, warm, symlinks=True)

print(f"load at start {os.getloadavg()}", flush=True)
for _ in range(rounds):
    for release in (False, True):
        mode = "release" if release else "debug"
        for language in ("hex", "blood"):
            clean(language)
            build(f"{mode}, clean", language, release)
            build(f"{mode}, no change", language, release)
            for _ in range(3):
                edit(language)
                build(f"{mode}, one line", language, release)
    for language in ("hex", "blood"):
        clean(language)
        check("check, clean", language)
        if language == "blood" or has_check:
            for _ in range(3):
                edit(language)
                check("check, one line", language)
print("| build | language | wall s | wall min | CPU s | peak MB |")
print("| --- | --- | ---: | ---: | ---: | ---: |")
for (row, language), rows in results.items():
    wall, cpu, rss = (statistics.median(c) for c in zip(*rows))
    print(f"| {row} | {language} | {wall:.2f} | {min(r[0] for r in rows):.2f} | {cpu:.2f} | {rss:.0f} |")
print(f"load at end {os.getloadavg()}")
