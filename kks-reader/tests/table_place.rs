//! A wrapped table must scroll by visual row, including its rule and gaps.
use kks_reader::clock::VirtualClock;
use kks_reader::document::{Document, Markdown};
use kks_reader::reader::{Command, Reader, View};
use kks_reader::render::{layout, top};

fn table() -> (Reader, String) {
    let word = "漢e\u{301}👩‍💻\u{1b}".repeat(18);
    let source = format!("| Name | Detail |\n| --- | --- |\n| one | {word} |\n| two | tail |");
    let doc = Document::new("table.md", source.into_bytes(), &Markdown);
    let mut r = Reader::new(doc, Box::new(VirtualClock::default()), 6, 32);
    r.view = View::Original;
    (r, word)
}

#[test]
fn each_table_line_can_be_held() {
    let (mut r, _) = table();
    let l = layout(&r, r.view, &r.now());
    assert!(l.items[0].row_src.len() >= 7);
    r.apply(Command::Top);
    for line in 0..l.items[0].row_src.len() {
        assert_eq!(top(&r, r.view, &l), line);
        r.apply(Command::LineDown);
    }
    for line in (0..l.items[0].row_src.len() - 1).rev() {
        r.apply(Command::LineUp);
        assert_eq!(top(&r, r.view, &l), line);
    }
}

#[test]
fn continued_cells_keep_their_own_bytes_and_place() {
    let (mut r, word) = table();
    let l = layout(&r, r.view, &r.now());
    let item = &l.items[0];
    let start = "| Name | Detail |\n| --- | --- |\n| one | ".len();
    let mut at = start;
    let mut count = 0;
    for tok in item
        .toks
        .iter()
        .filter(|t| (start..start + word.len()).contains(&t.src.start))
    {
        assert_eq!(tok.src.start, at);
        let raw = &word[at - start..tok.src.end - start];
        assert_eq!(
            &item.bytes[tok.out.clone()],
            raw.replace('\u{1b}', "␛").as_bytes()
        );
        assert!(!raw.starts_with(['\u{301}', '\u{200d}', '💻']));
        at = tok.src.end;
        count += 1;
    }
    assert!(count >= 3);
    assert_eq!(at, start + word.len());
    r.apply(Command::Top);
    for _ in 0..4 {
        r.apply(Command::LineDown);
    }
    let held = r.views[r.view.index()].anchor.offset;
    assert!(held > start && held < at);
    r.cols = 60;
    let wide = layout(&r, r.view, &r.now());
    let row = top(&r, r.view, &wide);
    assert!(
        wide.items[0]
            .toks
            .iter()
            .any(|t| t.row == row && t.src.contains(&held))
    );
}
