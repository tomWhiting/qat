//! Published D42 and R52 spans come from Git. The two attempts and the
//! late private correction are simulated. They never edit the cited result.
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

enum Event<'a> {
    Run(Attempt),
    Correction(Cell<'a>, &'static str),
}

/// No internal cursor or count that could reveal a hidden correction.
#[derive(Debug, PartialEq, Eq)]
struct View<'a> {
    cited: Cut<'a>,
    attempts: [Option<Attempt>; 2],
    alongside: Option<&'static str>,
}

/// Direct query of the selected prefix under current access.
fn rebuild<'a>(history: &[Event<'_>], cited: Cut<'a>, access: bool) -> View<'a> {
    let mut runs = history.iter().filter_map(|event| match *event {
        Event::Run(run) if run.revision == cited.cell.0 => Some(run),
        _ => None,
    });
    let alongside = history.iter().find_map(|event| match *event {
        Event::Correction(cell, value) if access && cell == cited.cell => Some(value),
        _ => None,
    });
    View {
        cited,
        attempts: [runs.next(), runs.next()],
        alongside,
    }
}

/// Index one append-only history with two attempts and one correction.
/// A notification prompts a read of the complete prefix, never a new attempt.
#[derive(Clone, Copy, Default)]
struct Reader {
    through: usize,
    attempts: [Option<Attempt>; 2],
    correction: Option<usize>,
}

impl Reader {
    fn refresh<'a>(
        &mut self,
        history: &[Event<'_>],
        cited: Cut<'a>,
        access: bool,
    ) -> Result<View<'a>, &'static str> {
        let mut staged = if history.len() < self.through {
            Self::default()
        } else {
            *self
        };
        for (index, event) in history.iter().enumerate().skip(staged.through) {
            match *event {
                Event::Run(run) => {
                    if let Some(id) = run.retry_of {
                        let failed = |prior: &Attempt| {
                            prior.id == id && prior.revision == run.revision && !prior.succeeded
                        };
                        if !staged.attempts.iter().flatten().any(failed) {
                            return Err("missing failed run");
                        }
                    }
                    let slot = staged.attempts.iter_mut().find(|slot| slot.is_none());
                    *slot.ok_or("too many attempts")? = Some(run);
                }
                Event::Correction(..) => assert!(staged.correction.replace(index).is_none()),
            }
        }
        staged.through = history.len();
        *self = staged;

        // Even at the same head, reevaluate the selection and access. Only
        // the position of the correction is cached, never its private value.
        let mut runs = self
            .attempts
            .into_iter()
            .flatten()
            .filter(|r| r.revision == cited.cell.0);
        let alongside = self
            .correction
            .filter(|_| access)
            .and_then(|index| match history[index] {
                Event::Correction(cell, value) if cell == cited.cell => Some(value),
                _ => None,
            });
        Ok(View {
            cited,
            attempts: [runs.next(), runs.next()],
            alongside,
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
    let correction = "SIMULATED 26.91 ms";
    let history = [
        Event::Run(failed),
        Event::Run(retry),
        Event::Correction(early.cell, correction),
    ];
    let mut reader = Reader::default();
    // Missing a notice is recoverable. A source missing the cited run is incomplete.
    assert_eq!(
        reader.refresh(&history[1..2], early, true),
        Err("missing failed run")
    );
    assert_eq!(reader.through, 0);
    let mut check = |head, selection, access| {
        let prefix = &history[..head];
        let view = reader
            .refresh(prefix, selection, access)
            .expect("complete history");
        assert_eq!(view, rebuild(prefix, selection, access));
        view
    };

    // Miss the failed run's notice, then replay the retry's notice.
    let before = check(2, early, true);
    assert_eq!(before.attempts, [Some(failed), Some(retry)]);
    assert_eq!(before.alongside, None);
    assert_eq!(check(2, early, true), before);

    // Same history, two selections and a change of access without a notice.
    assert_eq!(check(3, early, false), before);
    let corrected = check(3, early, true);
    assert_eq!(corrected.cited, before.cited);
    assert_eq!(corrected.alongside, Some(correction));
    // Same row and attempts, but a different metric or column.
    for selection in [cpu, swapped] {
        let other = check(3, cut(&selection, &first), true);
        assert_eq!(other.attempts, before.attempts);
        assert_eq!(other.alongside, None);
    }
    let other = check(3, later, true);
    assert_eq!(other.attempts, [None, None]);
    assert_eq!(other.alongside, None);
    assert_eq!(check(3, early, true), corrected);
    assert_eq!(check(3, early, false), before);
    assert_eq!(check(3, early, true), corrected);
    assert_eq!(check(2, early, true), before);
    Ok(())
}
