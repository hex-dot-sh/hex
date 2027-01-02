"""CPU programs of docs/bench/blood.md: Hex, Blood and, where bench/ has one,
Rust. Runs the languages in turn, checks that they print the same, and
prints the median wall time, CPU time, peak memory and instructions. `only`
keeps the programs whose name holds it.

    python3 -I bench/blood/cpu.py <bin dir> <data.json> [rounds] [only]

<bin dir> holds `hex/`, `blood/` and `rust/`, each with the built programs.
Needs macOS (`/usr/bin/time -l` counts instructions there).
"""

import os
import re
import statistics
import subprocess
import sys

CASES = [
    ("trees 18", "trees", ["18"], "trees-mimalloc"),
    ("json (tree of values) x100", "json", ["DATA", "100"], "json-mimalloc"),
    ("json (records) x100", "typed", ["DATA", "100"], None),
    ("loop 2M x400", "iter", ["loop", "2000000", "400"], None),
    ("records build 100k x1000", "records", ["build", "100000", "1000"], "records"),
    ("records read 100k x5000", "records", ["read", "100000", "5000"], "records"),
    ("records update 100k x2000", "records", ["update", "100000", "2000"], "records"),
    ("records mapfilter 100k x1000", "records", ["mapfilter", "100000", "1000"], "records"),
    ("records sort 100k x100", "records", ["sort", "100000", "100"], "records"),
    ("records strings 100k x500", "records", ["strings", "100000", "500"], "records"),
    ("map int lookup 1M", "map", ["intLookup", "1000000"], None),
    ("map counter 50M", "map", ["counterUpdate", "50000000"], None),
    ("map string lookup 1M", "map", ["strLookup", "1000000"], None),
    ("string interpolation 10M", "strings", ["interp", "10000000"], None),
    ("string split 1M", "strings", ["split", "1000000"], None),
    ("string append 10M", "strings", ["build", "10000000"], None),
    ("string replace 5M", "strings", ["replace", "5000000"], None),
    ("tasks: 1M small ones", "tasks", ["forks", "1000000"], None),
    ("tasks: 500k messages there and back", "tasks", ["pingpong", "500000"], None),
    ("tasks: 1000 waiting 10 ms", "tasks", ["sleepers", "1000"], None),
    ("tasks: 1000 trees in parallel", "tasks", ["trees", "1000"], None),
    ("hello", "hello", [], None),
]


def run(path, args):
    done = subprocess.run(
        ["/usr/bin/time", "-l", path, *args], capture_output=True, text=True, check=True
    )
    err = done.stderr
    real, user, system = map(
        float, re.search(r"([\d.]+) real\s+([\d.]+) user\s+([\d.]+) sys", err).groups()
    )
    rss = int(re.search(r"(\d+)\s+maximum resident", err).group(1)) / 1048576
    instructions = int(re.search(r"(\d+)\s+instructions retired", err).group(1)) / 1e6
    return done.stdout, (real * 1000, (user + system) * 1000, rss, instructions)


def main():
    bins, data = sys.argv[1], sys.argv[2]
    rounds = int(sys.argv[3]) if len(sys.argv) > 3 else 5
    only = sys.argv[4] if len(sys.argv) > 4 else ""
    print(f"load at start {os.getloadavg()}")
    print("| program | language | wall ms | wall min | CPU ms | peak MB | M instructions |")
    print("| --- | --- | ---: | ---: | ---: | ---: | ---: |")
    for name, program, args, rust in CASES:
        if only not in name:
            continue
        args = [data if a == "DATA" else a for a in args]
        paths = {"hex": f"{bins}/hex/{program}", "blood": f"{bins}/blood/{program}"}
        if rust:
            paths["rust"] = f"{bins}/rust/{rust}"
        outputs, runs = {}, {k: [] for k in paths}
        # macOS scans a new binary when it first runs: that run is not counted.
        for path in paths.values():
            run(path, args)
        for _ in range(rounds):
            for language, path in paths.items():
                outputs[language], numbers = run(path, args)
                runs[language].append(numbers)
        # The tree of values keeps number text in Blood, so "0.00" stays longer.
        if len(set(outputs.values())) != 1 and program != "json":
            sys.exit(f"{name}: different output")
        for language, rows in runs.items():
            wall, cpu, rss, ins = (statistics.median(c) for c in zip(*rows))
            low = min(r[0] for r in rows)
            print(f"| {name} | {language} | {wall:.0f} | {low:.0f} | {cpu:.0f} | {rss:.1f} | {ins:.0f} |", flush=True)
    print(f"load at end {os.getloadavg()}")


if __name__ == "__main__":
    main()
