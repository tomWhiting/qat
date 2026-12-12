//! Closed byte domains only. Compare every eligible start, including EOF,
//! before checking which of those anchored results each direction selects.

use lodestone_regex::Regex;
use std::ops::Range;

fn check(re: &Regex, pattern: &str, input: &[u8], expected: &[Range<usize>]) {
    let mut spans = expected.iter().peekable();
    for start in 0..=input.len() {
        assert_eq!(
            re.at(input, start).as_ref(),
            spans.next_if(|hit| hit.start == start),
            "anchored {pattern:?} at {start} in {input:?}"
        );
    }
    assert_eq!(spans.next(), None, "unreachable expected span");
    assert_eq!(
        re.find(input).as_ref(),
        expected.first(),
        "forward {pattern:?} in {input:?}"
    );
    assert_eq!(
        re.rfind(input).as_ref(),
        expected.last(),
        "backward {pattern:?} in {input:?}"
    );
}

fn witness(pattern: &str, input: &[u8], spans: &[(usize, usize)]) {
    let re = Regex::new(pattern.as_bytes()).expect("supported witness");
    let expected: Vec<_> = spans.iter().map(|&(start, end)| start..end).collect();
    check(&re, pattern, input, &expected);
}

#[test]
fn r28_closed_inputs() {
    witness("(?<=id=)[0-9]{4}(?=;)", b"id=9021;id=9022!", &[(3, 7)]);
    witness("(?<!x)id(?!:)", b"xid id: id", &[(8, 10)]);
    witness("a(?!b)", b"ab", &[]);
    witness("a(?!b)", b"a", &[(0, 1)]);
    witness("a|ab", b"ab", &[(0, 1)]);
    witness("ab|a", b"ab", &[(0, 2)]);
    witness("a+", b"aaa", &[(0, 3), (1, 3), (2, 3)]);
    witness("a+?", b"aaa", &[(0, 1), (1, 2), (2, 3)]);
    witness("aba", b"ababa", &[(0, 3), (2, 5)]);
    witness("(?=a)", b"aa", &[(0, 0), (1, 1)]);
    witness("a*", b"b", &[(0, 0), (1, 1)]);
    witness(r"(?<=\xff).", b"\xff\x80", &[(1, 2)]);
}

#[test]
fn assertions_keep_the_original_domain() {
    witness("^$", b"", &[(0, 0)]);
    witness("a$", b"a\n", &[]);
    witness(r"\Aab\z", b"xab", &[]);
    witness("(?<=^a)b(?=a$)", b"aba", &[(1, 2)]);
    witness("(?<=ab|bb)a(?=b|a)", b"ababbab", &[(2, 3), (5, 6)]);
    witness("(?<!ab)b(?=a$)", b"abba", &[]);
    witness("(?!a)", b"a", &[(1, 1)]);
    let empty = Regex::new(b"(?:)").expect("empty group");
    for start in [2, usize::MAX] {
        assert_eq!(empty.at(b"a", start), None);
    }
}

#[test]
fn nullable_loops_keep_their_first_successful_path() {
    witness("(?:|a)*", b"a", &[(0, 0), (1, 1)]);
    witness("(?:|a)*b", b"ab", &[(0, 2), (1, 2)]);
    witness("(?:a*?)*", b"aaa", &[(0, 0), (1, 1), (2, 2), (3, 3)]);
    witness("(?:(?:a?)*)*b", b"aab", &[(0, 3), (1, 3), (2, 3)]);
    witness("(?:a?)*?a$", b"aaa", &[(0, 3), (1, 3), (2, 3)]);
    witness("((?:)*)+b", b"ab", &[(1, 2)]);
    witness("(?:ab|a)+?b", b"abab", &[(0, 4), (2, 4)]);
}

#[test]
fn reentering_a_nullable_plus_beats_the_next_outer_arm() {
    // After 'b', the next outer iteration can match the first arm
    // without consuming. The competing 'a' must remain lower priority.
    witness("((b?)+|a)*", b"ba", &[(0, 1), (1, 1), (2, 2)]);
    witness("^((b?)+|a)*", b"ba", &[(0, 1)]);
}

#[test]
fn a_failed_exit_can_retry_after_consuming() {
    // The assertion defeats the exit at byte one. At byte two it
    // succeeds before the lazy optional consumes the final 'a'.
    witness("(a??b?)*(?<!b)", b"baa", &[(0, 2), (1, 2), (2, 2), (3, 3)]);
}

#[test]
fn nested_loops_preserve_the_priority_of_a_consuming_retry() {
    // Once the inner lazy optional consumes an 'a', the inner greedy
    // loop gets the first chance at the following bytes.
    witness(
        "((b|a??)*|a)*?b",
        b"aabb",
        &[(0, 4), (1, 4), (2, 3), (3, 4)],
    );
    witness(
        "((b|a??)*|a)+?(?<!b)",
        b"baba",
        &[(0, 4), (1, 4), (2, 4), (3, 4), (4, 4)],
    );
}

type Predicate = fn(u8) -> bool;

#[test]
fn byte_classes_over_the_full_alphabet() {
    let classes: &[(&str, Predicate)] = &[
        (".", |c| c != b'\n'),
        (r"\d", |c| c.is_ascii_digit()),
        (r"\D", |c| !c.is_ascii_digit()),
        (r"\s", |c| matches!(c, 9..=13 | 32)),
        (r"\S", |c| !matches!(c, 9..=13 | 32)),
        (r"\w", |c| c.is_ascii_alphanumeric() || c == b'_'),
        (r"\W", |c| !c.is_ascii_alphanumeric() && c != b'_'),
        (r"[^\x3f-\x80]", |c| !(63..=128).contains(&c)),
        (r"[\x00\x40\x80\xc0-\xff]", |c| {
            matches!(c, 0 | 64 | 128 | 192..=255)
        }),
    ];
    for &(pattern, contains) in classes {
        let re = Regex::new(pattern.as_bytes()).expect("supported class");
        for c in 0..=255 {
            let expected = contains(c).then_some(0..1);
            check(&re, pattern, &[c], expected.as_slice());
        }
    }
}

type Tail = fn(&[u8], usize) -> Option<usize>;

// Evaluate (left|right) quantifier tail directly on byte slices. Explore
// both alternatives and backtrack on a failed suffix. This deliberately
// exponential interpreter runs only on inputs of at most four bytes.
struct Paths<'a> {
    arms: [&'a [u8]; 2],
    min: usize,
    max: Option<usize>,
    lazy: bool,
    tail: Tail,
}

impl Paths<'_> {
    fn first(&self, data: &[u8], at: usize, count: usize) -> Option<usize> {
        let exit = if count >= self.min {
            (self.tail)(data, at)
        } else {
            None
        };
        if self.max == Some(count) || self.lazy && exit.is_some() {
            return exit;
        }
        for arm in self.arms {
            if data[at..].starts_with(arm) {
                // An empty iteration can exit at its own priority, but
                // cannot start another unbounded iteration at this byte.
                let end = if arm.is_empty() && self.max.is_none() && count + 1 >= self.min {
                    (self.tail)(data, at)
                } else {
                    self.first(data, at + arm.len(), count + 1)
                };
                if end.is_some() {
                    return end;
                }
            }
        }
        exit
    }
}

#[test]
fn exhaustive_ordered_alternatives_and_repeats() {
    let words: Vec<Vec<u8>> = (0..=4)
        .flat_map(|n| {
            (0..1 << n).map(move |bits| {
                (0..n)
                    .map(|i| if bits & (1 << i) == 0 { b'a' } else { b'b' })
                    .collect()
            })
        })
        .collect();
    let tails: &[(&str, Tail)] = &[
        ("", |_, i| Some(i)),
        ("$", |s, i| (i == s.len()).then_some(i)),
        ("b", |s, i| (s.get(i) == Some(&b'b')).then_some(i + 1)),
        ("(?=a)", |s, i| (s.get(i) == Some(&b'a')).then_some(i)),
        ("(?!b)", |s, i| (s.get(i) != Some(&b'b')).then_some(i)),
        ("(?<=ab)", |s, i| s[..i].ends_with(b"ab").then_some(i)),
        ("(?<!a)", |s, i| (!s[..i].ends_with(b"a")).then_some(i)),
    ];
    let counts = [
        ("?", 0, Some(1)),
        ("*", 0, None),
        ("+", 1, None),
        ("{1,3}", 1, Some(3)),
        ("{2,}", 2, None),
    ];
    let arms = ["", "a", "b", "aa", "ab"];
    let mut cases = 0;
    for left in arms {
        for right in arms {
            for (quantifier, min, max) in counts {
                for (marker, lazy) in [("", false), ("?", true)] {
                    for &(suffix, tail) in tails {
                        let paths = Paths {
                            arms: [left.as_bytes(), right.as_bytes()],
                            min,
                            max,
                            lazy,
                            tail,
                        };
                        let pattern = format!("(?:{left}|{right}){quantifier}{marker}{suffix}");
                        let re = Regex::new(pattern.as_bytes()).expect("supported grammar");
                        for data in &words {
                            let expected: Vec<_> = (0..=data.len())
                                .filter_map(|i| paths.first(data, i, 0).map(|end| i..end))
                                .collect();
                            check(&re, &pattern, data, &expected);
                            cases += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 54_250);
}
