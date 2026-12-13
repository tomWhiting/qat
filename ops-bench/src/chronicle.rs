//! D41 at two revisions. Navigation changes one axis at a time.
//! Each HTML document receives only its selected tree's evidence.
use crate::chart::{self, View};
use crate::page::{Hundredths, excerpt};
use crate::source::{Citation, Document};
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

const EARLY: &str = "d25c744780d0a67554465450e1157b628b103216";
const LATE: &str = "d961d9c427236c66fa5205e6e59e38431658ff73";
const FOLLOW: &str = "[Follow-up D42](#2026-12-13--d42--paired-selection-for-membership)";

struct Cut {
    ledger: Document,
    compiler: Document,
    membership: Option<Document>,
}

impl Cut {
    fn load(revision: &'static str) -> io::Result<Self> {
        let ledger = Document::at(revision, "docs/decisions.md")?;
        // The original paragraph ends on line 624 in both trees. The edge
        // belongs to the surrounding section, outside that reusable text.
        let linked = ledger
            .lines()
            .skip(624)
            .take_while(|line| !line.starts_with("## "))
            .any(|line| line == FOLLOW);
        if linked != (revision == LATE) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unexpected D41 follow-up",
            ));
        }
        Ok(Self {
            ledger,
            compiler: Document::at(revision, "docs/research/compiler.md")?,
            membership: linked
                .then(|| Document::at(revision, "docs/research/membership.md"))
                .transpose()?,
        })
    }

    fn account(&self) -> io::Result<Account<'_>> {
        let later = self.ledger.revision() == LATE;
        let follow = if let Some(doc) = &self.membership {
            let rows = chart::parse(doc.cite(52, 61, "| Rejected prefix")?.text)?;
            Some(Follow {
                r52: doc.cite(3, 66, "## Experiment R52")?,
                d42: self
                    .ledger
                    .cite(629, 640, "D42 · Paired selection for membership")?,
                elapsed: View::Elapsed.pair(rows[1]),
                probes: View::Portable.pair(rows[1]),
                nested: View::Probe.pair(rows[2]),
            })
        } else {
            None
        };
        let offset = if later { 5 } else { 0 };
        Ok(Account {
            d41: self.ledger.cite(
                615,
                if later { 627 } else { 624 },
                "D41 · Specialisation follows demand",
            )?,
            r51: self
                .compiler
                .cite(253 + offset, 297 + offset, "Warm µs per record")?,
            follow,
        })
    }
}

struct Account<'a> {
    d41: Citation<'a>,
    r51: Citation<'a>,
    follow: Option<Follow<'a>>,
}

struct Follow<'a> {
    d42: Citation<'a>,
    r52: Citation<'a>,
    elapsed: [u32; 2],
    probes: [u32; 2],
    nested: [u32; 2],
}

#[derive(Clone, Copy)]
enum Perspective {
    Reader,
    Compiler,
}

impl Perspective {
    const fn file(self, later: bool) -> &'static str {
        match (self, later) {
            (Self::Reader, true) => "index.html",
            (Self::Compiler, true) => "compiler.html",
            (Self::Reader, false) => "reader-early.html",
            (Self::Compiler, false) => "compiler-early.html",
        }
    }
}

fn terminal(out: &mut impl Write, view: Perspective, next: &Follow<'_>) -> io::Result<()> {
    write!(
        out,
        r#"<article id="r52"><div class="eyebrow">R52 · Filtering + compiler research</div>"#
    )?;
    match view {
        Perspective::Reader => {
            let [base, paired] = next.elapsed.map(Hundredths);
            write!(
                out,
                r"<h2>One walk through the record</h2>
            <p>On 128 flat objects per line the paired walk cut the median from
            <strong>{base} to {paired} ms</strong>, from Enter to a settled page.</p>"
            )?;
        }
        Perspective::Compiler => {
            let [rust, arm] = next.probes.map(Hundredths);
            write!(
                out,
                r"<h2>The probes converge at the terminal</h2>
            <p>On 128 flat objects per line, shared static ARM64 took
            <strong>{arm} ms</strong> against <strong>{rust} ms</strong> for
            the Rust probe. The sample ranges overlap.</p>"
            )?;
        }
    }
    let [paired, arm] = next.nested.map(Hundredths);
    write!(
        out,
        r##"<p>On nested input the static probe raised the paired median from
    <strong class="loss">{paired} to {arm} ms</strong>. <a href="#terminal-56">Inspect the loss ↓</a></p></article>
    <article id="d42" class="decision"><div class="eyebrow">D42 · Follow-up</div>
    <h2>Keep the portable paired walk</h2>
    <p>Reopen on a mixed caller win including cancellation and the cost of refusal.
    <a href="#decision-639">Read the condition ↓</a></p>
    <p class="meta">The experiment and decision appear in the same commit. Their order of deliberation is unknown.</p>
    </article>"##
    )
}

impl Account<'_> {
    fn write(&self, dir: &Path, view: Perspective) -> io::Result<()> {
        let later = self.d41.revision == LATE;
        let file = view.file(later);
        let other = match view {
            Perspective::Compiler => Perspective::Reader,
            Perspective::Reader => Perspective::Compiler,
        }
        .file(later);
        let rewind = view.file(!later);
        let action = if later { "Earlier" } else { "Later" };
        let (name, switch, question, summary) = match view {
            Perspective::Reader => (
                "Reader",
                "Compiler",
                "Will filtering feel faster?",
                "A reader can stop at the first truthy result. R51 included validation in that comparison but left out terminal I/O. The caller still needed a trial.",
            ),
            Perspective::Compiler => (
                "Compiler",
                "Reader",
                "Does installation pay?",
                "Static ARM64 nearly matched installed code for 128 warm hits. At 512 records tiering lost to flat Rust once installation and release were counted.",
            ),
        };
        let mut out = BufWriter::new(File::create_new(dir.join(file))?);
        let rev = self.d41.revision;
        write!(
            out,
            include_str!("chronicle.html"),
            css = include_str!("style.css"),
            name = name,
            switch = switch,
            other = other,
            action = action,
            rewind = rewind,
            short = &rev[..7],
            rev = rev,
            question = question,
            summary = summary
        )?;
        if let Some(next) = &self.follow {
            write!(
                out,
                r##"<a id="follow" href="#d42">Follow-up D42 ↓</a></article>"##
            )?;
            terminal(&mut out, view, next)?;
        } else {
            write!(
                out,
                "<p class=\"meta\">The terminal question remains open at this revision.</p></article>"
            )?;
        }
        write!(
            out,
            r#"</div><section id="evidence"><h2>Source at {}</h2>"#,
            &rev[..7]
        )?;
        excerpt(
            &mut out,
            ("original", "D41", "Specialisation follows demand", self.d41),
        )?;
        excerpt(
            &mut out,
            (
                "kernel",
                "R51",
                "Installation, traversal and early exit",
                self.r51,
            ),
        )?;
        if let Some(next) = &self.follow {
            excerpt(
                &mut out,
                ("terminal", "R52", "Terminal comparison", next.r52),
            )?;
            excerpt(
                &mut out,
                (
                    "decision",
                    "D42",
                    "Paired selection for membership",
                    next.d42,
                ),
            )?;
        }
        writeln!(
            out,
            r##"</section><footer>qat · {rev}<a href="#top">Back to top ↑</a></footer></main></body></html>"##
        )?;
        out.flush()
    }
}

pub fn generate(dir: &Path) -> io::Result<()> {
    let early = Cut::load(EARLY)?;
    let late = Cut::load(LATE)?;
    let accounts = [early.account()?, late.account()?];
    fs::create_dir(dir)?;
    for account in accounts {
        account.write(dir, Perspective::Reader)?;
        account.write(dir, Perspective::Compiler)?;
    }
    Ok(())
}
