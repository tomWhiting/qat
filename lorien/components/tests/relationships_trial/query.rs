//! One question against one reader's permitted view. Pages are snapshots.
//!
//! Resolve a shared address on the recipient's behalf before showing any
//! part of it. A raw address names both endpoints and conveys no authority.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Incoming,
    Outgoing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Question {
    pub subject: u64,
    pub direction: Direction,
}

/// IDs name immutable subjects (including a particular revision when relevant)
/// and occurrences of relationships. Two links can have the same ends.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Link {
    pub id: u64,
    pub from: u64,
    pub to: u64,
}

impl Link {
    #[must_use]
    pub fn destination(self, q: Question) -> Option<u64> {
        let (start, end) = match q.direction {
            Direction::Incoming => (self.to, self.from),
            Direction::Outgoing => (self.from, self.to),
        };
        (start == q.subject).then_some(end)
    }
}

#[derive(Clone, Copy)]
pub enum Lookup {
    Row(usize),
    Id(u64),
}

/// The authority supplies a consistent view for one call.
///
/// Counts, ordinals and reasons exclude inaccessible subjects and associations.
/// An ambiguous, missing or forbidden ID gives the same answer.
pub trait Source {
    type Basis: Copy;
    fn count(&self, q: Question) -> usize;
    fn read(&self, q: Question, key: Lookup) -> Option<(Link, Self::Basis)>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Address {
    pub question: Question,
    pub id: u64,
    pub destination: u64,
}

impl Address {
    /// Re-resolve the same relationship with current access and explanation.
    pub fn open<S: Source>(self, source: &S) -> Option<(u64, S::Basis)> {
        let (link, basis) = source.read(self.question, Lookup::Id(self.id))?;
        (link.id == self.id && link.destination(self.question)? == self.destination)
            .then_some((self.destination, basis))
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Page<B, const N: usize> {
    pub total: usize,
    pub rows: [Option<(Address, B)>; N],
}

/// A caller budgets N slots, including zero for a summary. No lookahead.
/// A missing or misdirected row refuses the page as a whole.
pub fn page<const N: usize, S: Source>(
    source: &S,
    question: Question,
    offset: usize,
) -> Option<Page<S::Basis, N>> {
    let total = source.count(question);
    let mut rows = [None; N];
    for (index, slot) in rows
        .iter_mut()
        .take(total.saturating_sub(offset))
        .enumerate()
    {
        let (link, basis) = source.read(question, Lookup::Row(offset + index))?;
        let address = Address {
            question,
            id: link.id,
            destination: link.destination(question)?,
        };
        *slot = Some((address, basis));
    }
    Some(Page { total, rows })
}
