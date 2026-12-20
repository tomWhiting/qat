//! Typed codecs through the public API, with a hand-written struct standing
//! in for generated code.

use ferry_rt::{
    CodecError, Cx, Decode, DecodeError, Encode, Json, Map, Note, NoteKind, Nullable, Number,
    decode_bytes,
};

fn parse(text: &str) -> Json {
    Json::parse(text.as_bytes()).expect(text)
}

fn decode<T: Decode>(text: &str) -> Result<T, DecodeError> {
    T::decode(&parse(text), &mut Cx::new())
}

fn failure(pointer: &str, expected: &'static str, found: &str) -> DecodeError {
    DecodeError {
        pointer: pointer.to_owned(),
        expected,
        found: found.to_owned(),
    }
}

/// The shape generated code takes: a required member, a member that may be
/// absent, a member that may be null, one that may be either, and the members
/// the type does not declare.
#[derive(Debug, Clone, PartialEq)]
struct Item {
    id: String,
    count: Option<i64>,
    label: Nullable<String>,
    note: Option<Nullable<String>>,
    extra: Map<Json>,
}

impl Encode for Item {
    fn encode(&self) -> Json {
        let mut members = vec![("id".to_owned(), self.id.encode())];
        if let Some(count) = &self.count {
            members.push(("count".to_owned(), count.encode()));
        }
        members.push(("label".to_owned(), self.label.encode()));
        if let Some(note) = &self.note {
            members.push(("note".to_owned(), note.encode()));
        }
        members.extend(self.extra.iter().cloned());
        Json::Object(members)
    }
}

impl Decode for Item {
    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError> {
        let Json::Object(members) = value else {
            return Err(cx.error("object", value));
        };
        let (mut id, mut count, mut label, mut note, mut extra) =
            (None, None, None, None, Vec::new());
        for (key, member) in members {
            cx.push_key(key);
            match key.as_str() {
                "id" => id = Some(String::decode(member, cx)?),
                "count" => count = Some(i64::decode(member, cx)?),
                "label" => label = Some(Nullable::decode(member, cx)?),
                "note" => note = Some(Nullable::decode(member, cx)?),
                _ => {
                    cx.note(NoteKind::UnknownMember, key);
                    extra.push((key.clone(), member.clone()));
                }
            }
            cx.pop();
        }
        Ok(Item {
            id: id.ok_or_else(|| cx.missing("id"))?,
            count,
            label: label.ok_or_else(|| cx.missing("label"))?,
            note,
            extra,
        })
    }
}

#[test]
fn absent_and_null_are_distinct_in_both_directions() {
    let cases = [
        r#"{"id":"a","label":null}"#,
        r#"{"id":"a","count":3,"label":"l","note":null}"#,
        r#"{"id":"a","label":"l","note":"n"}"#,
    ];
    for text in cases {
        let item: Item = decode(text).expect(text);
        assert_eq!(item.encode().to_text(), text);
    }
    let item: Item = decode(cases[1]).expect("decodes");
    assert_eq!(item.count, Some(3));
    assert_eq!(item.label, Nullable::Value("l".to_owned()));
    assert_eq!(item.note, Some(Nullable::Null));
    let item: Item = decode(cases[0]).expect("decodes");
    assert_eq!(
        (item.count, item.label, item.note),
        (None, Nullable::Null, None)
    );
    // Null where only absence is allowed, and absence where null is required, both fail.
    assert_eq!(
        decode::<Item>(r#"{"id":"a","count":null,"label":null}"#),
        Err(failure("/count", "integer", "null"))
    );
    assert_eq!(
        decode::<Item>(r#"{"id":"a"}"#),
        Err(failure("/label", "label", "nothing"))
    );
}

#[test]
fn undeclared_members_are_kept_and_noted_with_pointers() {
    let text = r#"[{"id":"a","label":null},{"id":"b","label":null,"new/key":{"x":1},"~t":2}]"#;
    let (items, notes): (Vec<Item>, Vec<Note>) = decode_bytes(text.as_bytes()).expect("decodes");
    assert_eq!(items.encode().to_text(), text);
    assert_eq!(items[1].extra.len(), 2);
    let note = |pointer: &str, detail: &str| Note {
        kind: NoteKind::UnknownMember,
        pointer: pointer.to_owned(),
        detail: detail.to_owned(),
    };
    assert_eq!(
        notes,
        [note("/1/new~1key", "new/key"), note("/1/~0t", "~t")]
    );
}

#[test]
fn errors_name_the_location_expected_and_found() {
    assert_eq!(decode::<Item>("[]"), Err(failure("", "object", "array")));
    assert_eq!(
        decode::<Vec<Item>>(r#"[{"id":"a","label":null},{"id":7,"label":null}]"#),
        Err(failure("/1/id", "string", "number"))
    );
    assert_eq!(
        decode::<Vec<Item>>(r#"[{"label":null}]"#),
        Err(failure("/0/id", "id", "nothing"))
    );
    assert_eq!(
        decode::<Map<Vec<bool>>>(r#"{"a":[true],"b/c":[true,"no"]}"#),
        Err(failure("/b~1c/1", "boolean", "string"))
    );
    let error = decode::<Vec<Item>>(r#"[{"id":7,"label":null}]"#).expect_err("fails");
    assert_eq!(error.to_string(), "expected string at /0/id, found number");
    let error = decode::<String>("1").expect_err("fails");
    assert_eq!(
        error.to_string(),
        "expected string at the root, found number"
    );
}

#[test]
fn the_context_tracks_location_and_notes() {
    let mut cx = Cx::new();
    assert_eq!(cx.pointer(), "");
    cx.push_key("a/b");
    cx.push_index(12);
    cx.push_key("");
    assert_eq!(cx.pointer(), "/a~1b/12/");
    cx.note(NoteKind::UnknownVariant, "kind=new");
    cx.pop();
    assert_eq!(cx.pointer(), "/a~1b/12");
    assert_eq!(
        cx.missing("m~n"),
        failure("/a~1b/12/m~0n", "m~n", "nothing")
    );
    assert_eq!(
        cx.error("string", &Json::Null),
        failure("/a~1b/12", "string", "null")
    );
    cx.pop();
    cx.pop();
    cx.pop();
    assert_eq!(cx.pointer(), "");
    assert_eq!(
        cx.notes(),
        [Note {
            kind: NoteKind::UnknownVariant,
            pointer: "/a~1b/12/".to_owned(),
            detail: "kind=new".to_owned(),
        }]
    );
}

#[test]
fn scalars_round_trip() {
    assert_eq!(decode::<String>(r#""é""#), Ok("é".to_owned()));
    assert_eq!(decode::<bool>("true"), Ok(true));
    assert_eq!(decode::<bool>("0"), Err(failure("", "boolean", "number")));
    assert_eq!(decode::<i64>("-9223372036854775808"), Ok(i64::MIN));
    assert_eq!(decode::<i64>("1e3"), Ok(1000));
    assert_eq!(decode::<i64>("1.5"), Err(failure("", "integer", "number")));
    assert_eq!(
        decode::<i64>("9223372036854775808"),
        Err(failure("", "integer", "number"))
    );
    assert_eq!(
        decode::<i64>(r#""1""#),
        Err(failure("", "integer", "string"))
    );
    assert_eq!(decode::<f64>("1.5"), Ok(1.5));
    assert_eq!(decode::<f64>("9007199254740993"), Ok(9007199254740992.0));
    assert_eq!(decode::<f64>("1E400"), Ok(f64::INFINITY));
    assert_eq!(decode::<f64>("null"), Err(failure("", "number", "null")));
    assert_eq!("s".to_owned().encode(), Json::String("s".to_owned()));
    assert_eq!(false.encode().to_text(), "false");
    assert_eq!((-7i64).encode().to_text(), "-7");
    assert_eq!(1e21f64.encode().to_text(), "1e+21");
    assert_eq!(0.1f64.encode().to_text(), "0.1");
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(value.encode(), Json::Null);
    }
}

#[test]
fn containers_round_trip() {
    let text = r#"{"b":[1,null],"a":[],"b":[2]}"#;
    let map: Map<Vec<Nullable<i64>>> = decode(text).expect("decodes");
    assert_eq!(
        map[0],
        ("b".to_owned(), vec![Nullable::Value(1), Nullable::Null])
    );
    assert_eq!(map.len(), 3);
    assert_eq!(map.encode().to_text(), text);
    assert_eq!(
        decode::<Map<i64>>("[]"),
        Err(failure("", "object", "array"))
    );
    assert_eq!(
        decode::<Vec<i64>>("{}"),
        Err(failure("", "array", "object"))
    );

    let boxed: Box<Vec<String>> = decode(r#"["x"]"#).expect("decodes");
    assert_eq!(boxed.encode().to_text(), r#"["x"]"#);

    let raw: Json = decode(r#"{"n":1.50,"n":[true]}"#).expect("decodes");
    assert_eq!(raw.encode().to_text(), r#"{"n":1.50,"n":[true]}"#);
    assert_eq!(
        raw.get("n"),
        Some(&Json::Number(Number::parse("1.50").expect("number")))
    );
}

#[test]
fn nullable_converts_to_and_from_option() {
    let value = Nullable::Value(3);
    assert_eq!(value.as_ref(), Nullable::Value(&3));
    assert_eq!(value.into_option(), Some(3));
    assert_eq!(Nullable::<i64>::Null.as_ref(), Nullable::Null);
    assert_eq!(Nullable::<i64>::Null.into_option(), None);
    assert_eq!(Nullable::from(Some(1)), Nullable::Value(1));
    assert_eq!(Nullable::<i64>::from(None), Nullable::Null);
}

#[test]
fn decode_bytes_separates_syntax_from_shape() {
    match decode_bytes::<Vec<i64>>(b"[1,") {
        Err(CodecError::Json(error)) => {
            assert_eq!(error.offset, 3);
            assert_eq!(
                CodecError::Json(error).to_string(),
                "invalid JSON at byte 3: unexpected end of input"
            );
        }
        other => panic!("expected a syntax error, got {other:?}"),
    }
    let error = decode_bytes::<Vec<i64>>(b"[1,\"x\"]").expect_err("fails");
    assert_eq!(
        error,
        CodecError::Decode(failure("/1", "integer", "string"))
    );
    assert_eq!(error.to_string(), "expected integer at /1, found string");
    assert_eq!(
        decode_bytes::<Vec<i64>>(b" [1, 2] "),
        Ok((vec![1, 2], Vec::new()))
    );
}
