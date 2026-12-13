//! Which bytes may a comment search select in Markdown? Hand-labelled
//! ranges are compared with a simple reference over complete lines.
//! Only block comments inside a fence labelled `rust` are searchable.
//! The opener, its info, the closer and all prose are excluded.
//!
//! The reference covers the fixtures below and nothing more. It stops
//! on indentation before a marker, a marker run split by spaces, an
//! unclosed fence, line comments, quotes and nested comments. It imports
//! no product code and promises no grammar.
//!
//! rustc --edition=2024 --test -o "$out/fence_scope" research/fence_scope.rs
//! "$out/fence_scope"
use std::ops::Range;

fn find(text: &[u8], needle: &[u8]) -> Option<usize> {
    text.windows(needle.len())
        .position(|window| window == needle)
}

/// Bodies of closed `rust` fences: after the opener's line break, up to
/// the first byte of the closing line.
fn bodies(source: &[u8]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    // Marker, run length, body start and whether the info names Rust.
    let mut open: Option<(u8, usize, usize, bool)> = None;
    let mut at = 0;
    for line in source.split_inclusive(|&b| b == b'\n') {
        let text = line.strip_suffix(b"\n").expect("complete lines");
        let indented = text
            .iter()
            .find(|&&b| b != b' ')
            .filter(|_| text[0] == b' ');
        assert!(
            !matches!(indented, Some(b'`' | b'~')),
            "indented marker at {at}"
        );
        let marker = text.first().copied().filter(|b| matches!(b, b'`' | b'~'));
        let run = text.iter().take_while(|&&b| Some(b) == marker).count();
        let rest = &text[run..];
        match open {
            None if run >= 3 => {
                assert!(
                    marker != Some(b'`') || !rest.contains(&b'`'),
                    "info at {at}"
                );
                let rust = rest == b"rust" || rest.starts_with(b"rust ");
                open = Some((text[0], run, at + line.len(), rust));
            }
            Some((fence, len, start, rust)) if marker == Some(fence) => {
                assert!(!rest.contains(&fence), "split marker run at {at}");
                // At least as long as the opener, then spaces only.
                if run >= len && rest.iter().all(|&b| b == b' ') {
                    out.extend(rust.then_some(start..at));
                    open = None;
                }
            }
            _ => {}
        }
        at += line.len();
    }
    assert!(open.is_none(), "unclosed fence");
    out
}

/// Block comments with their delimiters. An unclosed one ends with its text.
fn comments(source: &[u8], within: Range<usize>) -> Vec<Range<usize>> {
    let text = &source[within.clone()];
    assert!(find(text, b"//").is_none() && !text.iter().any(|b| matches!(b, b'"' | b'\'')));
    let (mut out, mut at) = (Vec::new(), 0);
    while let Some(open) = find(&text[at..], b"/*") {
        let inside = at + open + 2;
        let end = find(&text[inside..], b"*/").map_or(text.len(), |close| inside + close + 2);
        assert!(find(&text[inside..end], b"/*").is_none(), "nested comment");
        out.push(within.start + inside - 2..within.start + end);
        at = end;
    }
    out
}

/// Each fence body starts outside a comment.
fn scoped(source: &[u8]) -> Vec<Range<usize>> {
    bodies(source)
        .into_iter()
        .flat_map(|body| comments(source, body))
        .collect()
}

/// The broken alternative: comment syntax applied to the whole file.
fn unscoped(source: &[u8]) -> Vec<Range<usize>> {
    comments(source, 0..source.len())
}

/// Literal occurrences contained in one domain, in source order or reversed.
fn hits(
    source: &[u8],
    domains: &[Range<usize>],
    needle: &[u8],
    backward: bool,
) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    for domain in domains {
        for start in domain.start..domain.end.saturating_sub(needle.len() - 1) {
            if source[start..domain.end].starts_with(needle) {
                out.push(start..start + needle.len());
            }
        }
    }
    if backward {
        out.reverse();
    }
    out
}

/// docs/design.md with `/*fn*/` appended as prose.
const DESIGN: &[u8] = b"~~~~rust\n/*\nfn\n*/\n~~~~\n**aaa**\n/*fn*/\n";

#[test]
fn the_design_fixture_selects_only_the_fenced_comment_text() {
    assert_eq!(scoped(DESIGN), [9..17]);
    for backward in [false, true] {
        assert_eq!(hits(DESIGN, &scoped(DESIGN), b"fn", backward), [12..14]);
    }
    // The same spelling in prose is real source text and stays excluded.
    assert_eq!(&DESIGN[31..37], b"/*fn*/");
    assert_eq!(hits(DESIGN, &scoped(DESIGN), b"/*", false), [9..11]);
}

#[test]
fn comment_syntax_over_the_whole_file_is_rejected() {
    assert_eq!(unscoped(DESIGN), [9..17, 31..37]);
    assert_eq!(
        hits(DESIGN, &unscoped(DESIGN), b"fn", false),
        [12..14, 33..35]
    );
    assert_eq!(
        hits(DESIGN, &unscoped(DESIGN), b"fn", true),
        [33..35, 12..14]
    );
    assert_ne!(unscoped(DESIGN), scoped(DESIGN));
}

#[test]
fn false_closers_keep_an_unclosed_comment_open_until_the_true_closer() {
    let source: &[u8] = b"`````rust /*fn*/\n\
        /* fn\n\
        ```\n\
        ~~~~~\n\
        ````` fn\n\
        `````  \n\
        fn */\n";
    // Five backticks open. A shorter run, the other marker and a full
    // run followed by a late word all stay inside the body.
    assert_eq!(&source[23..27], b"```\n");
    assert_eq!(&source[27..33], b"~~~~~\n");
    assert_eq!(&source[33..42], b"````` fn\n");
    assert_eq!(bodies(source), [17..42]);
    // The comment never closes, so it ends where the closing line starts.
    assert_eq!(scoped(source), [17..42]);
    assert_eq!(
        hits(source, &scoped(source), b"fn", false),
        [20..22, 39..41]
    );
    assert_eq!(hits(source, &scoped(source), b"fn", true), [39..41, 20..22]);
    // Excluded: the opener's info and the prose after the closer.
    assert_eq!((&source[12..14], &source[50..52]), (&b"fn"[..], &b"fn"[..]));
    assert_eq!(&source[53..55], b"*/");
}

#[test]
fn adjacent_blocks_start_outside_a_comment() {
    let source: &[u8] = b"```rust\n\
        /* fn\n\
        ````\n\
        ```rust\n\
        fn /* fn */ fn\n\
        ```\n";
    // A longer run closes the first block. The next line opens another.
    assert_eq!(bodies(source), [8..14, 27..42]);
    assert_eq!(scoped(source), [8..14, 30..38]);
    assert_eq!(
        hits(source, &scoped(source), b"fn", false),
        [11..13, 33..35]
    );
    assert_eq!(hits(source, &scoped(source), b"fn", true), [33..35, 11..13]);
    // Leaked state would have claimed the code at 27.
    assert_eq!((&source[27..29], &source[39..41]), (&b"fn"[..], &b"fn"[..]));
}

#[test]
#[should_panic(expected = "split marker run at 15")]
fn a_marker_run_split_by_spaces_is_left_undecided() {
    bodies(b"~~~~rust\n/* fn\n~~ ~~\n~~~~\n");
}
