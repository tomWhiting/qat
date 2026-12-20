use super::*;
use data::activity::Record;
use std::sync::mpsc::sync_channel;

fn room(id: &str) -> Room {
    let mut r = Room::default();
    r.thread = id.into();
    r.title = "My label".into();
    r
}

#[test]
fn nested_thread_and_plan_notices_only_change_the_matching_slot() {
    let mut rooms = [room("a"), room("b")];
    let (tx, _rx) = sync_channel(1);
    let mut provider = new(tx);
    for line in [
        r#"{"method":"thread/started","params":{"thread":{"id":"b","cwd":"/project","name":"Remote title"}}}"#,
        r#"{"method":"thread/name/updated","params":{"threadId":"b","threadName":"Remote title"}}"#,
        r#"{"method":"thread/settings/updated","params":{"threadId":"b","threadSettings":{"model":"next"}}}"#,
        r#"{"method":"turn/plan/updated","params":{"threadId":"b","turnId":"t","plan":[{"step":"step one","status":"pending"}]}}"#,
        r#"{"method":"turn/plan/updated","params":{"threadId":"b","turnId":"t","plan":[{"step":"step one","status":"completed"}]}}"#,
        r#"{"method":"warning","params":{"message":"account warning"}}"#,
        r#"{"method":"thread/started","params":{"thread":{"id":"unknown","cwd":"/wrong"}}}"#,
    ] {
        provider.event(&mut rooms, line).unwrap();
    }
    assert!(rooms[0].cwd.is_empty());
    assert!(rooms[0].entries.is_empty());
    assert!(rooms[0].model.is_empty());
    assert_eq!(rooms[1].cwd, "/project");
    assert_eq!(rooms[1].model, "next");
    assert_eq!(rooms[1].title, "My label");
    assert_eq!(rooms[1].entries.len(), 1);
    let plan = &rooms[1].entries[0];
    assert_eq!(plan.turn, "t");
    assert_eq!(plan.kind, "plan");
    assert!(plan.body.contains("step one") && plan.body.contains("completed"));
}

#[test]
fn legacy_command_uses_conversation_id_and_needs_explicit_answer() {
    let mut rooms = [room("a"), room("b")];
    let (tx, rx) = sync_channel(1);
    let mut provider = new(tx);
    provider.event(&mut rooms, r#"{"id":"call","method":"execCommandApproval","params":{"conversationId":"b","callId":"x","command":["cat","README"],"cwd":"/project","parsedCmd":[]}}"#).unwrap();
    assert!(rx.try_recv().is_err());
    assert!(rooms[0].question.is_none());
    assert_eq!(rooms[1].question, Some(1));
    let details = &rooms[1].entries[0].body;
    assert!(details.contains("/project") && details.contains("README"));
    assert!(
        provider
            .act(&mut rooms, 0, Action::Answer("allow 1"))
            .is_err()
    );
    provider
        .act(&mut rooms, 1, Action::Answer("deny 1"))
        .unwrap();
    let answer = rx.try_recv().unwrap();
    let v = Value::parse(answer.as_bytes()).unwrap();
    assert_eq!(v.text("id"), "call");
    assert!(
        v.get("result")
            .unwrap()
            .get("decision")
            .unwrap()
            .get("denied")
            .is_some()
    );
    assert!(
        provider
            .act(&mut rooms, 1, Action::Answer("allow 1"))
            .is_err()
    );
}

#[test]
fn unscoped_ambiguous_or_incomplete_decisions_fail_closed() {
    let mut rooms = [room("a")];
    rooms[0].turn = "active".into();
    let (tx, rx) = sync_channel(1);
    let mut provider = new(tx);
    for line in [
        r#"{"id":1,"method":"execCommandApproval","params":{"conversationId":"a","callId":"x","command":["ls"]}}"#,
        r#"{"id":1,"method":"execCommandApproval","params":{"conversationId":"a","threadId":"b","callId":"x","command":["ls"],"cwd":"/","parsedCmd":[]}}"#,
        r#"{"id":1,"method":"applyPatchApproval","params":{"conversationId":"a","callId":"x","fileChanges":{"file":{"type":"add","content":"abc"}},"grantRoot":"/"}}"#,
        r#"{"id":1,"method":"applyPatchApproval","params":{"conversationId":"a","callId":"x","fileChanges":{"file":{"type":"add"}}}}"#,
        r#"{"id":1,"method":"item/commandExecution/requestApproval","params":{"threadId":"a","threadId":"b"}}"#,
        r#"{"id":1,"method":"item/commandExecution/requestApproval","params":{"threadId":"a","availableDecisions":["cancel"]}}"#,
        r#"{"id":1,"method":"account/chatgptAuthTokens/refresh","params":{"reason":"unauthorized"}}"#,
        r#"{"id":1,"method":"skills/changed"}"#,
        r#"{"id":1,"method":"item/commandExecution/requestApproval","threadId":"a","itemId":"x"}"#,
        r#"{"id":1,"method":"item/tool/requestUserInput","params":{"threadId":"a","questions":[{"id":"pass","isSecret":false,"isSecret":true}]}}"#,
        r#"{"id":1,"method":"item/commandExecution/requestApproval","params":{"threadId":"a","turnId":"past","itemId":"x"}}"#,
    ] {
        provider.event(&mut rooms, line).unwrap();
        let answer = rx.try_recv().unwrap();
        let v = Value::parse(answer.as_bytes()).unwrap();
        assert!(v.get("error").is_some());
        assert!(rooms[0].question.is_none());
        assert!(rooms[0].entries.is_empty());
    }
}

#[test]
fn wire_controls_are_scoped_and_correlated_independently_of_turns() {
    let mut rooms = [room("a"), room("b")];
    rooms[0].turn = "active".into();
    let (tx, rx) = sync_channel(2);
    let mut provider = new(tx);
    let (first, one) = sync_channel(1);
    let (second, two) = sync_channel(1);
    provider
        .control(
            &rooms[0],
            0,
            "thread/read",
            r#"{"includeTurns":true}"#,
            first,
        )
        .unwrap();
    provider
        .control(&rooms[1], 1, "thread/goal/get", "{}", second)
        .unwrap();
    for id in ["a", "b"] {
        let sent = rx.try_recv().unwrap();
        let params = Value::parse(sent.as_bytes())
            .unwrap()
            .get("params")
            .unwrap();
        assert_eq!(params.text("threadId"), id);
        if id == "a" {
            assert_eq!(params.get("includeTurns").unwrap().raw(), b"true");
        }
    }
    provider
        .event(
            &mut rooms,
            r#"{"id":2,"error":{"code":-1,"message":"no goal"}}"#,
        )
        .unwrap();
    assert!(one.try_recv().is_err());
    assert_eq!(
        two.try_recv().unwrap().unwrap_err(),
        r#"{"code":-1,"message":"no goal"}"#
    );
    provider
        .event(&mut rooms, r#"{"id":1,"result":{"thread":{"id":"a"}}}"#)
        .unwrap();
    assert_eq!(one.try_recv().unwrap().unwrap(), r#"{"thread":{"id":"a"}}"#);
    assert_eq!(rooms[0].turn, "active");
    assert!(
        rooms
            .iter()
            .all(|r| r.entries.is_empty() && !r.pending && !r.failed)
    );
}

#[test]
fn invalid_controls_never_enter_the_queue() {
    let (tx, rx) = sync_channel(1);
    let mut provider = new(tx);
    for (thread, method, params) in [
        ("a", "initialize", r#"{"clientInfo":{}}"#),
        ("a", "turn/started", "{}"),
        ("a", "thread/name/set", "{}"),
        ("a", "unknown", "{}"),
        ("", "thread/read", "{}"),
        ("a", "thread/read", r#"{"threadId":"b"}"#),
        (
            "a",
            "thread/read",
            r#"{"threadId":"a","thre\u0061dId":"b"}"#,
        ),
        ("a", "thread/read", "{}\n{}"),
        ("a", "thread/read", "[]"),
    ] {
        let (reply, _) = sync_channel(1);
        assert!(
            provider
                .control(&room(thread), 0, method, params, reply)
                .is_err()
        );
        assert!(rx.try_recv().is_err());
        assert!(provider.pending.is_empty());
    }
}

// Exercise dispatch of every declared request without sending data to a provider.
// Placeholder values check framing and required keys only, never field semantics.
#[test]
#[expect(
    clippy::disallowed_types,
    reason = "one tiny synthetic parameter object per request"
)]
fn all_exported_requests_have_a_dispatch_path() {
    let (tx, rx) = sync_channel(1);
    let mut provider = new(tx);
    let mut rooms = [room("active")];
    let mut count = 0;
    for method in rpc::METHODS
        .iter()
        .filter(|m| m.outbound() && m.name != "initialize")
    {
        let mut params = String::from("{");
        for name in method.required.iter().filter(|k| **k != "threadId") {
            if params.len() > 1 {
                params.push(',');
            }
            write!(params, "{}:null", quote(name)).unwrap();
        }
        params.push('}');
        let (reply, reader) = sync_channel(1);
        provider
            .control(&rooms[0], 0, method.name, &params, reply)
            .unwrap_or_else(|e| panic!("{}: {e}", method.name));
        let sent = rx.try_recv().unwrap();
        let envelope = Value::parse(sent.as_bytes()).unwrap();
        assert_eq!(envelope.text("method"), method.name);
        if method.fields.contains(&"threadId") {
            assert_eq!(envelope.get("params").unwrap().text("threadId"), "active");
        }
        let id = envelope.get("id").unwrap().raw_id();
        provider
            .event(&mut rooms, &rpc::reply(&id, Ok("null")).unwrap())
            .unwrap();
        assert_eq!(reader.try_recv().unwrap().unwrap(), "null");
        count += 1;
    }
    assert_eq!(count, 193);
}

#[test]
fn expired_lookups_do_not_leak_capacity_or_deliver_late_replies() {
    let (tx, rx) = sync_channel(1);
    let mut provider = new(tx);
    let mut rooms = [room("a")];
    let (tx, late) = sync_channel(1);
    let past = Instant::now();
    provider
        .pending
        .dispatch(1, Pending::Control(tx), Some(past), |_| Ok(()))
        .unwrap();
    provider
        .event(&mut rooms, r#"{"id":1,"result":"late"}"#)
        .unwrap();
    assert!(late.try_recv().is_err());
    for id in 1..=256 {
        let (tx, _) = sync_channel(1);
        provider
            .pending
            .dispatch(
                id,
                match id % 3 {
                    0 => Pending::Recent(tx, String::new()),
                    1 => Pending::Control(tx),
                    _ => Pending::Page("a".into(), sync_channel(1).0),
                },
                Some(past),
                |_| Ok(()),
            )
            .unwrap();
    }
    provider
        .control(&rooms[0], 0, "model/list", "{}", sync_channel(1).0)
        .unwrap();
    assert!(rx.try_recv().is_ok());
    assert_eq!(provider.pending.len(), 1);
    for id in 2..=256 {
        provider
            .pending
            .dispatch(
                id,
                Pending::Control(sync_channel(1).0),
                Some(Instant::now() + TIMEOUT),
                |_| Ok(()),
            )
            .unwrap();
    }
    assert!(
        provider
            .control(&rooms[0], 0, "model/list", "{}", sync_channel(1).0)
            .is_err()
    );
    assert!(rx.try_recv().is_err());
}

#[test]
#[expect(
    clippy::disallowed_macros,
    reason = "exercise both sides of the 1 MiB result ceiling"
)]
fn control_reply_budget_is_enforced_on_the_result_only() {
    let (tx, rx) = sync_channel(1);
    let mut provider = new(tx);
    let mut rooms = [room("a")];
    for size in [1 << 20, (1 << 20) + 1] {
        let (reply, reader) = sync_channel(1);
        provider
            .control(&rooms[0], 0, "model/list", "{}", reply)
            .unwrap();
        let sent = rx.try_recv().unwrap();
        let id = Value::parse(sent.as_bytes())
            .unwrap()
            .get("id")
            .unwrap()
            .raw_id();
        let result = format!(r#""{}""#, "x".repeat(size - 2));
        let incoming = rpc::reply(&id, Ok(&result)).unwrap();
        provider.event(&mut rooms, &incoming).unwrap();
        let got = reader.try_recv().unwrap();
        if size == 1 << 20 {
            assert_eq!(got.unwrap().len(), size);
        } else {
            assert!(got.unwrap_err().contains("1 MiB"));
        }
    }
}

#[test]
fn escaped_request_ids_resolve_without_crossing_slots() {
    let mut rooms = [room("a"), room("b")];
    let (tx, rx) = sync_channel(1);
    let mut provider = new(tx);
    let patch = r#"{"id":"\u0063all","method":"applyPatchApproval","params":{"conversationId":"a","callId":"patch","fileChanges":{"sample":{"type":"add","content":"hello"}}}}"#;
    provider.event(&mut rooms, patch).unwrap();
    assert!(rooms[0].entries[0].body.contains("hello"));
    provider
        .event(
            &mut rooms,
            r#"{"method":"serverRequest/resolved","params":{"threadId":"b","requestId":"call"}}"#,
        )
        .unwrap();
    assert_eq!(rooms[0].question, Some(1));
    provider
        .event(
            &mut rooms,
            r#"{"method":"serverRequest/resolved","params":{"threadId":"a","requestId":"call"}}"#,
        )
        .unwrap();
    assert_eq!(rooms[0].question, None);
    assert!(
        provider
            .act(&mut rooms, 0, Action::Answer("allow 1"))
            .is_err()
    );
    assert!(rx.try_recv().is_err());
    provider.event(&mut rooms, patch).unwrap();
    provider
        .act(&mut rooms, 0, Action::Answer("allow 2"))
        .unwrap();
    let sent = rx.try_recv().unwrap();
    let v = Value::parse(sent.as_bytes()).unwrap();
    assert_eq!(v.get("id").unwrap().raw(), br#""\u0063all""#);
    assert_eq!(v.get("result").unwrap().text("decision"), "approved");
}

#[test]
fn staged_policy_is_not_a_sandbox_override_and_must_match_before_prompt() {
    let (tx, rx) = sync_channel(2);
    let mut provider = new(tx);
    let mut rooms = [Room::default()];
    rooms[0].next_permission = Some("untrusted".into());
    rooms[0].next_effort = Some("high".into());
    provider
        .act(&mut rooms, 0, Action::Send("withhold"))
        .unwrap();
    let raw = rx.try_recv().unwrap();
    let request = Value::parse(raw.as_bytes()).unwrap();
    let params = request.get("params").unwrap();
    assert_eq!(params.text("approvalPolicy"), "untrusted");
    assert!(params.get("sandbox").is_none() && params.get("permissions").is_none());
    assert!(params.get("effort").is_none());
    provider.event(&mut rooms,r#"{"id":1,"result":{"thread":{"id":"t"},"model":"m","approvalPolicy":"on-request","sandbox":{"type":"readOnly"}}}"#).unwrap();
    assert!(rooms[0].failed && rx.try_recv().is_err());
    assert_eq!(rooms[0].permission, "on-request");
    assert_eq!(rooms[0].sandbox, "readOnly");
}

#[test]
fn policy_discovery_intersects_restrictions_and_unknowns_fail_closed() {
    let offered=settings::policies(Value::parse(br#"{"result":{"requirements":{"allowedApprovalPolicies":["on-request",{"granular":{}},"future"]}}}"#).unwrap()).unwrap();
    assert!(offered.permits("on-request"));
    for name in ["untrusted", "never", "future", "granular"] {
        assert!(!offered.permits(name));
    }
    for raw in [
        r#"{"error":{}}"#,
        r#"{"result":{}}"#,
        r#"{"result":{"requirements":{"allowedApprovalPolicies":false}}}"#,
    ] {
        assert!(settings::policies(Value::parse(raw.as_bytes()).unwrap()).is_err());
    }
}

#[test]
fn unrelated_settings_cannot_consume_another_models_staged_effort() {
    let mut r = room("a");
    r.selected = Some("next".into());
    r.next_effort = Some("high".into());
    settings::updated(
        &mut r,
        Value::parse(br#"{"model":"current","effort":"high","approvalPolicy":"untrusted"}"#)
            .unwrap(),
    );
    assert_eq!(r.next_effort.as_deref(), Some("high"));
    settings::updated(
        &mut r,
        Value::parse(br#"{"model":"next","effort":"high"}"#).unwrap(),
    );
    assert!(r.next_effort.is_none() && r.selected.is_none());
}

fn records(r: &Room) -> Vec<(String, &str, String)> {
    r.entries
        .iter()
        .map(|m| (m.key.clone(), m.kind, m.body.clone()))
        .collect()
}

#[test]
fn calls_keep_their_id_order_and_last_stated_result() {
    let mut rooms = [room("a"), room("b")];
    let (tx, _rx) = sync_channel(1);
    let mut provider = new(tx);
    let shell = |stage: &str, id: &str, rest: &str| {
        format!(
            r#"{{"method":"item/{stage}","params":{{"threadId":"a","turnId":"t","item":{{"type":"commandExecution","id":"{id}","command":"run {id}","cwd":"/w"{rest}}}}}}}"#
        )
    };
    let patch = |method: &str, body: &str| {
        format!(r#"{{"method":"{method}","params":{{"threadId":"a","turnId":"t",{body}}}}}"#)
    };
    let change = |diff: &str| {
        format!(
            r#"[{{"path":"src/a.rs","kind":{{"type":"update","move_path":null}},"diff":"{diff}"}}]"#
        )
    };
    let lines = [
        shell("started", "one", r#","status":"inProgress""#),
        shell("started", "two", r#","status":"inProgress""#),
        shell("started", "lost", r#","status":"inProgress""#),
        // Output for the second arrives in pieces before either call finishes.
        r#"{"method":"item/commandExecution/outputDelta","params":{"threadId":"a","turnId":"t","itemId":"two","delta":"par"}}"#.into(),
        r#"{"method":"item/commandExecution/outputDelta","params":{"threadId":"a","turnId":"t","itemId":"two","delta":"tial"}}"#.into(),
        shell("completed", "two", r#","status":"failed","exitCode":3,"aggregatedOutput":"partial\nwhole","durationMs":9"#),
        shell("completed", "one", r#","status":"completed","exitCode":0,"aggregatedOutput":"first""#),
        // A late copy of the start must not reopen a finished call.
        shell("started", "one", r#","status":"inProgress""#),
        patch("item/started", &format!(r#""item":{{"type":"fileChange","id":"p","status":"inProgress","changes":{}}}"#, change("-a\\n+b"))),
        patch("item/fileChange/patchUpdated", &format!(r#""itemId":"p","changes":{}"#, change("-a\\n+c"))),
        // The same call ID in the other conversation is another call.
        r#"{"method":"item/started","params":{"threadId":"b","turnId":"t","item":{"type":"commandExecution","id":"one","command":"elsewhere","status":"inProgress"}}}"#.into(),
    ];
    for line in &lines {
        provider.event(&mut rooms, line).unwrap();
    }
    let held = records(&rooms[0]);
    assert_eq!(
        held.iter()
            .map(|(key, ..)| key.as_str())
            .collect::<Vec<_>>(),
        ["one", "two", "lost", "p"]
    );
    assert_eq!(
        held[0].2,
        "Shell  run one\n\tstatus completed\tcall one\texit 0\tpart command 1\tpart fields 1\nrun one\ncwd: /w\nfirst"
    );
    assert_eq!(
        held[1].2,
        "Shell  run two\n\tstatus failed\tcall two\texit 3\tms 9\tpart command 1\tpart fields 1\nrun two\ncwd: /w\npartial\nwhole"
    );
    assert!(held[2].2.contains("\tstatus running\t"));
    // A patch awaiting its outcome is a proposal, shown as last revised.
    assert_eq!(held[3].1, "files");
    assert_eq!(
        held[3].2,
        "Edit  src/a.rs\n\tstatus proposed\tcall p\tpart path 1\tpart diff 2\nsrc/a.rs\n-a\n+c\n"
    );
    assert_eq!(records(&rooms[1]).len(), 1);
    provider
        .event(
            &mut rooms,
            r#"{"method":"turn/completed","params":{"threadId":"a","turn":{"id":"t","status":"completed"}}}"#,
        )
        .unwrap();
    let held = records(&rooms[0]);
    assert!(held[2].2.contains("\tstatus no-result\tcall lost\t"));
    assert!(held[3].2.contains("\tstatus no-result\tcall p\t"));
    assert!(held[0].2.contains("\tstatus completed\t"));
    // The other conversation's call is still its own and still waiting.
    assert!(
        records(&rooms[1])[0]
            .2
            .contains("\tstatus running\tcall one\t")
    );
}

#[test]
fn structured_results_are_listed_and_what_an_item_carried_is_kept() {
    let mut r = room("a");
    let turns = Value::parse(
        br#"[{"id":"t","status":"completed","items":[
            {"type":"mcpToolCall","id":"both","server":"docs","tool":"search","status":"completed","arguments":{"q":"fold"},"readOnlyHint":true,
             "result":{"content":[{"type":"text","text":"{\"hits\":[{\"title\":\"Fold\"}]}"}],"structuredContent":{"hits":[{"title":"Fold","score":3}]},"_meta":{"took":4}}},
            {"type":"mcpToolCall","id":"prose","server":"docs","tool":"search","status":"completed","arguments":{},
             "result":{"content":[{"type":"text","text":"One hit."}],"structuredContent":{"count":1}}},
            {"type":"mcpToolCall","id":"meta","server":"docs","tool":"search","status":"completed","arguments":{},
             "result":{"content":[{"type":"text","text":"**One** hit."}],"isError":false,"_meta":{"took":4,"cache":"warm"}}},
            {"type":"mcpToolCall","id":"text","server":"docs","tool":"list","status":"completed","arguments":{},
             "result":{"content":[{"type":"text","text":"[{\"id\":7}]"}]}},
            {"type":"mcpToolCall","id":"plain","server":"docs","tool":"read","status":"completed","arguments":{},
             "result":{"content":[{"type":"text","text":"| a | b |"},{"type":"image","data":"..."}]}},
            {"type":"dynamicToolCall","id":"dyn","tool":"lookup","status":"completed","arguments":{},"success":true,
             "contentItems":[{"type":"inputText","text":"{\"ok\":true}"}]},
            {"type":"commandExecution","id":"cat","command":"/bin/zsh -lc 'cat x.json'","cwd":"/w","status":"completed","exitCode":0,
             "aggregatedOutput":"{\"hits\":[]}","processId":"412","source":"agent",
             "commandActions":[{"type":"read","command":"cat x.json","name":"x.json","path":"/w/x.json"}]},
            {"type":"commandExecution","id":"odd","command":"make","status":"completed","exitCode":0,"aggregatedOutput":"",
             "commandActions":[{"type":"search","command":"rg fold","query":"fold","path":"src"},{"type":"unknown","command":"make"}]}]}]"#,
    )
    .unwrap();
    projection::restore_turns(&mut r, turns, false);
    let held: Vec<_> = r
        .entries
        .iter()
        .map(|m| Record::parse(&m.body).unwrap())
        .collect();
    let part = |i: usize, kind: &str| {
        held[i]
            .parts()
            .find(|(k, _)| *k == kind)
            .map_or("", |(_, text)| text)
    };
    // Structured content is the answer. Text that says something else is
    // listed after it, and the result as returned stays for inspection.
    assert_eq!(held[0].get("result"), Some("fields"));
    assert_eq!(
        held[0].output(),
        "hits[0].title: Fold\nhits[0].score: 3\n\n[also in text]\nhits[0].title: Fold"
    );
    assert!(part(0, "raw-result").starts_with(r#"{"content":[{"type":"text""#));
    assert!(part(0, "raw-result").contains(r#""_meta":{"took":4}"#));
    // What the server put in words follows the answer it describes.
    assert_eq!(held[1].output(), "count: 1\n\n[also in text]\nOne hit.");
    // A plain answer stays the server's words. What came with it is kept
    // for inspection and stays out of the transcript.
    assert_eq!(
        (held[2].get("result"), held[2].output()),
        (None, "**One** hit.")
    );
    assert_eq!(
        part(2, "raw-detail"),
        "result.isError: false\nresult._meta.took: 4\nresult._meta.cache: warm"
    );
    assert_eq!(part(2, "raw-result"), "");
    assert_eq!(held[3].output(), "[0].id: 7");
    assert_eq!(part(3, "raw-result"), r#"[{"id":7}]"#);
    // Text that is not one JSON value is the server's own wording.
    assert_eq!(held[4].get("result"), None);
    assert_eq!(held[4].output(), "| a | b |\n[non-text content]");
    assert_eq!(held[5].output(), "ok: true");
    // A command's output is never reinterpreted, whatever it parses as.
    assert_eq!(
        (held[6].label, held[6].get("result"), held[6].output()),
        ("read x.json", None, r#"{"hits":[]}"#)
    );
    // What else an item carried is kept beside the result as returned.
    assert_eq!(
        part(0, "raw-detail"),
        "readOnlyHint: true\nresult._meta.took: 4"
    );
    assert_eq!(
        part(6, "raw-detail"),
        "processId: 412\nsource: agent\ncommandActions[0].type: read\ncommandActions[0].command: cat x.json\ncommandActions[0].name: x.json\ncommandActions[0].path: /w/x.json"
    );
    // One action Codex could not classify: no summary is better than half.
    assert_eq!(held[7].label, "make");
}

#[test]
fn text_beside_a_structured_result_is_left_out_only_where_it_repeats_it() {
    let mut r = room("a");
    let item = |id: &str, text: &str| {
        format!(
            r#"{{"type":"mcpToolCall","id":"{id}","server":"docs","tool":"count","status":"completed","arguments":{{}},"result":{{"content":[{text}],"structuredContent":{{"a":{{"x":1,"y":[1,2]}},"b":2}}}}}}"#
        )
    };
    let text = |json: &str| format!(r#"{{"type":"text","text":{}}}"#, crate::json::quote(json));
    let cases = [
        // The same value, spaced another way, is shown once.
        (
            "same",
            text("{ \"a\": {\"x\": 1, \"y\": [1, 2]},\n  \"b\": 2 }"),
            "",
        ),
        // Anything else is kept beside the answer: another order, less,
        // a member that differs, a name given twice or nothing in common.
        (
            "order",
            text(r#"{"b":2,"a":{"x":1,"y":[1,2]}}"#),
            "b: 2\na.x: 1\na.y[0]: 1\na.y[1]: 2",
        ),
        ("less", text(r#"{"a":{"x":1}}"#), "a.x: 1"),
        (
            "part",
            text(r#"{"a":{"x":1,"y":[1,2]},"b":3,"note":"kept"}"#),
            "a.x: 1\na.y[0]: 1\na.y[1]: 2\nb: 3\nnote: kept",
        ),
        (
            "twice",
            text(r#"{"a":{"x":1,"y":[1,2]},"b":2,"b":9}"#),
            "a.x: 1\na.y[0]: 1\na.y[1]: 2\nb: 2\nb: 9",
        ),
        (
            "other",
            text(r#"{"error":"quota","retry":30}"#),
            "error: quota\nretry: 30",
        ),
        ("list", text(r#"[{"x":1}]"#), "[0].x: 1"),
        // A number and prose are the server's own words, kept as written
        // in the order sent.
        ("number", text("2"), "2"),
        (
            "ellipsis",
            format!("{},{}", text("Working\n…"), text("Build failed")),
            "Working\n…\nBuild failed",
        ),
        (
            "mixed",
            format!("{},{}", text("Two found."), text(r#"{"seen":true}"#)),
            "Two found.\nseen: true",
        ),
    ];
    let items: Vec<String> = cases.iter().map(|(id, text, _)| item(id, text)).collect();
    let turns = format!(
        r#"[{{"id":"t","status":"completed","items":[{}]}}]"#,
        items.join(",")
    );
    projection::restore_turns(&mut r, Value::parse(turns.as_bytes()).unwrap(), false);
    let held: Vec<_> = r
        .entries
        .iter()
        .map(|m| Record::parse(&m.body).unwrap())
        .collect();
    let answer = "a.x: 1\na.y[0]: 1\na.y[1]: 2\nb: 2";
    for (n, (id, _, also)) in cases.iter().enumerate() {
        let expected = if also.is_empty() {
            answer.to_owned()
        } else {
            format!("{answer}\n\n[also in text]\n{also}")
        };
        assert_eq!(held[n].output(), expected, "{id}");
        assert_eq!(held[n].get("result"), Some("fields"));
    }
    assert!(held.iter().all(|record| !record.output().contains('{')));
}

#[test]
fn telling_a_repeat_has_a_fixed_cost_and_text_beside_an_answer_a_fixed_size() {
    use projection::{ALSO, COMPARE, beside};
    let json = format!(r#"{{"v":"{}"}}"#, "z".repeat(10_000));
    let answer = Value::parse(json.as_bytes()).unwrap();
    // A block is the JSON string the provider sent, read where it lies.
    let quoted = [
        format!("  {}  ", json.replace(':', " : ")),
        json.clone(),
        r#"{"other":1}"#.to_owned(),
        "No change.".to_owned(),
        "{not json".to_owned(),
    ]
    .map(|text| crate::json::quote(&text));
    let block = |n: usize| Some(Value::parse(quoted[n].as_bytes()).unwrap());
    let cost = quoted[0].len() + json.len();
    // A repeat costs the bytes of both and nothing is added for it.
    let (mut work, mut extra) = (COMPARE, String::new());
    beside(answer, block(0), &mut work, &mut extra);
    assert_eq!((work, extra.as_str()), (COMPARE - cost, ""));
    // With the allowance one byte short, the same repeat is not read. It
    // is kept as written, within the shared size, and says it was cut.
    let mut work = cost - 1;
    beside(answer, block(0), &mut work, &mut extra);
    assert_eq!(work, cost - 1);
    assert_eq!(extra.len(), ALSO + "\n…".len());
    assert!(extra.starts_with(r#"  {"v" : "zzz"#) && extra.ends_with("z\n…"));
    // Later blocks add nothing and are neither parsed nor compared.
    let before = (work, extra.clone());
    beside(answer, block(1), &mut work, &mut extra);
    beside(answer, block(2), &mut work, &mut extra);
    beside(answer, block(3), &mut work, &mut extra);
    assert_eq!((work, extra), before);
    // Prose is kept as written and is not compared. Text that only looks
    // like JSON is read once and kept the same way.
    let (mut work, mut extra) = (COMPARE, String::new());
    beside(answer, block(3), &mut work, &mut extra);
    assert_eq!((work, extra.as_str()), (COMPARE, "No change."));
    beside(answer, block(4), &mut work, &mut extra);
    assert_eq!(work, COMPARE - quoted[4].len() - json.len());
    assert_eq!(extra, "No change.\n{not json");

    // Seven repeats of a 10 KiB answer: three are read and left out, the
    // fourth is past the allowance and the rest find no room.
    let mut r = room("a");
    let block = format!(r#"{{"type":"text","text":{}}}"#, crate::json::quote(&json));
    let turns = format!(
        r#"[{{"id":"t","status":"completed","items":[{{"type":"mcpToolCall","id":"big","server":"s","tool":"t","status":"completed","arguments":{{}},"result":{{"content":[{}],"structuredContent":{json}}}}}]}}]"#,
        [block.as_str(); 7].join(",")
    );
    projection::restore_turns(&mut r, Value::parse(turns.as_bytes()).unwrap(), false);
    let record = Record::parse(&r.entries[0].body).unwrap();
    let (listed, also) = record.output().split_once("\n\n[also in text]\n").unwrap();
    assert_eq!(listed.len(), "v: ".len() + 10_000);
    assert_eq!(also.len(), ALSO + "\n…".len());
    assert!(also.starts_with(r#"{"v":"zzz"#) && also.ends_with("z\n…"));
}

#[test]
fn non_text_blocks_share_the_limit_and_the_single_cut_mark() {
    let image = r#"{"type":"image","data":"AA==","mimeType":"image/png"}"#;
    let images = [image; 500].join(",");
    for first in [
        String::new(),
        "x".repeat(projection::ALSO),
        "é".repeat(projection::ALSO),
        format!(r#"{{"log":"{}"}}"#, "x".repeat(projection::ALSO)),
    ] {
        let item = format!(
            r#"{{"type":"mcpToolCall","id":"mixed","server":"s","tool":"t","status":"completed","arguments":{{}},"result":{{"content":[{{"type":"text","text":{}}},{images}],"structuredContent":{{"ok":true}}}}}}"#,
            crate::json::quote(&first)
        );
        let page = projection::render_item(Value::parse(item.as_bytes()).unwrap(), true).unwrap();
        let output = Record::parse(&page.1).unwrap().output();
        let also = output.strip_prefix("ok: true\n\n[also in text]\n").unwrap();
        assert!(
            also.len() <= projection::ALSO + "\n…".len(),
            "{}",
            also.len()
        );
        assert!(also.ends_with("\n…"));
        assert_eq!(also.matches('…').count(), 1);
    }
}

#[test]
fn nothing_sent_beside_a_structured_answer_can_crowd_it_out() {
    // A 2 KiB answer under 300 KiB of prose, a different JSON block and a
    // closing remark. The answer leads and is whole. Everything else shares
    // one allowance, is cut on a character and says so.
    let answer = format!(
        r#"{{"total":40,"rows":[{}]}}"#,
        (0..40)
            .map(|n| format!(r#"{{"id":{n},"name":"row {n} of the answer"}}"#))
            .collect::<Vec<_>>()
            .join(",")
    );
    let text = |words: &str| format!(r#"{{"type":"text","text":{}}}"#, crate::json::quote(words));
    let prose = "Résumé of the search.\n".repeat(13_000);
    let item = format!(
        r#"{{"type":"mcpToolCall","id":"big","server":"s","tool":"t","status":"completed","arguments":{{}},"result":{{"content":[{},{},{}],"structuredContent":{answer},"_meta":{{"pad":"{}"}}}}}}"#,
        text(&prose),
        text(r#"{"total":41}"#),
        text("Done."),
        "m".repeat(200_000),
    );
    assert!(item.len() > 500_000);
    let mut listed = String::new();
    crate::json::fields(
        &mut listed,
        Value::parse(answer.as_bytes()).unwrap(),
        &[],
        usize::MAX,
    );
    let check = |body: &str| {
        let record = Record::parse(body).unwrap();
        let (first, also) = record.output().split_once("\n\n[also in text]\n").unwrap();
        assert_eq!(first, listed);
        assert!(also.starts_with("Résumé of the search.\nRésumé") && also.ends_with("\n…"));
        assert!(
            also.len() <= projection::ALSO + "\n…".len(),
            "{}",
            also.len()
        );
        assert!(!also.contains("total") && !also.contains("Done."));
        // The result as returned is kept from its start and says it was cut.
        let raw = record
            .parts()
            .find(|(kind, _)| *kind == "raw-result")
            .unwrap()
            .1;
        assert!(raw.starts_with(r#"{"content":[{"type":"text","text":"R"#));
        assert!(
            raw.len() <= 4096 + 16 && raw.ends_with("… [clipped]"),
            "{}",
            raw.len()
        );
        body.len()
    };
    // A history page has no item limit of its own, so these are the
    // projection's own bounds: the answer, 8 KiB beside it and the sections.
    let page = projection::render_item(Value::parse(item.as_bytes()).unwrap(), true).unwrap();
    assert!(check(&page.1) < listed.len() + projection::ALSO + 6 * 1024);
    let mut r = room("a");
    let turns = format!(r#"[{{"id":"t","status":"completed","items":[{item}]}}]"#);
    projection::restore_turns(&mut r, Value::parse(turns.as_bytes()).unwrap(), false);
    check(&r.entries[0].body);

    // An answer that is mostly line breaks is listed within the output
    // limit, not at three bytes for each break.
    let lines = format!(r#"{{"log":"{}"}}"#, "a\\n".repeat(30_000));
    let item = format!(
        r#"{{"type":"mcpToolCall","id":"log","server":"s","tool":"t","status":"completed","arguments":{{}},"result":{{"content":[],"structuredContent":{lines}}}}}"#
    );
    let page = projection::render_item(Value::parse(item.as_bytes()).unwrap(), true).unwrap();
    let output = Record::parse(&page.1).unwrap().output();
    assert!(output.starts_with("log:\n  a\n  a\n") && output.ends_with("\n…"));
    assert!(
        output.len() <= data::activity::OUTPUT + "\n…".len(),
        "{}",
        output.len()
    );
}

#[test]
fn restored_calls_keep_their_turn_time_and_say_what_never_finished() {
    let mut r = room("a");
    let turns = Value::parse(
        br#"[{"id":"old","status":"completed","startedAt":1735689600,"items":[
            {"type":"commandExecution","id":"c","command":"ls","cwd":"/w","status":"completed","exitCode":0,"aggregatedOutput":"a.rs"},
            {"type":"mcpToolCall","id":"m","server":"docs","tool":"search","status":"inProgress","arguments":{"q":"fold"}},
            {"type":"agentMessage","id":"said","text":"Done"}]},
          {"id":"live","status":"inProgress","startedAt":1735689700,"items":[
            {"type":"commandExecution","id":"c","command":"sleep 9","status":"inProgress"}]}]"#,
    )
    .unwrap();
    projection::restore_turns(&mut r, turns, false);
    let held = records(&r);
    assert_eq!(held.len(), 4);
    assert_eq!(
        held[0].2,
        "Shell  ls\n\tstatus completed\tcall c\texit 0\tpart command 1\tpart fields 1\nls\ncwd: /w\na.rs"
    );
    assert!(
        held[1]
            .2
            .starts_with("docs / search  q: fold\n\tstatus no-result\tcall m\t"),
        "{}",
        held[1].2
    );
    assert!(held[1].2.contains(r#"{"q":"fold"}"#));
    // The same ID in the turn still running is its own call, still waiting.
    assert!(
        held[3]
            .2
            .starts_with("Shell  sleep 9\n\tstatus running\tcall c\t")
    );
    assert_eq!(r.entries[0].observed, 1735689600);
    assert_eq!(r.entries[1].observed, 1735689600);
    assert_eq!(r.entries[3].observed, 1735689700);
    assert_eq!(r.turn, "live");
}
