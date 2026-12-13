//! R43. Disposable Rust host, not part of the production workspace.
//! Only the observed selection cases have encodings. This is not a cache key.
use blake3::{Hash, Hasher};
use lodestone_jq::{Error, Limits, Output, Query};
use lodestone_json::Value;

fn number(state: &mut Hasher, n: u64) {
    state.update(&n.to_le_bytes());
}

fn trace(text: &str, data: &[u8], stop: Option<usize>) -> (Hash, Hash) {
    let query = Query::compile(text).expect("fixture query");
    let input = Value::parse(data).expect("fixture JSON");
    let mut run = query.run(input, Limits::default());
    let mut raw = Hasher::new();
    let mut framed = Hasher::new();
    framed.update(b"lodestone/experiment/r43/result\0");
    for i in 0.. {
        if stop == Some(i) {
            framed.update(b"S");
            break;
        }
        match run.next() {
            Some(Ok(output)) => {
                raw.update(output.raw());
                if let Output::Source(value) = output {
                    framed.update(b"V");
                    number(&mut framed, value.span().start);
                    number(
                        &mut framed,
                        u64::try_from(value.raw().len()).expect("length"),
                    );
                    framed.update(value.raw());
                } else {
                    framed.update(b"N");
                }
            }
            Some(Err(Error::Type {
                query,
                input: Some(at),
            })) => {
                framed.update(b"T");
                number(&mut framed, u64::try_from(query).expect("query offset"));
                number(&mut framed, at);
                break;
            }
            Some(Err(other)) => panic!("unmodelled outcome {other:?}"),
            None => {
                framed.update(b"E");
                break;
            }
        }
    }
    (raw.finalize(), framed.finalize())
}

fn distinguish(label: &str, a: (Hash, Hash), b: (Hash, Hash)) {
    assert_eq!(a.0, b.0, "negative control {label}");
    assert_ne!(a.1, b.1, "lost distinction {label}");
    println!("{label} {} {}", a.1, b.1);
}

fn main() {
    let a = trace(".[]", b"[1,23]", None);
    let b = trace(".[]", b"[12,3]", None);
    assert_eq!(a.0, blake3::hash(b"123"));
    assert_eq!(
        a.1.to_hex().as_str(),
        "1313acec45529e4957b2a36f348b13fb5252877962a2bbc6102ce165e9eb3413"
    );
    assert_eq!(
        b.1.to_hex().as_str(),
        "e4195437111d721f5f1fbd3971db6bdfe816969bbe34ee94f95ebd69709193e1"
    );
    distinguish("boundaries", a, b);
    distinguish("origin", trace(".", b"1", None), trace(".", b" 1", None));
    distinguish(
        "absence",
        trace(".x", b"{}", None),
        trace(".x", br#"{"x":null}"#, None),
    );
    let prefix = trace(".[].x", br#"[{"x":1}]"#, None);
    let late = br#"[{"x":1},2]"#;
    let stopped = trace(".[].x", late, Some(1));
    let error = trace(".[].x", late, None);
    distinguish("end-stop", prefix, stopped);
    distinguish("end-error", prefix, error);
    distinguish("stop-error", stopped, error);
    assert_eq!(trace(".[]", b"[1,23]", None), a);

    // A result with record-relative positions cannot identify its source.
    let left = br#"{"x":1,"other":2}"#;
    let right = br#"{"x":1,"other":3}"#;
    assert_eq!(trace(".x", left, None), trace(".x", right, None));
    assert_ne!(blake3::hash(left), blake3::hash(right));
}
