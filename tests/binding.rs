//! The expression is another spelling of the same serial plan.
#[path = "../examples/pipeline/binding.rs"]
mod binding;
#[path = "../examples/pipeline/cli.rs"]
mod cli;
#[path = "../examples/pipeline/host.rs"]
mod host;

use binding::{Expression, Kind, MAX_BYTES};
use host::{Fault, Hit};
use lodestone_jq::{CompileError, Query};
use lodestone_pipeline::{Error, Failure, Limits, Operator, Step};
use lodestone_regex::{ErrorKind, Regex};
use std::num::NonZeroUsize;

const CAPS: Limits = Limits {
    work: 1024,
    outputs: 8,
};

#[derive(Debug, PartialEq, Eq)]
struct Turn {
    result: Result<Step<Hit>, Error<Fault>>,
    reads: usize,
    passed: Vec<usize>,
    remaining: Limits,
    polls: usize,
}

fn trace(
    operands: (&Query<'_>, &Regex, usize),
    records: &[&[u8]],
    grant: NonZeroUsize,
    caps: Limits,
    stop: Option<usize>,
) -> (Vec<Operator>, Vec<Turn>) {
    let plan = host::plan(operands.0, operands.1, operands.2).expect("typed plan");
    let mut ops = Vec::new();
    plan.explain(|op| ops.push(op));
    let input = records.iter().copied().map(Ok).collect::<Vec<_>>();
    let mut run = plan.run(&input, caps);
    let mut turns = Vec::new();
    let mut polls = 0;
    for _ in 0..=caps.work {
        let result = run.pull(grant, || {
            polls += 1;
            stop == Some(polls)
        });
        let terminal = !matches!(result, Ok(Step::Output { .. } | Step::Yield));
        turns.push(Turn {
            result,
            reads: run.reads(),
            passed: run.passed().to_vec(),
            remaining: run.remaining(),
            polls,
        });
        if terminal {
            assert_eq!(run.pull(grant, || panic!("closed")), Ok(Step::Closed));
            return (ops, turns);
        }
    }
    panic!("positive grants made no progress")
}

// Check the account after every pull, including yields. Keep the large-grant
// trace for independent expectations below.
fn compare(
    expr: &str,
    typed: (&str, &[u8], usize),
    records: &[&[u8]],
    caps: Limits,
    stop: Option<usize>,
) -> Vec<Turn> {
    let parsed = Expression::parse(expr).expect("syntax");
    let (filter, pattern, limit) = parsed.compile().expect("operands");
    let query = Query::compile(typed.0).expect("reference query");
    let regex = Regex::new(typed.1).expect("reference regex");
    let mut large = Vec::new();
    for grant in [
        NonZeroUsize::MIN,
        NonZeroUsize::new(3).expect("positive"),
        NonZeroUsize::MAX,
    ] {
        let direct = trace((&query, &regex, typed.2), records, grant, caps, stop);
        let actual = trace((&filter, &pattern, limit), records, grant, caps, stop);
        assert_eq!(actual, direct, "{expr} grant={grant}");
        large = actual.1;
    }
    large
}

#[test]
fn inner_languages_are_opaque_even_at_pipes_and_parentheses() {
    let expr = r#"events | jq('.messages[] | select(.role == "assistant") | .content') | matches('(?<=id=)[0-9]{4}(?=;)') | limit(5)"#;
    let typed = (
        r#".messages[] | select(.role == "assistant") | .content"#,
        br"(?<=id=)[0-9]{4}(?=;)".as_slice(),
        5,
    );
    let records = [
        br#"{"messages":[{"role":"assistant","content":"id=9021;id=\u0039021;"}]}"#.as_slice(),
        b"broken",
    ];
    let turns = compare(expr, typed, &records, CAPS, None);
    for (ordinal, (decoded, source)) in [(3..7, 47..51), (11..15, 55..64)].into_iter().enumerate() {
        assert_eq!(
            turns[ordinal].result,
            Ok(Step::Output {
                record: 0,
                ordinal,
                value: Hit { decoded, source },
            })
        );
    }
    let err = turns[2]
        .result
        .as_ref()
        .expect_err("late malformed document");
    assert_eq!((err.record, err.stage, err.ordinal), (1, 1, 0));
    assert!(!err.failure.is_incomplete(Fault::is_incomplete));
    for (caps, stop, failure) in [
        (Limits { work: 1, ..CAPS }, None, Failure::Work),
        (Limits { outputs: 1, ..CAPS }, None, Failure::Outputs),
        (CAPS, Some(3), Failure::Cancelled),
    ] {
        let stopped = compare(expr, typed, &records, caps, stop);
        let e = stopped
            .last()
            .expect("stop")
            .result
            .as_ref()
            .expect_err("incomplete");
        assert_eq!(e.failure, failure);
        assert!(e.failure.is_incomplete(Fault::is_incomplete));
    }
}

#[test]
fn quote_both_languages_once_and_preserve_escaped_json() {
    let expr = r#"  events
        |jq ( '.messages[] | select(.role == "l\'ami") | .content' )
        | matches('id=\\d+|isn\'t') | limit( 002 ) "#;
    let typed = (
        r#".messages[] | select(.role == "l'ami") | .content"#,
        br"id=\d+|isn't".as_slice(),
        2,
    );
    let records = [
        br#"{"messages":[{"role":"l'ami","content":"isn't id=\u003123"}]}"#.as_slice(),
        b"invalid but suppressed",
    ];
    let turns = compare(expr, typed, &records, CAPS, None);
    assert_eq!(turns.len(), 3);
    assert_eq!(
        turns[1].result,
        Ok(Step::Output {
            record: 0,
            ordinal: 1,
            value: Hit {
                decoded: 6..12,
                source: 46..57
            },
        })
    );
    assert_eq!(turns[2].result, Ok(Step::Limit(3)));
    assert_eq!(turns[2].reads, 1);
}

// ops.bench.evidence read(comments, reported-failure). The public text
// and byte offset come from the pinned blob at docs/decisions.md:670–671.
const COMMENTS: &[u8] = concat!(
    r#"{"result":"ok","case":"comments","revision":"78f6bc59429034ee611debcf3646dbe0b8a94968","#,
    r#""matches":[{"role":"reported-failure","path":"docs/decisions.md","first":670,"last":671,"byte":38033,"text":""#,
    r#"The [pager regression](../tests/search.py) first selected byte 9 inside a\n"#,
    r#"string. It now selects 18 and 35 in order and reverses them from EOF.\n"}],"more":false}"#,
).as_bytes();

fn evidence(records: &[&[u8]]) -> Vec<Turn> {
    compare(
        "events | jq('.matches[] | .text') | matches('(?<![0-9])[0-9]+') | limit(5)",
        (".matches[] | .text", br"(?<![0-9])[0-9]+", 5),
        records,
        CAPS,
        None,
    )
}

#[test]
fn evidence_spans_are_relative_to_the_reply_even_after_a_quoted_line_break() {
    let turns = evidence(&[br#"{"matches":[]}"#, br#"{"matches":[{}]}"#, COMMENTS]);
    assert_eq!(turns.len(), 4);
    for (ordinal, (decoded, source)) in
        [(63..64, 259..260), (97..99, 294..296), (104..106, 301..303)]
            .into_iter()
            .enumerate()
    {
        assert_eq!(
            turns[ordinal].result,
            Ok(Step::Output {
                record: 2,
                ordinal,
                value: Hit { decoded, source },
            })
        );
    }
    assert_eq!(turns[3].result, Ok(Step::End));
    assert_eq!(turns[3].passed, [3, 2, 3, 3]);
}

#[test]
fn missing_array_is_a_jq_error_but_explicit_null_text_is_a_match_error() {
    for (raw, stage, fault) in [
        (
            br"{}".as_slice(),
            1,
            Fault::Filter(lodestone_jq::Error::Type {
                query: 8,
                input: None,
            }),
        ),
        (
            br#"{"matches":0}"#,
            1,
            Fault::Filter(lodestone_jq::Error::Type {
                query: 8,
                input: Some(11),
            }),
        ),
        (
            br#"{"matches":[{},{"text":null}]}"#,
            2,
            Fault::Text(lodestone_json::TextError::NotString),
        ),
    ] {
        let turns = evidence(&[raw, COMMENTS]);
        assert_eq!(turns.len(), 1);
        assert_eq!(turns[0].reads, 1);
        assert_eq!(
            turns[0].result,
            Err(Error {
                record: 0,
                stage,
                ordinal: 0,
                failure: Failure::Host(fault),
            })
        );
    }
}

fn rejected(expr: &str) -> binding::Error {
    let err = Expression::parse(expr)
        .and_then(|parsed| parsed.compile().map(drop))
        .expect_err(expr);
    let args = ["--expr", expr]
        .into_iter()
        .map(Into::into)
        .chain(std::iter::from_fn(|| {
            panic!("source touched before bind: {expr}")
        }));
    let mut out = Vec::new();
    let mut log = Vec::new();
    let (code, message) = cli::execute(args, &mut out, &mut log).expect_err(expr);
    assert_eq!(code, 3);
    assert!(
        message.starts_with(&format!("expression bytes {:?}:", err.span)),
        "{message}"
    );
    assert!(out.is_empty() && log.is_empty());
    err
}

#[test]
fn both_command_forms_execute_the_same_plan_and_report_the_same_prefix() {
    let args = [r#"{"matches":[{"text":"ok"}]}"#, "broken"];
    let mut reference = None;
    for operands in [
        &[".matches[] | .text", "ok", "2"][..],
        &[
            "--expr",
            "events|jq('.matches[] | .text')|matches('ok')|limit(2)",
        ],
    ] {
        let input = operands.iter().copied().chain(args).map(Into::into);
        let mut out = Vec::new();
        let mut log = Vec::new();
        let err = cli::execute(input, &mut out, &mut log).expect_err("bad second record");
        assert_eq!(err.0, 5);
        assert_eq!(out, b"0.0 decoded=0..2 source=21..23\n");
        assert_eq!(log, b"Source\nHost { name: \"jq\", version: 1 }\nHost { name: \"matches\", version: 1 }\nLimit(2)\n");
        let actual = (log, err);
        assert_eq!(reference.get_or_insert_with(|| actual.clone()), &actual);
    }
}

#[test]
fn late_query_type_errors_name_the_instruction_in_the_original_expression() {
    let expr = r#"events|jq('select(.a == "été\'s") | .items[]')|matches('')|limit(2)"#;
    let args = ["--expr", expr, r#"{"a":"été's","items":42}"#]
        .into_iter()
        .map(Into::into);
    let (code, message) = cli::execute(args, Vec::new(), Vec::new()).expect_err("bad iteration");
    let at = expr.find("[]").expect("iterator");
    assert_eq!(code, 5);
    assert!(
        message.starts_with(&format!("expression bytes {at}..{}:", at + 1)),
        "{message}"
    );
}

#[test]
fn no_unknown_stage_reorder_shell_quoting_or_extra_input() {
    for expr in [
        "files|jq('.')|matches('')|limit(0)",
        "events|jq('.')|run('echo hi')|limit(0)",
        "events|matches('')|jq('.')|limit(0)",
        "events|jq('.')|limit(0)|matches('')",
        "events|jq('.')|matches('')|limit(0)|limit(1)",
        "events|jq('.')|matches('')",
        "events|jq('.')|matches('')|limit(0);echo hi",
        "events|jq($(echo .))|matches('')|limit(0)",
        r#"events|jq(".")|matches('')|limit(0)"#,
        "events|jq('.')|matches('abc",
        "events|jq('.')|matches('abc\\",
        r"events|jq('.')|matches('\d')|limit(0)",
        r"events|jq('.')|matches('\' )|limit(0)",
    ] {
        let err = rejected(expr);
        assert!(err.span.start <= err.span.end && err.span.end <= expr.len());
        assert!(matches!(err.kind, Kind::Expected(_) | Kind::Escape));
    }
    for n in [
        "",
        "-1",
        "+1",
        "1.5",
        "0x5",
        "1 0",
        "١",
        &format!("{}0", usize::MAX),
    ] {
        rejected(&format!("events|jq('.')|matches('')|limit({n})"));
    }
}

#[test]
fn zero_demand_still_maps_both_compilers_errors_through_escapes() {
    let expr = r#"events|jq('select(.a == "été\'s") | !')|matches('')|limit(0)"#;
    let err = rejected(expr);
    assert_eq!(&expr[err.span], "!");
    assert!(matches!(err.kind, Kind::Jq(CompileError::Syntax(_))));

    let expr = r#"events|jq('select(.a == "été\'s") |')|matches('')|limit(0)"#;
    let err = rejected(expr);
    let close = expr.find("')|matches").expect("end of filter");
    assert_eq!(err.span, close..close);

    let expr = r"events|jq('.')|matches('été\'s\\d\\q')|limit(0)";
    let err = rejected(expr);
    assert_eq!(&expr[err.span], r"\\q");
    assert_eq!(err.kind, Kind::Matches(ErrorKind::Unsupported));

    let expr = "events|jq('.')|matches('')|limit(0)";
    let turns = compare(expr, (".", b"", 0), &[b"!"], CAPS, None);
    assert_eq!(turns[0].reads, 0);
    assert_eq!(turns[0].polls, 0);
    assert_eq!(turns[0].result, Ok(Step::Limit(3)));
}

#[test]
fn expression_and_operand_budgets_are_independent() {
    for (raw, span) in [
        (b"events\xff|".as_slice(), 6..7),
        (b"events|jq('\xf0\x9f", 11..13),
    ] {
        let err = Expression::parse(raw).err().expect("invalid UTF-8");
        assert_eq!(
            err,
            binding::Error {
                span,
                kind: Kind::Utf8
            }
        );
    }
    let expr = "events|jq('.')|matches('')|limit(0)";
    let at_cap = format!("{expr:<MAX_BYTES$}");
    compare(&at_cap, (".", b"", 0), &[b"!"], CAPS, None);
    let err = rejected(&format!("{at_cap} "));
    assert_eq!(err.span, MAX_BYTES..MAX_BYTES + 1);
    assert_eq!(err.kind, Kind::ExpressionBytes);
    let huge = "a".repeat(4097);
    let err = rejected(&format!("events|jq('{huge}')|matches('')|limit(0)"));
    assert_eq!(err.kind, Kind::Jq(CompileError::QueryBytes));
    let expr = format!("events|jq('.')|matches('{}\\'')|limit(0)", &huge[..4096]);
    let err = rejected(&expr);
    assert_eq!(err.kind, Kind::Matches(ErrorKind::Limit));
    assert_eq!(&expr[err.span], r"\'");
}

#[test]
fn json_lines_match_arguments_until_the_same_terminal_event() {
    use std::io::BufReader;
    type Report = (Vec<u8>, Vec<u8>, Result<(), (u8, String)>);
    let positional = |expression: &str, records: &[&str]| -> Report {
        let mut out = Vec::new();
        let mut log = Vec::new();
        let args = ["--expr", expression]
            .into_iter()
            .chain(records.iter().copied())
            .map(Into::into);
        let result = cli::execute(args, &mut out, &mut log);
        (out, log, result)
    };
    for records in [
        vec![],
        vec![r#""abc""#, r#""aa""#, r#""ignored""#],
        vec![r#""abcd""#, "false", "broken"],
        vec![r#""abc""#, "", "xxx"],
        vec![r#""x""#, r#""aaa""#, "bad"],
    ] {
        for limit in [0, 1, 2, 3, 9] {
            let expr = format!("events | jq('.') | matches('a') | limit({limit})");
            let reference = positional(&expr, &records);
            for ending in ["\n", "\r\n", ""] {
                let data = if records.is_empty() {
                    String::new()
                } else {
                    records.join("\n") + ending
                };
                let mut out = Vec::new();
                let mut log = Vec::new();
                let args = ["--jsonl", "--expr", &expr].into_iter().map(Into::into);
                let result = cli::with_source(args, &mut out, &mut log, || {
                    BufReader::with_capacity(1, data.as_bytes())
                });
                assert_eq!((out, log, result), reference, "{data:?} limit {limit}");
            }
        }
    }
}

#[test]
fn json_lines_bind_first_and_stop_demand_before_the_next_input() {
    for (limit, pattern, code) in [(0, "[", Some(3)), (0, "a", None)] {
        let expr = format!("events|jq('.')|matches('{pattern}')|limit({limit})");
        let args = ["--jsonl", "--expr", &expr].into_iter().map(Into::into);
        let answer = cli::with_source(args, Vec::new(), Vec::new(), || -> std::io::Empty {
            panic!("opened source")
        });
        assert_eq!(answer.err().map(|e| e.0), code);
    }
    let mut bytes = &b"\"a\"\nbad\n"[..];
    let args = ["--jsonl", ".", "a", "1"].into_iter().map(Into::into);
    cli::with_source(args, Vec::new(), Vec::new(), || &mut bytes).expect("satisfied");
    assert_eq!(bytes, b"bad\n");
}

#[test]
fn json_lines_bound_storage_and_keep_the_caps_across_records() {
    let run = |bytes: &[u8]| {
        let mut out = Vec::new();
        let args = ["--jsonl", ".", "a", "99999"].into_iter().map(Into::into);
        let result = cli::with_source(args, &mut out, Vec::new(), || bytes);
        (out, result)
    };
    let max = lodestone_jq::Limits::default().input_bytes;
    let mut record = b"\"a\"".to_vec();
    record.resize(max, b' ');
    let one = b"0.0 decoded=0..1 source=1..2\n";
    assert_eq!(run(&record), (one.to_vec(), Ok(())));
    record.push(b'\n');
    assert_eq!(run(&record), (one.to_vec(), Ok(())));
    record[max] = b' ';
    record.push(b'\n');
    let (out, result) = run(&record);
    assert_eq!(out, b"");
    let (code, err) = result.expect_err("long record");
    assert!(code == 6 && err.contains("RecordBytes"), "{err}");

    let (out, result) = run(&b"\"a\"\n".repeat(4097));
    let lines = std::str::from_utf8(&out).expect("text");
    assert_eq!(lines.lines().count(), 4096);
    assert_eq!(
        lines.lines().next_back(),
        Some("4095.0 decoded=0..1 source=1..2")
    );
    let (code, err) = result.expect_err("output cap");
    assert!(
        code == 6 && err.contains("Outputs") && err.contains("record: 4096"),
        "{err}"
    );
    let (out, result) = run(&b"\"x\"\n".repeat(65537));
    assert_eq!(out, b"");
    let (code, err) = result.expect_err("work cap");
    assert!(code == 6 && err.contains("Work"), "{err}");
}

#[test]
fn json_lines_do_not_treat_a_torn_read_as_clean_eof() {
    use std::io::{self, BufReader, Read};
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("read failed"))
        }
    }
    let input = (&b"\"a\"\n\"a\""[..]).chain(Broken);
    let mut out = Vec::new();
    let args = ["--jsonl", ".", "a", "2"].into_iter().map(Into::into);
    let answer = cli::with_source(args, &mut out, Vec::new(), || BufReader::new(input));
    assert_eq!(answer, Err((1, "read failed".to_owned())));
    assert_eq!(out, b"0.0 decoded=0..1 source=1..2\n");
}
