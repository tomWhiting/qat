//! Package five standalone proposals and their review tools as one offline file.
use crate::page::Text;
use std::io::{self, Write};

const DESIGNS: [&str; 5] = [
    include_str!("../review/designs/a.html"),
    include_str!("../review/designs/b.html"),
    include_str!("../review/designs/c.html"),
    include_str!("../review/designs/d.html"),
    include_str!("../review/designs/e.html"),
];

pub fn render() -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    out.write_all(
        concat!(
            include_str!("../review/index.html"),
            "<style>",
            include_str!("../review/studio.css"),
            "</style>"
        )
        .as_bytes(),
    )?;
    // RCDATA keeps each document inert until its isolated frame is requested.
    for design in DESIGNS {
        write!(
            out,
            "<textarea hidden class=proposal>{}</textarea>",
            Text(design)
        )?;
    }
    out.write_all(
        concat!(
            "<script>",
            include_str!("../review/bridge.js"),
            include_str!("../review/studio.js"),
            "</script></body></html>"
        )
        .as_bytes(),
    )?;
    out.flush()
}
