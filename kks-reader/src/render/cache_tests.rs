//! Count real item builds on one thread. A large document must incur
//! the same warm wrapping work as a short one.
use super::*;
use crate::clock::VirtualClock;
use crate::document::{Document, Markdown};
use crate::reader::Command;
use crate::rendition::Rendition;
use crate::speech::{SpeechEngine, Synthetic};
use crate::transform::{Direct, Produced, ScriptLine, produce};

thread_local! {
    pub(super) static BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn warm_scroll_click_and_paint_do_not_rebuild_the_document() {
    for count in [8, 1024] {
        let doc = Document::new(
            "source",
            "Example a b c.\n\n".repeat(count).into_bytes(),
            &Markdown,
        );
        let commands = [
            Command::LineDown,
            Command::LineUp,
            Command::PageDown,
            Command::PageUp,
            Command::Bottom,
            Command::Click { row: 1, col: 5 },
            Command::Top,
            Command::Help,
            Command::Help,
            Command::Resize { rows: 12, cols: 32 },
        ];
        for limit in [0, 8 << 20] {
            let mut reader = Reader::new(doc.clone(), Box::<VirtualClock>::default(), 8, 32);
            reader.view = View::Original;
            let mut display = Display::new(&mut reader, limit);
            BUILDS.set(0);
            display.frame(&mut io::sink()).expect("cold");
            assert_eq!(BUILDS.replace(0), count);
            let start = std::time::Instant::now();
            for command in commands {
                display.apply(command);
                display.frame(&mut io::sink()).expect("warm");
            }
            let elapsed = start.elapsed();
            let builds = BUILDS.get();
            eprintln!(
                "{count} blocks, {} retained bytes, {builds} builds in {elapsed:?}",
                display.retained_bytes()
            );
            if limit == 0 {
                assert!(builds >= count, "the counter must detect cold layouts");
            } else {
                assert_eq!(builds, 0, "items rebuilt on {count} blocks");
            }
        }
    }
}

/// Compare byte-for-byte with the public fresh path at the very same clock.
fn matches_fresh(display: &mut Display<'_>) -> usize {
    let mut actual = Vec::new();
    BUILDS.set(0);
    display.frame(&mut actual).expect("cached");
    let trace = display.describe();
    let built = BUILDS.get();
    let mut expected = Vec::new();
    frame(display, &mut expected).expect("fresh");
    assert_eq!(actual, expected, "{trace}");
    assert_eq!(trace, describe(display));
    built
}

fn playing(count: usize) -> (Reader, VirtualClock) {
    let doc = Document::new(
        "source",
        "Example one. Next phrase.\n\n".repeat(count).into_bytes(),
        &Markdown,
    );
    let clock = VirtualClock::default();
    let mut reader = Reader::new(doc.clone(), Box::new(clock.clone()), 8, 16);
    let active = reader.begin(Rendition::new(
        PromptMode::Direct,
        "local".into(),
        "test".into(),
    ));
    produce(
        &doc,
        PromptMode::Direct,
        &mut Direct,
        &mut Synthetic::new(true),
        &mut |value| reader.ingest(active, value),
    );
    (reader, clock)
}

#[test]
fn advancing_the_clock_only_rewraps_the_old_and_new_groups() {
    let (mut reader, clock) = playing(128);
    let mut display = Display::new(&mut reader, 8 << 20);
    let mut locations = vec![0, 1, 2, 127, 255, 0];
    for _ in 0..2 {
        assert_eq!(matches_fresh(&mut display), 128);
        for &index in &locations {
            let target = display.renditions[0].sentences[index]
                .timing
                .as_ref()
                .unwrap()
                .words[1]
                .start_ms;
            clock.hold_at(target);
            display.tick();
            assert!(matches_fresh(&mut display) <= 2, "index {index}");
            display.apply(Command::ToggleWord);
            assert_eq!(matches_fresh(&mut display), 0);
        }
        locations.reverse();
        display.apply(Command::ToggleView);
    }
}

#[test]
fn held_source_reflows_and_arbitrary_edits_are_visible() {
    let (mut reader, _) = playing(6);
    let mut display = Display::new(&mut reader, 8 << 20);
    for command in [
        Command::ToggleView,
        Command::LineDown,
        Command::Click { row: 2, col: 4 },
        Command::Help,
        Command::Resize { rows: 6, cols: 32 },
        Command::Help,
        Command::ToggleView,
        Command::ToggleView,
        Command::Follow,
    ] {
        display.apply(command);
        matches_fresh(&mut display);
    }
    display.edit().doc.bytes[0] = b'X';
    assert_eq!(matches_fresh(&mut display), 6);
    let other = display.edit().begin(Rendition::new(
        PromptMode::Direct,
        "local".into(),
        "second".into(),
    ));
    assert_eq!(other, 1);
    display.apply(Command::ToggleView);
    matches_fresh(&mut display);
    display.apply(Command::NextRendition);
    assert_eq!(matches_fresh(&mut display), 6);
}

#[test]
fn active_speech_append_and_timing_update_touch_only_the_tail() {
    let (mut reader, _) = playing(64);
    let mut display = Display::new(&mut reader, 8 << 20);
    assert_eq!(matches_fresh(&mut display), 64);
    for id in [64, 1] {
        let line = "Another phrase.";
        display.ingest(
            0,
            Produced::Pending(ScriptLine {
                text: line.into(),
                refs: vec![crate::document::BlockId(id)],
                flags: Vec::new(),
                source: None,
            }),
        );
        assert!(matches_fresh(&mut display) <= 2, "pending at {id}");
        display.ingest(
            0,
            Produced::Spoken(0, Synthetic::new(true).speak(line).unwrap()),
        );
        assert_eq!(matches_fresh(&mut display), 1);
    }
}

#[test]
fn a_batch_can_replace_the_waiting_note_and_seek_by_word() {
    let (mut reader, clock) = playing(0);
    let mut display = Display::new(&mut reader, 8 << 20);
    assert_eq!(matches_fresh(&mut display), 1);
    display.apply(Command::Help);
    for id in 1..=4 {
        let line = "Example one.";
        display.ingest(
            0,
            Produced::Pending(ScriptLine {
                text: line.into(),
                refs: vec![crate::document::BlockId(id)],
                flags: Vec::new(),
                source: None,
            }),
        );
        display.ingest(
            0,
            Produced::Spoken(999, Synthetic::new(true).speak(line).unwrap()),
        );
    }
    display.apply(Command::Help);
    matches_fresh(&mut display);
    let expected = hit(&display, 3, 4).expect("word on row three");
    assert!(expected > 0);
    BUILDS.set(0);
    display.apply(Command::Click { row: 3, col: 4 });
    assert_eq!(BUILDS.get(), 0);
    assert_eq!(display.pos_ms, expected);
    assert_eq!(clock.seeks().last(), Some(&expected));
    assert_eq!(matches_fresh(&mut display), 2);
}

#[test]
fn retained_layout_must_still_fit_after_append() {
    let (mut reader, _) = playing(6);
    let cost = {
        let mut display = Display::new(&mut reader, usize::MAX);
        assert_eq!(matches_fresh(&mut display), 6);
        display.retained_bytes()
    };
    assert!(cost > 1);
    for limit in [0, cost - 1] {
        let mut display = Display::new(&mut reader, limit);
        // Drawing and tracing are each cold. Even a failed fit must produce
        // the same visible bytes as the unconstrained reader.
        assert_eq!(matches_fresh(&mut display), 12);
        assert_eq!(display.retained_bytes(), 0);
    }
    let mut display = Display::new(&mut reader, cost);
    assert_eq!(matches_fresh(&mut display), 6);
    assert_eq!(display.retained_bytes(), cost);
    display.ingest(
        0,
        Produced::Pending(ScriptLine {
            text: "Wide ".repeat(1024),
            refs: Vec::new(),
            flags: Vec::new(),
            source: None,
        }),
    );
    display.frame(&mut io::sink()).expect("resized");
    assert_eq!(display.retained_bytes(), 0);
}

#[test]
fn repeated_block_ids_cannot_leave_stale_marks() {
    let (mut reader, clock) = playing(5);
    reader.view = View::Original;
    reader.doc.blocks[1].id = reader.doc.blocks[0].id;
    let mut display = Display::new(&mut reader, 8 << 20);
    matches_fresh(&mut display);
    clock.hold_at(
        display.renditions[0].sentences[4]
            .timing
            .as_ref()
            .unwrap()
            .start_ms,
    );
    display.tick();
    matches_fresh(&mut display);
}

#[test]
fn direct_rows_and_streaming_fallback_agree() -> io::Result<()> {
    use qat_view::screen::CachedScreen;

    let doc = Document::new("source", "a b 界\n\n".repeat(12).into_bytes(), &Markdown);
    let mut reader = Reader::new(doc, Box::<VirtualClock>::default(), 8, 32);
    reader.view = View::Original;
    let mut display = Display::new(&mut reader, 8 << 20);
    for _ in 0..2 {
        let mut expected = b"\x1b[H\x1b[2J".to_vec();
        frame(&display, &mut expected)?;
        let mut actual = Vec::new();
        let mut screen = CachedScreen::<4096>::default();
        display.present(&mut screen, &mut actual)?;
        assert_eq!(actual, expected);
        actual.clear();
        display.present(&mut screen, &mut actual)?;
        assert!(actual.is_empty());
        display.present(&mut CachedScreen::<7>::default(), &mut actual)?;
        assert_eq!(actual, expected);
        actual.clear();
        display.present(&mut CachedScreen::<4096, 2>::default(), &mut actual)?;
        assert_eq!(actual, expected);
        display.apply(Command::Help);
    }
    Ok(())
}
