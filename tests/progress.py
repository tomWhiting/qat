"""Keep each project's progress table in sync with its outcomes. Run from the repo root."""
from collections import Counter
from pathlib import Path
import re
import sys


LINK = re.compile(r"\[([^\]]+)\]\(([^)]+)\)")


def check(spec, design, report=Path("docs/design.md")):
    ids = re.findall(r"^[-|] \*\*([A-Z][0-9]+)\b", spec, re.M)
    if not ids or len(ids) != len(set(ids)):
        raise ValueError("expected unique product outcome IDs")
    section = design.partition("\n### Current progress\n")[2].split("\n#", 1)[0]
    rows = {}
    seen = Counter()
    for line in section.splitlines():
        if not line.startswith("|") or line.startswith(("| Outcome ", "|---")):
            continue
        cells = [cell.strip() for cell in line.strip("|").split("|")]
        if len(cells) != 4 or not all(cells):
            raise ValueError(f"expected four populated progress cells in {line}")
        name, evidence, state, action = cells
        key = name.split(" · ")[0]
        seen[key] += 1
        if state not in ("Open", "Guard"):
            raise ValueError(f"{key} needs Open or Guard")
        links = [url for _, url in LINK.findall(evidence)]
        if not links:
            raise ValueError(f"{key} needs a local evidence or design link")
        if state == "Guard" and not any("tests" in Path(url).parts for url in links):
            raise ValueError(f"{key} needs a regression test link")
        for link in links + [url for _, url in LINK.findall(action)]:
            file, _, anchor = link.partition("#")
            target = report.parent / file if file else report
            if not target.is_file():
                raise ValueError(f"{key} missing evidence file {link}")
            if anchor:
                body = design if not file else target.read_text(encoding="utf-8")
                headings = re.findall(r"^#+ (.+)$", body, re.M)
                if anchor not in {re.sub(r"[^\w -]", "", h.lower()).replace(" ", "-")
                                  for h in headings}:
                    raise ValueError(f"{key} missing evidence heading {link}")
        rows[key] = name, state, LINK.sub(r"\1", action)
    if seen != Counter(ids):
        raise ValueError(f"missing {list((Counter(ids)-seen).elements())}, "
                         f"extra or repeated {list((seen-Counter(ids)).elements())}")
    return rows.values()


def challenge():
    spec = "- **P1 · Copy**"
    row = "| P1 · Copy | [case](../tests/progress.py) | Guard | Compare bytes |"
    heading = "\n### Current progress\n"
    check(spec, heading + row)
    for broken in ("", row + "\n" + row, row.replace("P1", "P2"),
                   row.replace("Compare bytes", ""), row.replace("Guard", "Done"),
                   row.replace("../tests/progress.py", "../README.md"),
                   row.replace("progress.py", "missing.py"),
                   row.replace("Compare bytes", "[case](#absent)")):
        try:
            check(spec, heading + broken)
        except ValueError:
            continue
        raise AssertionError(f"accepted broken progress table: {broken!r}")


def main():
    rows = []
    for spec, report in (("SPEC.md", "docs/design.md"),
                         ("ops-bench/NORTH_STAR.md", "ops-bench/README.md")):
        try:
            rows.extend(check(Path(spec).read_text(encoding="utf-8"),
                              Path(report).read_text(encoding="utf-8"), Path(report)))
        except ValueError as error:
            raise SystemExit(f"{report}: {error}") from error
    if sys.argv[1:] == ["--open"]:
        for name, state, action in rows:
            if state == "Open":
                print(f"{name}  {action}")
    elif sys.argv[1:]:
        raise SystemExit("usage: progress.py [--open]")
    else:
        challenge()
        print(f"{len(rows)} reader and bench outcomes tracked")


if __name__ == "__main__":
    main()
