#!/usr/bin/env python3
"""Compares a published hex.sh with site/cloudflare/dist (DEP8).

  scripts/site-check.py https://hex.sh

Every page and file has to answer 200 with the bytes of the build, an address
with nothing 404 with the page for it, the security headers have to be there,
and each old address of _redirects has to lead to its page.
"""
import pathlib
import sys
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor

base = sys.argv[1].rstrip("/")
dist = pathlib.Path(__file__).resolve().parent.parent / "site/cloudflare/dist"
TYPES = {".html": "text/html", ".css": "text/css", ".json": "application/json",
         ".svg": "image/svg+xml", ".js": "javascript", ".sh": "text/plain",
         ".xml": "application/xml", ".txt": "text/plain", ".png": "image/png"}
# The lists of the releases have no suffix, or that of a version.


def get(path):
    request = urllib.request.Request(base + path, headers={"User-Agent": "site-check"})
    try:
        with urllib.request.urlopen(request, timeout=30) as answer:
            return answer.status, answer.headers, answer.read(), answer.url
    except urllib.error.HTTPError as answer:
        return answer.code, answer.headers, answer.read(), answer.url
    except urllib.error.URLError as why:
        sys.exit(f"site-check: {base} does not answer: {why.reason}")


def check(file):
    name = file.relative_to(dist).as_posix()
    path = "/" + (name.removesuffix("index.html").rstrip("/") if name.endswith("index.html") else name)
    status, headers, body, url = get(path)
    kind = headers.get("content-type", "")
    if status != 200 or url != base + path:
        return f"{path}: {status} at {url}"
    if TYPES.get(file.suffix, "text/plain") not in kind:
        return f"{path}: is {kind}"
    # Cloudflare writes its own lines before those of the site.
    if path == "/robots.txt" and body.endswith(file.read_bytes()):
        return None
    if body != file.read_bytes():
        return f"{path}: differs from the build"
    return None


files = [f for f in dist.rglob("*") if f.is_file() and f.name not in ("_headers", "_redirects", "404.html")]
with ThreadPoolExecutor(8) as pool:
    wrong = [w for w in pool.map(check, files) if w]
status, _, body, _ = get("/nothing-here")
if status != 404 or body != (dist / "404.html").read_bytes():
    wrong.append(f"/nothing-here: {status}, or not the page for it")
_, headers, _, _ = get("/")
for name in ("content-security-policy", "strict-transport-security", "x-content-type-options"):
    if name not in headers:
        wrong.append(f"/: no {name}")
moved = [line.split() for line in (dist / "_redirects").read_text().splitlines()
         if line.startswith("/")]
for old, new, _ in moved:
    status, _, _, url = get(old.replace("*", "any"))
    if status != 200 or url != base + new:
        wrong.append(f"{old}: {status} at {url}, not {new}")
print("\n".join(wrong) or f"{len(files)} addresses of {base} are as built, and {len(moved)} old ones lead on")
sys.exit(1 if wrong else 0)
