//! What one open call shows under its row: sections in the order the
//! record holds them, then the result within the display budget.
use super::*;
use message::{Limited, code, render};
use roost_markup::lang::{self, Lang};

/// Provider text is shown, never obeyed. The host already replaces control
/// characters. An older host may not, so do it again where styles are built.
#[expect(
    clippy::disallowed_types,
    reason = "append to the bounded display copy"
)]
pub(super) fn put(out: &mut impl Write, text: &str) -> io::Result<()> {
    if !text
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return out.write_all(text.as_bytes());
    }
    let clean: String = text
        .chars()
        .map(|c| {
            if c.is_control() && c != '\n' && c != '\t' {
                '�'
            } else {
                c
            }
        })
        .collect();
    out.write_all(clean.as_bytes())
}

/// Copy formatted lines under a margin. Each line ends its own styles.
fn margin(out: &mut impl Write, first: &str, rest: &str, text: &[u8]) -> io::Result<()> {
    for (n, line) in text.split_inclusive(|&b| b == b'\n').enumerate() {
        out.write_all(if n == 0 { first } else { rest }.as_bytes())?;
        out.write_all(line)?;
    }
    if !text.ends_with(b"\n") && !text.is_empty() {
        out.write_all(b"\n")?;
    }
    Ok(())
}

/// A patch with its signs coloured and, where the file's language is known,
/// the code beside them highlighted. Each side keeps its own lexer state, so
/// a removed line cannot disturb the highlighting of what replaced it.
#[expect(
    clippy::disallowed_types,
    reason = "one highlighted line at a time within the formatting budget"
)]
fn patch(text: &str, language: Option<&'static Lang>, out: &mut impl Write) -> io::Result<()> {
    use roost_markup::{highlight::Highlighter, out::Out, style::Depth};
    const RED: &str = "\x1b[0;38;5;203m";
    let fresh = || language.map(|l| (Highlighter::new(l), Highlighter::new(l)));
    let mut sides = fresh();
    let mut scratch = Vec::new();
    for line in text.split('\n') {
        let (sign, style) = match line.as_bytes().first() {
            Some(b'@') if line.starts_with("@@") => {
                sides = fresh();
                writeln!(out, "{BLUE}{line}{RESET}")?;
                continue;
            }
            Some(b'+') => ('+', TEAL),
            Some(b'-') => ('-', RED),
            Some(b' ') => (' ', RESET),
            _ => {
                writeln!(out, "{DIM}{line}{RESET}")?;
                continue;
            }
        };
        let code = &line[1..];
        let Some((old, new)) = sides.as_mut() else {
            writeln!(out, "{style}{line}{RESET}")?;
            continue;
        };
        scratch.clear();
        {
            let mut shown = Out::terminal(&mut scratch, Depth::Ansi256);
            let mut hidden = Out::new(io::sink(), Depth::None);
            match sign {
                '-' => old.line(code.as_bytes(), &mut shown)?,
                '+' => new.line(code.as_bytes(), &mut shown)?,
                _ => {
                    old.line(code.as_bytes(), &mut hidden)?;
                    new.line(code.as_bytes(), &mut shown)?;
                }
            }
            shown.reset()?;
            shown.flush()?;
        }
        write!(out, "{style}{sign}{RESET}")?;
        out.write_all(&scratch)?;
        writeln!(out, "{RESET}")?;
    }
    Ok(())
}

/// How much of a result an open call shows. The record keeps the rest, and
/// details and copy give all of it.
const HEAD: (usize, usize) = (40, 4096);
const TAIL: (usize, usize) = (20, 2048);

/// The start of `text`, and when it runs past the display budget the
/// number of lines left out and the end.
fn excerpt(text: &str) -> (&str, Option<(usize, &str)>) {
    let whole = text.len() <= HEAD.1 + TAIL.1 && text.split('\n').nth(HEAD.0 + TAIL.0).is_none();
    if whole {
        return (text, None);
    }
    let mut head = text
        .match_indices('\n')
        .nth(HEAD.0 - 1)
        .map_or(text.len(), |(at, _)| at)
        .min(HEAD.1);
    head = text.floor_char_boundary(head);
    let rest = &text[head..];
    let mut tail = rest
        .rmatch_indices('\n')
        .nth(TAIL.0 - 1)
        .map_or(0, |(at, _)| at + 1)
        .max(rest.len().saturating_sub(TAIL.1));
    tail = rest.ceil_char_boundary(tail);
    // The break that ends the last line shown is not a line left out.
    let between = &rest[..tail];
    let hidden = between.matches('\n').count() - usize::from(between.starts_with('\n'));
    let hidden = hidden.max(1);
    (&text[..head], Some((hidden, &rest[tail..])))
}

/// A result within the display budget. What a command or a file printed,
/// named values and JSON are shown as they came. Anything else is prose.
#[expect(
    clippy::disallowed_types,
    reason = "append to the bounded display copy"
)]
fn result(
    out: &mut Vec<u8>,
    text: &str,
    cols: usize,
    rich: bool,
    verbatim: bool,
) -> io::Result<()> {
    let prose = rich
        && !verbatim
        && !text.contains('\x1b')
        && !(text.trim_start().starts_with(['{', '['])
            && lodestone_json::Value::parse(text.as_bytes()).is_ok());
    let show = |out: &mut Vec<u8>, text: &str| {
        let from = out.len();
        let limit = from + 8 * text.len() + 2048;
        if prose && render(text, cols, Limited(&mut *out, limit)).is_ok() {
            return Ok(());
        }
        out.truncate(from);
        put(out, text)
    };
    let (head, more) = excerpt(text);
    show(out, head)?;
    if let Some((hidden, tail)) = more {
        let (dim, reset) = if rich { (DIM, RESET) } else { ("", "") };
        if out.last().is_some_and(|b| *b != b'\n') {
            out.push(b'\n');
        }
        writeln!(
            out,
            "{dim}… {hidden} more lines · open details for all{reset}"
        )?;
        show(out, tail)?;
    }
    Ok(())
}

/// Everything one open call shows: what it ran on, what came back and how
/// it ended. Sections kept for inspection stay out of the transcript.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one formatted section at a time within the formatting budget"
)]
pub(super) fn details(
    out: &mut impl Write,
    body: &str,
    pad: &str,
    cols: usize,
    rich: bool,
) -> io::Result<()> {
    let cols = cols.saturating_sub(pad.len()).max(8);
    let mut scratch = Vec::new();
    let Some(record) = Record::parse(body) else {
        // Text from an adapter that describes calls in its own words.
        let rest = body.split_once('\n').map_or("", |(_, rest)| rest);
        result(&mut scratch, rest, cols, rich, false)?;
        return margin(out, pad, pad, &scratch);
    };
    let mut language = None;
    let mut verbatim = record.get("result") == Some("fields");
    for (part, text) in record.parts() {
        scratch.clear();
        let plain = !rich || text.contains('\x1b');
        match part {
            _ if part.starts_with("raw") => continue,
            "command" => {
                verbatim = true;
                if plain
                    || code(
                        text,
                        &lang::SHELL,
                        Limited(&mut scratch, 8 * text.len() + 2048),
                    )
                    .is_err()
                {
                    scratch.clear();
                    put(&mut scratch, text)?;
                }
                let prompt = if rich {
                    format!("{pad}{DIM}${RESET} ")
                } else {
                    format!("{pad}$ ")
                };
                margin(out, &prompt, &format!("{pad}  "), &scratch)?;
                continue;
            }
            "path" => {
                verbatim = true;
                language = lang::by_path(Some(std::path::Path::new(text.trim())))
                    .filter(|l| l.kind == lang::Kind::Code);
                if rich {
                    scratch.extend_from_slice(BLUE.as_bytes());
                }
                put(&mut scratch, text)?;
                if rich {
                    scratch.extend_from_slice(RESET.as_bytes());
                }
            }
            "diff" if !plain => {
                if patch(
                    text,
                    language,
                    &mut Limited(&mut scratch, 12 * text.len() + 2048),
                )
                .is_err()
                {
                    scratch.clear();
                    put(&mut scratch, text)?;
                }
            }
            "fields" if !plain => {
                for line in text.split('\n') {
                    scratch.extend_from_slice(DIM.as_bytes());
                    put(&mut scratch, line)?;
                    scratch.extend_from_slice(RESET.as_bytes());
                    scratch.push(b'\n');
                }
            }
            "output" => result(&mut scratch, text, cols, rich, verbatim)?,
            _ => put(&mut scratch, text)?,
        }
        margin(out, pad, pad, &scratch)?;
    }
    let mut note = String::new();
    if let Some((word, _)) = state(&record) {
        note.push_str(word);
    }
    if let Some(code) = record.get("exit").filter(|c| *c != "0") {
        note.push_str(if note.is_empty() {
            "exit "
        } else {
            " · exit "
        });
        note.push_str(code);
    }
    if record.get("unpaired").is_some() {
        note.push_str(if note.is_empty() { "" } else { " · " });
        note.push_str("result without a recorded call");
    }
    for (_, what) in record.facts().filter(|(key, _)| *key == "clipped") {
        note.push_str(if note.is_empty() { "" } else { " · " });
        note.push_str(what);
        note.push_str(" shortened");
    }
    if !note.is_empty() {
        let style = if rich { DIM } else { "" };
        let reset = if rich { RESET } else { "" };
        writeln!(out, "{pad}{style}{note}{reset}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_excerpt_keeps_both_ends_and_counts_what_lies_between() {
        assert_eq!(excerpt("short\ntext"), ("short\ntext", None));
        let lines: String = (1..=100).map(|n| format!("{n}\n")).collect();
        let (head, more) = excerpt(&lines);
        let (hidden, tail) = more.unwrap();
        assert!(head.starts_with("1\n2\n") && head.ends_with("\n40"));
        assert_eq!(
            (hidden, tail.lines().next(), tail.lines().last()),
            (41, Some("82"), Some("100"))
        );
        // One very long line is bounded by size, on character boundaries.
        let wide = "é".repeat(20_000);
        let (head, more) = excerpt(&wide);
        let (hidden, tail) = more.unwrap();
        assert!(head.len() <= HEAD.1 && tail.len() <= TAIL.1 + 2 && hidden == 1);
    }
}
