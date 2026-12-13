//! Which domain should a comment regex see? `/*abc*//*def*/` holds two
//! adjacent comments, hand labelled as [0,7) and [7,14). Three readings
//! are compared through the public matcher. None is a product decision.
//!
//! - Isolated: each comment is a closed domain. Anchors and assertions
//!   stop at its delimiters. Hits are mapped back to source offsets.
//! - By start: the same hits, but a repeat only accepts a new source start.
//! - Whole then filter, the negative control: search the file with
//!   absolute anchors and keep a hit only if one comment contains it.
//!
//! Reproduce from source with docs/research/search.md, experiment R55.
use lodestone_regex::{Order, Progress, Regex};
use std::ops::Range;

const SOURCE: &[u8] = b"/*abc*//*def*/";
const COMMENTS: [Range<usize>; 2] = [0..7, 7..14];
type Span = (usize, usize);

/// The preferred match of every start in one closed domain, in `order`.
fn matches(re: &Regex, domain: &[u8], order: Order) -> Vec<Span> {
    let mut out = Vec::new();
    let (mut low, mut high) = (0, domain.len());
    while low <= high {
        let mut stream = re.stream(order, low..=high);
        let at = stream.next_offset();
        let hit = match stream.feed(at, &domain[at..], true, usize::MAX) {
            Ok(Progress::Hit(hit)) => hit,
            Ok(Progress::Miss) => break,
            other => panic!("expected a settled answer, got {other:?}"),
        };
        out.push((hit.start, hit.end));
        if order == Order::Forward {
            low = hit.start + 1;
        } else if hit.start == 0 {
            break;
        } else {
            high = hit.start - 1;
        }
    }
    out
}

/// Each comment as its own domain. Keep the owner beside the source span.
fn isolated(re: &Regex, order: Order) -> Vec<(usize, Span)> {
    let mut owners = [0, 1];
    if order == Order::Backward {
        owners.reverse();
    }
    let mut out = Vec::new();
    for owner in owners {
        let base = COMMENTS[owner].start;
        let hits = matches(re, &SOURCE[COMMENTS[owner].clone()], order);
        out.extend(
            hits.into_iter()
                .map(|(start, end)| (owner, (base + start, base + end))),
        );
    }
    out
}

/// Drop a span equal to its predecessor. Only the empty span at a seam
/// can be found from both sides.
fn deduplicated(hits: &[(usize, Span)]) -> Vec<Span> {
    let mut out: Vec<Span> = hits.iter().map(|hit| hit.1).collect();
    out.dedup();
    out
}

/// A repeat that excludes the previous start, whatever its owner.
fn by_start(hits: &[(usize, Span)]) -> Vec<Span> {
    let mut out: Vec<Span> = hits.iter().map(|hit| hit.1).collect();
    out.dedup_by_key(|span| span.0);
    out
}

fn whole_then_filter(re: &Regex, order: Order) -> Vec<Span> {
    let inside = |&(start, end): &Span| COMMENTS.iter().any(|c| c.start <= start && end <= c.end);
    matches(re, SOURCE, order)
        .into_iter()
        .filter(inside)
        .collect()
}

fn reversed(mut spans: Vec<Span>) -> Vec<Span> {
    spans.reverse();
    spans
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern.as_bytes()).expect("supported pattern")
}

#[test]
fn isolation_and_the_filtered_whole_source_differ_as_labelled() {
    // Pattern, isolated and deduplicated, whole then filtered.
    let cases: [(&str, &[Span], &[Span]); 13] = [
        // Lookahead across the seam.
        (r"\*/(?=/\*)", &[], &[(5, 7)]),
        (r"\*/(?!/\*)", &[(5, 7), (12, 14)], &[(12, 14)]),
        // Lookbehind across the seam.
        (r"(?<=\*/)/\*", &[], &[(7, 9)]),
        (r"(?<!\*/)/\*", &[(0, 2), (7, 9)], &[(0, 2)]),
        // Anchors mean the comment when isolated and the file otherwise.
        (r"^/\*", &[(0, 2), (7, 9)], &[(0, 2)]),
        (r"\*/$", &[(5, 7), (12, 14)], &[(12, 14)]),
        (r"^", &[(0, 0), (7, 7)], &[(0, 0)]),
        (r"$", &[(7, 7), (14, 14)], &[(14, 14)]),
        (r"^|$", &[(0, 0), (7, 7), (14, 14)], &[(0, 0), (14, 14)]),
        // Looking one way agrees. Requiring both sides needs the file.
        (r"(?=/\*)", &[(0, 0), (7, 7)], &[(0, 0), (7, 7)]),
        (r"(?<=\*/)", &[(7, 7), (14, 14)], &[(7, 7), (14, 14)]),
        (r"(?<=\*/)(?=/\*)", &[], &[(7, 7)]),
        // The file match [4,14) overruns its comment and is lost.
        (r"c.*", &[(4, 7)], &[]),
    ];
    for (pattern, alone, whole) in cases {
        let re = regex(pattern);
        let forward = deduplicated(&isolated(&re, Order::Forward));
        assert_eq!(forward, alone, "{pattern} isolated");
        assert_eq!(
            deduplicated(&isolated(&re, Order::Backward)),
            reversed(forward.clone()),
            "{pattern}"
        );
        // Without a nonempty rival at the seam the start rule agrees.
        assert_eq!(
            by_start(&isolated(&re, Order::Forward)),
            alone,
            "{pattern} by start"
        );
        assert_eq!(
            by_start(&isolated(&re, Order::Backward)),
            reversed(forward),
            "{pattern} by start in reverse"
        );
        let forward = whole_then_filter(&re, Order::Forward);
        assert_eq!(forward, whole, "{pattern} whole");
        assert_eq!(
            whole_then_filter(&re, Order::Backward),
            reversed(forward),
            "{pattern}"
        );
    }
    assert_eq!(matches(&regex(r"c.*"), SOURCE, Order::Forward), [(4, 14)]);
}

#[test]
fn the_empty_match_at_the_seam_has_zero_one_or_two_owners() {
    let cases: [(&str, &[usize]); 7] = [
        (r"$", &[0]),
        (r"(?<=\*/)", &[0]),
        (r"^", &[1]),
        (r"(?=/\*)", &[1]),
        (r"^|$", &[0, 1]),
        (r"q*", &[0, 1]),
        (r"(?<=\*/)(?=/\*)", &[]),
    ];
    for (pattern, expected) in cases {
        let re = regex(pattern);
        let hits = isolated(&re, Order::Forward);
        let owners: Vec<usize> = hits
            .iter()
            .filter(|hit| hit.1 == (7, 7))
            .map(|hit| hit.0)
            .collect();
        assert_eq!(owners, expected, "{pattern}");
        let backward = isolated(&re, Order::Backward);
        assert!(
            backward.iter().eq(hits.iter().rev()),
            "{pattern} owner order"
        );
    }
    // An empty match everywhere: sixteen isolated hits, fifteen positions.
    // Both orders pass the seam once and keep moving.
    let re = regex(r"q*");
    let every: Vec<Span> = (0..=SOURCE.len()).map(|at| (at, at)).collect();
    assert_eq!(isolated(&re, Order::Forward).len(), 16);
    assert_eq!(deduplicated(&isolated(&re, Order::Forward)), every);
    assert_eq!(
        deduplicated(&isolated(&re, Order::Backward)),
        reversed(every.clone())
    );
    assert_eq!(whole_then_filter(&re, Order::Forward), every);
}

#[test]
fn a_nonempty_match_starting_at_the_seam_depends_on_the_repeat_rule() {
    // The first comment ends with an empty match at 7. The second starts
    // with a nonempty one at the same byte.
    let re = regex(r"$|/\*d");
    let forward = isolated(&re, Order::Forward);
    assert_eq!(forward, [(0, (7, 7)), (1, (7, 10)), (1, (14, 14))]);
    let backward = isolated(&re, Order::Backward);
    assert_eq!(backward, [(1, (14, 14)), (1, (7, 10)), (0, (7, 7))]);
    // Distinct spans survive deduplication, so the orders mirror.
    assert_eq!(deduplicated(&backward), reversed(deduplicated(&forward)));
    // Progress by start alone keeps whichever span that order met first.
    assert_eq!(by_start(&forward), [(7, 7), (14, 14)]);
    assert_eq!(by_start(&backward), [(14, 14), (7, 10)]);
    // The file has one preferred match per start and no end at 7.
    assert_eq!(whole_then_filter(&re, Order::Forward), [(7, 10), (14, 14)]);
    assert_eq!(whole_then_filter(&re, Order::Backward), [(14, 14), (7, 10)]);
}
