"""Drive the station through a disposable loopback exchange and independent clients."""

import argparse
import asyncio
from contextlib import asynccontextmanager
import json
import os
from pathlib import Path
import re
import runpy
import shutil
import signal
import subprocess
import tempfile


CONFIG = """listen_address = "127.0.0.1:0"
health_listen_address = "127.0.0.1:0"
persistence_path = "store"

[[channels]]
name = "console.topology"
durable = false

[open]
reach = "loopback"

[participant]
"""
SUBJECT = "ops.bench.evidence"
ROOT = Path(__file__).resolve().parents[2]
EARLY = "d25c744780d0a67554465450e1157b628b103216"
MEMBERSHIP = "5c870c675ed8697b26386eee324e684e7cea610f"
PLAN = "4b9e3b145384ad36c00fad6e1e4e4362a25a0771"
COMMENTS = "78f6bc59429034ee611debcf3646dbe0b8a94968"


def require(ok, reason):
    if not ok:
        raise RuntimeError(reason)


def citation(revision, role, first, last, path="docs/decisions.md"):
    # Independent of both the catalogue format and the Rust line locator.
    data = subprocess.check_output([
        "git", "--no-replace-objects", "--no-lazy-fetch", "cat-file", "blob",
        f"{revision}:{path}",
    ], cwd=ROOT, timeout=10)
    lines = data.splitlines(keepends=True)
    require(last <= len(lines), "reference source is incomplete")
    return dict(role=role, path=path, first=first, last=last,
                byte=sum(map(len, lines[:first - 1])),
                text=b"".join(lines[first - 1:last]).decode())


def isolated(home):
    # In particular, no inherited LIMINAL_* overrides or user configuration.
    return dict(cwd=home, env={"HOME": str(home), "TMPDIR": str(home), "NO_COLOR": "1"})


def before_decision(home):
    # Restrict transport to the local repository. No hardlinks, shared
    # objects, global templates or reference to the invoking user's home.
    options = isolated(home)
    options["env"].update(GIT_ALLOW_PROTOCOL="file", GIT_CONFIG_NOSYSTEM="1",
                          GIT_NO_LAZY_FETCH="1", GIT_NO_REPLACE_OBJECTS="1")
    git = shutil.which("git")
    require(git, "missing git")
    subprocess.run([git, "-c", "advice.detachedHead=false", "clone", "--quiet", "--template=",
                    "--no-local", "--no-tags", "--depth=1", f"--revision={EARLY}", ROOT, "."],
                   timeout=15, check=True, **options)
    head = subprocess.check_output([git, "rev-parse", "HEAD"], timeout=10, **options)
    require(head.strip() == EARLY.encode(), "wrong caller revision")
    found = subprocess.run([git, "rev-parse", "--verify", "--quiet", MEMBERSHIP + "^{commit}"],
                           capture_output=True, timeout=10, **options)
    require(found.returncode == 1 and not found.stdout and not found.stderr,
            "expected membership revision to be missing in caller checkout")
    require(b"D42" not in (home / "docs/decisions.md").read_bytes(), "decision already present")


async def startup(output, exchange):
    while line := await output.readline():
        if not exchange:
            require(line == b"ready\n", "expected worker registration acknowledgement")
            return None
        if b"failed to bind" in line:
            raise RuntimeError("exchange needs permission to bind local loopback sockets")
        if b"liminal server started" in line:
            wire = re.search(rb"\blisten_address=(127\.0\.0\.1:[1-9]\d*)\b", line)
            health = re.search(rb"\bhealth_listen_address=(127\.0\.0\.1:[1-9]\d*)\b", line)
            require(wire and health and wire[1] != health[1] and b"reach=loopback" in line
                    and b"mode=open" in line and b'agents="none"' in line,
                    "expected distinct ephemeral loopback addresses")
            return wire[1].decode()
    raise RuntimeError("process ended before signalling readiness")


async def drain(output):
    clean = False
    while line := await output.readline():
        if b"shutdown sequence complete" in line and b"clean=true" in line:
            clean = True
    return clean


@asynccontextmanager
async def serving(home, *command, exchange=False):
    name = "exchange" if exchange else "worker"
    process = await asyncio.create_subprocess_exec(
        *command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT, **isolated(home))
    reader = None
    try:
        async with asyncio.timeout(15):
            address = await startup(process.stdout, exchange)
        reader = asyncio.create_task(drain(process.stdout))
        yield address
        require(process.returncode is None, f"{name} exited prematurely")
    finally:
        if process.returncode is None:
            process.terminate()
        try:
            async with asyncio.timeout(10):
                clean = await (reader or drain(process.stdout))
                await process.wait()
        finally:
            if process.returncode is None:
                process.kill()
                await process.wait()
        if reader is not None:
            require(process.returncode == 0, f"{name} exit {process.returncode}")
            require(not exchange or clean, "exchange did not confirm clean shutdown")


def unique(pairs):
    result = dict(pairs)
    require(len(result) == len(pairs), "duplicate reply field")
    return result


async def client(home, binary, address, request=None, *, failure=None, raw=False):
    operation = "describe" if request is None else "call"
    process = await asyncio.create_subprocess_exec(
        binary, operation, "--server", address,
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, **isolated(home))
    try:
        async with asyncio.timeout(10):
            data = request if isinstance(request, bytes) else json.dumps(request).encode()
            out, err = await process.communicate(b"" if request is None else data)
    finally:
        if process.returncode is None:
            process.kill()
            await process.wait()
    if failure is not None:
        require(process.returncode == 1 and not out and failure in err,
                f"expected client error {failure!r} with no output")
        return
    require(process.returncode == 0 and not err, f"{operation} failed, exit {process.returncode}")
    if operation == "call":
        require(len(out) <= 48 * 1024 + 1 and out.endswith(b"\n"), "unexpected reply size")
    parsed = json.loads(out, object_pairs_hook=unique)
    return out if raw else parsed


def exact(answer, expected, label):
    # Distinguish false from 0, and reject extra private fields.
    require(json.dumps(answer, sort_keys=True) == json.dumps(expected, sort_keys=True),
            f"unexpected {label} reply")


def search(home, lodestone, earlier, decision, git_text):
    # Use the original JSON bytes. Re-encoding would change source offsets.
    expression = r"events | jq('.matches[] | .text') | matches('\\n\\n\\[R52|R52') | limit(3)"
    expected = bytearray()
    for ordinal, term in enumerate([b"\n\n[R52", b"R52"]):
        wire = term.replace(b"\n", br"\n")
        require(git_text.count(term) == decision.count(wire) == 1, "ambiguous R52 reference")
        decoded = git_text.index(term)
        source = decision.index(wire)
        expected.extend(f"0.{ordinal} decoded={decoded}..{decoded + len(term)} "
                        f"source={source}..{source + len(wire)}\n".encode())
    for record, output in [(earlier, b""), (decision, expected)]:
        run = subprocess.run([lodestone, "--expr", expression, record], stdin=subprocess.DEVNULL,
                             capture_output=True, timeout=10, **isolated(home))
        require(run.returncode == 0 and run.stdout == output and b"End reads=1 " in run.stderr,
                "Lodestone did not exhaust one reply at the expected Git and JSON offsets")


async def stream_search(home, lodestone, earlier, decision, git_text):
    # Wait for the first output before offering more records. Keep the
    # writer open through exit, so neither flush nor limit can rely on EOF.
    expression = "events | jq('.matches[] | .text') | matches('R52') | limit(2)"
    reader = await asyncio.create_subprocess_exec(
        lodestone, "--jsonl", "--expr", expression, stdin=subprocess.PIPE,
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, **isolated(home))
    try:
        decoded = git_text.index(b"R52")
        source = decision.index(b"R52")
        suffix = f".0 decoded={decoded}..{decoded + 3} source={source}..{source + 3}\n".encode()
        async with asyncio.timeout(10):
            for data, index in [(decision, b"0"), (earlier + b"\n" + decision, b"2")]:
                reader.stdin.write(data + b"\n")
                await reader.stdin.drain()
                require(await reader.stdout.readline() == index + suffix,
                        "unexpected streamed hit or source span")
            require(await reader.wait() == 0, "stream did not stop at the limit")
            require(not await reader.stdout.read(), "stream published an extra result")
            require((await reader.stderr.read()).endswith(
                b"Limit(3) reads=3 passed=[3, 2, 2, 2]\n"), "stream lost operator totals")
    finally:
        if reader.returncode is None:
            reader.kill()
            await reader.wait()
        reader.stdin.close()


async def direct_search(home, binary, address, lodestone, decision, plan, source, git_text):
    # Give Lodestone the station's stdout directly. Nothing in the test
    # can remove a refused line, replace it or re-encode a citation.
    read_fd, write_fd = os.pipe()
    children = []
    try:
        with os.fdopen(read_fd, "rb") as feed, os.fdopen(write_fd, "wb") as replies:
            station = await asyncio.create_subprocess_exec(
                binary, "pipe", "--server", address, stdin=subprocess.PIPE,
                stdout=replies, stderr=subprocess.PIPE, **isolated(home))
            children.append(station)
            reader = await asyncio.create_subprocess_exec(
                lodestone, "--jsonl", 'select(.result == "ok") | .matches[] | .text',
                "R52", "2", stdin=feed,
                stdout=subprocess.PIPE, stderr=subprocess.PIPE, **isolated(home))
            children.append(reader)

        wrong = json.dumps(dict(json.loads(decision), revision=EARLY)).encode()
        decoded, offset = git_text.index(b"R52"), source.index(b"R52")
        async with asyncio.timeout(10):
            for batch, index in [([decision], 0), ([wrong, plan, decision], 3)]:
                station.stdin.write(b"\n".join(batch) + b"\n")
                await station.stdin.drain()
                hit = await reader.stdout.readline()
                expected = f"{index}.0 decoded={decoded}..{decoded + 3} source={offset}..{offset + 3}\n"
                require(hit == expected.encode(),
                        f"expected public hit {index} after {index + 1} reads, got {hit!r}")
            # A limit must release the consumer while the client still awaits input.
            require(await reader.wait() == 0 and not await reader.stdout.read(),
                    "direct search failed or produced extra hits")
            require((await reader.stderr.read()).endswith(b"Limit(3) reads=4 passed=[4, 2, 2, 2]\n"),
                    "refused or empty reply disappeared from the input count")
            require(station.returncode is None, "pipe closed before input EOF")
            station.stdin.close()
            require(await station.wait() == 0 and not await station.stderr.read(),
                    "pipe did not close cleanly after the reader stopped")
    finally:
        for child in reversed(children):
            if child.stdin:
                child.stdin.close()
            if child.returncode is None:
                child.kill()
            await child.wait()


async def pipeline(home, binary, address, termination, lodestone):
    process = await asyncio.create_subprocess_exec(
        binary, "pipe", "--server", address, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        stderr=subprocess.PIPE, limit=48 * 1024, **isolated(home))

    async def exchange(data, expected, label):
        # Withhold the next request (and EOF) until this reply arrives.
        async with asyncio.timeout(10):
            process.stdin.write(data + b"\n")
            await process.stdin.drain()
            line = await process.stdout.readline()
        require(line.startswith(b"{") and line.endswith(b"}\n") and len(line) <= 48 * 1024 + 1,
                f"bad {label} line framing")
        exact(json.loads(line, object_pairs_hook=unique), expected, label)
        return line[:-1]

    try:
        decision = b'{"action":"read","case":"membership","role":"decision"}'
        expected = dict(result="ok", case="membership", revision=MEMBERSHIP, more=False,
                        matches=[citation(MEMBERSHIP, "decision", 631, 642)])
        first = await exchange(decision.ljust(1024), expected, "pipeline decision")
        if termination == "interrupt":
            # Never close the writer to wake a client blocked on stdin.
            process.send_signal(signal.SIGINT)
            async with asyncio.timeout(10):
                require(await process.wait() == -signal.SIGINT, "client swallowed interrupt")
                require(not await process.stdout.read() and not await process.stderr.read(),
                        "unexpected output after interrupt")
            return
        torn = termination == "torn"
        if not torn:
            plan = b'{"action":"read","case":"comment-plan","role":"decision"}'
            empty = dict(result="ok", case="comment-plan", revision=PLAN, matches=[], more=False)
            earlier = await exchange(plan, empty, "pipeline plan")
            if lodestone:
                git_text = expected["matches"][0]["text"].encode()
                search(home, lodestone, earlier, first, git_text)
                await stream_search(home, lodestone, earlier, first, git_text)
                await direct_search(home, binary, address, lodestone, decision, plan, first, git_text)
            # A complete legal prefix must not be served before the LF.
            for data in [b"", b"{", decision.ljust(1025), decision.ljust(65537)]:
                await exchange(data, dict(result="refused", reason="invalid request"),
                               f"pipeline refusal at {len(data)} bytes")
            await exchange(decision, expected, "pipeline recovery")
        async with asyncio.timeout(10):
            out, err = await process.communicate(decision if torn else b"")
        require(not out, "unexpected trailing pipeline output")
        if torn:
            require(process.returncode == 1 and b"incomplete request" in err,
                    "unterminated input was not refused")
        else:
            require(process.returncode == 0 and not err, "pipeline failed at clean EOF")
    finally:
        if process.returncode is None:
            process.kill()
            await process.wait()


def declarations(description):
    require(description["subject"] == SUBJECT and description["station"], "wrong station")
    activities = [a for a in description["activities"] if a["name"] == SUBJECT]
    require(len(activities) == 1, "expected one evidence activity")
    activity, = activities
    requests = json.loads(activity["input_schema_json"], object_pairs_hook=unique)
    replies = json.loads(activity["output_schema_json"], object_pairs_hook=unique)

    def shape(branches, fields):
        [schema] = [s for s in branches if set(s["required"]) == set(fields.split())]
        require(schema["type"] == "object" and schema["additionalProperties"] is False,
                "open activity schema")
        return schema["properties"]

    read = shape(requests["oneOf"], "action case role")
    focus = shape(requests["oneOf"], "action basis focus")
    projected = shape(replies["oneOf"], "result basis focus walk step occurrence links")
    require(focus["action"]["const"] == "focus" and focus["focus"] == projected["focus"]
            and set(focus["focus"]["enum"]) == {"tools", "philosophy"}, "missing focus contract")
    history = shape(requests["oneOf"], "action basis")
    require(read["action"]["const"] == "read"
            and {"membership", "comments", "comment-plan"} <= set(read["case"]["enum"])
            and {"decision", "registration", "reported-failure"} <= set(read["role"]["enum"]),
            "missing evidence request")
    require(read.get("revision") == {"type": "string", "pattern": "^[0-9a-f]{40}$"},
            "missing revision pin")
    require(history["action"]["const"] == "history"
            and set(history["basis"]["enum"]) == {"saved", "head"}, "wrong history bases")
    error = shape(replies["oneOf"], "result reason")
    reasons = {"invalid request", "history unavailable", "revision unavailable"}
    require(error["result"]["const"] == "refused" and reasons <= set(error["reason"]["enum"]),
            "missing refusal")
    account = shape(replies["oneOf"], "result case revision matches more")
    span = shape([account["matches"]["items"]], "role path first last byte text")
    require(span["role"] == read["role"] and account["case"] == read["case"],
            "evidence request and reply disagree")
    view = shape(replies["oneOf"], "result basis attempts reviews links")
    require(account["result"]["const"] == view["result"]["const"] == "ok"
            and view["basis"] == history["basis"],
            "missing success reply")


async def exercise(home, binary, address, store):
    declarations(await client(home, binary, address))

    async def verify(request, expected, label):
        answer = await client(home, binary, address, request)
        exact(answer, expected, label)

    async def read(case, revision, role, matches):
        request = dict(action="read", case=case, role=role)
        expected = dict(result="ok", case=case, revision=revision, matches=matches, more=False)
        await verify(json.dumps(request).encode().ljust(1024), expected, f"{case} {role}")

    registration = [citation(MEMBERSHIP, "registration", a, b, "tests/records.py")
                    for a, b in [(17, 55), (413, 414)]]
    await read("membership", MEMBERSHIP, "registration", registration)
    data = b'{"action":"read","case":"membership","role":"registration"}'
    await client(home, binary, address, data.ljust(1025), failure=b"at most 1024 request bytes")
    for request in [
        {"action": "write", "case": "membership", "role": "decision"},
        {"action": "history", "basis": "saved", "access": "granted"},
        br'{"action":"read","case":"membership","role":"plan","r\u006fle":"decision"}',
    ]:
        await verify(request, dict(result="refused", reason="invalid request"), "refusal")
    await read("comments", COMMENTS, "reported-failure",
               [citation(COMMENTS, "reported-failure", 670, 671)])
    await read("comment-plan", PLAN, "decision", [])

    query = dict(action="read", case="membership", role="decision")
    decision = [citation(MEMBERSHIP, "decision", 631, 642)]
    await verify(dict(query, revision=MEMBERSHIP),
                 dict(result="ok", case="membership", revision=MEMBERSHIP,
                      matches=decision, more=False), "pinned D42")
    await verify(dict(query, revision=EARLY),
                 dict(result="refused", reason="revision unavailable"), "missing revision")
    for invalid in [MEMBERSHIP[:7], MEMBERSHIP.upper()]:
        await verify(dict(query, revision=invalid),
                     dict(result="refused", reason="invalid request"), "invalid revision")

    saved = dict(action="history", basis="saved")
    head = dict(action="history", basis="head")
    if store:
        earlier = dict(result="ok", basis="saved", attempts=2, reviews=1,
                       links=["attempt 1 failed", "attempt 8 succeeded", "review public tail"])
        later = dict(result="ok", basis="head", attempts=3, reviews=2,
                     links=["attempt 1 failed", "attempt 8 succeeded",
                            "attempt 9 succeeded retry-of 1", "review public tail",
                            "review later public review"])
        await verify(saved, earlier, "saved history")
        await verify(head, later, "current history")
        await verify(saved, earlier, "rewound history")
        # A same-size change in the private receipt must invalidate both
        # views, even after successful calls with the original receipt.
        receipt = store / "basis"
        raw = bytearray(receipt.read_bytes())
        require(len(raw) == 64, "expected a two-origin basis")
        raw[-1] ^= 1
        receipt.write_bytes(raw)
    for request in [saved, head]:
        await verify(request, dict(result="refused", reason="history unavailable"), "unavailable")
    await read("membership", MEMBERSHIP, "decision", decision)


async def record(home, binary, address, catalog):
    # Record new public reads in order, including absence, refusal and a
    # deliberate repeat. Never log arbitrary traffic, history or transport.
    steps = []
    for case, pin, role, matches in [
        ("comment-plan", PLAN, "decision", []),
        ("membership", MEMBERSHIP, "decision", [citation(MEMBERSHIP, "decision", 631, 642)]),
        ("membership", EARLY, "decision", None),
        ("membership", MEMBERSHIP, "decision", [citation(MEMBERSHIP, "decision", 631, 642)]),
        ("comments", COMMENTS, "reported-failure", [citation(COMMENTS, "reported-failure", 670, 671)]),
        ("membership", MEMBERSHIP, "table",
         [citation(MEMBERSHIP, "table", 52, 61, "docs/research/membership.md")]),
    ]:
        request = dict(action="read", case=case, revision=pin, role=role)
        reply = await client(home, binary, address, request)
        expected = (dict(result="refused", reason="revision unavailable") if matches is None else
                    dict(result="ok", case=case, revision=pin, matches=matches, more=False))
        exact(reply, expected, "recorded public read")
        steps.append(dict(id=f"step-{len(steps) + 1}", request=request, reply=reply))
    expected = dict(version=1, subject=SUBJECT, steps=steps)
    requests = [step["request"].copy() for step in steps]
    del requests[1]["revision"]  # The operator's copy supplies this pin.
    lines = b"".join(json.dumps(q).encode() + b"\n" for q in requests)

    def capture(path, data):
        return subprocess.run([binary, "record", "--server", address, "--catalog", path],
                              input=data, capture_output=True, timeout=15, **isolated(home))

    run = capture(catalog, lines)
    require(run.returncode == 0 and not run.stderr and run.stdout.endswith(b"\n"),
            "record command failed")
    exact(json.loads(run.stdout, object_pairs_hook=unique), expected, "recorded itinerary")
    # Alter the final table, including its copy inside the longer terminal
    # excerpt. The previous five replies must stay out of stdout.
    stale = home / "stale-catalog"
    passage = steps[-1]["reply"]["matches"][0]["text"].encode()
    raw = catalog.read_bytes()
    require(raw.count(passage) == 2, "expected the table and its enclosing excerpt")
    stale.write_bytes(raw.replace(passage, b"!" + passage[1:]))
    changed = capture(stale, lines)
    require(changed.returncode == 1 and not changed.stdout and
            changed.stderr == b"public recording unavailable\n", "catalogue mismatch escaped")
    for data in [lines[:-1], lines + b'{"action":"history","basis":"saved"}\n']:
        bad = capture(catalog, data)
        require(bad.returncode == 1 and not bad.stdout and
                bad.stderr == b"invalid public read itinerary\n", "invalid itinerary escaped")
    return run.stdout


async def check(liminal, binary, catalog, history_reader, with_pipeline, lodestone):
    with tempfile.TemporaryDirectory(prefix="ops-exchange-") as root:
        exchange, worker, caller = (Path(root) / name for name in ("exchange", "worker", "caller"))
        for home in (exchange, worker, caller):
            home.mkdir(mode=0o700)
        (exchange / "store").mkdir(mode=0o700)
        (exchange / "server.toml").write_text(CONFIG)
        before_decision(caller)
        store, flags = None, []
        if history_reader:
            store = worker / "history"
            for operation in ["seed", "append-attempt", "append-review"]:
                subprocess.run([history_reader, store, operation], check=True, timeout=20,
                               stdin=subprocess.DEVNULL, **isolated(worker))
            flags = ["--history-reader", history_reader, "--history-dir", store]
        async with serving(exchange, liminal, "up", "--config", "server.toml",
                           exchange=True) as address:
            # A valid request cannot succeed by consulting the caller's files.
            query = dict(action="read", case="membership", role="decision")
            await client(caller, binary, address, query, failure=b"no_server")
            async with serving(worker, binary, "serve", "--server", address,
                               "--catalog", catalog, *flags):
                await exercise(caller, binary, address, store)
                recording = await record(caller, binary, address, catalog)
                if with_pipeline:
                    for termination in ["complete", "torn", "interrupt"]:
                        await pipeline(caller, binary, address, termination, lodestone)
    require(not Path(root).exists(), "temporary state retained")
    mode = "Haematite replay and invalidation" if history_reader else "history disabled"
    extra = ", pipeline" if with_pipeline else ""
    if lodestone:
        extra += " with Lodestone"
    print(f"Exchange passed discovery, pinned citations, recording, refusal, {mode}{extra} and shutdown.")
    return recording


async def reader_trial(liminal, binary, catalog):
    """Keep one history lookup in flight while a second reader gets D42."""
    readers = runpy.run_path(str(Path(__file__).with_name("parallel.py")))["readers"]
    expected = dict(result="ok", case="membership", revision=MEMBERSHIP, more=False,
                    matches=[citation(MEMBERSHIP, "decision", 631, 642)])
    # Keep the private Unix gate path below the platform socket limit.
    with tempfile.TemporaryDirectory(dir="/tmp", prefix="ops-readers-") as tmp:
        root = Path(tmp)
        (root / "store").mkdir(mode=0o700)
        (root / "server.toml").write_text(CONFIG)
        async with serving(root, liminal, "up", "--config", "server.toml",
                           exchange=True) as address:
            await readers(root, binary, address, catalog, serving=serving, client=client,
                          isolated=isolated, expected=expected)
    require(not root.exists(), "reader trial retained its temporary state")
    print("Independent reads passed while a history lookup was held.")


async def focus_trial(liminal, binary, catalog, helper):
    """Compare exact deliveries through two independent stores and exchanges."""
    node = shutil.which("node")
    require(node, "Node is required for the late projection test")
    replay = ROOT / "ops-bench/tests/replay-focus.mjs"
    subjects = ("tools", "philosophy")
    clean = {}
    denied = dict(result="refused", reason="focus unavailable")
    for unlinked in [True, False]:
        with tempfile.TemporaryDirectory(prefix="ops-focus-") as tmp:
            root = Path(tmp)
            (root / "store").mkdir(mode=0o700)
            (root / "server.toml").write_text(CONFIG)
            store = root / "data"

            def change(*args):
                subprocess.run([helper, store, *args], check=True, timeout=15,
                               stdin=subprocess.DEVNULL, **isolated(root))

            change("seed", *(["unlinked"] if unlinked else []))
            async with serving(root, liminal, "up", "--config", "server.toml",
                               exchange=True) as address, serving(
                    root, binary, "serve", "--server", address, "--catalog", catalog,
                    "--focus-reader", helper, "--focus-dir", store):

                async def read(subject, basis="saved", **extra):
                    request = dict(action="focus", focus=subject, basis=basis, **extra)
                    return await client(root, binary, address, request, raw=True)

                for name in subjects:
                    if unlinked:
                        clean[name] = await read(name)
                        continue
                    change("permit", "both")
                    peer = subjects[1 - subjects.index(name)]
                    original = await read(name)
                    change("permit", name)
                    revoked = await read(name)
                    require(revoked == clean[name], "revoked link changed permitted bytes")
                    exact(json.loads(await read(peer)), denied, "restricted focus")
                    exact(json.loads(await read(name, access="both")),
                          dict(result="refused", reason="invalid request"), "override")
                    # The test supplies the invalidation signal to the client.
                    # Withhold the first real reply until after that signal.
                    run = subprocess.run([node, replay], input=original + revoked + clean[name],
                                         capture_output=True, timeout=10, **isolated(root))
                    require(run.returncode == 0 and not run.stderr and run.stdout == revoked,
                            "late response changed the permitted view")
                if not unlinked:
                    change("permit", "both")
                    for name in subjects:
                        first = await read(name)
                        change("advance-" + name)
                        exact(json.loads(await read(name, "head")),
                              dict(result="ok", focus=name, basis="head", step=2, walk="walk",
                                   occurrence="save-3", links=[]), "new occurrence")
                        require(await read(name) == first, "saved occurrence changed")
    print("Focus passed independent exchange rebuild, both revocations and late client replay.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("catalog", type=Path)
    parser.add_argument("--liminal", default="liminal")
    parser.add_argument("--history-reader", type=Path)
    parser.add_argument("--focus-reader", type=Path, help="check E11 with two independent stores")
    parser.add_argument("--pipeline", action="store_true", help="check the long-lived pipe client")
    parser.add_argument("--parallel", action="store_true", help="check two independent readers")
    parser.add_argument("--lodestone", type=Path, help="examples/pipeline to search live replies")
    parser.add_argument("--trace", type=Path, help="save six verified public reads to a new file")
    args = parser.parse_args()
    if args.lodestone and not args.pipeline:
        parser.error("--lodestone requires --pipeline")
    liminal = shutil.which(args.liminal)
    if not liminal:
        parser.error("liminal CLI not found")
    history = args.history_reader.resolve(strict=True) if args.history_reader else None
    lodestone = args.lodestone.resolve(strict=True) if args.lodestone else None
    recording = asyncio.run(check(Path(liminal).absolute(), args.binary.resolve(strict=True),
                                  args.catalog.resolve(strict=True), history, args.pipeline, lodestone))
    if args.parallel:
        asyncio.run(reader_trial(Path(liminal).absolute(), args.binary.resolve(strict=True),
                                 args.catalog.resolve(strict=True)))
    if args.focus_reader:
        asyncio.run(focus_trial(Path(liminal).absolute(), args.binary.resolve(strict=True),
                                args.catalog.resolve(strict=True), args.focus_reader.resolve(strict=True)))
    if args.trace:
        with args.trace.open("xb") as output:
            output.write(recording)


if __name__ == "__main__":
    main()
