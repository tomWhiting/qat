"""Rebuild the static schemas and Markdown views from the paired JSON examples."""
from pathlib import Path
import pair
from projection import render

ROOT = Path(__file__).resolve().parent


def publish(folder):
    task = pair.load(folder / "task.json")
    result = pair.load(folder / "result.json")
    pair.check_result(task, result)
    for side, schema, response in (
        ("input", pair.input_schema(task["kind"]), None),
        ("output", pair.output_schema(task), result),
    ):
        (folder / f"{side}.schema.json").write_text(pair.dump(schema), encoding="utf-8")
        (folder / f"{side}.md").write_text(render(task, response), encoding="utf-8")


if __name__ == "__main__":
    for name in pair.STAGES:
        publish(ROOT / "pairs" / name)
    publish(ROOT / "trial")
    publish(ROOT / "acceptance")
