//! Cases for the conformance runner. A case pairs arguments with the request
//! the TypeScript SDK sent for them and, optionally, a response with what the
//! SDK made of it. The generated crate's `conform` binary replays them.

use ferry_rt::Json;

use crate::emit::{Emitted, OpOutcome, Project};
use crate::error::Error;
use crate::facts::{At, Captured, Facts};
use crate::value::{Object, as_javascript, deep_equal, num, strings, text};

/// The request a case expects, when the captured body is text or absent.
fn expected_request(captured: &Captured) -> Option<Json> {
    let body = match captured.body_kind.as_str() {
        "none" => Json::Null,
        "text" => text(captured.body_text.as_deref()?),
        _ => return None,
    };
    Some(
        Object::new()
            .put("method", text(&captured.method))
            .put("url", text(&captured.url))
            .put("headers", captured.headers.clone())
            .put("body", body)
            .done(),
    )
}

fn value_expectation(value: Option<Json>) -> Object {
    Object::new()
        .put("kind", text("value"))
        .put_some("value", value)
}

/// Cases taken from the generator's own probes: every generated operation,
/// its fullest request and each error status.
pub fn replay(facts: &Facts, emitted: &Emitted<'_>) -> Vec<Json> {
    let mut cases = Vec::new();
    let mut headers = vec![Json::Array(vec![
        text("content-type"),
        text("application/json"),
    ])];
    headers.extend(
        facts
            .canned
            .response_headers
            .as_array()
            .unwrap_or(&[])
            .iter()
            .cloned(),
    );
    let headers = Json::Array(headers);
    let response = |status: u64, body: &str| {
        Object::new()
            .put("status", num(status))
            .put("headers", headers.clone())
            .put("body", text(body))
            .done()
    };
    for outcome in &emitted.ops {
        if outcome.request != "generated" {
            continue;
        }
        let probe = facts.observations.ops.get(&outcome.id);
        let result = facts.observations.results.get(&outcome.id);
        let Some(sample) = probe.and_then(|probe| probe.full.as_ref().or(probe.sample.as_ref()))
        else {
            continue;
        };
        let mut allow = vec!["zqjunk".to_owned()];
        let mut reply: Option<(Json, Json)> = None;
        if outcome.response == "generated"
            && let Some((body, value)) = result.and_then(|result| result.sample.as_ref())
            && let Some(project) = &outcome.project
        {
            let expect = match project {
                Project::Whole => value_expectation(value.clone()),
                Project::Member(name) => value_expectation(Some(
                    value
                        .as_ref()
                        .and_then(|value| value.get(name))
                        .cloned()
                        .unwrap_or(Json::Null),
                )),
                Project::Fields { names, ignore } => {
                    allow.extend(ignore.iter().cloned());
                    value_expectation(value.clone()).put("members", strings(names))
                }
            };
            reply = Some((response(200, body), expect.done()));
        }
        let (reply, expect) = reply.unzip();
        cases.push(
            Object::new()
                .put("name", text(&format!("replay {}", outcome.id)))
                .put("op", text(&outcome.id))
                .put("args", sample.args.clone())
                .put("allow", strings(&allow))
                .put_some("request", expected_request(&sample.request))
                .put_some("response", reply)
                .put_some("expect", expect)
                .done(),
        );
        let Some(result) = result.filter(|_| outcome.response == "generated") else {
            continue;
        };
        for row in &result.rows {
            if !facts.canned.error_statuses.contains(&row.status)
                || row.case == "error-text"
                || row.case == "ok"
                || row.shape.envelope_member().is_none()
            {
                continue;
            }
            let body = facts
                .canned
                .error_bodies
                .iter()
                .find(|(status, _)| *status == row.status)
                .map(|(_, body)| body);
            let class = row
                .lineage
                .first()
                .filter(|class| row.outcome == "throw" && !class.is_empty());
            cases.push(
                Object::new()
                    .put(
                        "name",
                        text(&format!("replay {} status {}", outcome.id, row.status)),
                    )
                    .put("op", text(&outcome.id))
                    .put("args", Json::Array(Vec::new()))
                    .put(
                        "response",
                        response(row.status, &body.map_or(String::new(), Json::to_text)),
                    )
                    .put(
                        "expect",
                        Object::new()
                            .put("kind", text("error"))
                            .put("status", num(row.status))
                            .put_some("body", body.cloned())
                            .put_some("class", class.map(|class| text(class)))
                            .done(),
                    )
                    .put("allow", Json::Array(Vec::new()))
                    .done(),
            );
        }
    }
    cases
}

/// A list of cases as the runner reads it, one case per line.
pub fn transcript(api: &str, cases: &[Json]) -> String {
    let lines: Vec<String> = cases.iter().map(Json::to_text).collect();
    format!(
        "{{\"api\":{},\"cases\":[\n{}\n]}}\n",
        text(api).to_text(),
        lines.join(",\n")
    )
}

fn fixture_error(name: &str, message: String) -> Error {
    Error::Fixture {
        name: name.to_owned(),
        message,
    }
}

/// What a case expects, from what the SDK did and how the generated result
/// relates to the SDK's.
fn expectation(name: &str, entry: &At<'_>, outcome: &OpOutcome) -> Result<Json, Error> {
    let got = entry.get("got")?;
    let kind = got.get("kind")?;
    match kind.str()? {
        "error" => return Ok(got.json.clone()),
        "stream" if outcome.response == "stream" => return Ok(got.json.clone()),
        "value" if outcome.response != "stream" => {}
        "stream" | "value" => {
            return Err(fixture_error(
                name,
                format!(
                    "the SDK result was recorded as a {} but the generated response is {}",
                    kind.str()?,
                    outcome.response
                ),
            ));
        }
        _ => return Err(kind.err("error, stream or value")),
    }
    let value = got.get("value")?.json;
    Ok(match outcome.project.as_ref().unwrap_or(&Project::Whole) {
        Project::Member(member) => {
            let held: Vec<&Json> = match value {
                Json::Object(members) => members.iter().map(|(_, held)| held).collect(),
                Json::Array(items) => items.iter().collect(),
                _ => {
                    return Err(fixture_error(
                        name,
                        format!("the SDK result is not an object, so it has no {member}"),
                    ));
                }
            };
            match value.get(member).filter(|inner| !inner.is_null()) {
                Some(inner) => value_expectation(Some(inner.clone())),
                None => {
                    // The SDK reports the failure inside its result; the
                    // generated function reports the same status as an error.
                    let response = entry.get("response")?;
                    let parsed = Json::parse(response.get("body")?.str()?.as_bytes())
                        .ok()
                        .map(|body| as_javascript(&body));
                    let carried = parsed
                        .as_ref()
                        .is_some_and(|body| held.iter().any(|held| deep_equal(held, body)));
                    if !carried {
                        return Err(fixture_error(
                            name,
                            format!(
                                "the SDK result has no {member} and does not carry the body"
                            ),
                        ));
                    }
                    Object::new()
                        .put("kind", text("error"))
                        .put("status", response.get("status")?.json.clone())
                        .put_some("body", parsed)
                }
            }
        }
        Project::Fields { names, .. } => {
            value_expectation(Some(value.clone())).put("members", strings(names))
        }
        Project::Whole => value_expectation(Some(value.clone())),
    }
    .done())
}

/// Cases from what the SDK did with hand-written scenarios, for the
/// operations whose request is generated.
pub fn fixtures(recorded: &Json, emitted: &Emitted<'_>) -> Result<Vec<Json>, Error> {
    let root = At::root(recorded, "recorded.json");
    let mut cases = Vec::new();
    for entry in root.get("fixtures")?.array()? {
        let op = entry.get("op")?.str()?;
        if !emitted
            .ops
            .iter()
            .any(|outcome| outcome.id == op && outcome.request == "generated")
        {
            continue;
        }
        let Some(outcome) = emitted.ops.iter().find(|outcome| outcome.id == op) else {
            continue;
        };
        let name = entry.get("name")?.str()?;
        cases.push(
            Object::new()
                .put("name", text(name))
                .put("op", text(op))
                .put("args", entry.get("args")?.json.clone())
                .put("allow", entry.get("allow")?.json.clone())
                .put("response", entry.get("response")?.json.clone())
                .put_some("request", entry.maybe("request").map(|at| at.json.clone()))
                .put("expect", expectation(name, &entry, outcome)?)
                .done(),
        );
    }
    Ok(cases)
}
