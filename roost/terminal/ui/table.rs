//! A pipe table needs its neighbours for sizing. Buffer one bounded block in
//! the client only. QAT still measures, wraps and paints each individual cell.
use super::*;
const MAX_COLUMNS: usize = 16;
const MAX_ROWS: usize = 512;

#[expect(clippy::disallowed_types, reason = "at most 16 borrowed fields")]
fn fields(line: &str) -> Option<Vec<&str>> {
    let text = line.trim();
    if !text.contains('|') {
        return None;
    }
    let mut parts = Vec::new();
    let mut start = usize::from(text.starts_with('|'));
    let mut escaped = false;
    let mut code = false;
    for (i, b) in text.bytes().enumerate().skip(start) {
        if escaped {
            escaped = false;
            continue;
        }
        match b {
            b'\\' => escaped = true,
            b'\x60' => code = !code,
            b'|' if !code => {
                if parts.len() >= MAX_COLUMNS {
                    return None;
                }
                parts.push(text[start..i].trim());
                start = i + 1
            }
            _ => {}
        }
    }
    if start < text.len() {
        parts.push(text[start..].trim())
    }
    (2..=MAX_COLUMNS).contains(&parts.len()).then_some(parts)
}

fn separator(s: &str) -> bool {
    let d = s.strip_prefix(':').unwrap_or(s);
    let d = d.strip_suffix(':').unwrap_or(d);
    !d.is_empty() && d.bytes().all(|b| b == b'-')
}

pub(super) fn width(bytes: &[u8], limit: usize) -> usize {
    if bytes.iter().all(|b| matches!(b, 32..=126)) {
        return bytes.len().min(limit);
    }
    let line = Line::new(bytes, limit, Label::Off);
    let (mut lo, mut hi) = (0, limit);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if line.hit(0, mid).is_some() {
            lo = mid + 1
        } else {
            hi = mid
        }
    }
    lo
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "scratch wrapping one cell, at most 4096 input bytes"
)]
struct Rows(Vec<Vec<u8>>);
#[expect(clippy::disallowed_types, reason = "one scratch row per wrapped chunk")]
impl RowSink for Rows {
    fn writer(&mut self, i: usize) -> io::Result<impl Write + '_> {
        self.0.push(Vec::new());
        Ok(&mut self.0[i])
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "16 cells for a single row, with at most 8192 source bytes total"
)]
fn render(
    row: &[&str],
    align: &[&str],
    sizes: &[usize],
    margin: usize,
    out: &mut impl Write,
) -> io::Result<()> {
    let mut cells = Vec::new();
    let mut rows = 1;
    for (&s, &w) in row.iter().zip(sizes) {
        let text = s.replace("\\|", "|");
        let mut rich = Vec::new();
        if text.contains(['*', '\x60', '[', '_']) {
            roost_markup::paint(&text, w, &mut rich)?;
        }
        let bytes = if rich.is_empty() {
            text.as_bytes()
        } else {
            &rich
        };
        let line = Line::new(bytes, w, Label::Off);
        let mut cell = Rows::default();
        rows = rows.max(line.paint_rows(&mut cell, 0, 0, usize::MAX)?);
        cells.push(cell)
    }
    for line in 0..rows {
        if line != 0 {
            writeln!(out)?
        }
        write!(out, "│")?;
        for ((cell, &w), &a) in cells.iter().zip(sizes).zip(align) {
            let chunk = cell.0.get(line).map_or(&[][..], Vec::as_slice);
            let gap = w - width(chunk, w);
            let left = match (a.starts_with(':'), a.ends_with(':')) {
                (true, true) => gap / 2,
                (_, true) => gap,
                _ => 0,
            };
            write!(out, "{:pad$}", "", pad = margin + left)?;
            out.write_all(chunk)?;
            write!(out, "{:pad$}│", "", pad = gap + margin - left)?;
        }
    }
    Ok(())
}

#[expect(
    clippy::disallowed_types,
    reason = "bounded matrix of borrowed fields and sixteen column widths"
)]
pub(super) fn block(text: &str, cols: usize, out: &mut impl Write) -> io::Result<usize> {
    let mut lines = text.split_inclusive('\n');
    let (Some(first), Some(second)) = (lines.next(), lines.next()) else {
        return Ok(0);
    };
    if first.len() > 8192 || second.len() > 8192 || !second.contains('-') {
        return Ok(0);
    }
    let (Some(header), Some(align)) = (fields(first), fields(second)) else {
        return Ok(0);
    };
    let n = header.len();
    if n != align.len() || cols < 3 * n + 1 || !align.iter().all(|v| separator(v)) {
        return Ok(0);
    }
    let mut used = first.len() + second.len();
    let mut rows = Vec::new();
    rows.push(header);
    for line in lines.take(MAX_ROWS - 1) {
        if line.len() > 8192 {
            break;
        }
        let Some(parts) = fields(line) else { break };
        if parts.len() != n {
            break;
        }
        used += line.len();
        rows.push(parts);
    }
    let mut sizes = [2; MAX_COLUMNS];
    let sizes = &mut sizes[..n];
    for row in &rows {
        for (w, s) in sizes.iter_mut().zip(row) {
            if s.len() > 4096 {
                return Ok(0);
            }
            *w = (*w).max(width(s.as_bytes(), cols));
        }
    }
    let margin = usize::from(cols > 5 * n);
    let available = cols - 1 - (1 + margin * 2) * n;
    let sum: usize = sizes.iter().sum();
    for _ in available..sum {
        let widest = sizes.iter_mut().max().unwrap();
        *widest -= 1;
    }
    write!(out, "{BLUE}")?;
    render(&rows[0], &align, sizes, margin, out)?;
    write!(out, "{RESET}\n{DIM}├")?;
    for (i, &w) in sizes.iter().enumerate() {
        if i != 0 {
            write!(out, "┼")?
        }
        for _ in 0..w + margin * 2 {
            write!(out, "─")?
        }
    }
    write!(out, "┤{RESET}")?;
    for row in &rows[1..] {
        writeln!(out)?;
        render(row, &align, sizes, margin, out)?;
    }
    if text[..used].ends_with('\n') {
        writeln!(out)?
    }
    Ok(used)
}

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    reason = "bounded test grids and captured terminal output"
)]
mod tests {
    use super::*;
    #[test]
    fn compact_table_keeps_columns_in_a_split_pane() {
        let src = "| A | B | C | D |\n|---|---|---|---|\n| x | y | z | 青 |\n";
        let mut buf = Vec::new();
        assert_eq!(block(src, 18, &mut buf).unwrap(), src.len());
        for line in std::str::from_utf8(&buf).unwrap().lines() {
            assert_eq!(width(line.as_bytes(), 19), 13);
        }
    }

    #[test]
    fn grid_alignment_and_reflow() {
        let input = "| Label | Count |\n| :-- | --: |\n| 青 | 99 |\n| long name | 5 |\n";
        for w in [13, 18, 48] {
            let mut buf = Vec::new();
            assert_eq!(block(input, w, &mut buf).unwrap(), input.len());
            let text = std::str::from_utf8(&buf).unwrap();
            let mut expected = None;
            for row in text.lines() {
                let row = row.as_bytes();
                let size = width(row, w + 1);
                assert!(size <= w, "{size} at {w} {text:?}");
                assert_eq!(*expected.get_or_insert(size), size, "{text}");
            }
            assert!(text.contains('┼') && text.contains("青") && text.contains("99"));
        }
    }

    #[test]
    fn escaped_cells_fences_and_nontables() {
        assert_eq!(
            fields("| a\\|b | \x60a|b\x60 |").unwrap(),
            ["a\\|b", "\x60a|b\x60"]
        );
        let mut buf = Vec::new();
        let fence = "\x60\x60\x60text\n| a | b |\n|--|--|\n\x60\x60\x60";
        blocks::prose(fence, 50, &mut buf).unwrap();
        assert!(!std::str::from_utf8(&buf).unwrap().contains('┼'));
        assert_eq!(block("a|b\nc|d", 20, &mut buf).unwrap(), 0);
        assert_eq!(block("a|b\n--|--", 6, &mut buf).unwrap(), 0);
        assert_eq!(block("a|b\n--|--", 20, &mut buf).unwrap(), 9);
    }
}
