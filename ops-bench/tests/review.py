"""Check the generated review against the original Git blobs, from the repo root."""
from decimal import Decimal
from functools import lru_cache
from html.parser import HTMLParser
from pathlib import Path
import re
import subprocess
import sys


REV = "5c870c675ed8697b26386eee324e684e7cea610f"


@lru_cache(maxsize=12)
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


EVIDENCE = ("goal", "kernel", "reader", "decision", "caller", "entry", "pair", "walk",
            "comparison", "test", "invoke", "script", "suite", "harness",
            "reported", "checkpoint", "gap")


def verify(html):
    page = verify_sources(html, REV, EVIDENCE)
    # A source range can be byte-exact but stop just before the decisive call.
    for target, statement in {
        "caller-31": "query.any_truthy",
        "entry-133": "self.start::<1>",
        "pair-251": ".try_pair_with(",
        "walk-311": "fields.iter_mut().zip(names)",
        "walk-318": "*slot = Some(",
        "comparison-82": "assert!(checks < reference)",
        "test-221": "def filter_projection(",
        "invoke-55": "filter_projection(path)",
        "script-414": "pager.suite(exercise)",
        "suite-863": "exercises()",
        "harness-16": '"tests/records.py"',
        "reported-99": "both failed tests",
        "checkpoint-12": "3e89f5b",
    }.items():
        assert statement in page.text[target], target
    assert {"caller-31", "entry-133", "pair-251", "walk-311", "comparison-82", "invoke-55",
            "reported-99", "checkpoint-12"} <= set(page.links)
    assert "No per-test run receipt" in html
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
    if not __debug__:
        raise SystemExit("review checks require Python assertions")
    verify(Path(sys.argv[1]).read_text(encoding="utf-8"))
    print(f"{len(EVIDENCE)} source ranges, 4 comparisons × 8 workloads and local targets verified")
