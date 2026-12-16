use super::*;

// Never treat incoming control bytes as display styles. Only the QAT
// renderer and this diff formatter can build styled rows.
#[expect(
    clippy::disallowed_types,
    reason = "cap cached formatting at four times the visible body plus 256 bytes"
)]
struct Limited<'a>(&'a mut Vec<u8>, usize);
impl Write for Limited<'_> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if self.0.len() + b.len() > self.1 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        self.0.extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn diff(text: &str, mut out: impl Write) -> io::Result<()> {
    for line in text.split_inclusive('\n') {
        let style = if line.starts_with("@@") {
            BLUE
        } else if line.starts_with('+') {
            TEAL
        } else if line.starts_with('-') {
            "\x1b[38;5;203m"
        } else {
            RESET
        };
        write!(out, "{style}{}{RESET}", line.trim_end_matches('\n'))?;
        if line.ends_with('\n') {
            writeln!(out)?
        }
    }
    Ok(())
}

impl Message {
    pub(super) fn tool(&self) -> bool {
        matches!(self.kind.as_str(), "tool" | "command" | "files" | "web")
    }
    pub(super) fn prepare(&mut self, cols: usize, rich: bool) {
        if self.cols == cols {
            return;
        }
        self.cols = cols;
        self.styled.clear();
        if rich && !self.folded && !self.body.contains('\x1b') {
            let writer = Limited(&mut self.styled, 4 * self.body.len() + 256);
            let result = match self.kind.as_str() {
                "agent" | "plan" => roost_markup::paint(&self.body, cols, writer),
                "files" => diff(&self.body, writer),
                _ => Ok(()),
            };
            if result.is_err() {
                self.styled.clear()
            }
        }
        self.height = if self.folded { 1 } else { self.line().count() };
    }
    pub(super) fn line(&self) -> Line<'_> {
        if self.folded {
            plain(self.body.lines().next().unwrap_or(""), self.cols)
        } else if self.styled.is_empty() {
            plain(&self.body, self.cols)
        } else {
            Line::new(&self.styled, self.cols, Label::Off).with_breaks()
        }
    }
    pub(super) fn toggle(&mut self) {
        if self.tool() {
            self.cols = 0;
            self.folded = !self.folded;
        }
    }
}
