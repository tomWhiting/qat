use touchstone::{Assignment, Outcome, Report, Source};
use touchstone_execution::{PROMPT_LIMIT, prompt, proposal_for};

const A: &str = include_str!("../../fixtures/A.md");
const B: &str = include_str!("../../fixtures/B.md");
const C: &str = include_str!("../../fixtures/C.md");
const AUTHOR: &str = include_str!("../../fixtures/author.md");
const PRIMARY: Source<'static> = Source {
    revision: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    path: "2026/12/19/235956.md",
    bytes: None,
};
const TASK: Source<'static> = Source {
    revision: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
    bytes: Some(15..44),
    ..PRIMARY
};

const fn job<'a>(inputs: &'a [Source<'a>]) -> Assignment<'a> {
    Assignment {
        id: "a1",
        inputs,
        instructions: &[],
        return_contract: "Return Markdown.",
    }
}

#[test]
fn later_job_gets_selected_passages_in_order_without_the_authoring_skill() {
    let skill = Source {
        path: "author.md",
        ..PRIMARY
    };
    let author = Assignment {
        instructions: std::slice::from_ref(&skill),
        ..job(&[PRIMARY])
    };
    let text =
        prompt(&author, |s| Ok(if s == &skill { AUTHOR } else { A }.into())).expect("authoring");
    assert!(text.contains(A) && text.contains(AUTHOR) && text.ends_with(author.return_contract));

    // Repeat the same pin around an older message. The adapter checks the
    // decoded child request against these same bytes.
    let inputs = [TASK, PRIMARY, TASK];
    let instruction = Source {
        path: "measure.md",
        bytes: None,
        ..TASK
    };
    let measure = "Measure 🐦.\t \"Peak\"\n";
    let worker = Assignment {
        id: "b2",
        return_contract: "Return Markdown.\n",
        instructions: std::slice::from_ref(&instruction),
        ..job(&inputs)
    };
    let mut ordered = inputs.iter().chain(worker.instructions);
    let request = prompt(&worker, |source| {
        assert_eq!(Some(source), ordered.next());
        let body = if source == &instruction {
            measure
        } else if source.revision == TASK.revision {
            B
        } else {
            A
        };
        Ok(body[source.bytes.clone().unwrap_or(0..body.len())].into())
    })
    .expect("late dispatch");
    assert!(ordered.next().is_none());
    assert_eq!(request, include_str!("child.txt"));
    let report = Report {
        assignment_id: worker.id,
        outcome: Outcome::Proposed {
            document: PRIMARY,
            sources: &[TASK],
        },
    };
    assert_eq!(proposal_for(&worker, &report), None);
}

#[test]
fn fail_closed_on_missing_clipped_or_unsafe_evidence() {
    let job = job(&[TASK]);
    assert_eq!(
        prompt(&job, |_| Err("missing B".into())).expect_err("missing"),
        "missing B"
    );
    for wrong in [C, &B[..28], "", "\0"] {
        assert!(prompt(&job, |_| Ok(wrong.into())).is_err());
    }
    for bad in [
        Source {
            revision: "HEAD",
            ..TASK
        },
        Source {
            path: "../secret",
            ..TASK
        },
        Source {
            bytes: Some(8..8),
            ..TASK
        },
    ] {
        assert!(
            prompt(
                &Assignment {
                    inputs: &[bad],
                    ..job
                },
                |_| panic!("invalid pin")
            )
            .is_err()
        );
    }
}

#[test]
fn budget_includes_labels_and_return_contract() {
    let mut job = job(&[PRIMARY]);
    job.return_contract = "x";
    let used = prompt(&job, |_| Ok(A.into())).expect("small prompt").len();
    let contract = "y".repeat(PROMPT_LIMIT - used + 2);
    job.return_contract = &contract[1..];
    assert_eq!(
        prompt(&job, |_| Ok(A.into())).expect("exact budget").len(),
        PROMPT_LIMIT
    );
    job.return_contract = &contract;
    assert!(prompt(&job, |_| Ok(A.into())).is_err());
}
