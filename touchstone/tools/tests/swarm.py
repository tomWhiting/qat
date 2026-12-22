"""Run the built Longhand, Git and join. Only the inference launcher is a fixture."""
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time
from typing import NamedTuple


class Assignment(NamedTuple):
    description: str
    task: str
    reply: bytes


def check(cli, root):
    home = root / "private home"
    launcher = root / "worker"
    launcher.write_text(r'''#!/bin/sh
set -eu
printf '%s\n' "${1-}" >> "$HOME/calls"
[ "$#" -eq 1 ]
cat > "$HOME/${TOUCHSTONE_HISTORY##*/}.jsonl"
cat "$HOME/$1.md"
''')
    launcher.chmod(0o700)
    env = dict(HOME=str(root), PATH="/usr/bin:/bin", TOUCHSTONE_HOME=str(home),
               TOUCHSTONE_AGENT=str(launcher), TOUCHSTONE_CODEX="/bin/false",
               TOUCHSTONE_CLAUDE="/bin/false")

    def run(*args, data=None, ok=True):
        result = subprocess.run([cli, *args], cwd=root, env=env, input=data,
                                stdin=subprocess.DEVNULL if data is None else None,
                                capture_output=True, timeout=15)
        if ok:
            assert result.returncode == 0, result
        else:
            assert result.returncode > 0 and result.stderr, result
        return result.stdout

    def revision(*args, **kwargs):
        line = run(*args, **kwargs)
        assert re.fullmatch(rb"[0-9a-f]{40}(?:[0-9a-f]{24})?\n", line), line
        return line[:-1].decode()

    def show(ref):
        row, = json.loads(run("show", ref))["items"]
        assert row["ref"] == ref, row
        return row

    history = Path(run("init").decode().strip())
    env["TOUCHSTONE_HISTORY"] = str(history)
    extensions = home / "extensions"
    extensions.mkdir(exist_ok=True)
    shutil.copy("examples/join", extensions)
    (extensions / "notes").write_text("not executable")
    probe = extensions / "path"
    probe.write_text('#!/bin/sh\nprintf %s "$LONGHAND"\n')
    probe.chmod(0o700)
    assert sorted(run("ext").splitlines()) == [b"join", b"path"]
    assert run("ext", "path") == str(cli).encode()

    # Repeat a note with no final newline: check both a seam and EOF.
    plan = Path("../fixtures/B.md").read_bytes()
    literal = "Résumé `$(touch bad)`\r\n* $HOME: ".encode()
    plan_id = revision("text", "-", data=plan)
    note = revision("text", "-", data=literal)
    group = revision("bind", "--name", "Restoration plan", note, plan_id, note)
    assert show(group)["name"] == "Restoration plan"
    assert run("members", group) == f"{note}\n{plan_id}\n{note}\n".encode()
    joined = run("ext", "join", group)
    assert joined == literal + plan + literal, joined
    saved = revision("text", "-", data=joined)
    assert run("text", saved) == joined

    # A binding isn't Markdown. Stop at that member; never flatten or skip it.
    nested = revision("bind", note, group, plan_id)
    assert run("members", nested) == f"{note}\n{group}\n{plan_id}\n".encode()
    assert run("ext", "join", nested, ok=False) == literal
    for args in [(), (plan_id,), (group, group)]:
        assert not run("ext", "join", *args, ok=False)
    assert not json.loads(run("ps"))["items"]
    assert not (root / "calls").exists()

    jobs = {}

    def assign(anchor, description, task, reply):
        (root / f"{task}.md").write_bytes(reply)
        job = revision("agent", "--description", description, "--anchor", anchor, "--", task)
        assert job not in jobs, job
        jobs[job] = Assignment(description, task, reply)
        return job

    def completed(job, anchor, expected, excluded=()):
        deadline = time.monotonic() + 15
        row = show(job)
        while row["status"] == "unknown":
            assert time.monotonic() < deadline, row
            time.sleep(0.05)
            row = show(job)
        assert row["status"] == "done" and row["text"].encode() == jobs[job].reply, row
        anchors = [link["ref"] for link in row["links"] if link["relation"] == "anchor"]
        assert anchors == [anchor], row
        assert show(row["result"])["text"] == row["text"]
        stdin = (root / f"job-{job}.jsonl").read_bytes()
        received = [(r["ref"], r["text"].encode()) for r in map(json.loads, stdin.splitlines())]
        assert received == expected, received
        # Inspect metadata too: a title can leak outside the text field.
        for marker in excluded:
            assert marker not in stdin, (marker, stdin)
        return row["result"]

    def check_dispatches():
        assert sorted(r["ref"] for r in json.loads(run("ps"))["items"]) == sorted(jobs)
        calls = (root / "calls").read_text().splitlines()
        assert sorted(calls) == sorted(a.task for a in jobs.values()), calls

    # Edit the working plan between dispatches. Even the later job must get B.
    path = history / show(plan_id)["path"]
    first = assign(group, "Memory probe", "Measure memory on open",
                   "# Footprint\r\n\r\nPeak: 42 MiB — stable  ".encode())
    edited = Path("../fixtures/C.md").read_bytes()
    path.write_bytes(edited)
    second = assign(group, "Checklist review", "Review the checklist",
                    b"# Competing edit\n\nLeave the box unticked.\n")
    inputs = [(note, literal), (plan_id, plan), (note, literal)]
    results = {job: completed(job, group, inputs) for job in (first, second)}
    brief = run("ps", "--brief")
    expected = [f"done\t{job}\t{a.description}\n".encode() for job, a in jobs.items()]
    assert sorted(brief.splitlines(keepends=True)) == sorted(expected), brief

    # Compare against the original worker commit, not another copy of the text.
    answers = {}
    for job, result in results.items():
        original = subprocess.check_output(
            ["git", "log", "--format=%H", f"--grep=^Result-For: {job}$", f"refs/heads/job-{job}"],
            cwd=history, env=env, timeout=15)
        answer = revision("answer", job)
        assert original == f"{answer}\n".encode() and answer != result, (original, answer, result)
        assert run("text", answer) == jobs[job].reply
        answers[job] = answer
    check_dispatches()

    # Leave a newer draft on the first branch. Pass only its original finding.
    chosen = answers[first]
    draft = history.parent / f"job-{first}" / show(chosen)["path"]
    assert draft.read_bytes() == jobs[first].reply
    replacement = b"Unpublished replacement"
    draft.write_bytes(replacement)
    third = assign(chosen, "Follow-up", "Summarise the finding", b"Summary complete.")
    other = jobs[second]
    completed(third, chosen, [(chosen, jobs[first].reply)],
              excluded=[b"Competing edit", b"Leave the box unticked", other.description.encode(),
                        other.task.encode(), answers[second].encode(), replacement])

    # Fresh CLI processes can still open both receipts, both answers and B.
    for job, result in results.items():
        assert show(job)["result"] == result
        assert show(result)["text"].encode() == jobs[job].reply
        assert revision("answer", job) == answers[job]
        assert run("text", answers[job]) == jobs[job].reply
    assert run("ext", "join", group) == joined
    assert path.read_bytes() == edited
    assert draft.read_bytes() == replacement

    # Retain a clean worker's branch but close its disposable checkout. Only
    # the submitting session and immutable answer should be needed on return.
    worktree = history.parent / f"job-{third}"
    assert root in worktree.parents
    subprocess.run(["git", "worktree", "remove", worktree], cwd=history, env=env,
                   check=True, timeout=15)
    assert not worktree.exists()
    finding = revision("answer", third)
    pin = revision("bind", "--name", "Follow-up answer", finding)

    # A Follow-only caller can get the same document as `answer JOB`, even
    # once the linked checkout has closed. Mixing ordinary IDs with selectors
    # must preserve order, repeated references, membership and original bytes.
    query = dict(description="Recover the original replies",
                 ref=[f"answer:{third}", note, f"answer:{first}", f"answer:{third}"])
    receipt = run("follow", json.dumps(query))
    rows = json.loads(receipt)["items"]
    ids = [finding, note, chosen, finding]
    assert [r["ref"] for r in rows] == ids
    assert [r["text"].encode() for r in rows] == [jobs[third].reply, literal,
                                                jobs[first].reply, jobs[third].reply]
    assert {"ref": pin, "relation": "member_of"} in rows[0]["links"]
    assert all(not r["actions"] for r in rows)
    joined = json.loads(run("bind", '{"description":"Keep results","brief":true}', data=receipt))
    assert run("members", joined["ref"]).decode().splitlines() == ids
    for extra in [{"ref": [note, f"answer:{results[first]}"]},
                  {"ref": f"answer:{first}", "input": {}}]:
        assert not run("follow", json.dumps({**query, **extra}), ok=False)

    def client(action, argument=""):
        packet = dict(op="reference", slot=1, run="c1", thread=history.parent.name,
                      action=action, argument=argument)
        request = (json.dumps(packet) + "\n").encode()
        _, response = run("--stdio", data=request).splitlines()
        return json.loads(response)["result"]

    assert any(pin in line and "Follow-up answer" in line for line in client("list").splitlines())
    assert client("open", pin) == f"Touchstone {pin}\n" + jobs[third].reply.decode()
    check_dispatches()
    assert not (root / "bad").exists()


with tempfile.TemporaryDirectory(dir=Path("../target").resolve()) as directory:
    check(Path(sys.argv[1]).resolve(), Path(directory))
