"""Exercise handoff and refusal without a Lyx session."""
import json
from pathlib import Path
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
