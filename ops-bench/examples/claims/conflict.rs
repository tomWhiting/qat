//! Two independent interpretations address the review of B's second version.
//! All readings, origins, reviewers and rulings are simulated. R52 reports no
//! energy data.
use super::{Body, Log};

type Key = (&'static str, u32);
const QUESTION: Key = ("R", 1);
/// Equally authorised. Neither seniority nor arrival breaks a tie.
const REVIEWERS: [&str; 2] = ["first designated reviewer", "second designated reviewer"];
const ORIGINAL: [u32; 2] = [1, 1];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Reading {
    key: Key,
    origin: &'static str,
    review: Key,
    answer: bool,
    grounds: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Decision {
    review: Key,
    authority: &'static str,
    parent: Option<RulingKey>,
    adopted: Key,
    opposed: Key,
}

// The two roles can be reversed under one key, which is a replay conflict.
// A different question or input version owns a different ruling history.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct RulingKey {
    review: Key,
    inputs: [Key; 2],
    authority: &'static str,
    version: u32,
}

impl Decision {
    // Within this question and input pair each peer has one original and
    // at most one amendment. The amendment must name its own original.
    fn key(self) -> RulingKey {
        let mut inputs = [self.adopted, self.opposed];
        inputs.sort_unstable();
        RulingKey {
            review: self.review,
            inputs,
            authority: self.authority,
            version: if self.parent.is_some() { 2 } else { 1 },
        }
    }
}

/// Accepted rulings in reviewer order, never arrival order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ruling {
    Open,
    Settled(Decision),
    Concur([Decision; 2]),
    Split([Decision; 2]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Conflict {
    readings: [Reading; 2],
    ruling: Ruling,
    /// Keep the sender and both input versions even on rejection.
    rejected: [Option<(Decision, &'static str)>; 4],
}

/// At most four rulings arrive in this example. Their senders are simulated.
fn account(
    question: Key,
    mut readings: [Reading; 2],
    delivered: &[Decision],
    heads: [u32; 2],
) -> Result<Conflict, &'static str> {
    readings.sort_unstable_by_key(|r| r.key);
    let [a, b] = readings;
    if a.review != question || b.review != question {
        return Err("wrong question");
    }
    if a.key.0 == b.key.0 || a.origin == b.origin || a.answer == b.answer {
        return Err("expected independent opposing readings");
    }
    let mut rejected = [None; 4];
    if delivered.len() > rejected.len() {
        return Err("too many rulings");
    }
    let mut accepted = [None; 2];
    let mut amendments = [None; 2];
    let mut disputed = [false; 2];
    for (i, &record) in delivered.iter().enumerate() {
        if record.review != question || delivered[..i].contains(&record) {
            continue;
        }
        let Some(reviewer) = REVIEWERS.iter().position(|&name| name == record.authority) else {
            rejected[i] = Some((record, "unauthorised"));
            continue;
        };
        let key = record.key();
        if key.version > heads[reviewer] {
            continue;
        }
        if key.inputs != [a.key, b.key] {
            rejected[i] = Some((record, "wrong inputs"));
        } else if delivered
            .iter()
            .any(|&other| other != record && other.key() == key)
        {
            disputed[reviewer] |= record.parent.is_some();
            rejected[i] = Some((record, "conflicting replay"));
        } else if record.parent.is_some() {
            amendments[reviewer] = Some(record);
        } else {
            accepted[reviewer] = Some(record);
        }
    }
    // Resolve the requested basis only after seeing every delivery.
    for (i, head) in heads.into_iter().enumerate() {
        if head == 1 {
            continue;
        }
        let original = accepted[i].ok_or("missing parent")?;
        if head == 2 && disputed[i] {
            accepted[i] = None;
            continue;
        }
        let amendment = amendments[i].ok_or("missing amendment")?;
        if amendment.key().version != head || amendment.parent != Some(original.key()) {
            return Err("wrong succession");
        }
        accepted[i] = Some(amendment);
    }
    let ruling = match accepted {
        [None, None] => Ruling::Open,
        [Some(one), None] | [None, Some(one)] => Ruling::Settled(one),
        [Some(x), Some(y)] if x.adopted == y.adopted => Ruling::Concur([x, y]),
        [Some(x), Some(y)] => Ruling::Split([x, y]),
    };
    rejected.sort_unstable();
    Ok(Conflict {
        readings,
        ruling,
        rejected,
    })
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
        assert!(account(QUESTION, [no, invalid], &[], ORIGINAL).is_err());
    }

    challenge(no, yes);
}

fn challenge(no: Reading, yes: Reading) {
    let first = Decision {
        review: QUESTION,
        authority: REVIEWERS[0],
        parent: None,
        adopted: no.key,
        opposed: yes.key,
    };
    let second = Decision {
        review: QUESTION,
        authority: REVIEWERS[1],
        parent: None,
        adopted: yes.key,
        opposed: no.key,
    };
    let unauthorised = Decision {
        authority: yes.origin,
        ..first
    };
    let reversal = Decision {
        authority: REVIEWERS[0],
        ..second
    };
    let agreed = Decision {
        authority: REVIEWERS[1],
        ..first
    };
    let pair = [no, yes];
    let split = Ruling::Split([first, second]);
    check(pair, [], &Ruling::Open, &[]);
    check(pair, [second], &Ruling::Settled(second), &[]);
    check(pair, [first, second], &split, &[]);
    check(pair, [second, first, second, first], &split, &[]);
    check(pair, [agreed, first], &Ruling::Concur([first, agreed]), &[]);
    amendment(pair, first, second, agreed);
    for question in [("S", 1), ("R", 2)] {
        separate_questions(question, pair, first, second, agreed);
    }
    check(
        pair,
        [first, unauthorised, second, unauthorised],
        &split,
        &[(unauthorised, "unauthorised")],
    );
    assert_eq!(
        account(QUESTION, pair, &[first; 5], ORIGINAL),
        Err("too many rulings")
    );

    // A refusal must still identify whose rulings contradicted each other.
    let refused = [
        (first, "conflicting replay"),
        (reversal, "conflicting replay"),
    ];
    check(
        pair,
        [first, reversal, second],
        &Ruling::Settled(second),
        &refused,
    );
    check(pair, [first, reversal], &Ruling::Open, &refused);
    check(
        pair,
        [second, agreed],
        &Ruling::Open,
        &[
            (agreed, "conflicting replay"),
            (second, "conflicting replay"),
        ],
    );

    // Even identical wording under a new version needs its own ruling.
    for index in [0, 1] {
        let mut amended = pair;
        amended[index].key.1 += 1;
        let stale = [(first, "wrong inputs"), (second, "wrong inputs")];
        check(amended, [first, second], &Ruling::Open, &stale);
        let fresh = Decision {
            review: QUESTION,
            authority: REVIEWERS[1],
            parent: None,
            adopted: amended[1].key,
            opposed: amended[0].key,
        };
        // Neither sender's stale ruling can mask the fresh one.
        check(
            amended,
            [first, fresh, second],
            &Ruling::Settled(fresh),
            &stale,
        );
    }
}

fn amendment(pair: [Reading; 2], first: Decision, second: Decision, agreed: Decision) {
    let change = Decision {
        parent: Some(second.key()),
        ..agreed
    };
    let now = [1, 2];
    let split = Ruling::Split([first, second]);
    let together = Ruling::Concur([first, change]);
    // The amendment arrives first. A duplicate original arriving last
    // cannot undo it. Replay both cuts from the same complete deliveries.
    for order in [
        [change, first, second, second],
        [second, second, first, change],
    ] {
        for (basis, expected) in [(ORIGINAL, split), (now, together), (ORIGINAL, split)] {
            let shown = account(QUESTION, pair, &order, basis).expect("complete basis");
            assert_eq!(shown.readings, pair);
            assert_eq!(shown.ruling, expected);
            assert_eq!(shown.rejected, [None; 4]);
        }
    }
    let current = |history: &[Decision]| account(QUESTION, pair, history, now);
    assert_eq!(current(&[change, first]), Err("missing parent"));
    assert_eq!(current(&[first, second]), Err("missing amendment"));
    // Neither a peer's original nor the amendment itself is its parent.
    for parent in [first.key(), change.key()] {
        let wrong = Decision {
            parent: Some(parent),
            ..change
        };
        assert_eq!(current(&[wrong, first, second]), Err("wrong succession"));
    }
    let mut stale = second;
    stale.adopted.1 += 1;
    assert_eq!(current(&[change, first, stale]), Err("missing parent"));
    let wrong = Decision {
        parent: Some(stale.key()),
        ..change
    };
    assert_eq!(current(&[first, second, wrong]), Err("wrong succession"));
    // Two different answers to the same amendment exist. Neither is
    // missing, and the original must not stand in for either one.
    let other = Decision {
        parent: change.parent,
        ..second
    };
    for order in [
        [change, second, first, other],
        [other, first, second, change],
    ] {
        let shown = current(&order).expect("both amendments delivered");
        assert_eq!(shown.ruling, Ruling::Settled(first));
        let mut refused = shown.rejected.into_iter().flatten();
        for body in [change, other] {
            assert_eq!(refused.next(), Some((body, "conflicting replay")));
        }
        assert_eq!(refused.next(), None);
        let earlier = account(QUESTION, pair, &order, ORIGINAL).expect("originals");
        assert_eq!(earlier.ruling, split);
        assert_eq!(earlier.rejected, [None; 4]);
    }
    // Remove only the parent link and the same reversal is a conflict.
    check(
        pair,
        [agreed, first, second, second],
        &Ruling::Settled(first),
        &[
            (agreed, "conflicting replay"),
            (second, "conflicting replay"),
        ],
    );
}

/// Compare each delivery order with the labelled account, including refusals.
fn check<const N: usize>(
    [a, b]: [Reading; 2],
    delivered: [Decision; N],
    ruling: &Ruling,
    refused: &[(Decision, &str)],
) {
    let mut reversed = delivered;
    reversed.reverse();
    for readings in [[a, b], [b, a]] {
        for order in [delivered, reversed] {
            let shown = account(QUESTION, readings, &order, ORIGINAL).expect("valid pair");
            assert_eq!(shown.readings, [a, b]);
            assert_eq!(&shown.ruling, ruling);
            let mut rejected = shown.rejected.into_iter().flatten();
            for &expected in refused {
                assert_eq!(rejected.next(), Some(expected));
            }
            assert_eq!(rejected.next(), None);
        }
    }
}

// A separate question and a later version of the original question both
// reuse the local reading labels, reviewers and ruling version numbers.
fn separate_questions(
    question: Key,
    pair: [Reading; 2],
    first: Decision,
    second: Decision,
    agreed: Decision,
) {
    let other_pair = pair.map(|r| Reading {
        review: question,
        ..r
    });
    let other = Decision {
        review: question,
        ..agreed
    };
    let change = Decision {
        parent: Some(second.key()),
        ..agreed
    };
    let now = [1, 2];
    let split = Ruling::Split([first, second]);
    let together = Ruling::Concur([first, change]);
    assert_eq!(
        account(QUESTION, other_pair, &[], ORIGINAL),
        Err("wrong question")
    );
    check(pair, [first, second, other], &split, &[]);

    // Each projection from the shared four deliveries must equal an
    // isolated rebuild, including refusals and the exact question.
    for order in [
        [change, first, second, other],
        [other, second, first, change],
    ] {
        for (heads, expected) in [(ORIGINAL, split), (now, together), (ORIGINAL, split)] {
            let shown = account(QUESTION, pair, &order, heads).expect("first question");
            assert_eq!(shown.ruling, expected);
            assert_eq!(
                shown,
                account(QUESTION, pair, &[first, second, change], heads).expect("local history")
            );
        }
        let separate = account(question, other_pair, &order, ORIGINAL).expect("other question");
        assert_eq!(separate.ruling, Ruling::Settled(other));
        assert_eq!(
            separate,
            account(question, other_pair, &[other], ORIGINAL).expect("local history")
        );
    }

    // The same reviewer can also amend both questions, in opposite directions.
    let opposite = Decision {
        review: question,
        parent: Some(other.key()),
        ..second
    };
    for order in [
        [change, opposite, other, second],
        [second, other, opposite, change],
    ] {
        for (review, readings, original, update) in [
            (QUESTION, pair, second, change),
            (question, other_pair, other, opposite),
        ] {
            for (basis, expected) in [(ORIGINAL, original), (now, update), (ORIGINAL, original)] {
                let shown =
                    account(review, readings, &order, basis).expect("independent amendments");
                assert_eq!(shown.ruling, Ruling::Settled(expected));
                assert_eq!(shown.rejected, [None; 4]);
            }
        }
    }

    // Even a local original with the same author and version cannot
    // repair a link to another question's original.
    let wrong = Decision {
        parent: Some(other.key()),
        ..change
    };
    for order in [[wrong, first, second, other], [other, second, first, wrong]] {
        assert_eq!(
            account(QUESTION, pair, &order, now),
            Err("wrong succession")
        );
        assert_eq!(
            account(QUESTION, pair, &order, ORIGINAL)
                .expect("earlier split")
                .ruling,
            split
        );
    }
    assert_eq!(
        account(QUESTION, pair, &[change, first, other], now),
        Err("missing parent")
    );
}
