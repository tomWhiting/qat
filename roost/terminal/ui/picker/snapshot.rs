//! Frozen addresses and activity. Live changes must not move Enter to another slot.
use super::*;
use roost_client::launch;

#[expect(
    clippy::disallowed_types,
    reason = "two opaque, bounded native continuations"
)]
pub(super) type Cursor = [String; 2];

#[expect(
    clippy::disallowed_types,
    reason = "two pages of 30 and one bounded device roster"
)]
pub(super) struct Saved {
    pub rows: Vec<Session>,
    pub all: bool,
    pub query: String,
    pub next: Cursor,
    pub offer: String,
    pub peer: String,
    pub warning: String,
    hosts: Vec<Endpoint>,
}
#[expect(
    clippy::disallowed_types,
    reason = "bounded labels only, no message history"
)]
pub(super) struct Session {
    pub thread: String,
    pub title: String,
    pub preview: String,
    pub cwd: String,
    pub provider: String,
    pub at: u64,
    pub state: String,
    pub slot: Option<usize>,
    host: Option<usize>,
    pub search: String,
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one snapshot, at most 258 host addresses and 60 saved records"
)]
impl Saved {
    pub fn read(data: Value<'_>, expected: &str) -> Option<Self> {
        let mut out = Self {
            rows: Vec::new(),
            all: data.get("all")?.raw() == b"true",
            query: data.text("query"),
            next: Default::default(),
            offer: data.text("offer"),
            peer: String::new(),
            warning: String::new(),
            hosts: Vec::new(),
        };
        let mut sources = Vec::new();
        for (i, pair) in data.get("sources")?.children().take(2).enumerate() {
            let host = pair.value.get("host").and_then(Endpoint::from_record);
            if let Some(h) = host.as_ref() {
                if i == 1 {
                    out.peer = format!("{} {}", h.lane, h.stamp);
                }
                sources.push((h.clone(), pair.value.get("host")?));
                out.hosts.push(h.clone());
            }
            if !pair.value.text("error").is_empty() {
                out.warning = pair.value.text("error");
            }
            let Some(page) = pair.value.get("page").filter(|p| p.raw() != b"null") else {
                continue;
            };
            if !page.text("error").is_empty() {
                out.warning = format!(
                    "{} history unavailable",
                    pair.value.get("host")?.text("provider")
                );
                continue;
            }
            let provider = page.text("provider");
            if i == 0 && provider != expected
                || host.is_some() && pair.value.get("host")?.text("provider") != provider
            {
                return None;
            }
            let token = page.text("next");
            out.next[i] = if token.is_empty() {
                "-".into()
            } else {
                format!("+{token}")
            };
            for entry in page.get("rows")?.children().take(30) {
                let row = entry.value;
                let preview = row.text("preview");
                let name = row.text("name");
                out.rows.push(Session {
                    thread: row.text("id"),
                    title: if name.is_empty() {
                        preview.clone()
                    } else {
                        name
                    },
                    preview,
                    cwd: row.text("cwd"),
                    provider: provider.clone(),
                    at: updated(row),
                    state: String::new(),
                    slot: None,
                    host: host.as_ref().map(|_| i),
                    search: row.text("source"),
                });
            }
        }
        // Keep native page order within a provider, with the most recent
        // saved rows first. Unmatched live slots follow. A second live owner
        // stays visible as its own destination.
        out.rows.sort_by_key(|r| std::cmp::Reverse(r.at));
        let saved = out.rows.len();
        let here = out.hosts.first().map(|h| h.cwd.clone());
        for h in data.get("device")?.get("hosts")?.children().take(256) {
            let Some(endpoint) = Endpoint::from_record(h.value) else {
                continue;
            };
            if out.hosts.contains(&endpoint) {
                continue;
            }
            out.hosts.push(endpoint.clone());
            sources.push((endpoint, h.value));
        }
        for (index, (endpoint, host)) in sources.iter().enumerate() {
            let provider = host.text("provider");
            let local = here.as_ref() == Some(&endpoint.cwd);
            for entry in host.get("slots")?.children() {
                let r = entry.value;
                let Some(slot) = r
                    .get("slot")
                    .and_then(|v| v.raw_id().parse::<usize>().ok())
                    .filter(|n| *n > 0)
                else {
                    continue;
                };
                let thread = r.text("thread");
                let state = r.text("state");
                let agent = r.text("agent");
                let title = r.text("title");
                let extra = format!("{agent} {title} {}", r.text("model"));
                let cwd = r.text("cwd");
                let cwd = if cwd.is_empty() {
                    format!("{}", endpoint.cwd.display())
                } else {
                    cwd
                };
                if !thread.is_empty()
                    && let Some(m) = out.rows[..saved]
                        .iter_mut()
                        .find(|m| m.slot.is_none() && m.provider == provider && m.thread == thread)
                {
                    m.at = m.at.max(updated(r));
                    m.search.push_str(&format!(" {extra} {}", m.cwd));
                    m.cwd = cwd;
                    m.state = state;
                    m.slot = Some(slot);
                    m.host = Some(index);
                } else if out.all || local {
                    out.rows.push(Session {
                        thread,
                        title: if agent.is_empty() { title } else { agent },
                        preview: String::new(),
                        cwd,
                        provider: provider.clone(),
                        at: updated(r),
                        state,
                        slot: Some(slot),
                        host: Some(index),
                        search: extra,
                    });
                }
            }
        }
        for row in &mut out.rows {
            let kind = row
                .slot
                .map_or_else(|| String::from("saved"), |n| format!("live #{n}"));
            row.search = format!(
                "{kind} {} {} {} {} {} {} {} {}",
                row.search,
                row.state,
                row.provider,
                launch::display_key(&row.provider),
                row.title,
                row.thread,
                row.cwd,
                row.preview
            )
            .to_lowercase();
        }
        Some(out)
    }
    pub fn older(&self) -> bool {
        self.next.iter().any(|s| s.starts_with('+'))
    }
    pub fn destination(&self, i: usize, live: &[Meta]) -> Destination {
        let m = &self.rows[i];
        if let Some(index) = m.host.filter(|&index| index != 0) {
            return Destination::Host(self.hosts[index].clone(), m.slot, m.thread.clone());
        }
        if let Some(n) = m.slot {
            return Destination::Live(n);
        }
        if let Some(slot) = live.iter().position(|v| v.thread == m.thread) {
            return Destination::Live(slot + 1);
        }
        Destination::Saved(m.thread.clone())
    }
    pub fn detail(&self, m: &Session, width: usize) -> String {
        let label = |action: &str, path: &str| {
            let budget = width.saturating_sub(action.len() + 4);
            if table::width(path.as_bytes(), width + 1) <= budget {
                return format!("{action} · {path}");
            }
            // Preserve the distinguishing end of deep paths and show clipping.
            let start =
                path.ceil_char_boundary(path.len().saturating_sub(budget.saturating_sub(1)));
            format!("{action} · …{}", &path[start..])
        };
        if m.slot.is_some() {
            return label("Live", &m.cwd);
        }
        if let Some(host) = m.host.and_then(|i| self.hosts.get(i))
            && launch::builtin(&m.provider).is_some_and(|p| p.resume_on_send)
        {
            return label(
                if width < 52 {
                    "On send"
                } else {
                    "Resume on first send"
                },
                &format!("{}", host.cwd.display()),
            );
        }
        if !m.cwd.is_empty() {
            return label("Resume · saved cwd", &m.cwd);
        }
        "Resume · provider chooses cwd".into()
    }
}
fn updated(row: Value<'_>) -> u64 {
    row.get("updated")
        .and_then(|x| x.raw_id().parse().ok())
        .unwrap_or(0)
}
