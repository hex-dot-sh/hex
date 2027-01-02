"""HTTP rows of docs/bench/blood.md: `/plaintext`, `/json` and `/update` with
bench/load, the servers in turn.

    python3 -I bench/blood/http.py <bin dir> <load> [seconds] [rounds] [connections]

<bin dir> holds `hex/web-http`, `hex/web-update` and `blood/web`. Blood's
`http.serve` runs on one thread, so Hex runs twice: with every core, and with
HEX_WORKERS=1. CPU time per request is the server's own, from `ps`.
"""

import os
import re
import statistics
import subprocess
import sys
import time
import urllib.request

bins, load = sys.argv[1:3]
seconds = int(sys.argv[3]) if len(sys.argv) > 3 else 3
rounds = int(sys.argv[4]) if len(sys.argv) > 4 else 3
connections = sys.argv[5] if len(sys.argv) > 5 else "64"
BODY = '{"id":7,"name":"widget","count":1,"note":"kept as it arrived","tags":["red","round"]}'
WANT = BODY.replace('"widget"', '"widget!"').replace('"count":1', '"count":2')
ONE = {"HEX_WORKERS": "1"}
TESTS = {
    "plaintext": ([], b"Hello, World!", "web-http"),
    "json": ([], b'{"message":"Hello, World!"}', "web-http"),
    "update": (["-method", "POST", "-body", BODY], WANT.encode(), "web-update"),
}


def cpu_seconds(pid):
    text = subprocess.check_output(["ps", "-o", "time=", "-p", str(pid)], text=True).strip()
    minutes, rest = text.rsplit(":", 1)
    return int(minutes.split(":")[-1]) * 60 + float(rest)


def rss(pid):
    return int(subprocess.check_output(["ps", "-o", "rss=", "-p", str(pid)], text=True)) / 1024


def main():
    print(f"load at start {os.getloadavg()}")
    print("| test | server | req/s | p50 | p99 | CPU us/request | MB after |")
    print("| --- | --- | ---: | ---: | ---: | ---: | ---: |")
    port = 18720
    for test, (extra, want, hex_name) in TESTS.items():
        servers = {
            "hex": (f"{bins}/hex/{hex_name}", {}),
            "hex, 1 worker": (f"{bins}/hex/{hex_name}", ONE),
            "blood": (f"{bins}/blood/web", {}),
        }
        running, rows = {}, {name: [] for name in servers}
        for name, (path, env) in servers.items():
            port += 1
            child = subprocess.Popen(
                [path, str(port)], env={**os.environ, **env}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
            )
            running[name] = (child, port)
            url = f"http://127.0.0.1:{port}/{test}"
            data = BODY.encode() if test == "update" else None
            for _ in range(100):
                try:
                    request = urllib.request.Request(url, data, {"Content-Type": "application/json"})
                    answer = urllib.request.urlopen(request).read()
                    break
                except OSError:
                    time.sleep(0.1)
            if answer != want:
                sys.exit(f"{test} {name}: {answer!r}")
        for _ in range(rounds):
            for name, (child, at) in running.items():
                before = cpu_seconds(child.pid)
                command = [load, "-addr", f"127.0.0.1:{at}", "-path", f"/{test}", "-c", connections]
                out = subprocess.check_output([*command, "-d", f"{seconds}s", "-w", "0s", *extra], text=True)
                used = cpu_seconds(child.pid) - before
                rps, p50, p99 = re.search(r"(\d+) req/s\s+p50 (\S+)\s+p99 (\S+)", out).groups()
                rows[name].append((int(rps), p50, p99, used / (int(rps) * seconds) * 1e6, rss(child.pid)))
        for name, numbers in rows.items():
            middle = sorted(numbers)[len(numbers) // 2]
            cpu = statistics.median(n[3] for n in numbers)
            print(f"| {test} | {name} | {middle[0]} | {middle[1]} | {middle[2]} | {cpu:.1f} | {middle[4]:.0f} |", flush=True)
        for child, _ in running.values():
            child.kill()
            child.wait()
    print(f"load at end {os.getloadavg()}")


if __name__ == "__main__":
    main()
