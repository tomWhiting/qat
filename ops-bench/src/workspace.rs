//! One offline workspace. Keep all authored views tied to the same pinned rows.
use crate::{
    chart::{self, View},
    page::Text,
};
use ops_bench::Account;
use std::io::{self, Write};

pub fn render(account: Account<'_>) -> io::Result<()> {
    let (Some(measured), Some(decision), [reader], [test]) = (
        account.measurements,
        account.decision,
        account.implementation,
        account.assertions,
    ) else {
        return Err(io::Error::other("incomplete workspace evidence"));
    };
    let rows = chart::parse(measured.table.text)?;
    if measured.table.first != 52 || rows[2].label != "Nested, false projection" {
        return Err(io::Error::other("R52 reference moved"));
    }
    let (_, sprite) = include_str!("../glyphs.svg")
        .split_once("<defs>")
        .expect("sprite");
    let (symbols, _) = sprite.split_once("</defs>").expect("symbols");
    let mut out = io::stdout().lock();
    write!(
        out,
        "{}<defs>{symbols}</defs></svg><div hidden id=\"evidence\" data-rev=\"{}\">",
        include_str!("workspace/index.html"),
        measured.table.revision
    )?;
    for row in rows {
        write!(
            out,
            "<div data-elapsed=\"{:?}\" data-cpu=\"{:?}\" data-probe=\"{:?}\">{}</div>",
            View::Elapsed.pair(row),
            View::Cpu.pair(row),
            View::Probe.pair(row),
            Text(row.label)
        )?;
    }
    for (name, span) in [
        ("r52", measured.terminal),
        ("d42", decision),
        ("r51", measured.compiler),
        ("code", *reader),
        ("test", *test),
        ("f5", account.gap),
    ] {
        write!(
            out,
            "<div id=\"{name}\" data-first=\"{}\" data-last=\"{}\" data-path=\"{}\">{}</div>",
            span.first,
            span.last,
            span.path,
            Text(span.text)
        )?;
    }
    out.write_all(
        concat!(
            "</div><style>",
            include_str!("workspace/style.css"),
            include_str!("workspace/planning.css"),
            "</style>",
            include_str!("workspace/frame.html"),
            "<script>\n",
            include_str!("workspace/views.js"),
            "\n",
            include_str!("workspace/project.js"),
            "\n",
            include_str!("workspace/regions.js"),
            "\n",
            include_str!("workspace/frame.js"),
            "\n</script></body></html>"
        )
        .as_bytes(),
    )
}
