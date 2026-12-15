"""Build the isolated storage trials and run their fresh-process callers."""

import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib


HERE = Path(__file__).resolve().parent


def packages(lock):
    with lock.open("rb") as source:
        rows = tomllib.load(source)["package"]
    return {(p["name"], p["version"], p.get("source"), p.get("checksum")) for p in rows}


def build(mono, scratch, lint):
    engine = mono / "stack/haematite/crates/haematite"
    libraries = HERE.parents[1] / "lodestone/crates"
    target = scratch / "target"
    if not (engine / "Cargo.toml").is_file():
        raise SystemExit("expected an ablative-mono checkout with Haematite")
    for root in (mono, HERE.parents[1]):
        if scratch.is_relative_to(root) or target.resolve().is_relative_to(root):
            raise SystemExit("choose private scratch outside both checkouts")
    scratch.mkdir(mode=0o700, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="workspace-", dir=scratch) as temp:
        work = Path(temp)
        (work / "Cargo.toml").write_text(f"""[workspace]
resolver = "3"

[package]
name = "bench-b3"
edition = "2024"
version = "0.1.0"
publish = false

[[bin]]
name = "bench-b3"
path = {json.dumps(str(HERE / 'main.rs'), ensure_ascii=False)}

[[bin]]
name = "bench-catalog"
path = {json.dumps(str(HERE / 'catalog.rs'), ensure_ascii=False)}

[[bin]]
name = "bench-focus"
path = {json.dumps(str(HERE / 'focus.rs'), ensure_ascii=False)}

[[bin]]
name = "bench-query"
path = {json.dumps(str(HERE / 'query.rs'), ensure_ascii=False)}

[dependencies]
haematite = {{ path = {json.dumps(str(engine), ensure_ascii=False)}, default-features = false }}
lodestone-json = {{ path = {json.dumps(str(libraries / 'lodestone-json'), ensure_ascii=False)} }}
lodestone-jq = {{ path = {json.dumps(str(libraries / 'lodestone-jq'), ensure_ascii=False)} }}

[profile.dev]
debug = 0
incremental = false
""", encoding="utf-8")
        # Cargo removes unrelated workspace members in the scratch copy.
        # Refuse an offline resolution that pulled in a different package.
        lock = work / "Cargo.lock"
        shutil.copyfile(mono / "Cargo.lock", lock)
        original = packages(lock)
        subprocess.run(["cargo", "tree", "--offline", "--depth", "1"], cwd=work, check=True)
        local = {(name, "0.1.0", None, None)
                 for name in ("bench-b3", "lodestone-json", "lodestone-jq")}
        if packages(lock) - original != local:
            raise SystemExit("unexpected dependency outside the sibling lock")
        options = ["--frozen", "--target-dir", target, "-j1"]
        subprocess.run(["cargo", "build", *options], cwd=work, check=True)
        subprocess.run(["cargo", "test", *options, "--bin", "bench-focus",
                        "--", "--test-threads=1"], cwd=work, check=True)
        if lint:
            subprocess.run(["cargo", "clippy", *options, "--no-deps", "--all-targets", "--", "-Dwarnings",
                            "-Dclippy::pedantic", "-Dclippy::nursery"], cwd=work, check=True)
    return target / "debug/bench-b3"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mono", type=Path, help="sibling ablative-mono checkout")
    parser.add_argument("scratch", type=Path, help="private build directory outside either checkout")
    parser.add_argument("claims", type=Path, help="existing qat claims example executable")
    parser.add_argument("--catalog", type=Path, help="also verify the public catalog example")
    parser.add_argument("--lint", action="store_true", help="strict Clippy on the adapter alone")
    args = parser.parse_args()
    claims = args.claims.resolve(strict=True)
    exe = build(args.mono.resolve(strict=True), args.scratch.resolve(), args.lint)
    query = exe.with_name("bench-query")
    subprocess.run([sys.executable, "-IB", HERE / "check_query.py", query], check=True)
    print(query)
    subprocess.run([sys.executable, "-IB", HERE / "check.py", exe, claims], check=True)
    print(exe)
    focus = exe.with_name("bench-focus")
    subprocess.run([sys.executable, "-IB", HERE / "check_focus.py", focus], check=True)
    print(focus)
    if args.catalog:
        public = exe.with_name("bench-catalog")
        subprocess.run([sys.executable, "-IB", HERE / "check_catalog.py", public,
                        args.catalog.resolve(strict=True)], check=True)
        print(public)


if __name__ == "__main__":
    main()
