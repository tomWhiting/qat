//! Render offline design studies. Keep the comparison tied to the review's
//! pinned rows. Only validated decimal cells and a fixed Git ID enter the page.
use super::chart::{self, View};
use ops_bench::Account;
use std::io::{self, Write};

pub fn render(account: Account<'_>) -> io::Result<()> {
    study(account, include_str!("atlas.html"), true)
}

pub fn directions(account: Account<'_>) -> io::Result<()> {
    let template = concat!(
        include_str!("directions/index.html"),
        "<style>",
        include_str!("directions/sheet.css"),
        "</style>",
        "<script>",
        include_str!("directions/orbit.js"),
        include_str!("directions/review.js"),
        "</script></main></html>"
    );
    study(account, template, false)
}

fn study(account: Account<'_>, template: &str, pair_only: bool) -> io::Result<()> {
    let measured = account
        .measurements
        .ok_or_else(|| io::Error::other("missing R52"))?;
    let rows = chart::parse(measured.table.text)?;
    // The study's abbreviated labels and citation links depend on this order.
    let labels = [
        "One object per line",
        "128 flat objects per line",
        "Nested, false projection",
        "Escaped duplicate key",
        "One escaped then 127 flat",
        "8 KiB string",
        "Escape after 4,000 bytes",
        "Unrelated field query",
    ];
    if measured.table.first != 52 || rows.map(|row| row.label) != labels {
        return Err(io::Error::other("R52 citation moved"));
    }
    let data = rows.map(|row| View::Probe.pair(row));
    if !pair_only && (data[1] != [2686, 2433] || data[2] != [2673, 2801]) {
        return Err(io::Error::other("Folio text no longer matches R52"));
    }
    let (before, body) = template.split_once("<!-- symbols -->").expect("slot");
    let (_, defs) = include_str!("../glyphs.svg")
        .split_once("<defs>")
        .expect("sprite");
    let (symbols, _) = defs.split_once("</defs>").expect("end sprite");
    let mut out = io::stdout().lock();
    write!(
        out,
        "{before}<defs>{symbols}</defs></svg><main data-rev=\"{}\" data-ms100=\"",
        measured.table.revision
    )?;
    if pair_only {
        write!(out, "{:?}", data[1..3].as_flattened())?;
    } else {
        write!(out, "{data:?}")?;
    }
    write!(out, "\">{body}")
}
