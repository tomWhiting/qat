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

#[test]
fn revisions_page_is_stable_and_the_original_does_not_move() {
    let c = Conversation::new("versions");
    let h = &c.0;
    let original = h
        .message(
            "main",
            &h.tip("main").expect("head"),
            "2026/12/20/010101",
            "Original π\n",
        )
        .expect("message");
    let follow = |id: &str| {
        c.call(
            "follow",
            &format!(r#"{{"description":"Inspect","ref":"{id}"}}"#),
        )
    };
    let first = follow(&original.revision);
    let versions = text(get(items(&first)[0], "revisions"));
    assert_eq!(versions, format!("revisions:{}", original.revision));
    let unrelated = h
        .message(
            "main",
            &h.tip("main").expect("head"),
            "2026/12/20/010101",
            "unrelated",
        )
        .expect("second path");
    let file = h.root().join(&original.path);
    for n in 1..=32 {
        fs::write(&file, format!("Save {n} π\n")).expect("edit");
        h.saves().expect("observe edit");
    }
    let latest = h.tip("main").expect("last save");
    let page = follow(versions);
    let rows = items(&page);
    assert_eq!(rows.len(), 32);
    assert!(get(rows[0], "ref").equals_str(&latest));
    assert!(
        !rows
            .iter()
            .any(|row| get(*row, "ref").equals_str(&unrelated.revision))
    );
    let next = text(get(rows[31], "next"));
    fs::write(file, "later edit").expect("edit");
    h.saves().expect("observe edit");
    let tail = follow(next);
    assert_eq!(items(&tail).len(), 1);
    assert!(get(items(&tail)[0], "ref").equals_str(&original.revision));
    assert!(get(items(&follow(&latest))[0], "text").equals_str("Save 32 π\n"));
    assert!(get(items(&follow(&original.revision))[0], "text").equals_str("Original π\n"));
}

#[test]
fn descriptions_are_not_collection_fields() {
    let c = Conversation::new("titles");
    let h = &c.0;
    let tip = h.tip("main").expect("tip");
    let message = h
        .message("main", &tip, "2026/12/21/010203", "Source")
        .expect("source")
        .revision;
    let feedback = c.call("bind", &format!(r#"{{"description":"Members: real binding","name":"feedback: keep this","refs":["{message}"]}}"#));
    let binding = text(get(Value::parse(&feedback).expect("binding"), "ref"));
    // Ordinary descriptions are also Git subjects, not facts about the action.
    for title in [
        "Name: feedback: not a note",
        "Agent: check work",
        "Event: message",
        &format!("Members: {message}"),
    ] {
        c.call(
            "follow",
            &format!(r#"{{"description":"{title}","ref":"actions"}}"#),
        );
    }
    for (query, expected) in [
        ("feedback", binding),
        ("bindings", binding),
        ("messages", &message),
    ] {
        let result = c.call("show", query);
        let rows = items(&result);
        assert_eq!(rows.len(), 1, "{query}");
        assert!(get(rows[0], "ref").equals_str(expected));
    }
    assert_eq!(h.recent_bindings().expect("client list").lines().count(), 1);
    assert_eq!(items(&c.call("show", "agents")).len(), 0);
    assert_eq!(c.call("ps", "--brief"), b"");
    let original = c.call("show", &message);
    assert_eq!(get(items(&original)[0], "links").children().count(), 1);
}

#[test]
fn a_message_title_does_not_break_reopening_the_conversation() {
    let c = Conversation::new("reopen");
    let h = &c.0;
    let message = h
        .message(
            "main",
            &h.tip("main").expect("tip"),
            "2026/12/21/010203",
            "Source",
        )
        .expect("source")
        .revision;
    c.call(
        "follow",
        r#"{"description":"Event: message","ref":"actions"}"#,
    );
    h.context(|pins, _| {
        assert_eq!(pins.len(), 1);
        assert_eq!(pins[0].revision, message);
        Ok(())
    })
    .expect("cold context");
    assert_eq!(h.messages(0).expect("client messages").lines().count(), 1);
}

#[test]
fn title_only_matches_cannot_displace_the_cursor() {
    let c = Conversation::new("title-cursor");
    let h = &c.0;
    let mut tip = h.tip("main").expect("tip");
    let mut wanted = Vec::new();
    for index in 0..34 {
        tip = h
            .event(
                "main",
                &tip,
                &format!("Action: group {index}\nName: feedback: {index}\nMembers: {tip}"),
            )
            .expect("real");
        wanted.push(tip.clone());
    }
    for _ in 0..34 {
        tip = h
            .event("main", &tip, "Action: Name: feedback: a description")
            .expect("description");
    }
    let page = c.call("show", "feedback");
    let rows = items(&page);
    assert_eq!(rows.len(), 32);
    let cursor = text(get(rows[31], "next"));
    let next = c.call("show", cursor);
    let ids = rows
        .into_iter()
        .chain(items(&next))
        .map(|v| text(get(v, "ref")))
        .collect::<Vec<_>>();
    wanted.reverse();
    assert_eq!(ids, wanted);
}
