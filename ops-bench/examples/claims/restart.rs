//! A two-record restart witness. Only the test caller holds the private
//! receipt between processes. It contains plaintext and grants no access.
use super::super::{EARLIER, ROW, cells};
use super::{Attempt, Cell, Cut, Document, Metric, NOTES, RUNS, Reader, Review, Saved, rebuild};
use std::io::{self, IsTerminal, Read, Write};

const MAX: usize = 1024;

// A fixed layout for these fixtures only. Labels are pinned, and supplied
// text cannot contain separators. Neither access nor public flags travel.
fn cell(out: &mut impl Write, (rev, path, row, column, metric): Cell<'_>) -> io::Result<()> {
    let unit = match metric {
        Metric::ElapsedMs => "elapsed-ms",
        Metric::CpuMs => "cpu-ms",
    };
    writeln!(out, "{rev}\t{path}\t{row}\t{column}\t{unit}")
}

fn receipt(out: &mut impl Write, saved: Saved<'_>) -> io::Result<()> {
    let [runs, notes] = saved.origins;
    writeln!(out, "B3/1")?;
    cell(out, saved.cited.cell)?;
    writeln!(out, "{runs}\t{}", saved.runs.len())?;
    for &(at, run) in saved.runs {
        write!(
            out,
            "{at}\t{}\t{}\t{}\t",
            run.revision, run.id, run.succeeded
        )?;
        if let Some(id) = run.retry_of {
            write!(out, "{id}")?;
        }
        writeln!(out)?;
    }
    writeln!(out, "{notes}\t{}", saved.notes.len())?;
    for &(at, review) in saved.notes {
        write!(out, "{at}\t")?;
        cell(out, review.cell)?;
        writeln!(out, "{}\t{}", review.text.len(), review.text)?;
    }
    Ok(())
}

fn command() -> io::Result<Mode> {
    let mut args = std::env::args_os().skip(1);
    let invalid = io::ErrorKind::InvalidData;
    if args.next().is_none_or(|arg| arg != "history") {
        return Err(invalid.into());
    }
    let action = args.next().ok_or(invalid)?;
    if action == "save" && args.len() == 0 {
        return Ok(Mode::Save);
    }
    let access = match args.next().as_deref().and_then(std::ffi::OsStr::to_str) {
        Some("granted") => true,
        Some("revoked") => false,
        _ => return Err(invalid.into()),
    };
    if args.next().is_some() || (action != "open" && action != "open-v2") {
        return Err(invalid.into());
    }
    Ok(Mode::Open {
        access,
        appended: action == "open-v2",
    })
}

enum Mode {
    Save,
    Open { access: bool, appended: bool },
}

fn field(bytes: Option<&[u8]>) -> io::Result<&str> {
    let invalid = io::ErrorKind::InvalidData;
    let text = str::from_utf8(bytes.ok_or(invalid)?).map_err(|_| invalid)?;
    if !(1..=120).contains(&text.len()) || text.chars().any(char::is_control) {
        return Err(invalid.into());
    }
    Ok(text)
}

/// Supply the current history separately from the receipt on every open.
/// The two attempts are independent so the first can change under an equal tail.
pub fn run() -> io::Result<()> {
    let mode = command()?;
    let appended = matches!(mode, Mode::Open { appended: true, .. });
    let invalid = io::ErrorKind::InvalidData;
    let mut buf = [0; MAX + 1];
    let mut free = buf.as_mut_slice();
    io::copy(&mut io::stdin().lock().take(MAX as u64 + 1), &mut free)?;
    let remaining = free.len();
    if remaining == 0 {
        return Err(invalid.into());
    }
    let fields = if appended { 5 } else { 3 };
    let mut input = buf[..buf.len() - remaining].splitn(fields, |&byte| byte == b'\n');
    let [id @ b'1'..=b'7'] = input.next().ok_or(invalid)? else {
        return Err(invalid.into());
    };
    let text = field(input.next())?;
    let (tail, later) = if appended {
        (field(input.next())?, Some(field(input.next())?))
    } else {
        ("public tail", None)
    };
    let supplied = input.next().ok_or(invalid)?;

    let path = "docs/research/membership.md";
    let doc = Document::at(EARLIER, path)?;
    let header = cells(doc.cite(52, 52, "Paired")?.text);
    let row = cells(doc.cite(ROW, ROW, "128 flat objects per line")?.text);
    let cited = Cut {
        cell: (EARLIER, path, ROW, header[2], Metric::ElapsedMs),
        published: Metric::ElapsedMs.read(row[2]),
        has_d43: false,
    };
    let run = |id, succeeded| Attempt {
        revision: EARLIER,
        id,
        retry_of: None,
        succeeded,
    };
    let review = |public, text| Review {
        cell: cited.cell,
        public,
        text,
    };
    let runs = [(0, run(id - b'0', false)), (1, run(8, true))];
    let prefix = [(0, review(false, text)), (1, review(true, tail))];
    let saved = Saved {
        origins: [RUNS, NOTES],
        runs: &runs,
        notes: &prefix,
        cited,
    };

    // Compare exact bytes before opening the reader. Never reconstruct
    // missing source records or permissions from the receipt.
    let mut bytes = [0; MAX];
    let mut free = bytes.as_mut_slice();
    receipt(&mut free, saved)?;
    let remaining = free.len();
    let captured = &bytes[..MAX - remaining];
    let mut out = io::stdout().lock();
    let access = match mode {
        Mode::Save if supplied.is_empty() && !out.is_terminal() => return out.write_all(captured),
        Mode::Open { access, .. } if captured == supplied => access,
        _ => return Err(invalid.into()),
    };
    // Only the reader sees the full source. The independent rebuild stays
    // on the captured prefix, even when the first review is hidden today.
    let extended = later.map(|value| [prefix[0], prefix[1], (2, review(true, value))]);
    let notes = extended.as_ref().map_or(&prefix[..], |all| &all[..]);
    let view = Reader::default()
        .open((RUNS, &runs), (NOTES, notes), saved, access)
        .map_err(|_| invalid)?;
    if view != rebuild(&runs, &prefix, cited, access) {
        return Err(invalid.into());
    }
    writeln!(out, "attempts {}\nreviews {}", view.counts.0, view.counts.1)?;
    for attempt in view.attempts.into_iter().flatten() {
        let status = if attempt.succeeded {
            "succeeded"
        } else {
            "failed"
        };
        writeln!(out, "link attempt {} {status}", attempt.id)?;
    }
    for note in view.reviews.into_iter().flatten() {
        writeln!(out, "link review {}", note.text)?;
    }
    Ok(())
}
