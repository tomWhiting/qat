"""Exercise handoff and refusal without a Lyx session."""
from datetime import datetime, timedelta
import io
import json
from pathlib import Path
import re
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import dispatch
import pair

PAIRS = Path(__file__).resolve().parent / "pairs"


def reply(kind):
    data = pair.load(PAIRS / kind / "result.json")
    return subprocess.CompletedProcess([], 0, pair.dump({"session": kind, "result": data}))


IDENTITY = {"stage", "label", "profile", "requested_model", "cwd", "status", "attempted_at"}


class Flushed(io.StringIO):
    """Stdout that remembers only what had been flushed."""
    seen = ""

    def flush(self):
        self.seen = self.getvalue()


class Pipeline(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.out = Path(temporary.name) / "a run"
        self.plan = pair.load(PAIRS / "plan/task.json")
        self.review = pair.load(PAIRS / "review-intent/task.json")

    @patch("dispatch.subprocess.run")
    def test_checked_handoff(self, run):
        run.side_effect = [reply("plan"), reply("review-intent")]
        dispatch.pipeline(self.plan, self.out, "planner", review=self.review, reviewer="critic")
        self.assertEqual(run.call_count, 2)
        for call, name, profile in zip(run.call_args_list, ["work", "review"], ["planner", "critic"]):
            argv = call.args[0]
            task = pair.load(self.out / name / "task.json")
            self.assertEqual(argv[-1], profile)
            self.assertEqual(json.loads(argv[argv.index("--schema")+1]), pair.output_schema(task))
            self.assertIn(pair.dump(task), argv[argv.index("--prompt")+1])
            self.assertEqual(pair.load(self.out / name / "run.json")["status"], "validated")
            self.assertTrue((self.out / name / "output.md").is_file())
        self.assertEqual(task["context"][:-1], self.review["context"])
        self.assertEqual(json.loads(task["context"][-1]["content"]),
                         {"task": self.plan, "result": pair.load(PAIRS / "plan/result.json")})
        self.assertIn("S1", pair.load(self.out / "work/run.json")["open_items"])
        with self.assertRaises(FileExistsError):
            dispatch.pipeline(self.plan, self.out, "other")
        self.assertEqual(run.call_count, 2)

    @patch("dispatch.subprocess.run")
    def test_wrong_review_stops_before_dispatch(self, run):
        with self.assertRaises(ValueError):
            dispatch.pipeline(self.plan, self.out, "planner", review=self.plan)
        run.assert_not_called()

    @patch("dispatch.subprocess.run")
    def test_rejected_work_never_reaches_reviewer(self, run):
        for i, line in enumerate(['{"failed":"no"}', '{"session":"a","result":{},"result":{}}',
                                  reply("review-intent").stdout]):
            root = self.out.with_name(str(i))
            run.return_value = subprocess.CompletedProcess([], 0, line)
            with self.assertRaises(ValueError):
                dispatch.pipeline(self.plan, root, "planner", review=self.review)
            self.assertEqual(pair.load(root / "work/run.json")["status"], "failed")
            self.assertFalse((root / "review").exists())
            self.assertEqual(run.call_count, i + 1)

    def observe(self, root, outcomes):
        """Check each stage's receipt while its mocked child runs, then play the outcome."""
        stdout, seen = Flushed(), []

        def child(argv, **_):
            name = ["work", "review"][len(seen)]
            label = argv[argv.index("--as") + 1]
            raw = (root / name / "run.json").read_text(encoding="utf-8")
            receipt = json.loads(raw)
            self.assertEqual(set(receipt), IDENTITY)
            self.assertEqual((receipt["stage"], receipt["label"], receipt["status"]),
                             (name, label, "attempting"))
            self.assertEqual((receipt["profile"], receipt["cwd"]), (argv[-1], argv[argv.index("--cwd") + 1]))
            self.assertEqual(receipt["requested_model"], argv[argv.index("--model") + 1])
            self.assertEqual(datetime.fromisoformat(receipt["attempted_at"]).utcoffset(), timedelta(0))
            for secret in (argv[argv.index("--prompt") + 1], argv[argv.index("--schema") + 1],
                           self.plan["title"], "Lyx exited"):
                self.assertNotIn(secret, raw)
            self.assertIn(f"{name} {label} {root / name / 'run.json'}", stdout.seen)
            seen.append(receipt)
            outcome = outcomes[len(seen) - 1]
            if isinstance(outcome, Exception):
                raise outcome
            return outcome

        return stdout, seen, child

    def finished(self, root, before):
        after = pair.load(root / before["stage"] / "run.json")
        self.assertEqual({k: after[k] for k in IDENTITY - {"status"}},
                         {k: before[k] for k in IDENTITY - {"status"}})
        self.assertFalse((root / before["stage"] / ".run.json.partial").exists())
        return after

    def test_receipt_names_each_run_before_dispatch(self):
        stdout, seen, child = self.observe(self.out, [reply("plan"), reply("review-intent")])
        with patch("dispatch.subprocess.run", side_effect=child), patch("sys.stdout", stdout):
            dispatch.pipeline(self.plan, self.out, "planner", "opus", self.review, "critic")
        self.assertEqual([r["profile"] for r in seen], ["planner", "critic"])
        labels = [r["label"] for r in seen]
        self.assertEqual(len(set(labels)), 2)
        for label in labels:
            self.assertRegex(label, re.compile(r"^pair_[0-9a-f]{12}$"))
        for before in seen:
            after = self.finished(self.out, before)
            self.assertEqual(after["status"], "validated")
            self.assertIn("open_items", after)

    def test_child_failure_keeps_label_without_error_text(self):
        leak = subprocess.CalledProcessError(3, [], output=b"REPLY-TEXT", stderr=b"ERROR-TEXT")
        for failing, outcomes in [("work", [leak]), ("review", [reply("plan"), leak])]:
            with self.subTest(failing=failing):
                root = self.out.with_name(failing)
                stdout, seen, child = self.observe(root, outcomes)
                with patch("dispatch.subprocess.run", side_effect=child) as run, \
                        patch("sys.stdout", stdout), self.assertRaises(ValueError):
                    dispatch.pipeline(self.plan, root, "planner", "opus", self.review)
                self.assertEqual(run.call_count, len(outcomes))
                self.assertEqual((root / "review").exists(), failing == "review")
                after = self.finished(root, seen[-1])
                self.assertEqual((after["stage"], after["status"]), (failing, "failed"))
                raw = (root / failing / "run.json").read_text(encoding="utf-8")
                for text in ("REPLY-TEXT", "ERROR-TEXT", "Lyx exited"):
                    self.assertNotIn(text, raw)
