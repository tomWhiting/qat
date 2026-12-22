//! Refuse just the first binding transaction of a real `new-note` request.
use super::{
    Client, bindings, field, kept,
    revisions::{git, session},
};
use std::{
    fs, io,
    io::Write,
    os::unix::fs::PermissionsExt,
    process::{Command, Stdio},
};
use touchstone_history::History;

// Only the creating process sees this PATH. Pass the note transaction (and
// its locked stdin) straight to Git. Once HEAD moves, record and reject the
// next ref update exactly once; an unintended retry would succeed.
const GIT: &str = r#"#!/bin/sh
case " $* " in
    *" update-ref --no-deref --stdin "*)
        if [ ! -e "$HOME/rejected" ] && [ "$(/usr/bin/git rev-parse HEAD)" != "$BEFORE" ]; then
            cat > "$HOME/rejected"
            exit 73
        fi ;;
esac
exec /usr/bin/git "$@"
"#;

const TEXT: &str = "  # 🌱\noriginal  \n";

fn interrupted(c: &Client<'_>, thread: &str, h: &History) -> io::Result<String> {
    let before = h.tip(h.branch())?;
    let shim = c.dir.join("git");
    fs::write(&shim, GIT)?;
    fs::set_permissions(shim, fs::Permissions::from_mode(0o700))?;
    let mut ts = Command::new(env!("CARGO_BIN_EXE_ts"))
        .arg("--stdio")
        .env_clear()
        .env("PATH", format!("{}:/usr/bin:/bin", c.dir.display()))
        .env("HOME", c.dir)
        .env("BEFORE", &before)
        .env("TOUCHSTONE_AGENT", &c.launcher)
        .current_dir(c.dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    writeln!(
        ts.stdin.take().expect("pipe"),
        r#"{{"op":"reference","slot":1,"run":"save","thread":"{thread}","action":"new-note","argument":"{}"}}"#,
        TEXT.replace('\n', r"\n")
    )?;
    let out = ts.wait_with_output()?;
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).map_err(io::Error::other)?;
    let mut lines = stdout.lines();
    assert!(lines.next().expect("greeting").contains(r#""references""#));
    let reply = lines.next().expect("control reply");
    assert!(lines.next().is_none(), "{stdout}");
    assert!(
        reply.starts_with(r#"{"event":"control","run":"save","error":"#),
        "{reply}"
    );
    assert_eq!(field(reply, "result"), None);
    let error = field(reply, "error").expect("partial publication");
    let (id, cause) = error
        .strip_prefix("Note ")
        .and_then(|s| s.split_once(" saved but not listed: "))
        .expect("recoverable ID");
    assert!(cause.contains("73"), "{error}");
    assert_eq!(h.tip(h.branch())?, id);
    assert_eq!(git(h, &["rev-parse", "HEAD^"])?.trim(), before);
    let changed = git(h, &["diff", "--name-only", "HEAD^", "HEAD"])?;
    let pin = h.original(changed.trim_end())?;
    assert_eq!(pin.revision, id);
    assert_eq!(fs::read_to_string(h.root().join(&pin.path))?, TEXT);
    let rejected = fs::read_to_string(c.dir.join("rejected"))?;
    let proposed = rejected.split_whitespace().nth(2).expect("binding");
    assert_eq!(
        rejected,
        format!("update refs/heads/main {proposed} {id}\n")
    );
    single_member(h, proposed, id)?;
    assert_eq!(bindings(&c.act(thread, "list", "")?.expect("list")), 0);
    assert_eq!(
        c.act(thread, "open", id)?,
        Ok(format!("Touchstone {id}\n{TEXT}"))
    );
    let edit = c.act(thread, "edit", id)?.expect("reopen by reported ID");
    assert_eq!(field(&edit, "revision").as_deref(), Some(id));
    assert_eq!(field(&edit, "text").as_deref(), Some(TEXT));
    assert_eq!(h.tip(h.branch())?, id);
    Ok(id.into())
}

fn single_member(h: &History, group: &str, id: &str) -> io::Result<()> {
    let event = h.metadata(group)?;
    assert!(event.lines().any(|line| line == "Tool: bind"));
    let mut members = event
        .lines()
        .filter_map(|line| line.strip_prefix("Members: "));
    assert_eq!(members.next(), Some(id));
    assert_eq!(members.next(), None);
    Ok(())
}

// Recovery adds exactly one same-tree binding. It neither captures the
// working file nor promotes a later revision to be the pinned original.
fn check_binding(
    c: &Client<'_>,
    thread: &str,
    h: &History,
    id: &str,
    parent: &str,
    group: &str,
) -> io::Result<()> {
    assert_eq!(h.tip(h.branch())?, group);
    assert_eq!(git(h, &["rev-parse", "HEAD^"])?.trim(), parent);
    assert_eq!(git(h, &["diff", "--name-only", parent, group])?, "");
    single_member(h, group, id)?;
    let list = c.act(thread, "list", "")?.expect("listed");
    assert_eq!(bindings(&list), 1);
    assert!(list.lines().any(|line| line.starts_with(group)), "{list}");
    assert_eq!(
        c.act(thread, "open", group)?,
        Ok(format!("Touchstone {group}\n{TEXT}"))
    );
    let conflict = c
        .act(thread, "revise", &format!("{id} stale"))?
        .expect_err("changed note");
    assert!(conflict.starts_with("Note changed"), "{conflict}");
    assert_eq!(h.tip(h.branch())?, group);
    Ok(())
}

#[test]
fn keep_the_original_address_despite_a_changed_working_file() -> io::Result<()> {
    session("interrupted-keep", |c, thread, h| {
        let id = interrupted(c, thread, h)?;
        // Get REV:PATH from the caller, not by guessing the latest row.
        // Ask before the external edit: messages itself observes saves.
        let rows = c.act(thread, "messages", "")?.expect("messages");
        let address = rows
            .lines()
            .filter_map(|line| line.split_whitespace().next())
            .find(|s| s.split_once(':').is_some_and(|(rev, _)| rev == id))
            .expect("reported revision");
        let file = h.root().join(History::passage(address)?.path);
        fs::write(&file, "outside edit")?;
        let group = kept(c.act(thread, "keep", address)?);
        check_binding(c, thread, h, &id, &id, &group)?;
        assert_eq!(
            c.act(thread, "read-note", &group)?,
            Ok(format!("Current note {group}\noutside edit"))
        );
        assert_eq!(h.tip(h.branch())?, group);
        assert_eq!(fs::read_to_string(file)?, "outside edit");
        let edit = c
            .act(thread, "edit", &group)?
            .expect("capture external save");
        assert_eq!(field(&edit, "text").as_deref(), Some("outside edit"));
        let captured = h.tip(h.branch())?;
        assert_ne!(captured, group);
        assert_eq!(field(&edit, "revision"), Some(captured));
        Ok(())
    })
}

#[test]
fn bind_just_the_reported_revision_after_another_client_saves() -> io::Result<()> {
    session("interrupted-bind", |c, thread, h| {
        let id = interrupted(c, thread, h)?;
        let receipt = c
            .act(thread, "revise", &format!("{id} second writer"))?
            .expect("second writer");
        let second = receipt.strip_prefix("Saved ").expect("new revision");
        assert_ne!(second, id);
        assert_eq!(
            bindings(&c.act(thread, "list", "")?.expect("still unlisted")),
            0
        );
        let out = Command::new(env!("CARGO_BIN_EXE_longhand"))
            .args(["bind", &id])
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", c.dir)
            .env("TOUCHSTONE_HISTORY", h.root())
            .current_dir(c.dir)
            .output()?;
        assert!(out.status.success(), "{out:?}");
        let group = str::from_utf8(&out.stdout)
            .map_err(io::Error::other)?
            .trim_end();
        check_binding(c, thread, h, &id, second, group)?;
        assert_eq!(
            c.act(thread, "read-note", group)?,
            Ok(format!("Current note {group}\nsecond writer"))
        );
        assert_eq!(h.tip(h.branch())?, group);
        let edit = c.act(thread, "edit", group)?.expect("latest note");
        assert_eq!(field(&edit, "revision").as_deref(), Some(second));
        assert_eq!(field(&edit, "text").as_deref(), Some("second writer"));
        assert_eq!(h.tip(h.branch())?, group);
        Ok(())
    })
}
