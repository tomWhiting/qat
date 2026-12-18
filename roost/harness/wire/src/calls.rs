//! Bounded request correlation, independent of the channel, ID format and reply policy.
use std::time::Instant;

/// One table per connection. Generate fresh IDs for its entire lifetime so a
/// delayed response can never satisfy a later request with the same ID.
#[expect(
    clippy::disallowed_types,
    reason = "one key and continuation per call, capped by the consumer"
)]
pub struct Calls<K, T, const LIMIT: usize>(std::collections::BTreeMap<K, (T, Option<Instant>)>);

impl<K, T, const N: usize> Default for Calls<K, T, N> {
    fn default() -> Self {
        Self(Default::default())
    }
}

impl<K: Ord, T, const N: usize> Calls<K, T, N> {
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Never publish a frame if the reply would be untrackable. A failed
    /// nonblocking write does not consume a slot. Call poll before dispatch.
    pub fn dispatch(
        &mut self,
        id: K,
        context: T,
        deadline: Option<Instant>,
        write: impl FnOnce(&K) -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        if self.len() >= N {
            return Err("Too many pending requests");
        }
        if self.0.contains_key(&id) {
            return Err("duplicate request ID");
        }
        write(&id)?;
        self.0.insert(id, (context, deadline));
        Ok(())
    }

    /// Return the nearest deadline for an event loop. No timer or background thread.
    pub fn poll(&mut self, now: Instant, mut expired: impl FnMut(&T)) -> Option<Instant> {
        let mut next = None;
        self.0.retain(|_, (value, deadline)| {
            if let Some(end) = *deadline {
                if end <= now {
                    expired(value);
                    return false;
                }
                next = Some(next.map_or(end, |t: Instant| t.min(end)));
            }
            true
        });
        next
    }

    pub fn resolve(&mut self, id: &K, now: Instant, expired: impl FnOnce(T)) -> Option<T> {
        let (value, deadline) = self.0.remove(id)?;
        if deadline.is_some_and(|d| d <= now) {
            expired(value);
            None
        } else {
            Some(value)
        }
    }
    pub fn disconnect(&mut self, mut closed: impl FnMut(T)) {
        for (value, _) in std::mem::take(&mut self.0).into_values() {
            closed(value)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn backpressure_expiry_disconnect_and_reordered_replies() {
        let mut table = Calls::<_, _, 2>::default();
        let now = Instant::now();
        let end = now + Duration::from_secs(1);
        assert!(
            table
                .dispatch(0, "unsent", None, |_| Err("closed"))
                .is_err()
        );
        table.dispatch(1, "first", Some(end), |_| Ok(())).unwrap();
        assert!(table.dispatch(1, "duplicate", None, |_| panic!()).is_err());
        table.dispatch(2, "second", None, |_| Ok(())).unwrap();
        assert!(table.dispatch(3, "full", None, |_| panic!()).is_err());
        assert_eq!(table.poll(now, |_| panic!()), Some(end));
        assert_eq!(table.resolve(&2, now, |_| panic!()), Some("second"));
        assert_eq!(table.resolve(&2, now, |_| panic!()), None);
        assert_eq!(table.resolve(&1, end, |v| assert_eq!(v, "first")), None);
        table.dispatch(4, "expiry", Some(end), |_| Ok(())).unwrap();
        table.dispatch(5, "open", None, |_| Ok(())).unwrap();
        assert_eq!(table.poll(end, |v| assert_eq!(*v, "expiry")), None);
        assert_eq!(table.len(), 1);
        table.disconnect(|v| assert_eq!(v, "open"));
        assert!(table.is_empty());
    }
}
