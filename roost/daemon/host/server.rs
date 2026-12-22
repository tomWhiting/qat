//! Accept connections and serve the local command protocol.
use super::requests::{catalog, control, history};
use super::workspace::workspace;
use super::*;
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one socket handle and one request at a time per client"
)]
pub(super) fn client(
    mut stream: UnixStream,
    writer: Arc<UnixStream>,
    shared: Shared,
    path: &Path,
    identity: Option<u64>,
) -> io::Result<()> {
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    loop {
        let msg = wire::read(&mut stream)?;
        let mut parts = msg.splitn(3, '\t');
        let op = parts.next().unwrap_or("");
        let n = parts.next().unwrap_or("").parse::<usize>().unwrap_or(0);
        let arg = parts.next().unwrap_or("");
        if let Some(key) = identity {
            if op == "compatible" {
                wire::write(
                    &writer,
                    if arg.parse::<u64>().ok() == Some(key) {
                        "ok"
                    } else {
                        "!Provider identity or configuration changed. Existing work left running."
                    },
                )?;
                continue;
            }
            if op == "capabilities" {
                let reply = shared
                    .lock()
                    .unwrap()
                    .command(op, n, arg)
                    .map_err(io::Error::other)?;
                wire::write(&writer, &format!("{reply} managed"))?;
                continue;
            }
        }
        if matches!(op, "model" | "effort" | "permission") {
            shared
                .lock()
                .unwrap()
                .watchers
                .retain(|(_, w)| !w.ptr_eq(&Arc::downgrade(&writer)));
            let result = settings::discover(&shared, n, op).and_then(|()| {
                if op == "model" {
                    shared.lock().unwrap().command(op, n, arg)
                } else {
                    settings::change(&shared, n, op, arg)
                }
            });
            wire::write(&writer, &result.unwrap_or_else(|e| format!("!{e}")))?;
            continue;
        }
        if matches!(op, "save" | "restore") {
            // A terminal reuses its connection after a workspace operation.
            // Disarm its wake-up before dropping the lock for filesystem I/O.
            shared
                .lock()
                .unwrap()
                .watchers
                .retain(|(_, w)| !w.ptr_eq(&Arc::downgrade(&writer)));
            let result = workspace(&shared, op == "save", path.parent().unwrap());
            wire::write(&writer, &result.unwrap_or_else(|e| format!("!{e}")))?;
            continue;
        }
        if op == "export" {
            let result = history(&shared, n.wrapping_sub(1), &mut stream);
            return match result {
                Ok(()) => stream.write_all(b"\0\n"),
                Err(e) => writeln!(stream, "!{}", wire::label(&e)),
            };
        }
        if op == "touchstone" {
            let result = references::request(&shared, n, arg);
            return wire::write(&writer, &result.unwrap_or_else(|e| format!("!{e}")));
        }
        if op == "tasks" {
            let result = requests::tasks(&shared, n, arg);
            return wire::write(&writer, &result.unwrap_or_else(|e| format!("!{e}")));
        }
        if op == "call" {
            let result = control(&shared, n, arg);
            return wire::write(&writer, &result.unwrap_or_else(|e| format!("!{e}")));
        }
        if op == "catalog" {
            let result = catalog(&shared, n.wrapping_sub(1));
            return wire::write(&writer, &result.unwrap_or_else(|e| format!("!{e}")));
        }
        if matches!(op, "recent" | "sessions") {
            let detailed = op == "sessions";
            let response = crate::data::sessions::Query::parse(arg, detailed)
                .map_err(String::from)
                .and_then(|query| {
                    let (tx, rx) = std::sync::mpsc::sync_channel(1);
                    let provider = {
                        let mut h = shared.lock().unwrap();
                        if let Some(error) = &h.offline {
                            return Err(error.clone());
                        }
                        h.provider.recent(query, tx)?;
                        String::from(h.provider.key())
                    };
                    // Directory scans and app-server reads must not stall active turns.
                    let page = rx
                        .recv_timeout(Duration::from_secs(8))
                        .map_err(|_| "session list unavailable")??;
                    query.present(page, &provider, detailed)
                });
            return wire::write(&writer, &response.unwrap_or_else(|e| format!("!{e}")));
        }
        let (result, rev, stop) = {
            let mut host = shared.lock().unwrap();
            host.watchers
                .retain(|(_, w)| w.strong_count() > 0 && !w.ptr_eq(&Arc::downgrade(&writer)));
            if matches!(op, "before" | "fork")
                && host.provider.key() == "touchstone"
                && host
                    .provider
                    .capabilities()
                    .split_whitespace()
                    .any(|c| c == "timeline")
            {
                drop(host);
                let result = references::timeline(&shared, n, op, arg);
                wire::write(&writer, &result.unwrap_or_else(|e| format!("!{e}")))?;
                continue;
            }
            let result = host.command(op, n, arg);
            let stop = op == "stop" && result.is_ok();
            if stop {
                host.stopping = Some(writer.clone());
            }
            (result, host.revision, stop)
        };
        let watch = op == "view" && result.is_ok();
        if stop {
            // The listener acknowledges only after releasing the project lock.
            let _ = UnixStream::connect(path);
            return Ok(());
        }
        wire::write(&writer, &result.unwrap_or_else(|e| format!("!{e}")))?;
        if watch {
            let mut host = shared.lock().unwrap();
            if host.revision == rev {
                host.watchers.push((n - 1, Arc::downgrade(&writer)))
            } else {
                wire::write(&writer, "")?
            }
        }
    }
}
