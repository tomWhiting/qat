//! Independent, deliberately tiny backtracking reference. Enter each arm
//! on its own history. A failed continuation must restore every group.
use lodestone_regex::{CaptureRegex, Order, Progress};
use std::ops::Range;

type Snapshot = [Option<Range<usize>>; 5];

struct Path<'a> {
    arms: [&'a [u8]; 2],
    min: usize,
    max: Option<usize>,
    lazy: bool,
    suffix: fn(&[u8], usize) -> Option<usize>,
}

impl Path<'_> {
    fn exit(&self, data: &[u8], pos: usize, mut groups: Snapshot) -> Option<Snapshot> {
        let end = (self.suffix)(data, pos)?;
        groups[0].as_mut().expect("a start exists").end = end;
        groups[4] = Some(pos..end);
        Some(groups)
    }

    fn first(&self, data: &[u8], pos: usize, count: usize, groups: &Snapshot) -> Option<Snapshot> {
        let stop = (count >= self.min)
            .then(|| self.exit(data, pos, groups.clone()))
            .flatten();
        if self.max == Some(count) || (self.lazy && stop.is_some()) {
            return stop;
        }
        for (branch, arm) in self.arms.iter().enumerate() {
            if !data[pos..].starts_with(arm) {
                continue;
            }
            let end = pos + arm.len();
            let mut path = groups.clone();
            path[1] = Some(pos..end);
            path[branch + 2] = Some(pos..end);
            let answer = if self.max.is_none() && pos == end && count + 1 >= self.min {
                self.exit(data, end, path)
            } else {
                self.first(data, end, count + 1, &path)
            };
            if answer.is_some() {
                return answer;
            }
        }
        stop
    }
}

fn check(re: &CaptureRegex, pat: &str, data: &[u8], order: Order, answer: Option<&Snapshot>) {
    let mut cursor = re.scan(data, order);
    assert_eq!(
        cursor.resume(10_000),
        answer
            .and_then(|g| g[0].clone())
            .map_or(Progress::Miss, Progress::Hit),
        "{pat:?} {data:?} {order:?}"
    );
    for i in 0..=4 {
        assert_eq!(
            cursor.get(i),
            answer.and_then(|g| g[i].clone()),
            "{pat:?} {data:?} {order:?} capture {i}"
        );
    }
}

type Tail = fn(&[u8], usize) -> Option<usize>;

#[test]
fn all_arms_counts_and_suffixes_in_both_directions() {
    let words: Vec<Vec<u8>> = (0..=4)
        .flat_map(|n| {
            (0..1 << n).map(move |bits| {
                (0..n)
                    .map(|i| if bits & (1 << i) == 0 { b'a' } else { b'b' })
                    .collect()
            })
        })
        .collect();
    let suffixes: &[(&str, Tail)] = &[
        ("", |_, p| Some(p)),
        ("$", |d, p| (p == d.len()).then_some(p)),
        ("^", |_, p| (p == 0).then_some(p)),
        ("b", |d, p| (d.get(p) == Some(&b'b')).then_some(p + 1)),
        ("(?<=ab)", |d, p| d[..p].ends_with(b"ab").then_some(p)),
        ("(?!a)", |d, p| (d.get(p) != Some(&b'a')).then_some(p)),
    ];
    let counts = [
        ("?", 0, Some(1)),
        ("*", 0, None),
        ("+", 1, None),
        ("{1,3}", 1, Some(3)),
        ("{2,}", 2, None),
    ];
    let arms = ["", "a", "b", "ab"];
    let mut cases = 0;
    for left in arms {
        for right in arms {
            for (quantifier, min, max) in counts {
                for (marker, lazy) in [("", false), ("?", true)] {
                    for &(tail, suffix) in suffixes {
                        let paths = Path {
                            arms: [left.as_bytes(), right.as_bytes()],
                            min,
                            max,
                            lazy,
                            suffix,
                        };
                        let pat = format!("((?<x>{left})|({right})){quantifier}{marker}({tail})");
                        let re = CaptureRegex::new(pat.as_bytes()).expect("valid capture profile");
                        for data in &words {
                            let expected: Vec<_> = (0..=data.len())
                                .filter_map(|pos| {
                                    let initial = [Some(pos..pos), None, None, None, None];
                                    let winner = paths.first(data, pos, 0, &initial);
                                    check(&re, &pat, data, Order::At(pos), winner.as_ref());
                                    winner
                                })
                                .collect();
                            check(&re, &pat, data, Order::Forward, expected.first());
                            check(&re, &pat, data, Order::Backward, expected.last());
                            cases += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 29_760);
}
