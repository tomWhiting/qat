//! Members held from an earlier scan are rechecked by the later scan's own
//! grammar traversal. The verdicts must equal an independent walk of the
//! finished input, and the scan's own result must not change.
use lodestone_json::{
    Error, Held, Key, KeyHit,
    KeyOrder::{self, First, Last},
    KeyScan, Value,
};
use std::ops::Range;

fn name(text: &str) -> Key {
    let mut key = Key::default();
    key.replace(text).expect("short name");
    key
}

/// Each `%` is the six-byte escape of `i`. Spelled at run time so no tool
/// decodes it on the way into this file.
fn doc(text: &str) -> Vec<u8> {
    let escaped = text.replace('%', concat!("\\", "u0069"));
    assert_eq!(text.contains('%'), escaped.contains('\\'), "{text}");
    escaped.into_bytes()
}

// The borrowed walker rescans validated subtrees. Its child boundaries are
// independent of the streaming observer's callbacks.
#[expect(
    clippy::disallowed_types,
    reason = "test oracle collects every member of a short fixture"
)]
fn walk(node: Value<'_>, name: &str, hits: &mut Vec<KeyHit>) {
    for child in node.children() {
        if let Some(key) = child.key
            && key.equals_str(name)
        {
            let quoted = key.span();
            hits.push(KeyHit {
                key: quoted.start + 1..quoted.end - 1,
                value: child.value.span(),
            });
        }
        walk(child.value, name, hits);
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "test oracle collects every member of a short fixture"
)]
fn members(data: &[u8], name: &str) -> Vec<KeyHit> {
    let mut hits = Vec::new();
    walk(Value::parse(data).expect("valid fixture"), name, &mut hits);
    hits
}

type Pair = (&'static str, KeyHit);

/// The scan's result and the verdicts, fed in two chunks cut at `cut`.
fn held(
    data: &[u8],
    query: (&str, Range<u64>, KeyOrder),
    pairs: [Option<&Pair>; 2],
    cut: usize,
) -> Result<(Option<KeyHit>, [Option<bool>; 2]), Error> {
    let key = name(query.0);
    let names = pairs.map(|p| p.map(|(n, _)| name(n)));
    let mut set = Held::default();
    for (slot, pair) in pairs.iter().enumerate() {
        if let Some((_, hit)) = pair {
            set.hold(slot, hit.clone());
        }
    }
    let mut scan = KeyScan::new(query.1, query.2);
    for part in [&data[..cut], &[], &data[cut..]] {
        scan.feed_held(&key, &mut set, [names[0].as_ref(), names[1].as_ref()], part)?;
    }
    scan.finish_held(set)
}

/// The same scan without held members.
fn plain(data: &[u8], query: (&str, Range<u64>, KeyOrder)) -> Option<KeyHit> {
    let mut scan = KeyScan::new(query.1, query.2);
    scan.feed(&name(query.0), data).expect("valid");
    scan.finish_member().expect("complete")
}

#[test]
fn nested_pairs_match_an_independent_walk_at_every_split() {
    // An earlier version and its edits. The held pairs come from the
    // earlier version: an outer member containing the inner one, an
    // escaped spelling, a sibling and a key in a later array.
    let before = doc(r#"{"id":{"id":1,"k":[{"id":2}]},"x":"id","%d":3,"id":4}"#);
    let edits = [
        // Unchanged.
        r#"{"id":{"id":1,"k":[{"id":2}]},"x":"id","%d":3,"id":4}"#,
        // The inner member renamed: the outer one is unchanged.
        r#"{"id":{"ix":1,"k":[{"id":2}]},"x":"id","%d":3,"id":4}"#,
        // The outer member renamed: the nested ones are unchanged.
        r#"{"ix":{"id":1,"k":[{"id":2}]},"x":"id","%d":3,"id":4}"#,
        // The escaped key's last byte renamed.
        r#"{"id":{"id":1,"k":[{"id":2}]},"x":"id","%x":3,"id":4}"#,
        // A value of the same length changed in kind: an outer value span
        // is unchanged, its inner member is now a string.
        r#"{"id":{"id":1,"k":["id\":2"]},"x":"id","%d":3,"id":4}"#,
        // Padding inside the array moves the end of the outer value. Every
        // later offset is restored by a shorter string.
        r#"{"id":{"id":1,"k":[{"id":2} ]},"x":"i","%d":3,"id":4}"#,
        // Keys and values exchanged at the same offsets.
        r#"{"id":{"id":1,"k":[{"id":2}]},"id":"x","%d":3,"id":4}"#,
    ];
    let earlier = members(&before, "id");
    assert_eq!(earlier.len(), 5, "outer, inner, nested, escaped, last");
    let pairs: Vec<Pair> = earlier.into_iter().map(|h| ("id", h)).collect();
    let (mut kept, mut refuted) = (0, 0);
    for edit in edits {
        let data = doc(edit);
        assert_eq!(data.len(), before.len(), "{edit}");
        let now = members(&data, "id");
        let queries = [
            ("id", 0..data.len() as u64, First),
            ("id", 0..data.len() as u64, Last),
            ("id", 3..30, First),
            ("x", 0..data.len() as u64, First),
            ("k", 0..1, Last),
        ];
        for a in 0..pairs.len() {
            for b in a..=pairs.len() {
                let set = [Some(&pairs[a]), pairs.get(b).filter(|_| b != a)];
                let want = set.map(|p| p.map(|(_, h)| now.contains(h)));
                for query in &queries {
                    let scan = plain(&data, query.clone());
                    for cut in 0..=data.len() {
                        let got = held(&data, query.clone(), set, cut);
                        assert_eq!(
                            got,
                            Ok((scan.clone(), want)),
                            "{edit} {query:?} {a} {b} {cut}"
                        );
                    }
                }
                for verdict in want.into_iter().flatten() {
                    if verdict {
                        kept += 1;
                    } else {
                        refuted += 1;
                    }
                }
            }
        }
    }
    assert!(kept > 0 && refuted > 0, "{kept} kept, {refuted} refuted");
}

#[test]
fn an_escaped_key_split_anywhere_is_still_the_same_member() {
    // Splits fall inside the escape, between surrogate halves and in the
    // closing quote. A sibling with the same decoded name follows.
    let data = r#"{"🦀":[1],"🦀":2,"%d":{"%d":0}}"#;
    let data = doc(data);
    let crab = members(&data, "🦀");
    let id = members(&data, "id");
    assert_eq!((crab.len(), id.len()), (2, 2));
    let set: [Pair; 2] = [("🦀", crab[0].clone()), ("id", id[1].clone())];
    let other = KeyHit {
        key: crab[1].key.clone(),
        value: crab[0].value.clone(),
    };
    let wrong: [Pair; 2] = [("🦀", other), ("i", id[1].clone())];
    let query = ("🦀", 0..data.len() as u64, Last);
    for cut in 0..=data.len() {
        assert_eq!(
            held(&data, query.clone(), [Some(&set[0]), Some(&set[1])], cut),
            Ok((Some(crab[1].clone()), [Some(true), Some(true)])),
            "{cut}"
        );
        // A sibling's key with the first value, and a prefix of the name.
        assert_eq!(
            held(
                &data,
                query.clone(),
                [Some(&wrong[0]), Some(&wrong[1])],
                cut
            ),
            Ok((Some(crab[1].clone()), [Some(false), Some(false)])),
            "{cut}"
        );
    }
}

#[test]
fn invalid_tails_give_no_result_or_verdict() {
    let pair: Pair = (
        "id",
        KeyHit {
            key: 2..4,
            value: 6..7,
        },
    );
    for tail in ["!", ",", "}", " {", "\"", ""] {
        let data = format!(r#"{{"id":1{}"#, if tail.is_empty() { "" } else { "}" }) + tail;
        let data = data.as_bytes();
        for cut in 0..=data.len() {
            let got = held(data, ("id", 0..9, First), [Some(&pair), Some(&pair)], cut);
            assert!(
                matches!(got, Err(Error::Syntax(_))),
                "{tail:?} {cut} {got:?}"
            );
        }
    }
    // An error persists through later feeds and the finish.
    let key = name("id");
    let mut set = Held::default();
    set.hold(0, pair.1);
    let mut scan = KeyScan::new(0..9, First);
    let names = [Some(&key), None];
    scan.feed_held(&key, &mut set, names, br#"{"id":1}"#)
        .expect("valid prefix");
    assert_eq!(
        scan.feed_held(&key, &mut set, names, b"!"),
        Err(Error::Syntax(8))
    );
    assert_eq!(
        scan.feed_held(&key, &mut set, names, b" "),
        Err(Error::Syntax(8))
    );
    assert_eq!(scan.finish_held(set), Err(Error::Syntax(8)));
}

#[test]
fn an_abandoned_name_leaves_that_slot_without_a_verdict() {
    let data = br#"{"ix":1,"id":2}"#;
    let key = name("id");
    let refuted = KeyHit {
        key: 2..4,
        value: 6..7,
    };
    let kept = KeyHit {
        key: 9..11,
        value: 13..14,
    };
    for cut in 0..=data.len() {
        let mut set = Held::default();
        set.hold(0, refuted.clone());
        set.hold(1, kept.clone());
        let mut scan = KeyScan::new(0..2, First);
        scan.feed_held(&key, &mut set, [Some(&key); 2], &data[..cut])
            .expect("valid prefix");
        // Slot 0's name goes away. Restoring it later cannot revive it.
        scan.feed_held(&key, &mut set, [None, Some(&key)], &[])
            .expect("nothing fed");
        assert!(set.pair(0).is_none() && set.pair(1) == Some(&kept));
        scan.feed_held(&key, &mut set, [Some(&key); 2], &data[cut..])
            .expect("valid suffix");
        assert_eq!(
            scan.finish_held(set),
            Ok((None, [None, Some(true)])),
            "{cut}"
        );
    }
    // Nothing held, or held but never named: no verdict.
    let mut scan = KeyScan::new(0..20, First);
    scan.feed_held(&key, &mut Held::default(), [None; 2], data)
        .expect("valid");
    assert_eq!(
        scan.finish_held(Held::default()),
        Ok((Some(kept), [None; 2]))
    );
}

#[test]
#[should_panic(expected = "first byte")]
fn a_member_cannot_join_a_scan_in_progress() {
    let key = name("id");
    let mut set = Held::default();
    let mut scan = KeyScan::new(0..9, First);
    scan.feed_held(&key, &mut set, [None; 2], b"{")
        .expect("valid prefix");
    set.hold(
        0,
        KeyHit {
            key: 2..4,
            value: 6..7,
        },
    );
}

#[test]
fn a_recheck_has_no_grammar_of_its_own() {
    // The grammar's container stack dominates a scan. A held set is a
    // small fraction of it, so holding cannot add a second traversal state.
    let scan = size_of::<KeyScan>();
    let set = size_of::<Held>();
    assert!(scan > lodestone_json::DEPTH, "{scan}");
    assert!(4 * set < scan, "{set} of {scan}");
}
