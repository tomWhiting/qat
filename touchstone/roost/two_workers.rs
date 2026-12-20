//! Shared handoff checks. These do not run the daemon, Git or a provider.
#![forbid(unsafe_code)]

use touchstone::{Assignment, Outcome, Report, Source};
use touchstone_execution::proposal_for;
use touchstone_history::Snapshot;

const PATH: &str = "2026/12/19/235956.md";
const PLAN: &str = include_str!("../fixtures/B.md");

const fn first_task() -> Source<'static> {
    Source {
        revision: "B",
        path: PATH,
        bytes: Some(15..44),
    }
}

#[test]
fn same_task_text_in_a_later_revision_does_not_substitute_for_b() {
    let task = first_task();
    let original = Snapshot {
        revision: "B",
        path: PATH,
        body: PLAN,
    };
    let later = Snapshot {
        revision: "C",
        body: include_str!("../fixtures/C.md"),
        ..original
    };
    assert_eq!(
        original.select(&task),
        Some("- [ ] Measure memory on open.")
    );
    assert_eq!(later.select(&task), None);
    assert_eq!(
        original.select(&Source {
            path: "other.md",
            ..task
        }),
        None
    );
    assert_eq!(
        original.select(&Source {
            bytes: None,
            ..task
        }),
        Some(PLAN)
    );
}

#[test]
fn reports_belong_to_the_dispatch_even_when_workers_share_a_source() {
    let inputs = [first_task()];
    let first = Assignment {
        id: "measure",
        inputs: &inputs,
        instructions: &[],
        return_contract: "Return a finding and its source.",
    };
    let second = Assignment {
        id: "review",
        ..first
    };
    let d = Report {
        assignment_id: first.id,
        outcome: Outcome::Proposed {
            document: Source {
                revision: "D",
                path: PATH,
                bytes: None,
            },
            sources: &inputs,
        },
    };
    assert_eq!(proposal_for(&second, &d), None);
    let document = proposal_for(&first, &d).expect("matching proposal");
    let worker = Snapshot {
        revision: "D",
        path: PATH,
        body: include_str!("../fixtures/D.md"),
    };
    assert!(
        worker
            .select(document)
            .is_some_and(|text| text.contains("18 MiB"))
    );
    assert_eq!(worker.select(&first.inputs[0]), None);
}
