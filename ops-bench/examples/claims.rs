//! Two example assertions share one participant set. The R52 header,
//! row, units, environment and D42 come from pinned Git. Identities,
//! versions, placements, review, task, export and refresh are simulated in memory.
#[path = "claims/attempts.rs"]
mod attempts;
#[path = "claims/conflict.rs"]
mod conflict;
#[path = "claims/history.rs"]
mod history;
#[path = "claims/moves.rs"]
mod moves;

use ops_bench::{Investigation, source::Document};
use std::io;

const EARLIER: &str = "d961d9c427236c66fa5205e6e59e38431658ff73";
const ROW: usize = 55;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Metric {
    ElapsedMs,
    CpuMs,
}

impl Metric {
    /// This metric's part of one `elapsed (cpu)` cell.
    fn read(self, cell: &str) -> &str {
        let (elapsed, cpu) = cell.split_once(" (").expect("elapsed (cpu)");
        match self {
            Self::ElapsedMs => elapsed,
            Self::CpuMs => cpu.strip_suffix(')').expect("closing parenthesis"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Claim<'a> {
    /// Column label and value for each compared role.
    baseline: (&'a str, &'a str),
    candidate: (&'a str, &'a str),
    workload: &'a str,
    environment: &'a str,
    decision: &'a str,
    /// Revision, path and one-based row of the published cell pair.
    evidence: (&'static str, &'static str, usize),
    metric: Metric,
    interpretation: Option<&'a str>,
}

impl Claim<'_> {
    /// The rejected alternative: identity by the unordered participants.
    fn participants(&self) -> ([&str; 5], (&str, &str, usize)) {
        let (b, c) = (self.baseline.0, self.candidate.0);
        let mut set = [b, c, self.workload, self.environment, self.decision];
        set.sort_unstable();
        (set, self.evidence)
    }

    /// The row supports a claim only under its own columns and metric.
    fn supported(&self, header: [&str; 3], row: [&str; 3]) -> bool {
        let at = |label| {
            header
                .iter()
                .position(|h| *h == label)
                .map(|i| self.metric.read(row[i]))
        };
        let pairs = [self.baseline, self.candidate];
        row[0] == self.workload && pairs.iter().all(|&(label, value)| at(label) == Some(value))
    }

    fn candidate_lower(&self) -> bool {
        let value = |text: &str| text.parse::<f64>().expect("published decimal");
        value(self.candidate.1) < value(self.baseline.1)
    }
}

/// Named roles exported for one claim version. Order carries no meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role<'a> {
    Baseline((&'a str, &'a str)),
    Candidate((&'a str, &'a str)),
    Workload(&'a str),
    Environment(&'a str),
    Decision(&'a str),
    Evidence((&'static str, &'static str, usize)),
    Measure(Metric),
    Interpretation(Option<&'a str>),
}

type Bindings<'a> = [Role<'a>; 8];

impl<'a> Claim<'a> {
    const fn export(&self) -> Bindings<'a> {
        [
            Role::Baseline(self.baseline),
            Role::Candidate(self.candidate),
            Role::Workload(self.workload),
            Role::Environment(self.environment),
            Role::Decision(self.decision),
            Role::Evidence(self.evidence),
            Role::Measure(self.metric),
            Role::Interpretation(self.interpretation),
        ]
    }

    /// Every required role exactly once, even an explicitly absent interpretation.
    fn import(bindings: &[Role<'a>]) -> Result<Self, &'static str> {
        let (mut baseline, mut candidate, mut workload, mut environment) = (None, None, None, None);
        let (mut decision, mut evidence, mut metric, mut interpretation) = (None, None, None, None);
        for &role in bindings {
            let duplicate = match role {
                Role::Baseline(pair) => baseline.replace(pair).is_some(),
                Role::Candidate(pair) => candidate.replace(pair).is_some(),
                Role::Workload(name) => workload.replace(name).is_some(),
                Role::Environment(name) => environment.replace(name).is_some(),
                Role::Decision(id) => decision.replace(id).is_some(),
                Role::Evidence(citation) => evidence.replace(citation).is_some(),
                Role::Measure(unit) => metric.replace(unit).is_some(),
                Role::Interpretation(note) => interpretation.replace(note).is_some(),
            };
            if duplicate {
                return Err("duplicate role");
            }
        }
        Ok(Self {
            baseline: baseline.ok_or("missing role")?,
            candidate: candidate.ok_or("missing role")?,
            workload: workload.ok_or("missing role")?,
            environment: environment.ok_or("missing role")?,
            decision: decision.ok_or("missing role")?,
            evidence: evidence.ok_or("missing role")?,
            metric: metric.ok_or("missing role")?,
            interpretation: interpretation.ok_or("missing role")?,
        })
    }
}

fn cells(line: &str) -> [&str; 3] {
    let mut cells = line.split('|').map(str::trim).skip(1);
    [(); 3].map(|()| cells.next().expect("three cells"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Body<'a, C = Claim<'a>> {
    Claim(C),
    Task {
        target: &'a str,
        done: bool,
    },
    /// Item and collection, versioned apart from the stable item.
    Place(&'a str, &'a str),
    /// A review cites exactly the version its author examined.
    Review {
        target: (&'a str, u32),
        question: &'a str,
    },
}

// Tasks, placements and exact review citations have the same shape on export.
impl<'a, C> Body<'a, C> {
    fn map_claim<D>(self, convert: impl FnOnce(C) -> D) -> Body<'a, D> {
        match self {
            Self::Claim(c) => Body::Claim(convert(c)),
            Self::Task { target, done } => Body::Task { target, done },
            Self::Place(id, name) => Body::Place(id, name),
            Self::Review { target, question } => Body::Review { target, question },
        }
    }
}

type Entries<'a, C> = [Option<(&'a str, u32, Body<'a, C>)>; 13];

/// Append-only immutable versions. An ID and version name one event.
#[derive(Default)]
struct Log<'a> {
    entries: Entries<'a, Claim<'a>>,
    len: usize,
}

impl<'a> Log<'a> {
    fn export(&self) -> Entries<'a, Bindings<'a>> {
        self.entries.map(|entry| {
            entry.map(|(id, version, body)| (id, version, body.map_claim(|claim| claim.export())))
        })
    }

    /// Only exported records are available here. Keep event order intact.
    fn rebuild(records: &Entries<'a, Bindings<'a>>) -> Self {
        let mut log = Self::default();
        for &(id, version, record) in records.iter().flatten() {
            let body = record.map_claim(|roles| Claim::import(&roles).expect("complete roles"));
            log.append(id, version, body).expect("valid history");
        }
        log
    }

    /// A replay changes nothing. A different body under a used version fails.
    fn append(&mut self, id: &'a str, version: u32, body: Body<'a>) -> Result<bool, &'static str> {
        match self.get(id, version) {
            Some(seen) if seen == body => return Ok(false),
            Some(_) => return Err("conflicting replay"),
            None if version != self.latest(id).map_or(1, |(next, _)| next + 1) => {
                return Err("version gap");
            }
            None => (),
        }
        *self.entries.get_mut(self.len).ok_or("capacity")? = Some((id, version, body));
        self.len += 1;
        Ok(true)
    }

    fn get(&self, id: &str, version: u32) -> Option<Body<'a>> {
        let mut all = self.entries.iter().flatten();
        all.find(|seen| (seen.0, seen.1) == (id, version))
            .map(|seen| seen.2)
    }

    fn latest(&self, id: &str) -> Option<(u32, Body<'a>)> {
        let all = self.entries.iter().flatten().filter(|seen| seen.0 == id);
        all.max_by_key(|seen| seen.1).map(|seen| (seen.1, seen.2))
    }
}

fn main() -> io::Result<()> {
    if std::env::args_os().len() > 1 {
        if history::restart::run().is_err() {
            eprintln!("history unavailable");
            std::process::exit(1);
        }
        return Ok(());
    }
    attempts::exercise()?;
    Investigation::Membership.read(|account| {
        let published = account.measurements.expect("R52 tables");
        let (table, notes) = (published.table, published.terminal);
        assert_eq!((table.path, table.first), (notes.path, 52));
        assert!(notes.first <= table.first && table.last <= notes.last);
        let note = |n: usize| notes.text.lines().nth(n - notes.first).expect("R52 line");
        assert!(note(18).contains("Apple M5 Pro"));
        assert!(note(19).contains("release, fat LTO"));
        assert!(note(20).starts_with("native CPU."));
        assert_eq!(
            note(45),
            "Median ms from Enter to settled page. Parentheses give summed owner and"
        );
        assert!(note(46).starts_with("renderer CPU ms."));
        assert!(account.decision.expect("D42").text.contains("D42 ·"));
        let line = table.text.lines().nth(ROW - table.first).expect("row 55");
        let header = cells(table.text.lines().next().expect("header"));
        let row = cells(line);
        assert_eq!(header, ["Rejected prefix", "Baseline", "Paired"]);
        assert_eq!(row[0], "128 flat objects per line");

        let measure = |metric: Metric| Claim {
            baseline: (header[1], metric.read(row[1])),
            candidate: (header[2], metric.read(row[2])),
            workload: row[0],
            environment: "Apple M5 Pro, native release",
            decision: "D42",
            evidence: (table.revision, table.path, ROW),
            metric,
            interpretation: None,
        };
        let (a, b) = (measure(Metric::ElapsedMs), measure(Metric::CpuMs));
        let values = [a.baseline.1, a.candidate.1, b.baseline.1, b.candidate.1];
        assert_eq!(values, ["113.39", "26.86", "29.49", "13.54"]);
        let mut reversed = a;
        (reversed.baseline, reversed.candidate) = (a.candidate, a.baseline);
        let mut crossed = [a, b];
        (crossed[0].metric, crossed[1].metric) = (b.metric, a.metric);
        let holds = |claim: &Claim<'_>| claim.supported(header, row);
        assert!([a, b, reversed].iter().all(holds) && !crossed.iter().any(holds));

        // Keyed by participants, B and the reversal would each overwrite A.
        assert_eq!(a.participants(), b.participants());
        assert_eq!(a.participants(), reversed.participants());
        assert!(a.candidate_lower() && b.candidate_lower() && !reversed.candidate_lower());

        // Same environment, units, column names and row. Different citation.
        let earlier = Document::at(EARLIER, table.path)?;
        for n in [18, 19, 20, 45, 46, table.first, ROW] {
            assert_eq!(earlier.lines().nth(n - 1), Some(note(n)), "R52 line {n}");
        }
        let prior = [a, b, reversed].map(|mut claim| {
            claim.evidence.0 = earlier.revision();
            claim
        });
        history::exercise(prior, a)?;

        // Changing roles is different from changing the order of the bindings.
        let roles = a.export();
        assert!(roles.contains(&Role::Baseline(("Baseline", "113.39"))));
        assert!(roles.contains(&Role::Candidate(("Paired", "26.86"))));
        assert_eq!(Claim::import(&roles), Ok(a));
        let exchanged = roles.map(|role| match role {
            Role::Baseline(pair) => Role::Candidate(pair),
            Role::Candidate(pair) => Role::Baseline(pair),
            other => other,
        });
        assert_eq!(Claim::import(&exchanged), Ok(reversed));
        for (i, role) in roles.into_iter().enumerate() {
            let mut extra = [role; 9];
            extra[..8].copy_from_slice(&roles);
            assert_eq!(Claim::import(&extra), Err("duplicate role"));
            extra.swap(i, 7);
            assert_eq!(Claim::import(&extra[..7]), Err("missing role"));
        }

        replay(a, b, reversed, prior[0]);
        Ok(())
    })
}

fn replay(a: Claim<'_>, b: Claim<'_>, reversed: Claim<'_>, moved: Claim<'_>) {
    let question = "Does summed CPU time predict energy use?";
    let reviewed = Claim {
        interpretation: Some("Possible proxy for energy use"),
        ..b
    };
    let revised = Claim {
        interpretation: Some("Summed CPU time only"),
        ..b
    };
    let review = Body::Review {
        target: ("B", 2),
        question,
    };
    let (claim, task) = (Body::Claim, |done| Body::Task { target: "B", done });
    let place = |collection| Body::Place("B", collection);
    let mut log = Log::default();
    let conflict = Err("conflicting replay");
    for (id, version, body, expected) in [
        ("A", 1, claim(a), Ok(true)),
        ("B", 1, claim(b), Ok(true)),
        ("A", 1, claim(a), Ok(false)),
        ("A", 1, claim(moved), conflict),
        ("A", 1, claim(b), conflict),
        ("A~", 1, claim(reversed), Ok(true)),
        ("B", 3, claim(revised), Err("version gap")),
        ("B", 2, claim(reviewed), Ok(true)),
        ("R", 1, review, Ok(true)),
        ("B", 1, claim(b), Ok(false)),
        ("T", 1, task(false), Ok(true)),
        ("T", 2, task(true), Ok(true)),
        ("P", 1, place("R52 terminal"), Ok(true)),
        ("Q", 1, place("Energy questions"), Ok(true)),
        ("P", 2, place("D42 review"), Ok(true)),
        ("P", 1, place("R52 terminal"), Ok(false)),
        ("B", 1, claim(b), Ok(false)),
        ("X", 1, Body::Place("R", "Plan one"), Ok(true)),
        ("X", 2, Body::Place("R", "Plan two"), Ok(true)),
    ] {
        assert_eq!(log.append(id, version, body), expected, "{id}@{version}");
    }
    assert_eq!(log.latest("B"), Some((2, claim(reviewed))));
    assert_eq!(log.append("B", 3, claim(revised)), Ok(true));
    assert_eq!(log.append("R", 1, review), Ok(false));
    assert_eq!(log.append("P", 3, place("R51 kernel")), Err("capacity"));
    // All remaining checks read only the reconstructed log.
    let log = round_trip(&log);
    moves::exercise(&log);
    conflict::exercise(&log);
    // Completing the task leaves both claims and the open review alone.
    assert_eq!(log.latest("T"), Some((2, task(true))));
    assert_eq!(log.latest("A"), Some((1, claim(a))));
    assert_eq!(log.get("B", 1), Some(claim(b)));
    let Some(Body::Claim(back)) = log.get("A~", 1) else {
        panic!("reversal")
    };
    let labels = (back.baseline, back.candidate);
    assert_eq!(labels, (("Paired", "26.86"), ("Baseline", "113.39")));
    // Only P moved. Both placements follow B as its wording changes.
    assert_eq!(log.get("P", 1), Some(place("R52 terminal")));
    for (id, expected, collection) in [("P", 2, "D42 review"), ("Q", 1, "Energy questions")] {
        let Some((version, Body::Place(item, at))) = log.latest(id) else {
            panic!("missing placement {id}")
        };
        assert_eq!((version, item, at), (expected, "B", collection));
        assert_eq!(log.latest(item), Some((3, claim(revised))));
    }
    let Some((
        1,
        Body::Review {
            target: (item, version),
            question: open,
        },
    )) = log.latest("R")
    else {
        panic!("missing review")
    };
    assert_eq!((item, version, open), ("B", 2, question));
    assert_eq!(log.get(item, version), Some(claim(reviewed)));
    assert_ne!(
        log.get(item, version),
        log.latest(item).map(|(_, body)| body)
    );
    assert_eq!(log.len, log.entries.len());
}

fn round_trip<'a>(log: &Log<'a>) -> Log<'a> {
    let mut exported = log.export();
    for (_, _, record) in exported.iter_mut().flatten() {
        if let Body::Claim(bindings) = record {
            bindings.reverse();
        }
    }
    let fresh = Log::rebuild(&exported);
    assert_eq!(fresh.entries, log.entries);
    fresh
}
