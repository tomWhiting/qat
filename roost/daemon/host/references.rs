//! Roost keeps no history of its own. It names what a view shows and asks
//! the backend that owns the conversation to act. A backend that keeps
//! nothing refuses in its own name.
use super::*;
use crate::model::{REFERENCE_TIMEOUT, Reference, Selected};
use std::ops::Range;

const STALE: &str = "Conversation or selection changed · select again";

/// Ask the owner to publish a private prefix before allocating a room. A
/// rejected edit must not silently turn the user's draft into a fresh chat.
pub(super) fn timeline(shared: &Shared, n: usize, op: &str, turn: &str) -> Result<String, String> {
    let slot = n.checked_sub(1).ok_or("Expected slot")?;
    let id = send(shared, slot, None, (op, turn, false), &Read::default())?;
    if id.len() != 16 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid Touchstone branch ID".into());
    }
    shared.lock().unwrap().command("resume", n, &id)
}

pub(super) fn request(shared: &Shared, n: usize, arg: &str) -> Result<String, String> {
    if arg.contains('\0') {
        return Err("Invalid Touchstone request".into());
    }
    let slot = n.checked_sub(1).ok_or("Expected slot")?;
    let (guard, arg) = arg
        .split_once('\t')
        .map_or((None, arg), |(g, a)| (Some(g), a));
    let (action, argument) = arg.split_once(' ').unwrap_or((arg, ""));
    let keep =
        matches!(action, "comment" | "comments") || (action == "keep" && !argument.contains('/'));
    let read = if keep {
        let (ids, _) = selection_argument(action, argument)?;
        read(shared, slot, guard, ids)?
    } else {
        Read::default()
    };
    send(shared, slot, guard, (action, argument, keep), &read)
}

// The note is opaque, including slashes, tabs and additional spaces. Only
// the view's selection prefix goes through the generation and range checks.
fn selection_argument<'a>(action: &str, arg: &'a str) -> Result<(&'a str, &'a str), String> {
    if action != "comment" {
        return Ok((arg, ""));
    }
    arg.split_once(' ')
        .filter(|(ids, note)| {
            ids.split_once('@').is_some_and(|(_, s)| !s.is_empty()) && !note.trim().is_empty()
        })
        .ok_or_else(|| STALE.into())
}

/// The entries of a selection that have left the room's window, and the
/// file they were read from as it was then.
#[derive(Default)]
struct Read {
    rows: Vec<crate::earlier::Row>,
    from: Option<(Arc<str>, u64)>,
}

/// A selection may name entries that have left the room's window. They
/// are read from their file here, before the host is locked for the
/// request, so no other room waits while a file is read. The selection is
/// checked first: one that is for another conversation, stale or out of
/// order reads nothing.
#[expect(clippy::disallowed_methods, reason = "one short error")]
fn read(shared: &Shared, slot: usize, guard: Option<&str>, argument: &str) -> Result<Read, String> {
    let (file, ids, replaced) = {
        let h = shared.lock().unwrap();
        let room = h.rooms.get(slot).ok_or("No such slot")?;
        if guard.is_some_and(|g| g != room.thread) {
            return Err(STALE.into());
        }
        let first = room.entries.front().map_or(u64::MAX, |m| m.id);
        let mut ids: Vec<u64> = parts(room, argument)?
            .iter()
            .map(|part| part.id)
            .filter(|id| *id < first)
            .collect();
        ids.dedup();
        (room.earlier(), ids, room.replaced())
    };
    let Some(file) = file.filter(|_| !ids.is_empty()) else {
        return Ok(Read::default());
    };
    // Only a text message can be kept, and only its text is sent.
    let rows = file
        .numbered_among(&ids, |row| matches!(row.kind, "agent" | "you"))
        .map_err(|error| error.to_string())?;
    Ok(Read {
        rows,
        from: Some((file.path, replaced)),
    })
}

fn send(
    shared: &Shared,
    slot: usize,
    guard: Option<&str>,
    (action, argument, keep): (&str, &str, bool),
    read: &Read,
) -> Result<String, String> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let provider = {
        let mut h = shared.lock().unwrap();
        let Host {
            rooms,
            provider,
            stopping,
            offline,
            ..
        } = &mut *h;
        let room = rooms.get(slot).ok_or("No such slot")?;
        // The host was not locked while the file was read. What was read
        // stands only if this is still that room's file and none of its
        // records has been replaced since.
        if let Some((path, replaced)) = &read.from
            && (room.earlier().map(|file| file.path).as_ref() != Some(path)
                || *replaced != room.replaced())
        {
            return Err(STALE.into());
        }
        if !provider
            .capabilities()
            .split_whitespace()
            .any(|c| c == "references")
        {
            return Err(format!(
                "{} does not offer Touchstone actions",
                provider.key()
            ));
        }
        if let Some(reason) = offline {
            return Err(reason.clone());
        }
        if room.thread.is_empty() || stopping.is_some() {
            return Err("Open a saved conversation first".into());
        }
        if guard.is_some_and(|g| g != room.thread) {
            return Err(STALE.into());
        }
        // Only a view's own item numbers need translating. A path or a
        // backend reference passes through as typed.
        let (selection, latest, argument) = if keep {
            let (ids, note) = selection_argument(action, argument)?;
            let selection = selections(room, &read.rows, ids)?;
            let latest = selection.is_empty().then(|| latest_prompt(room)).flatten();
            (selection, latest, note)
        } else {
            (vec![], None, argument)
        };
        provider.reference(
            room,
            slot,
            Reference {
                action,
                argument,
                latest,
                selection: &selection,
            },
            tx,
        )?;
        String::from(provider.key())
    };
    // Turns, approvals and other views stay live while the backend answers.
    // Fork uses the ordinary ten-second command socket. Return an explicit
    // unknown outcome before it expires, without dispatching a second copy.
    let timeout = if matches!(action, "before" | "fork") {
        Duration::from_secs(8)
    } else {
        REFERENCE_TIMEOUT
    };
    rx.recv_timeout(timeout).unwrap_or_else(|_| {
        Err(format!(
            "No reply from {provider} · outcome unknown · list before retrying"
        ))
    })
}

/// The run a default Keep starts from: the newest prompt entered in this
/// room, whether or not the display still holds it. The backend alone
/// decides whether that run has an answer worth keeping. Never offer an
/// older run in its place, whatever the newest one produced.
fn latest_prompt(room: &Room) -> Option<&str> {
    (!room.prompted.is_empty()).then_some(room.prompted.as_str())
}

fn range(text: &str) -> Result<Range<usize>, String> {
    let invalid = || String::from("Expected a nonempty byte range START..END");
    let (a, b) = text.split_once("..").ok_or_else(invalid)?;
    let a = a.parse().map_err(|_| invalid())?;
    let b = b.parse().map_err(|_| invalid())?;
    (a < b).then_some(a..b).ok_or_else(invalid)
}

/// One item of a selection as it was written.
struct Part {
    id: u64,
    bytes: Option<Range<usize>>,
    /// The same item as the part before, whose passage this one carries on.
    again: bool,
}

/// `[REV@]ID[:START..END],…` names displayed items in order. Read what
/// was written and refuse what cannot stand: another revision, a number
/// that is not one, a range that is empty, items out of order. No entry
/// is looked at, so a selection that is refused here has cost nothing.
fn parts(room: &Room, arg: &str) -> Result<Vec<Part>, String> {
    let stale = || String::from(STALE);
    let arg = if let Some((rev, ids)) = arg.split_once('@') {
        if rev.parse::<u64>().ok() != Some(room.rev) {
            return Err(stale());
        }
        ids
    } else {
        arg
    };
    let mut out: Vec<Part> = vec![];
    if arg.is_empty() {
        return Ok(out);
    }
    for part in arg.split(',') {
        let (id, bytes) = part.split_once(':').unwrap_or((part, ""));
        let id = id.parse::<u64>().map_err(|_| stale())?;
        let bytes = if bytes.is_empty() {
            None
        } else {
            Some(range(bytes)?)
        };
        // An item is named once, or once for each page of it that is
        // selected, each passage starting where the last one ended.
        let mut again = false;
        if let Some(last) = out.last() {
            again = last.id == id;
            let meets = match (&last.bytes, &bytes) {
                (Some(held), Some(next)) => held.end == next.start,
                _ => false,
            };
            if again && !meets {
                return Err("Select one passage of a long message".into());
            }
            if id < last.id {
                return Err("Select complete text messages in order".into());
            }
        }
        out.push(Part { id, bytes, again });
    }
    Ok(out)
}

/// What a selection is checked against, wherever the entry is held.
struct Shown<'a> {
    kind: &'a str,
    turn: &'a str,
    key: &'a str,
    body: &'a str,
    source: Option<&'a crate::source::Source>,
    refused: bool,
}

/// The items a selection names, as the backend knows them. An empty
/// selection is no selection: the default belongs to [`latest_prompt`].
/// An item is named in the window or among the `earlier` entries, which
/// were read for this selection and are newest first.
fn selections<'a>(
    room: &'a Room,
    earlier: &'a [crate::earlier::Row],
    arg: &str,
) -> Result<Vec<Selected<'a>>, String> {
    let mut out: Vec<Selected<'a>> = vec![];
    for part in parts(room, arg)? {
        let id = part.id;
        let held = room.entries.iter().find(|e| e.id == id).map(|m| Shown {
            kind: m.kind,
            turn: &m.turn,
            key: &m.key,
            body: &m.body,
            source: m.source.as_ref(),
            refused: m.clipped || m.gone,
        });
        let left = || {
            let at = earlier.binary_search_by(|row| id.cmp(&row.id)).ok()?;
            let row = &earlier[at];
            Some(Shown {
                kind: &row.kind,
                turn: &row.turn,
                key: &row.key,
                body: &row.text,
                source: row.source.as_ref(),
                refused: row.clipped,
            })
        };
        let msg = held.or_else(left).ok_or(STALE)?;
        // The backend holds the bytes of an item kept in a file, so none
        // are read or sent. A range counts from the start of the item and
        // must lie within its length.
        let fits = |s: &Range<usize>| match msg.source {
            Some(source) => s.end as u64 <= source.len(),
            None => msg.body.get(s.clone()).is_some(),
        };
        if (part.again && msg.source.is_none())
            || msg.refused
            || msg.key.is_empty()
            || msg
                .body
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
            || !matches!(msg.kind, "agent" | "you")
            || (!room.turn.is_empty() && msg.turn == room.turn)
            || part.bytes.as_ref().is_some_and(|s| !fits(s))
        {
            return Err("Select complete text messages in order".into());
        }
        // Neighbouring pages of one item name one passage.
        if part.again
            && let Some(Selected {
                bytes: Some(held), ..
            }) = out.last_mut()
            && let Some(next) = &part.bytes
        {
            held.end = next.end;
            continue;
        }
        out.push(Selected {
            run: msg.turn,
            id: msg.key,
            bytes: part.bytes,
            text: msg.source.is_none().then_some(msg.body),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::Json;
    use lodestone_json::Value;
    use std::sync::mpsc::{Receiver, sync_channel};

    const KEEPER: &[u8] =
        b"{\"version\":1,\"provider\":\"keeper\",\"capabilities\":[\"resume\",\"references\"]}\n";

    fn host(provider: impl Provider + 'static) -> Shared {
        Arc::new(Mutex::new(Host {
            provider: Box::new(provider),
            rooms: vec![Room::default()],
            watchers: vec![],
            revision: 0,
            stopping: None,
            offline: None,
            shelf: Err(String::new()),
        }))
    }

    fn keeper() -> (Shared, Receiver<String>) {
        let (tx, rx) = sync_channel(8);
        (host(crate::bridge::hello(tx, KEEPER).unwrap()), rx)
    }

    /// Send a prompt and return the run the bridge issued for it.
    fn prompt(shared: &Shared, rx: &Receiver<String>, text: &str) -> String {
        shared.lock().unwrap().command("send", 1, text).unwrap();
        let sent = rx.try_recv().unwrap();
        Value::parse(sent.as_bytes()).unwrap().text("run")
    }

    fn event(shared: &Shared, run: &str, rest: &str) {
        let line = format!(r#"{{"run":"{run}","thread":"t1",{rest}}}"#);
        shared.lock().unwrap().event(&line).unwrap();
    }

    /// Ask as a view would and answer as the backend, returning both sides.
    fn ask(shared: &Shared, rx: &Receiver<String>, arg: &str, reply: &str) -> (String, String) {
        let (state, arg) = (shared.clone(), String::from(arg));
        let caller = thread::spawn(move || request(&state, 1, &arg));
        let Ok(sent) = rx.recv_timeout(Duration::from_secs(5)) else {
            panic!("nothing sent: {:?}", caller.join().unwrap());
        };
        let run = Value::parse(sent.as_bytes()).unwrap().text("run");
        let line = format!(r#"{{"event":"control","run":"{run}",{reply}}}"#);
        shared.lock().unwrap().event(&line).unwrap();
        let answer = caller.join().unwrap();
        (sent, answer.unwrap_or_else(|e| format!("!{e}")))
    }

    #[test]
    fn default_keep_names_the_newest_prompt_and_never_an_older_answer() {
        let (shared, rx) = keeper();
        let first = prompt(&shared, &rx, "first");
        event(
            &shared,
            &first,
            r#""event":"item","id":"answer","kind":"agent","text":"done""#,
        );
        event(&shared, &first, r#""event":"done""#);
        let (sent, answer) = ask(&shared, &rx, "t1\tkeep", r#""result":"Kept abc""#);
        let v = Value::parse(sent.as_bytes()).unwrap();
        assert_eq!(
            (v.text("op"), v.text("action")),
            ("reference".into(), "keep".into())
        );
        assert_eq!(
            (v.text("thread"), v.text("latest")),
            ("t1".into(), first.clone())
        );
        assert!(v.get("selection").is_none() && v.text("argument").is_empty());
        assert_eq!(answer, "Kept abc");

        // Commentary and then an error: the failed run is still the newest.
        let second = prompt(&shared, &rx, "second");
        for kind in ["delta", "item"] {
            event(
                &shared,
                &second,
                &format!(r#""event":"{kind}","id":"commentary-1","kind":"agent","text":"Looking""#),
            );
        }
        event(
            &shared,
            &second,
            r#""event":"error","text":"provider stopped""#,
        );
        let refusal = r#""error":"The last turn has no recorded answer · nothing kept""#;
        let (sent, answer) = ask(&shared, &rx, "keep", refusal);
        let v = Value::parse(sent.as_bytes()).unwrap();
        assert_eq!(v.text("latest"), second);
        assert!(v.get("selection").is_none() && !sent.contains(&first));
        assert!(answer.starts_with('!') && answer.contains("nothing kept"));

        // Partial answer text and then an error.
        let third = prompt(&shared, &rx, "third");
        for piece in ["half", " an ans"] {
            event(
                &shared,
                &third,
                &format!(r#""event":"delta","id":"answer","kind":"agent","text":"{piece}""#),
            );
        }
        event(
            &shared,
            &third,
            r#""event":"error","text":"provider stopped""#,
        );
        let rev = shared.lock().unwrap().rooms[0].rev;
        let (sent, answer) = ask(&shared, &rx, &format!("keep {rev}@"), refusal);
        let v = Value::parse(sent.as_bytes()).unwrap();
        assert_eq!(v.text("latest"), third);
        assert!(v.get("selection").is_none());
        assert!(!sent.contains(&first) && !sent.contains(&second));
        assert!(answer.starts_with('!'));

        // An error before anything was shown for the run.
        let fourth = prompt(&shared, &rx, "fourth");
        event(&shared, &fourth, r#""event":"error","text":"rejected""#);
        let (sent, _) = ask(&shared, &rx, "keep", refusal);
        assert_eq!(
            Value::parse(sent.as_bytes()).unwrap().text("latest"),
            fourth
        );
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn default_keep_names_a_prompt_the_display_no_longer_holds() {
        let (shared, rx) = keeper();
        let refusal = r#""error":"No reply to keep here yet""#;
        // Before any prompt there is no run to name.
        shared.lock().unwrap().rooms[0].thread = "t1".into();
        let (sent, _) = ask(&shared, &rx, "keep", refusal);
        assert!(
            Value::parse(sent.as_bytes())
                .unwrap()
                .get("latest")
                .is_none()
        );

        // Nine full items once pushed the prompt out of the retained
        // entries. An adapter's room now keeps every entry, and the run
        // is named from the room either way.
        let run = prompt(&shared, &rx, "long question");
        let filler = "x".repeat(32_000);
        for n in 1..=9 {
            event(
                &shared,
                &run,
                &format!(
                    r#""event":"item","id":"commentary-{n}","kind":"agent","text":"{filler}""#
                ),
            );
        }
        event(
            &shared,
            &run,
            r#""event":"item","id":"answer","kind":"agent","text":"42""#,
        );
        event(&shared, &run, r#""event":"done""#);
        {
            let host = shared.lock().unwrap();
            let room = &host.rooms[0];
            assert!(!room.dropped && room.entries.len() == 11);
            assert!(room.entries.iter().any(|e| e.key == "answer"));
        }
        let (sent, answer) = ask(&shared, &rx, "keep", r#""result":"Kept abc""#);
        let v = Value::parse(sent.as_bytes()).unwrap();
        assert_eq!(v.text("latest"), run, "{}", &sent[..sent.len().min(200)]);
        assert!(v.get("selection").is_none());
        assert_eq!(answer, "Kept abc");

        // A later prompt replaces it, whether or not its turn succeeds.
        let next = prompt(&shared, &rx, "next");
        event(&shared, &next, r#""event":"error","text":"rejected""#);
        let (sent, _) = ask(&shared, &rx, "keep", refusal);
        assert_eq!(Value::parse(sent.as_bytes()).unwrap().text("latest"), next);
        assert!(!sent.contains(&run));
    }

    #[test]
    fn a_view_that_is_behind_keeps_nothing_by_default() {
        let (shared, rx) = keeper();
        let run = prompt(&shared, &rx, "first");
        event(
            &shared,
            &run,
            r#""event":"item","id":"answer","kind":"agent","text":"done""#,
        );
        event(&shared, &run, r#""event":"done""#);
        let seen = shared.lock().unwrap().rooms[0].rev;
        // Another view advances the conversation.
        let later = prompt(&shared, &rx, "second");
        event(&shared, &later, r#""event":"done""#);
        let stale = request(&shared, 1, &format!("t1\tkeep {seen}@"));
        assert_eq!(stale, Err(STALE.into()));
        assert!(rx.try_recv().is_err(), "a stale view reached the backend");
        // The same view, caught up, names the newest prompt.
        let now = shared.lock().unwrap().rooms[0].rev;
        let (sent, _) = ask(
            &shared,
            &rx,
            &format!("t1\tkeep {now}@"),
            r#""result":"Kept a""#,
        );
        assert_eq!(Value::parse(sent.as_bytes()).unwrap().text("latest"), later);
    }

    /// The file is sparse: nothing is read to name an item kept in one.
    /// The backend's own recording stands for the text.
    #[test]
    fn an_item_kept_in_a_file_is_named_without_its_text() {
        let (shared, rx) = keeper();
        let run = prompt(&shared, &rx, "first");
        let dir = std::env::temp_dir().join(format!("roost-keep-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("answer.md");
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(150_010).unwrap();
        event(
            &shared,
            &run,
            &format!(
                r#""event":"item","id":"answer","kind":"agent","file":"{}","start":10,"end":150010"#,
                path.display()
            ),
        );
        event(&shared, &run, r#""event":"done""#);
        let rev = shared.lock().unwrap().rooms[0].rev;
        let selection = |arg: &str| {
            let arg = format!("t1\tkeep {rev}@{arg}");
            let (sent, answer) = ask(&shared, &rx, &arg, r#""result":"Kept""#);
            assert_eq!(answer, "Kept");
            sent
        };
        type Named = (String, bool, Option<(String, String)>);
        let rows = |sent: &str| -> Vec<Named> {
            let v = Value::parse(sent.as_bytes()).unwrap();
            let rows = v.get("selection").unwrap().children().map(|c| c.value);
            rows.map(|row| {
                assert_eq!(row.text("run"), run);
                let span = row
                    .get("start")
                    .map(|start| (start.raw_id(), row.get("end").unwrap().raw_id()));
                (row.text("id"), row.get("text").is_some(), span)
            })
            .collect()
        };
        // Item 2 of the room is the answer, whatever its length. A view
        // names it once for each page of it that is selected.
        let whole = ("answer".to_string(), false, None);
        assert_eq!(rows(&selection("2")), [whole]);
        let passage = |a: &str, b: &str| ("answer".to_string(), false, Some((a.into(), b.into())));
        assert_eq!(
            rows(&selection("2:65536..70000")),
            [passage("65536", "70000")]
        );
        assert_eq!(
            rows(&selection("2:149990..150000")),
            [passage("149990", "150000")]
        );
        assert_eq!(
            rows(&selection("2:60000..65536,2:65536..70000")),
            [passage("60000", "70000")]
        );
        assert_eq!(
            rows(&selection("2:0..65536,2:65536..131072,2:131072..150000")),
            [passage("0", "150000")]
        );
        // A prompt held as text still carries it.
        let mixed = rows(&selection("1,2:0..5"));
        assert_eq!(mixed[0], ("prompt-1".to_string(), true, None));
        assert_eq!(mixed[1], passage("0", "5"));
        // The range is checked against the length of the item, 150000,
        // and the pages named must meet.
        for refused in [
            "2:0..150001",
            "2:149999..150001",
            "2:0..5,2:70000..70001",
            "2,2:0..5",
            "2,2",
            "1,1",
            "2:5..9,2:0..5",
        ] {
            let arg = format!("t1\tkeep {rev}@{refused}");
            assert!(request(&shared, 1, &arg).is_err(), "{refused}");
        }
        assert!(rx.try_recv().is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A Keep of a hundred early rows among forty thousand reads their
    /// file once, and not while the host is locked. A selection that is
    /// stale or out of order is refused before anything is read.
    #[test]
    fn a_selection_of_earlier_rows_reads_their_file_once_and_a_stale_one_not_at_all() {
        let (shared, rx) = keeper();
        let dir = std::env::temp_dir().join(format!("roost-many-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = crate::earlier::Log::at(dir.join("1").to_str().unwrap());
        shared.lock().unwrap().rooms[0].earlier = log;
        let first = prompt(&shared, &rx, "the first prompt");
        for n in 0..40_000 {
            let text = format!("answer number {n} with some words to give it a length");
            event(
                &shared,
                &first,
                &format!(r#""event":"item","id":"m{n}","kind":"agent","text":"{text}""#),
            );
        }
        event(&shared, &first, r#""event":"done""#);
        let (rev, len) = {
            let h = shared.lock().unwrap();
            (h.rooms[0].rev, h.rooms[0].earlier().unwrap().len)
        };
        assert!(len > 3_000_000, "{len}");
        // Rows 100, 200 and on: items m98, m198 and on.
        let ids: Vec<String> = (1..=100).map(|n| (n * 100).to_string()).collect();
        let ids = ids.join(",");
        // Another room's work needs the host's lock. This thread takes it
        // over and over and notes the longest it had to wait.
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (state, stop) = (shared.clone(), done.clone());
        let other = thread::spawn(move || {
            let mut longest = Duration::ZERO;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                let asked = std::time::Instant::now();
                drop(state.lock().unwrap());
                longest = longest.max(asked.elapsed());
                thread::sleep(Duration::from_micros(50));
            }
            longest
        });
        let (state, arg) = (shared.clone(), format!("t1\tkeep {rev}@{ids}"));
        let caller = thread::spawn(move || {
            let (before, started) = (crate::earlier::read(), std::time::Instant::now());
            let answer = request(&state, 1, &arg);
            (answer, crate::earlier::read() - before, started.elapsed())
        });
        let sent = rx.recv_timeout(Duration::from_secs(60)).unwrap();
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        let waited = other.join().unwrap();
        let run = Value::parse(sent.as_bytes()).unwrap().text("run");
        let line = format!(r#"{{"event":"control","run":"{run}","result":"Kept"}}"#);
        shared.lock().unwrap().event(&line).unwrap();
        let (answer, read, took) = caller.join().unwrap();
        assert_eq!(answer.unwrap(), "Kept");
        let v = Value::parse(sent.as_bytes()).unwrap();
        let rows: Vec<_> = v.get("selection").unwrap().children().collect();
        assert_eq!(rows.len(), 100);
        assert_eq!(rows[0].value.text("id"), "m98");
        assert!(
            rows[99]
                .value
                .text("text")
                .starts_with("answer number 9998 ")
        );
        eprintln!(
            "keep of 100 earlier rows: read {read} of {len} bytes in {took:?}, \
             another room waited at most {waited:?}"
        );
        assert!(
            read <= len + 64 * 1024,
            "read {read} bytes of a file of {len}"
        );
        // Stale, out of order or malformed: refused with nothing read.
        let state = shared.clone();
        let refusals = thread::spawn(move || {
            let shared = state;
            let before = crate::earlier::read();
            for (arg, stale) in [
                (format!("{}@{ids}", rev - 1), true),
                (format!("{rev}@200,100"), false),
                (format!("{rev}@100,100"), false),
                (format!("{rev}@100,x"), true),
                (format!("{rev}@100:5..2,200"), false),
            ] {
                let error = request(&shared, 1, &format!("t1\tkeep {arg}")).unwrap_err();
                assert_eq!(
                    error.starts_with("Conversation or selection changed"),
                    stale,
                    "{arg}: {error}"
                );
            }
            assert_eq!(
                crate::earlier::read(),
                before,
                "a refused selection read the file"
            );
        });
        refusals.join().unwrap();
        assert!(rx.try_recv().is_err());
        shared.lock().unwrap().rooms.clear();
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The host is not locked while a selection's earlier entries are
    /// read. If another conversation has taken the slot by the time it is
    /// locked again, what was read is not that conversation's, whatever
    /// the numbers say, and the selection is refused.
    #[test]
    fn what_was_read_for_one_room_is_refused_for_another_in_its_slot() {
        let (shared, rx) = keeper();
        let dir = std::env::temp_dir().join(format!("roost-swap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fill = |name: &str, said: &str| {
            let log = crate::earlier::Log::at(dir.join(name).to_str().unwrap());
            shared.lock().unwrap().rooms[0].earlier = log;
            let run = prompt(&shared, &rx, "a prompt");
            for n in 0..600 {
                let item = format!(r#""event":"item","id":"m{n}","kind":"agent","text":"{said}""#);
                event(&shared, &run, &item);
            }
            event(&shared, &run, r#""event":"done""#);
        };
        fill("1", "the first room");
        let rev = shared.lock().unwrap().rooms[0].rev;
        let arg = format!("{rev}@2,3");
        let found = read(&shared, 0, Some("t1"), &arg).unwrap();
        assert_eq!(found.rows.len(), 2);
        assert!(found.rows.iter().all(|row| row.text == "the first room"));
        // Unchanged, the selection is sent.
        let state = shared.clone();
        let (again, text) = (read(&shared, 0, Some("t1"), &arg).unwrap(), arg.clone());
        let caller =
            thread::spawn(move || send(&state, 0, Some("t1"), ("keep", &text, true), &again));
        let sent = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(sent.contains("the first room"));
        let run = Value::parse(sent.as_bytes()).unwrap().text("run");
        let reply = format!(r#"{{"event":"control","run":"{run}","result":"Kept"}}"#);
        shared.lock().unwrap().event(&reply).unwrap();
        assert_eq!(caller.join().unwrap().unwrap(), "Kept");
        // A request guarded for another conversation reads nothing.
        let before = crate::earlier::read();
        assert_eq!(read(&shared, 0, Some("other"), &arg).err().unwrap(), STALE);
        assert_eq!(crate::earlier::read(), before);
        // Another room takes the slot: the same thread, revision, numbers
        // and count of replaced records, and a file of its own.
        let old = std::mem::take(&mut shared.lock().unwrap().rooms[0]);
        fill("2", "another room");
        {
            let h = shared.lock().unwrap();
            assert_eq!(
                (h.rooms[0].rev, h.rooms[0].replaced()),
                (rev, old.replaced())
            );
            assert_eq!(h.rooms[0].thread, "t1");
        }
        let refused = send(&shared, 0, Some("t1"), ("keep", &arg, true), &found);
        assert_eq!(refused.err().unwrap(), STALE);
        assert!(
            rx.try_recv().is_err(),
            "the first room's text was sent for another"
        );
        drop(old);
        shared.lock().unwrap().rooms.clear();
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A message that left the window long ago is kept as it was shown,
    /// by the number the view knows it by. Once a later entry has taken
    /// its place that number names nothing, and the view is told to
    /// select again.
    #[test]
    fn an_entry_that_left_the_window_is_still_kept_by_its_number() {
        let (shared, rx) = keeper();
        let dir = std::env::temp_dir().join(format!("roost-kept-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = crate::earlier::Log::at(dir.join("1").to_str().unwrap());
        shared.lock().unwrap().rooms[0].earlier = log;
        let first = prompt(&shared, &rx, "the first prompt");
        let file = dir.join("long.md");
        let long = std::fs::File::create(&file).unwrap();
        long.set_len(90_000).unwrap();
        let item = |run: &str, id: &str, text: &str| {
            event(
                &shared,
                run,
                &format!(r#""event":"item","id":"{id}","kind":"agent","text":"{text}""#),
            );
        };
        item(&first, "early", "an early answer");
        event(
            &shared,
            &first,
            &format!(
                r#""event":"item","id":"long","kind":"agent","file":"{}","start":0,"end":90000"#,
                file.display()
            ),
        );
        item(&first, "draft", "a draft that is revised late");
        for n in 0..600 {
            item(&first, &format!("m{n}"), "filler");
        }
        {
            let h = shared.lock().unwrap();
            let room = &h.rooms[0];
            assert_eq!((room.entries.len(), room.entries[0].id), (512, 93));
            assert!(room.earlier().is_some_and(|earlier| earlier.len > 0));
        }
        // The turn still runs, so nothing of it can be kept yet.
        let rev = shared.lock().unwrap().rooms[0].rev;
        assert!(request(&shared, 1, &format!("t1\tkeep {rev}@2")).is_err());
        // A late revision of the draft, then the end of the turn.
        item(&first, "draft", "the draft as revised");
        event(&shared, &first, r#""event":"done""#);
        let rev = shared.lock().unwrap().rooms[0].rev;
        let keep = |arg: &str| {
            let arg = format!("t1\tkeep {rev}@{arg}");
            let (sent, answer) = ask(&shared, &rx, &arg, r#""result":"Kept""#);
            assert_eq!(answer, "Kept");
            let v = Value::parse(sent.as_bytes()).unwrap();
            let rows = v.get("selection").unwrap().children().map(|c| c.value);
            rows.map(|row| {
                let span = row.get("end").map(|end| end.raw_id());
                (row.text("id"), row.text("text"), span)
            })
            .collect::<Vec<_>>()
        };
        let text = |id: &str, text: &str| (id.to_string(), text.to_string(), None);
        assert_eq!(keep("2"), [text("early", "an early answer")]);
        assert_eq!(
            keep("1,2,3:0..65536,3:65536..90000,100"),
            [
                text("prompt-1", "the first prompt"),
                text("early", "an early answer"),
                ("long".into(), String::new(), Some("90000".into())),
                text("m95", "filler"),
            ]
        );
        // The draft was item 4. Its final form is the newest entry.
        let newest = shared.lock().unwrap().rooms[0].entries.back().unwrap().id;
        assert_eq!(
            keep(&newest.to_string()),
            [text("draft", "the draft as revised")]
        );
        for refused in ["4", "2,4", "2,1", "3:0..90001", "2:0..99"] {
            let arg = format!("t1\tkeep {rev}@{refused}");
            let error = request(&shared, 1, &arg).unwrap_err();
            assert_eq!(
                error.starts_with("Conversation or selection changed"),
                refused.contains('4'),
                "{refused}: {error}"
            );
        }
        assert!(rx.try_recv().is_err());
        shared.lock().unwrap().rooms.clear();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_selection_is_named_by_run_and_item_and_other_actions_pass_through() {
        let (shared, rx) = keeper();
        let run = prompt(&shared, &rx, "first");
        event(
            &shared,
            &run,
            r#""event":"item","id":"answer","kind":"agent","text":"answer to first""#,
        );
        // The turn is still active, so its items cannot be selected yet.
        assert!(request(&shared, 1, "keep 2").is_err());
        event(&shared, &run, r#""event":"done""#);
        let rev = shared.lock().unwrap().rooms[0].rev;
        let arg = format!("t1\tkeep {rev}@1,2:7..9");
        let (sent, answer) = ask(&shared, &rx, &arg, r#""result":"Kept \u00e9""#);
        assert_eq!(answer, "Kept é");
        let v = Value::parse(sent.as_bytes()).unwrap();
        assert!(v.get("latest").is_none() && v.text("argument").is_empty());
        let rows: Vec<_> = v
            .get("selection")
            .unwrap()
            .children()
            .map(|c| c.value)
            .collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].text("id"), "prompt-1");
        assert_eq!(
            (rows[0].text("run"), rows[0].text("text")),
            (run.clone(), "first".into())
        );
        assert!(rows[0].get("start").is_none());
        assert_eq!(
            (rows[1].text("id"), rows[1].text("run")),
            ("answer".into(), run)
        );
        assert_eq!(rows[1].text("text"), "answer to first");
        assert_eq!(rows[1].get("start").unwrap().raw(), b"7");
        assert_eq!(rows[1].get("end").unwrap().raw(), b"9");

        let (sent, answer) = ask(
            &shared,
            &rx,
            "open abc:1..2",
            r#""result":"Touchstone abc\nb""#,
        );
        let v = Value::parse(sent.as_bytes()).unwrap();
        assert_eq!(
            (v.text("action"), v.text("argument")),
            ("open".into(), "abc:1..2".into())
        );
        assert!(v.get("selection").is_none() && v.get("latest").is_none());
        assert_eq!(answer, "Touchstone abc\nb");
        let (sent, _) = ask(
            &shared,
            &rx,
            "keep 2026/12/19/084200.md:0..5",
            r#""result":"Kept""#,
        );
        let v = Value::parse(sent.as_bytes()).unwrap();
        assert_eq!(v.text("argument"), "2026/12/19/084200.md:0..5");
        assert!(v.get("selection").is_none() && v.get("latest").is_none());
        let (sent, _) = ask(&shared, &rx, "", r#""result":"Touchstones""#);
        assert!(
            Value::parse(sent.as_bytes())
                .unwrap()
                .text("action")
                .is_empty()
        );
        // A reply that is not text is an error, never something to show.
        assert_eq!(
            ask(&shared, &rx, "list", r#""result":{"a":1}"#).1,
            "!invalid reference reply"
        );

        for refused in [
            "other\tkeep",
            &format!("keep {}@2", rev + 1),
            "keep 2,1",
            "keep 9",
            "keep 2:9..7",
            "keep 2:0..99",
            "keep x",
            "list\0",
        ] {
            assert!(request(&shared, 1, refused).is_err(), "{refused}");
        }
        assert!(request(&shared, 2, "list").is_err());
        assert!(request(&shared, 0, "list").is_err());
        assert!(
            rx.try_recv().is_err(),
            "a refused request reached the backend"
        );
    }

    #[test]
    fn a_backend_without_references_refuses_in_its_own_name() {
        let (tx, rx) = sync_channel(8);
        let shared = host(crate::codex::new(tx));
        shared.lock().unwrap().rooms[0].thread = "saved".into();
        for action in [
            "keep",
            "list",
            "work abc task",
            "agent abc task",
            "accept abc",
            "draft",
        ] {
            let error = request(&shared, 1, action).unwrap_err();
            assert!(
                error.starts_with("codex does not offer Touchstone actions"),
                "{error}"
            );
        }
        assert!(rx.try_recv().is_err());

        let (tx, rx) = sync_channel(8);
        let plain = b"{\"version\":1,\"provider\":\"plain\",\"capabilities\":[\"resume\"]}\n";
        let shared = host(crate::bridge::hello(tx, &plain[..]).unwrap());
        shared.lock().unwrap().rooms[0].thread = "saved".into();
        let error = request(&shared, 1, "keep").unwrap_err();
        assert!(
            error.starts_with("plain does not offer Touchstone actions"),
            "{error}"
        );
        assert!(rx.try_recv().is_err());

        // A keeper with nothing saved yet has nothing to ask about.
        let (shared, rx) = keeper();
        assert!(
            request(&shared, 1, "list")
                .unwrap_err()
                .contains("saved conversation")
        );
        assert!(rx.try_recv().is_err());
    }
}
