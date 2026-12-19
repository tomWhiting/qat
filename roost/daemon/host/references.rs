//! Roost keeps no history of its own. It names what a view shows and asks
//! the backend that owns the conversation to act. A backend that keeps
//! nothing refuses in its own name.
use super::*;
use crate::model::{REFERENCE_TIMEOUT, Reference, Selected};
use std::ops::Range;

const STALE: &str = "Conversation or selection changed · select again";

pub(super) fn request(shared: &Shared, n: usize, arg: &str) -> Result<String, String> {
    if arg.contains('\0') {
        return Err("Invalid Touchstone request".into());
    }
    let slot = n.checked_sub(1).ok_or("Expected slot")?;
    let (guard, arg) = arg
        .split_once('\t')
        .map_or((None, arg), |(g, a)| (Some(g), a));
    let (action, argument) = arg.split_once(' ').unwrap_or((arg, ""));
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
        let (selection, latest, argument) = if action == "keep" && !argument.contains('/') {
            let selection = selections(room, argument)?;
            let latest = selection.is_empty().then(|| latest_prompt(room)).flatten();
            (selection, latest, "")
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
    rx.recv_timeout(REFERENCE_TIMEOUT).unwrap_or_else(|_| {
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

/// `[REV@]ID[:START..END],…` names displayed items in order. An empty
/// selection is no selection: the default belongs to [`latest_prompt`].
fn selections<'a>(room: &'a Room, arg: &str) -> Result<Vec<Selected<'a>>, String> {
    let stale = || String::from(STALE);
    let arg = if let Some((rev, ids)) = arg.split_once('@') {
        if rev.parse::<u64>().ok() != Some(room.rev) {
            return Err(stale());
        }
        ids
    } else {
        arg
    };
    let mut out = vec![];
    if arg.is_empty() {
        return Ok(out);
    }
    let mut last = 0;
    for part in arg.split(',') {
        let (id, bytes) = part.split_once(':').unwrap_or((part, ""));
        let id = id.parse::<u64>().map_err(|_| stale())?;
        let msg = room.entries.iter().find(|e| e.id == id).ok_or_else(stale)?;
        let span = if bytes.is_empty() {
            None
        } else {
            Some(range(bytes)?)
        };
        // The backend holds the bytes of an item kept in a file, so none
        // are read or sent. A range counts from the start of the item and
        // must lie within its length.
        let fits = |s: &std::ops::Range<usize>| match &msg.source {
            Some(source) => s.end as u64 <= source.len(),
            None => msg.body.get(s.clone()).is_some(),
        };
        if msg.id <= last
            || msg.clipped
            || msg.gone
            || msg.key.is_empty()
            || msg
                .body
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
            || !matches!(msg.kind, "agent" | "you")
            || (!room.turn.is_empty() && msg.turn == room.turn)
            || span.as_ref().is_some_and(|s| !fits(s))
        {
            return Err("Select complete text messages in order".into());
        }
        last = msg.id;
        // Neighbouring pages of one item name one passage.
        if msg.source.is_some()
            && let Some(previous) = out.last_mut()
            && previous.text.is_none()
            && (previous.run, previous.id) == (msg.turn.as_str(), msg.key.as_str())
        {
            match (&mut previous.bytes, &span) {
                (Some(held), Some(next)) if held.end == next.start => held.end = next.end,
                (None, None) => {}
                _ => return Err("Select one passage of a long message".into()),
            }
            continue;
        }
        out.push(Selected {
            run: &msg.turn,
            id: &msg.key,
            bytes: span,
            text: msg.source.is_none().then_some(msg.body.as_str()),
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
        // Pages 2, 3 and 4 of the room are the three pages of the answer.
        let whole = ("answer".to_string(), false, None);
        assert_eq!(rows(&selection("2")), std::slice::from_ref(&whole));
        assert_eq!(rows(&selection("2,3,4")), [whole]);
        let passage = |a: &str, b: &str| ("answer".to_string(), false, Some((a.into(), b.into())));
        assert_eq!(
            rows(&selection("3:65536..70000")),
            [passage("65536", "70000")]
        );
        assert_eq!(
            rows(&selection("4:149990..150000")),
            [passage("149990", "150000")]
        );
        assert_eq!(
            rows(&selection("2:60000..65536,3:65536..70000")),
            [passage("60000", "70000")]
        );
        // A prompt held as text still carries it.
        let mixed = rows(&selection("1,2:0..5"));
        assert_eq!(mixed[0], ("prompt-1".to_string(), true, None));
        assert_eq!(mixed[1], passage("0", "5"));
        // The range is checked against the length of the item, 150000.
        for refused in [
            "2:0..150001",
            "4:149999..150001",
            "2:0..5,3:70000..70001",
            "2,3:0..5",
        ] {
            let arg = format!("t1\tkeep {rev}@{refused}");
            assert!(request(&shared, 1, &arg).is_err(), "{refused}");
        }
        assert!(rx.try_recv().is_err());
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
