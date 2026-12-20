//! Navigation is a read through the public CLI, including across process restarts.
use lodestone_json::Value;
use std::{fs, path::PathBuf, process::Command};
use touchstone_history::History;

struct Conversation(History);
impl Conversation {
    fn new(case: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .join(format!("navigation-{case}-{}", std::process::id()));
        fs::create_dir(&dir).expect("own the fixture directory");
        Self(History::create(&dir).expect("private history"))
    }
    fn call(&self, tool: &str, args: &str) -> Vec<u8> {
        let out = Command::new(env!("CARGO_BIN_EXE_ts"))
            .env("TOUCHSTONE_HISTORY", self.0.root())
            .args([tool, args])
            .output()
            .expect("ts");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    }
}
impl Drop for Conversation {
    fn drop(&mut self) {
        fs::remove_dir_all(self.0.root()).expect("remove only fixture");
    }
}
fn get<'a>(value: Value<'a>, field: &str) -> Value<'a> {
    value
        .children()
        .find(|c| c.key.is_some_and(|k| k.equals_str(field)))
        .expect("field")
        .value
}
fn text(v: Value<'_>) -> &str {
    std::str::from_utf8(v.raw())
        .expect("ASCII ID")
        .trim_matches('"')
}
fn items(body: &[u8]) -> Vec<Value<'_>> {
    get(Value::parse(body).expect("receipt"), "items")
        .children()
        .map(|c| c.value)
        .collect()
}

#[test]
fn shared_destination_keeps_its_sources() {
    let c = Conversation::new("shared");
    let mut tip = c.0.tip("main").expect("head");
    let refs = ["First", "Second", "Third"].map(|s| {
        tip =
            c.0.message("main", &tip, "2026/12/19/010000", s)
                .expect("message")
                .revision;
        tip.clone()
    });
    let group = format!(r#"["{}","{}","{}"]"#, refs[1], refs[0], refs[2]);
    let binding = c.call(
        "bind",
        &format!(r#"{{"description":"Keep all three","refs":{group}}}"#),
    );
    let shared = text(get(Value::parse(&binding).expect("binding"), "ref"));
    c.call(
        "bind",
        &format!(
            r#"{{"description":"Keep the first","name":"One","refs":["{}"]}}"#,
            refs[0]
        ),
    );
    let body = c.call(
        "follow",
        &format!(r#"{{"description":"Find common links","ref":{group}}}"#),
    );
    let rows = items(&body);
    assert_eq!(rows.len(), 3);
    for (row, index) in rows.into_iter().zip([1, 0, 2]) {
        assert!(get(row, "ref").equals_str(&refs[index]));
        assert_eq!(get(row, "actions").children().count(), 0);
        let links = get(row, "links");
        assert_eq!(links.children().count(), if index == 0 { 2 } else { 1 });
        assert!(
            links
                .children()
                .any(|c| get(c.value, "relation").equals_str("member_of")
                    && get(c.value, "ref").equals_str(shared))
        );
        assert!(
            !row.children()
                .any(|c| c.key.is_some_and(|k| k.equals_str("status")))
        );
    }
    let group = c.call(
        "follow",
        &format!(r#"{{"description":"Open the point","ref":"{shared}"}}"#),
    );
    assert_eq!(get(items(&group)[0], "links").children().count(), 3);
}

#[test]
fn page_cursor_precedes_the_record_of_the_query_itself() {
    let c = Conversation::new("cursor");
    let mut tip = c.0.tip("main").expect("head");
    let first =
        c.0.event("main", &tip, "Action: initial")
            .expect("initial action");
    tip = first.clone();
    for i in 0..32 {
        tip =
            c.0.event("main", &tip, &format!("Action: later {i}"))
                .expect("later action");
    }
    let body = c.call(
        "follow",
        r#"{"description":"Read action history","ref":"actions"}"#,
    );
    let page = items(&body);
    assert_eq!(page.len(), 32);
    assert!(get(page[0], "ref").equals_str(&tip));
    let cursor = text(get(page[31], "next"));
    let next = c.call(
        "follow",
        &format!(r#"{{"description":"Continue from that point","ref":"{cursor}"}}"#),
    );
    let remaining = items(&next);
    assert_eq!(remaining.len(), 1);
    assert!(get(remaining[0], "ref").equals_str(&first));
}
