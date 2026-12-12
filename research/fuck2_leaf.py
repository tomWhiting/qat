"""Compare a local fuck2 action against Cargo's qat-index unit harness.

python3 -IB research/fuck2_leaf.py /path/to/native/fuck2 [qat-checkout]

Requires Python 3.11+, rustup and the native Lua D fork. Compares passing
unit IDs, adds a test to a scratch module, then checks that dropping the
module from declared inputs breaks the build. No external rules, remote
cache or persistent daemon. This probes a single dependency-free package.
It does not benchmark builds or model a hermetic compiler toolchain.
"""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib


CONFIG = """local config = require("fuck2//:config")
config.section("cells")
config.set("root", ".")
config.section("buck2")
config.set("share_daemon", "false")
return {}
"""

RULE = """local native = require("fuck2//:native")
local rt = require("luad//:rt")

local compile = rt.def(function(ctx)
    local tree = rt.methodp(ctx.actions, "copied_dir", "tree", ctx.attrs.srcs)
    local entry = rt.methodp(tree, "project", ctx.attrs.root)
    local artifact = rt.methodp(ctx.actions, "declare_output", "unit")
    local command = rt.cmd({{ctx.attrs.options, entry, "-o",
        rt.methodp(artifact, "as_output")}},
        rt.dict_of({"hidden"}, {{tree}}))
    rt.method(ctx.actions, "run", {command}, rt.dict_of({"category"}, {"rustc"}))
    return {native.DefaultInfo({default_output = artifact})}
end, "compile", {{name = "ctx", default = false}})

return {unit = rt.export(native.rule({
    impl = compile,
    attrs = {
        options = native.attrs.list(native.attrs.string()),
        root = native.attrs.string(),
        srcs = native.attrs.dict(native.attrs.string(), native.attrs.source()),
    },
}), "unit")}
"""


def run(cwd, env, *args):
    return subprocess.run(args, cwd=cwd, env=env, timeout=90, check=True,
                          stdout=subprocess.PIPE, text=True).stdout


def harness(binary, cwd, env):
    listing = run(cwd, env, binary, "--list", "--color=never")
    cases = re.findall(r"^(.+): test$", listing, re.M)
    result = run(cwd, env, binary, "--test-threads=1", "--color=never")
    passed = re.findall(r"^test (.+) \.\.\. ok$", result, re.M)
    if not cases or sorted(cases) != sorted(passed) or len(set(cases)) != len(cases):
        raise RuntimeError("empty, duplicate, ignored or unexecuted tests")
    return sorted(cases)


def cargo(root, tmp, compiler):
    env = dict(os.environ, CARGO_NET_OFFLINE="true", CARGO_TARGET_DIR=str(tmp / "target"),
               RUSTC=compiler, RUSTC_WRAPPER="", RUSTC_WORKSPACE_WRAPPER="")
    metadata = json.loads(run(root, env, "cargo", "metadata", "--no-deps",
                              "--format-version=1", "--locked", "--offline"))
    package, = [p for p in metadata["packages"] if p["name"] == "qat-index"]
    target, = package["targets"]
    if package["dependencies"] or package["features"] or target["kind"] != ["lib"]:
        raise ValueError("expected one dependency-free library without features")
    stdout = run(root, env, "cargo", "test", "--locked", "--offline", "-j1",
                 "-p", package["name"], "--lib", "--no-run", "--message-format=json")
    executable, = [record["executable"] for record in map(json.loads, stdout.splitlines())
                   if record.get("executable") and record["package_id"] == package["id"]]
    reference = harness(executable, Path(package["manifest_path"]).parent, env)
    return target, reference


def declare(project, entry, files, options):
    def quote(value):
        return json.dumps(value, ensure_ascii=False)

    sources = ",".join(f'[{quote(f)}]={quote("src/" + f)}' for f in files)
    (project / "FUCK").write_text(
        'local rules = require("root//:rules.luau")\n'
        'rules.unit({name="test", root=' + quote(entry.name) + ', srcs={' +
        sources + '}, options={' + ','.join(map(quote, options)) + '}})\nreturn {}\n')


def pilot(tool, root, tmp):
    compiler = run(root, os.environ, "rustup", "which", "rustc").strip()
    target, reference = cargo(root, tmp, compiler)
    version = run(root, os.environ, compiler, "-vV")
    host = next(line.split()[1] for line in version.splitlines() if line.startswith("host:"))
    config = tomllib.loads((root / ".cargo/config.toml").read_text())
    flags = config["target"].get(host, {}).get("rustflags", [])
    options = [compiler, "--test", "--crate-name", target["name"],
               "--edition", target["edition"], *flags]
    project = tmp / "probe"
    project.mkdir()
    home = tmp / "home"
    home.mkdir()
    env = dict(HOME=str(home), PATH=os.defpath, TMPDIR=str(tmp),
               BUCK2_TEST_SKIP_DEFAULT_EXTERNAL_CONFIG="true")
    entry = Path(target["src_path"])
    shutil.copytree(entry.parent, project / "src")
    files = sorted(str(f.relative_to(entry.parent)) for f in entry.parent.rglob("*.rs"))
    (project / ".fuckroot").touch()
    (project / ".fuckconfig").write_text(CONFIG)
    (project / "rules.luau").write_text(RULE)
    declare(project, entry, files, options)
    print(version.splitlines()[0], host, run(project, env, tool, "--version").strip())

    args = [tool, "--no-fuckd", "--isolation-dir", tmp.name,
            "build", "-j1", "--local-only", "--no-remote-cache"]

    def build(output):
        binary = tmp / output
        run(project, env, *args, "--out", binary, "//:test")
        return harness(binary, project, env)

    if build("control") != reference:
        raise RuntimeError("Cargo and native rule executed different tests")
    with (project / "src/tests.rs").open("a") as tests:
        tests.write("\n#[test] fn module_canary() {}\n")
    if build("changed") != sorted(reference + ["tests::module_canary"]):
        raise RuntimeError("module-only change did not produce the expected extra test")
    print(f"{len(reference)} common tests, one additional module canary executed")

    # Leave tests.rs on disk. Compiling from the checkout would still succeed.
    files.remove("tests.rs")
    declare(project, entry, files, options)
    omitted = subprocess.run([*args, "//:test"], cwd=project, env=env, timeout=90,
                             stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    expected = "error[E0583]: file not found for module `tests`"
    if omitted.returncode == 0 or expected not in omitted.stdout:
        raise RuntimeError("expected missing module failure\n" + omitted.stdout)
    print("omitting tests.rs from declared sources produced E0583 as expected")


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3):
        raise SystemExit(__doc__)
    tool = Path(sys.argv[1]).resolve(strict=True)
    with tool.open("rb") as program:
        if program.read(2) == b"#!":
            raise SystemExit("pass a native executable, bypassing user daemon wrappers")
    workspace = (Path(sys.argv[2]).resolve() if len(sys.argv) == 3
                 else Path(__file__).resolve().parents[1])
    with tempfile.TemporaryDirectory(prefix="qatleaf") as directory:
        pilot(tool, workspace, Path(directory).resolve())
