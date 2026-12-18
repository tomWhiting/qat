"""Offline protocol projection from retained provider exports. Python 3.11+."""
import argparse
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import re

HERE = Path(__file__).resolve().parent
SIDES = {
    "ClientRequest": ("rpc", "Request", "requests"),
    "ServerRequest": ("ask", "Callback", "serverRequests"),
    "ClientNotification": ("signal", "Notification", "clientNotifications"),
    "ServerNotification": ("event", "Event", "notifications"),
}


def check(test, what):
    if not test:
        raise ValueError(what)


def same(label, left, right):
    check(left == right, f"{label}: {left!r} != {right!r}")


def unique(rows, label):
    values = list(rows)
    dupes = [key for key, count in Counter(values).items() if count > 1]
    check(not dupes, f"duplicate {label}: {dupes}")
    return set(values)


def resolve(root, ref):
    check(ref.startswith("#/"), f"non-local reference {ref!r}")
    for key in ref[2:].split("/"):
        root = root[key]
    return root


def references(root, node):
    # Inspect each declaration once, without chasing recursive types.
    if isinstance(node, dict):
        if isinstance(node.get("$ref"), str):
            resolve(root, node["$ref"])
        for child in node.values():
            references(root, child)
    elif isinstance(node, list):
        for child in node:
            references(root, child)


def shape(root, node, depth=0):
    """Union of possible fields, intersection of mandatory fields across variants."""
    check(depth < 32, "cyclic or overly nested schema")
    if "$ref" in node:
        return shape(root, resolve(root, node["$ref"]), depth + 1)
    fields = set(node.get("properties", {}))
    required = set(node.get("required", []))
    for key in ("oneOf", "anyOf", "allOf"):
        if key in node:
            children = [shape(root, item, depth + 1) for item in node[key]]
            fields.update(*(child[0] for child in children))
            merge = set.union if key == "allOf" else set.intersection
            required.update(merge(*(child[1] for child in children)))
    check(required <= fields, f"missing required fields {required - fields}")
    return fields, required


def descriptor(name, direction, exposure, params, result, fields, required):
    return dict(name=name, direction=direction, exposure=exposure, params=params,
                result=result, fields=sorted(fields), required=sorted(required))


def excluded(name, direction, ts, variant, rpc):
    # The five TypeScript-only methods have simple, flat shapes in this release.
    typ = re.search(r'"?params"?: (\w+)', variant)[1]
    if direction == "Event":
        fields, required = shape(rpc, rpc["definitions"]["v2"][typ])
        return descriptor(name, direction, "Excluded", "v2." + typ, "", fields, required)
    same("excluded direction", direction, "Request")
    result = typ.removesuffix("Params") + "Response"
    check(result + ".ts" in ts, f"missing {result}")
    body = ts[typ + ".ts"]["ts"].split(f"export type {typ} = ")[1].strip().removesuffix(";")
    alternatives = []
    for variant in body.split(" } | { "):
        props = variant.removeprefix("{ ").removesuffix(" }").removesuffix(",").split(", ")
        # A nullable TypeScript property is still required unless it carries '?'.
        check(all(re.fullmatch(r"\w+\??: \w+( \| null)?", prop) for prop in props if prop),
              f"review TypeScript shape for {typ}")
        alternatives.append({part.split(":")[0] for part in props if part})
    fields = {key.rstrip("?") for key in set.union(*alternatives)}
    required = {key for key in set.intersection(*alternatives) if not key.endswith("?")}
    return descriptor(name, direction, "Excluded", typ, result, fields, required)


def codex(entries, rpc, ts, methods):
    defs = rpc["definitions"]
    rows = []
    for side, (kind, direction, table) in SIDES.items():
        variants = defs[side]["oneOf"]
        native = unique((v["properties"]["method"]["enum"][0] for v in variants), side)
        keys = {v["name"] for v in entries.values() if v["provider"] == "codex" and v["kind"] == kind}
        same(side + " JSON vs index", native, keys)
        same(side + " JSON vs Rust", native, set(methods[table]))

        def typescript(mode):
            text = ts[side + ".ts"][mode]
            return unique(re.findall(r'"method": "([^"]+)"', text), side + " TS")

        expanded, stable = typescript("ts"), typescript("ts-default")
        extra = {v["name"] for v in entries.values() if v["kind"] == "excluded"
                 and v["provider"] == "codex" and v["direction"] == side[0].lower() + side[1:]}
        check(not (native & extra), f"{side} both excluded and exported")
        same(side + " TS vs index", expanded, native | extra)
        check(stable <= expanded, f"experimental export missing {stable - expanded}")
        for name in sorted(extra):
            variant = ts[side + ".ts"]["ts"].split(f'"method": "{name}"', 1)[1].split("}", 1)[0]
            rows.append(excluded(name, direction, ts, variant, rpc))
        for v in variants:
            props = v["properties"]
            name, = props["method"]["enum"]
            meta = entries[f"codex:{kind}:{name}"]
            for role in ("params", "result"):
                spec = methods[table][name].get(role)
                expected = spec["file"].removeprefix("protocol/").removesuffix(".schema.json") if spec else ""
                same(name + " " + role, expected, meta.get(role + "Type", ""))
            exposure = "default" if name in stable else "experimental"
            same(name + " exposure", exposure, meta["exposure"])
            node = props.get("params", {})
            fields, required = shape(rpc, node)
            params = meta.get("paramsType", "")
            check(set(meta["experimentalFields"]) <= fields, name + " unknown experimental fields")
            if params:
                group = defs["v2"] if params.startswith("v2.") else defs
                schema = group[params.split(".")[-1]]
                if "$ref" in node:
                    same(name + " parameter type", params.split(".")[-1], node["$ref"].split("/")[-1])
                same(name + " shape", (fields, required), shape(rpc, schema))
                same(name + " index fields", set(schema.get("properties", {})), set(meta.get("fields", {})))
                same(name + " index required", set(schema.get("required", [])), set(meta.get("required", [])))
            else:
                check(not node or node == {"type": "null"}, f"missing parameters for {name}")
            result = meta.get("resultType", "")
            if direction in ("Request", "Callback"):
                group = defs["v2"] if result.startswith("v2.") else defs
                check(result and result.split(".")[-1] in group, f"missing result for {name}")
            rows.append(descriptor(name, direction, exposure.title(), params, result, fields, required))
    return rows


def directions(source):
    """Positive matches in the SDK transport. Never infer direction by elimination."""
    send = set(re.findall(r'this\.request\(\{subtype:"(\w+)"', source))
    receive = set(re.findall(r'\.request\.subtype==="(\w+)"', source))
    check(re.search(r'let (\w+)=this\.buildInitializeRequest\(.{1,200}this\.request\(\1\)', source)
          and 'return{subtype:"initialize",hooks:' in source, "review SDK initialization")
    send.add("initialize")
    check(re.search(r'type:"control_request",request_id:\w+\(\),request:\{subtype:"mcp_message"', source),
          "review SDK MCP direction")
    send.add("mcp_message")
    return {name: "Duplex" if name in send & receive else "Request" if name in send else "Callback"
            for name in sorted(send | receive)}


def claude(entries, messages, evidence):
    defs = messages["$defs"]
    rows, wire, controls = [], [], set()
    for kind, union in [("control", "SDKControlRequestInner"), ("message", "SDKMessage")]:
        refs = defs[union]["anyOf"]
        declared = unique((v["$ref"].split("/")[-1] for v in refs), union)
        indexed = {v["definition"] for v in entries.values() if v["provider"] == "claude" and v["kind"] == kind}
        same(union + " vs index", declared, indexed)
        for typ in sorted(declared):
            node = defs[typ]
            props = node["properties"]
            fields, required = shape(messages, node)
            sub = props.get("subtype", {})
            name = sub["const"] if kind == "control" else typ
            meta = entries[f"claude:{kind}:{name}"]
            same(name + " type", typ, meta["definition"])
            same(name + " fields", fields, set(meta["fields"]))
            same(name + " required", required, set(meta.get("required", [])))
            result = ""
            if kind == "control":
                controls.add(name)
                fields.remove("subtype")
                required.remove("subtype")
                direction = evidence.get(name, "Unknown")
                candidate = typ.removesuffix("Request") + "Response"
                if candidate in defs:
                    result = candidate
            else:
                direction = "Event"
                for subtype in sub.get("enum", [sub.get("const", "")]):
                    wire.append((props["type"]["const"], subtype, typ))
            rows.append(descriptor(name, direction, "Default", typ, result, fields, required))
    details = {"declared": {k: evidence.get(k, "Unknown") for k in sorted(controls)},
               "implementationOnly": {k: v for k, v in evidence.items() if k not in controls}}
    return rows, sorted(wire), details


def choices(node):
    # Each permitted value is defined once in the description, in the form
    # 'value' - meaning. Every definition must be consumed and match the enum.
    # A trailing (requires X) names a launch option the value depends on.
    text = node["description"]
    found = re.findall(r"'([A-Za-z][A-Za-z0-9_-]*)' - (.+?)\.(?= '|$)", text)
    check(len(found) == len(re.findall(r"'[^']*' -", text)), "unconsumed choice definition")
    same("described choices", {k for k, _ in found}, set(node["enum"]))
    unique((k for k, _ in found), "choice")
    rows = []
    for name, meaning in sorted(found):
        need = re.fullmatch(r"(.+?) \(requires ([A-Za-z][A-Za-z0-9]*)\)", meaning)
        meaning, requires = need.groups() if need else (meaning, "")
        check(len(meaning) <= 128 and meaning.isprintable() and '"' not in meaning
              and "\\" not in meaning and "(requires" not in meaning, "unsafe choice description")
        rows.append((name, meaning, requires))
    return rows


def constant(name):
    words = re.sub(r"([A-Z])([A-Z][a-z])", r"\1_\2", name)
    words = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", words)
    check(re.fullmatch(r"[A-Za-z][A-Za-z0-9_/.-]*", name), f"invalid method {name!r}")
    return re.sub("[^A-Za-z0-9]+", "_", words).upper()


def render(version, rows, wire=(), modes=()):
    rows = sorted(rows, key=lambda m: m["name"])
    unique((constant(m["name"]) for m in rows), "Rust identifier")
    out = ["// Generated by harness/generate/generate.py. Do not edit.",
           "use harness_wire::{Direction, Exposure, Method};", "",
           f"pub const VERSION: &str = {json.dumps(version)};", "", "#[rustfmt::skip]", "pub mod names {"]
    for m in rows:
        out.append(f'    pub const {constant(m["name"])}: &str = "{m["name"]}";')
    out.extend(["}", "", "#[rustfmt::skip]", "pub static METHODS: &[Method] = &["])
    for m in rows:
        out.append(f'    Method {{ name: names::{constant(m["name"])}, direction: Direction::{m["direction"]}, '
                   f'exposure: Exposure::{m["exposure"]}, params: {json.dumps(m["params"])}, result: {json.dumps(m["result"])}, '
                   f'required: &{json.dumps(m["required"])}, fields: &{json.dumps(m["fields"])} }},')
    out.append("];")
    if wire:
        out.extend(["", "#[rustfmt::skip]", "pub static MESSAGES: &[(&str, &str, &str)] = &["])
        for item in wire:
            out.append("    (" + ", ".join(map(json.dumps, item)) + "),")
        out.append("];")
    if modes:
        out.extend(["", "/// Declared permission mode, its meaning and any launch option it requires.",
                    "/// A declaration is not an offer. A session can still refuse a mode.",
                    "#[rustfmt::skip]", "pub static PERMISSION_MODES: &[(&str, &str, &str)] = &["])
        for item in modes:
            out.append("    (" + ", ".join(map(json.dumps, item)) + "),")
        out.append("];")
    return "\n".join(out) + "\n"


def supplement(rows, details, probe, version):
    # Narrow runtime evidence only applies to this CLI release. Never infer
    # that an SDK-only control or a bridge handler is available over stdio.
    check(version.startswith("Claude Code " + probe["version"] + " "), "control probe CLI mismatch")
    unknown = {r["name"] for r in rows if r["direction"] == "Unknown"}
    same("probe coverage", unknown, set(probe["results"]))
    for row in rows:
        name = row["name"]
        if name in unknown:
            status = probe["results"][name]
            check(status in {"accepted","unsupported"} or
                  (name == "mcp_call" and status == "recognized_invalid_tool"), "unclassified control probe")
            if status == "unsupported":
                row["exposure"] = "Excluded"
            else:
                row["direction"] = "Request"
                details["declared"][name] = "Request"
    details["streamProbe"] = probe


def generate(cap, sdk):
    manifest = {"sha256": {}}

    def read(path):
        data = path.read_bytes()
        manifest["sha256"][path.name] = sha256(data).hexdigest()
        return json.loads(data) if path.suffix == ".json" else data.decode("utf-8")

    matrix = read(cap / "matrix.json")
    providers = matrix["meta"]["providers"]
    manifest["versions"] = providers
    sdk_version = read(sdk / "package.json")["version"]
    check(providers["claude"].endswith("SDK " + sdk_version), "SDK version mismatch")
    codex_version = read(cap / "cdx-check/version.txt").split()[-1]
    check(providers["codex"].endswith(" " + codex_version), "Codex version mismatch")
    bundles = read(cap / "schemas.json")
    schemas = {k: bundles[k] for k in ("codex/rpc", "codex/v2", "claude/messages")}
    for doc in schemas.values():
        references(doc, doc)
    ts = read(cap / "cdx-check/typescript.json")
    sdk_evidence = directions(read(sdk / "core.mjs"))
    same("SDK core vs sdk transport", sdk_evidence, directions(read(sdk / "sdk.mjs")))
    methods = read(cap / "capture/codex-client.json")["table"]["methods"]
    codex_rows = codex(matrix["entries"], schemas["codex/rpc"], ts, methods)
    manifest["codexExperimentalFields"] = {
        row["name"]: row["experimentalFields"] for row in matrix["entries"].values()
        if row["provider"] == "codex" and row.get("experimentalFields")
    }
    claude_rows, wire, details = claude(matrix["entries"], schemas["claude/messages"], sdk_evidence)
    bridge = read(sdk / "bridge.mjs")
    details["bridgeCasesWithoutDirectEvidence"] = sorted(
        key for key, value in details["declared"].items()
        if value == "Unknown" and f'case"{key}"' in bridge
    )
    supplement(claude_rows, details, read(HERE / "claude-probe.json"), providers["claude"])
    manifest["claudeControls"] = details
    manifest["counts"] = {provider: dict(Counter(row["direction"] for row in rows))
                          for provider, rows in [("codex", codex_rows), ("claude", claude_rows)]}
    catalog = {
        "format": 1,
        "manifest": manifest,
        "methods": {k: sorted(rows, key=lambda m: m["name"])
                    for k, rows in [("codex", codex_rows), ("claude", claude_rows)]},
        "messages": wire,
        "schemas": schemas,
        "codexTypescript": ts,
    }
    return catalog, {
        HERE.parent / "codex/src/generated.rs": render(codex_version, codex_rows),
        HERE.parent / "claude/src/generated.rs": render(
            sdk_version, claude_rows, wire, choices(schemas["claude/messages"]["$defs"]["PermissionMode"])),
        HERE / "manifest.json": json.dumps(manifest, indent=2, sort_keys=True) + "\n",
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    root = (HERE / "../../../..").resolve()
    parser.add_argument("--map", type=Path, default=root / "capability-map")
    parser.add_argument("--sdk", type=Path, default=root / "claude-catalog-352/inputs/node_modules/@anthropic-ai/claude-agent-sdk")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--catalog", action="store_true", help="emit portable protocol JSON on stdout only")
    mode.add_argument("--check", action="store_true", help="compare all generated bytes without writing")
    args = parser.parse_args()
    catalog, outputs = generate(args.map, args.sdk)
    if args.catalog:
        print(json.dumps(catalog, sort_keys=True, separators=(",", ":")))
        raise SystemExit(0)
    for path, text in outputs.items():
        if args.check:
            check(path.read_bytes() == text.encode(), f"stale {path}")
        else:
            path.write_bytes(text.encode())
    print(catalog["manifest"]["counts"])
