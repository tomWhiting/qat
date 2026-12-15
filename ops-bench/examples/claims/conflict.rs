//! Two independent interpretations address the review of B's second version.
//! All readings, origins, reviewers and rulings are simulated. R52 reports no
//! energy data.
//!
//! Three things about a ruling stay distinct. Its **origin** is the ledger
//! that issued it. The question, readings, reviewer IDs and ruling versions
//! are local IDs that name something only within that origin. Its **author**
//! is the local reviewer ID that wrote it. Its **authority** is that origin's
//! own designation of the author. The same name in another ledger confers
//! none, and a ledger amends only rulings it issued.
//!
//! A ledger's readings and designations come from its own record, never from
//! the input. A supplied reading counts only if it equals in full a reading
//! that ledger issued. A copied origin, key or author certifies nothing.
//!
//! Trust boundary: each ruling's origin label is taken as given. Each
//! ledger's record of its issued readings and designations is assumed to be
//! intact local state. Nothing here authenticates a sender or proves service,
//! transport, signature, storage or durability behaviour.
use super::{Body, Log};

type Key = (&'static str, u32);
/// The ledger that issued a record and scopes its local IDs.
type Origin = &'static str;
/// Two synthetic ledgers that issue identical local IDs.
const HOME: Origin = "home ledger";
const PEER: Origin = "peer ledger";
const QUESTION: Key = ("R", 1);
/// Both ledgers use the same local reviewer IDs. Within one ledger the
/// designated reviewers are equally authorised. Neither seniority nor arrival
/// breaks a tie.
const REVIEWERS: [&str; 2] = ["first designated reviewer", "second designated reviewer"];
const DESIGNATED: [Option<&str>; 2] = [Some(REVIEWERS[0]), Some(REVIEWERS[1])];
const ORIGINAL: [u32; 2] = [1, 1];
/// One delivery stream carries both ledgers' rulings.
const CAPACITY: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Reading {
    origin: Origin,
    key: Key,
    author: &'static str,
    review: Key,
    answer: bool,
    grounds: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Decision {
    origin: Origin,
    review: Key,
    author: &'static str,
    parent: Option<RulingKey>,
    adopted: Key,
    opposed: Key,
}

// The two roles can be reversed under one key, which is a replay conflict.
// A different origin, question or input version owns a different history.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct RulingKey {
    origin: Origin,
    review: Key,
    inputs: [Key; 2],
    author: &'static str,
    version: u32,
}

impl Decision {
    // Within this question and input pair each reviewer has one original and
    // at most one amendment. The amendment must name its own original.
    fn key(self) -> RulingKey {
        let mut inputs = [self.adopted, self.opposed];
        inputs.sort_unstable();
        RulingKey {
            origin: self.origin,
            review: self.review,
            inputs,
            author: self.author,
            version: if self.parent.is_some() { 2 } else { 1 },
        }
    }

    /// Only the issuing ledger can hold this ruling's parent.
    fn foreign_parent(self) -> bool {
        self.parent
            .is_some_and(|parent| parent.origin != self.origin)
    }
}

type Local = (Key, [Key; 2], &'static str, u32);

impl RulingKey {
    /// The rejected alternative: local IDs without their origin.
    const fn local(self) -> Local {
        (self.review, self.inputs, self.author, self.version)
    }
}

/// One ledger's own record. Reviewer slot `i` resolves `heads[i]`, and `None`
/// is a withdrawn designation.
#[derive(Clone, Copy, Debug)]
struct Ledger<'a> {
    origin: Origin,
    issued: &'a [Reading],
    reviewers: [Option<&'static str>; 2],
}

impl Ledger<'_> {
    /// The single pair a test ledger issued.
    fn pair(self) -> [Reading; 2] {
        self.issued.try_into().expect("one issued pair")
    }
}

const fn home(issued: &[Reading]) -> Ledger<'_> {
    Ledger {
        origin: HOME,
        issued,
        reviewers: DESIGNATED,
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
    origin: Origin,
    readings: [Reading; 2],
    ruling: Ruling,
    /// Keep the sender and both input versions even on rejection.
    rejected: [Option<(Decision, &'static str)>; CAPACITY],
}

/// One ledger's account of its question. Another origin's rulings share the
/// delivery stream but belong to a separate history. Senders are simulated.
fn account(
    ledger: Ledger<'_>,
    question: Key,
    mut readings: [Reading; 2],
    delivered: &[Decision],
    heads: [u32; 2],
) -> Result<Conflict, &'static str> {
    if !readings.iter().all(|r| ledger.issued.contains(r)) {
        return Err("unissued reading");
    }
    let origin = ledger.origin;
    readings.sort_unstable_by_key(|r| r.key);
    let [a, b] = readings;
    if a.review != question || b.review != question {
        return Err("wrong question");
    }
    if a.key.0 == b.key.0 || a.author == b.author || a.answer == b.answer {
        return Err("expected independent opposing readings");
    }
    let mut rejected = [None; CAPACITY];
    if delivered.len() > rejected.len() {
        return Err("too many rulings");
    }
    let mut accepted = [None; 2];
    let mut amendments = [None; 2];
    let mut disputed = [false; 2];
    for (i, &record) in delivered.iter().enumerate() {
        if record.origin != origin || record.review != question || delivered[..i].contains(&record)
        {
            continue;
        }
        // Identical local IDs elsewhere cannot make another ledger's ruling
        // a parent here. The record never occupies its key.
        if record.foreign_parent() {
            rejected[i] = Some((record, "foreign parent"));
            continue;
        }
        // Only this ledger's own designation authorises the author.
        let designated = |name| name == Some(record.author);
        let Some(reviewer) = ledger.reviewers.into_iter().position(designated) else {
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
            .any(|&other| other != record && other.key() == key && !other.foreign_parent())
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
        origin,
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
    // The peer ledger issues the same local IDs, even with the same bodies.
    // Under the existing rules an ID and version name one event per ledger.
    let mut peer = Log::default();
    for (id, version) in [("B", 1), target, QUESTION] {
        let body = log.get(id, version).expect("cited version");
        assert_eq!(peer.append(id, version, body), Ok(true));
    }
    assert_eq!(
        peer.get(QUESTION.0, QUESTION.1),
        log.get(QUESTION.0, QUESTION.1)
    );

    let no = Reading {
        origin: HOME,
        key: ("I1", 1),
        author: "measurement review",
        review: QUESTION,
        answer: false,
        grounds: "The CPU figures alone cannot establish an energy saving.",
    };
    let yes = Reading {
        origin: HOME,
        key: ("I2", 1),
        author: "energy review",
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
            author: no.author,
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
        let shown = account(home(&[no, invalid]), QUESTION, [no, invalid], &[], ORIGINAL);
        assert!(shown.is_err_and(|e| e != "unissued reading"));
    }

    challenge(no, yes);
}

fn challenge(no: Reading, yes: Reading) {
    let first = Decision {
        origin: HOME,
        review: QUESTION,
        author: REVIEWERS[0],
        parent: None,
        adopted: no.key,
        opposed: yes.key,
    };
    let second = Decision {
        origin: HOME,
        review: QUESTION,
        author: REVIEWERS[1],
        parent: None,
        adopted: yes.key,
        opposed: no.key,
    };
    // A reading's author holds no designation to rule on it.
    let unauthorised = Decision {
        author: yes.author,
        ..first
    };
    let reversal = Decision {
        author: REVIEWERS[0],
        ..second
    };
    let agreed = Decision {
        author: REVIEWERS[1],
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
    origins(pair, first, second, agreed);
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
        account(
            home(&pair),
            QUESTION,
            pair,
            &[first; CAPACITY + 1],
            ORIGINAL
        ),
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
            origin: HOME,
            review: QUESTION,
            author: REVIEWERS[1],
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
            let shown =
                account(home(&pair), QUESTION, pair, &order, basis).expect("complete basis");
            assert_eq!(shown.readings, pair);
            assert_eq!(shown.ruling, expected);
            assert_eq!(shown.rejected, [None; CAPACITY]);
        }
    }
    let current = |history: &[Decision]| account(home(&pair), QUESTION, pair, history, now);
    assert_eq!(current(&[change, first]), Err("missing parent"));
    assert_eq!(current(&[first, second]), Err("missing amendment"));
    // Neither the other reviewer's original nor the amendment is its parent.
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
        let earlier = account(home(&pair), QUESTION, pair, &order, ORIGINAL).expect("originals");
        assert_eq!(earlier.ruling, split);
        assert_eq!(earlier.rejected, [None; CAPACITY]);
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
    let issued = [a, b];
    let ledger = home(&issued);
    for readings in [[a, b], [b, a]] {
        for order in [delivered, reversed] {
            let shown = account(ledger, QUESTION, readings, &order, ORIGINAL).expect("valid pair");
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
    // One ledger issued both pairs.
    let issued = [pair[0], pair[1], other_pair[0], other_pair[1]];
    let ledger = home(&issued);
    assert_eq!(
        account(ledger, QUESTION, other_pair, &[], ORIGINAL),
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
            let shown = account(ledger, QUESTION, pair, &order, heads).expect("first question");
            assert_eq!(shown.ruling, expected);
            assert_eq!(
                shown,
                account(ledger, QUESTION, pair, &[first, second, change], heads)
                    .expect("local history")
            );
        }
        let separate =
            account(ledger, question, other_pair, &order, ORIGINAL).expect("other question");
        assert_eq!(separate.ruling, Ruling::Settled(other));
        assert_eq!(
            separate,
            account(ledger, question, other_pair, &[other], ORIGINAL).expect("local history")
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
                let shown = account(ledger, review, readings, &order, basis)
                    .expect("independent amendments");
                assert_eq!(shown.ruling, Ruling::Settled(expected));
                assert_eq!(shown.rejected, [None; CAPACITY]);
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
            account(ledger, QUESTION, pair, &order, now),
            Err("wrong succession")
        );
        assert_eq!(
            account(ledger, QUESTION, pair, &order, ORIGINAL)
                .expect("earlier split")
                .ruling,
            split
        );
    }
    assert_eq!(
        account(ledger, QUESTION, pair, &[change, first, other], now),
        Err("missing parent")
    );
}

type History<'a> = (Ledger<'a>, [Decision; 3], [u32; 2], Ruling, Ruling);

/// Both ledgers issue R@1, I1@1, I2@1 and the same reviewer IDs into one
/// delivery stream. Each keeps its own readings, answers, dissent and amendment.
fn origins(pair: [Reading; 2], first: Decision, second: Decision, agreed: Decision) {
    let change = Decision {
        parent: Some(second.key()),
        ..agreed
    };
    let home: History = (
        home(&pair),
        [first, second, change],
        [1, 2],
        Ruling::Split([first, second]),
        Ruling::Concur([first, change]),
    );
    // The peer reuses every local ID, with opposite answers and grounds.
    let [no, yes] = pair;
    let peer_pair = [
        Reading {
            origin: PEER,
            answer: yes.answer,
            grounds: yes.grounds,
            ..no
        },
        Reading {
            origin: PEER,
            answer: no.answer,
            grounds: no.grounds,
            ..yes
        },
    ];
    // In the peer ledger the first reviewer adopts I2, then changes to I1.
    let from_peer = |ruling: Decision| Decision {
        origin: PEER,
        ..ruling
    };
    let opposite = from_peer(Decision {
        author: first.author,
        ..second
    });
    let same = from_peer(second);
    let amended = Decision {
        parent: Some(opposite.key()),
        ..from_peer(first)
    };
    let peer: History = (
        Ledger {
            origin: PEER,
            issued: &peer_pair,
            reviewers: DESIGNATED,
        },
        [opposite, same, amended],
        [2, 1],
        Ruling::Concur([opposite, same]),
        Ruling::Split([amended, same]),
    );

    // Keyed by local IDs alone, as before, the ledgers collide. Opposite first
    // answers share a key, the second rulings differ only by origin and the
    // peer amendment names the home original.
    let local = |ruling: Decision| ruling.key().local();
    assert_eq!(
        (local(opposite), local(same)),
        (local(first), local(second))
    );
    assert_ne!(opposite.adopted, first.adopted);
    assert_eq!(
        same,
        Decision {
            origin: PEER,
            ..second
        }
    );
    assert_eq!(amended.parent.map(RulingKey::local), Some(local(first)));
    assert!(opposite.key() != first.key() && same.key() != second.key());

    let stream = [first, opposite, second, same, change, amended];
    let mut reversed = stream;
    reversed.reverse();
    for order in [stream, reversed] {
        for (ledger, own, now, before, after) in [home, peer] {
            let [a, b] = ledger.pair();
            for readings in [[a, b], [b, a]] {
                for (heads, expected) in [(ORIGINAL, before), (now, after), (ORIGINAL, before)] {
                    let shown = account(ledger, QUESTION, readings, &order, heads).expect("shared");
                    assert_eq!((shown.origin, shown.readings), (ledger.origin, [a, b]));
                    assert_eq!(shown.ruling, expected);
                    assert_eq!(shown.rejected, [None; CAPACITY]);
                    let alone = account(ledger, QUESTION, readings, &own, heads).expect("alone");
                    assert_eq!(shown, alone);
                }
            }
        }
    }

    substitution(&home, &peer, &[&stream, &reversed]);
    withdrawal(&home, &peer, &[&stream, &reversed]);
    foreign_parents(&home, &peer, &stream);
}

/// Neither ledger accepts a reading it did not issue, whatever labels it
/// carries. HOME's saved ruling keeps the answers and grounds it reviewed.
fn substitution(&home: &History, &peer: &History, orders: &[&[Decision]]) {
    let [no, yes] = home.0.pair();
    let [peer_no, peer_yes] = peer.0.pair();
    let copied = |r: Reading| Reading { origin: HOME, ..r };
    let forged = [
        [peer_no, peer_yes],
        [copied(peer_no), copied(peer_yes)],
        [copied(peer_no), yes],
        [no, copied(peer_yes)],
        [
            Reading {
                grounds: peer_no.grounds,
                ..no
            },
            yes,
        ],
        [
            no,
            Reading {
                grounds: peer_yes.grounds,
                ..yes
            },
        ],
        [no, yes],
    ];
    for (ledger, _, amended, ..) in [home, peer] {
        for [a, b] in forged {
            if [a, b] == ledger.pair() {
                continue;
            }
            for readings in [[a, b], [b, a]] {
                for &order in orders {
                    for heads in [ORIGINAL, amended] {
                        assert_eq!(
                            account(ledger, QUESTION, readings, order, heads),
                            Err("unissued reading"),
                            "provenance: {} must refuse {readings:?} at {heads:?}",
                            ledger.origin
                        );
                    }
                }
            }
        }
    }
    for &order in orders {
        for readings in [[no, yes], [yes, no]] {
            let shown = account(home.0, QUESTION, readings, order, ORIGINAL).expect("home pair");
            assert_eq!((shown.readings, shown.ruling), ([no, yes], home.3));
        }
    }
}

/// PEER alone withdraws its second reviewer. HOME still designates the same
/// local ID, and that reviewer's HOME amendment still applies.
fn withdrawal(&home: &History, &peer: &History, orders: &[&[Decision]]) {
    let (designated, [opposite, same, amended], now, ..) = peer;
    let ([first, _, change], home_now) = (home.1, home.2);
    assert_eq!((same.author, change.author), (REVIEWERS[1], REVIEWERS[1]));
    let withdrawn = Ledger {
        reviewers: [designated.reviewers[0], None],
        ..designated
    };
    // Controls: a second body from the withdrawn reviewer and a foreign parent.
    let flip = Decision {
        adopted: same.opposed,
        opposed: same.adopted,
        ..same
    };
    let foreign = Decision {
        parent: Some(first.key()),
        ..amended
    };
    for &plain in orders {
        let mut controls = [foreign; CAPACITY];
        controls[..6].copy_from_slice(plain);
        controls[6] = flip;
        for (order, conflict) in [(plain, None), (&controls[..], Some(flip))] {
            let mut expected = [None; CAPACITY];
            expected[0] = Some((same, "unauthorised"));
            if let Some(flip) = conflict {
                expected[1] = Some((flip, "unauthorised"));
                expected[2] = Some((foreign, "foreign parent"));
            }
            expected.sort_unstable();
            for heads in [ORIGINAL, now, ORIGINAL] {
                let solo = if heads == now { amended } else { opposite };
                let shown = account(withdrawn, QUESTION, withdrawn.pair(), order, heads)
                    .expect("withdrawn peer");
                assert_eq!(
                    (shown.ruling, shown.rejected),
                    (Ruling::Settled(solo), expected),
                    "designation: PEER alone must refuse its withdrawn reviewer"
                );
                // With the designation held, the same pair is a visible conflict.
                if let Some(flip) = conflict {
                    let held = account(designated, QUESTION, designated.pair(), order, heads)
                        .expect("designated peer");
                    let mut conflicts = [None; CAPACITY];
                    conflicts[..3].copy_from_slice(&[
                        Some((same, "conflicting replay")),
                        Some((flip, "conflicting replay")),
                        Some((foreign, "foreign parent")),
                    ]);
                    conflicts.sort_unstable();
                    assert_eq!(
                        (held.ruling, held.rejected),
                        (Ruling::Settled(solo), conflicts)
                    );
                }
            }
            for heads in [ORIGINAL, home_now, ORIGINAL] {
                let shown = account(home.0, QUESTION, home.0.pair(), order, heads);
                let alone = account(home.0, QUESTION, home.0.pair(), &home.1, heads);
                assert_eq!(shown, alone, "HOME is unchanged by PEER's withdrawal");
                let ruling = if heads == home_now { home.4 } else { home.3 };
                assert_eq!(shown.map(|c| c.ruling), Ok(ruling));
            }
        }
    }
}

/// Each foreign parent has the same local IDs as a parent its issuer holds.
/// The legitimate amendment under the same key still succeeds.
fn foreign_parents(&home: &History, &peer: &History, stream: &[Decision; 6]) {
    let ([first, _, change], [_, same, amended]) = (home.1, peer.1);
    let into_home = Decision {
        parent: Some(first.key()),
        ..amended
    };
    let into_peer = Decision {
        parent: Some(same.key()),
        ..change
    };
    assert_eq!(
        into_home.parent.map(RulingKey::local),
        amended.parent.map(RulingKey::local)
    );
    assert_eq!(
        into_peer.parent.map(RulingKey::local),
        change.parent.map(RulingKey::local)
    );
    assert_eq!(
        (into_home.key(), into_peer.key()),
        (amended.key(), change.key())
    );
    for (foreign, issuer, target) in [(into_home, peer, home), (into_peer, home, peer)] {
        let mut late = [foreign; 7];
        late[..6].copy_from_slice(stream);
        let mut early = late;
        early.reverse();
        refused(foreign, issuer, stream, &[&late, &early]);
        untouched(target, stream, &[&late, &early]);
        // Alone it cannot stand in for the issuer's missing amendment.
        let originals = [foreign, issuer.1[0], issuer.1[1], target.1[0], target.1[1]];
        let missing = account(issuer.0, QUESTION, issuer.0.pair(), &originals, issuer.2);
        assert_eq!(missing, Err("missing amendment"));
        let view = account(target.0, QUESTION, target.0.pair(), &originals, ORIGINAL);
        let view = view.expect("target");
        assert_eq!(view.ruling, target.3);
        assert_eq!(view.rejected, [None; CAPACITY]);
    }
    let mut both = [into_home; CAPACITY];
    both[1..7].copy_from_slice(stream);
    both[7] = into_peer;
    refused(into_home, peer, stream, &[&both]);
    refused(into_peer, home, stream, &[&both]);
}

/// The issuer refuses the foreign parent. Its ruling matches its history
/// without that record.
fn refused(
    foreign: Decision,
    (issuer, _, now, before, after): History,
    stream: &[Decision],
    orders: &[&[Decision]],
) {
    let pair = issuer.pair();
    for &order in orders {
        for (heads, expected) in [(ORIGINAL, before), (now, after), (ORIGINAL, before)] {
            let shown = account(issuer, QUESTION, pair, order, heads).expect("issuer");
            let clean = account(issuer, QUESTION, pair, stream, heads).expect("issuer alone");
            assert_eq!(shown.ruling, expected);
            assert_eq!(
                (shown.readings, shown.ruling),
                (clean.readings, clean.ruling)
            );
            let mut refused = shown.rejected.into_iter().flatten();
            assert_eq!(refused.next(), Some((foreign, "foreign parent")));
            assert_eq!(refused.next(), None);
        }
    }
}

/// The named ledger's whole account is unchanged, refusals included.
fn untouched((target, _, now, ..): History, stream: &[Decision], orders: &[&[Decision]]) {
    let pair = target.pair();
    for &order in orders {
        for heads in [ORIGINAL, now, ORIGINAL] {
            assert_eq!(
                account(target, QUESTION, pair, order, heads),
                account(target, QUESTION, pair, stream, heads)
            );
        }
    }
}
