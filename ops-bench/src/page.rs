use crate::chart::{Kernel, Row, View};
use crate::source::{Citation, REV};
use std::fmt::{self, Display, Formatter, Write as _};
use std::io::{self, Write};

type Evidence<'a> = (&'static str, &'static str, &'static str, Citation<'a>);

pub struct Text<'a>(pub &'a str);
impl Display for Text<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for c in self.0.chars() {
            match c {
                '<' => f.write_str("&lt;")?,
                '>' => f.write_str("&gt;")?,
                '&' => f.write_str("&amp;")?,
                _ => f.write_char(c)?,
            }
        }
        Ok(())
    }
}

pub struct Hundredths(pub u32);
impl Display for Hundredths {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{:02}", self.0 / 100, self.0 % 100)
    }
}

fn chart(
    out: &mut impl Write,
    rows: &[Row<'_>],
    view: View,
    labels: [&str; 2],
    note: &str,
) -> io::Result<()> {
    let [base, candidate] = labels;
    let scale = rows
        .iter()
        .map(|&row| {
            let [a, b] = view.pair(row);
            a.abs_diff(b)
        })
        .max()
        .unwrap_or(0)
        .max(1);
    write!(
        out,
        r#"<section class="plot"><p>{note}</p><table>
        <thead><tr><th>Rejected prefix</th><th>{base}</th><th>{candidate}</th>
        <th>Δ ms</th><th class="axis">Faster ← 0 → Slower</th></tr></thead><tbody>"#
    )?;
    for (index, &row) in rows.iter().enumerate() {
        let [a, b] = view.pair(row);
        let diff = a.abs_diff(b);
        let (class, sign) = match b.cmp(&a) {
            std::cmp::Ordering::Less => ("gain", "−"),
            std::cmp::Ordering::Greater => ("loss", "+"),
            std::cmp::Ordering::Equal => ("", ""),
        };
        let width = 50.0 * f64::from(diff) / f64::from(scale);
        let line = 54 + index;
        write!(
            out,
            r##"<tr class="{class}"><th scope="row"><a href="#reader-{line}">{}</a></th>
            <td>{}</td><td>{}</td><td class="delta">{sign}{}</td>
            <td class="axis"><div><i style="width:{width:.3}%"></i></div></td></tr>"##,
            Text(row.label),
            Hundredths(a),
            Hundredths(b),
            Hundredths(diff)
        )?;
    }
    write!(out, "</tbody></table></section>")
}

pub fn excerpt(out: &mut impl Write, (id, kind, title, hit): Evidence<'_>) -> io::Result<()> {
    let Citation {
        revision,
        path,
        first,
        last,
        byte,
        text,
    } = hit;
    let end = byte + text.len();
    write!(
        out,
        r#"<details><summary><b>{kind}</b>{title}<small>{path}</small></summary>
      <div id="{id}" class="excerpt"><a href="https://github.com/tomWhiting/qat/blob/{revision}/{path}#L{first}-L{last}">GitHub ↗  L{first}–{last}</a>
      · bytes [{byte}, {end})<pre tabindex="0">"#
    )?;
    for (i, line) in text.lines().enumerate() {
        let n = first + i;
        writeln!(
            out,
            r#"<span id="{id}-{n}" data-n="{n}">{}</span>"#,
            Text(line)
        )?;
    }
    write!(out, "</pre></div></details>")
}

pub fn render(
    out: &mut impl Write,
    kernel: &Kernel,
    rows: &[Row<'_>],
    evidence: &[Evidence<'_>],
) -> io::Result<()> {
    write!(
        out,
        include_str!("intro.html"),
        css = include_str!("style.css"),
        rev = REV
    )?;
    chart(
        out,
        rows,
        View::Probe,
        ["Paired", "ARM64"],
        "Add the static ARM64 probe to the paired walk. It helps flat arrays and costs time on nested objects and escaped duplicates.",
    )?;
    chart(
        out,
        rows,
        View::Portable,
        ["Rust", "ARM64"],
        "Compare portable and static probes with the same handoff. The flat-array sample ranges overlap.",
    )?;
    chart(
        out,
        rows,
        View::Elapsed,
        ["Baseline", "Paired"],
        "Replace independent walks with the paired walk. Measure from pressing Enter to the settled page, including input validation.",
    )?;
    chart(
        out,
        rows,
        View::Cpu,
        ["Baseline", "Paired"],
        "Sum owner and renderer CPU time. The published table gives this measure for baseline and paired only. CPU time alone cannot establish energy use.",
    )?;
    write!(
        out,
        include_str!("review.html"),
        rust = Hundredths(kernel.rust_us),
        arm = Hundredths(kernel.arm_us)
    )?;
    for &entry in evidence {
        excerpt(out, entry)?;
    }
    writeln!(
        out,
        r##"</section><footer>qat · {REV} <a href="#top">Back to top ↑</a></footer></main></body></html>"##
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repository_bytes_are_inert_and_verifiable() {
        let mut out = Vec::new();
        let hit = Citation {
            revision: REV,
            path: "a.rs",
            first: 4,
            last: 4,
            byte: 8,
            text: "</pre>&π",
        };
        excerpt(&mut out, ("caller", "Rust", "example", hit)).expect("render");
        let html = std::str::from_utf8(&out).expect("html");
        for part in [
            "&lt;/pre&gt;&amp;π",
            "bytes [8, 17)",
            "a.rs#L4-L4",
            "id=\"caller-4\"",
            REV,
        ] {
            assert!(html.contains(part), "{part}");
        }
        assert!(!html.contains(hit.text));
    }
}
