//! The tag contract between the reader and a rewriting model.
//!
//! Outbound: each block as `<b id="3">escaped text</b>`. Inbound: spoken
//! text in `<p from="3 4">..</p>`, exact reuse as `<p from="3"/>`, or legacy `<s>`. The stream
//! parser accepts any cut between deltas, never lets markup through as
//! speech and never keeps a reference it cannot verify.

use crate::document::{BlockId, Document};

/// Make document text inert inside the tag contract.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

#[must_use]
pub fn tagged_source(doc: &Document) -> String {
    let mut out = String::new();
    for b in &doc.blocks {
        out.push_str(&format!("<b id=\"{}\" kind=\"{}\">", b.id, b.kind.name()));
        out.push_str(&escape(&String::from_utf8_lossy(doc.raw(b))));
        out.push_str("</b>\n");
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A reference opened. Only verified ids are listed.
    Open(Vec<BlockId>),
    Reuse(BlockId),
    Text(String),
    Close,
    /// A visible problem. The offending markup has been dropped.
    Flag(String),
}

enum State {
    Text,
    Tag(String),
    Entity(String),
}

pub struct TagStream {
    known: Vec<BlockId>,
    tagged: bool,
    state: State,
    open: Option<char>,
    outside: bool,
    text: String,
}

impl TagStream {
    /// `tagged` false passes every character through as unaligned text.
    #[must_use]
    pub const fn new(known: Vec<BlockId>, tagged: bool) -> Self {
        Self {
            known,
            tagged,
            state: State::Text,
            open: None,
            outside: false,
            text: String::new(),
        }
    }

    pub fn feed(&mut self, delta: &str, out: &mut Vec<Event>) {
        if !self.tagged {
            if !delta.is_empty() {
                out.push(Event::Text(delta.into()));
            }
            return;
        }
        for c in delta.chars() {
            self.step(c, out);
        }
        self.flush(out);
    }

    /// End of reply. Returns true when it stopped inside a tag or an open
    /// reference, which callers must report as interrupted.
    pub fn finish(&mut self, out: &mut Vec<Event>) -> bool {
        let mut interrupted = false;
        match std::mem::replace(&mut self.state, State::Text) {
            State::Text => {}
            State::Tag(_) => {
                out.push(Event::Flag("reply ended inside a tag".into()));
                interrupted = true;
            }
            State::Entity(buf) => self.push_str(&format!("&{buf}"), out),
        }
        self.flush(out);
        if self.open.is_some() {
            out.push(Event::Flag(
                "reply ended inside an open reference: remaining text left unmapped".into(),
            ));
            interrupted = true;
        }
        interrupted
    }

    fn flush(&mut self, out: &mut Vec<Event>) {
        if !self.text.is_empty() {
            out.push(Event::Text(std::mem::take(&mut self.text)));
        }
    }

    fn push(&mut self, c: char, out: &mut Vec<Event>) {
        if self.open.is_none() {
            if !self.outside {
                if c.is_whitespace() {
                    return;
                }
                self.flush(out);
                out.push(Event::Flag(
                    "text outside any reference: left unmapped".into(),
                ));
                self.outside = true;
            }
        }
        self.text.push(c);
    }

    fn push_str(&mut self, s: &str, out: &mut Vec<Event>) {
        for c in s.chars() {
            self.push(c, out);
        }
    }

    fn step(&mut self, c: char, out: &mut Vec<Event>) {
        match std::mem::replace(&mut self.state, State::Text) {
            State::Text => match c {
                '<' => self.state = State::Tag(String::new()),
                '&' => self.state = State::Entity(String::new()),
                c => self.push(c, out),
            },
            State::Tag(mut buf) => {
                if c == '>' {
                    self.tag(&buf, out);
                } else if c == '<' || c == '\n' || buf.len() >= 96 {
                    out.push(Event::Flag(format!(
                        "malformed tag dropped: <{}",
                        clip(&buf)
                    )));
                    if c == '<' {
                        self.state = State::Tag(String::new());
                    }
                } else {
                    buf.push(c);
                    self.state = State::Tag(buf);
                }
            }
            State::Entity(mut buf) => {
                if c == ';' {
                    match entity(&buf) {
                        Some(ch) => self.push(ch, out),
                        None => self.push_str(&format!("&{buf};"), out),
                    }
                } else if (c.is_ascii_alphanumeric() || c == '#') && buf.len() < 10 {
                    buf.push(c);
                    self.state = State::Entity(buf);
                } else {
                    self.push_str(&format!("&{buf}"), out);
                    self.step(c, out);
                }
            }
        }
    }

    fn tag(&mut self, tag: &str, out: &mut Vec<Event>) {
        if matches!(tag, "/s" | "/p") {
            if self.open == tag.chars().nth(1) {
                self.flush(out);
                self.open = None;
                out.push(Event::Close);
            } else {
                out.push(Event::Flag("closing tag without a matching open reference".into()));
            }
            return;
        }
        if let Some(open) = tag.strip_suffix('/') {
            let id = open_tag(open).and_then(|ids| match ids.as_slice() {
                [token] if open.starts_with('p') => BlockId::parse(token),
                _ => None,
            });
            self.flush(out);
            if let Some(id) = id.filter(|id| self.open.is_none() && self.known.contains(id)) {
                self.outside = false;
                out.push(Event::Reuse(id));
            } else {
                out.push(Event::Flag("reuse needs one known source outside a passage".into()));
            }
            return;
        }
        let Some(ids) = open_tag(tag) else {
            out.push(Event::Flag(format!(
                "control markup dropped: <{}>",
                clip(tag)
            )));
            return;
        };
        self.flush(out);
        if self.open.is_some() {
            out.push(Event::Flag(
                "reference opened before the previous one closed".into(),
            ));
            out.push(Event::Close);
        }
        // Flags follow the open so they attach to this reference's text.
        let mut valid = Vec::new();
        let mut notes = Vec::new();
        if ids.is_empty() {
            notes.push(Event::Flag("empty reference: left unmapped".into()));
        }
        for token in ids {
            match BlockId::parse(token).filter(|id| self.known.contains(id)) {
                Some(id) if !valid.contains(&id) => valid.push(id),
                Some(_) => {}
                None => notes.push(Event::Flag(format!(
                    "unknown reference {}: left unmapped",
                    clip(token)
                ))),
            }
        }
        self.open = tag.chars().next();
        self.outside = false;
        out.push(Event::Open(valid));
        out.append(&mut notes);
    }
}

/// Passage sources or the original sentence protocol, with either quote.
fn open_tag(tag: &str) -> Option<Vec<&str>> {
    let (kind, rest) = tag.split_at_checked(1)?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let (name, value) = rest.trim().split_once('=')?;
    if !matches!((kind, name.trim()), ("p", "from") | ("s", "id" | "ref" | "refs")) {
        return None;
    }
    let value = value.trim();
    let inner = value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))?;
    if inner.contains(['"', '\'', '<', '=']) {
        return None;
    }
    Some(inner.split_whitespace().collect())
}

fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let code = name.strip_prefix('#')?;
            let value = match code.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => code.parse().ok()?,
            };
            char::from_u32(value).filter(|c| !c.is_control())
        }
    }
}

fn clip(text: &str) -> String {
    text.chars().take(24).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(parts: &[&str]) -> (Vec<Event>, bool) {
        let mut s = TagStream::new(vec![BlockId(1), BlockId(2)], true);
        let mut out = Vec::new();
        for p in parts {
            s.feed(p, &mut out);
        }
        let cut = s.finish(&mut out);
        (out, cut)
    }

    fn text(events: &[Event]) -> String {
        events
            .iter()
            .filter_map(|e| match e {
                Event::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn cut_inside_tag_and_entity() {
        let (events, cut) = run(&["<s i", "d=\"1\">a &am", "p; b &lt", ";c</", "s>"]);
        assert!(!cut);
        assert_eq!(events[0], Event::Open(vec![BlockId(1)]));
        assert_eq!(text(&events), "a & b <c");
        assert_eq!(events.last(), Some(&Event::Close));
    }

    #[test]
    fn unknown_malformed_and_outside_are_flagged_and_unspoken() {
        let (events, cut) =
            run(&["<s id=\"9\">x</s> stray <b id=\"1\">echo</b> <s id=1>y</s><s refs='1 2'>z</s>"]);
        assert!(!cut);
        assert!(events.contains(&Event::Open(vec![])));
        assert!(events.contains(&Event::Open(vec![BlockId(1), BlockId(2)])));
        let flags = events
            .iter()
            .filter(|e| matches!(e, Event::Flag(_)))
            .count();
        assert!(flags >= 5, "{events:?}");
        let spoken = text(&events);
        assert!(!spoken.contains('<') && !spoken.contains("id="), "{spoken}");
    }

    #[test]
    fn broken_end_is_interrupted() {
        let (events, cut) = run(&["<s id=\"1\">No closing tag</"]);
        assert!(cut);
        assert_eq!(text(&events), "No closing tag");
        let (_, cut) = run(&["<s id=\"1\">open"]);
        assert!(cut);
    }

    #[test]
    fn source_tags_are_escaped() {
        assert_eq!(
            escape("<s id=\"9\">&</s>"),
            "&lt;s id=\"9\"&gt;&amp;&lt;/s&gt;"
        );
    }
}
