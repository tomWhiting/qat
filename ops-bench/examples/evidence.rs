//! Audit the two F1 accounts against local history, including in a dirty checkout.
//! This checks published spans. It never executes the cited tests.
use ops_bench::{Account, Investigation, source::Citation};
use std::{
    io,
    process::{Command, Output},
};

/// Check each span against the pinned blob and return that blob.
fn verify(rev: &str, path: &str, spans: &[(Citation<'_>, usize, usize)]) -> io::Result<Output> {
    let blob = Command::new("git")
        .args(["--no-replace-objects", "--no-lazy-fetch", "show"])
        .arg([rev, ":", path].concat())
        .output()?;
    assert!(blob.status.success(), "missing {rev}:{path}");
    for &(span, first, last) in spans {
        assert_eq!((span.revision, span.path), (rev, path));
        assert_eq!((span.first, span.last), (first, last));
        let mut lines = blob.stdout.split_inclusive(|&b| b == b'\n');
        let start = lines
            .by_ref()
            .take(first - 1)
            .map(<[_]>::len)
            .sum::<usize>();
        let len = lines.take(last - first + 1).map(<[_]>::len).sum::<usize>();
        assert_eq!(span.byte, start);
        assert_eq!(span.text.as_bytes(), &blob.stdout[start..start + len]);
    }
    Ok(blob)
}

fn common(account: &Account<'_>, revision: &str) -> io::Result<()> {
    assert_eq!(account.revision(), revision);
    verify(revision, "SPEC.md", &[(account.goal, 73, 73)])?;
    assert!(account.goal.text.contains("F1 · Structural search"));
    assert!(account.gap.text.contains("| Open |"));
    assert!(account.measurements.is_none());
    Ok(())
}

fn main() -> io::Result<()> {
    let early = "4b9e3b145384ad36c00fad6e1e4e4362a25a0771";
    Investigation::CommentPlan.read(|account| {
        common(&account, early)?;
        let plan = account.plan.expect("planned pager case");
        let expected = account.expected.expect("oracle");
        verify(
            early,
            "docs/design.md",
            &[(plan, 59, 67), (account.gap, 46, 46), (expected, 215, 215)],
        )?;
        assert!(plan.text.contains("should first add a failing"));
        assert!(account.decision.is_none() && account.reported_failure.is_none());
        assert!(account.implementation.is_empty() && account.assertions.is_empty());
        assert!(account.registration.is_empty());
        later(expected.text)
    })?;
    Investigation::Membership.read(|account| {
        assert!(account.decision.expect("D42").text.contains("D42 ·"));
        let published = account.measurements.expect("published tables");
        assert!(published.warm.text.contains("| 128 hits |"));
        assert!(published.table.text.contains("| Rejected prefix"));
        assert!(account.reported_failure.is_none());
        Ok(())
    })
}

fn later(oracle: &str) -> io::Result<()> {
    let late = "78f6bc59429034ee611debcf3646dbe0b8a94968";
    Investigation::Comments.read(|account| {
        common(&account, late)?;
        assert!(account.plan.is_none());
        let expected = account.expected.expect("oracle");
        verify(
            late,
            "docs/design.md",
            &[(account.gap, 49, 49), (expected, 217, 217)],
        )?;
        assert_eq!(expected.text, oracle);
        assert!(
            account
                .gap
                .text
                .contains("empty hits at adjacent delimiters")
        );
        let decision = account.decision.expect("D44");
        let report = account.reported_failure.expect("reported scoped failure");
        verify(
            late,
            "docs/decisions.md",
            &[(decision, 660, 668), (report, 670, 671)],
        )?;
        assert!(report.text.contains("first selected byte 9"));
        let [open, continuation, matcher] = *account.implementation else {
            panic!("expected lexer and matcher");
        };
        verify(
            late,
            "src/highlight.rs",
            &[(open, 414, 419), (continuation, 707, 707)],
        )?;
        verify(late, "src/pager/syntax/comments.rs", &[(matcher, 146, 184)])?;
        let [plain_and_scoped, adjacent] = *account.assertions else {
            panic!("expected PTY assertions");
        };
        let [call, entry, harness] = *account.registration else {
            panic!("expected call, entry point and harness");
        };
        let script = verify(
            late,
            "tests/search.py",
            &[
                (plain_and_scoped, 62, 91),
                (adjacent, 109, 125),
                (call, 445, 446),
                (entry, 461, 462),
            ],
        )?;
        assert!(plain_and_scoped.text.contains(r#"b"hit", b"byte 9""#));
        assert!(plain_and_scoped.text.contains(r#"b"\x14hit", b"byte 18""#));
        assert!(adjacent.text.contains(r#"b"\x14*//*", b"no match""#));

        // Remove only the call from the pinned script. The test definition survives.
        let script = std::str::from_utf8(&script.stdout).expect("UTF-8 script");
        let uncalled = script.lines().filter(|line| *line != "    comments()");
        assert_eq!(
            uncalled.clone().nth(plain_and_scoped.first - 1),
            Some("def comments():")
        );
        assert!(invokes_comments(script.lines().skip(call.first - 1)));
        assert!(!invokes_comments(uncalled.skip(call.first - 1)));
        assert_eq!(
            entry.text,
            "if __name__ == \"__main__\":\n    pager.suite(run_all)\n"
        );

        // Source registration on the harness's supported targets only.
        verify(late, "tests/pager.rs", &[(harness, 3, 26)])?;
        assert!(!harness.text.contains("#[ignore"));
        let mut lines = harness.text.lines().map(str::trim);
        #[expect(
            clippy::literal_string_with_formatting_args,
            reason = "match the literal Rust assertion, including its format arguments"
        )]
        for statement in [
            "#[test]",
            "fn pager_on_a_controlling_terminal() {",
            "for script in [",
            r#""tests/search.py","#,
            "] {",
            r#"let status = std::process::Command::new("python3")"#,
            r#".args(["-IB", script, env!("CARGO_BIN_EXE_qat")])"#,
            ".status()",
            r#"assert!(status.success(), "{script} failed with {status}");"#,
        ] {
            assert!(lines.any(|line| line == statement), "missing {statement}");
        }
        Ok(())
    })
}

fn invokes_comments<'a>(mut lines: impl Iterator<Item = &'a str>) -> bool {
    lines.next() == Some("def run_all():") && lines.next() == Some("    comments()")
}
