use super::*;
use keys::{Compare, Keys};
use lodestone_jq::{Error, Output};
use std::ops::Range;

fn origin(output: Output<'_>) -> (Option<Range<u64>>, &[u8]) {
    (
        match output {
            Output::Null => None,
            Output::Source(v) => Some(v.span()),
        },
        output.raw(),
    )
}

fn compare(query: &Query<'_>, v: Value<'_>, keys: &impl Keys, limits: Limits, interrupt: bool) {
    let plan = query.lower().unwrap();
    let mut base = query.run(v, limits);
    let mut fast = Fused::new(&plan, keys, v, limits);
    let mut polls = 0;
    let mut outputs = 0;
    loop {
        let expected = base.pull(|| false).map(|o| o.map(origin));
        let actual = fast
            .pull(|| {
                polls += 1;
                false
            })
            .map(|o| o.map(origin));
        assert_eq!(actual, expected, "{limits:?}");
        assert_eq!(fast.remaining_work(), base.remaining_work(), "{limits:?}");
        if !matches!(actual, Ok(Some(_))) {
            break;
        }
        outputs += 1;
        assert!(outputs <= v.raw().len());
    }
    assert!(matches!(fast.pull(|| panic!("closed")), Ok(None)));
    if !interrupt {
        return;
    }
    for stop in 1..=polls {
        let mut base = query.run(v, limits);
        let mut fast = Fused::new(&plan, keys, v, limits);
        let mut seen = 0;
        for _ in 0..=outputs {
            let r = fast
                .pull(|| {
                    seen += 1;
                    seen >= stop
                })
                .map(|o| o.map(origin));
            if seen >= stop {
                assert_eq!(seen, stop);
                assert_eq!(r, Err(Error::Cancelled));
                assert!(matches!(fast.pull(|| panic!("after cancel")), Ok(None)));
                break;
            }
            assert_eq!(r, base.pull(|| false).map(|o| o.map(origin)));
            assert_eq!(fast.remaining_work(), base.remaining_work());
        }
        assert_eq!(seen, stop);
    }
}

fn exercise(filter: &str, record: &str) {
    let q = Query::compile(filter).unwrap();
    let plan = q.lower().unwrap();
    let v = Value::parse(record.as_bytes()).unwrap();
    compare(&q, v, &Decoded, Limits::default(), true);
    compare(&q, v, &flat::Flat, Limits::default(), true);
    #[cfg(native)]
    compare(&q, v, &tier::Tier::new(&plan, 0), Limits::default(), true);
    let Some(pair) = constants(&plan) else { return };
    #[cfg(native)]
    let native = Native::new(pair).expect("executable page refused");
    #[cfg(native)]
    let tier = tier::Tier::new(&plan, 0);
    let check = |limits, interrupt| {
        compare(&q, v, &flat::Flat, limits, false);
        compare(
            &q,
            v,
            &keys::Hybrid::<_, 128>(&flat::Flat),
            limits,
            interrupt,
        );
        compare(
            &q,
            v,
            &keys::Hybrid::<_, 128, true>(&flat::Flat),
            limits,
            interrupt,
        );
        #[cfg(native)]
        if let Some(direct) = native::Direct::new(&plan) {
            compare(&q, v, &keys::Hybrid::<_, 128>(&direct), limits, interrupt);
            compare(
                &q,
                v,
                &keys::Hybrid::<_, 128, true>(&direct),
                limits,
                interrupt,
            );
            compare(&q, v, &keys::Hybrid::<_, 4096>(&direct), limits, false);
        }
        #[cfg(native)]
        compare(&q, v, &tier, limits, false);
        compare(&q, v, &pair, limits, interrupt);
        #[cfg(native)]
        compare(&q, v, &native, limits, interrupt);
    };
    let limits = Limits::default();
    check(limits, true);
    let mut run = q.run(v, limits);
    let n = run.by_ref().filter(Result::is_ok).count();
    let spent = limits.work - run.remaining_work();
    for input_bytes in [v.raw().len() - 1, v.raw().len()] {
        check(
            Limits {
                input_bytes,
                ..limits
            },
            false,
        );
    }
    for outputs in [n.saturating_sub(1), n] {
        check(Limits { outputs, ..limits }, false);
    }
    if spent < 2048 {
        for work in 0..=spent {
            check(Limits { work, ..limits }, false);
        }
    } else {
        for work in [spent - 1, spent] {
            check(Limits { work, ..limits }, false);
        }
    }
}

#[test]
fn boundaries() {
    for doc in [
        "null",
        "1",
        "[]",
        "{}",
        r#"{"messages":null}"#,
        r#"{"messages":{}}"#,
        r#"{"messages":[]}"#,
        r#" {"messages":[null,{},false]}"#,
        r#"{"messages":[{"role":false},{"role":null},{"role":"assistant"},{"role":"assistant","content":null},7]}"#,
    ] {
        exercise(FILTER, doc)
    }
    exercise(
        r#" .x[]|select(.a=="")|.a"#,
        r#"{"x":[{"a":""},{"a":"x","a":""},1]}"#,
    );
    exercise(
        r#".x[]|select(.abcdefgh=="⚙")|.y"#,
        r#"{"x":[{"abcdefgh":"⚙","y":1},{"abcdefg":"⚙","y":2},{"abcdefgh\u0000":"⚙"}]}"#,
    );
    exercise(
        r#".x[]|select(.a=="x")|.long_name"#,
        r#"{"x":[{"a":"x","long_name":2}]}"#,
    );
}
#[test]
fn object_resumption_keeps_order_work_and_cancellation() {
    struct NoProbe;
    impl Keys for NoProbe {
        fn element(&self, _: &[u8], _: &lodestone_jq::Plan<'_>) -> u64 {
            panic!("an object is not an array window");
        }
    }
    let query = Query::compile(FILTER).unwrap();
    let plan = query.lower().unwrap();
    let b = r#""b":{"role":"assistant","content":2}"#;
    for (prefix, expected) in [
        (format!(r#""a":0,{b}"#), [b"1", b"2"]),
        (format!(r#"{b},"a":0"#), [b"2", b"1"]),
    ] {
        // A duplicate at the root too. The shadowed zero would fail the
        // predicate if we iterated raw members instead of decoded names.
        let doc = format!(
            r#"{{"messages":[],"m\u0065ssages":{{{prefix},"\u0061":{{"role":"assistant","content":1}},"late":false}}}}"#
        );
        exercise(FILTER, &doc);
        let value = Value::parse(doc.as_bytes()).unwrap();
        let limits = Limits::default();
        let mut fast = Fused::new(&plan, &NoProbe, value, limits);
        let mut polls = 0;
        let mut pull = || {
            fast.pull(|| {
                polls += 1;
                false
            })
        };
        for raw in expected {
            assert_eq!(pull().unwrap().unwrap().raw(), raw);
        }
        assert_eq!(
            pull().unwrap_err(),
            Error::Type {
                query: 14,
                input: Some(doc.find("false").unwrap() as u64),
            }
        );
        // On this exit even the poll schedule must match. Repeating the
        // root lookup would give the same hits and different stop positions.
        for stop in 1..=polls {
            let mut fast = Fused::new(&plan, &NoProbe, value, limits);
            let mut base = query.run(value, limits);
            let (mut a, mut b) = (0, 0);
            for _ in 0..3 {
                let reference = base
                    .pull(|| {
                        a += 1;
                        a >= stop
                    })
                    .map(|o| o.map(origin));
                let got = fast
                    .pull(|| {
                        b += 1;
                        b >= stop
                    })
                    .map(|o| o.map(origin));
                assert_eq!(reference, got);
                assert_eq!((a, base.remaining_work()), (b, fast.remaining_work()));
                if got == Err(Error::Cancelled) {
                    break;
                }
            }
            assert_eq!((a, b), (stop, stop));
        }
    }
}

#[test]
fn guard_exit_after_publication() {
    let doc = r#" {"messages":0,"m\u0065ssages":[
        {"role":"assistant","content":0},
        {"content":1,"role":"user","ro\u006ce":"assist\u0061nt","c\u006fntent":2},
        {"role":"assistant","content":3,"ro\u006ce":"user"},9]}"#;
    let q = Query::compile(FILTER).unwrap();
    let v = Value::parse(doc.as_bytes()).unwrap();
    let mut run = q.run(v, Limits::default());
    for want in [b"0", b"2"] {
        assert_eq!(run.next().unwrap().unwrap().raw(), want);
    }
    assert!(matches!(
        run.next(),
        Some(Err(Error::Type { query: 14, .. }))
    ));
    // Agreement alone also passes when every key takes the slow path.
    // Observe the selected backend returning through the actual cursor.
    struct Witness<C>(C, std::cell::RefCell<Vec<u32>>);
    impl<C: Compare> Compare for Witness<C> {
        fn compare(&self, word: u64) -> u32 {
            let mask = self.0.compare(word);
            self.1.borrow_mut().push(mask);
            mask
        }
    }
    fn trace(q: &Query<'_>, v: Value<'_>, backend: impl Compare) {
        let plan = q.lower().unwrap();
        let keys = Witness(backend, Default::default());
        let mut cursor = Fused::new(&plan, &keys, v, Limits::default());
        for (want, masks) in [(b"0", [1, 2]), (b"2", [2, 1])] {
            assert_eq!(cursor.pull(|| false).unwrap().unwrap().raw(), want);
            assert_eq!(keys.1.take(), masks);
        }
        assert!(matches!(
            cursor.pull(|| false),
            Err(Error::Type { query: 14, .. })
        ));
        assert_eq!(keys.1.take(), [1, 2]);
    }
    let pair = constants(&q.lower().unwrap()).unwrap();
    trace(&q, v, pair);
    #[cfg(native)]
    trace(&q, v, Native::new(pair).unwrap());
    exercise(FILTER, doc);
}
#[test]
fn long_rejection_and_no_output() {
    let doc = format!(
        r#"{{"messages":[{{"{}":0,"role":"user"}}]}}"#,
        "a".repeat(65536)
    );
    exercise(FILTER, &doc);
    let query = Query::compile(FILTER).unwrap();
    let p = query.lower().unwrap();
    let mut run = Fused::new(
        &p,
        &Decoded,
        Value::parse(doc.as_bytes()).unwrap(),
        Limits::default(),
    );
    let mut n = 0;
    assert!(matches!(
        run.pull(|| {
            n += 1;
            false
        }),
        Ok(None)
    ));
    assert!(n >= 3 * 65536 / lodestone_json::CHECKPOINT_BYTES);
}
#[test]
fn refuse_wrong_program() {
    for other in [
        ".",
        ".x[] | .a | .y",
        ".x[][] | .y",
        ".x[]|select(.a==\"a\")|.y[]",
        ".x?[]|select(.a==\"a\")|.y",
        ".x[]?|select(.a==\"a\")|.y",
        ".x[]|select(.a==\"a\")|.y?",
    ] {
        assert!(Query::compile(other).unwrap().lower().is_none());
    }
    assert!(Query::compile(".a[]|select(").is_err());
    assert!(Value::parse(br#"{"messages":[]}!"#).is_err());
}
#[test]
fn masks() {
    for pair in [
        [0, 1],
        [1, 0],
        [1, 1],
        [u64::MAX, 1],
        [0x1020_3040_5060_7080, u64::MAX],
    ] {
        #[cfg(native)]
        let machine = Native::new(pair).expect("RX refused");
        for word in [pair[0], pair[1], 2, 0, 1, u64::MAX] {
            let expected = match (word == pair[0], word == pair[1]) {
                (true, true) => 3,
                (false, true) => 2,
                (true, false) => 1,
                _ => 0,
            };
            assert_eq!(pair.compare(word), expected);
            #[cfg(native)]
            assert_eq!(machine.compare(word), expected);
        }
    }
}

#[test]
fn measured_records() {
    assert_eq!(small::MAX_OPS, 4);
    let q = Query::compile(FILTER).unwrap();
    let small = small::Query::compile(FILTER).unwrap();
    let words = constants(&q.lower().unwrap()).unwrap();
    #[cfg(native)]
    let native = Native::new(words).unwrap();
    for (_, doc) in corpus() {
        let v = Value::parse(doc.as_bytes()).unwrap();
        let l = Limits::default();
        let mut a = q.run(v, l);
        let mut b = small.run(v, small::Limits::default());
        loop {
            let x = a.pull(|| false).unwrap().map(origin);
            let y = b.pull(|| false).unwrap().map(|o| {
                (
                    match o {
                        small::Output::Source(s) => Some(s.span()),
                        small::Output::Null => None,
                    },
                    o.raw(),
                )
            });
            assert_eq!(x, y);
            assert_eq!(a.remaining_work(), b.remaining_work());
            if x.is_none() {
                break;
            }
        }
        compare(&q, v, &Decoded, l, false);
        compare(&q, v, &flat::Flat, l, true);
        #[cfg(native)]
        {
            let plan = q.lower().unwrap();
            compare(&q, v, &native::Direct::new(&plan).unwrap(), l, true);
            compare(&q, v, &native::Element::new(&plan).unwrap(), l, true);
            for threshold in [0, 4096] {
                compare(&q, v, &tier::Tier::new(&plan, threshold), l, true);
            }
        }
        compare(&q, v, &words, l, true);
        #[cfg(native)]
        compare(&q, v, &native, l, true);
    }
}

// Cross the owned model with the real parser. Every pair of fields in this
// vocabulary can be duplicated or reordered, including escaped spellings.
#[test]
fn narrowed_results_include_every_observed_value() {
    use shapes::{Op, Val, analyse, fits, holds, observe, run};
    let op = [
        Op::Field("messages"),
        Op::Iter,
        Op::Select("role", "assistant"),
        Op::Field("content"),
    ];
    let choices = [
        ("role", Val::Str("user".into()), r#""user""#),
        ("role", Val::Str("assistant".into()), r#""assistant""#),
        (r"ro\u006ce", Val::Str("assistant".into()), r#""assistant""#),
        (r"ro\u006ce", Val::Null, "null"),
        ("content", Val::Num(7), "7"),
        (r"conten\u0074", Val::Null, "null"),
        ("other", Val::Bool(true), "true"),
    ];
    let q = Query::compile(FILTER).unwrap();
    let words = constants(&q.lower().unwrap()).unwrap();
    #[cfg(native)]
    let plan = q.lower().unwrap();
    #[cfg(native)]
    let kernel = native::Element::new(&plan).unwrap();
    for a in &choices {
        for b in &choices {
            for c in &choices {
                let fields = [a, b, c];
                let object = Val::Obj(fields.map(|(k, v, _)| (*k, v.clone())).into());
                let doc = Val::Obj(vec![("messages", Val::Arr(vec![object]))]);
                let shape = observe(&doc, false);
                assert!(fits(&shape, &doc));
                let claim = analyse(&op, vec![shape], 64);
                assert!(holds(&claim, &op, &doc));
                let mut owned = vec![];
                run(&op, &doc, &mut owned).unwrap();
                let json = format!(
                    r#"{{"messages":[{{{}}}]}}"#,
                    fields
                        .map(|(k, _, raw)| format!(r#""{k}":{raw}"#))
                        .join(",")
                );
                let v = Value::parse(json.as_bytes()).unwrap();
                let actual = q
                    .run(v, Limits::default())
                    .map(|o| match o.unwrap().raw() {
                        b"null" => Val::Null,
                        b"7" => Val::Num(7),
                        _ => panic!("{json}"),
                    })
                    .collect::<Vec<_>>();
                assert_eq!(actual, owned, "{json}");
                compare(&q, v, &flat::Flat, Limits::default(), false);
                #[cfg(native)]
                {
                    let object = v.children().next().unwrap().value;
                    let tail = &object.raw()[1..];
                    assert_eq!(
                        kernel.probe(tail),
                        flat::probe(tail, &q.lower().unwrap()),
                        "{json}"
                    );
                }
                compare(&q, v, &words, Limits::default(), false);
            }
        }
    }
}

#[path = "elements.rs"]
mod elements;
