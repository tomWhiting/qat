//! R44. Count real cancellation opportunities during traversal of one value.
//! Compile as a disposable host using the R43 manifest. Validation precedes
//! measurement. Poll totals cannot establish a bound on work between calls.
use lodestone_jq::{Limits, Query};
use lodestone_json::Value;

fn main() {
    println!("case bytes first_pull_polls total_polls");
    for n in [4095, 4096, 4097, 16384, 65536] {
        let text = "a".repeat(n);
        let spaces = " ".repeat(n);
        for (label, q, doc, emits) in [
            ("array", ".[]", format!(r#"["{text}"]"#), true),
            ("padding", ".[]", format!("[0{spaces}]"), true),
            ("field", ".b", format!(r#"{{"a":"{text}","b":1}}"#), true),
            (
                "escaped",
                r#"select(.k=="x")"#,
                format!(r#"{{"k":"\n{text}"}}"#),
                false,
            ),
            ("nested", ".[][][]", format!(r#"[[["{text}"]]]"#), true),
        ] {
            let query = Query::compile(q).expect("fixture filter");
            let value = Value::parse(doc.as_bytes()).expect("fixture record");
            let mut run = query.run(value, Limits::default());
            let mut polls = 0;
            let first = run
                .pull(|| {
                    polls += 1;
                    false
                })
                .expect("first pull");
            assert_eq!(first.is_some(), emits);
            let before = polls;
            assert!(
                run.pull(|| {
                    polls += 1;
                    false
                })
                .expect("end")
                .is_none()
            );
            println!("{label} {n} {before} {polls}");
        }
    }
}
