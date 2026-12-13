//! Two curated investigations over pinned Git objects.
mod chart;
mod chronicle;
mod page;
mod source;

use source::Document;
use std::io::{self, Write};

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next(), args.next()) {
        (None, None, None) => (),
        (Some(flag), Some(dir), None) if flag == "--chronicle" => {
            return chronicle::generate(std::path::Path::new(&dir));
        }
        _ => return Err(io::Error::other("usage: ops-bench [--chronicle NEW_DIR]")),
    }
    let spec = Document::load("SPEC.md")?;
    let compiler = Document::load("docs/research/compiler.md")?;
    let membership = Document::load("docs/research/membership.md")?;
    let ledger = Document::load("docs/decisions.md")?;
    let reader = Document::load("src/pager/records/filtered.rs")?;
    let test = Document::load("tests/records.py")?;
    let progress = Document::load("docs/design.md")?;
    let evidence = [
        (
            "goal",
            "F5",
            "Filter a collection",
            spec.cite(77, 77, "F5 · Filter")?,
        ),
        (
            "kernel",
            "R51",
            "Complete traversal after validation",
            compiler.cite(242, 295, "Warm µs per record")?,
        ),
        (
            "reader",
            "R52",
            "Terminal setup, commands and observations",
            membership.cite(3, 81, "Median ms from Enter")?,
        ),
        (
            "decision",
            "D42",
            "Paired selection for membership",
            ledger.cite(631, 642, "D42 ·")?,
        ),
        (
            "caller",
            "Rust",
            "Membership in the pager",
            reader.cite(20, 41, "query.any_truthy")?,
        ),
        (
            "test",
            "PTY",
            "Projection and error order",
            test.cite(221, 241, "def filter_projection")?,
        ),
        (
            "gap",
            "F5",
            "Remaining work at this revision",
            progress.cite(54, 54, "F5 · Filtering")?,
        ),
    ];
    let warm = compiler.cite(280, 282, "| 128 hits |")?;
    let kernel = chart::kernel(warm.text)?;
    let table = membership.cite(52, 61, "| Rejected prefix")?;
    let rows = chart::parse(table.text)?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    page::render(&mut out, &kernel, &rows, &evidence)?;
    out.flush()
}
