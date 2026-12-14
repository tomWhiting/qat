"""Exercise the compiler, reply checks and checked-in examples."""
from copy import deepcopy
import json
from pathlib import Path
import subprocess
import sys
import unittest

import pair
from projection import render

ROOT = Path(__file__).resolve().parent


class Tests(unittest.TestCase):
    def setUp(self):
        folder = ROOT / "pairs" / "implement"
        self.task = pair.load(folder / "task.json")
        self.result = pair.load(folder / "result.json")

    def test_catalogue(self):
        for folder in [ROOT/"trial", ROOT/"acceptance", *(ROOT/"pairs"/k for k in pair.STAGES)]:
            with self.subTest(folder=folder.name):
                task = pair.load(folder/"task.json")
                result = pair.load(folder/"result.json")
                pair.check_result(task, result)
                self.assertEqual(set(result), {"responses"})
                self.assertNotIn("id", task)
                for side, schema, view in [
                    ("input", pair.input_schema(task["kind"]), None),
                    ("output", pair.output_schema(task), result),
                ]:
                    self.assertEqual(schema, pair.load(folder/(side+".schema.json")))
                    self.assertEqual(render(task, view), (folder/(side+".md")).read_text())
                    self.portable(schema, side == "output")

    def portable(self, node, strict):
        self.assertTrue(set(node) <= {"type","description","enum","items","properties",
                                      "required","additionalProperties"})
        if node["type"] == "object":
            self.assertIs(node["additionalProperties"], False)
            if strict:
                self.assertEqual(list(node["properties"]), node["required"])
            for part in node["properties"].values():
                self.portable(part, strict)
        elif node["type"] == "array":
            self.portable(node["items"], strict)

    def test_metadata_belongs_to_dispatcher(self):
        for key in ["id","kind","decision","scope","deviations","findings"]:
            with self.assertRaises(ValueError):
                pair.check_result(self.task,{**self.result, key:"ignored"})
        receipt = pair.attach(self.task,self.result)
        self.assertEqual(receipt["kind"],"implement")
        self.assertEqual(receipt["assignment_id"],pair.attach(dict(reversed(self.task.items())),self.result)["assignment_id"])
        self.task["criteria"][0]["text"] += " Changed."
        self.assertNotEqual(receipt["assignment_id"],pair.attach(self.task,self.result)["assignment_id"])

    def test_address_each_new_item(self):
        self.task["criteria"].append({"id":"C3","text":"Reopen help."})
        with self.assertRaisesRegex(ValueError,"C3"):
            pair.check_result(self.task,self.result)
        self.result["responses"]["C3"] = dict(met=False,how="Reopening is untested.",evidence=[],notes=[])
        pair.check_result(self.task,self.result)
        self.result["responses"]["C3"]["met"] = True
        with self.assertRaisesRegex(ValueError,"evidence"):
            pair.check_result(self.task,self.result)

    def test_no_blanket_claim_or_borrowed_test(self):
        a = self.result["responses"]["T1"]
        for value in (1,0,"yes",None,True):
            a["met"] = value
            with self.assertRaises(ValueError):
                pair.check_result(self.task,self.result)
        a["evidence"][0]["basis"] = "observed"
        pair.check_result(self.task,self.result)
        for change in ({"how":"   "},{"notes":"new note"},{"evidence":["done"]},{"deviations":[]}):
            bad = deepcopy(self.result)
            bad["responses"]["T1"].update(change)
            with self.assertRaises(ValueError):
                pair.check_result(self.task,bad)

    def test_missing_and_unknown_responses(self):
        answers = self.result["responses"]
        answers["made_up"] = answers.pop("S1")
        with self.assertRaisesRegex(ValueError,"S1"):
            pair.check_result(self.task,self.result)

    def test_reject_duplicates_and_unstructured_inputs(self):
        for change in ({"context":"some references"},{"context":["a","b"]},
                       {"criteria":"free prose"},{"stories":self.task["criteria"]}):
            with self.assertRaises(ValueError):
                pair.check_task({**self.task, **change})
        with self.assertRaises(ValueError):
            pair.check_task(dict(kind="implement",title="empty",context=[]))
        with self.assertRaises(ValueError):
            json.loads('{"S1":true,"S1":false}',object_pairs_hook=pair.unique)

    def test_just_one_question(self):
        brief = dict(kind="research",title="One question",context=[],direction="internal",
                     questions=[dict(id="Q1",text="Where is help bound?")])
        pair.check_result(brief,dict(responses=dict(Q1=dict(
            answered=False,answer="No source access.",evidence=[],notes=[]))))

    def test_cli_refuses_invalid_reply_before_rendering(self):
        p = ROOT/"pairs/plan/task.json"
        proc = subprocess.run([sys.executable,"-B",str(ROOT/"pair.py"),"render",p,p],capture_output=True)
        self.assertNotEqual(proc.returncode,0)
        self.assertEqual(proc.stdout,b"")


if __name__ == "__main__":
    unittest.main()
