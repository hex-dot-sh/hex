#!/usr/bin/env python3
"""Sends every program of the built pages to a Run server, as the buttons do (DEP10).

  RUN_URL=https://run.hex.sh/run scripts/site-deploy.sh
  scripts/run-pages.py site/cloudflare/dist http://localhost:8090 [--jobs 4] [--every 1]

A program has to end well, or its page has to show the message it fails
with. `--every 10` takes each tenth. The server counts the programs of one
address: behind Fly.io this needs a pause (`--pause 3.1`, with `--jobs 1`).
"""
import argparse
import json
import pathlib
import time
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from html.parser import HTMLParser

options = argparse.ArgumentParser()
options.add_argument("dist", type=pathlib.Path)
options.add_argument("base")
options.add_argument("--origin", default="https://hex.sh")
options.add_argument("--only", default="", help="pages whose path starts so")
options.add_argument("--jobs", type=int, default=4)
options.add_argument("--every", type=int, default=1)
options.add_argument("--pause", type=float, default=0)
options = options.parse_args()


class Page(HTMLParser):
    """The figures with a Run, the editors in them, and the text of the page."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.figures, self.areas, self.text = [], [], []
        self.figure = self.area = None

    def handle_starttag(self, tag, attributes):
        a = dict(attributes)
        if tag == "figure" and "run" in (a.get("class") or "").split():
            self.figure = len(self.figures)
            self.figures.append((a.get("data-mode") or "", a.get("data-group") or ""))
        elif tag == "textarea":
            self.area = [self.figure, a.get("data-group") or "", a.get("data-path") or "", ""]

    def handle_endtag(self, tag):
        if tag == "figure":
            self.figure = None
        elif tag == "textarea" and self.area:
            # A browser drops one newline after the tag.
            self.area[3] = self.area[3].removeprefix("\n")
            self.areas.append(self.area)
            self.area = None

    def handle_data(self, data):
        self.text.append(data)
        if self.area:
            self.area[3] += data


programs = {}
for path in sorted(options.dist.rglob("*.html")):
    page = Page()
    page.feed(path.read_text())
    for number, (mode, group) in enumerate(page.figures):
        files = {p: text for figure, g, p, text in page.areas
                 if (g == group if group else figure == number)}
        body = json.dumps({"mode": mode, "files": [{"path": p, "text": t} for p, t in files.items()]})
        programs.setdefault(body, (str(path.relative_to(options.dist)), "".join(page.text)))
chosen = [item for item in programs.items() if item[1][0].startswith(options.only)]
chosen = chosen[:: options.every]
print(f"{len(programs)} different programs, {len(chosen)} to run", flush=True)


def run(numbered):
    number, (body, (page, text)) = numbered
    time.sleep(options.pause)
    request = urllib.request.Request(options.base.rstrip("/") + "/run", body.encode(), {
        "content-type": "application/json", "origin": options.origin, "user-agent": "run-pages",
        "fly-client-ip": f"198.18.{number // 250}.{number % 250}"})
    start = time.time()
    try:
        with urllib.request.urlopen(request, timeout=120) as answer:
            said = json.loads(answer.read())
    except urllib.error.HTTPError as answer:
        said = {"ok": False, "status": f"http {answer.code}", "stderr": answer.read().decode(errors="replace")}
    except (OSError, ValueError) as why:
        said = {"ok": False, "status": "no answer", "stderr": str(why)}
    took = time.time() - start
    first = said["stderr"].split("\n")[0]
    good = said["ok"] or (first != "" and first in text)
    if not good:
        print(f"WRONG {page}: {said['status']} {took:.1f}s\n{said['stderr'][:600]}\n"
              f"{json.loads(body)['files'][:1]}\n", flush=True)
    return good, took


with ThreadPoolExecutor(options.jobs) as pool:
    results = list(pool.map(run, enumerate(chosen)))
times = sorted(took for _, took in results)
wrong = sum(not good for good, _ in results)
print(f"{wrong} wrong of {len(results)}; half within {times[len(times) // 2]:.1f}s, slowest {times[-1]:.1f}s")
raise SystemExit(wrong > 0)
