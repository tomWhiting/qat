"""Follow the offline D41 replay through both axes and check its evidence in Git."""
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from review import verify_sources


EARLY = "d25c744780d0a67554465450e1157b628b103216"
LATE = "d961d9c427236c66fa5205e6e59e38431658ff73"


def read(folder, filename, role, rev):
    assert Path(filename).name == filename
    html = (folder / filename).read_text(encoding="utf-8")
    assert f"D41 · {role} perspective · {rev[:7]}" in html
    ids = ["original", "kernel"]
    if rev == LATE:
        ids.extend(["terminal", "decision"])
    page = verify_sources(html, rev, ids)
    story = html.split('<section id="evidence">')[0]
    if role == "Reader":
        assert "first truthy result" in story
    else:
        assert "512 records" in story
    if rev == EARLY:
        for leak in ("R52", "D42", "d42", "r52", LATE, "28.01", "26.73"):
            assert leak not in html, leak
    else:
        assert page.text["original-626"].startswith("[Follow-up D42]")
        assert page.navigation["follow"] == "#d42"
        assert story.count('id="r52"') == story.count("R52") == 1
        assert "26.73 to 28.01 ms" in story
        assert "mixed caller win including cancellation and the cost of refusal" in story
        if role == "Reader":
            assert "113.39 to 26.86 ms" in story
        else:
            assert "24.33 ms" in story and "24.35 ms" in story
            assert "ranges overlap" in story
    return page


def replay(folder):
    later = "index.html"
    views = {}
    for role in ("Reader", "Compiler"):
        start = read(folder, later, role, LATE)
        earlier = start.navigation["time"]
        middle = read(folder, earlier, role, EARLY)
        assert middle.navigation["time"] == later
        end = read(folder, middle.navigation["time"], role, LATE)
        assert [p.links.count("d42") for p in (start, middle, end)] == [1, 0, 1]
        for n in range(615, 625):
            assert start.text[f"original-{n}"] == middle.text[f"original-{n}"]
        views[earlier] = middle.navigation["view"]
        later = start.navigation["view"]
    assert later == "index.html"
    # Switching perspective at the earlier cut must also be reversible.
    assert len(views) == 2
    for source, target in views.items():
        assert source != target and views[target] == source


if __name__ == "__main__":
    replay(Path(sys.argv[1]))
    print("D41 links 1 → 0 → 1 in both perspectives, four pages verified against Git")
