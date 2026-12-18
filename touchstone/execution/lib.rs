//! Scoped work owns input resolution and provider-independent assignment handling.
#![forbid(unsafe_code)]

use touchstone::{Assignment, Outcome, Report};

/// Only a matching completed proposal can become a candidate for the parent.
/// The caller still checks provenance, permissions and any overlapping edits.
#[must_use]
pub fn proposal_for<'a>(
    assignment: &Assignment<'_>,
    report: &'a Report<'a>,
) -> Option<&'a touchstone::Source<'a>> {
    match &report.outcome {
        Outcome::Proposed { document, .. }
            if !assignment.id.is_empty() && report.assignment_id == assignment.id =>
        {
            Some(document)
        }
        _ => None,
    }
}
