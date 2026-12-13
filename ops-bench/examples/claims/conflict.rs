//! Two independent interpretations address the review of B's second version.
//! All readings, origins and rulings are simulated. R52 reports no energy data.
use super::{Body, Log};

type Key = (&'static str, u32);
const QUESTION: Key = ("R", 1);
const REVIEWER: &str = "designated reviewer";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Reading {
    key: Key,
    origin: &'static str,
    review: Key,
    answer: bool,
    grounds: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Decision {
    authority: &'static str,
    adopted: Key,
    opposed: Key,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Conflict {
    readings: [Reading; 2],
    decision: Result<Option<Decision>, &'static str>,
}

/// The review source supplies at most one ruling in this example.
/// Its sender is simulated. Arrival order never grants authority.
fn account(mut readings: [Reading; 2], ruling: Option<Decision>) -> Result<Conflict, &'static str> {
    readings.sort_unstable_by_key(|r| r.key);
    let [a, b] = readings;
    if a.review != QUESTION || b.review != QUESTION {
        return Err("wrong question");
    }
    if a.key.0 == b.key.0 || a.origin == b.origin || a.answer == b.answer {
        return Err("expected independent opposing readings");
    }
    // An invalid ruling cannot suppress either interpretation.
    let decision = ruling
        .map(|record| {
            if record.authority != REVIEWER {
                return Err("unauthorised");
            }
            let pair = (record.adopted, record.opposed);
            if pair != (a.key, b.key) && pair != (b.key, a.key) {
                return Err("wrong inputs");
            }
            Ok(record)
        })
        .transpose();
    Ok(Conflict { readings, decision })
}

pub fn exercise(log: &Log<'_>) {
    let Some(Body::Review { target, question }) = log.get(QUESTION.0, QUESTION.1) else {
        panic!("missing review")
    };
    assert_eq!(
        (target, question),
        (("B", 2), "Does summed CPU time predict energy use?")
    );
    assert!(matches!(log.get(target.0, target.1), Some(Body::Claim(_))));
    assert!(matches!(log.latest(target.0), Some((3, _))));

    let no = Reading {
        key: ("I1", 1),
        origin: "measurement review",
        review: QUESTION,
        answer: false,
        grounds: "The CPU figures alone cannot establish an energy saving.",
    };
    let yes = Reading {
        key: ("I2", 1),
        origin: "energy review",
        review: QUESTION,
        answer: true,
        grounds: "Assume fixed joules per CPU second and equal other costs.",
    };
    for invalid in [
        Reading {
            key: ("I1", 2),
            ..yes
        },
        Reading {
            origin: no.origin,
            ..yes
        },
        Reading {
            review: ("R", 2),
            ..yes
        },
        Reading {
            answer: no.answer,
            ..yes
        },
    ] {
        assert!(account([no, invalid], None).is_err());
    }

    let decision = Decision {
        authority: REVIEWER,
        adopted: no.key,
        opposed: yes.key,
    };
    let unauthorised = Decision {
        authority: yes.origin,
        ..decision
    };
    let expected = |decision| {
        Ok(Conflict {
            readings: [no, yes],
            decision,
        })
    };
    for delivered in [[no, yes], [yes, no]] {
        assert_eq!(account(delivered, None), expected(Ok(None)));
        assert_eq!(
            account(delivered, Some(unauthorised)),
            expected(Err("unauthorised"))
        );
        assert_eq!(
            account(delivered, Some(decision)),
            expected(Ok(Some(decision)))
        );
    }

    // Even identical wording under a new version needs its own ruling.
    for index in [0, 1] {
        let mut amended = [no, yes];
        amended[index].key.1 += 1;
        let stale = account(amended, Some(decision)).expect("new pair");
        assert_eq!(stale.readings, amended);
        assert_eq!(stale.decision, Err("wrong inputs"));
    }
    assert_eq!(
        account([no, yes], Some(decision)),
        expected(Ok(Some(decision)))
    );
}
