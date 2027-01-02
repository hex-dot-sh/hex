"""The JSON API and SQLite rows of docs/bench/blood.md.

    python3 -I bench/blood/api.py <work dir> <load> sql|http <name>=<program>...

Every program is bench/blood/hex/api or bench/blood/api, and must print the
same checksums and give the same answers (compared as JSON). They take
turns. CPU time is the program's own (user and system), instructions come
from `/usr/bin/time -l` (macOS). SYNC=FULL flushes the log on each commit.
A name that ends in `-1` runs with HEX_WORKERS=1. ONLY="100 rows" runs the
tests of that name alone.
"""

import json
import os
import re
import sqlite3
import statistics
import subprocess
import sys
import time
import urllib.request

work, load, part = sys.argv[1:4]
programs = dict(p.split("=", 1) for p in sys.argv[4:])
rounds = int(os.environ.get("ROUNDS", "3"))
seconds = int(os.environ.get("SECONDS_EACH", "2"))
TESTS = {"point": 100000, "page": 5000, "scan": 200, "insert_tx": 100000, "insert_each": 5000}
ONLY = os.environ.get("ONLY", "")
DRAFT = {"name": "widget", "qty": 3, "price": 9.75, "note": "kept as it arrived"}


def database(path):
    for end in ("", "-wal", "-shm"):
        if os.path.exists(path + end):
            os.remove(path + end)
    db = sqlite3.connect(path)
    db.execute("PRAGMA journal_mode = WAL")
    for table in ("items", "log"):
        db.execute(
            f"CREATE TABLE {table}(id INTEGER PRIMARY KEY, name TEXT NOT NULL, "
            "qty INTEGER NOT NULL, price REAL NOT NULL, note TEXT NOT NULL)"
        )
    rows = [(i, f"item {i}", i * 37 % 1000, i % 500 + 0.25, f"note {i} on an item") for i in range(1, 10001)]
    db.executemany("INSERT INTO items VALUES(?, ?, ?, ?, ?)", rows)
    db.commit()
    db.execute("PRAGMA wal_checkpoint(TRUNCATE)")
    db.close()


def environment(name):
    return {**os.environ, **({"HEX_WORKERS": "1"} if name.endswith("-1") else {})}


def sql():
    print("| test | program | wall ms | CPU ms | M instructions | MB |")
    print("| --- | --- | ---: | ---: | ---: | ---: |")
    for test, n in TESTS.items():
        if ONLY not in ("", test):
            continue
        rows, answers = {name: [] for name in programs}, {}
        for _ in range(rounds):
            for name, program in programs.items():
                path = f"{work}/sql.db"
                database(path)
                done = subprocess.run(
                    ["/usr/bin/time", "-l", program, test, str(n), path],
                    env=environment(name), capture_output=True, text=True,
                )
                if done.returncode:
                    sys.exit(f"{test} {name}: {done.stderr}")
                answers[name] = done.stdout.strip()
                real, user, system = map(float, re.search(r"(\S+) real\s+(\S+) user\s+(\S+) sys", done.stderr).groups())
                count = int(re.search(r"(\d+)\s+instructions retired", done.stderr).group(1))
                memory = int(re.search(r"(\d+)\s+maximum resident", done.stderr).group(1))
                rows[name].append((real * 1e3, (user + system) * 1e3, count / 1e6, memory / 2**20))
        if len(set(answers.values())) != 1:
            sys.exit(f"{test}: {answers}")
        for name, numbers in rows.items():
            print(f"| {test} | {name} | " + " | ".join(f"{statistics.median(c):.0f}" for c in zip(*numbers)) + " |", flush=True)


def cpu_seconds(pid):
    text = subprocess.check_output(["ps", "-o", "time=", "-p", str(pid)], text=True).strip()
    minutes, rest = text.rsplit(":", 1)
    return int(minutes.split(":")[-1]) * 60 + float(rest)


def http():
    page = [
        {"id": i, "name": f"item {i}", "qty": i * 37 % 1000, "price": i % 500 + 0.25, "note": f"note {i} on an item"}
        for i in range(4001, 4101)
    ]
    compact = lambda v: json.dumps(v, separators=(",", ":"))
    tests = {
        "list, memory": ("/list", None, page),
        "sum, memory": ("/sum", compact(page), {"count": 100, "total": sum(i["qty"] for i in page)}),
        "one row": ("/db/items/4001", None, page[0]),
        "100 rows": ("/db/page/4000", None, page),
        "insert": ("/db/items", compact(DRAFT), {"id": 1, **DRAFT}),
    }
    print("| route | program | req/s | p50 | p99 | CPU us/request | MB |")
    print("| --- | --- | ---: | ---: | ---: | ---: | ---: |")
    port = 18800 + os.getpid() % 500
    for test, (route, body, want) in tests.items():
        if ONLY not in ("", test):
            continue
        running, rows = {}, {name: [] for name in programs}
        try:
            for name, program in programs.items():
                port += 1
                path = f"{work}/http-{name}.db"
                database(path)
                child = subprocess.Popen(
                    [program, "serve", str(port), path], env=environment(name), stdout=subprocess.DEVNULL
                )
                running[name] = (child, port)
                answer = None
                for _ in range(100):
                    try:
                        request = urllib.request.Request(
                            f"http://127.0.0.1:{port}{route}", body and body.encode(), {"Content-Type": "application/json"}
                        )
                        answer = json.load(urllib.request.urlopen(request))
                        break
                    except OSError as e:
                        last = e
                        time.sleep(0.05)
                if answer != want:
                    sys.exit(f"{test} {name}: {str(answer)[:300]} {last if answer is None else ''}")
            for _ in range(rounds):
                for name, (child, at) in running.items():
                    command = [load, "-addr", f"127.0.0.1:{at}", "-path", route, "-c", "64", "-d", f"{seconds}s", "-w", "0s"]
                    if body:
                        command += ["-method", "POST", "-body", body]
                    before = cpu_seconds(child.pid)
                    out = subprocess.run(command, capture_output=True, text=True)
                    used = cpu_seconds(child.pid) - before
                    found = re.search(r"(\d+) req/s\s+p50 (\S+)\s+p99 (\S+)", out.stdout)
                    if out.returncode or not found:
                        sys.exit(f"{test} {name}: {out.stdout} {out.stderr}")
                    rate = int(found.group(1))
                    memory = int(subprocess.check_output(["ps", "-o", "rss=", "-p", str(child.pid)], text=True)) / 1024
                    rows[name].append((rate, found.group(2), found.group(3), used / (rate * seconds) * 1e6, memory))
        finally:
            for child, _ in running.values():
                child.kill()
                child.wait()
        for name, numbers in rows.items():
            rate, p50, p99, used, memory = sorted(numbers)[len(numbers) // 2]
            used = statistics.median(n[3] for n in numbers)
            print(f"| {test} | {name} | {rate} | {p50} | {p99} | {used:.1f} | {memory:.0f} |", flush=True)


print(f"load at start {os.getloadavg()}, SYNC={os.environ.get('SYNC', 'NORMAL')}")
{"sql": sql, "http": http}[part]()
