"""Check every declared dependency edge across the product Cargo workspaces."""
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
# No entry means no dependencies. Every addition needs an explicit review.
QAT = {"qat-terminal", "qat-view", "qat-index", "qat-source", "qat-session", "qat-table"}
LOD = {"lodestone-" + name for name in ("jq", "json", "search", "pipeline", "regex")}
PATHS = {
    **{name: ROOT / "crates" / name for name in QAT},
    **{name: ROOT / "lodestone/crates" / name for name in LOD},
    "qat": ROOT, "ops-bench": ROOT / "ops-bench", "kks-reader": ROOT / "kks-reader",
    **{"harness-" + n: ROOT / "roost/harness" / n for n in ("wire", "codex", "claude")},
    **{"roost-" + n: ROOT / "roost" / n for n in ("core", "providers", "daemon", "client", "terminal")},
    "roost-gui": ROOT / "roost/gui",
    "roost-plugins": ROOT / "roost/plugins",
    "roost": ROOT / "roost", "roost-markup": ROOT / "roost/markup",
    "touchstone": ROOT / "touchstone",
    "responses-sdk": ROOT / "responses-sdk",
    "responses-foundation": ROOT / "responses-sdk/foundation",
    "ferry-rt": ROOT / "ferry/runtime",
    **{"touchstone-" + n: ROOT / "touchstone" / n for n in ("history", "execution", "roost", "tools")},
}
EDGES = {
    "touchstone-history": {"touchstone"},
    "touchstone-tools": {"touchstone", "touchstone-history", "lodestone-json",
                          "responses-sdk", "responses-foundation"},
    "responses-sdk": {"ferry-rt"},
    "responses-foundation": {"ferry-rt", "responses-sdk"},
    "touchstone-execution": {"touchstone"},
    "qat": QAT | (LOD - {"lodestone-pipeline"}),
    "lodestone-jq": {"lodestone-json"},
    "kks-reader": {"qat-terminal", "qat-view"},
    "roost": {"roost-core", "roost-daemon", "roost-client", "roost-terminal"},
    "roost-core": {"harness-wire"},
    "roost-providers": {"roost-core", "harness-wire", "harness-codex", "lodestone-json"},
    "roost-daemon": {"roost-core", "roost-providers", "harness-wire", "lodestone-json"},
    "roost-client": {"roost-core", "harness-wire", "harness-codex", "harness-claude",
                     "lodestone-json", "lodestone-search"},
    "roost-terminal": {"roost-core", "roost-client", "qat-terminal", "qat-view",
                       "roost-markup", "lodestone-json"},
    "roost-markup": {"qat-source"},
    "roost-gui": {"roost-markup"},
    "roost-plugins": {"lodestone-json", "harness-wire", "harness-claude"},
    "harness-wire": {"lodestone-json"},
    "harness-codex": {"harness-wire"},
    "harness-claude": {"harness-wire"},
}


# The terminal example uses the view. Only two existing property-test
# suites may pull a registry dependency. None of these edges may ship.
DEV = {
    "qat-terminal": {"qat-view"}, "qat": {"lodestone-pipeline"},
    "touchstone-roost": {"touchstone", "touchstone-history", "touchstone-execution"},
}


def violations(packages):
    for package in packages:
        owner = package["name"]
        if PATHS.get(owner) != Path(package["manifest_path"]).resolve().parent:
            yield f"unreviewed package or location: {owner}"
        for dep in package["dependencies"]:
            target = dep["name"]  # actual package even if renamed
            development = dep["kind"] == "dev"
            if (development and owner in ("qat", "roost-markup") and target == "proptest"
                    and dep.get("source") == "registry+https://github.com/rust-lang/crates.io-index"):
                continue
            allowed = DEV if development else EDGES
            if not dep.get("path") or Path(dep["path"]).resolve() != PATHS.get(target):
                yield f"{owner} depends on external {target}"
            elif target not in allowed.get(owner, ()):
                yield f"forbidden edge {owner} -> {target}"


# Roost reaches Touchstone over the adapter protocol alone. A crate edge is
# one way to break that. Compiling a Touchstone file into Roost is another.
REACH = ("include_str!", "include_bytes!", "include!", "#[path")


def reaches(sources):
    for path, text in sources:
        for number, line in enumerate(text.splitlines(), 1):
            if "touchstone/" in line and any(word in line for word in REACH):
                yield f"{path}:{number} compiles a Touchstone file into Roost"


def roost_sources():
    for path in sorted((ROOT / "roost").rglob("*.rs")):
        if "target" not in path.relative_to(ROOT / "roost").parts:
            yield path.relative_to(ROOT), path.read_text()


def main():
    packages = []
    for workspace in ("qat", "roost", "kks-reader", "touchstone", "responses-sdk",
                      "responses-foundation", "ferry-rt"):
        manifest = subprocess.check_output([
            "cargo", "metadata", "--format-version", "1", "--locked", "--offline",
            "--no-deps", "--manifest-path", str(PATHS[workspace] / "Cargo.toml")
        ])
        packages.extend(json.loads(manifest)["packages"])
    if sorted(p["name"] for p in packages) != sorted(PATHS):
        raise SystemExit("workspace package set changed, review the dependency boundary")
    errors = list(violations(packages)) + list(reaches(roost_sources()))
    if errors:
        raise SystemExit("\n".join(errors))
    for line in ('const A: &str = include_str!("../../../touchstone/execution/tests/child.txt");',
                 '#[path = "../../touchstone/history/lib.rs"]'):
        if len(list(reaches([("roost/probe.rs", line)]))) != 1:
            raise SystemExit(f"source guard missed {line}")
    if list(reaches([("roost/probe.rs", '// See touchstone/SPEC.md\nlet key = "touchstone/";')])):
        raise SystemExit("source guard refused a mention")

    # Mutate the real declarations. Challenge both forbidden directions and
    # look-alike packages, including hidden, inactive and optional build edges.
    by_name = {p["name"]: p for p in packages}
    for owner, target in [
        ("touchstone-tools", "roost"), ("touchstone-history", "touchstone-tools"),
        ("touchstone-history", "responses-sdk"), ("roost", "responses-foundation"),
        ("responses-sdk", "touchstone-tools"), ("ferry-rt", "outside"),
        ("touchstone", "roost"), ("touchstone", "outside"),
        ("touchstone-history", "touchstone-execution"), ("touchstone-execution", "touchstone-history"),
        ("touchstone-history", "roost-core"), ("touchstone-execution", "codex-core"),
        ("roost-terminal", "touchstone-history"), ("roost-client", "touchstone-history"),
        ("roost-daemon", "touchstone"), ("roost-daemon", "touchstone-history"),
        ("roost-daemon", "touchstone-execution"), ("roost-daemon", "touchstone-tools"),
        ("roost-providers", "touchstone-history"), ("roost-core", "touchstone"),
        ("roost", "touchstone-history"), ("roost-plugins", "touchstone"),
        ("roost-gui", "touchstone"), ("harness-wire", "touchstone"),
        ("qat-terminal", "touchstone"), ("qat-view", "touchstone-roost"),
        ("lodestone-json", "touchstone-history"), ("roost-terminal", "touchstone-execution"),
        ("qat-view", "qat-source"), ("qat-terminal", "roost"), ("qat", "roost-markup"),
        ("lodestone-json", "qat-source"), ("qat-source", "ops-bench"), ("ops-bench", "qat-source"),
        ("roost", "qat"), ("roost-markup", "roost"), ("kks-reader", "roost"),
        ("roost-markup", "roost-gui"), ("qat-view", "roost-gui"), ("roost-gui", "roost"),
        ("roost-plugins", "roost"), ("roost-plugins", "kks-reader"), ("roost-plugins", "qat-terminal"),
        ("roost", "roost-plugins"), ("roost-gui", "roost-plugins"), ("qat-terminal", "roost-plugins"),
        ("qat-view", "roost-plugins"), ("lodestone-json", "roost-plugins"), ("roost-plugins", "outside"),
        ("qat-terminal", "harness-wire"), ("qat-view", "harness-codex"),
        ("qat", "harness-claude"), ("lodestone-json", "harness-wire"),
        ("harness-wire", "roost"), ("harness-codex", "harness-claude"),
        ("harness-claude", "roost-plugins"), ("harness-codex", "outside"),
        ("roost-terminal", "harness-wire"), ("roost-terminal", "harness-claude"),
        ("roost-client", "roost-daemon"), ("roost-client", "roost-providers"),
        ("roost-terminal", "roost-providers"), ("roost-terminal", "roost-daemon"),
        ("roost-daemon", "roost-terminal"), ("roost-daemon", "roost-client"),
        ("roost-core", "roost-providers"), ("roost-core", "harness-codex"),
        ("roost-providers", "roost-daemon"), ("qat-terminal", "roost-terminal"),
        ("roost", "codex-core"), ("roost-terminal", "qat-view"), ("qat-terminal", "outside")
    ]:
        dep = dict(name=target, optional=True, rename="alias", target="cfg(windows)")
        if target in PATHS:
            dep["path"] = str(ROOT / "vendor/qat-view" if (owner,target)==("roost-terminal","qat-view")
                              else PATHS[target])
        node = by_name[owner]
        node["dependencies"].append(dep)
        for kind in (None, "dev", "build"):
            dep["kind"] = kind
            if len(list(violations(packages))) != 1:
                raise SystemExit(f"dependency guard missed {owner} -> {target} ({kind})")
        node["dependencies"].pop()


if __name__ == "__main__":
    main()
