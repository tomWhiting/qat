//! One ongoing Lodestone match. Keep enough leading context for a hit that
//! starts in a previous buffer, then only its trailing context. The JSON
//! scanner must still accept the rest of the record before we can publish.
use super::*;
use lodestone_json::{Field, FieldScanner};
#[expect(
    clippy::disallowed_types,
    reason = "bounded decoded context before and after the first match"
)]
struct Excerpt {
    scan: Scan,
    buf: Vec<u8>,
    pos: u64,
    end: Option<u64>,
}
#[expect(
    clippy::disallowed_types,
    reason = "at most twice the query length plus fixed context"
)]
impl Excerpt {
    fn new(pattern: &Pattern) -> Self {
        Self {
            scan: Scan::new(
                Direction::Forward,
                0..u64::MAX - 4096,
                pattern.bytes().len(),
            ),
            buf: Vec::new(),
            pos: 0,
            end: None,
        }
    }
    fn feed(&mut self, p: &Pattern, bytes: &[u8]) {
        if self.end.is_some_and(|n| n <= self.pos) {
            return;
        }
        let keep = 768 + p.bytes().len();
        if self.end.is_none()
            && let Some(start) = self.scan.feed(p, bytes)
        {
            self.end = Some(start + p.bytes().len() as u64 + 2048);
            let begin = start.saturating_sub(768);
            let tail_begin = self.pos - self.buf.len() as u64;
            let drop = (begin - tail_begin) as usize;
            if drop >= self.buf.len() {
                self.buf.clear();
                let offset = begin.saturating_sub(self.pos) as usize;
                self.pos += offset as u64;
                self.feed(p, &bytes[offset..]);
                return;
            }
            self.buf.drain(..drop);
        }
        if let Some(end) = self.end {
            let take = bytes.len().min((end - self.pos) as usize);
            self.buf.extend_from_slice(&bytes[..take]);
        } else if bytes.len() >= keep {
            self.buf.clear();
            self.buf.extend_from_slice(&bytes[bytes.len() - keep..]);
        } else {
            if self.buf.len() + bytes.len() > 2 * keep {
                self.buf.drain(..self.buf.len() - keep);
            }
            self.buf.extend_from_slice(bytes);
        }
        self.pos += bytes.len() as u64;
    }
    fn text(&self) -> Option<&str> {
        self.end?;
        let first = self.buf.iter().position(|x| x & 0xc0 != 0x80)?;
        let data = &self.buf[first..];
        let n = std::str::from_utf8(data).map_or_else(|e| e.valid_up_to(), str::len);
        std::str::from_utf8(&data[..n]).ok()
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "fixed set of bounded identifiers per record"
)]
struct Record {
    key: String,
    name_started: bool,
    kind: String,
    thread: String,
    id: String,
    turn: String,
    event: String,
    text: Option<Excerpt>,
    captured: Vec<u8>,
    seen: bool,
    invalid: bool,
}
#[expect(
    clippy::disallowed_types,
    reason = "identifiers and field names are capped, text is scanned in place"
)]
impl Record {
    fn new(p: Option<&Pattern>) -> Self {
        Self {
            key: String::new(),
            name_started: false,
            kind: String::new(),
            thread: String::new(),
            id: String::new(),
            turn: String::new(),
            event: String::new(),
            text: p.map(Excerpt::new),
            captured: Vec::new(),
            seen: false,
            invalid: false,
        }
    }
    fn field(&mut self, p: Option<&Pattern>, field: Field, b: &[u8], last: bool) {
        let part = match field {
            Field::Name => {
                if !self.name_started {
                    self.key.clear();
                }
                self.name_started = !last;
                if self.key.len() > 16 {
                    return;
                }
                &mut self.key
            }
            Field::Text => match self.key.as_str() {
                "text" => {
                    if self.seen {
                        self.invalid = true;
                    }
                    if let (Some(pattern), Some(scan)) = (p, &mut self.text) {
                        scan.feed(pattern, b);
                    } else {
                        let take = (crate::model::PROMPT + 1 - self.captured.len()).min(b.len());
                        self.captured.extend_from_slice(&b[..take]);
                    }
                    self.seen = last;
                    return;
                }
                "kind" => &mut self.kind,
                "event" => &mut self.event,
                "thread" => &mut self.thread,
                "turn" => &mut self.turn,
                "id" => &mut self.id,
                _ => return,
            },
        };
        if field == Field::Name && part.len() + b.len() > 16 {
            part.clear();
            part.push_str("_________________");
            return;
        }
        if part.len() + b.len() > 256 {
            self.invalid = true;
            return;
        }
        part.push_str(std::str::from_utf8(b).expect("Lodestone emits whole characters"));
    }
}

pub(super) fn run(
    input: impl BufRead,
    op: &str,
    query: &str,
    source: Source<'_>,
    out: &mut impl Write,
) -> io::Result<bool> {
    scan(input, op, query, source, out, None)
}

#[expect(
    clippy::disallowed_types,
    reason = "one bounded excerpt per matching row, 48 rows in the terminal"
)]
pub(super) fn scan(
    mut input: impl BufRead,
    op: &str,
    query: &str,
    source: Source<'_>,
    out: &mut impl Write,
    live: Option<&live::Collector>,
) -> io::Result<bool> {
    if query.len() > 4096 {
        return Err(io::Error::other("query exceeds 4096 bytes"));
    }
    let pattern = if op == "get" {
        None
    } else {
        Some(Pattern::new(query.as_bytes())?)
    };
    let internal = matches!(source, Source::Host);
    let mut ids = query.split('\0');
    let id = ids.next().unwrap_or("");
    let turn = ids.next();
    let mut count = 0;
    loop {
        match input.fill_buf()?.first() {
            None if internal => return Err(io::Error::other("incomplete history stream")),
            None => break,
            Some(0) if internal => break,
            Some(b'!') if internal => {
                let mut error = String::new();
                input.by_ref().take(512).read_line(&mut error)?;
                return Err(io::Error::other(wire::safe(error.trim())));
            }
            _ => {}
        }
        let mut scanner = FieldScanner::default();
        let mut record = Record::new(pattern.as_ref());
        loop {
            let chunk = input.fill_buf()?;
            if chunk.is_empty() {
                break;
            }
            let line_end = chunk.iter().position(|b| *b == b'\n');
            let n = line_end.unwrap_or(chunk.len());
            scanner
                .feed(&chunk[..n], |field, data, last| {
                    record.field(pattern.as_ref(), field, data, last)
                })
                .map_err(|_| io::Error::other("invalid history JSONL"))?;
            input.consume(n + usize::from(line_end.is_some()));
            if line_end.is_some() {
                break;
            }
        }
        scanner
            .finish()
            .map_err(|_| io::Error::other("incomplete history record"))?;
        if record.event == "state" {
            continue;
        }
        source.check(&record.thread)?;
        if !record.seen || record.invalid {
            return Err(io::Error::other(
                "expected one text field and short identifiers",
            ));
        }
        if op == "get" {
            if record.id != id || turn.is_some_and(|t| t != record.turn) {
                continue;
            }
            if record.captured.len() > crate::model::PROMPT {
                return Err(io::Error::other("item exceeds 128 KiB"));
            }
            let text = std::str::from_utf8(&record.captured).map_err(io::Error::other)?;
            out.write_all(wire::safe(text).as_bytes())?;
            return Ok(true);
        }
        let Some(excerpt) = record.text.as_ref().and_then(Excerpt::text) else {
            continue;
        };
        if op == "hits" {
            if let Some(target) = live {
                if !target.speaker.accepts(&record.kind) {
                    continue;
                }
                target.publish(Found {
                    turn: wire::token(&record.turn).into(),
                    item: wire::token(&record.id).into(),
                    kind: wire::label(&record.kind),
                    text: wire::safe(excerpt),
                })?;
            } else {
                let mut result = String::new();
                row(
                    &mut result,
                    wire::token(&record.thread),
                    wire::token(&record.turn),
                    wire::token(&record.id),
                    &wire::label(&record.kind),
                    &wire::safe(excerpt),
                );
                out.write_all(result.as_bytes())?;
            }
            count += 1;
            if count == 48 {
                return Ok(true);
            }
        } else {
            let index = excerpt
                .find(query)
                .ok_or_else(|| io::Error::other("invalid excerpt"))?;
            let first = excerpt.ceil_char_boundary(index.saturating_sub(60));
            let last = excerpt.floor_char_boundary(excerpt.len().min(index + query.len() + 130));
            writeln!(
                out,
                "{}\t{}\t{}\t{}",
                wire::token(&record.turn),
                wire::token(&record.id),
                wire::label(&record.kind),
                wire::safe(&excerpt[first..last]).replace(['\n', '\t'], " ")
            )?;
        }
    }
    if op == "get" {
        return Err(io::Error::other("no matching message"));
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[expect(
        clippy::disallowed_types,
        clippy::disallowed_macros,
        reason = "bounded reference and output for split-read checks"
    )]
    fn search_preserves_id_and_cross_chunk_text() {
        let text = format!(
            r#"{{"kind":"agent","text":"{}\u0061\ud83c\udf89é{}","turn":"late","id":"exact"}}"#,
            "α".repeat(4110),
            "z".repeat(5000)
        );
        for size in [1, 3, 7, 64, 512, 4096, 8192, 65536] {
            let mut buf = Vec::new();
            run(
                BufReader::with_capacity(size, text.as_bytes()),
                "search",
                "αa🎉éz",
                Source::Stdin,
                &mut buf,
            )
            .unwrap();
            let row = std::str::from_utf8(&buf).unwrap();
            assert!(
                row.starts_with("late\texact\tagent\t") && row.contains("αa🎉éz"),
                "{size}"
            );
            buf.clear();
            assert!(
                run(
                    BufReader::with_capacity(size, text.as_bytes()),
                    "get",
                    "exact\0late",
                    Source::Stdin,
                    &mut buf
                )
                .unwrap()
            );
            assert_eq!(buf.len(), 8220 + 7 + 5000);
        }
    }
    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "output must stay empty on a malformed or nested match"
    )]
    fn no_provisional_matches() {
        let mut out = Vec::new();
        assert!(
            run(
                br#"{"text":"hit","bad":?}"#.as_slice(),
                "search",
                "hit",
                Source::Stdin,
                &mut out
            )
            .is_err()
        );
        run(
            br#"{"meta":{"text":"hit"},"text":"miss"}"#.as_slice(),
            "search",
            "hit",
            Source::Stdin,
            &mut out,
        )
        .unwrap();
        assert!(out.is_empty());
    }
}
