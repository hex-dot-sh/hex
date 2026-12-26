#!/usr/bin/env python3
"""Adds to a sitemap when the text of each page last changed.

    scripts/site-lastmod.py site/cloudflare/dist/sitemap.xml

The date is that of the last commit of the file a page is written from: a file
of site/web/content/, a spec file, or a module of lib/. A page with no such
file (a list of links) gets no date, since a guess is worse for a search
engine than none.
"""
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONTENT = ROOT / "site/web/content"
SPEC = {"overview": "overview.md", "reference": "reference.md", "stdlib": "stdlib.md"}


def commit_dates():
    """The day of the last commit of every file a page can come from."""
    log = subprocess.run(
        ["git", "-C", ROOT, "log", "--format=@%cs", "--name-only", "--",
         "site/web", "docs/spec", "lib"],
        check=True, capture_output=True, text=True).stdout
    dates, day = {}, ""
    for line in log.splitlines():
        if line.startswith("@"):
            day = line[1:]
        elif line:
            dates.setdefault(line, day)
    return dates


def sources():
    """The file of each page, by address."""
    files = {"/": "site/web/src/landing.hex",
             "/install": "site/web/content/install.md",
             "/design": "site/web/src/design.hex"}
    for path in CONTENT.rglob("*.md"):
        slug = re.sub(r"^\d+-", "", path.stem)
        group = path.relative_to(CONTENT).parts[0]
        base = {"learn": "/learn", "project": "/learn/project", "guides": "/guides"}.get(group)
        if base:
            files[f"{base}/{slug}"] = str(path.relative_to(ROOT))
    for path in (ROOT / "lib").rglob("*.hex"):
        files[f"/std/{path.stem}"] = str(path.relative_to(ROOT))
    return files


def main():
    sitemap = Path(sys.argv[1])
    dates, files = commit_dates(), sources()

    def dated(match):
        page = match[2] or "/"
        book = SPEC.get(page.split("/")[1])
        day = dates.get(f"docs/spec/{book}" if book else files.get(page, ""))
        return match[1] + (f"<lastmod>{day}</lastmod>" if day else "")

    text = sitemap.read_text()
    sitemap.write_text(re.sub(r"(<loc>https://[^/<]+(/[^<]*)</loc>)", dated, text))


if __name__ == "__main__":
    main()
