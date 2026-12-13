//! Render one offline design study. Keep the comparison tied to the review's
//! pinned rows. Only validated decimal cells and a fixed Git ID enter the page.
use super::chart::{self, View};
use ops_bench::Account;
use std::io::{self, Write};

pub fn render(account: Account<'_>) -> io::Result<()> {
    let measured = account
        .measurements
        .ok_or_else(|| io::Error::other("missing R52"))?;
    let rows = chart::parse(measured.table.text)?;
    if measured.table.first != 52
        || rows[1].label != "128 flat objects per line"
        || rows[2].label != "Nested, false projection"
    {
        return Err(io::Error::other("R52 citation moved"));
    }
    let [a, b] = View::Probe.pair(rows[1]);
    let [c, d] = View::Probe.pair(rows[2]);
    let data = [a, b, c, d];
    let (before, body) = include_str!("atlas.html")
        .split_once("<!-- symbols -->")
        .expect("slot");
    let (_, defs) = include_str!("../glyphs.svg")
        .split_once("<defs>")
        .expect("sprite");
    let (symbols, _) = defs.split_once("</defs>").expect("end sprite");
    let mut out = io::stdout().lock();
    write!(
        out,
        "{before}<defs>{symbols}</defs></svg><main data-rev=\"{}\" data-ms100=\"{data:?}\">{body}",
        measured.table.revision
    )
}
