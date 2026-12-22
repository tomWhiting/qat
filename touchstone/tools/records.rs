//! All IDs are commit IDs in one conversation. An item can always be reopened.
use super::{Fields, History, Result, Value, bad, object, quote, raw};
use std::fmt::Write as _;

// A Git subject is free text, even when it looks like a recorded field.
pub fn fields<'a>(event: &'a str, key: &str) -> impl Iterator<Item = &'a str> {
    event
        .lines()
        .skip(1)
        .filter_map(move |line| line.strip_prefix(key))
}

pub fn field<'a>(event: &'a str, key: &str) -> Option<&'a str> {
    fields(event, key).next()
}

pub fn lock(h: &History) -> Result<std::fs::File> {
    h.publication_lock()
}

pub fn save(h: &History, meta: &str) -> Result<String> {
    let _guard = lock(h)?;
    // Retrying a same-tree receipt cannot repeat the operation it describes.
    loop {
        let base = h.tip(h.branch())?;
        match h.event(h.branch(), &base, meta) {
            Err(_) if h.tip(h.branch())? != base => (),
            result => return result,
        }
    }
}

/// As [`save`], keeping an output commit reachable from the event.
pub fn save_output(h: &History, meta: &str, output: &str) -> Result<String> {
    let _guard = lock(h)?;
    loop {
        let base = h.tip(h.branch())?;
        match h.output_event(h.branch(), &base, meta, output) {
            Err(_) if h.tip(h.branch())? != base => (),
            result => return result,
        }
    }
}

pub fn items(response: &str) -> Result<Value<'_>> {
    object(response)?
        .get("items")
        .ok_or_else(|| bad("missing items"))
}

fn title(event: &str) -> &str {
    field(event, "Name: ")
        .or_else(|| field(event, "Style: "))
        .or_else(|| field(event, "Action: "))
        .or_else(|| event.lines().next())
        .unwrap_or_default()
}

fn edge(relation: &str, id: &str) -> String {
    format!("{{\"ref\":{},\"relation\":\"{relation}\"}}", quote(id))
}

pub fn push_edge(edges: &mut String, relation: &str, id: &str) {
    edges.pop();
    if edges.len() > 1 {
        edges.push(',');
    }
    edges.push_str(&edge(relation, id));
    edges.push(']');
}

// Only direct, recorded relationships. Reading a receipt follows none of them.
pub fn links(event: &str) -> String {
    let mut edges = Vec::new();
    for line in event.lines().skip(1) {
        if let Some((key, value)) = line.split_once(": ") {
            match key {
                "Members" => edges.extend(value.split_whitespace().map(|id| edge("member", id))),
                "Result" => edges.push(edge("result_of", value)),
                "Origin" => edges.push(edge("anchor", value)),
                "Pipe" | "Previous" | "Target" | "Instructions" => {
                    edges.push(edge(&key.to_lowercase(), value));
                }
                "Source" | "Passage" => {
                    edges.push(edge("source", value.split(':').next().unwrap_or_default()));
                }
                _ => (),
            }
        }
    }
    format!("[{}]", edges.join(","))
}

fn rows(iter: impl Iterator<Item = Result<String>>) -> Result<String> {
    let mut out = String::from("[");
    for (n, item) in iter.enumerate() {
        let item = item?;
        if n > 0 {
            out.push(',');
        }
        out.push_str(&item);
    }
    out.push(']');
    Ok(out)
}

// What a row repeats from a run's result, including where the rest is.
const SHOWN: [&str; 10] = [
    "status",
    "result",
    "text",
    "stderr",
    "exit",
    "error",
    "tail",
    "stderr_tail",
    "output",
    "note",
];

#[derive(Clone, Copy, PartialEq)]
enum View {
    Summary,
    Pinned,
    Current,
}
fn row(h: &History, id: &str, event: &str, view: View, mut links: String) -> Result<String> {
    let label = quote(title(event));
    let mut extra = String::new();
    let mut actions = String::from("[]");
    if field(event, "Run: ").is_some() {
        actions = format!("[{}]", super::run::action(id, event)?);
        if view == View::Current {
            let response = super::run::receipt(h, id, event, super::run::Receipt::Full)?;
            let receipt = object(&response)?;
            let result = receipt.text("result").unwrap_or_default();
            if let Some(output_id) = &result {
                push_edge(&mut links, "result", output_id);
            }
            let output = items(&response)?
                .children()
                .next()
                .map(|c| c.value)
                .filter(|v| {
                    result
                        .as_ref()
                        .is_some_and(|target| v.get("ref").is_some_and(|r| r.equals_str(target)))
                });
            for key in SHOWN {
                if let Some(value) = receipt.get(key).or_else(|| output.and_then(|v| v.get(key))) {
                    let _ = write!(extra, ",\"{key}\":{}", raw(value));
                }
            }
        }
    } else if view != View::Summary {
        if let Some(source) = History::document(id, event)? {
            let text = h.read(&source)?;
            let path = source.path;
            extra = format!(",\"path\":{},\"text\":{}", quote(path), quote(&text));
        } else if let Some(output) = field(event, "Output: ") {
            let action = field(event, "Result: ").unwrap_or_default();
            let expanded = super::run::expanded(h, action, object(output)?)?;
            let data = object(&expanded)?;
            for key in SHOWN.into_iter().filter(|key| *key != "result") {
                if let Some(value) = data.get(key) {
                    let _ = write!(extra, ",\"{key}\":{}", raw(value));
                }
            }
        } else if let Some(text) = field(event, "Native: ") {
            extra = format!(",\"text\":{}", quote(text));
        } else if let Some(name) = field(event, "Name: ").or_else(|| field(event, "Style: ")) {
            extra = format!(",\"name\":{}", quote(name));
        }
    }
    if view != View::Pinned && History::document(id, event)?.is_some() {
        let _ = write!(extra, r#","revisions":"revisions:{id}""#);
    }
    Ok(format!(
        "{{\"ref\":{},\"title\":{label},\"links\":{links},\"actions\":{actions}{extra}}}",
        quote(id)
    ))
}

fn pinned(h: &History, id: &str) -> Result<String> {
    let event = h.description(id)?;
    row(h, id, &event, View::Pinned, links(&event))
}

fn expand<'a>(h: &History, refs: impl Iterator<Item = &'a str>) -> Result<String> {
    rows(refs.map(|id| pinned(h, id)))
}

pub fn inspect(h: &History, id: &str) -> Result<String> {
    let event = h.description(id)?;
    if field(&event, "Run: ").is_some() {
        return super::run::receipt(h, id, &event, super::run::Receipt::Full);
    }
    let data = if let Some(data) = field(&event, "Items: ") {
        let v = Value::parse(data.as_bytes()).map_err(|_| bad("invalid stored rows"))?;
        if v.raw()[0] != b'[' {
            return Err(bad("expected stored rows"));
        }
        data.into()
    } else if let Some(result) = field(&event, "Output: ") {
        let action = field(&event, "Result: ").ok_or_else(|| bad("missing action"))?;
        super::run::result_items(h, id, action, object(result)?)?
    } else if let Some(members) = field(&event, "Members: ") {
        expand(h, members.split_whitespace())?
    } else if let Some(target) = field(&event, "Target: ") {
        expand(h, std::iter::once(target))?
    } else {
        format!("[{}]", row(h, id, &event, View::Pinned, links(&event))?)
    };
    Ok(envelope(id, &event, &data))
}

fn envelope(id: &str, event: &str, data: &str) -> String {
    let label = quote(title(event));
    let links = links(event);
    format!(r#"{{"ref":"{id}","title":{label},"links":{links},"items":{data},"actions":[]}}"#)
}

// Validate every pin before publication, but a brief acknowledgement
// doesn't need to hold all selected bodies together.
pub fn bind(h: &History, meta: &str, refs: &[String], brief: bool) -> Result<String> {
    let data = if brief {
        for id in refs {
            pinned(h, id)?;
        }
        "[]".into()
    } else {
        expand(h, refs.iter().map(String::as_str))?
    };
    let id = save(h, meta)?;
    Ok(envelope(&id, &format!("\n{meta}"), &data))
}

fn page(
    h: &History,
    collection: &str,
    ids: &str,
    contains: impl Fn(&str) -> bool,
) -> Result<String> {
    let next = ids.lines().nth(32);
    rows(ids.lines().take(32).enumerate().map(|(index, id)| {
        let event = h.description(id)?;
        if !contains(&event) {
            return Err(bad("unexpected collection member"));
        }
        let mut item = row(h, id, &event, View::Summary, links(&event))?;
        if index == 31
            && let Some(cursor) = next
        {
            item.pop();
            let _ = write!(item, ",\"next\":\"{collection}:{cursor}\"}}");
        }
        Ok(item)
    }))
}

fn revisions(h: &History, tip: &str, reference: &str) -> Result<String> {
    let (id, start) = reference.split_once(':').unwrap_or((reference, tip));
    let event = h.description(id)?;
    let source =
        History::document(id, &event)?.ok_or_else(|| bad("expected a document reference"))?;
    let ids = h.revisions(start, source.path)?;
    if start != tip && ids.lines().next() != Some(start) {
        return Err(bad("invalid document cursor"));
    }
    page(h, &format!("revisions:{id}"), &ids, |event| {
        field(event, "Body: ") == Some(source.path)
    })
}

fn retry(h: &History, id: &str) -> Result<String> {
    let event = h.description(id)?;
    let action = super::run::action(id, &event)?;
    Ok(format!(
        "{{\"links\":[{}],\"actions\":[],{}",
        edge("retry_of", id),
        &raw(object(&action)?)[1..]
    ))
}

// Reverse associations are a view at this inquiry's tip. Do not recompute
// them when reading an earlier receipt or feeding a pinned selection to a job.
pub fn follow(h: &History, refs: &[String]) -> Result<String> {
    if refs.is_empty() {
        return Ok("[]".into());
    }
    let tip = h.tip(h.branch())?;
    if let [single] = refs {
        let (name, start) = single.split_once(':').unwrap_or((single, &tip));
        let prefix = match name {
            "messages" => "Event: message",
            "revisions" if single.contains(':') => return revisions(h, &tip, start),
            "actions" => "Action: ",
            "agents" => "Agent: ",
            "bindings" => "Members: ",
            "taps" => "Tap: ",
            "feedback" => "Name: feedback: ",
            _ => "",
        };
        if !prefix.is_empty() {
            let ids = h.event_page(start, prefix, &[])?;
            return page(h, name, &ids, |event| field(event, prefix).is_some());
        }
    }
    let targets = refs
        .iter()
        .map(String::as_str)
        .filter(|id| !id.starts_with("retry:") && super::run::output_ref(id).is_none())
        .collect::<Vec<_>>();
    let mut reverse = Vec::new();
    let mut more = String::new();
    if !targets.is_empty() {
        let ids = h.event_page(&tip, "Members: ", &targets)?;
        for binding in ids.lines().take(32) {
            let event = h.description(binding)?;
            let members = field(&event, "Members: ").ok_or_else(|| bad("missing members"))?;
            for member in members.split_whitespace() {
                if targets.contains(&member) {
                    reverse.push((String::from(member), String::from(binding)));
                }
            }
        }
        if let Some(cursor) = ids.lines().nth(32) {
            more = format!(",\"more_bindings\":\"bindings:{cursor}\"");
        }
    }
    rows(refs.iter().map(|id| {
        if let Some(prior) = id.strip_prefix("retry:") {
            return retry(h, prior);
        }
        if super::run::output_ref(id).is_some() {
            return super::run::passage(h, id);
        }
        let event = h.description(id)?;
        let mut edges = links(&event);
        for (member, binding) in &reverse {
            if member == id {
                push_edge(&mut edges, "member_of", binding);
            }
        }
        let mut item = row(h, id, &event, View::Current, edges)?;
        if !more.is_empty() {
            item.pop();
            item.push_str(&more);
            item.push('}');
        }
        Ok(item)
    }))
}
