use super::*;
use std::fmt::Write as _;

#[test]
#[expect(
    clippy::disallowed_types,
    reason = "one generated envelope with placeholder values per method"
)]
fn every_declared_control_is_classified() {
    let mut sent = 0;
    for m in METHODS {
        let mut fields = String::from("{");
        for (index, name) in m.required.iter().enumerate() {
            if index > 0 {
                fields.push(',');
            }
            write!(fields, "{}:null", quote(name)).unwrap();
        }
        fields.push('}');
        let raw = request("abcd", m.name, &fields);
        if !m.outbound() {
            assert!(raw.is_err());
            continue;
        }
        sent += 1;
        let raw = raw.unwrap();
        let v = object(&raw).unwrap();
        assert_eq!(v.text("type"), "control_request");
        assert_eq!(v.text("request_id"), "abcd");
        assert_eq!(v.get("request").unwrap().text("subtype"), m.name);
        if !m.required.is_empty() {
            assert!(request("x", m.name, "{}").is_err());
        }
    }
    assert_eq!(sent, 36);
    assert!(!method("set_color").unwrap().outbound());
}

#[test]
#[expect(
    clippy::disallowed_macros,
    reason = "one synthetic event header per SDK variant"
)]
fn message_discriminators_cover_the_union() {
    for (kind, sub, sdk) in MESSAGES {
        let line = format!(
            r#"{{"type":"{kind}","subtype":"{sub}","isReplay":{}}}"#,
            *sdk == names::SDK_USER_MESSAGE_REPLAY
        );
        let frame = parse(&line).unwrap();
        assert_eq!(frame.descriptor().unwrap().name, *sdk);
    }
    assert_eq!(
        METHODS
            .iter()
            .filter(|m| m.direction == Direction::Event)
            .count(),
        41
    );
    assert!(
        parse(r#"{"type":"future"}"#)
            .unwrap()
            .descriptor()
            .is_none()
    );
}

#[test]
fn callbacks_and_control_responses_preserve_opaque_ids() {
    let id = "request \"7\"";
    let line = reply(id, Ok(r#"{"x":true}"#)).unwrap();
    let frame = parse(&line).unwrap();
    assert_eq!(frame.kind, Kind::Reply);
    assert_eq!(frame.id, id);
    assert_eq!(frame.body.raw(), br#"{"x":true}"#);
    let line = reply(id, Err("no\nthanks")).unwrap();
    assert_eq!(parse(&line).unwrap().kind, Kind::Error);
    assert!(reply(id, Ok("{}\n{}")).is_err());
    assert!(request("q", "get_usage", r#"{"sub\u0074ype":"set_model"}"#).is_err());
    assert!(parse(r#"{"type":"control_response","response":{"subtype":"success"}}"#).is_err());
    let msg = user_text("hello\nthere").unwrap();
    assert_eq!(
        parse(&msg).unwrap().descriptor().unwrap().name,
        names::SDK_USER_MESSAGE
    );
    let named = user_message("hello", "id\"1").unwrap();
    assert_eq!(parse(&named).unwrap().raw.text("uuid"), "id\"1");
    assert!(!msg.contains("uuid"));
    assert!(user_message("hello", "bad\nid").is_err());
}
