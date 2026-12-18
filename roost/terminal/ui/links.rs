//! A stationary click offers actions on the visible destination. No filesystem
//! probes, subprocesses or transcript scans on pointer motion or while painting.
use super::*;
use std::{path::Path, process::Command};

fn safe(text: &str) -> bool {
    !text
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}

fn web(text: &str) -> bool {
    let Some(host) = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"))
    else {
        return false;
    };
    let host = host.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty()
        && !host.contains('@')
        && !text.contains(char::is_whitespace)
        && !text.contains('\\')
}

pub(crate) fn open_command(text: &str) -> io::Result<Command> {
    if !safe(text) || !(web(text) || Path::new(text).is_absolute()) {
        return Err(io::Error::other("Invalid link"));
    }
    let default = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else {
        "/usr/bin/xdg-open"
    };
    let path = std::env::var_os("ROOST_OPEN").unwrap_or_else(|| default.into());
    if path.is_empty() {
        return Err(io::Error::other("Open disabled by ROOST_OPEN"));
    }
    let mut cmd = Command::new(path);
    cmd.arg(text);
    Ok(cmd)
}

#[expect(
    clippy::disallowed_types,
    reason = "one decoded local file URI within the clicked line"
)]
fn file_uri(text: &str) -> Option<String> {
    let mut bytes = text.as_bytes().iter().copied();
    let mut decoded = Vec::with_capacity(text.len());
    while let Some(b) = bytes.next() {
        decoded.push(if b == b'%' {
            let hi = char::from(bytes.next()?).to_digit(16)?;
            let lo = char::from(bytes.next()?).to_digit(16)?;
            (16 * hi + lo) as u8
        } else {
            b
        });
    }
    String::from_utf8(decoded).ok()
}

#[expect(
    clippy::disallowed_types,
    reason = "one resolved destination for an explicit click"
)]
fn resolve(text: &str, project: &Path) -> Option<String> {
    if text.is_empty() || text.len() > 4096 || !safe(text) {
        return None;
    }
    if web(text) {
        return Some(text.into());
    }
    if let Some(raw) = text.strip_prefix("file://") {
        if !raw.starts_with('/') {
            return None;
        }
        let path = file_uri(raw)?;
        return (path.starts_with('/') && !path.starts_with("//") && safe(&path)).then_some(path);
    }
    if text.starts_with(['-', '~'])
        || text.starts_with("//")
        || text.contains('\\')
        || text.split('/').next()?.contains(':')
    {
        return None;
    }
    let path = Path::new(text);
    if !text.contains('/')
        && !path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| {
                ext.starts_with(char::is_alphabetic) && ext.chars().all(char::is_alphanumeric)
            })
    {
        return None;
    }
    let path = project.join(path);
    if !path.is_absolute() || !safe(path.to_str()?) {
        return None;
    }
    path.into_os_string().into_string().ok()
}

fn markdown_target(text: &str) -> Option<&str> {
    let mut depth = 0;
    for (i, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(text[..i].trim().trim_matches(['<', '>'])),
            ')' => depth -= 1,
            _ => (),
        }
    }
    None
}

// Quoted spans, inline code and Markdown destinations preserve spaces. QAT
// displays Markdown destinations in angle brackets. Bare prose can end in
// punctuation, including a closing parenthesis outside a URL.
fn token(line: &str, at: usize) -> Option<&str> {
    let head = line.get(..at)?;
    let tail = line.get(at..)?;
    if let Some((_, label)) = head.rsplit_once('[')
        && !label.contains(']')
        && let Some((rest, path)) = tail.split_once("](")
        && !rest.contains(['[', ']'])
    {
        return markdown_target(path);
    }
    if let Some((_, left)) = head.rsplit_once("](")
        && let Some(path) = markdown_target(&line[at - left.len()..])
        && left.len() < path.len()
    {
        return Some(path);
    }
    for (open, close) in [("<", '>'), ("`", '`'), ("\"", '"'), ("'", '\'')] {
        if let Some((_, left)) = head.rsplit_once(open)
            && !left.contains(close)
            && let Some((right, _)) = tail.split_once(close)
        {
            return line.get(at - left.len()..at + right.len());
        }
    }
    let boundary = |c: char| c.is_whitespace() || matches!(c, '<' | '>' | '`' | '"' | '\'');
    let start = at - head.rsplit(boundary).next()?.len();
    let end = at + tail.split(boundary).next()?.len();
    let raw = &line[start..end];
    let left = raw.trim_start_matches(['(', '[', '{']);
    let mut text = left.trim_end_matches(['.', ',', ';', ':', '!', '?', '}', ']']);
    if text.ends_with(')') && text.matches(')').count() > text.matches('(').count() {
        text = text.strip_suffix(')')?;
    }
    let first = start + raw.len() - left.len();
    (first..first + text.len()).contains(&at).then_some(text)
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "remove trusted styles on the clicked line only"
)]
fn destination(msg: &Message, at: usize, project: &Path) -> Option<String> {
    let data = std::str::from_utf8(selection::bytes(msg)).ok()?;
    let left = data.get(..at)?.rsplit('\n').next()?;
    let right = data.get(at..)?.split('\n').next()?;
    if msg.styled.is_empty() {
        return resolve(
            token(&data[at - left.len()..at + right.len()], left.len())?,
            project,
        );
    }
    let mut line = String::new();
    let strip = |line: &mut String, part: &str| {
        let mut parts = part.split('\x1b');
        line.push_str(parts.next()?);
        for span in parts {
            line.push_str(span.split_once('m')?.1);
        }
        Some(())
    };
    strip(&mut line, left)?;
    let offset = line.len();
    strip(&mut line, right)?;
    // The Markdown renderer replaces inline code delimiters and link labels
    // with styled spans. Recover the visible range, never an unseen URL.
    if let Some((_, style)) = left.rsplit_once('\x1b')
        && let Some((_, before)) = style.split_once('m')
    {
        let end = offset + right.split('\x1b').next()?.len();
        let span = &line[offset - before.len()..end];
        if !span.is_empty() && span.len() <= 4096 {
            if let Some(rest) = line[end..].strip_prefix(" <")
                && let Some((target, _)) = rest.split_once('>')
                && msg.body.contains(&format!("[{span}]("))
            {
                return resolve(target, project);
            }
            if span.contains(' ') && msg.body.contains(&format!("`{span}`")) {
                return resolve(span, project);
            }
        }
    }
    resolve(token(&line, offset)?, project)
}

impl View {
    pub(in crate::ui) fn click_link(&mut self, row: usize, col: usize) -> bool {
        let Some((id, hit)) = self.selection.click(row, col) else {
            return false;
        };
        // A streaming reply may have shifted since the press.
        if selection::transcript(&self.messages, &self.targets, row, col) != Some(hit) {
            return false;
        }
        let project = if self.project.is_empty() {
            &self.endpoint.cwd
        } else {
            Path::new(&self.project)
        };
        let Some(target) = destination(&self.messages[&id], hit.start, project) else {
            return false;
        };
        let mut panel = Palette::empty();
        let copy = if web(&target) {
            "Copy URL"
        } else {
            "Copy path"
        };
        panel.add(copy.into(), "", "clipboard", Link(false));
        panel.add("Open in default app".into(), "", "system", Link(true));
        panel.link = Some(target);
        panel.filter();
        self.palette = Some(panel);
        self.selection = Default::default();
        true
    }
}

impl Palette {
    pub(super) fn follow_link(&self, v: &mut View, open: bool) {
        if let Some(target) = &self.link {
            v.start_job(if open { Task::Open } else { Task::Copy }, target);
        }
    }
}

#[cfg(test)]
#[expect(clippy::disallowed_types, reason = "bounded per-test render fixtures")]
mod tests {
    use super::*;

    fn clicked(body: &str, needle: &str, rich: bool) -> Option<String> {
        let mut msg = Message {
            observed: 0,
            kind: "agent".into(),
            turn: String::new(),
            key: String::new(),
            body: body.into(),
            cols: 0,
            height: 0,
            styled: Vec::new(),
            folded: false,
        };
        msg.prepare(44, rich);
        let data = std::str::from_utf8(selection::bytes(&msg)).unwrap();
        let at = data.find(needle).unwrap();
        destination(&msg, at, Path::new("/origin"))
    }

    #[test]
    fn plain_and_styled_links_under_pointer() {
        for rich in [false, true] {
            for (body, needle, target) in [
                (
                    "See [report](out/my data.html).",
                    "data",
                    "/origin/out/my data.html",
                ),
                (
                    "See [report](out/my data.html).",
                    "report",
                    "/origin/out/my data.html",
                ),
                (
                    "Also `a folder/diagram.svg`.",
                    "diagram",
                    "/origin/a folder/diagram.svg",
                ),
                ("See \"chart μ.svg\".", "μ", "/origin/chart μ.svg"),
                ("(out/page.html), file.svg.", "file", "/origin/file.svg"),
                (
                    "(out/page.html), file.svg.",
                    "page",
                    "/origin/out/page.html",
                ),
                (
                    "A (https://example.test/a(b)?x=1&y=2).",
                    "example",
                    "https://example.test/a(b)?x=1&y=2",
                ),
                (
                    "Look at file:///project/a%20b.svg.",
                    "project",
                    "/project/a b.svg",
                ),
            ] {
                assert_eq!(
                    clicked(body, needle, rich).as_deref(),
                    Some(target),
                    "{body}, rich={rich}"
                );
            }
            assert_eq!(clicked("file.svg, right?", ",", rich), None);
            assert_eq!(clicked("file.svg, right?", "right", rich), None);
        }
    }

    #[test]
    fn rejects_active_schemes_controls_and_arguments() {
        for text in [
            "javascript:run()",
            "data:text/html,x",
            "file://remote/doc.html",
            "file://%2fshare/doc.html",
            "https://legit.test@elsewhere",
            "-aCalculator.app",
            "file:///a%00.svg",
            "file:///a%1b.svg",
            "//host/x",
            "https://",
            "file:///a%ff",
            "a\u{202e}b.svg",
            "logs/a\n.svg",
            "1.2",
            "hello",
        ] {
            assert_eq!(resolve(text, Path::new("/origin")), None, "{text}");
        }
        for bad in [
            "-a",
            "file://remote/log",
            "javascript:x",
            "relative.svg",
            "/a\x1b",
        ] {
            assert!(open_command(bad).is_err());
        }
    }
}
