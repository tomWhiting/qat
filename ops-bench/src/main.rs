//! Two curated investigations over pinned Git objects.
mod atlas;
mod chart;
mod chronicle;
mod page;
mod studio;
mod workspace;

use ops_bench::{Account, Investigation, source};
use std::io::{self, Write};

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next(), args.next()) {
        (None, None, None) => (),
        (Some(flag), None, None) if flag == "--studio" => return studio::render(),
        (Some(flag), None, None) if flag == "--workspace" => {
            return Investigation::Membership.read(workspace::render);
        }
        (Some(flag), None, None) if flag == "--atlas" => {
            return Investigation::Membership.read(atlas::render);
        }
        (Some(flag), None, None) if flag == "--directions" => {
            return Investigation::Membership.read(atlas::directions);
        }
        (Some(flag), Some(dir), None) if flag == "--chronicle" => {
            return chronicle::generate(std::path::Path::new(&dir));
        }
        _ => {
            return Err(io::Error::other(
                "usage: ops-bench [--studio | --workspace | --atlas | --directions | --chronicle NEW_DIR]",
            ));
        }
    }
    Investigation::Membership.read(review)
}

fn review(account: Account<'_>) -> io::Result<()> {
    let revision = account.revision();
    let (Some(measured), Some(decision), [reader], [test], [invoke, script]) = (
        account.measurements,
        account.decision,
        account.implementation,
        account.assertions,
        account.registration,
    ) else {
        return Err(io::Error::other("incomplete D42 review"));
    };
    // The extra dispatch and test sources are needed only for this report.
    let load = |path| source::Document::at(revision, path);
    let run = load("lodestone/crates/lodestone-jq/src/run.rs")?;
    let walk = load("lodestone/crates/lodestone-json/src/value.rs")?;
    let comparison = load("lodestone/crates/lodestone-jq/src/membership.rs")?;
    let suite = load("tests/pager.py")?;
    let harness = load("tests/pager.rs")?;
    let evidence = [
        ("goal", "F5", "Filter a collection", account.goal),
        (
            "kernel",
            "R51",
            "Complete traversal after validation",
            measured.compiler,
        ),
        (
            "reader",
            "R52",
            "Terminal setup, commands and observations",
            measured.terminal,
        ),
        (
            "decision",
            "D42",
            "Paired selection for membership",
            decision,
        ),
        ("caller", "Rust", "Membership in the pager", *reader),
        (
            "entry",
            "Rust",
            "Choose the cursor and stop at the first truthy value",
            run.cite(124, 146, "self.start::<1>")?,
        ),
        (
            "pair",
            "Rust",
            "When selection and projection share a walk",
            run.cite(217, 272, ".try_pair_with(")?,
        ),
        (
            "walk",
            "JSON",
            "Resolve both names in one pass, keeping the last occurrence",
            walk.cite(278, 331, "fields.iter_mut().zip(names)")?,
        ),
        (
            "comparison",
            "Test",
            "Compare work, origins and cancellation with the full cursor",
            comparison.cite(6, 99, "assert!(checks < reference)")?,
        ),
        ("test", "PTY", "Projection and error order", *test),
        ("invoke", "PTY", "Call the projection check", *invoke),
        ("script", "PTY", "Register the records fixture", *script),
        (
            "suite",
            "PTY",
            "Run the fixture on a private terminal",
            suite.cite(842, 863, "exercises()")?,
        ),
        (
            "harness",
            "Rust",
            "Launch the records suite on supported targets",
            harness.cite(3, 27, "\"tests/records.py\"")?,
        ),
        (
            "reported",
            "R52",
            "Reported tests and rejected changes",
            measured.checks,
        ),
        (
            "checkpoint",
            "Report",
            "Suite results for reader revision 3e89f5b",
            measured.checkpoint,
        ),
        ("gap", "F5", "Remaining work at this revision", account.gap),
    ];
    let kernel = chart::kernel(measured.warm.text)?;
    let rows = chart::parse(measured.table.text)?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    page::render(&mut out, &kernel, &rows, &evidence)?;
    out.flush()
}
