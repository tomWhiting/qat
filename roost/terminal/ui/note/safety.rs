//! Drive the actual editor, with an in-memory host and controlled save replies.
use super::{tests::loaded, *};

const ESC: Input = Input::Key(Key::Escape, Mods::NONE);
const UNDO: Input = Input::Key(Key::F(7), Mods::NONE);
const REDO: Input = Input::Key(Key::F(8), Mods::NONE);

fn view() -> View {
    let (conn, peer) = UnixStream::pair().unwrap();
    wire::write(&peer, "touchstone").unwrap();
    wire::write(
        &peer,
        "1\t0\tfalse\t\t\t2\tproject\tfiles\0ready\tthread\tmodel\ttitle\t\tagent\0\0",
    )
    .unwrap();
    peer.shutdown(std::net::Shutdown::Write).unwrap();
    let mut v = initial_view(
        Endpoint {
            cwd: std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/swarm-note"),
            lane: "touchstone.sock",
            stamp: "fixture".into(),
        },
        conn,
        Some(1),
        false,
        Default::default(),
        false,
        &bindings::Keys::parse("").unwrap(),
    )
    .unwrap();
    v.note = Some(Box::new(loaded()));
    v
}

fn submit(n: &mut Note, copy: bool) {
    n.undo.typing = false;
    n.pending = Some(Pending::Save {
        text: n.draft.text.clone(),
        copy,
    });
}

fn replace(n: &mut Note, text: &str) {
    n.key(Input::Byte(0));
    let mut decoder = Decoder::new();
    decoder.feed_all(b"\x1b[200~", |i| n.key(i));
    decoder.feed_all(text.as_bytes(), |i| n.key(i));
    decoder.feed_all(b"\x1b[201~", |i| n.key(i));
}

#[test]
fn replayed_save_receipt_cannot_make_unsaved_text_disposable() {
    let mut v = view();
    let n = v.note.as_mut().unwrap();
    let original = n.revision.clone();
    replace(n, "東京\t🐦‍🔥\r\n/new  ");
    submit(n, false);
    v.note_key(ESC);
    let n = v.note.as_mut().unwrap();
    n.complete(Ok(format!("Saved {original}\n")));
    v.note_key(ESC);
    let n = v.note.as_ref().expect("one Esc discarded an unsaved edit");
    assert_eq!(n.base, b"initial");
    assert_eq!(n.draft.text, "東京\t🐦‍🔥\r\n/new  ".as_bytes());
    assert!(n.discard);
    v.note_key(ESC);
    assert!(v.note.is_none());
}

#[test]
fn identical_revision_is_valid_only_for_an_unchanged_in_place_save() {
    let mut n = loaded();
    let id = n.revision.clone();
    submit(&mut n, false);
    n.key(Input::Byte(b'!'));
    n.complete(Ok(format!("Saved {id}")));
    assert!(n.status.contains("more edits not saved"));
    n.key(UNDO);
    submit(&mut n, false);
    n.complete(Ok(format!("Saved {}", "a".repeat(40))));
    assert_eq!(n.revision, id);
    assert!(n.status.contains("unconfirmed"));
    submit(&mut n, true);
    n.complete(Ok(format!("Saved {id}")));
    assert!(n.status.contains("unconfirmed"));
    let copy = "c".repeat(40);
    submit(&mut n, true);
    n.complete(Ok(format!("Saved {copy}")));
    assert_eq!(n.revision, copy);
    assert!(n.status.contains("Saved copy"));
}

#[test]
fn pasting_the_same_selection_does_not_destroy_redo() {
    let mut n = loaded();
    let before = "e\u{301} 🐦‍🔥\t\r\n  ";
    replace(&mut n, before);
    replace(&mut n, "only copy of this edit");
    n.key(UNDO);
    assert_eq!(n.draft.text, before.as_bytes());
    replace(&mut n, before);
    assert!(!n.selection.selected());
    n.key(REDO);
    assert_eq!(n.draft.text, b"only copy of this edit");
}

#[test]
fn identical_full_note_paste_does_not_evict_the_real_edit() {
    let mut n = loaded();
    let text = "🌋".repeat(PROMPT / 4);
    replace(&mut n, &text);
    replace(&mut n, &text);
    n.key(UNDO);
    assert!(!n.dirty());
    n.key(REDO);
    assert_eq!(n.draft.text, text.as_bytes());

    // One real replacement exhausts the full 256 KiB, in either direction.
    let other = "é".repeat(PROMPT / 2);
    replace(&mut n, &other);
    n.key(UNDO);
    n.key(UNDO);
    assert_eq!(n.draft.text, text.as_bytes());
    n.key(REDO);
    assert_eq!(n.draft.text, other.as_bytes());
}

#[test]
fn reviewing_after_escape_requires_fresh_discard_confirmation() {
    let mut v = view();
    v.pointer.h = 8;
    replace(v.note.as_mut().unwrap(), "one\ntwo\nthree\nfour\nfive\nsix");
    v.note_key(ESC);
    v.note_key(Input::Key(Key::PageUp, Mods::NONE));
    v.note_key(ESC);
    assert!(v.note.is_some(), "scrolling left discard armed");
    v.note_key(ESC);
    assert!(v.note.is_none());
}

#[test]
fn a_broken_escape_must_not_open_an_editable_prefix() {
    let id = loaded().revision;
    let mut n = Note::opening("thread".into());
    n.complete(Ok(format!(
        r#"{{"revision":"{id}","text":"before\ud800after"}}"#
    )));
    assert!(n.revision.is_empty(), "opened {:?}", n.draft.text);
    let mut n = Note::opening("thread".into());
    n.complete(Ok(format!(r#"{{"revision":"{id}\udfff","text":"ok"}}"#)));
    assert!(n.revision.is_empty());
    let mut n = Note::opening("thread".into());
    n.complete(Ok(format!(
        r#"{{"revision":"{id}","text":"before\ud83c\udf0bafter"}}"#
    )));
    assert_eq!(n.draft.text, "before🌋after".as_bytes());
}

#[test]
fn ambiguous_load_cannot_choose_the_wrong_text_or_revision() {
    let id = loaded().revision;
    for extra in [r#""t\u0065xt":"other""#, r#""revision":"HEAD""#] {
        let mut n = Note::opening("thread".into());
        n.complete(Ok(format!(r#"{{"revision":"{id}","text":"ok",{extra}}}"#)));
        assert!(n.revision.is_empty(), "accepted {extra}");
    }
}

#[test]
fn editing_after_a_conflict_cancels_the_visible_discard_warning() {
    let mut v = view();
    let n = v.note.as_mut().unwrap();
    n.key(Input::Byte(b'!'));
    submit(n, false);
    n.complete(Err(io::Error::other("Note changed")));
    let render = |v: &mut View| {
        let mut frame = Vec::new();
        v.paint(
            qat_view::rows::Addressed(&mut frame),
            Size { rows: 8, cols: 80 },
            true,
        )
        .unwrap();
        String::from_utf8(frame).unwrap()
    };
    v.note_key(ESC);
    assert!(render(&mut v).contains("Esc again"));
    v.note_key(Input::Byte(b'?'));
    let frame = render(&mut v);
    assert!(!frame.contains("Esc again"), "{frame}");
    assert!(frame.contains("[Save a copy]"));
    v.note_key(ESC);
    assert!(v.note.is_some());
}

#[test]
fn a_late_clipboard_result_cannot_hide_an_unconfirmed_save() {
    let mut n = loaded();
    n.copying = Some("Copied saved ID");
    n.key(Input::Byte(b'!'));
    submit(&mut n, false);
    n.complete(Ok("Saved HEAD".into()));
    n.copied(&Ok(String::new()));
    assert!(n.status.contains("unconfirmed"), "{}", n.status);
}

#[test]
fn identical_retyping_does_not_join_an_earlier_undo_group() {
    let mut n = loaded();
    n.key(Input::Byte(b'a'));
    n.key(Input::Key(Key::Left, Mods::SHIFT));
    n.key(Input::Byte(b'a'));
    n.key(Input::Byte(b'b'));
    n.key(UNDO);
    assert_eq!(n.draft.text, b"initiala");
}

#[test]
fn undo_while_saving_keeps_the_submitted_paste_as_base() {
    let mut v = view();
    v.drafts.get_mut(&1).unwrap().edit(Input::Byte(b'x'));
    let mut keys = bindings::Keys::parse("").unwrap();
    let text = "🐦‍🔥\r\n/longhand edit same  ";
    for b in format!("\0\x1b[200~{text}\x1b[201~").bytes() {
        for input in keys.feed(b, false) {
            v.note_key(input);
        }
    }
    let n = v.note.as_mut().unwrap();
    assert_eq!(n.draft.text, text.as_bytes());
    submit(n, false);
    v.note_key(UNDO);
    v.note_key(ESC);
    let n = v.note.as_mut().unwrap();
    let id = "b".repeat(40);
    n.complete(Ok(format!("Saved {id}")));
    assert_eq!(n.base, text.as_bytes());
    assert_eq!(n.revision, id);
    assert_eq!(n.draft.text, b"initial");
    assert!(n.dirty());
    v.note_key(REDO);
    v.note_key(ESC);
    assert!(v.note.is_none());
    assert_eq!(v.drafts[&1].text, b"x");
    assert!(v.jobs.is_empty());
}

#[test]
fn load_budget_counts_decoded_bytes_and_never_keeps_an_overflow_prefix() {
    let id = loaded().revision;
    let text = "x".repeat(PROMPT - 4);
    for suffix in ["", "!"] {
        let mut n = Note::opening("thread".into());
        n.complete(Ok(format!(
            r#"{{"revision":"{id}","text":"{text}\ud83c\udf0b{suffix}"}}"#
        )));
        if suffix.is_empty() {
            assert_eq!(n.draft.text.len(), PROMPT);
            assert!(n.draft.text.ends_with("🌋".as_bytes()));
        } else {
            assert!(n.revision.is_empty());
            assert!(n.draft.text.is_empty());
        }
    }
}

#[test]
fn undo_and_redo_keep_the_last_128_real_changes() {
    let mut n = loaded();
    for _ in 0..129 {
        n.key(Input::Byte(13));
    }
    for _ in 0..129 {
        n.key(UNDO);
    }
    assert_eq!(n.draft.text, b"initial\n");
    for _ in 0..129 {
        n.key(REDO);
    }
    assert_eq!(
        n.draft.text,
        format!("initial{}", "\n".repeat(129)).as_bytes()
    );
}

fn mouse_view() -> View {
    let mut v = view();
    v.pointer.w = 40;
    v.pointer.h = 8;
    v.pointer.bar = v.note.as_ref().unwrap().footer();
    v
}

fn drag(v: &mut View, kind: MouseKind, col: u16) {
    v.note_mouse(Mouse {
        kind,
        button: Button::Left,
        mods: Mods::NONE,
        col,
        row: 2,
    });
}

#[test]
fn delete_during_drag_removes_only_the_highlighted_bytes() {
    for (from, to, delete) in [
        (5, 7, Input::Key(Key::Delete, Mods::NONE)),
        (7, 5, Input::Byte(127)),
    ] {
        let mut v = mouse_view();
        let text = "a界e\u{301}z";
        replace(v.note.as_mut().unwrap(), text);
        drag(&mut v, MouseKind::Press, from);
        drag(&mut v, MouseKind::Motion, to);
        let n = v.note.as_ref().unwrap();
        assert_eq!(n.selection.draft(&n.draft.text), Some(1..text.len() - 1));
        v.note_key(delete);
        drag(&mut v, MouseKind::Release, to);
        let n = v.note.as_mut().unwrap();
        assert_eq!(n.draft.text, b"az");
        assert_eq!(n.draft.caret, 1);
        assert!(n.selection.draft(&n.draft.text).is_none());
        n.key(UNDO);
        assert_eq!(n.draft.text, text.as_bytes());
        n.key(REDO);
        assert_eq!(n.draft.text, b"az");
    }
}

#[test]
fn dragging_in_padding_does_not_consume_backspace() {
    let mut v = mouse_view();
    drag(&mut v, MouseKind::Press, 15);
    drag(&mut v, MouseKind::Release, 18);
    let n = v.note.as_mut().unwrap();
    assert!(n.selection.draft(&n.draft.text).is_none());
    n.key(Input::Byte(127));
    assert_eq!(n.draft.text, b"initia");
    n.key(UNDO);
    assert!(!n.dirty());
}

#[test]
fn truncated_utf8_does_not_swallow_the_next_typed_scalar() {
    let mut v = view();
    let mut keys = bindings::Keys::parse("").unwrap();
    for (prefix, next) in [(1, "é"), (2, "界"), (3, "🌋")] {
        v.note_key(Input::Byte(0));
        for b in "🌋".bytes().take(prefix).chain(next.bytes()) {
            for input in keys.feed(b, false) {
                v.note_key(input);
            }
        }
        let n = v.note.as_mut().unwrap();
        assert_eq!(n.draft.text, next.as_bytes());
        assert_eq!(n.draft.caret, next.len());
        n.key(UNDO);
        assert!(!n.dirty());
    }
}

#[test]
fn partial_character_cannot_replace_a_later_mouse_selection() {
    let mut v = mouse_view();
    v.note_key(Input::Byte(0xc3));
    drag(&mut v, MouseKind::Press, 5);
    drag(&mut v, MouseKind::Release, 7);
    v.note_key(Input::Byte(0xa9));
    let n = v.note.as_mut().unwrap();
    assert_eq!(n.draft.text, b"initial");
    assert_eq!(n.selection.draft(&n.draft.text), Some(1..4));
    for b in "é".bytes() {
        n.key(Input::Byte(b));
    }
    assert_eq!(n.draft.text, "iéial".as_bytes());
    n.key(UNDO);
    assert!(!n.dirty());
}

fn paint_note(v: &mut View, cols: usize) -> String {
    let mut frame = Vec::new();
    v.paint(
        qat_view::rows::Addressed(&mut frame),
        Size { rows: 8, cols },
        true,
    )
    .unwrap();
    String::from_utf8(frame).unwrap()
}

fn footer(v: &mut View, col: u16) {
    for kind in [MouseKind::Press, MouseKind::Release] {
        v.note_mouse(Mouse {
            kind,
            button: Button::Left,
            mods: Mods::NONE,
            col,
            row: 8,
        });
    }
}

#[test]
fn baseline_is_modal_and_restores_the_wrapped_selection_and_viewport() {
    let mut v = view();
    v.drafts.get_mut(&1).unwrap().edit(Input::Byte(b'x'));
    let n = v.note.as_mut().unwrap();
    n.base = format!("first\n{}\nlast", "界🌋".repeat(90)).into_bytes();
    let text = format!("draft\n{}\nend🌋", "e\u{301}界".repeat(100));
    replace(n, &text);
    n.key(Input::Key(Key::Left, Mods::SHIFT));
    paint_note(&mut v, 24);
    v.note_key(Input::Key(Key::PageUp, Mods::NONE));
    let before = paint_note(&mut v, 24);
    assert!(before.contains("[Actions]"), "{before}");
    let n = v.note.as_ref().unwrap();
    let skip = n.skip;
    assert!(skip > 0 && n.browsing);
    let caret = text.len() - 4;
    assert_eq!(n.draft.caret, caret);
    footer(&mut v, 11);
    assert!(paint_note(&mut v, 24).contains("v Saved"));
    v.note_key(Input::Byte(b'v'));
    let frame = paint_note(&mut v, 24);
    assert!(frame.contains("Read only") && frame.contains("first") && !frame.contains("last"));
    assert!(v.cursor.is_none());
    drag(&mut v, MouseKind::Press, 4);
    drag(&mut v, MouseKind::Release, 8);
    v.note_mouse(Mouse {
        kind: MouseKind::Press,
        button: Button::WheelDown,
        mods: Mods::NONE,
        col: 6,
        row: 2,
    });
    assert!(!paint_note(&mut v, 24).contains("first"));
    for input in [
        Input::Byte(b'!'),
        Input::Byte(13),
        Input::Byte(21),
        Input::Byte(127),
        Input::Key(Key::Delete, Mods::NONE),
        UNDO,
        REDO,
        Input::Byte(19),
        Input::Key(Key::F(4), Mods::NONE),
        Input::Key(Key::F(5), Mods::NONE),
        Input::Byte(25),
        Input::Byte(4),
        Input::PasteStart,
        Input::Pasted(b'x'),
        Input::PasteEnd,
        Input::Key(Key::End, Mods::NONE),
    ] {
        v.note_key(input);
    }
    assert!(paint_note(&mut v, 32).contains("last"));
    v.note_key(Input::Key(Key::PageUp, Mods::NONE));
    assert!(!paint_note(&mut v, 32).contains("last"));
    footer(&mut v, 4);
    assert_eq!(paint_note(&mut v, 24), before);
    let n = v.note.as_ref().unwrap();
    assert_eq!(n.draft.text, text.as_bytes());
    assert_eq!(n.draft.caret, caret);
    assert_eq!(n.selection.draft(&n.draft.text), Some(caret..text.len()));
    assert!(n.browsing && n.skip == skip);
    assert_eq!(v.drafts[&1].text, b"x");
    assert!(v.jobs.is_empty());
    v.note_key(Input::Byte(b'z'));
    v.note_key(UNDO);
    v.note_key(TOGGLE_SAVED);
    v.note_key(ESC);
    v.note_key(REDO);
    assert!(v.note.as_ref().unwrap().draft.text.ends_with(b"endz"));
}

#[test]
fn baseline_uses_only_confirmed_bytes_during_save_and_conflict() {
    let mut v = view();
    let n = v.note.as_mut().unwrap();
    let original = n.revision.clone();
    replace(n, "submitted");
    submit(n, false);
    n.key(Input::Byte(b'!'));
    v.note_key(TOGGLE_SAVED);
    let frame = paint_note(&mut v, 80);
    assert!(frame.contains(&format!("Baseline {original}")) && frame.contains("initial"));
    assert!(!frame.contains("submitted"));
    let id = "a".repeat(40);
    v.note.as_mut().unwrap().complete(Ok(format!("Saved {id}")));
    let frame = paint_note(&mut v, 80);
    assert!(frame.contains(&format!("Baseline {id}")) && frame.contains("submitted"));
    assert!(!frame.contains("submitted!"));
    v.note_key(ESC);
    let n = v.note.as_mut().unwrap();
    assert!(!n.discard && n.dirty());
    submit(n, false);
    v.note_key(TOGGLE_SAVED);
    v.note
        .as_mut()
        .unwrap()
        .complete(Err(io::Error::other("Note changed")));
    v.note_key(Input::Key(Key::F(6), Mods::NONE));
    let frame = paint_note(&mut v, 80);
    assert!(frame.contains("Note changed") && !frame.contains("[Save a copy]"));
    assert!(frame.contains(&format!("Baseline {id}")) && !frame.contains("submitted!"));
    assert!(v.jobs.is_empty());
    v.note_key(TOGGLE_SAVED);
    let frame = paint_note(&mut v, 80);
    assert!(frame.contains("submitted!") && frame.contains("[Save a copy]"));
    v.note_key(ESC);
    v.note_key(TOGGLE_SAVED);
    v.note_key(ESC);
    v.note_key(ESC);
    assert!(v.note.as_ref().unwrap().discard);
}

#[test]
fn baseline_is_absent_until_first_save_is_confirmed() {
    let mut v = view();
    v.note = Some(Box::new(Note {
        fresh: true,
        ..Note::default()
    }));
    v.note_key(Input::Byte(b'x'));
    v.note_key(Input::Byte(0));
    v.note_key(TOGGLE_SAVED);
    let frame = paint_note(&mut v, 80);
    assert!(frame.contains("No saved revision") && !frame.contains("[View saved]"));
    let n = v.note.as_mut().unwrap();
    assert_eq!(n.selection.draft(&n.draft.text), Some(0..1));
    submit(n, false);
    v.note_key(TOGGLE_SAVED);
    assert!(!paint_note(&mut v, 80).contains("Read only"));
    v.note
        .as_mut()
        .unwrap()
        .complete(Ok(format!("Saved {}", "b".repeat(40))));
    assert!(paint_note(&mut v, 80).contains("[View saved]"));
}

#[test]
fn baseline_at_128_kib_borrows_the_existing_buffer_and_preserves_full_undo() {
    let mut v = view();
    let n = v.note.as_mut().unwrap();
    let text = "🌋".repeat(PROMPT / 4);
    n.base = text.as_bytes().into();
    n.draft.text.clone_from(&n.base);
    let other = "é".repeat(PROMPT / 2);
    replace(n, &other);
    submit(n, false);
    let buffers = |n: &Note| {
        (
            n.base.as_ptr(),
            n.base.capacity(),
            n.draft.text.as_ptr(),
            n.draft.text.capacity(),
        )
    };
    let before = buffers(n);
    assert_eq!(n.base.capacity(), PROMPT);
    v.note_key(TOGGLE_SAVED);
    let frame = paint_note(&mut v, 80);
    assert!(frame.contains('🌋') && !frame.contains('é'));
    v.note_key(UNDO);
    v.note_key(TOGGLE_SAVED);
    let n = v.note.as_mut().unwrap();
    assert_eq!(buffers(n), before);
    assert_eq!(n.draft.text, other.as_bytes());
    n.key(UNDO);
    assert_eq!(n.draft.text, text.as_bytes());
    n.key(REDO);
    assert_eq!(n.draft.text, other.as_bytes());
}

#[test]
fn baseline_clicks_cannot_escape_through_a_stale_frame() {
    let mut v = mouse_view();
    drag(&mut v, MouseKind::Press, 5);
    drag(&mut v, MouseKind::Motion, 7);
    let mut keys = bindings::Keys::parse("").unwrap();
    let mut f3 = |v: &mut View| {
        for b in b"\x1bOR" {
            for input in keys.feed(*b, false) {
                v.note_key(input);
            }
        }
    };
    f3(&mut v);
    assert!(paint_note(&mut v, 40).contains("Read only"));
    drag(&mut v, MouseKind::Release, 10);
    let back = v.pointer.bar.find("Esc back").unwrap() + 1;
    f3(&mut v);
    // This mouse report can be in the very same read as F3. No new
    // frame has been painted, so it cannot mean closing the editor.
    footer(&mut v, back as u16);
    let n = v.note.as_ref().expect("stale click closed the editor");
    assert_eq!(n.selection.draft(&n.draft.text), Some(1..4));
    v.note_key(Input::Byte(b'!'));
    assert_eq!(v.note.as_ref().unwrap().draft.text, b"i!ial");
}

#[test]
fn partial_publication_does_not_confirm_the_draft_or_repeat_a_first_save() {
    let reported = "b".repeat(40);
    for copy in [false, true] {
        let mut v = view();
        if !copy {
            v.note = Some(Box::new(Note {
                thread: "thread".into(),
                fresh: true,
                ..Note::default()
            }));
        }
        let n = v.note.as_mut().unwrap();
        let original = n.revision.clone();
        replace(n, "original");
        submit(n, copy);
        n.key(Input::Byte(b'!'));
        n.complete(Err(io::Error::other(format!(
            "Note {reported} saved but not listed: failed"
        ))));
        for key in [Input::Key(Key::F(4), Mods::NONE), Input::Byte(19)] {
            v.note_key(key);
            let n = v.note.as_ref().unwrap();
            assert!(v.jobs.is_empty() && n.pending.is_none(), "duplicate save");
            assert_eq!(n.revision, original);
            assert_eq!(n.draft.text, b"original!");
            assert!(n.dirty());
            assert!(paint_note(&mut v, 80).contains("[Copy reported ID]"));
        }
        v.note_key(ESC);
        assert!(v.note.as_ref().unwrap().discard);
    }
}

#[test]
fn a_stale_preview_footer_cannot_cancel_opening_or_discard_a_draft() {
    let mut v = mouse_view();
    v.pointer.w = 90;
    v.pointer.bar = "  o original   e edit current note   Page Up/Down scroll   ^Y copy   Esc back";
    let col = v.pointer.bar.find("Esc back").unwrap() as u16 + 1;
    v.note = Some(Box::new(Note::opening("thread".into())));
    footer(&mut v, col);
    assert!(matches!(
        v.note.as_ref().unwrap().pending,
        Some(Pending::Load)
    ));
    v.note = Some(Box::new(loaded()));
    v.note_key(Input::Byte(b'!'));
    footer(&mut v, col);
    assert!(!v.note.as_ref().unwrap().discard);
    paint_note(&mut v, 90);
    let live = v.pointer.bar.find("Esc back").unwrap() as u16 + 1;
    footer(&mut v, live);
    assert!(v.note.as_ref().unwrap().discard);
}

#[test]
fn laptop_actions_do_not_consume_indentation_or_paste_or_touch_chat() {
    let mut v = view();
    let mut keys = bindings::Keys::parse("").unwrap();
    let mut send = |v: &mut View, bytes: &[u8]| {
        for &b in bytes {
            for input in keys.feed(b, false) {
                v.note_key(input);
            }
        }
    };
    send(&mut v, b"\tword\x1b[Z");
    let menu = paint_note(&mut v, 20);
    assert!(menu.contains("s Save") && menu.contains("u Undo"), "{menu}");
    send(&mut v, b"u");
    assert_eq!(v.note.as_ref().unwrap().draft.text, b"initial\t");
    send(&mut v, b"\x1b[Zr\x1b[Zv");
    assert!(paint_note(&mut v, 40).contains("Read only"));
    send(&mut v, b"\x1b[Zs");
    v.note_key(ESC);
    assert_eq!(v.note.as_ref().unwrap().draft.text, b"initial\tword");
    send(&mut v, b"\x1b[Z\x1b[200~s\tub\x1b[201~");
    assert_eq!(v.note.as_ref().unwrap().draft.text, b"initial\twords\tub");
    send(&mut v, b"\x1b[Z");
    v.note_key(ESC);
    assert!(!v.note.as_ref().unwrap().discard);
    assert!(v.drafts[&1].text.is_empty() && v.jobs.is_empty());
}

#[test]
fn action_menu_blocks_stale_clicks_and_keeps_discard_explicit() {
    let mut v = view();
    v.note_key(Input::Byte(b'!'));
    paint_note(&mut v, 80);
    let old_save = v.pointer.bar.find("[Save]").unwrap() as u16 + 1;
    v.note_key(actions::OPEN);
    footer(&mut v, old_save);
    assert!(v.note.as_ref().unwrap().actions && v.jobs.is_empty());
    let menu = paint_note(&mut v, 20);
    assert!(menu.contains("b Back") && !menu.contains("a As copy"));
    v.note_key(Input::Byte(b'b'));
    assert!(v.note.as_ref().unwrap().discard);
    v.note_key(actions::OPEN);
    v.note_key(Input::Byte(21)); // No Ctrl-U deletion behind the menu.
    assert_eq!(v.note.as_ref().unwrap().draft.text, b"initial!");
    v.note_key(ESC);
    assert!(v.note.as_ref().unwrap().discard);
    v.note_key(actions::OPEN);
    v.note_key(ESC);
    assert!(!v.note.as_ref().unwrap().discard);
    v.note.as_mut().unwrap().conflict = true;
    v.note_key(actions::OPEN);
    let menu = paint_note(&mut v, 20);
    assert!(menu.contains("a As copy") && !menu.contains("s Save"));
    v.note_key(Input::Byte(b's'));
    assert!(v.jobs.is_empty());
    assert_eq!(v.note.as_ref().unwrap().draft.text, b"initial!");
}
