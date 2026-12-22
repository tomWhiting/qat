use super::{Label, Line, cell, content_width};

fn field(data: &[u8], width: usize, more: bool) -> String {
    let mut out = Vec::new();
    cell(&mut out, data, width, more).expect("paint field");
    let result = String::from_utf8(out).expect("valid UTF-8");
    assert!(!result.chars().any(char::is_control));
    result
}

#[test]
fn fields_never_emit_raw_controls_or_style_changes() {
    assert_eq!(
        field(b"\x1b[0;31m\r\n\t\0\x7f\xff", 22, false),
        "^[[0;31m\\r\\n\\t^@^?\\xff"
    );
    assert_eq!(
        field("\u{9b}\u{202e}\u{2028}\u{2029}".as_bytes(), 6, false),
        "??\\n\\n"
    );
    for byte in u8::MIN..=u8::MAX {
        for width in 0..=6 {
            let text = field(&[b'x', byte], width, false);
            assert_eq!(text.chars().count(), width);
        }
    }
}

#[test]
fn fields_preserve_complete_units_at_the_byte_and_column_limits() {
    assert_eq!(field(b"abc", 3, false), "abc");
    assert_eq!(field(b"abc", 3, true), "ab…");
    assert_eq!(field(b"abcd", 3, false), "ab…");
    assert_eq!(field(b"", 3, true), "…  ");
    assert_eq!(field(b"", 129, false), " ".repeat(129));
    assert_eq!(field("界".as_bytes(), 1, false), "…");
    assert_eq!(field("e\u{301}".as_bytes(), 1, false), "e\u{301}");
    assert_eq!(field("\u{301}a".as_bytes(), 2, false), "?a");
    assert_eq!(field(b"a\xe7\x95", 9, false), "a\\xe7\\x95");
    assert_eq!(field(b"a\xe7\x95", 9, true), "a…       ");
    assert_eq!(field(b"\xe7!", 6, true), "\\xe7!…");
    let mut short = std::io::Cursor::new([0; 2]);
    assert!(cell(&mut short, b"ok", 3, false).is_err());
}

#[test]
fn field_clipping_matches_independent_whole_unit_reference() {
    let units: &[(&[u8], &str, usize)] = &[
        (b"x", "x", 1),
        (b"\n", "\\n", 2),
        (b"\t", "\\t", 2),
        (b"\x1b", "^[", 2),
        (b"\xff", "\\xff", 4),
        ("界".as_bytes(), "界", 2),
        ("e\u{301}".as_bytes(), "e\u{301}", 1),
        ("👩🏽‍💻".as_bytes(), "👩🏽‍💻", 2),
        ("🇦🇺".as_bytes(), "🇦🇺", 2),
    ];
    for &a in units {
        for &b in units {
            for &c in units {
                let data = [a.0, b.0, c.0].concat();
                for width in 0..=13 {
                    for more in [false, true] {
                        let clipped = more || a.2 + b.2 + c.2 > width;
                        let mut remaining = width.saturating_sub(usize::from(clipped));
                        let mut text = String::new();
                        for (_, unit, columns) in [a, b, c] {
                            if columns > remaining {
                                break;
                            }
                            text.push_str(unit);
                            remaining -= columns;
                        }
                        if clipped && width != 0 {
                            text.push('…');
                        }
                        text.push_str(&" ".repeat(remaining));
                        assert_eq!(field(&data, width, more), text, "{data:?} {width} {more}");
                    }
                }
            }
        }
    }
}

#[test]
fn selection_respects_ascii_edges_wraps_clipping_and_gutters() {
    let mut line = Line::plain(b"abcdefghi", 8, Label::Number(1));
    line.select(1..8);
    assert_eq!(
        painted(&line, 0, 3),
        b"\x1b[3;1H   1 a\x1b[7mbc\x1b[27m\x1b[4;1H     \x1b[7mdef\x1b[27m\x1b[5;1H     \x1b[7mgh\x1b[27mi"
    );
    assert_eq!(painted(&line, 1, 1), b"\x1b[3;1H     \x1b[7mdef\x1b[27m");
    assert_eq!(line.offset(1), 3);
    assert_eq!(line.row(7), 2);
    let mut stream = Vec::new();
    line.paint_stream(&mut stream).expect("stream");
    assert_eq!(stream, b"   1 abc\n     def\n     ghi");
    let mut appended = Vec::new();
    assert_eq!(
        line.append_stream(&mut appended, None, 3).expect("append"),
        Some((3, 3))
    );
    assert_eq!(appended, stream);
}

#[test]
fn clipped_selection_replays_style_after_the_gutter() {
    let mut line = Line::new(b"\x1b[0;31mabcdefg\x1b[0m", 8, Label::Number(42));
    line.select(8..13);
    assert_eq!(
        painted(&line, 1, 1),
        b"\x1b[3;1H     \x1b[0;31m\x1b[7mdef\x1b[27m\x1b[0m"
    );
    assert_eq!(painted(&line, 2, 1), b"\x1b[3;1H     \x1b[0;31mg\x1b[0m");
}

#[test]
fn selection_uses_styled_offsets_and_survives_resets() {
    let mut line = Line::new(b"ab\x1b[0;31mcd\x1b[0mef", 10, Label::Off);
    line.select(1..16);
    assert_eq!(
        painted(&line, 0, 1),
        b"\x1b[3;1Ha\x1b[7mb\x1b[27m\x1b[0;31m\x1b[7mcd\x1b[27m\x1b[0m\x1b[7me\x1b[27mf"
    );
    line.select(2..9);
    assert_eq!(painted(&line, 0, 1), b"\x1b[3;1Hab\x1b[0;31mcd\x1b[0mef");
}

#[test]
fn selection_keeps_control_replacements_and_unicode_units_intact() {
    let mut line = Line::plain(b"a\t\x1b\xffb", 20, Label::Off);
    line.select(1..4);
    assert_eq!(
        painted(&line, 0, 1),
        b"\x1b[3;1Ha\x1b[7m       ^[\\xff\x1b[27mb"
    );
    let mut line = Line::plain("a界b".as_bytes(), 5, Label::Off);
    line.select(2..3);
    assert_eq!(
        painted(&line, 0, 1),
        "\x1b[3;1Ha\x1b[7m界\x1b[27mb".as_bytes()
    );
    line.select(2..2);
    assert_eq!(painted(&line, 0, 1), "\x1b[3;1Ha界b".as_bytes());
}

#[test]
fn prompt_suffix_preserves_display_units_and_rejects_controls() {
    for (text, width, want) in [
        ("abc", 2, "bc"),
        ("e\u{301}x", 1, "x"),
        ("e\u{301}x", 2, "e\u{301}x"),
        ("x界", 1, ""),
        ("x界", 2, "界"),
        ("x👩🏽‍💻", 2, "👩🏽‍💻"),
        ("a🇦🇺", 1, ""),
        ("a\u{301}", 0, ""),
        ("\u{301}a", 5, "a"),
        ("a\x1b[2J", 5, "[2J"),
        ("a\u{9b}x", 5, "x"),
        ("a\tb\nc", 9, "c"),
        ("a\u{202e}b", 9, "b"),
    ] {
        assert_eq!(super::suffix(text, width), want, "{text:?} {width}");
    }
}

fn painted(line: &Line<'_>, skip: usize, max_rows: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let n = line.paint(&mut out, skip, 3, max_rows).expect("paint");
    assert_eq!(n, line.count().saturating_sub(skip).min(max_rows));
    out
}

fn preview(text: &[u8], width: usize, limit: usize, more: bool, rows: &[&str]) {
    use std::fmt::Write;
    let line = Line::plain(text, width, Label::Off).with_breaks();
    let mut out = Vec::new();
    let n = line
        .paint_preview(&mut out, 3, limit, more)
        .expect("preview");
    let mut expected = String::new();
    for (i, row) in rows.iter().enumerate() {
        write!(expected, "\x1b[{};1H{row}", i + 3).expect("expected frame");
    }
    assert_eq!(n, rows.len());
    assert_eq!(String::from_utf8(out).expect("valid UTF-8"), expected);
}

#[test]
fn previews_mark_only_omissions_and_preserve_blank_lines() {
    preview(b"abc", 2, 0, true, &[]);
    preview(b"", 8, 1, false, &[""]);
    preview(b"", 8, 1, true, &["…"]);
    preview(b"abcdef", 3, 2, false, &["abc", "def"]);
    preview(b"abcdefg", 3, 2, false, &["abc", "de…"]);
    preview(b"abcdef", 3, 3, true, &["abc", "de…"]);
    preview(b"abcd", 3, 2, true, &["abc", "d…"]);
    preview(b"\nabc\n\n", 3, 4, false, &["", "abc", "", ""]);
    preview(b"\nabc\n\n", 3, 3, false, &["", "abc", "…"]);
    preview(b"abc\n", 3, 1, false, &["ab…"]);
    preview(b"\nx\nz", 3, 2, false, &["", "x…"]);
    preview(b"a\tb", 4, 1, false, &["a  …"]);
    preview(b"a\tb", 4, 2, false, &["a   ", "b"]);
}

#[test]
fn preview_clipping_never_splits_display_units_or_forwards_controls() {
    preview("a界".as_bytes(), 3, 1, false, &["a界"]);
    preview("a界b".as_bytes(), 3, 1, false, &["a…"]);
    preview("a界b".as_bytes(), 2, 1, false, &["a…"]);
    preview("👩🏽‍💻".as_bytes(), 1, 1, false, &["?"]);
    preview("a👩🏽‍💻".as_bytes(), 2, 2, true, &["a", "…"]);
    preview("e\u{301}".as_bytes(), 1, 1, false, &["e\u{301}"]);
    preview("e\u{301}x".as_bytes(), 1, 1, false, &["…"]);
    preview(
        b"\x1b[0;31m\r\0\x7f\x9b\xff",
        24,
        1,
        false,
        &["^[[0;31m^M^@^?\\x9b\\xff"],
    );
    preview(b"a\x1bb", 3, 1, false, &["a…"]);
    preview(b"a\xffz", 5, 1, false, &["a…"]);
    preview(b"a\xe7\x95", 9, 1, false, &["a\\xe7\\x95"]);
    preview(b"a\xe7\x95", 9, 1, true, &["a…"]);
    preview(b"\xe7!", 6, 1, true, &["\\xe7!…"]);
    let mut line = Line::new(b"\x1b[0;31mred", 20, Label::Off);
    line.select(0..10);
    let mut out = Vec::new();
    line.paint_preview(&mut out, 1, 1, false).expect("preview");
    assert_eq!(out, b"\x1b[1;1H^[[0;31mred");
}

#[test]
fn complete_previews_match_plain_paint_for_all_single_byte_values() {
    for b in u8::MIN..=u8::MAX {
        let text = [b'a', b, b'b', b'\n', b, b'c'];
        for width in 0..=8 {
            let line = Line::plain(&text, width, Label::Off).with_breaks();
            let mut out = Vec::new();
            let n = line
                .paint_preview(&mut out, 3, line.count(), false)
                .expect("preview");
            assert_eq!(n, line.count());
            assert_eq!(out, painted(&line, 0, n));
        }
    }
}

#[test]
fn previews_reject_unrepresentable_rows_and_propagate_write_failures() {
    let line = Line::plain(b"abc", 1, Label::Off);
    assert!(
        line.paint_preview(&mut std::io::sink(), 0, 1, true)
            .is_err()
    );
    assert!(
        line.paint_preview(&mut std::io::sink(), usize::MAX, 2, false)
            .is_err()
    );
    // The cursor fits, the ellipsis does not.
    let mut tiny = std::io::Cursor::new([0; 8]);
    assert!(line.paint_preview(&mut tiny, 1, 1, false).is_err());
}

#[test]
fn printable_ascii_agrees_with_a_fixed_slice_reference() {
    for n in 0..=73 {
        for width in 1..=20 {
            let text = &[b'a'; 73][..n];
            let line = Line::plain(text, width, Label::Off);
            assert_eq!(line.count(), n.div_ceil(width).max(1));
            for row in 0..line.count() {
                assert_eq!(line.offset(row), row * width);
                assert_eq!(line.row(row * width), row);
                assert_eq!(line.count_up_to(row), row);
            }
            assert_eq!(line.offset(line.count()), n);
            assert_eq!(line.row(n), line.count() - 1);
            assert_eq!(line.count_up_to(n + 1), line.count());
        }
    }
}

#[test]
fn clipped_paint_restores_style_after_the_margin() {
    let line = Line::new(b"\x1b[0;31mabcdefg\x1b[0m", 8, Label::Number(42));
    assert_eq!(line.count(), 3);
    assert_eq!(painted(&line, 0, 1), b"\x1b[3;1H  42 \x1b[0;31mabc\x1b[0m");
    assert_eq!(
        painted(&line, 1, 2),
        b"\x1b[3;1H     \x1b[0;31mdef\x1b[0m\x1b[4;1H     \x1b[0;31mg\x1b[0m"
    );
    assert_eq!(painted(&line, 0, 0), b"");
    assert_eq!(painted(&line, 3, 1), b"");
    assert_eq!(line.row(line.offset(1)), 1);
}

#[test]
fn numbering_keeps_the_selected_byte_in_view() {
    let text = b"abcde0123456789";
    let narrow = Line::plain(text, 8, Label::Unknown);
    let wide = Line::plain(text, 8, Label::Off);
    let anchor = wide.offset(1);
    assert_eq!(narrow.row(anchor), 2);
    assert_eq!(narrow.offset(2), 6);
    assert_eq!(wide.row(anchor), 1);
    assert_eq!(painted(&narrow, 0, 1), b"\x1b[3;1H   ? abc");
}

#[test]
fn blank_rows_tabs_and_tiny_margins() {
    assert_eq!(
        painted(&Line::plain(b"", 8, Label::Number(2)), 0, 1),
        b"\x1b[3;1H   2 "
    );
    let next = Line::plain(b"a\tb", 8, Label::Continuation(2));
    assert_eq!(painted(&next, 0, 2), b"\x1b[3;1H     a  \x1b[4;1H     b");
    assert_eq!(content_width(1, Label::Number(u64::MAX)), 1);
    assert_eq!(
        painted(&Line::plain(b"a", 3, Label::Number(123)), 0, 1),
        b"\x1b[3;1H? a"
    );
    assert_eq!(
        painted(&Line::plain(b"x", 22, Label::Number(u64::MAX)), 0, 1),
        b"\x1b[3;1H18446744073709551615 x"
    );
}

#[test]
fn controls_invalid_bytes_and_malformed_sgr_stay_inert() {
    let line = Line::plain(b"\x1b[0;3m\r\x00\x7f\x9b\xff", 40, Label::Off);
    assert_eq!(painted(&line, 0, 2), b"\x1b[3;1H^[[0;3m^M^@^?\\x9b\\xff");
    let line = Line::new(b"\x1b[0;2J\x1b]8;link\x07", 40, Label::Off);
    assert_eq!(painted(&line, 0, 1), b"\x1b[3;1H^[[0;2J^[]8;link^G");
}

#[test]
fn combining_wide_and_emoji_units_preserve_byte_anchors() {
    let line = Line::plain("ab\u{301}界👩🏽‍💻🇦🇺".as_bytes(), 2, Label::Off);
    assert_eq!(line.count(), 4);
    assert_eq!(line.offset(1), 4);
    assert_eq!(line.offset(2), 7);
    assert_eq!(line.offset(3), 22);
    assert_eq!(painted(&line, 2, 1), "\x1b[3;1H👩🏽‍💻".as_bytes());
    assert_eq!(
        painted(&Line::plain("界".as_bytes(), 1, Label::Off), 0, 1),
        b"\x1b[3;1H?"
    );
}

#[test]
fn malformed_geometry_and_writes_fail_explicitly() {
    let line = Line::plain(b"ab", 1, Label::Off);
    assert!(line.paint(&mut std::io::sink(), 0, 0, 1).is_err());
    assert!(line.paint(&mut std::io::sink(), 0, usize::MAX, 2).is_err());
    let mut tiny = std::io::Cursor::new([0; 2]);
    assert!(line.paint(&mut tiny, 0, 1, 1).is_err());
    assert!(Label::Number(1).write(&mut tiny, 22, false).is_err());
}

#[test]
fn scrollback_omits_cursor_motion_and_final_line_ending() {
    let line = Line::new(b"\x1b[0;31mabcde\x1b[0m", 8, Label::Number(7));
    let mut out = Vec::new();
    line.paint_stream(&mut out).expect("paint scrollback");
    assert_eq!(out, b"   7 \x1b[0;31mabc\x1b[0m\n     \x1b[0;31mde\x1b[0m");
    out.clear();
    let line = Line::plain(b"short", 5, Label::Off);
    line.paint_stream(&mut out).expect("paint short line");
    assert_eq!(out, b"short");
}

#[test]
fn hits_follow_painted_cells_across_wrap_and_breaks() {
    let line = Line::new("ab\x1b[0;31m界\tc\nz".as_bytes(), 10, Label::Number(1)).with_breaks();
    assert_eq!(line.hit(0, 4), None);
    assert_eq!(line.hit(0, 6), Some(1..2));
    for col in 7..=8 {
        assert_eq!(line.hit(0, col), Some(9..12));
    }
    assert_eq!(line.hit(0, 9), Some(12..13));
    assert_eq!(line.hit(0, 10), None);
    assert_eq!(line.hit(1, 5), Some(13..14));
    assert_eq!(line.hit(1, 6), None);
    assert_eq!(line.hit(2, 5), Some(15..16));
    assert_eq!(line.hit(3, 5), None);
    let raw = Line::plain(b"\t\x01\xff", 16, Label::Off);
    for col in 0..14 {
        let byte = usize::from(col >= 8) + usize::from(col >= 10);
        assert_eq!(raw.hit(0, col), Some(byte..byte + 1));
    }
    let narrow = Line::plain("界a\u{301}b".as_bytes(), 1, Label::Off);
    assert_eq!(narrow.hit(0, 0), Some(0..3));
    assert_eq!(narrow.hit(1, 0), Some(3..4));
    assert_eq!(narrow.hit(2, 0), Some(6..7));
    assert_eq!(raw.hit(usize::MAX, usize::MAX), None);
}

#[test]
fn word_wrap_keeps_source_offsets_styles_and_wide_cells() {
    let mut line = Line::plain(b"one two three", 10, Label::Off).with_word_wrap();
    assert_eq!(line.offset(1), 8);
    assert_eq!(line.hit(1, 0), Some(8..9));
    assert_eq!(line.hit(0, 9), None);
    line.select(9..11);
    assert_eq!(painted(&line, 1, 1), b"\x1b[3;1Ht\x1b[7mhr\x1b[27mee");
    let tab = Line::plain(b"column\tvalue", 10, Label::Off).with_word_wrap();
    assert_eq!(tab.hit(1, 0), Some(7..8));
    let wide = Line::new("ab \x1b[0;31m界界".as_bytes(), 6, Label::Off).with_word_wrap();
    assert_eq!(wide.hit(1, 1), Some(10..13));
    for (source, expected) in [
        ("four next", "four\nnext"),
        ("a bb ccc", "a bb\nccc"),
        ("abcdefghi", "abcd\nefgh\ni"),
        ("ab cd\nef", "ab \ncd\nef"),
    ] {
        let line = Line::plain(source.as_bytes(), 4, Label::Off)
            .with_breaks()
            .with_word_wrap();
        let mut out = Vec::new();
        line.paint_stream(&mut out).expect("paint wrapped text");
        assert_eq!(out, expected.as_bytes());
    }
}
