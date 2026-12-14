//! B1. Replay a published account of two later tests. Deliveries are
//! simulated. This example neither runs qat nor issues run receipts.
use ops_bench::{
    Account, Investigation,
    source::{Citation, Document},
};
use std::io;

const REPLAY: &str = "f32e086053c8724acf9d76852fe596ebe44d86d5";
const PLAN: &str = Investigation::CommentPlan.revision();
const D44: &str = Investigation::Comments.revision();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Passage {
    revision: &'static str,
    path: &'static str,
    lines: (usize, usize),
}

const fn passage(c: Citation<'_>) -> Passage {
    Passage {
        revision: c.revision,
        path: c.path,
        lines: (c.first, c.last),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reported {
    Passed,
    PlainPassedThenScopedFrameAtNine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Attempt<'a> {
    // A distinct invocation in this publication identifies each account.
    command: Passage,
    fixture: Passage,
    build: &'static str,
    sha256_prefix: &'a str,
    observation: Passage,
    outcome: Reported,
}

fn reported_before_fix(text: &str) -> Option<Reported> {
    // A timeout waiting for byte 18, by itself, cannot establish a hit at 9.
    (text.contains("passed the plain control and exited the fixture with status 1")
        && text.contains("tests/search.py:75")
        && text
            .contains("waited for 18, the completed\nframe showed byte 9 with the hit highlighted"))
    .then_some(Reported::PlainPassedThenScopedFrameAtNine)
}

fn prefix<'a>(text: &'a str, marker: &str) -> &'a str {
    let (_, binary) = text.split_once(marker).expect("binary");
    binary.split('`').nth(1).expect("binary prefix")
}

#[derive(Clone, Copy)]
struct Reproduction<'a> {
    report: &'a Document,
    script: &'a Document,
}

fn publication(basis: Reproduction<'_>) -> io::Result<[Attempt<'_>; 2]> {
    let Reproduction { report, script } = basis;
    if (report.revision(), script.revision()) != (REPLAY, D44) {
        return Err(io::Error::other("wrong reproduction sources"));
    }
    report.cite(106, 106, "14 December 2026")?;
    report.cite(114, 114, "later fixture unchanged")?;
    report.cite(119, 119, "4b9e3b1 78f6bc5")?;
    report.cite(124, 124, "78f6bc5")?;
    report.cite(125, 125, "suite(search.comments)")?;
    let fixture = passage(script.cite(62, 136, "def comments():")?);
    script.cite(67, 67, r#"b"hit", b"byte 9""#)?;
    script.cite(75, 75, r#"b"\x14hit", b"byte 18""#)?;
    let later = report.cite(131, 133, "passed `comments()`")?;
    assert!(later.text.contains("18 then 35 and the reverse order"));
    let earlier = report.cite(133, 137, "The earlier binary")?;
    Ok([
        Attempt {
            command: passage(report.cite(
                126,
                126,
                "\"$fixture\" target/release/qat --require-device",
            )?),
            fixture,
            build: D44,
            sha256_prefix: prefix(later.text, "SHA-256 prefix"),
            observation: passage(later),
            outcome: Reported::Passed,
        },
        Attempt {
            command: passage(report.cite(
                127,
                127,
                "../4b9e3b1/target/release/qat --require-device",
            )?),
            fixture,
            build: PLAN,
            sha256_prefix: prefix(earlier.text, "earlier binary"),
            observation: passage(earlier),
            outcome: reported_before_fix(earlier.text).expect("reported completed frame"),
        },
    ])
}

#[derive(Debug, PartialEq, Eq)]
struct View<'a> {
    source: &'static str,
    decision: Option<Passage>,
    failure: Option<Passage>,
    registration: Option<Passage>,
    later: Option<[Attempt<'a>; 2]>,
}

/// The selected source and the optional reproduction are independent
/// inputs. Even a populated cache must respect the original evidence cut.
fn reopen<'a>(
    source: &Account<'_>,
    selected: Option<Reproduction<'_>>,
    deliveries: &[Attempt<'a>],
) -> Result<View<'a>, &'static str> {
    let mut view = View {
        source: source.revision(),
        decision: source.decision.map(passage),
        failure: source.reported_failure.map(passage),
        registration: source.registration.first().copied().map(passage),
        later: None,
    };
    let Some(basis) = selected else {
        return Ok(view);
    };
    if view.source != D44 {
        return Err("wrong source");
    }
    let expected = publication(basis).map_err(|_| "missing publication")?;
    let mut seen = [None; 2];
    for &entry in deliveries {
        let slot = expected
            .iter()
            .position(|a| a.command == entry.command)
            .ok_or("unknown invocation")?;
        if entry != expected[slot] {
            return Err("conflicting account");
        }
        seen[slot] = Some(entry);
    }
    let [Some(first), Some(second)] = seen else {
        return Err("incomplete comparison");
    };
    view.later = Some([first, second]);
    Ok(view)
}

fn compare(plan: &Account<'_>, decision: &Account<'_>, basis: Reproduction<'_>) -> io::Result<()> {
    let records = publication(basis)?;
    let [fixed, old] = records;
    let timeout = basis.report.cite(133, 135, "waited for 18")?;
    assert_eq!(reported_before_fix(timeout.text), None);
    assert_eq!(fixed.fixture, old.fixture);
    assert_eq!(old.fixture.revision, D44);
    assert_eq!(old.fixture.path, "tests/search.py");
    assert_eq!(old.fixture.lines, (62, 136));
    assert_eq!(
        (fixed.build, fixed.sha256_prefix),
        (D44, "fe3ccdcfdcdc2775")
    );
    assert_eq!((old.build, old.sha256_prefix), (PLAN, "1e799671678f2652"));
    assert_eq!(fixed.outcome, Reported::Passed);
    assert_eq!(old.outcome, Reported::PlainPassedThenScopedFrameAtNine);
    let original = reopen(decision, None, &[]).expect("D44");
    assert_eq!(original.source, D44);
    assert_eq!(original.decision.expect("decision").lines, (660, 668));
    assert_eq!(original.failure.expect("report").lines, (670, 671));
    assert_eq!(
        original.registration.expect("registration").lines,
        (445, 446)
    );
    assert!(original.later.is_none());
    for delivery in [[fixed, old, fixed], [old, fixed, old]] {
        let mut current = reopen(decision, Some(basis), &delivery).expect("comparison");
        assert_eq!(current.later, Some(records));
        current.later = None;
        assert_eq!(current, original);
        assert_eq!(reopen(decision, None, &delivery).as_ref(), Ok(&original));
        let initial = reopen(plan, None, &delivery).expect("plan");
        assert_eq!(initial.source, PLAN);
        assert!(initial.decision.is_none() && initial.failure.is_none());
        assert!(initial.registration.is_none() && initial.later.is_none());
        let back = reopen(decision, Some(basis), &delivery).expect("return");
        assert_eq!(back.later, Some(records));
    }
    assert_eq!(reopen(plan, Some(basis), &records), Err("wrong source"));
    let wrong = Reproduction {
        script: basis.report,
        ..basis
    };
    assert_eq!(
        reopen(decision, Some(wrong), &records),
        Err("missing publication")
    );
    let read = |items: &[_]| reopen(decision, Some(basis), items);
    assert_eq!(read(&[fixed, fixed]), Err("incomplete comparison"));
    let unknown = Attempt {
        command: old.observation,
        ..old
    };
    assert_eq!(read(&[fixed, unknown]), Err("unknown invocation"));
    for conflict in [
        Attempt {
            build: fixed.build,
            ..old
        },
        Attempt {
            fixture: Passage {
                revision: PLAN,
                ..old.fixture
            },
            ..old
        },
        Attempt {
            sha256_prefix: fixed.sha256_prefix,
            ..old
        },
        Attempt {
            outcome: fixed.outcome,
            ..old
        },
    ] {
        assert_eq!(read(&[fixed, old, conflict]), Err("conflicting account"));
    }
    Ok(())
}

pub fn exercise() -> io::Result<()> {
    let report = Document::at(REPLAY, "docs/research/collaboration.md")?;
    let script = Document::at(D44, "tests/search.py")?;
    let basis = Reproduction {
        report: &report,
        script: &script,
    };
    Investigation::CommentPlan
        .read(|plan| Investigation::Comments.read(|decision| compare(&plan, &decision, basis)))
}
