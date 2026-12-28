#!/usr/bin/env python3
"""Tries `hex` with random programs whose output is known.

  cargo build -p hex-cli -p hex-runtime
  scripts/fuzz/fuzz.py                              # seeds 1 to 25 of each kind
  scripts/fuzz/fuzz.py --kinds numbers --start 17 --count 1    # one of them
  scripts/fuzz/fuzz.py --start 5000 --minutes 30    # new ones, for a while

A generator makes a program and works out in Python what it prints. The
program is built twice, as `hex build` and as `hex build --release`, and each
binary has to print exactly that, exit with 0, and free all it made
(HEX_LEAK_CHECK). So a wrong output, a crash, a leak, a build that fails and
one that never ends are all found. The kinds of programs:

  values   values that share memory, changed in place (gen_values.py)
  tasks    the same values changed by eight tasks at once (gen_values.py)
  loops    loops over arrays, with indexes in and out of range (gen_loops.py)
  numbers  numbers of every size, in records and variants (gen_numbers.py)

The same seed gives the same program. A program that fails is kept in --keep,
with what was expected; CI uploads that folder (.github/workflows/fuzz.yml).
"""
import argparse
import collections
import itertools
import os
import pathlib
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from concurrent.futures import FIRST_COMPLETED, ProcessPoolExecutor, wait

import gen_loops
import gen_numbers
import gen_values

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
# Each kind, with how many functions a program has.
KINDS = {
    "values": (gen_values.program, 12),
    "tasks": (gen_values.tasks_program, 12),
    "loops": (gen_loops.program, 12),
    "numbers": (gen_numbers.program, 12),
}


def options():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--hex", type=pathlib.Path, default=ROOT / "target/debug/hex",
                        help="the compiler to try (target/debug/hex)")
    parser.add_argument("--kinds", default=",".join(KINDS),
                        help="kinds of programs, with commas between (all)")
    parser.add_argument("--start", type=int, default=1, help="the first seed (1)")
    parser.add_argument("--count", type=int, default=25, help="how many seeds of each kind (25)")
    parser.add_argument("--minutes", type=float, help="go on for so long, whatever --count says")
    parser.add_argument("--jobs", type=int, default=os.cpu_count(), help="how many at once")
    parser.add_argument("--limit", type=float, default=60,
                        help="seconds that one build, or one run, may take (60)")
    parser.add_argument("--keep", type=pathlib.Path, default=ROOT / "target/fuzz",
                        help="the folder for programs that fail (target/fuzz)")
    args = parser.parse_args()
    args.kinds = args.kinds.split(",")
    for kind in args.kinds:
        if kind not in KINDS:
            parser.error(f"no kind `{kind}`: there are {', '.join(KINDS)}")
    args.hex, args.keep = args.hex.resolve(), args.keep.resolve()
    if not args.hex.is_file():
        parser.error(f"there is no {args.hex}: `cargo build -p hex-cli -p hex-runtime` makes it")
    return args


def run(command, folder, limit):
    """The exit code (None when it took too long), and what it wrote."""
    env = {**os.environ, "HEX_LEAK_CHECK": "1"}
    # In a group of its own, so that what it started stops with it.
    process = subprocess.Popen(command, cwd=folder, env=env, stdin=subprocess.DEVNULL,
                               stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                               start_new_session=True)
    try:
        out, err = process.communicate(timeout=limit)
        code = process.returncode
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, signal.SIGKILL)
        out, err = process.communicate()
        code = None
    return code, out.decode(errors="replace"), err.decode(errors="replace")


def tail(text):
    return "\n".join(text.strip().splitlines()[-12:])


def problem(hex_binary, folder, expected, release, limit):
    """What is wrong with one build of the program in `folder`, or None."""
    binary = folder / "program"
    binary.unlink(missing_ok=True)
    command = [str(hex_binary), "build", *(["--release"] if release else []), "program.hex"]
    code, out, err = run(command, folder, limit)
    if code is None:
        return f"the build did not end in {limit:g} seconds"
    if code != 0:
        return f"the build failed with {code}:\n{tail(out + err)}"
    code, out, err = run([str(binary)], folder, limit)
    (folder / f"output{'-release' if release else ''}").write_text(out)
    if code is None:
        return f"the program did not end in {limit:g} seconds"
    if code != 0:
        return f"the program exited with {code}:\n{tail(err)}"
    if out != expected:
        for i, (is_, should) in enumerate(itertools.zip_longest(
                out.splitlines(), expected.splitlines())):
            if is_ != should:
                return f"line {i + 1} of the output differs:\n  expected {should}\n  printed  {is_}"
        return "the output differs in how it ends"
    if err:
        return f"the program wrote to stderr:\n{tail(err)}"
    return None


def check(kind, seed, hex_binary, keep, limit):
    """What is wrong with the program of a seed: nothing, or a text."""
    generate, size = KINDS[kind]
    folder = pathlib.Path(tempfile.mkdtemp(prefix=f"hex-fuzz-{kind}-{seed}-"))
    try:
        source, expected = generate(seed, size)
        (folder / "program.hex").write_text(source)
        (folder / "expected").write_text(expected)
        found = []
        for release in (False, True):
            wrong = problem(hex_binary, folder, expected, release, limit)
            if wrong:
                found.append(f"hex build{' --release' if release else ''}: {wrong}")
        if not found:
            return None
        found = "\n".join(found)
        (folder / "problem").write_text(found + "\n")
        shutil.rmtree(folder / "target", ignore_errors=True)
        shutil.copytree(folder, keep / f"{kind}-{seed}", dirs_exist_ok=True)
        return found
    finally:
        shutil.rmtree(folder, ignore_errors=True)


def main():
    args = options()
    started = time.time()
    seeds = itertools.count(args.start)
    if args.minutes is None:
        seeds = range(args.start, args.start + args.count)
    todo = ((kind, seed) for seed in seeds for kind in args.kinds)
    done, failed = collections.Counter(), []
    with ProcessPoolExecutor(args.jobs) as pool:
        running = {}
        while True:
            late = args.minutes is not None and time.time() - started > args.minutes * 60
            # No more than there is work for, so that the time is kept.
            for kind, seed in itertools.islice(todo, 0 if late else args.jobs - len(running)):
                running[pool.submit(check, kind, seed, args.hex, args.keep, args.limit)] = kind, seed
            if not running:
                break
            for ended in wait(running, return_when=FIRST_COMPLETED).done:
                kind, seed = running.pop(ended)
                done[kind] += 1
                found = ended.result()
                if found:
                    failed.append((kind, seed))
                    print(f"== {kind} {seed} ==\n{found}", flush=True)
    counts = ", ".join(f"{done[kind]} {kind}" for kind in args.kinds)
    print(f"{len(failed)} of {sum(done.values())} programs failed ({counts}) "
          f"in {time.time() - started:.0f} s")
    if failed:
        print(f"They are in {args.keep}. Again:")
        for kind, seed in sorted(failed):
            print(f"  scripts/fuzz/fuzz.py --kinds {kind} --start {seed} --count 1")
    if failed or not done:
        sys.exit(1)


if __name__ == "__main__":
    main()
