//! Independent-fixture check. Builds a rendition from recorded deltas and a
//! recorded word clock, then compares what the reader reports with an
//! `expected.json`. Any difference is a failure with both values shown.
//!
//! Local block ids are document order starting at 1. The fixture uses the
//! same numbers as strings, so the mapping is `BlockId(n)` to `"n"`.

use crate::clock::VirtualClock;
use crate::document::{BlockId, Document, Markdown};
use crate::json::Json;
use crate::reader::{Command, Reader, View};
use crate::rendition::{PromptMode, Rendition};
use crate::speech::{SpeechEngine, WordClock};
use crate::transform::{Model, Produced, Scripted, Transformer, produce};

/// The fixture id for a local block.
#[must_use]
pub fn fixture_id(id: BlockId) -> String {
    id.0.to_string()
}

/// Replace one referenced passage of a recorded reply with another reply's
/// passage that says the same words. Used to plant a wrong reference.
///
/// # Errors
/// The passage to replace is not in the recorded reply.
pub fn substitute(reply: &[String], replacement: &[String]) -> Result<Vec<String>, String> {
    let whole: String = reply.concat();
    let other: String = replacement.concat();
    let inner_start = other.find('>').ok_or("replacement has no tag")? + 1;
    let inner_end = other
        .rfind("</s>")
        .ok_or("replacement has no closing tag")?;
    let needle = format!(">{}</s>", &other[inner_start..inner_end]);
    let at = whole
        .find(&needle)
        .ok_or("the passage to replace was not found")?;
    let open = whole[..at]
        .rfind("<s")
        .ok_or("no opening tag before the passage")?;
    let mut out = String::new();
    out.push_str(&whole[..open]);
    out.push_str(&other);
    out.push_str(&whole[at + needle.len()..]);
    // Keep awkward cuts: seven characters a delta.
    let chars: Vec<char> = out.chars().collect();
    Ok(chars.chunks(7).map(|c| c.iter().collect()).collect())
}

/// A reader over `source` with one rendition built from recorded deltas
/// and a recorded word clock, on a hand-driven clock.
///
/// # Errors
/// Malformed timing or audio.
pub fn build(
    source: &[u8],
    deltas: Vec<String>,
    mode: PromptMode,
    legacy: &str,
    wav: Option<&[u8]>,
) -> Result<(Reader, VirtualClock, usize), String> {
    let doc = Document::new("fixture", source.to_vec(), &Markdown);
    let handle = VirtualClock::default();
    let mut reader = Reader::new(doc.clone(), Box::new(handle.clone()), 30, 100);
    let mut engine = WordClock::from_legacy(legacy, wav)?;
    let mut model = Model(Scripted {
        deltas,
        label: "fixture".into(),
        ..Scripted::default()
    });
    let index = reader.begin(Rendition::new(mode, model.describe(), engine.describe()));
    produce(&doc, mode, &mut model, &mut engine, &mut |p: Produced| {
        reader.ingest(index, p);
    });
    Ok((reader, handle, engine.calls()))
}

fn ids(list: &[BlockId]) -> Vec<String> {
    list.iter().copied().map(fixture_id).collect()
}

fn strings(json: Option<&Json>) -> Vec<String> {
    json.and_then(Json::arr)
        .unwrap_or(&[])
        .iter()
        .filter_map(|v| v.str().map(str::to_owned))
        .collect()
}

/// Compare the reader with `expected.json`. Returns the passing lines.
///
/// # Errors
/// The passing lines so far and the first mismatch, with both values.
pub fn run(
    source: &[u8],
    deltas: Vec<String>,
    legacy: &str,
    wav: Option<&[u8]>,
    expected: &str,
) -> Result<Vec<String>, (Vec<String>, String)> {
    let mut passed = Vec::new();
    macro_rules! same {
        ($what:expr, $want:expr, $got:expr) => {{
            let (want, got) = ($want, $got);
            if want != got {
                let fail = format!("FAIL {}: expected {:?}, got {:?}", $what, want, got);
                return Err((passed, fail));
            }
            passed.push(format!("ok   {}: {:?}", $what, got));
        }};
    }
    let expected = match Json::parse(expected) {
        Ok(json) => json,
        Err(e) => return Err((passed, format!("FAIL expected.json: {e}"))),
    };
    let (mut reader, clock, calls) = match build(source, deltas, PromptMode::Full, legacy, wav) {
        Ok(built) => built,
        Err(e) => return Err((passed, format!("FAIL fixture: {e}"))),
    };
    let want_blocks = expected.get("source").and_then(Json::arr).unwrap_or(&[]);
    same!(
        "source block count",
        want_blocks.len(),
        reader.doc.blocks.len()
    );
    for (want, block) in want_blocks.iter().zip(&reader.doc.blocks) {
        let want = (
            want.get("id").and_then(Json::str).unwrap_or("").to_owned(),
            want.get("start").and_then(Json::u64).unwrap_or(u64::MAX),
            want.get("end").and_then(Json::u64).unwrap_or(u64::MAX),
            want.get("raw").and_then(Json::str).unwrap_or("").to_owned(),
        );
        let got = (
            fixture_id(block.id),
            block.span.start as u64,
            block.span.end as u64,
            String::from_utf8_lossy(reader.doc.raw(block)).into_owned(),
        );
        let what = format!("source block {}", got.0);
        same!(what, want, got);
    }
    let rendition = reader.renditions[0].clone();
    // One string, so the comparison does not depend on how passages group.
    let script: Vec<&str> = rendition
        .sentences
        .iter()
        .map(|s| s.text.as_str())
        .collect();
    same!(
        "spoken text in order",
        strings(expected.get("spoken")).join(" "),
        script.join(" ")
    );
    same!(
        "duration_ms",
        expected.get("duration_ms").and_then(Json::u64),
        Some(rendition.generated_ms())
    );
    let three = rendition.sentences.iter().find_map(|s| {
        let timing = s.timing.as_ref()?;
        let word = timing
            .words
            .iter()
            .find(|w| &s.text[w.range.clone()] == "three")?;
        Some(vec![word.start_ms, word.end_ms])
    });
    let want_three: Vec<u64> = expected
        .get("three_ms")
        .and_then(Json::arr)
        .unwrap_or(&[])
        .iter()
        .filter_map(Json::u64)
        .collect();
    same!("three_ms", Some(want_three), three);

    clock.hold_at(5750);
    reader.tick();
    let at = expected.get("at_5750");
    let before = reader.now();
    same!(
        "word at 5750 ms",
        at.and_then(|a| a.get("word"))
            .and_then(Json::str)
            .unwrap_or(""),
        before.word_text.as_str()
    );
    same!(
        "source ids at 5750 ms",
        strings(at.and_then(|a| a.get("ids"))),
        ids(&before.blocks)
    );
    let selection = at
        .and_then(|a| a.get("selection"))
        .and_then(Json::str)
        .unwrap_or("");
    let holds: Vec<String> = before
        .blocks
        .iter()
        .filter_map(|id| reader.doc.index(*id))
        .map(|i| String::from_utf8_lossy(reader.doc.raw(&reader.doc.blocks[i])).into_owned())
        .filter(|raw| raw.contains(selection))
        .collect();
    same!(format!("blocks containing {selection:?}"), 1, holds.len());

    let seeks = clock.seeks().len();
    let pauses = clock.0.borrow().pause_calls;
    reader.apply(Command::ToggleView);
    let shown = reader.view;
    let after = reader.now();
    same!("view after one key", View::Original, shown);
    same!("position after toggle", before.pos_ms, after.pos_ms);
    same!(
        "source ids after toggle",
        ids(&before.blocks),
        ids(&after.blocks)
    );
    reader.apply(Command::ToggleView);
    same!(
        "word after toggling back",
        before.word_text.clone(),
        reader.now().word_text
    );
    same!("seeks issued by toggling", 0, clock.seeks().len() - seeks);
    same!(
        "pause calls issued by toggling",
        0,
        clock.0.borrow().pause_calls - pauses
    );
    same!("sentences synthesised", rendition.sentences.len(), calls);
    Ok(passed)
}
