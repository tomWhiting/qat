"""Probe the eight controls absent from direct SDK sends. No model turn or user profile."""
from pathlib import Path
import json
import hashlib
import os
import select
import shutil
import subprocess
import argparse
import time
import uuid


def probe(cli, home):
    env = dict(PATH="/usr/bin:/bin", HOME=str(home), CLAUDE_CONFIG_DIR=str(home/".claude"),
               CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1", DISABLE_AUTOUPDATER="1",
               ANTHROPIC_BASE_URL="http://127.0.0.1:1", ANTHROPIC_API_KEY="local-fixture",
               TERM="dumb", NO_COLOR="1")
    version = subprocess.check_output([cli, "--version"], text=True, cwd=home, env=env, timeout=8).split()[0]
    (home/"project").mkdir()
    with cli.open("rb") as f:
        digest = hashlib.file_digest(f,"sha256").hexdigest()
    report = dict(version=version, sha256=digest, results={})
    args = [cli, "--safe-mode", "--strict-mcp-config", "--setting-sources", "", "--no-session-persistence",
            "--tools", "", "--print", "--verbose", "--input-format", "stream-json",
            "--output-format", "stream-json"]
    controls = dict(get_binary_version={}, get_session_cost={}, list_models={}, file_suggestions={"query":"test"},
                    set_color={"color":"blue"}, set_has_subscribers={"has_subscribers":False},
                    register_repo_root={"directory":str(home/"project")}, mcp_call={"tool":"nonexistent_probe_tool"})
    with subprocess.Popen(args, cwd=home, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          bufsize=0) as p:
        try:
            for key, params in controls.items():
                payload = dict(type="control_request", request_id=key, request=dict(subtype=key, **params))
                p.stdin.write((json.dumps(payload)+"\n").encode())
                until = time.monotonic()+6
                while select.select([p.stdout], [], [], max(0,until-time.monotonic()))[0]:
                    line = p.stdout.readline()
                    if not line:
                        raise RuntimeError("unexpected CLI exit")
                    row = json.loads(line)
                    answer = row.get("response", {})
                    if row.get("type")=="control_response" and answer.get("request_id")==key:
                        if answer["subtype"] == "success":
                            status = "accepted"
                        elif answer.get("error_code") == "unsupported_request":
                            status = "unsupported"
                        elif key == "mcp_call" and answer.get("error","").startswith("Not a fully-qualified MCP tool name"):
                            status = "recognized_invalid_tool"
                        else:
                            raise RuntimeError(f"unclassified reply to {key}")
                        report["results"][key] = status
                        break
                else:
                    raise RuntimeError(f"no reply for {key}")
        finally:
            p.stdin.close()
            try:
                p.wait(timeout=4)
            except subprocess.TimeoutExpired:
                p.kill()
    return report


if __name__ == "__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli",type=Path,nargs="+")
    mode=parser.add_mutually_exclusive_group()
    mode.add_argument("--write",action="store_true")
    mode.add_argument("--check",action="store_true")
    args=parser.parse_args()
    path=Path(__file__).with_name("claude-probe.json")
    expected=json.loads(path.read_text()) if args.check else None
    reports=[]
    hashes=set()
    for cli in args.cli:
        home=Path(__file__).resolve().parents[2]/"target"/("probe-"+uuid.uuid4().hex)
        home.mkdir(parents=True,mode=0o700)
        try:
            report=probe(cli.resolve(strict=True),home)
            hashes.add(report.pop("sha256"))
            if reports and reports[0]!=report:
                raise SystemExit("Provider versions or response classifications differ")
            reports.append(report)
        finally:
            shutil.rmtree(home)
    output=dict(reports[0],binaryHashes=sorted(hashes))
    if expected:
        if not hashes.issubset(expected["binaryHashes"]):
            raise SystemExit("Unpinned Claude binary hash")
        if output["version"]!=expected["version"] or output["results"]!=expected["results"]:
            raise SystemExit("Claude version or control classifications changed")
        print("Matched",len(hashes),"Claude binaries and",len(output["results"]),"control cases each")
    elif args.write:
        path.write_text(json.dumps(output,indent=2,sort_keys=True)+"\n")
    else:
        print(json.dumps(output,indent=2,sort_keys=True))
