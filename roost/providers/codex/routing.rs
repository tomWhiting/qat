use super::*;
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
