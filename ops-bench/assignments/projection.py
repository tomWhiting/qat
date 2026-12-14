"""Project an assignment or its matched responses as plain Markdown."""
import re

from pair import groups, prompt, signoff

SPECIAL = re.compile(r"([\\`*_\[\]<>|!#~&@])")


def esc(value):
    """Collapse text to one line and neutralise Markdown, HTML and autolinks."""
    text = "".join(c for c in " ".join(str(value).split()) if c.isprintable())
    text = SPECIAL.sub(r"\\\1", text).replace("://", "\\://")
    text = re.sub(r"(?i)\b(www)\.", r"\1\\.", text)
    text = re.sub(r"^([-+=])", r"\\\1", text)
    return re.sub(r"^(\d+)([.)])", r"\1\\\2", text)


def render(task: dict, result: dict | None = None) -> str:
    kind = task["kind"]
    out = [f"# {esc(task['title'])}", "", kind.replace("-", " ").capitalize()]
    if result is not None:
        gaps, findings = [], []
        for group in groups(kind):
            for item in task.get(group, []):
                key = item["id"]
                a = result["responses"][key]
                if not a[signoff(kind, group)[0]]:
                    gaps.append(esc(key))
                if a.get("findings"):
                    findings.append(esc(key))
        out.extend(["", "Worker report · Independent acceptance pending"])
        if gaps:
            out.extend(["", "**Open** · " + ", ".join(gaps)])
        if findings:
            out.extend(["", "**Findings** · " + ", ".join(findings)])

    for key in ("target", "direction", "hypothesis", "perspective", "audience"):
        if key in task:
            out.extend(["", f"**{key.capitalize()}** · {esc(task[key])}"])
    if task["context"]:
        out.extend(["", "## Context"])
        for c in task["context"]:
            out.extend(["", f"**{esc(c['source'])}**", "", esc(c["content"])])

    for group in groups(kind):
        if not task.get(group):
            continue
        heading = group.replace("_", " ").capitalize()
        flag, detail = signoff(kind, group)
        out.extend(["", "## " + heading, "", prompt(kind, group)])
        for item in task[group]:
            key = item["id"]
            head = f"### {esc(key)}"
            if result is not None:
                a = result["responses"][key]
                head += f" · {flag.capitalize()}? " + ("Yes" if a[flag] else "No")
            out.extend(["", head, "", "> " + esc(item["text"])])
            if result is None:
                continue
            out.extend(["", esc(a[detail])])
            for finding in a.get("findings", []):
                out.extend(["", f"**Finding** · {esc(finding['location'])} — {esc(finding['issue'])}"])
            if a["evidence"]:
                out.append("")
            for e in a["evidence"]:
                out.append(f"- *{esc(e['basis']).capitalize()}* · {esc(e['reference'])} — {esc(e['observation'])}")
            for note in a["notes"]:
                out.extend(["", "**Note** · " + esc(note)])
    return "\n".join(out) + "\n"
