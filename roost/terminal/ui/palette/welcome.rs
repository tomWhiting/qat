//! The ordinary launch actions, available before there is a host or a draft.
use super::*;

fn menu() -> Palette {
    let mut panel = Palette::empty();
    panel.heading = "Roost";
    for &(title, hint, terms, action) in LOCAL {
        if matches!(action, Launch(_, false)) {
            panel.local(title, hint, terms, action);
        }
    }
    panel.add(
        "Open Longhand session by ID".into(),
        "ID",
        "resume saved touchstone",
        Prompt("resume"),
    );
    panel.filter();
    panel
}

#[expect(
    clippy::disallowed_methods,
    reason = "one display label for a failed launch"
)]
pub(in crate::ui) fn welcome(
    ctl: &mut Control<Terminal>,
    keys: &bindings::Keys,
    voice: crate::voice::Voice,
) -> io::Result<Option<(View, bool)>> {
    let mut panel = menu();
    let hosts = launch::current()?;
    let single = hosts.len() == 1;
    for host in hosts {
        let mut conn = match host.connect() {
            Ok(conn) => conn,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
                ) =>
            {
                continue;
            }
            Err(e) => {
                panel.error = wire::label(&e.to_string());
                continue;
            }
        };
        if single {
            let view = initial_view(host, conn, None, false, voice, false, keys)?;
            return Ok(Some((view, false)));
        }
        match wire::request(&mut conn, "list", 0, "--json") {
            Ok(reply) => {
                if let Some(row) = roost_client::device::parse(&reply) {
                    panel.roster(host, row);
                } else {
                    panel.error = "Invalid project roster".into();
                }
            }
            Err(e) => panel.error = wire::label(&e.to_string()),
        }
    }
    panel.filter();
    let mut screen = CachedScreen::<49152>::default();
    let mut decoder = Decoder::new();
    let mut out = io::BufWriter::new(io::stdout().lock());
    loop {
        let size = ctl.size();
        let mut rows = screen
            .begin_region(&mut out, size.rows, 0..0)?
            .into_rows()?;
        panel.overlay(&mut rows, size).finish()?;
        rows.finish()?;
        let (row, col) = panel.cursor(size);
        write!(out, "\x1b[{row};{col}H\x1b[?25h")?;
        out.flush()?;

        let inputs = match ctl.poll(None, if decoder.pending() { 35 } else { -1 })? {
            Event::Key(b) => decoder.feed(b),
            Event::Timeout => decoder.expire(),
            Event::Resize(_) => {
                screen.invalidate();
                continue;
            }
            Event::Document => continue,
        };
        for input in inputs {
            if panel.prompt && matches!(input, Input::Key(Key::Escape, _)) {
                panel.prompt = false;
                panel.editor = Draft::default();
                panel.error.clear();
                panel.filter();
                continue;
            }
            let before = panel.selected;
            match panel.navigate(input, size, "") {
                None => return Ok(None),
                Some(false) => {
                    if before != panel.selected {
                        panel.error.clear();
                    }
                    continue;
                }
                Some(true) => {}
            }
            match open(&mut panel, keys, voice) {
                Ok(None) => continue,
                Ok(result) => return Ok(result),
                Err(e) => panel.error = wire::label(&e.to_string()),
            }
        }
    }
}

fn selection(panel: &mut Palette) -> Option<(&'static str, &'static str, &str)> {
    match panel.entry()?.action {
        Start(key, Goal::New, _) => Some((key, "new", "")),
        Start(key, Goal::Saved, _) => Some((key, "ensure", "browse")),
        Prompt("resume") if !panel.prompt => {
            panel.prompt = true;
            panel.editor = Draft::default();
            None
        }
        Prompt("resume") => {
            let id = std::str::from_utf8(&panel.editor.text).ok()?.trim();
            if id.is_empty() {
                panel.error = "Enter a session ID".into();
                return None;
            }
            Some(("touchstone", "open", id))
        }
        _ => None,
    }
}

fn open(
    panel: &mut Palette,
    keys: &bindings::Keys,
    voice: crate::voice::Voice,
) -> io::Result<Option<(View, bool)>> {
    let (endpoint, conn, slot, browse) =
        if let Some(Live(i, slot)) = panel.entry().map(|e| e.action) {
            let host = &panel.hosts[i];
            (host.clone(), host.connect()?, slot, false)
        } else {
            let Some((provider, op, arg)) = selection(panel) else {
                return Ok(None);
            };
            let (path, mut conn) =
                launch::connect(launch::socket(false)?, "", "0", false, Some(provider), None)?;
            let endpoint = Endpoint::local(&path)?;
            let slot = wire::request(&mut conn, op, 0, arg)?
                .parse()
                .map_err(io::Error::other)?;
            (endpoint, conn, slot, op == "ensure")
        };
    let view = initial_view(endpoint, conn, Some(slot), false, voice, browse, keys)?;
    Ok(Some((view, browse)))
}

#[test]
fn choices_use_the_existing_host_operations() {
    let size = Size { rows: 6, cols: 20 };
    let type_in = |panel: &mut Palette, text: &str| {
        for b in text.bytes() {
            assert_eq!(panel.navigate(Input::Byte(b), size, ""), Some(false));
        }
        assert_eq!(panel.navigate(Input::Byte(13), size, ""), Some(true));
    };
    for (query, expected) in [
        ("longhand", ("touchstone", "new", "")),
        ("touch", ("touchstone", "new", "")),
        ("browse touch", ("touchstone", "ensure", "browse")),
        ("codex", ("codex", "new", "")),
        ("claude", ("claude", "new", "")),
        ("browse codex", ("codex", "ensure", "browse")),
        ("browse claude", ("claude", "ensure", "browse")),
    ] {
        let mut p = menu();
        type_in(&mut p, query);
        assert_eq!(selection(&mut p), Some(expected));
    }
    let mut p = menu();
    type_in(&mut p, "by id");
    assert_eq!(selection(&mut p), None);
    assert_eq!(selection(&mut p), None);
    type_in(&mut p, "exact-session-1");
    assert_eq!(
        selection(&mut p),
        Some(("touchstone", "open", "exact-session-1"))
    );
}

#[test]
fn equal_slot_numbers_keep_their_host_and_rejoin_without_creating_a_slot() {
    let mut p = menu();
    for (lane, name) in [("host.sock", "Linnet"), ("touchstone.sock", "Jackdaw")] {
        let endpoint = Endpoint {
            cwd: "/project".into(),
            lane,
            stamp: "stamp".into(),
        };
        let record = format!(r#"{{"provider":"test","slots":[{{"slot":1,"agent":"{name}"}}]}}"#);
        p.roster(endpoint, roost_client::device::parse(&record).unwrap());
    }
    p.editor.text = b"jackdaw".to_vec();
    p.filter();
    let Live(i, slot) = p.entry().unwrap().action else {
        panic!("expected a live conversation")
    };
    let endpoint = p.hosts[i].clone();
    assert_eq!(endpoint.lane, "touchstone.sock");

    let (conn, mut peer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
    wire::write(&peer, "touchstone").unwrap();
    wire::write(
        &peer,
        "1\t0\tfalse\t\t\t2\tproject\tfiles\0ready\tid\tmodel\ttitle\t\tJackdaw\0\0",
    )
    .unwrap();
    peer.shutdown(std::net::Shutdown::Write).unwrap();
    let keys = bindings::Keys::parse("").unwrap();
    let view = initial_view(
        endpoint,
        conn,
        Some(slot),
        false,
        Default::default(),
        false,
        &keys,
    )
    .unwrap();
    assert_eq!(wire::read(&mut peer).unwrap(), "capabilities\t0\t");
    assert!(wire::read(&mut peer).unwrap().starts_with("view\t1\t"));
    assert_eq!(view.meta[0].agent, "Jackdaw");
}
