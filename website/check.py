#!/usr/bin/env python3
"""Checks the built website in public/ for search engine basics and broken links.

Run after website/build.py: python website/check.py
Needs no packages and no network. Exits with status 1 and lists every problem.
"""

from __future__ import annotations

import json
import re
import sys
import xml.etree.ElementTree as ET
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parent
OUT = ROOT / "public"
WORKFLOW = ROOT.parent / ".github" / "workflows" / "windows-release.yml"
SITE = "https://kritzl.org"
NOINDEX_PAGES = {"404.html", "issue.html", "de/issue.html"}


class Page(HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.title = ""
        self.description = ""
        self.canonical = ""
        self.links: list[str] = []
        self.ids: set[str] = set()
        self.images_without_alt: list[str] = []
        self.json_ld: list[str] = []
        self.h1 = 0
        self._inside = ""

    def handle_starttag(self, tag, attrs):
        a = {k: v or "" for k, v in attrs}
        if "id" in a:
            self.ids.add(a["id"])
        if tag == "title" and not self.title:
            self._inside = "title"
        elif tag == "script" and a.get("type") == "application/ld+json":
            self._inside = "ld"
            self.json_ld.append("")
        elif tag == "meta" and a.get("name") == "description":
            self.description = a.get("content", "")
        elif tag == "link" and a.get("rel") == "canonical":
            self.canonical = a.get("href", "")
        elif tag == "h1":
            self.h1 += 1
        if tag == "img" and "alt" not in a:
            self.images_without_alt.append(a.get("src", ""))
        for key in ("href", "src"):
            if a.get(key):
                self.links.append(a[key])

    def handle_endtag(self, tag):
        if tag in ("title", "script"):
            self._inside = ""

    def handle_data(self, data):
        if self._inside == "title":
            self.title += data
        elif self._inside == "ld":
            self.json_ld[-1] += data


def url_of(rel: str) -> str:
    """The public address of a page: Cloudflare serves download.html as /download."""
    path = rel.removesuffix(".html")
    if path == "index" or path.endswith("/index"):
        path = path.removesuffix("index")
    return f"{SITE}/{path}"


def redirect_sources() -> set[str]:
    lines = (OUT / "_redirects").read_text(encoding="utf-8").splitlines()
    return {line.split()[0] for line in lines if line.strip() and not line.startswith("#")}


def resolve(page: Path, path: str, redirects: set[str]) -> Path | None:
    if path in redirects:
        return OUT / "_redirects"
    base = OUT / path.lstrip("/") if path.startswith("/") else page.parent / path
    for candidate in (base, base.with_name(base.name + ".html"), base / "index.html"):
        if candidate.is_file():
            return candidate
    return None


def main() -> int:
    problems: list[str] = []
    redirects = redirect_sources()
    pages: dict[Path, Page] = {}
    for file in sorted(OUT.rglob("*.html")):
        parser = Page()
        parser.feed(file.read_text(encoding="utf-8"))
        pages[file] = parser

    titles: dict[str, str] = {}
    indexed: set[str] = set()
    for file, page in pages.items():
        rel = file.relative_to(OUT).as_posix()
        for target in page.links:
            parts = urlsplit(target)
            if parts.scheme or parts.netloc:
                continue
            found = resolve(file, unquote(parts.path), redirects) if parts.path else file
            if found is None:
                problems.append(f"{rel}: broken link {target}")
            elif parts.fragment and found in pages and parts.fragment not in pages[found].ids:
                problems.append(f"{rel}: missing anchor {target}")
        for src in page.images_without_alt:
            problems.append(f"{rel}: image without alt text: {src}")
        for block in page.json_ld:
            try:
                json.loads(block)
            except ValueError as error:
                problems.append(f"{rel}: invalid JSON-LD: {error}")
        if rel in NOINDEX_PAGES:
            continue
        indexed.add(url_of(rel))
        if not page.title:
            problems.append(f"{rel}: no <title>")
        elif page.title in titles:
            problems.append(f"{rel}: same title as {titles[page.title]}")
        titles[page.title] = rel
        if not page.description:
            problems.append(f"{rel}: no meta description")
        if page.canonical != url_of(rel):
            problems.append(f"{rel}: canonical is '{page.canonical}', expected '{url_of(rel)}'")
        if page.h1 != 1:
            problems.append(f"{rel}: {page.h1} <h1> headings, expected 1")

    ns = {"s": "http://www.sitemaps.org/schemas/sitemap/0.9"}
    listed = {loc.text for loc in ET.parse(OUT / "sitemap.xml").findall(".//s:loc", ns)}
    for url in sorted(indexed - listed):
        problems.append(f"sitemap.xml: {url} is missing")
    for url in sorted(listed - indexed):
        problems.append(f"sitemap.xml: {url} has no indexable page")

    # Every download button must name a file that the release workflow produces.
    workflow = WORKFLOW.read_text(encoding="utf-8")
    texts = [f.read_text(encoding="utf-8") for f in pages] + [(OUT / "_redirects").read_text(encoding="utf-8")]
    for name in sorted({n for t in texts for n in re.findall(r"releases/latest/download/([\w.-]+)", t)}):
        if name not in workflow:
            problems.append(f"download '{name}' is not produced by {WORKFLOW.name}")

    for problem in problems:
        print(problem)
    print(f"{len(pages)} pages checked, {len(problems)} problem(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
