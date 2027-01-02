#!/usr/bin/env python3
"""Tries `hex` with random programs about which something is known.

  cargo build -p hex-cli -p hex-runtime
  cargo build -p hex-codegen --example mutants      # for the kinds `mutants` and `escapes`
  scripts/fuzz/fuzz.py                              # seeds 1 to 25 of each kind
  scripts/fuzz/fuzz.py --kinds numbers --start 17 --count 1    # one of them
  scripts/fuzz/fuzz.py --start 5000 --minutes 30    # new ones, for a while

For most kinds a generator makes a program and works out in Python what it
prints. The program is built twice, as `hex build` and as
`hex build --release`, and each binary has to print exactly that, exit with
0, and free all it made (HEX_LEAK_CHECK). So a wrong output, a crash, a leak,
a build that fails and one that never ends are all found:

  values    values that share memory, changed in place (gen_values.py)
  tasks     the same values changed by eight tasks at once (gen_values.py)
  loops     loops over arrays, with indexes in and out of range (gen_loops.py)
  numbers   numbers of every size, in records and variants (gen_numbers.py)
  params    functions of up to thirty parameters, on the stack when they do
            not fit in the registers (gen_params.py)
  tails     functions that end in calls of each other, deeper than the stack
            has room for (gen_tails.py)
  generics  the same code at types of every shape (gen_generics.py)
  traits    traits, impls with a `where` or for some types only, and generic
            functions in three files (gen_traits.py)
  sets      variables that a `switch`, a `try` or a `let ... else` takes apart,
            and a branch or a loop sets to another constructor (gen_sets.py)
  derives   attributes read by a derive in another file, on fields of every
            type, generic, optional and copied ones too (gen_derives.py)

The other kinds know something else about their programs:

  switches  which cases of a `switch` are missing or never reached, and which
            one a value takes (gen_switches.py)
  escapes   a closure that is kept changes a `let mut`: every way to keep it
            has to be refused, by the type checker and by the second look at
            closures in the code made of the program (gen_escapes.py)
  calls     functions of the stdlib with extreme arguments: a panic is fine,
            a crash is not (gen_calls.py)
  rebuilds  programs built one over the other in one folder: each prints what
            it prints when built alone (rebuilds.py)
  loose     programs written without care for their types, of which what the
            type checker refuses is taken out: the second type checker accepts
            the rest too, and both builds do the same with it (gen_loose.py)
  elsewhere the same, for types that are asked for something in one place
            and found in another: in another file, by a `try`, behind an
            alias of a bare `'a`, in a copied attribute (gen_elsewhere.py)
  mutants   correct programs of this repository, changed at random: what the
            type checker accepts, the second type checker accepts too, and
            both builds do the same with it
            (crates/hex-codegen/examples/mutants.rs)

The same seed gives the same program; for `calls` and `mutants`, which read
`lib/` and the programs of the repository, at the same commit. A program that
fails is kept in --keep, with what was expected; CI uploads that folder
(.github/workflows/fuzz.yml).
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

import gen_calls
import gen_derives
import gen_elsewhere
import gen_escapes
import gen_generics
import gen_loops
import gen_loose
import gen_numbers
import gen_params
import gen_sets
import gen_switches
import gen_tails
import gen_traits
import gen_values
import rebuilds

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent


def options():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--hex", type=pathlib.Path, default=ROOT / "target/debug/hex",
                        help="the compiler to try (target/debug/hex)")
    parser.add_argument("--mutants", type=pathlib.Path,
                        help="the program for the kinds `mutants` and `escapes` "
                             "(examples/mutants beside --hex)")
    parser.add_argument("--kinds", default=",".join(KINDS),
                        help="kinds of programs, with commas between (all)")
    parser.add_argument("--start", type=int, default=1, help="the first seed (1)")
    parser.add_argument("--count", type=int, default=25, help="how many seeds of each kind (25)")
    parser.add_argument("--minutes", type=float, help="go on for so long, whatever --count says")
    parser.add_argument("--jobs", type=int, default=os.cpu_count(), help="how many at once")
    # A compiler built for debugging needs twenty seconds for the largest
    # programs, and a busy machine in CI three times that.
    parser.add_argument("--limit", type=float, default=180,
                        help="seconds that one build, or one run, may take (180)")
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
    args.mutants = (args.mutants or args.hex.parent / "examples/mutants").resolve()
    if {"mutants", "escapes"} & set(args.kinds) and not args.mutants.is_file():
        parser.error(f"there is no {args.mutants}: "
                     "`cargo build -p hex-codegen --example mutants` makes it")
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
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except PermissionError:
            pass  # What macOS says of a group that has just ended.
        out, err = process.communicate()
        code = None
    return code, out.decode(errors="replace"), err.decode(errors="replace")


def tail(text):
    return "\n".join(text.strip().splitlines()[-12:])


class Trial:
    """A folder for the program of a seed, and the compiler to try on it."""

    def __init__(self, folder, tools):
        self.folder, self.tools = folder, tools

    def build(self, source, name="program", release=False):
        """Builds `source` as `name`: the exit code, and what `hex` said."""
        (self.folder / f"{name}.hex").write_text(source)
        (self.folder / name).unlink(missing_ok=True)
        command = [str(self.tools.hex), "build", *(["--release"] if release else []),
                   f"{name}.hex"]
        code, out, err = run(command, self.folder, self.tools.limit)
        return code, out + err

    def run(self, *command):
        return run([str(part) for part in command], self.folder, self.tools.limit)

    def build_problem(self, code, said):
        """What is wrong with a build that has to work, or None."""
        if code is None:
            return f"the build did not end in {self.tools.limit:g} seconds"
        return f"the build failed with {code}:\n{tail(said)}" if code else None

    def output_problem(self, expected, name="program", release=False):
        """What is wrong with a run of the binary `name`, or None."""
        code, out, err = self.run(self.folder / name)
        (self.folder / f"output{'-release' if release else ''}").write_text(out)
        if code is None:
            return f"the program did not end in {self.tools.limit:g} seconds"
        if code != 0:
            return f"the program exited with {code}:\n{tail(err)}"
        if out != expected:
            for i, (is_, should) in enumerate(itertools.zip_longest(
                    out.splitlines(), expected.splitlines())):
                if is_ != should:
                    return (f"line {i + 1} of the output differs:\n"
                            f"  expected {should}\n  printed  {is_}")
            return "the output differs in how it ends"
        if err:
            return f"the program wrote to stderr:\n{tail(err)}"
        return None

    def prints(self, source, expected):
        """What is wrong with `source`, built by both backends."""
        (self.folder / "expected").write_text(expected)
        found = []
        for release in (False, True):
            wrong = (self.build_problem(*self.build(source, release=release))
                     or self.output_problem(expected, release=release))
            if wrong:
                found.append(f"hex build{' --release' if release else ''}: {wrong}")
        return found

    def both_ways(self, name="program", seconds=5):
        """What is wrong with a program of which nothing is known: a build that
        fails, a crash, a leak, or a release build that does something else."""
        source, runs = (self.folder / f"{name}.hex").read_text(), []
        for release in (False, True):
            build = f"hex build{' --release' if release else ''}"
            wrong = self.build_problem(*self.build(source, name, release))
            if wrong:
                return [f"{build}: {wrong}"]
            code, out, err = run([str(self.folder / name)], self.folder, seconds)
            # A change can make a loop that never ends.
            if code is None:
                return []
            # The end of `main`: `Ok`, an `Error`, or a panic.
            if code not in (0, 1, 101):
                return [f"{build}: the program exited with {code}:\n{tail(err)}"]
            if code == 0 and err:
                return [f"{build}: the program wrote to stderr:\n{tail(err)}"]
            # What a program says that sees for itself that something is wrong.
            if "panic: wrong: " in err:
                return [f"{build}: {tail(err)}"]
            runs.append((code, out, err))
        if runs[0] != runs[1]:
            return [f"the release build does something else: {runs[0]!r:.600}\n{runs[1]!r:.600}"]
        return []


def printing(generate, size):
    """The check of a kind whose generator says what a program prints."""
    return lambda seed, trial: trial.prints(*generate(seed, size))


def mutants(seed, trial):
    """The program that changes others does all of it, in one process; some
    of what it accepted runs here."""
    # About 80 programs, some 20 seconds of work: a busy machine needs longer.
    limit = 2 * trial.tools.limit
    command = [str(part) for part in (trial.tools.mutants, ROOT, trial.folder, seed)]
    code, out, err = run(command, trial.folder, limit)
    if code is None:
        return [f"the changed programs of a seed took over {limit:g} seconds"]
    found = [f"exit {code}:\n{err.strip()}"] if code else []
    for name in out.split():
        found += [f"{name}: {wrong}" for wrong in trial.both_ways(name.removesuffix(".hex"))]
    return found


# What each kind finds wrong with the program of a seed: a list of texts.
KINDS = {
    "values": printing(gen_values.program, 12),
    "tasks": printing(gen_values.tasks_program, 12),
    "loops": printing(gen_loops.program, 12),
    "numbers": printing(gen_numbers.program, 12),
    "params": printing(gen_params.program, 6),
    "tails": printing(gen_tails.program, 4),
    "generics": printing(gen_generics.program, 4),
    "sets": printing(gen_sets.program, 5),
    "traits": gen_traits.check,
    "derives": gen_derives.check,
    "switches": gen_switches.check,
    "escapes": gen_escapes.check,
    "calls": gen_calls.check,
    "rebuilds": rebuilds.check,
    "loose": gen_loose.check,
    "elsewhere": gen_elsewhere.check,
    "mutants": mutants,
}


def check(kind, seed, tools):
    """What is wrong with the program of a seed: nothing, or a text."""
    folder = pathlib.Path(tempfile.mkdtemp(prefix=f"hex-fuzz-{kind}-{seed}-"))
    try:
        found = KINDS[kind](seed, Trial(folder, tools))
        if not found:
            return None
        found = "\n".join(found)
        (folder / "problem").write_text(found + "\n")
        shutil.rmtree(folder / "target", ignore_errors=True)
        shutil.copytree(folder, tools.keep / f"{kind}-{seed}", dirs_exist_ok=True)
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
                running[pool.submit(check, kind, seed, args)] = kind, seed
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
