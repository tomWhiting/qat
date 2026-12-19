//! A local consumer of the public composition API. Read a change by
//! position, let the list move, then open the change named at pickup.
//! The in-memory catalogue stands in for an authority. No network or clock.
use lorien::{Area, Error, Point, Trace};
use lorien_components::{Rows, margin::Tuck};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Change {
    revision: u32,
    file: char,
}

const A: Change = Change {
    revision: 17,
    file: 'A',
};
const B: Change = Change {
    revision: 17,
    file: 'B',
};
const NEW: Change = Change {
    revision: 18,
    file: 'B',
};

#[derive(Clone, Copy)]
enum From {
    File(char),
    History,
}

struct Catalogue<'a> {
    records: &'a [Change],
    hidden_link: Option<Change>,
    may_write: bool,
    written: Option<Change>,
}

impl<'a> Catalogue<'a> {
    const fn new(records: &'a [Change]) -> Self {
        Self {
            records,
            hidden_link: None,
            may_write: true,
            written: None,
        }
    }

    fn visible(&self, from: From) -> impl Iterator<Item = Change> + '_ {
        self.records.iter().copied().filter(move |item| {
            self.hidden_link.as_ref() != Some(item)
                && match from {
                    From::File(file) => item.file == file,
                    From::History => true,
                }
        })
    }

    // The incoming address carries neither a list position nor authority.
    // Missing, hidden and ambiguous give the same public result.
    fn resolve(&self, from: From, target: Change) -> Option<usize> {
        let mut visible = self.visible(from);
        let index = visible.position(|id| id == target)?;
        (!visible.any(|id| id == target)).then_some(index)
    }

    fn write(&mut self, target: Change) -> bool {
        if !self.may_write || self.resolve(From::History, target).is_none() {
            return false;
        }
        self.written = Some(target);
        true
    }
}

#[test]
fn a_follower_can_read_the_second_change_after_it_moves_to_third() -> Result<(), Error> {
    let mut catalogue = Catalogue::new(&[A, B]);
    let file = From::File('B');
    let mut draft = Tuck::new();
    // An uneven divider leaves the history to the right of the draft.
    let work = Area::rect(Point::default(), 1024., 768.)?;
    let seam = Trace::<3>::through(&[[0.5, 0.], [0.42, 0.6], [0.55, 1.]])?;
    let split = work.divide(seam.line())?;
    let [_, history] = split.parts();
    let pinned = catalogue.visible(file).next().expect("change through file");
    draft.park((pinned, "Keep this sentence", 9, 5, 72));

    let order = From::History;
    let before = Rows::new(&history, catalogue.visible(order).count())?;
    let second = catalogue
        .visible(order)
        .nth(1)
        .expect("spoken or keyed choice");
    let pickup = history.at(0.5, 0.6)?;
    let held = catalogue
        .visible(order)
        .nth(before.pick(pickup)?)
        .expect("pointer choice");
    assert_eq!(held, second);
    assert_eq!(held, pinned);
    catalogue.records = &[NEW, A, B];

    // Negative controls. Both the original ordinal and repeating the hit
    // in the new frame would silently substitute a different change.
    let after = Rows::new(&history, catalogue.visible(order).count())?;
    assert_eq!(catalogue.visible(order).nth(1), Some(A));
    assert_eq!(catalogue.visible(order).nth(after.pick(pickup)?), Some(A));
    let index = catalogue.resolve(order, held).expect("still visible");
    assert_eq!(index, 2);
    assert_eq!(after.pick(after.at(index, 0.5)?)?, index);
    assert_eq!(catalogue.visible(file).next(), Some(NEW));

    // A fresh choice can supersede the old one. Undoing a visit restores
    // the pinned reader's own place, independent of the follower.
    let fresh = catalogue.visible(order).next().expect("new choice");
    assert!(catalogue.write(fresh));
    assert_eq!(catalogue.written, Some(NEW));
    assert!(draft.reveal());
    assert_eq!(
        draft.take_return(),
        Some((B, "Keep this sentence", 9, 5, 72))
    );
    assert_eq!(catalogue.resolve(file, pinned), Some(1));
    assert!(catalogue.write(pinned));
    assert_eq!(catalogue.written, Some(B));
    Ok(())
}

#[test]
fn a_shared_address_discloses_no_hidden_association_or_count() {
    let mut reader = Catalogue::new(&[NEW, A, B]);
    reader.hidden_link = Some(B);
    let absent = Catalogue::new(&[NEW, A]);
    for from in [From::History, From::File('B')] {
        assert_eq!(reader.resolve(from, B), None);
        assert_eq!(reader.visible(from).count(), absent.visible(from).count());
        assert!(reader.visible(from).eq(absent.visible(from)));
    }
    assert_eq!(reader.resolve(From::History, A), Some(1));
    assert_eq!(reader.resolve(From::File('B'), NEW), Some(0));
    assert!(!reader.write(B));
    assert_eq!(reader.written, None);
}

#[test]
fn recheck_at_execution_even_after_a_successful_lookup() {
    let mut server = Catalogue::new(&[A, B]);
    assert_eq!(server.resolve(From::History, B), Some(1));
    server.may_write = false;
    assert!(!server.write(B));
    server.may_write = true;
    server.records = &[A, NEW];
    assert!(!server.write(B));
    server.records = &[A, B, B];
    assert!(!server.write(B));
    assert_eq!(server.written, None);
    server.records = &[NEW, A, B];
    assert!(server.write(B));
    assert_eq!(server.written, Some(B));
}
