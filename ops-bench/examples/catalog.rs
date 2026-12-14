//! Emit only curated public evidence. The service never needs Git or the review database.
//! A missing account leaves no end marker, so a truncated export cannot be served.
use ops_bench::{Account, Investigation, source::Citation};
use std::io::{self, Write};

fn account(out: &mut impl Write, name: &str, a: Account<'_>) -> io::Result<()> {
    writeln!(out, "case {name} {}", a.revision())?;
    let mut emit = |role: &str, c: Citation<'_>| {
        writeln!(
            out,
            "{role} {} {} {} {} {}",
            c.path,
            c.first,
            c.last,
            c.byte,
            c.text.len()
        )?;
        writeln!(out, "{}", c.text)
    };
    emit("goal", a.goal)?;
    emit("gap", a.gap)?;
    for (role, span) in [
        ("decision", a.decision),
        ("plan", a.plan),
        ("expected", a.expected),
        ("reported-failure", a.reported_failure),
    ] {
        if let Some(c) = span {
            emit(role, c)?;
        }
    }
    for (role, spans) in [
        ("implementation", a.implementation),
        ("assertion", a.assertions),
        ("registration", a.registration),
    ] {
        for &c in spans {
            emit(role, c)?;
        }
    }
    if let Some(m) = a.measurements {
        emit("compiler", m.compiler)?;
        emit("terminal", m.terminal)?;
        emit("reported-checks", m.checks)?;
        emit("checkpoint", m.checkpoint)?;
        emit("warm", m.warm)?;
        emit("table", m.table)?;
    }
    writeln!(out, "end")
}

fn main() -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(out, "ops-bench 1")?;
    for (name, view) in [
        ("membership", Investigation::Membership),
        ("comment-plan", Investigation::CommentPlan),
        ("comments", Investigation::Comments),
    ] {
        view.read(|a| account(&mut out, name, a))?;
    }
    writeln!(out, "complete")?;
    out.flush()
}
