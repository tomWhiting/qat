//! Owned-array model only. The actual selection cursor borrows the input.
//! A suspended arm reads the old array after the first update. Dropping
//! an alias at its last read changes the cost of the following write.
use std::hint::black_box;
use std::rc::Rc;

#[derive(Clone, Copy)]
pub enum Lifetime {
    Unique,
    Suspended,
    Dead,
}
#[derive(Clone, Copy)]
pub enum Update {
    Copy,
    Reuse,
}

pub fn trial(life: Lifetime, update: Update) -> (u64, Option<u64>, usize) {
    let mut node = Rc::<[u64]>::from(&[0; 512][..]);
    let mut copies = 0;
    let mut alias = (!matches!(life, Lifetime::Unique)).then(|| Rc::clone(&node));
    let mut seen = None;
    if matches!(life, Lifetime::Dead) {
        seen = alias.take().map(|arm| black_box(&arm)[0]);
    }
    for i in 1..=64 {
        if matches!(update, Update::Copy) || Rc::get_mut(&mut node).is_none() {
            node = Rc::from(black_box(&node[..]));
            copies += 1;
        }
        Rc::get_mut(&mut node).unwrap()[0] = i;
        black_box(&node);
        if i == 1 && matches!(life, Lifetime::Suspended) {
            seen = alias.take().map(|arm| black_box(&arm)[0]);
        }
    }
    (node[0], seen, copies)
}
#[test]
fn an_arm_can_read_the_original_after_the_write() {
    use Lifetime::*;
    for (life, old, copies) in [
        (Unique, None, 0),
        (Suspended, Some(0), 1),
        (Dead, Some(0), 0),
    ] {
        assert_eq!(trial(life, Update::Copy), (64, old, 64));
        assert_eq!(trial(life, Update::Reuse), (64, old, copies));
    }
}
