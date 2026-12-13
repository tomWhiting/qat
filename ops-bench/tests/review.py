"""Check the generated review against the original Git blobs, from the repo root."""
from decimal import Decimal
from functools import lru_cache
from html.parser import HTMLParser
from pathlib import Path
import re
import subprocess
import sys


REV = "5c870c675ed8697b26386eee324e684e7cea610f"


@lru_cache(maxsize=7)
def blob(rev, path):
    return subprocess.check_output(["git", "--no-replace-objects", "--no-lazy-fetch",
                                    "cat-file", "blob", f"{rev}:{path}"])


class Page(HTMLParser):
    def __init__(self):
        super().__init__()
        self.links = []
        self.navigation = {}
        self.ids = set()
        self.cells = []
        self.sources = []
        self.key = None
        self.text = {}

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if "id" in a:
            assert a["id"] not in self.ids
            self.ids.add(a["id"])
        if tag == "a":
            href = a["href"]
            if "id" in a:
                self.navigation[a["id"]] = href
            if href.startswith("#"):
                self.links.append(href[1:])
            elif "/blob/" in href:
                self.sources.append(href)
        if tag == "td" and a.get("class") != "axis":
            self.cells.append("")
            self.key = "td"
        if tag == "span" and "data-n" in a:
            self.key = a["id"]
            self.text[self.key] = ""

    def handle_data(self, data):
        if self.key == "td":
            self.cells[-1] += data
        elif self.key:
            self.text[self.key] += data

    def handle_endtag(self, tag):
        if tag in ("td", "span"):
            self.key = None


def verify_sources(html, rev, ids):
    page = Page()
    page.feed(html)
    page.close()
    assert set(page.links) <= page.ids
    spans = re.findall(r'bytes \[(\d+), (\d+)\)', html)
    assert len(page.sources) == len(spans) == len(ids)
    for anchor, link, span in zip(ids, page.sources, spans, strict=True):
        path, first, last = re.fullmatch(
            rf"https://github.com/tomWhiting/qat/blob/{rev}/(.+)#L(\d+)-L(\d+)", link
        ).groups()
        data = blob(rev, path)
        lines = data.splitlines(keepends=True)
        start, end = map(int, span)
        assert start == len(b"".join(lines[:int(first)-1]))
        assert end == len(b"".join(lines[:int(last)]))
        for n in range(int(first), int(last)+1):
            assert page.text[f"{anchor}-{n}"] == lines[n-1].decode().rstrip("\n")
    return page


def verify(html):
    ids = ["goal", "kernel", "reader", "decision", "caller", "test", "gap"]
    page = verify_sources(html, REV, ids)
    assert "6.73 µs" in html and "5.71 µs" in html
    expected = []
    for left, right in [(2, 5), (6, 5), (0, 2), (1, 3)]:
        for n in range(54, 62):
            numbers = re.findall(r"\d+\.\d+", page.text[f"reader-{n}"])
            a, b = Decimal(numbers[left]), Decimal(numbers[right])
            expected.extend([a, b, b - a])
            assert f"reader-{n}" in page.links
    assert [Decimal(c.replace("−", "-")) for c in page.cells] == expected


if __name__ == "__main__":
    verify(Path(sys.argv[1]).read_text(encoding="utf-8"))
    print("7 source ranges, 4 comparisons × 8 workloads and local targets verified")
