//! One slot's local observations, not a provider clock or a health check.
use std::fmt;
use std::time::{Duration, Instant};

const QUIET_SECONDS: u64 = 30;

#[derive(Default, Clone)]
pub(super) struct Pulse(Option<Window>);

#[derive(Clone)]
struct Window {
    since: Instant,
    revision: u64,
    changed: Option<Instant>,
}

impl Pulse {
    pub(super) fn observe(&mut self, now: Instant, state: &str, revision: u64) {
        if !matches!(state, "sending" | "working" | "background") {
            self.0 = None;
            return;
        }
        match &mut self.0 {
            Some(w) if revision == w.revision => {}
            Some(w) if revision > w.revision => {
                w.revision = revision;
                w.changed = Some(now);
            }
            // Attach or counter reset: the existing revision has no known age.
            _ => {
                self.0 = Some(Window {
                    since: now,
                    revision,
                    changed: None,
                })
            }
        }
    }

    /// A single wake when activity goes quiet, never a ticking clock.
    pub(super) fn quiet_at(&self, now: Instant) -> Option<Instant> {
        let w = self.0.as_ref()?;
        let at = w.changed.unwrap_or(w.since) + Duration::from_secs(QUIET_SECONDS);
        (at > now).then_some(at)
    }

    #[expect(
        clippy::disallowed_types,
        clippy::disallowed_macros,
        reason = "one short duration label per visible active pane, not per slot"
    )]
    pub(super) fn label(&self, now: Instant) -> Option<String> {
        let w = self.0.as_ref()?;
        let age = |at| Age(now.saturating_duration_since(at).as_secs());
        let seen = age(w.since);
        // Allocate only the returned headline, never a string per snapshot.
        Some(match w.changed.map(age) {
            None if seen.0 >= QUIET_SECONDS => format!("seen {seen} · quiet ≥{QUIET_SECONDS}s"),
            None => format!("seen {seen}"),
            Some(gap) if gap.0 >= QUIET_SECONDS => format!("seen {seen} · quiet ≥{gap}"),
            Some(gap) => format!("seen {seen} · update {gap} ago"),
        })
    }
}

struct Age(u64);

impl fmt::Display for Age {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            s @ 0..60 => write!(f, "{s}s"),
            s @ 60..3600 => write!(f, "{}m{:02}s", s / 60, s % 60),
            s => write!(f, "{}h{:02}m", s / 3600, s / 60 % 60),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attach_and_repeated_snapshots_are_not_updates() {
        let mut p = Pulse::default();
        let t = Instant::now();
        assert_eq!(p.label(t), None);
        p.observe(t, "working", 91);
        assert_eq!(p.label(t).unwrap(), "seen 0s");
        let before = t + Duration::from_millis(29_999);
        let deadline = t + Duration::from_secs(30);
        assert_eq!(p.quiet_at(before), Some(deadline));
        assert_eq!(p.quiet_at(deadline), None);
        p.observe(before, "working", 91);
        assert_eq!(p.label(before).unwrap(), "seen 29s");
        assert_eq!(
            p.label(t + Duration::from_secs(30)).unwrap(),
            "seen 30s · quiet ≥30s"
        );
    }

    #[test]
    fn only_new_revisions_restart_the_quiet_clock() {
        let mut p = Pulse::default();
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        p.observe(start, "sending", 0);
        p.observe(at(31), "working", 7);
        p.observe(at(60), "background", 7);
        assert_eq!(p.label(at(60)).unwrap(), "seen 1m00s · update 29s ago");
        assert_eq!(p.label(at(61)).unwrap(), "seen 1m01s · quiet ≥30s");
        p.observe(at(3599), "working", 8);
        assert_eq!(p.label(at(3600)).unwrap(), "seen 1h00m · update 1s ago");
    }

    #[test]
    fn inactive_or_unknown_states_end_observation() {
        let t = Instant::now();
        let later = t + Duration::from_secs(90);
        let mut active = Pulse::default();
        active.observe(t, "working", 5);
        for state in [
            "ready", "input", "error", "paused", "offline", "", "unknown",
        ] {
            let mut p = active.clone();
            p.observe(later, state, 6);
            assert_eq!(p.label(later), None, "{state:?}");
            p.observe(later, "sending", 7);
            assert_eq!(p.label(later).unwrap(), "seen 0s");
        }
    }

    #[test]
    fn counter_reset_establishes_a_fresh_baseline() {
        let mut p = Pulse::default();
        let t = Instant::now();
        let later = t + Duration::from_secs(60);
        p.observe(t, "working", u64::MAX);
        p.observe(later, "working", 0);
        assert_eq!(p.label(later).unwrap(), "seen 0s");
    }
}
