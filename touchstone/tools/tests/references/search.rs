use super::{
    revisions::{git, session},
    shown_file,
};
use std::{fs, io};
use touchstone_history::History;

fn cli(h: &History, args: &[&str]) -> io::Result<String> {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_longhand"))
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", h.root())
        .env("TOUCHSTONE_HISTORY", h.root())
        .current_dir(h.root())
        .args(args)
        .output()?;
    if !out.status.success() {
        assert_eq!(out.stdout, b"");
        return Err(io::Error::other(
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ));
    }
    String::from_utf8(out.stdout).map_err(io::Error::other)
}

fn answer(h: &History) -> io::Result<touchstone_history::Pin> {
    let path = shown_file(h.root()).expect("original answer");
    h.original(
        path.strip_prefix(h.root())
            .expect("local")
            .to_str()
            .expect("UTF-8"),
    )
}

#[test]
fn remembered_words_can_be_in_the_passage_the_original_note_or_the_current_file() -> io::Result<()>
{
    session("words", |c, thread, h| {
        let pin = answer(h)?;
        let mut selected = pin.source();
        selected.bytes = Some(10..15);
        let (one, note) = h.comment(&[selected.clone()], "Blue bowl\nline below")?;
        let (two, _) = h.comment(&[selected], "Yellow bowl")?;
        let path = h.root().join(note.path);
        let current = "🌋 thyme  [a-z].*\n/new\n\x1b[H\n0000  pinned  forged";
        fs::write(&path, current)?;
        let tip = h.tip(h.branch())?;
        let lookup = |q: &str| {
            c.act(thread, "find-comments", q)
                .map(|r| r.expect("literal lookup"))
        };
        for (word, kind) in [
            ("Blue", "original"),
            ("thyme", "current"),
            ("[a-z].*", "current"),
            ("🌋", "current"),
            ("/new", "current"),
        ] {
            let result = lookup(word)?;
            assert_eq!(result.lines().count(), 2, "{result}");
            let row = result.lines().nth(1).expect("one match");
            assert!(
                row.starts_with(&one) && row.contains(kind) && row.contains(word),
                "{row}"
            );
            assert!(!row.contains(char::is_control));
        }
        for q in ["blue", "answer", "to first", "^Yellow", "not here"] {
            assert_eq!(lookup(q)?.lines().count(), 1, "query {q}");
        }
        for q in ["first", "bowl"] {
            let page = lookup(q)?;
            let ids: Vec<_> = page
                .lines()
                .skip(1)
                .map(|r| r.split_whitespace().next().expect("binding ID"))
                .collect();
            assert_eq!(ids, [two.as_str(), one.as_str()]);
        }
        for invalid in ["", "  ", "two\\nlines", &"x".repeat(1025)] {
            assert!(c.act(thread, "find-comments", invalid)?.is_err());
        }
        assert_eq!(h.tip(h.branch())?, tip);
        assert_eq!(fs::read_to_string(&path)?, current);
        fs::write(&path, "Another editor saved this.  \n")?;
        let read = c.act(thread, "read-note", &one)?.expect("current view");
        assert_eq!(
            read,
            format!("Current note {one}\nAnother editor saved this.  \n")
        );
        assert!(c.act(thread, "read-note", &pin.revision)?.is_err());
        assert_eq!(h.tip(h.branch())?, tip);
        assert!(
            c.act(thread, "open", &one)?
                .expect("original")
                .ends_with("first\nBlue bowl\nline below")
        );
        Ok(())
    })
}

#[test]
fn no_following_a_replaced_note_or_silently_losing_its_original() -> io::Result<()> {
    session("link", |c, thread, h| {
        let (id, note) = h.comment(&[answer(h)?.source()], "harbour")?;
        let path = h.root().join(note.path);
        fs::remove_file(&path)?;
        let other = c.dir.join("other");
        fs::write(&other, "must never be a result")?;
        std::os::unix::fs::symlink(other, &path)?;
        let tip = h.tip(h.branch())?;
        assert!(c.act(thread, "read-note", &id)?.is_err());
        let page = c
            .act(thread, "find-comments", "harbour")?
            .expect("original");
        assert!(page.contains(&id) && page.contains("unavailable"), "{page}");
        let page = c.act(thread, "find-comments", "never")?.expect("partial");
        assert!(!page.contains(&id) && !page.contains("must never"));
        assert!(page.contains("unavailable"));
        assert_eq!(h.tip(h.branch())?, tip);
        Ok(())
    })
}

#[test]
fn continue_at_an_inherited_comment_even_if_newer_ones_arrive() -> io::Result<()> {
    session("continue", |client, thread, h| {
        let pin = answer(h)?;
        let (first, note) = h.comment(&[pin.source()], "old question")?;
        let (_, newer) = h.comment(&[pin.source()], "different")?;
        let repeat = |branch: &str| {
            h.event(
                branch,
                &h.tip(branch)?,
                &format!(
                    "Action: Comment\nTool: bind\nMembers: {} {}\n",
                    pin.revision, newer.revision
                ),
            )
        };
        for _ in 0..31 {
            repeat("main")?;
        }
        let unrelated = h.event(
            "main",
            &h.tip("main")?,
            &format!("Action: Comment\nTool: bind\nCall: example\nMembers: {first}\n"),
        )?;
        let page = client
            .act(thread, "find-comments", "old question")?
            .expect("search");
        assert_eq!(
            page.lines().skip(1).collect::<Vec<_>>(),
            [format!("{first}  older  old question")]
        );
        assert_eq!(cli(h, &["find-comments", "old question"])?, page);
        assert!(cli(h, &["find-comments", "old", "question"]).is_err());
        assert!(cli(h, &["older-comments", &first]).is_err());
        repeat("main")?;
        let older = |id: &str| client.act(thread, "older-comments", &format!("{id} old question"));
        let next = older(&first)?.expect("older");
        assert_eq!(cli(h, &["older-comments", &first, "old question"])?, next);
        let members = cli(h, &["members", &first])?;
        assert_eq!(members.lines().last(), Some(note.revision.as_str()));
        assert_eq!(
            next.lines().skip(1).collect::<Vec<_>>(),
            [format!("{first}  note  old question")]
        );
        h.fork("other", &h.tip(h.branch())?)?;
        let hidden = repeat("other")?;
        for id in ["HEAD", &first[..8], &note.revision, &hidden, &unrelated] {
            assert!(older(id)?.is_err(), "{id}");
        }
        Ok(())
    })
}

#[test]
fn a_reused_working_path_is_not_the_same_note() -> io::Result<()> {
    session("reused", |client, thread, h| {
        let (group, pin) = h.comment(&[answer(h)?.source()], "original")?;
        let path = h.root().join(&pin.path);
        fs::write(&path, "not that note")?;
        git(h, &["rm", "--cached", "--", &pin.path])?;
        git(h, &["commit", "-qm", "remove from history only"])?;
        let check = || -> io::Result<()> {
            let tip = h.tip("main")?;
            let search = |words: &str| {
                client
                    .act(thread, "find-comments", words)
                    .map(|r| r.expect("lookup"))
            };
            let result = search("not that")?;
            assert!(
                !result.contains(&group) && result.contains("unavailable"),
                "{result}"
            );
            assert!(search("original")?.contains(&group));
            assert!(client.act(thread, "read-note", &group)?.is_err());
            assert_eq!(tip, h.tip("main")?);
            Ok(())
        };
        check()?;
        git(h, &["add", "--", &pin.path])?;
        git(h, &["commit", "-qm", "reuse path for a different file"])?;
        check()
    })
}

#[test]
fn a_multi_file_creation_preserves_the_exact_selected_source() -> io::Result<()> {
    session("adjacent", |client, thread, h| {
        let mut message = h.message("main", &h.tip("main")?, "2026/12/19/110001", "shore field")?;
        let other = "2026/12/19/110009.md";
        fs::write(h.root().join(other), "neighbour")?;
        git(h, &["add", "--", other])?;
        git(h, &["commit", "--amend", "--no-edit", "-q"])?;
        message.revision = h.tip("main")?;
        let mut part = message.source();
        part.bytes = Some(0..5);
        let (group, _) = h.comment(&[part], "noted")?;
        let page = client
            .act(thread, "find-comments", "shore")?
            .expect("amended creation");
        assert_eq!(
            page.lines().nth(1),
            Some(format!("{group}  passage  shore").as_str())
        );
        Ok(())
    })
}

#[test]
fn working_file_of_a_standalone_note_is_read_without_a_capture() -> io::Result<()> {
    session("standalone-preview", |c, thread, h| {
        let saved = c.act(thread, "new-note", "first🌱")?.expect("saved");
        let id = saved.strip_prefix("Saved ").expect("note ID");
        let group = h.tip(h.branch())?;
        let body = h.description(id)?;
        let path = body
            .lines()
            .find_map(|l| l.strip_prefix("Body: "))
            .expect("path");
        let file = h.root().join(path);
        let note = h.original(path)?;
        let other = answer(h)?;
        let mixed = h.keep(&[other.source(), note.source()])?;
        let plain = h.keep(&[other.source()])?;
        let malformed = h.event(
            h.branch(),
            &plain,
            &format!("Action: Comment\nTool: bind\nMembers: {id}\n"),
        )?;
        let read = |target: &str| c.act(thread, "read-note", target);
        for text in ["  second 🌱  \n", "third\n\n"] {
            fs::write(&file, text)?;
            assert_eq!(
                read(&group)?.expect("preview"),
                format!("Current note {group}\n{text}")
            );
            assert!(
                c.act(thread, "open", &group)?
                    .expect("original")
                    .ends_with("first🌱")
            );
        }
        for invalid in [id, &mixed, &plain, &malformed] {
            assert!(read(invalid)?.is_err(), "{invalid}");
        }
        fs::remove_file(&file)?;
        assert!(read(&group)?.is_err());
        assert_eq!(h.tip(h.branch())?, malformed);
        Ok(())
    })
}
