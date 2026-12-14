//! Full element probes, promotion boundaries and exits.
use super::*;

#[cfg(native)]
#[test]
fn install_between_pulls_and_retire_once() {
    let first = r#"{"role":"assistant","content":0}"#;
    let escaped = r#"{"ro\u006ce":"assistant","content":2}"#;
    let doc = format!(
        r#"{{"messages":[{first},{{"content":5,"role":"assistant","content":1}},{escaped},{escaped},{escaped},{escaped},{first},9]}}"#
    );
    let q = Query::compile(FILTER).unwrap();
    let plan = q.lower().unwrap();
    let kernel = tier::Tier::new(&plan, first.len());
    let input = Value::parse(doc.as_bytes()).unwrap();
    let mut slow = q.run(input, Limits::default());
    let mut run = Fused::new(&plan, &kernel, input, Limits::default());
    for counts in [
        [0, 0, 0],
        [1, 1, 0],
        [1, 1, 1],
        [1, 1, 2],
        [1, 1, 3],
        [1, 1, 4],
        [1, 1, 4],
        [1, 1, 4],
    ] {
        assert_eq!(
            run.pull(|| false).map(|o| o.map(origin)),
            slow.pull(|| false).map(|o| o.map(origin))
        );
        assert_eq!(run.remaining_work(), slow.remaining_work());
        assert_eq!(kernel.counts.get(), counts);
    }
    assert!(matches!(run.pull(|| panic!()), Ok(None)));
}

#[test]
fn compact_window_and_literal_edges() {
    let q = Query::compile(FILTER).unwrap();
    let plan = q.lower().unwrap();
    #[cfg(native)]
    let generated = native::Element::new(&plan).unwrap();
    #[cfg(native)]
    let direct = native::Direct::new(&plan).unwrap();
    for payload in ["", ",]}", "π🙂", "a quoted word"] {
        let raw = format!(r#"{{"role":"assistant","content":"{payload}","id":-5.3e+2}}]"#);
        let bytes = raw.as_bytes();
        for end in 0..=bytes.len() {
            let prefix = &bytes[..end];
            let w = flat::probe(prefix, &plan);
            assert_eq!(w != 0, end == bytes.len());
            if w != 0 {
                let span = ((w >> 32) as u16 as usize)..((w >> 48) as usize);
                assert_eq!(&prefix[span], format!("\"{payload}\"").as_bytes());
            }
            #[cfg(native)]
            {
                assert_eq!(generated.probe(prefix), w);
                assert_eq!(direct.element(prefix, &plan), w);
            }
        }
    }

    let max = lodestone_json::CHECKPOINT_BYTES;
    for n in [max - 1, max, max + 1] {
        let base = r#"{"role":"assistant","content":""}"#;
        let item = base.replace(r#""""#, &format!("\"{}\"", "v".repeat(n - base.len())));
        let doc = format!(r#"{{"messages":[{item}]}}"#);
        let v = Value::parse(doc.as_bytes()).unwrap();
        let array = v.children().next().unwrap().value;
        let w = &array.raw()[1..=max];
        assert_eq!(flat::probe(w, &plan) != 0, n < max);
        #[cfg(native)]
        assert_eq!(generated.probe(w), flat::probe(w, &plan));
        exercise(FILTER, &doc);
    }

    for size in [0, 1, 7, 8, 9, 15, 16, 17] {
        let literal = "a".repeat(size);
        let filter = format!(r#".x[]|select(.role=="{literal}")|.content"#);
        let doc = format!(
            r#"{{"x":[{{"role":"{literal}","content":7}},{{"role":"b{literal}","content":9}}]}}"#
        );
        #[cfg(native)]
        assert_eq!(
            native::Element::new(&Query::compile(&filter).unwrap().lower().unwrap()).is_some(),
            size <= 16
        );
        exercise(&filter, &doc);
    }
}

#[test]
fn object_declines_do_not_consume_a_child() {
    for item in [
        r#"{"role":"assistant","content":{"k":2}}"#,
        r#"{"role":"assistant","content": [1,2]}"#,
        r#"{"role":"assistant","content":"\ud83e\udd80"}"#,
        r#"{"role":"assistant","content":true }"#,
        r#"{ "role":"assistant","content":3}"#,
        r#"{"role":"assistant","content":"\n"}"#,
        r#"{"role":"assistant","content":"a\"b"}"#,
        r#"{"role":"assistant","content":1,"ro\u006ce":"user"}"#,
    ] {
        let raw = format!("{item}]");
        let query = Query::compile(FILTER).unwrap();
        let plan = query.lower().unwrap();
        assert_eq!(flat::probe(raw.as_bytes(), &plan), 0);
        #[cfg(native)]
        assert_eq!(
            native::Element::new(&plan).unwrap().probe(raw.as_bytes()),
            0
        );
        let doc = format!(r#"{{"messages":[{{"role":"assistant"}},{item},true]}}"#);
        exercise(FILTER, &doc);
    }
}

#[test]
fn vector_boundaries() {
    let q = Query::compile(FILTER).unwrap();
    let plan = q.lower().unwrap();
    #[cfg(native)]
    let generated = native::Element::new(&plan).unwrap();
    #[cfg(native)]
    let direct = native::Direct::new(&plan).unwrap();
    for len in 0..=64 {
        for suffix in ["", r#"\"after"#, r#"\u0022"#, "🙂"] {
            let payload = "x".repeat(len) + suffix;
            let doc = format!(r#"{{"messages":[{{"content":"{payload}","role":"assistant"}}]}}"#);
            let value = Value::parse(doc.as_bytes()).unwrap();
            let array = value.children().next().unwrap().value;
            let window = &array.raw()[1..];
            for end in 0..=window.len() {
                let prefix = &window[..end];
                let expected = flat::probe(prefix, &plan);
                assert_eq!(
                    expected != 0,
                    end == window.len() && !suffix.starts_with('\\')
                );
                #[cfg(native)]
                {
                    assert_eq!(generated.probe(prefix), expected);
                    assert_eq!(direct.element(prefix, &plan), expected);
                }
            }
            compare(&q, value, &flat::Flat, Limits::default(), false);
        }
    }
}

#[cfg(native)]
#[test]
fn constants_cannot_escape_the_filter_that_bound_them() {
    let query = Query::compile(FILTER).unwrap();
    let plan = query.lower().unwrap();
    let other = Query::compile(r#".messages[]|select(.role=="user")|.content"#).unwrap();
    let input = Value::parse(br#"{"messages":[{"role":"assistant","content":2}]}"#).unwrap();
    compare(
        &other,
        input,
        &native::Direct::new(&plan).unwrap(),
        Limits::default(),
        false,
    );
    compare(
        &other,
        input,
        &native::Element::new(&plan).unwrap(),
        Limits::default(),
        false,
    );
    compare(
        &other,
        input,
        &tier::Tier::new(&plan, 0),
        Limits::default(),
        false,
    );
}

#[test]
#[cfg(native)]
fn promotion_is_lazy_and_crosses_records() {
    let doc = &corpus()[0].1;
    let v = Value::parse(doc.as_bytes()).unwrap();
    let bytes = v
        .children()
        .next()
        .unwrap()
        .value
        .children()
        .next()
        .unwrap()
        .value
        .raw()
        .len();
    let q = Query::compile(FILTER).unwrap();
    let plan = q.lower().unwrap();
    let engine = tier::Tier::new(&plan, tier::TRIAL_BYTES);
    let cold = tier::TRIAL_BYTES.div_ceil(bytes);
    for n in 1..=cold + 3 {
        let mut run = Fused::new(&plan, &engine, v, Limits::default());
        assert_eq!(run.pull(|| false).unwrap().unwrap().raw(), b"1");
        assert!(matches!(run.pull(|| false), Ok(None)));
        assert_eq!(
            engine.counts.get(),
            [usize::from(n > cold), n.saturating_sub(cold), 0]
        );
    }
    // A valid plan outside the operand widths declines compilation once.
    let wide = Query::compile(r#".messages[]|select(.role=="assistant")|.long_name"#).unwrap();
    let wide_plan = wide.lower().unwrap();
    let refused = tier::Tier::new(&wide_plan, 0);
    compare(&wide, v, &refused, Limits::default(), true);
    assert_eq!(refused.counts.get(), [1, 0, 0]);
}

#[test]
fn refusal_carries_the_unused_interval_into_the_walk() {
    const OFFER: usize = 128;
    let left = lodestone_json::CHECKPOINT_BYTES - OFFER;
    for n in [left - 1, left, left + 1] {
        let input = format!(r#"[{{"x":"{}"}}]"#, "a".repeat(n - 8));
        let mut items = Value::parse(input.as_bytes()).unwrap().children();
        let mut calls = 0;
        let result = items.after_probe(["x", "y"], OFFER, || {
            calls += 1;
            true
        });
        assert_eq!(calls, usize::from(n > left));
        assert_eq!(result.is_err(), n > left);
        if let Ok(pair) = result {
            assert_eq!(pair.unwrap().object.raw().len(), n);
        }
        assert!(items.next().is_none());
    }
}
