//! A held spoken word survives reflow, a view toggle and
//! a visit to another rendition, driven by commands only. Both toggles
//! and the resize leave the player untouched.

use std::io;

use kks_reader::clock::VirtualClock;
use kks_reader::document::{Document, Markdown};
use kks_reader::reader::{Command, Reader, View};
use kks_reader::render;
use kks_reader::rendition::{PromptMode, Rendition};
use kks_reader::speech::{SpeechEngine as _, Synthetic};
use kks_reader::transform::{Direct, Emit, Outcome, ScriptLine, Transformer, produce};

/// Rendition B: one fixed sentence, distinct from A.
struct Fixed;

impl Transformer for Fixed {
    fn describe(&self) -> String {
        "fixed test rendition".into()
    }

    fn provider(&self) -> Option<String> {
        None
    }

    fn transform(&mut self, doc: &Document, _: PromptMode, emit: Emit) -> io::Result<Outcome> {
        emit(ScriptLine {
            text: format!(
                "Bravo rendition {} {} Second marker.",
                "b".repeat(41),
                "c".repeat(21)
            ),
            refs: vec![doc.blocks[0].id],
            flags: Vec::new(),
            source: None,
        })?;
        Ok(Outcome {
            complete: true,
            flags: Vec::new(),
        })
    }
}

fn add(reader: &mut Reader, doc: &Document, t: &mut dyn Transformer) {
    let mut engine = Synthetic::new(false);
    let index = reader.begin(Rendition::new(
        PromptMode::Direct,
        t.describe(),
        engine.describe(),
    ));
    produce(doc, PromptMode::Direct, t, &mut engine, &mut |p| {
        reader.ingest(index, p)
    });
}

fn body(r: &Reader) -> Vec<String> {
    let mut frame = Vec::new();
    render::frame(r, &mut frame).expect("frame");
    render::rows_of(&frame, r.rows)
        .into_iter()
        .take(render::body_rows(r.rows))
        .map(|(text, _)| text.trim_end().to_owned())
        .collect()
}

/// Seeks issued, pause calls, player position and pause state.
fn player(clock: &VirtualClock) -> (usize, usize, u64, bool) {
    let s = clock.0.borrow();
    (s.seeks.len(), s.pause_calls, s.pos, s.paused)
}

#[test]
fn held_spoken_word_survives_reflow_toggle_and_rendition_visit() {
    let (a, m, z) = ("a".repeat(65), "m".repeat(53), "z".repeat(40));
    let source = format!("{a} {m} {z}\n");
    assert_eq!(source.find(&z), Some(120));
    let doc = Document::new("t.md", source.into_bytes(), &Markdown);
    let clock = VirtualClock::default();
    let mut r = Reader::new(doc.clone(), Box::new(clock.clone()), 6, 80);
    add(&mut r, &doc, &mut Direct);
    add(&mut r, &doc, &mut Fixed);
    // Back to A, paused on its first word, in the Spoken view.
    r.apply(Command::NextRendition);
    if !r.paused() {
        r.apply(Command::TogglePause);
    }
    assert_eq!(
        (r.active, r.view, r.pos_ms, r.paused()),
        (0, View::Spoken, 0, true)
    );
    let rows = body(&r);
    assert!(rows[0].contains(&a), "A starts on its first word: {rows:?}");

    // 1. Two lines down at 80 columns: the third word is on top, held.
    r.apply(Command::LineDown);
    r.apply(Command::LineDown);
    let rows = body(&r);
    assert!(rows[0].contains(&z), "byte 120 on top: {rows:?}");
    assert!(!r.views[View::Spoken.index()].follow, "detached");
    let lay = render::layout(&r, View::Spoken, &r.now());
    assert_eq!(
        render::top(&r, View::Spoken, &lay),
        2,
        "row 2 at 80 columns"
    );

    // 2. Original, resize to 60, back: same word, now wrapped row 3. At
    // each step the player sees no seek and no pause call,
    // keeps its position and state, and the shown view really changes.
    let before = player(&clock);
    // `i` (ToggleWord) is the other toggle: it flips emphasis only.
    for (command, view, emphasis) in [
        (Command::ToggleView, View::Original, true),
        (Command::ToggleWord, View::Original, false),
        (Command::Resize { rows: 6, cols: 60 }, View::Original, false),
        (Command::ToggleWord, View::Original, true),
        (Command::ToggleView, View::Spoken, true),
    ] {
        let label = format!("{command:?}");
        r.apply(command);
        assert_eq!(r.view, view, "{label}: shown view");
        assert_eq!(r.emphasize_word, emphasis, "{label}: emphasis");
        assert_eq!(
            player(&clock),
            before,
            "{label}: seeks, pause calls, position, paused"
        );
    }
    let rows = body(&r);
    assert!(rows[0].contains(&z), "same word after reflow: {rows:?}");
    let lay = render::layout(&r, View::Spoken, &r.now());
    assert_eq!(
        render::top(&r, View::Spoken, &lay),
        3,
        "row 3 at 60 columns"
    );

    // 3. Visit B, which still follows its voice, then return to A.
    r.apply(Command::NextRendition);
    let rows = body(&r);
    assert_eq!(r.active, 1);
    assert!(
        rows.iter().any(|row| row.contains("Bravo rendition")),
        "B: {rows:?}"
    );
    assert!(rows.iter().all(|row| !row.contains(&z)), "B is distinct");
    assert!(r.views[View::Spoken.index()].follow, "B follows, untouched");
    r.apply(Command::NextRendition);
    let rows = body(&r);
    let held = r.views[View::Spoken.index()];
    assert_eq!(r.active, 0);
    assert!(
        rows[0].contains(&z),
        "held word on top after A -> B -> A: {rows:?}"
    );
    assert!(!held.follow, "still detached");
    assert!(r.paused(), "still paused");

    // Detach B too. Widen while A is active, then return to B.
    r.apply(Command::NextRendition);
    r.apply(Command::LineDown);
    assert!(body(&r)[0].contains("Second marker"));
    r.apply(Command::NextRendition);
    assert!(body(&r)[0].contains(&z));
    r.apply(Command::Resize { rows: 6, cols: 80 });
    r.apply(Command::NextRendition);
    assert_eq!(r.active, 1);
    assert!(!r.views[View::Spoken.index()].follow);
    assert!(body(&r)[0].contains("Second marker"));
    r.apply(Command::NextRendition);
    assert!(body(&r)[0].contains(&z));
    r.apply(Command::Resize { rows: 6, cols: 60 });

    // Explicit Follow returns to the voice: A's first word.
    r.apply(Command::Follow);
    let rows = body(&r);
    assert!(r.views[View::Spoken.index()].follow);
    assert!(
        rows[0].ends_with(&a[..58]),
        "follow shows A's first word, wrapped at 60: {rows:?}"
    );
}
