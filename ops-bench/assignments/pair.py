"""Bind only the commissioner's requested items into a worker's reply."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import sys


# Each extra list is a set of individually answerable prompts, not a prose bucket.
STAGES = {
    "research": ("questions", "What did you find? Cite the sources and separate observation from inference."),
    "experiment": ("trials", "What did the comparison with the control show, under what conditions and limits?"),
    "design": ("design_questions", "What design do you propose here, and what trade-off led you to it?"),
    "plan": ("milestones", "How will this be delivered? Specify order, dependencies, handoff and the check for completion."),
    "implement": ("checks", "What did you run, what did you expect, and what actually happened?"),
    "review-standards": ("standards", "Where does the target meet or breach this standard? Explain applicability."),
    "review-intent": ("intentions", "How does the target satisfy the original intent and the latest corrections?"),
    "review-adversarial": ("challenges", "What would falsify this claim? Describe the smallest case and what you established."),
    "review-perspective": ("steps", "What does this person encounter here? Separate observed behaviour from role play."),
    "review-labels": ("labels", "What does this label tell the user? Could it go without losing an essential cue or accessible name?"),
    "review-repetition": ("occurrences", "Where else does this appear? Explain whether the repetition serves a purpose."),
    "review-explanation": ("passages", "What does the reader need at this point? What could be shorter or deferred?"),
    "review-opinions": ("choices", "Who requested this choice? Identify unsupported assumptions and effects on user control."),
}

PROMPTS = {
    "goals": "How did you achieve this goal?",
    "requirements": "How did you fulfil this requirement?",
    "stories": "How can the person in this story now accomplish what they set out to do?",
    "criteria": "How did you meet this criterion? Point to the result that demonstrates it.",
    "questions": "What is your answer, and what supports it?",
}

SETTINGS = {
    "research": "direction",
    "experiment": "hypothesis",
    "review-perspective": "perspective",
    "review-explanation": "audience",
}


def string(*choices):
    return {"type": "string", **({"enum": list(choices)} if choices else {})}


def record(**fields):
    return {"type": "object", "properties": fields,
            "required": list(fields), "additionalProperties": False}


def array(item):
    return {"type": "array", "items": item}


def groups(kind):
    return dict.fromkeys([*PROMPTS, STAGES[kind][0]])


def input_schema(kind):
    fields = dict(kind=string(kind), title=string(),
                  context=array(record(source=string(), content=string())))
    if kind.startswith("review-"):
        fields["target"] = string()
    if kind in SETTINGS:
        fields[SETTINGS[kind]] = (string("internal", "external", "mixed")
                                  if kind == "research" else string())
    schema = record(**fields)
    # Only send the lists relevant to this brief. The host checks that at
    # least one item was commissioned and IDs are unique across all lists.
    for group in groups(kind):
        schema["properties"][group] = array(record(id=string(), text=string()))
    return schema


def items(task):
    for group in groups(task["kind"]):
        for item in task.get(group, []):
            yield group, item


def prompt(kind, group):
    extra, question = STAGES[kind]
    return question if group == extra else PROMPTS[group]


def signoff(kind, group):
    if group in ("questions", "design_questions"):
        return "answered", "answer"
    if group == STAGES[kind][0] and kind.startswith("review-"):
        return "reviewed", "assessment"
    return "met", "how"


def response(kind, group, item):
    flag, detail = signoff(kind, group)
    evidence = record(reference=string(), observation=string(),
                      basis=string("observed", "supplied", "inferred"))
    fields = {
        flag: {"type": "boolean", "description": "True only when fully supported. If false, explain the specific gap."},
        detail: {"type": "string", "description": prompt(kind, group)},
        "evidence": array(evidence),
    }
    if kind.startswith("review-"):
        fields["findings"] = array(record(location=string(), issue=string()))
    # Closed output schemas also work in strict harnesses. [] means no note.
    fields["notes"] = dict(array(string()), description="Additional notes for this item only. Use [] when unnecessary.")
    return dict(record(**fields), description=item["text"])


def output_schema(task):
    check_task(task)
    return record(responses=record(**{
        item["id"]: response(task["kind"], group, item)
        for group, item in items(task)
    }))


def require(condition, message):
    if not condition:
        raise ValueError(message)


def validate(node, value, path):
    """Validate the exact inline subset we generate, plus nonblank text."""
    kind = node["type"]
    if kind == "string":
        require(isinstance(value, str) and value.strip(), f"{path} needs nonblank text")
        if "enum" in node:
            require(value in node["enum"], f"{path} must be one of {node['enum']}")
    elif kind == "boolean":
        require(type(value) is bool, f"{path} needs true or false")
    elif kind == "object":
        require(isinstance(value, dict), f"{path} must be an object")
        fields = node["properties"]
        missing = set(node["required"]) - value.keys()
        extra = value.keys() - fields.keys()
        require(not missing and not extra, f"{path} missing {sorted(missing)}, unexpected {sorted(extra)}")
        for key, child in value.items():
            validate(fields[key], child, f"{path}.{key}")
    elif kind == "array":
        require(isinstance(value, list), f"{path} must be an array")
        for i, element in enumerate(value):
            validate(node["items"], element, f"{path}[{i}]")
    else:
        raise ValueError(f"unsupported schema type {kind}")


def check_task(task):
    kind = task.get("kind") if isinstance(task, dict) else None
    require(isinstance(kind, str) and kind in STAGES, "unknown assignment kind")
    validate(input_schema(kind), task, "task")
    seen = set()
    for _, item in items(task):
        key = item["id"]
        require(re.fullmatch(r"[A-Za-z][A-Za-z0-9_-]*", key), f"invalid item ID {key!r}")
        require(key not in seen, f"duplicate item ID {key}")
        seen.add(key)
    require(seen, "supply at least one item")


def check_result(task, result):
    validate(output_schema(task), result, "result")
    for group, item in items(task):
        key = item["id"]
        answer = result["responses"][key]
        flag, _ = signoff(task["kind"], group)
        if answer[flag]:
            require(answer["evidence"], f"{key} signed off without evidence")
            if group == "checks":
                require(any(e["basis"] == "observed" for e in answer["evidence"]),
                        f"{key} a passed implementation check needs first-hand evidence")


def attach(task, result):
    """Call on the paired reply in the dispatcher, with its original task."""
    check_result(task, result)
    data = json.dumps(task, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
    return {"assignment_id": hashlib.sha256(data.encode()).hexdigest(),
            "kind": task["kind"], "result": result}


def unique(entries):
    result = {}
    for key, value in entries:
        require(key not in result, f"duplicate JSON key {key}")
        result[key] = value
    return result


def load(path):
    return json.loads(Path(path).read_text(encoding="utf-8"), object_pairs_hook=unique)


def dump(value):
    return json.dumps(value, ensure_ascii=False, indent=2) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("input").add_argument("kind", choices=STAGES)
    for name in ["bind", "check", "render", "attach"]:
        sub = commands.add_parser(name)
        sub.add_argument("task")
        if name in ("check", "attach"):
            sub.add_argument("result")
        if name == "render":
            sub.add_argument("result", nargs="?")
    args = parser.parse_args()
    if args.command == "input":
        sys.stdout.write(dump(input_schema(args.kind)))
        return
    task = load(args.task)
    check_task(task)
    if args.command == "bind":
        sys.stdout.write(dump(output_schema(task)))
        return
    result = load(args.result) if args.result else None
    if args.command == "attach":
        sys.stdout.write(dump(attach(task, result)))
        return
    if args.result:
        check_result(task, result)
    if args.command == "render":
        from projection import render
        sys.stdout.write(render(task, result))
    else:
        print("Valid assignment and response")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, RecursionError) as e:
        sys.exit(f"assignment rejected — {e}")
