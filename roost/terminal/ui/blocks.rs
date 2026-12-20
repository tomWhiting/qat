//! Only completed fences are replaced. Keep streaming and malformed text readable.
use super::*;
use message::Limited;

/// Rows of code beside a rail. The flag says the first of them continues
/// a row that is already begun, so no line feed goes before it.
pub(super) struct Rail<'a, W>(pub(super) &'a mut W, pub(super) bool);
impl<W: Write> RowSink for Rail<'_, W> {
    fn writer(&mut self, _: usize) -> io::Result<impl Write + '_> {
        let begun = std::mem::take(&mut self.1);
        write!(self.0, "{}│ ", if begun { "" } else { "\n" })?;
        Ok(&mut *self.0)
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "one code block within the message formatting budget"
)]
fn fence(info: &str, body: &str, cols: usize, out: &mut impl Write) -> io::Result<()> {
    let name = info.split_ascii_whitespace().next().unwrap_or("code");
    if info.eq_ignore_ascii_case("mermaid")
        && std::env::var_os("ROOST_MERMAID").as_deref() != Some(std::ffi::OsStr::new("source"))
        && let Some(drawing) = mermaid::draw(body, cols)
    {
        return write!(out, "{TEAL}{drawing}{RESET}");
    }
    let mut styled = Vec::new();
    let bytes = if let Some(lang) = roost_markup::lang::by_name(name.as_bytes())
        && lang.kind == roost_markup::lang::Kind::Code
    {
        message::code(body, lang, Limited(&mut styled, body.len() * 8 + 2048))?;
        &styled[..]
    } else {
        body.as_bytes()
    };
    write!(
        out,
        "{BLUE}╭─ {}{RESET}",
        if info.is_empty() { "code" } else { info }
    )?;
    Line::new(bytes, cols.saturating_sub(2), Label::Off)
        .with_breaks()
        .paint_rows(&mut Rail(out, false), 0, 0, usize::MAX)?;
    write!(out, "\n{DIM}╰─{RESET}")
}

#[expect(
    clippy::disallowed_types,
    reason = "one scratch block, limited to eight times source bytes plus 2048"
)]
pub(super) fn prose(text: &str, cols: usize, mut out: impl Write) -> io::Result<()> {
    if !text
        .as_bytes()
        .iter()
        .any(|b| matches!(b, b'|' | b'\x60' | b'~'))
    {
        return roost_markup::paint(text, cols, out);
    }
    let (mut begin, mut cursor) = (0, 0);
    let mut buf = Vec::new();
    while cursor < text.len() {
        let rest = &text[cursor..];
        let line = rest.split_inclusive('\n').next().unwrap();
        let trimmed = line.trim_start_matches(' ');
        buf.clear();
        if let Some(&marker @ (b'\x60' | b'~')) = trimmed.as_bytes().first()
            && let size = trimmed.bytes().take_while(|c| *c == marker).count()
            && size >= 3
        {
            let info = trimmed[size..].trim();
            let mut end = line.len();
            let close = loop {
                let Some(next) = rest[end..].split_inclusive('\n').next() else {
                    return roost_markup::paint(&text[begin..], cols, out);
                };
                let tail = next.trim();
                if tail.len() >= size && tail.bytes().all(|b| b == marker) {
                    break next;
                }
                end += next.len();
            };
            let body = rest[line.len()..end]
                .strip_suffix('\n')
                .unwrap_or(&rest[line.len()..end]);
            let body = body.strip_suffix('\r').unwrap_or(body);
            let used = end + close.len();
            roost_markup::paint(&text[begin..cursor], cols, &mut out)?;
            if !info.chars().any(char::is_control)
                && !body.contains('\x1b')
                && fence(info, body, cols, &mut Limited(&mut buf, 8 * used + 2048)).is_ok()
            {
                out.write_all(&buf)?;
                if close.ends_with('\n') {
                    writeln!(out)?;
                }
            } else {
                roost_markup::paint(&rest[..used], cols, &mut out)?;
            }
            cursor += used;
            begin = cursor;
            continue;
        }
        if line.contains('|')
            && rest[line.len()..]
                .trim_start_matches(' ')
                .starts_with(['|', '-', ':'])
            && let Ok(used @ 1..) =
                table::block(rest, cols, &mut Limited(&mut buf, 8 * rest.len() + 2048))
        {
            roost_markup::paint(&text[begin..cursor], cols, &mut out)?;
            out.write_all(&buf)?;
            cursor += used;
            begin = cursor;
            continue;
        }
        cursor += line.len();
    }
    roost_markup::paint(&text[begin..], cols, out)
}

#[cfg(test)]
#[expect(clippy::disallowed_types, reason = "one test frame")]
mod tests {
    use super::*;
    fn frame(text: &str, w: usize) -> String {
        let mut b = Vec::new();
        prose(text, w, &mut b).unwrap();
        String::from_utf8(b).unwrap()
    }
    #[test]
    fn complete_blocks_only() {
        let partial = "~~~mermaid\nflowchart TD\nA --> B\n";
        let s = frame(partial, 80);
        assert!(s.contains("flowchart TD") && !s.contains('▼'));
        let s = frame(
            "~~~~text\n~~~\n|a|b|\n|-|-|\n~~~~\nA | B\n--|--\nC | D\n",
            80,
        );
        assert!(
            s.contains("│ ~~~") && s.contains("│ |a|b|") && s.matches("┼").count() == 1,
            "{s}"
        );
        let s = frame("~~~mermaid\nflowchart TD\nA-->B-->A\n~~~", 80);
        assert!(s.contains("│ A-->B-->A") && !s.contains('▼'));
    }
    #[test]
    fn wrapped_code_keeps_its_indent_and_colour() {
        let s = frame("~~~rust\n  fn main() { let x = 123; }\n~~~", 16);
        assert!(
            s.lines().count() >= 4 && s.contains("│   ") && s.contains("main"),
            "{s:?}"
        );
        for row in s.lines().filter(|s| s.starts_with('│')) {
            assert!(
                table::width(row.as_bytes(), 17) <= 16 && row.contains('\x1b'),
                "{row:?}"
            );
        }
    }
}
