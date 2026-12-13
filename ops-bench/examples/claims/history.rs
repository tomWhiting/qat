//! Published D42 and R52 spans come from Git. The two attempts, the late
//! private correction and the public review are simulated. Attempts and
//! reviews advance independently. None of them edits the cited result.
use super::{Claim, Metric};
use ops_bench::source::Document;
use std::io;

// Revision, path, row, column and metric identify the cited cell.
type Cell<'a> = (&'static str, &'static str, usize, &'a str, Metric);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cut<'a> {
    cell: Cell<'a>,
    published: &'a str,
    has_d43: bool,
}

fn cut<'a>(claim: &Claim<'a>, ledger: &Document) -> Cut<'a> {
    let (revision, path, row) = claim.evidence;
    assert_eq!(revision, ledger.revision());
    Cut {
        cell: (revision, path, row, claim.candidate.0, claim.metric),
        published: claim.candidate.1,
        has_d43: ledger
            .lines()
            .any(|line| line.starts_with("## ") && line.contains("· D43 ·")),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Attempt {
    revision: &'static str,
    id: u8,
    retry_of: Option<u8>,
    succeeded: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Review<'a> {
    cell: Cell<'a>,
    public: bool,
    text: &'static str,
}

/// A saved selection pins each prefix and the cited cell, never an access grant.
#[derive(Clone, Copy)]
struct Saved<'a> {
    runs: usize,
    notes: usize,
    cited: Cut<'a>,
}

/// Visible links and counts only. No cursor that could reveal a hidden review.
#[derive(Debug, PartialEq, Eq)]
struct View<'a> {
    cited: Cut<'a>,
    attempts: [Option<Attempt>; 2],
    reviews: [Option<Review<'a>>; 2],
    counts: (usize, usize),
}

/// Positions belong to the source, never to a visible link. A retained
/// suffix can have the right length even when its first record is gone.
fn prefix<T>(source: &[(usize, T)], end: usize) -> Result<&[(usize, T)], &'static str> {
    let rows = source.get(..end).ok_or("missing history")?;
    if rows.iter().enumerate().any(|(i, (at, _))| *at != i) {
        return Err("missing history");
    }
    Ok(rows)
}

/// Query known complete prefixes directly, independently of the reader.
fn rebuild<'a>(
    runs: &[(usize, Attempt)],
    notes: &[(usize, Review<'a>)],
    cited: Cut<'a>,
    access: bool,
) -> View<'a> {
    let mut attempts = runs
        .iter()
        .map(|&(_, run)| run)
        .filter(|r| r.revision == cited.cell.0);
    let mut reviews = notes
        .iter()
        .map(|&(_, review)| review)
        .filter(|r| r.cell == cited.cell && (r.public || access));
    View {
        cited,
        counts: (attempts.clone().count(), reviews.clone().count()),
        attempts: [attempts.next(), attempts.next()],
        reviews: [reviews.next(), reviews.next()],
    }
}

/// Keep the two cursors and validated attempts. A review's current
/// visibility cannot be recovered from its position.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Reader {
    runs: usize,
    notes: usize,
    attempts: [Option<Attempt>; 2],
}

impl Reader {
    fn open<'a>(
        &mut self,
        runs: &[(usize, Attempt)],
        notes: &[(usize, Review<'a>)],
        saved: Saved<'a>,
        access: bool,
    ) -> Result<View<'a>, &'static str> {
        let cited = saved.cited;
        if saved.runs > self.attempts.len() || saved.notes > 2 {
            return Err("history exceeds capacity");
        }
        let runs = prefix(runs, saved.runs)?;
        let mut staged = if saved.runs < self.runs || saved.notes < self.notes {
            Self::default()
        } else {
            *self
        };
        for &(_, run) in &runs[staged.runs..] {
            if let Some(id) = run.retry_of {
                let failed = |prior: &Attempt| {
                    prior.id == id && prior.revision == run.revision && !prior.succeeded
                };
                if !staged.attempts.iter().flatten().any(failed) {
                    return Err("missing failed run");
                }
            }
            staged.attempts[staged.runs] = Some(run);
            staged.runs += 1;
        }
        // The review source can fall short after the retry has been staged.
        let notes = prefix(notes, saved.notes)?;
        staged.notes = notes.len();
        *self = staged;

        // Apply today's permissions before forming links or counting them.
        let mut attempts = self
            .attempts
            .into_iter()
            .flatten()
            .filter(|r| r.revision == cited.cell.0);
        let mut reviews = notes.iter().filter_map(|&(_, review)| {
            ((access || review.public) && review.cell == cited.cell).then_some(review)
        });
        let attempts = [attempts.next(), attempts.next()];
        let reviews = [reviews.next(), reviews.next()];
        Ok(View {
            cited,
            counts: (
                attempts.iter().flatten().count(),
                reviews.iter().flatten().count(),
            ),
            attempts,
            reviews,
        })
    }
}

pub fn exercise([early, cpu, swapped]: [Claim<'_>; 3], later: Claim<'_>) -> io::Result<()> {
    let ledger = |rev| Document::at(rev, "docs/decisions.md");
    let first = ledger(early.evidence.0)?;
    let next = ledger(later.evidence.0)?;
    let original = first.cite(629, 640, "D42 · Paired selection for membership")?;
    assert_eq!(original.text, next.cite(631, 642, "D42 ·")?.text);
    next.cite(645, 645, "D43 · Search within a filter")?;
    let early = cut(&early, &first);
    let later = cut(&later, &next);
    assert!(!early.has_d43 && later.has_d43);
    assert_eq!((early.published, later.published), ("26.86", "26.86"));
    assert_ne!(early.cell.0, later.cell.0);
    replay(early, &[cut(&cpu, &first), cut(&swapped, &first), later]);
    Ok(())
}

fn replay(early: Cut<'_>, alternatives: &[Cut<'_>]) {
    let failed = Attempt {
        revision: early.cell.0,
        id: 1,
        retry_of: None,
        succeeded: false,
    };
    let retry = Attempt {
        id: 2,
        retry_of: Some(failed.id),
        succeeded: true,
        ..failed
    };
    let runs = [(0, failed), (1, retry)];
    let review = |public, text| Review {
        cell: early.cell,
        public,
        text,
    };
    let correction = review(false, "SIMULATED private correction: 26.91 ms");
    let public = review(true, "SIMULATED public review of the retry");
    let notes = [(0, correction), (1, public)];
    let mut reader = Reader::default();
    let saved = Saved {
        runs: 1,
        notes: 1,
        cited: early,
    };
    let retried = Saved { runs: 2, ..saved };
    let latest = Saved {
        notes: 2,
        ..retried
    };
    // Missing a notice is recoverable. A source missing the cited run is incomplete.
    assert_eq!(
        reader.open(&[(0, retry)], &notes, saved, true),
        Err("missing failed run")
    );
    assert_eq!((reader.runs, reader.notes), (0, 0));
    let mut check = |basis, access| {
        let view = reader
            .open(&runs, &notes, basis, access)
            .expect("complete history");
        let expected = rebuild(
            &runs[..basis.runs],
            &notes[..basis.notes],
            basis.cited,
            access,
        );
        assert_eq!(view, expected);
        view
    };

    // The correction notice recovers a missed notice for the first attempt.
    let authorised = check(saved, true);
    assert_eq!(authorised.attempts, [Some(failed), None]);
    assert_eq!(authorised.reviews, [Some(correction), None]);
    assert_eq!(authorised.counts, (1, 1));

    // Advancing one origin must not advance the other.
    let interim = check(retried, true);
    assert_eq!(check(retried, true), interim);
    assert_eq!(interim.attempts, [Some(failed), Some(retry)]);
    assert_eq!(interim.counts, (2, 1));
    let full = check(latest, true);
    assert_eq!(full.reviews, [Some(correction), Some(public)]);
    for &cited in alternatives {
        let other = check(Saved { cited, ..latest }, true);
        assert_eq!(other.reviews, [None, None]);
    }

    // The saved selection has no authority. Under revocation it must be
    // indistinguishable from the same selection with no review history.
    let revoked = check(saved, false);
    assert_eq!(revoked, rebuild(&runs[..1], &[], early, true));
    assert_eq!(revoked.counts, (1, 0));
    assert_eq!(check(saved, true), authorised);
    let current = check(latest, false);
    // The public review reveals nothing about the earlier private record.
    assert_eq!(current, rebuild(&runs, &[(0, public)], early, false));
    assert_eq!(current.counts, (2, 1));
    assert_eq!(check(latest, true), full);
    assert_eq!(check(latest, false), current);

    // Cold or cached, a suffix cannot substitute for the required prefix.
    // Lose access while the retry is being staged. No error publishes it.
    assert_eq!(check(saved, true), authorised);
    let sparse = [(0, correction), (2, public)];
    for cached in [&mut Reader::default(), &mut reader] {
        let before = *cached;
        for (attempts, reviews, basis) in [
            (&runs[1..], &notes[..], saved),
            (&runs[..], &notes[1..], saved),
            (&runs[..], &notes[1..], retried),
            (&runs[..], &notes[..1], latest),
            (&runs[..], &sparse[..], latest),
        ] {
            assert_eq!(
                cached.open(attempts, reviews, basis, false),
                Err("missing history")
            );
            assert_eq!(*cached, before);
        }
    }
    assert_eq!(reader.open(&runs, &notes[..1], saved, false), Ok(revoked));
    assert_eq!(reader.open(&runs, &notes, latest, false), Ok(current));

    // Same records and cursors, but the second review is no longer public.
    let restricted = [(0, correction), (1, review(false, public.text))];
    assert_eq!(
        reader.open(&runs, &restricted, latest, false),
        Ok(rebuild(&runs, &[], early, false))
    );
}
