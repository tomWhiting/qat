// Replays recorded cases through the generated code and compares what it
// builds and decodes with what the TypeScript SDK sent and returned.
//
// Usage: `conform <transcript.json>`. One JSON line is printed per case and
// the exit status is 1 when any case fails. A case names an operation, its
// arguments, the request the SDK sent, optionally a response, and what the
// SDK made of it.

use std::process::ExitCode;

use sdk::rt::{Error, Headers, Json, Note, bytes_body};

fn text<'a>(value: &'a Json, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Json::as_str)
}

fn pairs(value: Option<&Json>) -> Headers {
    let mut out = Vec::new();
    for pair in value.and_then(Json::as_array).unwrap_or(&[]) {
        if let Some([Json::String(name), Json::String(value)]) = pair.as_array() {
            out.push((name.clone(), value.clone()));
        }
    }
    out
}

/// Equality of JSON values without regard to member order or number spelling.
fn same(a: &Json, b: &Json) -> bool {
    match (a, b) {
        (Json::Number(x), Json::Number(y)) => x.as_str() == y.as_str() || x.as_f64() == y.as_f64(),
        (Json::Array(x), Json::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y))
        }
        (Json::Object(x), Json::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(key, value)| b.get(key).is_some_and(|other| same(value, other)))
        }
        _ => a == b,
    }
}

/// Equality on the listed members only, or on everything when none are listed.
fn same_on(actual: &Json, expected: &Json, members: &[Json]) -> bool {
    if members.is_empty() {
        return same(actual, expected);
    }
    members.iter().filter_map(Json::as_str).all(|name| {
        match (actual.get(name), expected.get(name)) {
            (Some(a), Some(b)) => same(a, b),
            (None, None) => true,
            _ => false,
        }
    })
}

fn check_notes(notes: &[Note], allow: &[Json], side: &str, failures: &mut Vec<String>) {
    for note in notes {
        let last = note.pointer.rsplit('/').next().unwrap_or("");
        let allowed = allow
            .iter()
            .filter_map(Json::as_str)
            .any(|name| name == last || name == note.detail);
        if !allowed {
            failures.push(format!(
                "{side}: the generated types do not declare {:?} at {}",
                note.detail, note.pointer
            ));
        }
    }
}

fn describe(error: &Error) -> String {
    match error {
        Error::Api(api) => format!("API error {} {:?}", api.status, api.class),
        Error::Decode(decode) => format!("decode error: {decode}"),
        other => other.to_string(),
    }
}

struct Outcome {
    request: &'static str,
    response: &'static str,
    failures: Vec<String>,
}

fn run(case: &Json, config: &sdk::client::Config) -> Outcome {
    let mut out = Outcome {
        request: "absent",
        response: "absent",
        failures: Vec::new(),
    };
    let op = text(case, "op").unwrap_or("");
    let args = case.get("args").and_then(Json::as_array).unwrap_or(&[]);
    let allow = case.get("allow").and_then(Json::as_array).unwrap_or(&[]);
    let refused = case.get("refused").and_then(Json::as_bool).unwrap_or(false);

    if let Some(expected) = case.get("request") {
        match sdk::dispatch::request(op, config, args) {
            None => out.request = "not-generated",
            Some(Err(error)) if refused => {
                out.request = "refused";
                let _ = error;
            }
            Some(Err(error)) => {
                out.request = "fail";
                out.failures.push(format!("request: {}", describe(&error)));
            }
            Some(Ok(_)) if refused => {
                out.request = "fail";
                out.failures
                    .push("request: built although the case expects a refusal".to_owned());
            }
            Some(Ok((request, notes))) => {
                out.request = "bytes";
                check_notes(&notes, allow, "arguments", &mut out.failures);
                if Some(request.method.as_str()) != text(expected, "method") {
                    out.failures
                        .push(format!("request: method {}", request.method));
                }
                if Some(request.url.as_str()) != text(expected, "url") {
                    out.failures.push(format!("request: url {}", request.url));
                }
                let mut wanted: Headers = pairs(expected.get("headers"))
                    .into_iter()
                    .filter(|(name, _)| {
                        !sdk::meta::EXCLUDED_HEADERS
                            .iter()
                            .any(|skip| skip.eq_ignore_ascii_case(name))
                    })
                    .collect();
                wanted.sort();
                let mut sent = request.headers.clone();
                sent.sort();
                if sent != wanted {
                    out.failures
                        .push(format!("request: headers {sent:?} instead of {wanted:?}"));
                }
                match (request.body.as_deref(), text(expected, "body")) {
                    (None, None) => {}
                    (Some(sent), Some(wanted)) if sent == wanted.as_bytes() => {}
                    (Some(sent), Some(wanted)) => {
                        match (Json::parse(sent), Json::parse(wanted.as_bytes())) {
                            (Ok(a), Ok(b)) if same(&a, &b) => out.request = "semantic",
                            _ => out.failures.push(format!(
                                "request: body {} instead of {wanted}",
                                String::from_utf8_lossy(sent)
                            )),
                        }
                    }
                    (sent, wanted) => out.failures.push(format!(
                        "request: body present {} instead of {}",
                        sent.is_some(),
                        wanted.is_some()
                    )),
                }
                if !out.failures.is_empty() {
                    out.request = "fail";
                }
            }
        }
    }

    let (Some(response), Some(expect)) = (case.get("response"), case.get("expect")) else {
        return out;
    };
    let before = out.failures.len();
    let status = response
        .get("status")
        .and_then(|s| match s {
            Json::Number(n) => n.as_u64(),
            _ => None,
        })
        .and_then(|s| u16::try_from(s).ok())
        .unwrap_or(0);
    let headers = pairs(response.get("headers"));
    let body = text(response, "body").unwrap_or("").as_bytes().to_vec();
    let kind = text(expect, "kind").unwrap_or("");
    let members = expect
        .get("members")
        .and_then(Json::as_array)
        .unwrap_or(&[]);
    out.response = "ok";
    if kind == "stream" {
        match sdk::dispatch::stream(op, status, headers, bytes_body(body)) {
            None => out.response = "not-generated",
            Some(Err(error)) => out.failures.push(format!("stream: {}", describe(&error))),
            Some(Ok((items, notes))) => {
                check_notes(&notes, allow, "stream", &mut out.failures);
                let wanted = expect.get("items").and_then(Json::as_array).unwrap_or(&[]);
                let fails = expect.get("error").and_then(Json::as_bool).unwrap_or(false);
                let yielded: Vec<&Json> = items.iter().filter_map(|i| i.as_ref().ok()).collect();
                let failed = items.last().is_some_and(Result::is_err);
                if yielded.len() != wanted.len()
                    || !yielded.iter().zip(wanted).all(|(a, b)| same(a, b))
                {
                    out.failures.push(format!(
                        "stream: {} items instead of {}, or items differ",
                        yielded.len(),
                        wanted.len()
                    ));
                }
                if failed != fails {
                    let why = match items.last() {
                        Some(Err(error)) => describe(error),
                        _ => "no error".to_owned(),
                    };
                    out.failures.push(format!(
                        "stream: ended with an error: {failed}, expected {fails} ({why})"
                    ));
                }
            }
        }
    } else {
        match sdk::dispatch::response(op, status, &headers, &body) {
            None => out.response = "not-generated",
            Some(Ok((value, notes))) => {
                check_notes(&notes, allow, "result", &mut out.failures);
                match expect.get("value") {
                    Some(wanted) if kind == "value" => {
                        if !same_on(&value, wanted, members) {
                            out.failures.push(format!(
                                "result: {} instead of {}",
                                value.to_text(),
                                wanted.to_text()
                            ));
                        }
                    }
                    _ => out
                        .failures
                        .push(format!("result: a value although the SDK gave {kind}")),
                }
            }
            Some(Err(Error::Api(api))) if kind == "error" => {
                let wanted = expect.get("status").and_then(|s| match s {
                    Json::Number(n) => n.as_u64(),
                    _ => None,
                });
                if wanted != Some(u64::from(api.status)) {
                    out.failures.push(format!("error: status {}", api.status));
                }
                if let Some(class) = text(expect, "class")
                    && api.class != Some(class)
                {
                    out.failures
                        .push(format!("error: class {:?} instead of {class}", api.class));
                }
                if let Some(wanted) = expect.get("body")
                    && !api.json.as_ref().is_some_and(|json| same(json, wanted))
                {
                    out.failures.push("error: body differs".to_owned());
                }
            }
            Some(Err(error)) => out.failures.push(format!("result: {}", describe(&error))),
        }
    }
    if out.failures.len() > before {
        out.response = "fail";
    }
    out
}

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: conform <transcript.json>");
        return ExitCode::from(2);
    };
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("conform: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let document = match Json::parse(&bytes) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("conform: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let config = sdk::dispatch::reference();
    let mut failed = false;
    for case in document
        .get("cases")
        .and_then(Json::as_array)
        .unwrap_or(&[])
    {
        let outcome = run(case, &config);
        failed |= !outcome.failures.is_empty();
        let line = Json::Object(vec![
            (
                "name".to_owned(),
                case.get("name").cloned().unwrap_or(Json::Null),
            ),
            (
                "op".to_owned(),
                case.get("op").cloned().unwrap_or(Json::Null),
            ),
            (
                "request".to_owned(),
                Json::String(outcome.request.to_owned()),
            ),
            (
                "response".to_owned(),
                Json::String(outcome.response.to_owned()),
            ),
            (
                "failures".to_owned(),
                Json::Array(outcome.failures.into_iter().map(Json::String).collect()),
            ),
        ]);
        println!("{}", line.to_text());
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
