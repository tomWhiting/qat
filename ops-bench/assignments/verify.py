"""Optional independent standards check. The renderer and compiler are stdlib only."""
from copy import deepcopy
from pathlib import Path

from jsonschema import Draft202012Validator as Validator
import pair

ROOT = Path(__file__).resolve().parent
rejected = 0
for folder in [ROOT / "trial", ROOT / "acceptance", *(ROOT / "pairs" / k for k in pair.STAGES)]:
    task = pair.load(folder / "task.json")
    result = pair.load(folder / "result.json")
    for name, instance in [("input", task), ("output", result)]:
        schema = pair.load(folder / (name + ".schema.json"))
        Validator.check_schema(schema)
        validator = Validator(schema)
        validator.validate(instance)
    # Challenge the actual output schema, independently of pair.check_result.
    for key in result["responses"]:
        for field in (None, *result["responses"][key]):
            broken = deepcopy(result)
            if field:
                del broken["responses"][key][field]
            else:
                del broken["responses"][key]
            if validator.is_valid(broken):
                raise ValueError(f"{folder.name} accepted omission of {key} {field}")
            rejected += 1
print(f"{len(pair.STAGES)+2} pairs validated, {rejected} omissions rejected")
