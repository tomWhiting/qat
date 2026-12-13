//! Notices only prompt a refresh. Each supplied slice is a complete,
//! append-only source prefix. A lost final notice needs a later refresh.
use super::{Body, Log};

type Entry<'a> = (&'a str, u32, Body<'a>);
type Target<'a> = (&'a str, u32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct View<'a> {
    head: usize,
    plan: Option<&'a str>,
    cites: Option<Target<'a>>,
    resolved: Option<Body<'a>>,
    latest: u32,
}

/// Independent reference. Read the latest versions and exact citation directly.
fn rebuild<'a>(history: &[Entry<'a>]) -> View<'a> {
    let last = |id| history.iter().filter(|e| e.0 == id).max_by_key(|e| e.1);
    let plan = match last("X") {
        Some(&(_, _, Body::Place("R", plan))) => Some(plan),
        _ => None,
    };
    let cites = match last("R") {
        Some(&(_, _, Body::Review { target, .. })) => Some(target),
        _ => None,
    };
    let resolved =
        cites.and_then(|target| history.iter().find(|e| (e.0, e.1) == target).map(|e| e.2));
    View {
        head: history.len(),
        plan,
        cites,
        resolved,
        latest: last("B").map_or(0, |e| e.1),
    }
}

impl<'a> View<'a> {
    /// Apply only the suffix. Publish the cursor and its view together.
    fn refresh(&mut self, history: &[Entry<'a>], budget: usize) -> Result<bool, &'static str> {
        let pending = history.get(self.head..).ok_or("source behind")?;
        let mut staged = *self;
        for (fetched, &entry) in pending.iter().enumerate() {
            if fetched == budget {
                return Err("interrupted catch-up");
            }
            match entry {
                ("X", _, Body::Place("R", plan)) => staged.plan = Some(plan),
                ("R", _, Body::Review { target, .. }) => {
                    staged.cites = Some(target);
                    staged.resolved = history
                        .iter()
                        .find_map(|&(id, version, body)| ((id, version) == target).then_some(body));
                }
                ("B", version, Body::Claim(_)) => staged.latest = version,
                _ => (),
            }
        }
        staged.head = history.len();
        *self = staged;
        Ok(!pending.is_empty())
    }

    /// One simulated private review. Only permitted links contribute to counts.
    fn summary(&self, can_read_review: bool) -> (u32, usize, Option<(&'a str, Target<'a>)>) {
        let link = self.plan.zip(self.cites).filter(|_| can_read_review);
        (self.latest, usize::from(link.is_some()), link)
    }
}

pub fn exercise(source: &Log<'_>) {
    let history = source.entries.map(|entry| entry.expect("complete log"));
    let first = &history[..11]; // X@1
    let moved = &history[..12]; // X@2
    let mut reader = View::default();
    assert_eq!(reader.refresh(first, 11), Ok(true));
    assert_eq!(reader, rebuild(first));
    assert_eq!(reader.summary(true), (2, 1, Some(("Plan one", ("B", 2)))));

    // A timely notice and a missed notice must converge on the same result.
    let mut timely = reader;
    assert_eq!(timely.refresh(moved, 1), Ok(true));
    assert_eq!(timely.refresh(moved, 0), Ok(false));
    assert_eq!(timely, rebuild(moved));
    assert_eq!(timely.summary(true), (2, 1, Some(("Plan two", ("B", 2)))));
    let absent = rebuild(&history[..4]).summary(true); // B@2 before R exists
    assert_eq!(absent, (2, 0, None));
    assert_eq!(reader.summary(false), absent);
    assert_eq!(timely.summary(false), absent);

    // The next hint arrives with B@3. Interrupt after staging the missed move.
    let before = reader;
    assert_eq!(reader.refresh(&history, 1), Err("interrupted catch-up"));
    assert_eq!(reader, before);
    assert!(reader.head < history.len());
    assert_eq!(reader.refresh(&history, 2), Ok(true));
    assert_eq!(timely.refresh(&history, 1), Ok(true));
    assert_eq!(reader.refresh(&history, 0), Ok(false));
    assert_eq!(reader, timely);
    assert_eq!(reader, rebuild(&history));
    assert_eq!(reader.summary(true), (3, 1, Some(("Plan two", ("B", 2)))));
    assert_eq!(reader.summary(false), (3, 0, None));
    assert_eq!(reader.resolved, source.get("B", 2));
    assert_ne!(reader.resolved, source.get("B", 3));
}
