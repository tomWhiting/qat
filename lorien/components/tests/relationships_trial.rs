//! A relationship can leave the visible page. Only the caller chooses a hop.
//! The test authority and the generated index are independent sources.

#[path = "relationships_trial/query.rs"]
pub mod query;
#[path = "relationships_trial/scale.rs"]
mod scale;

use lorien::{Area, Error, Point};
use lorien_components::Rows;
use query::{
    Direction::{Incoming, Outgoing},
    Link, Lookup, Question, Source, page,
};

const fn outgoing(subject: u64) -> Question {
    Question {
        subject,
        direction: Outgoing,
    }
}

const fn incoming(subject: u64) -> Question {
    Question {
        subject,
        direction: Incoming,
    }
}

type Fact = (Link, &'static str);
const fn fact(id: u64, from: u64, to: u64, basis: &'static str) -> Fact {
    (Link { id, from, to }, basis)
}

// Small linear reference. Visible ordinals are assigned after authorisation.
#[derive(Clone, Copy, Default)]
struct Reader<'a> {
    facts: &'a [Fact],
    hidden_link: Option<u64>,
    hidden_subject: Option<u64>,
}

impl Reader<'_> {
    fn visible(&self, subject: u64) -> bool {
        self.hidden_subject != Some(subject)
    }

    fn permitted(&self, q: Question) -> impl Iterator<Item = Fact> {
        self.facts.iter().copied().filter(move |(link, _)| {
            self.hidden_link != Some(link.id)
                && self.visible(link.from)
                && self.visible(link.to)
                && link.destination(q).is_some()
        })
    }
}

impl Source for Reader<'_> {
    type Basis = &'static str;

    fn count(&self, q: Question) -> usize {
        self.permitted(q).count()
    }

    fn read(&self, q: Question, key: Lookup) -> Option<Fact> {
        let mut rows = self.permitted(q);
        match key {
            Lookup::Row(index) => rows.nth(index),
            Lookup::Id(id) => {
                let mut matches = rows.filter(|(link, _)| link.id == id);
                let answer = matches.next()?;
                matches.next().is_none().then_some(answer)
            }
        }
    }
}

const BLOCK: u64 = 4;
const INVESTIGATION: u64 = 40;
const MEASUREMENT: u64 = 41;
const TRIAL: u64 = 42;
const PLAYBACK: [Fact; 6] = [
    fact(101, BLOCK, INVESTIGATION, "9.2 ms read in 13.6 ms playback"),
    fact(102, BLOCK, INVESTIGATION, "Shared capture of block 4"),
    fact(103, INVESTIGATION, MEASUREMENT, "Cold read of block 4"),
    fact(104, MEASUREMENT, TRIAL, "Read falls from 9.2 to 1.8 ms"),
    fact(
        105,
        INVESTIGATION,
        TRIAL,
        "Prefetch moves work off callback",
    ),
    fact(106, TRIAL, BLOCK, "6.2 ms projected playback"),
];

#[test]
fn a_one_row_window_can_leave_and_return_by_another_line() {
    let reader = Reader {
        facts: &PLAYBACK,
        ..Reader::default()
    };
    let hop = |start, offset| {
        let result = page::<1, _>(&reader, outgoing(start), offset).expect("consistent page");
        let (address, explanation) = result.rows[0].expect("visible relationship");
        assert_eq!(
            address.open(&reader),
            Some((address.destination, explanation))
        );
        println!("{start} -- {explanation} --> {}", address.destination);
        address
    };
    let read = hop(BLOCK, 0);
    let capture = hop(BLOCK, 1);
    assert_ne!(read.id, capture.id);
    assert_eq!(read.destination, capture.destination);
    assert_eq!(read.open(&reader), Some((INVESTIGATION, PLAYBACK[0].1)));
    let measure = hop(read.destination, 0);
    assert_eq!(measure.destination, MEASUREMENT);
    let trial = hop(measure.destination, 0);
    assert_eq!(trial.destination, TRIAL);
    assert_eq!(trial.open(&reader), Some((TRIAL, PLAYBACK[3].1)));
    assert_eq!(hop(trial.destination, 0).destination, BLOCK);
    assert_eq!(hop(read.destination, 1).destination, TRIAL);
}

const FILE_A: u64 = 201;
const FILE_B: u64 = 202;
const CHANGES: [Fact; 3] = [
    fact(301, 17, FILE_A, "Changed the reader"),
    fact(302, 17, FILE_B, "Changed the test"),
    fact(303, 18, FILE_B, "Extended the test"),
];

#[test]
fn one_change_from_either_end_survives_a_new_first_row() -> Result<(), Error> {
    let mut reader = Reader {
        facts: &CHANGES[..2],
        ..Reader::default()
    };
    let files = page::<2, _>(&reader, outgoing(17), 0).expect("files changed in 17");
    let revisions = page::<2, _>(&reader, incoming(FILE_B), 0).expect("changes to B");
    assert_eq!((files.total, revisions.total), (2, 1));
    let area = Area::rect(Point::default(), 320., 80.)?;
    let rows = Rows::new(&area, files.total)?;
    let (file, basis) = files.rows[rows.pick(Point::new(20., 60.))?].expect("second row");
    let (revision, why) = revisions.rows[0].expect("first revision");
    assert_eq!((file.id, basis), (revision.id, why));
    assert_eq!(file.open(&reader), Some((FILE_B, "Changed the test")));

    let updated = [CHANGES[2], CHANGES[0], CHANGES[1]];
    reader.facts = &updated;
    let current = page::<2, _>(&reader, incoming(FILE_B), 0).expect("updated view");
    assert_eq!(current.total, 2);
    assert_eq!(current.rows[0].expect("new first row").0.destination, 18);
    assert_eq!(current.rows[1], revisions.rows[0]);
    assert_eq!(revision.open(&reader), Some((17, "Changed the test")));
    Ok(())
}

#[test]
fn a_shared_address_cannot_reveal_a_private_connection() {
    let mut owner = Reader {
        facts: &PLAYBACK,
        ..Reader::default()
    };
    let other = Reader {
        hidden_link: Some(101),
        ..owner
    };
    let absent = Reader {
        facts: &PLAYBACK[1..],
        ..owner
    };
    assert!(other.visible(BLOCK) && other.visible(INVESTIGATION));
    for q in [outgoing(BLOCK), incoming(INVESTIGATION)] {
        let original = page::<2, _>(&owner, q, 0).expect("two choices");
        let secret = original.rows[0].expect("first association").0;
        let public = original.rows[1].expect("parallel association").0;
        assert_eq!(secret.id, 101);
        assert!(secret.open(&owner).is_some());
        assert_eq!(secret.open(&other), None);
        assert_eq!(secret.open(&other), secret.open(&absent));
        assert_eq!(
            public.open(&other),
            Some((secret.destination, PLAYBACK[1].1))
        );
        for offset in [0, 1, 2, usize::MAX] {
            assert_eq!(
                page::<2, _>(&other, q, offset),
                page::<2, _>(&absent, q, offset)
            );
        }
        let summary = page::<0, _>(&other, q, 0).expect("count only");
        assert_eq!(summary.total, 1);
        owner.hidden_link = Some(secret.id);
        assert_eq!(secret.open(&owner), None);
        owner.hidden_link = None;
        let hidden_end = Reader {
            hidden_subject: Some(secret.destination),
            ..owner
        };
        assert_eq!(secret.open(&hidden_end), None);
        assert_eq!(page::<1, _>(&hidden_end, q, 0).expect("empty").total, 0);
    }
}

#[test]
fn ambiguous_or_retargeted_links_fail_closed() {
    let mut reader = Reader {
        facts: &CHANGES,
        ..Reader::default()
    };
    let held = page::<1, _>(&reader, outgoing(17), 0).expect("page").rows[0]
        .expect("file A")
        .0;
    let replaced = [fact(301, 17, FILE_B, "Reused ID")];
    reader.facts = &replaced;
    assert_eq!(held.open(&reader), None);
    let duplicate = [CHANGES[0], CHANGES[0]];
    reader.facts = &duplicate;
    assert_eq!(held.open(&reader), None);
    let refreshed = [fact(301, 17, FILE_A, "Updated explanation")];
    reader.facts = &refreshed;
    assert_eq!(held.open(&reader), Some((FILE_A, "Updated explanation")));
}
