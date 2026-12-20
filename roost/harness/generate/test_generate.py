"""Offline regression tests. No live provider or package installation required."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import generate as gen


class Projection(unittest.TestCase):
    def test_variant_and_nullable(self):
        doc = {"definitions": {"A": {"properties": {"kind": {}, "token": {}},
                                     "required": ["kind", "token"]}}}
        variant = {"oneOf": [{"$ref": "#/definitions/A"},
                             {"properties": {"kind": {}, "code": {}}, "required": ["kind"]}]}
        self.assertEqual(gen.shape(doc, variant), ({"kind", "token", "code"}, {"kind"}))
        nullable = {"anyOf": [variant, {"type": "null"}]}
        self.assertEqual(gen.shape(doc, nullable), ({"kind", "token", "code"}, set()))

    def test_invalid_schema(self):
        with self.assertRaisesRegex(ValueError, "cyclic"):
            gen.shape({"A": {"$ref": "#/A"}}, {"$ref": "#/A"})
        with self.assertRaisesRegex(ValueError, "non-local"):
            gen.shape({}, {"$ref": "https://invalid"})
        with self.assertRaisesRegex(ValueError, "missing required"):
            gen.shape({}, {"required": ["field"]})

    def test_nested_references(self):
        doc = {"A": {"properties": {"value": {"$ref": "#/A"}}}}
        gen.references(doc, doc)
        with self.assertRaises(KeyError):
            gen.references(doc, [{"items": {"$ref": "#/missing"}}])

    def test_alias_collision(self):
        with self.assertRaisesRegex(ValueError, "duplicate"):
            gen.render("1", [{"name": "setModel"}, {"name": "set_model"}])
        with self.assertRaisesRegex(ValueError, "invalid method"):
            gen.render("1", [{"name": '");panic!("'}])

    def test_described_choices(self):
        node = {"enum": ["plan", "ask-first", "open"],
                "description": "Modes. 'ask-first' - Prompts, e.g. for edits. 'plan' - No execution. "
                               "'open' - No checks (requires allowOpen)."}
        rows = gen.choices(node)
        self.assertEqual(rows, [("ask-first", "Prompts, e.g. for edits", ""), ("open", "No checks", "allowOpen"),
                                ("plan", "No execution", "")])
        self.assertIn('("open", "No checks", "allowOpen"),', gen.render("1", [], modes=rows))
        node["enum"].append("undescribed")
        with self.assertRaisesRegex(ValueError, "described choices"):
            gen.choices(node)
        with self.assertRaisesRegex(ValueError, "unsafe"):
            gen.choices({"enum": ["a"], "description": "'a' - Say \"yes\"."})
        with self.assertRaisesRegex(ValueError, "duplicate"):
            gen.choices({"enum": ["a"], "description": "'a' - One. 'a' - Two."})
        # A definition the pattern cannot consume must stop generation.
        for tail in ("'default' -", "'default' - Never ask", "'other' - "):
            with self.assertRaisesRegex(ValueError, "unconsumed"):
                gen.choices({"enum": ["default", "plan"],
                             "description": "'default' - Ask. 'plan' - Read. " + tail})

    def test_excluded_ts_union(self):
        ts = {"ReadParams.ts": {"ts": "export type ReadParams = { a: string, } | { b: string, };"},
              "ReadResponse.ts": {}}
        row = gen.excluded("read", "Request", ts, "params: ReadParams", {})
        self.assertEqual(row["exposure"], "Excluded")
        self.assertEqual(row["fields"], ["a", "b"])
        self.assertEqual(row["required"], [])
        ts["ReadParams.ts"]["ts"] = "export type ReadParams = { a: Array<string>, };"
        with self.assertRaisesRegex(ValueError, "review TypeScript"):
            gen.excluded("read", "Request", ts, "params: ReadParams", {})

    def test_controls_have_positive_evidence(self):
        raw = ('let x=this.buildInitializeRequest(a);this.request(x);return{subtype:"initialize",hooks:'
               'type:"control_request",request_id:next(),request:{subtype:"mcp_message"'
               'r.request.subtype==="mcp_message";r.request.subtype==="can_use_tool";'
               'this.request({subtype:"interrupt"});"list_models";')
        self.assertEqual(gen.directions(raw), {
            "initialize": "Request", "interrupt": "Request",
            "can_use_tool": "Callback", "mcp_message": "Duplex",
        })
        with self.assertRaisesRegex(ValueError, "initialization"):
            gen.directions(raw.replace("this.request(x)", "this.request(y)"))

    def test_probe_scope_and_version(self):
        rows=[dict(name="test",direction="Unknown")]
        details={"declared":{}}
        probe={"version":"1.0", "results":{"test":"accepted"}}
        with self.assertRaisesRegex(ValueError,"CLI mismatch"):
            gen.supplement(rows,details,probe,"Claude Code 1.0.1 current")
        with self.assertRaisesRegex(ValueError,"coverage"):
            gen.supplement([],details,probe,"Claude Code 1.0 test")
        gen.supplement(rows,details,probe,"Claude Code 1.0 test")
        self.assertEqual(rows[0]["direction"],"Request")
        self.assertEqual(details["streamProbe"],probe)

    def test_codex_disagreement(self):
        rpc = {"definitions": {side: {"oneOf": []} for side in gen.SIDES}}
        ts = {side + ".ts": {"ts": "", "ts-default": ""} for side in gen.SIDES}
        methods = {group: {} for _, _, group in gen.SIDES.values()}
        rpc["definitions"]["ClientRequest"]["oneOf"].append(
            {"properties": {"method": {"enum": ["test"]}}})
        with self.assertRaisesRegex(ValueError, "JSON vs index"):
            gen.codex({}, rpc, ts, methods)
        entries = {"codex:rpc:test": {"provider": "codex", "kind": "rpc", "name": "test",
                                      "exposure": "default", "experimentalFields": [],
                                      "resultType": "TestResponse"}}
        with self.assertRaisesRegex(ValueError, "JSON vs Rust"):
            gen.codex(entries, rpc, ts, methods)
        methods["requests"]["test"] = {"result": {"file": "protocol/TestResponse.schema.json"}}
        with self.assertRaisesRegex(ValueError, "TS vs index"):
            gen.codex(entries, rpc, ts, methods)
        ts["ClientRequest.ts"] = dict.fromkeys(["ts", "ts-default"], '"method": "test"')
        with self.assertRaisesRegex(ValueError, "missing result"):
            gen.codex(entries, rpc, ts, methods)
        rpc["definitions"]["TestResponse"] = {}
        self.assertEqual(gen.codex(entries, rpc, ts, methods)[0]["result"], "TestResponse")


if __name__ == "__main__":
    unittest.main()
