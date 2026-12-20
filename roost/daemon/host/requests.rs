//! Bounded requests that can outlive the host lock.
use super::*;

#[expect(
    clippy::disallowed_types,
    reason = "a bounded snapshot for the requesting view only"
)]
pub(super) fn tasks(shared: &Shared, n: usize, arg: &str) -> Result<String, String> {
    if !arg.is_empty() {
        return Err("tasks takes only a slot".into());
    }
    let slot = n.checked_sub(1).ok_or("expected a conversation slot")?;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    {
        let mut h = shared.lock().unwrap();
        if let Some(reason) = &h.offline {
            return Err(reason.clone());
        }
        let Host {
            provider, rooms, ..
        } = &mut *h;
        let room = rooms.get(slot).ok_or("no such slot")?;
        provider.tasks(room, slot, tx)?;
    }
    rx.recv_timeout(crate::model::CONTROL_TIMEOUT)
        .unwrap_or_else(|_| Err("no activity reply".into()))
}

#[expect(
    clippy::disallowed_types,
    reason = "one bounded native result per attached caller"
)]
pub(super) fn control(shared: &Shared, n: usize, arg: &str) -> Result<String, String> {
    let (method, params) = arg.split_once(' ').ok_or("expected method and JSON")?;
    if method.is_empty()
        || method.len() > 256
        || method.chars().any(|c| c.is_control() || c.is_whitespace())
        || params.len() > PROMPT
    {
        return Err("invalid method or oversized control parameters".into());
    }
    let value = harness_wire::parse(params)?;
    if value.raw() != b"null" {
        harness_wire::object(params)?;
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    {
        let mut h = shared.lock().unwrap();
        if let Some(e) = &h.offline {
            return Err(e.clone());
        }
        if h.stopping.is_some() {
            return Err("host shutting down".into());
        }
        let Host {
            rooms, provider, ..
        } = &mut *h;
        if provider.capabilities() == "observe" {
            return Err("read-only observer".into());
        }
        if n == 0 && provider.key() == "codex" {
            provider.control(
                &Room::default(),
                usize::MAX,
                method,
                harness_wire::token(value),
                tx,
            )?;
        } else {
            let slot = n.checked_sub(1).ok_or("expected a conversation slot")?;
            let room = rooms.get(slot).ok_or("no such slot")?;
            provider.control(room, slot, method, harness_wire::token(value), tx)?;
        }
    }
    // Other connections, approvals and transcript delivery must stay live while we wait.
    rx.recv_timeout(crate::model::CONTROL_TIMEOUT)
        .unwrap_or_else(|_| Err("no control reply · outcome unknown".into()))
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "three bounded listings per client, with one deadline outside the host lock"
)]
pub(super) fn catalog(shared: &Shared, slot: usize) -> Result<String, String> {
    let (skills, skill_rx) = std::sync::mpsc::sync_channel(1);
    let (models, model_rx) = std::sync::mpsc::sync_channel(1);
    let (policies, policy_rx) = std::sync::mpsc::sync_channel(1);
    let (request, mut generation) = {
        let mut h = shared.lock().unwrap();
        if let Some(error) = &h.offline {
            return Err(error.clone());
        }
        let Host {
            rooms, provider, ..
        } = &mut *h;
        let room = rooms.get_mut(slot).ok_or("no such slot")?;
        room.catalog_request += 1;
        provider.discover(room, slot, Kind::Skill, skills)?;
        provider.discover(room, slot, Kind::Model, models)?;
        provider.policies(room, policies)?;
        (room.catalog_request, room.generation)
    };
    let deadline = std::time::Instant::now() + TIMEOUT;
    let mut skills = skill_rx
        .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
        .unwrap_or_else(|_| Err("skills unavailable".into()));
    let models = model_rx
        .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
        .unwrap_or_else(|_| Err("models unavailable".into()));
    let policies = policy_rx
        .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
        .unwrap_or_else(|_| Err("permissions unavailable".into()));
    let mut h = shared.lock().unwrap();
    // A workspace edit may invalidate skills while model/list is
    // outstanding. Only the latest caller can re-read, within its original
    // deadline. Never publish a superseded path or hold the lock across IO.
    if h.rooms[slot].catalog_request == request
        && h.rooms[slot].generation != generation
        && std::time::Instant::now() < deadline
    {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let Host {
            rooms, provider, ..
        } = &mut *h;
        generation = rooms[slot].generation;
        provider.discover(&rooms[slot], slot, Kind::Skill, tx)?;
        drop(h);
        skills = rx
            .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            .unwrap_or_else(|_| Err("skills unavailable".into()));
        h = shared.lock().unwrap();
    }
    let mut out = format!("provider\t{}\n", h.provider.key());
    let room = &mut h.rooms[slot];
    if room.catalog_request != request {
        return Err("newer catalog requested".into());
    }
    if room.generation != generation {
        skills = Err("skills changed again · refresh to retry".into());
    }
    if let Err(error) = &skills {
        let _ = writeln!(out, "error\tskill\t{}", wire::label(error));
    }
    if let Err(error) = &models {
        let _ = writeln!(out, "error\tmodel\t{}", wire::label(error));
    }
    room.skills = skills.unwrap_or_default();
    room.models = models.unwrap_or_default();
    match policies {
        Ok(choices) => room.models.append_policies(choices),
        Err(e) => {
            let _ = writeln!(out, "error\tpermission\t{}", wire::label(&e));
        }
    }
    room.skills.emit("skill", &mut out);
    room.models.emit("model", &mut out);
    Ok(out)
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "one page at a time, no socket I/O or provider wait under the host lock"
)]
pub(super) fn history(shared: &Shared, index: usize, out: &mut UnixStream) -> Result<(), String> {
    // Rows leave through one small buffer. Text kept in a file is read
    // here, outside the host's lock, and goes straight out.
    let mut out = std::io::BufWriter::with_capacity(8 * 1024, out);
    let mut cursor = String::new();
    loop {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        {
            let mut h = shared.lock().unwrap();
            if let Some(e) = &h.offline {
                return Err(e.clone());
            }
            let Host {
                rooms, provider, ..
            } = &mut *h;
            let room = rooms.get(index).ok_or("no such slot")?;
            provider.page(room, &cursor, tx)?;
        }
        let page = rx
            .recv_timeout(Duration::from_secs(8))
            .map_err(|_| "history timed out")??;
        page.write(&mut out).map_err(|e| e.to_string())?;
        if page.next.is_empty() {
            return out.flush().map_err(|e| e.to_string());
        }
        if page.next == cursor {
            return Err("repeated history cursor".into());
        }
        cursor = page.next;
    }
}
