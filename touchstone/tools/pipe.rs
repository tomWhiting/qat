//! A pipeline passes receipt IDs. A batch is a few independent pipelines
//! with their results in request order, even if work finishes out of order.
use super::{
    Fields, History, Result, Value, bad, call,
    json::{decode, parse},
    object, quote, raw, records,
};
use std::thread;

fn refs(value: Value<'_>) -> Result<Vec<String>> {
    if value.raw()[0] != b'[' {
        return Err(bad("expected a reference array"));
    }
    value.children().take(65).map(|c| decode(c.value)).collect()
}

// A shell can project refs using jq. Never interpret an object from a
// command as a tool invocation. All references are resolved by the caller.
fn projected(row: Value<'_>) -> Result<Option<Vec<String>>> {
    if !row.get("status").is_some_and(|s| s.equals_str("done")) {
        return Ok(None);
    }
    let Some(text) = row.text("text")? else {
        return Ok(None);
    };
    let Ok(array) = parse(&text) else {
        return Ok(None);
    };
    if array.raw()[0] != b'[' || !array.children().all(|c| c.value.raw()[0] == b'"') {
        return Ok(None);
    }
    refs(array).map(Some)
}

pub fn selection(
    h: &History,
    value: Option<Value<'_>>,
    pipes: &[String],
    follow: bool,
) -> Result<Vec<String>> {
    let ids = match (value, pipes.is_empty()) {
        (Some(v), true) if follow && v.raw()[0] == b'"' => vec![decode(v)?],
        (Some(v), true) => refs(v)?,
        (None, false) => {
            let mut ids = Vec::new();
            for id in pipes {
                let receipt = records::inspect(h, id)?;
                let event = h.description(id)?;
                if follow && records::field(&event, "Members: ").is_some() {
                    ids.push(id.clone());
                    continue;
                }
                let shell = records::field(&event, "Run: ") == Some("command");
                for row in records::items(&receipt)?.children() {
                    if shell
                        && follow
                        && let Some(selected) = projected(row.value)?
                    {
                        ids.extend(selected);
                    } else {
                        ids.push(row.value.need("ref")?);
                    }
                    if ids.len() > 64 {
                        return Err(bad("at most 64 references"));
                    }
                }
            }
            ids
        }
        _ => return Err(bad("supply references or pipe a receipt")),
    };
    if ids.len() > 64
        || (ids.is_empty() && !follow)
        || ids.iter().any(|id| {
            id.is_empty()
                || id.len() > 128
                || id.contains(char::is_whitespace)
                || id.contains(char::is_control)
        })
    {
        return Err(bad("expected up to 64 valid references"));
    }
    Ok(ids)
}

fn receipt(h: &History, v: Value<'_>) -> Result<String> {
    if v.children()
        .filter(|c| c.key.is_some_and(|k| k.equals_str("ref")))
        .count()
        != 1
    {
        return Err(bad("expected one unambiguous receipt ref"));
    }
    let id = v.need("ref")?;
    h.description(&id)?;
    Ok(id)
}

fn sources(h: &History, input: &str) -> Result<Vec<String>> {
    if input.is_empty() {
        return Ok(Vec::new());
    }
    let v = parse(input)?;
    if v.raw()[0] == b'{' {
        return Ok(vec![receipt(h, v)?]);
    }
    if v.raw()[0] != b'[' || !(1..=64).contains(&v.children().take(65).count()) {
        return Err(bad("expected receipt or array of receipts"));
    }
    v.children().map(|c| receipt(h, c.value)).collect()
}

// Pipe and tool are routing instructions. Keep them out of the argument
// object so one stage never inherits the next stage's instructions.
fn stage<'a>(v: Value<'a>, verb: Option<&str>) -> Result<(String, String, Option<Value<'a>>)> {
    let mut name = verb.map(String::from);
    let mut next = None;
    let mut args = Vec::new();
    for item in v.children() {
        let key = item.key.ok_or_else(|| bad("expected a call object"))?;
        if key.equals_str("tool") {
            if name.is_some() {
                return Err(bad("repeated tool"));
            }
            name = Some(decode(item.value)?);
        } else if key.equals_str("pipe") {
            if next.replace(item.value).is_some() {
                return Err(bad("repeated pipe"));
            }
        } else {
            args.push(format!("{}:{}", raw(key), raw(item.value)));
        }
    }
    Ok((
        name.ok_or_else(|| bad("missing tool"))?,
        format!("{{{}}}", args.join(",")),
        next,
    ))
}

fn pipeline(
    h: &History,
    verb: Option<&str>,
    mut v: Value<'_>,
    sources: &[String],
) -> Result<String> {
    let mut steps = Vec::new();
    let mut name = verb;
    loop {
        if steps.len() == 16 {
            return Err(bad("at most 16 stages"));
        }
        let (tool, args, next) = stage(v, name)?;
        if !matches!(tool.as_str(), "follow" | "bind" | "shell" | "agent") {
            return Err(bad("unknown tool"));
        }
        object(&args)?.need("description")?;
        steps.push((tool, args));
        let Some(after) = next else { break };
        v = after;
        name = None;
    }
    let mut pipes = sources.to_vec();
    let mut output = String::new();
    for (tool, args) in steps {
        output = call(h, &tool, object(&args)?, &pipes)?;
        pipes = vec![object(&output)?.need("ref")?];
    }
    Ok(output)
}

pub fn dispatch(h: &History, tool: &str, v: Value<'_>, input: &str) -> Result<String> {
    let pipes = sources(h, input)?;
    if tool != "run" {
        return pipeline(h, Some(tool), v, &pipes);
    }
    if v.raw()[0] == b'{' {
        return pipeline(h, None, v, &pipes);
    }
    if v.raw()[0] != b'[' || !(1..=4).contains(&v.children().take(5).count()) {
        return Err(bad("run expects one call or 1 to 4 independent calls"));
    }
    let results = thread::scope(|scope| {
        #[expect(
            clippy::needless_collect,
            reason = "spawn all lanes before joining the first one"
        )]
        let jobs = v
            .children()
            .map(|c| {
                let inputs = &pipes;
                scope.spawn(move || pipeline(h, None, c.value, inputs))
            })
            .collect::<Vec<_>>();
        jobs.into_iter()
            .map(|job| {
                job.join()
                    .expect("pipeline thread")
                    .unwrap_or_else(|e| format!("{{\"error\":{}}}", quote(&e.to_string())))
            })
            .collect::<Vec<_>>()
    });
    Ok(format!("[{}]", results.join(",")))
}
