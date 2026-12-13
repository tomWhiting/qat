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
    let (Some(measured), Some(decision), [reader], [test]) = (
        account.measurements,
        account.decision,
        account.implementation,
        account.assertions,
    ) else {
        return Err(io::Error::other("incomplete D42 review"));
    };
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
        ("test", "PTY", "Projection and error order", *test),
        ("gap", "F5", "Remaining work at this revision", account.gap),
    ];
    let kernel = chart::kernel(measured.warm.text)?;
    let rows = chart::parse(measured.table.text)?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    page::render(&mut out, &kernel, &rows, &evidence)?;
    out.flush()
}
