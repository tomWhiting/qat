//! Save and restore explicit workspace snapshots.
use super::*;
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "one opt-in snapshot of provider IDs and short names"
)]
pub(super) fn workspace(shared: &Shared, save: bool, dir: &Path) -> Result<String, String> {
    use crate::json::{Json, quote};
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let key = shared.lock().unwrap().provider.key().to_string();
    let named = dir.join(format!("workspace-{key}.jsonl"));
    let legacy = dir.join("workspace.jsonl");
    let path = if save || Path::new(&named).exists() {
        Path::new(&named)
    } else {
        &legacy
    };
    if key == "demo" {
        return Err("demo has no persistent workspace".into());
    }
    if save {
        let mut text = String::new();
        {
            let host = shared.lock().unwrap();
            for r in &host.rooms {
                if !r.thread.is_empty() {
                    let _ = writeln!(
                        text,
                        r#"{{"provider":{},"thread":{},"name":{},"agent":{}}}"#,
                        quote(&key),
                        quote(&r.thread),
                        quote(&r.title),
                        quote(&r.agent)
                    );
                }
            }
        }
        if text.is_empty() {
            return Err("no persistent threads to save".into());
        }
        let pending = path.with_extension(format!("{}.new", std::process::id()));
        let mut file = File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&pending)
            .map_err(|e| e.to_string())?;
        let result = file
            .write_all(text.as_bytes())
            .and_then(|_| file.sync_all())
            .and_then(|_| fs::rename(&pending, path));
        if let Err(e) = result {
            let _ = fs::remove_file(pending);
            return Err(e.to_string());
        }
        return Ok(format!("Saved {} threads", text.lines().count()));
    }
    let mut text = String::new();
    File::open(path)
        .and_then(|mut f| f.read_to_string(&mut text))
        .map_err(|e| e.to_string())?;
    if key != "touchstone" && (text.len() > 262144 || text.lines().count() > SLOTS) {
        return Err("oversized workspace".into());
    }
    let mut entries = Vec::new();
    for line in text.lines() {
        let v = lodestone_json::Value::parse(line.as_bytes()).map_err(|_| "invalid workspace")?;
        if v.text("provider") != key {
            return Err("workspace belongs to another provider".into());
        }
        let tid = v.text("thread");
        if tid.is_empty() || tid.len() > 128 {
            return Err("bad workspace thread".into());
        }
        entries.push((
            tid,
            wire::label(&v.text("name")),
            wire::label(&v.text("agent")),
        ));
    }
    let mut h = shared.lock().unwrap();
    let mut opened = 0;
    for (id, title, agent) in entries {
        if h.rooms.iter().any(|r| r.thread == id) {
            continue;
        }
        h.command("resume", 0, &id)?;
        let r = h.rooms.last_mut().unwrap();
        r.title = title;
        r.agent = agent;
        opened += 1;
    }
    Ok(format!(
        "Requested {opened} threads · check list for status"
    ))
}
