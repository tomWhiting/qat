import copy
from pathlib import Path
import unittest

from pair import load
from projection import render

ROOT = Path(__file__).resolve().parent


class TestProjection(unittest.TestCase):
    def setUp(self):
        self.task = load(ROOT / "pairs/implement/task.json")
        self.result = load(ROOT / "pairs/implement/result.json")

    def test_brief_shows_direct_question(self):
        text = render(self.task)
        self.assertIn("How did you meet this criterion?", text)
        self.assertIn("How can the person in this story", text)
        self.assertNotIn("Worker report", text)

    def test_preserves_assignment_order_and_local_evidence(self):
        a = copy.deepcopy(self.result)
        a["responses"] = dict(reversed(a["responses"].items()))
        a["responses"]["C1"]["notes"] = ["Only for C1"]
        text = render(self.task, a)
        self.assertLess(text.index("### C1"),text.index("### C2"))
        section = text.split("### C1")[1].split("### C2")[0]
        self.assertIn("Met? No", section)
        self.assertIn("Only for C1", section)
        self.assertIn("Change record, row 2", section)
        self.assertNotIn("row 3", section)
        self.assertEqual(text.count("Only for C1"), 1)
        self.assertEqual(text.count("Independent acceptance pending"), 1)

    def test_multiple_sources_and_escaped_text(self):
        task = self.task
        task["context"].append({"source":"Third source", "content":"# New\n<script> | ![x](y)"})
        text = render(task)
        for c in task["context"]:
            self.assertIn(c["source"],text)
        for s in ("# New\n","<script>","![x]"):
            self.assertNotIn(s,text)

    def test_reviewed_is_separate_from_compliant(self):
        p = ROOT/"pairs/review-standards"
        text = render(load(p/"task.json"), load(p/"result.json"))
        self.assertIn("Reviewed? Yes", text)
        self.assertIn("**Finding**",text)
        self.assertNotIn("Met? Yes",text)
        self.assertEqual(text,text.strip()+"\n")


if __name__ == "__main__":
    unittest.main()
