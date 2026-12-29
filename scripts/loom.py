#!/usr/bin/env python3
"""The runtime's code between tasks, in every order of its threads (D425).

    scripts/loom.py                    # every model
    scripts/loom.py shared:: sched::   # those with one of these in the name
    scripts/loom.py weaken             # also: which orderings are needed?
    scripts/loom.py weaken shared.rs   # only those in this file

Each model (crates/hex-runtime/src/models) is a few tasks that run the
runtime's own code. loom runs it again and again, each time in another order
of the threads, with every value that the memory model lets a load see. A
model fails in the order that leaves a task waiting for good, uses a task or
an object after its end, or breaks what the model asserts. Several are
bounded: they try the orders in which threads stop one another at most so
many times, which each says after its name.

`weaken` makes one use of an atomic at a time `Relaxed`, and tells which
model notices. One that none notices is stronger than it must be, or no model
asks for it: a thing to look into, not an error, so it fails nothing. Often
two do the same, and HEX_LOOM_WEAKEN=shared.rs:593:16,shared.rs:603:10, with
places as this writes them, weakens several for the models that are run. It
takes about a quarter of an hour, and is not run by CI.

What the runtime takes from `crate::sync` is loom's; what it takes on trust
 crates/hex-runtime/src/sync.rs. The feature
`loom` of the runtime is for this alone: no build of Hex turns it on.

To see what a model that fails does, step by step:

    LOOM_LOG=info LOOM_LOCATION=1 LOOM_MAX_PREEMPTIONS=2 \\
        scripts/loom.py a_model

HEX_LOOM_JOBS says how many models run at once (3), HEX_LOOM_LIMIT how many
seconds one may take (600). Everything goes in target/loom.
"""

import json
import os
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
JOBS = int(os.environ.get("HEX_LOOM_JOBS", "3"))
LIMIT = float(os.environ.get("HEX_LOOM_LIMIT", "600"))


def build():
    """Builds the runtime's tests with loom, and gives the program."""
    env = dict(
        os.environ,
        CARGO_TARGET_DIR=str(ROOT / "target/loom"),
        # The models are nothing but computing.
        CARGO_PROFILE_DEV_OPT_LEVEL="2",
    )
    command = ["cargo", "test", "-p", "hex-runtime-core", "--lib"]
    command += ["--features", "loom", "--no-run", "--message-format"]
    command += ["json-render-diagnostics"]
    built = subprocess.run(command, cwd=ROOT, env=env, stdout=subprocess.PIPE)
    if built.returncode != 0:
        sys.exit("the runtime does not build with the feature `loom`")
    for line in built.stdout.splitlines():
        program = json.loads(line).get("executable")
        if program:
            return program
    sys.exit("cargo built no tests")


def run(program, model, weaken=None):
    """Runs one model in a process of its own; gives whether it passed (or
    `None` when it was still running at the limit), and what it wrote."""
    env = dict(os.environ)
    env.setdefault("RUST_BACKTRACE", "0")
    if weaken:
        env["HEX_LOOM_WEAKEN"] = weaken
    command = [program, "--exact", model, "--nocapture"]
    try:
        done = subprocess.run(
            command,
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            timeout=LIMIT,
        )
    except subprocess.TimeoutExpired as late:
        return None, (late.stdout or b"").decode(errors="replace")
    return done.returncode == 0, done.stdout.decode(errors="replace")


def took(output):
    """How long the model says it took, in seconds."""
    said = re.search(r"runs, .*, ([0-9.]+) s$", output, re.M)
    return float(said.group(1)) if said else 0.0


def check(program, models, pool):
    """Runs every model once, and stops if one fails."""
    failed = []
    results = pool.map(lambda model: run(program, model), models)
    for model, (passed, output) in zip(models, results):
        said = re.search(r"runs, .*$", output, re.M)
        runs = re.search(r": (\d+ runs, .*)$", output, re.M)
        if passed:
            # Some panic on purpose, and so do not say how far they went.
            print("ok  ", model, f"({runs.group(1)})" if said else "", flush=True)
            continue
        failed.append(model)
        why = "still running at the limit" if passed is None else ""
        print("FAIL", model, why, flush=True)
        if passed is not None:
            print("    " + "\n    ".join(output.strip().splitlines()[:40]))
    if failed:
        sys.exit(f"{len(failed)} of {len(models)} models failed")
    print(f"{len(models)} models passed")


def weaken(program, models, places, pool):
    """Weakens each use of an atomic, and tells which model notices."""
    uses, seconds = {}, {}
    listed = pool.map(lambda model: run(program, model, "list"), models)
    for model, (passed, output) in zip(models, listed):
        if not passed:
            sys.exit(f"{model} fails with nothing weakened")
        seconds[model] = took(output)
        for place, order in re.findall(r"^weaken (\S+) (\w+)$", output, re.M):
            # What a model does itself proves nothing.
            if "/models/" in place or "/sync/model.rs" in place:
                continue
            uses.setdefault((place, order), []).append(model)

    def one(use):
        # The quick ones first; one that notices is enough.
        late = False
        for model in sorted(uses[use], key=seconds.get):
            passed, _ = run(program, model, use[0])
            if passed is False:
                return model
            late = late or passed is None
        return "?" if late else None

    def key(use):
        file, line, column = use[0].rsplit(":", 2)
        return file, int(line), int(column)

    wanted = sorted(
        (u for u in uses if not places or any(p in u[0] for p in places)), key=key
    )
    unnoticed = 0
    for (place, order), by in zip(wanted, pool.map(one, wanted)):
        file, line, _ = place.rsplit(":", 2)
        code = (ROOT / file).read_text().splitlines()[int(line) - 1].strip()
        if by and by != "?":
            print(f"needed     {place} {order}: {by}", flush=True)
            continue
        unnoticed += 1
        why = " (a model was still running at the limit)" if by else ""
        print(f"unnoticed  {place} {order}{why}\n           {code}", flush=True)
    print(f"{len(wanted)} orderings, {unnoticed} that no model needs")


def main():
    arguments = sys.argv[1:]
    if "-h" in arguments or "--help" in arguments:
        print(__doc__.strip())
        return
    weakening = arguments[:1] == ["weaken"]
    if weakening:
        arguments = arguments[1:]
    program = build()
    listed = subprocess.run(
        [program, "--list"], stdout=subprocess.PIPE, text=True, check=True
    )
    models = re.findall(r"^(\S*models::\S+): test$", listed.stdout, re.M)
    if not weakening:
        models = [m for m in models if not arguments or any(a in m for a in arguments)]
    if not models:
        sys.exit("no model has such a name")
    with ThreadPoolExecutor(JOBS) as pool:
        if weakening:
            weaken(program, models, arguments, pool)
        else:
            check(program, models, pool)


if __name__ == "__main__":
    main()
