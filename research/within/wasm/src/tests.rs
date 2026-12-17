use super::*;

fn sheet(s: &str, q: &str) -> Sheet {
    let mut d = Sheet {
        text: s.encode_utf16().collect(),
        query: q.encode_utf16().collect(),
        ..Sheet::default()
    };
    d.index();
    d.search();
    d
}

#[test]
fn literal_offsets_match_native_text() {
    let text = "🚲 café\n\naaaaabaabaaba🚲\n";
    for q in [
        "🚲", "café", "a", "aa", "aaba", "aaab", "cafe", "abaaba", "\n",
    ] {
        let d = sheet(text, q);
        let reference = text
            .match_indices(q)
            .map(|(i, _)| text[..i].encode_utf16().count());
        assert!(d.matches.into_iter().eq(reference));
        for i in 0..=d.text.len() {
            assert_eq!(
                d.starts.partition_point(|&at| at <= i) - 1,
                d.text[..i].iter().filter(|&&c| c == 10).count()
            );
        }
        assert_eq!(d.starts.last(), Some(&d.text.len()));
    }
    let empty = sheet("", "");
    assert_eq!(empty.starts, [0]);
    assert!(empty.matches.is_empty());
}

#[test]
fn both_ends_and_the_inverse_survive_the_trip() {
    for count in [1, 2, 26, 534, 100_000] {
        for held in [0, count / 2, count - 1] {
            let scroll = (held as f32 * HEIGHT - 200.).max(0.);
            for distance in [0., 0.1, 0.5, 0.95, 1.] {
                let v = View::at(count, held, scroll, 650., distance);
                if distance == 1. {
                    assert!(v.y(0) >= PAD - 0.001 && v.y(count) <= 650. - PAD + 0.001);
                }
                for i in [0, held / 2, held, (held + count) / 2, count - 1] {
                    let mid = (v.y(i) + v.y(i + 1)) * 0.5;
                    assert_eq!(v.hit(mid, count), i);
                    let live = v.inspect(i, 650.);
                    assert_eq!(live.hit(live.top + HEIGHT / 2., count), i);
                    for j in [0, i, held, count - 1] {
                        assert!(live.y(j + 1) > live.y(j));
                        assert_eq!(live.towards(scroll, 0.).y(j), live.y(j));
                        assert_eq!(
                            live.towards(scroll, 1.).y(j),
                            PAD + j as f32 * HEIGHT - scroll
                        );
                        if distance == 1. {
                            assert!((live.y(j) - v.y(j)).abs() <= HEIGHT + 0.01);
                        }
                    }
                }
            }
        }
    }
}

fn screen() -> Screen {
    Screen {
        width: 800.,
        height: 600.,
        left: 0.,
        cell: 8.,
        selection: (0, 0),
    }
}

#[test]
#[expect(
    clippy::disallowed_types,
    reason = "Capture a real frame for comparison with the source ranges"
)]
fn strokes_keep_indentation_tabs_and_word_gaps() {
    let d = sheet("line\n  aa\tbbb  c", "");
    let mut out = Vec::new();
    screen().paint(&d, View::at(2, 0, 0., 600., 1.), &mut out);
    let runs = out.iter().filter(|m| m[0] == 1.).map(|m| (m[3], m[5]));
    assert!(runs.eq([(28., 16.), (76., 24.), (116., 8.)]));
}

#[test]
#[expect(
    clippy::disallowed_types,
    reason = "Inspect the Wasm draw buffer at two extreme aspect ratios"
)]
fn large_inputs_keep_a_small_draw_batch() {
    let mut d = sheet(&"ab\n".repeat(100_000), "x");
    d.text[23456 * 3] = 120;
    d.search();
    let mut out = Vec::new();
    screen().paint(&d, View::at(d.starts.len(), 0, 0., 600., 1.), &mut out);
    assert!(out.len() < 1250);
    assert!(out.iter().flatten().all(|n| n.is_finite()));
    assert_eq!(out.iter().filter(|m| m[0] == 2.).count(), 1);
    let long = sheet(&"a".repeat(1_000_000), "a");
    for left in [0., 500_000.] {
        Screen { left, ..screen() }.paint(&long, View::at(1, 0, 0., 600., 0.), &mut out);
        assert!(out.len() < 110);
        let run = out.iter().find(|m| m[0] == 0.).unwrap();
        assert!(run[2] - run[1] <= 104.);
    }
}

#[test]
fn return_range_moves_only_with_unambiguous_edits() {
    assert_eq!(rebase(10, 20, 0, 4, -4), 6);
    assert_eq!(rebase(10, 20, 10, 10, 3), 13);
    assert_eq!(rebase(10, 20, 20, 20, 3), 10);
    assert_eq!(rebase(10, 20, 8, 11, 0), -1);
}
