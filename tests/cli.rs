//! Public process contract for redirected output.

use std::io::{self, Write};
use std::process::{Command, Output, Stdio};

fn command(args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_qat"));
    cmd.env("COLORTERM", "truecolor")
        .env("COLUMNS", "16")
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"));
    cmd
}

fn run(args: &[&str], input: &[u8]) -> Output {
    let mut child = command(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start reader");
    let mut stdin = child.stdin.take().expect("piped stdin");
    std::thread::scope(|scope| {
        // Drain both outputs while writing. The input may exceed pipe capacity.
        scope.spawn(move || stdin.write_all(input).expect("supply input"));
        child.wait_with_output().expect("collect output")
    })
}

#[test]
fn redirected_stdin_preserves_all_bytes_without_a_final_newline() {
    let bytes: Vec<u8> = (0..=255).cycle().take(129 * 256).collect();
    for args in [&[][..], &["--plain", "--color=always"]] {
        let output = run(args, &bytes);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(output.stderr, b"");
        assert_eq!(output.stdout, bytes);
    }
}

#[test]
fn stdin_is_consumed_in_operand_order_only_once() {
    let output = run(&["Cargo.toml", "-", "rust-toolchain.toml", "-"], b"STDIN");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stderr, b"");
    assert_eq!(
        output.stdout,
        [
            include_bytes!("../Cargo.toml").as_slice(),
            b"STDIN",
            include_bytes!("../rust-toolchain.toml"),
        ]
        .concat()
    );
}

#[test]
fn failed_input_preserves_later_output_and_failure_status() {
    let output = run(&["Cargo.toml/missing", "-"], b"later");
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.starts_with(b"qat: Cargo.toml/missing: "));
    assert_eq!(output.stdout, b"later");
}

#[test]
fn usage_error_precedes_document_output() {
    let output = run(&["Cargo.toml", "--unknown"], b"");
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(output.stdout, b"");
    assert_eq!(
        output.stderr,
        b"qat: unknown option '--unknown'; see --help\n"
    );
}

#[test]
fn closed_consumer_is_quiet_and_preserves_an_earlier_failure() {
    for (args, status) in [
        (&["Cargo.toml"][..], 0),
        (&["Cargo.toml/missing", "Cargo.toml"][..], 1),
    ] {
        let (reader, writer) = io::pipe().expect("create output pipe");
        drop(reader);
        let output = command(args)
            .stdout(writer)
            .output()
            .expect("run with closed consumer");
        assert_eq!(output.status.code(), Some(status));
        if status == 0 {
            assert_eq!(output.stderr, b"");
        } else {
            assert!(output.stderr.starts_with(b"qat: Cargo.toml/missing: "));
            assert_eq!(output.stderr.split(|&b| b == b'\n').count(), 2);
        }
    }
}

fn rendered(lang: &str, input: &[u8]) -> Vec<u8> {
    let output = run(&["--color=always", "-l", lang], input);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stderr, b"");
    output.stdout
}

const COMMENT: &[u8] = b"\x1b[0;3;38;2;110;115;130m";

#[test]
fn rust_line_comment_survives_the_window_boundary() {
    let line = format!("//{}fn f() {{}}", "x".repeat(16_382));
    let output = rendered("rust", format!("{line}\nfn f() {{}}\n").as_bytes());
    assert!(output.starts_with(&[COMMENT, line.as_bytes(), b"\x1b[0m\n"].concat()));
    assert!(output.ends_with(&rendered("rust", b"fn f() {}\n")));
}

#[test]
fn markdown_heading_requires_a_real_line_start() {
    let prefix = "x".repeat(16_384);
    let line = format!("{prefix}# Title\n");
    let output = rendered("md", format!("{line}# Title\n").as_bytes());
    assert!(output.starts_with(line.as_bytes()));
    let title = rendered("md", b"# Title\n");
    assert!(!title.contains(&b'#'));
    assert_eq!(&output[line.len()..], title);
}

#[test]
fn operator_does_not_swallow_comment_opener() {
    let output = rendered("rust", b"let x=/*secret*/1;");
    let comment = [COMMENT, b"/*secret*/"].concat();
    assert!(output.windows(comment.len()).any(|w| w == comment));
}

#[test]
fn nested_comments_do_not_close_at_depth_256() {
    let line = format!("{}{} fn x() {{}} */", "/*".repeat(256), "*/".repeat(255));
    let output = rendered("rust", line.as_bytes());
    assert!(output.starts_with(&[COMMENT, line.as_bytes()].concat()));
}

#[test]
fn numbered_output_counts_physical_lines_and_preserves_source_bytes() {
    let line = "x".repeat(65_536);
    let input = format!("a\r\n\n{line}\nlast");
    let output = run(&["--number", "--color=never"], input.as_bytes());
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stderr, b"");
    assert_eq!(
        output.stdout,
        format!("     1\ta\r\n     2\t\n     3\t{line}\n     4\tlast").as_bytes()
    );
}

#[test]
fn styled_numbered_line_reaches_a_waiting_producer() {
    use std::io::{BufRead, BufReader};
    use std::sync::mpsc;
    use std::time::Duration;

    let mut child = command(&["-nlrust", "--color=always"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start reader");
    let mut stdin = child.stdin.take().expect("stdin");
    let stdout = child.stdout.take().expect("stdout");
    let (tx, rx) = mpsc::channel();
    let drain = std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = Vec::new();
        reader.read_until(b'\n', &mut line).expect("first line");
        tx.send(line).expect("deliver line");
        let mut tail = Vec::new();
        std::io::Read::read_to_end(&mut reader, &mut tail).expect("read to EOF");
        tail
    });
    stdin.write_all(b"// ready\n").expect("send first line");
    let result = rx.recv_timeout(Duration::from_secs(3));
    drop(stdin);
    if result.is_err() {
        drop(child.kill());
    }
    let output = child.wait_with_output().expect("reap reader");
    let tail = drain.join().expect("drain output");
    assert_eq!(
        result.expect("first line before EOF"),
        [b"     1\t".as_slice(), COMMENT, b"// ready\x1b[0m\n"].concat()
    );
    assert_eq!(tail, b"");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stderr, b"");
}

#[test]
fn numbering_is_explicit_and_plain_wins_in_either_order() {
    let bytes = b"# hi\n\0\xff";
    for args in [&["-np", "--color=always"][..], &["--plain", "--number"]] {
        let output = run(args, bytes);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(output.stdout, bytes);
        assert_eq!(output.stderr, b"");
    }
    let numbered = run(&["-n"], bytes);
    assert_eq!(numbered.stdout, b"     1\t# hi\n     2\t\0\xff");
    assert_eq!(numbered.status.code(), Some(0));
    assert_eq!(numbered.stderr, b"");
    let empty = run(&["-n"], b"");
    assert_eq!(empty.stdout, b"");
    assert_eq!(empty.status.code(), Some(0));
    assert_eq!(empty.stderr, b"");
}

#[test]
fn numbered_operands_restart_after_missing_empty_and_unterminated_input() {
    let output = run(
        &["-n", "-", "-", "Cargo.toml/missing", "rust-toolchain.toml"],
        b"x\ny",
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.starts_with(b"qat: Cargo.toml/missing: "));
    let mut expected = String::from("     1\tx\n     2\ty\n");
    for (i, line) in include_str!("../rust-toolchain.toml")
        .split_inclusive('\n')
        .enumerate()
    {
        use std::fmt::Write;
        write!(expected, "{:6}\t{line}", i + 1).expect("format line");
    }
    assert_eq!(output.stdout, expected.as_bytes());
}

#[test]
fn numbered_markdown_keeps_fences_and_counts_a_long_comment_once() {
    let comment = format!("//{}fn x()", "x".repeat(65_535));
    let text = format!("~~~rust\n{comment}\n~~~\n# After\n");
    let output = run(&["--number", "--color=always", "-lmd"], text.as_bytes());
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stderr, b"");
    let rows: Vec<_> = output.stdout.split(|&b| b == b'\n').collect();
    assert_eq!(rows.len(), 5);
    assert!(rows[0].starts_with(b"     1\t"));
    assert!(
        rows[1]
            == [
                b"     2\t".as_slice(),
                COMMENT,
                comment.as_bytes(),
                b"\x1b[0m"
            ]
            .concat()
    );
    assert!(rows[2].starts_with(b"     3\t"));
    assert!(rows[3].starts_with(b"     4\t"));
    assert!(!rows[3].contains(&b'#'));
    assert_eq!(rows[4], b"");
}

#[test]
fn public_name_and_numbering_are_discoverable() {
    let version = run(&["--version"], b"");
    assert_eq!(version.status.code(), Some(0));
    assert_eq!(
        version.stdout,
        concat!("qat ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
    );
    assert_eq!(version.stderr, b"");
    let help = run(&["--help"], b"");
    assert_eq!(help.status.code(), Some(0));
    assert_eq!(help.stderr, b"");
    let text = std::str::from_utf8(&help.stdout).expect("help text");
    assert!(text.contains("Usage: qat "));
    assert!(text.contains("-n, --number"));
    assert!(!text.contains("kat"));
}

#[test]
fn markdown_rules_fit_beside_the_gutter() {
    let output = run(&["-nlmd", "--color=always"], b"---\n");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stderr, b"");
    let line = std::str::from_utf8(&output.stdout).expect("UTF-8 rule");
    assert!(line.starts_with("     1\t"));
    assert_eq!(line.matches('─').count(), 8);
}

#[test]
fn paging_does_not_take_over_redirected_output() {
    for mode in ["never", "always", "auto"] {
        let output = run(&["--paging", mode], b"q\n#\n\x1b[2J\xff\0");
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(output.stdout, b"q\n#\n\x1b[2J\xff\0");
        assert_eq!(output.stderr, b"");
    }
    let invalid = run(&["--paging=maybe"], b"");
    assert_eq!(invalid.status.code(), Some(2));
    assert_eq!(invalid.stdout, b"");
    assert!(invalid.stderr.starts_with(b"qat: --paging takes"));
}

#[test]
fn table_view_leaves_redirected_source_bytes_intact() {
    // A broken record, invalid UTF-8 and embedded controls must pass through.
    let input = b"tag,tag\r\n001,\"a\nb\"\r\nq\t\x1b[2J\xff\0,\"unfinished";
    for args in [
        &["--table=csv", "--paging=always"][..],
        &["--table=auto"],
        &["--table=jsonl"],
        &["--table=off"],
        &["--table", "tsv", "--paging=never"],
        &["--plain", "--table=csv", "--number", "--color=always"],
        &["--table", "tsv", "--plain", "--config=absent"],
    ] {
        let output = run(args, input);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(output.stderr, b"");
        assert_eq!(output.stdout, input);
    }
}

#[test]
fn invalid_table_options_fail_before_reading_operands() {
    for (args, error) in [
        (&["Cargo.toml", "--table"][..], "needs a value"),
        (
            &["Cargo.toml", "--table="],
            "expected auto, off, csv, tsv or jsonl, got ''",
        ),
        (
            &["Cargo.toml", "--table", "js\x1bon"],
            "expected auto, off, csv, tsv or jsonl, got 'js\\x1bon'",
        ),
    ] {
        let output = run(args, b"");
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(output.stdout, b"");
        assert_eq!(output.stderr, format!("qat: --table {error}\n").as_bytes());
    }
}

#[test]
fn pager_controls_are_documented_and_missing_values_are_usage_errors() {
    let help = run(&["--help"], b"");
    assert_eq!(help.status.code(), Some(0));
    let text = std::str::from_utf8(&help.stdout).expect("help");
    assert!(text.contains("--paging"));
    assert!(text.contains("--table <MODE>"));
    assert!(text.contains("toggle_table = t"));
    assert!(text.contains("h/l"));
    assert!(text.contains("n toggles numbers"));
    assert!(text.contains("Ctrl-N and Ctrl-P"));
    let missing = run(&["--paging"], b"");
    assert_eq!(missing.status.code(), Some(2));
    assert_eq!(missing.stdout, b"");
    assert_eq!(missing.stderr, b"qat: --paging needs a value\n");
}

#[test]
fn redirected_output_skips_reader_configuration() {
    let output = run(&["--config=absent", "-"], b"n\n\x00\xff");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stderr, b"");
    assert_eq!(output.stdout, b"n\n\x00\xff");
}
