//! Turns the ledger beside a generated crate into `FINDINGS.md` and
//! `coverage.json`.
//!
//! Usage: `ferry-report <generated crate directory>`, or `ferry-report verify
//! <generated crate directory> <cases directory>` to run the conformance
//! binary first and write `verified.json`. The directory holds
//! `ledger.json`, written by the generator, and optionally `verified.json`,
//! written by `check`. Every public operation, input, type, member and
//! specification item gets one coverage row with a disposition; the findings
//! group what did not come across by cause. The same ledger gives the same
//! bytes: nothing here reads the clock or the environment.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::process::ExitCode;

use ferry_rt::Json;

mod verify;

fn s<'a>(value: &'a Json, key: &str) -> &'a str {
    value.get(key).and_then(Json::as_str).unwrap_or("")
}

fn list<'a>(value: &'a Json, key: &str) -> &'a [Json] {
    value.get(key).and_then(Json::as_array).unwrap_or(&[])
}

fn num(value: &Json, key: &str) -> u64 {
    match value.get(key) {
        Some(Json::Number(n)) => n.as_u64().unwrap_or(0),
        _ => 0,
    }
}

/// `file:line:col-endLine:endCol`, or nothing when the value has no range.
fn range(value: &Json) -> String {
    let file = s(value, "file");
    if file.is_empty() {
        return String::new();
    }
    let mut out = format!("{file}:{}", num(value, "line"));
    if value.get("endLine").is_some() {
        let _ = write!(
            out,
            ":{}-{}:{}",
            num(value, "col"),
            num(value, "endLine"),
            num(value, "endCol")
        );
    }
    out
}

/// A reason with probe values and long numbers replaced, so like reasons group.
fn normal(reason: &str) -> String {
    let mut out = String::new();
    let bytes: Vec<char> = reason.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 'z' && bytes.get(i + 1) == Some(&'q') {
            let mut j = i + 2;
            while j < bytes.len() && bytes[j].is_ascii_alphanumeric() {
                j += 1;
            }
            out.push('…');
            i = j;
        } else if bytes[i].is_ascii_digit() {
            let mut j = i;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j - i >= 5 {
                out.push('#');
            } else {
                out.extend(&bytes[i..j]);
            }
            i = j;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    if out.chars().count() > 220 {
        out = out.chars().take(220).collect::<String>() + "…";
    }
    out
}

fn row(pairs: &[(&str, Json)]) -> String {
    Json::Object(
        pairs
            .iter()
            .filter(|(_, value)| !value.is_null())
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect(),
    )
    .to_text()
}

fn text(value: &str) -> Json {
    if value.is_empty() {
        Json::Null
    } else {
        Json::String(value.to_owned())
    }
}

#[derive(Default, Clone)]
struct Checked {
    replay_request: Option<bool>,
    replay_response: Option<bool>,
    replay_errors: (usize, usize),
    fixture_request: Option<bool>,
    fixture_response: Option<bool>,
    fixtures: Vec<(String, bool)>,
}

fn merge(slot: &mut Option<bool>, ok: bool) {
    *slot = Some(slot.unwrap_or(true) && ok);
}

fn checked(verified: Option<&Json>) -> BTreeMap<String, Checked> {
    let mut out: BTreeMap<String, Checked> = BTreeMap::new();
    for case in verified.map(|v| list(v, "cases")).unwrap_or(&[]) {
        let entry = out.entry(s(case, "op").to_owned()).or_default();
        let request = s(case, "request");
        let response = s(case, "response");
        let clean = list(case, "failures").is_empty();
        let fixture = s(case, "tier") == "fixture";
        if fixture {
            entry.fixtures.push((s(case, "name").to_owned(), clean));
        }
        if request != "absent" {
            let ok = clean && matches!(request, "bytes" | "semantic" | "refused");
            merge(
                if fixture {
                    &mut entry.fixture_request
                } else {
                    &mut entry.replay_request
                },
                ok,
            );
        }
        if response != "absent" {
            let ok = response == "ok";
            if fixture {
                merge(&mut entry.fixture_response, ok);
            } else if s(case, "name").contains(" status ") {
                entry.replay_errors.1 += 1;
                entry.replay_errors.0 += usize::from(ok);
            } else {
                merge(&mut entry.replay_response, ok);
            }
        }
    }
    out
}

fn tier(fixture: Option<bool>, replay: Option<bool>) -> &'static str {
    match (fixture, replay) {
        (Some(false), _) | (_, Some(false)) => "failed",
        (Some(true), _) => "fixture",
        (_, Some(true)) => "replay",
        _ => "none",
    }
}

/// Counts by kind, then by disposition, then by how the item was checked.
#[derive(Default)]
struct Tally(BTreeMap<String, BTreeMap<String, BTreeMap<String, usize>>>);

impl Tally {
    fn add(&mut self, kind: &str, disposition: &str, check: &str) {
        *self
            .0
            .entry(kind.to_owned())
            .or_default()
            .entry(disposition.to_owned())
            .or_default()
            .entry(check.to_owned())
            .or_default() += 1;
    }

    fn count(&self, kind: &str, disposition: &str) -> usize {
        self.0
            .get(kind)
            .and_then(|by| by.get(disposition))
            .map_or(0, |by| by.values().sum())
    }

    fn checked(&self, kind: &str, check: &str) -> usize {
        self.0
            .get(kind)
            .and_then(|by| by.get("generated"))
            .and_then(|by| by.get(check))
            .copied()
            .unwrap_or(0)
    }
}

/// Reasons with how often each occurs and the first few places it does.
#[derive(Default)]
struct Groups(BTreeMap<String, (usize, Vec<String>)>);

impl Groups {
    fn add(&mut self, reason: &str, place: String) {
        let entry = self.0.entry(normal(reason)).or_default();
        entry.0 += 1;
        if entry.1.len() < 2 {
            entry.1.push(place);
        }
    }

    fn total(&self) -> usize {
        self.0.values().map(|group| group.0).sum()
    }

    /// The most frequent causes first, each with up to two places. Past
    /// `limit` causes the rest are counted, since every row is in
    /// `coverage.json`.
    fn write(&self, out: &mut String, limit: usize) {
        let mut ordered: Vec<_> = self.0.iter().collect();
        ordered.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(b.0)));
        for (reason, (count, places)) in ordered.iter().take(limit) {
            let _ = writeln!(out, "- **{count}×** {reason}");
            for place in places.iter().take(if *count == 1 { 1 } else { 2 }) {
                let _ = writeln!(out, "  - {place}");
            }
        }
        if ordered.len() > limit {
            let rest: usize = ordered[limit..].iter().map(|group| group.1.0).sum();
            let _ = writeln!(
                out,
                "- … {} more distinct causes ({rest} occurrences) in `coverage.json`",
                ordered.len() - limit
            );
        }
        if self.0.is_empty() {
            out.push_str("None.\n");
        }
    }
}

fn closure<'a>(
    roots: impl Iterator<Item = &'a str>,
    items: &BTreeMap<&'a str, &'a Json>,
    seen: &mut BTreeSet<&'a str>,
) {
    let mut stack: Vec<&str> = roots.collect();
    while let Some(key) = stack.pop() {
        if !seen.insert(key) {
            continue;
        }
        if let Some(item) = items.get(key) {
            stack.extend(list(item, "refs").iter().filter_map(Json::as_str));
        }
    }
}

fn report(ledger: &Json, verified: Option<&Json>) -> (String, String) {
    let api = s(ledger, "api");
    let checks = checked(verified);
    let mut rows: Vec<String> = Vec::new();
    let mut tally = Tally::default();
    let mut md = String::new();

    let items: BTreeMap<&str, &Json> = list(ledger, "items")
        .iter()
        .map(|item| (s(item, "key"), item))
        .collect();
    let operations = list(ledger, "operations");
    let notes = list(ledger, "typeNotes");
    let commands = ledger.get("commands").cloned().unwrap_or(Json::Null);

    // What generated operations reach, to tell which types only a gap uses.
    let mut reached: BTreeSet<&str> = BTreeSet::new();
    for op in operations
        .iter()
        .filter(|op| s(op, "request") == "generated")
    {
        closure(
            list(op, "roots").iter().filter_map(Json::as_str),
            &items,
            &mut reached,
        );
    }

    // ---- operations ----------------------------------------------------------
    let mut request_gaps: BTreeMap<String, Vec<&Json>> = BTreeMap::new();
    let mut response_gaps = Groups::default();
    let mut inputs = BTreeMap::<String, Groups>::new();
    let mut behaviour = Groups::default();
    for op in operations {
        let id = s(op, "id");
        let check = checks.get(id).cloned().unwrap_or_default();
        let spec = op.get("spec").map_or("", |spec| s(spec, "pointer"));
        let request = s(op, "request");
        let request_check = if request == "generated" {
            tier(check.fixture_request, check.replay_request)
        } else {
            "none"
        };
        tally.add("operation request", request, request_check);
        rows.push(row(&[
            ("kind", text("operation.request")),
            ("id", text(id)),
            ("disposition", text(request)),
            ("why", text(s(op, "requestWhy"))),
            ("checked", text(request_check)),
            ("rust", text(s(op, "rust"))),
            ("endpoint", text(s(op, "endpoint"))),
            ("sdk", text(&range(op))),
            ("spec", text(spec)),
        ]));
        if request != "generated" {
            request_gaps
                .entry(normal(s(op, "requestWhy")))
                .or_default()
                .push(op);
        }
        let response = s(op, "response");
        let response_kind = match response {
            "generated" | "stream" | "raw" => "generated",
            "none" => "blocked",
            _ => "gap",
        };
        let response_check = if response_kind == "generated" {
            tier(check.fixture_response, check.replay_response)
        } else {
            "none"
        };
        tally.add("operation response", response_kind, response_check);
        rows.push(row(&[
            ("kind", text("operation.response")),
            ("id", text(id)),
            ("disposition", text(response_kind)),
            ("form", text(response)),
            ("why", text(s(op, "responseWhy"))),
            ("checked", text(response_check)),
            (
                "errorStatusesReplayed",
                if check.replay_errors.1 > 0 {
                    text(&format!(
                        "{}/{}",
                        check.replay_errors.0, check.replay_errors.1
                    ))
                } else {
                    Json::Null
                },
            ),
        ]));
        if response_kind == "gap" {
            response_gaps.add(s(op, "responseWhy"), format!("`{id}` at `{}`", range(op)));
        }
        for input in list(op, "inputs") {
            let disposition = s(input, "disposition");
            tally.add("input", disposition, "-");
            rows.push(row(&[
                ("kind", text("input")),
                ("id", text(&format!("{id}/{}", s(input, "name")))),
                ("disposition", text(disposition)),
                ("why", text(s(input, "why"))),
                (
                    "placements",
                    Json::Array(list(input, "placements").to_vec()),
                ),
            ]));
            if disposition != "generated" {
                inputs.entry(disposition.to_owned()).or_default().add(
                    &format!(
                        "`{}`: {}",
                        s(input, "name").split('.').next_back().unwrap_or(""),
                        s(input, "why")
                    ),
                    format!("`{id}` input `{}`", s(input, "name")),
                );
            }
        }
        for note in list(op, "notes").iter().filter_map(Json::as_str) {
            behaviour.add(note, format!("`{id}`"));
        }
        for alias in list(op, "aliases").iter().filter_map(Json::as_str) {
            rows.push(row(&[
                ("kind", text("operation.alias")),
                ("id", text(alias)),
                ("disposition", text("merged")),
                ("why", text(&format!("another path to {id}"))),
            ]));
        }
    }

    // ---- types -----------------------------------------------------------------
    let mut untyped: BTreeSet<(String, String)> = BTreeSet::new();
    let mut note_groups = BTreeMap::<String, Groups>::new();
    for note in notes {
        let kind = s(note, "kind");
        if kind == "opaque" {
            untyped.insert((s(note, "def").to_owned(), s(note, "field").to_owned()));
        }
        note_groups.entry(kind.to_owned()).or_default().add(
            s(note, "why"),
            format!("`{}` at `{}`", s(note, "owner"), range(note)),
        );
        if kind == "excluded" {
            tally.add("member", "excluded", "-");
            rows.push(row(&[
                ("kind", text("member")),
                (
                    "id",
                    text(&format!("{}#{}", s(note, "def"), s(note, "field"))),
                ),
                ("disposition", text("excluded")),
                ("why", text(s(note, "why"))),
                ("sdk", text(&range(note))),
            ]));
        }
    }
    for def in list(ledger, "defs") {
        let state = s(def, "state");
        let (disposition, why) = match state {
            "item" => ("generated", ""),
            "inlined" => ("generated", "an alias, written out where it is used"),
            "opaque" => (
                "untyped",
                "a class instance, carried as raw JSON where it is used",
            ),
            "class" => (
                "excluded",
                "a class of the SDK's own machinery: resources become modules, errors become error classes by name, pages and streams become the generated result forms",
            ),
            _ => (
                "excluded",
                "not reachable from a public operation or an exported type",
            ),
        };
        tally.add("type", disposition, "-");
        rows.push(row(&[
            ("kind", text("type")),
            ("id", text(s(def, "id"))),
            ("disposition", text(disposition)),
            ("why", text(why)),
            ("sdk", text(&range(def))),
        ]));
    }
    for item in list(ledger, "items") {
        for member in list(item, "members") {
            let raw = untyped
                .contains(&(s(member, "def").to_owned(), s(member, "name").to_owned()))
                || untyped.contains(&(s(item, "def").to_owned(), s(member, "name").to_owned()));
            let disposition = if raw { "untyped" } else { "generated" };
            tally.add(
                if s(member, "kind") == "field"
                    || s(member, "kind") == "literal"
                    || s(member, "kind") == "flag"
                {
                    "member"
                } else {
                    "variant"
                },
                disposition,
                "-",
            );
            rows.push(row(&[
                ("kind", text(s(member, "kind"))),
                (
                    "id",
                    text(&format!("{}#{}", s(item, "key"), s(member, "name"))),
                ),
                ("disposition", text(disposition)),
                (
                    "rust",
                    text(&format!("{}::{}", s(item, "rust"), s(member, "rust"))),
                ),
            ]));
        }
    }
    let mut value_exports: BTreeSet<&str> = BTreeSet::new();
    for export in list(ledger, "exports") {
        if matches!(s(export, "kind"), "type" | "interface" | "enum")
            || !value_exports.insert(s(export, "name"))
        {
            continue;
        }
        tally.add("export of a value", "excluded", "-");
        rows.push(row(&[
            ("kind", text("export")),
            ("id", text(s(export, "name"))),
            ("disposition", text("excluded")),
            ("why", text(&format!("a {} export: operations are reached through the client, and helpers are not generated", s(export, "kind")))),
            ("sdk", text(&range(export))),
        ]));
    }
    for entry in list(ledger, "config") {
        tally.add("client option", s(entry, "disposition"), "-");
        rows.push(row(&[
            ("kind", text("config")),
            ("id", text(s(entry, "name"))),
            ("disposition", text(s(entry, "disposition"))),
            ("why", text(s(entry, "why"))),
            ("rust", text(s(entry, "rust"))),
        ]));
    }
    for header in list(ledger, "excludedHeaders") {
        rows.push(row(&[
            ("kind", text("header")),
            ("id", text(s(header, "name"))),
            ("disposition", text("excluded")),
            ("why", text(s(header, "why"))),
        ]));
    }

    // ---- specification -----------------------------------------------------------
    let mut spec_only: Vec<&Json> = Vec::new();
    for op in list(ledger, "specOperations") {
        let matched = !list(op, "sdk").is_empty();
        tally.add(
            "specification operation",
            if matched { "matched" } else { "gap" },
            "-",
        );
        rows.push(row(&[
            ("kind", text("spec.operation")),
            ("id", text(s(op, "id"))),
            ("disposition", text(if matched { "matched" } else { "gap" })),
            (
                "why",
                text(if matched {
                    ""
                } else {
                    "no SDK method sends this request"
                }),
            ),
            ("spec", text(s(op, "pointer"))),
            ("sdkOperations", Json::Array(list(op, "sdk").to_vec())),
        ]));
        if !matched {
            spec_only.push(op);
        }
    }
    for item in list(ledger, "specItems") {
        let Some([Json::String(kind), Json::String(pointer), matched]) = item.as_array() else {
            continue;
        };
        let matched = matches!(matched, Json::Number(n) if n.as_u64() == Some(1));
        if kind == "operation" {
            continue;
        }
        tally.add(
            &format!("specification {kind}"),
            if matched { "matched" } else { "gap" },
            "-",
        );
        rows.push(row(&[
            ("kind", text(&format!("spec.{kind}"))),
            ("id", text(pointer)),
            ("disposition", text(if matched { "matched" } else { "gap" })),
            (
                "why",
                text(if matched {
                    ""
                } else {
                    "no SDK declaration was matched with it"
                }),
            ),
        ]));
    }
    let mut disagreements = BTreeMap::<String, Groups>::new();
    for d in list(ledger, "disagreements") {
        let place = format!(
            "{}{}{} ↔ `{}`",
            s(d, "def"),
            if s(d, "field").is_empty() { "" } else { "#" },
            if s(d, "field").is_empty() {
                s(d, "op")
            } else {
                s(d, "field")
            },
            s(d, "spec")
        );
        disagreements
            .entry(s(d, "kind").to_owned())
            .or_default()
            .add(s(d, "detail"), place.clone());
        rows.push(row(&[
            ("kind", text("disagreement")),
            ("id", text(&place)),
            ("disposition", text(s(d, "kind"))),
            ("why", text(s(d, "detail"))),
        ]));
    }

    // ---- findings --------------------------------------------------------------
    let request_gaps_total: usize = request_gaps.values().map(Vec::len).sum();
    let spec_kinds: Vec<&String> = tally
        .0
        .keys()
        .filter(|kind| kind.starts_with("specification ") && *kind != "specification operation")
        .collect();
    let spec_gap: usize = spec_kinds.iter().map(|kind| tally.count(kind, "gap")).sum();
    let spec_all: usize = spec_gap
        + spec_kinds
            .iter()
            .map(|kind| tally.count(kind, "matched"))
            .sum::<usize>();
    let refused = inputs.get("refused");
    let untyped = tally.count("member", "untyped") + tally.count("type", "untyped");
    let by_fixture = tally.checked("operation request", "fixture");
    let by_replay = tally.checked("operation request", "replay");
    let failed = tally.checked("operation request", "failed")
        + tally.checked("operation response", "failed");
    let complete = request_gaps_total == 0
        && tally.count("operation response", "gap") == 0
        && refused.is_none()
        && untyped == 0
        && spec_gap == 0
        && tally.count("specification operation", "gap") == 0
        && by_replay == 0
        && failed == 0
        && verified.is_some();
    let _ = writeln!(md, "# {api}: what came across\n");
    md.push_str("Generated by `ferry-report` from `ledger.json`. Every row behind these counts is in `coverage.json`.\n\n");
    for line in list(ledger, "provenance").iter().filter_map(Json::as_str) {
        let _ = writeln!(md, "- {line}");
    }
    let _ = writeln!(
        md,
        "\n**Coverage is {}.**\n",
        if complete { "complete" } else { "partial" }
    );
    let _ = writeln!(
        md,
        "- **Operations.** {} of {} SDK operations have a generated request and {} a generated response. {request_gaps_total} have no request, from {} distinct causes.",
        tally.count("operation request", "generated"),
        operations.len(),
        tally.count("operation response", "generated"),
        request_gaps.len()
    );
    let shared: Vec<usize> = refused
        .map(|groups| {
            groups
                .0
                .values()
                .map(|group| group.0)
                .filter(|count| count * 2 >= operations.len())
                .collect()
        })
        .unwrap_or_default();
    let _ = writeln!(
        md,
        "- **Inputs.** {} are generated. {} distinct inputs are refused when set, {} occurrences in all; {} of them sit on at least half of all operations and make up {} of those occurrences.",
        tally.count("input", "generated"),
        refused.map_or(0, |groups| groups.0.len()),
        refused.map_or(0, Groups::total),
        shared.len(),
        shared.iter().sum::<usize>()
    );
    let _ = writeln!(
        md,
        "- **Types.** {} members and {} variants are generated; {untyped} are carried as raw JSON.",
        tally.count("member", "generated"),
        tally.count("variant", "generated")
    );
    let _ = writeln!(
        md,
        "- **Specification.** {} of {} operations are sent by no SDK method; {spec_gap} of {spec_all} other items were matched with no SDK declaration.",
        tally.count("specification operation", "gap"),
        tally.count("specification operation", "gap")
            + tally.count("specification operation", "matched")
    );
    let _ = writeln!(
        md,
        "- **Verification.** {by_fixture} generated operations are checked by an independent fixture and {by_replay} by replay only; {failed} checks fail.{}\n",
        if verified.is_none() {
            " No verification results were found beside the ledger."
        } else {
            ""
        }
    );
    md.push_str("## Counts\n\n| Kind | Disposition | Count | Checked by fixture | Checked by replay only | Check failed |\n|---|---|---:|---:|---:|---:|\n");
    for (kind, by) in &tally.0 {
        for (disposition, checksum) in by {
            let total: usize = checksum.values().sum();
            let get = |key: &str| checksum.get(key).copied().unwrap_or(0);
            let dash = checksum.contains_key("-");
            let cell = |n: usize| {
                if dash {
                    "–".to_owned()
                } else {
                    n.to_string()
                }
            };
            let _ = writeln!(
                md,
                "| {kind} | {disposition} | {total} | {} | {} | {} |",
                cell(get("fixture")),
                cell(get("replay")),
                cell(get("failed"))
            );
        }
    }
    md.push_str("\nA fixture is a hand-written scenario run through the TypeScript SDK and through the generated crate. Replay runs the generator's own probes of the SDK through the generated crate: it catches a generator that contradicts its observations, not a wrong observation.\n");

    let _ = writeln!(
        md,
        "\n## Operations with no generated request ({})\n",
        request_gaps.values().map(Vec::len).sum::<usize>()
    );
    if request_gaps.is_empty() {
        md.push_str("None.\n");
    }
    for (cause, ops) in &request_gaps {
        let _ = writeln!(md, "### {cause}\n");
        let mut only: BTreeSet<&str> = BTreeSet::new();
        closure(
            ops.iter()
                .flat_map(|op| list(op, "roots").iter().filter_map(Json::as_str)),
            &items,
            &mut only,
        );
        let defs: BTreeSet<&str> = only
            .iter()
            .filter_map(|key| items.get(key))
            .map(|item| s(item, "def"))
            .collect();
        let ids: BTreeSet<&str> = ops.iter().map(|op| s(op, "id")).collect();
        let roots: Vec<&Json> = notes
            .iter()
            .filter(|note| s(note, "kind") == "opaque")
            .filter(|note| {
                ids.contains(s(note, "op"))
                    || (!s(note, "def").is_empty() && defs.contains(s(note, "def")))
            })
            .filter(|note| {
                ops.iter()
                    .any(|op| s(op, "requestWhy").contains(s(note, "why")))
            })
            .collect();
        for note in &roots {
            let _ = writeln!(
                md,
                "- Root: {} in `{}` at `{}`",
                s(note, "why"),
                s(note, "owner"),
                range(note)
            );
        }
        let blocked: Vec<&str> = only
            .iter()
            .filter(|key| !reached.contains(**key))
            .filter_map(|key| items.get(key))
            .map(|item| s(item, "rust"))
            .collect();
        if !blocked.is_empty() {
            let shown: Vec<String> = blocked
                .iter()
                .take(8)
                .map(|path| format!("`{path}`"))
                .collect();
            let _ = writeln!(
                md,
                "- Blocked with these operations: {} generated types no generated operation uses: {}{}",
                blocked.len(),
                shown.join(", "),
                if blocked.len() > 8 { ", …" } else { "" }
            );
        }
        for op in ops {
            let id = s(op, "id");
            let spec = op.get("spec").filter(|spec| !spec.is_null());
            let _ = writeln!(md, "- `{id}` (`{}`) at `{}`", s(op, "symbol"), range(op));
            let endpoint = s(op, "endpoint");
            if !endpoint.is_empty() {
                let _ = writeln!(md, "  - Endpoint: `{endpoint}`");
            } else if !list(op, "literals").is_empty() {
                let found: Vec<&str> = list(op, "literals")
                    .iter()
                    .filter_map(Json::as_str)
                    .collect();
                let _ = writeln!(
                    md,
                    "  - No request was observed. Path text in the method body: `{}`",
                    found.join("`, `")
                );
            }
            match spec {
                Some(spec) => {
                    let _ = writeln!(
                        md,
                        "  - Specification: `{}` at `{}`",
                        s(spec, "id"),
                        s(spec, "pointer")
                    );
                }
                None if !list(op, "specByPathText").is_empty() => {
                    for guess in list(op, "specByPathText") {
                        let _ = writeln!(
                            md,
                            "  - Specification, by the path text: `{}` at `{}`",
                            s(guess, "id"),
                            s(guess, "pointer")
                        );
                    }
                }
                None if !s(op, "specWhy").is_empty() => {
                    let _ = writeln!(md, "  - Specification: {}", s(op, "specWhy"));
                }
                None => {}
            }
            let references: Vec<&str> = list(op, "references")
                .iter()
                .filter_map(Json::as_str)
                .take(5)
                .collect();
            if !references.is_empty() {
                let _ = writeln!(md, "  - Implementation: `{}`", references.join("`, `"));
            }
            let _ = writeln!(
                md,
                "  - Reproduce: `{}`",
                s(&commands, "reproduce").replace("<operation id>", &format!("'{id}'"))
            );
        }
        let _ = writeln!(
            md,
            "- Recheck: `{}` then `{}`\n",
            s(&commands, "regenerate"),
            s(&commands, "report")
        );
    }

    md.push_str("\n## Operations with a request but no generated response\n\n");
    response_gaps.write(&mut md, 40);
    for (disposition, title) in [
        ("refused", "Inputs the generated builder refuses when set"),
        ("excluded", "Inputs that cannot be set"),
        ("no-effect", "Inputs with no observed effect on the request"),
    ] {
        match inputs.get(disposition) {
            Some(groups) => {
                let _ = writeln!(
                    md,
                    "\n## {title} ({} distinct, {} occurrences)\n",
                    groups.0.len(),
                    groups.total()
                );
                groups.write(&mut md, 40);
            }
            None => {
                let _ = writeln!(md, "\n## {title}\n\nNone.");
            }
        }
    }
    for (kind, title) in [
        ("opaque", "Types carried as raw JSON"),
        ("widened", "Types made wider than the SDK declares"),
        ("excluded", "Members left out"),
    ] {
        let _ = writeln!(md, "\n## {title}\n");
        match note_groups.get(kind) {
            Some(groups) => groups.write(&mut md, 40),
            None => md.push_str("None.\n"),
        }
    }

    md.push_str("\n## SDK behaviour not carried across\n\n");
    let _ = writeln!(
        md,
        "- Success: the SDK treats {} as success; so does the generated code.",
        s(ledger, "successRule")
    );
    let retried: Vec<String> = list(ledger, "retried").iter().map(Json::to_text).collect();
    let _ = writeln!(
        md,
        "- Retries: the SDK sends the request again after {}. The generated code never retries; the statuses are in `meta::RETRIED_STATUSES`.",
        if retried.is_empty() {
            "no observed status".to_owned()
        } else {
            retried.join(", ")
        }
    );
    let classes: Vec<String> = list(ledger, "errorClasses")
        .iter()
        .map(|c| format!("{} {}", num(c, "status"), s(c, "class")))
        .collect();
    let _ = writeln!(
        md,
        "- Error classes: {}. They are names on `ApiError`, not Rust types; the error body is kept as bytes and as JSON.",
        if classes.is_empty() {
            "the SDK does not throw for an error status".to_owned()
        } else {
            classes.join(", ")
        }
    );
    for header in list(ledger, "excludedHeaders") {
        let _ = writeln!(
            md,
            "- Header `{}` is not sent: {}.",
            s(header, "name"),
            s(header, "why")
        );
    }
    for entry in list(ledger, "config")
        .iter()
        .filter(|c| s(c, "disposition") != "generated")
    {
        let _ = writeln!(
            md,
            "- Client option `{}` ({}): {}",
            s(entry, "name"),
            s(entry, "disposition"),
            normal(s(entry, "why"))
        );
    }
    if let Some(client) = ledger.get("client") {
        let variables: Vec<&str> = list(client, "environment")
            .iter()
            .filter_map(Json::as_str)
            .collect();
        if !variables.is_empty() {
            let _ = writeln!(
                md,
                "- The SDK reads these environment variables; the generated code reads none: `{}`.",
                variables.join("`, `")
            );
        }
    }
    md.push('\n');
    behaviour.write(&mut md, 40);

    md.push_str("\n## Where the SDK and the specification disagree\n");
    if disagreements.is_empty() {
        md.push_str("\nNone recorded.\n");
    }
    for (kind, groups) in &disagreements {
        let total: usize = groups.0.values().map(|g| g.0).sum();
        let _ = writeln!(md, "\n### {kind} ({total})\n");
        let mut limited = Groups::default();
        let mut ordered: Vec<_> = groups.0.iter().collect();
        ordered.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(b.0)));
        for (reason, group) in ordered.into_iter().take(12) {
            limited.0.insert(
                reason.clone(),
                (group.0, group.1.iter().take(2).cloned().collect()),
            );
        }
        limited.write(&mut md, 12);
        if groups.0.len() > 12 {
            let _ = writeln!(
                md,
                "- … {} more distinct cases in `coverage.json`",
                groups.0.len() - 12
            );
        }
    }

    let _ = writeln!(
        md,
        "\n## Specification operations no SDK method sends ({})\n",
        spec_only.len()
    );
    for op in &spec_only {
        let _ = writeln!(md, "- `{}` at `{}`", s(op, "id"), s(op, "pointer"));
    }
    if spec_only.is_empty() {
        md.push_str("None.\n");
    }
    let diagnostics = list(ledger, "diagnostics");
    let _ = writeln!(
        md,
        "\n## Compiler diagnostics on the SDK source ({})\n",
        diagnostics.len()
    );
    for d in diagnostics.iter().take(40) {
        let _ = writeln!(
            md,
            "- `{}:{}` TS{}: {}",
            s(d, "file"),
            num(d, "line"),
            num(d, "code"),
            normal(s(d, "message"))
        );
    }
    if diagnostics.is_empty() {
        md.push_str("None.\n");
    }

    let coverage = format!(
        "{{\"api\":{},\"rows\":[\n{}\n]}}\n",
        Json::String(api.to_owned()).to_text(),
        rows.join(",\n")
    );
    (md, coverage)
}

fn read(path: &std::path::Path) -> Result<Json, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Json::parse(&bytes).map_err(|error| format!("{}: {error}", path.display()))
}

fn findings(dir: &std::path::Path) -> Result<(), String> {
    let ledger = read(&dir.join("ledger.json"))?;
    let verified_path = dir.join("verified.json");
    let verified = if verified_path.exists() {
        Some(read(&verified_path)?)
    } else {
        None
    };
    let (findings, coverage) = report(&ledger, verified.as_ref());
    for (name, body) in [("FINDINGS.md", findings), ("coverage.json", coverage)] {
        std::fs::write(dir.join(name), body).map_err(|error| format!("{name}: {error}"))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["verify", krate, cases] => {
            verify::verify(std::path::Path::new(krate), std::path::Path::new(cases)).map(|tiers| {
                let mut clean = true;
                let parts: Vec<String> = tiers
                    .iter()
                    .map(|tier| {
                        clean &= tier.passed == tier.run;
                        format!("{} {}/{} cases pass", tier.name, tier.passed, tier.run)
                    })
                    .collect();
                println!("{}", parts.join("; "));
                clean
            })
        }
        [dir] if *dir != "verify" => findings(std::path::Path::new(dir)).map(|()| true),
        _ => {
            eprintln!(
                "usage: ferry-report <generated crate directory>\n       ferry-report verify <generated crate directory> <cases directory>"
            );
            return ExitCode::from(2);
        }
    };
    match outcome {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("ferry-report: {error}");
            ExitCode::from(2)
        }
    }
}
