//! One page contract for the terminal, GUI and line-oriented listing.
use super::*;

#[derive(Clone, Copy)]
pub struct Query<'a> {
    pub all: bool,
    pub cursor: &'a str,
    pub text: &'a str,
}

impl<'a> Query<'a> {
    pub fn parse(raw: &'a str, detailed: bool) -> Result<Self, &'static str> {
        let (all, cursor, text) = if detailed {
            let mut parts = raw.splitn(3, '\t');
            let all = match parts.next() {
                Some("here") => false,
                Some("all") => true,
                _ => return Err("expected here or all"),
            };
            (all, parts.next().unwrap_or(""), parts.next().unwrap_or(""))
        } else {
            (false, "", raw)
        };
        if cursor.len() > 4096 || cursor.chars().any(char::is_control) {
            return Err("invalid saved thread cursor");
        }
        if text.len() > 4096 || text.chars().any(char::is_control) {
            return Err("enter a single search line up to 4096 bytes");
        }
        Ok(Self { all, cursor, text })
    }

    #[expect(
        clippy::disallowed_types,
        reason = "one session page or at most 30 ID and title pairs"
    )]
    pub fn present(self, page: String, provider: &str, detailed: bool) -> Result<String, String> {
        let data = harness_wire::object(&page)?;
        let next = data.text("next");
        if data.text("provider") != provider
            || data.text("query") != self.text
            || data.get("all").map(|v| v.raw()) != Some(if self.all { b"true" } else { b"false" })
            || next.len() > 4096
            || next.chars().any(char::is_control)
            || (!next.is_empty() && next == self.cursor)
        {
            return Err("session page does not match request".into());
        }
        let rows = data
            .get("rows")
            .filter(|v| v.raw()[0] == b'[')
            .ok_or("missing session rows")?;
        let mut out = String::from("THREAD                                TITLE");
        for (i, row) in rows.children().enumerate() {
            let row = harness_wire::object(harness_wire::token(row.value))?;
            let id = row.text("id");
            if i >= 30
                || id.is_empty()
                || id.len() > 128
                || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                return Err("invalid saved session or too many rows".into());
            }
            if !detailed {
                let mut name = row.text("name");
                if name.is_empty() {
                    name = row.text("preview");
                }
                let _ = write!(out, "\n{id:<36}  {}", wire::label(&name));
            }
        }
        Ok(if detailed { page } else { out })
    }
}
