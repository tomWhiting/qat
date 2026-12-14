//! Curated accounts over local Git. Every span borrows from one selected tree.
pub mod source;

use source::{Citation, Document, REV};
use std::io;

/// The roles describe what each passage establishes in this investigation.
/// Missing evidence says nothing about work performed outside the selected tree.
pub struct Account<'a> {
    pub goal: Citation<'a>,
    pub gap: Citation<'a>,
    pub decision: Option<Citation<'a>>,
    pub implementation: &'a [Citation<'a>],
    /// Source of caller checks. A passing or failing run needs its own receipt.
    pub assertions: &'a [Citation<'a>],
    /// Where those checks are invoked, when traced in this account.
    pub registration: &'a [Citation<'a>],
    pub plan: Option<Citation<'a>>,
    pub expected: Option<Citation<'a>>,
    /// Retrospective account, independent of the test definitions.
    pub reported_failure: Option<Citation<'a>>,
    pub measurements: Option<Measurements<'a>>,
}

impl Account<'_> {
    #[must_use]
    pub const fn revision(&self) -> &'static str {
        self.goal.revision
    }
}

/// Published observations and the exact rows used by the D42 comparison.
pub struct Measurements<'a> {
    pub compiler: Citation<'a>,
    pub terminal: Citation<'a>,
    /// Published checks and their revision. Neither is a per-test receipt.
    pub checks: Citation<'a>,
    pub checkpoint: Citation<'a>,
    pub warm: Citation<'a>,
    pub table: Citation<'a>,
}

#[derive(Clone, Copy)]
pub enum Investigation {
    Membership,
    CommentPlan,
    Comments,
}

impl Investigation {
    #[must_use]
    pub const fn revision(self) -> &'static str {
        match self {
            Self::Membership => REV,
            Self::CommentPlan => "4b9e3b145384ad36c00fad6e1e4e4362a25a0771",
            Self::Comments => "78f6bc59429034ee611debcf3646dbe0b8a94968",
        }
    }

    /// Resolve every citation before passing the account to the caller.
    ///
    /// # Errors
    /// Returns local Git, citation or caller errors without trying a different tree.
    pub fn read(self, visit: impl FnOnce(Account<'_>) -> io::Result<()>) -> io::Result<()> {
        let load = |path| Document::at(self.revision(), path);
        let spec = load("SPEC.md")?;
        let design = load("docs/design.md")?;
        match self {
            Self::Membership => {
                let compiler = load("docs/research/compiler.md")?;
                let membership = load("docs/research/membership.md")?;
                let ledger = load("docs/decisions.md")?;
                let reader = load("src/pager/records/filtered.rs")?;
                let test = load("tests/records.py")?;
                visit(Account {
                    goal: spec.cite(77, 77, "F5 · Filter")?,
                    gap: design.cite(54, 54, "F5 · Filtering")?,
                    decision: Some(ledger.cite(631, 642, "D42 ·")?),
                    implementation: &[reader.cite(20, 41, "query.any_truthy")?],
                    assertions: &[test.cite(221, 241, "def filter_projection")?],
                    registration: &[
                        test.cite(17, 55, "    filter_projection(path)")?,
                        test.cite(413, 414, "pager.suite(exercise)")?,
                    ],
                    measurements: Some(Measurements {
                        compiler: compiler.cite(242, 295, "Warm µs per record")?,
                        terminal: membership.cite(3, 81, "Median ms from Enter")?,
                        checks: membership.cite(91, 100, "both failed tests")?,
                        checkpoint: design.cite(12, 22, "3e89f5b")?,
                        warm: compiler.cite(280, 282, "| 128 hits |")?,
                        table: membership.cite(52, 61, "| Rejected prefix")?,
                    }),
                    plan: None,
                    expected: None,
                    reported_failure: None,
                })
            }
            Self::CommentPlan => visit(Account {
                goal: spec.cite(73, 73, "F1 · Structural search")?,
                gap: design.cite(46, 46, "F1 · Structural search")?,
                expected: Some(design.cite(215, 215, "Comment-only search")?),
                plan: Some(design.cite(59, 67, "should first add a failing")?),
                decision: None,
                implementation: &[],
                assertions: &[],
                registration: &[],
                reported_failure: None,
                measurements: None,
            }),
            Self::Comments => {
                let ledger = load("docs/decisions.md")?;
                let lexer = load("src/highlight.rs")?;
                let reader = load("src/pager/syntax/comments.rs")?;
                let test = load("tests/search.py")?;
                let suite = load("tests/pager.rs")?;
                visit(Account {
                    goal: spec.cite(73, 73, "F1 · Structural search")?,
                    gap: design.cite(49, 49, "F1 · Structural search")?,
                    expected: Some(design.cite(217, 217, "Comment-only search")?),
                    plan: None,
                    decision: Some(ledger.cite(660, 668, "D44 ·")?),
                    reported_failure: Some(ledger.cite(670, 671, "first selected byte 9")?),
                    implementation: &[
                        lexer.cite(414, 419, "out.comment(open, true)")?,
                        lexer.cite(707, 707, "false")?,
                        reader.cite(146, 184, "if begins")?,
                    ],
                    assertions: &[
                        test.cite(62, 91, "def comments()")?,
                        test.cite(109, 125, "*//*")?,
                    ],
                    registration: &[
                        test.cite(445, 446, "    comments()")?,
                        test.cite(461, 462, "pager.suite(run_all)")?,
                        suite.cite(3, 26, "\"tests/search.py\"")?,
                    ],
                    measurements: None,
                })
            }
        }
    }
}
