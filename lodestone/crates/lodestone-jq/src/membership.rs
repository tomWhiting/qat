//! Compare the one-frame walk with independent instruction dispatch,
//! including pulls a membership caller would leave unevaluated.
use super::*;
use lodestone_json::CHECKPOINT_BYTES;

const PICK: &str = r#".[] | select(.k=="yes") | .v"#;

fn origin(o: Output<'_>) -> (Option<u64>, &[u8]) {
    (o.offset(), o.raw())
}

fn compare(text: &str, data: &[u8], limits: Limits) {
    let q = Query::compile(text).expect("valid query");
    let input = Value::parse(data).expect("valid JSON");
    let mut full = q.run(input, limits);
    let mut single = q.start::<1>(input, limits);
    loop {
        let want = full.pull(|| false).map(|v| v.map(origin));
        let got = single.pull(|| false).map(|v| v.map(origin));
        assert_eq!(want, got);
        assert_eq!(full.remaining_work(), single.remaining_work());
        if !matches!(want, Ok(Some(_))) {
            assert!(matches!(single.pull(|| panic!("closed")), Ok(None)));
            break;
        }
    }
    assert_eq!(
        q.any_truthy(input, limits, || false),
        q.run(input, limits).truthy(|| false)
    );
}

#[test]
fn projection_preserves_origins_work_and_the_first_error() {
    let data = br#" [null, {}, {"k":"yes","v":0,"\u006b":"no"},
        {"k":"yes"}, {"k":"yes","v":null}, {"k":"yes","v":false},
        {"v":1,"k":"no","\u006b":"\u0079es","\u0076":{"a":[1,"]}"]}},9] "#;
    let limits = Limits::default();
    compare(PICK, data, limits);
    compare(r#".[]|select(.k=="yes")|.k"#, data, limits);
    compare(
        PICK,
        data,
        Limits {
            input_bytes: data.len() - 3,
            ..limits
        },
    );
    for outputs in 0..=4 {
        compare(PICK, data, Limits { outputs, ..limits });
    }
    let one = br#"[{"k":"yes","v":0}]"#;
    for work in 0..=3 + one.len() + 2 * (one.len() - 2) {
        compare(PICK, one, Limits { work, ..limits });
    }
}

#[test]
fn membership_stops_early_and_really_skips_the_second_walk() {
    let q = Query::compile(PICK).expect("valid query");
    let data = Value::parse(br#"[{"v":0,"k":"yes"},9]"#).expect("valid JSON");
    let limits = Limits {
        outputs: 1,
        ..Limits::default()
    };
    let mut checks = 0;
    assert_eq!(
        q.any_truthy(data, limits, || {
            checks += 1;
            false
        }),
        Ok(true)
    );
    let mut reference = 0;
    assert_eq!(
        q.run(data, limits).truthy(|| {
            reference += 1;
            false
        }),
        Ok(true)
    );
    assert!(checks < reference);
    for stop in 1..=checks {
        let mut seen = 0;
        assert_eq!(
            q.any_truthy(data, limits, || {
                seen += 1;
                seen >= stop
            }),
            Err(Error::Cancelled)
        );
        assert_eq!(seen, stop);
    }
    let huge = format!(
        r#"[{{"k":"yes","v":"{}"}}]"#,
        "x".repeat(CHECKPOINT_BYTES * 4)
    );
    compare(PICK, huge.as_bytes(), limits);
}

#[test]
fn all_iterator_slots_remain_available() {
    let q = format!(".{}", "[]".repeat(MAX_OPS));
    let input = format!("{}0{}", "[".repeat(MAX_OPS), "]".repeat(MAX_OPS));
    assert_eq!(
        Query::compile(&q).expect("valid query").any_truthy(
            Value::parse(input.as_bytes()).expect("valid JSON"),
            Limits::default(),
            || false
        ),
        Ok(true)
    );
}
