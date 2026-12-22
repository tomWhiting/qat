//! Compare two slot-ordered snapshots, not a log of intervening turns.
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Active,
    Complete,
    Input,
    Failed,
    Paused,
    Other,
}

fn state(name: &str) -> State {
    match name {
        "sending" | "working" => State::Active,
        // As in Meta::reply_complete, a reply can finish before background work.
        "ready" | "background" => State::Complete,
        "input" => State::Input,
        "error" => State::Failed,
        "paused" => State::Paused,
        _ => State::Other,
    }
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "one fixed-size state and revision per host slot while away"
)]
pub(super) struct Away {
    baseline: Option<Vec<(State, u64)>>,
}

impl Away {
    pub(super) fn active(&self) -> bool {
        self.baseline.is_some()
    }

    pub(super) fn start<'a>(&mut self, slots: impl Iterator<Item = (&'a str, u64)>) {
        self.baseline = Some(slots.map(|(name, rev)| (state(name), rev)).collect());
    }

    /// Consume the baseline even when no reportable outcome changed.
    #[expect(
        clippy::disallowed_types,
        reason = "one status line with at most five counts and fixed labels"
    )]
    pub(super) fn finish<'a>(
        &mut self,
        slots: impl Iterator<Item = (&'a str, u64)>,
    ) -> Option<String> {
        let baseline = self.baseline.take()?;
        let (mut finished, mut updated, mut input, mut failed, mut paused) = (0, 0, 0, 0, 0);
        for (i, (name, rev)) in slots.enumerate() {
            let (before, old) = baseline.get(i).copied().unwrap_or((State::Other, 0));
            let now = state(name);
            if rev < old || (rev == old && now == before) {
                continue;
            }
            match now {
                // A turn can settle without changing its last streamed text.
                // A revised ready slot alone does not prove a turn finished.
                State::Complete if matches!(before, State::Active | State::Input) => finished += 1,
                State::Complete if rev > old => updated += 1,
                State::Input => input += 1,
                State::Failed => failed += 1,
                State::Paused => paused += 1,
                _ => {}
            }
        }
        if finished + updated + input + failed + paused == 0 {
            return None;
        }
        let mut line = String::from("Away");
        let request = if input == 1 {
            "needs input"
        } else {
            "need input"
        };
        for (count, label) in [
            (finished, "finished"),
            (input, request),
            (failed, "failed"),
            (paused, "paused"),
            (updated, "updated"),
        ] {
            if count != 0 {
                write!(line, " · {count} {label}").ok()?;
            }
        }
        Some(line)
    }
}

#[cfg(test)]
mod tests {
    use super::Away;

    #[test]
    fn counts_each_slot_once_even_if_many_revisions_arrived() {
        let mut away = Away::default();
        away.start([("working", 7), ("ready", 1), ("sending", 3), ("input", 5)].into_iter());
        let end = [("ready", 7), ("background", 50), ("input", 3), ("error", 6)];
        assert_eq!(
            away.finish(end.into_iter()).as_deref(),
            Some("Away · 1 finished · 1 needs input · 1 failed · 1 updated")
        );
        assert_eq!(away.finish(end.into_iter()), None);
    }

    #[test]
    fn ignores_stale_replies_existing_alerts_and_unfinished_work() {
        let mut away = Away::default();
        let alerts = [("ready", 4), ("error", 2), ("input", 1)];
        let before = [("background", 3), ("working", 8)];
        let after = [("ready", 3), ("working", 20)];
        away.start(alerts.into_iter().chain(before));
        assert_eq!(away.finish(alerts.into_iter().chain(after)), None);
        assert_eq!(away.finish([("input", 9)].into_iter()), None);
    }

    #[test]
    fn empty_baseline_tracks_new_slots_but_not_empty_rooms_or_text() {
        let mut away = Away::default();
        let slots = [
            ("ready", 0),
            ("ready", 1),
            ("input", 0),
            ("input", 2),
            ("paused", 1),
            ("tests passed", 7),
        ];
        assert_eq!(away.finish(slots.into_iter()), None);
        away.start(std::iter::empty());
        assert_eq!(
            away.finish(slots.into_iter()).as_deref(),
            Some("Away · 2 need input · 1 paused · 1 updated")
        );
    }

    #[test]
    fn restarting_replaces_the_baseline_and_missing_or_older_slots_do_not_count() {
        let mut away = Away::default();
        away.start([("working", 1)].into_iter());
        away.start([("ready", 8), ("working", 2), ("working", 3)].into_iter());
        assert_eq!(away.finish([("ready", 8), ("ready", 1)].into_iter()), None);
    }
}
