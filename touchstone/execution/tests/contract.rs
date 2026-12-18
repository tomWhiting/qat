use touchstone::{Assignment, Outcome, Report};
use touchstone_execution::proposal_for;

#[test]
fn non_success_cannot_propose_a_document() {
    let first = Assignment {
        id: "measure",
        inputs: &[],
        instructions: &[],
        return_contract: "Return a document.",
    };
    for outcome in [
        Outcome::Unknown,
        Outcome::Failed("interrupted"),
        Outcome::Cancelled,
    ] {
        let report = Report {
            assignment_id: first.id,
            outcome,
        };
        assert_eq!(proposal_for(&first, &report), None);
    }
}
