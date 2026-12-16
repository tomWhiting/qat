"""Check declared dependency edges, including optional and target-specific ones."""
import json
from pathlib import Path
import subprocess

STANDALONE = {"qat-terminal", "qat-view", "qat-source", "qat-index"}


def violations(packages):
    by_path = {Path(p["manifest_path"]).parent.resolve(): p["name"] for p in packages}
    for package in packages:
        owner = package["name"]
        for dep in package["dependencies"]:
            if dep["kind"] == "dev":
                continue
            target = by_path.get(Path(dep["path"]).resolve()) if "path" in dep else None
            # Cargo reports the actual package name separately from any alias.
            if target is None or target != dep["name"]:
                yield f"{owner} depends on external {dep['name']}"
            elif owner.startswith("lodestone-") and not target.startswith("lodestone-"):
                yield f"{owner} depends on host {target}"
            elif target == "ops-bench" or (owner == "ops-bench" and target.startswith("qat")):
                yield f"{owner} crosses the bench boundary to {target}"
            elif owner in STANDALONE:
                yield f"{owner} requires {target} to build standalone"


def main():
    manifest = subprocess.check_output([
        "cargo", "metadata", "--format-version", "1", "--locked", "--no-deps"
    ])
    packages = json.loads(manifest)["packages"]
    errors = list(violations(packages))
    if errors:
        raise SystemExit("\n".join(errors))
    # Challenge the same graph with optional, build and cross-project edges.
    caller = next(p for p in packages if p["name"] == "lodestone-json")
    host = next(p for p in packages if p["name"] == "qat-source")
    bench = next(p for p in packages if p["name"] == "ops-bench")
    view = next(p for p in packages if p["name"] == "qat-view")
    view["dependencies"].append(dict(kind="build", name=host["name"], optional=True,
                                     path=str(Path(host["manifest_path"]).parent)))
    for owner, target in ((host, bench), (bench, host)):
        owner["dependencies"].append(dict(kind=None, name=target["name"],
                                         path=str(Path(target["manifest_path"]).parent)))
    caller["dependencies"].extend([
        dict(kind="build", name="outside"),
        dict(kind=None, name=host["name"], path=str(Path(host["manifest_path"]).parent),
             rename="bytes", optional=True, target="cfg(windows)"),
    ])
    if sorted(violations(packages)) != [
        "lodestone-json depends on external outside",
        "lodestone-json depends on host qat-source",
        "ops-bench crosses the bench boundary to qat-source",
        "qat-source crosses the bench boundary to ops-bench",
        "qat-view requires qat-source to build standalone",
    ]:
        raise SystemExit("dependency guard missed an illegal edge")


if __name__ == "__main__":
    main()
