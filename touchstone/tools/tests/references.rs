//! A client keeps, lists and reopens references over standard I/O. Every
//! packet crosses a process restart, so nothing here depends on a live turn.
#![cfg(unix)]
use std::{
    fs, io,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove reference fixture");
    }
}

const LAUNCHER: &str = r#"#!/bin/sh
echo "$1" >> calls
case "$1" in
    partial*) printf 'half an ans'; exit 1 ;;
    *) printf 'answer to %s' "$1" ;;
esac
"#;

fn field(line: &str, name: &str) -> Option<String> {
    let rest = line.split_once(&format!(r#""{name}":""#))?.1;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

struct Client<'a> {
    dir: &'a Path,
    launcher: PathBuf,
}

impl Client<'_> {
    fn packet(&self, packet: &str) -> io::Result<String> {
        let mut client = Command::new(env!("CARGO_BIN_EXE_ts"))
            .arg("--stdio")
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.dir)
            .env("TOUCHSTONE_AGENT", &self.launcher)
            .current_dir(self.dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        writeln!(client.stdin.take().expect("pipe"), "{packet}")?;
        let out = client.wait_with_output()?;
        assert!(out.status.success());
        String::from_utf8(out.stdout).map_err(io::Error::other)
    }

    fn send(&self, thread: &str, run: &str, text: &str) -> io::Result<String> {
        self.packet(&format!(
            r#"{{"op":"send","thread":"{thread}","run":"{run}","text":"{text}"}}"#
        ))
    }

    /// One private reply per request, never a turn event.
    fn ask(&self, thread: &str, fields: &str) -> io::Result<Result<String, String>> {
        let out = self.packet(&format!(
            r#"{{"op":"reference","slot":1,"run":"c1","thread":"{thread}",{fields}}}"#
        ))?;
        let mut lines = out.lines();
        let greeting = lines.next().expect("greeting");
        assert!(greeting.contains(r#""references""#), "{greeting}");
        let reply = lines.next().expect("reply");
        assert!(lines.next().is_none(), "{out}");
        assert!(
            reply.starts_with(r#"{"event":"control","run":"c1","#),
            "{reply}"
        );
        Ok(field(reply, "result").ok_or_else(|| field(reply, "error").expect("result or error")))
    }

    fn act(
        &self,
        thread: &str,
        action: &str,
        argument: &str,
    ) -> io::Result<Result<String, String>> {
        self.ask(
            thread,
            &format!(r#""action":"{action}","argument":"{argument}""#),
        )
    }
}

// The dated working file of the first answer, outside the Git directory.
fn shown_file(dir: &Path) -> Option<PathBuf> {
    fs::read_dir(dir).ok()?.flatten().find_map(|entry| {
        let path = entry.path();
        if entry.file_name() == ".git" {
            None
        } else if path.is_dir() {
            shown_file(&path)
        } else {
            (fs::read(&path).ok()? == b"answer to first").then_some(path)
        }
    })
}

fn kept(reply: Result<String, String>) -> String {
    let text = reply.expect("kept");
    let id = text.strip_prefix("Kept ").expect("kept ID");
    assert!(id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit()));
    id.into()
}

fn bindings(listing: &str) -> usize {
    listing.lines().filter(|l| l.contains("  pinned  ")).count()
}

#[test]
fn branch_from_a_late_selection_recovers_only_the_original_prefix() -> io::Result<()> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../target")
        .canonicalize()?
        .join(format!("passage-fork-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let _fixture = Project(dir.clone());
    let launcher = dir.join("launcher");
    fs::write(&launcher, LAUNCHER)?;
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700))?;
    let client = Client {
        dir: &dir,
        launcher,
    };
    let id = field(&client.send("", "one", "first")?, "thread").expect("session");
    client.send(&id, "two", "later")?;
    let selected = kept(client.ask(&id, r#""action":"keep","selection":[{"run":"one","id":"answer","text":"answer to first","start":10,"end":15}]"#)?);
    let parent = fs::read(dir.join("calls"))?;
    assert!(client.act(&id, "branch", "missing")?.is_err());
    let child = client
        .act(&id, "branch", &selected)?
        .expect("branch from original");
    assert_ne!(id, child);
    assert_eq!(fs::read(dir.join("calls"))?, parent);
    let preview = client.act(&child, "preview", "")?.expect("child selection");
    assert!(preview.ends_with("\nfirst"), "{preview}");
    let old = kept(client.ask(&child, r#""action":"keep","latest":"one""#)?);
    assert!(
        client
            .act(&child, "open", &old)?
            .expect("open")
            .ends_with("answer to first")
    );
    assert!(
        client
            .ask(&child, r#""action":"keep","latest":"two""#)?
            .is_err()
    );
    assert!(
        client
            .send(&child, "three", "feedback")?
            .contains("answer to feedback")
    );
    assert!(
        client
            .ask(&id, r#""action":"keep","latest":"three""#)?
            .is_err()
    );
    assert!(
        client
            .ask(&id, r#""action":"keep","latest":"two""#)?
            .is_ok()
    );
    Ok(())
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one history carried through each request a client can make"
)]
fn a_client_keeps_and_reopens_what_the_history_recorded() -> io::Result<()> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../target")
        .canonicalize()?
        .join(format!("references-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let _fixture = Project(dir.clone());
    let launcher = dir.join("launcher");
    fs::write(&launcher, LAUNCHER)?;
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700))?;
    let client = Client {
        dir: &dir,
        launcher,
    };

    let first = client.send("", "one", "first")?;
    assert!(first.contains("answer to first"), "{first}");
    let id = field(&first, "thread").expect("session");
    let root = dir.join(".touchstone/sessions").join(&id).join("prime");
    assert_eq!(
        client.act(&id, "path", "")?,
        Ok(root.canonicalize()?.display().to_string())
    );

    // With no selection the reply of the newest displayed prompt is kept.
    let whole = kept(client.ask(&id, r#""action":"keep","argument":"","latest":"one""#)?);
    assert_eq!(
        client.act(&id, "open", &whole)?,
        Ok(format!("Touchstone {whole}\nanswer to first"))
    );
    assert_eq!(
        client.act(&id, "preview", "")?,
        client.act(&id, "open", &whole)?
    );
    let listing = client.act(&id, "list", "")?.expect("list");
    assert!(listing.starts_with("Touchstones · "), "{listing}");
    assert!(listing.contains(&format!("{whole}  pinned  ")), "{listing}");
    assert_eq!(client.act(&id, "", "")?, Ok(listing));

    // A displayed passage is paired with the record by run and item.
    let shown = r#""run":"one","id":"answer","text":"answer to first""#;
    let passage = kept(client.ask(
        &id,
        &format!(r#""action":"keep","argument":"","selection":[{{{shown},"start":7,"end":9}}]"#),
    )?);
    assert_eq!(
        client.act(&id, "open", &passage)?,
        Ok(format!("Touchstone {passage}\nto"))
    );
    let both = kept(client.ask(
        &id,
        &format!(
            r#""action":"keep","argument":"","selection":[{{"run":"one","id":"prompt-user","text":"first"}},{{{shown}}}]"#
        ),
    )?);
    assert_eq!(
        client.act(&id, "open", &both)?,
        Ok(format!("Touchstone {both}\nfirst\nanswer to first"))
    );
    // With no text the client shows the recorded file itself. The same
    // run and item resolve it, and the range counts bytes of that file.
    let unshown = r#""run":"one","id":"answer""#;
    let direct = kept(client.ask(
        &id,
        &format!(r#""action":"keep","argument":"","selection":[{{{unshown},"start":7,"end":9}}]"#),
    )?);
    assert_eq!(
        client.act(&id, "open", &direct)?,
        Ok(format!("Touchstone {direct}\nto"))
    );
    let entire = kept(client.ask(
        &id,
        &format!(r#""action":"keep","argument":"","selection":[{{{unshown}}}]"#),
    )?);
    assert_eq!(
        client.act(&id, "open", &entire)?,
        Ok(format!("Touchstone {entire}\nanswer to first"))
    );
    let count = bindings(&client.act(&id, "list", "")?.expect("list"));
    assert_eq!(count, 5);
    for refused in [
        r#""selection":[{"run":"one","id":"answer","start":9,"end":7}]"#,
        r#""selection":[{"run":"one","id":"answer","start":0,"end":99}]"#,
        r#""selection":[{"run":"one","id":"commentary-1"}]"#,
        r#""selection":[{"run":"zero","id":"answer"}]"#,
        r#""selection":[{"run":"one","id":"answer","text":"answer to something else"}]"#,
        r#""selection":[{"run":"one","id":"answer","text":"answer to first","start":9,"end":7}]"#,
        r#""selection":[{"run":"one","id":"answer","text":"answer to first","start":0,"end":99}]"#,
        r#""selection":[{"run":"one","id":"commentary-1","text":"Looking"}]"#,
        r#""selection":[{"run":"zero","id":"answer","text":"answer to first"}]"#,
        r#""selection":[]"#,
    ] {
        let reply = client.ask(&id, &format!(r#""action":"keep","argument":"",{refused}"#))?;
        assert!(reply.is_err(), "{refused} {reply:?}");
    }

    // The file on screen was edited to other words of the same length. A
    // range counts bytes of what was shown, which is no longer the recording,
    // so it is refused. The whole message is still the recording.
    let edited = shown_file(&dir).expect("the dated file of the answer");
    fs::write(&edited, "answer TO first")?;
    let ranged =
        format!(r#""action":"keep","argument":"","selection":[{{{unshown},"start":7,"end":9}}]"#);
    let reply = client.ask(&id, &ranged)?;
    assert!(reply.is_err(), "a range of edited text was kept: {reply:?}");
    let recorded = kept(client.ask(
        &id,
        &format!(r#""action":"keep","argument":"","selection":[{{{unshown}}}]"#),
    )?);
    assert_eq!(
        client.act(&id, "open", &recorded)?,
        Ok(format!("Touchstone {recorded}\nanswer to first"))
    );
    fs::write(&edited, "answer to first")?;
    kept(client.ask(&id, &ranged)?);

    // A Git address needs no display. The first column of a row is one.
    let messages = client.act(&id, "messages", "")?.expect("messages");
    let mut rows = messages.lines();
    assert_eq!(
        rows.next(),
        Some(&*root.canonicalize()?.display().to_string())
    );
    let address = rows
        .next()
        .and_then(|row| row.split_whitespace().next())
        .expect("message row");
    assert_eq!(rows.count(), 1, "one prompt and one reply so far");
    let dated = address.split_once(':').expect("REV:PATH").1;
    let answer = fs::read_dir(root.join(Path::new(dated).parent().expect("dated directory")))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .find(|path| fs::read_to_string(path).is_ok_and(|body| body == "answer to first"))
        .expect("answer document");
    let dated = answer
        .strip_prefix(root.canonicalize()?)
        .or_else(|_| answer.strip_prefix(&root))
        .expect("relative path")
        .display()
        .to_string();
    let by_path = kept(client.act(&id, "keep", &format!("{dated}:0..6"))?);
    assert_eq!(
        client.act(&id, "open", &by_path)?,
        Ok(format!("Touchstone {by_path}\nanswer"))
    );
    assert_eq!(
        client.act(&id, "open", &format!("{dated}:10..15"))?,
        Ok(format!("Touchstone {dated}:10..15\nfirst"))
    );
    assert!(client.act(&id, "keep", "../bad.md")?.is_err());
    assert!(client.act(&id, "keep", "2026/01/01/000000.md")?.is_err());
    assert!(client.act(&id, "messages", "soon")?.is_err());

    // Append cites the passage and leaves the kept original as it was.
    let saved = client
        .act(&id, "append", &format!("{passage} {whole}"))?
        .expect("append");
    assert!(saved.starts_with("Saved "), "{saved}");
    assert_eq!(fs::read_to_string(&answer)?, "answer to firstto");
    assert_eq!(
        client.act(&id, "open", &whole)?,
        Ok(format!("Touchstone {whole}\nanswer to first"))
    );
    assert!(
        client
            .act(&id, "append", &format!("{both} {whole}"))?
            .is_err()
    );
    let count = bindings(&client.act(&id, "list", "")?.expect("list"));
    assert_eq!(count, 8);

    // A failed launcher leaves partial output under the answer's key.
    let failed = client.send(&id, "two", "partial then stop")?;
    assert!(failed.contains(r#""event":"error""#), "{failed}");
    assert!(
        fs::read_dir(answer.parent().expect("dated directory"))?
            .filter_map(Result::ok)
            .any(|e| fs::read_to_string(e.path()).is_ok_and(|body| body == "half an ans")),
        "expected the partial output on record"
    );
    // So does a turn whose provider could not be reached at all.
    let unreachable = Client {
        dir: &dir,
        launcher: dir.join("missing-launcher"),
    };
    let failed = unreachable.send(&id, "three", "nobody answers")?;
    assert!(failed.contains(r#""event":"error""#), "{failed}");
    let h = touchstone_history::History::open(&root)?;
    for run in ["two", "three"] {
        let key = touchstone_history::item_key(run, "answer", "complete")?;
        assert!(h.find_event(&key)?.is_some(), "no receipt for {run}");
        let reply = client.ask(
            &id,
            &format!(r#""action":"keep","argument":"","latest":"{run}""#),
        )?;
        assert!(
            reply.as_ref().is_err_and(|e| e.contains("nothing kept")),
            "{run} {reply:?}"
        );
    }
    // Choosing the failed turn's text by hand does not make it an answer.
    // The view shows exactly what was recorded, so only the outcome differs.
    for (run, text) in [("two", "half an ans"), ("three", "")] {
        let reply = client.ask(
            &id,
            &format!(
                r#""action":"keep","argument":"","selection":[{{"run":"{run}","id":"answer","text":"{text}"}}]"#
            ),
        )?;
        assert!(
            reply.as_ref().is_err_and(|e| e.contains("nothing kept")),
            "selected {run} {reply:?}"
        );
    }
    // Naming the recorded file with no text is the same choice.
    for run in ["two", "three"] {
        let reply = client.ask(
            &id,
            &format!(
                r#""action":"keep","argument":"","selection":[{{"run":"{run}","id":"answer"}}]"#
            ),
        )?;
        assert!(
            reply.as_ref().is_err_and(|e| e.contains("nothing kept")),
            "unshown {run} {reply:?}"
        );
    }
    // The prompt of that turn and an earlier turn's answer are still choices.
    let mixed = kept(client.ask(
        &id,
        r#""action":"keep","argument":"","selection":[{"run":"one","id":"answer","text":"answer to first"},{"run":"two","id":"prompt-user","text":"partial then stop"}]"#,
    )?);
    assert_eq!(
        client.act(&id, "open", &mixed)?,
        Ok(format!(
            "Touchstone {mixed}\nanswer to first\npartial then stop"
        ))
    );
    let count = count + 1;
    // The error text recorded for run three is not a reply to select either.
    let receipt = h
        .find_event(&touchstone_history::item_key(
            "three", "answer", "complete",
        )?)?
        .expect("failure receipt")
        .1;
    assert!(receipt.contains("Role: failure"), "{receipt}");
    // Neither is a run that never reached this history, or no run at all.
    for fields in [
        r#""action":"keep","argument":"","latest":"four""#,
        r#""action":"keep","argument":"","latest":"""#,
        r#""action":"keep","argument":"""#,
        r#""action":"keep","argument":"7""#,
    ] {
        let reply = client.ask(&id, fields)?;
        assert!(reply.is_err(), "{fields} {reply:?}");
    }
    let listing = client.act(&id, "list", "")?.expect("list");
    assert_eq!(bindings(&listing), count, "a refused keep bound something");
    assert_eq!(
        client.act(&id, "preview", "")?,
        client.act(&id, "open", &mixed)?,
        "the newest reference is still the last one a person kept"
    );

    // Actions this history does not offer to a client say so.
    for action in ["work", "agent", "cancel", "accept", "decline"] {
        let reply = client.act(&id, action, &whole)?;
        assert!(
            reply.as_ref().is_err_and(|e| e.contains("does not offer")),
            "{action} {reply:?}"
        );
    }
    assert!(client.act(&id, "draft", "")?.is_err());
    assert!(client.act(&id, "rebase", "")?.is_err());
    assert!(client.act(&id, "open", "job-1")?.is_err());
    assert!(client.act(&id, "preview", "abc")?.is_err());
    assert!(client.act(&id, "list", "not hex")?.is_err());
    assert!(client.act("", "list", "")?.is_err());
    assert!(client.act("0123456789abcdef", "list", "")?.is_err());

    // A short ID written by an earlier client still lists, opens and previews.
    let pin = h.original(&dated)?;
    let origin = h.tip(h.branch())?;
    let (short, branch) = ("0123456789abcdef", "job-0123456789abcdef");
    h.fork(branch, &origin)?;
    h.event(
        branch,
        &origin,
        &format!(
            "{branch}\tpinned\t{1}\t{0}\t\t\nInput: {0}:{1}:0..6\nOrigin: {origin}\n",
            pin.revision, pin.path
        ),
    )?;
    let listing = client.act(&id, "list", "0123")?.expect("list");
    assert_eq!(
        listing.lines().nth(1),
        Some(&*format!("{short}  pinned  {}", pin.path)),
        "{listing}"
    );
    assert_eq!(
        client.act(&id, "open", short)?,
        Ok(format!("Touchstone {short}\nanswer"))
    );
    let preview = client.act(&id, "preview", short)?.expect("preview");
    assert!(
        preview.starts_with(&format!("Touchstone {short} · pinned\nBranch: {branch}\n"))
            && preview.contains("\nanswer\n"),
        "{preview}"
    );
    assert_eq!(
        bindings(&client.act(&id, "list", "")?.expect("list")),
        count + 1,
        "the receipt joins the bindings in one list"
    );
    // No latest-answer fallback for comments. Validate the *whole* selection
    // before saving even the note, including when a later member is stale.
    let tip = h.tip(h.branch())?;
    for selection in [
        String::new(),
        r#","selection":[]"#.into(),
        format!(r#","selection":[{{{shown},"start":0,"end":99}}]"#),
        format!(r#","selection":[{{{shown}}},{{"run":"one","id":"answer","text":"stale"}}]"#),
        r#","selection":[{"run":"two","id":"answer","text":"half an ans"}]"#.into(),
    ] {
        let args =
            format!(r#""action":"comment","argument":"private note","latest":"one"{selection}"#);
        assert!(client.ask(&id, &args)?.is_err());
        assert_eq!(h.tip(h.branch())?, tip);
    }
    let args = format!(r#""action":"comment","argument":"   ","selection":[{{{shown}}}]"#);
    assert!(client.ask(&id, &args)?.is_err());
    assert_eq!(h.tip(h.branch())?, tip);
    let args = format!(
        r#""action":"comment","argument":"A note\n\n/agent stays text","selection":[{{{shown},"start":7,"end":9}},{{{shown},"start":10,"end":15}}]"#
    );
    let reply = client.ask(&id, &args)?.expect("comment");
    let group = reply
        .lines()
        .next()
        .expect("comment receipt")
        .strip_prefix("Comment saved ")
        .expect("binding ID");
    assert_eq!(
        client.act(&id, "open", group)?,
        Ok(format!(
            "Touchstone {group}\nto\nfirst\nA note\n\n/agent stays text"
        ))
    );
    // No request above reached a provider.
    assert_eq!(
        fs::read_to_string(dir.join("calls"))?,
        "first\npartial then stop\n"
    );
    Ok(())
}

#[test]
fn cli_group_is_already_a_client_reference() -> io::Result<()> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../target")
        .canonicalize()?
        .join(format!("cli-binding-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let _fixture = Project(dir.clone());
    let launcher = dir.join("launcher");
    fs::write(&launcher, LAUNCHER)?;
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700))?;
    let client = Client {
        dir: &dir,
        launcher,
    };
    let id = field(&client.send("", "one", "first")?, "thread").expect("session");
    let root = client.act(&id, "path", "")?.expect("checkout");
    // Neither the picker nor the client list should promote a Git subject
    // into a prompt or a binding, even when resuming an old checkout.
    let h = touchstone_history::History::open(Path::new(&root))?;
    for facts in ["Action: Role: user", "Action: Members: not a binding"] {
        h.event(h.branch(), &h.tip(h.branch())?, facts)?;
    }
    let sessions = client.packet(r#"{"op":"sessions","run":"picker"}"#)?;
    assert_eq!(field(&sessions, "preview").as_deref(), Some("first"));
    let out = Command::new(env!("CARGO_BIN_EXE_longhand"))
        .args(["bind", "--name", "Both sides", "--last", "2"])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &dir)
        .env("TOUCHSTONE_HISTORY", root)
        .current_dir(&dir)
        .output()?;
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let group = str::from_utf8(&out.stdout)
        .map_err(io::Error::other)?
        .trim();
    let listing = client.act(&id, "list", "")?.expect("list");
    assert_eq!(bindings(&listing), 1);
    assert!(
        listing.contains(group) && listing.contains("Both sides"),
        "{listing}"
    );
    client.send(&id, "two", "later")?;
    assert_eq!(
        client.act(&id, "open", group)?,
        Ok(format!("Touchstone {group}\nfirst\nanswer to first"))
    );
    assert_eq!(fs::read_to_string(dir.join("calls"))?, "first\nlater\n");
    Ok(())
}

#[test]
fn edit_one_note_without_rewriting_a_binding_or_a_turn() -> io::Result<()> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../target")
        .canonicalize()?
        .join(format!("edit-note-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let _fixture = Project(dir.clone());
    let launcher = dir.join("launcher");
    fs::write(&launcher, LAUNCHER)?;
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700))?;
    let client = Client {
        dir: &dir,
        launcher,
    };
    let id = field(&client.send("", "one", "first")?, "thread").expect("session");
    let root = PathBuf::from(client.act(&id, "path", "")?.expect("checkout"));
    let h = touchstone_history::History::open(&root)?;
    let reply = client.ask(&id, r#""action":"comment","argument":"old note  ","selection":[{"run":"one","id":"answer","text":"answer to first","start":10,"end":15}]"#)?.expect("comment");
    let mut lines = reply.lines();
    let group = lines
        .next()
        .and_then(|l| l.strip_prefix("Comment saved "))
        .expect("binding");
    let original = lines
        .next()
        .and_then(|l| l.strip_prefix("Markdown "))
        .expect("note");
    let file = PathBuf::from(lines.next().expect("path"));
    let open = |target: &str| client.act(&id, "edit", target);
    let save = |base: &str, body: &str| client.act(&id, "revise", &format!("{base} {body}"));
    let snapshot = open(group)?.expect("open note");
    assert_eq!(field(&snapshot, "revision").as_deref(), Some(original));
    assert_eq!(field(&snapshot, "text").as_deref(), Some("old note  "));
    assert_eq!(open(original)?, Ok(snapshot));
    let answer = shown_file(&root).expect("answer");
    let other = h.original(
        answer
            .strip_prefix(&root)
            .expect("local")
            .to_str()
            .expect("UTF-8"),
    )?;
    check_comments(&client, &id, &h, group, &other)?;
    let tip = h.tip(h.branch())?;
    for invalid in ["HEAD", &original[..8], &other.revision] {
        assert!(open(invalid)?.is_err());
        assert!(save(invalid, "wrong target")?.is_err());
    }
    assert!(save(group, "not a document")?.is_err());
    assert!(save(original, "    ")?.is_err());
    assert_eq!(h.tip(h.branch())?, tip);
    // Joining an unrelated turn does not invalidate the note's base.
    client.send(&id, "two", "second")?;
    let next = save(original, "  revised 🌋  ")?.expect("save");
    let latest = next.strip_prefix("Saved ").expect("new note ID");
    assert_ne!(latest, original);
    assert_eq!(fs::read_to_string(&file)?, "  revised 🌋  ");
    let tip = h.tip(h.branch())?;
    assert_eq!(save(latest, "  revised 🌋  ")?, Ok(next.clone()));
    assert!(save(original, "stale")?.is_err());
    assert_eq!(h.tip(h.branch())?, tip);
    assert_eq!(
        client.act(&id, "open", group)?,
        Ok(format!("Touchstone {group}\nfirst\nold note  "))
    );
    assert_eq!(
        field(&open(group)?.expect("reopen"), "revision").as_deref(),
        Some(latest)
    );
    // Same byte length, different words. Don't overwrite, don't guess by size.
    fs::write(&file, "  changed 🌋  ")?;
    assert!(save(latest, "losing draft")?.is_err());
    assert_eq!(h.tip(h.branch())?, tip);
    assert_eq!(fs::read_to_string(&file)?, "  changed 🌋  ");
    fs::write(&answer, "unpublished answer draft")?;
    let newer = open(group)?.expect("capture just this file");
    assert_eq!(field(&newer, "text").as_deref(), Some("  changed 🌋  "));
    assert_ne!(field(&newer, "revision").as_deref(), Some(latest));
    let shared = field(&newer, "revision").expect("captured base");
    let (a, b) = std::thread::scope(|scope| {
        let a = scope.spawn(|| save(&shared, "first edit"));
        let b = save(&shared, "second edit");
        (a.join().expect("first client"), b)
    });
    let (winner, error) = match (a?, b?) {
        (Ok(_), Err(e)) => ("first edit", e),
        (Err(e), Ok(_)) => ("second edit", e),
        replies => panic!("expected one winner: {replies:?}"),
    };
    assert!(error.starts_with("Note changed"), "{error}");
    assert_eq!(fs::read_to_string(&file)?, winner);
    assert_eq!(fs::read_to_string(&answer)?, "unpublished answer draft");
    assert_eq!(
        h.revisions(&h.tip(h.branch())?, &other.path)?.trim(),
        other.revision
    );
    assert_eq!(fs::read_to_string(dir.join("calls"))?, "first\nsecond\n");
    Ok(())
}

// Lookup is a read, including when the same bytes occur elsewhere. Two
// comments on the same range have separate passage IDs but both apply.
fn check_comments(
    client: &Client<'_>,
    id: &str,
    h: &touchstone_history::History,
    first: &str,
    message: &touchstone_history::Pin,
) -> io::Result<()> {
    let passage = r#"{"run":"one","id":"answer","text":"answer to first","start":10,"end":15}"#;
    let query =
        |parts: &str| client.ask(id, &format!(r#""action":"comments","selection":[{parts}]"#));
    let subset = passage.replace(":10", ":11");
    let twice = format!("{passage},{subset}");
    let add = |parts: &str| -> io::Result<String> {
        let msg = client
            .ask(
                id,
                &format!(r#""action":"comment","argument":"another","selection":[{parts}]"#),
            )?
            .expect("another comment");
        Ok(msg.split_whitespace().nth(2).expect("binding").to_owned())
    };
    let another = add(passage)?;
    let pair = add(&twice)?;
    let tip = h.tip(h.branch())?;
    let hits = |parts: &str| -> io::Result<Vec<String>> {
        Ok(query(parts)?
            .expect("match")
            .lines()
            .skip(1)
            .map(|line| {
                line.split_whitespace()
                    .next()
                    .expect("binding ID")
                    .to_owned()
            })
            .collect())
    };
    assert_eq!(hits(passage)?, [another.as_str(), first]);
    assert_eq!(hits(&twice)?, [pair]);
    assert_eq!(hits(&subset)?, Vec::<String>::new());
    assert_eq!(hits(&format!("{subset},{passage}"))?, Vec::<String>::new());
    assert!(query("")?.is_err());
    assert!(query(&passage.replace("to first", "to other"))?.is_err());
    assert!(query(&passage.replace(":15", ":16"))?.is_err());
    assert_eq!(h.tip(h.branch())?, tip);
    let whole = r#"{"run":"one","id":"answer","text":"answer to first"}"#;
    let note = add(whole)?;
    assert_eq!(hits(whole)?, [note]);
    // A cursor is not the end. Put over a page of newer, unbound
    // passage events between the lookup and the actual comments.
    let mut tip = h.tip(h.branch())?;
    for _ in 0..33 {
        tip = h.event(
            h.branch(),
            &tip,
            &format!("Passage: {}:{}:0..1", message.revision, message.path),
        )?;
    }
    assert_eq!(hits(passage)?, [another.as_str(), first]);
    assert_eq!(h.tip(h.branch())?, tip);
    Ok(())
}

#[path = "references/interrupted.rs"]
mod interrupted;
#[path = "references/revisions.rs"]
mod revisions;
#[path = "references/search.rs"]
mod search;

#[test]
fn independent_note_is_not_a_message_or_a_comment() -> io::Result<()> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../target")
        .canonicalize()?
        .join(format!("new-note-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let _fixture = Project(dir.clone());
    let launcher = dir.join("launcher");
    fs::write(&launcher, LAUNCHER)?;
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700))?;
    let client = Client {
        dir: &dir,
        launcher,
    };
    let id = field(&client.send("", "one", "first")?, "thread").expect("session");
    let root = PathBuf::from(client.act(&id, "path", "")?.expect("checkout"));
    let h = touchstone_history::History::open(&root)?;
    let prior = h.tip(h.branch())?;
    for invalid in ["  ", r"a\u001b", &"a".repeat(128 * 1024 + 1)] {
        assert!(client.act(&id, "new-note", invalid)?.is_err());
    }
    assert!(
        client
            .ask(
                &id,
                r#""action":"new-note","argument":"detached","selection":[]"#
            )?
            .is_err()
    );
    assert_eq!(h.tip(h.branch())?, prior);
    let receipt = client
        .act(&id, "new-note", r"  # 🌋\n/new  ")?
        .expect("created");
    let original = receipt.strip_prefix("Saved ").expect("revision");
    let list = client.act(&id, "list", "")?.expect("notes");
    assert_eq!(bindings(&list), 1);
    let group = list
        .lines()
        .nth(1)
        .expect("binding row")
        .split_whitespace()
        .next()
        .expect("binding ID");
    let first = client.act(&id, "edit", group)?.expect("reopen");
    assert_eq!(field(&first, "revision").as_deref(), Some(original));
    assert_eq!(field(&first, "text").as_deref(), Some("  # 🌋\n/new  "));
    let revised = client
        .act(&id, "revise", &format!("{original} second"))?
        .expect("save");
    assert_ne!(receipt, revised);
    assert_eq!(
        client.act(&id, "open", group)?,
        Ok(format!("Touchstone {group}\n  # 🌋\n/new  "))
    );
    assert_eq!(
        field(
            &client.act(&id, "edit", group)?.expect("working note"),
            "text"
        )
        .as_deref(),
        Some("second")
    );
    assert_eq!(
        bindings(
            &client
                .act(&id, "find-comments", "second")?
                .expect("search results")
        ),
        0
    );
    assert_eq!(fs::read_to_string(dir.join("calls"))?, "first\n");
    Ok(())
}
